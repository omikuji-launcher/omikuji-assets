use std::collections::HashMap;
use std::io::Read;

use aes::Aes128;
use cbc::cipher::block_padding::Pkcs7;
use cbc::cipher::{BlockDecryptMut, KeyIvInit};
use kit::hex;
use kit::path::join;
use omikuji_module::anyhow::{Context, Result, anyhow, bail};
use omikuji_module::plan::{Chunk, File, Hash, Plan, Range, Source, Unpack};
use prost::Message;
use ruzstd::decoding::StreamingDecoder;

const TEA_KEY: &[u8; 16] = b"3.14159265358979";
const TEA_DELTA: u32 = 0x9e37_79b9;
const TEA_ROUNDS: u32 = 16;
const TEA_TAIL: usize = 7;
const FOLDER: u32 = 16;

pub struct Entry {
    path: String,
    pub size: u64,
    pub packed_size: u64,
    hash: Hash,
    source: Source,
    chunks: Vec<Chunk>,
}

#[derive(PartialEq, Message)]
struct Envelope {
    #[prost(message, required, tag = "1")]
    header: Header,
    #[prost(bytes = "vec", tag = "2")]
    body: Vec<u8>,
}

#[derive(PartialEq, Message)]
struct Header {
    #[prost(uint32, tag = "1")]
    version: u32,
}

#[derive(PartialEq, Message)]
struct Names {
    #[prost(string, repeated, tag = "1")]
    paths: Vec<String>,
}

#[derive(PartialEq, Message)]
struct ChunkManifest {
    #[prost(bytes = "vec", tag = "12")]
    names: Vec<u8>,
    #[prost(message, repeated, tag = "13")]
    files: Vec<ChunkFile>,
}

#[derive(PartialEq, Message)]
struct ChunkFile {
    #[prost(uint64, tag = "1")]
    size: u64,
    #[prost(uint32, tag = "2")]
    attributes: u32,
    #[prost(bytes = "vec", tag = "4")]
    md5: Vec<u8>,
    #[prost(message, repeated, tag = "5")]
    chunks: Vec<StoredChunk>,
}

#[derive(PartialEq, Message)]
struct StoredChunk {
    #[prost(uint64, tag = "1")]
    size: u64,
    #[prost(uint64, tag = "2")]
    packed_size: u64,
    #[prost(bytes = "vec", tag = "5")]
    md5: Vec<u8>,
    #[prost(enumeration = "Packing", tag = "7")]
    packing: i32,
}

#[derive(PartialEq, Message)]
struct BundleManifest {
    #[prost(bytes = "vec", tag = "12")]
    names: Vec<u8>,
    #[prost(message, repeated, tag = "14")]
    bundles: Vec<Bundle>,
    #[prost(message, repeated, tag = "15")]
    files: Vec<BundleFile>,
}

#[derive(PartialEq, Message)]
struct Bundle {
    #[prost(uint64, tag = "2")]
    size: u64,
    #[prost(uint64, tag = "3")]
    id: u64,
    #[prost(message, repeated, tag = "4")]
    chunks: Vec<BundledChunk>,
}

#[derive(PartialEq, Message)]
struct BundledChunk {
    #[prost(uint64, tag = "1")]
    size: u64,
    #[prost(uint64, tag = "2")]
    packed_size: u64,
    #[prost(uint64, tag = "3")]
    id: u64,
    #[prost(enumeration = "Packing", tag = "4")]
    packing: i32,
}

#[derive(PartialEq, Message)]
struct BundleFile {
    #[prost(uint64, tag = "1")]
    size: u64,
    #[prost(bytes = "vec", tag = "2")]
    md5: Vec<u8>,
    #[prost(uint32, tag = "3")]
    attributes: u32,
    #[prost(message, repeated, tag = "5")]
    chunks: Vec<ChunkRef>,
}

#[derive(PartialEq, Message)]
struct ChunkRef {
    #[prost(uint64, tag = "1")]
    size: u64,
    #[prost(uint64, tag = "3")]
    id: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, prost::Enumeration)]
#[repr(i32)]
enum Packing {
    Plain = 0,
    Lzma2 = 1,
    Lz4 = 2,
    Zstd = 3,
}

impl Entry {
    fn new(
        path: String,
        md5: &[u8],
        source: Source,
        chunks: impl IntoIterator<Item = (u64, Chunk)>,
    ) -> Self {
        let mut entry = Self {
            path,
            size: 0,
            packed_size: 0,
            hash: Hash::md5(&hex::encode(md5)),
            source,
            chunks: Vec::new(),
        };
        for (packed_size, chunk) in chunks {
            let offset = entry.size;
            entry.size += chunk.size;
            entry.packed_size += packed_size;
            entry.chunks.push(Chunk { offset, ..chunk });
        }
        entry
    }

    pub fn into_file(self, plan: &mut Plan) -> File {
        File {
            path: self.path,
            size: self.size,
            hash: self.hash,
            source: plan.source(self.source),
            chunks: self.chunks,
        }
    }
}

impl Packing {
    fn of(name: &str) -> Option<Self> {
        let (_, packing) = name.rsplit_once('#')?;
        Self::try_from(packing.parse::<i32>().ok()?).ok()
    }
}

pub fn read(packed: &[u8], key: &str, cdn: &str, folder: &str) -> Result<Vec<Entry>> {
    let envelope = Envelope::decode(untea(packed)?.as_slice())?;
    let body = unzstd(&envelope.body)?;
    match envelope.header.version {
        2 => ChunkManifest::decode(body.as_slice())?.entries(key, cdn, folder),
        3 => BundleManifest::decode(body.as_slice())?.entries(key, cdn, folder),
        version => bail!("can't read file lists of version {version}"),
    }
}

pub fn unpack(name: &str, packed: Vec<u8>) -> Result<Vec<u8>> {
    match Packing::of(name).with_context(|| format!("no known packing in {name}"))? {
        Packing::Plain => Ok(packed),
        Packing::Lzma2 => {
            let mut unpacked = Vec::new();
            let mut stream = packed.get(1..).context("empty chunk")?;
            lzma_rs::lzma2_decompress(&mut stream, &mut unpacked)
                .map_err(|e| anyhow!("bad lzma2 chunk: {e:?}"))?;
            Ok(unpacked)
        }
        Packing::Lz4 => Ok(lz4_flex::block::decompress(&packed, unpacked_size(name)?)?),
        Packing::Zstd => unzstd(&packed),
    }
}

impl ChunkManifest {
    fn entries(self, key: &str, cdn: &str, folder: &str) -> Result<Vec<Entry>> {
        let paths = paths(&self.names, key, folder)?;
        let source = Source {
            unpack: Unpack::Module,
            ..Source::https(join(&[cdn, "chunksv2"]))
        };
        named(paths, self.files)?
            .filter(|(_, file)| file.attributes & FOLDER == 0)
            .map(|(path, file)| {
                let chunks = file.chunks.iter().map(|chunk| {
                    let md5 = hex::encode(&chunk.md5);
                    let download = Chunk {
                        name: format!("{}/{md5}{:x}.wgc#{}", &md5[..2], chunk.size, chunk.packing),
                        offset: 0,
                        size: chunk.size,
                        range: None,
                    };
                    (chunk.packed_size, download)
                });
                Ok(Entry::new(path, &file.md5, source.clone(), chunks))
            })
            .collect()
    }
}

impl BundleManifest {
    fn entries(self, key: &str, cdn: &str, folder: &str) -> Result<Vec<Entry>> {
        let paths = paths(&self.names, key, folder)?;
        let source = Source {
            unpack: Unpack::Zstd,
            ..Source::https(join(&[cdn, "bundles"]))
        };
        let mut known = HashMap::new();
        for bundle in &self.bundles {
            let id = format!("{:016x}", bundle.id);
            let name = format!("{}/{id}{:08x}.bundle", &id[..2], bundle.size);
            let mut start = 0;
            for chunk in &bundle.chunks {
                if chunk.packing() != Packing::Zstd {
                    bail!("{name} holds a chunk that isn't zstd");
                }
                let len = chunk.packed_size;
                let download = Chunk {
                    name: name.clone(),
                    offset: 0,
                    size: chunk.size,
                    range: Some(Range { start, len }),
                };
                known.insert((chunk.size, chunk.id), (len, download));
                start += len;
            }
        }
        named(paths, self.files)?
            .filter(|(_, file)| file.attributes & FOLDER == 0)
            .map(|(path, file)| {
                let chunks = file
                    .chunks
                    .iter()
                    .map(|chunk| known.get(&(chunk.size, chunk.id)).cloned())
                    .collect::<Option<Vec<_>>>()
                    .with_context(|| format!("{path} needs a chunk that no bundle has"))?;
                Ok(Entry::new(path, &file.md5, source.clone(), chunks))
            })
            .collect()
    }
}

fn named<T>(paths: Vec<String>, files: Vec<T>) -> Result<impl Iterator<Item = (String, T)>> {
    if paths.len() != files.len() {
        bail!("{} names for {} files", paths.len(), files.len());
    }
    Ok(paths.into_iter().zip(files))
}

fn paths(names: &[u8], key: &str, folder: &str) -> Result<Vec<String>> {
    let key = u128::from_str_radix(key, 16)
        .context("bad manifest key")?
        .to_be_bytes();
    let plain = cbc::Decryptor::<Aes128>::new(&key.into(), &[0; 16].into())
        .decrypt_padded_vec_mut::<Pkcs7>(names)
        .map_err(|_| anyhow!("the manifest key doesn't fit"))?;
    let names = Names::decode(plain.as_slice())?;
    Ok(names
        .paths
        .iter()
        .map(|path| join(&[folder, &path.replace('\\', "/")]))
        .collect())
}

fn unpacked_size(name: &str) -> Result<usize> {
    let size = name
        .rsplit_once('/')
        .and_then(|(_, file)| file.split('.').next())
        .and_then(|stem| stem.get(32..))
        .with_context(|| format!("no size in {name}"))?;
    Ok(usize::from_str_radix(size, 16)?)
}

fn unzstd(packed: &[u8]) -> Result<Vec<u8>> {
    let mut unpacked = Vec::new();
    StreamingDecoder::new(packed)?.read_to_end(&mut unpacked)?;
    Ok(unpacked)
}

/// Tencent's variant of TEA. The first byte says how much random padding follows it.
fn untea(packed: &[u8]) -> Result<Vec<u8>> {
    let (blocks, []) = packed.as_chunks::<8>() else {
        bail!("the file list is cut off");
    };
    let mut plain = Vec::with_capacity(packed.len());
    let (mut mixed, mut previous) = (0, 0);
    for block in blocks {
        let block = u64::from_be_bytes(*block);
        mixed = untea_block(block ^ mixed);
        plain.extend((mixed ^ previous).to_be_bytes());
        previous = block;
    }
    let start = usize::from(plain.first().context("the file list is empty")? & 7) + 3;
    let end = plain.len() - TEA_TAIL;
    if start > end || plain[end..] != [0; TEA_TAIL] {
        bail!("can't decrypt the file list");
    }
    Ok(plain[start..end].to_vec())
}

fn untea_block(block: u64) -> u64 {
    let key = u128::from_be_bytes(*TEA_KEY);
    let [k0, k1, k2, k3] = [96, 64, 32, 0].map(|shift| (key >> shift) as u32);
    let (mut high, mut low) = ((block >> 32) as u32, block as u32);
    let mix = |half: u32, sum: u32, left: u32, right: u32| {
        (half << 4).wrapping_add(left) ^ half.wrapping_add(sum) ^ (half >> 5).wrapping_add(right)
    };
    for round in (1..=TEA_ROUNDS).rev() {
        let sum = TEA_DELTA.wrapping_mul(round);
        low = low.wrapping_sub(mix(high, sum, k2, k3));
        high = high.wrapping_sub(mix(low, sum, k0, k1));
    }
    u64::from(high) << 32 | u64::from(low)
}

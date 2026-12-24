use std::io::{Read, Write};

use miniz_oxide::inflate::stream::{self, InflateState};
use miniz_oxide::{DataFormat, MZError, MZFlush, MZStatus};
use omikuji_module::anyhow::{Context, Result, anyhow, bail};
use omikuji_module::http::Request;
use omikuji_module::plan::{Chunk, Hash, Range};

const END: u32 = 0x0605_4b50;
const LOCAL: u32 = 0x0403_4b50;
const LOCAL_LEN: u64 = 30;
const STORED: u16 = 0;
const DEFLATED: u16 = 8;
const ZIP64_LOCATOR: u32 = 0x0706_4b50;
const ZIP64_END: u32 = 0x0606_4b50;
const ENTRY: u32 = 0x0201_4b50;
const END_LEN: usize = 22;
const LOCATOR_LEN: usize = 20;
const ZIP64_END_LEN: u64 = 56;
const ENTRY_LEN: usize = 46;
const HAS_DESCRIPTOR: u16 = 1 << 3;
const PIECE: u64 = 16 * 1024 * 1024;
const ZIP64_EXTRA: u16 = 0x0001;
const MAX_COMMENT: usize = u16::MAX as usize;
const BUFFER: usize = 1 << 18;
const TAIL_LEN: usize = END_LEN + MAX_COMMENT + LOCATOR_LEN;

/// One part of a split zip by url and size.
pub struct Part {
    pub url: String,
    pub size: u64,
}

impl Part {
    /// A zip that was never split, for when the server doesn't tell its size.
    /// The size comes from the end of its central directory.
    pub fn whole(url: &str) -> Result<Self> {
        let tail = Request::get(url)
            .header("Range", format!("bytes=-{TAIL_LEN}"))
            .send()?
            .check()?
            .body;
        let end = end_record(&tail)?;
        let (start, len) = (u32_at(&tail, end + 16)?, u32_at(&tail, end + 12)?);
        if start == u32::MAX || len == u32::MAX {
            bail!("{url} is a zip64 archive and needs its size");
        }
        Ok(Self {
            url: url.to_string(),
            size: u64::from(start) + u64::from(len) + (tail.len() - end) as u64,
        })
    }
}

/// A zip on a server that was split into parts by cutting its bytes.
/// It reads the archive with ranged requests so only the end of the zip is downloaded.
pub struct RemoteZip<'a> {
    parts: &'a [Part],
}

impl<'a> RemoteZip<'a> {
    pub fn new(parts: &'a [Part]) -> Self {
        Self { parts }
    }

    fn len(&self) -> u64 {
        self.parts.iter().map(|part| part.size).sum()
    }

    /// The total size of the entries once extracted.
    /// It comes from the central directory and fails when a server ignores the byte range.
    pub fn unpacked_size(&self) -> Result<u64> {
        Ok(self.entries()?.iter().map(|entry| entry.size).sum())
    }

    /// Every file in the zip, without the folders.
    pub fn files(&self) -> Result<Vec<Entry>> {
        let mut entries = self.entries()?;
        entries.retain(|entry| !entry.name.ends_with('/'));
        Ok(entries)
    }

    /// The extracted bytes of one entry, or `None` when the zip has no entry with that name.
    /// Only the central directory and that entry are downloaded.
    pub fn read_entry(&self, name: &str) -> Result<Option<Vec<u8>>> {
        let Some(entry) = self.entries()?.into_iter().find(|entry| entry.name == name) else {
            return Ok(None);
        };
        let header = self.read(entry.offset, LOCAL_LEN)?;
        if u32_at(&header, 0)? != LOCAL {
            bail!("the local header of {name} is not where the directory points");
        }
        let name_len = u64::from(u16_at(&header, 26)?);
        let extra_len = u64::from(u16_at(&header, 28)?);
        let data = self.read(
            entry.offset + LOCAL_LEN + name_len + extra_len,
            entry.compressed,
        )?;
        match entry.method {
            STORED => Ok(Some(data)),
            DEFLATED => miniz_oxide::inflate::decompress_to_vec(&data)
                .map(Some)
                .map_err(|e| anyhow!("{name} does not inflate: {e:?}")),
            method => bail!("{name} uses compression method {method}"),
        }
    }

    fn entries(&self) -> Result<Vec<Entry>> {
        let (start, len) = self.directory()?;
        let mut found = entries(&self.read(start, len)?)?;
        found.sort_by_key(|entry| entry.offset);
        let ends: Vec<_> = found.iter().skip(1).map(|next| next.offset).collect();
        for (entry, end) in found.iter_mut().zip(ends.into_iter().chain([start])) {
            entry.end = end;
        }
        Ok(found)
    }

    /// Ranged downloads that together give an entry's bytes as they are stored in the zip.
    /// `name` turns a part into the name of its chunks.
    pub fn chunks(&self, entry: &Entry, name: impl Fn(&Part) -> String) -> Result<Vec<Chunk>> {
        if entry.flags & HAS_DESCRIPTOR != 0 {
            bail!("{} has a data descriptor after its bytes", entry.name);
        }
        let start = entry
            .end
            .checked_sub(entry.compressed)
            .filter(|&start| start >= entry.offset + LOCAL_LEN)
            .with_context(|| format!("{} doesn't fit where the zip puts it", entry.name))?;
        let mut chunks = Vec::new();
        let mut part_start = 0;
        for part in self.parts {
            let part_end = part_start + part.size;
            let (from, to) = (start.max(part_start), entry.end.min(part_end));
            for at in (from..to).step_by(PIECE as usize) {
                let len = PIECE.min(to - at);
                chunks.push(Chunk {
                    name: name(part),
                    offset: at - start,
                    size: len,
                    range: Some(Range {
                        start: at - part_start,
                        len,
                    }),
                });
            }
            part_start = part_end;
        }
        Ok(chunks)
    }

    fn directory(&self) -> Result<(u64, u64)> {
        let tail_len = self.len().min(TAIL_LEN as u64);
        let tail = self.read(self.len() - tail_len, tail_len)?;
        let end = end_record(&tail)?;
        let len = u32_at(&tail, end + 12)?;
        let start = u32_at(&tail, end + 16)?;
        if len != u32::MAX && start != u32::MAX {
            return Ok((start.into(), len.into()));
        }
        let locator = end
            .checked_sub(LOCATOR_LEN)
            .filter(|&at| u32_at(&tail, at).is_ok_and(|sig| sig == ZIP64_LOCATOR))
            .context("zip64 archive without its locator")?;
        let record = self.read(u64_at(&tail, locator + 8)?, ZIP64_END_LEN)?;
        if u32_at(&record, 0)? != ZIP64_END {
            bail!("zip64 end record is not where its locator points");
        }
        Ok((u64_at(&record, 48)?, u64_at(&record, 40)?))
    }

    fn read(&self, start: u64, len: u64) -> Result<Vec<u8>> {
        let end = start + len;
        let mut bytes = Vec::with_capacity(len as usize);
        let mut part_start = 0;
        for part in self.parts {
            let part_end = part_start + part.size;
            let (from, to) = (start.max(part_start), end.min(part_end));
            if from < to {
                let range = format!("bytes={}-{}", from - part_start, to - part_start - 1);
                let response = Request::get(&part.url)
                    .header("Range", range)
                    .send()?
                    .check()?;
                if response.body.len() as u64 != to - from {
                    bail!("{} ignored the byte range", part.url);
                }
                bytes.extend_from_slice(&response.body);
            }
            part_start = part_end;
        }
        Ok(bytes)
    }
}

/// A file or folder listed in a zip's central directory.
pub struct Entry {
    pub name: String,
    /// The size once extracted.
    pub size: u64,
    /// The size inside the zip.
    pub compressed: u64,
    crc32: u32,
    flags: u16,
    method: u16,
    offset: u64,
    end: u64,
}

impl Entry {
    /// The hash of the extracted file.
    pub fn hash(&self) -> Hash {
        Hash::Crc32(format!("{:08x}", self.crc32))
    }

    pub fn is_stored(&self) -> bool {
        self.method == STORED
    }
}

/// Extracts the bytes of a deflated entry.
pub fn inflate(mut from: impl Read, mut to: impl Write) -> Result<()> {
    let mut state = InflateState::new_boxed(DataFormat::Raw);
    let mut input = vec![0; BUFFER];
    let mut output = vec![0; BUFFER];
    loop {
        let got = from.read(&mut input)?;
        let mut left = &input[..got];
        loop {
            let step = stream::inflate(&mut state, left, &mut output, MZFlush::None);
            left = &left[step.bytes_consumed..];
            to.write_all(&output[..step.bytes_written])?;
            match step.status {
                Ok(MZStatus::StreamEnd) => return Ok(()),
                Ok(_) | Err(MZError::Buf) => {}
                Err(e) => bail!("the data does not inflate: {e:?}"),
            }
            if left.is_empty() && step.bytes_written < output.len() {
                break;
            }
        }
        if got == 0 {
            bail!("the deflated data is cut short");
        }
    }
}

fn end_record(tail: &[u8]) -> Result<usize> {
    (0..=tail.len().saturating_sub(END_LEN))
        .rev()
        .find(|&at| u32_at(tail, at).is_ok_and(|sig| sig == END))
        .context("no end of central directory in the last part")
}

fn entries(directory: &[u8]) -> Result<Vec<Entry>> {
    let mut found = Vec::new();
    let mut at = 0;
    while at < directory.len() {
        if u32_at(directory, at)? != ENTRY {
            bail!("central directory entry is damaged");
        }
        let name_len = usize::from(u16_at(directory, at + 28)?);
        let extra_len = usize::from(u16_at(directory, at + 30)?);
        let comment_len = usize::from(u16_at(directory, at + 32)?);
        let name_start = at + ENTRY_LEN;
        let extra_start = name_start + name_len;
        let mut wide = zip64_fields(field(directory, extra_start, extra_len)?)?;
        let size = widen(u32_at(directory, at + 24)?, &mut wide)?;
        let compressed = widen(u32_at(directory, at + 20)?, &mut wide)?;
        let offset = widen(u32_at(directory, at + 42)?, &mut wide)?;
        found.push(Entry {
            name: String::from_utf8_lossy(field(directory, name_start, name_len)?).into_owned(),
            size,
            compressed,
            crc32: u32_at(directory, at + 16)?,
            flags: u16_at(directory, at + 8)?,
            method: u16_at(directory, at + 10)?,
            offset,
            end: 0,
        });
        at = extra_start + extra_len + comment_len;
    }
    Ok(found)
}

fn zip64_fields(extra: &[u8]) -> Result<&[u8]> {
    let mut at = 0;
    while at + 4 <= extra.len() {
        let (id, len) = (u16_at(extra, at)?, usize::from(u16_at(extra, at + 2)?));
        if id == ZIP64_EXTRA {
            return field(extra, at + 4, len);
        }
        at += 4 + len;
    }
    Ok(&[])
}

fn widen(value: u32, wide: &mut &[u8]) -> Result<u64> {
    if value != u32::MAX {
        return Ok(value.into());
    }
    let full = u64_at(wide, 0).context("entry is too big for zip but carries no zip64 value")?;
    *wide = &wide[8..];
    Ok(full)
}

fn field(bytes: &[u8], at: usize, len: usize) -> Result<&[u8]> {
    bytes.get(at..at + len).context("zip record is cut short")
}

fn array<const N: usize>(bytes: &[u8], at: usize) -> Result<[u8; N]> {
    Ok(field(bytes, at, N)?.try_into()?)
}

fn u16_at(bytes: &[u8], at: usize) -> Result<u16> {
    array(bytes, at).map(u16::from_le_bytes)
}

fn u32_at(bytes: &[u8], at: usize) -> Result<u32> {
    array(bytes, at).map(u32::from_le_bytes)
}

fn u64_at(bytes: &[u8], at: usize) -> Result<u64> {
    array(bytes, at).map(u64::from_le_bytes)
}

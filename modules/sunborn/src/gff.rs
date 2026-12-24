//! The single-file file system of Unity's GameFramework.
//! The game keeps small tables of names and values in it.

use std::collections::BTreeMap;

use omikuji_module::anyhow::{Context, Result, bail};

pub type Table = BTreeMap<String, String>;

const MAGIC: [u8; 4] = *b"GFF\0";
const CAPACITY: usize = 30720;
const HEADER_LEN: usize = 20;
const BLOCK_LEN: usize = 12;
const NAME_LEN: usize = 256;
const CLUSTER: usize = 4096;
const NAMES: usize = HEADER_LEN + CAPACITY * BLOCK_LEN;
const FIRST_CLUSTER: usize = (NAMES + CAPACITY * NAME_LEN).div_ceil(CLUSTER);

pub fn encode(table: &Table) -> Result<Vec<u8>> {
    if table.len() > CAPACITY {
        bail!("{} entries don't fit in {CAPACITY}", table.len());
    }
    let mut bytes = vec![0; FIRST_CLUSTER * CLUSTER];
    bytes[..4].copy_from_slice(&MAGIC);
    put(&mut bytes, 8, CAPACITY);
    put(&mut bytes, 12, CAPACITY);
    put(&mut bytes, 16, table.len());
    for (i, (name, value)) in table.iter().enumerate() {
        let block = HEADER_LEN + i * BLOCK_LEN;
        let cluster = bytes.len() / CLUSTER;
        put(&mut bytes, block, i);
        put(&mut bytes, block + 4, cluster);
        put(&mut bytes, block + 8, value.len());

        let at = NAMES + i * NAME_LEN;
        bytes[at] = u8::try_from(name.len()).with_context(|| format!("{name} is too long"))?;
        bytes[at + 1..][..name.len()].copy_from_slice(name.as_bytes());

        bytes.extend_from_slice(value.as_bytes());
        bytes.resize(bytes.len().next_multiple_of(CLUSTER), 0);
    }
    Ok(bytes)
}

pub fn decode(bytes: &[u8]) -> Result<Table> {
    if !bytes.starts_with(&MAGIC) {
        bail!("not a GFF file");
    }
    let key = field(bytes, 4, 4)?;
    let names = HEADER_LEN + number(bytes, 12)? as usize * BLOCK_LEN;
    let mut table = Table::new();
    for i in 0..number(bytes, 16)? as usize {
        let block = HEADER_LEN + i * BLOCK_LEN;
        let Ok(name) = usize::try_from(number(bytes, block)?) else {
            continue;
        };
        let at = names + name * NAME_LEN;
        let len = field(bytes, at, 1)?[0].into();
        let name = field(bytes, at + 1, len)?
            .iter()
            .zip(key.iter().cycle())
            .map(|(byte, key)| byte ^ key)
            .collect();
        let start = number(bytes, block + 4)? as usize * CLUSTER;
        let value = field(bytes, start, number(bytes, block + 8)? as usize)?;
        table.insert(String::from_utf8(name)?, String::from_utf8(value.to_vec())?);
    }
    Ok(table)
}

fn put(bytes: &mut [u8], at: usize, value: usize) {
    bytes[at..at + 4].copy_from_slice(&(value as u32).to_le_bytes());
}

fn number(bytes: &[u8], at: usize) -> Result<i32> {
    Ok(i32::from_le_bytes(field(bytes, at, 4)?.try_into()?))
}

fn field(bytes: &[u8], at: usize, len: usize) -> Result<&[u8]> {
    at.checked_add(len)
        .and_then(|end| bytes.get(at..end))
        .context("GFF file is cut short")
}

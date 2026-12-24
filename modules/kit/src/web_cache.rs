//! Finds requests in the cache folder of a game's built-in browser (Chromium's block file format).

use omikuji_module::anyhow::Result;

const HEADER_SIZE: usize = 8192;

const ENTRIES: &str = "data_1";
const ENTRY_SIZE: usize = 256;
const CREATED_AT: usize = 24;
const KEY_LEN_AT: usize = 32;
const LONG_KEY_AT: usize = 36;
const KEY_AT: usize = 96;

const LONG_KEYS: &str = "data_2";
const LONG_KEYS_FILE: u32 = 2;
const LONG_KEYS_TYPE: u32 = 0b1011;
const LONG_KEY_SIZE: usize = 1024;

/// The creation time and key of the newest entry whose key contains `marker`.
/// A key ends with the url of the request.
/// `read` gets the name of a file in the cache folder.
pub fn newest_key(
    read: impl Fn(&str) -> Result<Option<Vec<u8>>>,
    marker: &str,
) -> Result<Option<(u64, String)>> {
    let Some(entries) = read(ENTRIES)? else {
        return Ok(None);
    };
    let long_keys = read(LONG_KEYS)?.unwrap_or_default();
    Ok((HEADER_SIZE..entries.len())
        .step_by(ENTRY_SIZE)
        .filter_map(|start| created_and_key(&entries[start..], &long_keys))
        .map(|(created, key)| (created, String::from_utf8_lossy(key).into_owned()))
        .filter(|(_, key)| key.contains(marker))
        .max())
}

fn created_and_key<'a>(entry: &'a [u8], long_keys: &'a [u8]) -> Option<(u64, &'a [u8])> {
    let created = u64::from_le_bytes(*entry.get(CREATED_AT..)?.first_chunk()?);
    let len = u32_at(entry, KEY_LEN_AT)? as usize;
    let key = match u32_at(entry, LONG_KEY_AT)? {
        0 => entry.get(KEY_AT..)?,
        address => long_keys.get(long_key_offset(address)?..)?,
    };
    Some((created, key.get(..len)?))
}

fn long_key_offset(address: u32) -> Option<usize> {
    let kind = address >> 28;
    let file = address >> 16 & 0xff;
    let block = (address & 0xffff) as usize;
    (kind == LONG_KEYS_TYPE && file == LONG_KEYS_FILE)
        .then_some(HEADER_SIZE + block * LONG_KEY_SIZE)
}

fn u32_at(entry: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(*entry.get(at..)?.first_chunk()?))
}

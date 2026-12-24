use std::io::{self, Read, Write};

use omikuji_module::anyhow::{Result, bail};

use crate::zip::inflate;

const MAGIC: [u8; 3] = [0x1f, 0x8b, 8];
const HEADER_CRC: u8 = 1 << 1;
const EXTRA: u8 = 1 << 2;
const NAME: u8 = 1 << 3;
const COMMENT: u8 = 1 << 4;

/// Extracts a gzip file.
/// The checksum at its end is not checked.
pub fn gunzip(mut from: impl Read, to: impl Write) -> Result<()> {
    let header: [u8; 10] = take(&mut from)?;
    if !header.starts_with(&MAGIC) {
        bail!("the data is not gzip");
    }
    let flags = header[3];
    if flags & EXTRA != 0 {
        let len = u16::from_le_bytes(take(&mut from)?);
        io::copy(&mut from.by_ref().take(len.into()), &mut io::sink())?;
    }
    for text in [NAME, COMMENT] {
        if flags & text != 0 {
            while take(&mut from)? != [0] {}
        }
    }
    if flags & HEADER_CRC != 0 {
        take::<2>(&mut from)?;
    }
    inflate(from, to)
}

fn take<const N: usize>(from: &mut impl Read) -> Result<[u8; N]> {
    let mut bytes = [0; N];
    from.read_exact(&mut bytes)?;
    Ok(bytes)
}

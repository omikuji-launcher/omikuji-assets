//! Ways to find the installed version of a game in its folder.

use omikuji_module::anyhow::Result;
use omikuji_module::folder;

use crate::path::join;

const WINDOW: u64 = 512 << 10;

/// One way to look for a version.
/// `None` means this probe found nothing.
pub type Probe<'a> = &'a dyn Fn() -> Result<Option<String>>;

/// Runs the probes in order and returns the first version found.
pub fn first(probes: &[Probe]) -> Result<Option<String>> {
    for probe in probes {
        if let Some(version) = probe()? {
            return Ok(Some(version));
        }
    }
    Ok(None)
}

/// Reads the `.version` file at the root of the game folder.
/// A file of exactly 3 bytes holds the major, minor and patch numbers as raw bytes.
/// Anything of 4 bytes or more is read as text.
pub fn dotversion() -> Result<Option<String>> {
    let Some(bytes) = folder::read(".version")? else {
        return Ok(None);
    };
    Ok(match bytes.as_slice() {
        [major, minor, patch] => Some(format!("{major}.{minor}.{patch}")),
        short if short.len() < 4 => None,
        _ => String::from_utf8(bytes)
            .ok()
            .map(|text| text.trim().to_string())
            .filter(|text| !text.is_empty()),
    })
}

/// Finds the game version in a Unity game's `globalgamemanagers` file inside `data_folder`.
/// See [`unity_file`] for `terminator`.
pub fn globalgamemanagers(data_folder: &str, terminator: u8) -> Result<Option<String>> {
    unity_file(
        &join(&[data_folder, "globalgamemanagers"]),
        4000,
        terminator,
    )
}

/// Finds the first `x.y.z` version in 512 KiB of a file after skipping `skip` bytes.
/// The major number has one or two digits and the version must end with the `terminator` byte.
pub fn unity_file(path: &str, skip: u64, terminator: u8) -> Result<Option<String>> {
    let Some(window) = folder::read_range(path, skip, WINDOW)? else {
        return Ok(None);
    };
    Ok((0..window.len())
        .filter(|&at| at == 0 || !window[at - 1].is_ascii_digit())
        .find_map(|at| version_at(&window[at..], terminator)))
}

fn version_at(bytes: &[u8], terminator: u8) -> Option<String> {
    let mut rest = bytes;
    let mut parts = Vec::with_capacity(3);
    for i in 0..3 {
        let digits = rest
            .iter()
            .take(3)
            .take_while(|b| b.is_ascii_digit())
            .count();
        if digits == 0 {
            return None;
        }
        let (part, tail) = rest.split_at(digits);
        parts.push(str::from_utf8(part).ok()?);
        rest = match (i, tail) {
            (2, _) => tail,
            (_, [b'.', tail @ ..]) => tail,
            _ => return None,
        };
    }
    (parts[0].len() <= 2 && rest.first() == Some(&terminator)).then(|| parts.join("."))
}

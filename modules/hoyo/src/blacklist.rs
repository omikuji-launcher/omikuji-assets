use std::collections::BTreeSet;

use omikuji_module::anyhow::Result;
use omikuji_module::folder;
use serde::Deserialize;

#[derive(Deserialize)]
struct Line {
    #[serde(rename = "fileName")]
    file_name: String,
}

#[derive(Default)]
pub struct Blacklist {
    files: BTreeSet<String>,
    stems: BTreeSet<String>,
}

impl Blacklist {
    pub fn load(path: &str) -> Result<Self> {
        let Some(raw) = folder::read(path)? else {
            return Ok(Self::default());
        };
        let files: BTreeSet<String> = String::from_utf8_lossy(&raw)
            .lines()
            .filter_map(|line| serde_json::from_str::<Line>(line).ok())
            .map(|line| line.file_name)
            .collect();
        let stems = files
            .iter()
            .filter_map(|file| file.rsplit_once('.'))
            .map(|(stem, _)| stem.to_owned())
            .collect();
        Ok(Self { files, stems })
    }

    pub fn contains(&self, name: &str) -> bool {
        match sidecar_owner(name) {
            Some(owner) => self.stems.contains(owner),
            None => self.files.contains(name),
        }
    }
}

fn sidecar_owner(name: &str) -> Option<&str> {
    let (owner, hash) = name.strip_suffix(".hash")?.rsplit_once('_')?;
    (hash.len() == 32 && hash.bytes().all(|b| b.is_ascii_hexdigit())).then_some(owner)
}

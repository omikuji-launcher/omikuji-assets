use std::collections::{HashMap, HashSet};

use kit::path::join;
use omikuji_module::Game;
use omikuji_module::anyhow::Result;
use omikuji_module::folder;
use serde::{Deserialize, Serialize};

use crate::api::Resource;
use crate::gff::{self, Table};

const DATA: &str = "LocalCache/Data";
const RESOURCES: &str = "AssetBundles_Windows";
const VOICES: &str = "Assets/ArtsResource/Audio/CriWare";
const CONFIG: &str = "GameConfig.cfg";

/// What the game knows about its own files.
#[derive(Default, Serialize, Deserialize)]
pub struct Index {
    pub files: Table,
    pub packs: Table,
    /// The paths each pack was unpacked to, one per line.
    pub unpacked: Table,
}

pub struct Local {
    pub dir: String,
    pub index: Index,
    sizes: HashMap<String, u64>,
    unpacked: HashSet<String>,
}

impl Index {
    /// The tables by the file name the game gives them.
    /// Each name is the base64 md5 of `AssetBundleVersion`, `CriWareResourceVersion` and `CriWareResourceUnzipVersion` cut after its last `/`.
    pub fn tables(&self) -> [(&'static str, &Table); 3] {
        [
            ("tLjmn8Bieo3SwZ6OanKhrw==.d", &self.files),
            ("QSeYTnFEcLTVT293ZdnWg==.d", &self.packs),
            ("csHtQ+hF+QdB16XH9KZtMA==.d", &self.unpacked),
        ]
    }

    fn read(dir: &str) -> Result<Self> {
        let [files, packs, unpacked] = Self::default()
            .tables()
            .map(|(name, _)| read_table(&join(&[dir, name])));
        Ok(Self {
            files: files?,
            packs: packs?,
            unpacked: unpacked?,
        })
    }

    pub fn unpacked_paths(&self) -> impl Iterator<Item = &str> {
        self.unpacked.values().flat_map(|paths| paths.lines())
    }
}

fn read_table(path: &str) -> Result<Table> {
    Ok(folder::read(path)?
        .and_then(|bytes| gff::decode(&bytes).ok())
        .unwrap_or_default())
}

impl Local {
    pub fn read(game: &Game) -> Result<Self> {
        let dir = data_path(game, RESOURCES);
        Ok(Self {
            index: Index::read(&dir)?,
            sizes: folder::list(&dir)?
                .into_iter()
                .flatten()
                .filter(|entry| !entry.dir)
                .map(|entry| (entry.name, entry.size))
                .collect(),
            unpacked: files_under(&dir, "Assets")?.into_iter().collect(),
            dir,
        })
    }

    /// Whether the game's tables list this exact file and it's still there.
    pub fn has(&self, file: &Resource) -> bool {
        if !file.is_pack() {
            return self.index.files.get(&file.key) == Some(&file.md5)
                && self.sizes.get(&file.name) == Some(&file.size);
        }
        self.index.packs.get(&file.key) == Some(&file.md5)
            && self
                .index
                .unpacked
                .get(&file.key)
                .is_some_and(|paths| paths.lines().all(|path| self.unpacked.contains(path)))
    }
}

pub fn data_path(game: &Game, name: &str) -> String {
    join(&[&game.data_folder, DATA, name])
}

pub fn voice_dir(game: &Game, prefix: &str) -> String {
    join(&[&data_path(game, RESOURCES), VOICES, prefix])
}

/// The files below `root/dir` as paths relative to `root`.
pub fn files_under(root: &str, dir: &str) -> Result<Vec<String>> {
    let mut found = Vec::new();
    let mut dirs = vec![dir.to_string()];
    while let Some(dir) = dirs.pop() {
        for entry in folder::list(&join(&[root, &dir]))?.into_iter().flatten() {
            let path = join(&[&dir, &entry.name]);
            if entry.dir {
                dirs.push(path);
            } else {
                found.push(path);
            }
        }
    }
    Ok(found)
}

/// The settings the launcher and the game share as `key:value` lines.
pub struct GameConfig(Vec<(String, String)>);

impl GameConfig {
    pub fn path(game: &Game) -> String {
        data_path(game, CONFIG)
    }

    pub fn read(game: &Game) -> Result<Self> {
        let raw = folder::read(&Self::path(game))?.unwrap_or_default();
        Ok(Self(
            String::from_utf8_lossy(&raw)
                .lines()
                .filter_map(|line| line.split_once(':'))
                .map(|(key, value)| (key.to_string(), value.to_string()))
                .collect(),
        ))
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(known, _)| known == key)
            .map(|(_, value)| value.as_str())
    }

    pub fn set(&mut self, key: &str, value: impl ToString) {
        self.0.retain(|(known, _)| known != key);
        self.0.push((key.to_string(), value.to_string()));
    }

    pub fn text(&self) -> String {
        self.0
            .iter()
            .map(|(key, value)| format!("{key}:{value}\r\n"))
            .collect()
    }
}

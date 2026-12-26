use kit::path::join;
use omikuji_module::anyhow::Result;
use omikuji_module::folder;
use omikuji_module::packs::{Effect, Pack, PackFiles, PackKind, PackSet};
use serde::Deserialize;

use crate::api::Config;

#[derive(Deserialize)]
pub struct PackDef {
    label: String,
    #[serde(default)]
    short: String,
    pub folder: String,
    #[serde(default)]
    pub extra_folders: Vec<String>,
    #[serde(flatten)]
    effect: Effect,
}

impl PackDef {
    fn installed(&self) -> Result<bool> {
        Ok(folder::list(&self.folder)?.is_some())
    }

    fn files(&self, id: &str) -> Result<PackFiles> {
        let installed = self.installed()?;
        let mut paths = Vec::new();
        for pattern in &self.extra_folders {
            paths.extend(matching_dirs(pattern)?);
        }
        paths.extend(installed.then(|| self.folder.clone()));
        Ok(PackFiles {
            id: id.to_string(),
            installed,
            paths,
        })
    }
}

impl Config {
    pub fn pack_set(self) -> PackSet {
        PackSet {
            kind: PackKind::Texture,
            exclusive: false,
            defaults: self.default_pack.into_iter().collect(),
            packs: self
                .packs
                .into_iter()
                .map(|(id, def)| Pack {
                    id,
                    label: def.label,
                    short: def.short,
                    effect: def.effect,
                })
                .collect(),
        }
    }

    pub fn files(&self) -> Result<Vec<PackFiles>> {
        self.packs.iter().map(|(id, def)| def.files(id)).collect()
    }
}

pub fn matches_everything(pattern: &str) -> bool {
    pattern
        .rsplit('/')
        .find(|part| !part.is_empty() && !matches!(*part, "." | ".."))
        .is_none_or(|name| name == "*")
}

fn matching_dirs(pattern: &str) -> Result<Vec<String>> {
    let mut dirs = vec![String::new()];
    for part in pattern.split('/').filter(|part| !part.is_empty()) {
        let Some((prefix, suffix)) = part.split_once('*') else {
            dirs.iter_mut().for_each(|dir| *dir = join(&[dir, part]));
            continue;
        };
        let mut matched = Vec::new();
        for dir in &dirs {
            matched.extend(
                folder::list(dir)?
                    .into_iter()
                    .flatten()
                    .filter(|entry| entry.dir)
                    .filter(|entry| {
                        entry
                            .name
                            .strip_prefix(prefix)
                            .is_some_and(|rest| rest.ends_with(suffix))
                    })
                    .map(|entry| join(&[dir, &entry.name])),
            );
        }
        dirs = matched;
    }
    let mut found = Vec::new();
    for dir in dirs {
        if folder::list(&dir)?.is_some() {
            found.push(dir);
        }
    }
    Ok(found)
}

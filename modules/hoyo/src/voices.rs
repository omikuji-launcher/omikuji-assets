use kit::path::join;
use omikuji_module::Game;
use omikuji_module::anyhow::Result;
use omikuji_module::folder;
use omikuji_module::packs::{Pack, PackFiles, PackKind, PackSet};
use serde::Deserialize;

#[derive(Deserialize)]
pub struct Voices {
    #[serde(default)]
    voice_dir: String,
    #[serde(default, rename = "voice_locales")]
    voices: Vec<Voice>,
}

#[derive(Deserialize)]
struct Voice {
    id: String,
    label: String,
    #[serde(default)]
    short: String,
    #[serde(rename = "folder_name")]
    folder: String,
}

#[derive(Deserialize)]
struct PkgLine {
    #[serde(rename = "remoteName")]
    remote_name: String,
}

struct Marker {
    name: String,
    files: Vec<String>,
}

impl Voices {
    pub fn of(game: &Game) -> Result<Self> {
        game.config()
    }

    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.voices.iter().map(|voice| voice.id.as_str())
    }

    pub fn pack_set(self) -> PackSet {
        PackSet {
            kind: PackKind::Voice,
            exclusive: false,
            defaults: self.ids().take(1).map(str::to_string).collect(),
            packs: self
                .voices
                .into_iter()
                .map(|voice| Pack {
                    id: voice.id,
                    label: voice.label,
                    short: voice.short,
                    effect: Default::default(),
                })
                .collect(),
        }
    }

    pub fn files(&self, game: &Game) -> Result<Vec<PackFiles>> {
        let markers = markers()?;
        let mut files = Vec::new();
        for voice in &self.voices {
            let dir = join(&[&game.data_folder, &self.voice_dir, &voice.folder]);
            let installed = folder::list(&dir)?.is_some();
            let prefix = format!("{dir}/");
            let marked = markers
                .iter()
                .find(|marker| marker.files.iter().any(|file| file.starts_with(&prefix)));
            let paths = marked
                .into_iter()
                .flat_map(|marker| marker.files.iter().chain([&marker.name]).cloned())
                .chain(installed.then_some(dir))
                .collect();
            files.push(PackFiles {
                id: voice.id.clone(),
                installed,
                paths,
            });
        }
        Ok(files)
    }
}

fn markers() -> Result<Vec<Marker>> {
    let mut markers = Vec::new();
    let names = folder::list("")?
        .into_iter()
        .flatten()
        .filter(|entry| !entry.dir)
        .map(|entry| entry.name)
        .filter(|name| name.starts_with("Audio_") && name.ends_with("_pkg_version"));
    for name in names {
        let Some(raw) = folder::read(&name)? else {
            continue;
        };
        let files = String::from_utf8_lossy(&raw)
            .lines()
            .filter_map(|line| serde_json::from_str::<PkgLine>(line).ok())
            .map(|line| line.remote_name)
            .collect();
        markers.push(Marker { name, files });
    }
    Ok(markers)
}

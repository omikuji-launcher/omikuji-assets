use omikuji_module::Game;
use omikuji_module::anyhow::Result;
use omikuji_module::folder;
use omikuji_module::packs::{Pack, PackFiles, PackKind, PackSet};

use crate::api::Config;
use crate::local::voice_dir;

pub fn pack_set(config: Config) -> PackSet {
    PackSet {
        kind: PackKind::Voice,
        exclusive: false,
        defaults: config.voices.iter().take(1).map(|v| v.id.clone()).collect(),
        packs: config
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

pub fn files(game: &Game, config: &Config) -> Result<Vec<PackFiles>> {
    config
        .voices
        .iter()
        .map(|voice| {
            let dir = voice_dir(game, &voice.prefix);
            Ok(PackFiles {
                id: voice.id.clone(),
                installed: folder::list(&dir)?.is_some(),
                paths: vec![dir],
            })
        })
        .collect()
}

pub fn installed(game: &Game, config: &Config) -> Result<Vec<String>> {
    Ok(files(game, config)?
        .into_iter()
        .filter(|pack| pack.installed)
        .map(|pack| pack.id)
        .collect())
}

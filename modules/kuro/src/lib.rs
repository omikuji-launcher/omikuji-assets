mod api;
mod krpdiff;
mod packs;
mod plan;
mod pulls;
mod showcase;

use std::collections::BTreeMap;
use std::iter;

use kit::version::{dotversion, first, globalgamemanagers};
use omikuji_module::anyhow::{Context, Result};
use omikuji_module::files::Files;
use omikuji_module::folder;
use omikuji_module::packs::{PackFiles, PackSet};
use omikuji_module::plan::{Job, Plan};
use omikuji_module::pulls::{PullsHistory, SavedPulls};
use omikuji_module::showcase::{Background, News};
use omikuji_module::{Abilities, Game, GameModule, InstallSize, Update, export};

use api::{Config, Index, Pack};
use krpdiff::Krpdiff;

struct Kuro;

export!(Kuro);

impl GameModule for Kuro {
    fn install_size(game: &Game, packs: &[String]) -> Result<InstallSize> {
        let (config, index) = Index::load(game)?;
        let mut total = InstallSize::default();
        for id in iter::once(index.base_id()?.clone()).chain(config.picked(packs)?) {
            let size = pack_size(&index, index.pack(&id)?)?;
            total.download_bytes += size.download_bytes;
            total.install_bytes += size.install_bytes;
        }
        Ok(total)
    }

    fn pack_sizes(game: &Game) -> Result<BTreeMap<String, u64>> {
        let (config, index) = Index::load(game)?;
        config
            .packs
            .keys()
            .map(|id| {
                let size = pack_size(&index, index.pack(id)?)?;
                Ok((id.clone(), size.download_bytes))
            })
            .collect()
    }

    fn check_for_update(game: &Game, installed: &str) -> Result<Option<Update>> {
        let (config, index) = Index::load(game)?;
        let base = index.base()?;
        if base.version.is_empty() {
            return Ok(None);
        }
        if base.version != installed {
            return update(&config, &index, base, installed, false).map(Some);
        }
        let Ok((config, upcoming)) = Index::upcoming(game) else {
            return Ok(None);
        };
        let next = upcoming.base()?;
        let newer = !next.version.is_empty() && next.version != installed;
        if !newer || next.patch_from(installed).is_none() {
            return Ok(None);
        }
        update(&config, &upcoming, next, installed, true).map(Some)
    }

    fn plan(game: &Game, job: &Job, _round: u32) -> Result<Option<Plan>> {
        plan::plan(game, job)
    }

    fn build(_game: &Game, _id: &str, files: &Files) -> Result<()> {
        let diff = files.fetched.first().context("no diff to apply")?;
        Krpdiff::open(files.fetched(&diff.path)?)?.apply(files)
    }

    fn packs(game: &Game) -> Result<Option<PackSet>> {
        Ok(Some(Config::of(game)?.pack_set()))
    }

    fn pack_files(game: &Game) -> Result<Vec<PackFiles>> {
        Config::of(game)?.files()
    }

    fn abilities(game: &Game) -> Abilities {
        Abilities {
            import: true,
            repair: true,
            pulls_history: pulls::supported(game),
            rarity_colors: pulls::rarity_colors(),
        }
    }

    fn installed_version(game: &Game) -> Result<Option<String>> {
        let data = &game.data_folder;
        first(&[
            &version_json,
            &newest_resources,
            &|| globalgamemanagers(data, b'_'),
            &|| globalgamemanagers(data, 0),
            &dotversion,
        ])
    }

    fn background(game: &Game, language: &str) -> Result<Option<Background>> {
        showcase::background(game, language)
    }

    fn news(game: &Game, language: &str) -> Result<News> {
        showcase::news(game, language)
    }

    fn pulls_history(game: &Game, _saved: &SavedPulls) -> Result<Option<PullsHistory>> {
        pulls::history(game)
    }
}

fn version_json() -> Result<Option<String>> {
    let Some(raw) = folder::read("version.json")? else {
        return Ok(None);
    };
    let text = String::from_utf8_lossy(&raw);
    let Some((_, after)) = text.split_once(':') else {
        return Ok(None);
    };
    let value = after.split('}').next().unwrap_or_default();
    let value = value.trim().trim_matches('"');
    Ok((!value.is_empty()).then(|| value.to_string()))
}

fn newest_resources() -> Result<Option<String>> {
    let newest = folder::list("Client/Saved/Resources")?
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let mut parts = entry.name.split('.').map(|part| part.parse::<u32>().ok());
            match (parts.next(), parts.next(), parts.next(), parts.next()) {
                (Some(Some(a)), Some(Some(b)), Some(Some(c)), None) => Some((a, b, c)),
                _ => None,
            }
        })
        .max();
    Ok(newest.map(|(a, b, c)| format!("{a}.{b}.{c}")))
}

fn update(
    config: &Config,
    index: &Index,
    base: &Pack,
    installed: &str,
    pre_download: bool,
) -> Result<Update> {
    let mut download_bytes = fetched_bytes(index, base, installed)?;
    for pack in config.files()?.into_iter().filter(|pack| pack.installed) {
        download_bytes += fetched_bytes(index, index.pack(&pack.id)?, installed)?;
    }
    let can_diff = base.patch_from(installed).is_some();
    Ok(Update {
        version: base.version.clone(),
        download_bytes,
        can_diff,
        delta_supported: can_diff,
        pre_download,
    })
}

fn fetched_bytes(index: &Index, pack: &Pack, from: &str) -> Result<u64> {
    match pack.patch_from(from) {
        Some(patch) => Ok(patch.size),
        None => Ok(pack_size(index, pack)?.download_bytes),
    }
}

fn pack_size(index: &Index, pack: &Pack) -> Result<InstallSize> {
    let download_bytes = if pack.size > 0 {
        pack.size
    } else {
        index.files(pack)?.resource.iter().map(|r| r.size).sum()
    };
    Ok(InstallSize {
        download_bytes,
        install_bytes: pack.un_compress_size.max(download_bytes),
    })
}

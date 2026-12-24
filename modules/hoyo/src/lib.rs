mod api;
mod blacklist;
mod channel;
mod plan;
mod proto;
mod pulls;
mod showcase;
mod voices;

use std::collections::BTreeMap;
use std::iter;

use kit::path::join;
use kit::version::{dotversion, first, globalgamemanagers, unity_file};
use omikuji_module::anyhow::{Context, Result};
use omikuji_module::packs::{PackFiles, PackSet};
use omikuji_module::plan::{Job, Plan};
use omikuji_module::pulls::{PullsHistory, SavedPulls};
use omikuji_module::showcase::{Background, News};
use omikuji_module::{Abilities, Game, GameModule, InstallSize, Update, export, normalize_version};

use api::{Region, Stats};
use voices::Voices;

struct Hoyo;

export!(Hoyo);

impl GameModule for Hoyo {
    fn install_size(game: &Game, packs: &[String]) -> Result<InstallSize> {
        let region = Region::of(game)?;
        let build = region.live_build(game)?;
        let mut total = InstallSize::default();
        for stats in iter::once("game")
            .chain(packs.iter().map(String::as_str))
            .filter_map(|field| build.stats(field))
        {
            total.download_bytes += stats.download_bytes();
            total.install_bytes += stats.install_bytes();
        }
        total.install_bytes = total.install_bytes.max(total.download_bytes);
        if let Some((_, sdk)) = channel::sdk(&region, game)? {
            total.download_bytes += sdk.package.size;
            total.install_bytes += sdk.package.decompressed_size;
        }
        Ok(total)
    }

    fn pack_sizes(game: &Game) -> Result<BTreeMap<String, u64>> {
        let build = Region::of(game)?.live_build(game)?;
        Ok(Voices::of(game)?
            .ids()
            .filter(|pack| build.has(pack))
            .map(|pack| {
                let bytes = build.stats(pack).map_or(0, Stats::download_bytes);
                (pack.to_string(), bytes)
            })
            .collect())
    }

    fn check_for_update(game: &Game, installed: &str) -> Result<Option<Update>> {
        let region = Region::of(game)?;
        let Some(branch) = region.branch()? else {
            return Ok(None);
        };
        let Some(main) = branch.main else {
            return Ok(None);
        };
        let installed = normalize_version(installed);
        let current = normalize_version(&main.tag) == installed;
        if current && let Some(update) = channel::update(&region, game, &main.tag)? {
            return Ok(Some(update));
        }
        let (package, pre_download) = if !current {
            (main, false)
        } else if let Some(next) = branch.pre_download {
            (next, true)
        } else {
            return Ok(None);
        };

        let diff_from = package
            .diff_tags
            .iter()
            .find(|tag| normalize_version(tag) == installed);
        if pre_download && diff_from.is_none() {
            return Ok(None);
        }
        let download_bytes = diff_from
            .and_then(|tag| region.diff_bytes(&package, tag).ok().flatten())
            .unwrap_or(0);

        Ok(Some(Update {
            download_bytes,
            can_diff: diff_from.is_some(),
            delta_supported: !package.diff_tags.is_empty(),
            pre_download,
            version: package.tag,
        }))
    }

    fn plan(game: &Game, job: &Job, _round: u32) -> Result<Option<Plan>> {
        plan::plan(game, job)
    }

    fn packs(game: &Game) -> Result<Option<PackSet>> {
        Ok(Some(Voices::of(game)?.pack_set()))
    }

    fn pack_files(game: &Game) -> Result<Vec<PackFiles>> {
        Voices::of(game)?.files(game)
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
        let binary_version = join(&[data, "StreamingAssets/BinaryVersion.bytes"]);
        first(&[
            &|| globalgamemanagers(data, b'_'),
            &|| globalgamemanagers(data, 0),
            &|| unity_file(&binary_version, 0, b'-'),
            &|| unity_file(&join(&[data, "globalgamemanagers"]), 0, 0),
            &dotversion,
        ])
    }

    fn background(game: &Game, language: &str) -> Result<Option<Background>> {
        showcase::background(game, language)
    }

    fn news(game: &Game, language: &str) -> Result<News> {
        showcase::news(game, language)
    }

    fn pulls_history(game: &Game, saved: &SavedPulls) -> Result<Option<PullsHistory>> {
        pulls::history(game, saved)
    }
}

impl Region {
    fn live_build(&self, game: &Game) -> Result<api::Build> {
        let main = self
            .branch()?
            .with_context(|| format!("no game branch for {}", game.slug))?
            .main
            .context("no main package info")?;
        self.build(&main)
    }
}

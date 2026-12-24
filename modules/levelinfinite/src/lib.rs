// based on the nadare project: https://github.com/frostlinuxdev/nadare
mod api;
mod manifest;
mod showcase;

use kit::plan::size_mismatch_bytes;
use omikuji_module::anyhow::{Context, Result};
use omikuji_module::packs::Effect;
use omikuji_module::plan::{Job, Plan};
use omikuji_module::showcase::{Background, News};
use omikuji_module::{Abilities, Game, GameModule, InstallSize, Update, export};

use api::{Config, Installed, LAUNCHER_FOLDER};

struct LevelInfinite;

export!(LevelInfinite);

impl GameModule for LevelInfinite {
    fn install_size(game: &Game, _packs: &[String]) -> Result<InstallSize> {
        let entries = Config::of(game)?.latest()?.entries()?;
        Ok(InstallSize {
            download_bytes: entries.iter().map(|entry| entry.packed_size).sum(),
            install_bytes: entries.iter().map(|entry| entry.size).sum(),
        })
    }

    fn check_for_update(game: &Game, _installed: &str) -> Result<Option<Update>> {
        let latest = Config::of(game)?.latest()?;
        let newest = latest.installed();
        if Installed::read()?.is_some_and(|installed| installed == newest) {
            return Ok(None);
        }
        let files = latest.files(&mut Plan::default())?;
        Ok(Some(Update {
            version: newest.version,
            download_bytes: size_mismatch_bytes(&files)?,
            can_diff: true,
            delta_supported: true,
            pre_download: false,
        }))
    }

    fn plan(game: &Game, job: &Job, _round: u32) -> Result<Option<Plan>> {
        if matches!(job, Job::AddPack { .. }) {
            return Ok(None);
        }
        let latest = Config::of(game)?.latest()?;
        let newest = latest.installed();
        let mut plan = Plan {
            writes: vec![newest.file()],
            version: newest.version,
            verify: true,
            ..Plan::default()
        };
        plan.files = latest.files(&mut plan)?;
        Ok(Some(plan))
    }

    fn unpack(_game: &Game, chunk: &str, packed: Vec<u8>) -> Result<Vec<u8>> {
        manifest::unpack(chunk, packed)
    }

    fn installed_version(_game: &Game) -> Result<Option<String>> {
        Ok(Installed::read()?.map(|installed| installed.version))
    }

    fn abilities(_game: &Game) -> Abilities {
        Abilities {
            import: true,
            repair: true,
            ..Abilities::default()
        }
    }

    fn launch_params(game: &Game, game_dir: &str) -> Result<Effect> {
        let config = Config::of(game)?;
        let installed = Installed::read()?.context("the game isn't fully installed")?;
        let inside = |path: &str| format!("{game_dir}\\{}", path.replace('/', "\\"));
        let args = [
            "--game-id",
            &config.sail_id.to_string(),
            "--repo-id",
            &config.repo_id.to_string(),
            "--version-id",
            &installed.version_id,
            "--launcher",
            &inside(LAUNCHER_FOLDER),
            "--resources",
            &inside(&config.resources),
            &inside(&game.exe),
        ]
        .map(str::to_string);
        Ok(Effect {
            args: args.into(),
            ..Effect::default()
        })
    }

    fn background(game: &Game, _language: &str) -> Result<Option<Background>> {
        showcase::background(game)
    }

    fn news(game: &Game, language: &str) -> Result<News> {
        showcase::news(game, language)
    }
}

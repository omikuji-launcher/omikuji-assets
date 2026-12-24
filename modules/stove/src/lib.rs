mod api;
mod showcase;

use kit::gzip::gunzip;
use omikuji_module::anyhow::{Context, Result};
use omikuji_module::files::Files;
use omikuji_module::folder;
use omikuji_module::packs::Effect;
use omikuji_module::plan::{Build, Job, Plan, Source, TextFile};
use omikuji_module::showcase::{Background, News};
use omikuji_module::{Abilities, Game, GameModule, InstallSize, Update, export};

use api::{Config, VERSION_FILE};

struct Stove;

export!(Stove);

impl GameModule for Stove {
    fn install_size(game: &Game, _packs: &[String]) -> Result<InstallSize> {
        let files = Config::of(game)?.latest(None)?.files;
        Ok(InstallSize {
            download_bytes: files.iter().map(|file| file.packed_size).sum(),
            install_bytes: files.iter().map(|file| file.size).sum(),
        })
    }

    fn check_for_update(game: &Game, installed: &str) -> Result<Option<Update>> {
        let installed = installed.parse()?;
        let release = Config::of(game)?.latest(Some(installed))?;
        if release.version <= installed {
            return Ok(None);
        }
        Ok(Some(Update {
            version: release.version.to_string(),
            download_bytes: release
                .files
                .iter()
                .filter(|file| file.build > installed)
                .map(|file| file.packed_size)
                .sum(),
            can_diff: true,
            delta_supported: true,
            pre_download: false,
        }))
    }

    fn plan(game: &Game, job: &Job, _round: u32) -> Result<Option<Plan>> {
        if matches!(job, Job::AddPack { .. }) {
            return Ok(None);
        }
        let config = Config::of(game)?;
        let release = config.latest(api::installed_version()?)?;
        let version = release.version.to_string();
        let mut plan = Plan {
            version: version.clone(),
            delete: release.removed,
            writes: vec![TextFile {
                path: VERSION_FILE.to_string(),
                text: version,
            }],
            ..Plan::default()
        };
        let source = plan.source(Source::https(config.base_url()));
        for file in &release.files {
            if folder::matches(&file.path, &file.hash())? != Some(true) {
                plan.builds.push(Build {
                    id: file.name.replace('/', "-"),
                    fetch: vec![file.download(source)],
                    originals: Vec::new(),
                    makes: vec![file.unpacked(source)],
                });
            }
        }
        Ok(Some(plan))
    }

    fn build(_game: &Game, _id: &str, files: &Files) -> Result<()> {
        let packed = files.fetched.first().context("nothing to unpack")?;
        let unpacked = files.outputs.first().context("nowhere to unpack to")?;
        gunzip(files.fetched(&packed.path)?, files.output(&unpacked.path)?)
    }

    fn installed_version(_game: &Game) -> Result<Option<String>> {
        Ok(api::installed_version()?.map(|version| version.to_string()))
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
        let exe = format!("{game_dir}\\{}", game.exe.replace('/', "\\"));
        let mut args = vec![
            "--game-id".to_string(),
            config.game_id,
            "--workdir".to_string(),
            game_dir.to_string(),
            exe,
        ];
        args.extend(config.exe_args);
        Ok(Effect {
            args,
            ..Effect::default()
        })
    }

    fn background(game: &Game, language: &str) -> Result<Option<Background>> {
        showcase::background(game, language)
    }

    fn news(game: &Game, language: &str) -> Result<News> {
        showcase::news(game, language)
    }
}

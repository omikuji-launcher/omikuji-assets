mod api;
mod gff;
mod local;
mod plan;
mod showcase;
mod voices;

use std::collections::BTreeMap;

use kit::version::{dotversion, first};
use kit::zip::{Part, RemoteZip};
use omikuji_module::anyhow::Result;
use omikuji_module::files::Files;
use omikuji_module::packs::{PackFiles, PackSet};
use omikuji_module::plan::{Job, Plan};
use omikuji_module::showcase::{Background, News};
use omikuji_module::{Abilities, Game, GameModule, InstallSize, Update, export};

use api::Config;
use local::GameConfig;
use plan::Work;

struct Sunborn;

export!(Sunborn);

impl GameModule for Sunborn {
    fn install_size(game: &Game, packs: &[String]) -> Result<InstallSize> {
        let config = Config::of(game)?;
        let release = config.release()?;
        let client = [Part::whole(&release.client_zip())?];
        let resources = release.resources()?.with_voices(&config, packs).total();
        Ok(InstallSize {
            download_bytes: client[0].size + resources,
            install_bytes: RemoteZip::new(&client).unpacked_size()? + resources,
        })
    }

    fn pack_sizes(game: &Game) -> Result<BTreeMap<String, u64>> {
        let config = Config::of(game)?;
        let files = config.release()?.resources()?.files;
        Ok(config
            .voices
            .iter()
            .map(|voice| {
                let packs = files.iter().filter(|file| file.belongs_to(voice));
                (voice.id.clone(), packs.map(|file| file.size).sum())
            })
            .collect())
    }

    fn check_for_update(game: &Game, installed: &str) -> Result<Option<Update>> {
        let config = Config::of(game)?;
        let version = config.release()?.version;
        if version == installed {
            return Ok(None);
        }
        let voices = voices::installed(game, &config)?;
        Ok(Some(Update {
            version,
            download_bytes: Work::new(game, config, voices)?.update_bytes()?,
            can_diff: true,
            delta_supported: true,
            pre_download: false,
        }))
    }

    fn plan(game: &Game, job: &Job, round: u32) -> Result<Option<Plan>> {
        plan::plan(game, job, round)
    }

    fn build(_game: &Game, _id: &str, files: &Files) -> Result<()> {
        plan::build(files)
    }

    fn packs(game: &Game) -> Result<Option<PackSet>> {
        Ok(Some(voices::pack_set(Config::of(game)?)))
    }

    fn installed_version(game: &Game) -> Result<Option<String>> {
        let saved = GameConfig::read(game)?;
        first(&[
            &|| Ok(saved.get("ClientVersion").map(str::to_string)),
            &dotversion,
        ])
    }

    fn pack_files(game: &Game) -> Result<Vec<PackFiles>> {
        voices::files(game, &Config::of(game)?)
    }

    fn abilities(_game: &Game) -> Abilities {
        Abilities {
            import: true,
            repair: true,
            ..Abilities::default()
        }
    }

    fn background(game: &Game, language: &str) -> Result<Option<Background>> {
        showcase::background(game, language)
    }

    fn news(game: &Game, language: &str) -> Result<News> {
        showcase::news(game, language)
    }
}

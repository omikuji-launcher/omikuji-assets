mod api;
mod showcase;

use kit::path::{join, url_encode};
use kit::plan::size_mismatch_bytes;
use kit::version::dotversion;
use omikuji_module::anyhow::{Result, bail};
use omikuji_module::folder;
use omikuji_module::packs::Effect;
use omikuji_module::plan::{File, Hash, Job, Plan, Source};
use omikuji_module::showcase::{Background, News};
use omikuji_module::{Abilities, Game, GameModule, InstallSize, Update, export};

use api::{Api, Index};

struct Yostar;

export!(Yostar);

impl GameModule for Yostar {
    fn install_size(game: &Game, _packs: &[String]) -> Result<InstallSize> {
        let api = Api::of(game)?;
        let total = api.index(&api.latest()?)?.total();
        Ok(InstallSize {
            download_bytes: total,
            install_bytes: total,
        })
    }

    fn check_for_update(game: &Game, installed: &str) -> Result<Option<Update>> {
        let api = Api::of(game)?;
        let latest = api.latest()?;
        if latest.version == installed {
            return Ok(None);
        }
        let files = planned_files(&api.index(&latest)?);
        Ok(Some(Update {
            version: latest.version,
            download_bytes: size_mismatch_bytes(&files)?,
            can_diff: false,
            delta_supported: false,
            pre_download: false,
        }))
    }

    fn plan(game: &Game, job: &Job, _round: u32) -> Result<Option<Plan>> {
        if matches!(job, Job::AddPack { .. }) {
            return Ok(None);
        }
        let api = Api::of(game)?;
        let latest = api.latest()?;
        let index = api.index(&latest)?;
        if index.files.is_empty() {
            bail!("file index returned zero files");
        }
        Ok(Some(Plan {
            version: latest.version,
            files: planned_files(&index),
            sources: vec![Source::https(index.base_url)],
            verify: !matches!(job, Job::Install { .. }),
            ..Plan::default()
        }))
    }

    fn installed_version(_game: &Game) -> Result<Option<String>> {
        dotversion()
    }

    fn owns_install(game: &Game) -> Result<bool> {
        let api = Api::of(game)?;
        Ok(disk_product(game)?.is_some_and(|found| found == api.product()))
    }

    fn abilities(_game: &Game) -> Abilities {
        Abilities {
            import: true,
            repair: true,
            ..Abilities::default()
        }
    }

    fn launch_params(game: &Game, _game_dir: &str) -> Result<Effect> {
        Ok(Effect {
            args: Api::of(game)?.latest()?.start_params,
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

fn disk_product(game: &Game) -> Result<Option<String>> {
    let Some(raw) = folder::read(&join(&[&game.data_folder, "app.info"]))? else {
        return Ok(None);
    };
    Ok(String::from_utf8_lossy(&raw)
        .lines()
        .nth(1)
        .map(str::trim)
        .filter(|tag| !tag.is_empty())
        .map(str::to_string))
}

fn planned_files(index: &Index) -> Vec<File> {
    index
        .files
        .iter()
        .map(|file| {
            let name = url_encode(&file.path);
            let hash = Hash::Crc64(format!("{:016x}", file.crc64));
            File::whole(&file.path, file.size, hash, 0, &name)
        })
        .collect()
}

mod api;
mod showcase;

use kit::plan::size_mismatch_bytes;
use omikuji_module::anyhow::Result;
use omikuji_module::folder;
use omikuji_module::packs::Effect;
use omikuji_module::plan::{Job, Plan, TextFile};
use omikuji_module::showcase::{Background, News};
use omikuji_module::{Abilities, Game, GameModule, InstallSize, Update, export};
use serde::{Deserialize, Serialize};

use api::Api;

const VERSION_FILE: &str = "_index/version";

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Stamp {
    version: String,
    version_name: String,
}

struct Manjuu;

export!(Manjuu);

impl GameModule for Manjuu {
    fn install_size(game: &Game, _packs: &[String]) -> Result<InstallSize> {
        let size = Api::of(game)?.release()?.package_size;
        Ok(InstallSize {
            download_bytes: size,
            install_bytes: size,
        })
    }

    fn check_for_update(game: &Game, installed: &str) -> Result<Option<Update>> {
        let release = Api::of(game)?.release()?;
        if release.version_code == installed {
            return Ok(None);
        }
        let files = release.files(&mut Plan::default())?;
        Ok(Some(Update {
            version: release.version_code,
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
        let release = Api::of(game)?.release()?;
        let mut plan = Plan {
            version: release.version_code.clone(),
            verify: !matches!(job, Job::Install { .. }),
            ..Plan::default()
        };
        plan.files = release.files(&mut plan)?;
        plan.delete.extend(release.cleared());
        let stamp = Stamp {
            version: release.version_code,
            version_name: release.version_name,
        };
        plan.writes.push(TextFile {
            path: VERSION_FILE.to_string(),
            text: serde_json::to_string(&stamp)?,
        });
        Ok(Some(plan))
    }

    fn installed_version(_game: &Game) -> Result<Option<String>> {
        let Some(bytes) = folder::read(VERSION_FILE)? else {
            return Ok(None);
        };
        Ok(Some(serde_json::from_slice::<Stamp>(&bytes)?.version))
    }

    fn abilities(_game: &Game) -> Abilities {
        Abilities {
            import: true,
            repair: true,
            ..Abilities::default()
        }
    }

    fn launch_params(game: &Game, _game_dir: &str) -> Result<Effect> {
        Ok(Api::of(game)?.launch_params())
    }

    fn background(game: &Game, language: &str) -> Result<Option<Background>> {
        showcase::background(game, language)
    }

    fn news(game: &Game, language: &str) -> Result<News> {
        showcase::news(game, language)
    }
}

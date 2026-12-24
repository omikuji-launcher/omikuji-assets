mod api;
mod bundle;
mod pulls;
mod resources;
mod showcase;

use kit::path::url_encode;
use kit::plan::remote_file;
use kit::version::{dotversion, first, globalgamemanagers};
use kit::zip::{Part, RemoteZip};
use omikuji_module::anyhow::{Result, bail};
use omikuji_module::plan::{Archive, File, Hash, Job, Plan, Source};
use omikuji_module::pulls::{PullsHistory, SavedPulls};
use omikuji_module::showcase::{Background, News};
use omikuji_module::{Abilities, Game, GameModule, InstallSize, Update, export};

use api::{Api, PackFile};

struct Gryphline;

export!(Gryphline);

impl GameModule for Gryphline {
    fn install_size(game: &Game, _packs: &[String]) -> Result<InstallSize> {
        let latest = Api::of(game)?.latest("")?;
        let Some(pkg) = latest.pkg else {
            bail!("get_latest returned no pkg");
        };
        let download_bytes = pkg.packs.iter().map(|pack| pack.package_size).sum();
        Ok(InstallSize {
            download_bytes,
            install_bytes: pkg.total_size.saturating_sub(download_bytes),
        })
    }

    fn check_for_update(game: &Game, installed: &str) -> Result<Option<Update>> {
        let latest = Api::of(game)?.latest(installed)?;
        if latest.version.is_empty() || latest.version == installed {
            return Ok(None);
        }
        Ok(Some(Update {
            download_bytes: latest.patches().iter().map(|p| p.package_size).sum(),
            can_diff: true,
            delta_supported: true,
            pre_download: false,
            version: latest.version,
        }))
    }

    fn plan(game: &Game, job: &Job, round: u32) -> Result<Option<Plan>> {
        let api = Api::of(game)?;
        match job {
            Job::Install { .. } => install(&api),
            Job::Update { from, .. } => match round {
                0 => update(game, &api, from),
                _ => bundle::apply(api.latest(from)?.version),
            },
            Job::Repair { .. } | Job::Import { .. } => repair(&api).map(Some),
            Job::AddPack { .. } => Ok(None),
        }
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
        first(&[&|| globalgamemanagers(data, 0), &dotversion])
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

fn install(api: &Api) -> Result<Option<Plan>> {
    let latest = api.latest("")?;
    if latest.version.is_empty() {
        bail!("get_latest returned no version");
    }
    if latest.packs().is_empty() {
        bail!("get_latest returned no packs (wrong channel?)");
    }
    let mut plan = Plan {
        version: latest.version.clone(),
        ..Plan::default()
    };
    let parts = parts(&mut plan, latest.packs())?;
    plan.archives.push(Archive {
        id: "pack".to_string(),
        parts,
        password: None,
        into: String::new(),
    });
    Ok(Some(plan))
}

/// The server also keeps every file outside the packs.
/// Only the packs' zip directory lists them with a checksum.
fn repair(api: &Api) -> Result<Plan> {
    let latest = api.latest("")?;
    let Some(pkg) = &latest.pkg else {
        bail!("get_latest returned no pkg");
    };
    let mut plan = Plan {
        version: latest.version.clone(),
        verify: true,
        ..Plan::default()
    };
    let source = plan.source(Source::https(&pkg.file_path));
    let packs: Vec<_> = pkg
        .packs
        .iter()
        .map(|pack| Part {
            url: pack.url.clone(),
            size: pack.package_size,
        })
        .collect();
    plan.files = RemoteZip::new(&packs)
        .files()?
        .into_iter()
        .map(|file| {
            File::whole(
                &file.name,
                file.size,
                file.hash(),
                source,
                &url_encode(&file.name),
            )
        })
        .collect();
    Ok(plan)
}

fn update(game: &Game, api: &Api, from: &str) -> Result<Option<Plan>> {
    let latest = api.latest(from)?;
    if latest.version.is_empty() || latest.version == from {
        return Ok(None);
    }
    let Some(patch) = latest.patch.as_ref().filter(|p| !p.patches.is_empty()) else {
        return resources::plan(game, api, &latest).map(Some);
    };
    let mut plan = Plan {
        version: latest.version.clone(),
        again: true,
        ..Plan::default()
    };
    let parts = parts(&mut plan, &patch.patches)?;
    plan.archives.push(Archive {
        id: "patch".to_string(),
        parts,
        password: (!patch.cd_key.is_empty()).then(|| patch.cd_key.clone()),
        into: bundle::STAGING.to_string(),
    });
    Ok(Some(plan))
}

fn parts(plan: &mut Plan, packs: &[PackFile]) -> Result<Vec<File>> {
    packs
        .iter()
        .map(|pack| remote_file(plan, &pack.url, pack.package_size, Hash::None))
        .collect()
}

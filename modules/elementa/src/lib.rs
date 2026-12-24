// based on elleqt's integration: https://github.com/an-anime-team/game-integrations

mod api;
mod launch;
mod lys;
mod showcase;

use std::mem;

use kit::path::join;
use kit::version::{dotversion, first};
use kit::zip::{self, RemoteZip};
use omikuji_module::anyhow::{Context, Result, bail};
use omikuji_module::files::Files;
use omikuji_module::folder;
use omikuji_module::guest::log;
use omikuji_module::packs::Effect;
use omikuji_module::plan::{Archive, Build, File, Hash, Job, Plan, Source};
use omikuji_module::showcase::{Background, News};
use omikuji_module::{Abilities, Game, GameModule, InstallSize, Update, export};

use api::{Api, Chunk, GameData, Manifest};

const SELF_UPDATED: &str = "SilverPalace/Saved/";

struct Elementa;

export!(Elementa);

impl GameModule for Elementa {
    fn install_size(game: &Game, _packs: &[String]) -> Result<InstallSize> {
        let data = Api::of(game)?.game_data("0")?;
        let manifest = data.manifest(false)?;
        let parts = zip_parts(&data, &manifest)?;
        let download_bytes = total(manifest.chunks(false));
        let install_bytes = RemoteZip::new(&parts).unpacked_size().unwrap_or_else(|e| {
            log(&format!("couldn't read the archive's directory: {e:#}"));
            download_bytes
        });
        Ok(InstallSize {
            download_bytes,
            install_bytes,
        })
    }

    fn check_for_update(game: &Game, installed: &str) -> Result<Option<Update>> {
        let data = Api::of(game)?.game_data(installed)?;
        let incremental = match data.update() {
            api::Update::None => return Ok(None),
            api::Update::Incremental => true,
            api::Update::Full => false,
        };
        Ok(Some(Update {
            download_bytes: total(data.manifest(incremental)?.chunks(incremental)),
            can_diff: incremental,
            delta_supported: incremental,
            pre_download: false,
            version: data.version().to_string(),
        }))
    }

    fn plan(game: &Game, job: &Job, _round: u32) -> Result<Option<Plan>> {
        let api = Api::of(game)?;
        match job {
            Job::Install { .. } => install(&api.game_data("0")?).map(Some),
            Job::Update { from, .. } => {
                let data = api.game_data(from)?;
                match data.update() {
                    api::Update::Incremental => delta(&data, from).map(Some),
                    api::Update::None | api::Update::Full => Ok(None),
                }
            }
            Job::Repair { .. } | Job::Import { .. } => repair(&api.game_data("0")?).map(Some),
            Job::AddPack { .. } => Ok(None),
        }
    }

    fn build(_game: &Game, _id: &str, files: &Files) -> Result<()> {
        let packed = files.fetched.first().context("nothing to extract")?;
        let extracted = files.outputs.first().context("nowhere to extract to")?;
        zip::inflate(files.fetched(&packed.path)?, files.output(&extracted.path)?)
    }

    fn abilities(_game: &Game) -> Abilities {
        Abilities {
            import: true,
            repair: true,
            ..Abilities::default()
        }
    }

    fn installed_version(game: &Game) -> Result<Option<String>> {
        first(&[&|| version_txt(game), &dotversion])
    }

    fn launch_params(game: &Game, game_dir: &str) -> Result<Effect> {
        let version = Self::installed_version(game)?.unwrap_or_else(|| "0".to_string());
        let extra = match Api::of(game)?.game_data(&version) {
            Ok(data) => data.persistent_args(),
            Err(e) => {
                log(&format!("no launch params from the server: {e:#}"));
                Vec::new()
            }
        };
        launch::params(game, game_dir, extra)
    }

    fn background(game: &Game, language: &str) -> Result<Option<Background>> {
        showcase::background(game, language)
    }

    fn news(game: &Game, language: &str) -> Result<News> {
        showcase::news(game, language)
    }
}

fn version_txt(game: &Game) -> Result<Option<String>> {
    let path = join(&[&game.data_folder, "Content/Paks/version.txt"]);
    let Some(bytes) = folder::read(&path)? else {
        return Ok(None);
    };
    Ok(String::from_utf8_lossy(&bytes)
        .lines()
        .find_map(|line| line.strip_prefix("version:"))
        .map(|version| version.trim().to_string())
        .filter(|version| !version.is_empty()))
}

fn install(data: &GameData) -> Result<Plan> {
    if data.update() == api::Update::Incremental {
        bail!("the server offered a delta for a fresh install");
    }
    let manifest = data.manifest(false)?;
    let version = first_set(&[&manifest.version, data.version()]);
    archive_plan(data, &manifest, false, version)
}

fn zip_parts(data: &GameData, manifest: &Manifest) -> Result<Vec<zip::Part>> {
    let source = Source::https(data.node()?);
    Ok(manifest
        .chunks(false)
        .iter()
        .map(|chunk| zip::Part {
            url: source.url_for(chunk.name()),
            size: chunk.size,
        })
        .collect())
}

/// The server only has the game as one split zip so each file comes from its byte range in there.
/// The game updates `Saved` on its own and the zip's copy of it gets outdated.
fn repair(data: &GameData) -> Result<Plan> {
    let manifest = data.manifest(false)?;
    let parts = zip_parts(data, &manifest)?;
    let node = data.node()?;
    let mut plan = Plan {
        version: first_set(&[&manifest.version, data.version()]).to_string(),
        verify: true,
        ..Plan::default()
    };
    let source = plan.source(Source::https(node));
    let zip = RemoteZip::new(&parts);
    for (at, entry) in zip.files()?.into_iter().enumerate() {
        if entry.name.starts_with(SELF_UPDATED) {
            continue;
        }
        let chunks = zip.chunks(&entry, |part| {
            part.url[node.len()..].trim_start_matches('/').to_string()
        })?;
        let mut file = File {
            path: entry.name.clone(),
            size: entry.size,
            hash: entry.hash(),
            source,
            chunks,
        };
        if entry.is_stored() {
            plan.files.push(file);
        } else if folder::matches(&file.path, &file.hash)? != Some(true) {
            let id = format!("inflate-{at}");
            let packed = File {
                path: id.clone(),
                size: entry.compressed,
                hash: Hash::None,
                source,
                chunks: mem::take(&mut file.chunks),
            };
            plan.builds.push(Build {
                id,
                fetch: vec![packed],
                originals: Vec::new(),
                makes: vec![file],
            });
        }
    }
    Ok(plan)
}

fn delta(data: &GameData, from: &str) -> Result<Plan> {
    let manifest = data.manifest(true)?;
    if manifest.from_version != from {
        bail!(
            "the delta is for {}, installed is {from}",
            manifest.from_version
        );
    }
    let version = first_set(&[&manifest.to_version, data.version()]);
    let mut plan = archive_plan(data, &manifest, true, version)?;
    plan.delete = manifest
        .deleted
        .iter()
        .map(|entry| entry.file_path.trim_start_matches('/').replace('\\', "/"))
        .filter(|path| !path.is_empty())
        .collect();
    Ok(plan)
}

fn archive_plan(
    data: &GameData,
    manifest: &Manifest,
    incremental: bool,
    version: &str,
) -> Result<Plan> {
    let chunks = manifest.chunks(incremental);
    if chunks.is_empty() {
        bail!("the manifest has no chunks");
    }
    let mut plan = Plan {
        version: version.to_string(),
        ..Plan::default()
    };
    let source = plan.source(Source::https(data.node()?));
    let parts = chunks.iter().map(|chunk| part(chunk, source)).collect();
    plan.archives.push(Archive {
        id: if incremental { "delta" } else { "full" }.to_string(),
        parts,
        password: None,
        into: String::new(),
    });
    Ok(plan)
}

fn part(chunk: &Chunk, source: usize) -> File {
    File::whole(
        &chunk.file_name,
        chunk.size,
        Hash::md5(&chunk.full_md5),
        source,
        chunk.name(),
    )
}

fn total(chunks: &[Chunk]) -> u64 {
    chunks.iter().map(|chunk| chunk.size).sum()
}

fn first_set<'a>(candidates: &[&'a str]) -> &'a str {
    candidates
        .iter()
        .copied()
        .find(|v| !v.is_empty())
        .unwrap_or("0")
}

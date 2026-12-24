use std::iter;

use omikuji_module::anyhow::{Context, Result};
use omikuji_module::plan::{Chunk, File, Hash, Job, Original, PatchSet, PatchedFile, Plan};
use omikuji_module::{Game, normalize_version};

use crate::api::{self, BuildPart, Package, PatchPart, Region};
use crate::blacklist::Blacklist;
use crate::channel;
use crate::proto::{BuildManifest, PatchManifest};

const DIRECTORY: i32 = 64;
const WRITTEN_LAST: &str = "globalgamemanagers";

pub fn plan(game: &Game, job: &Job) -> Result<Option<Plan>> {
    let region = Region::of(game)?;
    let branch = region
        .branch()?
        .with_context(|| format!("no game branch for {}", game.slug))?;
    let main = branch.main.context("no main package info");
    let mut planned = match job {
        Job::Install { packs } | Job::Repair { packs } | Job::Import { packs } => {
            let package = main?;
            let build = region.build(&package)?;
            let parts = iter::once(build.part("game").context("no game in the build")?)
                .chain(packs.iter().filter_map(|pack| build.part(pack)));
            let plan = files(game, package, parts)?;
            Ok(Some(Plan {
                verify: !matches!(job, Job::Install { .. }),
                ..plan
            }))
        }
        Job::AddPack { pack } => {
            let package = main?;
            let build = region.build(&package)?;
            let part = build
                .part(pack)
                .with_context(|| format!("no {pack} in the {} build", package.tag))?;
            files(game, package, iter::once(part)).map(Some)
        }
        Job::Update {
            from,
            packs,
            pre_download,
        } => {
            let package = if *pre_download {
                branch
                    .pre_download
                    .context("no pre-download package info")?
            } else {
                main?
            };
            patches(&region, package, from, packs)
        }
    }?;
    if let Some(plan) = planned.as_mut()
        && !matches!(job, Job::AddPack { .. })
    {
        channel::add(&region, game, job, plan)?;
    }
    Ok(planned)
}

fn files<'a>(
    game: &Game,
    package: Package,
    parts: impl Iterator<Item = &'a BuildPart>,
) -> Result<Plan> {
    let blacklist = match game.config::<api::Config>()?.download_blacklist {
        Some(path) => Blacklist::load(&path)?,
        None => Blacklist::default(),
    };
    let mut plan = Plan {
        version: package.tag,
        ..Plan::default()
    };
    for (source, part) in parts.enumerate() {
        plan.sources.push(part.chunk_download.source());
        let manifest: BuildManifest = part.manifest_download.manifest(&part.manifest)?;
        plan.files.extend(
            manifest
                .files
                .into_iter()
                .filter(|f| f.kind != DIRECTORY && !blacklist.contains(&f.name))
                .map(|f| File {
                    path: f.name,
                    size: f.size,
                    hash: Hash::md5(&f.md5),
                    source,
                    chunks: f
                        .chunks
                        .into_iter()
                        .map(|c| Chunk {
                            name: c.name,
                            offset: c.offset,
                            size: c.unpacked_size,
                            range: None,
                        })
                        .collect(),
                }),
        );
    }
    Ok(plan)
}

fn patches(
    region: &Region,
    package: Package,
    from: &str,
    packs: &[String],
) -> Result<Option<Plan>> {
    let installed = normalize_version(from);
    if installed == normalize_version(&package.tag) {
        return Ok(Some(Plan {
            version: package.tag,
            ..Plan::default()
        }));
    }
    let Some(tag) = package
        .diff_tags
        .iter()
        .find(|tag| normalize_version(tag) == installed)
    else {
        return Ok(None);
    };
    let build = region.patch_build(&package)?;
    let parts = iter::once(build.part("game").context("no game in the patch build")?).chain(
        packs
            .iter()
            .filter_map(|pack| build.part(pack))
            .filter(|part| part.stats.contains_key(tag)),
    );

    let mut plan = Plan {
        version: package.tag.clone(),
        ..Plan::default()
    };
    for (source, part) in parts.enumerate() {
        plan.sources.push(part.diff_download.source());
        plan.patches.push(patch_set(part, source, tag)?);
    }
    Ok(Some(plan))
}

fn patch_set(part: &PatchPart, source: usize, tag: &str) -> Result<PatchSet> {
    let mut manifest: PatchManifest = part.manifest_download.manifest(&part.manifest)?;
    Ok(PatchSet {
        name: part.matching_field.clone(),
        source,
        delete: manifest
            .unused
            .remove(tag)
            .into_iter()
            .flat_map(|unused| unused.files)
            .map(|file| file.name)
            .collect(),
        files: manifest
            .files
            .into_iter()
            .filter_map(|mut file| {
                let patch = file.patches.remove(tag)?;
                Some(PatchedFile {
                    last: file.name.ends_with(WRITTEN_LAST),
                    path: file.name,
                    size: file.size,
                    hash: Hash::md5(&file.md5),
                    patch: patch.name,
                    patch_offset: patch.offset,
                    patch_size: patch.size,
                    original: (!patch.original_name.is_empty()).then_some(Original {
                        path: patch.original_name,
                        size: patch.original_size,
                        hash: Hash::md5(&patch.original_md5),
                    }),
                })
            })
            .collect(),
    })
}

use kit::path::join;
use omikuji_module::Game;
use omikuji_module::anyhow::{Result, bail};
use omikuji_module::folder;
use omikuji_module::guest::log;
use omikuji_module::plan::{Hash, Original, PatchSet, PatchedFile, Plan, Source};

use crate::api::{self, Api, Latest, PatchEntry};

enum Outcome {
    Current,
    Patch(Box<PatchedFile>),
    Lazy,
    Unpatchable,
}

pub fn plan(game: &Game, api: &Api, latest: &Latest) -> Result<Plan> {
    let Some(rand) = latest.rand_str() else {
        bail!("no patch bundle and no resource index, a full reinstall is needed");
    };
    let resources = api.resources(&major_minor(&latest.version), &latest.version, rand)?;
    let roots = roots(&game.data_folder);
    let mut plan = Plan {
        version: latest.version.clone(),
        ..Plan::default()
    };
    let (mut total, mut lazy, mut unpatchable) = (0, 0, 0);
    for (index, resource) in resources.iter().enumerate() {
        let manifest = match api::resource_patch(resource) {
            Ok(manifest) => manifest,
            Err(e) => {
                log(&format!("skipping resource {}: {e:#}", resource.path));
                continue;
            }
        };
        let mut files = Vec::new();
        for entry in &manifest.files {
            total += 1;
            match outcome(&roots, entry)? {
                Outcome::Current => {}
                Outcome::Patch(file) => files.push(*file),
                Outcome::Lazy => lazy += 1,
                Outcome::Unpatchable => unpatchable += 1,
            }
        }
        let source = plan.source(Source::https(join(&[&resource.path, "Patch"])));
        plan.patches.push(PatchSet {
            name: format!("resource-{index}"),
            source,
            files,
            delete: Vec::new(),
        });
    }
    log(&format!(
        "resource patches: {total} files, {lazy} not on disk, {unpatchable} unpatchable"
    ));
    if unpatchable > 0 {
        bail!("{unpatchable} file(s) have no usable base, a full reinstall is needed");
    }
    if lazy == total {
        bail!("no resource patch applies to this install, a full reinstall is needed");
    }
    Ok(plan)
}

fn outcome(roots: &[String], entry: &PatchEntry) -> Result<Outcome> {
    if entry.diff_type != 1 {
        return Ok(Outcome::Unpatchable);
    }
    if found(roots, &entry.name, &entry.md5)?.is_some() {
        return Ok(Outcome::Current);
    }
    for variant in &entry.patch {
        let Some(root) = found(roots, &variant.base_file, &variant.base_md5)? else {
            continue;
        };
        let base = join(&[root, &variant.base_file]);
        let size = folder::size(&base)?.unwrap_or(variant.base_size);
        return Ok(Outcome::Patch(Box::new(PatchedFile {
            path: join(&[root, &entry.name]),
            size: entry.size,
            hash: Hash::md5(&entry.md5),
            patch: variant.blob.clone(),
            patch_offset: 0,
            patch_size: variant.patch_size,
            original: Some(Original {
                path: base,
                size,
                hash: Hash::md5(&variant.base_md5),
            }),
            last: false,
        })));
    }
    let names = entry.patch.iter().map(|v| v.base_file.as_str());
    for name in names.chain([entry.name.as_str()]) {
        if anywhere(roots, name)? {
            return Ok(Outcome::Unpatchable);
        }
    }
    Ok(Outcome::Lazy)
}

fn found<'a>(roots: &'a [String], name: &str, md5: &str) -> Result<Option<&'a str>> {
    let hash = Hash::md5(md5);
    for root in roots {
        if folder::matches(&join(&[root, name]), &hash)? == Some(true) {
            return Ok(Some(root));
        }
    }
    Ok(None)
}

fn anywhere(roots: &[String], name: &str) -> Result<bool> {
    for root in roots {
        if folder::size(&join(&[root, name]))?.is_some() {
            return Ok(true);
        }
    }
    Ok(false)
}

fn roots(data: &str) -> Vec<String> {
    let under = |sub: &str| join(&[data, sub]);
    vec![
        under("Persistent/VFS"),
        String::new(),
        data.to_string(),
        under("StreamingAssets"),
        under("StreamingAssets/aa"),
        under("StreamingAssets/aa/StandaloneWindows64"),
    ]
}

fn major_minor(version: &str) -> String {
    let mut parts = version.split('.');
    match (parts.next(), parts.next()) {
        (Some(major), Some(minor)) => format!("{major}.{minor}"),
        _ => version.to_string(),
    }
}

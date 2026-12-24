use kit::path::join;
use omikuji_module::anyhow::{Context, Result};
use omikuji_module::folder;
use omikuji_module::plan::{Hash, Move, Original, PatchSet, PatchedFile, Plan, Source};

use crate::api::{PatchEntry, PatchManifest};

pub const STAGING: &str = ".omikuji-patch";
const MANIFEST: &str = "patch.json";
const DELETE_LIST: &str = "delete_files.txt";
const VFS: &str = "vfs_files";

pub fn apply(version: String) -> Result<Option<Plan>> {
    let mut plan = Plan {
        version,
        delete: vec![STAGING.to_string()],
        ..Plan::default()
    };
    let Some(raw) = folder::read(&join(&[STAGING, MANIFEST]))? else {
        return Ok(Some(plan));
    };
    let manifest: PatchManifest =
        serde_json::from_slice(&raw).context("the bundle's patch.json is malformed")?;

    let blobs = plan.source(Source::local(join(&[STAGING, VFS, "vfs_patch"])));
    let mut files = Vec::new();
    for entry in manifest
        .files
        .iter()
        .filter(|entry| !entry.patch.is_empty())
    {
        files.extend(patched(&manifest.vfs_base_path, entry)?);
    }
    plan.patches.push(PatchSet {
        name: "bundle".to_string(),
        source: blobs,
        files,
        delete: obsolete()?,
    });

    plan.moves.push(Move {
        from: join(&[STAGING, VFS, "files"]),
        to: String::new(),
    });
    let leftovers = [VFS, MANIFEST, DELETE_LIST];
    for entry in folder::list(STAGING)?.into_iter().flatten() {
        if !leftovers.contains(&entry.name.as_str()) {
            plan.moves.push(Move {
                from: join(&[STAGING, &entry.name]),
                to: entry.name,
            });
        }
    }
    Ok(Some(plan))
}

fn patched(vfs_base: &str, entry: &PatchEntry) -> Result<Option<PatchedFile>> {
    for variant in &entry.patch {
        let base = join(&[vfs_base, &variant.base_file]);
        let Some(size) = folder::size(&base)? else {
            continue;
        };
        if variant.base_size != 0 && variant.base_size != size {
            continue;
        }
        return Ok(Some(PatchedFile {
            path: join(&[vfs_base, &entry.name]),
            size: entry.size,
            hash: Hash::md5(&entry.md5),
            patch: variant.blob.clone(),
            patch_offset: 0,
            patch_size: variant.patch_size,
            original: Some(Original {
                path: base,
                size,
                hash: Hash::None,
            }),
            last: false,
        }));
    }
    Ok(None)
}

fn obsolete() -> Result<Vec<String>> {
    let Some(raw) = folder::read(&join(&[STAGING, DELETE_LIST]))? else {
        return Ok(Vec::new());
    };
    Ok(String::from_utf8_lossy(&raw)
        .lines()
        .map(|line| line.trim().replace('\\', "/"))
        .filter(|rel| !rel.is_empty() && !rel.starts_with('/'))
        .filter(|rel| !rel.split('/').any(|part| part == ".."))
        .collect())
}

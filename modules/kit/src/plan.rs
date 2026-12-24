use std::collections::HashMap;

use omikuji_module::anyhow::{Context, Result};
use omikuji_module::folder;
use omikuji_module::plan::{File, Hash, Plan, Source};

/// The total size of the files that are missing from the game folder or have another size there.
/// Each folder is listed once however many files it holds.
pub fn size_mismatch_bytes(files: &[File]) -> Result<u64> {
    let mut folders: HashMap<&str, HashMap<String, u64>> = HashMap::new();
    let mut total = 0;
    for file in files {
        let (dir, name) = file.path.rsplit_once('/').unwrap_or(("", &file.path));
        if !folders.contains_key(dir) {
            let sizes = folder::list(dir)?
                .unwrap_or_default()
                .into_iter()
                .filter(|entry| !entry.dir)
                .map(|entry| (entry.name, entry.size))
                .collect();
            folders.insert(dir, sizes);
        }
        if folders[dir].get(name) != Some(&file.size) {
            total += file.size;
        }
    }
    Ok(total)
}

/// A [`File`] for a whole file at `url`.
/// The part before the last `/` becomes a source of the plan and the name after it becomes the file's path without its query.
pub fn remote_file(plan: &mut Plan, url: &str, size: u64, hash: Hash) -> Result<File> {
    let (base, tail) = url
        .rsplit_once('/')
        .with_context(|| format!("no file name in {url}"))?;
    let name = tail.split(['?', '#']).next().unwrap_or(tail);
    let source = plan.source(Source::https(base));
    Ok(File::whole(name, size, hash, source, tail))
}

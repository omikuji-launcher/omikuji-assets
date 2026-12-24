use std::iter;

use kit::path::join;
use omikuji_module::Game;
use omikuji_module::anyhow::{Result, bail};
use omikuji_module::files::FileRef;
use omikuji_module::guest::log;
use omikuji_module::plan::{Build, File, Hash, Job, Plan, Source};

use crate::api::{FileList, Index, Pack, Patch, Resource};

pub fn plan(game: &Game, job: &Job) -> Result<Option<Plan>> {
    let upcoming = matches!(
        job,
        Job::Update {
            pre_download: true,
            ..
        }
    );
    let (config, index) = if upcoming {
        Index::upcoming(game)?
    } else {
        Index::load(game)?
    };
    let base = index.base_id()?.clone();
    let mut plan = Planner {
        plan: Plan {
            version: index.base()?.version.clone(),
            ..Plan::default()
        },
        index: &index,
    };
    match job {
        Job::AddPack { pack } => plan.full(index.pack(pack)?)?,
        Job::Install { packs } => {
            for id in iter::once(base).chain(config.picked(packs)?) {
                plan.full(index.pack(&id)?)?;
            }
        }
        Job::Repair { packs } | Job::Import { packs } => {
            plan.plan.verify = true;
            for id in iter::once(&base).chain(packs) {
                plan.full(index.pack(id)?)?;
            }
        }
        Job::Update { from, packs, .. } => {
            plan.plan.verify = true;
            for id in iter::once(&base).chain(packs) {
                plan.update(id, index.pack(id)?, from)?;
            }
        }
    }
    Ok(Some(plan.plan))
}

struct Planner<'a> {
    plan: Plan,
    index: &'a Index,
}

impl Planner<'_> {
    fn source(&mut self, folder: &str) -> usize {
        self.plan
            .source(Source::https(join(&[&self.index.cdn, folder])))
    }

    fn file(&mut self, resource: &Resource, folder: &str) -> File {
        let folder = if resource.from_folder.is_empty() {
            folder
        } else {
            &resource.from_folder
        };
        let source = self.source(folder);
        let name = resource.dest.trim_start_matches(['/', '\\']);
        File::whole(
            &resource.dest,
            resource.size,
            Hash::md5(&resource.md5),
            source,
            &name.replace(' ', "%20"),
        )
    }

    fn full(&mut self, pack: &Pack) -> Result<()> {
        let list = self.index.files(pack)?;
        if list.resource.is_empty() {
            bail!("indexFile returned zero resources");
        }
        for resource in &list.resource {
            let file = self.file(resource, &pack.base_url);
            self.plan.files.push(file);
        }
        self.plan.delete.extend(list.delete_files);
        Ok(())
    }

    fn update(&mut self, id: &str, pack: &Pack, from: &str) -> Result<()> {
        let Some(patch) = pack.patch_from(from) else {
            return self.full(pack);
        };
        let list = match self.index.patch_files(patch) {
            Ok(list) => list,
            Err(e) => {
                log(&format!(
                    "no patch list for {id}, downloading it in full: {e:#}"
                ));
                return self.full(pack);
            }
        };
        if !list.zip_infos.is_empty() || !list.patch_infos.is_empty() {
            log(&format!("{id} patches with zips, downloading it in full"));
            self.plan.delete.extend(list.delete_files);
            return self.full(pack);
        }
        self.patched(id, pack, patch, list);
        Ok(())
    }

    fn patched(&mut self, id: &str, pack: &Pack, patch: &Patch, list: FileList) {
        for resource in &list.resource {
            let file = self.file(resource, &patch.base_url);
            let Some(at) = list
                .group_infos
                .iter()
                .position(|g| g.dest == resource.dest)
            else {
                self.plan.files.push(file);
                continue;
            };
            let group = &list.group_infos[at];
            let originals = group.src_files.iter().map(|f| FileRef {
                path: f.dest.clone(),
                size: f.size,
            });
            let build = Build {
                id: format!("{id}-{at}"),
                fetch: vec![file],
                originals: originals.collect(),
                makes: group
                    .dst_files
                    .iter()
                    .map(|f| self.file(f, &pack.base_url))
                    .collect(),
            };
            self.plan.builds.push(build);
        }
        self.plan.delete.extend(list.delete_files);
    }
}

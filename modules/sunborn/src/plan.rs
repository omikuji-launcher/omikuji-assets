//! Every job takes three rounds.
//! The first one downloads and unpacks each pack into a folder of its own.
//! The second one notes which files came out of which pack.
//! The last one moves them in place and writes the tables the game finds them with.

use std::collections::HashSet;
use std::io::{Read, Write};

use kit::crypto::md5_hex;
use kit::path::join;
use kit::zip::Part;
use omikuji_module::Game;
use omikuji_module::anyhow::{Context, Result, bail};
use omikuji_module::files::{FileRef, Files};
use omikuji_module::folder;
use omikuji_module::plan::{Archive, Build, File, Hash, Job, Move, Plan, Source, TextFile};

use crate::api::{Config, Release, Resource, Resources};
use crate::gff;
use crate::local::{GameConfig, Index, Local, data_path, files_under};
use crate::voices;

const STAGING: &str = ".omikuji-packs";
const UNPACKED: &str = "unpacked";
const INDEX: &str = "index.json";

pub struct Work<'a> {
    game: &'a Game,
    config: Config,
    release: Release,
    resources: Resources,
    local: Local,
    voices: Vec<String>,
}

pub fn plan(game: &Game, job: &Job, round: u32) -> Result<Option<Plan>> {
    let config = Config::of(game)?;
    let voices = match job {
        Job::Update {
            pre_download: true, ..
        } => return Ok(None),
        Job::Install { packs }
        | Job::Update { packs, .. }
        | Job::Import { packs }
        | Job::Repair { packs } => packs.clone(),
        Job::AddPack { pack } => {
            let mut voices = voices::installed(game, &config)?;
            voices.push(pack.clone());
            voices
        }
    };
    let work = Work::new(game, config, voices)?;
    let mut plan = match round {
        0 => work.download(job)?,
        1 => work.note()?,
        _ => work.settle()?,
    };
    plan.version = work.release.version;
    plan.again = round < 2;
    Ok(Some(plan))
}

impl<'a> Work<'a> {
    pub fn new(game: &'a Game, config: Config, voices: Vec<String>) -> Result<Self> {
        let release = config.release()?;
        Ok(Self {
            resources: release.resources()?.with_voices(&config, &voices),
            local: Local::read(game)?,
            game,
            config,
            release,
            voices,
        })
    }

    fn client_is_current(&self) -> Result<bool> {
        let installed = GameConfig::read(self.game)?;
        Ok(
            installed.get("ClientVersion") == Some(&self.release.version)
                && folder::size(&self.game.exe)?.is_some(),
        )
    }

    pub fn update_bytes(&self) -> Result<u64> {
        let client = if self.client_is_current()? {
            0
        } else {
            Part::whole(&self.release.client_zip())?.size
        };
        let missing = self.resources.files.iter().filter(|f| !self.local.has(f));
        Ok(client + missing.map(|file| file.size).sum::<u64>())
    }

    fn download(&self, job: &Job) -> Result<Plan> {
        let mut plan = Plan {
            verify: !matches!(job, Job::Install { .. }),
            ..Plan::default()
        };
        let (whole_client, every_file) = match job {
            Job::Install { .. } | Job::Repair { .. } => (true, true),
            Job::Import { .. } => (!self.client_is_current()?, true),
            Job::Update { .. } => (!self.client_is_current()?, false),
            Job::AddPack { .. } => (false, false),
        };
        if whole_client {
            let client = self.client(&mut plan)?;
            plan.archives.push(client);
        }
        for file in &self.resources.files {
            if self.local.has(file) && (file.is_pack() || !every_file) {
                continue;
            }
            let source = plan.source(Source::https(self.release.resource_url(&file.folder)));
            let download =
                |path: &str| File::whole(path, file.size, Hash::md5(&file.md5), source, &file.name);
            if file.is_pack() {
                plan.archives.push(Archive {
                    id: file.md5.clone(),
                    parts: vec![download(&file.name)],
                    password: None,
                    into: unpacked_dir(file),
                });
            } else {
                plan.files
                    .push(download(&join(&[&self.local.dir, &file.name])));
            }
        }
        Ok(plan)
    }

    fn client(&self, plan: &mut Plan) -> Result<Archive> {
        let url = self.release.client_zip();
        let size = Part::whole(&url)?.size;
        let (base, name) = url.rsplit_once('/').context("the client has no url")?;
        let source = plan.source(Source::https(base));
        Ok(Archive {
            id: format!("client-{}", self.release.version),
            parts: vec![File::whole(name, size, Hash::None, source, name)],
            password: None,
            into: String::new(),
        })
    }

    fn note(&self) -> Result<Plan> {
        let noted = noted_index()?.unwrap_or_default();
        let mut index = Index::default();
        for file in &self.resources.files {
            if file.is_pack() {
                let paths = self.unpacked_paths(file, &noted)?;
                index.unpacked.insert(file.key.clone(), paths);
                index.packs.insert(file.key.clone(), file.md5.clone());
            } else {
                index.files.insert(file.key.clone(), file.md5.clone());
            }
        }
        Ok(Plan {
            writes: vec![TextFile {
                path: join(&[STAGING, INDEX]),
                text: serde_json::to_string(&index)?,
            }],
            ..Plan::default()
        })
    }

    fn unpacked_paths(&self, file: &Resource, noted: &Index) -> Result<String> {
        let known = if self.local.has(file) {
            Some(&self.local.index)
        } else {
            Some(noted).filter(|index| index.packs.get(&file.key) == Some(&file.md5))
        };
        if let Some(paths) = known.and_then(|index| index.unpacked.get(&file.key)) {
            return Ok(paths.clone());
        }
        let paths = files_under(&unpacked_dir(file), "")?;
        if paths.is_empty() {
            bail!("nothing came out of {}", file.name);
        }
        Ok(paths.join("\n"))
    }

    fn settle(&self) -> Result<Plan> {
        let index = noted_index()?.context("the list of unpacked files is gone")?;
        let mut plan = Plan::default();
        let source = plan.source(Source::https(self.release.resource_url("")));
        let mut makes = Vec::new();
        for (name, table) in index.tables() {
            let bytes = gff::encode(table)?;
            makes.push(File {
                path: join(&[&self.local.dir, name]),
                size: bytes.len() as u64,
                hash: Hash::Md5(md5_hex(&bytes)),
                source,
                chunks: Vec::new(),
            });
        }
        let noted = join(&[STAGING, INDEX]);
        plan.builds.push(Build {
            id: "index".to_string(),
            fetch: Vec::new(),
            originals: vec![FileRef {
                size: folder::size(&noted)?.unwrap_or_default(),
                path: noted,
            }],
            makes,
        });

        let unpacked = join(&[STAGING, UNPACKED]);
        for pack in folder::list(&unpacked)?.into_iter().flatten() {
            plan.moves.push(Move {
                from: join(&[&unpacked, &pack.name]),
                to: self.local.dir.clone(),
            });
        }
        plan.delete = self.obsolete(&index);
        plan.delete.push(STAGING.to_string());
        plan.writes = self.settings()?;
        Ok(plan)
    }

    fn obsolete(&self, index: &Index) -> Vec<String> {
        let old = &self.local.index;
        let names: HashSet<&str> = self
            .resources
            .files
            .iter()
            .map(|file| file.name.as_str())
            .collect();
        let kept: HashSet<&str> = index.unpacked_paths().collect();
        let files = old
            .files
            .keys()
            .filter_map(|key| key.rsplit('/').next())
            .filter(|name| !names.contains(name));
        let unpacked = old.unpacked_paths().filter(|path| !kept.contains(path));
        files
            .chain(unpacked)
            .map(|path| join(&[&self.local.dir, path]))
            .collect()
    }

    fn settings(&self) -> Result<Vec<TextFile>> {
        let picked: Vec<u32> = self
            .config
            .voices
            .iter()
            .filter(|voice| self.voices.contains(&voice.id))
            .map(|voice| voice.game_key)
            .collect();
        let voice_mask: u32 = picked.iter().map(|key| 1 << key).sum();
        let mut saved = GameConfig::read(self.game)?;
        saved.set("ClientVersion", &self.release.version);
        saved.set("ClientSize", Part::whole(&self.release.client_zip())?.size);
        saved.set("CacheResVersion", self.release.saved_resource_version());
        saved.set("DownloadedVoicePackKey", voice_mask);
        if saved.get("AvgVoiceKey").is_none()
            && let Some(voice) = picked.first()
        {
            saved.set("AvgVoiceKey", voice);
        }
        let file = |path, text: &str| TextFile {
            path,
            text: text.to_string(),
        };
        Ok(vec![
            file(GameConfig::path(self.game), &saved.text()),
            file(data_path(self.game, "cl.bin"), &self.config.channel),
            file(data_path(self.game, "Version_D.txt"), &self.resources.list),
        ])
    }
}

pub fn build(files: &Files) -> Result<()> {
    let mut noted = Vec::new();
    files
        .original(&join(&[STAGING, INDEX]))?
        .read_to_end(&mut noted)?;
    let index: Index = serde_json::from_slice(&noted)?;
    for (name, table) in index.tables() {
        let output = files
            .outputs
            .iter()
            .find(|output| output.path.ends_with(name))
            .with_context(|| format!("{name} is not planned"))?;
        files
            .output(&output.path)?
            .write_all(&gff::encode(table)?)?;
    }
    Ok(())
}

fn unpacked_dir(file: &Resource) -> String {
    join(&[STAGING, UNPACKED, &file.md5])
}

fn noted_index() -> Result<Option<Index>> {
    folder::read(&join(&[STAGING, INDEX]))?
        .map(|raw| serde_json::from_slice(&raw).context("the list of unpacked files is damaged"))
        .transpose()
}

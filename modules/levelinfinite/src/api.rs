use omikuji_module::Game;
use omikuji_module::anyhow::{Context, Result, bail};
use omikuji_module::folder;
use omikuji_module::http::Request;
use omikuji_module::plan::{File, Plan, TextFile};
use serde::de::{DeserializeOwned, Error};
use serde::{Deserialize, Deserializer};
use serde_json::json;

use crate::manifest::{self, Entry};

const VERSIONS: &str = "https://www.jupiterlauncher.com/api/v1/fleet.repo.game.RepoSVC/GetVersion";
const REFERER: &str = "https://www.jupiterlauncher.com/";
const VERSION_FILE: &str = ".omikuji-version";
const GAME_FILES: &str = "Game";
pub const LAUNCHER_FOLDER: &str = "Launcher";

#[derive(Deserialize)]
pub struct Config {
    pub repo_id: u32,
    pub sail_id: u32,
    pub resources: String,
    pub art: Art,
    pub news: Feeds,
}

#[derive(Deserialize)]
pub struct Art {
    pub image: String,
    pub video: Option<String>,
}

#[derive(Deserialize)]
pub struct Feeds {
    pub game_id: String,
    pub area_id: String,
    pub banners: Feed,
    pub tabs: Vec<Feed>,
    pub sites: Vec<Site>,
}

#[derive(Deserialize)]
pub struct Feed {
    #[serde(default)]
    pub title: String,
    pub primary: u32,
    pub secondary: u32,
}

#[derive(Deserialize)]
pub struct Site {
    pub language: String,
    pub article: String,
}

#[derive(Deserialize)]
struct Answer {
    result: Status,
    version_info: Option<Release>,
    launcher_version_info: Option<Release>,
}

#[derive(Deserialize)]
struct Status {
    error_code: i64,
    error_message: String,
}

#[derive(Deserialize)]
struct Release {
    version_id: String,
    version_name: String,
    #[serde(rename = "cos_repo_files", deserialize_with = "json_text")]
    repositories: Vec<Repository>,
    #[serde(rename = "cos_access_info", deserialize_with = "json_text")]
    access: Vec<Access>,
}

#[derive(Deserialize)]
struct Repository {
    repository_id: u64,
    repository_type: String,
    cdn_root: String,
    manifest_files: Vec<ManifestFile>,
}

#[derive(Deserialize)]
struct ManifestFile {
    file_url: String,
}

#[derive(Deserialize)]
struct Access {
    repository_id: u64,
    #[serde(rename = "manifest_encrytion_key")]
    manifest_key: String,
}

pub struct Latest {
    game: Release,
    launcher: Release,
}

/// The versions of a finished install.
#[derive(PartialEq)]
pub struct Installed {
    pub version: String,
    pub version_id: String,
    pub launcher_id: String,
}

impl Config {
    pub fn of(game: &Game) -> Result<Self> {
        game.config()
    }

    pub fn latest(&self) -> Result<Latest> {
        let question = json!({
            "game_id": self.repo_id,
            "branch_id": 1,
            "version_id": "0",
            "channel_id": 1,
            "need_launcher": 1,
        });
        let answer: Answer = Request::post(VERSIONS)
            .header("Content-Type", "application/json")
            .header("Referer", REFERER)
            .body(question.to_string())
            .send()?
            .check()?
            .json()?;
        let Status {
            error_code,
            error_message,
        } = answer.result;
        if error_code != 0 {
            bail!("the version api answered {error_code}: {error_message}");
        }
        Ok(Latest {
            game: answer.version_info.context("no game version")?,
            launcher: answer
                .launcher_version_info
                .context("no launcher version")?,
        })
    }
}

impl Latest {
    pub fn installed(&self) -> Installed {
        let name = &self.game.version_name;
        Installed {
            version: name.rsplit('_').next().unwrap_or(name).to_string(),
            version_id: self.game.version_id.clone(),
            launcher_id: self.launcher.version_id.clone(),
        }
    }

    pub fn entries(&self) -> Result<Vec<Entry>> {
        let mut entries = self.game.entries("")?;
        entries.extend(self.launcher.entries(LAUNCHER_FOLDER)?);
        Ok(entries)
    }

    pub fn files(&self, plan: &mut Plan) -> Result<Vec<File>> {
        let entries = self.entries()?.into_iter();
        Ok(entries.map(|entry| entry.into_file(plan)).collect())
    }
}

impl Release {
    fn entries(&self, folder: &str) -> Result<Vec<Entry>> {
        let mut entries = Vec::new();
        for repository in &self.repositories {
            if repository.repository_type != GAME_FILES {
                continue;
            }
            let id = repository.repository_id;
            let key = self
                .access
                .iter()
                .find(|access| access.repository_id == id)
                .map(|access| &access.manifest_key)
                .with_context(|| format!("no key for repository {id}"))?;
            for file in &repository.manifest_files {
                let url = format!("{}{}", repository.cdn_root, file.file_url);
                let packed = Request::get(url).send()?.check()?.body;
                entries.extend(manifest::read(&packed, key, &repository.cdn_root, folder)?);
            }
        }
        Ok(entries)
    }
}

impl Installed {
    pub fn read() -> Result<Option<Self>> {
        let Some(bytes) = folder::read(VERSION_FILE)? else {
            return Ok(None);
        };
        let text = String::from_utf8_lossy(&bytes);
        let mut lines = text.lines().map(str::to_string);
        Ok((|| {
            Some(Self {
                version: lines.next()?,
                version_id: lines.next()?,
                launcher_id: lines.next()?,
            })
        })())
    }

    pub fn file(&self) -> TextFile {
        TextFile {
            path: VERSION_FILE.to_string(),
            text: [&*self.version, &self.version_id, &self.launcher_id].join("\n"),
        }
    }
}

fn json_text<'de, D: Deserializer<'de>, T: DeserializeOwned>(d: D) -> Result<T, D::Error> {
    serde_json::from_str(&String::deserialize(d)?).map_err(D::Error::custom)
}

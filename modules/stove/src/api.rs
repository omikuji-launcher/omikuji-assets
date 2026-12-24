use kit::path::join;
use omikuji_module::Game;
use omikuji_module::anyhow::{Context, Result, bail};
use omikuji_module::folder;
use omikuji_module::http::Request;
use omikuji_module::plan::{File, Hash};
use serde::Deserialize;

pub const VERSION_FILE: &str = ".omikuji-version";
const GZIP: &str = "gz";

#[derive(Deserialize)]
pub struct Config {
    pub game_id: String,
    cdn: String,
    known_version: u32,
    #[serde(default)]
    pub exe_args: Vec<String>,
    pub art: Art,
    pub community: String,
    pub channels: Vec<Channel>,
}

#[derive(Deserialize)]
pub struct Art {
    pub image: String,
    pub video: Option<String>,
}

#[derive(Deserialize)]
pub struct Channel {
    pub language: String,
    pub key: String,
    pub events: u32,
    pub updates: u32,
    pub notices: u32,
}

#[derive(Deserialize)]
struct Listing {
    version_no: u32,
    startpos: String,
    files: Vec<String>,
}

pub struct Release {
    pub version: u32,
    pub files: Vec<Packed>,
    pub removed: Vec<String>,
}

pub struct Packed {
    pub path: String,
    pub build: u32,
    pub name: String,
    pub size: u64,
    pub packed_size: u64,
    md5: String,
    packed_md5: String,
}

impl Config {
    pub fn of(game: &Game) -> Result<Self> {
        game.config()
    }

    pub fn base_url(&self) -> String {
        format!("{}/game/dpms_{}", self.cdn, self.game_id)
    }

    /// Only a signed in client can ask which version is live, so this takes the newest one on the cdn.
    pub fn latest(&self, installed: Option<u32>) -> Result<Release> {
        let known = self.known_version.max(installed.unwrap_or_default());
        let mut latest = self
            .listing(known)?
            .with_context(|| format!("version {known} is not on the cdn"))?;
        while let Some(next) = self.listing(latest.version_no + 1)? {
            latest = next;
        }
        latest.release()
    }

    fn listing(&self, version: u32) -> Result<Option<Listing>> {
        let url = format!("{}/{}_{version}.json", self.base_url(), self.game_id);
        let response = Request::get(url).send()?;
        if matches!(response.status, 403 | 404) {
            return Ok(None);
        }
        response.check()?.json().map(Some)
    }
}

impl Listing {
    fn release(self) -> Result<Release> {
        let start = self.startpos.parse().context("bad start version")?;
        let mut release = Release {
            version: self.version_no,
            files: Vec::new(),
            removed: Vec::new(),
        };
        for row in &self.files {
            let fields: Vec<_> = row.split('|').map(str::trim).collect();
            match fields[..] {
                [
                    _,
                    "F",
                    path,
                    build,
                    chunk,
                    GZIP,
                    size,
                    packed_size,
                    md5,
                    packed_md5,
                    ..,
                ] => {
                    let build = number(build, row)?;
                    release.files.push(Packed {
                        path: join(&[path]),
                        build,
                        name: remote_name(start, build, chunk),
                        size: number(size, row)?,
                        packed_size: number(packed_size, row)?,
                        md5: md5.to_string(),
                        packed_md5: packed_md5.to_string(),
                    });
                }
                [_, "R", path, ..] => release.removed.push(join(&[path])),
                [_, "D" | "G", ..] => {}
                _ => bail!("can't read this row of the file list: {row}"),
            }
        }
        Ok(release)
    }
}

impl Packed {
    pub fn hash(&self) -> Hash {
        Hash::md5(&self.md5)
    }

    pub fn download(&self, source: usize) -> File {
        File::whole(
            &self.name,
            self.packed_size,
            Hash::md5(&self.packed_md5),
            source,
            &self.name,
        )
    }

    pub fn unpacked(&self, source: usize) -> File {
        File {
            path: self.path.clone(),
            size: self.size,
            hash: self.hash(),
            source,
            chunks: Vec::new(),
        }
    }
}

pub fn installed_version() -> Result<Option<u32>> {
    let Some(bytes) = folder::read(VERSION_FILE)? else {
        return Ok(None);
    };
    Ok(String::from_utf8_lossy(&bytes).trim().parse().ok())
}

fn remote_name(start: u32, build: u32, chunk: &str) -> String {
    if start > build {
        format!("v{start}/{build}_{chunk}.gz")
    } else {
        format!("v{build}/{chunk}.gz")
    }
}

fn number<T: std::str::FromStr>(field: &str, row: &str) -> Result<T> {
    field
        .parse()
        .ok()
        .with_context(|| format!("bad number in this row of the file list: {row}"))
}

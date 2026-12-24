use std::collections::HashSet;

use kit::crypto::md5_hex;
use kit::de;
use kit::path::join;
use omikuji_module::anyhow::{Context, Result, bail};
use omikuji_module::http::Request;
use omikuji_module::{Game, unix_time};
use serde::Deserialize;
use serde::de::DeserializeOwned;

const LAUNCHER_VERSION: &str = "1.8.1";

#[derive(Deserialize)]
pub struct Api {
    api_url: String,
    cdn_url: String,
    game_tag: String,
    salt: String,
    #[serde(default)]
    product: String,
}

#[derive(Deserialize)]
pub struct Latest {
    #[serde(rename = "game_latest_version")]
    pub version: String,
    #[serde(rename = "game_latest_file_path")]
    file_path: String,
    #[serde(rename = "game_start_params", default)]
    pub start_params: Vec<String>,
}

pub struct Index {
    pub base_url: String,
    pub files: Vec<IndexFile>,
}

#[derive(Deserialize)]
pub struct IndexFile {
    pub path: String,
    #[serde(deserialize_with = "de::number")]
    pub size: u64,
    #[serde(rename = "hash", deserialize_with = "de::number")]
    pub crc64: u64,
}

#[derive(Deserialize)]
struct Envelope<T> {
    code: i64,
    data: Option<T>,
}

#[derive(Deserialize)]
struct Located {
    url: String,
}

#[derive(Deserialize)]
struct RawIndex {
    source: String,
    file: Vec<IndexFile>,
}

#[derive(Deserialize)]
struct BaseConfig {
    #[serde(rename = "launcher_background_img", default)]
    background: String,
}

#[derive(Deserialize)]
pub struct Operations {
    #[serde(rename = "operations_banner_list")]
    pub banners: Option<Vec<BannerItem>>,
    #[serde(rename = "news_list")]
    pub site_news: Option<SiteNews>,
    #[serde(rename = "notice_list")]
    pub notices: Option<Vec<NoticeGroup>>,
}

#[derive(Deserialize)]
pub struct BannerItem {
    pub banner_img: String,
    pub jump_url: String,
    start_at: u64,
    end_at: u64,
}

#[derive(Deserialize)]
pub struct SiteNews {
    pub data: Option<SiteGroups>,
}

#[derive(Deserialize)]
pub struct SiteGroups {
    pub news: Vec<SiteGroup>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteGroup {
    pub type_label: String,
    pub rows: Vec<SiteRow>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteRow {
    pub title: String,
    pub link: String,
    pub publish_time: u64,
}

#[derive(Deserialize)]
pub struct NoticeGroup {
    pub notice_type: String,
    pub notice_detail_list: Vec<Notice>,
}

#[derive(Deserialize)]
pub struct Notice {
    pub notice_title: String,
    pub notice_time: String,
    pub jump_url: String,
}

impl BannerItem {
    pub fn is_running(&self) -> bool {
        let now = unix_time();
        self.start_at <= now && (self.end_at == 0 || now < self.end_at)
    }
}

impl Index {
    pub fn total(&self) -> u64 {
        self.files.iter().map(|file| file.size).sum()
    }
}

impl Api {
    pub fn of(game: &Game) -> Result<Self> {
        let mut api: Self = game.config()?;
        for url in [&mut api.api_url, &mut api.cdn_url] {
            url.truncate(url.trim_end_matches('/').len());
        }
        Ok(api)
    }

    pub fn product(&self) -> &str {
        if self.product.is_empty() {
            &self.game_tag
        } else {
            &self.product
        }
    }

    pub fn latest(&self) -> Result<Latest> {
        let latest: Latest = self.get(Request::get(format!(
            "{}/api/launcher/game/config",
            self.api_url
        )))?;
        if latest.version.is_empty() {
            bail!("launcher config returned an empty version");
        }
        Ok(latest)
    }

    pub fn index(&self, latest: &Latest) -> Result<Index> {
        let located: Located = self.get(
            Request::get(format!("{}/api/launcher/game/config/json", self.api_url))
                .query("version", &latest.version)
                .query("file_path", &latest.file_path),
        )?;
        let raw: RawIndex = Request::get(&located.url).send()?.check()?.json()?;
        Ok(Index {
            base_url: join(&[&self.cdn_url, &raw.source]),
            files: unique(raw.file),
        })
    }

    pub fn background(&self) -> Result<String> {
        let config: BaseConfig = self.get(Request::get(format!(
            "{}/api/launcher/base/config",
            self.api_url
        )))?;
        Ok(config.background)
    }

    pub fn operations(&self) -> Result<Operations> {
        self.get(Request::get(format!(
            "{}/api/launcher/operations/resource",
            self.api_url
        )))
    }

    fn get<T: DeserializeOwned>(&self, request: Request) -> Result<T> {
        let envelope: Envelope<T> = request
            .header("Authorization", self.signed_head())
            .send()?
            .check()?
            .json()?;
        if envelope.code != 200 {
            bail!("yostar answered code {}", envelope.code);
        }
        envelope.data.context("yostar answered no data")
    }

    fn signed_head(&self) -> String {
        let head = format!(
            r#"{{"game_tag":"{}","time":{},"version":"{LAUNCHER_VERSION}"}}"#,
            self.game_tag,
            unix_time()
        );
        let sign = md5_hex(format!("{head}{}", self.salt));
        format!(r#"{{"head":{head},"sign":"{sign}"}}"#)
    }
}

fn unique(files: Vec<IndexFile>) -> Vec<IndexFile> {
    let mut seen = HashSet::new();
    files
        .into_iter()
        .map(|file| IndexFile {
            path: file.path.trim_start_matches('/').to_string(),
            ..file
        })
        .filter(|file| seen.insert(file.path.clone()))
        .collect()
}

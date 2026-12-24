use kit::de;
use kit::path::join;
use omikuji_module::Game;
use omikuji_module::anyhow::{Context, Result};
use omikuji_module::http::Request;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::json;

const PLATFORM: &str = "Windows";

#[derive(Deserialize)]
pub struct Api {
    api_base: String,
    game_appcode: String,
    launcher_appcode: String,
    channel: u32,
    sub_channel: u32,
}

#[derive(Deserialize)]
pub struct Latest {
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub pkg: Option<Pkg>,
    #[serde(default)]
    pub patch: Option<Patch>,
}

#[derive(Deserialize)]
pub struct Pkg {
    #[serde(default, deserialize_with = "de::number_or_zero")]
    pub total_size: u64,
    #[serde(default)]
    pub packs: Vec<PackFile>,
    #[serde(default)]
    pub file_path: String,
}

#[derive(Deserialize)]
pub struct PackFile {
    pub url: String,
    #[serde(default, deserialize_with = "de::number_or_zero")]
    pub package_size: u64,
}

#[derive(Deserialize)]
pub struct Patch {
    #[serde(default)]
    pub patches: Vec<PackFile>,
    #[serde(default)]
    pub cd_key: String,
}

#[derive(Deserialize)]
struct Resources {
    #[serde(default)]
    resources: Vec<Resource>,
}

#[derive(Deserialize)]
pub struct Resource {
    pub path: String,
}

#[derive(Deserialize)]
pub struct PatchManifest {
    #[serde(default)]
    pub vfs_base_path: String,
    #[serde(default)]
    pub files: Vec<PatchEntry>,
}

#[derive(Deserialize)]
pub struct PatchEntry {
    pub name: String,
    pub md5: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default, rename = "diffType")]
    pub diff_type: u32,
    #[serde(default)]
    pub patch: Vec<Variant>,
}

#[derive(Deserialize)]
pub struct Variant {
    pub base_file: String,
    #[serde(default)]
    pub base_md5: String,
    #[serde(default)]
    pub base_size: u64,
    #[serde(rename = "patch")]
    pub blob: String,
    #[serde(default)]
    pub patch_size: u64,
}

#[derive(Deserialize)]
struct Answers {
    proxy_rsps: Vec<Answer>,
}

#[derive(Deserialize)]
struct Answer {
    #[serde(rename = "get_main_bg_image_rsp")]
    art: Option<ArtAnswer>,
    #[serde(rename = "get_banner_rsp")]
    banners: Option<BannerAnswer>,
    #[serde(rename = "get_announcement_rsp")]
    announcements: Option<AnnouncementAnswer>,
}

#[derive(Deserialize)]
struct ArtAnswer {
    main_bg_image: Option<Art>,
}

#[derive(Default, Deserialize)]
pub struct Art {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub video_url: String,
}

#[derive(Deserialize)]
struct BannerAnswer {
    banners: Option<Vec<BannerItem>>,
}

#[derive(Deserialize)]
pub struct BannerItem {
    pub url: String,
    #[serde(default)]
    pub jump_url: String,
}

#[derive(Deserialize)]
struct AnnouncementAnswer {
    tabs: Option<Vec<Tab>>,
}

#[derive(Deserialize)]
pub struct Tab {
    #[serde(rename = "tabName")]
    pub name: String,
    pub announcements: Vec<Announcement>,
}

#[derive(Deserialize)]
pub struct Announcement {
    pub content: String,
    pub jump_url: String,
    #[serde(deserialize_with = "de::number")]
    pub start_ts: u64,
}

impl Latest {
    pub fn packs(&self) -> &[PackFile] {
        self.pkg.as_ref().map_or(&[], |pkg| &pkg.packs)
    }

    pub fn patches(&self) -> &[PackFile] {
        self.patch.as_ref().map_or(&[], |patch| &patch.patches)
    }

    pub fn rand_str(&self) -> Option<&str> {
        let path = &self.pkg.as_ref()?.file_path;
        let (before, _) = path.rsplit_once('/')?;
        let (_, rand) = before.rsplit_once('_')?;
        Some(rand)
    }
}

impl Api {
    pub fn of(game: &Game) -> Result<Self> {
        game.config()
    }

    pub fn latest(&self, installed: &str) -> Result<Latest> {
        let mut request = Request::get(format!("{}/game/get_latest", self.api_base))
            .query("appcode", &self.game_appcode)
            .query("launcher_appcode", &self.launcher_appcode)
            .query("channel", &self.channel.to_string())
            .query("sub_channel", &self.sub_channel.to_string())
            .query("launcher_sub_channel", &self.sub_channel.to_string());
        if !installed.is_empty() {
            request = request.query("version", installed);
        }
        call(request)
    }

    pub fn resources(
        &self,
        game_version: &str,
        version: &str,
        rand: &str,
    ) -> Result<Vec<Resource>> {
        let request = Request::get(format!("{}/game/get_latest_resources", self.api_base))
            .query("appcode", &self.game_appcode)
            .query("game_version", game_version)
            .query("version", version)
            .query("platform", PLATFORM)
            .query("rand_str", rand);
        Ok(call::<Resources>(request)?.resources)
    }

    pub fn art(&self, language: &str) -> Result<Art> {
        Ok(self
            .launcher(&["get_main_bg_image"], language)?
            .into_iter()
            .find_map(|answer| answer.art?.main_bg_image)
            .unwrap_or_default())
    }

    pub fn news(&self, language: &str) -> Result<(Vec<BannerItem>, Vec<Tab>)> {
        let (mut banners, mut tabs) = (Vec::new(), Vec::new());
        for answer in self.launcher(&["get_banner", "get_announcement"], language)? {
            banners.extend(answer.banners.and_then(|b| b.banners).unwrap_or_default());
            tabs.extend(
                answer
                    .announcements
                    .and_then(|a| a.tabs)
                    .unwrap_or_default(),
            );
        }
        Ok((banners, tabs))
    }

    fn launcher(&self, kinds: &[&str], language: &str) -> Result<Vec<Answer>> {
        let asked: Vec<_> = kinds
            .iter()
            .map(|kind| {
                json!({
                    "kind": kind,
                    format!("{kind}_req"): {
                        "appcode": self.game_appcode,
                        "channel": self.channel.to_string(),
                        "sub_channel": self.sub_channel.to_string(),
                        "language": language,
                        "platform": PLATFORM,
                        "source": "launcher",
                    },
                })
            })
            .collect();
        let request = Request::post(format!("{}/proxy/web/batch_proxy", self.api_base))
            .header("Content-Type", "application/json")
            .body(json!({ "proxy_reqs": asked }).to_string());
        Ok(call::<Answers>(request)?.proxy_rsps)
    }
}

pub fn resource_patch(resource: &Resource) -> Result<PatchManifest> {
    call(Request::get(join(&[&resource.path, "patch.json"])))
}

fn call<T: DeserializeOwned>(request: Request) -> Result<T> {
    let url = request.url.clone();
    request
        .header("User-Agent", "Mozilla/5.0")
        .send()?
        .check()?
        .json()
        .with_context(|| format!("reading {url}"))
}

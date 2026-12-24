use std::collections::BTreeMap;
use std::io::Read;

use kit::de;
use omikuji_module::Game;
use omikuji_module::anyhow::{Context, Result, bail};
use omikuji_module::http::Request;
use omikuji_module::plan::{Source, Unpack};
use prost::Message;
use ruzstd::decoding::StreamingDecoder;
use serde::Deserialize;
use serde::de::DeserializeOwned;

struct Hosts {
    branches: &'static str,
    builds: &'static str,
    launcher_id: &'static str,
}

const GLOBAL: Hosts = Hosts {
    branches: "https://sg-hyp-api.hoyoverse.com",
    builds: "https://sg-public-api.hoyoverse.com",
    launcher_id: "VYTpXlbWo8",
};

const CHINA: Hosts = Hosts {
    branches: "https://hyp-api.mihoyo.com",
    builds: "https://api-takumi.mihoyo.com",
    launcher_id: "jGHBHlcOq1",
};

pub struct Region {
    hosts: Hosts,
    launcher_id: String,
    biz_id: String,
}

#[derive(Deserialize)]
pub struct Config {
    biz_id: String,
    #[serde(default)]
    region: Option<String>,
    #[serde(default)]
    launcher_id: Option<String>,
    #[serde(default)]
    pub channel: Option<Channel>,
    pub download_blacklist: Option<String>,
}

#[derive(Deserialize)]
pub struct Channel {
    pub channel: u32,
    pub sub_channel: u32,
    pub cps: String,
}

#[derive(Deserialize)]
struct ChannelSdks {
    game_channel_sdks: Vec<ChannelSdk>,
}

#[derive(Deserialize)]
pub struct ChannelSdk {
    game: GameRef,
    pub version: String,
    #[serde(rename = "channel_sdk_pkg")]
    pub package: SdkPackage,
}

#[derive(Deserialize)]
pub struct SdkPackage {
    pub url: String,
    pub md5: String,
    #[serde(deserialize_with = "de::number")]
    pub size: u64,
    #[serde(deserialize_with = "de::number")]
    pub decompressed_size: u64,
}

#[derive(Deserialize)]
struct Envelope<T> {
    retcode: i32,
    message: String,
    data: Option<T>,
}

#[derive(Deserialize)]
struct Branches {
    game_branches: Vec<Branch>,
}

#[derive(Deserialize)]
pub struct Branch {
    game: GameRef,
    pub main: Option<Package>,
    pub pre_download: Option<Package>,
}

#[derive(Deserialize)]
struct GameRef {
    id: String,
}

#[derive(Deserialize)]
struct GameInfos {
    game_info_list: Vec<GameInfo>,
}

#[derive(Deserialize)]
struct GameInfo {
    game: GameRef,
    backgrounds: Vec<Art>,
}

#[derive(Deserialize)]
pub struct Art {
    pub background: ImageLink,
    pub video: Option<ImageLink>,
}

#[derive(Deserialize)]
pub struct ImageLink {
    pub url: String,
    #[serde(default)]
    pub link: String,
}

#[derive(Deserialize)]
struct GameContent {
    content: Content,
}

#[derive(Deserialize)]
pub struct Content {
    pub banners: Vec<BannerItem>,
    pub posts: Vec<PostItem>,
}

#[derive(Deserialize)]
pub struct BannerItem {
    pub image: ImageLink,
}

#[derive(Deserialize)]
pub struct PostItem {
    #[serde(rename = "type")]
    pub kind: String,
    pub title: String,
    pub link: String,
    pub date: String,
}

#[derive(Deserialize)]
pub struct Package {
    package_id: String,
    branch: String,
    password: String,
    pub tag: String,
    #[serde(default)]
    pub diff_tags: Vec<String>,
}

#[derive(Deserialize)]
pub struct Build {
    manifests: Vec<BuildPart>,
}

#[derive(Deserialize)]
pub struct BuildPart {
    #[serde(default)]
    matching_field: String,
    stats: Option<Stats>,
    pub manifest: ManifestRef,
    pub manifest_download: Download,
    pub chunk_download: Download,
}

#[derive(Deserialize)]
pub struct ManifestRef {
    id: String,
}

#[derive(Deserialize)]
pub struct Download {
    #[serde(default)]
    compression: u8,
    url_prefix: String,
    url_suffix: String,
}

impl Download {
    pub fn source(&self) -> Source {
        Source {
            url: format!("{}{}", self.url_prefix, self.url_suffix),
            unpack: if self.compression == 1 {
                Unpack::Zstd
            } else {
                Unpack::None
            },
            ..Source::default()
        }
    }

    pub fn manifest<T: Message + Default>(&self, manifest: &ManifestRef) -> Result<T> {
        let source = self.source();
        let response = Request::get(source.url_for(&manifest.id)).send()?.check()?;
        let mut raw = response.body;
        if source.unpack == Unpack::Zstd {
            let mut unpacked = Vec::new();
            StreamingDecoder::new(raw.as_slice())?.read_to_end(&mut unpacked)?;
            raw = unpacked;
        }
        Ok(T::decode(raw.as_slice())?)
    }
}

#[derive(Deserialize)]
pub struct PatchBuild {
    manifests: Vec<PatchPart>,
}

#[derive(Deserialize)]
pub struct PatchPart {
    pub matching_field: String,
    #[serde(default)]
    pub stats: BTreeMap<String, Stats>,
    pub manifest: ManifestRef,
    pub manifest_download: Download,
    pub diff_download: Download,
}

impl PatchBuild {
    pub fn part(&self, field: &str) -> Option<&PatchPart> {
        self.manifests.iter().find(|p| p.matching_field == field)
    }
}

#[derive(Deserialize)]
pub struct Stats {
    compressed_size: String,
    uncompressed_size: String,
}

impl Stats {
    pub fn download_bytes(&self) -> u64 {
        self.compressed_size.parse().unwrap_or(0)
    }

    pub fn install_bytes(&self) -> u64 {
        self.uncompressed_size.parse().unwrap_or(0)
    }
}

impl Build {
    pub fn part(&self, field: &str) -> Option<&BuildPart> {
        self.manifests.iter().find(|p| p.matching_field == field)
    }

    pub fn has(&self, field: &str) -> bool {
        self.part(field).is_some()
    }

    pub fn stats(&self, field: &str) -> Option<&Stats> {
        self.part(field)?.stats.as_ref()
    }
}

impl Region {
    pub fn of(game: &Game) -> Result<Self> {
        let config = game.config::<Config>()?;
        let hosts = match config.region.as_deref().unwrap_or(&game.edition) {
            "global" => GLOBAL,
            "china" => CHINA,
            other => bail!("unknown hoyo region: {other}"),
        };
        Ok(Self {
            launcher_id: config
                .launcher_id
                .unwrap_or_else(|| hosts.launcher_id.to_string()),
            hosts,
            biz_id: config.biz_id,
        })
    }

    pub fn branch(&self) -> Result<Option<Branch>> {
        Ok(call::<Branches>(self.launcher("getGameBranches"))?
            .game_branches
            .into_iter()
            .find(|b| b.game.id == self.biz_id))
    }

    pub fn channel_sdk(&self, channel: &Channel) -> Result<ChannelSdk> {
        let request = self
            .launcher("getGameChannelSDKs")
            .query("channel", &channel.channel.to_string())
            .query("sub_channel", &channel.sub_channel.to_string());
        call::<ChannelSdks>(request)?
            .game_channel_sdks
            .into_iter()
            .find(|sdk| sdk.game.id == self.biz_id)
            .with_context(|| format!("no channel sdk for {}", self.biz_id))
    }

    pub fn backgrounds(&self, language: &str) -> Result<Vec<Art>> {
        Ok(
            call::<GameInfos>(self.localized("getAllGameBasicInfo", language))?
                .game_info_list
                .into_iter()
                .find(|info| info.game.id == self.biz_id)
                .map(|info| info.backgrounds)
                .unwrap_or_default(),
        )
    }

    pub fn content(&self, language: &str) -> Result<Content> {
        call::<GameContent>(self.localized("getGameContent", language)).map(|game| game.content)
    }

    fn localized(&self, endpoint: &str, language: &str) -> Request {
        self.launcher(endpoint)
            .query("game_id", &self.biz_id)
            .query("language", language)
    }

    fn launcher(&self, endpoint: &str) -> Request {
        Request::get(format!(
            "{}/hyp/hyp-connect/api/{endpoint}",
            self.hosts.branches
        ))
        .query("launcher_id", &self.launcher_id)
    }

    pub fn build(&self, package: &Package) -> Result<Build> {
        call(Request::get(self.package_url("getBuild", package)))
    }

    pub fn patch_build(&self, package: &Package) -> Result<PatchBuild> {
        call(Request::post(self.package_url("getPatchBuild", package)))
    }

    pub fn diff_bytes(&self, package: &Package, from: &str) -> Result<Option<u64>> {
        Ok(self
            .patch_build(package)?
            .part("game")
            .and_then(|p| p.stats.get(from))
            .map(Stats::download_bytes))
    }

    fn package_url(&self, endpoint: &str, package: &Package) -> String {
        format!(
            "{}/downloader/sophon_chunk/api/{endpoint}?branch={}&password={}&package_id={}",
            self.hosts.builds, package.branch, package.password, package.package_id
        )
    }
}

fn call<T: DeserializeOwned>(request: Request) -> Result<T> {
    let reply: Envelope<T> = request.send()?.json()?;
    if reply.retcode != 0 {
        bail!("hoyo api error {}: {}", reply.retcode, reply.message);
    }
    reply.data.context("hoyo api returned no data")
}

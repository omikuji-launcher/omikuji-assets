use kit::path::join;
use omikuji_module::Game;
use omikuji_module::anyhow::{Context, Result, bail};
use omikuji_module::http::Request;
use serde::Deserialize;
use serde::de::DeserializeOwned;

const CLIENT_ZIP: &str = "GF2_Exilium_Origin.zip";
const RESOURCES: &str = "AssetBundles_Windows";
const FOLDER_SLOT: &str = "{0}/";
const POSTS_PER_TAB: &str = "10";

#[derive(Deserialize)]
pub struct Config {
    launcher_url: String,
    pub site: Option<Site>,
    video: LinkTrail,
    pub channel: String,
    #[serde(default)]
    pub voices: Vec<Voice>,
}

#[derive(Deserialize)]
pub struct Site {
    pub url: String,
    api_url: String,
}

/// A link that is only reachable through other pages.
#[derive(Deserialize)]
struct LinkTrail {
    start: String,
    /// What the link to follow on each page contains.
    links: Vec<String>,
}

#[derive(Deserialize)]
pub struct Voice {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub short: String,
    pub prefix: String,
    pub game_key: u32,
}

#[derive(Deserialize)]
struct Envelope<T> {
    code: i64,
    data: Option<T>,
}

#[derive(Deserialize)]
struct Settings {
    flexible_config: FlexibleConfig,
}

#[derive(Deserialize)]
struct FlexibleConfig {
    #[serde(rename = "nexon_plug")]
    release: String,
}

#[derive(Deserialize)]
pub struct Release {
    #[serde(rename = "game_client_version")]
    pub version: String,
    #[serde(rename = "ab_resource_version")]
    resource_version: String,
    #[serde(rename = "game_download_addr")]
    client_url: String,
    #[serde(rename = "ab_resource_addr")]
    resource_url: String,
    #[serde(rename = "head_pic")]
    pub art: Art,
}

#[derive(Deserialize)]
pub struct Art {
    #[serde(rename = "pic_url")]
    pub image: String,
}

#[derive(Deserialize)]
struct Listing<T> {
    list: Vec<T>,
}

#[derive(Deserialize)]
pub struct BannerItem {
    #[serde(rename = "PicUrl", alias = "pic_url")]
    pub image: String,
    #[serde(rename = "JumpUrl", alias = "extra")]
    pub link: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct PostItem {
    pub id: u64,
    #[serde(rename = "Type")]
    pub kind: u64,
    pub title: String,
    pub date: String,
}

pub struct Resources {
    pub list: String,
    pub files: Vec<Resource>,
}

pub struct Resource {
    /// The name the game's tables use.
    pub key: String,
    pub name: String,
    pub md5: String,
    pub size: u64,
    pub folder: String,
}

impl Config {
    pub fn of(game: &Game) -> Result<Self> {
        game.config()
    }

    pub fn release(&self) -> Result<Release> {
        let settings: Settings = get(join(&[&self.launcher_url, "flexible_config"]))?;
        let release: Release = serde_json::from_str(&settings.flexible_config.release)?;
        if release.version.is_empty() {
            bail!("the launcher config has no game version");
        }
        Ok(release)
    }

    pub fn banners(&self) -> Result<Vec<BannerItem>> {
        let Some(site) = &self.site else {
            return get(join(&[&self.launcher_url, "banner"]));
        };
        let banners: Listing<BannerItem> = get(join(&[&site.api_url, "rotation"]))?;
        Ok(banners.list)
    }

    /// The looping video of the website's main page.
    pub fn video(&self) -> Result<Option<String>> {
        let mut link = self.video.start.clone();
        for next in &self.video.links {
            let Some(found) = link_with(&text(link)?, next) else {
                return Ok(None);
            };
            link = found;
        }
        Ok(Some(link))
    }
}

impl Site {
    pub fn posts(&self, kind: &str) -> Result<Vec<PostItem>> {
        let url = join(&[&self.api_url, "news_list", kind]);
        let posts: Listing<PostItem> = get(format!("{url}?page=1&limit={POSTS_PER_TAB}"))?;
        Ok(posts.list)
    }
}

impl Release {
    fn resource_build(&self) -> &str {
        let version = &self.resource_version;
        version.rsplit_once('.').map_or(version, |(_, build)| build)
    }

    /// The resource version the way the launcher saves it for the game.
    pub fn saved_resource_version(&self) -> String {
        format!("{}.999999.{}", self.version, self.resource_build())
    }

    pub fn client_zip(&self) -> String {
        join(&[&self.client_url, &self.version, CLIENT_ZIP])
    }

    pub fn resource_url(&self, folder: &str) -> String {
        join(&[&self.resource_url, RESOURCES, folder])
    }

    pub fn resources(&self) -> Result<Resources> {
        let url = join(&[&self.resource_url(self.resource_build()), "Version.txt"]);
        let list = text(url)?;
        let files: Vec<Resource> = list
            .lines()
            .filter(|line| !line.is_empty())
            .map(|line| Resource::parse(line).with_context(|| format!("odd resource line {line}")))
            .collect::<Result<_>>()?;
        if files.is_empty() {
            bail!("the resource list is empty");
        }
        Ok(Resources { list, files })
    }
}

impl Resources {
    /// Drops the packs of every voice that isn't picked.
    pub fn with_voices(mut self, config: &Config, picked: &[String]) -> Self {
        self.files.retain(|file| {
            config
                .voices
                .iter()
                .filter(|voice| file.belongs_to(voice))
                .all(|voice| picked.contains(&voice.id))
        });
        self
    }

    pub fn total(&self) -> u64 {
        self.files.iter().map(|file| file.size).sum()
    }
}

impl Resource {
    fn parse(line: &str) -> Option<Self> {
        let mut fields = line.split('#');
        let (key, md5, size, folder) = (
            fields.next()?,
            fields.next()?,
            fields.next()?,
            fields.next()?,
        );
        Some(Self {
            key: key.to_string(),
            name: key.strip_prefix(FOLDER_SLOT)?.to_string(),
            md5: md5.to_string(),
            size: size.parse().ok()?,
            folder: folder.to_string(),
        })
    }

    /// Packs are zips that only exist until they are unpacked.
    pub fn is_pack(&self) -> bool {
        self.name.ends_with(".gf")
    }

    pub fn belongs_to(&self, voice: &Voice) -> bool {
        self.is_pack() && self.name.starts_with(&voice.prefix)
    }
}

fn text(url: String) -> Result<String> {
    Ok(String::from_utf8(Request::get(url).send()?.check()?.body)?)
}

fn link_with(text: &str, name: &str) -> Option<String> {
    text.split(['"', '\'', '=', '>', ' '])
        .find(|part| part.starts_with("https://") && part.contains(name))
        .map(str::to_string)
}

fn get<T: DeserializeOwned>(url: String) -> Result<T> {
    let envelope: Envelope<T> = Request::get(url).send()?.check()?.json()?;
    if envelope.code != 0 {
        bail!("sunborn answered code {}", envelope.code);
    }
    envelope.data.context("sunborn answered no data")
}

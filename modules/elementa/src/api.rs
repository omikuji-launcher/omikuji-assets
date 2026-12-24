use std::collections::BTreeMap;

use kit::crypto::md5_hex;
use kit::de;
use kit::path::join;
use kit::zip::{Part, RemoteZip};
use omikuji_module::Game;
use omikuji_module::anyhow::{Context, Result, bail};
use omikuji_module::guest::log;
use omikuji_module::http::Request;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::lys::{self, Session};

const SERVICE: &str = "launch-server";

#[derive(Deserialize)]
pub struct Api {
    hosts: Vec<String>,
    server_key: String,
    app_id: String,
    region: String,
    env: String,
    launch_platform: String,
    launcher_version: String,
}

#[derive(Deserialize)]
struct Outer {
    code: i64,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    data: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameData {
    #[serde(default)]
    update_strategy: Option<Strategy>,
    #[serde(default)]
    version: Option<Versions>,
    #[serde(default)]
    main_package_cdn_nodes: Vec<String>,
    #[serde(default)]
    full_package_manifest: Option<ManifestInfo>,
    #[serde(default)]
    diff_manifest: Option<ManifestInfo>,
    #[serde(default)]
    launch_game_params: Option<LaunchGameParams>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LaunchGameParams {
    #[serde(default)]
    persistent_launch_params: Option<LaunchArgs>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LaunchArgs {
    #[serde(default)]
    launch_params: Vec<String>,
}

#[derive(Deserialize)]
struct Strategy {
    #[serde(rename = "type")]
    kind: String,
}

#[derive(Deserialize)]
struct Versions {
    #[serde(default)]
    current: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ManifestInfo {
    manifest_file_url: String,
    #[serde(default)]
    manifest_file_md5: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TemplateArchive {
    cdn_path: String,
    zip_file_name: String,
}

#[derive(Deserialize)]
pub struct Template {
    pub modules: Modules,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Modules {
    pub main_thumbnail: Vec<Slot<Image>>,
    pub carousel: Vec<Slot<Slide>>,
    pub active: Vec<Slot<Article>>,
    pub announcements: Vec<Slot<Article>>,
    pub info: Vec<Slot<Article>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Slot<T> {
    pub langs: BTreeMap<String, T>,
    #[serde(default)]
    pub sort: i64,
    #[serde(default)]
    pub start_time: Option<u64>,
    #[serde(default)]
    pub end_time: Option<u64>,
}

#[derive(Deserialize)]
pub struct Image {
    pub cdn: String,
    #[serde(default)]
    pub link: String,
}

#[derive(Deserialize)]
pub struct Slide {
    pub image: Image,
}

#[derive(Deserialize)]
pub struct Article {
    pub content: String,
    pub link: String,
}

#[derive(Deserialize)]
struct Envelope {
    #[serde(rename = "encryptData")]
    encrypt_data: String,
}

#[derive(Deserialize)]
pub struct Manifest {
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub from_version: String,
    #[serde(default)]
    pub to_version: String,
    #[serde(default)]
    full_package: Option<Package>,
    #[serde(default)]
    delta_zip: Option<Package>,
    #[serde(default)]
    pub deleted: Vec<Deleted>,
}

#[derive(Deserialize)]
struct Package {
    #[serde(default)]
    chunks: Vec<Chunk>,
}

#[derive(Deserialize)]
pub struct Chunk {
    pub file_name: String,
    pub url: String,
    #[serde(deserialize_with = "de::number_or_zero")]
    pub size: u64,
    #[serde(default)]
    pub full_md5: String,
}

impl Chunk {
    pub fn name(&self) -> &str {
        self.url.trim_start_matches('/')
    }
}

#[derive(Deserialize)]
pub struct Deleted {
    #[serde(default)]
    pub file_path: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Update {
    None,
    Incremental,
    Full,
}

impl GameData {
    pub fn persistent_args(self) -> Vec<String> {
        self.launch_game_params
            .and_then(|params| params.persistent_launch_params)
            .map(|args| args.launch_params)
            .unwrap_or_default()
    }

    pub fn update(&self) -> Update {
        match self.update_strategy.as_ref().map(|s| s.kind.as_str()) {
            None | Some("NONE") => Update::None,
            Some("INCREMENTAL") => Update::Incremental,
            Some(_) => Update::Full,
        }
    }

    pub fn version(&self) -> &str {
        self.version.as_ref().map_or("", |v| v.current.as_str())
    }

    pub fn node(&self) -> Result<&str> {
        self.main_package_cdn_nodes
            .first()
            .map(|node| node.trim_end_matches('/'))
            .context("no CDN nodes in the game data")
    }

    pub fn manifest(&self, incremental: bool) -> Result<Manifest> {
        let info = if incremental {
            &self.diff_manifest
        } else {
            &self.full_package_manifest
        };
        let info = info.as_ref().context("no manifest info in the game data")?;
        let url = join(&[self.node()?, &info.manifest_file_url]);
        let body = Request::get(url).send()?.check()?.body;
        let digest = md5_hex(&body);
        if !info.manifest_file_md5.is_empty()
            && !info.manifest_file_md5.eq_ignore_ascii_case(&digest)
        {
            bail!("the manifest doesn't match its md5");
        }
        let envelope: Envelope = serde_json::from_slice(&body).context("manifest envelope")?;
        Ok(serde_json::from_slice(&lys::decrypt_b64(
            &envelope.encrypt_data,
        )?)?)
    }
}

impl Manifest {
    pub fn chunks(&self, incremental: bool) -> &[Chunk] {
        let package = if incremental {
            &self.delta_zip
        } else {
            &self.full_package
        };
        package.as_ref().map_or(&[], |p| &p.chunks)
    }
}

impl Api {
    pub fn of(game: &Game) -> Result<Self> {
        game.config()
    }

    pub fn game_data(&self, base_version: &str) -> Result<GameData> {
        let body = json!({
            "appId": self.app_id,
            "baseVersion": base_version,
            "clientIp": "",
            "env": self.env,
            "region": self.region,
            "launchPlatform": self.launch_platform,
        });
        self.call("launch/getGameDataV7", base_version, &body)
    }

    pub fn template(&self) -> Result<Template> {
        let body = json!({
            "appId": self.app_id,
            "env": self.env,
            "region": self.region,
            "launchPlatform": self.launch_platform,
        });
        let archive: TemplateArchive = self.call("template/getCurrentVersionV2", "", &body)?;
        let folder = archive.zip_file_name.trim_end_matches(".zip");
        let parts = [Part::whole(&archive.cdn_path)?];
        let manifest = RemoteZip::new(&parts)
            .read_entry(&format!("{folder}/manifest.json"))?
            .context("the launcher template has no manifest")?;
        Ok(serde_json::from_slice(&manifest)?)
    }

    fn call<T: DeserializeOwned>(
        &self,
        endpoint: &str,
        game_version: &str,
        body: &Value,
    ) -> Result<T> {
        let session = Session::new(SERVICE, &self.server_key)?;
        let sealed = session.seal(body.to_string().as_bytes())?;
        let (udid, launch_id) = (lys::random_hex(18), lys::random_hex(16));
        let mut last = String::from("no hosts configured");
        for host in &self.hosts {
            let mut request = Request::post(format!("{host}/api/v2/{endpoint}"))
                .header("sdk-udid", &udid)
                .header("sdk-launch-id", &launch_id)
                .header("sdk-launch-lang", "en")
                .header("Lys-IdentityToken", "")
                .header("X-Launch-Version", &self.launcher_version)
                .header("X-Game-Version", game_version)
                .header("X-Game-Region", &self.region)
                .header("X-Game-Env", &self.env)
                .header("Content-Type", "application/json")
                .body(sealed.body.clone());
            for (name, value) in &sealed.headers {
                request = request.header(name, value);
            }
            let response = match request.send() {
                Ok(response) if response.status < 500 => response,
                Ok(response) => {
                    last = format!("{host} answered {}", response.status);
                    continue;
                }
                Err(e) => {
                    last = format!("{e:#}");
                    log(&format!("{host}: {last}"));
                    continue;
                }
            };
            let outer: Outer = response.json()?;
            if outer.code != 0 {
                let message = outer.message.unwrap_or_default();
                bail!("{endpoint} failed: code {} {message}", outer.code);
            }
            let data = outer
                .data
                .with_context(|| format!("{endpoint} returned no data"))?;
            return Ok(serde_json::from_slice(&session.open(&data)?)?);
        }
        bail!("every launch host failed, last: {last}")
    }
}

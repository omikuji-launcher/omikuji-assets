use std::collections::BTreeMap;

use kit::crypto::{aes192_cbc_decrypt_b64, md5_hex};
use kit::hex;
use kit::path::join;
use omikuji_module::anyhow::{Context, Result, anyhow, bail};
use omikuji_module::http::Request;
use omikuji_module::packs::Effect;
use omikuji_module::plan::{File, Hash, Plan, Source};
use omikuji_module::{Game, random_bytes, unix_time_ms};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::json;

const MANIFEST_KEY: &[u8; 24] = b"mJ9dH2bR7fT1zW4eQ6cY8a==";
const MANIFEST_IV: &[u8; 16] = b"aP3sD8fG0hJ6kL9z";
const FILE_MANIFEST: u8 = 2;
const PROBE_BYTES: u64 = 256 << 10;
const PACKAGE_CONFIG: &str = "/pc-launcher/client/gameversion/packageconfig";
const CONTENT_CONFIG: &str = "/pc-launcher/client/launcher/contentconfig";

#[derive(Deserialize)]
pub struct Api {
    hosts: Vec<String>,
    launcher_id: String,
    app_id: String,
    channel_code: String,
    sub_channel_code: String,
    secret_key: String,
    launcher_version: String,
    start_arg: String,
}

#[derive(Deserialize)]
struct Envelope<T> {
    code: i64,
    msg: String,
    data: Option<T>,
}

#[derive(Deserialize)]
struct PackageConfig {
    released: Release,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    pub version_code: String,
    pub version_name: String,
    pub package_size: u64,
    game_package_list: Vec<Package>,
    domain_list: Vec<String>,
    #[serde(default)]
    clear_list: Vec<Cleared>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Package {
    package_type: u8,
    download_url: String,
    file_md5: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Cleared {
    file_path: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Content {
    #[serde(default)]
    pub media_content_map: BTreeMap<String, Vec<Media>>,
    #[serde(default)]
    pub txt_content_map: BTreeMap<String, Vec<Article>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Media {
    pub image: String,
    pub link_url: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Article {
    pub title: String,
    pub link_url: String,
    pub publish_date: String,
}

impl Api {
    pub fn of(game: &Game) -> Result<Self> {
        game.config()
    }

    pub fn launch_params(&self) -> Effect {
        let channel = json!({
            "channelCode": self.channel_code,
            "subChannelCode": self.sub_channel_code,
            "tapLoginSwitch": true,
            "initTraceId": "",
            "currentTraceId": "",
            "previousTraceId": "",
        });
        let user = json!({ "uid": "", "utoken": "", "accountType": 0 });
        Effect {
            args: vec![format!("-start={}", self.start_arg)],
            env: [
                ("manjuu_channel_info".to_string(), channel.to_string()),
                ("manjuu_user_info".to_string(), user.to_string()),
            ]
            .into_iter()
            .collect(),
        }
    }

    pub fn release(&self) -> Result<Release> {
        let query = [("launcherId", self.launcher_id.as_str()), ("uid", "")];
        Ok(self.get::<PackageConfig>(PACKAGE_CONFIG, &query)?.released)
    }

    pub fn content(&self) -> Result<Content> {
        self.get(CONTENT_CONFIG, &[("launcherId", &self.launcher_id)])
    }

    fn get<T: DeserializeOwned>(&self, path: &str, query: &[(&str, &str)]) -> Result<T> {
        let timestamp = unix_time_ms().to_string();
        let mut query = query.to_vec();
        query.sort_unstable_by_key(|(name, _)| *name);
        let joined = query
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect::<Vec<_>>()
            .join("&");
        let signed = [
            timestamp.as_str(),
            &joined,
            &self.app_id,
            &self.channel_code,
            &self.secret_key,
        ]
        .concat();
        let sign = md5_hex(&signed);
        let device = hex::encode(&random_bytes(16));
        let mut last = anyhow!("no hosts configured");
        for host in &self.hosts {
            let mut request = Request::get(join(&[host, path]))
                .header("grp-app-id", &self.app_id)
                .header("grp-channel-code", &self.channel_code)
                .header("grp-sub-channel-code", &self.sub_channel_code)
                .header("grp-platform", "pc")
                .header("device-id", &device)
                .header("sdk-version", &self.launcher_version)
                .header("channel-sdk-version", &self.launcher_version)
                .header("grp-launcher-version-code", &self.launcher_version)
                .header("timestamp", &timestamp)
                .header("sign", &sign);
            for (name, value) in &query {
                request = request.query(name, value);
            }
            match request.send().and_then(|response| response.check()) {
                Ok(response) => return unwrap(response.json()?),
                Err(e) => last = e,
            }
        }
        Err(last)
    }
}

fn unwrap<T>(envelope: Envelope<T>) -> Result<T> {
    if envelope.code != 0 {
        bail!("manjuu answered {}: {}", envelope.code, envelope.msg);
    }
    envelope.data.context("manjuu answered without data")
}

impl Release {
    fn fastest_cdn(&self, path: &str) -> Result<&str> {
        self.domain_list
            .iter()
            .map(|domain| domain.trim_end_matches('/'))
            .filter_map(|cdn| probe(cdn, path).ok().map(|took| (took, cdn)))
            .min_by_key(|(took, _)| *took)
            .map(|(_, cdn)| cdn)
            .context("no cdn of the release answered")
    }

    pub fn cleared(&self) -> impl Iterator<Item = String> + '_ {
        self.clear_list
            .iter()
            .map(|c| c.file_path.replace('\\', "/"))
    }

    pub fn files(&self, plan: &mut Plan) -> Result<Vec<File>> {
        let package = self
            .game_package_list
            .iter()
            .find(|p| p.package_type == FILE_MANIFEST)
            .context("the release has no file manifest")?;
        let cdn = self.fastest_cdn(&package.download_url)?;
        let body = Request::get(join(&[cdn, &package.download_url]))
            .send()?
            .check()?
            .body;
        if !md5_hex(&body).eq_ignore_ascii_case(&package.file_md5) {
            bail!("the file manifest failed its md5 check");
        }
        let source = plan.source(Source::https(cdn));
        decrypt(&body)?
            .lines()
            .skip(1)
            .filter_map(|row| entry(row, source).transpose())
            .collect()
    }
}

fn probe(cdn: &str, path: &str) -> Result<u64> {
    let start = unix_time_ms();
    Request::get(join(&[cdn, path]))
        .header("Range", format!("bytes=0-{}", PROBE_BYTES - 1))
        .send()?
        .check()?;
    Ok(unix_time_ms() - start)
}

fn decrypt(body: &[u8]) -> Result<String> {
    let plain = aes192_cbc_decrypt_b64(MANIFEST_KEY, MANIFEST_IV, body.trim_ascii())
        .context("the file manifest")?;
    String::from_utf8(plain).context("the file manifest is not utf-8")
}

fn entry(row: &str, source: usize) -> Result<Option<File>> {
    let mut fields = row.splitn(5, ',');
    let (Some(_), Some(size), Some(md5), Some(path), Some(remote)) = (
        fields.next(),
        fields.next(),
        fields.next(),
        fields.next(),
        fields.next(),
    ) else {
        bail!("file manifest row is cut short: {row}");
    };
    if md5.bytes().all(|b| b == b'0') {
        return Ok(None);
    }
    let size = size
        .parse()
        .with_context(|| format!("bad size in file manifest row: {row}"))?;
    let path = path.replace('\\', "/");
    Ok(Some(File::whole(
        &path,
        size,
        Hash::md5(md5),
        source,
        remote,
    )))
}

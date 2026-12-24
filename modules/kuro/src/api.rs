use indexmap::IndexMap;
use kit::de;
use kit::path::join;
use omikuji_module::anyhow::{Context, Result, bail};
use omikuji_module::http::Request;
use omikuji_module::{Game, normalize_version};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::packs::{PackDef, matches_everything};

#[derive(Deserialize)]
pub struct Config {
    index_url: String,
    pub default_pack: Option<String>,
    #[serde(default)]
    pub packs: IndexMap<String, PackDef>,
}

impl Config {
    pub fn of(game: &Game) -> Result<Self> {
        let config: Self = game.config()?;
        for (id, def) in &config.packs {
            if def
                .folder
                .split('/')
                .all(|part| matches!(part, "" | "." | ".."))
            {
                bail!("pack {id} has no folder");
            }
            if def.extra_folders.iter().any(|f| matches_everything(f)) {
                bail!("pack {id} has a catch-all extra folder");
            }
        }
        Ok(config)
    }

    pub fn picked(&self, packs: &[String]) -> Result<Vec<String>> {
        if !packs.is_empty() || self.packs.is_empty() {
            return Ok(packs.to_vec());
        }
        let default = self
            .default_pack
            .clone()
            .context("no pack selected and the manifest has no default_pack")?;
        Ok(vec![default])
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawIndex {
    Packs {
        #[serde(rename = "cdnList")]
        cdn_list: Vec<Cdn>,
        #[serde(rename = "resourcePacks")]
        packs: IndexMap<String, Pack>,
        #[serde(default)]
        bundles: IndexMap<String, Bundle>,
        #[serde(default)]
        predownload: Option<Upcoming>,
    },
    Single {
        default: Single,
    },
}

#[derive(Deserialize)]
struct Upcoming {
    #[serde(rename = "resourcePacks")]
    packs: IndexMap<String, Pack>,
    #[serde(default)]
    bundles: IndexMap<String, Bundle>,
}

#[derive(Deserialize)]
struct Single {
    #[serde(rename = "cdnList")]
    cdn_list: Vec<Cdn>,
    config: Pack,
}

#[derive(Deserialize)]
struct Cdn {
    url: String,
    #[serde(rename = "P", default)]
    priority: i64,
}

#[derive(Deserialize)]
struct Bundle {
    #[serde(rename = "resourcePacks")]
    packs: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pack {
    pub version: String,
    index_file: String,
    pub base_url: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub un_compress_size: u64,
    #[serde(default)]
    patch_config: Vec<Patch>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Patch {
    version: String,
    index_file: String,
    pub base_url: String,
    #[serde(default)]
    pub size: u64,
}

impl Pack {
    pub fn patch_from(&self, version: &str) -> Option<&Patch> {
        let wanted = normalize_version(version);
        self.patch_config
            .iter()
            .find(|p| normalize_version(&p.version) == wanted)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileList {
    pub resource: Vec<Resource>,
    #[serde(default)]
    pub delete_files: Vec<String>,
    #[serde(default)]
    pub group_infos: Vec<Group>,
    #[serde(default)]
    pub zip_infos: Vec<Value>,
    #[serde(default)]
    pub patch_infos: Vec<Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Resource {
    pub dest: String,
    #[serde(deserialize_with = "de::number")]
    pub size: u64,
    #[serde(default)]
    pub md5: String,
    #[serde(default)]
    pub from_folder: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    pub dest: String,
    #[serde(default)]
    pub src_files: Vec<Resource>,
    #[serde(default)]
    pub dst_files: Vec<Resource>,
}

pub struct Index {
    pub cdn: String,
    packs: IndexMap<String, Pack>,
    bundles: Vec<Vec<String>>,
}

impl Index {
    pub fn load(game: &Game) -> Result<(Config, Self)> {
        Self::fetch(game, false)
    }

    pub fn upcoming(game: &Game) -> Result<(Config, Self)> {
        Self::fetch(game, true)
    }

    fn fetch(game: &Game, upcoming: bool) -> Result<(Config, Self)> {
        let config = Config::of(game)?;
        let (cdn_list, packs, bundles) = match get(&config.index_url)? {
            RawIndex::Packs {
                cdn_list,
                predownload: Some(next),
                ..
            } if upcoming => (
                cdn_list,
                next.packs,
                next.bundles.into_values().map(|b| b.packs).collect(),
            ),
            _ if upcoming => bail!("no pre-download is available"),
            RawIndex::Packs {
                cdn_list,
                packs,
                bundles,
                ..
            } => (
                cdn_list,
                packs,
                bundles.into_values().map(|b| b.packs).collect(),
            ),
            RawIndex::Single { default } => (
                default.cdn_list,
                IndexMap::from([("common".to_string(), default.config)]),
                Vec::new(),
            ),
        };
        let cdn = cdn_list
            .into_iter()
            .min_by_key(|c| c.priority)
            .context("cdnList empty in index.json")?
            .url;
        let index = Self {
            cdn,
            packs,
            bundles,
        };
        Ok((config, index))
    }

    pub fn base_id(&self) -> Result<&String> {
        let mut shared = self
            .packs
            .keys()
            .filter(|id| self.bundles.iter().all(|b| b.contains(id)));
        match (shared.next(), shared.next()) {
            (Some(id), None) => Some(id),
            _ => None,
        }
        .context("index.json has no single pack shared by every bundle")
    }

    pub fn base(&self) -> Result<&Pack> {
        self.pack(self.base_id()?)
    }

    pub fn pack(&self, id: &str) -> Result<&Pack> {
        self.packs
            .get(id)
            .with_context(|| format!("index.json has no pack {id}"))
    }

    pub fn files(&self, pack: &Pack) -> Result<FileList> {
        get(&join(&[&self.cdn, &pack.index_file]))
    }

    pub fn patch_files(&self, patch: &Patch) -> Result<FileList> {
        get(&join(&[&self.cdn, &patch.index_file]))
    }
}

pub fn get<T: DeserializeOwned>(url: &str) -> Result<T> {
    Request::get(url).send()?.check()?.json()
}

use std::collections::{BTreeMap, HashMap};

use kit::de;
use kit::showcase::utc_time;
use omikuji_module::Game;
use omikuji_module::anyhow::{Context, Result, bail};
use omikuji_module::http::Request;
use omikuji_module::pulls::{Banner, BannerPulls, Pull, PullsHistory, SavedPulls};
use omikuji_module::user_folder;
use serde::Deserialize;
use serde_json::Value;

const USERS: &str = "AppData/LocalLow/Gryphline/Endfield/ClientData/User";
const CACHE_ENTRIES: &str = "AppData/Local/PlatformProcess/Cache/data_1";
const HEADER_SIZE: usize = 8192;
const BLOCK_SIZE: usize = 256;
const CREATED_AT: usize = 24;
const KEY_AT: usize = 96;
const PAGE: &[u8] = b"/page/gacha_char?";

const WAIT_MS: u64 = 300;
const TOP_RARITY: u8 = 6;
const RARITY_COLORS: [(u8, &str); 3] = [(6, "#ff7a2f"), (5, "#f5d547"), (4, "#b48cff")];

const BANNERS: [(&str, &str, u32); 4] = [
    ("E_CharacterGachaPoolType_Special", "Chartered", 80),
    ("E_CharacterGachaPoolType_Rerun", "RE-Factor", 80),
    ("E_CharacterGachaPoolType_Standard", "Basic", 80),
    ("E_CharacterGachaPoolType_Beginner", "New Horizons", 40),
];
const WEAPON_HARD_PITY: u32 = 4;
const WEAPONS_PER_ISSUE: u32 = 10;

#[derive(Deserialize)]
struct Config {
    pulls_history_url: String,
}

#[derive(Deserialize)]
struct Answer {
    code: i64,
    #[serde(default)]
    msg: String,
    data: Option<Page>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    list: Vec<Record>,
    has_more: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    #[serde(default)]
    kind: String,
    #[serde(default, alias = "charId", alias = "weaponId")]
    item_id: String,
    #[serde(default, alias = "charName", alias = "weaponName")]
    item_name: String,
    #[serde(default)]
    pool_id: String,
    #[serde(default)]
    pool_name: String,
    #[serde(default)]
    pool_type: String,
    #[serde(default)]
    pool_version: Value,
    #[serde(default)]
    rarity: u8,
    #[serde(default)]
    is_free: bool,
    #[serde(deserialize_with = "de::number")]
    gacha_ts: u64,
    seq_id: String,
}

pub fn rarity_colors() -> BTreeMap<u8, String> {
    RARITY_COLORS
        .map(|(rarity, color)| (rarity, color.to_string()))
        .into()
}

pub fn supported(game: &Game) -> bool {
    game.config::<Config>().is_ok()
}

pub fn history(game: &Game, saved: &SavedPulls) -> Result<Option<PullsHistory>> {
    let url = game.config::<Config>()?.pulls_history_url;
    let (Some(link), Some(account)) = (newest_link()?, last_user()?) else {
        return Ok(None);
    };
    let query = record_query(&link)?;
    let mut banners = Vec::new();
    for (id, name, hard_pity) in BANNERS {
        let first_page = format!("{url}/char?{query}&pool_type={id}");
        let records = records(&first_page, |record| {
            saved.covers(&account, id, &record.pull("Operator"))
        })?;
        banners.push(BannerPulls {
            banner: Banner {
                id: id.to_string(),
                name: name.to_string(),
                top_rarity: TOP_RARITY,
                hard_pity,
                pulls_per_pity: 1,
            },
            pulls: records.iter().map(|r| r.pull("Operator")).collect(),
        });
    }
    let weapons = records(&format!("{url}/weapon?{query}"), |record| {
        saved.covers(&account, &record.weapon_banner().id, &record.pull("Weapon"))
    })?;
    banners.extend(weapon_banners(&weapons));
    Ok(Some(PullsHistory { account, banners }))
}

fn weapon_banners(records: &[Record]) -> Vec<BannerPulls> {
    let mut banners: Vec<BannerPulls> = Vec::new();
    for record in records {
        let banner = record.weapon_banner();
        let pull = record.pull("Weapon");
        match banners.iter_mut().find(|b| b.banner.id == banner.id) {
            Some(known) => known.pulls.push(pull),
            None => banners.push(BannerPulls {
                banner,
                pulls: vec![pull],
            }),
        }
    }
    banners
}

fn records(first_page: &str, already_saved: impl Fn(&Record) -> bool) -> Result<Vec<Record>> {
    let mut records: Vec<Record> = Vec::new();
    let mut page = Page::load(first_page)?;
    loop {
        let last = page.list.last().map(|record| record.seq_id.clone());
        let pulls = page.list.into_iter();
        records.extend(pulls.filter(|record| !record.kind.starts_with("gift")));
        let Some(last) = last.filter(|_| page.has_more) else {
            return Ok(records);
        };
        if records.last().is_some_and(&already_saved) {
            return Ok(records);
        }
        page = Page::load(&format!("{first_page}&seq_id={last}"))?;
    }
}

fn record_query(link: &str) -> Result<String> {
    let params: HashMap<&str, &str> = link
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .collect();
    let param = |name: &str| {
        params
            .get(name)
            .copied()
            .with_context(|| format!("the history link has no {name}"))
    };
    Ok(format!(
        "lang={}&token={}&server_id={}",
        param("lang")?,
        param("u8_token")?,
        param("server")?
    ))
}

fn last_user() -> Result<Option<String>> {
    let users = user_folder::list(USERS)?.unwrap_or_default();
    Ok(users
        .into_iter()
        .filter(|entry| entry.dir && entry.name.bytes().all(|b| b.is_ascii_digit()))
        .max_by_key(|entry| entry.modified)
        .map(|entry| entry.name))
}

fn newest_link() -> Result<Option<String>> {
    let Some(cache) = user_folder::read(CACHE_ENTRIES)? else {
        return Ok(None);
    };
    Ok(cache
        .get(HEADER_SIZE..)
        .unwrap_or_default()
        .chunks(BLOCK_SIZE)
        .enumerate()
        .filter_map(|(block, start)| {
            let key = start.get(KEY_AT..)?;
            let page = key.windows(PAGE.len()).position(|part| part == PAGE)?;
            let created = start.get(CREATED_AT..)?.first_chunk()?;
            let query = HEADER_SIZE + block * BLOCK_SIZE + KEY_AT + page + PAGE.len();
            Some((u64::from_le_bytes(*created), query))
        })
        .max()
        .map(|(_, query)| {
            let end = |b: &u8| !b.is_ascii_graphic();
            let query = cache[query..].split(end).next().unwrap_or_default();
            String::from_utf8_lossy(query).into_owned()
        }))
}

impl Page {
    fn load(url: &str) -> Result<Self> {
        let Answer { code, msg, data } =
            Request::get(url).wait_ms(WAIT_MS).send()?.check()?.json()?;
        match data {
            Some(page) if code == 0 => Ok(page),
            _ => bail!("the history server refused: {msg} ({code})"),
        }
    }
}

impl Record {
    fn pull(&self, kind: &str) -> Pull {
        Pull {
            item: self.item_id.clone(),
            name: self.item_name.clone(),
            kind: kind.to_string(),
            rarity: self.rarity,
            time: utc_time(self.gacha_ts),
            skips_pity: self.is_free,
        }
    }

    fn weapon_banner(&self) -> Banner {
        let (id, name) = match self.rerun() {
            Some(rerun) => (
                format!("{}_{rerun}", self.pool_id),
                format!("{} #{rerun}", self.pool_name),
            ),
            None => (self.pool_id.clone(), self.pool_name.clone()),
        };
        Banner {
            id,
            name,
            top_rarity: TOP_RARITY,
            hard_pity: WEAPON_HARD_PITY,
            pulls_per_pity: WEAPONS_PER_ISSUE,
        }
    }

    fn rerun(&self) -> Option<u64> {
        let version = match &self.pool_version {
            Value::String(text) => text.parse().ok(),
            version => version.as_u64(),
        };
        version.filter(|&version| version > 0 && self.pool_type == "rerun")
    }
}

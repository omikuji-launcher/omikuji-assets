use std::collections::{BTreeMap, HashMap};

use omikuji_module::Game;
use omikuji_module::anyhow::{Context, Result, bail};
use omikuji_module::folder;
use omikuji_module::http::Request;
use omikuji_module::pulls::{Banner, BannerPulls, Pull, PullsHistory};
use serde::{Deserialize, Serialize};

const LOGS: &str = "Client/Saved/Logs";
const NEWEST_LOG: &str = "Client.log";
const LOGS_TO_SEARCH: usize = 5;
const PAGE: &str = "/aki/gacha/index.html#/record?";
const TOP_RARITY: u8 = 5;
const RARITY_COLORS: [(u8, &str); 2] = [(5, "#f5c451"), (4, "#b48cff")];

const BANNERS: [(u8, &str, u32); 7] = [
    (1, "Featured Resonator", 80),
    (2, "Featured Weapon", 80),
    (3, "Standard Resonator", 80),
    (4, "Standard Weapon", 80),
    (5, "Beginner", 50),
    (6, "Beginner's Choice", 80),
    (7, "Beginner's Choice (Giveback)", 80),
];

#[derive(Deserialize)]
struct Config {
    pulls_history_url: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Query<'a> {
    player_id: &'a str,
    card_pool_id: &'a str,
    card_pool_type: u8,
    server_id: &'a str,
    language_code: &'a str,
    record_id: &'a str,
}

#[derive(Deserialize)]
struct Answer {
    code: i64,
    #[serde(default)]
    message: String,
    data: Option<Vec<Record>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    resource_id: u64,
    quality_level: u8,
    resource_type: String,
    name: String,
    time: String,
}

pub fn rarity_colors() -> BTreeMap<u8, String> {
    RARITY_COLORS
        .map(|(rarity, color)| (rarity, color.to_string()))
        .into()
}

pub fn supported(game: &Game) -> bool {
    game.config::<Config>().is_ok()
}

pub fn history(game: &Game) -> Result<Option<PullsHistory>> {
    let url = game.config::<Config>()?.pulls_history_url;
    let Some(link) = newest_link()? else {
        return Ok(None);
    };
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
    let account = param("player_id")?;
    let mut banners = Vec::new();
    for (kind, name, hard_pity) in BANNERS {
        let records = Query {
            player_id: account,
            card_pool_id: param("resources_id")?,
            card_pool_type: kind,
            server_id: param("svr_id")?,
            language_code: param("lang")?,
            record_id: param("record_id")?,
        }
        .send(&url)?;
        banners.push(BannerPulls {
            banner: Banner {
                id: kind.to_string(),
                name: name.to_string(),
                top_rarity: TOP_RARITY,
                hard_pity,
                pulls_per_pity: 1,
            },
            pulls: records.into_iter().map(Record::into_pull).collect(),
        });
    }
    Ok(Some(PullsHistory {
        account: account.to_string(),
        banners,
    }))
}

fn newest_link() -> Result<Option<String>> {
    let mut logs: Vec<String> = folder::list(LOGS)?
        .into_iter()
        .flatten()
        .map(|entry| entry.name)
        .filter(|name| name.starts_with("Client-backup-") && name.ends_with(".log"))
        .collect();
    logs.push(NEWEST_LOG.to_string());
    for log in logs.iter().rev().take(LOGS_TO_SEARCH) {
        let Some(scrambled) = folder::read(&format!("{LOGS}/{log}"))? else {
            continue;
        };
        if let Some(link) = last_link(scrambled) {
            return Ok(Some(link));
        }
    }
    Ok(None)
}

fn last_link(mut log: Vec<u8>) -> Option<String> {
    for byte in &mut log {
        *byte ^= if *byte & 1 == 1 { 0xA5 } else { 0xEF };
    }
    let text = String::from_utf8_lossy(&log);
    let (_, after) = text.rsplit_once(PAGE)?;
    let ends = |c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '\\' | ',' | '}');
    after.split(ends).next().map(str::to_string)
}

impl Query<'_> {
    fn send(&self, url: &str) -> Result<Vec<Record>> {
        let Answer {
            code,
            message,
            data,
        } = Request::post(url)
            .header("Content-Type", "application/json")
            .body(serde_json::to_vec(self)?)
            .send()?
            .check()?
            .json()?;
        if code != 0 {
            bail!("the history server refused: {message} ({code})");
        }
        Ok(data.unwrap_or_default())
    }
}

impl Record {
    fn into_pull(self) -> Pull {
        Pull {
            item: self.resource_id.to_string(),
            name: self.name,
            kind: self.resource_type,
            rarity: self.quality_level,
            time: self.time,
            skips_pity: false,
        }
    }
}

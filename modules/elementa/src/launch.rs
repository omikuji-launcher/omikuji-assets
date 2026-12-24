use kit::hex;
use omikuji_module::anyhow::{Result, bail};
use omikuji_module::packs::Effect;
use omikuji_module::{Game, unix_time};
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::lys;

const SHARED_MEMORY_SIZE: usize = 0x800;
const UDID_LEN: usize = 36;

#[derive(Deserialize)]
struct Config {
    shm_prefix: String,
    release_env: String,
}

pub fn params(game: &Game, game_dir: &str, extra_args: Vec<String>) -> Result<Effect> {
    let config: Config = game.config()?;
    let mapping = format!(
        "{}{}",
        config.shm_prefix,
        lys::random_uuid().replace('-', "")
    );
    let now = unix_time();
    let payload = json!({
        "account": "",
        "env": config.release_env,
        "InstallDir": format!("{game_dir}\\SDKGamedata\\Paks"),
        "SubPlatform": "",
        "Ticket": format!("|||{}|{}", utc_stamp(now), lys::sign_key()),
        "Timestamp": now,
        "TrackId": "",
        "DeviceUDID": udid(game_dir),
    });
    let payload = lys::encrypt_b64(payload.to_string().as_bytes());
    if payload.len() >= SHARED_MEMORY_SIZE {
        bail!(
            "the launch payload is {} bytes and the shared memory holds {SHARED_MEMORY_SIZE}",
            payload.len()
        );
    }
    let mut args = vec![
        format!("{game_dir}\\{}", game.exe.replace('/', "\\")),
        format!("-Key={}", lys::encrypt_b64(mapping.as_bytes())),
        "-ClickId=".to_string(),
    ];
    args.extend(extra_args);
    Ok(Effect {
        args,
        env: [
            ("SHMWRAP_NAME", mapping),
            ("SHMWRAP_DATA", payload),
            ("SHMWRAP_SIZE", SHARED_MEMORY_SIZE.to_string()),
            ("SHMWRAP_CWD", game_dir.to_string()),
        ]
        .into_iter()
        .map(|(key, value)| (key.to_string(), value))
        .collect(),
    })
}

fn udid(game_dir: &str) -> String {
    let mut digest = hex::encode(&Sha256::digest(game_dir.as_bytes()));
    digest.truncate(UDID_LEN);
    digest
}

fn utc_stamp(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rest = secs % 86_400;
    let (year, month, day) = civil_date(days);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}.000",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

fn civil_date(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

use kit::plan::remote_file;
use kit::zip::{Part, RemoteZip};
use omikuji_module::anyhow::Result;
use omikuji_module::folder;
use omikuji_module::plan::{Archive, Hash, Job, Plan, TextFile};
use omikuji_module::{Game, Update};

use crate::api::{Channel, ChannelSdk, Config, Region, SdkPackage};

const CONFIG: &str = "config.ini";
const SDK_VERSION: &str = "sdk_version=";
const DELETE_LIST: &str = "deletefiles.txt";

pub fn sdk(region: &Region, game: &Game) -> Result<Option<(Channel, ChannelSdk)>> {
    let Some(channel) = game.config::<Config>()?.channel else {
        return Ok(None);
    };
    let sdk = region.channel_sdk(&channel)?;
    Ok(Some((channel, sdk)))
}

pub fn update(region: &Region, game: &Game, version: &str) -> Result<Option<Update>> {
    let Some((_, sdk)) = sdk(region, game)? else {
        return Ok(None);
    };
    if installed_sdk()?.as_deref() == Some(sdk.version.as_str()) {
        return Ok(None);
    }
    Ok(Some(Update {
        download_bytes: sdk.package.size,
        can_diff: true,
        delta_supported: true,
        pre_download: false,
        version: version.to_string(),
    }))
}

pub fn add(region: &Region, game: &Game, job: &Job, plan: &mut Plan) -> Result<()> {
    let Some((channel, sdk)) = sdk(region, game)? else {
        return Ok(());
    };
    let updating = matches!(job, Job::Update { .. });
    if !updating || installed_sdk()?.as_deref() != Some(sdk.version.as_str()) {
        let package = &sdk.package;
        let part = remote_file(plan, &package.url, package.size, Hash::md5(&package.md5))?;
        plan.archives.push(Archive {
            id: "channel-sdk".to_string(),
            parts: vec![part],
            password: None,
            into: String::new(),
        });
        plan.delete.extend(deleted_by(package)?);
    }
    plan.writes.push(TextFile {
        path: CONFIG.to_string(),
        text: config_ini(&channel, &plan.version, &sdk.version),
    });
    Ok(())
}

fn deleted_by(package: &SdkPackage) -> Result<Vec<String>> {
    let parts = [Part {
        url: package.url.clone(),
        size: package.size,
    }];
    let Some(list) = RemoteZip::new(&parts).read_entry(DELETE_LIST)? else {
        return Ok(Vec::new());
    };
    Ok(String::from_utf8_lossy(&list)
        .lines()
        .map(|line| line.trim().replace('\\', "/"))
        .filter(|line| !line.is_empty())
        .chain([DELETE_LIST.to_string()])
        .collect())
}

fn config_ini(channel: &Channel, game_version: &str, sdk_version: &str) -> String {
    format!(
        "[General]\nchannel={}\ncps={}\ngame_version={game_version}\n{SDK_VERSION}{sdk_version}\nsub_channel={}\n",
        channel.channel, channel.cps, channel.sub_channel
    )
}

fn installed_sdk() -> Result<Option<String>> {
    let Some(bytes) = folder::read(CONFIG)? else {
        return Ok(None);
    };
    Ok(String::from_utf8_lossy(&bytes)
        .lines()
        .find_map(|line| line.trim().strip_prefix(SDK_VERSION))
        .map(str::to_string))
}

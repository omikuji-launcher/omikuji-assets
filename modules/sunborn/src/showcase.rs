use kit::path::join;
use kit::showcase::{filled, short_date};
use omikuji_module::Game;
use omikuji_module::anyhow::Result;
use omikuji_module::showcase::{Background, Banner, News, NewsTab, Post};

use crate::api::{Config, PostItem, Site};

const TABS: [(&str, &str); 2] = [("4", "Events"), ("3", "Notices")];

pub fn background(game: &Game, _locale: &str) -> Result<Option<Background>> {
    let config = Config::of(game)?;
    let Some(image) = filled(config.release()?.art.image) else {
        return Ok(None);
    };
    let video = config.video().unwrap_or_default();
    Ok(Some(Background { image, video }))
}

pub fn news(game: &Game, _locale: &str) -> Result<News> {
    let config = Config::of(game)?;
    Ok(News {
        banners: config
            .banners()?
            .into_iter()
            .map(|banner| Banner {
                image: banner.image,
                link: filled(banner.link),
            })
            .collect(),
        tabs: config.site.as_ref().map_or(Ok(Vec::new()), tabs)?,
    })
}

fn tabs(site: &Site) -> Result<Vec<NewsTab>> {
    TABS.into_iter()
        .map(|(kind, title)| {
            Ok(NewsTab {
                title: title.to_string(),
                posts: site
                    .posts(kind)?
                    .into_iter()
                    .map(|item| post(site, item))
                    .collect(),
            })
        })
        .collect()
}

fn post(site: &Site, item: PostItem) -> Post {
    let page = join(&[&site.url, "NewsInfo"]);
    let day = item.date.split(' ').next().unwrap_or_default();
    Post {
        link: format!("{page}?typeId={}&id={}", item.kind, item.id),
        date: short_date(day),
        title: item.title,
    }
}

use kit::showcase::{filled, languages};
use omikuji_module::Game;
use omikuji_module::anyhow::Result;
use omikuji_module::showcase::{Background, Banner, News, NewsTab, Post};

use crate::api::{ImageLink, Region};

const LANGUAGES: [&str; 15] = [
    "en-us", "zh-cn", "zh-tw", "de-de", "es-es", "fr-fr", "id-id", "it-it", "ja-jp", "ko-kr",
    "pt-pt", "ru-ru", "th-th", "tr-tr", "vi-vn",
];

const TABS: [(&str, &str); 3] = [
    ("POST_TYPE_ACTIVITY", "Events"),
    ("POST_TYPE_ANNOUNCE", "Notices"),
    ("POST_TYPE_INFO", "News"),
];

pub fn background(game: &Game, locale: &str) -> Result<Option<Background>> {
    let art = Region::of(game)?.backgrounds(language(locale))?;
    Ok(art.into_iter().next().map(|art| Background {
        image: art.background.url,
        video: art.video.and_then(|video| filled(video.url)),
    }))
}

pub fn news(game: &Game, locale: &str) -> Result<News> {
    let content = Region::of(game)?.content(language(locale))?;
    let tabs = TABS
        .into_iter()
        .map(|(kind, title)| NewsTab {
            title: title.to_string(),
            posts: content
                .posts
                .iter()
                .filter(|post| post.kind == kind)
                .map(|post| Post {
                    title: post.title.clone(),
                    link: post.link.clone(),
                    date: post.date.clone(),
                })
                .collect(),
        })
        .filter(|tab| !tab.posts.is_empty())
        .collect();
    let banners = content
        .banners
        .into_iter()
        .map(|banner| {
            let ImageLink { url, link } = banner.image;
            Banner {
                image: url,
                link: filled(link),
            }
        })
        .collect();
    Ok(News { banners, tabs })
}

fn language(locale: &str) -> &'static str {
    languages(locale, &LANGUAGES)[0]
}

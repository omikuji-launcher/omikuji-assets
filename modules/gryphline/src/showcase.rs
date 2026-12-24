use kit::showcase::{date_of, filled, languages};
use omikuji_module::Game;
use omikuji_module::anyhow::Result;
use omikuji_module::showcase::{Background, Banner, News, NewsTab, Post};

use crate::api::{Announcement, Api, Tab};

const LANGUAGES: [&str; 14] = [
    "en-us", "zh-cn", "zh-tw", "de-de", "es-mx", "fr-fr", "id-id", "it-it", "ja-jp", "ko-kr",
    "pt-br", "ru-ru", "th-th", "vi-vn",
];

pub fn background(game: &Game, locale: &str) -> Result<Option<Background>> {
    let api = Api::of(game)?;
    for language in languages(locale, &LANGUAGES) {
        let art = api.art(language)?;
        if !art.url.is_empty() {
            return Ok(Some(Background {
                image: art.url,
                video: filled(art.video_url),
            }));
        }
    }
    Ok(None)
}

pub fn news(game: &Game, locale: &str) -> Result<News> {
    let api = Api::of(game)?;
    for language in languages(locale, &LANGUAGES) {
        let (banners, tabs) = api.news(language)?;
        if !banners.is_empty() || !tabs.is_empty() {
            return Ok(News {
                banners: banners
                    .into_iter()
                    .map(|banner| Banner {
                        image: banner.url,
                        link: filled(banner.jump_url),
                    })
                    .collect(),
                tabs: tabs.into_iter().map(news_tab).collect(),
            });
        }
    }
    Ok(News::default())
}

fn news_tab(tab: Tab) -> NewsTab {
    NewsTab {
        title: tab.name,
        posts: tab.announcements.into_iter().map(post).collect(),
    }
}

fn post(announcement: Announcement) -> Post {
    Post {
        title: announcement.content,
        link: announcement.jump_url,
        date: date_of(announcement.start_ts),
    }
}

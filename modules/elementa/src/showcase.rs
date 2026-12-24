use kit::showcase::{date_of, filled, languages};
use omikuji_module::anyhow::Result;
use omikuji_module::showcase::{Background, Banner, News, NewsTab, Post};
use omikuji_module::{Game, unix_time_ms};

use crate::api::{Api, Article, Slot};

pub fn background(game: &Game, locale: &str) -> Result<Option<Background>> {
    let art = running(Api::of(game)?.template()?.modules.main_thumbnail, locale);
    Ok(art.into_iter().next().map(|(_, art)| Background {
        image: art.cdn,
        video: None,
    }))
}

pub fn news(game: &Game, locale: &str) -> Result<News> {
    let modules = Api::of(game)?.template()?.modules;
    Ok(News {
        banners: running(modules.carousel, locale)
            .into_iter()
            .map(|(_, slide)| Banner {
                image: slide.image.cdn,
                link: filled(slide.image.link),
            })
            .collect(),
        tabs: [
            ("Events", modules.active),
            ("Notices", modules.announcements),
            ("News", modules.info),
        ]
        .into_iter()
        .map(|(title, articles)| NewsTab {
            title: title.to_string(),
            posts: running(articles, locale).into_iter().map(post).collect(),
        })
        .filter(|tab| !tab.posts.is_empty())
        .collect(),
    })
}

fn post((start, article): (Option<u64>, Article)) -> Post {
    Post {
        title: article.content,
        link: article.link,
        date: start.map(date_of).unwrap_or_default(),
    }
}

fn running<T>(mut slots: Vec<Slot<T>>, locale: &str) -> Vec<(Option<u64>, T)> {
    let now = unix_time_ms();
    slots.retain(|slot| {
        slot.start_time.is_none_or(|start| start <= now)
            && slot.end_time.is_none_or(|end| now < end)
    });
    slots.sort_by_key(|slot| slot.sort);
    slots
        .into_iter()
        .filter_map(|mut slot| {
            let offered: Vec<_> = slot.langs.keys().map(String::as_str).collect();
            let language = languages(locale, &offered).first()?.to_string();
            Some((slot.start_time, slot.langs.remove(&language)?))
        })
        .collect()
}

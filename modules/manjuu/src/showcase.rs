use kit::showcase::{filled, short_date};
use omikuji_module::Game;
use omikuji_module::anyhow::Result;
use omikuji_module::showcase::{Background, Banner, News, NewsTab, Post};

use crate::api::{Api, Article};

const BACKGROUND: &str = "1";
const BANNERS: &str = "2";
const TABS: [(&str, &str); 3] = [("1", "News"), ("3", "Events"), ("2", "Notices")];

pub fn background(game: &Game, _locale: &str) -> Result<Option<Background>> {
    let mut media = Api::of(game)?.content()?.media_content_map;
    let art = media.remove(BACKGROUND).unwrap_or_default();
    Ok(art.into_iter().next().map(|art| Background {
        image: art.image,
        video: None,
    }))
}

pub fn news(game: &Game, _locale: &str) -> Result<News> {
    let mut content = Api::of(game)?.content()?;
    Ok(News {
        banners: content
            .media_content_map
            .remove(BANNERS)
            .unwrap_or_default()
            .into_iter()
            .map(|banner| Banner {
                image: banner.image,
                link: filled(banner.link_url),
            })
            .collect(),
        tabs: TABS
            .into_iter()
            .filter_map(|(kind, title)| {
                let articles = content.txt_content_map.remove(kind)?;
                Some(NewsTab {
                    title: title.to_string(),
                    posts: articles.into_iter().map(post).collect(),
                })
            })
            .collect(),
    })
}

fn post(article: Article) -> Post {
    Post {
        title: article.title,
        link: article.link_url,
        date: short_date(&article.publish_date),
    }
}

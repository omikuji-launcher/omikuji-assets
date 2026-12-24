use kit::path::join;
use kit::showcase::{date_of, languages};
use omikuji_module::Game;
use omikuji_module::anyhow::{Context, Result, bail};
use omikuji_module::http::Request;
use omikuji_module::showcase::{Background, Banner, News, NewsTab, Post};
use serde::Deserialize;

use crate::api::{Art, Channel, Config};

const ARTICLES: &str = "https://api.onstove.com/cwms/v3.0/article_group/BOARD";
const COMMUNITY: &str = "https://page.onstove.com";
const POSTS: &str = "8";

#[derive(Deserialize)]
struct Envelope {
    code: i64,
    message: String,
    value: Option<Board>,
}

#[derive(Deserialize)]
struct Board {
    list: Vec<Article>,
}

#[derive(Deserialize)]
struct Article {
    article_id: String,
    title: String,
    media_thumbnail_url: Option<String>,
    create_datetime: u64,
}

pub fn background(game: &Game, _locale: &str) -> Result<Option<Background>> {
    let Art { image, video } = Config::of(game)?.art;
    Ok(Some(Background { image, video }))
}

pub fn news(game: &Game, locale: &str) -> Result<News> {
    let config = Config::of(game)?;
    let channel = config.channel(locale)?;
    let link = |article: &Article| {
        join(&[
            COMMUNITY,
            &config.community,
            &channel.key,
            "view",
            &article.article_id,
        ])
    };
    let events = articles(channel.events)?;
    let banners = events
        .iter()
        .filter_map(|event| {
            let image = event.media_thumbnail_url.as_ref()?;
            Some(Banner {
                image: format!("https:{image}"),
                link: Some(link(event)),
            })
        })
        .collect();
    let boards = [
        ("Events", events),
        ("Updates", articles(channel.updates)?),
        ("Notices", articles(channel.notices)?),
    ];
    let tabs = boards
        .into_iter()
        .map(|(title, articles)| NewsTab {
            title: title.to_string(),
            posts: articles
                .into_iter()
                .map(|article| Post {
                    link: link(&article),
                    date: date_of(article.create_datetime),
                    title: article.title.trim().to_string(),
                })
                .collect(),
        })
        .collect();
    Ok(News { banners, tabs })
}

impl Config {
    fn channel(&self, locale: &str) -> Result<&Channel> {
        let offered: Vec<_> = self.channels.iter().map(|c| c.language.as_str()).collect();
        languages(locale, &offered)
            .first()
            .and_then(|language| self.channels.iter().find(|c| c.language == *language))
            .context("no news channel for this language")
    }
}

fn articles(board: u32) -> Result<Vec<Article>> {
    let answer: Envelope = Request::get(format!("{ARTICLES}/{board}/article/list"))
        .query("sort_type_code", "LATEST")
        .query("page", "1")
        .query("size", POSTS)
        .send()?
        .check()?
        .json()?;
    match answer.value {
        Some(board) if answer.code == 0 => Ok(board.list),
        _ => bail!("stove answered {}: {}", answer.code, answer.message),
    }
}

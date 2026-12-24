use kit::showcase::{date_of, languages};
use omikuji_module::Game;
use omikuji_module::anyhow::{Context, Result, bail};
use omikuji_module::http::Request;
use omikuji_module::showcase::{Background, Banner, News, NewsTab, Post};
use serde::Deserialize;
use serde_json::json;

use crate::api::{Art, Config, Feed, Feeds, Site};

const ARTICLES: &str = "https://na-community.playerinfinite.com/api/gpts.information_feeds_svr.InformationFeedsSvr/GetContentByLabel";
const POSTS: u32 = 8;

#[derive(Deserialize)]
struct Envelope {
    code: i64,
    msg: String,
    data: Option<Content>,
}

#[derive(Deserialize)]
struct Content {
    #[serde(default)]
    info_content: Vec<Article>,
}

#[derive(Deserialize)]
struct Article {
    content_id: String,
    title: String,
    #[serde(deserialize_with = "kit::de::number")]
    pub_timestamp: u64,
    #[serde(default)]
    pic_urls: Vec<String>,
}

pub fn background(game: &Game) -> Result<Option<Background>> {
    let Art { image, video } = Config::of(game)?.art;
    Ok(Some(Background { image, video }))
}

pub fn news(game: &Game, locale: &str) -> Result<News> {
    let feeds = Config::of(game)?.news;
    let site = feeds.site(locale)?;
    let link = |article: &Article| format!("{}{}", site.article, article.content_id);
    let banners = feeds
        .articles(&feeds.banners, site)?
        .into_iter()
        .filter_map(|article| {
            Some(Banner {
                image: article.pic_urls.first()?.clone(),
                link: Some(link(&article)),
            })
        })
        .collect();
    let mut tabs = Vec::new();
    for feed in &feeds.tabs {
        let posts = feeds
            .articles(feed, site)?
            .into_iter()
            .map(|article| Post {
                link: link(&article),
                date: date_of(article.pub_timestamp * 1000),
                title: article.title.trim().to_string(),
            })
            .collect();
        tabs.push(NewsTab {
            title: feed.title.clone(),
            posts,
        });
    }
    Ok(News { banners, tabs })
}

impl Feeds {
    fn site(&self, locale: &str) -> Result<&Site> {
        let offered: Vec<_> = self.sites.iter().map(|s| s.language.as_str()).collect();
        languages(locale, &offered)
            .first()
            .and_then(|language| self.sites.iter().find(|s| s.language == *language))
            .context("no news site for this language")
    }

    fn articles(&self, feed: &Feed, site: &Site) -> Result<Vec<Article>> {
        let question = json!({
            "get_num": POSTS,
            "offset": 0,
            "primary_label_id": feed.primary,
            "secondary_label_id": feed.secondary,
            "content_class": 0,
        });
        let answer: Envelope = Request::post(ARTICLES)
            .header("Content-Type", "application/json")
            .header("X-GameId", self.game_id.as_str())
            .header("X-AreaId", self.area_id.as_str())
            .header("X-Source", "pc_web")
            .header("X-Language", site.language.as_str())
            .body(question.to_string())
            .send()?
            .check()?
            .json()?;
        match answer.data {
            Some(content) if answer.code == 0 => Ok(content.info_content),
            _ => bail!("the news api answered {}: {}", answer.code, answer.msg),
        }
    }
}

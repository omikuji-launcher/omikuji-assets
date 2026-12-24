use kit::showcase::{filled, languages, short_date};
use omikuji_module::Game;
use omikuji_module::anyhow::Result;
use omikuji_module::http::Request;
use omikuji_module::showcase::{Background, Banner, News, NewsTab, Post};
use serde::Deserialize;

use crate::api::get;

const LANGUAGES: [&str; 10] = [
    "en", "zh-Hans", "zh-Hant", "de", "es", "fr", "ja", "ko", "pt-BR", "th",
];
const VIDEO: u8 = 2;

#[derive(Deserialize)]
struct Config {
    launcher: Launcher,
}

#[derive(Deserialize)]
struct Launcher {
    host: String,
    id: String,
    server: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum LauncherIndex {
    Nested { config: LauncherConfig },
    Flat(LauncherConfig),
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LauncherConfig {
    function_code: FunctionCode,
}

#[derive(Deserialize)]
struct FunctionCode {
    background: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Art {
    background_file: String,
    background_file_type: u8,
    #[serde(default)]
    first_frame_image: String,
}

#[derive(Deserialize)]
struct Information {
    guidance: Option<Guidance>,
    #[serde(default)]
    slideshow: Vec<Slide>,
}

#[derive(Deserialize)]
struct Guidance {
    activity: Section,
    notice: Section,
    news: Section,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Section {
    title: String,
    function_switch: u8,
    contents: Vec<Article>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Article {
    content: String,
    jump_url: String,
    time: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Slide {
    url: String,
    jump_url: String,
}

pub fn background(game: &Game, locale: &str) -> Result<Option<Background>> {
    Ok(Launcher::of(game)?
        .art(locale)?
        .map(|(_, art)| art.into_background()))
}

pub fn news(game: &Game, locale: &str) -> Result<News> {
    let launcher = Launcher::of(game)?;
    let Some((language, _)) = launcher.art(locale)? else {
        return Ok(News::default());
    };
    let Information {
        guidance,
        slideshow,
    } = get(&format!(
        "{}/information/{language}.json",
        launcher.folder("app")
    ))?;
    Ok(News {
        banners: slideshow
            .into_iter()
            .map(|slide| Banner {
                image: slide.url,
                link: filled(slide.jump_url),
            })
            .collect(),
        tabs: guidance
            .into_iter()
            .flat_map(|guidance| [guidance.activity, guidance.notice, guidance.news])
            .filter(|section| section.function_switch == 1 && !section.contents.is_empty())
            .map(Section::into_tab)
            .collect(),
    })
}

impl Launcher {
    fn of(game: &Game) -> Result<Self> {
        Ok(game.config::<Config>()?.launcher)
    }

    fn folder(&self, section: &str) -> String {
        let Self { host, id, server } = self;
        match server {
            Some(server) => format!("{host}/{section}/{id}/{server}"),
            None => format!("{host}/{id}"),
        }
    }

    fn index_url(&self) -> String {
        match self.server {
            Some(_) => format!("{}/index.json", self.folder("game")),
            None => format!("{}/launcher/{}/index.json", self.host, self.id),
        }
    }

    fn art(&self, locale: &str) -> Result<Option<(&'static str, Art)>> {
        let code = get::<LauncherIndex>(&self.index_url())?.background_code();
        let folder = self.folder("game");
        for language in languages(locale, &LANGUAGES) {
            let response =
                Request::get(format!("{folder}/background/{code}/{language}.json")).send()?;
            if response.status != 404 {
                return Ok(Some((language, response.check()?.json()?)));
            }
        }
        Ok(None)
    }
}

impl LauncherIndex {
    fn background_code(self) -> String {
        let (Self::Nested { config } | Self::Flat(config)) = self;
        config.function_code.background
    }
}

impl Art {
    fn into_background(self) -> Background {
        if self.background_file_type == VIDEO {
            Background {
                image: self.first_frame_image,
                video: Some(self.background_file),
            }
        } else {
            Background {
                image: self.background_file,
                video: None,
            }
        }
    }
}

impl Section {
    fn into_tab(self) -> NewsTab {
        NewsTab {
            title: self.title,
            posts: self
                .contents
                .into_iter()
                .map(|article| Post {
                    title: article.content,
                    link: article.jump_url,
                    date: short_date(&article.time),
                })
                .collect(),
        }
    }
}

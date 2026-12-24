use kit::showcase::{date_of, filled, short_date};
use omikuji_module::Game;
use omikuji_module::anyhow::Result;
use omikuji_module::showcase::{Background, Banner, News, NewsTab, Post};

use crate::api::{Api, BannerItem, Notice, NoticeGroup, SiteGroup, SiteRow};

pub fn background(game: &Game, _locale: &str) -> Result<Option<Background>> {
    let image = filled(Api::of(game)?.background()?);
    Ok(image.map(|image| Background { image, video: None }))
}

pub fn news(game: &Game, _locale: &str) -> Result<News> {
    let operations = Api::of(game)?.operations()?;
    let site_groups = operations.site_news.and_then(|news| news.data);
    let site_tabs = site_groups
        .map(|groups| groups.news)
        .unwrap_or_default()
        .into_iter()
        .map(site_tab);
    let notice_tabs = operations
        .notices
        .unwrap_or_default()
        .into_iter()
        .map(notice_tab);
    Ok(News {
        banners: operations
            .banners
            .unwrap_or_default()
            .into_iter()
            .filter(BannerItem::is_running)
            .map(|banner| Banner {
                image: banner.banner_img,
                link: filled(banner.jump_url),
            })
            .collect(),
        tabs: site_tabs.chain(notice_tabs).collect(),
    })
}

fn site_tab(group: SiteGroup) -> NewsTab {
    NewsTab {
        title: capitalized(&group.type_label),
        posts: group.rows.into_iter().map(site_post).collect(),
    }
}

fn site_post(row: SiteRow) -> Post {
    Post {
        title: row.title,
        link: row.link,
        date: date_of(row.publish_time),
    }
}

fn notice_tab(group: NoticeGroup) -> NewsTab {
    NewsTab {
        title: group.notice_type,
        posts: group
            .notice_detail_list
            .into_iter()
            .map(notice_post)
            .collect(),
    }
}

fn notice_post(notice: Notice) -> Post {
    Post {
        title: notice.notice_title,
        link: notice.jump_url,
        date: short_date(&notice.notice_time),
    }
}

fn capitalized(label: &str) -> String {
    let mut chars = label.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().collect::<String>() + &chars.as_str().to_lowercase())
        .unwrap_or_default()
}

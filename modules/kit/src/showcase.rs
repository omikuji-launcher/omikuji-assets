//! Helpers for the art and news of a publisher's launcher.

use time::OffsetDateTime;

/// The languages to ask a publisher for, best match first.
/// English and simplified Chinese follow when they are offered.
///
/// ```ignore
/// assert_eq!(kit::showcase::languages("ja_JP", &["en-us", "ja-jp"]), ["ja-jp", "en-us"]);
/// ```
pub fn languages<'a>(locale: &str, offered: &[&'a str]) -> Vec<&'a str> {
    let mut found = Vec::new();
    for wanted in [locale, "en_US", "zh_CN"] {
        if let Some(language) = matching(wanted, offered)
            && !found.contains(&language)
        {
            found.push(language);
        }
    }
    found
}

fn matching<'a>(locale: &str, offered: &[&'a str]) -> Option<&'a str> {
    offered
        .iter()
        .copied()
        .find(|tag| spoken(tag) == spoken(locale) && is_traditional(tag) == is_traditional(locale))
}

fn spoken(tag: &str) -> &str {
    tag.split(['-', '_']).next().unwrap_or_default()
}

fn is_traditional(tag: &str) -> bool {
    tag.split(['-', '_'])
        .any(|part| ["tw", "hk", "mo", "hant"].contains(&part.to_ascii_lowercase().as_str()))
}

/// `None` for the empty strings apis send in place of a missing link.
pub fn filled(text: String) -> Option<String> {
    Some(text).filter(|text| !text.is_empty())
}

/// The month and day of a written date, so `2026/12/22`, `12-22` and `12.22` all read `12/22`.
pub fn short_date(written: &str) -> String {
    let parts: Vec<_> = written.split(['/', '-', '.']).collect();
    parts[parts.len().saturating_sub(2)..].join("/")
}

/// A unix time in milliseconds as a UTC time, like `2026-12-22T21:28:27Z`.
pub fn utc_time(unix_ms: u64) -> String {
    OffsetDateTime::from_unix_timestamp((unix_ms / 1000) as i64)
        .map(|at| {
            let (date, (hour, minute, second)) = (at.date(), at.to_hms());
            format!(
                "{:04}-{:02}-{:02}T{hour:02}:{minute:02}:{second:02}Z",
                date.year(),
                u8::from(date.month()),
                date.day()
            )
        })
        .unwrap_or_default()
}

/// The month and day of a unix time in milliseconds, like `12/22`.
pub fn date_of(unix_ms: u64) -> String {
    OffsetDateTime::from_unix_timestamp((unix_ms / 1000) as i64)
        .map(|at| format!("{:02}/{:02}", u8::from(at.month()), at.day()))
        .unwrap_or_default()
}

/// Joins paths or url parts with single `/` between them.
/// Slashes at the edges of each part and empty parts are dropped.
///
/// ```ignore
/// assert_eq!(kit::path::join(&["https://cdn.example/", "/a/b", ""]), "https://cdn.example/a/b");
/// ```
pub fn join(parts: &[&str]) -> String {
    parts
        .iter()
        .map(|part| part.trim_matches('/'))
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("/")
}

/// The Windows path of a file inside `game_dir`.
pub fn windows(game_dir: &str, path: &str) -> String {
    format!("{game_dir}\\{}", path.replace('/', "\\"))
}

/// Percent-encodes a path for use in a url and keeps its `/`.
pub fn url_encode(path: &str) -> String {
    let mut encoded = String::with_capacity(path.len());
    for byte in path.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                encoded.push(byte.into());
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

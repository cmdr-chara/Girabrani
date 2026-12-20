//! User-initiated iTunes Search lookup for a user-editable query.
use std::time::Duration;

fn get(url: &str, limit: u64) -> Option<Vec<u8>> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .into();
    agent
        .get(url)
        .call()
        .ok()?
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()
        .ok()
}

pub fn artwork_search(term: &str, album: bool) -> Option<String> {
    let entity = if album { "album" } else { "song" };
    let mut url = String::from("https://itunes.apple.com/search?term=");
    use std::fmt::Write;
    for byte in term.trim().chars().take(256).collect::<String>().bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            url.push(byte as char);
        } else {
            write!(url, "%{byte:02X}").ok()?;
        }
    }
    write!(url, "&media=music&entity={entity}&limit=6&country=IT").ok()?;
    String::from_utf8(get(&url, 256 * 1024)?).ok()
}

pub fn artwork_image(url: &str, full: bool) -> Option<Vec<u8>> {
    let (host, path) = url.strip_prefix("https://")?.split_once('/')?;
    if !host.ends_with(".mzstatic.com")
        || !host
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'.')
        || !path.starts_with("image/thumb/")
    {
        return None;
    }
    if full {
        get(&url.replace("100x100", "600x600"), 2 * 1024 * 1024)
    } else {
        get(url, 128 * 1024)
    }
}

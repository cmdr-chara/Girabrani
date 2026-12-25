//! LRCLIB, asked only for the song on screen and only when the listener turned it on.
use std::{
    fmt::Write,
    sync::Mutex,
    time::{Duration, Instant},
};

const AGENT: &str = concat!(
    "Girabrani v",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/cmdr-chara/Girabrani)"
);
const LIMIT: u64 = 2 * 1024 * 1024;

pub struct LyricsQuery {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub duration_ms: u32,
}

#[derive(Debug, PartialEq)]
pub enum LyricsAnswer {
    /// The record as LRCLIB sends it, in JSON.
    Found(String),
    Missing,
    /// No answer this time. Another try later may work.
    Unavailable,
}

/// When LRCLIB said to come back.
static REST: Mutex<Option<Instant>> = Mutex::new(None);

pub fn online_lyrics(query: &LyricsQuery) -> LyricsAnswer {
    // An album named differently there hides the song, so ask again without it.
    match ask(query, query.album.as_deref()) {
        LyricsAnswer::Missing if query.album.is_some() => {
            std::thread::sleep(Duration::from_millis(250));
            ask(query, None)
        }
        answer => answer,
    }
}

fn ask(query: &LyricsQuery, album: Option<&str>) -> LyricsAnswer {
    let mut rest = REST.lock().unwrap();
    if rest.is_some_and(|until| Instant::now() < until) {
        return LyricsAnswer::Unavailable;
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .http_status_as_error(false)
        .user_agent(AGENT)
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .into();
    let Ok(mut response) = agent.get(address(query, album)).call() else {
        return LyricsAnswer::Unavailable;
    };
    match response.status().as_u16() {
        200 => response
            .body_mut()
            .with_config()
            .limit(LIMIT)
            .read_to_string()
            .map_or(LyricsAnswer::Unavailable, LyricsAnswer::Found),
        404 => LyricsAnswer::Missing,
        429 | 503 => {
            let seconds = response
                .headers()
                .get("retry-after")
                .and_then(|value| value.to_str().ok()?.trim().parse().ok())
                .unwrap_or(60_u64)
                .clamp(1, 3600);
            // A little more than asked, so players held back together do not return together.
            let spread = u64::from(std::process::id() % 30) * 10 * seconds;
            *rest = Some(Instant::now() + Duration::from_millis(seconds * 1000 + spread));
            LyricsAnswer::Unavailable
        }
        _ => LyricsAnswer::Unavailable,
    }
}

fn address(query: &LyricsQuery, album: Option<&str>) -> String {
    let mut url = String::from("https://lrclib.net/api/get?track_name=");
    escape(&query.title, &mut url);
    url.push_str("&artist_name=");
    escape(&query.artist, &mut url);
    if let Some(album) = album {
        url.push_str("&album_name=");
        escape(album, &mut url);
    }
    let seconds = (query.duration_ms + 500) / 1000;
    if (1..=3600).contains(&seconds) {
        let _ = write!(url, "&duration={seconds}");
    }
    url
}

fn escape(value: &str, url: &mut String) {
    for byte in value
        .trim()
        .chars()
        .take(256)
        .collect::<String>()
        .into_bytes()
    {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            url.push(byte as char);
        } else {
            let _ = write!(url, "%{byte:02X}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_escaped_and_the_duration_is_rounded() {
        let query = LyricsQuery {
            title: "Zitti & buoni".into(),
            artist: "Måneskin".into(),
            album: None,
            duration_ms: 194_600,
        };
        assert_eq!(
            address(&query, Some("Teatro d'ira")),
            "https://lrclib.net/api/get?track_name=Zitti%20%26%20buoni\
             &artist_name=M%C3%A5neskin&album_name=Teatro%20d%27ira&duration=195"
        );
    }
}

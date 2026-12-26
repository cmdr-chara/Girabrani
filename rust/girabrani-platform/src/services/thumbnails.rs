use super::Video;
use std::time::Duration;
use url::Url;

pub(super) fn thumbnail_url(id: &str, raw: &str) -> Option<Url> {
    let url = Url::parse(raw).ok()?;
    if url.scheme() != "https"
        || !matches!(
            url.host_str(),
            Some("i.ytimg.com" | "i1.ytimg.com" | "i2.ytimg.com" | "i3.ytimg.com" | "i4.ytimg.com")
        )
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || !url.path().starts_with(&format!("/vi/{id}/"))
    {
        return None;
    }
    Some(url)
}

impl Video {
    /// Public YouTube thumbnails never receive account credentials.
    pub fn thumbnail_bytes(&self) -> Option<Vec<u8>> {
        let url = thumbnail_url(self.id.as_deref()?, self.thumbnail.as_deref()?)?;
        static AGENT: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
        let agent = AGENT.get_or_init(|| {
            ureq::Agent::config_builder()
                .https_only(true)
                .max_redirects(0)
                .timeout_global(Some(Duration::from_secs(5)))
                .build()
                .into()
        });
        let mut response = agent.get(url.as_str()).call().ok()?;
        if response.status() != 200 {
            return None;
        }
        response
            .body_mut()
            .with_config()
            .limit(512 * 1024)
            .read_to_vec()
            .ok()
    }
}

#[cfg(test)]
#[test]
fn thumbnails_only_from_youtube_for_the_given_video() {
    let parse = |url| thumbnail_url("M7lc1UVf-VE", url);
    assert!(parse("https://i.ytimg.com/vi/M7lc1UVf-VE/mqdefault.jpg").is_some());
    for url in [
        "https://i.ytimg.com.example.org/vi/M7lc1UVf-VE/default.jpg",
        "https://i.ytimg.com/vi/other/default.jpg",
        "http://i.ytimg.com/vi/M7lc1UVf-VE/default.jpg",
        "https://i.ytimg.com:8080/vi/M7lc1UVf-VE/default.jpg",
    ] {
        assert!(parse(url).is_none());
    }
}

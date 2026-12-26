use super::{Service, Video};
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
        download(&url)
    }
}

pub(super) fn artwork(service: Service, raw: &str) -> Option<Vec<u8>> {
    download(&artwork_url(service, raw)?)
}

fn artwork_url(service: Service, raw: &str) -> Option<Url> {
    if raw.len() > 2048 {
        return None;
    }
    let url = Url::parse(&raw.replace("{w}", "360").replace("{h}", "360")).ok()?;
    let host = url.host_str()?;
    let allowed = match service {
        Service::Apple => host.ends_with(".mzstatic.com"),
        Service::Tidal => host == "resources.tidal.com",
        Service::YouTube => matches!(
            host,
            "i.ytimg.com" | "yt3.ggpht.com" | "yt3.googleusercontent.com"
        ),
    };
    (allowed
        && url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none())
    .then_some(url)
}

#[test]
fn artwork_uses_only_the_services_own_https_cdn() {
    let url = artwork_url(
        Service::Apple,
        "https://is1-ssl.mzstatic.com/a/{w}x{h}bb.jpg",
    )
    .unwrap();
    assert_eq!(url.path(), "/a/360x360bb.jpg");
    assert!(artwork_url(Service::Tidal, url.as_str()).is_none());
    for raw in [
        "http://resources.tidal.com/a",
        "https://resources.tidal.com.evil.org/a",
        "https://a@resources.tidal.com/a",
        "https://resources.tidal.com:8443/a",
    ] {
        assert!(artwork_url(Service::Tidal, raw).is_none());
    }
}

fn download(url: &Url) -> Option<Vec<u8>> {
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

//! Player URLs are rebuilt from IDs. API tokens never enter web views.
use super::{CatalogPlaylist, identifier};
use serde_json::Value;
use std::time::{Duration, Instant};
use url::Url;
use zeroize::Zeroizing;

mod apple_search;
mod saved;
pub use saved::YouTubeImport;
mod tidal_search;
mod youtube;
mod youtube_edits;
pub use apple_search::public_apple_search;
pub use youtube::public_youtube_search;
pub use youtube::{Video, VideoFeed, VideoPage};
pub use youtube_edits::{YouTubeEdit, YouTubeEditor};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Service {
    YouTube,
    Apple,
    Tidal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountError {
    AlreadyAdded,
    GoogleConfiguration,
    Unauthorized,
    Quota,
    Unavailable,
    Limit,
}

use AccountError::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogHit {
    pub title: String,
    pub artist: String,
    pub link: String,
    pub duration: Option<u64>,
    pub artwork: Option<String>,
}

pub struct Account {
    service: Service,
    bearer: Zeroizing<String>,
    music_user: Option<Zeroizing<String>>,
    playlists: Vec<Playlist>,
}

#[derive(Clone)]
struct Playlist {
    saved: bool,
    name: String,
    artwork: Option<String>,
    link: String,
    source: Option<CatalogPlaylist>,
}

fn secret(value: String) -> Result<Zeroizing<String>, AccountError> {
    let value = Zeroizing::new(value);
    if value.is_empty() || value.len() > 16384 || !value.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(Unauthorized);
    }
    Ok(value)
}

impl Account {
    /// Offline playlists for UI tests and captures, using the normal provider link builders.
    #[cfg(feature = "fixtures")]
    pub fn fixture(service: Service, names: &[&str]) -> Self {
        use serde_json::json;
        let playlists = names
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let item = match service {
                    Service::YouTube => json!({
                        "id": format!("PLfixture{i}"), "snippet": { "title": name }
                    }),
                    Service::Apple => json!({
                        "id": format!("p.fixture{i}"), "type": "library-playlists",
                        "attributes": { "name": name }
                    }),
                    Service::Tidal => json!({
                        "id": format!("fixture{i}"), "type": "playlists",
                        "attributes": { "name": name }
                    }),
                };
                service.playlist(&item).expect("valid fixture playlist")
            })
            .collect();
        Self {
            service,
            bearer: Zeroizing::default(),
            music_user: None,
            playlists,
        }
    }

    pub fn playlist_artwork(&self, i: usize) -> Option<Vec<u8>> {
        super::thumbnails::artwork(self.service, self.playlists.get(i)?.artwork.as_deref()?)
    }

    pub fn service(&self) -> Service {
        self.service
    }

    pub fn playlists(&self) -> impl ExactSizeIterator<Item = &str> {
        self.playlists.iter().map(|list| list.name.as_str())
    }

    pub fn link(&self, index: usize) -> Option<&str> {
        Some(&self.playlists.get(index)?.link)
    }

    pub fn tracks(&self, index: usize) -> Result<Vec<(String, String)>, AccountError> {
        let source = self
            .playlists
            .get(index)
            .and_then(|it| it.source.as_ref())
            .ok_or(Unavailable)?;
        source.collect(self.fetch())
    }

    fn fetch(&self) -> impl FnMut(&Url) -> Result<Value, AccountError> + '_ {
        fetch_pages(
            self.service,
            "Authorization",
            &self.bearer,
            self.music_user.as_ref().map(|v| v.as_str()),
        )
    }
}

impl Service {
    fn public_key(self) -> Option<Zeroizing<String>> {
        let key = match self {
            Self::Apple => "GIRABRANI_APPLE_MUSIC_TOKEN",
            Self::YouTube => "GIRABRANI_YOUTUBE_API_KEY",
            Self::Tidal => return None,
        };
        secret(std::env::var(key).ok()?).ok()
    }

    pub fn public_search_configured(self) -> bool {
        self.public_key().is_some()
    }

    pub fn web_search(self, term: &str) -> Option<String> {
        let term = term.trim();
        if term.is_empty() || term.len() > 512 || term.contains(char::is_control) {
            return None;
        }
        let (base, param) = match self {
            Self::Apple => ("https://music.apple.com/search", "term"),
            Self::YouTube => ("https://music.youtube.com/search", "q"),
            Self::Tidal => ("https://tidal.com/search", "q"),
        };
        let mut url = Url::parse(base).ok()?;
        if self == Self::Tidal {
            url.path_segments_mut().ok()?.push(term);
        } else {
            url.query_pairs_mut().append_pair(param, term);
        }
        Some(url.into())
    }

    pub fn artwork(self, url: &str) -> Option<Vec<u8>> {
        super::thumbnails::artwork(self, url)
    }

    pub fn native_available(self) -> bool {
        match self {
            Self::Apple => super::apple::available(),
            Self::Tidal => false,
            #[cfg(target_os = "android")]
            Self::YouTube => true,
            #[cfg(any(target_os = "ios", target_env = "ohos"))]
            Self::YouTube => false,
            #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
            Self::YouTube => super::google::configured(),
        }
    }

    pub fn authorize(
        self,
        _open: impl FnOnce(String),
        active: impl Fn() -> bool,
    ) -> Result<Account, AccountError> {
        if !active() {
            return Err(Unauthorized);
        }
        let (user, developer) = match self {
            Self::Apple => {
                let (developer, user) = super::apple::authorize().ok_or(Unauthorized)?;
                (user, Some(developer))
            }
            Self::Tidal => return Err(Unauthorized),
            #[cfg(target_os = "android")]
            Self::YouTube => (crate::android::youtube_access(false)?, None),
            #[cfg(any(target_os = "ios", target_env = "ohos"))]
            Self::YouTube => return Err(Unauthorized),
            #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
            Self::YouTube => (
                super::google::authorize(_open, &active).ok_or(Unauthorized)?,
                None,
            ),
        };
        if !active() {
            return Err(Unauthorized);
        }
        self.connect(user, developer)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::YouTube => "YouTube Music",
            Self::Apple => "Apple Music",
            Self::Tidal => "TIDAL",
        }
    }

    fn endpoint(self) -> &'static str {
        match self {
            Self::YouTube => {
                "https://youtube.googleapis.com/youtube/v3/playlists?part=snippet&mine=true&maxResults=50"
            }
            Self::Apple => "https://api.music.apple.com/v1/me/library/playlists",
            Self::Tidal => {
                "https://openapi.tidal.com/v2/playlists?filter%5Bowners.id%5D=me&include=coverArt"
            }
        }
    }

    /// Only accept a session after a successful authenticated library request.
    pub fn connect(self, user: String, developer: Option<String>) -> Result<Account, AccountError> {
        let user = secret(user)?;
        let (mut bearer, music_user) = match (self, developer) {
            (Self::Apple, Some(key)) => (secret(key)?, Some(user)),
            (Self::YouTube | Self::Tidal, None) => (user, None),
            _ => return Err(Unauthorized),
        };
        bearer.insert_str(0, "Bearer ");
        let mut account = Account {
            service: self,
            bearer,
            music_user,
            playlists: Vec::new(),
        };
        let playlists = self.collect(self.endpoint(), account.fetch(), |v, included| {
            let mut playlist = self.playlist(v)?;
            if self == Service::Tidal
                && let Some(id) = tidal_search::cover_id(v)
            {
                playlist.artwork = included
                    .as_array()
                    .and_then(|items| {
                        items
                            .iter()
                            .find(|item| item["type"] == "artworks" && item["id"] == id)
                    })
                    .and_then(tidal_search::artwork);
            }
            Some(playlist)
        })?;
        account.playlists = playlists;
        Ok(account)
    }

    fn playlist(self, item: &Value) -> Option<Playlist> {
        let id = item["id"].as_str()?;
        let attrs = &item["attributes"];
        let (name, link, source) = match self {
            Self::YouTube if identifier(id) => (
                item["snippet"]["title"].as_str()?,
                format!("https://music.youtube.com/playlist?list={id}"),
                Some(CatalogPlaylist::youtube(id)),
            ),
            Self::Apple
                if item["type"] == "library-playlists" && identifier(id.strip_prefix("p.")?) =>
            {
                (
                    attrs["name"].as_str()?,
                    format!("https://music.apple.com/library/playlist/{id}"),
                    Some(CatalogPlaylist::apple_library(id)),
                )
            }
            Self::Tidal if item["type"] == "playlists" && identifier(id) => (
                attrs["name"].as_str()?,
                format!("https://tidal.com/browse/playlist/{id}"),
                None,
            ),
            _ => return None,
        };
        let name = name.trim();
        if name.is_empty() || name.len() > 1024 {
            return None;
        }
        Some(Playlist {
            saved: false,
            name: name.replace(['\r', '\n'], " "),
            artwork: match self {
                Self::Apple => attrs["artwork"]["url"].as_str(),
                Self::YouTube => item["snippet"]["thumbnails"]["medium"]["url"].as_str(),
                Self::Tidal => None,
            }
            .map(str::to_owned),
            link,
            source,
        })
    }

    pub(super) fn collect<T>(
        self,
        url: &str,
        mut fetch: impl FnMut(&Url) -> Result<Value, AccountError>,
        parse: impl Fn(&Value, &Value) -> Option<T>,
    ) -> Result<Vec<T>, AccountError> {
        let base = Url::parse(url).map_err(|_| Unavailable)?;
        let mut page = base.clone();
        let mut seen = std::collections::HashSet::new();
        let mut rows = Vec::new();
        for _ in 0..100 {
            if !seen.insert(page.clone()) {
                return Err(Unavailable);
            }
            let response = fetch(&page)?;
            let (items, next) = match self {
                Self::YouTube => (&response["items"], &response["nextPageToken"]),
                Self::Apple => (&response["data"], &response["next"]),
                Self::Tidal => (&response["data"], &response["links"]["next"]),
            };
            let items = items.as_array().ok_or(Unavailable)?;
            if items.len() + rows.len() > 5000 {
                return Err(Limit);
            }
            for item in items {
                rows.push(parse(item, &response["included"]).ok_or(Unavailable)?);
            }
            if next.is_null() {
                return Ok(rows);
            }
            let cursor = next
                .as_str()
                .filter(|v| !v.is_empty() && v.len() <= 4096)
                .ok_or(Unavailable)?;
            page = base.clone();
            match self {
                Self::YouTube => {
                    page.query_pairs_mut().append_pair("pageToken", cursor);
                }
                Self::Apple => {
                    let link = base.join(cursor).map_err(|_| Unavailable)?;
                    if link.origin() != base.origin() || link.path() != base.path() {
                        return Err(Unavailable);
                    }
                    page.set_query(Some(link.query().ok_or(Unavailable)?));
                }
                Self::Tidal => {
                    // TIDAL may omit /v2 and the owner filter. Copy just the cursor.
                    let link = base.join(cursor).map_err(|_| Unavailable)?;
                    if link.origin() != base.origin()
                        || !matches!(link.path(), "/v2/playlists" | "/playlists")
                    {
                        return Err(Unavailable);
                    }
                    let (_, value) = link
                        .query_pairs()
                        .find(|(key, _)| key == "page[cursor]")
                        .ok_or(Unavailable)?;
                    page.query_pairs_mut().append_pair("page[cursor]", &value);
                }
            }
        }
        Err(Limit)
    }
}

fn sensitive(value: &str) -> Result<ureq::http::HeaderValue, AccountError> {
    let mut header = ureq::http::HeaderValue::from_str(value).map_err(|_| Unauthorized)?;
    header.set_sensitive(true);
    Ok(header)
}

const MAX_ERROR_BYTES: u64 = 16 * 1024;

fn youtube_quota_error(response: &Value) -> bool {
    let error = &response["error"];
    error["status"] == "RESOURCE_EXHAUSTED"
        || ["errors", "details"]
            .iter()
            .filter_map(|&key| error[key].as_array())
            .flatten()
            .any(|entry| {
                matches!(
                    entry["reason"].as_str(),
                    Some(
                        "quotaExceeded"
                            | "dailyLimitExceeded"
                            | "rateLimitExceeded"
                            | "userRateLimitExceeded"
                            | "QUOTA_EXCEEDED"
                            | "RATE_LIMIT_EXCEEDED"
                    )
                )
            })
}

fn response_error(service: Service, status: u16, body: &mut ureq::Body) -> AccountError {
    match (service, status) {
        (Service::YouTube, 429) => Quota,
        (Service::YouTube, 403) => {
            let error = body
                .with_config()
                .limit(MAX_ERROR_BYTES)
                .read_to_vec()
                .ok()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok());
            if error.as_ref().is_some_and(youtube_quota_error) {
                Quota
            } else {
                Unauthorized
            }
        }
        (_, 401 | 403) => Unauthorized,
        _ => Unavailable,
    }
}

pub(super) fn fetch_pages<'a>(
    service: Service,
    name: &'static str,
    value: &'a str,
    user: Option<&'a str>,
) -> impl FnMut(&Url) -> Result<Value, AccountError> + 'a {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .into();
    let start = Instant::now();
    let origin = Url::parse(service.endpoint()).unwrap().origin();
    move |url| {
        // A simulated account has no bearer and must stay offline even on an explicit tap.
        #[cfg(feature = "fixtures")]
        if value.is_empty() {
            return Err(Unauthorized);
        }
        if url.origin() != origin || start.elapsed() > Duration::from_secs(60) {
            return Err(Unavailable);
        }
        let mut request = agent.get(url.as_str()).header(name, sensitive(value)?);
        if let Some(token) = user {
            if service != Service::Apple {
                return Err(Unauthorized);
            }
            request = request.header("Music-User-Token", sensitive(token)?);
        }
        if service == Service::Tidal {
            request = request.header("Accept", "application/vnd.api+json");
        }
        let mut response = request.call().map_err(|_| Unavailable)?;
        let status = response.status().as_u16();
        if status != 200 {
            return Err(response_error(service, status, response.body_mut()));
        }
        let bytes = response
            .body_mut()
            .with_config()
            .limit(4 * 1024 * 1024)
            .read_to_vec()
            .map_err(|_| Unavailable)?;
        serde_json::from_slice(&bytes).map_err(|_| Unavailable)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn web_search_keeps_terms_on_provider_origins() {
        for (service, host) in [
            (Service::Apple, "music.apple.com"),
            (Service::YouTube, "music.youtube.com"),
            (Service::Tidal, "tidal.com"),
        ] {
            assert!(service.web_search(" ").is_none());
            let url = Url::parse(&service.web_search("Caffè /?&x=1#part").unwrap()).unwrap();
            assert_eq!(url.host_str(), Some(host));
            assert!(url.fragment().is_none());
            assert!(url.query_pairs().count() <= 1);
        }
    }
    use super::*;
    use serde_json::json;

    #[cfg(feature = "fixtures")]
    #[test]
    fn account_fixtures_keep_playlist_order_and_never_fetch() {
        for service in [Service::YouTube, Service::Apple, Service::Tidal] {
            let account = Account::fixture(service, &["Sera", "Alba"]);
            assert_eq!(account.playlists().collect::<Vec<_>>(), ["Sera", "Alba"]);
            assert_ne!(account.link(0), account.link(1));
            assert!(account.playlist_artwork(0).is_none());
            let url = Url::parse(service.endpoint()).unwrap();
            assert_eq!(account.fetch()(&url), Err(Unauthorized));
        }
    }

    #[test]
    fn youtube_distinguishes_quota_from_permissions() {
        for reason in [
            "quotaExceeded",
            "dailyLimitExceeded",
            "rateLimitExceeded",
            "userRateLimitExceeded",
        ] {
            let response = json!({"error":{"errors":[{"reason":"forbidden"},{"reason":reason}]}});
            let mut body = ureq::Body::builder().data(response.to_string());
            assert_eq!(response_error(Service::YouTube, 403, &mut body), Quota);
        }
        for (status, fixture, expected) in [
            (429, "", Quota),
            (403, r#"{"error":{"status":"RESOURCE_EXHAUSTED"}}"#, Quota),
            (
                403,
                r#"{"error":{"details":[{"reason":"RATE_LIMIT_EXCEEDED"}]}}"#,
                Quota,
            ),
            (
                403,
                r#"{"error":{"errors":[{"reason":"insufficientPermissions"}],"message":"quotaExceeded"}}"#,
                Unauthorized,
            ),
            (403, "invalid JSON", Unauthorized),
            (
                401,
                r#"{"error":{"errors":[{"reason":"authError"}]}}"#,
                Unauthorized,
            ),
            (503, "", Unavailable),
        ] {
            let mut body = ureq::Body::builder().data(fixture);
            assert_eq!(
                response_error(Service::YouTube, status, &mut body),
                expected
            );
        }
    }

    #[test]
    fn quota_parsing_is_bounded_and_youtube_only() {
        let fixture = r#"{"error":{"errors":[{"reason":"quotaExceeded"}]}}"#;
        let mut body = ureq::Body::builder().data(fixture);
        assert_eq!(response_error(Service::Apple, 403, &mut body), Unauthorized);
        let oversized = " ".repeat(MAX_ERROR_BYTES as usize) + fixture;
        let mut body = ureq::Body::builder().data(oversized);
        assert_eq!(
            response_error(Service::YouTube, 403, &mut body),
            Unauthorized
        );
    }

    #[test]
    fn tidal_preserves_owner_filter_and_only_opens_official_playlists() {
        let service = Service::Tidal;
        let lists = service.collect(service.endpoint(), |url| {
            assert_eq!(url.host_str(), Some("openapi.tidal.com"));
            assert!(url.query_pairs().any(|(k,v)| k == "filter[owners.id]" && v == "me"));
            if url.query_pairs().any(|(k,v)| k == "page[cursor]" && v == "abc&x") {
                Ok(json!({"data":[]}))
            } else {
                Ok(json!({"data":[{"type":"playlists","id":"a-b","attributes":{"name":"Night"}}],
                    "links":{"next":"/playlists?page[cursor]=abc%26x&filter[owners.id]=other"}}))
            }
        }, |v, _| service.playlist(v)).unwrap();
        assert_eq!(lists[0].link, "https://tidal.com/browse/playlist/a-b");
        assert!(lists[0].source.is_none());
    }

    #[test]
    fn private_library_uses_user_endpoint_and_never_trusts_supplied_urls() {
        let item = json!({"type":"library-playlists","id":"p.abc","attributes":{"name":"My songs"},"href":"https://example.org"});
        let playlist = Service::Apple.playlist(&item).unwrap();
        assert_eq!(
            playlist.link,
            "https://music.apple.com/library/playlist/p.abc"
        );
        let rows = playlist.source.unwrap().collect(|url| {
            assert_eq!(url.as_str(), "https://api.music.apple.com/v1/me/library/playlists/p.abc/tracks");
            Ok(json!({"data":[{"type":"library-songs","attributes":{"name":"A","artistName":"B"}}]}))
        }).unwrap();
        assert_eq!(rows, [("A".into(), "B".into())]);
        let yt = Service::YouTube;
        assert!(yt.endpoint().contains("mine=true"));
        assert!(
            yt.playlist(&json!({"id":"../x","snippet":{"title":"X"}}))
                .is_none()
        );
        let list = yt
            .playlist(&json!({"id":"PL123","snippet":{"title":"Private"}}))
            .unwrap();
        assert_eq!(list.link, "https://music.youtube.com/playlist?list=PL123");
        assert!(matches!(
            list.source.unwrap().collect(|_| Err(Unauthorized)),
            Err(Unauthorized)
        ));
    }

    #[test]
    fn secrets_are_scoped_and_invalid_credentials_fail_before_network() {
        assert!(sensitive("example").unwrap().is_sensitive());
        assert!(matches!(
            Service::Apple.connect("user".into(), None),
            Err(Unauthorized)
        ));
        assert!(matches!(
            Service::Tidal.connect("bad\nheader".into(), None),
            Err(Unauthorized)
        ));
        let url = Url::parse(Service::Apple.endpoint()).unwrap();
        assert_eq!(
            fetch_pages(Service::YouTube, "Authorization", "example", None)(&url),
            Err(Unavailable)
        );
    }
}

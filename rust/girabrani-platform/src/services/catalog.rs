//! Read playlist metadata on explicit request, never local file names or audio.
use super::account::{AccountError, Service, fetch_pages};
use serde_json::Value;
use url::Url;

#[derive(Clone)]
pub struct CatalogPlaylist(Provider);

#[derive(Clone)]
enum Provider {
    YouTube(String),
    Apple { store: String, id: String },
    AppleLibrary(String),
}

type Track = (String, String);
type Rows = Vec<Track>;
type ExtractTrack = fn(&Value) -> Option<Track>;

impl CatalogPlaylist {
    pub(super) fn youtube(id: &str) -> Self {
        Self(Provider::YouTube(id.into()))
    }

    pub(super) fn apple_library(id: &str) -> Self {
        Self(Provider::AppleLibrary(id.into()))
    }

    pub(super) fn apple(store: &str, id: &str) -> Self {
        Self(Provider::Apple {
            store: store.to_ascii_lowercase(),
            id: id.into(),
        })
    }

    fn credential(&self) -> Option<String> {
        let name = match self.0 {
            Provider::YouTube(_) => "GIRABRANI_YOUTUBE_API_KEY",
            Provider::Apple { .. } => "GIRABRANI_APPLE_MUSIC_TOKEN",
            Provider::AppleLibrary(_) => return None,
        };
        std::env::var(name).ok().filter(|v| !v.trim().is_empty())
    }

    pub fn configured(&self) -> bool {
        self.credential().is_some()
    }

    /// Run on a worker thread. A failed page never produces a partial draft.
    pub fn tracks(&self) -> Option<Rows> {
        let key = self.credential()?;
        let (service, name, value) = match self.0 {
            Provider::YouTube(_) => (Service::YouTube, "X-Goog-Api-Key", key),
            Provider::Apple { .. } => (Service::Apple, "Authorization", format!("Bearer {key}")),
            Provider::AppleLibrary(_) => return None,
        };
        self.collect(fetch_pages(service, name, &value, None)).ok()
    }

    pub(super) fn collect(
        &self,
        fetch: impl FnMut(&Url) -> Result<Value, AccountError>,
    ) -> Result<Rows, AccountError> {
        let (service, url, track): (_, _, ExtractTrack) = match &self.0 {
            Provider::YouTube(id) => (
                Service::YouTube,
                format!(
                    "https://youtube.googleapis.com/youtube/v3/playlistItems?part=snippet&maxResults=50&playlistId={id}"
                ),
                youtube_track,
            ),
            Provider::Apple { store, id } => (
                Service::Apple,
                format!("https://api.music.apple.com/v1/catalog/{store}/playlists/{id}/tracks"),
                apple_track,
            ),
            Provider::AppleLibrary(id) => (
                Service::Apple,
                format!("https://api.music.apple.com/v1/me/library/playlists/{id}/tracks"),
                apple_track,
            ),
        };
        service.collect(&url, fetch, |item, _| {
            let pair = track(item).unwrap_or_default();
            (pair.0.len() + pair.1.len() <= 4096).then_some(pair)
        })
    }
}

fn apple_track(item: &Value) -> Option<(String, String)> {
    if item["type"] != "songs" && item["type"] != "library-songs" {
        return None;
    }
    let attrs = &item["attributes"];
    Some((
        attrs["name"].as_str()?.into(),
        attrs["artistName"].as_str()?.into(),
    ))
}

fn youtube_track(item: &Value) -> Option<(String, String)> {
    let snippet = &item["snippet"];
    // channelTitle belongs to the playlist creator, not the recording.
    let channel = snippet["videoOwnerChannelTitle"].as_str()?;
    let artist = channel.strip_suffix(" - Topic").unwrap_or(channel);
    let title = snippet["title"].as_str()?;
    Some((
        title
            .strip_prefix(artist)
            .and_then(|s| s.strip_prefix(" - "))
            .unwrap_or(title)
            .into(),
        artist.into(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn youtube_uses_owner_and_keeps_skips_in_order() {
        let list = CatalogPlaylist::youtube("PL123");
        let rows = list.collect(|url| {
            assert_eq!(url.host_str(), Some("youtube.googleapis.com"));
            if url.query_pairs().any(|(k,v)| k == "pageToken" && v == "abc&x") {
                Ok(json!({"items":[{"snippet":{"title":"Artist - End","videoOwnerChannelTitle":"Artist"}}]}))
            } else {
                Ok(json!({"items":[{"snippet":{"title":"Intro","channelTitle":"Curator","videoOwnerChannelTitle":"Artist - Topic"}},{"snippet":{"title":"Private video","channelTitle":"Curator"}}],"nextPageToken":"abc&x"}))
            }
        }).unwrap();
        assert_eq!(
            rows,
            [
                ("Intro".into(), "Artist".into()),
                Default::default(),
                ("End".into(), "Artist".into())
            ]
        );
    }

    #[test]
    fn apple_reads_only_songs_and_follows_offsets() {
        let list = CatalogPlaylist::apple("IT", "pl.123");
        let rows = list.collect(|url| {
            assert_eq!(url.path(), "/v1/catalog/it/playlists/pl.123/tracks");
            if url.query() == Some("offset=1") {
                Ok(json!({"data":[{"type":"music-videos"}]}))
            } else {
                Ok(json!({"data":[{"type":"songs","attributes":{"name":"Intro","artistName":"Artist"}}],"next":"?offset=1"}))
            }
        }).unwrap();
        assert_eq!(
            rows,
            [("Intro".into(), "Artist".into()), Default::default()]
        );
    }

    #[test]
    fn no_partial_results_or_off_site_requests() {
        let list = CatalogPlaylist::apple("us", "pl.123");
        for next in [
            "https://example.org/?offset=1",
            "/another/path",
            "?offset=1",
        ] {
            assert!(
                list.collect(|url| {
                    assert_eq!(url.host_str(), Some("api.music.apple.com"));
                    assert!(url.path().ends_with("/tracks"));
                    Ok(json!({"data":[{}],"next":next}))
                })
                .is_err()
            );
        }
        assert!(list.collect(|_| Err(AccountError::Unavailable)).is_err());
        assert!(list.collect(|_| Ok(json!({"errors":[]}))).is_err());
    }
}

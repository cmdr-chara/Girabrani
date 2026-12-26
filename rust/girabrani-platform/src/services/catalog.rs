//! Read public playlist metadata on explicit request, never local file names or audio.
use serde_json::Value;
use std::time::{Duration, Instant};
use url::Url;

#[derive(Clone)]
pub struct CatalogPlaylist(Provider);

#[derive(Clone)]
enum Provider {
    YouTube(String),
    Apple { store: String, id: String },
}

type Track = (String, String);
type Rows = Vec<Track>;
type ExtractTrack = fn(&Value) -> Option<Track>;

impl CatalogPlaylist {
    pub(super) fn youtube(id: &str) -> Self {
        Self(Provider::YouTube(id.into()))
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
        };
        std::env::var(name).ok().filter(|v| !v.trim().is_empty())
    }

    pub fn configured(&self) -> bool {
        self.credential().is_some()
    }

    /// Run on a worker thread. A failed page never produces a partial draft.
    pub fn tracks(&self) -> Option<Rows> {
        let key = self.credential()?;
        let (name, value) = match self.0 {
            Provider::YouTube(_) => ("X-Goog-Api-Key", key),
            Provider::Apple { .. } => ("Authorization", format!("Bearer {key}")),
        };
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .https_only(true)
            .max_redirects(0)
            .timeout_global(Some(Duration::from_secs(15)))
            .build()
            .into();
        let start = Instant::now();
        self.collect(|url| {
            if start.elapsed() > Duration::from_secs(60) {
                return None;
            }
            let mut response = agent.get(url.as_str()).header(name, &value).call().ok()?;
            if response.status() != 200 {
                return None;
            }
            let bytes = response
                .body_mut()
                .with_config()
                .limit(4 * 1024 * 1024)
                .read_to_vec()
                .ok()?;
            serde_json::from_slice(&bytes).ok()
        })
    }

    fn collect(&self, mut fetch: impl FnMut(&Url) -> Option<Value>) -> Option<Rows> {
        let base = match &self.0 {
            Provider::YouTube(id) => Url::parse(&format!(
                "https://youtube.googleapis.com/youtube/v3/playlistItems?part=snippet&maxResults=50&playlistId={id}"
            )).ok()?,
            Provider::Apple { store, id } => Url::parse(&format!(
                "https://api.music.apple.com/v1/catalog/{store}/playlists/{id}/tracks"
            )).ok()?,
        };
        let mut page = base.clone();
        let mut seen = std::collections::HashSet::new();
        let mut rows = Vec::new();
        for _ in 0..100 {
            if !seen.insert(page.clone()) {
                return None;
            }
            let response = fetch(&page)?;
            let (items, next, track): (_, _, ExtractTrack) = match self.0 {
                Provider::YouTube(_) => ("items", "nextPageToken", youtube_track),
                Provider::Apple { .. } => ("data", "next", apple_track),
            };
            let items = response[items].as_array()?;
            if items.len() + rows.len() > 5000 {
                return None;
            }
            for item in items {
                let pair = track(item).unwrap_or_default();
                if pair.0.len() + pair.1.len() > 4096 {
                    return None;
                }
                rows.push(pair);
            }
            if response[next].is_null() {
                return Some(rows);
            }
            let cursor = response[next].as_str()?;
            if cursor.is_empty() || cursor.len() > 4096 {
                return None;
            }
            page = base.clone();
            match self.0 {
                Provider::YouTube(_) => {
                    page.query_pairs_mut().append_pair("pageToken", cursor);
                }
                Provider::Apple { .. } => {
                    // Rebuild on the original endpoint; never send a token to a returned URL.
                    let link = base.join(cursor).ok()?;
                    if link.origin() != base.origin() || link.path() != base.path() {
                        return None;
                    }
                    page.set_query(Some(link.query()?));
                }
            }
        }
        None
    }
}

fn apple_track(item: &Value) -> Option<(String, String)> {
    if item["type"] != "songs" {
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
                Some(json!({"items":[{"snippet":{"title":"Artist - End","videoOwnerChannelTitle":"Artist"}}]}))
            } else {
                Some(json!({"items":[{"snippet":{"title":"Intro","channelTitle":"Curator","videoOwnerChannelTitle":"Artist - Topic"}},{"snippet":{"title":"Private video","channelTitle":"Curator"}}],"nextPageToken":"abc&x"}))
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
                Some(json!({"data":[{"type":"music-videos"}]}))
            } else {
                Some(json!({"data":[{"type":"songs","attributes":{"name":"Intro","artistName":"Artist"}}],"next":"?offset=1"}))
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
                    Some(json!({"data":[{}],"next":next}))
                })
                .is_none()
            );
        }
        assert!(list.collect(|_| None).is_none());
        assert!(list.collect(|_| Some(json!({"errors":[]}))).is_none());
    }
}

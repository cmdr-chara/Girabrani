//! Shared music links. Never navigate a web view to user-supplied HTML or URLs.
use url::Url;

mod catalog;
pub use catalog::CatalogPlaylist;
mod account;
mod apple;
#[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
mod google;
pub use account::YouTubeImport;
pub use account::{Account, AccountError, CatalogHit, Service, Video, VideoFeed, VideoPage};
pub use account::{YouTubeEdit, YouTubeEditor};
pub use account::{public_apple_search, public_youtube_search};

mod thumbnails;
#[cfg(any(
    target_vendor = "apple",
    target_os = "android",
    windows,
    all(target_os = "linux", not(target_env = "ohos"))
))]
pub mod youtube_player;

#[cfg(target_vendor = "apple")]
pub fn close_stream() {
    unsafe extern "C" {
        fn girabrani_close_stream();
    }
    // Swift dispatches to the main thread and only dismisses its own sheet.
    unsafe { girabrani_close_stream() }
}

pub struct Stream {
    name: &'static str,
    link: String,
    playlist: Option<CatalogPlaylist>,
    #[cfg_attr(
        not(any(test, target_os = "macos", target_os = "ios", target_os = "android")),
        allow(dead_code)
    )]
    embed: String,
    #[cfg_attr(
        not(any(test, target_vendor = "apple", target_os = "android")),
        allow(dead_code)
    )]
    autoplay: bool,
}

fn number(id: &str) -> bool {
    !id.is_empty() && id.len() <= 20 && id.bytes().all(|b| b.is_ascii_digit())
}

fn identifier(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

impl Stream {
    /// Only request playback after an explicit press on a single video.
    pub fn youtube_video(id: &str) -> Option<Self> {
        let (link, embed) = Self::video(id)?;
        Some(Self {
            name: "YouTube",
            link: format!("https://www.youtube.com/{link}"),
            playlist: None,
            embed: format!("https://www.youtube.com/embed/{embed}"),
            autoplay: true,
        })
    }

    pub fn parse(input: &str) -> Option<Self> {
        let input = input.trim();
        if input.len() > 4096 || input.contains('\\') || input.contains(char::is_control) {
            return None;
        }
        let (scheme, rest) = input.split_once("://")?;
        if !scheme.eq_ignore_ascii_case("https") || rest.split('/').next()?.contains(['@', ':']) {
            return None;
        }
        let url = Url::parse(input).ok()?;
        if url.scheme() != "https"
            || url.port().is_some()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return None;
        }
        let host = url.host_str()?;
        let path: Vec<_> = url
            .path()
            .trim_end_matches('/')
            .split('/')
            .skip(1)
            .collect();
        let query = |key| {
            url.query_pairs()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.into_owned())
        };
        match host {
            "music.youtube.com" | "www.youtube.com" | "youtube.com" | "m.youtube.com"
            | "youtu.be" => {
                let mut playlist = None;
                let (link, embed) = match (host, path.as_slice()) {
                    ("youtu.be", [id]) => Self::video(id)?,
                    ("youtu.be", _) => return None,
                    (_, ["watch"]) => Self::video(&query("v")?)?,
                    (_, ["playlist"]) => {
                        let id = query("list")?;
                        if !identifier(&id) {
                            return None;
                        }
                        playlist = Some(CatalogPlaylist::youtube(&id));
                        (
                            format!("playlist?list={id}"),
                            format!("videoseries?list={id}"),
                        )
                    }
                    _ => return None,
                };
                let host = if host == "music.youtube.com" {
                    host
                } else {
                    "www.youtube.com"
                };
                Some(Self {
                    playlist,
                    autoplay: false,
                    name: if host == "music.youtube.com" {
                        "YouTube Music"
                    } else {
                        "YouTube"
                    },
                    link: format!("https://{host}/{link}"),
                    embed: format!("https://www.youtube.com/embed/{embed}"),
                })
            }
            "music.apple.com" => {
                let (store, kind, id) = match path.as_slice() {
                    [store, kind, _, id] | [store, kind, id] => (*store, *kind, *id),
                    _ => return None,
                };
                if store.len() != 2 || !store.bytes().all(|b| b.is_ascii_alphabetic()) {
                    return None;
                }
                match kind {
                    "song" | "album" if number(id) => {}
                    "playlist" if identifier(id.strip_prefix("pl.")?) => {}
                    _ => return None,
                }
                let mut resource = format!("{store}/{kind}/{id}");
                if kind == "album"
                    && let Some(track) = query("i")
                {
                    if !number(&track) {
                        return None;
                    }
                    resource.push_str(&format!("?i={track}"));
                }
                Some(Self {
                    playlist: (kind == "playlist").then(|| CatalogPlaylist::apple(store, id)),
                    name: "Apple Music",
                    autoplay: false,
                    link: format!("https://music.apple.com/{resource}"),
                    embed: format!("https://embed.music.apple.com/{resource}"),
                })
            }
            "tidal.com" | "www.tidal.com" | "listen.tidal.com" => {
                let (kind, id) = match path.as_slice() {
                    ["browse", kind, id] | [kind, id] => (*kind, *id),
                    ["album", album, "track", track] if number(album) => ("track", *track),
                    _ => return None,
                };
                match kind {
                    "track" | "album" if number(id) => {}
                    "playlist" if identifier(id) => {}
                    _ => return None,
                }
                Some(Self {
                    playlist: None,
                    name: "TIDAL",
                    autoplay: false,
                    link: format!("https://tidal.com/browse/{kind}/{id}"),
                    embed: format!("https://embed.tidal.com/{kind}s/{id}"),
                })
            }
            _ => None,
        }
    }

    fn video(id: &str) -> Option<(String, String)> {
        (id.len() == 11 && identifier(id)).then(|| (format!("watch?v={id}"), id.into()))
    }

    pub fn youtube_id(&self) -> Option<&str> {
        let id = self.embed.strip_prefix("https://www.youtube.com/embed/")?;
        (id.len() == 11 && identifier(id)).then_some(id)
    }

    pub fn name(&self) -> &'static str {
        self.name
    }

    pub fn link(&self) -> &str {
        &self.link
    }

    pub fn playlist(&self) -> Option<&CatalogPlaylist> {
        self.playlist.as_ref()
    }

    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
    pub fn open(&self) -> bool {
        #[cfg(target_os = "android")]
        return crate::android::open_stream(&self.html(), self.autoplay);
        #[cfg(target_vendor = "apple")]
        {
            unsafe extern "C" {
                fn girabrani_open_stream(html: *const u8, len: usize, autoplay: bool) -> bool;
            }
            let html = self.html();
            // The main-thread presenter copies these UTF-8 bytes before returning.
            unsafe { girabrani_open_stream(html.as_ptr(), html.len(), self.autoplay) }
        }
    }

    #[cfg(any(test, target_os = "macos", target_os = "ios", target_os = "android"))]
    fn html(&self) -> String {
        let (params, permission) = if self.autoplay {
            ("?autoplay=1&amp;playsinline=1", "autoplay; ")
        } else {
            ("", "")
        };
        let origin = Url::parse(&self.embed)
            .unwrap()
            .origin()
            .ascii_serialization();
        format!(
            r#"<!doctype html><html><head><meta name="viewport" content="width=device-width,initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; frame-src {origin}; base-uri 'none'">
<meta name="referrer" content="strict-origin-when-cross-origin">
<style>html,body,iframe{{background:#111;margin:0;border:0;display:block;width:100%;height:100%}}</style>
</head><body><iframe title="{}" src="{}{params}" allow="{permission}encrypted-media; fullscreen" allowfullscreen
sandbox="allow-scripts allow-same-origin allow-forms allow-popups allow-popups-to-escape-sandbox"></iframe></body></html>"#,
            self.name, self.embed
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autoplay_only_on_explicit_video_selection() {
        let selected = Stream::youtube_video("M7lc1UVf-VE").unwrap();
        assert!(selected.html().contains("?autoplay=1&amp;playsinline=1"));
        assert!(selected.html().contains("allow=\"autoplay;"));
        assert!(
            !Stream::parse(selected.link())
                .unwrap()
                .html()
                .contains("autoplay")
        );
        assert!(Stream::youtube_video("M7lc1UVf-VE?autoplay=1").is_none());
    }

    #[test]
    fn rebuilds_embeds_without_sharing_tracking_parameters() {
        for (link, embed) in [
            (
                "music.youtube.com/watch?v=Aa-123456_7&si=secret&list=PL123",
                "www.youtube.com/embed/Aa-123456_7",
            ),
            (
                "youtu.be/Aa-123456_7?t=45",
                "www.youtube.com/embed/Aa-123456_7",
            ),
            (
                "music.youtube.com/playlist?list=PL123-abc",
                "www.youtube.com/embed/videoseries?list=PL123-abc",
            ),
            (
                "music.apple.com/it/album/ciao/123?i=234&l=en",
                "embed.music.apple.com/it/album/123?i=234",
            ),
            (
                "music.apple.com/us/playlist/abc/pl.u-abc",
                "embed.music.apple.com/us/playlist/pl.u-abc",
            ),
            (
                "music.apple.com/us/song/name/123",
                "embed.music.apple.com/us/song/123",
            ),
            ("tidal.com/browse/track/321?u", "embed.tidal.com/tracks/321"),
            (
                "tidal.com/album/123/track/321",
                "embed.tidal.com/tracks/321",
            ),
            (
                "listen.tidal.com/playlist/a-b",
                "embed.tidal.com/playlists/a-b",
            ),
        ] {
            let stream = Stream::parse(&format!(" https://{link} ")).unwrap();
            assert_eq!(stream.embed, format!("https://{embed}"));
            assert!(stream.html().contains(&format!("src=\"https://{embed}\"")));
            assert_eq!(Stream::parse(stream.link()).unwrap().embed, stream.embed);
            assert!(!stream.link().contains("secret"));
        }
    }

    #[test]
    fn rejects_untrusted_or_incomplete_links() {
        for input in [
            "file:///tmp/song",
            "http://tidal.com/track/123",
            "https://tidal.com:444/track/123",
            "https://tidal.com:443/track/123",
            "https://@tidal.com/track/123",
            "https://ti\ndal.com/track/123",
            "https:tidal.com/track/123",
            "https://tidal.com.evil.test/track/123",
            "https://example.org@tidal.com/track/123",
            "https://music.youtube.com/watch?v=bad",
            "https://music.youtube.com/playlist?list=a%22%20src%3D",
            "https://music.apple.com/us/album/name/42?i=1%22",
            "https://music.apple.com/us/artist/name/42",
            "https://tidal.com/track/1%2f2",
            "https://tidal.com/playlist/a\\b",
        ] {
            assert!(Stream::parse(input).is_none(), "{input}");
        }
    }
}

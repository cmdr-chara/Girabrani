//! Read one page at a time. Only the source list owns the pagination token.
use super::{Account, AccountError, Service, identifier};
use AccountError::{Limit, Unavailable};
use serde_json::Value;
use url::Url;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VideoFeed {
    Playlist(usize),
    Search(String),
    Liked,
    LikedMusic,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoPage {
    pub videos: Vec<Video>,
    pub next: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Video {
    pub id: Option<String>,
    /// Playlist and item IDs identify a specific occurrence of a song.
    pub playlist_item: Option<(String, String)>,
    pub title: String,
    pub channel: String,
    pub duration: Option<u64>,
    pub thumbnail: Option<String>,
    pub embeddable: bool,
}

const VIDEO_LIST: &str = "videos?part=snippet,status,contentDetails";

pub fn public_youtube_search(term: String) -> Result<VideoPage, AccountError> {
    let key = Service::YouTube.public_key().ok_or(Unavailable)?;
    video_page(
        None,
        &VideoFeed::Search(term),
        None,
        super::fetch_pages(Service::YouTube, "X-Goog-Api-Key", &key, None),
    )
}

impl Account {
    pub fn videos(&self, feed: &VideoFeed, page: Option<&str>) -> Result<VideoPage, AccountError> {
        self.video_page(feed, page, self.fetch())
    }

    fn video_page(
        &self,
        feed: &VideoFeed,
        page: Option<&str>,
        fetch: impl FnMut(&Url) -> Result<Value, AccountError>,
    ) -> Result<VideoPage, AccountError> {
        if self.service != Service::YouTube {
            return Err(Unavailable);
        }
        video_page(Some(self), feed, page, fetch)
    }
}

fn video_page(
    account: Option<&Account>,
    feed: &VideoFeed,
    page: Option<&str>,
    mut fetch: impl FnMut(&Url) -> Result<Value, AccountError>,
) -> Result<VideoPage, AccountError> {
    let base = Url::parse(Service::YouTube.endpoint()).map_err(|_| Unavailable)?;
    let mut url = match feed {
        // LM is YouTube Music's own Liked Music playlist. The ratings
        // endpoint includes unrelated videos from the main YouTube site.
        VideoFeed::LikedMusic => {
            account.ok_or(Unavailable)?;
            base.join("playlistItems?part=contentDetails&playlistId=LM")
                .map_err(|_| Unavailable)?
        }
        VideoFeed::Playlist(index) => {
            let id = account
                .ok_or(Unavailable)?
                .link(*index)
                .and_then(|link| link.strip_prefix("https://music.youtube.com/playlist?list="))
                .filter(|id| identifier(id))
                .ok_or(Unavailable)?;
            let mut url = base
                .join("playlistItems?part=snippet,contentDetails")
                .map_err(|_| Unavailable)?;
            url.query_pairs_mut().append_pair("playlistId", id);
            url
        }
        VideoFeed::Search(query) => {
            let query = query.trim();
            if query.is_empty() {
                return Err(Unavailable);
            }
            if query.len() > 512 {
                return Err(Limit);
            }
            let mut url = base
                .join("search?part=snippet&type=video&videoCategoryId=10")
                .map_err(|_| Unavailable)?;
            url.query_pairs_mut().append_pair("q", query);
            url
        }
        VideoFeed::Liked => {
            account.ok_or(Unavailable)?;
            let mut url = base.join(VIDEO_LIST).map_err(|_| Unavailable)?;
            url.query_pairs_mut().append_pair("myRating", "like");
            url
        }
    };
    url.query_pairs_mut().append_pair("maxResults", "10");
    if let Some(token) = page {
        url.query_pairs_mut()
            .append_pair("pageToken", page_token(token)?);
    }
    let response = fetch(&url)?;
    let items = page_items(&response)?;
    let next = match &response["nextPageToken"] {
        Value::Null => None,
        Value::String(token) if Some(token.as_str()) != page => Some(page_token(token)?.to_owned()),
        _ => return Err(Unavailable),
    };
    let videos = if matches!(feed, VideoFeed::Liked) {
        items.iter().map(Video::from_item).collect()
    } else {
        feed.hydrate(items, &base, fetch)?
    };
    Ok(VideoPage { videos, next })
}

impl VideoFeed {
    fn hydrate(
        &self,
        items: &[Value],
        base: &Url,
        mut fetch: impl FnMut(&Url) -> Result<Value, AccountError>,
    ) -> Result<Vec<Video>, AccountError> {
        // videos.list can omit inaccessible IDs and return a different order.
        // Deduplicate only the lookup, then walk the original rows again.
        let mut ids = Vec::new();
        for item in items {
            if let Some(id) = self.source_id(item)
                && !ids.contains(&id)
            {
                ids.push(id);
            }
        }
        let response;
        let details = if ids.is_empty() {
            &[][..]
        } else {
            let mut lookup = base.join(VIDEO_LIST).map_err(|_| Unavailable)?;
            lookup.query_pairs_mut().append_pair("id", &ids.join(","));
            response = fetch(&lookup)?;
            page_items(&response)?
        };
        Ok(items
            .iter()
            .map(|item| {
                let mut video = self
                    .source_id(item)
                    .and_then(|id| details.iter().find(|detail| detail["id"] == id))
                    .map(Video::from_item)
                    .unwrap_or_else(|| Video::placeholder(item, matches!(self, Self::Playlist(_))));
                if matches!(self, Self::Playlist(_))
                    && let Some(list) = item["snippet"]["playlistId"].as_str()
                    && let Some(id) = item["id"].as_str()
                    && identifier(list)
                    && identifier(id)
                {
                    video.playlist_item = Some((list.to_owned(), id.to_owned()));
                }
                video
            })
            .collect())
    }
}

fn page_token(token: &str) -> Result<&str, AccountError> {
    if token.is_empty() || token.len() > 4096 {
        return Err(Unavailable);
    }
    Ok(token)
}

fn page_items(response: &Value) -> Result<&[Value], AccountError> {
    let items = response["items"].as_array().ok_or(Unavailable)?;
    if items.len() > 10 {
        return Err(Limit);
    }
    Ok(items)
}

fn video_id(value: &Value) -> Option<&str> {
    value.as_str().filter(|id| id.len() == 11 && identifier(id))
}

impl VideoFeed {
    fn source_id<'a>(&self, item: &'a Value) -> Option<&'a str> {
        match self {
            // A private playlist can still contain public videos. Use the
            // video's own status from videos.list for playback decisions.
            Self::Playlist(_) | Self::LikedMusic => video_id(&item["contentDetails"]["videoId"])
                .or_else(|| video_id(&item["snippet"]["resourceId"]["videoId"])),
            Self::Search(_) => video_id(&item["id"]["videoId"]),
            Self::Liked => video_id(&item["id"]),
        }
    }
}

impl Video {
    pub fn display_channel(&self) -> &str {
        self.channel
            .strip_suffix(" - Topic")
            .unwrap_or(&self.channel)
    }

    pub fn display_title(&self) -> &str {
        self.title
            .split_once(" - ")
            .filter(|(artist, title)| {
                artist.eq_ignore_ascii_case(self.display_channel()) && !title.is_empty()
            })
            .map_or(&self.title, |(_, title)| title)
    }

    fn placeholder(item: &Value, playlist: bool) -> Self {
        let snippet = &item["snippet"];
        // A playlist item's channelTitle identifies the curator.
        let owner = if playlist {
            "videoOwnerChannelTitle"
        } else {
            "channelTitle"
        };
        Self {
            id: None,
            playlist_item: None,
            title: snippet["title"].as_str().unwrap_or_default().to_owned(),
            channel: snippet[owner].as_str().unwrap_or_default().to_owned(),
            duration: None,
            thumbnail: None,
            embeddable: false,
        }
    }

    fn from_item(item: &Value) -> Self {
        let mut video = Self::placeholder(item, false);
        let status = &item["status"];
        if status["privacyStatus"] == "private"
            || matches!(
                status["uploadStatus"].as_str(),
                Some("deleted" | "failed" | "rejected")
            )
        {
            return video;
        }
        let Some(id) = video_id(&item["id"]) else {
            return video;
        };
        video.id = Some(id.to_owned());
        video.embeddable = status["embeddable"] == true;
        video.duration = item["contentDetails"]["duration"]
            .as_str()
            .and_then(duration_seconds);
        let thumbnails = &item["snippet"]["thumbnails"];
        video.thumbnail = ["medium", "default", "high", "standard", "maxres"]
            .iter()
            .find_map(|&size| {
                thumbnails[size]["url"]
                    .as_str()
                    .filter(|url| super::super::thumbnails::thumbnail_url(id, url).is_some())
            })
            .map(str::to_owned);
        video
    }
}

// YouTube returns whole days (including P0D for live broadcasts) or a
// combination of days, hours, minutes and seconds.
fn duration_seconds(value: &str) -> Option<u64> {
    fn number(value: &str) -> Option<u64> {
        if !value.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        value.parse().ok()
    }
    let value = value.strip_prefix('P')?;
    let (days, time) = value.split_once('T').unwrap_or((value, ""));
    let mut seconds = if days.is_empty() {
        0
    } else {
        number(days.strip_suffix('D')?)?.checked_mul(86400)?
    };
    if time.is_empty() {
        return (!days.is_empty() && !value.ends_with('T')).then_some(seconds);
    }
    let mut rest = time;
    for (unit, scale) in [('H', 3600), ('M', 60), ('S', 1)] {
        if let Some((amount, tail)) = rest.split_once(unit) {
            seconds = seconds.checked_add(number(amount)?.checked_mul(scale)?)?;
            rest = tail;
        }
    }
    rest.is_empty().then_some(seconds)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn account() -> Account {
        let service = Service::YouTube;
        let playlist = service
            .playlist(&json!({"id":"PL123","snippet":{"title":"Mix"}}))
            .unwrap();
        Account {
            service,
            bearer: Default::default(),
            music_user: None,
            playlists: vec![playlist],
        }
    }

    fn param(url: &Url, name: &str) -> Option<String> {
        url.query_pairs()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.into_owned())
    }

    #[test]
    fn playlist_keeps_order_duplicates_and_missing_items() {
        let page = account().video_page(&VideoFeed::Playlist(0), Some("a&b"), |url| {
            assert_eq!(url.host_str(), Some("youtube.googleapis.com"));
            match url.path() {
                "/youtube/v3/playlistItems" => {
                    assert_eq!(param(url,"playlistId").as_deref(),Some("PL123"));
                    assert_eq!(param(url,"pageToken").as_deref(),Some("a&b"));
                    assert_eq!(param(url,"maxResults").as_deref(),Some("10"));
                    Ok(json!({"items":[
                        {"id":"first","snippet":{"playlistId":"PL123"},"contentDetails":{"videoId":"abcdefghijk"}},
                        {"snippet":{"title":"Deleted video","channelTitle":"Curator","resourceId":{"videoId":"00000000000"}}},
                        {"contentDetails":{"videoId":"ABCDEFGHIJK"}},
                        {"id":"second","snippet":{"playlistId":"PL123","resourceId":{"videoId":"abcdefghijk"}}},
                        {"contentDetails":{"videoId":"11111111111"},"status":{"privacyStatus":"private"}}
                    ],"nextPageToken":"next"}))
                }
                "/youtube/v3/videos" => {
                    assert_eq!(param(url,"id").as_deref(),Some("abcdefghijk,00000000000,ABCDEFGHIJK,11111111111"));
                    assert_eq!(param(url,"pageToken"),None);
                    assert_eq!(param(url,"maxResults"),None);
                    Ok(json!({"items":[
                        {"id":"ABCDEFGHIJK","snippet":{"title":"Last"},"status":{"embeddable":false}},
                        {"id":"abcdefghijk","snippet":{"title":"First","channelTitle":"Artist",
                            "thumbnails":{"medium":{"url":"https://i.ytimg.com/vi/abcdefghijk/mqdefault.jpg"}}},
                            "status":{"embeddable":true,"privacyStatus":"public"},"contentDetails":{"duration":"PT3M5S"}}
                    ]}))
                }
                _ => panic!("unexpected endpoint"),
            }
        }).unwrap();
        assert_eq!(page.next.as_deref(), Some("next"));
        let rows = page.videos;
        assert_eq!(rows.len(), 5);
        assert_eq!(rows[0].id, rows[3].id);
        assert_eq!(rows[0].playlist_item.as_ref().unwrap().1, "first");
        assert_eq!(rows[3].playlist_item.as_ref().unwrap().1, "second");
        assert_eq!(rows[0].title, "First");
        assert_eq!(rows[0].channel, "Artist");
        assert_eq!(rows[0].duration, Some(185));
        assert!(rows[0].embeddable && rows[0].thumbnail.is_some());
        assert_eq!(rows[1].title, "Deleted video");
        assert!(rows[1].channel.is_empty());
        assert_eq!(rows[2].id.as_deref(), Some("ABCDEFGHIJK"));
        assert!(!rows[2].embeddable);
        for index in [1, 4] {
            assert!(rows[index].id.is_none() && !rows[index].embeddable);
        }
    }

    #[test]
    fn explicit_music_search_hydrates_only_valid_video_ids() {
        let feed = VideoFeed::Search("  A&B + C  ".into());
        let page = account().video_page(&feed, None, |url| {
            if url.path() == "/youtube/v3/search" {
                assert_eq!(param(url,"q").as_deref(),Some("A&B + C"));
                assert_eq!(param(url,"type").as_deref(),Some("video"));
                assert_eq!(param(url,"videoCategoryId").as_deref(),Some("10"));
                Ok(json!({"items":[{"id":{"videoId":"abcdefghijk"}},{"id":{"videoId":"../invalid!"}}]}))
            } else {
                assert_eq!(url.path(),"/youtube/v3/videos");
                assert_eq!(param(url,"id").as_deref(),Some("abcdefghijk"));
                Ok(json!({"items":[{"id":"abcdefghijk","snippet":{"title":"A&B"},"status":{"embeddable":true}}]}))
            }
        }).unwrap();
        assert_eq!(page.videos[0].title, "A&B");
        assert_eq!(page.videos[1].id, None);
    }

    #[test]
    fn liked_music_uses_the_music_playlist_even_without_created_playlists() {
        let mut user = account();
        user.playlists.clear();
        let page = user
            .video_page(&VideoFeed::LikedMusic, None, |url| {
                assert_eq!(param(url, "myRating"), None);
                if url.path() == "/youtube/v3/playlistItems" {
                    assert_eq!(param(url, "playlistId").as_deref(), Some("LM"));
                    assert_eq!(param(url, "maxResults").as_deref(), Some("10"));
                    return Ok(json!({"items":[
                        {"contentDetails":{"videoId":"abcdefghijk"}},
                        {"contentDetails":{"videoId":"01234567890"}}
                    ]}));
                }
                assert_eq!(url.path(), "/youtube/v3/videos");
                assert_eq!(param(url, "id").as_deref(), Some("abcdefghijk,01234567890"));
                Ok(json!({"items":[{"id":"01234567890"},{"id":"abcdefghijk"}]}))
            })
            .unwrap();
        assert_eq!(page.videos.len(), 2);
        assert_eq!(page.videos[0].id.as_deref(), Some("abcdefghijk"));
    }

    #[test]
    fn liked_videos_need_one_request_and_private_videos_stay_disabled() {
        let page = account().video_page(&VideoFeed::Liked, None, |url| {
            assert_eq!(url.path(),"/youtube/v3/videos");
            assert_eq!(param(url,"myRating").as_deref(),Some("like"));
            assert_eq!(param(url,"maxResults").as_deref(),Some("10"));
            Ok(json!({"items":[{"id":"abcdefghijk","status":{"privacyStatus":"private","embeddable":true}},
                {"id":"ABCDEFGHIJK","status":{"privacyStatus":"unlisted","embeddable":true}}]}))
        }).unwrap();
        assert_eq!(page.next, None);
        assert!(page.videos[0].id.is_none() && !page.videos[0].embeddable);
        assert!(page.videos[1].embeddable);
    }

    #[test]
    fn invalid_requests_are_rejected_before_fetching() {
        let mut account = account();
        for feed in [VideoFeed::Search("  ".into()), VideoFeed::Playlist(1)] {
            assert_eq!(
                account.video_page(&feed, None, |_| unreachable!()),
                Err(Unavailable)
            );
        }
        account.service = Service::Apple;
        assert_eq!(
            account.video_page(&VideoFeed::Liked, None, |_| unreachable!()),
            Err(Unavailable)
        );
    }

    #[test]
    fn bounds_pages_cursors_and_queries() {
        let account = account();
        for token in ["", &"x".repeat(4097)] {
            assert_eq!(
                account.video_page(&VideoFeed::Liked, Some(token), |_| unreachable!()),
                Err(Unavailable)
            );
        }
        assert_eq!(
            account.video_page(
                &VideoFeed::Search("x".repeat(513)),
                None,
                |_| unreachable!()
            ),
            Err(Limit)
        );
        for response in [
            json!({}),
            json!({"items": [], "nextPageToken":"current"}),
            json!({"items": [], "nextPageToken":42}),
        ] {
            assert_eq!(
                account.video_page(&VideoFeed::Liked, Some("current"), |_| Ok(response.clone())),
                Err(Unavailable)
            );
        }
        assert_eq!(
            account.video_page(&VideoFeed::Liked, None, |_| Ok(
                json!({"items": vec![Value::Null; 11]})
            )),
            Err(Limit)
        );
    }

    #[test]
    fn youtube_durations_use_checked_whole_seconds() {
        assert_eq!(duration_seconds("P0D"), Some(0));
        assert_eq!(duration_seconds("P2D"), Some(172800));
        assert_eq!(duration_seconds("P1DT2H3M4S"), Some(93784));
        assert_eq!(duration_seconds("PT1H2S"), Some(3602));
        for invalid in [
            "P",
            "PT",
            "P1DT",
            "PT1S2M",
            "PT-1S",
            "P18446744073709551615D",
        ] {
            assert_eq!(duration_seconds(invalid), None);
        }
    }
}

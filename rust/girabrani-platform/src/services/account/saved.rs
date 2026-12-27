//! YouTube's mine=true only lists owned playlists. Resolve a user-supplied
//! selection of shared links using the same read-only account.
use super::{Account, AccountError, Service, identifier};
use AccountError::{Limit, Unavailable};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use url::Url;

pub enum YouTubeImport {
    NoLinks,
    AlreadyPresent,
    Inaccessible,
    Added { account: Account, skipped: usize },
}

const PREFIX: &str = "https://music.youtube.com/playlist?list=";

fn playlist_id(link: &str) -> Option<String> {
    if link.len() > 4096 || link.contains('\\') || link.contains(char::is_control) {
        return None;
    }
    let url = Url::parse(link).ok()?;
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    let path = url.path().trim_end_matches('/');
    let id = match url.host_str()? {
        "music.youtube.com" if path.starts_with("/browse/VL") => path[10..].to_owned(),
        "music.youtube.com" | "www.youtube.com" | "youtube.com" | "m.youtube.com"
            if matches!(path, "/playlist" | "/watch") =>
        {
            list_query(&url)?
        }
        "youtu.be" if identifier(path.trim_start_matches('/')) => list_query(&url)?,
        _ => return None,
    };
    identifier(&id).then_some(id)
}

fn list_query(url: &Url) -> Option<String> {
    url.query_pairs()
        .find(|(key, _)| key == "list")
        .map(|(_, id)| id.into_owned())
}

impl Account {
    pub fn saved_playlist_count(&self) -> usize {
        self.playlists.partition_point(|playlist| playlist.saved)
    }

    pub fn import_youtube_playlists(
        &self,
        text: &str,
        html: &str,
        active: impl Fn() -> bool,
    ) -> Result<YouTubeImport, AccountError> {
        let mut fetch = self.fetch();
        self.import_selection(text, html, |url| {
            if !active() {
                return Err(Unavailable);
            }
            fetch(url)
        })
    }

    fn import_selection(
        &self,
        text: &str,
        html: &str,
        mut fetch: impl FnMut(&Url) -> Result<Value, AccountError>,
    ) -> Result<YouTubeImport, AccountError> {
        if self.service != Service::YouTube {
            return Err(Unavailable);
        }
        if text.len() > 4 * 1024 * 1024 || html.len() > 4 * 1024 * 1024 {
            return Err(Limit);
        }
        // Rune normalizes pasted HTML attributes to lowercase and double quotes.
        // Never render clipboard HTML or send the original links to a server.
        let anchors = html.split("<a ").skip(1).filter_map(|tag| {
            let tag = tag.split_once('>')?.0;
            let href = tag
                .strip_prefix("href=\"")
                .or_else(|| tag.split_once(" href=\"").map(|(_, value)| value))?;
            Some(href.split_once('"')?.0.replace("&amp;", "&"))
        });
        let mut seen: HashSet<_> = self
            .playlists
            .iter()
            .filter_map(|playlist| playlist.link.strip_prefix(PREFIX).map(str::to_owned))
            .collect();
        let mut found = false;
        let mut ids = Vec::new();
        let links = anchors
            .filter_map(|href| playlist_id(&href))
            .chain(text.split_whitespace().filter_map(playlist_id));
        for id in links {
            found = true;
            if seen.insert(id.clone()) {
                ids.push(id);
                if ids.len() + self.playlists.len() > 5000 {
                    return Err(Limit);
                }
            }
        }
        if !found {
            return Ok(YouTubeImport::NoLinks);
        }
        if ids.is_empty() {
            return Ok(YouTubeImport::AlreadyPresent);
        }

        let mut playlists = Vec::new();
        for batch in ids.chunks(50) {
            let mut url = Url::parse(
                "https://youtube.googleapis.com/youtube/v3/playlists?part=snippet&maxResults=50",
            )
            .map_err(|_| Unavailable)?;
            url.query_pairs_mut().append_pair("id", &batch.join(","));
            let page = fetch(&url)?;
            let items = page["items"].as_array().ok_or(Unavailable)?;
            let mut by_id: HashMap<_, _> = items
                .iter()
                .filter_map(|item| Some((item["id"].as_str()?, item)))
                .collect();
            for id in batch {
                if let Some(item) = by_id.remove(id.as_str()) {
                    let mut playlist = self.service.playlist(item).ok_or(Unavailable)?;
                    playlist.saved = true;
                    playlists.push(playlist);
                }
            }
        }
        if playlists.is_empty() {
            return Ok(YouTubeImport::Inaccessible);
        }
        let skipped = ids.len() - playlists.len();
        playlists.extend_from_slice(&self.playlists);
        Ok(YouTubeImport::Added {
            account: Account {
                service: self.service,
                bearer: self.bearer.clone(),
                music_user: None,
                playlists,
            },
            skipped,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn account() -> Account {
        Account {
            service: Service::YouTube,
            bearer: Default::default(),
            music_user: None,
            playlists: vec![
                Service::YouTube
                    .playlist(&json!({"id":"own","snippet":{"title":"Owned"}}))
                    .unwrap(),
            ],
        }
    }

    #[test]
    fn selection_keeps_order_and_uses_only_new_playlist_ids() {
        let html = r#"<a class="link" href="https://music.youtube.com/playlist?list=PL_A&amp;si=tracking">A</a>
            <a href="https://music.youtube.com/browse/VLPL_B">B</a>
            <a href="https://www.youtube.com/watch?v=12345678901&amp;list=PL_A">A</a>"#;
        let text = "https://youtu.be/12345678901?list=own https://youtube.com/playlist?list=hidden";
        let result = account().import_selection(text, html, |url| {
            assert_eq!(url.as_str(), "https://youtube.googleapis.com/youtube/v3/playlists?part=snippet&maxResults=50&id=PL_A%2CPL_B%2Chidden");
            Ok(json!({"items":[
                {"id":"PL_B","snippet":{"title":"B"}},
                {"id":"extra","snippet":{"title":"Ignored"}},
                {"id":"PL_A","snippet":{"title":"A"}}
            ]}))
        }).unwrap();
        let YouTubeImport::Added { account, skipped } = result else {
            panic!()
        };
        assert_eq!(skipped, 1);
        assert_eq!(account.saved_playlist_count(), 2);
        assert_eq!(account.playlists().collect::<Vec<_>>(), ["A", "B", "Owned"]);
        assert_eq!(
            account.link(0),
            Some("https://music.youtube.com/playlist?list=PL_A")
        );
        assert!(matches!(
            account.import_selection("", html, |_| panic!()),
            Ok(YouTubeImport::AlreadyPresent)
        ));
    }

    #[test]
    fn rejects_unrelated_clipboard_data_without_requests() {
        let text = "https://youtube.com.evil.test/playlist?list=id https://user@youtube.com/playlist?list=x
            http://youtube.com/playlist?list=id https://youtube.com/playlist?list=a%26b
            https://example.org/redirect?url=https://youtube.com/playlist?list=x";
        assert!(matches!(
            account().import_selection(text, "", |_| panic!()),
            Ok(YouTubeImport::NoLinks)
        ));
    }

    #[test]
    fn late_batch_failure_preserves_original_library() {
        let text = (0..51)
            .map(|i| format!("{PREFIX}PL{i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let mut calls = 0;
        let account = account();
        let result = account.import_selection(&text, "", |_| {
            calls += 1;
            if calls == 2 {
                return Err(AccountError::Quota);
            }
            Ok(json!({"items":[{"id":"PL0","snippet":{"title":"First"}}]}))
        });
        assert_eq!(calls, 2);
        assert!(matches!(result, Err(AccountError::Quota)));
        assert_eq!(account.playlists().collect::<Vec<_>>(), ["Owned"]);
    }
}

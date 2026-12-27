//! Changes to YouTube require a separate consent, tied to the connected channel.
use super::*;
use serde_json::json;

pub struct YouTubeEditor {
    bearer: Zeroizing<String>,
    read_session: Zeroizing<String>,
}

#[derive(Clone)]
pub enum YouTubeEdit {
    Like { video: String, liked: bool },
    Create { title: String },
    Rename { playlist: String, title: String },
    Add { playlist: String, video: String },
    Remove { playlist: String, item: String },
}

fn endpoint(path: &str) -> Url {
    Url::parse(Service::YouTube.endpoint())
        .unwrap()
        .join(path)
        .unwrap()
}

fn channel(bearer: &str) -> Result<String, AccountError> {
    let mut get = fetch_pages(Service::YouTube, "Authorization", bearer, None);
    let response = get(&endpoint("channels?part=id&mine=true"))?;
    let [item] = response["items"].as_array().ok_or(Unauthorized)?.as_slice() else {
        return Err(Unauthorized);
    };
    item["id"]
        .as_str()
        .filter(|id| identifier(id))
        .map(str::to_owned)
        .ok_or(Unauthorized)
}

impl Account {
    pub fn owned_youtube_playlist(&self, index: usize) -> Option<&str> {
        let list = self.playlists.get(index)?;
        if self.service != Service::YouTube || list.saved {
            return None;
        }
        list.link
            .strip_prefix("https://music.youtube.com/playlist?list=")
            .filter(|id| identifier(id))
    }

    pub fn youtube_liked(&self, video: &str) -> Result<bool, AccountError> {
        if self.service != Service::YouTube || video.len() != 11 || !identifier(video) {
            return Err(Unavailable);
        }
        let mut url = endpoint("videos/getRating");
        url.query_pairs_mut().append_pair("id", video);
        let result = self.fetch()(&url)?;
        let item = &result["items"][0];
        if item["videoId"] != video {
            return Err(Unavailable);
        }
        match item["rating"].as_str() {
            Some("like") => Ok(true),
            Some("none" | "dislike") => Ok(false),
            _ => Err(Unavailable),
        }
    }

    pub fn authorize_youtube_edits(
        &self,
        _open: impl FnOnce(String),
        active: impl Fn() -> bool,
        manual: Option<String>,
    ) -> Result<YouTubeEditor, AccountError> {
        if self.service != Service::YouTube || !active() {
            return Err(Unauthorized);
        }
        let mut bearer = secret(match manual {
            Some(value) => value,
            #[cfg(target_os = "android")]
            None => crate::android::youtube_access(true).ok_or(Unauthorized)?,
            #[cfg(any(target_os = "ios", target_env = "ohos"))]
            None => return Err(Unauthorized),
            #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
            None => crate::services::google::authorize_edits(_open, &active).ok_or(Unauthorized)?,
        })?;
        bearer.insert_str(0, "Bearer ");
        if !active() {
            return Err(Unauthorized);
        }
        self.editor_for_channel(bearer, channel)
    }

    fn editor_for_channel(
        &self,
        bearer: Zeroizing<String>,
        lookup: impl Fn(&str) -> Result<String, AccountError>,
    ) -> Result<YouTubeEditor, AccountError> {
        if lookup(&self.bearer)? != lookup(&bearer)? {
            return Err(Unauthorized);
        }
        Ok(YouTubeEditor {
            bearer,
            read_session: self.bearer.clone(),
        })
    }

    fn owned_index(&self, id: &str) -> Result<usize, AccountError> {
        (0..self.playlists.len())
            .find(|&i| self.owned_youtube_playlist(i) == Some(id))
            .ok_or(Unauthorized)
    }
}

fn checked_title(title: &str) -> Result<&str, AccountError> {
    let title = title.trim();
    if title.is_empty() || title.chars().count() > 150 || title.contains(['<', '>']) {
        return Err(Limit);
    }
    Ok(title)
}

enum Request {
    Post(Url, Value),
    Put(Url, Value),
    Delete(Url),
}

impl YouTubeEdit {
    fn request(
        &self,
        account: &Account,
        mut get: impl FnMut(&Url) -> Result<Value, AccountError>,
    ) -> Result<Request, AccountError> {
        if account.service != Service::YouTube {
            return Err(Unauthorized);
        }
        match self {
            Self::Like { video, .. } | Self::Add { video, .. }
                if video.len() != 11 || !identifier(video) =>
            {
                return Err(Unavailable);
            }
            Self::Rename { playlist, .. }
            | Self::Add { playlist, .. }
            | Self::Remove { playlist, .. } => {
                account.owned_index(playlist)?;
            }
            _ => {}
        }
        Ok(match self {
            Self::Like { video, liked } => {
                let mut url = endpoint("videos/rate");
                url.query_pairs_mut()
                    .append_pair("id", video)
                    .append_pair("rating", if *liked { "like" } else { "none" });
                Request::Post(url, Value::Null)
            }
            Self::Create { title } => Request::Post(
                endpoint("playlists?part=snippet,status"),
                json!({
                    "snippet": {"title": checked_title(title)?}, "status": {"privacyStatus": "private"}
                }),
            ),
            Self::Rename { playlist, title } => {
                let mut url = endpoint("playlists?part=snippet,localizations");
                url.query_pairs_mut().append_pair("id", playlist);
                let data = get(&url)?;
                let current = &data["items"][0];
                if current["id"] != *playlist || !current["snippet"].is_object() {
                    return Err(Unavailable);
                }
                // YouTube replaces the whole snippet on PUT.
                let mut snippet = json!({"title": checked_title(title)?});
                for field in ["description", "defaultLanguage"] {
                    if let Some(value) = current["snippet"].get(field) {
                        snippet[field] = value.clone();
                    }
                }
                let mut body = json!({"id": playlist, "snippet":snippet});
                let mut target = endpoint("playlists?part=snippet");
                // Omitting existing translations from a PUT also clears them.
                if let Some(translations) = current.get("localizations") {
                    target = endpoint("playlists?part=snippet,localizations");
                    body["localizations"] = translations.clone();
                }
                Request::Put(target, body)
            }
            Self::Add { playlist, video } => {
                let mut url = endpoint("playlistItems?part=id");
                url.query_pairs_mut()
                    .append_pair("playlistId", playlist)
                    .append_pair("videoId", video);
                if !get(&url)?["items"]
                    .as_array()
                    .ok_or(Unavailable)?
                    .is_empty()
                {
                    return Err(AccountError::AlreadyAdded);
                }
                Request::Post(
                    endpoint("playlistItems?part=snippet"),
                    json!({"snippet":{
                        "playlistId":playlist, "resourceId":{"kind":"youtube#video","videoId":video}
                    }}),
                )
            }
            Self::Remove { playlist, item } => {
                if !identifier(item) {
                    return Err(Unavailable);
                }
                let mut lookup = endpoint("playlistItems?part=snippet");
                lookup.query_pairs_mut().append_pair("id", item);
                let data = get(&lookup)?;
                let row = &data["items"][0];
                if row["id"] != *item || row["snippet"]["playlistId"] != *playlist {
                    return Err(Unavailable);
                }
                let mut url = endpoint("playlistItems");
                url.query_pairs_mut().append_pair("id", item);
                Request::Delete(url)
            }
        })
    }
}

impl YouTubeEditor {
    pub fn apply(
        &self,
        account: &Account,
        edit: &YouTubeEdit,
    ) -> Result<Option<Account>, AccountError> {
        if self.read_session != account.bearer {
            return Err(Unauthorized);
        }
        let request = edit.request(account, account.fetch())?;
        let response = self.send(request)?;
        Self::updated_account(account, edit, response)
    }

    fn updated_account(
        account: &Account,
        edit: &YouTubeEdit,
        response: Value,
    ) -> Result<Option<Account>, AccountError> {
        if !matches!(
            edit,
            YouTubeEdit::Create { .. } | YouTubeEdit::Rename { .. }
        ) {
            return Ok(None);
        }
        let updated = Service::YouTube.playlist(&response).ok_or(Unavailable)?;
        let mut playlists = account.playlists.clone();
        if let YouTubeEdit::Rename { playlist, .. } = edit {
            let index = account.owned_index(playlist)?;
            if playlists[index].link != updated.link {
                return Err(Unavailable);
            }
            playlists[index] = updated;
        } else {
            playlists.push(updated);
        }
        Ok(Some(Account {
            service: Service::YouTube,
            bearer: account.bearer.clone(),
            music_user: None,
            playlists,
        }))
    }

    fn send(&self, request: Request) -> Result<Value, AccountError> {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .https_only(true)
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(15)))
            .build()
            .into();
        let auth = sensitive(&self.bearer)?;
        let mut response = match request {
            Request::Delete(url) => agent
                .delete(url.as_str())
                .header("Authorization", auth)
                .call(),
            Request::Post(url, body) => {
                let req = agent.post(url.as_str()).header("Authorization", auth);
                if body.is_null() {
                    req.send_empty()
                } else {
                    req.header("Content-Type", "application/json")
                        .send(body.to_string())
                }
            }
            Request::Put(url, body) => agent
                .put(url.as_str())
                .header("Authorization", auth)
                .header("Content-Type", "application/json")
                .send(body.to_string()),
        }
        .map_err(|_| Unavailable)?;
        match response.status().as_u16() {
            204 => Ok(Value::Null),
            200 | 201 => {
                let bytes = response
                    .body_mut()
                    .with_config()
                    .limit(1024 * 1024)
                    .read_to_vec()
                    .map_err(|_| Unavailable)?;
                serde_json::from_slice(&bytes).map_err(|_| Unavailable)
            }
            status => Err(response_error(
                Service::YouTube,
                status,
                response.body_mut(),
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use YouTubeEdit::*;

    fn library() -> Account {
        let list = |id: &str| {
            Service::YouTube
                .playlist(&json!({"id":id,"snippet":{"title":id}}))
                .unwrap()
        };
        let mut saved = list("PLsaved");
        saved.saved = true;
        Account {
            service: Service::YouTube,
            bearer: Zeroizing::new(String::new()),
            music_user: None,
            playlists: vec![saved, list("PLown")],
        }
    }

    #[test]
    fn editor_rejects_a_different_channel_or_a_new_sign_in() {
        let mut account = library();
        let token = Zeroizing::new("editor".to_string());
        assert!(matches!(
            account.editor_for_channel(token.clone(), |value| Ok(format!("channel-{value}"))),
            Err(Unauthorized)
        ));
        let editor = account
            .editor_for_channel(token, |_| Ok("same".into()))
            .unwrap();
        account.bearer = Zeroizing::new("another-session".into());
        let edit = Create {
            title: "Viaggio".into(),
        };
        assert!(matches!(editor.apply(&account, &edit), Err(Unauthorized)));
    }

    #[test]
    fn playlist_update_requires_a_matching_response_and_keeps_imports() {
        let account = library();
        let rename = Rename {
            playlist: "PLown".into(),
            title: "New".into(),
        };
        let response = |id: &str| json!({"id":id,"snippet":{"title":"New"}});
        assert!(YouTubeEditor::updated_account(&account, &rename, response("PLother")).is_err());
        assert_eq!(account.playlists().nth(1), Some("PLown"));
        let updated = YouTubeEditor::updated_account(&account, &rename, response("PLown"))
            .unwrap()
            .unwrap();
        assert_eq!(updated.playlists().nth(1), Some("New"));
        assert_eq!(updated.saved_playlist_count(), 1);
        let create = Create {
            title: "New".into(),
        };
        let created = YouTubeEditor::updated_account(&account, &create, response("PLnew"))
            .unwrap()
            .unwrap();
        assert_eq!(created.owned_youtube_playlist(2), Some("PLnew"));
        assert_eq!(created.saved_playlist_count(), 1);
    }

    #[test]
    fn private_creation_and_rename_preserve_metadata() {
        let user = library();
        let create = Create {
            title: "  Viaggio  ".into(),
        };
        let Request::Post(url, body) = create.request(&user, |_| unreachable!()).unwrap() else {
            panic!()
        };
        assert_eq!(url.path(), "/youtube/v3/playlists");
        assert_eq!(body["status"]["privacyStatus"], "private");
        assert_eq!(body["snippet"]["title"], "Viaggio");
        let edit = Rename {
            playlist: "PLown".into(),
            title: "New".into(),
        };
        let translations = json!({"it":{"title":"Nuova","description":"Prova"}});
        let Request::Put(url, body) = edit.request(&user, |url| {
            assert!(url.as_str().contains("localizations"));
            Ok(json!({"items":[{"id":"PLown","snippet":{"title":"Old","description":"Hello","defaultLanguage":"en","channelId":"ignored"},"localizations":translations}]}))
        }).unwrap() else { panic!() };
        assert!(url.as_str().contains("localizations"));
        assert_eq!(body["localizations"], translations);
        assert_eq!(
            body["snippet"],
            json!({"title":"New","description":"Hello","defaultLanguage":"en"})
        );
        assert!(checked_title("   ").is_err());
        assert!(checked_title(&"a".repeat(151)).is_err());
    }

    #[test]
    fn add_checks_ownership_and_prevents_duplicates() {
        let user = library();
        let add = |list: &str| Add {
            playlist: list.into(),
            video: "abcdefghijk".into(),
        };
        assert!(matches!(
            add("PLsaved").request(&user, |_| unreachable!()),
            Err(Unauthorized)
        ));
        assert!(matches!(
            add("PLown").request(&user, |_| Ok(json!({"items":[{"id":"existing"}]}))),
            Err(AlreadyAdded)
        ));
        let Request::Post(url, body) = add("PLown")
            .request(&user, |url| {
                assert!(url.as_str().contains("videoId=abcdefghijk"));
                Ok(json!({"items":[]}))
            })
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(url.path(), "/youtube/v3/playlistItems");
        assert_eq!(body["snippet"]["resourceId"]["videoId"], "abcdefghijk");
        assert_eq!(body["snippet"]["playlistId"], "PLown");
    }

    #[test]
    fn remove_targets_only_the_selected_playlist_item() {
        let user = library();
        let remove = Remove {
            playlist: "PLown".into(),
            item: "selected".into(),
        };
        for (list, id) in [("PLown", "other"), ("PLother", "selected")] {
            assert!(
                remove
                    .request(&user, |_| Ok(
                        json!({"items":[{"id":id,"snippet":{"playlistId":list}}]})
                    ))
                    .is_err()
            );
        }
        let Request::Delete(url) = remove
            .request(&user, |_| {
                Ok(json!({"items":[{"id":"selected","snippet":{"playlistId":"PLown"}}]}))
            })
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(
            url.as_str(),
            "https://youtube.googleapis.com/youtube/v3/playlistItems?id=selected"
        );
    }

    #[test]
    fn ratings_never_dislike_or_accept_malformed_ids() {
        let user = library();
        for (liked, rating) in [(true, "like"), (false, "none")] {
            let edit = Like {
                video: "abcdefghijk".into(),
                liked,
            };
            let Request::Post(url, body) = edit.request(&user, |_| unreachable!()).unwrap() else {
                panic!()
            };
            assert_eq!(url.path(), "/youtube/v3/videos/rate");
            assert!(body.is_null());
            assert_eq!(
                url.query(),
                Some(format!("id=abcdefghijk&rating={rating}").as_str())
            );
        }
        assert!(
            Like {
                video: "abc&evilabc".into(),
                liked: true
            }
            .request(&user, |_| unreachable!())
            .is_err()
        );
    }
}

use super::super::number;
use super::{Account, AccountError, CatalogHit, Service};
use AccountError::{Limit, Unavailable};
use serde_json::Value;
use url::Url;

pub fn public_apple_search(term: &str) -> Result<Vec<CatalogHit>, AccountError> {
    let mut key = Service::Apple.public_key().ok_or(Unavailable)?;
    key.insert_str(0, "Bearer ");
    let store = std::env::var("GIRABRANI_APPLE_STOREFRONT").unwrap_or_else(|_| "it".into());
    catalog(
        &store,
        term.trim(),
        super::fetch_pages(Service::Apple, "Authorization", &key, None),
    )
}

impl Account {
    /// Search the Apple Music catalog in the connected user's storefront.
    pub fn apple_search(&self, term: &str) -> Result<Vec<CatalogHit>, AccountError> {
        self.apple_search_with(term, self.fetch())
    }

    fn apple_search_with(
        &self,
        term: &str,
        mut fetch: impl FnMut(&Url) -> Result<Value, AccountError>,
    ) -> Result<Vec<CatalogHit>, AccountError> {
        let term = term.trim();
        if self.service != Service::Apple || self.music_user.is_none() || term.is_empty() {
            return Err(Unavailable);
        }
        if term.len() > 512 {
            return Err(Limit);
        }

        let url =
            Url::parse("https://api.music.apple.com/v1/me/storefront").map_err(|_| Unavailable)?;
        let response = fetch(&url)?;
        let [storefront] = response["data"].as_array().ok_or(Unavailable)?.as_slice() else {
            return Err(Unavailable);
        };
        let store = storefront["id"].as_str().ok_or(Unavailable)?;
        if storefront["type"] != "storefronts" {
            return Err(Unavailable);
        }
        catalog(store, term, fetch)
    }
}

fn catalog(
    store: &str,
    term: &str,
    mut fetch: impl FnMut(&Url) -> Result<Value, AccountError>,
) -> Result<Vec<CatalogHit>, AccountError> {
    if store.len() != 2 || !store.bytes().all(|b| b.is_ascii_alphabetic()) || term.is_empty() {
        return Err(Unavailable);
    }
    if term.len() > 512 {
        return Err(Limit);
    }
    let store = store.to_ascii_lowercase();
    let mut search = Url::parse(&format!(
        "https://api.music.apple.com/v1/catalog/{store}/search?types=songs&limit=10"
    ))
    .map_err(|_| Unavailable)?;
    search.query_pairs_mut().append_pair("term", term);

    let response = fetch(&search)?;
    let results = response["results"].as_object().ok_or(Unavailable)?;
    let Some(songs) = results.get("songs") else {
        return Ok(Vec::new());
    };
    let items = songs["data"].as_array().ok_or(Unavailable)?;
    if items.len() > 10 {
        return Err(Limit);
    }
    Ok(items.iter().filter_map(|item| song(&store, item)).collect())
}

fn song(store: &str, item: &Value) -> Option<CatalogHit> {
    let id = item["id"].as_str()?;
    if item["type"] != "songs" || !number(id) {
        return None;
    }
    let attrs = &item["attributes"];
    let title = attrs["name"].as_str()?.trim();
    let artist = attrs["artistName"].as_str()?.trim();
    if title.is_empty() || artist.is_empty() || title.len() + artist.len() > 4096 {
        return None;
    }
    Some(CatalogHit {
        artwork: attrs["artwork"]["url"].as_str().map(str::to_owned),
        title: title.replace(['\r', '\n'], " "),
        artist: artist.replace(['\r', '\n'], " "),
        link: format!("https://music.apple.com/{store}/song/{id}"),
        duration: attrs["durationInMillis"].as_u64().map(|ms| ms / 1000),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::Stream;
    use serde_json::json;

    #[test]
    fn public_search_never_requests_the_personal_storefront() {
        let hits = catalog("IT", "Sanremo", |url| {
            assert_eq!(url.path(), "/v1/catalog/it/search");
            Ok(json!({"results": {}}))
        })
        .unwrap();
        assert!(hits.is_empty());
        assert!(catalog("../", "a", |_| panic!()).is_err());
    }

    fn account() -> Account {
        Account {
            service: Service::Apple,
            bearer: Default::default(),
            music_user: Some(Default::default()),
            playlists: Vec::new(),
        }
    }

    fn storefront(id: &str) -> Value {
        json!({"data": [{"type": "storefronts", "id": id}]})
    }

    #[test]
    fn searches_user_storefront_and_rebuilds_playable_links_in_order() {
        let hits = account()
            .apple_search_with("  Caffè & A+B  ", |url| {
                assert_eq!(url.host_str(), Some("api.music.apple.com"));
                match url.path() {
                    "/v1/me/storefront" => Ok(storefront("IT")),
                    "/v1/catalog/it/search" => {
                        let params: std::collections::HashMap<_, _> = url.query_pairs().collect();
                        assert_eq!(params["term"], "Caffè & A+B");
                        assert_eq!(params["types"], "songs");
                        assert_eq!(params["limit"], "10");
                        Ok(json!({"results": {"songs": {"data": [
                            {"type":"songs","id":"42","attributes":{
                                "name":" First ","artistName":"A","durationInMillis":185900,
                                "artwork":{"url":"https://is1-ssl.mzstatic.com/a/{w}x{h}bb.jpg"},
                                "url":"https://example.org/other"
                            }},
                            {"type":"albums","id":"1","attributes":{"name":"X","artistName":"Y"}},
                            {"type":"songs","id":"2?i=3","attributes":{"name":"X","artistName":"Y"}},
                            {"type":"songs","id":"5","attributes":{"name":" ","artistName":"Y"}},
                            {"type":"songs","id":"4","attributes":{"name":"Last","artistName":"B"}}
                        ]}}}))
                    }
                    _ => panic!("unexpected endpoint"),
                }
            })
            .unwrap();
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].title, "First");
        assert_eq!(hits[0].artist, "A");
        assert_eq!(hits[0].duration, Some(185));
        assert_eq!(
            hits[0].artwork.as_deref(),
            Some("https://is1-ssl.mzstatic.com/a/{w}x{h}bb.jpg")
        );
        assert_eq!(hits[1].artwork, None);
        assert_eq!(hits[0].link, "https://music.apple.com/it/song/42");
        assert_eq!(hits[1].title, "Last");
        assert_eq!(hits[1].duration, None);
        for hit in hits {
            let stream = Stream::parse(&hit.link).unwrap();
            assert_eq!(stream.link(), hit.link);
            assert!(stream.playlist().is_none());
        }
    }

    #[test]
    fn rejects_invalid_searches_before_fetching() {
        let mut account = account();
        let unexpected = |_: &Url| -> Result<Value, AccountError> { panic!("unexpected request") };
        assert!(matches!(
            account.apple_search_with(" ", unexpected),
            Err(Unavailable)
        ));
        assert!(matches!(
            account.apple_search_with(&"x".repeat(513), unexpected),
            Err(Limit)
        ));
        account.music_user = None;
        assert!(matches!(
            account.apple_search_with("a", unexpected),
            Err(Unavailable)
        ));
        account.service = Service::YouTube;
        assert!(matches!(
            account.apple_search_with("a", unexpected),
            Err(Unavailable)
        ));
    }

    #[test]
    fn requires_a_valid_storefront_and_propagates_auth_errors() {
        for id in ["", "../us", "u1", "é"] {
            let result = account().apple_search_with("a", |url| {
                assert_eq!(url.path(), "/v1/me/storefront");
                Ok(storefront(id))
            });
            assert!(matches!(result, Err(Unavailable)));
        }
        assert!(matches!(
            account().apple_search_with("a", |_| Err(AccountError::Unauthorized)),
            Err(AccountError::Unauthorized)
        ));
    }

    #[test]
    fn distinguishes_no_songs_from_invalid_or_oversized_pages() {
        let search = |results: Value| {
            account().apple_search_with("a", |url| match url.path() {
                "/v1/me/storefront" => Ok(storefront("gb")),
                "/v1/catalog/gb/search" => Ok(json!({"results": results})),
                _ => panic!("unexpected endpoint"),
            })
        };
        assert!(search(json!({})).unwrap().is_empty());
        assert!(search(json!({"songs":{"data":[]}})).unwrap().is_empty());
        assert!(matches!(search(json!({"songs":{}})), Err(Unavailable)));
        let items = vec![Value::Null; 11];
        assert!(matches!(
            search(json!({"songs":{"data":items}})),
            Err(Limit)
        ));
    }
}

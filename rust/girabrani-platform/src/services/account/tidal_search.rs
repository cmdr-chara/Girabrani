//! Read-only TIDAL search for the connected user's official player.
use super::{Account, AccountError, CatalogHit, Service};
use crate::services::number;
use AccountError::{Limit, Unauthorized, Unavailable};
use serde_json::Value;
use std::collections::HashMap;
use url::Url;

impl Account {
    pub fn tidal_search(&self, term: &str) -> Result<Vec<CatalogHit>, AccountError> {
        if self.service != Service::Tidal {
            return Err(Unavailable);
        }
        if self.bearer.is_empty() {
            return Err(Unauthorized);
        }
        let url = search_url(term)?;
        let response = self.fetch()(&url)?;
        hits(&response)
    }
}

fn search_url(term: &str) -> Result<Url, AccountError> {
    let term = term.trim();
    if term.is_empty() {
        return Err(Unavailable);
    }
    if term.chars().count() > 256 {
        return Err(Limit);
    }
    // With user OAuth, leave the optional countryCode to TIDAL. Search result
    // IDs are opaque, so the query belongs in the collection filter.
    let mut url =
        Url::parse("https://openapi.tidal.com/v2/searchResults").map_err(|_| Unavailable)?;
    url.query_pairs_mut()
        .append_pair("filter[query]", term)
        .append_pair("include", "tracks.artists,tracks.albums.coverArt");
    Ok(url)
}

pub(super) fn cover_id(item: &Value) -> Option<&str> {
    item["relationships"]["coverArt"]["data"][0]["id"].as_str()
}

pub(super) fn artwork(item: &Value) -> Option<String> {
    item["attributes"]["files"]
        .as_array()?
        .iter()
        .filter_map(|file| {
            Some((
                file["meta"]["width"].as_u64()?.abs_diff(360),
                file["href"].as_str()?,
            ))
        })
        .min_by_key(|(distance, _)| *distance)
        .map(|(_, url)| url.to_owned())
}

fn hits(response: &Value) -> Result<Vec<CatalogHit>, AccountError> {
    let result = &response["data"][0];
    if result["type"] != "searchResults" {
        return Err(Unavailable);
    }
    let tracks = result["relationships"]["tracks"]["data"]
        .as_array()
        .ok_or(Unavailable)?;
    if tracks.is_empty() {
        return Ok(Vec::new());
    }
    // Only the relationship arrays carry ranking and credit order. Track
    // and artist identifiers can be the same in a JSON:API compound document.
    let included: HashMap<_, _> = response["included"]
        .as_array()
        .ok_or(Unavailable)?
        .iter()
        .filter_map(|item| Some(((item["type"].as_str()?, item["id"].as_str()?), item)))
        .collect();

    Ok(tracks
        .iter()
        .filter(|item| item["type"] == "tracks")
        .filter_map(|item| {
            let id = item["id"].as_str().filter(|id| number(id))?;
            let track = included.get(&("tracks", id))?;
            let attrs = &track["attributes"];
            let title = label(&attrs["title"])?;
            let artists = track["relationships"]["artists"]["data"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|credit| credit["type"] == "artists")
                .filter_map(|credit| {
                    let artist = included.get(&("artists", credit["id"].as_str()?))?;
                    label(&artist["attributes"]["name"])
                })
                .collect::<Vec<_>>();
            let artwork = track["relationships"]["albums"]["data"][0]["id"]
                .as_str()
                .and_then(|id| included.get(&("albums", id)))
                .and_then(|album| cover_id(album))
                .and_then(|id| included.get(&("artworks", id)))
                .and_then(|cover| artwork(cover));
            Some(CatalogHit {
                artwork,
                title,
                artist: artists.join(", "),
                link: format!("https://tidal.com/browse/track/{id}"),
                duration: attrs["duration"].as_str().and_then(duration_seconds),
            })
        })
        .take(10)
        .collect())
}

fn label(value: &Value) -> Option<String> {
    let text = value.as_str()?.trim();
    if text.is_empty() || text.len() > 1024 {
        return None;
    }
    Some(text.replace(['\r', '\n'], " "))
}

// TIDAL track lengths are ISO 8601 times, e.g. PT2M58S.
fn duration_seconds(value: &str) -> Option<u64> {
    let mut rest = value.strip_prefix("PT")?;
    if rest.is_empty() {
        return None;
    }
    let mut total = 0_u64;
    for (unit, scale) in [('H', 3600), ('M', 60), ('S', 1)] {
        if let Some((mut amount, tail)) = rest.split_once(unit) {
            if unit == 'S'
                && let Some((whole, fraction)) = amount.split_once('.')
            {
                if fraction.is_empty() || !fraction.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                amount = whole;
            }
            if !amount.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            total = total.checked_add(amount.parse::<u64>().ok()?.checked_mul(scale)?)?;
            rest = tail;
        }
    }
    rest.is_empty().then_some(total)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::Stream;
    use serde_json::json;

    #[test]
    fn requires_a_connected_tidal_account() {
        let mut account = Account {
            service: Service::Apple,
            bearer: Default::default(),
            music_user: None,
            playlists: Vec::new(),
        };
        assert!(matches!(account.tidal_search("a"), Err(Unavailable)));
        account.service = Service::Tidal;
        assert!(matches!(account.tidal_search("a"), Err(Unauthorized)));
    }

    #[test]
    fn query_is_a_single_filter_and_country_is_left_to_tidal() {
        let term = "AC/DC & Björk?countryCode=US+#";
        let url = search_url(&format!(" {term} ")).unwrap();
        assert_eq!(url.host_str(), Some("openapi.tidal.com"));
        assert_eq!(url.path(), "/v2/searchResults");
        assert!(url.fragment().is_none());
        let mut pairs = url.query_pairs();
        assert_eq!(pairs.next(), Some(("filter[query]".into(), term.into())));
        assert_eq!(
            pairs.next(),
            Some((
                "include".into(),
                "tracks.artists,tracks.albums.coverArt".into()
            ))
        );
        assert!(pairs.next().is_none());
        assert_eq!(search_url(" \t"), Err(Unavailable));
        assert!(search_url(&"è".repeat(256)).is_ok());
        assert_eq!(search_url(&"a".repeat(257)), Err(Limit));
    }

    fn results(tracks: Value, included: Value) -> Value {
        json!({
            "data": [{
                "type": "searchResults", "id": "opaque",
                "relationships": {"tracks": {"data": tracks}}
            }],
            "included": included
        })
    }

    #[test]
    fn follows_rank_and_artist_credits_and_rebuilds_the_player_link() {
        let response = results(
            json!([
                {"type":"tracks","id":"42"},
                {"type":"tracks","id":"1/2"},
                {"type":"albums","id":"7"},
                {"type":"tracks","id":"7"}
            ]),
            json!([
                {"type":"tracks","id":"7","attributes":{"title":"Second"}},
                {"type":"tracks","id":"1/2","attributes":{"title":"Invalid"}},
                {"type":"artists","id":"42","attributes":{"name":"B"}},
                {"type":"artists","id":"7","attributes":{"name":"A"}},
                {"type":"albums","id":"7","relationships":{"coverArt":{"data":[{"id":"42"}]}}},
                {"type":"artworks","id":"42","attributes":{"files":[
                    {"href":"large","meta":{"width":1280}},
                    {"href":"https://resources.tidal.com/a.jpg","meta":{"width":320}}
                ]}},
                {"type":"tracks","id":"42","attributes":{
                    "title":" First ","duration":"PT2M58S",
                    "externalLinks":[{"href":"https://example.org"}]
                },"relationships":{"albums":{"data":[{"id":"7"}]},"artists":{"data":[
                    {"type":"artists","id":"7"},{"type":"artists","id":"42"}
                ]}}}
            ]),
        );
        let rows = hits(&response).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].title, "First");
        assert_eq!(rows[0].artist, "A, B");
        assert_eq!(rows[0].duration, Some(178));
        assert_eq!(
            rows[0].artwork.as_deref(),
            Some("https://resources.tidal.com/a.jpg")
        );
        assert_eq!(rows[1].artwork, None);
        assert_eq!(rows[0].link, "https://tidal.com/browse/track/42");
        let stream = Stream::parse(&rows[0].link).unwrap();
        assert_eq!(stream.name(), "TIDAL");
        assert_eq!(stream.link(), rows[0].link);
        assert_eq!(rows[1].title, "Second");
        assert!(rows[1].duration.is_none());
    }

    #[test]
    fn caps_results_and_distinguishes_empty_from_malformed() {
        let tracks: Vec<_> = (1..=12)
            .map(|id| json!({"type":"tracks","id":id.to_string(),"attributes":{"title":"Song"}}))
            .collect();
        let rows = hits(&results(json!(tracks), json!(tracks))).unwrap();
        assert_eq!(rows.len(), 10);
        assert_eq!(rows[9].link, "https://tidal.com/browse/track/10");
        assert!(hits(&results(json!([]), Value::Null)).unwrap().is_empty());
        assert!(matches!(hits(&json!({})), Err(Unavailable)));
    }

    #[test]
    fn converts_track_times_to_whole_seconds_without_overflow() {
        assert_eq!(duration_seconds("PT1H3M4.25S"), Some(3784));
        assert_eq!(duration_seconds("PT90S"), Some(90));
        for invalid in ["PT", "PT2M1H", "PT-1S", "PT1.S", "PT18446744073709551615H"] {
            assert_eq!(duration_seconds(invalid), None);
        }
    }
}

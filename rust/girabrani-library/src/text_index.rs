use crate::{Catalog, Forgiving, fold, forgiving::letter_mask, local_track};
use std::sync::OnceLock;

/// Ends each field, so a match never spans two of them.
const FIELD_END: char = '\0';

/// Folded text of every searchable field, laid out track by track.
#[derive(Default)]
pub struct TextIndex {
    text: String,
    /// Where each track's fields stop in `text`.
    ends: Vec<usize>,
    /// Built on the first fuzzy search, so exact lookups need no extra index.
    masks: OnceLock<Box<[u64]>>,
    prefix: Prefix,
}

#[derive(Default)]
struct Prefix {
    needle: String,
    // Catalog ID and first literal occurrence. A longer literal cannot start earlier.
    candidates: Vec<(usize, usize)>,
}

impl TextIndex {
    pub fn new(catalog: &Catalog, composers: &[String], years: &[String]) -> Self {
        let mut text = String::with_capacity(catalog.tracks.len() * 128);
        let mut ends = Vec::with_capacity(catalog.tracks.len());
        // An artist can appear on thousands of tracks. Normalize non-ASCII
        // credits once and borrow the already lowercased ASCII keys directly.
        let artists: Vec<std::borrow::Cow<'_, str>> = catalog
            .artists
            .iter()
            .map(|artist| {
                if artist.key.is_ascii() {
                    artist.key.as_str().into()
                } else {
                    fold(&artist.key).into()
                }
            })
            .collect();
        for (index, track) in catalog.tracks.iter().enumerate() {
            // The immutable catalog keys are already lowercase. User edits
            // below still need the complete folding step.
            let field = |text: &mut String, value: &str| {
                if value.is_ascii() {
                    text.push_str(value);
                } else {
                    crate::forgiving::fold_into(value, text);
                }
                text.push(FIELD_END);
            };
            field(&mut text, &track.title_key);
            text.push_str(&artists[track.artist_index]);
            text.push(FIELD_END);
            let mut source = None;
            if let Some(keys) = catalog.local.get(index) {
                source = local_track(index);
                field(&mut text, &keys.file);
                field(&mut text, &keys.folder);
                keys.tags.iter().for_each(|tag| field(&mut text, tag));
            }
            let composer = composers
                .get(index)
                .or(source.and_then(|t| t.composer.as_ref()));
            let year = years.get(index).or(source.and_then(|t| t.year.as_ref()));
            for tag in [composer, year].into_iter().flatten() {
                if !tag.is_empty() {
                    crate::forgiving::fold_into(tag, &mut text);
                    text.push(FIELD_END);
                }
            }
            ends.push(text.len());
        }
        Self {
            text,
            ends,
            ..Self::default()
        }
    }

    fn tracks(&self) -> impl Iterator<Item = &str> {
        let mut start = 0;
        self.ends.iter().map(move |&end| {
            let track = &self.text[start..end];
            start = end;
            track
        })
    }

    /// Whether each track matches, by catalog index. An empty query matches nothing.
    /// Typos are forgiven only when no track holds the query as written.
    pub fn matches(&self, query: &str) -> Vec<bool> {
        self.find(query, None)
    }

    /// Reuse literal hits while typing. A changed prefix or a dense result
    /// falls back to the contiguous scan. Fuzzy results never restrict later queries.
    pub fn matches_incremental(&mut self, query: &str) -> Vec<bool> {
        let mut prefix = std::mem::take(&mut self.prefix);
        let hits = self.find(query, Some(&mut prefix));
        self.prefix = prefix;
        hits
    }

    fn find(&self, query: &str, mut prefix: Option<&mut Prefix>) -> Vec<bool> {
        let needle = fold(query.trim());
        let mut hits = vec![false; self.ends.len()];
        if needle.is_empty() || needle.contains(FIELD_END) {
            return hits;
        }
        let finder = memchr::memmem::Finder::new(needle.as_bytes());
        let bytes = self.text.as_bytes();
        let exact = if let Some(saved) = &mut prefix
            && !saved.needle.is_empty()
            && needle.starts_with(&saved.needle)
        {
            let prefix_len = saved.needle.len();
            let suffix = &needle.as_bytes()[prefix_len..];
            saved.candidates.retain_mut(|(track, start)| {
                let end = self.ends[*track];
                if !bytes[*start + prefix_len..end].starts_with(suffix) {
                    // This occurrence failed, but a later (possibly overlapping)
                    // occurrence of the same prefix can still match.
                    let Some(offset) = finder.find(&bytes[*start + 1..end]) else {
                        return false;
                    };
                    *start += offset + 1;
                }
                hits[*track] = true;
                true
            });
            !saved.candidates.is_empty()
        } else {
            // Dense prefixes are cheaper to scan contiguously. Retain at
            // most one candidate per eight tracks for large catalogs.
            let limit = (self.ends.len() / 8).max(16);
            if let Some(saved) = &mut prefix {
                saved.needle.clear();
                saved.candidates.clear();
            }
            if needle.len() == 1 {
                prefix = None;
            }
            let (mut at, mut track) = (0, 0);
            while let Some(found) = finder.find(&bytes[at..]) {
                let position = at + found;
                while self.ends[track] <= position {
                    track += 1;
                }
                hits[track] = true;
                if let Some(saved) = &mut prefix {
                    if saved.candidates.len() < limit {
                        saved.candidates.push((track, position));
                    } else {
                        saved.candidates.clear();
                        prefix = None;
                    }
                }
                at = self.ends[track];
                track += 1;
            }
            at != 0
        };
        if !exact && let Some(mut forgiving) = Forgiving::after_miss(&needle) {
            let masks = self
                .masks
                .get_or_init(|| self.tracks().map(letter_mask).collect());
            for ((hit, text), &mask) in hits.iter_mut().zip(self.tracks()).zip(masks.iter()) {
                *hit = forgiving.possible(mask) && forgiving.matches(text);
            }
        }
        if let Some(saved) = prefix {
            saved.needle = needle;
        }
        hits
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sort;

    #[test]
    fn incremental_matches_full_scan_through_edits_and_later_occurrences() {
        let mut catalog = Catalog::fixture(500);
        catalog.rename(0, "Caffè café noir".into());
        catalog.rename(1, "Morgen 東京の夜".into());
        catalog.rename(2, "Straße".into());
        let mut index = TextIndex::new(&catalog, &[], &[]);
        for query in [
            "c",
            "ca",
            "caf",
            "CAFÉ",
            "cafe n",
            "cafe no",
            "caffe",
            "caffè",
            "caf",
            "cafe",
            "cafe\0",
            "",
            "t",
            "tr",
            "trio",
            "trio 00",
            "東",
            "東京",
            "東京の月",
            "st",
            "stra",
            "straß",
            "strasse",
            "strases",
            "a",
            "au",
            "auo",
            "auor",
            "auorra",
        ] {
            assert_eq!(
                index.matches_incremental(query),
                index.matches(query),
                "{query}"
            );
        }
    }

    #[test]
    fn a_fuzzy_extension_can_match_tracks_missing_from_the_literal_prefix() {
        let mut catalog = Catalog::fixture(500);
        catalog.rename(0, "Timbre".into());
        catalog.rename(1, "Timothy".into());
        let mut index = TextIndex::new(&catalog, &[], &[]);
        assert!(index.matches_incremental("timo")[1]);
        assert_eq!(index.prefix.candidates.len(), 1);
        assert!(index.matches_incremental("timore")[0]);
        assert!(index.prefix.candidates.is_empty());
        assert_eq!(
            index.matches_incremental("timores"),
            index.matches("timores")
        );
        assert!(index.matches_incremental("trio").iter().all(|hit| *hit));
        assert!(index.prefix.candidates.is_empty());
    }

    #[test]
    fn fuzzy_filter_is_lazy_and_keeps_matches_across_fields_and_scripts() {
        let mut catalog = Catalog::fixture(500);
        catalog.rename(0, "Caffè 東京の夜".into());
        let index = TextIndex::new(&catalog, &[], &[]);
        assert!(index.matches("caffe")[0]);
        assert!(index.masks.get().is_none());
        for query in ["cafe", "東京の月", "trio cafe", "auorra", "unmatched"] {
            let mut matcher = Forgiving::new(query);
            let expected: Vec<_> = index.tracks().map(|text| matcher.matches(text)).collect();
            assert_eq!(index.matches(query), expected, "{query}");
        }
        assert!(index.masks.get().is_some());
    }

    #[test]
    fn index_finds_what_a_scan_finds() {
        let catalog = Catalog::fixture(500);
        let mut composers = vec![String::new(); 500];
        let mut years = composers.clone();
        composers[7] = "Élan VITAL".into();
        years[9] = "1987".into();
        let index = TextIndex::new(&catalog, &composers, &years);
        let title = catalog.tracks()[42].title.to_uppercase();
        for query in [
            "a", " AUROra ", "0042", "trio 12", "élan", "1987", "absent", &title,
        ] {
            let mut scan =
                catalog.rows_with_tags(query, Sort::Title, &[0; 500], &composers, &years);
            scan.sort_unstable();
            let hits = index.matches(query);
            let found: Vec<_> = (0..500).filter(|&i| hits[i]).collect();
            assert_eq!(found, scan, "{query}");
        }
        assert!(!index.matches("\0").contains(&true));
        assert!(!index.matches("  ").contains(&true));
    }
}

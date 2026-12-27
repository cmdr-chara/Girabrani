use crate::{Catalog, Forgiving, fold, local_track};

/// Ends each field, so a match never spans two of them.
const FIELD_END: char = '\0';

/// Folded text of every searchable field, laid out track by track.
#[derive(Default)]
pub struct TextIndex {
    text: String,
    /// Where each track's fields stop in `text`.
    ends: Vec<usize>,
}

impl TextIndex {
    pub fn new(catalog: &Catalog, composers: &[String], years: &[String]) -> Self {
        let mut text = String::with_capacity(catalog.tracks.len() * 128);
        let mut ends = Vec::with_capacity(catalog.tracks.len());
        for (index, track) in catalog.tracks.iter().enumerate() {
            let mut field = |value: &str| {
                crate::forgiving::fold_into(value, &mut text);
                text.push(FIELD_END);
            };
            field(&track.title_key);
            field(&catalog.artists[track.artist_index].key);
            let mut source = None;
            if let Some(keys) = catalog.local.get(index) {
                source = local_track(index);
                field(&keys.file);
                field(&keys.folder);
                keys.tags.iter().for_each(|tag| field(tag));
            }
            let composer = composers
                .get(index)
                .or(source.and_then(|t| t.composer.as_ref()));
            let year = years.get(index).or(source.and_then(|t| t.year.as_ref()));
            for tag in [composer, year].into_iter().flatten() {
                if !tag.is_empty() {
                    field(tag);
                }
            }
            ends.push(text.len());
        }
        Self { text, ends }
    }

    /// Whether each track matches, by catalog index. An empty query matches nothing.
    /// Typos are forgiven only when no track holds the query as written.
    pub fn matches(&self, query: &str) -> Vec<bool> {
        let needle = fold(query.trim());
        let mut hits = vec![false; self.ends.len()];
        if needle.is_empty() || needle.contains(FIELD_END) {
            return hits;
        }
        let finder = memchr::memmem::Finder::new(needle.as_bytes());
        let (mut at, mut track) = (0, 0);
        while let Some(found) = finder.find(&self.text.as_bytes()[at..]) {
            let position = at + found;
            // Both the matches and the track boundaries advance monotonically.
            // Common letters can hit nearly every track in a large catalog.
            while self.ends[track] <= position {
                track += 1;
            }
            hits[track] = true;
            at = self.ends[track];
        }
        if at == 0
            && let Some(mut forgiving) = Forgiving::after_miss(&needle)
        {
            let mut start = 0;
            for (hit, &end) in hits.iter_mut().zip(&self.ends) {
                *hit = forgiving.matches(&self.text[start..end]);
                start = end;
            }
        }
        hits
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sort;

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

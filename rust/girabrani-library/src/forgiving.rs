//! Search that ignores accents and, when nothing else matches, small typos.
use std::collections::HashMap;
use unicode_normalization::UnicodeNormalization;

/// Lowercase text without Latin, Greek or Cyrillic accents.
pub fn fold(text: &str) -> String {
    let mut folded = String::with_capacity(text.len());
    fold_into(text, &mut folded);
    folded
}

/// The catalog index can append each field directly into its shared buffer.
pub(super) fn fold_into(text: &str, folded: &mut String) {
    if text.is_ascii() {
        let start = folded.len();
        folded.push_str(text);
        folded[start..].make_ascii_lowercase();
        return;
    }
    // Kana voicing marks lie outside this range: they change the letter.
    for c in text
        .nfkd()
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .flat_map(char::to_lowercase)
    {
        match c {
            '\u{300}'..='\u{36f}' => {}
            'ß' => folded.push_str("ss"),
            'æ' => folded.push_str("ae"),
            'œ' => folded.push_str("oe"),
            'ø' => folded.push('o'),
            'ł' => folded.push('l'),
            'đ' | 'ð' => folded.push('d'),
            'ı' => folded.push('i'),
            '‘' | '’' => folded.push('\''),
            _ => folded.push(c),
        }
    }
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|word| !word.is_empty())
}

// Each edit can remove at most one distinct letter. Collisions only admit
// extra candidates, which still go through the full distance check.
pub(super) fn letter_mask(word: &str) -> u64 {
    word.chars()
        .fold(0, |mask, c| mask | (1 << (c as u32 & 63)))
}

struct Word {
    text: String,
    letters: Vec<char>,
    mask: u64,
    typos: usize,
    // Three distance rows, reused across every candidate in this query.
    scratch: Vec<usize>,
}

/// A folded query whose words may each hold a typo or two, in any order.
pub struct Forgiving<'a> {
    words: Vec<Word>,
    /// Cache the first 32 terms as bits. Check the remaining terms only
    /// for candidates that already match all 32.
    seen: HashMap<&'a str, u32>,
}

impl<'a> Forgiving<'a> {
    /// Once the literal search fails, a single unmodified word with no typo
    /// allowance cannot match a prefix either. Keep punctuation and multiple
    /// words on the fallback path because tokenization can change the result.
    pub fn after_miss(query: &str) -> Option<Self> {
        let matcher = Self::new(query);
        match matcher.words.as_slice() {
            [] => None,
            [word] if word.typos == 0 && word.text == query => None,
            _ => Some(matcher),
        }
    }

    pub fn new(query: &str) -> Self {
        let words = words(query)
            .map(|word| {
                let letters: Vec<_> = word.chars().collect();
                let typos = match letters.len() {
                    // A wrong digit names something else.
                    _ if word.contains(|c: char| c.is_numeric()) => 0,
                    0..4 => 0,
                    4..8 => 1,
                    _ => 2,
                };
                Word {
                    text: word.into(),
                    letters,
                    mask: letter_mask(word),
                    typos,
                    scratch: Vec::new(),
                }
            })
            .collect();
        Self {
            words,
            seen: HashMap::new(),
        }
    }

    /// A track must be able to supply every term. As in matches(), leave
    /// terms beyond the first 32 for tracks that pass the initial check.
    pub(super) fn possible(&self, mask: u64) -> bool {
        self.words
            .iter()
            .take(u32::BITS as usize)
            .all(|wanted| wanted.possible(mask))
    }

    /// Whether folded `text` holds every word of the query.
    pub fn matches(&mut self, text: &'a str) -> bool {
        let cached = self.words.len().min(u32::BITS as usize);
        let (first, rest) = self.words.split_at_mut(cached);
        let all = (1u64 << cached) - 1;
        let mut found = 0;
        for word in words(text) {
            let mask = letter_mask(word);
            if !first.iter().any(|wanted| wanted.possible(mask)) {
                continue;
            }
            let hits = *self.seen.entry(word).or_insert_with(|| {
                first.iter_mut().enumerate().fold(0, |bits, (i, wanted)| {
                    bits | (u32::from(wanted.matches(word)) << i)
                })
            });
            found |= u64::from(hits);
            if found == all {
                return all != 0
                    && rest
                        .iter_mut()
                        .all(|wanted| words(text).any(|w| wanted.matches(w)));
            }
        }
        false
    }
}

impl Word {
    fn possible(&self, mask: u64) -> bool {
        (self.mask & !mask).count_ones() as usize <= self.typos
    }

    fn matches(&mut self, word: &str) -> bool {
        // Short words match from the start, or "a" would match nearly everything.
        if word.starts_with(&self.text) || self.typos > 0 && word.contains(&self.text) {
            return true;
        }
        self.typos > 0 && self.near(word)
    }

    /// Whether some beginning of `word` is within the allowed typos, so results show while typing.
    /// A typo is a wrong, missing, extra or swapped letter.
    fn near(&mut self, word: &str) -> bool {
        let wanted = &self.letters;
        let stride = wanted.len() + 1;
        self.scratch.resize(3 * stride, 0);
        let (mut before, rows) = self.scratch.split_at_mut(stride);
        let (mut last, mut row) = rows.split_at_mut(stride);
        // The transposition row is never read until the second letter.
        for (i, cost) in last.iter_mut().enumerate() {
            *cost = i;
        }
        let mut previous = None;
        for (i, letter) in word.chars().take(wanted.len() + self.typos).enumerate() {
            row[0] = i + 1;
            for j in 0..wanted.len() {
                let mut cost = (last[j] + usize::from(wanted[j] != letter))
                    .min(last[j + 1] + 1)
                    .min(row[j] + 1);
                if j > 0 && previous == Some(wanted[j]) && wanted[j - 1] == letter {
                    cost = cost.min(before[j - 1] + 1);
                }
                row[j + 1] = cost;
            }
            if row[wanted.len()] <= self.typos {
                return true;
            }
            if row.iter().min() > Some(&self.typos) {
                return false;
            }
            (before, last, row) = (last, row, before);
            previous = Some(letter);
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folding_drops_accents_but_keeps_kana() {
        assert_eq!(
            fold("Élan Beyoncé MÖTLEY Straße Ólafur Łódź"),
            "elan beyonce motley strasse olafur lodz"
        );
        assert_eq!(fold("İstanbul Don’t"), "istanbul don't");
        assert_ne!(fold("ガ"), fold("カ"));
    }

    #[test]
    fn every_query_term_is_required_across_bitset_boundaries() {
        for count in [1, 2, 31, 32, 33, 64, 65] {
            let terms: Vec<_> = (0..count).map(|i| format!("{i:04}")).collect();
            let query = terms.join(" ");
            for missing in 0..count {
                let mut subset = terms.clone();
                subset.remove(missing);
                assert!(
                    !Forgiving::new(&query).matches(&subset.join(" ")),
                    "missing term {missing} of {count}"
                );
            }
            let reversed = terms.into_iter().rev().collect::<Vec<_>>().join(" ");
            assert!(Forgiving::new(&query).matches(&reversed));
        }
    }

    #[test]
    fn impossible_words_skip_the_cache_without_changing_multi_term_matches() {
        let text = (0..1000).map(|id| format!("{id} ")).collect::<String>();
        let mut query = Forgiving::new("harbor 東京");
        assert!(!query.matches(&text));
        assert!(query.seen.is_empty());
        assert!(query.matches("東京都 habror"));
        // These distinct letters collide under the 6-bit mask.
        assert!(!Forgiving::new("ab").matches("ġĢ"));
    }

    #[test]
    fn single_edits_match_at_each_character_including_folded_accents() {
        for title in ["Caffè", "Beyoncé", "Ångström", "παράθυρο", "東京の夜"] {
            let query = fold(title);
            let letters: Vec<_> = query.chars().collect();
            let check = |candidate: &[char]| {
                let text: String = candidate.iter().collect();
                assert!(Forgiving::new(&query).matches(&text), "{query} vs {text}");
            };
            for at in 0..letters.len() {
                let mut candidate = letters.clone();
                candidate[at] = 'x';
                check(&candidate);
                candidate.remove(at);
                check(&candidate);
                let mut candidate = letters.clone();
                candidate.swap(at, (at + 1).min(letters.len() - 1));
                check(&candidate);
            }
        }
    }

    #[test]
    fn a_literal_miss_only_skips_redundant_fallbacks() {
        for query in ["a", "zzz", "1998", "雪", "?!"] {
            assert!(Forgiving::after_miss(query).is_none());
        }
        for (query, text) in [("halo", "hallo"), ("fox!", "fox"), ("b a", "a b")] {
            assert!(Forgiving::after_miss(query).unwrap().matches(text));
        }
    }

    #[test]
    fn successive_candidates_do_not_inherit_distances_after_early_returns() {
        let mut query = Forgiving::new("harbor");
        for (candidate, expected) in [
            ("xxxx", false),
            ("habror", true),
            ("har", false),
            ("harbo", true),
            ("hzzz", false),
            ("harbour", true),
        ] {
            assert_eq!(query.matches(candidate), expected, "{candidate}");
        }
    }

    #[test]
    fn typos_are_forgiven_in_proportion_to_the_word() {
        let hit = |query: &str, text: &str| Forgiving::new(&fold(query)).matches(&fold(text));
        for query in [
            "megalovnia",
            "megaolvania",
            "megallovania",
            "megelo",
            "fox megalovania",
        ] {
            assert!(hit(query, "MEGALOVANIA\0Toby Fox"), "{query}");
        }
        assert!(hit("beyonse halo", "Halo\0Beyoncé"));
        assert!(!hit("cat", "Car"));
        assert!(!hit("1987", "1988"));
        assert!(!hit("halo queen", "Halo\0Beyoncé"));
        assert!(!hit("?!", "Halo"));
    }
}

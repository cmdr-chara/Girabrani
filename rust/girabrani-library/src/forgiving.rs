//! Search that ignores accents and, when nothing else matches, small typos.
use std::collections::HashMap;
use unicode_normalization::UnicodeNormalization;

/// Lowercase text without Latin, Greek or Cyrillic accents.
pub fn fold(text: &str) -> String {
    if text.is_ascii() {
        return text.to_ascii_lowercase();
    }
    let mut folded = String::with_capacity(text.len());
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
    folded
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|word| !word.is_empty())
}

struct Word {
    text: String,
    letters: Vec<char>,
    typos: usize,
}

/// A folded query whose words may each hold a typo or two, in any order.
pub struct Forgiving<'a> {
    words: Vec<Word>,
    /// Which query words each distinct word matches, as bits.
    seen: HashMap<&'a str, u32>,
}

impl<'a> Forgiving<'a> {
    pub fn new(query: &str) -> Self {
        let words = words(query)
            .take(u32::BITS as usize)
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
                    typos,
                }
            })
            .collect();
        Self {
            words,
            seen: HashMap::new(),
        }
    }

    /// Whether folded `text` holds every word of the query.
    pub fn matches(&mut self, text: &'a str) -> bool {
        let all = (1u64 << self.words.len()) - 1;
        let mut found = 0;
        for word in words(text) {
            let hits = *self.seen.entry(word).or_insert_with(|| {
                self.words
                    .iter()
                    .enumerate()
                    .filter(|(_, wanted)| wanted.matches(word))
                    .fold(0, |bits, (i, _)| bits | 1 << i)
            });
            found |= u64::from(hits);
            if found == all {
                return all != 0;
            }
        }
        false
    }
}

impl Word {
    fn matches(&self, word: &str) -> bool {
        // Short words match from the start, or "a" would match nearly everything.
        if word.starts_with(&self.text) || self.typos > 0 && word.contains(&self.text) {
            return true;
        }
        self.typos > 0 && self.near(word)
    }

    /// Whether some beginning of `word` is within the allowed typos, so results show while typing.
    /// A typo is a wrong, missing, extra or swapped letter.
    fn near(&self, word: &str) -> bool {
        let wanted = &self.letters;
        let mut before = vec![0; wanted.len() + 1];
        let mut last: Vec<usize> = (0..=wanted.len()).collect();
        let mut previous = None;
        for (i, letter) in word.chars().take(wanted.len() + self.typos).enumerate() {
            let mut row = vec![i + 1; wanted.len() + 1];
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
            before = std::mem::replace(&mut last, row);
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

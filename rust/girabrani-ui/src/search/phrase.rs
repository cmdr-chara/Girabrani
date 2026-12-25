use girabrani_library::fold;
use girabrani_lyrics::Line;

// Folding can expand a letter or change its byte length. Keep one pair of
// original and normalized byte offsets per block, even on a single long line.
const BLOCK: usize = 24;

pub(super) struct Verse {
    original: Box<str>,
    normalized: Box<str>,
    offsets: Box<[(usize, usize)]>,
}

pub(super) struct Snippet {
    pub text: String,
    pub highlight: Option<std::ops::Range<usize>>,
}

pub(super) fn normalize(text: &str) -> String {
    normalize_blocks(text, BLOCK, |_, _| {})
}

fn normalize_blocks(text: &str, block: usize, mut record: impl FnMut(usize, usize)) -> String {
    let mut normalized = String::with_capacity(text.len());
    let mut space = false;
    let mut start = 0;
    while start < text.len() {
        record(start, normalized.len());
        let rest = &text[start..];
        let len = rest
            .char_indices()
            .nth(block)
            .map_or(rest.len(), |(i, _)| i);
        let piece = &rest[..len];
        let folded;
        let letters = if piece.is_ascii() {
            piece
        } else {
            folded = fold(piece);
            &folded
        };
        for c in letters.chars() {
            // fold decomposes voiced kana into a letter and a combining mark.
            if c.is_alphanumeric() || matches!(c, '\u{3099}' | '\u{309a}') {
                if space {
                    normalized.push(' ');
                    space = false;
                }
                normalized.push(c.to_ascii_lowercase());
            } else {
                space = !normalized.is_empty();
            }
        }
        start += len;
    }
    normalized
}

impl Verse {
    pub(super) fn new(lines: &[Line]) -> Self {
        let mut original = String::new();
        for word in lines.iter().flat_map(|line| line.text.split_whitespace()) {
            if !original.is_empty() {
                original.push(' ');
            }
            original.push_str(word);
        }
        let mut offsets = Vec::new();
        let normalized = normalize_blocks(&original, BLOCK, |i, j| offsets.push((i, j)));
        Self {
            original: original.into_boxed_str(),
            normalized: normalized.into_boxed_str(),
            offsets: offsets.into_boxed_slice(),
        }
    }

    pub(super) fn bytes(&self) -> usize {
        self.original.len() + self.normalized.len() + std::mem::size_of_val(&*self.offsets)
    }

    pub(super) fn snippet(&self, normalized_query: &str) -> Option<Snippet> {
        if normalized_query.is_empty() {
            return None;
        }
        let found = self.normalized.find(normalized_query)?;
        let block = self.offsets.partition_point(|&(_, pos)| pos <= found) - 1;
        // One block of context before the hit and up to four from its start.
        let mut start = self.offsets[block.saturating_sub(1)].0;
        let mut end = self
            .offsets
            .get(block + 4)
            .map_or(self.original.len(), |&(pos, _)| pos);
        if start > 0
            && let Some(i) = self.original[start..self.offsets[block].0].find(' ')
        {
            start += i + 1;
        }
        if end < self.original.len() {
            let last = self.offsets[block + 3].0;
            if let Some(i) = self.original[last..end].rfind(' ') {
                end = last + i;
            }
        }
        let excerpt = self.original[start..end].trim();
        let before = if start > 0 { "…" } else { "" };
        let after = if end < self.original.len() { "…" } else { "" };
        let text = format!("{before}{excerpt}{after}");
        // Only the short excerpt needs a source offset for each character.
        let mut positions = Vec::new();
        let folded = normalize_blocks(&text, 1, |i, j| positions.push((i, j)));
        let highlight = folded.find(normalized_query).map(|at| {
            let first = positions.partition_point(|&(_, j)| j <= at) - 1;
            let last = positions.partition_point(|&(_, j)| j < at + normalized_query.len());
            positions[first].0..positions.get(last).map_or(text.len(), |&(i, _)| i)
        });
        Some(Snippet { text, highlight })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verse(lines: &[&str]) -> Verse {
        Verse::new(&girabrani_lyrics::by_bar(lines, 10_000))
    }

    #[test]
    fn matches_across_lines_and_preserves_the_original_words() {
        let lyrics = verse(&["  C’è   un caffè,", "", "sotto la Luna!"]);
        let query = normalize("C'e un CAFFE — sotto");
        assert_eq!(query, "c e un caffe sotto");
        let hit = lyrics.snippet(&query).unwrap();
        assert_eq!(hit.text, "C’è un caffè, sotto la Luna!");
        assert_eq!(&hit.text[hit.highlight.unwrap()], "C’è un caffè, sotto");
        assert!(lyrics.snippet("luna sotto").is_none());
    }

    #[test]
    fn skips_empty_searches_and_empty_lyrics() {
        assert!(verse(&["Ciao"]).snippet(&normalize(" …?! ")).is_none());
        let empty = Verse::new(&[]);
        assert!(empty.snippet("ciao").is_none());
        assert_eq!(empty.bytes(), 0);
    }

    #[test]
    fn keeps_kana_voicing_and_non_latin_letters() {
        let lyrics = verse(&["東京、風が", "吹く"]);
        assert!(lyrics.snippet(&normalize("風か 吹く")).is_none());
        let hit = lyrics.snippet(&normalize("風が 吹く")).unwrap();
        assert_eq!(hit.text, "東京、風が 吹く");
        assert_eq!(&hit.text[hit.highlight.unwrap()], "風が 吹く");
    }

    #[test]
    fn bounds_the_first_hit_after_expansions_on_a_long_line() {
        let padding = "ß猫é".repeat(300);
        let text = format!("{padding} Prima STELLA {padding} Seconda STELLA");
        let lyrics = verse(&[&text]);
        let excerpt = lyrics.snippet("stella").unwrap();
        assert!(excerpt.text.contains("Prima STELLA"));
        assert_eq!(&excerpt.text[excerpt.highlight.unwrap()], "STELLA");
        assert!(excerpt.text.chars().count() <= 5 * BLOCK + 2);
        assert!(lyrics.bytes() >= text.len() + normalize(&text).len());
    }
}

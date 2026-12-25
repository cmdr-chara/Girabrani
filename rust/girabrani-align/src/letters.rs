//! Lyrics in the letters the listening model knows.
use girabrani_lyrics::Line;
use unicode_normalization::UnicodeNormalization;

/// The model's outputs in order. The first stands for silence between letters.
const LETTERS: &str = "-aienoutsrmkldghybpwcvjzf'qx";
pub(crate) const SILENCE: usize = 0;
pub(crate) const COUNT: usize = LETTERS.len();

pub(crate) fn letters(word: &str) -> Vec<usize> {
    let mut letters = Vec::new();
    for c in word.chars().flat_map(char::to_lowercase).nfkd() {
        let own = [c].map(|c| {
            if matches!(c, '’' | '‘' | 'ʼ') {
                '\''
            } else {
                c
            }
        });
        let spelled: &[char] = match c {
            'ß' => &['s', 's'],
            'œ' => &['o', 'e'],
            'æ' => &['a', 'e'],
            'ø' => &['o'],
            'ł' => &['l'],
            'đ' | 'ð' => &['d'],
            'þ' => &['t', 'h'],
            'ı' => &['i'],
            '-' => &[],
            _ => &own,
        };
        letters.extend(spelled.iter().filter_map(|c| LETTERS.find(*c)));
    }
    letters
}

/// Whether the words are spelled in letters the model can hear. Japanese or Cyrillic are not.
pub fn readable(lines: &[Line]) -> bool {
    let (mut known, mut other) = (0, 0);
    for c in lines.iter().flat_map(|line| line.text.chars()) {
        if c.is_alphabetic() {
            if letters(c.encode_utf8(&mut [0; 4])).is_empty() {
                other += 1;
            } else {
                known += 1;
            }
        }
    }
    known > other * 9
}

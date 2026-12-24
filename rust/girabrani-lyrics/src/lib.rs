//! Timed local lyrics in playback milliseconds. Text ranges are UTF-8 bytes for Rune.
#![forbid(unsafe_code)]

mod parse;

use std::{ops::Range, sync::Arc};

pub use parse::{read, read_document};

#[derive(Clone, Debug)]
pub struct Word {
    pub bytes: Range<usize>,
    pub start_ms: i64,
    pub end_ms: Option<i64>,
}

#[derive(Clone, Debug)]
pub struct Line {
    pub start_ms: Option<i64>,
    pub text: Arc<str>,
    /// Lines that share this one's time, such as a translation or a pronunciation.
    pub note: Option<Arc<str>>,
    pub words: Vec<Word>,
}

impl Line {
    pub fn word_at(&self, ms: u32) -> Option<&Word> {
        let time = i64::from(ms);
        let last = self.words.partition_point(|word| word.start_ms <= time);
        let word = self.words.get(last.checked_sub(1)?)?;
        word.end_ms.is_none_or(|end| time < end).then_some(word)
    }
}

/// The demo's instrumental studies have one line per bar, with evenly spaced words.
/// Imported lyrics never use these generated timings.
pub fn by_bar(verse: &[&str], duration_ms: u32) -> Vec<Line> {
    let bar = |index: usize| index as i64 * i64::from(duration_ms) / verse.len() as i64;
    verse
        .iter()
        .enumerate()
        .map(|(i, &text)| {
            let start = bar(i);
            let length = bar(i + 1) - start;
            let count = text.split_whitespace().count() as i64;
            let at = |j: usize| start + j as i64 * length / count;
            let mut offset = 0;
            let words = text
                .split_inclusive(char::is_whitespace)
                .filter_map(|piece| {
                    let from = offset;
                    offset += piece.len();
                    let end = from + piece.trim_end().len();
                    (from < end).then_some(from..end)
                })
                .enumerate()
                .map(|(j, bytes)| Word {
                    bytes,
                    start_ms: at(j),
                    end_ms: Some(at(j + 1)),
                })
                .collect();
            Line {
                start_ms: Some(start),
                text: text.into(),
                note: None,
                words,
            }
        })
        .collect()
}

/// Lines are either all timed and sorted, or all plain text.
pub fn active(lines: &[Line], position_ms: u32) -> Option<usize> {
    lines
        .partition_point(|line| line.start_ms.is_some_and(|ms| ms <= i64::from(position_ms)))
        .checked_sub(1)
}

/// Keep the transport's normal update rate, waking sooner at a cue boundary.
pub fn next_change(lines: &[Line], position_ms: u32) -> Option<i64> {
    let now = i64::from(position_ms);
    let index = active(lines, position_ms);
    let next_line = lines
        .get(index.map_or(0, |i| i + 1))
        .and_then(|line| line.start_ms);
    let Some(index) = index else { return next_line };
    let words = &lines[index].words;
    let next = words.partition_point(|word| word.start_ms <= now);
    let next_start = words.get(next).map(|word| word.start_ms);
    let end = next
        .checked_sub(1)
        .and_then(|i| words[i].end_ms)
        .filter(|&end| end > now);
    [next_line, next_start, end].into_iter().flatten().min()
}

#[cfg(test)]
mod tests;

use super::{Line, Word};
use std::io::Read;

const MAX_UNITS: usize = 128 * 1024;
const MAX_LINES: usize = 5000;
const MAX_WORDS: usize = 20_000;

/// Read UTF-8 TXT, LRC or enhanced LRC. Reject a partial or oversized document.
pub fn read(reader: impl Read) -> Option<Vec<Line>> {
    read_document(reader).map(|(_, lines)| lines)
}

/// Keep the original cues for saving locally without re-encoding word ranges.
pub fn read_document(reader: impl Read) -> Option<(String, Vec<Line>)> {
    let (source, mut lines) = parse_document(reader)?;
    crate::add_readings(&mut lines);
    Some((source, lines))
}

fn parse_document(reader: impl Read) -> Option<(String, Vec<Line>)> {
    let mut source = String::new();
    reader
        .take((MAX_UNITS * 3 + 1) as u64)
        .read_to_string(&mut source)
        .ok()?;
    if source.encode_utf16().count() > MAX_UNITS
        || source
            .bytes()
            .any(|b| matches!(b, 0..=8 | 11 | 12 | 14..=31 | 127))
    {
        return None;
    }
    let source = source
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    if source
        .trim_start()
        .strip_prefix('<')
        .and_then(|s| s.chars().next())
        .is_some_and(|c| c.is_alphabetic() || matches!(c, '_' | '?' | '!' | '/'))
    {
        return None;
    }
    let mut offset = 0_i64;
    let mut plain = Vec::new();
    let mut timed = Vec::new();
    let mut word_count = 0;
    for (index, raw) in source.split('\n').enumerate() {
        if index >= MAX_LINES {
            return None;
        }
        let mut content = raw.trim();
        let mut times = Vec::new();
        let mut metadata = false;
        while let Some((tag, rest)) = content.strip_prefix('[').and_then(|s| s.split_once(']')) {
            if let Some(time) = timestamp(tag) {
                times.push(time);
                if timed.len() + times.len() > MAX_LINES {
                    return None;
                }
            } else if let Some((key, value)) = tag.split_once(':') {
                match key.to_ascii_lowercase().as_str() {
                    "offset" => offset = value.trim().parse().unwrap_or(offset),
                    "ar" | "al" | "ti" | "au" | "lr" | "length" | "by" | "re" | "tool" | "ve"
                    | "la" | "id" | "#" => (),
                    _ => break,
                }
                metadata = true;
            } else {
                break;
            }
            content = rest.trim_start();
        }
        if times.is_empty() {
            if !content.is_empty() || (!plain.is_empty() && !metadata) {
                plain.push(Line {
                    start_ms: None,
                    text: content.into(),
                    note: None,
                    reading: None,
                    words: Vec::new(),
                });
            }
            continue;
        }
        let first = times[0];
        let (text, words) = parse_words(content, first);
        word_count += times.len() * words.len();
        if word_count > MAX_WORDS {
            return None;
        }
        let text = std::sync::Arc::<str>::from(text);
        for start in times {
            let relocate = |ms: i64| start.saturating_add(ms - first);
            let words = words
                .iter()
                .map(|word| Word {
                    bytes: word.bytes.clone(),
                    start_ms: relocate(word.start_ms),
                    end_ms: word.end_ms.map(relocate),
                })
                .collect();
            timed.push(Line {
                start_ms: Some(start),
                text: text.clone(),
                note: None,
                reading: None,
                words,
            });
        }
    }
    if timed.is_empty() {
        let last = plain.iter().rposition(|line| !line.text.is_empty())?;
        plain.truncate(last + 1);
        return Some((source, plain));
    }
    if timed.iter().all(|line| line.text.is_empty()) {
        return None;
    }
    let adjust = |ms: i64| ms.saturating_sub(offset).max(0);
    for line in &mut timed {
        line.start_ms = line.start_ms.map(adjust);
        for word in &mut line.words {
            word.start_ms = adjust(word.start_ms);
            word.end_ms = word.end_ms.map(adjust);
        }
    }
    timed.sort_by_key(|line| line.start_ms);
    // Only a later time ends a cue. Lines that share one are joined below.
    let mut group = None;
    let mut next = None;
    for line in timed.iter_mut().rev() {
        if line.start_ms != group {
            next = group;
            group = line.start_ms;
        }
        if let Some(limit) = next
            && line
                .words
                .iter()
                .any(|w| w.start_ms >= limit || w.end_ms.is_some_and(|end| end > limit))
        {
            line.words.clear();
        }
    }
    timed.dedup_by(|extra, line| {
        if extra.start_ms != line.start_ms {
            return false;
        }
        if line.text.is_empty() {
            std::mem::swap(line, extra);
        } else if !extra.text.is_empty() && extra.text != line.text {
            line.note = Some(match &line.note {
                Some(note) => format!("{note}\n{}", extra.text).into(),
                None => extra.text.clone(),
            });
        }
        true
    });
    Some((source, timed))
}

fn timestamp(tag: &str) -> Option<i64> {
    let (minutes, rest) = tag.split_once(':')?;
    let (seconds, fraction) = rest.split_once('.').unwrap_or((rest, "0"));
    if seconds.len() != 2
        || !(1..=3).contains(&fraction.len())
        || ![minutes, seconds, fraction]
            .iter()
            .all(|s| s.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let seconds: i64 = seconds.parse().ok()?;
    if seconds >= 60 {
        return None;
    }
    let ms = fraction.parse::<i64>().ok()? * 10_i64.pow(3 - fraction.len() as u32);
    minutes
        .parse::<i64>()
        .ok()?
        .checked_mul(60_000)?
        .checked_add(seconds * 1000 + ms)
}

fn parse_words(content: &str, start: i64) -> (String, Vec<Word>) {
    let mut text = String::new();
    let mut words = Vec::new();
    let mut anchor = start;
    let mut valid = true;
    let mut cursor = 0;
    let mut opening = None;
    // A single pass also bounds work on malformed runs of opening delimiters.
    for (at, delimiter) in content.match_indices(['<', '[', '>', ']']) {
        if matches!(delimiter, "<" | "[") {
            opening = Some((at, delimiter));
            continue;
        }
        let Some((from, open)) = opening.take() else {
            continue;
        };
        if (open == "<") != (delimiter == ">") {
            continue;
        }
        let Some(time) = timestamp(&content[from + 1..at]) else {
            continue;
        };
        let piece = &content[cursor..from];
        let left = text.len();
        text.push_str(piece);
        if !piece.trim().is_empty() {
            words.push(Word {
                bytes: left..text.len(),
                start_ms: anchor,
                end_ms: Some(time),
            });
        }
        valid &= time >= anchor;
        anchor = time;
        cursor = at + 1;
    }
    let tail = &content[cursor..];
    let left = text.len();
    text.push_str(tail);
    if !tail.trim().is_empty() {
        words.push(Word {
            bytes: left..text.len(),
            start_ms: anchor,
            end_ms: None,
        });
    }
    if cursor == 0 || !valid || words.len() > 2048 {
        words.clear();
    }
    let leading = text.len() - text.trim_start().len();
    let clean = text.trim();
    for word in &mut words {
        word.bytes.start = word.bytes.start.saturating_sub(leading);
        word.bytes.end = (word.bytes.end - leading).min(clean.len());
    }
    (clean.to_owned(), words)
}

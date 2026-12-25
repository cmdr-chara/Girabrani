//! From letters heard in the audio to the words of each line.
use super::{letters, path, voice};
use girabrani_lyrics::{Line, Word};
use std::ops::Range;

const STEP_MS: i64 = voice::STEP as i64 * 1000 / voice::RATE as i64;
/// Line times are often a little early or late.
const SLACK_MS: i64 = 400;
/// How long a sung word lasts past its last letter, when nothing follows closely.
const TAIL_MS: i64 = 400;

struct Piece {
    line: usize,
    bytes: Range<usize>,
    letters: Range<usize>,
}

/// Words by their spaces. One without letters, such as a dash or a number, joins its neighbor.
fn pieces(index: usize, text: &str, sung: &mut Vec<usize>) -> Vec<Piece> {
    let mut pieces: Vec<Piece> = Vec::new();
    let mut waiting = None;
    let mut offset = 0;
    for part in text.split_inclusive(char::is_whitespace) {
        let from = offset;
        offset += part.len();
        let word = part.trim_end();
        if word.is_empty() {
            continue;
        }
        let first = sung.len();
        sung.extend(letters::letters(word));
        let end = from + word.len();
        if first == sung.len() {
            match pieces.last_mut() {
                Some(last) => last.bytes.end = end,
                None => waiting = waiting.or(Some(from)),
            }
            continue;
        }
        pieces.push(Piece {
            line: index,
            bytes: waiting.take().unwrap_or(from)..end,
            letters: first..sung.len(),
        });
    }
    pieces
}

pub(crate) fn place(heard: &[[f32; letters::COUNT]], lines: &[Line]) -> Vec<Line> {
    let mut placed = lines.to_vec();
    let timed = lines.first().is_some_and(|line| line.start_ms.is_some());
    if timed {
        for (i, line) in lines.iter().enumerate() {
            let Some(start) = line.start_ms else { continue };
            let next = lines[i + 1..]
                .iter()
                .find_map(|line| line.start_ms.filter(|next| *next > start));
            fit(
                heard,
                i..i + 1,
                start - SLACK_MS..next.map_or(i64::MAX, |n| n + SLACK_MS),
                &mut placed,
            );
        }
    } else {
        fit(heard, 0..lines.len(), 0..i64::MAX, &mut placed);
        if placed.iter().any(|line| !line.words.is_empty()) {
            time_lines(&mut placed);
        }
    }
    tidy(&mut placed);
    placed
}

fn fit(
    heard: &[[f32; letters::COUNT]],
    lines: Range<usize>,
    span: Range<i64>,
    placed: &mut [Line],
) {
    let step = |ms: i64| ((ms.max(0) / STEP_MS) as usize).min(heard.len());
    let (from, to) = (step(span.start), step(span.end));
    let mut sung = Vec::new();
    let mut found = Vec::new();
    for line in lines {
        found.extend(pieces(line, &placed[line].text, &mut sung));
    }
    let Some(steps) = path::follow(&heard[from..to.max(from)], &sung) else {
        return;
    };
    let ms = |step: usize| (from + step) as i64 * STEP_MS;
    for piece in found {
        let steps = &steps[piece.letters];
        placed[piece.line].words.push(Word {
            bytes: piece.bytes,
            start_ms: ms(steps[0].start),
            end_ms: steps.last().map(|last| ms(last.end) + TAIL_MS),
        });
    }
}

/// Plain lyrics have no times of their own, so a line starts with its first word.
fn time_lines(lines: &mut [Line]) {
    let mut last = 0;
    for line in lines {
        last = line.words.first().map_or(last, |word| word.start_ms);
        line.start_ms = Some(last);
    }
}

/// Words end where the next begins, and a line shows before its first word is sung.
fn tidy(lines: &mut [Line]) {
    for i in (0..lines.len()).rev() {
        let before = i.checked_sub(1).and_then(|i| lines[i].start_ms);
        let next = lines[i + 1..]
            .iter()
            .find(|line| !line.words.is_empty() || line.start_ms > lines[i].start_ms)
            .and_then(|line| line.start_ms);
        let line = &mut lines[i];
        if let (Some(start), Some(first)) = (line.start_ms, line.words.first()) {
            line.start_ms = Some(start.min(first.start_ms.max(before.unwrap_or(0))));
        }
        let mut limit = next;
        for word in line.words.iter_mut().rev() {
            if let (Some(end), Some(limit)) = (word.end_ms, limit) {
                word.end_ms = Some(end.min(limit).max(word.start_ms + STEP_MS));
            }
            limit = Some(word.start_ms);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REST: usize = letters::SILENCE;

    fn sung(steps: &[(usize, &str)], length: usize) -> Vec<[f32; letters::COUNT]> {
        let mut heard = vec![REST; length];
        for (at, word) in steps {
            for (i, letter) in letters::letters(word).into_iter().enumerate() {
                heard[at + i] = letter;
            }
        }
        heard
            .iter()
            .map(|letter| std::array::from_fn(|i| if i == *letter { -0.1 } else { -9. }))
            .collect()
    }

    fn words(line: &Line) -> Vec<(&str, i64)> {
        let word = |word: &Word| (&line.text[word.bytes.clone()], word.start_ms);
        line.words.iter().map(word).collect()
    }

    #[test]
    fn a_repeated_word_stays_in_its_own_line() {
        let heard = sung(&[(50, "però"), (80, "sole"), (150, "sole")], 220);
        let lines = girabrani_lyrics::read("[00:01.10]Però – sole\n[00:02.90]Sole!".as_bytes());
        let lines = place(&heard, &lines.unwrap());
        // The dash belongs to the word before it.
        assert_eq!(words(&lines[0]), [("Però –", 1000), ("sole", 1600)]);
        assert_eq!(words(&lines[1]), [("Sole!", 3000)]);
        // The line shows in time for a word sung early, and words never overlap.
        assert_eq!(lines[0].start_ms, Some(1000));
        assert_eq!(lines[0].words[0].end_ms, Some(1480));
    }

    #[test]
    fn plain_lyrics_get_line_times_and_unheard_ones_stay_as_they_are() {
        let heard = sung(&[(50, "uno"), (100, "due")], 150);
        let lines = girabrani_lyrics::read("Uno\nDue".as_bytes()).unwrap();
        let placed = place(&heard, &lines);
        assert_eq!(placed[1].start_ms, Some(2000));
        let silent = place(&[], &lines);
        assert!(
            silent
                .iter()
                .all(|line| line.words.is_empty() && line.start_ms.is_none())
        );
    }
}

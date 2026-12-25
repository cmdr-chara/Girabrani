//! LRCLIB's Lyricsfile, the format it keeps the time of every word in.
use std::fmt::Write;

#[derive(Default)]
struct Cue {
    text: String,
    start: Option<i64>,
    end: Option<i64>,
    words: Vec<(String, i64)>,
}

/// The same verses as enhanced LRC, so they are read and kept like any other lyrics.
/// `None` for a document written in a way LRCLIB does not write it.
pub fn from_lyricsfile(source: &str) -> Option<String> {
    let cues = cues(source)?;
    let mut lrc = String::new();
    for (index, cue) in cues.iter().enumerate() {
        let start = cue.start?;
        let next = cues.get(index + 1).and_then(|cue| cue.start);
        // Voices that overlap would leave the first line without its words.
        let end = cue.end.map(|end| next.map_or(end, |next| end.min(next)));
        write!(lrc, "[{}]", stamp(start)).ok()?;
        if cue.words.is_empty() {
            lrc.push_str(&cue.text);
        }
        for (word, at) in &cue.words {
            write!(lrc, "<{}>{word}", stamp(*at)).ok()?;
        }
        if let Some(end) = end {
            if !cue.words.is_empty() {
                write!(lrc, "<{}>", stamp(end)).ok()?;
            } else if next.is_none_or(|next| end < next) {
                write!(lrc, "\n[{}]", stamp(end)).ok()?;
            }
        }
        lrc.push('\n');
    }
    (!lrc.is_empty()).then_some(lrc)
}

fn stamp(ms: i64) -> String {
    let ms = ms.max(0);
    format!("{:02}:{:02}.{:03}", ms / 60_000, ms / 1000 % 60, ms % 1000)
}

fn cues(source: &str) -> Option<Vec<Cue>> {
    let mut cues: Vec<Cue> = Vec::new();
    let mut inside = false;
    for line in source.lines() {
        let body = line.trim_start();
        let indent = line.len() - body.len();
        if indent == 0 && !body.starts_with('-') {
            inside = body == "lines:";
            continue;
        }
        if !inside || body.is_empty() {
            continue;
        }
        let (field, value) = body.split_once(':')?;
        let value = value.trim();
        match (indent, field) {
            (0, "- text") => cues.push(Cue {
                text: scalar(value)?,
                ..Cue::default()
            }),
            (2, "start_ms") => cues.last_mut()?.start = Some(value.parse().ok()?),
            (2, "end_ms") => cues.last_mut()?.end = Some(value.parse().ok()?),
            (2, "- text") => cues.last_mut()?.words.push((scalar(value)?, -1)),
            (4, "start_ms") => cues.last_mut()?.words.last_mut()?.1 = value.parse().ok()?,
            _ => {}
        }
    }
    cues.iter()
        .all(|cue| cue.words.iter().all(|word| word.1 >= 0))
        .then_some(cues)
}

fn scalar(value: &str) -> Option<String> {
    if let Some(quoted) = value.strip_prefix('\'') {
        return Some(quoted.strip_suffix('\'')?.replace("''", "'"));
    }
    if let Some(quoted) = value.strip_prefix('"') {
        let quoted = quoted.strip_suffix('"')?;
        let mut text = String::new();
        let mut letters = quoted.chars();
        while let Some(letter) = letters.next() {
            text.push(match letter {
                '\\' => match letters.next()? {
                    same @ ('"' | '\\' | '/') => same,
                    'n' | 't' => ' ',
                    _ => return None,
                },
                letter => letter,
            });
        }
        return Some(text);
    }
    (!value.starts_with(['|', '>', '&', '*', '!', '[', '{'])).then(|| value.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SONG: &str = "version: '1.0'
metadata:
  title: 'Prova: uno'
  duration_ms: 9000
lines:
- text: '''Luna, sale piano'
  start_ms: 1000
  end_ms: 4200
  words:
  - text: '''Luna, '
    start_ms: 1000
  - text: 'sale '
    start_ms: 1500
  - text: piano
    start_ms: 2100
- text: \"Il \\\"mare\\\" tace\"
  start_ms: 4000
  end_ms: 6000
plain: |
  text: not a line
";

    #[test]
    fn words_keep_their_times_and_overlapping_lines_keep_their_words() {
        let lrc = from_lyricsfile(SONG).unwrap();
        let lines = crate::read(lrc.as_bytes()).unwrap();
        assert_eq!(lines[0].text.as_ref(), "'Luna, sale piano");
        let words: Vec<_> = lines[0]
            .words
            .iter()
            .map(|word| (&lines[0].text[word.bytes.clone()], word.start_ms))
            .collect();
        assert_eq!(words, [("'Luna, ", 1000), ("sale ", 1500), ("piano", 2100)]);
        assert_eq!(lines[0].words[2].end_ms, Some(4000));
        assert_eq!(lines[1].text.as_ref(), "Il \"mare\" tace");
        assert!(lines[1].words.is_empty());
        assert_eq!(
            (lines[2].start_ms, lines[2].text.as_ref()),
            (Some(6000), "")
        );
        assert_eq!(lines.len(), 3);
    }

    #[test]
    fn other_yaml_is_refused() {
        assert!(from_lyricsfile("lines:\n- text: |\n    a\n  start_ms: 1\n").is_none());
        assert!(from_lyricsfile("lines: []\n").is_none());
        assert!(from_lyricsfile("lines:\n- text: a\n  words:\n  - text: a\n").is_none());
    }
}

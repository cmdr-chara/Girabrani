//! The camera can travel between two words while the ink stays on the
//! singer's clock. Both are functions of source time, including during seeks.
use super::Cue;

pub(super) fn ease(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

pub(super) struct Word<'a> {
    pub text: &'a str,
    start: i64,
    end: i64,
}

impl Word<'_> {
    fn duration(&self) -> f32 {
        self.end.saturating_sub(self.start).max(1) as f32
    }

    pub fn progress(&self, now: i64) -> f32 {
        (now.saturating_sub(self.start) as f32 / self.duration()).clamp(0., 1.)
    }

    pub fn lift(&self, now: i64) -> f32 {
        let ramp = (self.duration() * 0.4).min(160.);
        ease(now.saturating_sub(self.start) as f32 / ramp)
            * ease(self.end.saturating_sub(now) as f32 / ramp)
    }
}

pub(super) struct Phrase<'a> {
    pub words: Vec<Word<'a>>,
    pub now: i64,
    pub cursor: f32,
}

impl<'a> Phrase<'a> {
    /// The beam must arrive on the onset, even if the incoming word is
    /// very short. Budget the travel from the outgoing word alone.
    pub fn spotlight(&self) -> (usize, f32) {
        let i = self
            .words
            .partition_point(|word| word.start <= self.now)
            .saturating_sub(1);
        let Some(next) = self.words.get(i + 1) else {
            return (i, 0.);
        };
        let travel = (self.words[i].duration() * 0.4).min(240.);
        let remaining = next.start.saturating_sub(self.now) as f32;
        (i, ease(1. - remaining / travel))
    }

    pub fn new(cue: &Cue<'a>, now: i64) -> Option<Self> {
        let line = cue.line;
        // Keep contextual shaping and bidirectional order in a single run.
        if line
            .text
            .chars()
            .any(|c| matches!(c, '\u{0590}'..='\u{08ff}'))
        {
            return None;
        }
        let mut words = Vec::new();
        if line.words.is_empty() {
            // Longer words and punctuation get more time, with a cap so a
            // single long token cannot take the entire bar.
            let mut units = 0;
            for text in line.text.split_whitespace().take(65) {
                let start = units;
                units += 5 + text.chars().take(9).count() as i64;
                if text.ends_with([',', '.', '!', '?', '…']) {
                    units += 3;
                }
                words.push(Word {
                    text,
                    start,
                    end: units,
                });
            }
            let at = |n: i64| {
                let duration = cue.end.saturating_sub(cue.start) as i128;
                cue.start
                    .saturating_add((duration * n as i128 / units as i128) as i64)
            };
            for word in &mut words {
                word.start = at(word.start);
                word.end = at(word.end);
            }
        } else {
            for mark in line.words.iter().take(65) {
                words.push(Word {
                    text: line.text.get(mark.bytes.clone())?.trim(),
                    start: mark.start_ms,
                    end: mark.end_ms.unwrap_or(cue.end),
                });
            }
        }
        if !(1..=64).contains(&words.len()) {
            return None;
        }
        // Spend at most half of either word travelling. Across an explicit
        // rest the camera waits, then picks up the next word on approach.
        let mut cursor = 0.;
        for pair in words.windows(2) {
            let reach = (pair[0].duration().min(pair[1].duration()) * 0.48).min(175.);
            let delta = now.saturating_sub(pair[1].start) as f32;
            cursor += ease(0.5 + 0.5 * delta / reach);
        }
        Some(Self { words, now, cursor })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camera_retraces_repeated_words_without_lighting_the_rest() {
        let lines = girabrani_lyrics::read(
            "[00:01]<00:02>È <00:03><00:04>È <00:05>qui<00:06>\n[00:07]Fine".as_bytes(),
        )
        .unwrap();
        let cue = Cue::at(&lines, 0);
        let at = |now| Phrase::new(&cue, now).unwrap();
        assert_eq!(at(5000).cursor, 1.5);
        assert!(at(4999).cursor < at(5001).cursor);
        assert!(at(3500).words.iter().all(|word| word.lift(3500) == 0.));
        assert_eq!(at(4500).words[1].progress(4500), 0.5);
        assert_eq!(at(5000).cursor, 1.5);
    }

    #[test]
    fn estimates_share_the_line_and_fit_fast_changes() {
        let lines =
            girabrani_lyrics::read("[00:01]a longer phrase!\n[00:01.300]next".as_bytes()).unwrap();
        let cue = Cue::at(&lines, 0);
        let phrase = Phrase::new(&cue, 1000).unwrap();
        let words = &phrase.words;
        assert!(words[0].duration() < words[1].duration());
        assert_eq!(words[2].end, 1300);
        assert_eq!(Phrase::new(&cue, words[1].start).unwrap().cursor, 0.5);
        assert_eq!(Phrase::new(&cue, 1300).unwrap().cursor, 2.);
    }
}

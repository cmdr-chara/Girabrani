//! The likeliest way to sing known letters over what was heard.
use super::letters::{COUNT, SILENCE};
use std::ops::Range;

/// What sounds before the first letter and after the last may be anything, such as the
/// neighboring lines. It costs a little, so the letters still take what fits them.
const ANYTHING: f32 = -1.;

/// The steps each letter takes, or `None` when they cannot all fit.
pub(crate) fn follow(heard: &[[f32; COUNT]], letters: &[usize]) -> Option<Vec<Range<usize>>> {
    // Letters with a silence before, between and after them.
    let states = letters.len() * 2 + 1;
    let state = |i: usize| {
        if i.is_multiple_of(2) {
            SILENCE
        } else {
            letters[i / 2]
        }
    };
    let twins = letters.windows(2).filter(|pair| pair[0] == pair[1]).count();
    if letters.is_empty() || heard.len() < letters.len() + twins {
        return None;
    }
    let score = |step: &[f32; COUNT], i: usize| {
        let score = step[state(i)];
        if i == 0 || i == states - 1 {
            score.max(ANYTHING)
        } else {
            score
        }
    };
    let mut best = vec![f32::NEG_INFINITY; states];
    best[0] = score(&heard[0], 0);
    best[1] = score(&heard[0], 1);
    let mut moves = vec![0_u8; heard.len() * states];
    for (step, row) in heard.iter().zip(moves.chunks_exact_mut(states)).skip(1) {
        for i in (0..states).rev() {
            let mut from = (best[i], 0);
            if i > 0 && best[i - 1] > from.0 {
                from = (best[i - 1], 1);
            }
            // Two different letters may touch. The same letter twice needs a silence.
            if i > 1 && i % 2 == 1 && state(i) != state(i - 2) && best[i - 2] > from.0 {
                from = (best[i - 2], 2);
            }
            best[i] = from.0 + score(step, i);
            row[i] = from.1;
        }
    }
    let mut at = if best[states - 1] >= best[states - 2] {
        states - 1
    } else {
        states - 2
    };
    if best[at] == f32::NEG_INFINITY {
        return None;
    }
    let mut spans = vec![0..0; letters.len()];
    for step in (0..heard.len()).rev() {
        if at % 2 == 1 {
            let span = &mut spans[at / 2];
            if span.end == 0 {
                span.end = step + 1;
            }
            span.start = step;
        }
        at -= usize::from(moves[step * states + at]);
    }
    Some(spans)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A recording where each step clearly sounds like one letter.
    fn sung(steps: &[usize]) -> Vec<[f32; COUNT]> {
        steps
            .iter()
            .map(|letter| std::array::from_fn(|i| if i == *letter { -0.1 } else { -9. }))
            .collect()
    }

    #[test]
    fn letters_are_found_where_they_sound() {
        let spans = follow(&sung(&[0, 0, 5, 5, 0, 7, 0]), &[5, 7]).unwrap();
        assert_eq!(spans, [2..4, 5..6]);
        // A repeated letter is two letters, not one held longer.
        let spans = follow(&sung(&[5, 0, 5, 0]), &[5, 5]).unwrap();
        assert_eq!(spans, [0..1, 2..3]);
    }

    #[test]
    fn the_lines_around_are_left_alone() {
        let spans = follow(&sung(&[9, 8, 9, 0, 5, 7, 0, 8, 9]), &[5, 7]).unwrap();
        assert_eq!(spans, [4..5, 5..6]);
    }

    #[test]
    fn letters_that_cannot_fit_are_refused() {
        assert!(follow(&sung(&[5, 5]), &[5, 5]).is_none());
        assert!(follow(&sung(&[5]), &[]).is_none());
        assert!(follow(&[], &[5]).is_none());
    }
}

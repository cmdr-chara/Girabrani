use super::{Layout, Line, LyricView, State};
use crate::lyrics::{lyric_button, note, sung_end};
use rune::{Align, Color, El, Gradient, Spring, col, el, row, text};
use std::f32::consts::TAU;

/// Keep the whole verse as a single seek target even if its words move independently.
pub(super) fn verse(
    s: &State,
    l: Layout,
    line: &Line,
    width: f32,
    position: u32,
    phase: f32,
) -> Option<El> {
    let size = 36. * l.scale;
    let timed = !s.settings.line_only && !line.words.is_empty();
    let end = timed.then(|| sung_end(line, position)).flatten();
    let face = match s.settings.lyric_view {
        LyricView::Echo => echo(l, line, phase, end),
        LyricView::Tide => tide(l, line, phase, end)?,
        LyricView::Spotlight if !s.settings.line_only => spotlight(l, line, width, position, phase),
        _ => return None,
    };
    let translation = note(s, line);
    let mut content = col().w_full().center().gap(6.).child(face);
    if let Some(note) = translation {
        content = content.child(
            text(note)
                .w_full()
                .wrap_anywhere()
                .align(Align::Center)
                .font(l.verse_font(size * 0.46, 530.))
                .color(l.secondary),
        );
    }
    Some(lyric_button(line, translation, l, 44., true).child(content))
}

fn echo(l: Layout, line: &Line, phase: f32, end: Option<usize>) -> El {
    let shift = (0.5 - 0.5 * (phase * TAU).cos()) * l.scale;
    let offset = 2. + 5. * shift;
    let mut words = text(&*line.text)
        .w_full()
        .align(Align::Center)
        .font(l.verse_font(40. * l.scale, 860.).italic())
        .wrap_anywhere()
        .color(if end.is_some() {
            l.primary.alpha(0.64)
        } else {
            l.primary
        })
        .text_shadow(-offset * 2., -offset, 0., Color::srgb(0x49dbe7).alpha(0.36))
        .text_shadow(offset * 2., offset, 0., Color::srgb(0xff527f).alpha(0.46))
        .text_shadow(0., 3., 22., l.accent.alpha(0.36));
    if let Some(end) = end.filter(|&end| end > 0) {
        words = words.spans(vec![rune::Span::new(0, end).color(l.primary)]);
    }
    el().w_full()
        .px(18. * l.scale)
        .py(14. * l.scale)
        .child(words)
}

fn tide(l: Layout, line: &Line, phase: f32, end: Option<usize>) -> Option<El> {
    let count = line.text.split_whitespace().count();
    // Preserve shaping and bidirectional order in scripts without word spaces.
    if !(2..=48).contains(&count)
        || line
            .text
            .chars()
            .any(|c| matches!(c, '\u{0590}'..='\u{08ff}'))
    {
        return None;
    }
    let size = 35. * l.scale;
    let mut words = row()
        .w_full()
        .flex_wrap()
        .justify_center()
        .gap(size * 0.26)
        .py(size * 0.42);
    let mut cursor = 0;
    for (i, word) in line.text.split_whitespace().enumerate() {
        let start = cursor + line.text[cursor..].find(word)?;
        cursor = start + word.len();
        let angle = TAU * (i as f32 / count as f32 - phase);
        let rise = angle.cos();
        let ink = if end.is_some_and(|end| start >= end) {
            l.primary.alpha(0.62)
        } else {
            l.primary
        };
        let word = text(word)
            .font(l.verse_font(size, 740.))
            .color(ink)
            .max_w_frac(1.)
            .wrap_anywhere()
            .offset(0., -size * 0.32 * rise)
            .offset_motion(Spring::NONE)
            .rotate(0.085 * angle.sin())
            .rotate_motion(Spring::NONE)
            .scale(1. + 0.06 * rise)
            .scale_motion(Spring::NONE)
            .text_shadow(0., 8., 12., l.accent.alpha((rise + 1.) * 0.22));
        words = words.child(word);
    }
    Some(words)
}

/// Only estimate the sweep for line-timed songs. Enhanced LRC may contain
/// silent intervals before, between or after the words of a single line.
pub(super) fn focus_word(line: &Line, position: u32, phase: f32) -> Option<(&str, f32)> {
    if line.words.is_empty() {
        let count = line.text.split_whitespace().count();
        let cursor = phase * count as f32;
        let i = (cursor as usize).min(count.saturating_sub(1));
        return Some((line.text.split_whitespace().nth(i)?, cursor - i as f32));
    }
    let word = line.word_at(position)?;
    let duration = word
        .end_ms
        .map_or(240, |end| end.saturating_sub(word.start_ms));
    let elapsed = i64::from(position).saturating_sub(word.start_ms);
    let pulse = (elapsed as f32 / duration.max(1) as f32).clamp(0., 1.);
    Some((line.text.get(word.bytes.clone())?.trim(), pulse))
}

fn spotlight(l: Layout, line: &Line, width: f32, position: u32, phase: f32) -> El {
    // A gap in an enhanced LRC silences the spotlight, not the whole verse.
    let (word, pulse) = focus_word(line, position, phase).unwrap_or(("", 0.));
    let length = word.chars().count().max(1) as f32;
    let size = (width / (0.68 * length)).clamp(32. * l.scale, 74. * l.scale);
    let glow = (pulse * std::f32::consts::PI).sin().max(0.);
    let focus = text(word)
        .w_full()
        .align(Align::Center)
        .wrap_anywhere()
        .font(l.verse_font(size, 850.))
        .text_gradient(Gradient::vertical(l.primary, l.accent))
        .text_shadow(0., 0., 26., l.accent.alpha(0.14 + glow * 0.32))
        .scale(0.9 + glow * 0.09)
        .scale_motion(Spring::NONE);
    let track = el()
        .key("spotlight-track")
        .size(width * 0.56, 2.)
        .radius(1.)
        .fill(l.primary.alpha(0.18))
        .child(
            el().w_full()
                .h(2.)
                .radius(1.)
                .fill(l.accent)
                .origin(0., 0.5)
                .scale_xy(phase, 1.)
                .scale_motion(Spring::NONE),
        );
    col()
        .w_full()
        .center()
        .gap(12.)
        .child(
            el().key("spotlight-focus")
                .w_full()
                .min_h(92. * l.scale)
                .center()
                .child(focus),
        )
        .child(track)
        .child(
            text(&*line.text)
                .w_full()
                .align(Align::Center)
                .wrap_anywhere()
                .font(l.verse_font(21. * l.scale, 560.))
                .color(l.primary),
        )
}

#[test]
fn spotlight_respects_silence_and_seeking_in_enhanced_lyrics() {
    let lines = girabrani_lyrics::read(
        "[00:01]<00:02>È <00:03><00:04>qui<00:05>\n[00:06]Solo verso".as_bytes(),
    )
    .unwrap();
    assert_eq!(focus_word(&lines[0], 1500, 0.1), None);
    assert_eq!(focus_word(&lines[0], 4500, 0.7), Some(("qui", 0.5)));
    assert_eq!(focus_word(&lines[0], 5000, 0.8), None);
    assert_eq!(focus_word(&lines[0], 3100, 0.42), None);
    assert_eq!(focus_word(&lines[0], 2500, 0.3), Some(("È", 0.5)));
    assert_eq!(focus_word(&lines[1], 9000, 0.75), Some(("verso", 0.5)));
}

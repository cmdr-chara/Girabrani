//! Derive the scenes from playback time so scrubbing and pausing work in either direction.
use super::{Layout, Line, LyricView, State, interlude, lyric_row, note};
use crate::art;
use rune::{Color, El, Pixels, ScrollSpec, SurfaceFit, col, el, row};
use std::f32::consts::TAU;

mod lettering;
mod scenery;
pub(crate) mod visualizer;

struct Cue<'a> {
    line: &'a Line,
    start: i64,
    end: i64,
}

impl<'a> Cue<'a> {
    fn at(lines: &'a [Line], index: usize) -> Self {
        let line = &lines[index];
        let start = line.start_ms.unwrap_or_default();
        let end = lines
            .get(index + 1)
            .and_then(|next| next.start_ms)
            .or_else(|| line.words.last()?.end_ms)
            .unwrap_or_else(|| start.saturating_add(4000));
        Self { line, start, end }
    }

    fn duration_ms(&self) -> f32 {
        self.end.saturating_sub(self.start).max(1) as f32
    }

    fn fraction(&self, time: i64) -> f32 {
        (time.saturating_sub(self.start) as f32 / self.duration_ms()).clamp(0., 1.)
    }
}

/// Static verses only need a wake at their next cue. An animated final verse
/// must also release the display clock once its last movement has finished.
pub(crate) fn moving(s: &State, lines: &[Line], position: u32) -> bool {
    let Some(i) = girabrani_lyrics::active(lines, position) else {
        return false;
    };
    if s.player.open
        && s.settings.lyric_view.animated()
        && !(s.settings.lyric_view == LyricView::Spotlight && s.settings.line_only)
        && i64::from(position) < Cue::at(lines, i).end
    {
        return true;
    }
    !s.settings.line_only && super::lighting_word(&lines[i], position).is_some()
}

fn artwork(s: &State) -> Option<&Pixels> {
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
    if let Some(session) = &s.player.youtube {
        return session.artwork().map(|art| &art.pixels);
    }
    Some(art::large(s.cover_id(s.selected)))
}

/// Match angular speed at twelve o'clock to one turn per mean cue duration.
/// Blend only near the seam, keeping both the cue boundary and word hits exact.
fn rim_phase(lines: &[Line], index: usize, ms: f32) -> impl Fn(f32) -> f32 {
    let adjustment = |other| 2. * ms / (ms + Cue::at(lines, other).duration_ms()) - 1.;
    let start = index.checked_sub(1).map_or(-1., adjustment);
    let end = if index + 1 < lines.len() {
        adjustment(index + 1)
    } else {
        -1.
    };
    let blend = (160. / ms).min(0.5);
    move |progress| {
        let (distance, slope) = if progress < 0.5 {
            (progress, start)
        } else {
            (1. - progress, -end)
        };
        let weight = (1. - distance / blend).max(0.);
        progress + slope * distance * weight * weight
    }
}

/// A mark for each word on the rim, with a single moving light for line-only LRC.
fn record(
    s: &State,
    l: Layout,
    side: f32,
    lines: &[Line],
    index: usize,
    progress: f32,
    effects: bool,
) -> El {
    let center = side * 0.5;
    let rim = side * 0.47;
    let mut disc = el()
        .key("lyrics-record")
        .size(side, side)
        .center()
        .inert()
        .child(
            el().key("lyrics-disc")
                .size(side * 0.88, side * 0.88)
                .pixels(art::record())
                .radius(side * 0.44)
                .shadow(10., 28., Color::BLACK.alpha(0.36)),
        )
        .child(
            el().absolute(center - rim, center - rim)
                .size(rim * 2., rim * 2.)
                .radius(rim)
                .border(1., l.primary.alpha(0.30)),
        );
    if let Some(image) = artwork(s) {
        let label = side * 0.38;
        disc = disc.child(
            el().key("lyrics-record-label")
                .absolute(center - label / 2., center - label / 2.)
                .size(label, label)
                .clip_rounded(label / 2.)
                .pixels_fit(image, SurfaceFit::Fill)
                .child(
                    el().absolute(label / 2. - 4., label / 2. - 4.)
                        .size(8., 8.)
                        .radius(4.)
                        .fill(Color::BLACK)
                        .border(1., Color::WHITE.alpha(0.5)),
                ),
        );
    }
    if lines.is_empty() {
        return disc;
    }
    let cue = Cue::at(lines, index);
    let phase = rim_phase(lines, index, cue.duration_ms());
    let mark = |at: f32, r: f32, color| {
        let (x, y) = (phase(at) * TAU).sin_cos();
        el().absolute(center + rim * x - r, center - rim * y - r)
            // Interpolating x and y separately cuts through the record.
            .motion(rune::Spring::NONE)
            .size(r * 2., r * 2.)
            .radius(r)
            .fill(color)
    };
    if !s.settings.line_only {
        for word in cue.line.words.iter().take(64) {
            let at = cue.fraction(word.start_ms);
            let color = if at <= progress {
                l.accent
            } else {
                l.primary.alpha(0.46)
            };
            disc = disc.child(mark(at, (side * 0.009).max(2.), color));
        }
    }
    if effects {
        let r = (side * 0.019).clamp(3., 7.);
        disc = disc
            .child(mark(progress, r * 1.8, l.accent.alpha(0.28)).key("lyrics-halo"))
            .child(
                mark(progress, r, l.primary)
                    .key("lyrics-light")
                    .shadow(0., 9., l.accent),
            );
    }
    disc
}

/// Each strip samples one column of the cover. A crest crosses the image once
/// per line. Alternating direction keeps it continuous at cue changes.
fn prism(s: &State, l: Layout, [width, height]: [f32; 2], phase: f32) -> El {
    let image = artwork(s);
    let count = (width / 38.).round().clamp(9., 23.) as usize;
    let step = width / count as f32;
    let mut field = el().absolute(0., 0.).size(width, height).inert();
    for i in 0..count {
        let x = i as f32 * step;
        let at = (i as f32 + 0.5) / count as f32;
        let rise = (1. - (at - phase).abs() * 3.).max(0.);
        let wave = (at * TAU * 2. + phase * TAU).sin();
        let h = height * (0.56 + wave * 0.10 + rise * rise * 0.32);
        let y = (height - h) / 2.;
        let mut slat = el()
            .absolute(x + 2., y)
            .size(step - 4., h)
            .clip_rounded((step - 4.) / 2.)
            .fill(l.accent.alpha(0.42));
        if let Some(image) = image {
            slat = slat.child(
                el().absolute(-x - 2., -y)
                    .size(width, height)
                    .pixels_fit(image, SurfaceFit::Fill),
            );
        }
        // Shade only the artwork. The gaps between strips show the player background.
        let shade = el().absolute(0., 0.).w_full().h_full().linear_gradient(
            std::f32::consts::PI,
            [
                (0., Color::TRANSPARENT),
                (0.32, l.background.alpha(0.78)),
                (0.68, l.background.alpha(0.82)),
                (1., Color::TRANSPARENT),
            ],
        );
        field = field.child(slat.child(shade).opacity(0.32 + rise * 0.46));
    }
    field
}

pub(super) fn stage(
    s: &State,
    mut l: Layout,
    [width, height]: [f32; 2],
    position: u32,
    effects: bool,
    lines: &[Line],
    current: Option<usize>,
) -> El {
    let index = current.unwrap_or(0);
    let view = s.settings.lyric_view;
    let disc = matches!(view, LyricView::Grooves | LyricView::Eclipse);
    let beside = disc && width >= 620. * l.scale && height >= 180.;
    let side = if beside {
        height.min(width * 0.38)
    } else if disc && height >= 320. * l.scale {
        (height * 0.42).min(width * 0.62)
    } else if view == LyricView::Film && height >= 230. * l.scale {
        (height * 0.36).min(width * 0.33)
    } else {
        0.
    };
    let gap = if side > 0. { 16. } else { 0. };
    let room = if beside { width - side - gap } else { width };
    let available = if beside { height } else { height - side - gap };
    let mut stage = if beside { row() } else { col() }
        .size(width, height)
        .center()
        .gap(gap);
    // Reserve the verse column while the new track's tags are being read.
    // Otherwise the centered record would move twice during every skip.
    if lines.is_empty() {
        if side > 0. && view == LyricView::Grooves {
            stage = stage.child(record(s, l, side, lines, 0, 0., false));
        }
        return stage.child(el().key("lyrics-waiting").size(room, available));
    }
    let cue = Cue::at(lines, index);
    let progress = cue.fraction(i64::from(position));
    let phase = if !effects {
        0.5
    } else if index % 2 == 0 {
        progress
    } else {
        1. - progress
    };
    match view {
        LyricView::Grooves if side > 0. => {
            stage = stage.child(record(s, l, side, lines, index, progress, effects));
        }
        LyricView::Prism if effects => {
            stage = stage.child(prism(s, l, [width, height], phase));
        }
        LyricView::Eclipse if side > 0. => {
            stage = stage.child(scenery::eclipse(s, l, side, phase));
        }
        LyricView::Film if side > gap => {
            let position = if effects { progress } else { 0.5 };
            let film = scenery::film(s, l, width, side - gap, position);
            stage = stage.child(col().size(width, side).pt(gap).child(film));
        }
        LyricView::Sunburst => {
            let spokes = cue.line.text.split_whitespace().count().clamp(3, 12);
            stage = stage.child(scenery::sunburst(l, [width, height], phase, spokes));
        }
        _ => {}
    }
    l.center_lyrics = !beside;
    l.scale *= s.settings.lyric_scale() * (room / 350.).clamp(0.85, 1.8);
    let mut words = col().w_full().min_h(available).justify_center().gap(6.);
    let motion = match view {
        LyricView::Grooves | LyricView::Film => [0., 18.],
        LyricView::Echo | LyricView::Spotlight | LyricView::Sunburst => [0., 0.],
        LyricView::Eclipse => [-24., 0.],
        _ => [22., 0.],
    };
    let active = if let Some(time) = current.and_then(|i| interlude(lines, i, position)) {
        l.verse(
            row().key("lyric-countdown").w_full(),
            (&time, None),
            Some(0),
            None,
            None,
            false,
        )
    } else if effects
        && current.is_some()
        && !cue.line.text.is_empty()
        && let Some(custom) = lettering::verse(s, l, cue.line, room, position, progress)
    {
        custom
            .key(format!("display-line-{index}"))
            .press_on_return()
    } else {
        lyric_row(
            (cue.line, note(s, cue.line)),
            l,
            Some(usize::from(current.is_none())),
            (!s.settings.line_only).then_some(position),
            44.,
            effects,
        )
        .key(format!("display-line-{index}"))
        .press_on_return()
    };
    words = words.child(if effects && s.player.preview.is_none() {
        crate::look::entering(active, motion)
    } else {
        active
    });
    if available >= 132. * l.scale
        && let Some(next) = lines.get(index + 1)
    {
        l.scale *= if beside { 0.47 } else { 0.54 };
        words = words.child(
            lyric_row((next, note(s, next)), l, Some(1), None, 44., false)
                .key(format!("display-next-{index}"))
                .press_on_return(),
        );
    }
    // Reset scrolling on each cue without retaining the previous verse over the new one.
    stage.child(
        col()
            .key(format!("display-scroll-{index}"))
            .transition(rune::Transition::none())
            .size(room, available)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(words),
    )
}

//! Eight constructions. In each one the verse and the sleeve share an edge:
//! a groove, a waterline, a beam, a limb, a frame or a fold.
use super::phrase::{Phrase, Word, ease};
use super::{Act, LyricView, Scene};
use rune::{
    BlendMode, Color, El, LineCap, Path, Pixels, Shape, Spring, SurfaceFit, TextStyle, el, text,
};
use std::f32::consts::{PI, TAU};

/// A verse broken into lines at the largest size that fits its box.
struct Setting {
    size: f32,
    /// Left edge, top edge and width of every word.
    words: Vec<[f32; 3]>,
}

impl Setting {
    /// Center each line once, independently of the playhead.
    fn center_rows(&mut self, width: f32) {
        for row in self.words.chunk_by_mut(|a, b| a[1] == b[1]) {
            let [x, _, w] = row[row.len() - 1];
            let shift = (width - row[0][0] - x - w) * 0.5;
            for place in row {
                place[0] += shift;
            }
        }
    }

    /// Follow the singer within a word, then travel to the next one.
    fn focus(&self, phrase: &Phrase) -> [f32; 2] {
        let at = |i: usize| {
            let [x, y, w] = self.words[i];
            let progress = phrase.words[i].progress(phrase.now);
            [x + w * mix(0.24, 0.76, progress), y + self.size * 0.54]
        };
        let (i, t) = phrase.spotlight();
        let a = at(i);
        let b = at((i + 1).min(self.words.len() - 1));
        [mix(a[0], b[0], t), mix(a[1], b[1], t)]
    }
}

#[test]
fn spotlight_reaches_the_next_row_on_the_word_and_retraces_seeks() {
    let lines =
        girabrani_lyrics::read("[00:01]<00:01>one <00:02>two <00:02.100>two<00:03>".as_bytes())
            .unwrap();
    let cue = super::Cue::at(&lines, 0);
    let mut setting = Setting {
        size: 50.,
        words: vec![[10., 0., 100.], [10., 50., 100.], [120., 50., 100.]],
    };
    setting.center_rows(300.);
    let focus = |ms| setting.focus(&Phrase::new(&cue, ms).unwrap());
    let position = |ms| focus(ms).map(f32::round);
    assert_eq!(position(1500), [150., 27.]);
    assert!(focus(1200)[0] < focus(1700)[0]);
    assert!(focus(1950)[1] > focus(1700)[1]);
    let first = focus(2000);
    assert_eq!(position(2000), [69., 77.]);
    assert_eq!(position(2100), [179., 77.]);
    assert_eq!(focus(2000), first);
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Keep marks attached to their base without allocating a string per character.
fn engraving_glyphs(mut text: &str) -> impl Iterator<Item = &str> {
    std::iter::from_fn(move || {
        let mut chars = text.char_indices();
        chars.next()?;
        let end = chars
            .find(|&(_, c)| !matches!(c, '\u{0300}'..='\u{036f}' | '\u{200d}' | '\u{fe0f}'))
            .map_or(text.len(), |(i, _)| i);
        let (glyph, rest) = text.split_at(end);
        text = rest;
        Some(glyph)
    })
}

#[test]
fn engraving_keeps_combining_marks_and_multibyte_letters() {
    assert!(engraving_glyphs("").next().is_none());
    assert_eq!(
        engraving_glyphs("E\u{0300}風❤\u{fe0f}").collect::<Vec<_>>(),
        ["E\u{0300}", "風", "❤\u{fe0f}"]
    );
}

/// A stable value in 0..1 for the crop or the tone of a numbered piece.
fn scatter(seed: i64) -> f32 {
    (seed as f64 * 0.618_033_988_75).rem_euclid(1.) as f32
}

fn disc([x, y]: [f32; 2], radius: f32) -> El {
    el().absolute(x - radius, y - radius)
        .size(radius * 2., radius * 2.)
        .clip_rounded(radius)
}

fn wedge([x, y]: [f32; 2], radius: f32, from: f32, to: f32) -> Path {
    let steps = ((to - from).abs() * 24.).ceil().max(2.) as usize;
    let mut path = Path::new().move_to([x, y]);
    for i in 0..=steps {
        let (sin, cos) = mix(from, to, i as f32 / steps as f32).sin_cos();
        path = path.line_to([x + sin * radius, y - cos * radius]);
    }
    path.close()
}

impl Scene {
    fn face(&self, size: f32) -> TextStyle {
        self.layout.verse_font(size, 780.).lh(size * 1.04)
    }

    fn units(&self, label: &str) -> f32 {
        rune::text::measure(label, &[], self.face(100.), None)
            .0
            .max(1.)
            / 100.
    }

    fn wide(&self) -> bool {
        self.w >= self.h
    }

    fn set(&self, phrase: &Phrase, [x, y, w, h]: [f32; 4], limit: f32) -> Setting {
        const LEADING: f32 = 1.;
        const SPACE: f32 = 0.24;
        let units: Vec<_> = phrase.words.iter().map(|w| self.units(w.text)).collect();
        let mut size = limit;
        // Fit trials all place the same words. Reuse their final output buffer.
        let mut words = vec![[0.; 3]; units.len()];
        let count = loop {
            let (mut row, mut at) = (0, 0.);
            let mut fits = true;
            for (place, &unit) in words.iter_mut().zip(&units) {
                if at > 0. && (at + unit) * size > w {
                    row += 1;
                    at = 0.;
                }
                fits &= unit * size <= w;
                *place = [x + at * size, row as f32 * size * LEADING, unit * size];
                at += unit + SPACE;
            }
            let count = row + 1;
            if (fits && count as f32 * size * LEADING <= h) || size < 12. {
                break count as f32;
            }
            size *= 0.95;
        };
        let top = y + (h - count * size * LEADING) * 0.5;
        for word in &mut words {
            word[1] += top;
        }
        Setting { size, words }
    }

    fn glyphs(&self, label: &str, size: f32, color: Color) -> El {
        text(label.to_string()).font(self.face(size)).color(color)
    }

    fn word(&self, label: &str, setting: &Setting, i: usize, color: Color) -> El {
        let [x, y, w] = setting.words[i];
        let size = setting.size;
        el().absolute(x, y)
            .size(w + size, size * 1.1)
            .child(self.glyphs(label, size, color))
    }

    /// One printing of the verse. Every surface repeats the same positions.
    fn printing(&self, act: &Act, setting: &Setting, color: Color, rest: f32) -> El {
        let mut layer = self.layer();
        for (i, word) in act.phrase.words.iter().enumerate() {
            let heard = ease(word.progress(act.phrase.now) * 3.);
            let ink = color.alpha(mix(rest, 1., heard) * act.presence());
            layer = layer.child(self.word(word.text, setting, i, ink));
        }
        layer
    }

    fn sleeve(&self, art: Option<&Pixels>, [x, y, w, h]: [f32; 4]) -> El {
        let field = el().absolute(x, y).size(w, h).fill(self.light);
        match art {
            Some(art) => field.pixels_fit(art, SurfaceFit::Fill),
            None => field,
        }
    }

    pub(super) fn stage(&self, art: Option<&Pixels>, act: Option<&Act>) -> El {
        match self.style {
            LyricView::Prism => self.registration(art, act),
            LyricView::Echo => self.recession(art, act),
            LyricView::Tide => self.waterline(art, act),
            LyricView::Spotlight => self.beam(art, act),
            LyricView::Eclipse => self.transit(art, act),
            LyricView::Film => self.gate(art, act),
            LyricView::Sunburst => self.fan(art, act),
            _ => self.groove(art, act),
        }
    }

    /// The verse is cut into the record and turns under a fixed needle.
    fn groove(&self, art: Option<&Pixels>, act: Option<&Act>) -> El {
        let reach = self.h.min(self.w * 1.25);
        let hub = [self.w * 0.5, self.h * 0.5 + reach * 0.56];
        let radius = reach * 0.72;
        let size = reach * 0.17;
        let black = self.night.mix(Color::BLACK, 0.55);
        let mut stage = self
            .layer()
            .fill(self.light.mix(Color::BLACK, 0.12))
            .child(disc(hub, radius * 1.36).fill(black));
        // The polar basis and the high band are identical across all rings.
        let sweep: [_; 121] = std::array::from_fn(|i| {
            let angle = mix(-1.65, 1.65, i as f32 / 120.);
            let (sin, cos) = angle.sin_cos();
            let high = (angle * 118. - self.time * 8.).sin();
            (angle, sin, cos, high)
        });
        let mut cuts = Shape::with_capacity(30);
        for ring in 0..30 {
            let depth = ring as f32 / 29.;
            let r = radius * mix(0.52, 1.33, depth);
            // Leave the land around the lettering uncut.
            if (r - radius).abs() < size * 0.62 {
                continue;
            }
            let mut points = Vec::with_capacity(sweep.len());
            for &(angle, sin, cos, high_wave) in &sweep {
                let [low, high] = self.level((depth * 900. + (angle + 1.65) * 420.) as usize);
                let wobble = (angle * 46. + self.time * 5. + depth * 9.).sin() * low
                    + high_wave * high * 0.6;
                let r = r + wobble * radius * 0.012;
                points.push([hub[0] + sin * r, hub[1] - cos * r]);
            }
            let ink = self
                .pale
                .alpha(0.13 + 0.30 * self.level((depth * 900.) as usize)[0]);
            cuts = cuts.stroke(points, 1.3, ink);
        }
        let label = radius * 0.47;
        stage = stage.child(self.layer().shape(cuts)).child(
            disc(hub, label)
                .child(self.sleeve(art, [0., 0., label * 2., label * 2.]))
                .rotate(self.time * 0.5)
                .rotate_motion(Spring::NONE),
        );
        if let Some(act) = act {
            stage = stage.child(self.engraving(act, hub, radius, size));
        }
        // The headshell points at the syllable being played.
        let tip = [hub[0], hub[1] - radius - size * 0.74];
        let lift = size * 0.05 * self.bass;
        let arm = Path::new()
            .move_to([tip[0], tip[1] - lift])
            .line_to([tip[0] + size * 0.24, tip[1] - size * 0.52 - lift])
            .line_to([self.w * 1.02, -size * 0.6]);
        let point = Path::new()
            .move_to([tip[0], tip[1] - lift])
            .line_to([tip[0] + size * 0.24, tip[1] - size * 0.52 - lift]);
        stage.child(
            self.layer().shape(
                Shape::new()
                    .stroke_path(&arm, size * 0.075, LineCap::Round, self.pale)
                    .stroke_path(&point, size * 0.2, LineCap::Round, self.pale),
            ),
        )
    }

    fn engraving(&self, act: &Act, hub: [f32; 2], radius: f32, size: f32) -> El {
        let space = 0.3 * size;
        let mut starts = Vec::with_capacity(act.phrase.words.len());
        let mut at = 0.;
        for word in &act.phrase.words {
            let width = self.units(word.text) * size;
            starts.push((at, width));
            at += width + space;
        }
        // Follow the syllable, not the middle of the word.
        let mut needle = 0.;
        for (i, (word, &(start, width))) in act.phrase.words.iter().zip(&starts).enumerate() {
            let next = starts.get(i + 1).map_or(start + width, |next| next.0);
            needle += (next - start) * word.progress(act.phrase.now);
        }
        let turn = (act.enter - act.leave) * 1.5;
        let mut layer = self.layer();
        let mut glyphs = Vec::new();
        for (word, (start, width)) in act.phrase.words.iter().zip(starts) {
            if (start - needle) / radius + turn > 1.6
                || (start + width - needle) / radius + turn < -1.6
            {
                continue;
            }
            glyphs.clear();
            let mut total = 0.;
            for glyph in engraving_glyphs(word.text) {
                let advance = self.units(glyph) * size;
                total += advance;
                glyphs.push((glyph, advance));
            }
            let fit = width / total.max(1.);
            let mut x = start;
            for &(glyph, advance) in &glyphs {
                let middle = x + advance * fit * 0.5;
                x += advance * fit;
                let angle = (middle - needle) / radius + turn;
                if angle.abs() > 1.6 {
                    continue;
                }
                let played = ease((needle - middle) / (size * 0.5) + 0.5);
                let ink = self
                    .pale
                    .mix(self.light.mix(Color::WHITE, 0.25), 1. - played);
                let (sin, cos) = angle.sin_cos();
                let side = size * 1.3;
                layer = layer.child(
                    el().absolute(
                        hub[0] + sin * radius - side / 2.,
                        hub[1] - cos * radius - side / 2.,
                    )
                    .size(side, side)
                    .center()
                    .rotate(angle)
                    .rotate_motion(Spring::NONE)
                    .child(self.glyphs(glyph, size, ink)),
                );
            }
        }
        layer
    }

    /// Three colour plates on paper meet when their word is sung.
    fn registration(&self, art: Option<&Pixels>, act: Option<&Act>) -> El {
        let (w, h) = (self.w, self.h);
        let edge = w.min(h) * 0.07;
        let (print, copy) = if self.wide() {
            let side = (h * 0.84).min(w * 0.44);
            (
                [w - side - edge, (h - side) * 0.5, side, side],
                [edge, h * 0.12, w - side - edge * 2.7, h * 0.76],
            )
        } else {
            let side = (w - edge * 2.).min(h * 0.44);
            (
                [w - side - edge, edge * 1.6, side, side],
                [
                    edge,
                    side + edge * 2.6,
                    w - edge * 2.,
                    h - side - edge * 4.2,
                ],
            )
        };
        let print = if act.is_none() {
            let side = (h * 0.84).min(w * 0.74);
            [(w - side) * 0.5, (h - side) * 0.5, side, side]
        } else {
            print
        };
        let slip = print[2] * (0.012 + 0.075 * self.bass);
        let setting = act.map(|act| self.set(&act.phrase, copy, h * 0.26));
        let mut sheet = self.layer().fill(self.paper);
        for (i, ink) in self.plates.into_iter().enumerate() {
            let (sin, cos) = (i as f32 * TAU / 3. + self.time * 0.35).sin_cos();
            let mut plate = self.layer().child(
                self.sleeve(art, print)
                    .offset(cos * slip, sin * slip)
                    .offset_motion(Spring::NONE)
                    .child(
                        el().absolute(0., 0.)
                            .size(print[2], print[3])
                            .fill(ink)
                            .blend_mode(BlendMode::Screen),
                    ),
            );
            if let (Some(act), Some(setting)) = (act, &setting) {
                for (j, word) in act.phrase.words.iter().enumerate() {
                    let wait = ease(1. - (act.phrase.cursor - j as f32 + 1.));
                    let gap = setting.size
                        * (wait * 0.045
                            + act.enter * 0.5
                            + act.leave * 0.5
                            + word.lift(act.phrase.now) * self.treble * 0.05);
                    plate = plate.child(
                        self.word(word.text, setting, j, ink.alpha(act.presence()))
                            .offset(cos * gap, sin * gap)
                            .offset_motion(Spring::NONE),
                    );
                }
            }
            sheet = sheet.child(plate.blend_mode(BlendMode::Multiply));
        }
        sheet
    }

    /// Every word leaves a smaller room inside the current one.
    fn recession(&self, art: Option<&Pixels>, act: Option<&Act>) -> El {
        const STEP: f32 = 0.64;
        let cursor = act.map_or(self.time * 0.8, |act| act.phrase.cursor);
        let first = cursor.floor() as i64 + 1;
        let mut stage = self.layer().fill(self.night);
        for i in (first - 7..=first).rev() {
            let depth = cursor - i as f32;
            let scale = STEP.powf(depth);
            let (w, h) = (self.w * scale, self.h * scale);
            // Older rooms repeat an older beat.
            let [low, high] = self.level((depth.max(0.) * 130.) as usize);
            let x = (self.w - w) * mix(0.86, 1., low * 0.5);
            let y = (self.h - h) * mix(0.12, 0.02, high);
            let tone = [self.night, self.light, self.pale][i.rem_euclid(3) as usize];
            let strength = [0.62, 0.52, 0.7][i.rem_euclid(3) as usize];
            let mut room = el()
                .absolute(x, y)
                .size(w, h)
                .clip_rounded(0.)
                .child(self.sleeve(art, [0., 0., w, h]))
                .child(el().absolute(0., 0.).size(w, h).fill(tone.alpha(strength)));
            if let Some(act) = act
                && let Some(word) = usize::try_from(i)
                    .ok()
                    .and_then(|i| act.phrase.words.get(i))
            {
                let size = (h * 0.31).min(w * 0.9 / self.units(word.text));
                let ink = if i.rem_euclid(3) == 2 {
                    self.night
                } else {
                    Color::WHITE
                };
                room = room.child(
                    el().absolute(w * 0.04, h * 0.98 - size * 1.1)
                        .size(w, size * 1.1)
                        .child(self.glyphs(word.text, size, ink.alpha(act.presence()))),
                );
            }
            stage = stage.child(
                room.opacity(ease(1. + depth.min(0.)))
                    .opacity_motion(Spring::NONE),
            );
        }
        stage
    }

    /// The verse floods from below. The sleeve exists only under the surface.
    fn waterline(&self, art: Option<&Pixels>, act: Option<&Act>) -> El {
        let (w, h) = (self.w, self.h);
        let level = act.map_or(0.46, |act| {
            mix(0.94, 0.06, ease(act.progress)) + act.leave * 0.4 * (1. - act.progress)
        });
        let side = w.max(h) * 1.06;
        let mut below = self
            .layer()
            .child(self.sleeve(
                art,
                [
                    (w - side) * (0.5 + 0.4 * (self.time * 0.3).sin()),
                    (h - side) * 0.3,
                    side,
                    side,
                ],
            ))
            .child(
                self.layer()
                    .fill(self.night.alpha(if act.is_some() { 0.34 } else { 0. })),
            );
        let mut above = self.layer().fill(self.paper);
        if let Some(act) = act {
            let edge = w.min(h) * 0.06;
            let area = [edge, edge * 1.3, w - edge * 2., h - edge * 2.6];
            let setting = self.set(&act.phrase, area, h * 0.42);
            below = below.child(self.printing(act, &setting, Color::WHITE, 0.6));
            above = above.child(self.printing(act, &setting, self.night, 0.5));
        }
        let mut water = Path::new().move_to([-8., h + 8.]);
        for i in 0..=96 {
            let t = i as f32 / 96.;
            let [low, high] = self.level(((1. - t) * 1400.) as usize);
            let swell = (t * TAU * 1.4 - self.time * 1.9).sin() * (0.018 + 0.085 * low)
                + (t * TAU * 4.6 + self.time * 2.6).sin() * (0.004 + 0.03 * high);
            water = water.line_to([t * (w + 16.) - 8., h * level + h.min(w * 1.1) * swell]);
        }
        let water = water.line_to([w + 8., h + 8.]).close();
        let above = above
            .child(
                self.layer()
                    .shape(Shape::new().fill_path(&water, Color::BLACK))
                    .blend_mode(BlendMode::DstOut),
            )
            .layer_opacity(0.999);
        below.child(above)
    }

    /// Three overlapping cones taper out just below the current word.
    fn rays(&self, [x, y]: [f32; 2], size: f32, presence: f32) -> El {
        let source = [self.w * 0.26, -self.h * 0.48];
        let bottom = y + size;
        let end = x + (x - source[0]) * size / (y - source[1]);
        let color = self.light.mix(self.pale, 0.42);
        let mut rays = Shape::new();
        for (spread, strength) in [(1.5, 0.06), (1.15, 0.07), (0.68, 0.06)] {
            let radius = size * spread;
            let cone = Path::new()
                .move_to(source)
                .line_to([end - radius, bottom])
                .line_to([end + radius, bottom])
                .close();
            rays = rays.fill_path_gradient(
                &cone,
                rune::ShapeGradient::linear(
                    [x, 0.],
                    [x, bottom],
                    [
                        (0., color.alpha(presence * strength)),
                        (1., color.alpha(0.)),
                    ],
                ),
            );
        }
        self.layer().shape(rays)
    }

    /// The sleeve catches a soft pool of light. Its center tracks the voice
    /// while the lettering stays in place, including across line breaks.
    fn beam(&self, art: Option<&Pixels>, act: Option<&Act>) -> El {
        let (w, h) = (self.w, self.h);
        let side = w.min(h);
        let room = self.night.mix(Color::BLACK, 0.74);
        let mut stage = self.sleeve(art, [0., 0., w, h]);
        // Fade from the exposed sleeve on the first cue, keeping the room
        // dark between adjacent verses.
        let exposure = act.map_or(1., |act| if act.before.is_none() { act.enter } else { 0. });
        if exposure > 0. {
            let center = [
                0.5 + 0.12 * (self.time * 0.7).sin(),
                0.46 + 0.06 * (self.time * 1.1).cos(),
            ];
            stage = stage.child(self.layer().radial_gradient(
                center,
                side * (0.54 + 0.1 * self.bass),
                [
                    (0., room.alpha(0.)),
                    (0.42, room.alpha(0.08 * exposure)),
                    (0.8, room.alpha(0.8 * exposure)),
                    (1., room.alpha(exposure)),
                ],
            ));
        }
        let Some(act) = act else { return stage };

        let edge = side * 0.09;
        let area = [edge, edge * 1.4, w - edge * 2., h - edge * 2.8];
        let mut setting = self.set(&act.phrase, area, (h * 0.24).min(w * 0.12));
        setting.center_rows(w);
        let [x, y] = setting.focus(&act.phrase);
        let presence = act.presence();
        let radius = setting.size * (1.55 + self.bass * 0.22);
        stage = stage
            .child(self.layer().fill(room.alpha(0.91 * (1. - exposure))))
            .child(self.rays([x, y], setting.size, presence))
            .child(self.layer().radial_gradient(
                [x / w, y / h],
                radius,
                [
                    (0., self.light.alpha(0.45 * presence)),
                    (0.42, self.light.alpha(0.23 * presence)),
                    (1., self.light.alpha(0.)),
                ],
            ));

        for (i, word) in act.phrase.words.iter().enumerate() {
            let [left, top, width] = setting.words[i];
            let progress = word.progress(act.phrase.now);
            let lift = word.lift(act.phrase.now);
            let heard = ease(progress * 4.);
            let rest = self
                .pale
                .mix(Color::WHITE, 0.35)
                .alpha(mix(0.54, 0.69, heard) * presence);
            let mut label = self.glyphs(word.text, setting.size, rest);
            if lift > 0. {
                let white = Color::WHITE.alpha(presence);
                let warm = self.pale.alpha(presence);
                label = label.text_gradient(rune::Gradient::linear(
                    PI * 0.5,
                    [
                        (0., rest.mix(white, lift)),
                        (progress, rest.mix(white, lift)),
                        (progress + 0.18, rest.mix(warm, lift)),
                    ],
                ));
            }
            stage = stage.child(
                el().absolute(left, top - setting.size * 0.035 * lift)
                    .size(width + setting.size, setting.size * 1.1)
                    .child(label),
            );
        }
        stage
    }

    /// The moon crosses the sleeve once per verse. Type changes at its limb.
    fn transit(&self, art: Option<&Pixels>, act: Option<&Act>) -> El {
        let (w, h) = (self.w, self.h);
        let sky = self.night.mix(Color::BLACK, 0.35);
        let radius = w.min(h) * (0.43 + 0.035 * self.bass);
        let sun = if self.wide() {
            [w * 0.64, h * 0.5]
        } else {
            [w * 0.56, h * 0.4]
        };
        let phase = act.map_or_else(
            || 0.5 - 0.5 * (self.time * 0.5 + 0.4).sin(),
            |act| act.progress,
        );
        let path = mix(-2.15, 2.15, phase);
        let moon = [sun[0] + radius * path * 0.94, sun[1] - radius * path * 0.34];
        let setting = act.map(|act| {
            let edge = w.min(h) * 0.075;
            let area = [edge, edge * 1.4, w - edge * 2., h - edge * 2.8];
            self.set(&act.phrase, area, h * 0.3)
        });
        let verse = |color: Color, rest: f32| match (act, &setting) {
            (Some(act), Some(setting)) => self.printing(act, setting, color, rest),
            _ => self.layer(),
        };
        let window = |[x, y]: [f32; 2], r: f32, content: El| {
            disc([x, y], r).child(el().absolute(r - x, r - y).size(w, h).child(content))
        };
        let wash = if act.is_some() { 0.64 } else { 0. };
        let day = self
            .layer()
            .child(self.sleeve(
                art,
                [sun[0] - radius, sun[1] - radius, radius * 2., radius * 2.],
            ))
            .child(self.layer().fill(self.paper.alpha(wash)))
            .child(verse(sky, 0.76));
        let night = self.layer().fill(sky).child(verse(self.paper, 0.5));
        self.layer()
            .fill(sky)
            .child(verse(self.paper, 0.5))
            .child(window(sun, radius, day))
            .child(window(moon, radius * 1.01, night))
    }

    /// The claw pulls one word into the gate, then holds it still.
    fn gate(&self, art: Option<&Pixels>, act: Option<&Act>) -> El {
        let (w, h) = (self.w, self.h);
        let margin = (w * 0.075).clamp(30., 92.);
        let frame = [
            w - margin * 2.,
            if self.wide() { h * 0.8 } else { h * 0.44 },
        ];
        let pitch = frame[1] + h * 0.035;
        let cursor = act.map_or_else(
            || {
                let t = self.time * 1.6;
                t.floor() + ease((t.fract() - 0.72) / 0.28)
            },
            |act| act.reel(),
        );
        let weave = self.bass * h * 0.008 * (self.time * 31.).sin();
        let base = self.night.mix(Color::BLACK, 0.72);
        let mut stage = self.layer().fill(base);
        let middle = cursor.round() as i64;
        for i in middle - 2..=middle + 2 {
            let top = (h - frame[1]) * 0.5 + (i as f32 - cursor) * pitch + weave;
            if top > h || top + frame[1] < 0. {
                continue;
            }
            let (label, seed) = act.map_or((None, i), |act| act.frame(i));
            let zoom = 1.05 + 1.5 * scatter(seed);
            let side = frame[0].max(frame[1]) * zoom;
            let x = (frame[0] - side) * scatter(seed.wrapping_mul(3) + 1);
            let y = (frame[1] - side) * mix(0.1, 0.62, scatter(seed.wrapping_mul(7) + 2));
            let mut cell = el()
                .absolute(margin, top)
                .size(frame[0], frame[1])
                .clip_rounded(w.min(h) * 0.018)
                .child(self.sleeve(art, [x, y, side, side]));
            if let Some(label) = label {
                let size = (frame[1] * 0.5).min(frame[0] * 0.9 / self.units(label));
                cell = cell
                    .child(
                        el().absolute(0., 0.)
                            .size(frame[0], frame[1])
                            .fill(base.alpha(0.5)),
                    )
                    .child(
                        el().absolute(0., (frame[1] - size * 1.1) * 0.5)
                            .size(frame[0], size * 1.1)
                            .center()
                            .child(self.glyphs(label, size, Color::WHITE)),
                    );
            }
            stage = stage.child(cell);
        }
        let hole = [margin * 0.34, margin * 0.46];
        let step = pitch / (pitch / (margin * 0.86)).round();
        let shift = (-cursor * pitch + weave).rem_euclid(step);
        let mut holes = Shape::new();
        for i in -1..=(h / step).ceil() as i32 {
            let y = i as f32 * step + shift;
            for x in [margin * 0.33, w - margin * 0.33 - hole[0]] {
                holes = holes.rounded_rect([x, y, hole[0], hole[1]], hole[0] * 0.24, self.paper);
            }
        }
        stage.child(self.layer().shape(holes))
    }

    /// A paper fan folds one word shut as it opens the next over the sleeve.
    fn fan(&self, art: Option<&Pixels>, act: Option<&Act>) -> El {
        let (w, h) = (self.w, self.h);
        let pivot = [w * 0.5, h * if self.wide() { 1.12 } else { 0.98 }];
        let reach = if self.wide() { h * 1.04 } else { h * 0.84 };
        let tones = [
            self.light,
            self.paper,
            self.night.mix(self.light, 0.35),
            self.light.mix(Color::WHITE, 0.35),
        ];
        let shut = 0.23;
        let open = if self.wide() { 1.02 } else { 0.78 };
        let (cursor, spin) = act.map_or((self.time * 0.9, 0.), |act| {
            (act.phrase.cursor, (act.enter - act.leave) * 0.6)
        });
        let middle = cursor.floor() as i64;
        let near = |i: i64| ease(1. - (i as f32 - cursor).abs());
        let width = |i: i64| mix(shut, open, near(i));
        // Lay the folds outwards from the pair either side of the camera.
        let mut edge = -width(middle) * 0.5 - (cursor - middle as f32) * (shut + open) * 0.5;
        for i in middle - 9..middle {
            edge -= width(i);
        }
        let side = w.max(h);
        let mut stage = self
            .layer()
            .fill(self.night)
            .child(self.sleeve(art, [(w - side) * 0.5, (h - side) * 0.34, side, side]));
        if act.is_some() {
            stage = stage.child(self.layer().fill(self.night.alpha(0.5)));
        }
        let mut folds = Shape::new();
        let mut words = self.layer();
        for i in middle - 9..=middle + 10 {
            let (from, to) = (edge + spin, edge + width(i) + spin);
            edge += width(i);
            if to < -PI * 0.75 || from > PI * 0.75 {
                continue;
            }
            let [low, high] = self.level(((i as f32 - cursor).abs() * 110.) as usize);
            let radius = reach * (0.86 + 0.13 * low + 0.05 * high);
            let tone = tones[i.rem_euclid(4) as usize];
            let shown = near(i);
            folds = folds
                .fill_path(
                    &wedge(pivot, side * 2., from, to),
                    self.night.mix(tone, 0.16).alpha(1. - shown),
                )
                .fill_path(
                    &wedge(pivot, radius, from, to),
                    tone.alpha(1. - shown * if act.is_some() { 0.8 } else { 0.96 }),
                );
            let Some(act) = act else { continue };
            let Some(word) = usize::try_from(i)
                .ok()
                .and_then(|i| act.phrase.words.get(i))
            else {
                continue;
            };
            let angle = (from + to) * 0.5;
            let r = reach * 0.68;
            let chord = 2. * r * ((to - from) * 0.5).min(1.2).sin() * 0.88;
            let units = self.units(word.text);
            let size = (reach * 0.3).min(chord / units);
            let pale = i.rem_euclid(4) == 1 || i.rem_euclid(4) == 3;
            let ink = if pale { self.night } else { Color::WHITE };
            let (sin, cos) = angle.sin_cos();
            // A word the window would cut fades out before it reaches the edge.
            let x = pivot[0] + sin * r;
            let half = (cos.abs() * size * units + sin.abs() * size) * 0.5;
            let room = ((x.min(w - x) - half) / (size * 0.5)).clamp(0., 1.);
            let ink = ink
                .mix(Color::WHITE, shown)
                .alpha(act.presence() * room.max(shown));
            words = words.child(
                el().absolute(
                    pivot[0] + sin * r - chord * 0.6,
                    pivot[1] - cos * r - size * 0.6,
                )
                .size(chord * 1.2, size * 1.2)
                .center()
                .rotate(angle)
                .rotate_motion(Spring::NONE)
                .child(self.glyphs(word.text, size, ink)),
            );
        }
        stage = stage.child(self.layer().shape(folds));
        stage.child(words)
    }

    /// Scripts that need one shaped run, and listeners who avoid motion.
    pub(super) fn still(&self, words: &str, note: Option<&str>) -> El {
        let size = self.w.min(self.h);
        let units = self.units(words);
        let size = (self.w * 0.86 * self.h * 0.5 / (units * 1.35))
            .sqrt()
            .clamp(18., size * 0.15);
        let mut panel = rune::col()
            .size(self.w, self.h)
            .center()
            .gap(size * 0.4)
            .child(
                self.glyphs(words, size, Color::WHITE)
                    .w(self.w * 0.86)
                    .wrap()
                    .align(rune::Align::Center),
            );
        if let Some(note) = note {
            panel = panel.child(
                self.glyphs(note, (size * 0.45).max(16.), Color::WHITE)
                    .w(self.w * 0.8)
                    .wrap()
                    .align(rune::Align::Center),
            );
        }
        self.layer().fill(self.night.alpha(0.74)).child(panel)
    }
}

impl<'a> Act<'a> {
    pub(super) fn presence(&self) -> f32 {
        (1. - self.enter) * (1. - self.leave)
    }

    /// Cross half a frame on each side of the cut between two verses.
    fn reel(&self) -> f32 {
        let last = self.phrase.words.len() as f32 - 1.;
        let start = 0.5 * (1. - ease((self.phrase.now - self.start) as f32 / 140.));
        let end = 0.5 * ease(1. - (self.end - self.phrase.now) as f32 / 140.);
        self.phrase.cursor.min(last) - start + end
    }

    fn frame(&self, i: i64) -> (Option<&'a str>, i64) {
        let words: &[Word<'a>] = &self.phrase.words;
        let count = words.len() as i64;
        if i < 0 {
            (self.before.filter(|_| i == -1), self.start / 10 + i)
        } else if i >= count {
            (self.after.filter(|_| i == count), self.end / 10 + i - count)
        } else {
            (Some(words[i as usize].text), self.start / 10 + i)
        }
    }
}

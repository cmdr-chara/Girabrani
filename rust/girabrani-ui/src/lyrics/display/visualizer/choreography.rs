use super::phrase::{Phrase, Word, ease};
use super::{LyricView, Scene};
use rune::{Align, Color, El, Gradient, LineCap, Path, Shape, Spring, el, row, text};
use std::f32::consts::{PI, TAU};

impl Scene {
    // Film develops the caption in place. Spotlight keeps the line breaks
    // fixed so the light can travel through a sustained syllable.
    fn caption(&self, phrase: &Phrase, travel: f32) -> El {
        let film = self.style == LyricView::Film;
        let width = self.w * 0.88;
        let height = self.h * if film { 0.31 } else { 0.57 };
        let mut font = self.layout.verse_font(64., 850.);
        if film {
            font = font.italic();
        }
        let mut total = 0.;
        let mut widest: f32 = 1.;
        let labels: Vec<_> = phrase
            .words
            .iter()
            .map(|word| {
                let label = if film {
                    word.text.to_uppercase()
                } else {
                    word.text.to_string()
                };
                let units = rune::text::measure(&label, &[], font, None).0 / 64.;
                widest = widest.max(units);
                total += units + 0.24;
                label
            })
            .collect();
        let size = (width * height / (total * 1.95))
            .sqrt()
            .min(width * 0.96 / widest)
            .min(self.w.min(self.h) * if film { 0.13 } else { 0.17 });
        let mut font = self.layout.verse_font(size, 850.);
        if film {
            font = font.italic();
        }
        let mut caption = row().w(width).flex_wrap().justify_center().gap(size * 0.19);
        for (i, (word, label)) in phrase.words.iter().zip(labels).enumerate() {
            let lift = word.lift(phrase.now);
            let delay = i as f32 / phrase.words.len() as f32;
            let stagger = travel * delay;
            let mut glyphs = text(label)
                .font(font)
                .text_shadow(0., 4., 12., Color::BLACK.alpha(0.65))
                .text_gradient(self.sweep(word, phrase.now, travel));
            if film {
                glyphs = glyphs
                    .rotate_x(travel * 1.3 + stagger * 0.6)
                    .rotate_x_motion(Spring::NONE)
                    .offset(0., size * (stagger * 0.25 - lift * 0.09));
            } else {
                glyphs = glyphs
                    .text_shadow(0., 0., size * 0.32, self.ink.alpha(lift * 0.58))
                    .scale(1. + lift * 0.045)
                    .scale_motion(Spring::NONE)
                    .offset(0., size * (stagger * 0.25 - lift * 0.13));
            }
            caption = caption.child(glyphs.offset_motion(Spring::NONE));
        }
        // Keep the two captions apart without reflowing either. The film
        // sprockets leave less room, so shrink faster and travel less.
        let (anchor, stride, shrink) = if film {
            (0.65, 0.67, 0.90)
        } else {
            (0.48, 0.84, 0.72)
        };
        let center = self.h * anchor + height * travel * stride;
        el().absolute(self.w * 0.06, center - height / 2.)
            .size(width, height)
            .scale(1. - travel.abs() * shrink)
            .scale_motion(Spring::NONE)
            .center()
            .child(caption)
    }

    fn sweep(&self, word: &Word, now: i64, travel: f32) -> Gradient {
        let progress = word.progress(now);
        // Compensate for the whole verse fading in at the same time.
        let pending = self.ink.alpha(0.53 + 0.36 * ease(travel * 2.));
        if progress <= 0. {
            return Gradient::horizontal(pending, pending);
        }
        if progress >= 1. {
            return Gradient::horizontal(self.ink, self.ink);
        }
        let edge = progress * 1.2 - 0.1;
        Gradient::linear_deg(
            90.,
            [
                (edge - 0.12, self.ink),
                (edge, Color::WHITE),
                (edge + 0.12, pending),
            ],
        )
    }

    fn crest(&self, t: f32) -> [f32; 2] {
        let wave = (TAU * t - self.time * 1.65).sin() * (0.067 + 0.074 * self.bass);
        if self.w < self.h {
            [self.w * (0.5 + wave), self.h * (0.12 + 0.69 * t)]
        } else {
            [self.w * t, self.h * (0.48 + wave)]
        }
    }

    pub(super) fn wave(&self) -> El {
        let mut path = Path::new().move_to(self.crest(0.));
        for i in 1..=96 {
            path = path.line_to(self.crest(i as f32 / 96.));
        }
        self.layer().shape(Shape::new().stroke_path(
            &path,
            1.5,
            LineCap::Round,
            self.ink.alpha(0.42),
        ))
    }

    pub(super) fn lettering(&self, phrase: &Phrase, travel: f32) -> El {
        if matches!(self.style, LyricView::Spotlight | LyricView::Film) {
            return self.caption(phrase, travel);
        }
        let mut face = self.layer();
        let (w, h) = (self.w, self.h);
        let side = w.min(h);
        let portrait = w < h;
        for (i, word) in phrase.words.iter().enumerate() {
            let motion = i as f32 - phrase.cursor + travel;
            let distance = motion.abs();
            if distance >= 2. {
                continue;
            }
            let near = 1. - ease(distance);
            let lift = word.lift(phrase.now);
            let strength = near * (0.65 + 0.35 * lift);
            let pulse = (PI * word.progress(phrase.now)).sin();
            let size = side * (0.086 + 0.149 * strength + 0.017 * pulse);
            let mut alpha = (1. - ease(distance - 1.)) * (0.7 + 0.3 * strength);
            let mut tilt = 0.;
            let mut turn = 0.;
            let room;
            let (x, y) = match self.style {
                LyricView::Grooves => {
                    // The type rides the tangent of the record.
                    let angle = motion * 0.68 + (self.time * 0.8).sin() * 0.07;
                    tilt = angle * 0.36;
                    let drift = 0.17 * (1. - angle.cos());
                    room = w * (0.86 - drift * 2.);
                    (w * (0.49 + drift), h * 0.48 + side * 0.38 * angle.sin())
                }
                LyricView::Prism => {
                    let facet = if i % 2 == 0 { -1. } else { 1. };
                    tilt = -0.12 + 0.035 * lift;
                    turn = facet * (1. - near) * 0.75 + travel;
                    let dx = facet * (0.07 + 0.105 * (1. - near));
                    room = w * (0.88 - 2. * dx.abs());
                    (w * (0.5 + dx), h * 0.48 + side * 0.24 * motion)
                }
                LyricView::Tide => {
                    let t = 0.5 + 0.32 * motion;
                    tilt = 0.14 * (t * TAU - self.time * 1.65).cos();
                    room = w * if portrait { 0.68 } else { 0.294 };
                    let [x, y] = self.crest(t);
                    (x, y)
                }
                LyricView::Echo => {
                    tilt = -0.07;
                    room = w * 0.74;
                    (w * (0.5 + motion * 0.10), h * 0.49 + side * 0.285 * motion)
                }
                LyricView::Eclipse => {
                    // Fade towards the rim as the word leaves the centre.
                    let angle = motion * 0.86;
                    alpha *= 1. - 0.58 * ease(distance);
                    room = side * (0.74 - 0.24 * distance.min(1.));
                    let x = w * 0.5 + side * 0.13 * (angle * 2.).sin();
                    (x, h * 0.5 + side * 0.36 * angle.sin())
                }
                LyricView::Sunburst => {
                    let angle = motion * 1.08;
                    tilt = angle.sin() * 0.62;
                    room = w * (0.24 + 0.39 * near.powi(3));
                    let x = w * (0.5 + 0.365 * angle.sin());
                    (x, h * 0.41 + side * 0.34 * (1. - angle.cos()))
                }
                _ => unreachable!("caption and non-animated styles are handled separately"),
            };
            let italic = matches!(
                self.style,
                LyricView::Tide | LyricView::Echo | LyricView::Prism
            );
            let mut style = self.layout.verse_font(64., 850.);
            if italic {
                style = style.italic();
            }
            let label = if self.style == LyricView::Prism {
                word.text.to_uppercase()
            } else {
                word.text.to_string()
            };
            let width = rune::text::measure(&label, &[], style, None).0.max(1.);
            let size = size.min(room * 64. / width);
            if self.style == LyricView::Tide && !portrait {
                // Allow for the italic overhang and the tilt of the wave.
                let margin = x.min(w - x) - (width * size / 128. + size * 0.16);
                if margin <= 0. {
                    continue;
                }
                alpha *= ease(margin / (w * 0.055));
            }
            let mut font = self.layout.verse_font(size, 850.);
            if italic {
                font = font.italic();
            }
            let mut glyphs = text(label)
                .font(font)
                .align(Align::Center)
                .color(self.ink.mix(Color::WHITE, lift))
                .text_shadow(0., 4., 14., Color::BLACK.alpha(0.68));
            if self.style == LyricView::Echo {
                let spread = size * near * (0.045 + 0.057 * pulse + 0.065 * self.treble);
                for copy in (1..=4).rev() {
                    let depth = copy as f32;
                    let shift = depth * spread;
                    glyphs = glyphs.text_shadow(
                        -shift,
                        -shift * 0.84,
                        depth * 0.6,
                        self.light
                            .mix(self.ink, 0.24)
                            .alpha(near * (0.88 - depth * 0.16)),
                    );
                }
            }
            face = face.child(
                el().absolute(x - room * 0.55, y - size * 0.75)
                    .size(room * 1.1, size * 1.5)
                    .center()
                    .rotate(tilt)
                    .rotate_motion(Spring::NONE)
                    .rotate_y(turn)
                    .rotate_y_motion(Spring::NONE)
                    .opacity(alpha)
                    .opacity_motion(Spring::NONE)
                    .child(glyphs),
            );
        }
        face
    }
}

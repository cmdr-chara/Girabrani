//! Full-window lyric compositions. Only the playhead drives the camera,
//! lettering and envelope, so a seek reconstructs the complete frame.
use super::{Cue, Layout, LyricView, State, artwork, interlude, lettering, note};
use crate::{art, controls, pages::tools, player, strings::Strings};
use rune::{
    Align, BackGestureEvent, Color, Cx, El, LineCap, Path, Shape, Spring, SurfaceFit, col, el, row,
    text,
};
use std::f32::consts::{PI, TAU};

struct Scene {
    style: LyricView,
    layout: Layout,
    w: f32,
    h: f32,
    time: f32,
    bass: f32,
    treble: f32,
    ink: Color,
    light: Color,
    effects: bool,
}

impl Scene {
    fn layer(&self) -> El {
        el().absolute(0., 0.).size(self.w, self.h).inert()
    }

    fn background(&self, s: &State) -> El {
        let (w, h) = (self.w, self.h);
        let mut field = self.layer().fill(self.layout.background);
        // Pan within the square sleeve, keeping the title printed at the
        // bottom of many covers outside the central type area.
        if let Some(pixels) = artwork(s) {
            let size = w.max(h) * (1.12 + 0.05 * (self.time * 0.32).sin() + self.bass * 0.08);
            let x = (w - size) * (0.5 + 0.21 * (self.time * 0.17).sin());
            let y = (h - size) * (0.33 + 0.22 * (self.time * 0.23).sin());
            field = field.child(
                el().absolute(x, y)
                    .size(size, size)
                    .pixels_fit(pixels, SurfaceFit::Fill),
            );
        }
        field = field
            .child(
                self.layer()
                    .fill(Color::BLACK.alpha(0.54 - self.bass * 0.08)),
            )
            .child(self.layer().radial_gradient(
                [0.5, 0.42],
                w.max(h) * 0.65,
                [
                    (0., Color::TRANSPARENT),
                    (0.72, Color::BLACK.alpha(0.45)),
                    (1., Color::BLACK.alpha(0.94)),
                ],
            ));
        let drift = (self.time * 0.42).sin();
        field = field.child(self.layer().radial_gradient(
            [0.48 + 0.32 * drift, 0.5],
            w.min(h) * 0.73,
            [
                (0., self.light.alpha(0.09 + self.treble * 0.38)),
                (1., Color::TRANSPARENT),
            ],
        ));
        match self.style {
            LyricView::Prism => {
                field.child(super::prism(s, self.layout, [w, h], 0.5 + 0.5 * drift))
            }
            LyricView::Grooves => {
                let side = w.min(h) * 1.32;
                field.child(
                    el().size(side, side)
                        .absolute((w - side) / 2., (h - side) / 2.)
                        .pixels(art::record())
                        .radius(side / 2.)
                        .rotate(self.time * 0.42)
                        .rotate_motion(Spring::NONE)
                        .opacity(0.65),
                )
            }
            LyricView::Eclipse => {
                let size = w.min(h) * 0.84;
                let radius = size / 2.;
                let disk = el()
                    .size(size, size)
                    .absolute(w / 2. - radius, h / 2. - radius)
                    .radius(radius)
                    .border(1., self.ink.alpha(0.76))
                    .shadow(0., 36. + self.bass * 72., self.light)
                    .fill(Color::BLACK.alpha(0.82));
                field.child(disk)
            }
            LyricView::Film => {
                let height = h * 0.115;
                let mut strips = Path::new();
                let pitch = (h * 0.043).clamp(14., 36.);
                for i in -1..=(w / pitch).ceil() as i32 {
                    let x = (i as f32 - (self.time * 1.4).fract()) * pitch;
                    for y in [height * 0.73, h - height * 0.73] {
                        strips = strips.move_to([x, y]).line_to([x + pitch * 0.53, y]);
                    }
                }
                for y in [0., h - height] {
                    field = field.child(
                        el().size(w, height)
                            .absolute(0., y)
                            .fill(Color::BLACK.alpha(0.86)),
                    );
                }
                field.child(self.layer().shape(Shape::new().stroke_path(
                    &strips,
                    pitch * 0.32,
                    LineCap::Round,
                    self.ink.alpha(0.56),
                )))
            }
            _ => field,
        }
    }

    /// Draw the recent amplitude history around the sleeve or along the horizon.
    fn traces(&self, s: &State, ms: u32) -> El {
        let (w, h) = (self.w, self.h);
        let side = w.min(h);
        let mut lines = Shape::new();
        let circular = matches!(
            self.style,
            LyricView::Sunburst | LyricView::Eclipse | LyricView::Grooves
        );
        let layers = if self.style == LyricView::Tide { 9 } else { 3 };
        for layer in 0..layers {
            let depth = layer as f32 / layers as f32;
            let mut path = Path::new();
            for i in 0..=144 {
                let t = i as f32 / 144.;
                let age = ((t - 0.5).abs() * 3200. + depth * 420.) as u32;
                let [low, high] = if self.effects {
                    tools::dynamics(s, ms.saturating_sub(age))
                } else {
                    [0.; 2]
                };
                let swell = low * (1. - depth) + high * depth;
                if circular {
                    let angle = t * TAU + self.time * 0.14 + depth * 0.18;
                    let (sin, cos) = angle.sin_cos();
                    let point = |r: f32| [w * 0.5 + cos * r * side, h * 0.5 + sin * r * side];
                    let inner = match self.style {
                        LyricView::Eclipse => 0.424,
                        LyricView::Grooves => 0.35 + depth * 0.16,
                        _ => 0.24 + depth * 0.24 + 0.055 * (angle * 6. + self.time).sin(),
                    };
                    path = path
                        .move_to(point(inner))
                        .line_to(point(inner + 0.01 + swell * 0.22));
                } else {
                    let flow = (TAU * t + depth * 3.2 + self.time * 0.8).sin();
                    let crest = (TAU * 3. * t - self.time * 1.1 + depth * 4.).cos();
                    let y =
                        h * (0.81 + depth * 0.1 + flow * 0.055 + crest * (0.012 + 0.13 * swell));
                    let point = [t * w, y];
                    path = if i == 0 {
                        path.move_to(point)
                    } else {
                        path.line_to(point)
                    };
                }
            }
            let ink = self
                .ink
                .mix(self.light, depth)
                .alpha((0.54 - depth * 0.45) + self.treble * 0.28);
            lines = lines.stroke_path(&path, (side * 0.002).clamp(1., 2.6), LineCap::Round, ink);
        }
        self.layer().shape(lines)
    }

    fn sparks(&self) -> El {
        let mut paths = Path::new();
        let (w, h) = (self.w, self.h);
        for i in 0..98 {
            let seed = i as f32;
            let angle = seed * 2.39996 + self.time * 0.04;
            let (sin, cos) = angle.sin_cos();
            let depth = (seed * 0.137 + self.time * (0.09 + 0.03 * seed.cos())).fract();
            let radius = 0.18 + depth * depth * 0.6;
            let length = (0.001 + 0.016 * self.treble + 0.008 * self.bass) * depth;
            let p = |r| [w * (0.5 + cos * r), h * (0.5 + sin * r)];
            paths = paths.move_to(p(radius)).line_to(p(radius + length));
        }
        self.layer().shape(Shape::new().stroke_path(
            &paths,
            1.6,
            LineCap::Round,
            self.ink.alpha(0.68),
        ))
    }

    fn type_line(&self, words: &str, y: f32, size: f32, color: Color, italic: bool) -> El {
        let style = self.layout.verse_font(64., 850.);
        let style = if italic { style.italic() } else { style };
        let width = rune::text::measure(words, &[], style, None).0.max(1.);
        let size = size.min(self.w * 0.86 * 64. / width).max(12.);
        let font = self.layout.verse_font(size, 850.);
        let font = if italic { font.italic() } else { font };
        let label = text(words)
            .font(font)
            .color(color)
            .align(Align::Center)
            .w_full()
            .text_shadow(0., 3., 16., Color::BLACK.alpha(0.46));
        el().size(self.w, size * 1.5)
            .absolute(0., y - size * 0.75)
            .center()
            .child(label)
    }

    /// Lay the three sections of the line along one moving crest. Use a
    /// vertical arc when each word needs the full width of the window.
    fn tide(&self, pieces: [&str; 3], pulse: f32) -> El {
        let mut face = self.layer();
        let portrait = self.w < self.h;
        let unit = if portrait {
            self.w * 0.24
        } else {
            self.w.min(2. * self.h) * 0.117
        };
        let mut path = Path::new();
        let point = |t: f32| {
            let angle = t * TAU - self.time * 1.6;
            let lift = angle.sin() * (0.058 + self.bass * 0.069);
            if portrait {
                [self.w * (0.5 + lift), self.h * (0.16 + t * 0.68)]
            } else {
                [self.w * t, self.h * (0.47 + lift)]
            }
        };
        for i in 0..=96 {
            let p = point(i as f32 / 96.);
            path = if i == 0 {
                path.move_to(p)
            } else {
                path.line_to(p)
            };
        }
        face = face.child(self.layer().shape(Shape::new().stroke_path(
            &path,
            1.5,
            LineCap::Round,
            self.ink.alpha(0.42),
        )));
        for (i, piece) in pieces.iter().enumerate() {
            if piece.is_empty() {
                continue;
            }
            let t = [0.18, 0.5, 0.82][i];
            let [x, y] = point(t);
            let active = i == 1;
            let font = self.layout.verse_font(64., 820.).italic();
            let width = rune::text::measure(piece, &[], font, None).0.max(1.);
            let room = self.w * if portrait { 0.74 } else { 0.28 };
            let weight = if active {
                1. + 0.12 * (pulse * PI).sin()
            } else {
                0.48
            };
            let size = (unit * weight).min(room * 64. / width).max(12.);
            let ink = if active {
                self.ink
            } else {
                self.ink.alpha(0.84)
            };
            let label = text(*piece)
                .font(self.layout.verse_font(size, 820.).italic())
                .color(ink)
                .align(Align::Center)
                .w_full()
                .text_shadow(0., 4., 15., Color::BLACK);
            face = face.child(
                el().size(room + 6., size * 1.5)
                    .absolute(x - room / 2. - 3., y - size * 0.75)
                    .center()
                    .rotate(0.14 * (t * TAU - self.time * 1.6).cos())
                    .rotate_motion(Spring::NONE)
                    .child(label),
            );
        }
        face
    }

    fn lettering(&self, line: &str, word: &str, pulse: f32) -> El {
        // focus_word returns a slice of this exact line. Use its byte position
        // rather than searching for the first occurrence of a repeated word.
        let Some(range) = line.substr_range(word) else {
            return self.type_line(line, self.h * 0.5, self.h * 0.15, self.ink, false);
        };
        let before = line[..range.start].trim();
        let after = line[range.end..].trim();
        let (w, h) = (self.w, self.h);
        let base = (w * 0.24).min(h * 0.24);
        let rise = (pulse * PI).sin();
        let zoom = 1. + self.bass * 0.15 + rise * 0.05;
        let mut face = self.layer();
        let dim = self.ink.alpha(0.84);
        let y = h * 0.49;
        let mut gap = base * 0.91;
        let mut shift = w * 0.065;
        match self.style {
            LyricView::Echo => {
                gap = base * 1.19;
                for i in (1..=4).rev() {
                    let d = i as f32;
                    let shift = base * (0.065 + 0.043 * rise) * d;
                    face = face.child(
                        self.type_line(
                            word,
                            y - shift,
                            base * zoom,
                            self.light.alpha(0.8 - d * 0.14),
                            true,
                        )
                        .offset(-shift * 0.52, 0.)
                        .offset_motion(Spring::NONE),
                    );
                }
                face = face.child(self.type_line(word, y, base * zoom, self.ink, true));
            }
            LyricView::Film => {
                let exposed = line[..range.end].trim();
                return face
                    .child(self.type_line(
                        &exposed.to_uppercase(),
                        h * 0.69,
                        base * 0.65,
                        self.ink,
                        true,
                    ))
                    .child(self.type_line(after, h * 0.8, base * 0.21, dim, false));
            }
            LyricView::Tide => return self.tide([before, word, after], pulse),
            LyricView::Eclipse => {
                let lift = base * 0.12 * (1. - pulse).powi(3);
                return face
                    .child(self.type_line(word, y + lift, base * zoom, self.ink, false))
                    .child(self.type_line(line, y + base * 0.78, base * 0.22, dim, false));
            }
            LyricView::Prism => {
                let tilt = -0.15 + 0.035 * rise;
                for (i, part) in [before, word, after].iter().enumerate() {
                    if part.is_empty() {
                        continue;
                    }
                    let active = i == 1;
                    let y = h * 0.5 + (i as f32 - 1.) * base * 0.91;
                    let size = if active { base * zoom } else { base * 0.54 };
                    let tone = if active { self.ink } else { dim };
                    let label = self
                        .type_line(&part.to_uppercase(), y, size, tone, active)
                        .rotate(tilt)
                        .rotate_motion(Spring::NONE);
                    face = face.child(label);
                }
                return face;
            }
            LyricView::Spotlight => {
                shift = 0.;
                let travel = (1. - (pulse * 4.).min(1.)).powi(3);
                let size = base * zoom * (1. - travel * 0.32);
                face = face.child(
                    self.type_line(word, y + travel * base * 0.38, size, self.ink, false)
                        .rotate(-0.055 * travel)
                        .rotate_motion(Spring::NONE),
                );
            }
            _ => {
                face = face.child(self.type_line(word, y, base * zoom, self.ink, false));
            }
        }
        if !before.is_empty() {
            let prev = self
                .type_line(before, h * 0.49 - gap, base * 0.43, dim, true)
                .offset(-shift, 0.)
                .offset_motion(Spring::NONE);
            face = face.child(prev);
        }
        if !after.is_empty() {
            let next = self
                .type_line(after, h * 0.49 + gap, base * 0.43, dim, false)
                .offset(shift, 0.)
                .offset_motion(Spring::NONE);
            face = face.child(next);
        }
        face
    }
}

fn composition(s: &State, scene: &Scene, ms: u32) -> El {
    let lines = s.lines();
    let position = ms.saturating_add_signed(-s.settings.offset_ms);
    let current = girabrani_lyrics::active(lines, position);
    let cue = current.map(|i| Cue::at(lines, i));
    let active = cue.filter(|cue| {
        !cue.line.text.is_empty()
            && cue.line.start_ms.is_some()
            && current
                .and_then(|i| interlude(lines, i, position))
                .is_none()
    });
    let mut surface = scene.layer().child(scene.background(s));
    if scene.style != LyricView::Film {
        surface = surface.child(scene.traces(s, ms));
    }
    if scene.effects {
        surface = surface.child(scene.sparks());
    }
    if let Some(cue) = active {
        let line = cue.line;
        let phase = cue.fraction(i64::from(position));
        let focus = lettering::focus_word(line, position, phase);
        if scene.effects
            && !s.settings.line_only
            && let Some((word, pulse)) = focus
        {
            surface = surface.child(scene.lettering(&line.text, word, pulse));
        } else {
            surface = surface.child(scene.type_line(
                &line.text,
                scene.h * 0.5,
                scene.h * 0.15,
                scene.ink,
                false,
            ));
        }
        if let Some(note) = note(s, line) {
            surface = surface.child(scene.type_line(
                note,
                scene.h * 0.87,
                scene.h * 0.038,
                Color::WHITE,
                false,
            ));
        }
    }
    surface
}

fn controls(s: &State, scene: &Scene, cx: &Cx<State>, t: &Strings, ms: u32) -> El {
    let [top, right, bottom, left] = crate::safe_area(cx);
    let w = (scene.w - left - right - 40.).clamp(100., 600.);
    let x = (scene.w - w + left - right) * 0.5;
    let button = |key: &str, name: &str| {
        row()
            .key(key)
            .role("button")
            .label(name)
            .focusable(true)
            .tab_always(true)
            .press_on_return()
            .h(44.)
            .px(16.)
            .center()
            .radius(22.)
            .fill(Color::BLACK.alpha(0.58))
            .hover_fill(Color::BLACK.alpha(0.81))
            .child(crate::label(name, 15., 650., Color::WHITE))
    };
    let exit = button("exit-visualizer", t.back).on_press(|s: &mut State| s.player.back());
    let switch = button("next-visualizer", t.lyric_views[scene.style as usize])
        .child(crate::label("  ›", 19., 600., scene.ink))
        .on_press(|s: &mut State| {
            let views = crate::settings::LYRIC_VIEWS;
            let start = s.player.visualizer.unwrap_or(LyricView::Spotlight) as usize;
            s.player.visualizer = views
                .iter()
                .cycle()
                .skip(start + 1)
                .take(views.len())
                .copied()
                .find(|view| view.animated());
        });
    let header = row()
        .w(w)
        .absolute(x, top + 12.)
        .center_y()
        .child(exit)
        .child(el().grow(1.))
        .child(switch);
    let total = girabrani_library::duration_ms(s.selected);
    let fraction = ms as f32 / total.max(1) as f32;
    let slider = player::seek_slider(t, ms, total)
        .key("visualizer-seek")
        .h(44.)
        .center()
        .child(player::rail(scene.layout, w, fraction, &s.player, 0.));
    let buttons = controls::buttons(s, scene.layout, t, controls::Transport::Player(w.min(350.)));
    let footer = col()
        .w(w)
        .absolute(x, scene.h - bottom - 136.)
        .center()
        .child(slider)
        .child(buttons);
    el().absolute(0., 0.)
        .size(scene.w, scene.h)
        .child(scene.layer().linear_gradient(
            PI,
            [
                (0., Color::BLACK.alpha(0.74)),
                (0.26, Color::TRANSPARENT),
                (0.6, Color::TRANSPARENT),
                (1., Color::BLACK.alpha(0.94)),
            ],
        ))
        .child(header)
        .child(footer)
}

pub(crate) fn view(
    s: &State,
    cx: &Cx<State>,
    mut layout: Layout,
    t: &Strings,
    style: LyricView,
) -> El {
    let ms = s
        .player
        .preview
        .unwrap_or_else(|| s.player.elapsed())
        .min(girabrani_library::duration_ms(s.selected));
    let effects = s.lyric_effects(cx);
    let [bass, treble] = if effects {
        tools::dynamics(s, ms)
    } else {
        [0.; 2]
    };
    let [vivid, highlight, _] = art::palette(s.cover_id(s.selected)).vinyl_colors();
    let light = Color::srgb(vivid);
    let ink = Color::srgb(highlight)
        .mix(light, 0.42)
        .mix(Color::WHITE, 0.73);
    layout.primary = Color::WHITE;
    layout.accent = ink;
    layout.dark = true;
    let scene = Scene {
        style,
        layout,
        w: cx.window_width(),
        h: cx.window_height(),
        time: if effects { ms as f32 / 1000. } else { 0. },
        bass,
        treble,
        ink,
        light,
        effects,
    };
    let stage = el()
        .key("visualizer-canvas")
        .role("button")
        .label(t.controls_panel)
        .focusable(true)
        .tab_always(true)
        .press_on_return()
        .size(scene.w, scene.h)
        .absolute(0., 0.)
        .clip_rounded(0.)
        .on_press(|s: &mut State| s.player.visualizer_controls ^= true)
        .child(composition(s, &scene, ms));
    let mut root = el()
        .key("visualizer")
        .absolute(0., 0.)
        .size(scene.w, scene.h)
        .fill(Color::BLACK)
        .child(stage);
    if s.player.visualizer_controls {
        root = root.child(controls(s, &scene, cx, t, ms));
    }
    root.modal(false, |s: &mut State| s.player.back())
        .focus_return("open-visualizer")
        .on_back_gesture(|s: &mut State, event, _| {
            if event == BackGestureEvent::Committed {
                s.player.back();
            }
            true
        })
}

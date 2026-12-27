//! Full-window lyric compositions. Only the playhead drives the camera,
//! lettering and envelope, so a seek reconstructs the complete frame.
use self::phrase::{Phrase, ease};
use super::{Cue, Layout, LyricView, State, artwork, interlude, note};

use crate::{art, controls, pages::tools, player, strings::Strings};
use rune::{
    Align, BackGestureEvent, Color, Cx, El, LineCap, Path, Shape, Spring, SurfaceFit, col, el, row,
    text,
};
use std::f32::consts::{PI, TAU};

mod choreography;
mod phrase;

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
            let size = w.max(h) * (1.17 + 0.08 * (self.time * 0.32).sin() + self.bass * 0.10);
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
                let phase = 0.5 + 0.38 * drift + 0.12 * self.treble;
                field.child(super::prism(s, self.layout, [w, h], phase))
            }
            LyricView::Grooves => {
                let side = w.min(h) * (1.28 + self.bass * 0.15);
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
                let size = w.min(h) * (0.79 + self.bass * 0.09);
                let radius = size / 2.;
                let (sin, cos) = (self.time * 0.65).sin_cos();
                let rim = radius * (0.04 + self.treble * 0.15);
                let corona = el()
                    .absolute(w / 2. - radius + cos * rim, h / 2. - radius + sin * rim)
                    .size(size, size)
                    .radius(radius)
                    .fill(self.light.mix(self.ink, 0.38))
                    .shadow(0., 28. + 52. * self.treble, self.light);
                let disk = el()
                    .size(size, size)
                    .absolute(w / 2. - radius, h / 2. - radius)
                    .radius(radius)
                    .border(1., self.ink.alpha(0.76))
                    .fill(Color::BLACK.alpha(0.93));
                field.child(corona).child(disk)
            }
            LyricView::Film => {
                let strip = h.min(w * 0.82) * (0.24 + 0.045 * self.bass);
                let progress = (self.time * 0.42).fract();
                field = field.child(
                    super::scenery::film(s, self.layout, w, strip, progress)
                        .absolute(0., h * 0.31 - strip * 0.5)
                        .opacity(0.75 + 0.25 * self.treble)
                        .opacity_motion(Spring::NONE),
                );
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
            LyricView::Echo => {
                let mut rings = Shape::new();
                for i in 0..6 {
                    let age = (self.time * 0.33 + i as f32 / 6.).fract();
                    let radius = w.min(h) * (age * 0.76 + 0.08 * self.bass);
                    let mut path = Path::new();
                    for j in 0..=96 {
                        let (sin, cos) = (j as f32 * TAU / 96.).sin_cos();
                        let point = [w * 0.5 + radius * cos, h * 0.5 + radius * sin];
                        path = if j == 0 {
                            path.move_to(point)
                        } else {
                            path.line_to(point)
                        };
                    }
                    let intensity = (PI * age).sin() * (0.15 + 0.32 * self.treble);
                    rings = rings.stroke_path(
                        &path,
                        1. + 4. * self.bass,
                        LineCap::Round,
                        self.ink.alpha(intensity),
                    );
                }
                field.child(self.layer().shape(rings))
            }
            LyricView::Spotlight => {
                for side in [-1., 1.] {
                    let x = 0.5 + side * 0.42 * (self.time * 0.76).cos();
                    let y = 0.5 + side * 0.34 * (self.time * 1.15).sin();
                    let radius = w.min(h) * (0.39 + self.bass * 0.41);
                    field = field.child(
                        self.layer().radial_gradient(
                            [x, y],
                            radius,
                            [
                                (
                                    0.,
                                    self.light
                                        .mix(self.ink, 0.26)
                                        .alpha(0.49 + self.treble * 0.28),
                                ),
                                (0.63, self.light.alpha(0.3)),
                                (1., Color::TRANSPARENT),
                            ],
                        ),
                    );
                }
                field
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
                let swell = (low * (1. - depth) + high * depth) * 1.45;
                if circular {
                    let angle = t * TAU + self.time * 0.14 + depth * 0.18;
                    let (sin, cos) = angle.sin_cos();
                    let point = |r: f32| [w * 0.5 + cos * r * side, h * 0.5 + sin * r * side];
                    let inner = match self.style {
                        LyricView::Eclipse => 0.41 + self.bass * 0.045,
                        LyricView::Grooves => 0.35 + depth * 0.16,
                        _ => {
                            0.22 + depth * 0.24
                                + 0.055 * (angle * 6. + self.time).sin()
                                + self.bass * 0.08
                        }
                    };
                    path = path
                        .move_to(point(inner))
                        .line_to(point(inner + 0.01 + swell * 0.22));
                } else {
                    let flow = (TAU * t + depth * 3.2 + self.time * 0.8).sin();
                    let crest = (TAU * 3. * t - self.time * 1.1 + depth * 4.).cos();
                    let y =
                        h * (0.81 + depth * 0.1 + flow * 0.055 + crest * (0.012 + 0.16 * swell));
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

    fn type_line(&self, words: &str, y: f32, size: f32, color: Color) -> El {
        let style = self.layout.verse_font(64., 850.);
        let width = rune::text::measure(words, &[], style, None).0.max(1.);
        let size = size.min(self.w * 0.86 * 64. / width).max(12.);
        let font = self.layout.verse_font(size, 850.);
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

    fn verse(&self, s: &State, cue: &Cue, now: i64, travel: f32) -> El {
        let line = cue.line;
        let words = if self.effects
            && !s.settings.line_only
            && let Some(phrase) = Phrase::new(cue, now)
        {
            self.lettering(&phrase, travel)
        } else {
            self.type_line(
                &line.text,
                self.h * (0.5 + 0.22 * travel),
                self.h * 0.15,
                self.ink,
            )
        };
        let mut verse = self.layer().child(words);
        if let Some(note) = note(s, line) {
            verse = verse.child(self.type_line(
                note,
                self.h * (0.87 + 0.06 * travel),
                self.h * 0.038,
                Color::WHITE,
            ));
        }
        verse
            .opacity(1. - travel * travel)
            .opacity_motion(Spring::NONE)
    }
}

fn composition(s: &State, scene: &Scene, ms: u32) -> El {
    let mut surface = scene.layer().child(scene.background(s));
    if matches!(
        scene.style,
        LyricView::Grooves | LyricView::Sunburst | LyricView::Eclipse | LyricView::Tide
    ) {
        surface = surface.child(scene.traces(s, ms));
    }
    if scene.style == LyricView::Tide {
        surface = surface.child(scene.wave());
    }
    if scene.effects {
        surface = surface.child(scene.sparks());
    }
    let lines = s.lines();
    let position = ms.saturating_add_signed(-s.settings.offset_ms);
    let Some(index) = girabrani_lyrics::active(lines, position) else {
        return surface;
    };
    let cue = Cue::at(lines, index);
    let now = i64::from(position);
    // Overlap verses for at most 310 ms. Sample the departing verse at
    // the boundary, so jumping backwards needs no saved animation state.
    let mut travel = 0.;
    if scene.effects {
        let duration = cue.end.saturating_sub(cue.start).max(1);
        let elapsed = now.saturating_sub(cue.start);
        travel = 1. - ease(elapsed as f32 / (duration as f32 * 0.42).min(310.));
        if travel > 0. && index > 0 {
            let previous = Cue::at(lines, index - 1);
            let before = position.saturating_sub(elapsed as u32).saturating_sub(1);
            if !previous.line.text.is_empty() && interlude(lines, index - 1, before).is_none() {
                surface = surface.child(scene.verse(s, &previous, cue.start, travel - 1.));
            }
        }
    }
    if cue.line.text.is_empty() || interlude(lines, index, position).is_some() {
        return surface;
    }
    if scene.effects
        && let Some(end) = cue.line.words.last().and_then(|word| word.end_ms)
        && end.saturating_sub(now) < 240
        && interlude(lines, index, position.saturating_add(240)).is_some()
    {
        travel -= ease(1. - end.saturating_sub(now) as f32 / 240.);
    }
    surface.child(scene.verse(s, &cue, now, travel))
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
        // Short, causal envelope: a fast attack and two decaying taps.
        // Always read from the source to make pauses and scrubs repeatable.
        let [low, high] = tools::dynamics(s, ms);
        let [low1, high1] = tools::dynamics(s, ms.saturating_sub(40));
        let [low2, high2] = tools::dynamics(s, ms.saturating_sub(80));
        [
            (low + 0.6 * low1 + 0.4 * low2).min(1.),
            (1.4 * high + 0.7 * high1 + 0.4 * high2).min(1.),
        ]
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

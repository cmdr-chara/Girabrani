//! Full-window lyric compositions. Every frame is rebuilt from the playhead,
//! so pausing holds it and seeking either way lands on the same picture.
use self::phrase::{Phrase, ease};
use super::{Cue, Layout, LyricView, State, interlude, note};

use crate::{art, controls, pages::tools, player, strings::Strings};
use rune::{Align, BackGestureEvent, Color, ColorMatrix, Cx, El, Spring, col, el, row, text};
use std::f32::consts::PI;

mod choreography;
mod phrase;

const HISTORY: usize = 36;

struct Scene {
    style: LyricView,
    layout: Layout,
    w: f32,
    h: f32,
    time: f32,
    bass: f32,
    treble: f32,
    /// Two bands every 40 ms, from now backwards.
    history: [[f32; 2]; HISTORY],
    light: Color,
    pale: Color,
    paper: Color,
    night: Color,
    plates: [Color; 3],
    effects: bool,
}

/// One verse with its way in and out. Two verses never share the stage.
struct Act<'a> {
    phrase: Phrase<'a>,
    start: i64,
    end: i64,
    progress: f32,
    enter: f32,
    leave: f32,
    before: Option<&'a str>,
    after: Option<&'a str>,
}

impl Scene {
    fn layer(&self) -> El {
        el().absolute(0., 0.).size(self.w, self.h).inert()
    }

    fn level(&self, age: usize) -> [f32; 2] {
        let last = self.history.len() - 1;
        let at = (age as f32 / 40.).min(last as f32);
        let (i, t) = (at as usize, at.fract());
        let (a, b) = (self.history[i], self.history[(i + 1).min(last)]);
        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
    }
}

fn composition(s: &State, scene: &Scene, ms: u32, cx: &Cx<State>) -> El {
    let image = (!s.youtube_active()).then(|| art::fullscreen(s, cx));
    let art = image.as_ref().or_else(|| super::artwork(s));
    let lines = s.lines();
    let position = ms.saturating_add_signed(-s.settings.offset_ms);
    let current = girabrani_lyrics::active(lines, position)
        .filter(|&i| !lines[i].text.is_empty() && interlude(lines, i, position).is_none());
    let Some(index) = current else {
        return scene.stage(art, None);
    };
    let cue = Cue::at(lines, index);
    let now = i64::from(position);
    let aside = note(s, cue.line);
    let phrase = if scene.effects && !s.settings.line_only {
        Phrase::new(&cue, now)
    } else {
        None
    };
    let Some(phrase) = phrase else {
        return scene
            .stage(art, None)
            .child(scene.still(&cue.line.text, aside));
    };
    // Close before the cut and open after it, from the playhead alone.
    let sung = cue.line.words.last().and_then(|word| word.end_ms);
    let end = sung
        .filter(|&end| end > now && interlude(lines, index, end.max(0) as u32 + 1).is_some())
        .unwrap_or(cue.end);
    let ramp = (end.saturating_sub(cue.start) as f32 * 0.2).clamp(1., 170.);
    let act = Act {
        phrase,
        start: cue.start,
        end,
        progress: cue.fraction(now),
        enter: 1. - ease(now.saturating_sub(cue.start) as f32 / ramp),
        leave: 1. - ease(end.saturating_sub(now) as f32 / ramp),
        before: index
            .checked_sub(1)
            .and_then(|i| lines[i].text.split_whitespace().last()),
        after: lines
            .get(index + 1)
            .and_then(|line| line.text.split_whitespace().next()),
    };
    let mut stage = scene.stage(art, Some(&act));
    if let Some(aside) = aside {
        let size = (scene.w.min(scene.h) * 0.032).max(15.);
        stage = stage.child(
            row()
                .w(scene.w)
                .absolute(0., scene.h - size * 3.4)
                .justify_center()
                .inert()
                .child(
                    text(aside)
                        .font(scene.layout.verse_font(size, 600.))
                        .color(scene.paper)
                        .align(Align::Center)
                        .px(size * 0.8)
                        .py(size * 0.4)
                        .fill(scene.night)
                        .radius(size * 0.5),
                ),
        );
    }
    stage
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
        .child(crate::label("  ›", 19., 600., scene.pale))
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
    let slider = player::seek_slider("visualizer-seek", t, ms, total)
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
    let mut history = [[0.; 2]; HISTORY];
    let [bass, treble] = if effects {
        // Only four scenes use the full trail. The others need the three envelope taps.
        let taps = match style {
            LyricView::Grooves | LyricView::Echo | LyricView::Tide | LyricView::Sunburst => HISTORY,
            _ => 3,
        };
        for (i, sample) in history.iter_mut().take(taps).enumerate() {
            let Some(at) = ms.checked_sub(i as u32 * 40) else {
                break;
            };
            *sample = tools::dynamics(s, at);
        }
        // Short, causal envelope: a fast attack and two decaying taps.
        // Always read from the source to make pauses and scrubs repeatable.
        let tap = |i: usize| {
            if ms < i as u32 * 40 {
                tools::dynamics(s, 0)
            } else {
                history[i]
            }
        };
        let [low, high] = tap(0);
        let [low1, high1] = tap(1);
        let [low2, high2] = tap(2);
        [
            (low + 0.6 * low1 + 0.4 * low2).min(1.),
            (1.4 * high + 0.7 * high1 + 0.4 * high2).min(1.),
        ]
    } else {
        [0.; 2]
    };
    let [vivid, highlight, _] = art::palette(s.cover_id(s.selected)).vinyl_colors();
    let light = Color::srgb(vivid);
    let pale = Color::srgb(highlight)
        .mix(light, 0.25)
        .mix(Color::WHITE, 0.62);
    // Three inks whose overprint is close to black.
    let turn = |angle| ColorMatrix::hue_rotate(angle).apply(light);
    layout.primary = Color::WHITE;
    layout.accent = pale;
    layout.dark = true;
    let scene = Scene {
        style,
        layout,
        w: cx.window_width(),
        h: cx.window_height(),
        time: if effects { ms as f32 / 1000. } else { 0. },
        bass,
        treble,
        history,
        light,
        pale,
        paper: light.mix(Color::WHITE, 0.87),
        night: light.mix(Color::BLACK, 0.84),
        plates: [light, turn(0.7), turn(-2.4)],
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
        .child(
            composition(s, &scene, ms, cx)
                // The playhead already interpolates every value.
                .motion(Spring::NONE)
                .instant_changes(),
        );
    let mut root = el()
        .key("visualizer")
        .absolute(0., 0.)
        .size(scene.w, scene.h)
        .fill(Color::BLACK)
        .child(stage);
    if s.player.visualizer_controls {
        root = root.child(controls(s, &scene, cx, t, ms));
    }
    if let Some(notice) = super::super::words::notice(s, layout, t) {
        let [top, right, bottom, left] = crate::safe_area(cx);
        let width = (scene.w - left - right - 32.).min(600.);
        let height = if s.word_sync.busy() {
            56.
        } else {
            (scene.h - top - bottom - 224.).clamp(56., 128.)
        };
        let y = top
            + if s.player.visualizer_controls {
                68.
            } else {
                12.
            };
        root = root.child(
            super::super::sync_prompt(notice, width, height)
                .absolute((scene.w - width + left - right) * 0.5, y),
        );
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

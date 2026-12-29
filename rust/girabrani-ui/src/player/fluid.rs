//! Cover deformation is a pure function of the playhead. While playing,
//! only the shader inputs need display-rate updates.
use super::{Layout, State, Status, Strings, art};
use crate::pages::tools;
use rune::{Cx, El, ElementShader, Live, Pixels, ShaderSpec, Tx, WakeKey, el};
use std::{cell::Cell, sync::LazyLock, time::Duration};

pub(super) fn toggle(s: &State, layout: Layout, strings: &Strings) -> El {
    const SHRINK: rune::Icon = rune::Icon {
        name: "shrink-artwork",
        view: 24.,
        body: r#"<path d="M4 9h5V4m6 0v5h5M4 15h5v5m6 0v-5h5" stroke="currentColor" fill="none" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#,
    };
    let (label, icon) = if s.player.fluid.expanded {
        (strings.back, &SHRINK)
    } else {
        (strings.full_screen, &super::video::EXPAND)
    };
    let button = el()
        .key("expand-fluid")
        .focusable(true)
        .press_on_return()
        .role("button")
        .label(label)
        .help(label)
        .on_press(|s: &mut State| s.player.fluid.expanded ^= true);
    layout.player_header_action(button, icon)
}

pub(super) fn compact(s: &State, layout: Layout, t: &Strings, width: f32, height: f32) -> El {
    use rune::{col, icon, row};
    const ART_SIZE: f32 = 48.;
    const INSET: f32 = 8.;
    let corners = layout
        .tokens()
        .dock
        .art_corners
        .map(|r| r.min(ART_SIZE / 2.));
    let (title, credit) = super::song_credit(
        &s.catalog.tracks()[s.selected].title,
        s.playback_credit(s.selected),
    );
    let (symbol, label) = if s.transport_playing() {
        (&crate::controls::PAUSE, t.pause)
    } else {
        (&crate::controls::PLAY, t.play)
    };
    let play = el()
        .key("fluid-play")
        .size(48., 48.)
        .center()
        .focusable(true)
        .press_on_return()
        .role("button")
        .label(label)
        .on_press(|s: &mut State| s.transport_press(None))
        .child(icon(symbol, 24.).color(layout.primary));
    let bar = row()
        .key("fluid-mini")
        .center_y()
        .self_center()
        .w((width - 32.).min(520.))
        .padding(INSET)
        .fill(
            layout
                .background
                .alpha(if layout.glass { 0.84 } else { 1. }),
        )
        .radius(corners[0] + INSET)
        .child(
            super::artwork(s, t, ART_SIZE)
                .key("fluid-thumbnail")
                .corners(corners),
        )
        .child(
            col()
                .ml(12.)
                .w(0.)
                .grow(1.)
                .min_w(0.)
                .gap(3.)
                .child(
                    Layout::player_text(title, 16. * layout.scale, 700., layout.primary).truncate(),
                )
                .child(
                    Layout::player_text(&credit, 13. * layout.scale, 480., layout.secondary)
                        .truncate(),
                ),
        )
        .child(super::current_favorite("favorite", s, layout, t))
        .child(play);
    col()
        .key("fluid-focus")
        .w_full()
        .min_h(height)
        .child(
            super::cover_gestures(el().w_full().grow(1.))
                .on_press(|s: &mut State| s.player.fluid.expanded = false),
        )
        .child(crate::look::entering(bar, [0., 16.]))
}

static SHADER: LazyLock<ShaderSpec> = LazyLock::new(|| ShaderSpec::new(include_str!("fluid.wgsl")));
const WAKE: WakeKey = WakeKey::new(4);

pub(crate) fn shader() -> ShaderSpec {
    SHADER.clone()
}

pub(crate) struct Motion {
    pub(crate) expanded: bool,
    pub(crate) active: Cell<bool>,
    sound: Live<[f32; 4]>,
    reveal: Live<f32>,
}

impl Default for Motion {
    fn default() -> Self {
        Self {
            expanded: false,
            active: Cell::new(false),
            sound: Live::new([0.; 4]),
            reveal: Live::new(0.),
        }
    }
}

fn sound(s: &State) -> [f32; 4] {
    let ms = s.player.preview.unwrap_or_else(|| s.player.elapsed());
    // Smooth over three source windows. Use normalized weights so loud passages
    // keep their dynamics, and derive the tail from source time even after a seek.
    let [bass, treble] = tools::dynamics(s, ms);
    let [previous_bass, previous_treble] = tools::dynamics(s, ms.saturating_sub(40));
    let [older_bass, older_treble] = tools::dynamics(s, ms.saturating_sub(80));
    [
        ms as f32 * 0.00062,
        bass * 0.5 + previous_bass * 0.35 + older_bass * 0.15,
        treble * 0.6 + previous_treble * 0.3 + older_treble * 0.1,
        f32::from(s.player.fluid.expanded),
    ]
}

pub(crate) fn poll(s: &State, now: f64, tx: &mut Tx) {
    if s.player.fluid.active.get() {
        s.player.fluid.sound.set(sound(s));
        tx.wake_at_key(WAKE, now + 1. / 60.);
    }
}

pub(crate) fn preview(cover: El, pixels: &Pixels) -> El {
    cover.shader(
        ElementShader::new(&*SHADER)
            .texture(pixels)
            .uniform_vec4([2.4, 0.55, 0.4, 0.])
            .uniform_vec2([1., 1.]),
    )
}

pub(super) fn field(s: &State, cx: &Cx<State>, extent: [f32; 2]) -> El {
    let motion = &s.player.fluid;
    let cover = art::player_image(s.cover_id(s.selected));
    let (w, h) = (cx.window_width(), cx.window_height());
    let base = el().key("fluid-art").absolute(0., 0.).size(w, h).inert();
    let bounds = [
        (extent[0] / w).clamp(0.1, 1.),
        (extent[1] / h).clamp(0.1, 1.),
    ];
    let enabled = s.lyric_effects(cx)
        && cx.renderer_kind().is_gpu()
        && !crate::navigation::software_renderer(cx);
    let ready = enabled && cx.is_shader_ready(&SHADER);
    let base = if ready {
        base.fill(rune::Color::BLACK)
    } else {
        // Rune paints the unshaded contents while compiling the pipeline.
        let [x, y] = if motion.expanded { [1., 1.] } else { bounds };
        let sleeve = el()
            .size(w * x, h * y)
            .clip_fade(
                0.,
                0.,
                if x < 1. { w * x * 0.25 } else { 0. },
                if y < 1. { h * y * 0.25 } else { 0. },
            )
            .child(
                el().w_full()
                    .h_full()
                    .pixels_fit(&cover, rune::SurfaceFit::Fill),
            );
        let base = base.child(sleeve);
        if !enabled || cx.shader_status(&SHADER) == rune::ShaderStatus::Failed {
            return base;
        }
        base
    };
    if ready
        && s.player.open
        && s.status == Status::Playing
        && s.player.preview.is_none()
        && cx.window_focused()
        && !crate::desktop::hides_player(s, cx)
    {
        motion.active.set(true);
        cx.wake_at_wall_time(cx.wall_time() + Duration::from_millis(16));
    }
    motion.sound.set(sound(s));
    motion.reveal.set(if motion.expanded { 1. } else { 0. });
    base.shader(
        ElementShader::new(&*SHADER)
            .texture(&cover)
            .live_vec4(&motion.sound)
            .uniform_vec2(bounds)
            .live_f32(
                motion
                    .reveal
                    .smooth_with(rune::Curve::tween(0.42, rune::Easing::EASE_OUT)),
            ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::PlayerView;
    use crate::tests::{album_runtime, tap};

    #[test]
    fn fluid_expansion_keeps_controls_and_returns_to_the_same_song() {
        for (width, height) in [(320., 640.), (390., 844.), (1360., 860.)] {
            let mut rt = album_runtime(width, height, 1.);
            rt.update(|s, tx| {
                s.sync_playback(1, Status::Paused, 8500);
                s.settings.choose_player_view(tx);
            });
            rt.frame(0.016);
            rt.update(|_, tx| tx.scroll_into_view_in("choice-list", "player-view-4"));
            for _ in 0..30 {
                rt.frame(0.016);
            }
            tap(&mut rt, "player-view-4");
            assert!(rt.state.settings.player_view == PlayerView::Fluid);
            tap(&mut rt, "expand");
            assert!(rt.find("seek").is_some());
            assert!(!rt.state.player.fluid.active.get());
            tap(&mut rt, "expand-fluid");
            for key in ["fluid-mini", "favorite", "fluid-play"] {
                let [x, y, w, h] = rt.presented(key).unwrap().0;
                assert!(
                    x >= 0. && y >= 0. && x + w <= width && y + h <= height,
                    "{key} at {x},{y} {w}x{h}"
                );
            }
            tap(&mut rt, "favorite");
            assert!(rt.state.favorites[1]);
            rt.update(|s, _| s.player.back());
            rt.frame(0.016);
            assert!(rt.find("seek").is_some());
            assert_eq!((rt.state.selected, rt.state.player.elapsed()), (1, 8500));
        }
    }

    #[test]
    fn fluid_clock_tracks_preview_pause_and_visibility() {
        let mut rt = album_runtime(390., 844., 1.);
        rt.set_system_reduced_motion(false);
        rt.set_shader_status(&SHADER, rune::ShaderStatus::Ready);
        rt.window_focus(true);
        rt.update(|s, _| {
            s.settings.player_view = PlayerView::Fluid;
            s.player.open = true;
            s.status = Status::Playing;
            s.player.position_ms = 8500;
        });
        let check = |rt: &mut rune::Runtime<State>, active| {
            rt.frame(0.016);
            assert_eq!(rt.state.player.fluid.active.get(), active);
        };
        check(&mut rt, true);
        let playing = rt.state.player.fluid.sound.get();
        rt.update(|s, _| s.player.preview = Some(17000));
        check(&mut rt, false);
        assert_eq!(rt.state.player.fluid.sound.get()[0], playing[0] * 2.);
        rt.update(|s, _| {
            s.player.preview = None;
            s.status = Status::Paused;
        });
        check(&mut rt, false);
        assert_eq!(rt.state.player.fluid.sound.get(), playing);
        rt.update(|s, _| s.status = Status::Playing);
        check(&mut rt, true);
        rt.update(|s, _| {
            s.player.fluid.expanded = true;
            s.sync_playback(2, Status::Paused, 0);
        });
        check(&mut rt, false);
        assert_eq!(rt.state.player.fluid.sound.get()[0], 0.);
        assert!(rt.find("fluid-mini").is_some());
        rt.update(|s, _| s.status = Status::Playing);
        check(&mut rt, true);
        rt.window_focus(false);
        check(&mut rt, false);
        rt.window_focus(true);
        rt.set_system_reduced_motion(true);
        check(&mut rt, false);
        rt.set_system_reduced_motion(false);
        rt.set_system_reduced_transparency(true);
        check(&mut rt, false);
        rt.set_system_reduced_transparency(false);
        rt.set_system_increased_contrast(true);
        check(&mut rt, false);
        rt.set_system_increased_contrast(false);
        rt.update(|s, _| s.settings.opaque = true);
        check(&mut rt, false);
        rt.update(|s, _| s.settings.opaque = false);
        rt.set_renderer_kind(rune::RendererKind::Cpu);
        check(&mut rt, false);
        rt.set_renderer_kind(rune::RendererKind::Gpu);
        rt.set_shader_status(&SHADER, rune::ShaderStatus::Failed);
        check(&mut rt, false);
        rt.set_shader_status(&SHADER, rune::ShaderStatus::Ready);
        check(&mut rt, true);
        rt.update(|s, _| s.player.open = false);
        check(&mut rt, false);
    }
}

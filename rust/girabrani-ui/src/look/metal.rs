//! One phase per window for all Liquid Metal surfaces.
use crate::State;
use rune::{Color, Cx, El, ElementShader, Live, Provided, ShaderSpec, Tx, WakeKey, el};
use std::{cell::Cell, sync::LazyLock, time::Duration};

static SHADER: LazyLock<ShaderSpec> = LazyLock::new(|| ShaderSpec::new(include_str!("metal.wgsl")));

pub(crate) fn shader() -> ShaderSpec {
    SHADER.clone()
}

const FRAME: f64 = 1.0 / 30.0;
const WAKE: WakeKey = WakeKey::new(1);

struct Phase(Live<f32>);

pub(crate) struct Motion {
    phase: Provided<Phase>,
    enabled: Cell<bool>,
    held_until: Cell<f64>,
    last: Cell<Option<f64>>,
}

impl Default for Motion {
    fn default() -> Self {
        Self {
            phase: Provided::new(Phase(Live::new(0.))),
            enabled: Cell::default(),
            held_until: Cell::default(),
            last: Cell::default(),
        }
    }
}

impl Motion {
    pub(crate) fn provide(&self, s: &State, cx: &mut Cx<State>) -> El {
        let visible = (s.style.offers_finish() && s.settings.metal || s.settings.previews_metal())
            && !s.benchmark
            && !s.catalog.tracks().is_empty()
            && !crate::navigation::software_renderer(cx);
        if visible {
            cx.provide(&self.phase, |cx| crate::content(s, cx))
        } else {
            self.enabled.set(false);
            self.last.set(None);
            crate::content(s, cx)
        }
    }

    pub(crate) fn update(&self, cx: &Cx<State>, visible: bool) {
        let enabled = visible
            && cx.provided::<Phase>().is_some()
            && cx.window_focused()
            && cx.is_shader_ready(&SHADER);
        if self.enabled.replace(enabled) != enabled {
            self.last.set(None);
            if enabled {
                // Start poll once. Subsequent frames update only the Live uniform.
                cx.wake_at_wall_time(cx.wall_time() + Duration::from_millis(1));
            }
        }
    }

    pub(crate) fn observe_scroll(rt: &rune::Runtime<State>) {
        let motion = &rt.state.metal_motion;
        if motion.enabled.get() && rt.core().scrolling() {
            motion.held_until.set(rt.clock() + 1.2);
            motion.last.set(None);
        }
    }

    pub(crate) fn poll(s: &mut State, now: f64, tx: &mut Tx) -> bool {
        let motion = &s.metal_motion;
        if !motion.enabled.get() {
            return false;
        }
        if now < motion.held_until.get() {
            tx.wake_at_key(WAKE, motion.held_until.get());
            return false;
        }
        let mut last = motion.last.get().unwrap_or(now);
        let elapsed = now - last;
        if elapsed >= FRAME - 0.001 {
            let phase = &motion.phase.0;
            phase.set((phase.get() + elapsed.min(0.1) as f32 * 0.32) % std::f32::consts::TAU);
            last = now;
        }
        motion.last.set(Some(last));
        tx.wake_at_key(WAKE, last + FRAME);
        false
    }
}

pub(crate) fn rim(surface: El, radius: f32) -> El {
    // Isolate just the border so backdrop blur, text and the dock lens stay native.
    // Rune paints this gradient unshaded on CPU or while compiling the pipeline.
    let rim = el()
        .pin(Some(0.), Some(0.), Some(0.), Some(0.))
        .inert()
        .radius(radius)
        .transition(rune::Transition::none())
        .border_linear_gradient(
            1.65,
            1.95,
            [
                (0., Color::srgb(0x686b72)),
                (0.25, Color::srgb(0xf5f6fa)),
                (0.5, Color::srgb(0x767980)),
                (0.75, Color::srgb(0xe5e7ee)),
                (1., Color::srgb(0x656971)),
            ],
        );
    let rim = if let Some(phase) = rune::provided::<Phase>() {
        rim.shader(
            ElementShader::new(&*SHADER)
                .uniform_f32(radius)
                .live_f32(&phase.0),
        )
    } else {
        rim
    };
    surface.child(rim)
}

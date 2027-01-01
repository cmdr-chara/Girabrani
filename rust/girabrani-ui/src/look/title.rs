//! One clock for the visible collection heading. Only a shader uniform changes per frame.
use crate::{Layout, State};
use rune::{Cx, El, ElementShader, Live, ShaderSpec, Tx, WakeKey, el};
use std::{cell::Cell, sync::LazyLock};

static SHADER: LazyLock<ShaderSpec> = LazyLock::new(|| ShaderSpec::new(include_str!("title.wgsl")));
const WAKE: WakeKey = WakeKey::new(5);
const FRAME: f64 = 1. / 30.;

#[cfg(test)]
pub(crate) fn shader() -> ShaderSpec {
    SHADER.clone()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Effect {
    #[default]
    Still,
    Glow,
    Sheen,
    Write,
}

impl Effect {
    pub(crate) const ALL: [Self; 4] = [Self::Still, Self::Glow, Self::Sheen, Self::Write];

    /// The light travels once, then rests between passes. Writing finishes fully visible.
    fn phase(self, elapsed: f64) -> (f32, Option<f64>) {
        match self {
            Self::Still => (1., None),
            Self::Glow => ((elapsed % 3.6 / 3.6) as f32, Some(FRAME)),
            Self::Sheen => {
                let t = elapsed % 4.8;
                if t >= 2.4 {
                    (1., Some(4.8 - t))
                } else {
                    ((t / 2.4) as f32, Some(FRAME))
                }
            }
            Self::Write => (
                (elapsed / 1.35).min(1.) as f32,
                (elapsed < 1.35).then_some(FRAME),
            ),
        }
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part {
    #[default]
    Title,
    Credit,
}

#[derive(Default)]
pub(crate) struct Motion {
    ready: Cell<bool>,
    title: Channel,
    credit: Channel,
}

struct Channel {
    phase: Live<f32>,
    active: Option<Run>,
}

struct Run {
    key: String,
    effect: Effect,
    start: f64,
    next: f64,
}

impl Default for Channel {
    fn default() -> Self {
        Self {
            phase: Live::new(0.),
            active: None,
        }
    }
}

impl Motion {
    fn channel(&mut self, part: Part) -> &mut Channel {
        match part {
            Part::Title => &mut self.title,
            Part::Credit => &mut self.credit,
        }
    }

    #[cfg(test)]
    pub(crate) fn running(&self, part: Part) -> bool {
        match part {
            Part::Title => self.title.active.is_some(),
            Part::Credit => self.credit.active.is_some(),
        }
    }

    pub(crate) fn update(&self, cx: &Cx<State>) {
        self.ready.set(
            !cx.is_reduced_motion()
                && cx.window_focused()
                && !crate::navigation::software_renderer(cx)
                && match cx.shader_status(&SHADER) {
                    rune::ShaderStatus::Ready => true,
                    // Attaching the shader starts compilation on its first appearance.
                    rune::ShaderStatus::Pending => cx.renderer_kind().is_gpu(),
                    rune::ShaderStatus::Failed => false,
                },
        );
    }

    fn stop(&mut self, part: Part, key: &str) {
        let channel = self.channel(part);
        if channel.active.as_ref().is_some_and(|run| run.key == key) {
            channel.active = None;
        }
    }

    pub(crate) fn replay(&mut self, part: Part, tx: &mut Tx) {
        if let Some(run) = &mut self.channel(part).active {
            run.start = tx.clock();
            run.next = run.start;
            self.poll(tx.clock(), tx);
        }
    }

    pub(crate) fn poll(&mut self, now: f64, tx: &mut Tx) {
        if !self.ready.get() {
            return;
        }
        let mut next = f64::INFINITY;
        for channel in [&mut self.title, &mut self.credit] {
            let Some(run) = &mut channel.active else {
                continue;
            };
            if now + 0.001 >= run.next {
                let (phase, delay) = run.effect.phase((now - run.start).max(0.));
                if channel.phase.get() != phase {
                    channel.phase.set(phase);
                }
                run.next = now + delay.unwrap_or(f64::INFINITY);
            }
            next = next.min(run.next);
        }
        if next.is_finite() {
            tx.wake_at_key(WAKE, next);
        }
    }

    pub(super) fn apply(
        &self,
        content: El,
        l: Layout,
        title: &super::Heading,
        part: Part,
        ratio: f32,
    ) -> El {
        let (effect, channel) = match part {
            Part::Title => (title.effect, &self.title),
            Part::Credit => (title.credit_effect, &self.credit),
        };
        if effect == Effect::Still || l.reduced_motion || !self.ready.get() {
            return content;
        }
        let key = format!("{part:?}-{effect:?}-{}", title.name);
        let visible_key = key.clone();
        let shader = ElementShader::new(&*SHADER)
            .uniform_color(l.accent)
            .uniform_f32(effect as u8 as f32)
            .live_f32(&channel.phase)
            .uniform_f32(f32::from(l.dark))
            .uniform_f32(ratio)
            .uniform_f32(f32::from(title.centered));
        // Keep the outer title's page key stable when switching effects in the editor.
        el().w_full().child(
            content
                .key(&key)
                .shader(shader)
                .on_visible(move |s: &mut State, visible, tx| {
                    let motion = &mut s.title_motion;
                    if visible {
                        motion.channel(part).active = Some(Run {
                            key: visible_key.clone(),
                            effect,
                            start: tx.clock(),
                            next: tx.clock(),
                        });
                        motion.poll(tx.clock(), tx);
                    } else {
                        motion.stop(part, &visible_key);
                    }
                })
                .on_unmount(move |s: &mut State, _| s.title_motion.stop(part, &key)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writing_finishes_and_sheen_sleeps_between_passes() {
        assert_eq!(Effect::Write.phase(0.), (0., Some(FRAME)));
        assert_eq!(Effect::Write.phase(0.675).0, 0.5);
        assert_eq!(Effect::Write.phase(1.35), (1., None));
        assert_eq!(Effect::Write.phase(20.), (1., None));
        assert_eq!(Effect::Sheen.phase(2.4), (1., Some(2.4)));
        assert_eq!(Effect::Sheen.phase(4.8), Effect::Sheen.phase(0.));
        assert_eq!(Effect::Glow.phase(3.6), Effect::Glow.phase(0.));
    }
}

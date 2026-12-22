use super::{Player, State};
use rune::{Cx, Drag, El, Phase, Spring, Tween, Tx, el};
use std::{
    cell::Cell,
    time::{Duration, Instant},
};

const SETTLE: Spring = Spring::new(0.46, 0.);

// Use the same reversible curve for both ends of the artwork handoff.
pub(crate) fn reveal(progress: f32, start: f32, end: f32) -> f32 {
    let t = ((progress - start) / (end - start)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

pub(crate) fn lift(progress: f32) -> f32 {
    reveal(progress, 0., 0.20)
}

#[derive(Default)]
pub(super) enum Motion {
    #[default]
    Rest,
    Held(f32),
    Settling {
        clock: Cell<Option<(Instant, f32)>>,
        from: f32,
        velocity: f32,
        frames: Tween<f32>,
    },
}

/// The spring is at rest well before this.
const FRAMES: Duration = Duration::from_secs(2);

impl Player {
    fn position(&self) -> f32 {
        let target = if self.open { 1.0 } else { 0.0 };
        match &self.motion {
            Motion::Rest => target,
            Motion::Held(progress) => *progress,
            Motion::Settling {
                clock,
                from,
                velocity,
                ..
            } => {
                // A slow first layout must not consume half the spring before
                // the next frame. Keep normal refresh intervals in real time.
                let now = Instant::now();
                let Some((last, elapsed)) = clock.get() else {
                    return target;
                };
                let elapsed = elapsed + (now - last).as_secs_f32().min(1. / 30.);
                let (value, _) = SETTLE.sample(*from, *velocity, target, elapsed);
                if (target - value).abs() < 0.0005 {
                    clock.set(None);
                    target
                } else {
                    clock.set(Some((now, elapsed)));
                    value.clamp(0.0, 1.0)
                }
            }
        }
    }

    pub(crate) fn progress(&self, cx: &Cx<State>, reduced: bool) -> f32 {
        let target = if self.open { 1.0 } else { 0.0 };
        if reduced {
            if let Motion::Settling { clock, .. } = &self.motion {
                clock.set(None);
            }
            return target;
        }
        let progress = self.position();
        if matches!(self.motion, Motion::Settling { .. }) && progress != target {
            // Due already: rebuild on every frame the display draws, at any refresh rate.
            cx.wake_at_wall_time(cx.wall_time());
        }
        progress
    }

    /// Keeps the display drawing while the sheet settles. A wake alone runs at 60 Hz where
    /// no display link paces the window.
    pub(crate) fn frame_driver(&self, progress: f32) -> Option<El> {
        let target = if self.open { 1.0 } else { 0.0 };
        match &self.motion {
            Motion::Settling { frames, .. } if progress != target => Some(
                el().key("sheet-frames")
                    .absolute(0., 0.)
                    .size(1., 1.)
                    .inert()
                    .live_opacity(frames),
            ),
            _ => None,
        }
    }

    pub(super) fn settle(&mut self, open: bool, velocity: f32) {
        let from = self.position();
        // For critical damping, a faster release than omega * distance crosses
        // the endpoint. Taper the speed near each edge instead of hitting a clamp.
        let omega = std::f32::consts::TAU / SETTLE.duration;
        self.motion = Motion::Settling {
            clock: Cell::new(Some((Instant::now(), 0.))),
            from,
            velocity: velocity.clamp(-omega * from, omega * (1. - from)),
            frames: Tween::linear(0., 1., FRAMES),
        };
        self.open = open;
    }

    pub(crate) fn expand(&mut self) {
        self.reset_panel();
        self.settle(true, 0.0);
    }

    // Keep the original modal and its pointer capture until release. In particular,
    // mounting a modal over the mini-player mid-drag would cancel its gesture.
    pub(crate) fn drag(&mut self, drag: &mut Drag, travel: f32, tx: &mut Tx) {
        if drag.phase == Phase::Down {
            drag.data = self.position();
            if !self.open && drag.data == 0. {
                self.reset_panel();
            }
            self.motion = Motion::Held(drag.data);
            return;
        }
        let progress = (drag.data - drag.dy / travel).clamp(0.0, 1.0);
        self.motion = Motion::Held(progress);
        tx.instant();
        if drag.phase != Phase::Up {
            return;
        }

        let velocity = -drag.velocity()[1];
        let open = if drag.cancelled() {
            self.open
        } else if velocity.abs() > 650.0 && drag.dy.abs() > 16.0 {
            velocity > 0.0
        } else if self.open {
            progress > 0.65
        } else {
            progress >= 0.35
        };
        if open && !self.open {
            tx.blur();
        }
        if !open {
            self.preview = None;
        }
        let speed = if drag.cancelled() {
            0.0
        } else {
            (velocity / travel).clamp(-4.0, 4.0)
        };
        self.settle(open, speed);
    }
}

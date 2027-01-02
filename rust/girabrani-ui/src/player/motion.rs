use super::{Player, State};
use rune::{Cx, Drag, El, Phase, Spring, Tween, Tx, el};
use std::{
    cell::Cell,
    time::{Duration, Instant},
};

// Preserve drag velocity and use the same response in both directions.
const SHEET: Spring = Spring::new(0.18, 0.);

// Use the same reversible curve for both ends of the artwork handoff.
pub(crate) fn reveal(progress: f32, start: f32, end: f32) -> f32 {
    let t = ((progress - start) / (end - start)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

pub(crate) const LIFT_END: f32 = 0.20;

pub(crate) fn lift(progress: f32) -> f32 {
    reveal(progress, 0., LIFT_END)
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
    // Gestures and reversals start at the last rendered pose. Only the display
    // advances the clock, so a late input event cannot move the sheet by itself.
    fn pose(&self, frame: Option<Instant>) -> (f32, f32) {
        let target = if self.open { 1.0 } else { 0.0 };
        match &self.motion {
            Motion::Rest => (target, 0.),
            Motion::Held(progress) => (*progress, 0.),
            Motion::Settling {
                clock,
                from,
                velocity,
                ..
            } => {
                // A slow first layout must not consume half the spring before
                // the next frame. Keep normal refresh intervals in real time.
                let Some((last, elapsed)) = clock.get() else {
                    return (target, 0.);
                };
                let now = frame.unwrap_or(last);
                let elapsed = elapsed + (now - last).as_secs_f32().min(1. / 30.);
                let (value, speed) = SHEET.sample(*from, *velocity, target, elapsed);
                if (target - value).abs() < 0.0005 {
                    clock.set(None);
                    (target, 0.)
                } else {
                    clock.set(Some((now, elapsed)));
                    (value.clamp(0.0, 1.0), speed)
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
        let frame = match &self.motion {
            Motion::Settling { clock, .. } if clock.get().is_some() => Some(Instant::now()),
            _ => None,
        };
        let progress = self.pose(frame).0;
        if frame.is_some() && progress != target {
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
            // Share the display clock with the visualizer and active lyric animations.
            // Keep the driver below the sheet and out of its layout and hit testing.
            _ if self.scene_moving.get() => Some(
                el().key("lyrics-clock")
                    .absolute(0., 0.)
                    .size(1., 1.)
                    .inert()
                    .looping(rune::LoopSpec::rotation(4.)),
            ),
            _ => None,
        }
    }

    pub(super) fn close(&mut self) {
        self.fluid.expanded = false;
        self.visualizer = None;
        self.preview = None;
        let (from, velocity) = self.pose(None);
        self.release(false, from, velocity);
    }

    fn release(&mut self, open: bool, from: f32, velocity: f32) {
        if !open {
            self.finder = None;
        }
        // For critical damping, a faster release than omega * distance crosses
        // the endpoint. Taper the speed near each edge instead of hitting a clamp.
        let omega = SHEET.omega();
        self.motion = Motion::Settling {
            clock: Cell::new(Some((Instant::now(), 0.))),
            from,
            velocity: velocity.clamp(-omega * from, omega * (1. - from)),
            frames: Tween::linear(0., 1., FRAMES),
        };
        self.open = open;
    }

    pub(crate) fn expand(&mut self) {
        // Reverse a descent with its visible panel still in place.
        let (from, velocity) = self.pose(None);
        if self.open || from == 0. {
            self.reset_panel();
        }
        self.release(true, from, velocity);
    }

    // Keep the original modal and its pointer capture until release. In particular,
    // mounting a modal over the mini-player mid-drag would cancel its gesture.
    pub(crate) fn drag(&mut self, drag: &mut Drag, travel: f32, tx: &mut Tx) {
        if drag.phase == Phase::Down {
            drag.data = self.pose(None).0;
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
        self.release(open, progress, speed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::Panel;

    #[test]
    fn handoff_is_bounded_monotone_and_reversible() {
        for (start, end) in [
            (0., 0.055),
            (0., 0.2),
            (0.2, 0.41),
            (0.2, 0.58),
            (0.95, 0.999),
        ] {
            let mut previous = 0.;
            for tick in -1..=1001 {
                let progress = tick as f32 / 1000.;
                let alpha = reveal(progress, start, end);
                assert!((previous..=1.).contains(&alpha));
                let reverse = reveal(start + end - progress, start, end);
                assert!((alpha + reverse - 1.).abs() < 1e-6);
                previous = alpha;
            }
        }
    }

    #[test]
    fn reversing_a_dismissal_keeps_the_panel_and_its_momentum() {
        let mut player = Player {
            open: true,
            panel: Panel::Lyrics,
            ..Player::default()
        };
        player.close();
        let start = Instant::now();
        for frame in 1..=6 {
            player.pose(Some(start + Duration::from_millis(frame * 16)));
        }
        let (position, velocity) = player.pose(None);
        assert!(position > 0. && position < 1. && velocity < 0.);
        player.expand();
        assert!(player.panel == Panel::Lyrics);
        let (resumed, speed) = player.pose(None);
        assert!((resumed - position).abs() < 0.0001);
        assert!((speed - velocity).abs() < 0.0001);

        let settle = |player: &Player, target| {
            let start = Instant::now();
            for frame in 1..=90 {
                player.pose(Some(start + Duration::from_secs_f64(frame as f64 / 120.)));
            }
            assert_eq!(player.pose(None), (target, 0.));
        };
        settle(&player, 1.);
        player.close();
        settle(&player, 0.);
        player.expand();
        assert!(player.panel == Panel::Cover);
    }
}

//! The white thumbs of switches and sliders. In Liquid glass a held one becomes a larger lens.
use super::{Layout, State, Style};
use rune::{Color, El, Spring, el};
use std::hash::{DefaultHasher, Hash, Hasher};

const GROW: Spring = Spring::new(0.26, 0.12);
/// How HyperOS controls give way under the finger and bounce back.
pub(super) const SOFT: Spring = Spring::new(0.32, 0.28);

fn id(key: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    key.hash(&mut hasher);
    hasher.finish()
}

/// Only the glass moves. The icon and hit box stay anchored to the row.
#[derive(Clone, Copy)]
pub(super) struct ButtonLens {
    key: u64,
    tab: bool,
    start: f64,
    released: Option<f64>,
    time: f64,
}

impl ButtonLens {
    const DOWN: Spring = Spring::new(0.24, 0.24);
    const UP: Spring = Spring::new(0.32, 0.36);

    pub(super) fn shape(self) -> (u64, f32, f32) {
        let end = self.released.unwrap_or(self.time).min(self.time);
        let (down, up) = if self.tab {
            let spring = crate::navigation::DockLens::lift();
            (spring, spring)
        } else {
            (Self::DOWN, Self::UP)
        };
        let (mut lift, mut speed) = down.sample(0., 0., 1., (end - self.start) as f32);
        if self.time > end {
            (lift, speed) = up.sample(lift, speed, 0., (self.time - end) as f32);
        }
        // The leading edge flattens on impact, then springs back through round.
        let flex = speed / (speed * speed + 64.).sqrt();
        (self.key, lift.clamp(0., 1.12), flex)
    }

    pub(super) fn poll(s: &mut State, tx: &mut rune::Tx) -> bool {
        let Some(lens) = &mut s.button_lens else {
            return false;
        };
        let now = tx.clock();
        if let Some(end) = lens.released {
            if now >= end + 0.32 {
                s.button_lens = None;
                return true;
            }
        } else if lens.time >= lens.start + 0.24 {
            return false;
        }
        lens.time = now;
        tx.wake_at(now);
        true
    }
}

impl Layout {
    pub fn press_lens(self, button: El) -> El {
        self.press_lens_in(button, || el().w_full().h_full())
    }

    pub fn press_lens_in(self, button: El, bounds: impl FnOnce() -> El) -> El {
        if !self.inline_buttons() {
            return button;
        }
        let Some(key) = button.key.as_deref() else {
            return button;
        };
        let key = id(key);
        let button = self.track_lens(button, key, false);
        if !self.reduced_motion
            && let Some((owner, lift, flex)) = self.button_lens
            && owner == key
            && lift > 0.01
        {
            let face = bounds()
                .key("press-glass")
                .absolute(0., 0.)
                .paint_order(-1)
                .inert();
            let dark = self.primary.luminance() > 0.4;
            let lens = crate::lens::bubble(face, dark, 0., lift, flex);
            return button.child(lens);
        }
        button
    }

    pub(crate) fn rail_lift(self, key: &str) -> f32 {
        match self.button_lens {
            Some((owner, lift, _)) if !self.reduced_motion && owner == id(key) => lift,
            _ => 0.,
        }
    }

    pub(crate) fn rail_lens(self, button: El, key: &str, lift: f32) -> El {
        if !self.inline_buttons() {
            return button;
        }
        let button = self.track_lens(button, id(key), true);
        if lift > 0.01 {
            // The rail stays fixed. Apply both dock transforms to the glass alone.
            let scale = crate::lens::TAB_LENS_SCALE * crate::lens::TAB_SHELL_SCALE;
            let overlay = el()
                .key("rail-lens")
                .absolute(0., 0.)
                .w_full()
                .h_full()
                .scale(1. + (scale - 1.) * lift)
                .scale_motion(Spring::NONE)
                .paint_order(1)
                .inert();
            return button.child(crate::lens::tab_lens(overlay, self.dark, self.accent));
        }
        button
    }

    fn track_lens(self, button: El, key: u64, tab: bool) -> El {
        let button = button.press_scale(1.);
        if self.reduced_motion {
            return button.press_fill(self.primary.alpha(0.12));
        }
        button
            .press_fill(Color::TRANSPARENT)
            .on_pressing_change(move |s: &mut State, down, tx| {
                let now = tx.clock();
                if down {
                    s.button_lens = Some(ButtonLens {
                        key,
                        tab,
                        start: now,
                        time: now,
                        released: None,
                    });
                } else if let Some(lens) = &mut s.button_lens
                    && lens.key == key
                {
                    // Even a tap between frames has time to lift the surface.
                    lens.released = Some(now.max(lens.start + 0.065));
                }
                tx.wake_at(now);
            })
    }

    fn header_glass(self) -> bool {
        self.glass || (self.metal && self.player_blur > 0.)
    }

    pub(crate) fn header_capsule(
        self,
        face: El,
        dark: bool,
        count: usize,
        pressed: (f32, f32),
    ) -> El {
        if self.header_glass() {
            return crate::lens::joined(face, dark, count, pressed);
        }
        let base = self
            .background
            .mix(if dark { Color::BLACK } else { Color::WHITE }, 0.55);
        let ink = if dark { Color::WHITE } else { Color::BLACK };
        face.gradient(base.mix(ink, 0.12), base.mix(ink, 0.045))
            .border_gradient(1., Color::WHITE.alpha(0.42), ink.alpha(0.12))
    }

    pub(crate) fn lyric_buttons(self, buttons: Vec<(El, El)>, available: f32) -> El {
        let count = buttons.len();
        let width = 48. * count as f32;
        let fit = |bar: El| {
            if width > available {
                rune::row().w(available.max(48.)).scroll_x().child(bar)
            } else {
                bar
            }
        };
        let mut bar = rune::row();
        if self.style != Style::Liquid {
            let gaps = count.saturating_sub(1).max(1) as f32;
            bar = bar.gap(((available - width) / gaps).clamp(0., 6.));
            for (button, mark) in buttons {
                bar = bar.child(self.player_header_face(button, mark));
            }
            return fit(bar);
        }
        let mut pressed = (0., 0.);
        for (index, (button, mark)) in buttons.into_iter().enumerate() {
            let key = id(button.key.as_deref().expect("keyed lyric action"));
            if !self.reduced_motion
                && let Some((owner, lift, _)) = self.button_lens
                && owner == key
            {
                pressed = (index as f32, lift);
            }
            let target = button
                .size(48., 48.)
                .center()
                .radius(24.)
                .hover_fill(self.primary.alpha(0.07));
            let target = if self.header_glass() {
                self.track_lens(target, key, false)
            } else {
                target.press_fill(self.primary.alpha(0.16))
            };
            bar = bar.child(target.child(mark));
        }
        let dark = self.primary.luminance() > 0.4;
        let face = el()
            .key("lyric-glass")
            .radius(24.)
            .absolute(0., 0.)
            .size(width, 48.)
            .paint_order(-1)
            .inert();
        fit(bar.child(self.header_capsule(face, dark, count, pressed)))
    }

    /// Whether held thumbs turn into glass.
    fn lenses(self) -> bool {
        self.glass || self.tonal
    }

    /// Lets the thumb inside `control` know when it is held. `key` is the control's own key.
    pub fn holds_knob(self, control: El, key: &str) -> El {
        if !self.lenses() && self.style != Style::Miuix {
            return control;
        }
        let id = id(key);
        // The lens answers the finger, so its row stays still. Other rows are cards that
        // would lose their own fill.
        let control = if !self.glass {
            control
        } else {
            control.press_fill(Color::TRANSPARENT)
        };
        control.on_pressing_change(move |s: &mut State, pressing, _| {
            s.pressed_knob = pressing.then_some(id);
        })
    }

    pub fn held(self, key: &str) -> bool {
        self.pressed_knob == Some(id(key))
    }

    /// A thumb of `size` that grows into a lens of `lens` while the control named `key` is held.
    /// `face` is what the resting thumb looks like.
    pub fn knob(self, key: &str, size: [f32; 2], lens: [f32; 2], slider: bool, face: El) -> El {
        let [w, h] = size;
        let held = self.lenses() && !self.inline_glass && self.held(key);
        // Without refraction, swell the existing thumb instead.
        let swollen = (self.style == Style::Miuix || self.inline_glass) && self.held(key);
        let face = face
            .size(w, h)
            .absolute(0., 0.)
            .opacity(if held { 0. } else { 1. })
            // The white comes back at once, so a quick tap never leaves a hole in the track.
            .opacity_motion(rune::Curve::tween(
                if held { 0.16 } else { 0.05 },
                rune::Easing::EASE_OUT,
            ));
        // A key keeps the face the same element while the lens comes and goes below it.
        let face = face
            .key(format!("{key}-knob"))
            .scale(if held {
                lens[0] / w
            } else if swollen {
                1.12
            } else {
                1.
            })
            .scale_motion(if self.style == Style::Miuix {
                SOFT
            } else {
                GROW
            });
        let mut knob = el().size(w, h).inert();
        if held {
            // No transition here: it would isolate the lens from the page it bends.
            let glass = el()
                .size(lens[0], lens[1])
                .radius(lens[0].min(lens[1]) / 2.)
                .absolute((w - lens[0]) / 2., (h - lens[1]) / 2.);
            let pair = if self.phone_optics() { 0. } else { 2. };
            let profile = pair + f32::from(u8::from(slider));
            knob = knob.child(crate::lens::bubble(glass, self.dark, profile, 0., 0.));
        }
        knob.child(face)
    }

    pub(super) fn phone_optics(self) -> bool {
        crate::optics::PHONE || (self.style == Style::Liquid && self.inline_controls)
    }

    /// How much a glass button `side` points wide grows while pressed: as much as on iOS and
    /// macOS 27.3, where small and wide ones gain the same width.
    pub fn glass_press(self, side: f32) -> f32 {
        let gain = if self.phone_optics() { 16.7 } else { 3. };
        (side + gain) / side
    }

    pub fn white_knob(self, key: &str, size: [f32; 2], lens: [f32; 2], slider: bool) -> El {
        let face = el()
            .radius(size[0].min(size[1]) / 2.)
            .fill(Color::WHITE)
            .shadow(1., 6., Color::BLACK.alpha(0.12));
        self.knob(key, size, lens, slider, face)
    }
}

/// Shrinks an element while it is pressed.
pub(super) trait Press {
    /// `scale` is for Liquid and Material. HyperOS gives everything one scale and one spring.
    fn pressed(self, layout: Layout, scale: f32) -> Self;
}

impl Press for El {
    fn pressed(self, layout: Layout, scale: f32) -> Self {
        if layout.style == Style::Miuix {
            self.press_scale(0.95)
                .press_motion(Spring::new(0.18, 0.), SOFT)
        } else {
            self.press_scale(scale)
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{State, Style, lens, view};
    use rune::TouchPhase;

    #[test]
    fn held_switch_becomes_a_lens_where_there_is_glass() {
        for (style, opaque, bubbles) in [
            (Style::Liquid, false, 1),
            (Style::Liquid, true, 0),
            (Style::Material, false, 1),
            (Style::Material, true, 0),
            (Style::Miuix, false, 0),
        ] {
            let mut state = State {
                style,
                library_ready: true,
                ..State::default()
            };
            // High blur renders a separate lens even on the inline path.
            state.restore(&[("blur".into(), rune::rune_json::Value::Int(3))].into());
            state.settings.opaque = opaque;
            crate::settings::Settings::appearance_scene(&mut state, style);
            let mut rt = rune::Runtime::new(state, view, (430., 1600.), rune::Env::default());
            let count = |rt: &rune::Runtime<State>| {
                rt.effect_slots()
                    .filter(|slot| slot.mark == lens::BUBBLE)
                    .count()
            };
            for _ in 0..60 {
                rt.frame(0.016);
            }
            assert_eq!(count(&rt), 0);
            let before = rt.state.settings.reduce_dock_motion;
            let (x, y) = rt.find("dock-motion").unwrap();
            rt.touch(1, TouchPhase::Started, x, y, 0.);
            rt.frame(0.016);
            assert_eq!(count(&rt), bubbles);
            assert_eq!(rt.state.pressed_knob.is_some(), !opaque);
            rt.touch(1, TouchPhase::Ended, x, y, 0.1);
            for _ in 0..60 {
                rt.frame(0.016);
            }
            assert_eq!(count(&rt), 0);
            assert_ne!(rt.state.settings.reduce_dock_motion, before);

            let after = rt.state.settings.reduce_dock_motion;
            rt.touch(2, TouchPhase::Started, x, y, 2.);
            rt.frame(0.016);
            rt.touch(2, TouchPhase::Cancelled, x, y, 2.1);
            for _ in 0..60 {
                rt.frame(0.016);
            }
            assert_eq!(count(&rt), 0);
            assert_eq!(rt.state.settings.reduce_dock_motion, after);
        }
    }
}

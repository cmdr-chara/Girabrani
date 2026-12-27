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

impl Layout {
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
            knob = knob.child(crate::lens::bubble(glass, self.dark, slider));
        }
        knob.child(face)
    }

    /// How much a glass button `side` points wide grows while pressed: as much as on iOS and
    /// macOS 27.3, where small and wide ones gain the same width.
    pub fn glass_press(self, side: f32) -> f32 {
        let gain = if crate::optics::PHONE { 16.7 } else { 3. };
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

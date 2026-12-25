//! The white thumbs of switches and sliders. In Liquid glass a held one becomes a larger lens.
use super::{Layout, State};
use rune::{Color, El, Spring, el};
use std::hash::{DefaultHasher, Hash, Hasher};

const GROW: Spring = Spring::new(0.26, 0.12);

fn id(key: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    key.hash(&mut hasher);
    hasher.finish()
}

impl Layout {
    /// Lets the thumb inside `control` know when it is held. `key` is the control's own key.
    pub fn holds_knob(self, control: El, key: &str) -> El {
        if !self.glass {
            return control;
        }
        let id = id(key);
        // The lens answers the finger, so its row stays still.
        control.press_fill(Color::TRANSPARENT).on_pressing_change(
            move |s: &mut State, pressing, _| {
                s.pressed_knob = pressing.then_some(id);
            },
        )
    }

    /// A thumb of `size` that grows into a lens of `lens` while the control named `key` is held.
    /// `face` is what the resting thumb looks like.
    pub fn knob(self, key: &str, size: [f32; 2], lens: [f32; 2], slider: bool, face: El) -> El {
        let [w, h] = size;
        let held = self.glass && self.pressed_knob == Some(id(key));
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
            .scale(if held { lens[0] / w } else { 1. })
            .scale_motion(GROW);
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

#[cfg(test)]
mod tests {
    use crate::{State, Style, lens, view};
    use rune::TouchPhase;

    #[test]
    fn held_switch_becomes_a_lens_only_in_liquid_glass() {
        for (style, opaque, bubbles) in [
            (Style::Liquid, false, 1),
            (Style::Liquid, true, 0),
            (Style::Material, false, 0),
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

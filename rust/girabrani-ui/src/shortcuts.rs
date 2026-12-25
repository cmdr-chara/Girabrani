use crate::{State, navigation::Tab, settings};
use girabrani_core::Step;
use rune::{Key, KeyEvent, Mods, Tx};

const SEEK_MS: u32 = 5_000;

/// Hears keys before the focused control does.
pub(super) fn capture(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    if s.welcome.is_some() || s.held.is_open() {
        return false;
    }
    let first = !tx.key_repeat();
    let plain = event.mods == Mods::default();
    let command = event.mods.cmd && !event.mods.shift && !event.mods.alt;
    match &event.key {
        // A click also leaves focus on the button, which would take the next Space.
        // Only focus moved from the keyboard keeps it.
        Key::Text(text) if text == " " && plain => {
            if tx.text_focused() || tx.focus_visible() || s.catalog.tracks().is_empty() {
                return false;
            }
            if first {
                s.request(s.selected, !s.status.active());
            }
        }
        Key::Left | Key::Right if command => {
            if tx.text_focused() || s.catalog.tracks().is_empty() {
                return false;
            }
            if first {
                s.press_skip(if event.key == Key::Left {
                    Step::Previous
                } else {
                    Step::Next
                });
            }
        }
        _ if command && event.is_command('f') => {
            if first {
                s.player.open = false;
                Tab::Search.select(s, tx);
            }
        }
        _ if command && event.is_command(',') => {
            if first && !s.settings.open {
                s.player.open = false;
                settings::show_overview(s, tx);
            }
        }
        _ => return false,
    }
    true
}

/// Hears what the focused control passed on, so sliders keep their arrows.
pub(super) fn fallback(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    if event.mods != Mods::default()
        || tx.text_focused()
        || s.welcome.is_some()
        || s.held.is_open()
        || s.catalog.tracks().is_empty()
    {
        return false;
    }
    let now = s.player.elapsed();
    s.seek(match event.key {
        Key::Left => now.saturating_sub(SEEK_MS),
        Key::Right => now.saturating_add(SEEK_MS),
        _ => return false,
    });
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{album_runtime, tap};
    use girabrani_platform::{Output, Status};
    use std::sync::{Arc, Mutex};

    fn runtime() -> rune::Runtime<State> {
        let mut rt = album_runtime(1360., 820., 1.);
        rt.state.output = Some(Output::new(Arc::new(|_, _, _| {})));
        rt.update(|s, _| s.sync_playback(1, Status::Paused, 8_000));
        rt.frame(0.016);
        rt
    }

    fn press(rt: &mut rune::Runtime<State>, key: Key, cmd: bool) -> bool {
        let taken = Arc::new(Mutex::new(false));
        let result = taken.clone();
        rt.update(move |s, tx| {
            let mods = Mods {
                cmd,
                ..Mods::default()
            };
            let event = KeyEvent { key, mods };
            *result.lock().unwrap() = capture(s, &event, tx) || fallback(s, &event, tx);
        });
        rt.frame(0.016);
        *taken.lock().unwrap()
    }

    #[test]
    fn space_plays_and_pauses_even_after_a_click_on_another_button() {
        let mut rt = runtime();
        tap(&mut rt, "next");
        let selected = rt.state.selected;
        assert_eq!(selected, 2);
        assert!(press(&mut rt, Key::Text(" ".into()), false));
        assert!(rt.state.status.active());
        assert!(press(&mut rt, Key::Text(" ".into()), false));
        assert!(!rt.state.status.active());
        assert_eq!(rt.state.selected, selected);
    }

    #[test]
    fn typing_in_search_never_moves_playback() {
        let mut rt = runtime();
        assert!(press(&mut rt, Key::Command('f'), true));
        rt.frame(0.5);
        assert!(rt.state.tab == Tab::Search);
        assert!(!press(&mut rt, Key::Text(" ".into()), false));
        assert!(!press(&mut rt, Key::Left, true));
        assert!(!press(&mut rt, Key::Right, false));
        assert_eq!(rt.state.selected, 1);
        assert_eq!(rt.state.player.elapsed(), 8_000);
        assert!(!rt.state.status.active());
    }

    #[test]
    fn arrows_seek_and_change_song() {
        let mut rt = runtime();
        for (key, position) in [
            (Key::Right, 13_000),
            (Key::Left, 8_000),
            (Key::Left, 3_000),
            (Key::Left, 0),
        ] {
            assert!(press(&mut rt, key, false));
            assert_eq!(rt.state.player.elapsed(), position);
        }
        assert!(press(&mut rt, Key::Right, true));
        assert_eq!(rt.state.selected, 2);
        assert!(press(&mut rt, Key::Left, true));
        assert_eq!(rt.state.selected, 1);
    }

    #[test]
    fn a_focused_control_keeps_space_when_reached_from_the_keyboard() {
        let mut rt = runtime();
        rt.update(|_, tx| tx.focus("next", true));
        rt.frame(0.016);
        assert!(!press(&mut rt, Key::Text(" ".into()), false));
        assert_eq!(rt.state.selected, 1);
        assert_eq!(rt.state.player.elapsed(), 8_000);
        assert!(!rt.state.status.active());
    }
}

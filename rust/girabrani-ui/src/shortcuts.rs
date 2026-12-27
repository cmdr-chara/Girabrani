use crate::{State, navigation::Tab, settings};
use girabrani_core::Step;
use rune::{Key, KeyEvent, Mods, Tx};

const SEEK_MS: u32 = 5_000;

/// Hears keys before the focused control does.
pub(super) fn capture(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    if s.restoring_library()
        || crate::pages::music::importing_first(s)
        || s.welcome.is_some()
        || s.held.is_open()
    {
        return false;
    }
    let first = !tx.key_repeat();
    let online = s.youtube_active();
    if event.mods.cmd
        && event.mods.shift
        && !event.mods.alt
        && event.is_command('m')
        && s.player.has_session
        && !online
    {
        if first {
            crate::desktop::mini::open(s, tx);
        }
        return true;
    }
    let plain = event.mods == Mods::default();
    let command = event.mods.cmd && !event.mods.shift && !event.mods.alt;
    match &event.key {
        // A control reached from the keyboard keeps Space, focus left by a click does not.
        Key::Text(text) if text == " " && plain => {
            let on_control = tx.focused().is_some() && tx.focus_visible();
            if tx.text_focused() || on_control || (!online && s.catalog.tracks().is_empty()) {
                return false;
            }
            if first {
                s.transport_press(None);
            }
        }
        Key::Left | Key::Right if command => {
            if tx.text_focused() || (!online && s.catalog.tracks().is_empty()) {
                return false;
            }
            drop_pointer_focus(tx);
            if first {
                s.transport_press(Some(if event.key == Key::Left {
                    Step::Previous
                } else {
                    Step::Next
                }));
            }
        }
        _ if command && !online && event.is_command('f') => {
            if first {
                s.player.open = false;
                let resume_search = s.settings.open && s.tab == Tab::Search;
                Tab::Search.select(s, tx);
                if resume_search {
                    // Selecting the same tab underneath Settings only blurs.
                    tx.focus("search", false);
                }
            }
        }
        _ if command && !online && event.is_command(',') => {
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
        || (!s.youtube_active() && s.catalog.tracks().is_empty())
    {
        return false;
    }
    let now = s.transport_elapsed();
    s.seek(match event.key {
        Key::Left => now.saturating_sub(SEEK_MS),
        Key::Right => now.saturating_add(SEEK_MS),
        _ => return false,
    });
    drop_pointer_focus(tx);
    true
}

// An arrow turns focus left by a click into keyboard focus, which would keep the next Space.
fn drop_pointer_focus(tx: &mut Tx) {
    if !tx.focus_visible() {
        tx.blur();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{album_runtime, tap};
    use girabrani_platform::{Output, Status};
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };

    fn runtime() -> rune::Runtime<State> {
        let mut rt = album_runtime(1360., 820., 1.);
        rt.state.output = Some(Output::new(Arc::new(|_, _, _| {})));
        rt.on_key = Some(fallback);
        rt.update(|s, _| s.sync_playback(1, Status::Paused, 8_000));
        rt.frame(0.016);
        rt
    }

    fn press(rt: &mut rune::Runtime<State>, key: Key, cmd: bool) {
        let mods = Mods {
            cmd,
            ..Mods::default()
        };
        let event = KeyEvent { key, mods };
        let taken = Arc::new(AtomicBool::new(false));
        let (result, heard) = (taken.clone(), event.clone());
        // The test runtime has no capture hook of its own.
        rt.update(move |s, tx| result.store(capture(s, &heard, tx), Ordering::Relaxed));
        if !taken.load(Ordering::Relaxed) {
            rt.key(event);
        }
        rt.frame(0.016);
    }

    #[test]
    fn space_plays_and_pauses_even_after_a_click_on_another_button() {
        let mut rt = runtime();
        tap(&mut rt, "next");
        let selected = rt.state.selected;
        assert_eq!(selected, 2);
        press(&mut rt, Key::Right, false);
        press(&mut rt, Key::Text(" ".into()), false);
        assert!(rt.state.status.active());
        press(&mut rt, Key::Text(" ".into()), false);
        assert!(!rt.state.status.active());
        assert_eq!(rt.state.selected, selected);
    }

    #[test]
    fn typing_in_search_never_moves_playback() {
        let mut rt = runtime();
        press(&mut rt, Key::Command('f'), true);
        rt.frame(0.5);
        assert!(rt.state.tab == Tab::Search);
        press(&mut rt, Key::Text(" ".into()), false);
        press(&mut rt, Key::Left, true);
        press(&mut rt, Key::Right, false);
        assert_eq!(rt.state.selected, 1);
        assert_eq!(rt.state.player.elapsed(), 8_000);
        assert!(!rt.state.status.active());
    }

    #[test]
    fn search_takes_focus_from_settings_opened_over_it() {
        let mut rt = runtime();
        for _ in 0..2 {
            press(&mut rt, Key::Command('f'), true);
            rt.frame(0.5);
            assert!(!rt.state.settings.open);
            press(&mut rt, Key::Text(" ".into()), false);
            assert!(!rt.state.status.active());
            press(&mut rt, Key::Command(','), true);
            rt.frame(0.5);
            assert!(rt.state.settings.open);
        }
    }

    #[test]
    fn search_keeps_scroll_when_reopened_from_settings() {
        let mut rt = album_runtime(1360., 500., 1.);
        press(&mut rt, Key::Command('f'), true);
        rt.frame(0.5);
        rt.update(|_, tx| tx.scroll_to_instant("viewport", 0., 76.));
        rt.frame(0.016);
        let before = rt.scroll_offset_f64("viewport").unwrap().1;
        assert!(before > 0.);
        press(&mut rt, Key::Command(','), true);
        rt.frame(0.5);
        press(&mut rt, Key::Command('f'), true);
        rt.frame(0.5);
        assert_eq!(rt.scroll_offset_f64("viewport").unwrap().1, before);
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
            press(&mut rt, key, false);
            assert_eq!(rt.state.player.elapsed(), position);
        }
        press(&mut rt, Key::Right, true);
        assert_eq!(rt.state.selected, 2);
        press(&mut rt, Key::Left, true);
        assert_eq!(rt.state.selected, 1);
    }

    #[test]
    fn a_focused_control_keeps_space_when_reached_from_the_keyboard() {
        let mut rt = runtime();
        rt.update(|_, tx| tx.focus("next", true));
        rt.frame(0.016);
        press(&mut rt, Key::Text(" ".into()), false);
        assert_eq!(rt.state.selected, 2);
        assert!(!rt.state.status.active());
    }
}

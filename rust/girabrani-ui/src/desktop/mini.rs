use crate::{Layout, State, art, controls, label, look, player, shortcuts};
use rune::{Color, Cx, El, Icon, Key, SharedWindowSpec, Tx, WindowOptions, col, el, icon, row};

const KEY: &str = "mini-player";
const SIZE: (f32, f32) = (448., 148.);
const MINIMAL_SIZE: (f32, f32) = (448., 104.);
const POP_OUT: Icon = Icon {
    name: "mini-player",
    view: 24.,
    body: r#"<rect x="2" y="4" width="20" height="16" rx="3.5" fill="none" stroke="currentColor" stroke-width="1.8"/><rect x="11" y="11" width="8" height="6" rx="1.5" fill="currentColor"/>"#,
};

pub(super) fn button(name: &'static str, ink: Color, trailing: f32, height: f32) -> El {
    el().key("open-mini")
        .pin(None, Some((height - 32.) / 2.), Some(trailing + 8.), None)
        .size(36., 32.)
        .no_window_drag()
        .radius(10.)
        .role("button")
        .label(name)
        .help(if cfg!(target_os = "macos") {
            format!("{name} (⇧⌘M)")
        } else {
            format!("{name} (Ctrl+Shift+M)")
        })
        .focusable(true)
        .press_on_return()
        .fill(ink.alpha(0.06))
        .hover_fill(ink.alpha(0.1))
        .press_fill(ink.alpha(0.18))
        .center()
        .child(icon(&POP_OUT, 20.).color(ink))
        .on_press(open)
}

pub(crate) fn open(s: &mut State, tx: &mut Tx) {
    if !s.player.has_session || s.catalog.tracks().get(s.selected).is_none() {
        return;
    }
    if s.mini_window.as_ref().is_some_and(|w| !w.is_closed()) {
        tx.focus_window(KEY);
        return;
    }
    let size = if s.settings.minimal_player {
        MINIMAL_SIZE
    } else {
        SIZE
    };
    let spec = SharedWindowSpec::new(KEY, "Girabrani · Mini", size, view)
        .min_size(MINIMAL_SIZE)
        .options(
            WindowOptions::default()
                .always_on_top(true)
                .resizable(false),
        )
        .chrome(rune::Chrome {
            full_size_content: false,
            ..rune::Chrome::DEFAULT
        })
        .on_key_capture(|s, event, tx| match event.key {
            Key::Escape => {
                tx.close_window();
                true
            }
            Key::Left | Key::Right | Key::Text(_) => shortcuts::capture(s, event, tx),
            _ => false,
        })
        .on_key(shortcuts::fallback)
        .on_close(|s, _| s.mini_window = None);
    s.mini_window = Some(tx.open_shared_window(spec));
}

pub(crate) fn view(s: &State, cx: &mut Cx<State>) -> El {
    cx.keyboard_focus_only();
    if s.settings.reduce_motion {
        cx.reduced_motion(true);
    }
    let (l, t) = crate::appearance(s, cx);
    let minimal = s.settings.minimal_player;
    let (key, size, side, width, transport) = if minimal {
        (
            "popout-minimal",
            MINIMAL_SIZE,
            72.,
            184.,
            controls::Transport::Minimal,
        )
    } else {
        (
            "popout-standard",
            SIZE,
            120.,
            272.,
            controls::Transport::Desktop,
        )
    };
    let mut base = el().key(key).w_full().h_full().fill(l.background).center();
    // A preference change in the main window should resize an open mini
    // player too. Request the new extent once, on the layout switch.
    if (cx.window_width(), cx.window_height()) != size {
        base = base.on_mount_any(move |tx| tx.resize_window_instant(size));
    }
    if s.catalog.tracks().get(s.selected).is_none() {
        return base.child(label("Girabrani", 16., 600., l.primary));
    }
    let cover = s.cover_id(s.selected);
    let l = if let Some(playback) = l.playback(s) {
        // A single gradient, no extra image decode or blur under the text.
        if !minimal {
            base = base.linear_gradient(
                std::f32::consts::FRAC_PI_2,
                [
                    (0., playback.background),
                    (1., l.background.mix(playback.background, 0.60)),
                ],
            );
        }
        playback
    } else {
        l
    };
    s.schedule_progress(cx, false, Some(width));
    let total = girabrani_library::duration_ms(s.selected);
    let (value, fraction) = controls::mini_position(s, total);
    let (song, credit) = controls::current_credit(s, t);
    let scale = l.scale.min(1.25);
    let reduced = l.reduced_motion || s.settings.reduce_dock_motion;
    // As in the dock, keep the full first line for the title and reserve
    // enough room for the clock before the elapsed time gains a digit.
    let span = if total >= 3_600_000 { 76. } else { 44. };
    let clock = Layout::player_text(
        &player::total_time(value / 1000),
        13. * scale,
        550.,
        l.secondary,
    )
    .key("mini-time")
    .w(span * scale)
    .shrink_by(0.)
    .align(rune::Align::End)
    .truncate();
    let artist = row()
        .w_full()
        .items_end()
        .gap(8.)
        .child(
            Layout::player_text(&credit, 13. * scale, 480., l.secondary)
                .key("mini-artist")
                .grow(1.)
                .min_w(0.)
                .truncate(),
        )
        .child(clock);
    let metadata = col()
        .key(format!("mini-track-{}", s.selected))
        .w(width)
        .gap(2.)
        .child(
            Layout::player_text(song, 18. * scale, 700., l.primary)
                .key("mini-title")
                .w_full()
                .truncate(),
        )
        .child(artist);
    let slider = player::seek_slider(player::POPOUT_SEEK, t, value, total)
        .disabled(total == 0)
        .h(28.)
        .center()
        .child(l.mini_progress(fraction, total > 0));
    let info = col()
        .w(if minimal { width } else { 288. })
        .center()
        .child(look::mini_incoming(
            metadata,
            rune::Transition::offset(0., 3.),
            0.72,
            reduced,
        ))
        .child(slider.w(width));
    // The button, keyboard focus and clip stay put while its image settles.
    let sleeve = el()
        .key(format!("mini-cover-{cover}"))
        .w_full()
        .h_full()
        .pixels(if minimal {
            art::sleeve(cover)
        } else {
            art::large(cover)
        })
        .inert();
    let art = el()
        .key("mini-return")
        .size(side, side)
        .clip_rounded(if minimal {
            side / 2.
        } else if l.style == crate::Style::Material {
            26.
        } else {
            14.
        })
        .continuous_corners()
        .shadow(4., 14., Color::BLACK.alpha(0.22))
        .child(look::mini_incoming(
            sleeve,
            rune::Transition::scale(1.04),
            1.,
            reduced,
        ))
        .role("button")
        .focusable(true)
        .label("Girabrani")
        .help("Girabrani")
        .press_on_return()
        .press_scale(0.96)
        .on_press(|_: &mut State, tx: &mut Tx| tx.focus_window("main"));
    let keys = controls::buttons(s, l, t, transport);
    let content = row().center_y().gap(12.).child(art);
    let content = if minimal {
        content.child(info).child(keys)
    } else {
        content.child(info.child(keys))
    };
    base.child(content)
        .children(s.player.seek_hint(Layout { scale, ..l }, true))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Style, tests::tap};
    use girabrani_platform::Status;
    use rune::{App, AppSpec, Env};

    #[test]
    fn rapid_skips_keep_mini_credits_readable_and_controls_still() {
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            for reduced in [false, true] {
                let mut s = State {
                    style,
                    catalog: girabrani_library::Catalog::album(),
                    output: Some(crate::Output::new(std::sync::Arc::new(|_, _, _| {}))),
                    ..State::default()
                };
                s.settings.reduce_motion = reduced;
                s.replace_queue(vec![1, 4, 2]);
                s.sync_playback(1, Status::Paused, 8_500);
                let mut rt = rune::Runtime::new(s, view, SIZE, Env::default());
                rt.set_system_text_scale(2.);
                rt.frame(0.);
                let seek = rt.presented(player::POPOUT_SEEK).unwrap().0;
                let art = rt.presented("mini-return").unwrap().0;
                let title = rt.presented("mini-title").unwrap().0;
                let [x, _, w, _] = rt.presented("mini-artist").unwrap().0;
                let clock = rt.presented("mini-time").unwrap().0;
                assert!(x + w < clock[0] && (title[2] - seek[2]).abs() <= 1.);
                rt.update(|s, _| s.player.preview = Some(11_000));
                rt.frame(0.016);
                assert_eq!(rt.presented("mini-time").unwrap().0, clock);
                rt.update(|s, _| s.player.preview = None);
                rt.frame(0.016);
                for (old, new) in [(1, 4), (4, 2)] {
                    tap(&mut rt, "next");
                    assert_eq!(rt.state.selected, new);
                    assert_eq!(rt.presented(player::POPOUT_SEEK).unwrap().0, seek);
                    assert_eq!(rt.presented("mini-return").unwrap().0, art);
                    assert!(
                        rt.presented(&format!("mini-track-{old}"))
                            .is_none_or(|(_, opacity)| opacity < 0.01)
                    );
                    let (_, opacity) = rt.presented(&format!("mini-track-{new}")).unwrap();
                    assert!(opacity >= 0.70, "{style:?}: {opacity}");
                    if reduced {
                        assert_eq!(opacity, 1.);
                        assert_eq!(rt.presented("mini-title").unwrap().0, title);
                    }
                }
            }
        }
    }

    fn window_runtime() -> rune::Runtime<State> {
        let size = (1280., 820.);
        let app = App::new(AppSpec::new("Girabrani", size, State::default, crate::view))
            .titlebar(super::super::TITLEBAR)
            .on_key_capture(shortcuts::capture);
        let mut rt = app.headless_runtime(size, Env::default());
        #[cfg(target_os = "linux")]
        super::super::simulate_titlebar(&mut rt);
        rt.set_system_reduced_motion(true);
        rt.state.catalog = girabrani_library::Catalog::album();
        rt.state.output = Some(crate::Output::new(std::sync::Arc::new(|_, _, _| {})));
        rt.frame(0.);
        rt
    }

    #[test]
    fn seek_hint_stays_in_the_window_under_the_pointer() {
        let mut rt = window_runtime();
        rt.update(|s, _| s.sync_playback(1, Status::Paused, 0));
        rt.frame(0.);
        tap(&mut rt, "open-mini");
        rt.with_window(KEY, |w| {
            w.frame(0.);
            let (x, y) = w.find(player::POPOUT_SEEK).unwrap();
            w.pointer_move(x, y);
            w.frame(0.016);
            assert!(w.find("seek-hint").is_some());
        })
        .unwrap();
        rt.frame(0.016);
        assert!(rt.find("seek-hint").is_none());
        let (x, y) = rt.find("mini-seek").unwrap();
        rt.pointer_move(x, y);
        rt.frame(0.016);
        assert!(rt.find("seek-hint").is_some());
        rt.with_window(KEY, |w| {
            w.frame(0.016);
            assert!(w.find("seek-hint").is_none());
        })
        .unwrap();
    }

    #[test]
    fn minimal_window_tracks_preferences_and_playback_without_reopening() {
        let mut rt = window_runtime();
        rt.update(|s, _| {
            s.settings.minimal_player = true;
            s.replace_queue(vec![1, 4, 2]);
            s.sync_playback(1, Status::Paused, 8_500);
        });
        rt.frame(0.);
        tap(&mut rt, "open-mini");
        for minimal in [true, false, true] {
            rt.update(|s, _| s.settings.minimal_player = minimal);
            rt.with_window(KEY, |w| {
                w.set_system_text_scale(2.);
                w.set_system_reduced_motion(true);
                w.frame(0.016);
                // A headless shared window only queues the native frame request.
                // Apply the size it actually emitted, as the window manager would.
                if let Some(request) = w.core_mut().host.window_frame.take() {
                    assert!(!request.animate);
                    w.set_viewport(request.size.unwrap(), 1.);
                }
                w.frame(0.016);
                assert_eq!(w.find("mini-favorite").is_none(), minimal);
                let [left, top, width, height] = w.presented("mini-return").unwrap().0;
                let [x, y, span, h] = w.presented(player::POPOUT_SEEK).unwrap().0;
                let [button, _, _, _] = w.presented("previous").unwrap().0;
                let size = if minimal { MINIMAL_SIZE } else { SIZE };
                assert_eq!(w.viewport, size, "minimal = {minimal}");
                assert!(
                    left >= 0. && top >= 0. && top + height <= size.1,
                    "{minimal} {left} {top} {height}"
                );
                assert!(left + width <= x && y + h <= size.1);
                assert!(!minimal || x + span <= button);
            })
            .unwrap();
        }
        rt.with_window(KEY, |w| tap(w, "next")).unwrap();
        assert_eq!(rt.state.selected, 4);
        assert_eq!(rt.state.queue, [1, 4, 2]);
    }

    #[test]
    fn mini_player_uses_the_same_queue_and_closes_independently() {
        let mut rt = window_runtime();
        assert!(rt.find("open-mini").is_none());
        rt.update(|s, _| {
            s.queue = vec![1, 4, 2];
            s.sync_playback(1, Status::Paused, 0);
        });
        rt.frame(0.);
        tap(&mut rt, "open-mini");
        tap(&mut rt, "open-mini");
        assert_eq!(rt.shared_window_keys(), [KEY]);
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            rt.update(move |s, _| s.style = style);
            rt.with_window(KEY, |w| {
                w.frame(0.016);
                assert!(w.find("mini-track-1").is_some());
                assert!(w.find(player::POPOUT_SEEK).is_some());
                tap(w, "next");
                assert!(w.find("mini-track-4").is_some());
            })
            .unwrap();
            assert_eq!(rt.state.selected, 4);
            rt.update(|s, _| s.sync_playback(1, Status::Paused, 0));
        }
        assert!(rt.request_close_window(KEY));
        assert!(rt.shared_window_keys().is_empty());
        assert_eq!(rt.state.queue, [1, 4, 2]);
        rt.key(rune::KeyEvent {
            key: Key::Command('m'),
            mods: rune::Mods {
                cmd: true,
                shift: true,
                ..Default::default()
            },
        });
        rt.frame(0.016);
        assert_eq!(rt.shared_window_keys(), [KEY]);
        rt.with_window(KEY, |w| {
            w.frame(0.);
            tap(w, "mini-favorite");
            w.key(rune::KeyEvent {
                key: Key::Escape,
                mods: Default::default(),
            });
            w.frame(0.016);
        })
        .unwrap();
        assert!(rt.state.favorites[1]);
        assert!(rt.shared_window_keys().is_empty());
    }
}

use crate::{Layout, State, art, controls, label, player, shortcuts};
use girabrani_platform::Status;
use rune::{Color, Cx, El, Icon, Key, SharedWindowSpec, Tx, WindowOptions, col, el, icon, row};

const KEY: &str = "mini-player";
const SIZE: (f32, f32) = (448., 148.);
const POP_OUT: Icon = Icon {
    name: "mini-player",
    view: 24.,
    body: r#"<rect x="2" y="4" width="20" height="16" rx="3.5" fill="none" stroke="currentColor" stroke-width="1.8"/><rect x="11" y="11" width="8" height="6" rx="1.5" fill="currentColor"/>"#,
};

pub(super) fn button(ink: Color, trailing: f32, height: f32) -> El {
    el().key("open-mini")
        .pin(None, Some((height - 32.) / 2.), Some(trailing + 8.), None)
        .size(36., 32.)
        .no_window_drag()
        .radius(10.)
        .role("button")
        .label("Mini player")
        .help(if cfg!(target_os = "macos") {
            "Mini player (⇧⌘M)"
        } else {
            "Mini player (Ctrl+Shift+M)"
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
    let spec = SharedWindowSpec::new(KEY, "Girabrani · Mini player", SIZE, view)
        .min_size(SIZE)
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

fn view(s: &State, cx: &mut Cx<State>) -> El {
    cx.keyboard_focus_only();
    if s.settings.reduce_motion {
        cx.reduced_motion(true);
    }
    let (mut l, t) = crate::appearance(s, cx);
    let mut base = el().w_full().h_full().fill(l.background).center();
    let Some(track) = s.catalog.tracks().get(s.selected) else {
        return base.child(label("Girabrani", 16., 600., l.primary));
    };
    let cover = s.cover_id(s.selected);
    if !l.own_color() {
        l.accent = l.album_palette(cover).accent;
    }
    if l.glass || l.tonal {
        base = l.player_backdrop(base, cover);
    }
    if l.glass && !l.own_color() {
        let [vivid, _, dark] = art::palette(cover).vinyl_colors().map(Color::srgb);
        l.background = dark.mix(Color::BLACK, 0.8);
        l.dark = true;
        l.primary = Color::WHITE;
        l.secondary = Color::WHITE.alpha(0.82);
        l.accent = vivid.mix(Color::WHITE, 0.64);
        base = base.child(
            el().absolute(0., 0.)
                .w_full()
                .h_full()
                .linear_gradient(
                    std::f32::consts::FRAC_PI_2,
                    [
                        (0., vivid.mix(Color::BLACK, 0.48).alpha(0.92)),
                        (0.44, l.background.alpha(0.96)),
                        (1., Color::BLACK.alpha(0.88)),
                    ],
                )
                .inert(),
        );
    }
    let width = 272.;
    s.schedule_progress(cx, false, Some(width));
    let total = girabrani_library::duration_ms(s.selected);
    let value = s
        .player
        .preview
        .unwrap_or_else(|| s.player.elapsed())
        .min(total);
    let (song, artists) = player::song_credit(&track.title, s.playback_credit(s.selected));
    let credit = if s.status == Status::Failed {
        t.failed
    } else {
        &artists
    };
    let scale = l.scale.min(1.25);
    let details = col()
        .grow(1.)
        .min_w(0.)
        .gap(2.)
        .child(Layout::player_text(song, 18. * scale, 700., l.primary).truncate())
        .child(Layout::player_text(credit, 13. * scale, 480., l.secondary).truncate());
    let metadata = row()
        .key(format!("mini-track-{}", s.selected))
        .center_y()
        .gap(8.)
        .child(details)
        .child(label(&player::time(value / 1000), 13., 550., l.primary));
    let slider = player::seek_slider(t, value, total)
        .key("mini-seek")
        .disabled(total == 0)
        .h(28.)
        .center()
        .child(player::rail(
            l,
            width,
            value as f32 / total.max(1) as f32,
            &s.player,
            0.,
        ));
    let info = col()
        .w(288.)
        .center()
        .child(metadata.w(width))
        .child(slider.w(width))
        .child(controls::buttons(s, l, t, controls::Transport::Desktop));
    let art = el()
        .key("mini-return")
        .size(120., 120.)
        .clip_rounded(if l.style == crate::Style::Material {
            26.
        } else {
            14.
        })
        .continuous_corners()
        .shadow(4., 14., Color::BLACK.alpha(0.22))
        .pixels(art::large(cover))
        .role("button")
        .focusable(true)
        .label("Girabrani")
        .help("Girabrani")
        .press_on_return()
        .press_scale(0.96)
        .on_press(|_: &mut State, tx: &mut Tx| tx.focus_window("main"));
    base.child(row().center_y().gap(12.).child(art).child(info))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Style, tests::tap};
    use rune::{App, AppSpec, Env};

    #[test]
    fn mini_player_uses_the_same_queue_and_closes_independently() {
        let size = (1280., 820.);
        let app = App::new(AppSpec::new("Girabrani", size, State::default, crate::view))
            .titlebar(super::super::TITLEBAR)
            .on_key_capture(shortcuts::capture);
        let mut rt = app.headless_runtime(size, Env::default());
        rt.set_system_reduced_motion(true);
        rt.state.catalog = girabrani_library::Catalog::album();
        rt.state.output = Some(crate::Output::new(std::sync::Arc::new(|_, _, _| {})));
        rt.frame(0.);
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
                assert!(w.find("mini-seek").is_some());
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

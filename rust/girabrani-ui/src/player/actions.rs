use super::{LYRICS, Panel};
use crate::knob::Press;
use crate::{
    Layout, State, controls, label, look,
    pages::{MORE, Route},
    strings::Strings,
};
use girabrani_core::{Repeat, Step};
use rune::{El, Icon, Tx, col, el, icon, row};
use std::time::{Duration, Instant};

const MOON: Icon = Icon {
    name: "sleep-timer",
    view: 24.,
    body: r#"<path fill="currentColor" d="M14.5 3.2A9 9 0 1 0 20.8 15.6A7 7 0 0 1 14.5 3.2Z"/>"#,
};
pub(crate) const QUEUE: Icon = Icon {
    name: "player-queue",
    view: 24.,
    body: r#"<path d="M3 6h11M3 12h11M3 18h7.5M18.7 17.6v-8l2.7-1" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/><circle cx="16.6" cy="17.6" r="2.1" fill="currentColor"/>"#,
};
const AUDIO: Icon = Icon {
    name: "player-tools",
    view: 24.,
    body: r#"<path d="M6.1 18.1v-7.2M12 18.1V5.9M17.9 18.1v-3.2" stroke="currentColor" stroke-width="3.8" stroke-linecap="round"/>"#,
};
macro_rules! repeat_icon {
    ($name:literal, $number:literal) => {
        Icon {
            name: $name,
            view: 24.,
            body: concat!(
                r#"<path d="M4 12v-2q0-3 3-3h13m-3-3 3 3-3 3M20 12v2q0 3-3 3H4m3 3-3-3 3-3"#,
                $number,
                r#"" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#
            ),
        }
    };
}
const REPEAT: Icon = repeat_icon!("player-repeat", "");
const REPEAT_ONE: Icon = repeat_icon!("player-repeat-one", "M11 10.5l1.5-1v5");

fn button(key: &str, name: &str) -> El {
    el().key(key)
        .role("button")
        .focusable(true)
        .label(name)
        .center()
}

pub(super) fn timer_choices(l: Layout, t: &Strings) -> El {
    let mut choices = row().key("timer-options").w_full().center_y();
    for minutes in [15, 30, 60, 0] {
        let caption = if minutes == 0 {
            "×".to_owned()
        } else {
            format!("{minutes} min")
        };
        let name = if minutes == 0 {
            t.sleep_off.to_owned()
        } else {
            format!("{}, {caption}", t.sleep)
        };
        choices = choices.child(
            button(&format!("timer-{minutes}"), &name)
                .w(0.)
                .grow(1.)
                .h(48.)
                .radius(16.)
                .press_fill(l.accent.alpha(0.2))
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    let duration = Duration::from_secs(minutes * 60);
                    if let Some(output) = &s.output {
                        output.set_sleep_timer(duration);
                    }
                    s.player.stop_after_song = false;
                    s.update_pause_after();
                    s.player.sleep_until = (minutes != 0).then(|| Instant::now() + duration);
                    s.player.timer_open = false;
                    tx.focus(
                        if s.plain_player() {
                            "player-actions"
                        } else {
                            "timer"
                        },
                        tx.focus_visible(),
                    );
                })
                .child(label(&caption, 14. * l.scale.min(1.25), 600., l.accent)),
        );
    }
    let end = button("timer-end", t.sleep_end)
        .w_full()
        .min_h(44.)
        .radius(16.)
        .press_fill(l.accent.alpha(0.2))
        .child(label(t.sleep_end, 15. * l.scale, 600., l.accent))
        .on_press(|s: &mut State, tx: &mut Tx| {
            if let Some(output) = &s.output {
                output.set_sleep_timer(Duration::ZERO);
            }
            s.player.sleep_until = None;
            s.player.stop_after_song = true;
            s.update_pause_after();
            s.player.timer_open = false;
            tx.focus(
                if s.plain_player() {
                    "player-actions"
                } else {
                    "timer"
                },
                tx.focus_visible(),
            );
        });
    col().w_full().child(choices).child(end)
}

pub(super) fn more(t: &Strings) -> El {
    button("player-actions", t.more).on_press(|s: &mut State, tx: &mut Tx| {
        s.player.timer_open = false;
        s.show(Route::Track(s.selected), tx);
    })
}

pub(super) fn queue_handle(s: &State, l: Layout, t: &Strings) -> El {
    let source = s.queue_source();
    let open = |s: &mut State| {
        s.player.reset_panel();
        s.player.panel = Panel::Queue;
    };
    col()
        .w_full()
        .min_h(52.)
        .key("queue")
        .role("button")
        .focusable(true)
        .label(format!("{}, {} {source}", t.queue, t.playing_from))
        .radius(18.)
        .press_fill(l.primary.alpha(0.12))
        .center()
        .gap(8.)
        .claims_drag_axis(false)
        .touch_drag_axis(false)
        .on_drag(move |s: &mut State, drag, tx| {
            if drag.phase == rune::Phase::Up
                && !drag.cancelled()
                && -drag.dy > 28.
                && -drag.dy > drag.dx.abs()
            {
                tx.animated();
                open(s);
            }
        })
        .on_press(open)
        .child(el().size(30., 3.).radius(1.5).fill(l.primary.alpha(0.38)))
        .child(
            row()
                .center_y()
                .gap(7.)
                .child(icon(&QUEUE, 17.).color(l.secondary))
                .child(
                    Layout::player_text(source, 14. * l.scale, 500., l.secondary)
                        .min_w(0.)
                        .wrap_anywhere()
                        .max_lines(2),
                ),
        )
}

const VIEWS: Icon = Icon {
    name: "player-arrangement",
    view: 24.,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round"><rect x="3.5" y="4.5" width="8" height="15" rx="2"/><path d="M15.5 6h5M15.5 12h5M15.5 18h5" stroke-linecap="round"/></g>"#,
};

/// The player's tools in a column at the window's edge, where they leave the song alone.
pub(super) fn rail(s: &State, l: Layout, t: &Strings) -> El {
    let face = |button: El, active: bool| {
        button
            .size(46., 46.)
            .radius(23.)
            .center()
            .fill(l.primary.alpha(if active { 0.17 } else { 0. }))
            .hover_fill(l.primary.alpha(if active { 0.22 } else { 0.09 }))
            .press_fill(l.accent.alpha(0.24))
            .pressed(l, 0.92)
            .press_scale_snap_reduced_motion(true)
    };
    let ink = |active: bool| if active { l.accent } else { l.primary };
    let listening = s.player.panel == Panel::Lyrics;
    let name = if listening {
        t.lyric_view
    } else {
        t.player_view
    };
    let views = button(
        if listening {
            "lyric-view"
        } else {
            "arrange-player"
        },
        name,
    )
    .on_press(move |s: &mut State, tx: &mut Tx| {
        if listening {
            s.settings.choose_lyric_view();
        } else {
            s.settings.choose_player_view(tx);
        }
    })
    .child(icon(&VIEWS, 22.).color(l.primary));
    let mut tools = vec![face(views, false)];
    if listening && let Some((reading, shown)) = crate::lyrics::romaji(s, t) {
        let reading = reading.child(label("あA", 15., 650., ink(shown)));
        tools.push(face(reading, shown));
    }
    tools.extend(tools_of(s, l, t).map(|(button, active)| face(button, active)));
    l.player_rail(tools)
}

pub(crate) fn utilities(s: &State, l: Layout, t: &Strings, width: f32) -> El {
    if s.plain_player() {
        let [timer, lyrics, _, audio, _] = tools_of(s, l, t);
        let route = el().center().child(super::visuals::route_button(s, l, t));
        return l
            .utility_row(width)
            .child(l.player_utility(timer.0, 0, timer.1))
            .child(l.player_utility(lyrics.0, 1, lyrics.1))
            .child(l.player_utility(route, 2, false))
            .child(l.player_utility(audio.0, 4, false));
    }
    l.utility_row(width).children(
        tools_of(s, l, t)
            .into_iter()
            .enumerate()
            .map(|(index, (button, active))| l.player_utility(button, index, active)),
    )
}

/// Timer, lyrics, queue, equalizer and the other actions, each with whether it is on.
fn tools_of(s: &State, l: Layout, t: &Strings) -> [(El, bool); 5] {
    let remaining = s
        .player
        .sleep_until
        .map(|end| {
            end.saturating_duration_since(Instant::now())
                .as_millis()
                .div_ceil(60_000)
        })
        .unwrap_or(0);
    let utility = |action: El, symbol: &'static Icon, active: bool| {
        let ink = if active { l.accent } else { l.primary };
        (action.child(icon(symbol, 22.).color(ink)), active)
    };
    let mut timer = button("timer", t.sleep)
        .checked(remaining > 0 || s.player.stop_after_song)
        .on_press(|s: &mut State, tx: &mut Tx| {
            if s.plain_player() {
                s.leave(tx);
            }
            s.player.rating_open = false;
            s.player.timer_open ^= true;
        });
    if remaining > 0 {
        timer = timer.a11y_value(format!("{remaining} min")).child(
            row()
                .center_y()
                .gap(2.)
                .child(icon(&MOON, 17.).color(l.accent))
                .child(label(&remaining.to_string(), 13., 650., l.accent)),
        );
    } else {
        if s.player.stop_after_song {
            timer = timer.a11y_value(t.sleep_end);
        }
        timer = timer.child(icon(&MOON, 22.).color(
            if s.player.timer_open || s.player.stop_after_song {
                l.accent
            } else {
                l.primary
            },
        ));
    }
    let panel = |key: &str, name: &str, symbol, target| {
        let selected = s.player.panel == target;
        let action =
            button(key, name)
                .checked(selected)
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    if s.plain_player() {
                        s.leave(tx);
                    }
                    s.player.reset_panel();
                    if !selected {
                        s.player.panel = target;
                    }
                });
        utility(action, symbol, selected)
    };
    let audio =
        button("player-eq", t.eq).on_press(|s: &mut State, tx: &mut Tx| s.show(Route::Eq, tx));
    [
        (
            timer,
            s.player.timer_open || remaining > 0 || s.player.stop_after_song,
        ),
        panel("lyrics", t.lyrics, &LYRICS, Panel::Lyrics),
        panel("queue", t.queue, &QUEUE, Panel::Queue),
        utility(audio, &AUDIO, false),
        utility(more(t), &MORE, false),
    ]
}

/// A round button that opens a panel, or closes it when it is already open.
pub(super) fn panel_button(s: &State, l: Layout, t: &Strings, target: super::Panel) -> El {
    let (key, name, symbol) = if target == Panel::Queue {
        ("queue", t.queue, &QUEUE)
    } else {
        ("lyrics", t.lyrics, &LYRICS)
    };
    let selected = s.player.panel == target;
    let ink = if selected { l.accent } else { l.primary };
    button(key, name)
        .size(48., 48.)
        .radius(24.)
        .checked(selected)
        .fill(l.primary.alpha(if selected { 0.14 } else { 0. }))
        .press_fill(l.accent.alpha(0.2))
        .on_press(move |s: &mut State| {
            s.player.reset_panel();
            if !selected {
                s.player.panel = target;
            }
        })
        .child(icon(symbol, 22.).color(ink))
}

/// The next playable track opens the queue, preserving the current position.
pub(super) fn upcoming(s: &State, l: Layout, t: &Strings) -> Option<El> {
    let next = s.step(Step::Next).filter(|&i| i != s.selected)?;
    let title = &s.catalog.tracks()[next].title;
    let artist = s.playback_credit(next);
    Some(
        row()
            .key("upcoming-track")
            .w_full()
            .mt(24.)
            .center_y()
            .gap(12.)
            .padding(10.)
            .radius(18.)
            .fill(l.primary.alpha(0.075))
            .role("button")
            .label(format!("{} · {title} · {artist}", t.upcoming))
            .focusable(true)
            .press_on_return()
            .hover_fill(l.primary.alpha(0.13))
            .press_fill(l.primary.alpha(0.2))
            .on_press(|s: &mut State| {
                s.player.reset_panel();
                s.player.panel = Panel::Queue;
            })
            .child(
                el().size(44., 44.)
                    .clip_rounded(10.)
                    .pixels(crate::art::sleeve(s.cover_id(next))),
            )
            .child(
                col()
                    .min_w(0.)
                    .grow(1.)
                    .gap(2.)
                    .child(
                        Layout::player_text(t.upcoming, 13. * l.scale, 540., l.secondary)
                            .truncate(),
                    )
                    .child(
                        Layout::player_text(
                            &format!("{title} · {artist}"),
                            16. * l.scale,
                            620.,
                            l.primary,
                        )
                        .truncate(),
                    ),
            )
            .child(icon(&QUEUE, 20.).color(l.primary)),
    )
}

pub(super) fn stacked_transport(layout: Layout, width: f32) -> bool {
    // Two 48pt mode buttons and the 172pt Liquid transport fit at 272pt.
    width < 272. || layout.scale > 1.3
}

pub(crate) fn playback_modes(
    s: &State,
    l: Layout,
    t: &Strings,
    prefix: &str,
    joined: bool,
) -> (El, El) {
    let mode = |key: &str, name: &str, symbol: &'static Icon, active| {
        let action = button(key, name)
            .size(48., 48.)
            .radius(24.)
            .checked(active)
            .press_fill(l.accent.alpha(0.22));
        l.mode_icon(action, symbol, active, joined)
    };
    let shuffled = s.before_shuffle.is_some();
    let shuffle = mode(
        &format!("{prefix}-shuffle"),
        if shuffled { t.restore_order } else { t.shuffle },
        &look::SHUFFLE,
        shuffled,
    )
    .on_press(State::toggle_shuffle);
    let (name, symbol, next) = match s.repeat {
        Repeat::Off => (t.repeat_off, &REPEAT, Repeat::All),
        Repeat::All => (t.repeat_all, &REPEAT, Repeat::One),
        Repeat::One => (t.repeat_one, &REPEAT_ONE, Repeat::Off),
    };
    let repeat = mode(
        &format!("{prefix}-repeat"),
        name,
        symbol,
        s.repeat != Repeat::Off,
    )
    .on_press(move |s: &mut State| {
        s.repeat = next;
        if let Some(output) = &s.output {
            output.set_repeat(next);
        }
        s.save_settings();
    });
    (shuffle, repeat)
}

pub(super) fn transport(s: &State, l: Layout, t: &Strings, width: f32) -> El {
    if stacked_transport(l, width) {
        let (shuffle, repeat) = playback_modes(s, l, t, "player", false);
        return col()
            .w_full()
            .center()
            .gap(8.)
            .child(controls::buttons(
                s,
                l,
                t,
                controls::Transport::Player(width),
            ))
            .child(
                row()
                    .w_full()
                    .justify_between()
                    .child(shuffle)
                    .child(repeat),
            );
    }
    let width = width.min(416.);
    // Keep the full transport on narrow phones by reducing the outer gaps.
    let span = (width - 112.).max(172.);
    let keys = &l.tokens().player;
    let inner_width = span.min(keys.play_width + 2. * (keys.side_size + Layout::JOIN_GAP));
    let joined = l.joins_buttons((width - inner_width - 2. * 48.) / 2.);
    let (shuffle, repeat) = playback_modes(s, l, t, "player", joined);
    let transport = if joined {
        controls::Transport::JoinedPlayer(span)
    } else {
        controls::Transport::Player(span)
    };
    let row = row()
        .w(width)
        .self_center()
        .justify_between()
        .center_y()
        .child(shuffle)
        .child(controls::buttons(s, l, t, transport))
        .child(repeat);
    if joined {
        l.button_face(row, keys.play_width / 2.)
    } else {
        row
    }
}

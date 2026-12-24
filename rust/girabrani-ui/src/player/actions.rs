use super::{LYRICS, Panel};
use crate::{
    Layout, State, controls, label, look,
    pages::{MORE, Route},
    strings::Strings,
};
use girabrani_core::Repeat;
use rune::{El, Icon, Tx, col, el, icon, row};
use std::time::{Duration, Instant};

const MOON: Icon = Icon {
    name: "sleep-timer",
    view: 24.,
    body: r#"<path fill="currentColor" d="M14.5 3.2A9 9 0 1 0 20.8 15.6A7 7 0 0 1 14.5 3.2Z"/>"#,
};
const QUEUE: Icon = Icon {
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

pub(crate) fn utilities(s: &State, l: Layout, t: &Strings, width: f32) -> El {
    let remaining = s
        .player
        .sleep_until
        .map(|end| {
            end.saturating_duration_since(Instant::now())
                .as_millis()
                .div_ceil(60_000)
        })
        .unwrap_or(0);
    let utility = |index, action: El, symbol: &'static Icon, active| {
        let ink = if active { l.accent } else { l.primary };
        l.player_utility(action.child(icon(symbol, 22.).color(ink)), index, active)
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
    let panel = |index, key: &str, name: &str, symbol, target| {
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
        utility(index, action, symbol, selected)
    };
    let audio =
        button("player-eq", t.eq).on_press(|s: &mut State, tx: &mut Tx| s.show(Route::Eq, tx));
    let tools = l
        .utility_row(width)
        .child(l.player_utility(
            timer,
            0,
            s.player.timer_open || remaining > 0 || s.player.stop_after_song,
        ))
        .child(panel(1, "lyrics", t.lyrics, &LYRICS, Panel::Lyrics));
    if s.plain_player() {
        let route = el().center().child(super::visuals::route_button(s, l, t));
        return tools
            .child(l.player_utility(route, 2, false))
            .child(utility(4, audio, &AUDIO, false));
    }
    tools
        .child(panel(2, "queue", t.queue, &QUEUE, Panel::Queue))
        .child(utility(3, audio, &AUDIO, false))
        .child(utility(4, more(t), &MORE, false))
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

pub(super) fn stacked_transport(layout: Layout, width: f32) -> bool {
    width < 312. || layout.scale > 1.3
}

pub(crate) fn playback_modes(s: &State, l: Layout, t: &Strings, prefix: &str) -> (El, El) {
    let mode = |key: &str, name: &str, symbol: &'static Icon, active| {
        let action = button(key, name)
            .size(48., 48.)
            .radius(24.)
            .checked(active)
            .press_fill(l.accent.alpha(0.22));
        l.mode_icon(action, symbol, active)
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
    let (shuffle, repeat) = playback_modes(s, l, t, "player");
    let controls = |span| controls::buttons(s, l, t, controls::Transport::Player(span));
    if stacked_transport(l, width) {
        return col()
            .w_full()
            .center()
            .gap(8.)
            .child(controls(width))
            .child(
                row()
                    .w_full()
                    .justify_between()
                    .child(shuffle)
                    .child(repeat),
            );
    }
    let width = width.min(416.);
    // Reserve 48 points per mode button plus the two 8-point gaps.
    row()
        .w(width)
        .self_center()
        .justify_between()
        .center_y()
        .child(shuffle)
        .child(controls(width - 112.))
        .child(repeat)
}

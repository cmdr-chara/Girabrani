//! Windows caption controls. The outer targets meet at the edges of the window,
//! even though the visible faces are smaller.
use super::{Color, El, State, Strings, Tx, el, icon, row};
use rune::Icon;

const HIT: f32 = 42.;
pub(super) const WIDTH: f32 = 3. * HIT;
const MINIMIZE: Icon = Icon {
    name: "caption-minimize",
    view: 20.,
    body: r#"<path d="M4.5 10h11" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/>"#,
};
const MAXIMIZE: Icon = Icon {
    name: "caption-maximize",
    view: 20.,
    body: r#"<rect x="4.5" y="4.5" width="11" height="11" rx="2.5" fill="none" stroke="currentColor" stroke-width="1.65"/>"#,
};
const RESTORE: Icon = Icon {
    name: "caption-restore",
    view: 20.,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"><rect x="3.5" y="7" width="9.5" height="9.5" rx="2.3"/><path d="M7.2 4.2Q7.9 3.5 9.3 3.5H14Q16.5 3.5 16.5 6V10.7Q16.5 12.1 15.8 12.8"/></g>"#,
};
const CLOSE: Icon = Icon {
    name: "caption-close",
    view: 20.,
    body: r#"<path d="m5 5 10 10M15 5 5 15" fill="none" stroke="currentColor" stroke-linecap="round" stroke-width="1.8"/>"#,
};

pub(super) fn controls(t: &Strings, ink: Color, height: f32, maximized: bool) -> El {
    let [minimize, maximize, restore, close] = t.window_actions;
    let button = |key: &str, name: &'static str, glyph: &'static Icon, action: fn(&mut Tx)| {
        let close = glyph.name == CLOSE.name;
        let hover = if close {
            Color::srgb(0xd52f49)
        } else {
            ink.alpha(0.18)
        };
        el().key(key)
            .role("button")
            .label(name)
            .help(name)
            .size(HIT, height)
            .no_window_drag()
            .center()
            .focusable(true)
            .press_on_return()
            .focus_ring(2., -3., ink)
            .focus_ring_radius(16.)
            .press_scale(0.89)
            .press_scale_snap_reduced_motion(true)
            .hover_group()
            .child(
                el().size(28., 28.)
                    .radius(14.)
                    .center()
                    .fill(ink.alpha(0.075))
                    .group_fill(hover)
                    .child(
                        icon(glyph, 20.)
                            .color(ink.alpha(0.90))
                            .group_color(if close { Color::WHITE } else { ink }),
                    ),
            )
            .on_press(move |_: &mut State, tx: &mut Tx| action(tx))
    };
    let (label, glyph) = if maximized {
        (restore, &RESTORE)
    } else {
        (maximize, &MAXIMIZE)
    };
    row()
        .key("window-controls")
        .pin(None, Some(0.), Some(0.), None)
        .size(WIDTH, height)
        .no_window_drag()
        .child(button("window-minimize", minimize, &MINIMIZE, Tx::minimize))
        .child(button(
            "window-maximize",
            label,
            glyph,
            Tx::toggle_maximized,
        ))
        .child(button(
            "window-close",
            close,
            &CLOSE,
            Tx::request_user_close,
        ))
}

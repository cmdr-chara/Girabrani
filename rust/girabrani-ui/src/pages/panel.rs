//! Short tasks on a phone and tools in a wide window share a single modal.
use super::{Layout, Route, State, Strings, art, collections, tools};
use rune::{Color, Cx, El, ScrollSpec, col, el, row};

/// The page under a panel.
pub(super) const BELOW: &str = "page-below";

pub(crate) fn tool_panel(
    s: &State,
    route: Route,
    cx: &Cx<State>,
    l: Layout,
    t: &'static Strings,
) -> El {
    let [top, right, bottom, left] = crate::safe_area(cx);
    let bottom = bottom.max(cx.keyboard_inset());
    let available = cx.window_width() - left - right;
    let narrow = available < 600.;
    let padding = if narrow { 16. } else { 28. };
    let margin = if narrow { 14. } else { 32. };
    let height = (cx.window_height() - top - bottom - if narrow { 24. } else { 48. }).max(100.);
    let preview = route == Route::Card && l.style == crate::Style::Liquid;
    let track = route.song(s);
    let limit = match route {
        Route::Track(_) => 1040.,
        _ if route.compact_panel(s) => 484.,
        Route::Eq => 1120.,
        Route::Card if preview => super::listener::card_panel_width(height),
        #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
        Route::OpenMusic => {
            if s.pages.music.files.is_empty() {
                520.
            } else {
                660.
            }
        }
        _ if track.is_some() => 920.,
        _ => 640.,
    };
    let width = (available - 2. * margin).min(limit * l.scale.max(1.));
    let inner = width - 2. * padding;
    let cover = route.wears_song(s, l).map(|i| s.cover_id(i));
    let l = match cover {
        Some(id) => l.song_sheet(id),
        None => {
            let l = route.palette(s, l, true);
            let background = if (l.style == crate::Style::Liquid
                && !matches!(route, Route::Editor(_)))
                || l.own_color()
            {
                l.surface()
            } else {
                // The cards of Material and HyperOS stand out from what is under them.
                Color::srgb(l.tokens().background)
            };
            Layout { background, ..l }
        }
    };
    let (l, content) = match route {
        Route::Card if preview => {
            super::listener::card_page(s, l, t, inner, super::listener::CardHost::Panel)
        }
        Route::Eq => (l, tools::equalizer(s, l, t, inner, height)),
        _ => (l, super::content(s, route, cx, l, t, inner)),
    };
    // Going from one tool to another keeps the panel and replaces what it holds.
    let part = col().key(format!("tool-{route:?}")).w_full().child(content);
    let content = crate::look::swapping(part, s.pages.swapped);
    let title_top = if narrow { 8. } else { 14. };
    let title_bottom = 10.;
    let header = || {
        row()
            .key("tool-header")
            .w_full()
            .center_y()
            .gap(8.)
            .px(if narrow { 8. } else { 16. })
            .pt(title_top)
            .pb(title_bottom)
            .child(super::page_back(l, t))
            .child(
                l.preference_label(route.title(t), 20., 660., l.primary)
                    .grow(1.)
                    .min_w(0.),
            )
            .children(collections::confirmation(s, route, l, t))
    };
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    let footer = (route == Route::OpenMusic && !s.pages.music.files.is_empty())
        .then(|| super::music::footer(s, l, t, width));
    #[cfg(any(target_os = "ios", target_os = "android", target_env = "ohos"))]
    let footer = None::<El>;
    // Let the title scroll away when a keyboard or large text leaves little room.
    let scroll_header = !preview && height < 220. * l.scale;
    let toolbar = if preview || scroll_header {
        0.
    } else {
        crate::look::ACTION_TARGET + title_top + title_bottom
    };
    let reserved = if footer.is_some() { 84. * l.scale } else { 0. };
    let body = col()
        .key("page-body")
        .w_full()
        .min_h(0.)
        .shrink()
        .max_h((height - toolbar - reserved).max(64.))
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .scroll_edge_fade(10.)
        .px(padding)
        .pt(if preview { padding } else { 0. })
        .pb(padding)
        .children(scroll_header.then(header))
        .child(content);
    let mut panel = col()
        .key("desktop-tool")
        .w(width)
        .max_h(height)
        .clip_rounded(30.)
        .continuous_corners()
        .fill(l.background)
        .border(1., l.primary.alpha(0.10))
        .shadow(18., 56., Color::BLACK.alpha(0.42));
    if preview {
        panel = super::listener::card_background(panel, l);
    } else if route == Route::Queue && cover.is_some() {
        panel = panel.gradient(l.background, l.queue_base());
    } else if let Some(id) = cover.filter(|_| {
        !l.own_color()
            && !s.settings.opaque
            && !cx.system_reduced_transparency()
            && !cx.system_increased_contrast()
    }) {
        // The cover lights the panel from above, too soft to compete with the text.
        panel = panel.child(
            el().key("tool-light")
                .absolute(0., -60.)
                .size(width, 300.)
                .pixels_fit(art::sleeve(id), rune::SurfaceFit::Fill)
                .blur(56.)
                .opacity(if l.dark { 0.34 } else { 0.22 })
                .inert(),
        );
    }
    let mut panel = panel
        .children((!preview && !scroll_header).then(header))
        .child(body)
        .children(footer)
        .modal_tx(true, State::leave)
        .on_back_gesture(|s: &mut State, event, tx| {
            if event == rune::BackGestureEvent::Committed {
                s.leave(tx);
            }
            true
        });
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    {
        panel = crate::dropped::target(panel);
    }
    let opener = match route {
        Route::Eq => Some("player-eq"),
        Route::Track(_) => Some("player-actions"),
        Route::Format(_) => Some("audio-format"),
        _ => None,
    };
    if let Some(opener) = opener.filter(|_| s.player.open && s.pages.stack.len() == 1) {
        panel = panel.focus_return(opener);
    }
    let reduced = cx.is_reduced_motion();
    let appears = |layer: El, effect: rune::Transition| {
        let effect = if reduced {
            rune::Transition::opacity()
        } else {
            effect
        };
        layer.transition(effect).transition_motion(
            crate::look::PANEL_SWITCH,
            rune::Curve::tween(0.15, rune::Easing::EASE_OUT),
        )
    };
    let panel = appears(
        panel,
        rune::Transition::scale(0.95).combined(rune::Transition::offset(0., 18.)),
    );
    appears(col(), rune::Transition::opacity())
        .key("secondary-page")
        .absolute(0., 0.)
        .w_full()
        .h_full()
        .pt(top)
        .pb(bottom)
        .pl(left)
        .pr(right)
        .center()
        .fill(Color::BLACK.alpha(if narrow { 0.66 } else { 0.50 }))
        .child(panel)
}

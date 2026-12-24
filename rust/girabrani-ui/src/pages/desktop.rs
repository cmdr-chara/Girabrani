//! Desktop collections and tools opened over the active page.
use super::{
    Layout, Route, State, Strings, art, collections, design, library, more, motion, player, tools,
};
use crate::held::{Holds, Target};
use rune::{Color, Cx, El, ScrollSpec, TextStyle, Tx, col, el, row};
use std::sync::Arc;

pub(crate) fn desktop_tool(
    s: &State,
    route: Route,
    cx: &Cx<State>,
    l: Layout,
    t: &'static Strings,
) -> El {
    let [top, right, bottom, left] = crate::safe_area(cx);
    let height = (cx.window_height() - top - bottom - 48.).max(180.);
    let width = (cx.window_width() - left - right - 64.).min(1180. * l.scale.max(1.));
    let track = match route {
        Route::Track(i) => Some(i),
        Route::Eq => s.player.has_session.then_some(s.selected),
        _ => unreachable!(),
    };
    let l = match track {
        Some(i) if l.theme.is_none() => l.album_palette(s.cover_id(i)),
        _ => l,
    };
    let content = match route {
        Route::Track(i) => collections::track(s, i, l, t, width - 56.),
        Route::Eq => tools::desktop_equalizer(s, l, t, height),
        _ => unreachable!(),
    };
    let header = row()
        .w_full()
        .center_y()
        .gap(12.)
        .px(18.)
        .py(14.)
        .child(
            l.back_button(t)
                .key("page-back")
                .press_on_return()
                .on_press(State::leave),
        )
        .child(
            l.home_label(route.title(t), 24., 690., l.primary)
                .grow(1.)
                .min_w(0.),
        );
    let body = col()
        .key("page-body")
        .w_full()
        .min_h(0.)
        .max_h((height - 76.).max(100.))
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .scroll_edge_fade(10.)
        .px(28.)
        .pb(28.)
        .child(content);
    let surface = l.background.mix(l.surface(), 0.22);
    let mut panel = col()
        .key("desktop-tool")
        .w(width)
        .radius(l.tokens().group_radius + 10.)
        .gradient(
            surface.mix(l.accent, if l.dark { 0.065 } else { 0.04 }),
            surface,
        )
        .border(1., l.primary.alpha(0.11))
        .shadow(12., 36., Color::BLACK.alpha(0.3))
        .child(header)
        .child(body)
        .modal_tx(true, State::leave)
        .on_back_gesture(|s: &mut State, event, tx| {
            if event == rune::BackGestureEvent::Committed {
                s.leave(tx);
            }
            true
        });
    if s.player.open && s.pages.stack.len() == 1 {
        panel = panel.focus_return(if route == Route::Eq {
            "player-eq"
        } else {
            "player-actions"
        });
    }
    let transition = if cx.is_reduced_motion() {
        rune::Transition::none()
    } else {
        rune::Transition::opacity()
    };
    col()
        .key("secondary-page")
        .absolute(0., 0.)
        .w_full()
        .h_full()
        .pt(top)
        .pb(bottom)
        .center()
        .fill(Color::BLACK.alpha(0.52))
        .child(panel)
        .mount_whole()
        .transition(transition)
        .transition_motion(
            rune::Curve::tween(0.16, rune::Easing::EASE_OUT),
            rune::Curve::tween(0.11, rune::Easing::EASE_OUT),
        )
}

pub(crate) fn desktop_collection(
    s: &State,
    route: Route,
    cx: &Cx<State>,
    l: Layout,
    t: &'static Strings,
    width: f32,
    reserved: f32,
) -> El {
    let pad = (width * 0.035).clamp(20., 46.);
    let room = width - 2. * pad;
    let side = (room * 0.27)
        .clamp(146., 238.)
        .min((cx.window_height() * 0.27).max(116.));
    let radius = l.tokens().player.radius.clamp(10., 22.);
    let index_page = matches!(route, Route::Facets(_) | Route::Folders);
    let mut bar = row()
        .w_full()
        .center_y()
        .gap(8.)
        .px(pad - 8.)
        .py(8.)
        .child(
            l.back_button(t)
                .key("page-back")
                .press_on_return()
                .on_press(State::leave),
        )
        .child(
            l.home_label(
                if route == Route::LocalTracks {
                    t.library
                } else {
                    route.title(t)
                },
                if index_page { 26. } else { 16. },
                if index_page { 700. } else { 600. },
                l.primary,
            )
            .grow(1.)
            .min_w(0.)
            .truncate(),
        );
    let panel = col().key("desktop-collection").pb(reserved + 6.);
    let scroll = col()
        .key("page-body")
        .w_full()
        .min_h(0.)
        .grow(1.)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .scroll_edge_fade(12.)
        .px(pad)
        .pb(16.);
    if index_page {
        let body = if route == Route::Facets(4) {
            collections::desktop_genres(s, l, t, room)
        } else {
            collections::browser(s, route, l, t, room)
        };
        return panel.child(bar).child(scroll.child(body));
    }
    let (ids, title, credit, cover) =
        match route {
            Route::Group(_, index) | Route::Release(index) => {
                let (title, credit, ids) = collections::detail(s, route, t);
                if !ids.is_empty() {
                    let scope = ids.clone();
                    bar = bar.child(l.bulk_action(t).on_press(
                        move |s: &mut State, tx: &mut Tx| s.edit_collection_tags(&scope, tx),
                    ));
                }
                let image = el().size(side, side).clip_rounded(radius);
                let cover = if matches!(route, Route::Release(_)) {
                    if let Some(&first) = art::release_tracks(index).first() {
                        let page = library::Page::Release(first);
                        bar = bar.child(
                            l.collection_pin(t, s.pages.pinned_collections.contains(&page))
                                .on_press(move |s: &mut State| library::toggle_pin(s, page)),
                        );
                    }
                    bar = bar.child(design::button(l, t));
                    l.release_image(image, s.release_cover(index), Some(index))
                        .child(motion::layer(s, cx))
                } else {
                    l.release_image(image, s.cover_id(index), None)
                };
                (ids, title, credit, cover)
            }
            Route::LocalTracks => {
                let count = girabrani_library::local_count();
                #[cfg(any(test, feature = "capture"))]
                let count = if count == 0 {
                    s.catalog.tracks().len()
                } else {
                    count
                };
                let ids: Vec<_> = (0..count).collect();
                // Choose four different albums, even when the files are grouped by release.
                let mut albums = Vec::new();
                let mut covers = Vec::new();
                for &i in &ids {
                    let album = library::album_key(i);
                    if !albums.contains(&album) {
                        albums.push(album);
                        covers.push(s.release_cover(i));
                        if covers.len() == 4 {
                            break;
                        }
                    }
                }
                (
                    ids,
                    t.local_tracks,
                    None,
                    l.playlist_art(&covers, side, radius),
                )
            }
            _ => unreachable!(),
        };
    let panel = panel.child(bar);
    if ids.is_empty() {
        return panel.child(l.home_label(t.empty, 16., 500., l.secondary).px(pad));
    }
    let heading = design::heading(s, route, title);
    let title_size = (room * 0.052).clamp(28., 44.) * l.scale;
    let actions = library::collection_actions(&ids, l, t, true, Some(room - side - 28.));
    let mut details = col().grow(1.).min_w(0.).gap(7.).child(
        l.masthead(&heading, l.home_font(TextStyle::new(title_size, 730.)))
            .key("desktop-collection-title"),
    );
    if let Some(credit) = credit {
        details = details.child(l.home_label(credit, 18., 600., l.accent));
    }
    details = details
        .child(l.home_label(&library::collection_meta(&ids, t), 14., 490., l.secondary))
        .child(actions.mt(12.));
    if heading.centered {
        details = details.center();
    }
    let hero = row()
        .key("collection-banner")
        .w_full()
        .center_y()
        .gap(26.)
        .pt(6.)
        .pb(26.)
        .child(
            cover
                .radius(radius)
                .shadow(7., 17., Color::BLACK.alpha(0.20)),
        )
        .child(details);
    let mut scroll = scroll.child(hero).child(table(
        s,
        l,
        t,
        ids.into(),
        room,
        !matches!(route, Route::Release(_)),
    ));
    if let Route::Release(index) = route {
        scroll = scroll.child(library::related(s, l, t, room, index));
    }
    let panel = panel.child(scroll);
    let tint = if route == Route::LocalTracks {
        l.accent.alpha(0.14)
    } else {
        l.primary.alpha(0.05)
    };
    panel.linear_gradient(std::f32::consts::PI, [(0., tint), (0.65, tint.alpha(0.))])
}

fn table(
    s: &State,
    l: Layout,
    t: &'static Strings,
    ids: Arc<[usize]>,
    width: f32,
    show_covers: bool,
) -> El {
    let album = show_covers && width >= 734. * l.scale;
    let artist = width >= 654. * l.scale;
    let time_width = 72. * l.scale;
    let column = |label: &str| l.home_label(label, 13., 590., l.secondary).truncate();
    let cell = |cell: El, share| cell.w(0.).min_w(0.).grow(share);
    let titles = row()
        .key("collection-columns")
        .w_full()
        .center_y()
        .h(36. * l.scale)
        .pl(12.)
        .pr(96.)
        .child(column("#").w(36.))
        .child(cell(
            row()
                .children(show_covers.then(|| el().w(50.)))
                .child(column(t.title)),
            1.4,
        ))
        .children(artist.then(|| cell(column(t.artist).pr(12.), 1.)))
        .children(album.then(|| cell(column(t.album).pr(12.), 1.)))
        .child(column(t.duration).w(time_width).align(rune::Align::End));
    let height = (54. * l.scale).max(54.) + if artist { 0. } else { 6. };
    let group = col().w_full().child(titles).child(l.divider(0.));
    library::track_rows(s, group, ids, height, move |group, s, at, ids| {
        let i = ids[at];
        let track = &s.catalog.tracks()[i];
        let credit = s.playback_credit(i);
        let selected = s.player.has_session && s.selected == i;
        let tint = if selected { l.accent } else { l.primary };
        let line = |text: &str| {
            l.home_label(text, 14., 480., l.secondary)
                .truncate()
                .pr(12.)
        };
        let name = col()
            .min_w(0.)
            .grow(1.)
            .gap(2.)
            .child(
                l.home_label(&track.title, 15., 590., tint)
                    .truncate()
                    .pr(12.),
            )
            .children((!artist).then(|| line(credit)));
        let title = row()
            .gap(12.)
            .center_y()
            .children(show_covers.then(|| {
                el().size(38., 38.)
                    .clip_rounded(6.)
                    .pixels(art::sleeve(s.cover_id(i)))
            }))
            .child(name);
        let tracks = ids.clone();
        let tap = row()
            .key(format!("detail-{i}"))
            .role("button")
            .focusable(true)
            .press_on_return()
            .label(format!("{}, {credit}", track.title))
            .min_w(0.)
            .grow(1.)
            .h(height)
            .center_y()
            .pl(12.)
            .child(
                l.home_label(
                    &(at + 1).to_string(),
                    13.,
                    530.,
                    if selected { tint } else { l.secondary },
                )
                .w(36.),
            )
            .child(cell(title, 1.4))
            .children(artist.then(|| cell(line(credit), 1.)))
            .children(album.then(|| cell(line(library::track_album(i)), 1.)))
            .child(
                l.home_label(
                    &player::time(girabrani_library::duration_ms(i) / 1000),
                    13.,
                    510.,
                    l.secondary,
                )
                .w(time_width)
                .align(rune::Align::End),
            )
            .on_press(move |s: &mut State| s.select_track(i, Some(tracks.to_vec())))
            .holds(Some(Target::Track(i)));
        let saved = s.favorites[i];
        let favorite = player::favorite(
            &format!("detail-save-{i}"),
            if saved { t.unfavorite } else { t.favorite },
            saved,
            l,
        )
        .size(44., 44.)
        .on_press(move |s: &mut State| s.toggle_favorite(i));
        group.child(
            row()
                .w_full()
                .h(height)
                .center_y()
                .radius(12.)
                .pr(4.)
                .a11y_selected(selected)
                .fill(l.accent.alpha(if selected { 0.14 } else { 0. }))
                .hover_fill(if selected {
                    l.accent.alpha(0.20)
                } else {
                    l.primary.alpha(0.062)
                })
                .child(tap)
                .child(favorite)
                .child(more(i, l, t)),
        )
    })
}

//! Desktop collections and tools opened over the active page.
#[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
use super::music;
use super::{
    Layout, Route, State, Strings, art, collections, design, library, more, motion, player,
    playlists, tools,
};
use crate::held::{Holds, Target};
use rune::{Color, Cx, El, ScrollSpec, TextStyle, Tx, col, el, row};
use std::sync::Arc;

/// The page under a panel.
pub(super) const BELOW: &str = "page-below";

pub(crate) fn desktop_tool(
    s: &State,
    route: Route,
    cx: &Cx<State>,
    l: Layout,
    t: &'static Strings,
) -> El {
    let [top, right, bottom, left] = crate::safe_area(cx);
    let height = (cx.window_height() - top - bottom - 48.).max(180.);
    let preview = route == Route::Card && l.style == crate::Style::Liquid;
    let track = route.song(s);
    let limit = match route {
        Route::Track(_) => 1040.,
        Route::Eq => 1120.,
        Route::Card if preview => super::listener::card_panel_width(height),
        #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
        Route::OpenMusic => 920.,
        _ if track.is_some() => 920.,
        _ => 640.,
    };
    let width = (cx.window_width() - left - right - 64.).min(limit * l.scale.max(1.));
    let cover = route.wears_song(s, l).map(|i| s.cover_id(i));
    let l = match cover {
        Some(id) => l.song_sheet(id),
        None => {
            let l = route.palette(s, l);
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
            super::listener::card_page(s, l, t, width - 56., super::listener::CardHost::Panel)
        }
        Route::Eq => (l, tools::equalizer(s, l, t, width - 56., height)),
        _ => (l, super::content(s, route, cx, l, t, width - 56.)),
    };
    // Going from one tool to another keeps the panel and replaces what it holds.
    let part = col().key(format!("tool-{route:?}")).w_full().child(content);
    let content = crate::look::swapping(part, s.pages.swapped);
    let header = || {
        row()
            .w_full()
            .center_y()
            .gap(8.)
            .px(16.)
            .pt(14.)
            .pb(10.)
            .child(
                l.back_button(t)
                    .key("page-back")
                    .press_on_return()
                    .on_press(State::leave),
            )
            .child(
                l.home_label(route.title(t), 20., 660., l.primary)
                    .grow(1.)
                    .min_w(0.),
            )
            .children(collections::confirmation(s, route, l, t))
    };
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    let footer = (route == Route::OpenMusic && !s.pages.music.files.is_empty())
        .then(|| music::footer(s, l, t, width));
    #[cfg(any(target_os = "ios", target_os = "android", target_env = "ohos"))]
    let footer = None::<El>;
    let toolbar = if preview { 0. } else { 72. };
    let reserved = if footer.is_some() { 84. * l.scale } else { 0. };
    let body = col()
        .key("page-body")
        .w_full()
        .min_h(0.)
        .max_h((height - toolbar - reserved).max(100.))
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .scroll_edge_fade(10.)
        .px(28.)
        .pt(if preview { 28. } else { 0. })
        .pb(28.)
        .child(content);
    let mut panel = col()
        .key("desktop-tool")
        .w(width)
        .clip_rounded(30.)
        .continuous_corners()
        .fill(l.background)
        .border(1., l.primary.alpha(0.10))
        .shadow(18., 56., Color::BLACK.alpha(0.42));
    if preview {
        panel = super::listener::card_background(panel, l);
    }
    if let Some(id) = cover.filter(|_| {
        !l.own_color()
            && !s.settings.opaque
            && !cx.system_reduced_transparency()
            && !cx.system_increased_contrast()
    }) {
        // The cover lights the panel from above, too soft to compete with the text.
        panel = panel.child(
            el().absolute(0., -60.)
                .size(width, 300.)
                .pixels_fit(art::sleeve(id), rune::SurfaceFit::Fill)
                .blur(56.)
                .opacity(if l.dark { 0.34 } else { 0.22 })
                .inert(),
        );
    }
    let mut panel = panel
        .children((!preview).then(header))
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
        .center()
        .fill(Color::BLACK.alpha(0.50))
        .child(panel)
}

/// Everything to do with one song: its cover, four shortcuts, and the rest as two lists.
pub(super) fn track_actions(s: &State, i: usize, l: Layout, t: &'static Strings, width: f32) -> El {
    use crate::{look, navigation, player as song, settings};
    // Leave room for the cover and two action columns, including their icons.
    let narrow = width < 684. * l.scale.max(1.);
    let title = &s.catalog.tracks()[i].title;
    let button = |key: &str| row().key(key);
    let open = |key: &str, route: Route| {
        button(key).on_press(move |s: &mut State, tx: &mut Tx| s.show(route, tx))
    };
    let (saved, pinned) = (s.favorites[i], s.pages.pins.contains(&i));
    let column = |key: &str, gap: f32| col().key(key).gap(gap).center();
    let shortcuts = vec![
        l.tool_tile(
            column("track-favorite", 9.).on_press(move |s: &mut State| s.toggle_favorite(i)),
            if saved {
                &song::HEART_FILLED
            } else {
                &song::HEART
            },
            if saved { t.unfavorite } else { t.favorite },
            saved,
        )
        .checked(saved),
        l.tool_tile(
            column("add-to-list", 9.)
                .on_press(move |s: &mut State, tx: &mut Tx| s.show(Route::Add(i), tx)),
            &super::ADD,
            t.add_to,
            false,
        ),
        l.tool_tile(
            column("pin", 9.).on_press(move |s: &mut State| s.toggle_pin(i)),
            &look::PIN,
            if pinned { t.unpin } else { t.pin },
            pinned,
        )
        .checked(pinned),
        l.tool_tile(
            column("page-Eq", 9.).on_press(|s: &mut State, tx: &mut Tx| s.show(Route::Eq, tx)),
            &settings::TUNE,
            t.eq,
            s.settings.gains != [0; 10],
        ),
    ];
    let link = |route: Route, symbol| {
        l.tool_row(
            open(&format!("page-{route:?}"), route),
            symbol,
            route.title(t),
            "",
        )
    };
    let about = vec![
        l.tool_row(
            open("online", Route::Online(Some(i))),
            &navigation::SEARCH,
            t.online,
            "",
        ),
        link(Route::Artwork(Some(i)), &super::PICTURE),
        link(Route::Tags(Some(i)), &look::EDIT),
        link(Route::Info(i), &super::INFO),
        link(Route::Visual, &super::WAVE),
    ];
    let mut playing = Vec::new();
    if s.player.open && i == s.selected {
        playing.push(l.tool_row(
            button("player-view").on_press(State::pick_player_view),
            &library::ALBUM,
            t.player_view,
            t.player_views[s.settings.player_view as usize],
        ));
        playing.push(l.tool_row(
            button("player-style").on_press(State::next_style),
            &look::PALETTE,
            t.switch,
            l.tokens().name,
        ));
    }
    if i == s.selected {
        let pos = s.player.elapsed().min(girabrani_library::duration_ms(i));
        let (step, points) = collections::loop_step(s, t);
        playing.push(l.tool_row(
            button("loop-ab").on_press(move |s: &mut State, tx: &mut Tx| s.step_loop(i, tx)),
            &super::LOOP,
            step,
            &points,
        ));
        playing.push(
            l.tool_row(
                button("bookmark").on_press(move |s: &mut State| s.add_mark(i, pos)),
                &super::BOOKMARK,
                t.add_mark,
                &player::time(pos / 1000),
            )
            .disabled(s.pages.marked.contains(&(i, pos))),
        );
    } else {
        playing.push(l.tool_row(
            button("play-next").on_press(move |s: &mut State, tx: &mut Tx| {
                s.insert_next(&[i]);
                s.leave(tx);
            }),
            &crate::held::NEXT_UP,
            t.next_up,
            "",
        ));
        playing.push(l.tool_row(
            button("enqueue").on_press(move |s: &mut State, tx: &mut Tx| {
                s.enqueue(&[i]);
                s.leave(tx);
            }),
            &song::LIST,
            t.enqueue,
            "",
        ));
    }
    let count = s.pages.marked.iter().filter(|(id, _)| *id == i).count();
    playing.push(l.tool_row(
        open("track-marks", Route::TrackMarks(i)),
        &song::LIST,
        t.marks,
        &count.to_string(),
    ));
    playing.push(link(Route::Output, &super::SPEAKER));
    if narrow {
        let plain = s.player.open && i == s.selected && s.plain_player();
        return col()
            .key("action-summary")
            .w_full()
            .gap(14.)
            .child(l.track_header(s.cover_id(i), title, s.playback_credit(i), width))
            .child(player::rating_picker(s, i, l, t, false))
            // This player keeps its tools here.
            .children(plain.then(|| player::utilities(s, l, t, width)))
            // Two by two, so every name fits.
            .child(crate::look::pairs(shortcuts))
            .child(l.preference_group(playing, 47.))
            .child(l.preference_group(about, 47.));
    }
    let side = (width * 0.25).clamp(220., 260.);
    let summary = col()
        .key("action-summary")
        .w(side.max(228. * l.scale))
        .gap(4.)
        .child(
            el().size(side, side)
                .clip_rounded(22.)
                .continuous_corners()
                .shadow(8., 26., Color::BLACK.alpha(0.30))
                .pixels(art::tile(s.cover_id(i))),
        )
        .child(
            l.home_label(title, 25., 720., l.primary)
                .max_lines(2)
                .pt(16.),
        )
        .child(
            l.home_label(s.playback_credit(i), 16., 490., l.primary.alpha(0.68))
                .max_lines(2),
        )
        .child(player::rating_picker(s, i, l, t, false).mt(8.));
    let list = |rows: Vec<El>| col().w(0.).min_w(0.).grow(1.).children(rows);
    row().w_full().gap(32.).child(summary).child(
        col()
            .w(0.)
            .min_w(0.)
            .grow(1.)
            .gap(18.)
            .child(row().w_full().gap(10.).children(shortcuts))
            .child(
                row()
                    .w_full()
                    .gap(18.)
                    .child(list(about))
                    .child(list(playing)),
            ),
    )
}

pub(super) fn toolbar_button(l: Layout, key: &str, name: &str, symbol: &'static rune::Icon) -> El {
    el().key(key)
        .size(44., 44.)
        .center()
        .radius(22.)
        .role("button")
        .focusable(true)
        .press_on_return()
        .label(name)
        .hover_fill(l.primary.alpha(0.08))
        .press_fill(l.primary.alpha(0.13))
        .child(rune::icon(symbol, 19.).color(l.secondary))
}

fn playlist_toolbar(
    mut bar: El,
    s: &State,
    l: Layout,
    t: &Strings,
    index: usize,
    ids: &[usize],
) -> El {
    let flat = l.style == crate::Style::Liquid;
    if !ids.is_empty() && ids.iter().all(|&id| id < girabrani_library::local_count()) {
        bar = bar.child(playlists::export_button(s, l, t, index, flat));
    }
    let action = |key: &str, name: &str, symbol, route| {
        let button = if flat {
            toolbar_button(l, key, name, symbol)
        } else {
            l.action(
                row().key(key).role("button").focusable(true).label(name),
                symbol,
            )
        };
        button.on_press(move |s: &mut State, tx: &mut Tx| s.show(route, tx))
    };
    let design = if flat {
        action(
            "customize-page",
            t.customize,
            &design::PALETTE,
            Route::Design,
        )
    } else {
        design::button(l, t)
    };
    bar.child(design)
        .child(action(
            "edit-list",
            t.edit,
            &crate::look::EDIT,
            Route::Editor(Some(index)),
        ))
        .child(action(
            "delete-list",
            t.delete,
            &crate::held::TRASH,
            Route::Delete(index),
        ))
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
    let playlist = matches!(route, Route::List(_));
    let low = playlist && cx.window_height() < 620.;
    let side = if low {
        120.
    } else if playlist {
        (room * 0.29)
            .clamp(144., 260.)
            .min(cx.window_height() * 0.28)
    } else {
        (room * 0.27)
            .clamp(146., 238.)
            .min((cx.window_height() * 0.27).max(116.))
    };
    let radius = l.tokens().player.radius.clamp(10., 22.);
    let index_page = matches!(
        route,
        Route::Facets(_)
            | Route::Folders
            | Route::Browse
            | Route::Lists
            | Route::Ratings
            | Route::Stats
            | Route::Marks
    );
    let back = if playlist && l.style == crate::Style::Liquid {
        toolbar_button(l, "page-back", t.back, &crate::look::BACK)
    } else {
        l.back_button(t).key("page-back").press_on_return()
    };
    let mut bar = row()
        .key("collection-toolbar")
        .w_full()
        .center_y()
        .gap(if playlist { 0. } else { 8. })
        .px(if playlist { pad - 12. } else { pad - 8. })
        .py(if low { 2. } else { 8. })
        .child(back.on_press(State::leave))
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
    // One body at a time answers to the key that pages restore their scroll by.
    let scroll = col()
        .key(if s.pages.current() == Some(route) {
            "page-body"
        } else {
            BELOW
        })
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
            super::content(s, route, cx, l, t, room)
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
                    // Switching the scroll key under a tool must not lift the album above the player.
                    l.release_image(image, s.release_cover(index), Some(index))
                        .matched_in_place()
                        .child(motion::layer(s, cx))
                } else {
                    l.release_image(image, s.cover_id(index), None)
                };
                (ids, title, credit, cover)
            }
            Route::List(index) => {
                let list = &s.pages.lists[index];
                let ids = s.playlist_ids(list);
                bar = playlist_toolbar(bar, s, l, t, index, &ids);
                let covers: Vec<_> = ids.iter().take(4).map(|&i| s.cover_id(i)).collect();
                let cover = el()
                    .size(side, side)
                    .clip_rounded(radius)
                    .child(l.playlist_art(&covers, side, radius))
                    .child(motion::layer(s, cx));
                (ids, list.name.as_str(), None, cover)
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
        return panel
            .child(
                l.home_label(title, 34., 730., l.primary)
                    .px(pad)
                    .pt(6.)
                    .pb(10.),
            )
            .child(l.home_label(t.empty, 16., 500., l.secondary).px(pad));
    }
    let heading = design::heading(s, route, title);
    let title_size = if low {
        32.
    } else if playlist {
        (room * 0.072).clamp(34., 64.)
    } else {
        (room * 0.052).clamp(28., 44.)
    } * l.scale;
    let actions = if playlist {
        collections::playback(
            &ids,
            l,
            t,
            room - side - 26.,
            collections::Playback::DesktopPlaylist,
        )
    } else {
        library::collection_actions(&ids, l, t, true, Some(room - side - 28.))
    };
    let mut details = col().grow(1.).min_w(0.).gap(7.).child(
        l.masthead(&heading, l.home_font(TextStyle::new(title_size, 730.)))
            .key("desktop-collection-title"),
    );
    if let Some(credit) = credit {
        details = details.child(l.home_label(credit, 18., 600., l.accent));
    }
    details = details
        .child(l.home_label(&library::collection_meta(&ids, t), 14., 490., l.secondary))
        .child(actions.mt(if low { 2. } else { 12. }));
    if let Some(message) = s.pages.playlist_transfer.message(t) {
        details = details.child(l.home_label(&message, 14., 490., l.secondary));
    }
    if heading.centered {
        details = details.center();
    }
    let hero = row()
        .key("collection-banner")
        .w_full()
        .center_y()
        .gap(26.)
        .pt(if low { 4. } else { 6. })
        .pb(if low { 4. } else { 26. })
        .child(
            cover
                .radius(radius)
                .shadow(7., 17., Color::BLACK.alpha(0.20)),
        )
        .child(details);
    let wash = (playlist && l.tint.is_none() && !l.own_color())
        .then(|| art::palette(s.cover_id(ids[0])).dominant_seed());
    let mut scroll = scroll
        .child(hero)
        .child(table(s, l, t, ids.into(), room, route));
    if let Route::Release(index) = route {
        scroll = scroll.child(library::related(s, l, t, room, index));
    }
    let panel = panel.child(scroll);
    if let Some([hue, saturation]) = wash {
        let (base, max_saturation, lightness) = if l.dark {
            (0x222225, 36, 24)
        } else {
            (0xfcfcfd, 68, 89)
        };
        let base = if l.style == crate::Style::Liquid {
            Color::srgb(base)
        } else {
            l.background
        };
        let color = Color::srgb(girabrani_themes::hsl(
            hue,
            saturation.min(max_saturation),
            lightness,
        ));
        // Fade to the table color at the end of the banner, even in tall windows.
        return panel.radial_gradient(
            [(pad + side / 2.) / width, 0.],
            [width * 1.05, side + if low { 54. } else { 88. }],
            [(0., color), (0.48, base.mix(color, 0.67)), (1., base)],
        );
    }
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
    route: Route,
) -> El {
    let show_covers = !matches!(route, Route::Release(_));
    let playlist = matches!(route, Route::List(_));
    let album = show_covers && width >= 734. * l.scale;
    let artist = width >= 654. * l.scale;
    let time_width = 72. * l.scale;
    let number_width = (l.number_width(ids.len()) + 8.).max(36.);
    let column = |label: &str| l.home_label(label, 13., 590., l.secondary).truncate();
    let cell = |cell: El, share| cell.w(0.).min_w(0.).grow(share);
    let titles = row()
        .key("collection-columns")
        .w_full()
        .center_y()
        .h(if playlist { 30. } else { 36. } * l.scale)
        .pl(12.)
        .pr(96.)
        .child(column("#").w(number_width).shrink_by(0.))
        .child(cell(
            row()
                .children(show_covers.then(|| el().w(50.)))
                .child(column(t.title)),
            1.4,
        ))
        .children(artist.then(|| cell(column(t.artist).pr(12.), 1.)))
        .children(album.then(|| cell(column(t.album).pr(12.), 1.)))
        .child(column(t.duration).w(time_width).align(rune::Align::End));
    let height = if playlist {
        48. * l.scale.max(1.)
    } else {
        (54. * l.scale).max(54.) + if artist { 0. } else { 6. }
    };
    let group = col()
        .w_full()
        .child(titles)
        .children((!playlist).then(|| l.divider(0.)));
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
                .w(number_width)
                .max_lines(1)
                .shrink_by(0.),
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
        let background = if playlist {
            l.playlist_row_color(at, selected)
        } else {
            l.accent.alpha(if selected { 0.14 } else { 0. })
        };
        group.child(
            row()
                .w_full()
                .h(height)
                .center_y()
                .radius(if playlist { 8. } else { 12. })
                .pr(4.)
                .a11y_selected(selected)
                .fill(background)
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

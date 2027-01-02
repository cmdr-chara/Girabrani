//! Desktop collections and tools for individual tracks.
use super::panel::BELOW;
use super::{
    Layout, Route, State, Strings, art, collections, design, library, more, motion, player,
    playlists,
};
use crate::held::Holds;
use rune::{Color, Cx, El, ScrollSpec, TextStyle, Tx, col, el, row};
use std::sync::Arc;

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
    // Fit the action names in the space left by the artwork, even when
    // system text scaling turns the two-column tiles into full-width rows.
    let side = (width * 0.25).clamp(5. * look::ACTION_TARGET, 260.);
    let summary_width = side.max(228. * l.scale);
    let room = if narrow {
        width
    } else {
        width - summary_width - 32.
    };
    let tile = 120. * l.scale;
    let stacked = room < tile * 2. + 10.;
    let slot = |key: &str| if stacked { row() } else { col() }.key(key);
    let shortcut = |button: El, icon: &'static rune::Icon, name: &str, active: bool| {
        let filled = active && l.style == crate::Style::Material;
        let ink = if filled {
            look::playback_ink(l.accent)
        } else {
            l.accent
        };
        let button = if stacked {
            let tint = if active { ink } else { l.primary };
            Layout { primary: tint, ..l }
                .tool_row(button, icon, name, "")
                .min_h(64.)
                .fill(if active {
                    l.accent.alpha(0.20)
                } else {
                    l.primary.alpha(0.07)
                })
        } else {
            Layout { accent: ink, ..l }
                .tool_tile(button, icon, name, active)
                .min_h(76.)
                .py(10.)
                .gap(6.)
        };
        if filled {
            button
                .radius(32.)
                .fill(l.accent)
                .hover_fill(l.accent.mix(ink, 0.10))
                .press_fill(l.accent.mix(ink, 0.16))
        } else {
            button
        }
    };
    let shortcuts = vec![
        shortcut(
            slot("track-favorite").on_press(move |s: &mut State| s.toggle_favorite(i)),
            if saved {
                &song::HEART_FILLED
            } else {
                &song::HEART
            },
            if saved { t.unfavorite } else { t.favorite },
            saved,
        )
        .checked(saved),
        shortcut(
            slot("add-to-list")
                .on_press(move |s: &mut State, tx: &mut Tx| s.show(Route::Add(i), tx)),
            &super::ADD,
            t.add_to,
            false,
        ),
        shortcut(
            slot("pin").on_press(move |s: &mut State| s.toggle_pin(i)),
            &look::PIN,
            if pinned { t.unpin } else { t.pin },
            pinned,
        )
        .checked(pinned),
        shortcut(
            slot("page-Eq").on_press(|s: &mut State, tx: &mut Tx| s.show(Route::Eq, tx)),
            &settings::TUNE,
            t.eq,
            s.settings.gains != [0; 10],
        ),
    ];
    let shortcuts = if stacked {
        col().w_full().gap(6.).children(shortcuts)
    } else if narrow || room < tile * 4. + 30. {
        look::pairs(shortcuts)
    } else {
        row().w_full().gap(10.).children(shortcuts)
    };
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
    let section = |name: &str, items: Vec<El>| {
        col()
            .w_full()
            .gap(6.)
            .child(super::section(name, l))
            .child(l.preference_group(items, 47.))
    };
    let playback = section(t.playback, playing);
    let song = section(t.song, about);
    let rating = player::rating_picker(s, i, l, t, false);
    if narrow {
        let plain = s.player.open && i == s.selected && s.plain_player();
        return col()
            .key("action-summary")
            .w_full()
            .gap(12.)
            .child(l.track_header(
                s.cover_id(i),
                title,
                s.playback_credit(i),
                width,
                Some(rating),
            ))
            .children(plain.then(|| player::utilities(s, l, t, width)))
            .child(shortcuts)
            .child(playback)
            .child(song);
    }
    let summary = l
        .track_sidebar(s.cover_id(i), title, s.playback_credit(i), side)
        .key("action-summary")
        .w(summary_width)
        .child(rating.mt(8.));
    row().w_full().gap(32.).child(summary).child(
        col()
            .w(0.)
            .min_w(0.)
            .grow(1.)
            .gap(18.)
            .child(shortcuts)
            .child(
                row()
                    .w_full()
                    .gap(18.)
                    .child(playback.w(0.).grow(1.).min_w(0.))
                    .child(song.w(0.).grow(1.).min_w(0.)),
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
    can_export: bool,
) -> El {
    let flat = l.style == crate::Style::Liquid;
    if can_export {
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
    (dock, reserved): (crate::navigation::DockLayout, f32),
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
    let panel = col().key("desktop-collection");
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
    let (panel, scroll) = if dock.minimal && dock.mini_height > 0. {
        (
            panel,
            dock.scroll_under_dock(scroll.pb(reserved + 16.), reserved),
        )
    } else {
        (panel.pb(reserved + 6.), scroll)
    };
    if index_page {
        let body = if route == Route::Facets(4) {
            collections::desktop_genres(s, l, t, room)
        } else {
            super::content(s, route, cx, l, t, room)
        };
        return panel.child(bar).child(scroll.child(body));
    }
    let mut playlist_duration = None;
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
                (Arc::from(ids), title, credit, cover)
            }
            Route::List(index) => {
                let list = &s.pages.lists[index];
                let detail = s.playlist_detail(list);
                playlist_duration = Some(detail.duration);
                let ids = detail.ids;
                bar = playlist_toolbar(bar, s, l, t, index, detail.can_export);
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
                    ids.into(),
                    t.local_tracks,
                    None,
                    l.playlist_art(&covers, side, radius),
                )
            }
            _ => unreachable!(),
        };
    let panel = panel.child(bar);
    let heading = design::heading(s, route, title);
    if ids.is_empty() {
        return panel
            .child(
                col()
                    .w_full()
                    .gap(7.)
                    .child(l.masthead(&heading, l.home_font(TextStyle::new(34. * l.scale, 730.))))
                    .children(l.byline(&heading, credit, true))
                    .px(pad)
                    .pt(6.)
                    .pb(10.),
            )
            .child(l.home_label(t.empty, 16., 500., l.secondary).px(pad));
    }
    let title_size = if low {
        32.
    } else if playlist {
        (room * 0.063).clamp(34., 54.)
    } else {
        (room * 0.052).clamp(28., 44.)
    } * l.scale;
    let span = if playlist && !low && l.show_vinyl && room >= 660. * l.scale.max(1.) {
        side * l.playing_reach()
    } else {
        side
    };
    let actions = if playlist {
        collections::playback(
            &ids,
            l,
            t,
            room - span - 26.,
            collections::Playback::DesktopPlaylist,
        )
    } else {
        library::collection_actions(&ids, l, t, true, Some(room - side - 28.))
    };
    let mut details = col().grow(1.).min_w(0.).gap(7.).child(
        l.masthead(&heading, l.home_font(TextStyle::new(title_size, 730.)))
            .key("desktop-collection-title"),
    );
    details = details.children(l.byline(&heading, credit, true));
    let meta = if matches!(route, Route::Release(_)) {
        library::release_meta(s, &ids, t)
    } else if let Some(duration) = playlist_duration {
        library::duration_label(ids.len(), duration, t)
    } else {
        library::collection_meta(&ids, t)
    };
    details = details
        .child(l.home_label(&meta, 14., 490., l.secondary))
        .child(actions.mt(if low { 2. } else { 12. }));
    if let Some(message) = s.pages.playlist_transfer.message(t) {
        details = details.child(l.home_label(&message, 14., 490., l.secondary));
    }
    if heading.centered {
        details = details.center();
    }
    let cover = cover
        .radius(radius)
        .shadow(7., 17., Color::BLACK.alpha(0.20));
    let cover = if span > side {
        l.record_sleeve(cover, s.cover_id(ids[0]), side, span)
    } else {
        cover
    };
    let hero = row()
        .key("collection-banner")
        .w_full()
        .items_end()
        .gap(26.)
        .pt(if low { 4. } else { 6. })
        .pb(if low { 4. } else { 26. })
        .child(cover)
        .child(details);
    // Use the already resolved playlist instead of collecting its tracks a second time.
    let wash = if playlist {
        Some(s.cover_id(ids[0]))
    } else {
        route.cover(s)
    };
    let mut scroll = scroll
        .child(hero)
        .child(desktop_table(s, l, t, ids, room, Some(route)));
    if let Route::Release(index) = route {
        scroll = scroll.child(library::related(s, l, t, room, index));
    }
    let panel = panel.child(scroll);
    if let Some(cover) = wash {
        return l.desktop_wash(
            panel,
            cover,
            (pad + side / 2.) / width,
            [width, side + if low { 88. } else { 164. }],
        );
    }
    let tint = if route == Route::LocalTracks {
        l.accent.alpha(0.14)
    } else {
        l.primary.alpha(0.05)
    };
    panel.linear_gradient(std::f32::consts::PI, [(0., tint), (0.65, tint.alpha(0.))])
}

/// The library album has no route. Keep its saved shortcuts and play queue
/// while sharing column widths, density and artwork with opened collections.
pub(crate) fn desktop_table(
    s: &State,
    l: Layout,
    t: &'static Strings,
    ids: Arc<[usize]>,
    width: f32,
    route: Option<Route>,
) -> El {
    let show_covers = !matches!(route, None | Some(Route::Release(_)));
    let compact = !show_covers || matches!(route, Some(Route::List(_)));
    let rating = route.is_none() && s.order == girabrani_library::Sort::Rating;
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
        .h(if compact { 30. } else { 36. } * l.scale)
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
        .child(
            column(if rating { t.ratings } else { t.duration })
                .w(time_width)
                .align(rune::Align::End),
        );
    let height = if compact {
        48. * l.scale.max(1.)
    } else {
        (54. * l.scale).max(54.) + if artist { 0. } else { 6. }
    };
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
        let value = if rating {
            format!("{}/5", s.ratings[i])
        } else {
            player::time(girabrani_library::duration_ms(i) / 1000)
        };
        let number = if selected && show_covers && s.status != girabrani_platform::Status::Failed {
            row().center_y().child(l.track_marker(s.status))
        } else {
            let text = if show_covers {
                (at + 1).to_string()
            } else {
                format!("{:02}", library::track_number(i, at))
            };
            l.home_label(&text, 13., 530., if selected { tint } else { l.secondary })
                .max_lines(1)
        };
        let tap = if route.is_some() {
            let tracks = ids.clone();
            row()
                .key(format!("detail-{i}"))
                .on_press(move |s: &mut State| s.select_track(i, Some(tracks.to_vec())))
        } else {
            row()
                .key(track.key.clone())
                .on_press(move |s: &mut State| s.select_track(i, None))
        }
        .role("button")
        .focusable(true)
        .press_on_return()
        .label(format!("{}, {credit}", track.title))
        .min_w(0.)
        .grow(1.)
        .h(height)
        .center_y()
        .pl(12.)
        .child(number.w(number_width).shrink_by(0.))
        .child(cell(title, 1.4))
        .children(artist.then(|| cell(line(credit), 1.)))
        .children(album.then(|| cell(line(library::track_album(i)), 1.)))
        .child(
            l.home_label(&value, 13., 510., l.secondary)
                .w(time_width)
                .align(rune::Align::End),
        )
        .draggable_track(i);
        let saved = s.favorites[i];
        let save = if route.is_some() {
            format!("detail-save-{i}")
        } else {
            format!("save-{i}")
        };
        let favorite = player::favorite(
            &save,
            if saved { t.unfavorite } else { t.favorite },
            saved,
            l,
        )
        .size(44., 44.)
        .on_press(move |s: &mut State| s.toggle_favorite(i));
        let item = if route.is_none() {
            row().key(format!("result-{i}"))
        } else {
            row()
        };
        group.child(
            l.song_line(item, selected)
                .w_full()
                .h(height)
                .center_y()
                .radius(if compact { 8. } else { 12. })
                .pr(4.)
                .a11y_selected(selected)
                .child(tap)
                .child(favorite)
                .child(more(i, l, t)),
        )
    })
}

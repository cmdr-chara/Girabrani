use super::*;
use std::sync::Arc;

mod editor;
mod folders;
mod smart;

pub(super) enum Playback {
    Collection,
    Playlist,
    DesktopPlaylist,
}

pub(super) fn playback(
    ids: &Arc<[usize]>,
    l: Layout,
    t: &Strings,
    width: f32,
    mode: Playback,
) -> El {
    let desktop = matches!(mode, Playback::DesktopPlaylist);
    let button = |key: &str, shuffle| {
        let tracks = ids.clone();
        row().key(key).on_press(move |s: &mut State| {
            if s.play_collection(tracks.to_vec(), shuffle) && !desktop {
                s.pages.clear();
                s.player.expand();
            }
        })
    };
    let (play, shuffle) = if desktop {
        ("play-album", "shuffle-album")
    } else {
        ("play-list", "shuffle-list")
    };
    let play = button(play, false);
    let shuffle = button(shuffle, true);
    let width = if desktop {
        width.min(344. * l.scale.max(1.))
    } else {
        width
    };
    let actions = if l.style == crate::Style::Liquid && !matches!(mode, Playback::Collection) {
        l.playlist_buttons(t, play, shuffle, width - 56.)
    } else {
        l.collection_actions(t, play, shuffle, Some(width - 56.), false)
    };
    let actions = library::with_selection(actions, ids, l, t);
    if desktop { actions.w(width) } else { actions }
}

pub(super) fn track_selection(s: &State, l: Layout, t: &Strings) -> El {
    let choices = &s.pages.track_choices;
    let count = choices.iter().filter(|(_, checked)| *checked).count();
    let all = count == choices.len();
    let can_queue = choices
        .iter()
        .any(|&(id, checked)| checked && (!s.player.has_session || id != s.selected));
    let next = entry("selection-next", t.next_up, l)
        .disabled(!s.player.has_session || !can_queue)
        .on_press(|s: &mut State, tx: &mut Tx| {
            s.insert_next(&s.pages.chosen_tracks());
            s.leave(tx);
        });
    let add = entry("selection-add", t.enqueue, l)
        .disabled(!can_queue)
        .on_press(|s: &mut State, tx: &mut Tx| {
            s.enqueue(&s.pages.chosen_tracks());
            s.leave(tx);
        });
    let playlist = Route::AddSelection
        .link("selection-playlist", l, t)
        .disabled(count == 0);
    let toggle = entry(
        "selection-toggle",
        if all { t.select_none } else { t.select_all },
        l,
    )
    .on_press(move |s: &mut State| {
        for (_, checked) in &mut s.pages.track_choices {
            *checked = !all;
        }
    })
    .child(l.preference_label(
        &format!("{count}/{}", choices.len()),
        15.,
        550.,
        l.secondary,
    ));
    let songs = library::track_rows(
        s,
        l.song_group(),
        choices.iter().map(|&(id, _)| id).collect(),
        l.height,
        move |rows, s, position, ids| {
            let id = ids[position];
            let item = track_choice(s, l, id, s.pages.track_choices[position].1)
                .key(format!("choose-track-{id}"))
                .on_press(move |s: &mut State| s.pages.track_choices[position].1 ^= true);
            l.append_song(rows, position, item)
        },
    );
    col()
        .key("track-selection")
        .w_full()
        .gap(8.)
        .child(l.settings_group(vec![next, add, playlist], 16.))
        .child(toggle)
        .child(songs)
}

fn track_choice(s: &State, l: Layout, id: usize, checked: bool) -> El {
    let cover = el()
        .size(44., 44.)
        .radius(7.)
        .pixels(art::sleeve(s.cover_id(id)));
    l.media_row(
        &s.catalog.tracks()[id].title,
        Some(&s.track_credit(id)),
        cover,
    )
    .role("checkbox")
    .checked(checked)
    .px(12.)
    .child(l.radio(checked))
}

#[cfg(test)]
#[test]
fn large_selection_mounts_only_nearby_choices_and_keeps_edits_after_scrolling() {
    use crate::tests::{album_runtime, tap};
    let mut rt = album_runtime(390., 844., 1.);
    rt.update(|s, tx| {
        s.catalog = girabrani_library::Catalog::fixture(1000);
        s.ratings.items.resize(1000, 0);
        s.favorites.items.resize(1000, false);
        s.pages.covers.items.resize(1000, None);
        s.pages.artwork.saved.items.resize(1000, None);
        s.query = Default::default();
        s.tab = crate::Tab::Library;
        s.collection = library::Page::Songs;
        s.pages.select_tracks(&(0..1000).collect::<Vec<_>>());
        s.show(Route::SelectTracks, tx);
    });
    rt.frame(1. / 120.);
    assert!(rt.find("choose-track-999").is_none());
    tap(&mut rt, "choose-track-0");
    rt.update(|_, tx| tx.scroll_to_instant("page-body", 0., 5000.));
    rt.frame(1. / 120.);
    assert!(rt.scroll_offset_f64("page-body").unwrap().1 > 4000.);
    assert!(rt.find("choose-track-0").is_none());
    rt.update(|_, tx| tx.scroll_to_instant("page-body", 0., 0.));
    rt.frame(1. / 120.);
    assert!(!rt.state.pages.track_choices[0].1);
    tap(&mut rt, "choose-track-0");
    assert!(rt.state.pages.track_choices[0].1);
}

fn songs(s: &State, l: Layout, t: &Strings, ids: impl Into<std::sync::Arc<[usize]>>) -> El {
    let label = t.more;
    library::track_rows(
        s,
        l.song_group(),
        ids.into(),
        l.height,
        move |group, s, position, ids| {
            let i = ids[position];
            let mut item = row().w_full().center_y().child(
                el().min_w(0.)
                    .grow(1.)
                    .child(crate::track_row(s, i, l).key(format!("detail-{i}"))),
            );
            // Keep the smart-list preview from opening a nested editor over this draft.
            if !matches!(s.pages.current(), Some(Route::Editor(_))) {
                item = item.child(more_button(i, l, label));
            } else {
                item = item.child(
                    crate::label(&player::time(duration_ms(i) / 1000), 14., 450., l.secondary)
                        .pr(16.),
                );
            }
            l.append_song(group, position, item)
        },
    )
}

fn facet<'a>(s: &'a State, k: usize, i: usize, t: &Strings) -> &'a str {
    let value = match k {
        0 => t.artist_name(library::album_artist(s, i)),
        1 => s.pages.years[i].as_str(),
        2 => s.pages.composers[i].as_str(),
        5 => t.artist_name(s.catalog.artist(i)),
        4 => girabrani_library::local_track(i)
            .and_then(|track| track.genre.as_deref())
            .unwrap_or(""),
        _ => girabrani_library::local_track(i)
            .and_then(|track| track.path.parent())
            .and_then(|path| path.file_name())
            .and_then(|name| name.to_str())
            .unwrap_or(library::ALBUM_TITLE),
    };
    if value.is_empty() { t.unknown } else { value }
}

fn group_key<'a>(
    s: &'a State,
    k: usize,
    i: usize,
    t: &'a Strings,
) -> (&'a str, Option<&'static std::path::Path>) {
    let folder = if k == 3 {
        girabrani_library::local_track(i).and_then(|track| track.path.parent())
    } else {
        None
    };
    let key = match k {
        0 => library::album_artist(s, i),
        5 => s.catalog.artist(i),
        _ => facet(s, k, i, t),
    };
    (key, folder)
}

// Both layouts must play and edit the same filtered tracks, in the same order.
pub(super) fn detail<'a>(
    s: &'a State,
    route: Route,
    t: &Strings,
) -> (&'a str, Option<&'static str>, Vec<usize>) {
    let all = s.library_ids();
    match route {
        Route::Release(index) => {
            let key = library::album_key(index);
            let mut ids: Vec<_> = all.filter(|&i| library::album_key(i) == key).collect();
            library::sort_album(&mut ids);
            let credit = library::album_credit(key, s, &ids, t);
            (key.title, Some(credit), ids)
        }
        Route::Group(k, index) => {
            let key = group_key(s, k, index, t);
            let ids = all.filter(|&i| group_key(s, k, i, t) == key).collect();
            (facet(s, k, index, t), None, ids)
        }
        _ => unreachable!(),
    }
}

fn groups<'a>(s: &'a State, k: usize, t: &'a Strings) -> impl Iterator<Item = Vec<usize>> + 'a {
    let mut groups = std::collections::BTreeMap::new();
    for i in s.library_ids() {
        groups
            .entry(group_key(s, k, i, t))
            .or_insert_with(Vec::new)
            .push(i);
    }
    groups.into_values()
}

pub(super) fn desktop_genres(s: &State, l: Layout, t: &'static Strings, width: f32) -> El {
    let genres: Vec<_> = groups(s, 4, t).map(|ids| (ids[0], ids.len())).collect();
    if genres.is_empty() {
        return note(t.empty, l);
    }
    let gap = 14.;
    let columns = (((width + gap) / (214. * l.scale)).floor() as usize).clamp(1, 6);
    let cell = (width + gap) / columns as f32 - gap;
    let height = (cell * 0.6).clamp(124., 176.) * l.scale.max(1.);
    let rows = genres.len().div_ceil(columns);
    let line = move |s: &State, at: usize, genres: &[(usize, usize)]| {
        let mut line = row().w_full().gap(gap).pb(gap);
        for &(i, count) in genres.iter().skip(at * columns).take(columns) {
            let name = facet(s, 4, i, t);
            let summary = library::song_count(count, t);
            line = line.child(
                l.genre_tile(name, s.cover_id(i))
                    .key(format!("group-{i}"))
                    .size(cell, height)
                    .label(format!("{name}, {summary}"))
                    .child(
                        l.home_label(&summary, 14., 520., rune::Color::WHITE.alpha(0.86))
                            .px(12.)
                            .pb(12.)
                            .truncate(),
                    )
                    .on_press(move |s: &mut State, tx: &mut Tx| s.show(Route::Group(4, i), tx)),
            );
        }
        line
    };
    let grid = col().key("desktop-genres").w_full();
    if genres.len() <= 30 {
        return grid.children((0..rows).map(|at| line(s, at, &genres)));
    }
    grid.virtual_rows_version((&genres, columns))
        .virtual_rows_key_with(
            rows,
            height + gap,
            |_: &State, at, emit| crate::row_key(format_args!("genre-row-{at}"), emit),
            move |s: &State, at| line(s, at, &genres),
        )
        .virtual_overscan(0.25, 0.25)
}

pub(super) fn browser(s: &State, r: Route, l: Layout, t: &'static Strings, width: f32) -> El {
    let mut body = col().w_full().gap(10.);
    let all = s.library_ids();
    match r {
        Route::LocalTracks => {
            let ids: Arc<[_]> = (0..girabrani_library::local_count()).collect();
            body = body
                .child(playback(&ids, l, t, width, Playback::Collection))
                .child(library::track_list(s, l, t, ids, None, 0.));
        }
        Route::Ratings => {
            let mut rated: Vec<_> = all.filter(|&i| s.ratings[i] > 0).collect();
            if rated.is_empty() {
                return note(t.no_votes, l);
            }
            rated.sort_by_key(|&i| std::cmp::Reverse(s.ratings[i]));
            let rated: Arc<[_]> = rated.into();
            body = body.child(playback(&rated, l, t, width, Playback::Collection));
            for ids in rated.chunk_by(|&a, &b| s.ratings[a] == s.ratings[b]) {
                let n = s.ratings[ids[0]];
                let stars = t.stars[usize::from(n != 1)];
                body = body
                    .child(section(&format!("{n} {stars}"), l))
                    .child(library::track_list(s, l, t, ids.into(), None, 0.));
            }
        }
        Route::Marks | Route::TrackMarks(_) => {
            let mut marks: Vec<_> = s.pages.marked.iter().copied().enumerate().collect();
            if let Route::TrackMarks(track) = r {
                body = body.child(track_context(s, track, l));
                marks.retain(|(_, (i, _))| *i == track);
                marks.sort_by_key(|(_, (_, pos))| *pos);
            }
            if marks.is_empty() {
                return body.child(note(t.no_marks, l));
            }
            let mut rows = Vec::with_capacity(marks.len());
            for (n, (i, pos)) in marks {
                let name = format!("{} {}", t.bookmark_at, player::time(pos / 1000));
                let title = &s.catalog.tracks()[i].title;
                let jump = l
                    .media_row(
                        &name,
                        (r == Route::Marks).then_some(title.as_str()),
                        rune::icon(&BOOKMARK, 22.).color(l.accent),
                    )
                    .key(format!("jump-{n}"))
                    .grow(1.)
                    .min_w(0.)
                    .on_press(move |s: &mut State| {
                        s.command(i, s.status.active(), Some(pos));
                        s.pages.clear();
                        s.player.expand();
                    });
                let remove = el()
                    .size(48., 48.)
                    .center()
                    .key(format!("remove-{n}"))
                    .radius(24.)
                    .hover_fill(l.primary.alpha(0.08))
                    .press_fill(l.primary.alpha(0.14))
                    .press_on_return()
                    .role("button")
                    .focusable(true)
                    .label(format!("{}, {name}, {title}", t.remove))
                    .child(rune::icon(&crate::settings::CLOSE, 19.).color(l.secondary))
                    .on_press(move |s: &mut State| {
                        s.pages.marked.remove(n);
                        s.save_settings();
                    });
                let entry = row().w_full().center_y().pl(14.).child(jump).child(remove);
                rows.push(entry);
            }
            body = body.child(l.settings_group(rows, 50.));
        }
        Route::Duplicates => {
            let ids = s.duplicate_rows();
            if ids.is_empty() {
                return note(t.no_duplicates, l);
            }
            return songs(s, l, t, ids);
        }
        Route::Folders | Route::Facets(_) => {
            let k = if let Route::Facets(k) = r { k } else { 3 };
            let mut items = Vec::new();
            let columns = (((width - 22.) / (150. * l.scale)).floor() as usize).clamp(1, 5);
            let side = ((width - 26.) / columns as f32 - 14.).max(48.);
            for ids in groups(s, k, t) {
                let i = ids[0];
                let name = facet(s, k, i, t);
                let n = ids.len();
                let item = if k == 3 {
                    let covers: Vec<_> = ids.iter().take(4).map(|&i| s.cover_id(i)).collect();
                    l.shelf_tile(
                        name,
                        Some(&library::song_count(n, t)),
                        l.playlist_art(&covers, side, 10.),
                        side,
                    )
                } else {
                    let detail = format!("{} · {}", r.title(t), library::song_count(n, t));
                    let art = el()
                        .size(48., 48.)
                        .radius(8.)
                        .pixels(art::sleeve(s.cover_id(i)));
                    l.media_row(name, Some(&detail), art)
                        .child(rune::icon(&library::CHEVRON, 16.).color(l.secondary))
                };
                items.push(item.key(format!("group-{i}")).on_press(
                    move |s: &mut State, tx: &mut Tx| {
                        if k == 0 {
                            library::Page::AlbumArtist(library::album_artist(s, i)).open(s, tx);
                        } else {
                            s.show(Route::Group(k, i), tx);
                        }
                    },
                ));
            }
            if items.is_empty() {
                return note(t.empty, l);
            }
            if k == 3 {
                let mut tiles = items.into_iter();
                while tiles.len() > 0 {
                    let mut line = row().gap(14.).w_full();
                    for tile in tiles.by_ref().take(columns) {
                        line = line.child(tile);
                    }
                    body = body.child(line);
                }
                return body.gap(20.);
            }
            for item in items {
                body = body.child(item).child(l.divider(62.));
            }
            body = body.gap(0.);
        }
        Route::Group(..) | Route::Release(_) => {
            let (name, subtitle, ids) = detail(s, r, t);
            if ids.is_empty() {
                return note(t.empty, l);
            }
            let ids: Arc<[_]> = ids.into();
            let title = design::heading(s, r, name);
            if let Route::Release(index) = r {
                return body
                    .child(library::release_detail(
                        s,
                        l,
                        t,
                        &title,
                        subtitle.unwrap_or(t.various_artists),
                        ids,
                        Some(index),
                    ))
                    .child(library::related(s, l, t, width, index));
            }
            let scope = ids.clone();
            let tags = l
                .bulk_action(t)
                .on_press(move |s: &mut State, tx: &mut Tx| s.edit_collection_tags(&scope, tx));
            let heading = l.album_heading(
                r.title(t),
                &title,
                subtitle,
                &library::collection_meta(&ids, t),
                tags,
            );
            body = body
                .child(heading)
                .child(playback(&ids, l, t, width, Playback::Collection))
                .child(library::track_list(s, l, t, ids, None, 0.));
        }
        _ => unreachable!(),
    }
    body
}

fn toggle_id(ids: &mut Vec<usize>, i: usize) {
    if ids.contains(&i) {
        ids.retain(|&x| x != i);
    } else {
        ids.push(i);
    }
}

fn choice(key: &str, name: &str, l: Layout, selected: bool) -> El {
    entry(key, name, l)
        .checked(selected)
        .role("checkbox")
        .child(l.radio(selected))
}

fn duplicate_name(s: &State, index: Option<usize>) -> bool {
    let normalized = s.pages.name.text.trim().to_lowercase();
    s.pages
        .lists
        .iter()
        .enumerate()
        .any(|(i, list)| Some(i) != index && list.name.to_lowercase() == normalized)
}

pub(super) fn confirmation(s: &State, route: Route, l: Layout, t: &Strings) -> Option<El> {
    let Route::Editor(index) = route else {
        return None;
    };
    let name = s.pages.name.text.trim();
    let valid = !name.is_empty()
        && name.len() <= 256
        && s.pages.folder_name.text.trim().len() <= 256
        && !duplicate_name(s, index)
        && (s.pages.draft.rule.is_none() || s.pages.edited_rule().is_some());
    Some(
        editor::save(l, t, valid)
            .disabled(!valid)
            .on_press(move |s: &mut State, tx: &mut Tx| {
                let rule = s.pages.edited_rule();
                let mut list = std::mem::take(&mut s.pages.draft);
                list.name = s.pages.name.text.trim().into();
                list.rule = rule;
                folders::assign(&mut s.pages, index, &list.name);
                if let Some(i) = index {
                    if s.player.queue_playlist.as_ref() == Some(&s.pages.lists[i].name) {
                        s.player.queue_playlist = Some(list.name.clone());
                    }
                    s.pages.lists[i] = list;
                } else {
                    s.pages.lists.push(list);
                }
                s.leave(tx);
                s.save_settings();
            }),
    )
}

fn editor(s: &State, index: Option<usize>, l: Layout, t: &Strings, width: f32) -> El {
    let draft = &s.pages.draft;
    let ids = draft.rule.as_ref().map(|_| {
        s.playlist_ids(&Playlist {
            rule: s.pages.edited_rule(),
            ..Default::default()
        })
    });
    let tracks = ids.as_deref().unwrap_or(&draft.tracks);
    let switch = l
        .holds_knob(editor::toggle(l, t, width), "smart")
        .role("switch")
        .checked(draft.rule.is_some())
        .child(l.switch("smart", draft.rule.is_some()))
        .on_press(|s: &mut State| {
            if s.pages.draft.rule.is_some() {
                if s.pages.draft.tracks.is_empty() {
                    s.pages.draft.tracks = s.playlist_ids(&Playlist {
                        rule: s.pages.edited_rule(),
                        ..Default::default()
                    });
                }
                s.pages.previous_rule = s.pages.draft.rule.take();
            } else {
                s.pages.draft.rule = s.pages.previous_rule.take().or(Some(Rule::Favorites));
            }
        });
    let mut body = editor::summary(s, l, t, width, tracks, switch);
    if duplicate_name(s, index) {
        body = body.child(note(t.duplicate_name, l).key("duplicate-name"));
    }
    if let Some(message) = s.pages.playlist_transfer.message(t) {
        body = body.child(note(&message, l).key("playlist-transfer"));
    }
    if let Some(rule) = &draft.rule {
        return body
            .child(smart::controls(s, rule, l, t, width))
            .child(editor::preview(s, l, t, tracks));
    }
    body.child(editor::manual_tracks(s, l, t, width))
}

impl State {
    /// Adding from a selection or a sidebar drop must never toggle an existing song off.
    pub(crate) fn append_to_playlist(&mut self, index: usize, ids: &[usize]) -> bool {
        let Some(list) = self.pages.lists.get_mut(index).filter(|p| p.rule.is_none()) else {
            return false;
        };
        let tracks = &mut list.tracks;
        let before = tracks.len();
        if let [id] = ids {
            if !tracks.contains(id) {
                tracks.push(*id);
            }
        } else {
            let mut existing: std::collections::HashSet<_> = tracks.iter().copied().collect();
            tracks.extend(ids.iter().copied().filter(|&id| existing.insert(id)));
        }
        if tracks.len() == before {
            return false;
        }
        self.save_settings();
        true
    }
}

fn playlist_tile(
    s: &State,
    l: Layout,
    t: &Strings,
    width: f32,
    grid_side: Option<f32>,
    i: usize,
) -> El {
    let list = &s.pages.lists[i];
    let (count, covers) = s.shortcut_covers(i, list);
    let ids = &list.tracks;
    let key = format!("playlist-{i}");
    // A smart tile only shows the count and first four covers.
    // Manual totals also depend on the exact tracks in the list.
    let manual = list.rule.is_none().then_some(ids);
    let stamp = (
        &list.name,
        manual,
        count,
        &covers,
        grid_side.map(f32::to_bits),
    );
    crate::navigation::memo_shelf(s, l, t, width, &key, stamp, || {
        let detail = manual.map_or_else(
            || format!("{} · {}", library::song_count(count, t), t.smart_short),
            |ids| library::track_summary(ids, t),
        );
        l.playlist_tile(
            &list.name,
            &detail,
            &covers,
            crate::look::PlaylistTile::Playlist,
            grid_side,
        )
        .key(key.clone())
        .role("button")
        .on_press(move |s: &mut State, tx: &mut Tx| s.show(Route::List(i), tx))
        .holds(Some(Target::List(i)))
    })
}

fn playlist_index(mut body: El, s: &State, l: Layout, t: &'static Strings, width: f32) -> El {
    let groups = s.pages.playlist_groups();
    let active = s.pages.open_folder.clone();
    let count = groups.as_ref().map_or(s.pages.lists.len(), |index| {
        index
            .folder(active.as_deref())
            .map_or(index.root.len() + index.folders.len(), <[_]>::len)
    });
    let available = l.playlist_grid(width, count);
    let show_grid = s
        .settings
        .playlist_grid
        .unwrap_or(l.style != crate::Style::Miuix);
    if available.is_some() || active.is_some() {
        body = body.child(folders::toolbar(s, l, t, available.map(|_| show_grid)));
    }
    let grid = available.filter(|_| show_grid);
    let columns = grid.map_or(1, |(columns, _)| columns);
    let side = grid.map(|(_, side)| side);
    let revision = groups.as_ref().map(|g| g.revision);
    let version = (revision, count, columns, active.clone());
    let tile = move |s: &State, at: usize| {
        let id = match &groups {
            Some(index) => {
                if let Some(members) = index.folder(active.as_deref()) {
                    members[at]
                } else if let Some((name, members)) = index.folders.get(at) {
                    return folders::tile(s, l, t, name, members, side);
                } else {
                    index.root[at - index.folders.len()]
                }
            }
            None => at,
        };
        playlist_tile(s, l, t, width, side, id)
    };
    let rows = count.div_ceil(columns);
    if rows <= 6 || (l.style == crate::Style::Miuix && grid.is_none()) {
        let tiles = (0..count).map(|at| tile(s, at)).collect();
        return body.child(
            l.playlist_tiles(tiles, columns)
                .key(format!("playlist-tiles-{columns}")),
        );
    }
    // Mount complete lines so the last cover aligns and offscreen playlists
    // don't need to hash their songs or request artwork on a playback tick.
    let gap = if grid.is_some() { 20. } else { 10. };
    let height = side.map_or(100., |side| side + 52. * l.scale) + gap;
    body.child(
        col()
            .w_full()
            .key("playlist-lines")
            .growth(rune::GrowthSpec::default())
            .virtual_rows_version(version)
            .virtual_rows_key_with(
                rows,
                height,
                |_: &State, line, emit| crate::row_key(format_args!("playlist-line-{line}"), emit),
                move |s: &State, line| {
                    let range = line * columns..((line + 1) * columns).min(count);
                    let items = range.map(|at| tile(s, at)).collect();
                    l.playlist_tiles(items, columns)
                        .pb(if line + 1 == rows { 0. } else { gap })
                },
            )
            .virtual_overscan(0.5, 0.25),
    )
}

pub(super) fn playlists(s: &State, r: Route, l: Layout, t: &'static Strings, width: f32) -> El {
    let mut body = col().w_full().gap(12.);
    match r {
        Route::Editor(index) => return editor(s, index, l, t, width),
        Route::ListRule => return smart::picker(s, l, t),
        Route::Lists | Route::Add(_) | Route::AddSelection => {
            let adding = r != Route::Lists;
            let chosen = (r == Route::AddSelection).then(|| s.pages.chosen_tracks());
            let context = match (&r, chosen.as_deref()) {
                (Route::Add(id), _) | (_, Some([id])) => Some(track_context(s, *id, l)),
                (_, Some(ids)) => Some(section(&library::song_count(ids.len(), t), l)),
                _ => None,
            };
            if let Some(context) = context {
                body = body.child(context.key("add-context"));
            }
            let tools = !adding && !s.pages.lists.is_empty();
            let create = if tools {
                l.playlist_action(&ADD, t.new_list).key("create-list")
            } else {
                l.primary_action("create-list", &ADD, t.new_list)
            };
            let create = create.on_press(move |s: &mut State, tx: &mut Tx| {
                s.show(Route::Editor(None), tx);
                match r {
                    Route::Add(i) => s.pages.draft.tracks.push(i),
                    Route::AddSelection => s.pages.draft.tracks = s.pages.chosen_tracks(),
                    _ => {}
                }
            });
            if tools {
                let services = l
                    .playlist_action(Route::Services.symbol(), t.services)
                    .key("page-Services")
                    .on_press(|s: &mut State, tx: &mut Tx| s.show(Route::Services, tx));
                body = body.child(l.shortcuts(vec![create, services], width));
            } else {
                body = body.child(create);
                if !adding {
                    body = body.child(link(Route::Services, l, t));
                }
            }
            if !adding && girabrani_library::local_count() > 0 {
                body = body.child(playlists::playlist_action(s, l, t, None));
                if let Some(message) = s.pages.playlist_transfer.message(t) {
                    body = body.child(note(&message, l).key("playlist-transfer"));
                }
            }
            if !adding {
                if !tools {
                    return body.child(note(t.no_lists, l));
                }
                return playlist_index(body, s, l, t, width);
            }
            // Keep the add-to-playlist picker flat, including playlists inside folders.
            let mut items = Vec::new();
            for (i, list) in s.pages.lists.iter().enumerate() {
                if list.rule.is_some() {
                    continue;
                }
                let (_, covers) = s.shortcut_covers(i, list);
                let ids = &list.tracks;
                let key = format!("playlist-{i}");
                let selected = match (&r, chosen.as_deref()) {
                    (Route::Add(id), _) | (_, Some([id])) => ids.contains(id),
                    (_, Some(tracks)) => {
                        let existing: std::collections::HashSet<_> = ids.iter().copied().collect();
                        tracks.iter().all(|id| existing.contains(id))
                    }
                    _ => unreachable!(),
                };
                let tile = l
                    .playlist_tile(
                        &list.name,
                        &library::track_summary(ids, t),
                        &covers,
                        crate::look::PlaylistTile::Picker(selected),
                        None,
                    )
                    .key(key);
                let item = if let Route::Add(track) = r {
                    tile.role("checkbox")
                        .checked(selected)
                        .on_press(move |s: &mut State| {
                            toggle_id(&mut s.pages.lists[i].tracks, track);
                            s.save_settings();
                        })
                } else {
                    tile.role("button")
                        .disabled(selected)
                        .on_press(move |s: &mut State| {
                            let chosen = s.pages.chosen_tracks();
                            s.append_to_playlist(i, &chosen);
                        })
                };
                items.push(item);
            }
            if items.is_empty() {
                return body.child(note(t.no_lists, l));
            }
            body = body.child(l.playlist_tiles(items, 1));
        }
        Route::List(i) => {
            let list = &s.pages.lists[i];
            let detail = s.playlist_detail(list);
            let ids = detail.ids;
            // The full-bleed page insets the controls below the artwork.
            let width = if l.style == crate::Style::Liquid && !ids.is_empty() {
                width - 40.
            } else {
                width
            };
            let edit = row()
                .key("edit-list")
                .role("button")
                .focusable(true)
                .label(t.edit)
                .on_press(move |s: &mut State, tx: &mut Tx| s.show(Route::Editor(Some(i)), tx));
            let mut actions = row().gap(8.);
            if detail.can_export {
                actions = actions.child(playlists::playlist_action(s, l, t, Some(i)));
            }
            let title = design::heading(s, r, &list.name);
            let meta = library::duration_label(ids.len(), detail.duration, t);
            let actions = actions.child(l.collection_edit(edit));
            let inline = l.style == crate::Style::Liquid
                && width >= 500. * l.scale.max(1.)
                && !title.is_custom();
            let heading = if inline {
                let mut line = row()
                    .w_full()
                    .center_y()
                    .gap(12.)
                    .child(
                        col()
                            .w(0.)
                            .grow(1.)
                            .min_w(0.)
                            .gap(2.)
                            .child(l.home_label(title.name, 22., 700., l.primary).truncate())
                            .child(l.home_label(&meta, 14., 450., l.secondary).truncate()),
                    )
                    .child(actions);
                if !ids.is_empty() {
                    let controls = (width * 0.42).clamp(196., 280.);
                    line = line.child(
                        playback(&ids, l, t, controls, Playback::Playlist)
                            .w(controls)
                            .key("playlist-playback"),
                    );
                }
                line
            } else {
                l.album_heading(t.playlist, &title, None, &meta, actions)
            };
            body = body.child(heading.key("playlist-heading"));
            if ids.is_empty() {
                body = body.child(note(t.empty, l).key("empty-playlist"));
            } else {
                if !inline {
                    body = body.child(
                        playback(&ids, l, t, width, Playback::Playlist).key("playlist-playback"),
                    );
                }
                if let Some(message) = s.pages.playlist_transfer.message(t) {
                    body = body.child(note(&message, l).key("playlist-transfer"));
                }
                let tracks = if l.style == crate::Style::Liquid {
                    library::playlist_rows(s, l, t, ids, width)
                } else {
                    library::track_list(s, l, t, ids, None, 0.)
                };
                body = body.child(tracks.key("playlist-tracks"));
            }
            let delete = row()
                .key("delete-list")
                .role("button")
                .focusable(true)
                .press_on_return()
                .label(t.delete)
                .center()
                .min_h(crate::look::ACTION_TARGET)
                .px(16.)
                .gap(7.)
                .radius(24.)
                .hover_fill(l.primary.alpha(0.06))
                .press_fill(l.primary.alpha(0.10))
                .on_press(move |s: &mut State, tx: &mut Tx| s.show(Route::Delete(i), tx))
                .child(rune::icon(&crate::held::TRASH, 17.).color(l.secondary))
                .child(l.home_label(t.delete, 14., 520., l.secondary).min_w(0.));
            body = body.child(row().w_full().center().child(delete));
        }
        Route::Delete(i) => {
            let list = &s.pages.lists[i];
            let covers: Vec<_> = list
                .tracks
                .iter()
                .take(4)
                .map(|&id| s.cover_id(id))
                .collect();
            let detail = if list.rule.is_some() {
                t.smart.to_owned()
            } else {
                format!(
                    "{} · {}",
                    t.playlist,
                    library::song_count(list.tracks.len(), t)
                )
            };
            let art = l.playlist_art(&covers, 48., l.tokens().cover_radius);
            body = body
                .child(media_context(art, &list.name, &detail, l))
                .child(
                    destructive_action("confirm-delete", t.confirm, l)
                        .label(format!("{} · {}", t.confirm, list.name))
                        .on_press(move |s: &mut State, tx: &mut Tx| {
                            let removed = s.pages.lists.remove(i);
                            folders::remove(&mut s.pages, &removed.name);
                            s.forward.clear();
                            if s.player.queue_playlist.as_ref() == Some(&removed.name) {
                                s.player.queue_playlist = None;
                            }
                            s.pages.motion.remove_list(i, s.pages.lists.len());
                            s.pages.designs.remove_list(i, s.pages.lists.len());
                            s.leave(tx);
                            // A context menu can open Delete directly from the playlist index.
                            if s.pages.current() == Some(Route::List(i)) {
                                s.leave(tx);
                            }
                            // Track information can link back to the same playlist, or an earlier one.
                            let saved = s.history.iter_mut().flat_map(|visit| &mut visit.pages);
                            for (route, offset) in s.pages.stack.iter_mut().chain(saved) {
                                match route {
                                    Route::List(id) if *id == i => {
                                        *route = Route::Lists;
                                        *offset = 0.;
                                    }
                                    Route::List(id) if *id > i => *id -= 1,
                                    _ => {}
                                }
                            }
                            s.save_settings();
                        }),
                );
            body = body.child(text_action("cancel-delete", t.cancel, l).on_press(State::leave));
        }
        _ => unreachable!(),
    }
    body
}

#[cfg(test)]
#[test]
fn cancelling_playlist_deletion_keeps_the_list_and_queue_link() {
    use crate::tests::{album_runtime, tap};
    for width in [360., 1440.] {
        let mut rt = album_runtime(width, 844., 1.);
        rt.update(|s, tx| {
            s.pages.lists.push(Playlist {
                name: "Sera".into(),
                tracks: vec![1, 6],
                ..Default::default()
            });
            s.player.queue_playlist = Some("Sera".into());
            s.show(Route::List(0), tx);
            s.show(Route::Delete(0), tx);
        });
        rt.frame(0.016);
        tap(&mut rt, "cancel-delete");
        assert_eq!(rt.state.pages.current(), Some(Route::List(0)));
        assert_eq!(rt.state.pages.lists[0].tracks, [1, 6]);
        assert_eq!(rt.state.player.queue_playlist.as_deref(), Some("Sera"));
    }
}

impl State {
    /// Moves the A–B loop of song `i` to its next step.
    pub(super) fn step_loop(&mut self, i: usize, tx: &mut Tx) {
        if self.selected == i {
            self.mark_loop();
        }
        self.leave(tx);
    }

    pub(super) fn add_mark(&mut self, i: usize, pos: u32) {
        if !self.pages.marked.contains(&(i, pos)) {
            self.pages.marked.push((i, pos));
            self.save_settings();
        }
    }

    pub(super) fn toggle_pin(&mut self, i: usize) {
        toggle_id(&mut self.pages.pins, i);
        self.save_settings();
    }

    pub(super) fn next_style(&mut self, tx: &mut Tx) {
        self.change_style(self.style.next());
        self.leave(tx);
    }

    pub(super) fn pick_player_view(&mut self, tx: &mut Tx) {
        self.leave(tx);
        self.settings.choose_player_view(tx);
    }
}

/// What pressing A–B does next, and the points already set.
pub(super) fn loop_step(s: &State, t: &Strings) -> (&'static str, String) {
    match s.player.segment {
        None => (t.loop_start, String::new()),
        Some((a, None)) => (t.loop_end, format!("A {}", player::time(a / 1000))),
        Some((a, Some(b))) => (
            t.loop_clear,
            format!("{} – {}", player::time(a / 1000), player::time(b / 1000)),
        ),
    }
}

pub(super) fn tags(s: &State, index: Option<usize>, l: Layout, t: &Strings) -> El {
    let mut body = col().w_full().gap(12.);
    if let Some(i) = index {
        body = body.child(media_context(
            crate::artwork(s, i, l),
            s.catalog.artist(i),
            t.local_tags,
            l,
        ));
    } else {
        body = body.child(note(t.local_tags, l).py(4.));
    }
    if index.is_some() {
        body = body.child(field("tag-title", t.title, &s.pages.name, l, |s| {
            &mut s.pages.name
        }));
    }
    let title = s.pages.name.text.trim();
    let year = s.pages.year.text.trim();
    let valid_year = year.is_empty() || year.len() == 4 && year.bytes().all(|v| v.is_ascii_digit());
    let valid = (if index.is_some() {
        !title.is_empty() && title.len() <= 256
    } else {
        !year.is_empty() || !s.pages.composer.text.trim().is_empty()
    }) && valid_year
        && s.pages.composer.text.len() <= 256
        && !s.pages.selection.is_empty();
    body = body
        .child(field(
            "tag-composer",
            t.composer,
            &s.pages.composer,
            l,
            |s| &mut s.pages.composer,
        ))
        .child(field("tag-year", t.year, &s.pages.year, l, |s| {
            &mut s.pages.year
        }));
    if !valid_year {
        body = body.child(note(t.year_hint, l));
    }
    let label = if index.is_some() {
        t.save
    } else {
        t.review_tags
    };
    body = body.child(
        l.submit("apply-tags", &crate::look::CHECK, label, valid)
            .on_press(move |s: &mut State, tx: &mut Tx| {
                if let Some(i) = index {
                    s.catalog.rename(i, s.pages.name.text.trim().to_owned());
                    s.pages.composers[i] = s.pages.composer.text.trim().into();
                    s.pages.years[i] = s.pages.year.text.trim().into();
                    s.save_settings();
                    s.leave(tx);
                } else {
                    s.show(Route::ReviewTags, tx);
                }
            }),
    );
    if index.is_none() {
        let count = s.pages.selection.len();
        let total = s.pages.tag_scope.len();
        let all = count == total;
        body = body.child(
            entry(
                "select-all",
                if all { t.select_none } else { t.select_all },
                l,
            )
            .min_h(48.)
            .child(l.preference_label(&format!("{count}/{total}"), 15., 550., l.secondary))
            .on_press(move |s: &mut State| {
                s.pages.selection = if all {
                    vec![]
                } else {
                    s.pages.tag_scope.clone()
                };
            }),
        );
        let selected: std::collections::HashSet<_> = s.pages.selection.iter().copied().collect();
        let songs = library::track_rows(
            s,
            l.song_group(),
            s.pages.tag_scope.as_slice().into(),
            l.height,
            move |rows, s, at, ids| {
                let i = ids[at];
                let track = track_choice(s, l, i, selected.contains(&i))
                    .key(format!("tag-{i}"))
                    .on_press(move |s: &mut State| toggle_id(&mut s.pages.selection, i));
                l.append_song(rows, at, track)
            },
        );
        body = body.child(songs);
    }
    body
}

fn tag_changes<'a>(
    s: &'a State,
    i: usize,
    t: &'static Strings,
) -> impl Iterator<Item = (&'static str, &'static str, &'a str, &'a str)> {
    [
        (
            "composer",
            t.composer,
            s.pages.composers[i].as_str(),
            s.pages.composer.text.trim(),
        ),
        (
            "year",
            t.year,
            s.pages.years[i].as_str(),
            s.pages.year.text.trim(),
        ),
    ]
    .into_iter()
    .filter(|(_, _, original, edited)| !edited.is_empty() && original != edited)
}

pub(super) fn review_tags(s: &State, l: Layout, t: &'static Strings) -> El {
    let changed = s
        .pages
        .selection
        .iter()
        .filter(|&&i| tag_changes(s, i, t).next().is_some())
        .count();
    let rows = library::track_rows(
        s,
        col().w_full().gap(12.),
        s.pages.selection.as_slice().into(),
        l.row_height() * 2.,
        move |rows, s, at, ids| {
            let i = ids[at];
            let heading = col()
                .w_full()
                .px(16.)
                .py(10.)
                .gap(2.)
                .child(l.preference_label(&s.catalog.tracks()[i].title, 17., 620., l.primary))
                .child(l.preference_label(&s.track_credit(i), 15., 400., l.secondary));
            let mut items = vec![heading];
            for (key, label, original, edited) in tag_changes(s, i, t) {
                let before = if original.is_empty() {
                    t.unknown
                } else {
                    original
                };
                items.push(
                    note(&format!("{label} · {before} → {edited}"), l)
                        .key(format!("change-{i}-{key}")),
                );
            }
            if items.len() == 1 {
                items.push(note(t.unchanged, l).key(format!("unchanged-{i}")));
            }
            rows.child(l.settings_group(items, 12.))
        },
    );
    let label = format!("{} · {changed}/{}", t.save, s.pages.selection.len());
    col()
        .w_full()
        .gap(12.)
        .child(note(t.local_tags, l))
        .child(
            l.submit("confirm-tags", &crate::look::CHECK, &label, changed > 0)
                .on_press(|s: &mut State, tx: &mut Tx| {
                    let composer = s.pages.composer.text.trim();
                    let year = s.pages.year.text.trim();
                    for &i in &s.pages.selection {
                        if !composer.is_empty() {
                            s.pages.composers[i] = composer.into();
                        }
                        if !year.is_empty() {
                            s.pages.years[i] = year.into();
                        }
                    }
                    s.save_settings();
                    s.leave(tx);
                    s.leave(tx);
                }),
        )
        .child(rows)
}

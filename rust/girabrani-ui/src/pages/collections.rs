use super::*;

fn playback(ids: &[usize], l: Layout, t: &Strings, width: f32) -> El {
    let button = |key: &str, shuffle| {
        let tracks = ids.to_vec();
        row().key(key).on_press(move |s: &mut State| {
            if s.play_collection(tracks.clone(), shuffle) {
                s.pages.clear();
                s.player.expand();
            }
        })
    };
    let actions = l.collection_actions(
        t,
        button("play-list", false),
        button("shuffle-list", true),
        Some(width - 56.),
        false,
    );
    library::with_selection(actions, ids, l, t)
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
    let mut songs = l.song_group();
    for (position, &(id, checked)) in choices.iter().enumerate() {
        let item = track_choice(s, l, id, checked)
            .key(format!("choose-track-{id}"))
            .on_press(move |s: &mut State| s.pages.track_choices[position].1 ^= true);
        songs = l.append_song(songs, position, item);
    }
    col()
        .key("track-selection")
        .w_full()
        .gap(8.)
        .child(l.preference_group(vec![next, add, playlist], 16.))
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

fn songs(s: &State, l: Layout, t: &Strings, ids: &[usize]) -> El {
    if ids.is_empty() {
        return note(t.empty, l);
    }
    let mut group = l.song_group();
    for (position, &i) in ids.iter().enumerate() {
        let mut item = row().w_full().center_y().child(
            el().min_w(0.)
                .grow(1.)
                .child(crate::track_row(s, i, l).key(format!("detail-{i}"))),
        );
        // Keep the smart-list preview from opening a nested editor over this draft.
        if !matches!(s.pages.current(), Some(Route::Editor(_))) {
            item = item.child(more(i, l, t));
        }
        group = l.append_song(group, position, item);
    }
    group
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
        .virtual_rows(
            rows,
            height + gap,
            move |_: &State, at| format!("genre-row-{at}").into(),
            move |s: &State, at| line(s, at, &genres),
        )
        .virtual_overscan(0.25, 0.25)
}

pub(super) fn browser(s: &State, r: Route, l: Layout, t: &'static Strings, width: f32) -> El {
    let mut body = col().w_full().gap(10.);
    let all = s.library_ids();
    match r {
        Route::LocalTracks => {
            let ids: Vec<_> = (0..girabrani_library::local_count()).collect();
            body = body
                .child(playback(&ids, l, t, width))
                .child(library::track_list(s, l, t, ids.into(), false, 0.));
        }
        Route::Ratings => {
            let mut rated: Vec<_> = all.filter(|&i| s.ratings[i] > 0).collect();
            if rated.is_empty() {
                return note(t.no_votes, l);
            }
            rated.sort_by_key(|&i| std::cmp::Reverse(s.ratings[i]));
            body = body.child(playback(&rated, l, t, width));
            for ids in rated.chunk_by(|&a, &b| s.ratings[a] == s.ratings[b]) {
                let n = s.ratings[ids[0]];
                let stars = t.stars[usize::from(n != 1)];
                body = body
                    .child(section(&format!("{n} {stars}"), l))
                    .child(library::track_list(s, l, t, ids.into(), false, 0.));
            }
        }
        Route::Stats => {
            let mut ids: Vec<_> = (0..girabrani_library::track_count())
                .filter(|&i| s.play_counts[i] > 0)
                .collect();
            if ids.is_empty() {
                return note(t.no_history, l);
            }
            ids.sort_by_key(|&i| std::cmp::Reverse(s.play_counts[i]));
            let total: u64 = s.play_counts.iter().copied().map(u64::from).sum();
            body = body
                .gap(0.)
                .child(l.preference_label(
                    &format!("{} · {} {total}", t.session, t.played),
                    15.,
                    460.,
                    l.secondary,
                ))
                .child(section(t.top_songs, l).pt(12.));
            for (position, i) in ids.into_iter().enumerate() {
                let count = s.play_counts[i];
                let title = &s.catalog.tracks()[i].title;
                let artist = s.playback_credit(i);
                let rank = position + 1;
                let leading = row()
                    .center_y()
                    .gap(10.)
                    .child(l.preference_label(&rank.to_string(), 16., 520., l.secondary))
                    .child(
                        el().size(48., 48.)
                            .radius(8.)
                            .pixels(art::sleeve(s.cover_id(i))),
                    );
                let item = l
                    .media_row(title, Some(artist), leading)
                    .key(format!("stat-{i}"))
                    .label(format!("{rank}, {title}, {artist}, {} {count}", t.played))
                    .child(l.preference_label(&count.to_string(), 17., 580., l.accent))
                    .on_press(move |s: &mut State, tx: &mut Tx| s.show(Route::Track(i), tx))
                    .holds(Some(Target::Track(i)));
                body = body.child(item).child(l.divider(82.));
            }
            body = if s.pages.clear_history {
                body.child(entry("confirm-clear-plays", t.clear_plays, l).on_press(
                    |s: &mut State| {
                        s.recently_played.clear();
                        s.play_counts.fill(0);
                        s.pages.clear_history = false;
                        s.save_settings();
                    },
                ))
                .child(
                    entry("cancel-clear-plays", t.close, l)
                        .on_press(|s: &mut State| s.pages.clear_history = false),
                )
            } else {
                body.child(
                    entry("clear-plays", t.clear_plays, l)
                        .on_press(|s: &mut State| s.pages.clear_history = true),
                )
            };
        }
        Route::Marks | Route::TrackMarks(_) => {
            let mut marks: Vec<_> = s.pages.marked.iter().copied().enumerate().collect();
            if let Route::TrackMarks(track) = r {
                body = body.child(section(&s.catalog.tracks()[track].title, l));
                marks.retain(|(_, (i, _))| *i == track);
                marks.sort_by_key(|(_, (_, pos))| *pos);
            }
            if marks.is_empty() {
                return body.child(note(t.no_marks, l));
            }
            for (n, (i, pos)) in marks {
                let name = format!("{} {}", t.bookmark_at, player::time(pos / 1000));
                let title = &s.catalog.tracks()[i].title;
                let jump = l
                    .media_row(
                        &name,
                        Some(title),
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
                    .role("button")
                    .focusable(true)
                    .label(format!("{}, {name}, {title}", t.remove))
                    .child(rune::icon(&crate::settings::CLOSE, 19.).color(l.secondary))
                    .on_press(move |s: &mut State| {
                        s.pages.marked.remove(n);
                        s.save_settings();
                    });
                let entry = row().w_full().center_y().pl(14.).child(jump).child(remove);
                body = body.child(l.preference_group(vec![entry], 16.));
            }
        }
        Route::Duplicates => {
            let ids = s.catalog.possible_duplicates(all);
            if ids.is_empty() {
                return note(t.no_duplicates, l);
            }
            return songs(s, l, t, &ids);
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
            let scope = ids.clone();
            let tags = l
                .bulk_action(t)
                .on_press(move |s: &mut State, tx: &mut Tx| s.edit_collection_tags(&scope, tx));
            let pin = if let Route::Release(index) = r
                && let Some(&first) = art::release_tracks(index).first()
            {
                let page = library::Page::Release(first);
                l.collection_pin(t, s.pages.pinned_collections.contains(&page))
                    .on_press(move |s: &mut State| library::toggle_pin(s, page))
            } else {
                el().h(48.)
            };
            let heading = l.album_heading(
                r.title(t),
                &design::heading(s, r, name),
                subtitle,
                &library::collection_meta(&ids, t),
                row().child(tags).child(pin),
            );
            body = body
                .child(heading)
                .child(playback(&ids, l, t, width))
                .child(library::track_list(s, l, t, ids.into(), false, 0.));
            if let Route::Release(index) = r {
                body = body.child(library::related(s, l, t, width, index));
            }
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

fn rule_label(rule: &Rule, t: &Strings) -> &'static str {
    match rule {
        Rule::Favorites => t.favorites,
        Rule::Recent => t.recent,
        Rule::MostPlayed => t.frequent,
        Rule::NeverPlayed => t.never_played,
        Rule::Unrated => t.unrated,
        Rule::Minimum(_) => t.minimum,
        Rule::Search(_) => t.saved_query,
    }
}

fn rule_picker(s: &State, l: Layout, t: &Strings) -> El {
    let current = s.pages.draft.rule.as_ref();
    let mut options = vec![];
    for (key, rule) in [
        ("rule-0", Rule::Favorites),
        ("rule-recent", Rule::Recent),
        ("rule-frequent", Rule::MostPlayed),
        ("rule-unplayed", Rule::NeverPlayed),
        ("rule-unrated", Rule::Unrated),
        ("rule-minimum", Rule::Minimum(4)),
        ("rule-search", Rule::Search(String::new())),
    ] {
        let selected = current
            .is_some_and(|active| std::mem::discriminant(active) == std::mem::discriminant(&rule));
        options.push(
            choice(key, rule_label(&rule, t), l, selected)
                .role("radio")
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    if !selected {
                        s.pages.draft.rule = Some(rule.clone());
                    }
                    s.leave(tx);
                }),
        );
    }
    l.preference_group(options, 16.)
}

fn preview_ids(s: &State) -> Vec<usize> {
    if matches!(s.pages.draft.rule, Some(Rule::Search(_))) {
        let query = s.pages.list_query.text.trim();
        if query.is_empty() {
            Vec::new()
        } else {
            s.matching_tracks(query)
        }
    } else {
        s.playlist_ids(&s.pages.draft)
    }
}

fn editor(s: &State, index: Option<usize>, l: Layout, t: &Strings, width: f32) -> El {
    let draft = &s.pages.draft;
    let mut body =
        col()
            .w_full()
            .gap(10.)
            .child(field("list-name", t.name, &s.pages.name, l, |s| {
                &mut s.pages.name
            }));
    let name = s.pages.name.text.trim();
    let normalized = name.to_lowercase();
    let duplicate = s
        .pages
        .lists
        .iter()
        .enumerate()
        .any(|(i, list)| Some(i) != index && list.name.to_lowercase() == normalized);
    if duplicate {
        body = body.child(note(t.duplicate_name, l).key("duplicate-name"));
    }
    if let Some(message) = s.pages.playlist_transfer.message(t) {
        body = body.child(note(&message, l).key("playlist-transfer"));
    }
    let saved_search = matches!(draft.rule, Some(Rule::Search(_)));
    let query = s.pages.list_query.text.trim();
    let valid = !name.is_empty()
        && name.len() <= 256
        && !duplicate
        && (!saved_search || !query.is_empty() && query.len() <= 256);
    body = body
        .child(action("save-list", t.save, l).disabled(!valid).on_press(
            move |s: &mut State, tx: &mut Tx| {
                let mut list = std::mem::take(&mut s.pages.draft);
                list.name = s.pages.name.text.trim().into();
                if saved_search {
                    list.rule = Some(Rule::Search(s.pages.list_query.text.trim().into()));
                }
                if let Some(i) = index {
                    s.pages.lists[i] = list;
                } else {
                    s.pages.lists.push(list);
                }
                s.leave(tx);
                s.save_settings();
            },
        ))
        .child(
            l.holds_knob(entry("smart", t.smart, l), "smart")
                .role("switch")
                .checked(draft.rule.is_some())
                .child(l.switch("smart", draft.rule.is_some()))
                .on_press(|s: &mut State| {
                    if s.pages.draft.rule.is_some() {
                        if s.pages.draft.tracks.is_empty() {
                            s.pages.draft.tracks = preview_ids(s);
                        }
                        s.pages.previous_rule = s.pages.draft.rule.take();
                    } else {
                        s.pages.draft.rule = s.pages.previous_rule.take().or(Some(Rule::Favorites));
                    }
                }),
        );
    if let Some(rule) = &draft.rule {
        body = body.child(section(t.rule, l).key("rule-title")).child(
            l.preference_group(
                vec![Route::ListRule.named("choose-rule", rule_label(rule, t), l)],
                16.,
            )
            .key("rule-choice"),
        );
        if let Rule::Minimum(_) = rule {
            let mut ratings = row().w_full().gap(4.).px(10.);
            for score in 1..=5 {
                let selected = *rule == Rule::Minimum(score);
                let color = if selected { l.background } else { l.accent };
                let fill = if selected {
                    l.accent
                } else {
                    l.accent.alpha(0.1)
                };
                ratings = ratings.child(
                    row()
                        .key(format!("rule-{score}"))
                        .role("radio")
                        .checked(selected)
                        .focusable(true)
                        .label(format!("{} · {score}", t.minimum))
                        .w(0.)
                        .grow(1.)
                        .min_h(48.)
                        .center()
                        .radius(14.)
                        .fill(fill)
                        .on_press(move |s: &mut State| {
                            s.pages.draft.rule = Some(Rule::Minimum(score))
                        })
                        .child(l.preference_label(&score.to_string(), 17., 600., color)),
                );
            }
            body = body.child(ratings.key("minimum-rating"));
        } else if saved_search {
            body = body.child(field(
                "list-query",
                t.search_short,
                &s.pages.list_query,
                l,
                |s| &mut s.pages.list_query,
            ));
        }
        let ids = preview_ids(s);
        return body
            .child(section(&format!("{} · {}", t.tracks, ids.len()), l).key("preview-count"))
            .child(songs(s, l, t, &ids).key("preview-tracks"));
    }
    let mut options = Vec::new();
    let positions: std::collections::HashMap<_, _> = draft
        .tracks
        .iter()
        .copied()
        .enumerate()
        .map(|(position, id)| (id, position))
        .collect();
    for i in draft
        .tracks
        .iter()
        .copied()
        .chain(s.library_ids().filter(|i| !positions.contains_key(i)))
    {
        let item = track_choice(s, l, i, positions.contains_key(&i))
            .key(format!("include-{i}"))
            .on_press(move |s: &mut State| toggle_id(&mut s.pages.draft.tracks, i));
        let mut line = row()
            .key(format!("edit-track-{i}"))
            .w_full()
            .center_y()
            .child(el().min_w(0.).grow(1.).child(item));
        if let Some(&at) = positions.get(&i)
            && draft.tracks.len() > 1
        {
            let mut moves = if width < 210. + 150. * l.scale {
                col()
            } else {
                row()
            };
            for (key, name, delta, symbol) in [
                ("raise", t.up, -1, &tools::MOVE_UP),
                ("lower", t.down, 1, &tools::MOVE_DOWN),
            ] {
                if let Some(to) = at
                    .checked_add_signed(delta)
                    .filter(|&to| to < draft.tracks.len())
                {
                    moves = moves.child(
                        l.queue_action(format!("{key}-{i}"), symbol)
                            .role("button")
                            .focusable(true)
                            .label(format!("{name} · {}", s.catalog.tracks()[i].title))
                            .on_press(move |s: &mut State| s.pages.draft.tracks.swap(at, to)),
                    );
                } else {
                    moves = moves.child(el().size(48., 48.).inert());
                }
            }
            line = line.child(moves);
        }
        options.push(line);
    }
    body.child(l.preference_group(options, 16.).key("manual-tracks"))
}

pub(super) fn playlists(s: &State, r: Route, l: Layout, t: &Strings, width: f32) -> El {
    let mut body = col().w_full().gap(12.);
    match r {
        Route::Editor(index) => return editor(s, index, l, t, width),
        Route::ListRule => return rule_picker(s, l, t),
        Route::Lists | Route::Add(_) | Route::AddSelection => {
            let adding = r != Route::Lists;
            let chosen = (r == Route::AddSelection).then(|| s.pages.chosen_tracks());
            body = body.child(action("create-list", t.new_list, l).on_press(
                move |s: &mut State, tx: &mut Tx| {
                    s.show(Route::Editor(None), tx);
                    match r {
                        Route::Add(i) => s.pages.draft.tracks.push(i),
                        Route::AddSelection => s.pages.draft.tracks = s.pages.chosen_tracks(),
                        _ => {}
                    }
                },
            ));
            if !adding && girabrani_library::local_count() > 0 {
                body = body.child(playlists::playlist_action(s, l, t, None));
                if let Some(message) = s.pages.playlist_transfer.message(t) {
                    body = body.child(note(&message, l).key("playlist-transfer"));
                }
            }
            let grid_side = if !adding {
                l.playlist_grid_side(width, s.pages.lists.len())
            } else {
                None
            };
            let mut items = Vec::new();
            for (i, list) in s.pages.lists.iter().enumerate() {
                if adding && list.rule.is_some() {
                    continue;
                }
                let ids = s.playlist_ids(list);
                let detail = if list.rule.is_some() {
                    format!("{} · {}", t.smart, ids.len())
                } else {
                    library::track_summary(&ids, t)
                };
                let covers: Vec<_> = ids.iter().take(4).map(|&id| s.cover_id(id)).collect();
                let selected = if let Route::Add(id) = r {
                    Some(ids.contains(&id))
                } else {
                    chosen.as_ref().map(|tracks| {
                        let existing: std::collections::HashSet<_> = ids.iter().copied().collect();
                        tracks.iter().all(|id| existing.contains(id))
                    })
                };
                let tile = l
                    .playlist_tile(&list.name, &detail, &covers, selected, grid_side)
                    .key(format!("playlist-{i}"));
                let item = if let (Route::Add(track), Some(checked)) = (r, selected) {
                    tile.role("checkbox")
                        .checked(checked)
                        .on_press(move |s: &mut State| {
                            toggle_id(&mut s.pages.lists[i].tracks, track);
                            s.save_settings();
                        })
                } else if let Some(checked) = selected {
                    tile.role("button")
                        .disabled(checked)
                        .on_press(move |s: &mut State| {
                            let chosen = s.pages.chosen_tracks();
                            let tracks = &mut s.pages.lists[i].tracks;
                            let mut existing: std::collections::HashSet<_> =
                                tracks.iter().copied().collect();
                            tracks.extend(chosen.into_iter().filter(|&id| existing.insert(id)));
                            s.save_settings();
                        })
                } else {
                    tile.role("button")
                        .on_press(move |s: &mut State, tx: &mut Tx| s.show(Route::List(i), tx))
                        .holds(Some(Target::List(i)))
                };
                items.push(item);
            }
            if items.is_empty() {
                return body.child(note(t.no_lists, l));
            }
            body = body.child(l.playlist_tiles(items, grid_side.is_some()));
        }
        Route::List(i) => {
            let list = &s.pages.lists[i];
            let ids = s.playlist_ids(list);
            let edit = row()
                .key("edit-list")
                .role("button")
                .focusable(true)
                .label(t.edit)
                .on_press(move |s: &mut State, tx: &mut Tx| s.show(Route::Editor(Some(i)), tx));
            let mut actions = row().gap(8.);
            if !ids.is_empty() && ids.iter().all(|&id| id < girabrani_library::local_count()) {
                actions = actions.child(playlists::playlist_action(s, l, t, Some(i)));
            }
            let heading = l.album_heading(
                t.playlist,
                &design::heading(s, r, &list.name),
                None,
                &library::collection_meta(&ids, t),
                actions.child(l.collection_edit(edit)),
            );
            body = body.child(heading.key("playlist-heading"));
            if ids.is_empty() {
                body = body.child(note(t.empty, l).key("empty-playlist"));
            } else {
                body = body.child(playback(&ids, l, t, width).key("playlist-playback"));
                if let Some(message) = s.pages.playlist_transfer.message(t) {
                    body = body.child(note(&message, l).key("playlist-transfer"));
                }
                body = body.child(
                    library::track_list(s, l, t, ids.into(), false, 0.).key("playlist-tracks"),
                );
            }
            body = body.child(Route::Delete(i).link("delete-list", l, t));
        }
        Route::Delete(i) => {
            body = body.child(section(&s.pages.lists[i].name, l)).child(
                action("confirm-delete", t.confirm, l).on_press(
                    move |s: &mut State, tx: &mut Tx| {
                        s.pages.lists.remove(i);
                        s.pages.motion.remove_list(i, s.pages.lists.len());
                        s.pages.designs.remove_list(i, s.pages.lists.len());
                        s.leave(tx);
                        s.leave(tx);
                        s.save_settings();
                    },
                ),
            );
        }
        _ => unreachable!(),
    }
    body
}

pub(super) fn track(s: &State, i: usize, l: Layout, t: &Strings, width: f32) -> El {
    let wide = width >= 900. * l.scale.max(1.);
    let title = &s.catalog.tracks()[i].title;
    let credit = s.playback_credit(i);
    let mut body = col().w_full().gap(10.);
    if wide {
        let side = (width * 0.245).clamp(220., 282.);
        body = body
            .key("action-summary")
            .w(side.max(228. * l.scale))
            .child(
                el().size(side, side)
                    .clip_rounded(l.tokens().player.radius.max(12.))
                    .pixels(art::tile(s.cover_id(i)))
                    .self_center(),
            )
            .child(
                l.preference_label(title, 23., 680., l.primary)
                    .pt(6.)
                    .align(rune::Align::Center),
            )
            .child(
                l.preference_label(credit, 16., 500., l.secondary)
                    .align(rune::Align::Center),
            );
    } else {
        body = body.child(l.track_header(s.cover_id(i), title, credit, width));
    }
    let pinned = s.pages.pins.contains(&i);
    let favorite = if s.favorites[i] {
        t.unfavorite
    } else {
        t.favorite
    };
    let now_playing = s.player.open && i == s.selected;
    let player_tools = now_playing && s.plain_player();
    if player_tools {
        body = body.child(player::utilities(s, l, t, width));
    }
    body = body.child(player::rating_picker(s, i, l, t, false));
    let mut items = Vec::new();
    let mut collection = Vec::new();
    if wide || !now_playing || player_tools {
        let save = entry("track-favorite", favorite, l)
            .on_press(move |s: &mut State| s.toggle_favorite(i));
        if wide {
            collection.push(save);
        } else {
            items.push(save);
        }
    }
    if now_playing {
        let switch = format!("{} · {}", t.switch, l.tokens().name);
        items.push(
            entry("player-style", &switch, l).on_press(|s: &mut State, tx: &mut Tx| {
                s.change_style(s.style.next());
                s.leave(tx);
            }),
        );
        let view = t.player_views[s.settings.player_view as usize];
        items.push(
            entry("player-view", &format!("{} · {view}", t.player_view), l).on_press(
                |s: &mut State, tx: &mut Tx| {
                    s.leave(tx);
                    s.settings.choose_player_view(tx);
                },
            ),
        );
    }
    collection.extend([
        Route::Online(Some(i)).link("online", l, t),
        Route::Add(i).link("add-to-list", l, t),
        entry("pin", if pinned { t.unpin } else { t.pin }, l).on_press(move |s: &mut State| {
            toggle_id(&mut s.pages.pins, i);
            s.save_settings();
        }),
    ]);
    if !wide {
        items.append(&mut collection);
    }
    if i == s.selected {
        let pos = s.player.elapsed().min(duration_ms(i));
        let loop_label = match s.player.segment {
            None => format!("A–B · {}", t.loop_start),
            Some((a, None)) => format!("{} · A {}", t.loop_end, player::time(a / 1000)),
            Some((a, Some(b))) => format!(
                "{} · {} – {}",
                t.loop_clear,
                player::time(a / 1000),
                player::time(b / 1000)
            ),
        };
        items.push(
            entry("loop-ab", &loop_label, l).on_press(move |s: &mut State, tx: &mut Tx| {
                if s.selected == i {
                    s.mark_loop();
                }
                s.leave(tx);
            }),
        );
        let caption = format!("{} · {}", t.add_mark, player::time(pos / 1000));
        items.push(
            entry("bookmark", &caption, l)
                .disabled(s.pages.marked.contains(&(i, pos)))
                .on_press(move |s: &mut State| {
                    if !s.pages.marked.contains(&(i, pos)) {
                        s.pages.marked.push((i, pos));
                        s.save_settings();
                    }
                }),
        );
    } else {
        items.push(
            entry("enqueue", t.enqueue, l).on_press(move |s: &mut State, tx: &mut Tx| {
                s.enqueue(&[i]);
                s.leave(tx);
            }),
        );
        items.push(
            entry("play-next", t.next_up, l).on_press(move |s: &mut State, tx: &mut Tx| {
                s.insert_next(&[i]);
                s.leave(tx);
            }),
        );
    }
    let count = s.pages.marked.iter().filter(|(id, _)| *id == i).count();
    items.push(Route::TrackMarks(i).named("track-marks", &format!("{} · {count}", t.marks), l));
    let metadata = [
        Route::Info(i),
        Route::Tags(Some(i)),
        Route::Artwork(Some(i)),
    ];
    let mut links = Vec::new();
    if !player_tools {
        links.push(Route::Eq);
    }
    links.push(Route::Visual);
    if !player_tools {
        links.push(Route::Output);
    }
    if wide {
        let column = |heading: &str, actions: Vec<El>, links: &[Route]| {
            let group = |rows: Vec<El>| {
                l.settings_group(
                    rows.into_iter()
                        .map(|r| {
                            r.press_on_return()
                                .hover_fill(l.primary.alpha(0.06))
                                .min_h(50.)
                        })
                        .collect(),
                    16.,
                )
            };
            col()
                .min_w(0.)
                .grow(1.)
                .w(0.)
                .gap(12.)
                .child(l.home_label(heading, 17., 620., l.primary))
                .child(group(actions))
                .child(group(
                    links
                        .iter()
                        .map(|&r| r.link(&format!("page-{r:?}"), l, t))
                        .collect(),
                ))
        };
        return row()
            .w_full()
            .gap(24.)
            .child(body)
            .child(column(t.library, collection, &metadata))
            .child(column(t.player, items, &links));
    }
    links.splice(..0, metadata);
    body.child(l.preference_group(items, 16.))
        .child(routes(l, t, &links))
}

pub(super) fn tags(s: &State, index: Option<usize>, l: Layout, t: &Strings) -> El {
    let mut body = col().w_full().gap(10.).child(note(t.local_tags, l));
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
    body = body.child(action("apply-tags", label, l).disabled(!valid).on_press(
        move |s: &mut State, tx: &mut Tx| {
            if let Some(i) = index {
                s.catalog.rename(i, s.pages.name.text.trim().to_owned());
                s.pages.composers[i] = s.pages.composer.text.trim().into();
                s.pages.years[i] = s.pages.year.text.trim().into();
                s.save_settings();
                s.leave(tx);
            } else {
                s.show(Route::ReviewTags, tx);
            }
        },
    ));
    if index.is_none() {
        let all = s.pages.selection.len() == s.pages.tag_scope.len();
        body = body.child(
            entry(
                "select-all",
                if all { t.select_none } else { t.select_all },
                l,
            )
            .on_press(move |s: &mut State| {
                s.pages.selection = if all {
                    vec![]
                } else {
                    s.pages.tag_scope.clone()
                };
            }),
        );
        for &i in &s.pages.tag_scope {
            let track = &s.catalog.tracks()[i];
            body = body.child(
                choice(
                    &format!("tag-{i}"),
                    &track.title,
                    l,
                    s.pages.selection.contains(&i),
                )
                .on_press(move |s: &mut State| toggle_id(&mut s.pages.selection, i)),
            );
        }
    }
    body
}

pub(super) fn review_tags(s: &State, l: Layout, t: &Strings) -> El {
    let mut rows = col().w_full().gap(12.);
    let mut changed = 0;
    for &i in &s.pages.selection {
        let mut items = vec![section(&s.catalog.tracks()[i].title, l).px(12.).py(10.)];
        for (key, label, original, edited) in [
            (
                "composer",
                t.composer,
                &s.pages.composers[i],
                s.pages.composer.text.trim(),
            ),
            ("year", t.year, &s.pages.years[i], s.pages.year.text.trim()),
        ] {
            if !edited.is_empty() && edited != original {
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
        }
        if items.len() == 1 {
            items.push(note(t.unchanged, l).key(format!("unchanged-{i}")));
        } else {
            changed += 1;
        }
        rows = rows.child(l.preference_group(items, 12.));
    }
    let label = format!("{} · {changed}/{}", t.save, s.pages.selection.len());
    col()
        .w_full()
        .gap(12.)
        .child(note(t.local_tags, l))
        .child(
            action("confirm-tags", &label, l)
                .disabled(changed == 0)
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

pub(super) fn artwork(s: &State, index: Option<usize>, l: Layout, t: &Strings, width: f32) -> El {
    let mut body = col()
        .w_full()
        .gap(12.)
        .child(Route::Online(index).link("online", l, t));
    let picker = &s.pages.artwork;
    let id = index.unwrap_or(0);
    if index.is_none() && girabrani_library::local_track(0).is_some() {
        body = body.child(covers::missing_covers(s, l, t));
    }
    if picker.saved[id].is_some()
        && (index.is_some() || picker.saved.iter().all(|name| name == &picker.saved[id]))
    {
        body = body.child(
            row()
                .w_full()
                .role("radio")
                .label(t.custom_cover)
                .checked(true)
                .center_y()
                .gap(12.)
                .px(8.)
                .child(
                    el().size(56., 56.)
                        .radius(12.)
                        .pixels(art::sleeve(s.cover_id(id))),
                )
                .child(
                    l.preference_label(t.custom_cover, 16., 560., l.primary)
                        .grow(1.),
                )
                .child(l.radio(true)),
        );
    }
    let side = ((width - 56.) / 2.).clamp(48., 180.);
    for pair in (0..girabrani_library::track_count()).step_by(2) {
        let mut line = row().gap(12.).self_center();
        for i in pair..(pair + 2).min(girabrani_library::track_count()) {
            let selected = index.map_or_else(
                || s.pages.covers.iter().all(|&v| v == Some(i)),
                |id| s.cover_id(id) == i,
            );
            let mut item = el()
                .size(side, side)
                .radius(16.)
                .pixels(if picker.grid_ready {
                    art::large(i)
                } else {
                    art::sleeve(i)
                })
                .key(format!("cover-{i}"))
                .label(&s.catalog.tracks()[i].title)
                .role("radio")
                .focusable(true)
                .checked(selected)
                .on_press(move |s: &mut State| {
                    s.pages.artwork.clear(index);
                    if let Some(id) = index {
                        s.pages.covers[id] = Some(i);
                    } else {
                        s.pages.covers.fill(Some(i));
                    }
                    #[cfg(target_os = "android")]
                    s.publish_artwork();
                    s.save_settings();
                });
            if selected {
                item = item.child(
                    el().absolute(side - 40., 8.)
                        .size(32., 32.)
                        .radius(16.)
                        .center()
                        .fill(l.surface())
                        .child(l.radio(true)),
                );
            }
            line = line.child(item);
        }
        body = body.child(line);
    }
    body.child(
        entry("original", t.original, l).on_press(move |s: &mut State| {
            s.pages.artwork.clear(index);
            if let Some(id) = index {
                s.pages.covers[id] = None;
            } else {
                s.pages.covers.fill(None);
            }
            #[cfg(target_os = "android")]
            s.publish_artwork();
            s.save_settings();
        }),
    )
}

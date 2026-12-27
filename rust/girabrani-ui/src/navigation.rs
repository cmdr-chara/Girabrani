use super::home_order::Section;
use super::{Layout, State, art, strings::Strings, track_row};
use crate::held::{Holds, Target};
use crate::knob::Press;
use girabrani_themes::Style;
use rune::{Color, El, Icon, Spring, Tx, col, el, icon, row};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Tab {
    Home,
    #[default]
    Library,
    Search,
}

impl Tab {
    pub fn title(self, strings: &Strings) -> &'static str {
        match self {
            Self::Home => strings.home,
            Self::Library => strings.tracks,
            Self::Search => strings.search_short,
        }
    }

    pub(super) fn select(self, state: &mut State, tx: &mut Tx) {
        state.pages.sources.close_picker();
        if state
            .pages
            .current()
            .is_some_and(super::pages::Route::shows_dock)
        {
            state.pages.clear();
        }
        if state.settings.open {
            state.close_settings();
            if self == state.tab {
                tx.blur();
                return;
            }
        }
        if self != state.tab {
            let last = state.tab;
            tx.read_scroll_offset("viewport", move |s: &mut State, pos, _| {
                if let Some(pos) = pos {
                    s.scroll_positions[last as usize] = pos.offset[1];
                }
            });
            state.tab = self;
            tx.scroll_to_instant("viewport", 0.0, state.scroll_positions[self as usize]);
        } else {
            tx.scroll_to_instant("viewport", 0.0, 0.0);
        }
        if self == Self::Search {
            tx.focus("search", false);
        } else {
            tx.blur();
        }
    }
}

pub(super) fn section(title: &str, layout: Layout) -> El {
    rune::text(title)
        .font(layout.section_font())
        .color(layout.primary)
        .wrap_anywhere()
        .px(10.0)
        .py(8.0)
}

/// The playlists and artists shelves.
fn collection_shortcuts(
    s: &State,
    layout: Layout,
    strings: &Strings,
    width: f32,
    ids: &[usize],
) -> (Option<El>, Option<El>) {
    use super::{library::Page, pages::Route};
    let mut playlists = None;
    if !s.settings.hide_lists && !s.pages.lists.is_empty() {
        let tiles = s
            .pages
            .lists
            .iter()
            .enumerate()
            .take(6)
            .map(|(i, list)| {
                let resolved;
                let tracks = if list.rule.is_some() {
                    resolved = s.playlist_ids(list);
                    &resolved
                } else {
                    &list.tracks
                };
                let covers: Vec<_> = tracks
                    .iter()
                    .copied()
                    .take(4)
                    .map(|id| s.cover_id(id))
                    .collect();
                let tile = if layout.style == Style::Liquid {
                    let count = super::library::song_count(tracks.len(), strings);
                    let cover = covers
                        .first()
                        .map(|&id| (super::art::tile(id), super::art::hero_palette(id)));
                    layout.tall_card(&list.name, &count, cover, width, &super::player::LIST)
                } else {
                    layout.shortcut(&list.name, &covers)
                };
                tile.key(format!("shortcut-list-{i}"))
                    .label(format!("{}, {}", strings.playlist, list.name))
                    .on_press(move |s: &mut State, tx: &mut Tx| s.show(Route::List(i), tx))
                    .holds(Some(Target::List(i)))
            })
            .collect::<Vec<_>>();
        let lists = if layout.style == Style::Liquid {
            layout.shelf(row().key("home-lists").children(tiles))
        } else {
            layout.shortcuts(tiles, width)
        };
        let link = layout
            .section_link(strings.playlists)
            .key("home-playlists")
            .on_press(|s: &mut State, tx: &mut Tx| s.show(Route::Lists, tx));
        playlists = Some(col().w_full().gap(8.).child(link).child(lists));
    }
    if s.hides_home(Section::Artists) || ids.is_empty() {
        return (playlists, None);
    }
    let mut artists = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for &i in ids
        .iter()
        .filter(|&&i| seen.insert(s.catalog.artist_index(i)))
        .take(12)
    {
        let artist = s.catalog.artist(i);
        let name = strings.artist_name(artist);
        artists.push(
            layout
                .artist_shortcut(name, s.catalog.artist_index(i), width)
                .key(format!("shortcut-artist-{i}"))
                .label(format!("{}, {name}", strings.artist))
                .on_press(move |s: &mut State, tx: &mut Tx| Page::Artist(artist).open(s, tx))
                .holds(Some(Target::Artist(artist))),
        );
    }
    let stride = layout.artist_side(width) + 12.;
    let names = [strings.artists, "home-artists"];
    let artists = shelf(layout, strings, names, [width, stride], artists);
    (playlists, Some(artists))
}

fn featured_song(s: &State, l: Layout, t: &Strings, size: [f32; 2], i: usize, context: &str) -> El {
    featured(s, l, t, size, i, context, false)
}

fn featured(
    s: &State,
    l: Layout,
    t: &Strings,
    size: [f32; 2],
    i: usize,
    context: &str,
    spotlight: bool,
) -> El {
    let title = &s.catalog.tracks()[i].title;
    let artist = s.playback_credit(i);
    let pause = s.selected == i && s.status.active() && s.settings.track_action == 0;
    let (action, symbol) = match s.settings.track_action {
        2 => (t.enqueue, &super::pages::ADD),
        1 => (t.expand, &super::library::CHEVRON),
        _ if pause => (t.pause, &super::controls::PAUSE),
        _ if s.settings.pause_on_select => (t.song, &super::library::CHEVRON),
        _ => (t.play, &super::controls::PLAY),
    };
    let words = [title, artist, context];
    let card = if spotlight {
        let seconds = girabrani_library::duration_ms(i) / 1000;
        let duration = if seconds > 0 {
            crate::player::time(seconds)
        } else {
            String::new()
        };
        l.home_hero(words, s.cover_id(i), size, symbol, &duration)
    } else {
        l.featured_track(words, s.cover_id(i), size, symbol, action)
    };
    card.role("button")
        .focusable(true)
        .tab_always(spotlight)
        .press_on_return()
        .label(format!("{context}, {title}, {artist}, {action}"))
        .on_press(move |s: &mut State| {
            if pause && s.selected == i {
                s.request(i, false);
            } else {
                s.select_track(i, None);
            }
        })
        .holds(Some(Target::Track(i)))
}

/// The album and artist of a song, as links.
struct ForYou {
    kind: &'static str,
    name: &'static str,
    image: &'static rune::Pixels,
    round: bool,
    index: usize,
}

impl ForYou {
    fn open(self, s: &State, link: El) -> El {
        let Self {
            kind,
            name,
            round,
            index,
            ..
        } = self;
        let artist = round.then(|| s.catalog.artist(index));
        link.key(if round { "home-artist" } else { "home-album" })
            .role("button")
            .focusable(true)
            .label(format!("{kind}, {name}"))
            .on_press(move |s: &mut State, tx: &mut Tx| {
                if let Some(artist) = artist {
                    super::library::Page::Artist(artist).open(s, tx);
                } else {
                    s.open_album(index, tx);
                }
            })
            .holds(Some(artist.map_or(Target::Album(index), Target::Artist)))
    }
}

fn for_you(s: &State, t: &Strings, index: usize) -> [ForYou; 2] {
    [
        ForYou {
            kind: t.album,
            name: super::library::album_key(index).title,
            image: art::home_tile(s.release_cover(index)),
            round: false,
            index,
        },
        ForYou {
            kind: t.artist,
            name: t.artist_name(s.catalog.artist(index)),
            image: art::portrait_tile(s.catalog.artist_index(index)),
            round: true,
            index,
        },
    ]
}

/// The selected song, unless the library filters hide it.
fn current_song(s: &State, ids: &[usize]) -> usize {
    if s.visible_in_library(s.selected) {
        s.selected
    } else {
        ids[0]
    }
}

fn widgets(s: &State, l: Layout, t: &Strings, index: usize) -> El {
    col().gap(12.).children(for_you(s, t, index).map(|item| {
        let widget = l.home_widget(item.kind, item.name, item.image, item.round);
        item.open(s, widget)
    }))
}

/// Whether the page opens with a featured song, and so with its widgets.
fn top_has_feature(s: &State, ids: &[usize]) -> bool {
    !s.settings.hide_discover && !ids.is_empty()
        || !s.settings.hide_recent && s.recently_played.iter().any(|&i| s.visible_in_library(i))
}

/// A shelf with its title. A window adds arrows when the covers run past the edge.
fn shelf(
    l: Layout,
    t: &Strings,
    [title, key]: [&'static str; 2],
    [width, stride]: [f32; 2],
    items: Vec<El>,
) -> El {
    let overflow = stride * items.len() as f32 > width - 32. + 12.5;
    let items = row().key(key).children(items);
    if !l.wide_home(width) {
        return l.shelf_card(l.home_shelf(title, items));
    }
    let heading = row()
        .w_full()
        .min_h(34.)
        .center_y()
        .gap(8.)
        .child(l.home_title(title).grow(1.).min_w(0.))
        .children(overflow.then(|| arrows(l, t, key, stride * 3.)));
    l.shelf_card(col().w_full().gap(10.).child(heading).child(l.shelf(items)))
}

fn arrows(l: Layout, t: &Strings, shelf: &'static str, stride: f32) -> El {
    let arrow = |key: String, label: &str, direction: f32| {
        let rotation = if direction < 0. {
            std::f32::consts::PI
        } else {
            0.
        };
        el().key(key)
            .size(34., 34.)
            .radius(17.)
            .center()
            .role("button")
            .focusable(true)
            .label(label)
            .fill(l.primary.alpha(0.08))
            .hover_fill(l.primary.alpha(0.16))
            .press_fill(l.accent.alpha(0.2))
            .pressed(l, 0.92)
            .press_scale_snap_reduced_motion(true)
            .child(
                icon(&super::library::CHEVRON, 17.)
                    .color(l.primary)
                    .rotate(rotation),
            )
            .on_press(move |_: &mut State, tx: &mut Tx| {
                tx.read_scroll_offset(shelf, move |_: &mut State, pos, tx| {
                    if let Some(pos) = pos {
                        tx.scroll_to_x(shelf, (pos.offset[0] + direction * stride).max(0.));
                    }
                });
            })
    };
    row()
        .gap(6.)
        .child(arrow(format!("{shelf}-back"), t.previous, -1.))
        .child(arrow(format!("{shelf}-forward"), t.next, 1.))
}

/// What opens Home, then the new albums and the songs to explore.
/// What plays next, standing on a shelf. A touch pulls a record out, another plays it.
fn upcoming_shelf(s: &State, l: Layout, t: &Strings, width: f32) -> Option<El> {
    let order = s.queue_order();
    let after = order.iter().position(|&i| i == s.selected)? + 1;
    let next: Vec<_> = order[after..]
        .iter()
        .copied()
        .filter(|&i| s.visible_in_library(i))
        .take(18)
        .collect();
    let first = *next.first()?;
    let pulled = s.pages.pulled.filter(|i| next.contains(i)).unwrap_or(first);
    let front = next.iter().position(|&i| i == pulled)?;
    let count = next.len();
    let size = super::look::Crate::new(l, width - 40., l.wide_home(width));
    let sleeve = |i: usize| super::look::Sleeve {
        cover: s.cover_id(i),
        title: &s.catalog.tracks()[i].title,
        credit: s.playback_credit(i),
        action: &super::controls::PLAY,
    };
    let records = next
        .iter()
        .enumerate()
        .map(|(at, &i)| {
            l.record(size, &sleeve(i), at, front)
                .key(format!("next-{i}"))
                .press_on_return()
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    if at == front {
                        s.select_track(i, None);
                    } else {
                        s.pages.pulled = Some(i);
                        tx.scroll_to("home-next", size.offset(at, count), 0.);
                    }
                })
                .holds(Some(Target::Track(i)))
        })
        .collect();
    let crate_of = l.records(
        "home-next",
        records,
        front,
        &sleeve(pulled),
        move |s, at| {
            s.pages.pulled = next.get(at).copied();
        },
    );
    let shelf = col()
        .w_full()
        .child(l.home_title(t.upcoming))
        .child(crate_of);
    Some(l.shelf_card(shelf).key("next-shelf"))
}

fn listening_shelves(
    s: &State,
    l: Layout,
    t: &Strings,
    [width, height]: [f32; 2],
    ids: &[usize],
) -> [Vec<El>; 3] {
    let mut opening = Vec::new();
    let mut recent = Vec::new();
    if !s.settings.hide_recent {
        recent.extend(
            s.recently_played
                .iter()
                .copied()
                .filter(|&i| s.visible_in_library(i))
                .take(if l.wide_home(width) { 5 } else { 4 }),
        );
    }
    let history = !recent.is_empty();
    if !history && !s.settings.hide_discover {
        // Fill the opening row with distinct sleeves, leaving the other tracks for Explore.
        let count = if l.wide_home(width) {
            5
        } else if l.style == Style::Liquid {
            4
        } else {
            1
        };
        let mut covers = std::collections::HashSet::new();
        recent.extend(
            ids.iter()
                .copied()
                .filter(|&i| covers.insert(s.cover_id(i)))
                .take(count),
        );
    }
    let song = |i: usize, side: f32, prefix: &str| {
        l.home_cover(
            s.cover_id(i),
            side,
            &s.catalog.tracks()[i].title,
            s.playback_credit(i),
        )
        .key(format!("{prefix}-{i}"))
        .on_press(move |s: &mut State| s.select_track(i, None))
        .holds(Some(Target::Track(i)))
    };
    let title = if history {
        t.keep_listening
    } else {
        t.from_library
    };
    let prefix = if history { "recent" } else { "tile" };
    let next = (!recent.is_empty())
        .then(|| upcoming_shelf(s, l, t, width))
        .flatten();
    if let Some((&first, rest)) = recent.split_first() {
        // Before anything was played, the shelf below already holds these songs.
        let rest = if history || next.is_none() { rest } else { &[] };
        let room = width - 32.;
        let opener =
            |size| featured_song(s, l, t, size, first, title).key(format!("{prefix}-{first}"));
        let quick = |&i: &usize| {
            let title = &s.catalog.tracks()[i].title;
            l.quick_pick(s.cover_id(i), title, s.playback_credit(i))
                .key(format!("{prefix}-{i}"))
                .tab_always(l.style == Style::Liquid)
                .press_on_return()
                .on_press(move |s: &mut State| s.select_track(i, None))
                .holds(Some(Target::Track(i)))
        };
        let heading = if history { t.recent } else { t.tracks };
        if l.style == Style::Liquid {
            let first = featured(s, l, t, [room, height], first, title, true)
                .key(format!("{prefix}-{first}"));
            let mut group = col().key("listening-shelf").w_full().gap(16.).child(first);
            if !rest.is_empty() {
                let columns = (room / (162. * l.scale))
                    .floor()
                    .clamp(1., 4.)
                    .min(rest.len() as f32);
                let cell = (room + 12.) / columns - 12.;
                let rows = rest
                    .iter()
                    .map(|i| quick(i).w(cell).fill(l.home_surface()))
                    .collect();
                let title = if history { t.recent_short } else { heading };
                group = group.child(shelf(
                    l,
                    t,
                    [title, "home-listening"],
                    [width, cell + 12.],
                    rows,
                ));
            }
            opening.push(group);
        } else if l.wide_home(width) {
            let height = (room * 0.36).clamp(344., 460.);
            let side = (room * 0.38).clamp(220., 340.);
            let size = [
                if rest.is_empty() {
                    room
                } else {
                    room - side - 24.
                },
                height,
            ];
            let mut line = row().w_full().gap(24.).child(opener(size));
            if !rest.is_empty() {
                let rows = rest.iter().map(quick).collect();
                line = line.child(l.quick_picks(heading, rows).w(side).key("listening-shelf"));
            }
            opening.push(line);
        } else {
            opening.push(match l.style {
                Style::Miuix if room >= 300. * l.scale && !s.hides_home(Section::ForYou) => {
                    let half = (room - 12.) * 0.5;
                    let height = half + 70. * l.scale;
                    row()
                        .w_full()
                        .gap(12.)
                        .child(opener([half, height]))
                        .child(widgets(s, l, t, current_song(s, ids)).w(half).h(height))
                }
                Style::Miuix => opener([room, room]),
                _ => opener([room, 248.]),
            });
            if !rest.is_empty() {
                let mut cards = row().key("home-listening");
                for (n, &i) in rest.iter().enumerate() {
                    cards = cards.child(if l.style == Style::Material {
                        let w = room * if n == 0 { 0.56 } else { 0.34 } * l.scale.min(1.2);
                        let title = &s.catalog.tracks()[i].title;
                        l.carousel_cover(s.cover_id(i), [w, 188.], title, s.playback_credit(i))
                            .key(format!("{prefix}-{i}"))
                            .on_press(move |s: &mut State| s.select_track(i, None))
                            .holds(Some(Target::Track(i)))
                    } else {
                        song(i, l.shelf_side(width), prefix)
                    });
                }
                let shelf = l.shelf_card(l.home_shelf(t.recent, cards));
                opening.push(shelf.key("listening-shelf"));
            }
        }
    }
    opening.extend(next);
    // Local IDs follow import order, independently of the user's sort in Library.
    let local_count = girabrani_library::local_count();
    let mut seen = std::collections::HashSet::new();
    let releases: Vec<_> = ids
        .iter()
        .rev()
        .copied()
        .filter(|&i| i < local_count && seen.insert(super::library::album_key(i)))
        .take(12)
        .collect();
    let side = l.shelf_side(width);
    let mut others = ids
        .iter()
        .copied()
        .filter(|i| !recent.contains(i))
        .take(12)
        .peekable();
    let explore = (!s.settings.hide_discover && others.peek().is_some()).then(|| {
        let songs = others.map(|i| song(i, side, "tile")).collect();
        let names = [t.explore, "explore-strip"];
        shelf(l, t, names, [width, side + 12.], songs).key("explore-shelf")
    });
    if releases.len() > 1 && !s.hides_home(Section::Albums) {
        let side = if l.style == Style::Liquid {
            side.min((width - 20.) / 3. - 12.).clamp(94., 136.)
        } else {
            side
        };
        let mut albums = Vec::new();
        for &i in &releases {
            let key = super::library::album_key(i);
            let tracks = art::release_tracks(i);
            let artist = super::library::album_credit(key, s, &tracks, t);
            let card = l
                .home_cover(s.release_cover(i), side, key.title, artist)
                .key(format!("new-album-{i}"))
                .on_press(move |s: &mut State, tx: &mut Tx| s.open_album(i, tx))
                .holds(Some(Target::Album(i)));
            albums.push(card);
        }
        let names = [t.new_albums, "home-albums"];
        let shelf = shelf(l, t, names, [width, side + 12.], albums).key("albums-shelf");
        return [opening, vec![shelf], explore.into_iter().collect()];
    }
    // Until someone arranges Home, songs take the place of the missing albums.
    if releases.len() <= 1 && s.settings.home.is_default() {
        return [opening, explore.into_iter().collect(), Vec::new()];
    }
    [opening, Vec::new(), explore.into_iter().collect()]
}

pub(super) fn home(s: &State, layout: Layout, strings: &Strings, [width, height]: [f32; 2]) -> El {
    use super::pages::Route;
    let ids: Vec<_> = s.library_ids().collect();
    if ids.is_empty() {
        return super::library::filtered_library(layout, strings);
    }
    let [opening, mut albums, explore] =
        listening_shelves(s, layout, strings, [width, height], &ids);
    if let Some((i, years)) = girabrani_library::release_anniversary()
        && s.visible_in_library(i)
    {
        let age = format!("{years} {}", strings.years_ago[usize::from(years != 1)]);
        let track = featured_song(
            s,
            layout,
            strings,
            [
                width - 32.,
                if layout.style == Style::Liquid {
                    300.
                } else {
                    248.
                },
            ],
            i,
            &age,
        )
        .key(format!("anniversary-{i}"));
        let heading = if layout.style == Style::Liquid {
            format!("{} · {age}", strings.on_this_day)
        } else {
            strings.on_this_day.to_owned()
        };
        albums.push(
            col()
                .key("anniversary-section")
                .w_full()
                .gap(12.)
                .child(layout.home_title(&heading))
                .child(track),
        );
    }
    let (playlists, artists) = collection_shortcuts(s, layout, strings, width, &ids);
    let current = current_song(s, &ids);
    // HyperOS already shows them as widgets beside the featured song.
    let shown = layout.style == Style::Miuix
        && !layout.wide_home(width)
        && width - 32. >= 300. * layout.scale
        && top_has_feature(s, &ids);
    let highlights = (!shown && !s.hides_home(Section::ForYou)).then(|| {
        let [album, artist] = for_you(s, strings, current).map(|item| {
            let link = layout.recommendation(item.kind, item.name, item.image, item.round, width);
            item.open(s, link)
        });
        col()
            .key("home-highlights")
            .w_full()
            .gap(10.)
            .child(layout.home_title(strings.for_you))
            .child(layout.highlights(album, artist, width))
    });
    let listening = layout
        .listening(strings, width)
        .key("page-Stats")
        .role("button")
        .focusable(true)
        .label(format!("{}, {}", strings.listening, strings.listening_hint))
        .on_press(|s: &mut State, tx: &mut Tx| s.show(Route::Stats, tx));
    let group = || col().w_full().gap(8.);
    let mut pinned = None;
    let mut favorites = None;
    let mut most_played = None;
    let pins = s
        .pages
        .pins
        .iter()
        .copied()
        .filter(|&i| s.visible_in_library(i))
        .map(|i| {
            let title = &s.catalog.tracks()[i].title;
            let artist = s.playback_credit(i);
            layout
                .shortcut(title, &[s.cover_id(i)])
                .key(format!("pinned-{i}"))
                .label(format!("{title}, {artist}"))
                .on_press(move |s: &mut State| s.select_track(i, None))
                .holds(Some(Target::Track(i)))
        })
        .collect::<Vec<_>>();
    if !pins.is_empty() && !s.hides_home(Section::Pinned) {
        pinned = Some(
            group()
                .child(section(strings.pinned, layout))
                .child(layout.shortcuts(pins, width).px(6.)),
        );
    }
    if !s.settings.hide_saved {
        let saved: Vec<_> = ids.iter().copied().filter(|&i| s.favorites[i]).collect();
        if !saved.is_empty() {
            favorites = Some(super::library::track_rows(
                s,
                group().child(section(strings.favorites, layout)),
                saved.into(),
                layout.height,
                move |rows, s, at, ids| {
                    let index = ids[at];
                    rows.child(track_row(s, index, layout).key(format!("saved-{index}")))
                },
            ));
        }
    }

    if !s.settings.hide_frequent {
        let mut frequent: Vec<_> = ids
            .iter()
            .copied()
            .filter(|&i| s.play_counts[i] > 1)
            .collect();
        let rank = |&i: &usize| (std::cmp::Reverse(s.play_counts[i]), i);
        if frequent.len() > 3 {
            frequent.select_nth_unstable_by_key(3, rank);
            frequent.truncate(3);
        }
        frequent.sort_unstable_by_key(rank);
        if !frequent.is_empty() {
            most_played = Some(
                group().child(section(strings.frequent, layout)).children(
                    frequent
                        .into_iter()
                        .map(|index| track_row(s, index, layout).key(format!("frequent-{index}"))),
                ),
            );
        }
    }
    let one = |shelf: Option<El>| shelf.into_iter().collect::<Vec<_>>();
    let listening = (!s.hides_home(Section::Listening)).then_some(listening);
    let mut pieces = [
        (Section::Recent, opening),
        (Section::Albums, albums),
        (Section::Playlists, one(playlists)),
        (Section::Artists, one(artists)),
        (Section::ForYou, one(highlights)),
        (Section::Listening, one(listening)),
        (Section::Explore, explore),
        (Section::Pinned, one(pinned)),
        (Section::Favorites, one(favorites)),
        (Section::Frequent, one(most_played)),
    ];
    // Shelves breathe more than lists of songs, so neighbouring shelves share a column.
    let mut feed = group().key("home-feed");
    let mut shelves: Option<El> = None;
    let mut runs = 0;
    let mut after_list = false;
    let mut order = 0;
    for section in s.settings.home.sections() {
        let piece = pieces.iter_mut().find(|(s, _)| *s == section);
        let piece = piece
            .map(|(_, piece)| std::mem::take(piece))
            .unwrap_or_default();
        if piece.is_empty() {
            continue;
        }
        if matches!(
            section,
            Section::Pinned | Section::Favorites | Section::Frequent
        ) {
            feed = feed.children(shelves.take()).children(piece);
            after_list = true;
            continue;
        }
        // The whole page already enters as one surface. Keep the shelf keys
        // stable without starting a second, staggered animation for each row.
        let piece = piece.into_iter().map(|part| {
            order += 1;
            el().key(format!("home-part-{section:?}-{order}"))
                .w_full()
                .child(part)
        });
        let run = shelves.take().unwrap_or_else(|| {
            runs += 1;
            let run = layout.home_sections(width);
            let run = if after_list { run.pt(16.) } else { run };
            if runs == 1 {
                run.key("home-sections")
            } else {
                run.key(format!("home-sections-{runs}"))
            }
        });
        shelves = Some(run.children(piece));
    }
    let feed = feed.children(shelves);
    #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
    let feed = feed.on_unmount(|_: &mut State, _| art::clear_featured());
    feed.child(super::pages::routes(layout, strings, &[Route::Home]))
}

pub(super) fn artists(s: &State, layout: Layout, strings: &Strings, width: f32) -> El {
    if s.library_ids().next().is_none() {
        return super::library::filtered_library(layout, strings);
    }
    let heading = |page: super::library::Page, key: &'static str| {
        layout
            .section_link(page.title(strings))
            .key(key)
            .px(6.)
            .on_press(move |s: &mut State, tx: &mut Tx| page.open(s, tx))
    };
    let mut rows = col()
        .w_full()
        .gap(10.)
        .child(heading(super::library::Page::Artists, "search-artists"));
    if !s.pages.searches.is_empty() {
        let clear = row()
            .key("clear-history")
            .role("button")
            .focusable(true)
            .min_h(48.)
            .px(10.)
            .center()
            .label(format!("{} · {}", strings.clear, strings.history))
            .on_press(|s: &mut State| {
                s.pages.searches.clear();
                s.save_settings();
            })
            .child(layout.preference_label(strings.clear, 15., 540., layout.accent));
        let title = if width < 300. * layout.scale {
            layout
                .preference_label(strings.short_history, 16., 610., layout.primary)
                .px(8.)
        } else {
            section(strings.history, layout)
        };
        let heading = row()
            .w_full()
            .center_y()
            .child(title.grow(1.).min_w(0.))
            .child(clear);
        let mut recent = row()
            .key("recent-queries")
            .w_full()
            .gap(8.)
            .px(6.)
            .scroll_x()
            .scroll_edge_fade(12.)
            .scroll_mouse_drag(true);
        for (i, term) in s.pages.searches.iter().enumerate() {
            let query = search_suggestion(format!("history-{i}"), term, layout);
            recent = recent.child(layout.recent_query(query, term, width));
        }
        rows = col()
            .w_full()
            .child(heading)
            .child(recent)
            .child(rows.pt(8.));
    }
    // Keep suggestions bounded. Search still covers the full library and
    // the section headings open the complete artist and song collections.
    let mut credits = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for index in s
        .library_ids()
        .filter(|&i| seen.insert(s.catalog.artist_index(i)))
        .take(8)
    {
        let credit = s.catalog.artist_index(index);
        let artist = s.catalog.artist(index);
        let name = strings.artist_name(artist);
        let button = search_suggestion(format!("artist-{index}"), name, layout);
        credits.push(layout.artist_suggestion(button, name, credit, width));
    }
    let songs = s
        .library_ids()
        .take(8)
        .map(|i| {
            let title = &s.catalog.tracks()[i].title;
            let artist = s.playback_credit(i);
            let button = search_suggestion(format!("suggest-song-{i}"), title, layout)
                .label(format!("{title}, {artist}"));
            layout.song_suggestion(button, title, artist, art::sleeve(s.cover_id(i)))
        })
        .collect();
    rows = rows.child(layout.artist_shelf(credits, width));
    let genres = s.top_genres();
    if !genres.is_empty() {
        use super::pages::Route;
        let tiles = genres
            .iter()
            .filter_map(|&i| {
                let name = girabrani_library::local_track(i)?.genre.as_deref()?;
                Some(
                    layout
                        .genre_tile(name, s.cover_id(i))
                        .key(format!("genre-{i}"))
                        .on_press(move |s: &mut State, tx: &mut Tx| s.show(Route::Group(4, i), tx)),
                )
            })
            .collect();
        let link = layout
            .section_link(strings.genres)
            .key("search-genres")
            .press_on_return()
            .px(6.)
            .on_press(|s: &mut State, tx: &mut Tx| s.show(Route::Facets(4), tx));
        rows = rows.child(link).child(layout.genre_tiles(tiles, width));
    }
    rows.child(heading(super::library::Page::Albums, "search-albums"))
        .child(
            el().w_full()
                .px(6.)
                .child(super::search::suggest_album(s, layout, strings, width)),
        )
        .child(heading(super::library::Page::Songs, "search-songs"))
        .child(layout.song_suggestions(songs, width))
}

fn search_suggestion(key: String, value: &str, layout: Layout) -> El {
    let query = value.to_owned();
    row()
        .key(key)
        .role("button")
        .focusable(true)
        .label(value)
        .pressed(layout, 0.97)
        .press_scale_snap_reduced_motion(true)
        .on_press(move |s: &mut State, tx: &mut Tx| {
            s.search_filter = super::search::Filter::All;
            s.search_query = rune::TextEdit::new(&query);
            tx.blur();
            tx.scroll_to_instant("viewport", 0., 0.);
        })
}

// AppIcons.Library, Material Icons music_note (Apache-2.0).
const LIBRARY_NOTE: Icon = Icon {
    name: "library-note",
    view: 24.,
    body: r#"<path fill="currentColor" d="M12 3v10.55C11.41 13.21 10.73 13 10 13c-2.21 0-4 1.79-4 4s1.79 4 4 4 4-1.79 4-4V7h4V3z"/>"#,
};
pub(super) const HOME: Icon = Icon {
    name: "song-home",
    view: 24.0,
    body: r#"<path fill="currentColor" d="M2 10 11 2.5a1.55 1.55 0 0 1 2 0L22 10a1 1 0 0 1-.65 1.8H20V20a1.5 1.5 0 0 1-1.5 1.5H14V15h-4v6.5H5.5A1.5 1.5 0 0 1 4 20v-8.2H2.65A1 1 0 0 1 2 10Z"/>"#,
};
pub(super) const LIBRARY: Icon = Icon {
    name: "song-library",
    view: 24.0,
    body: r#"<path fill="currentColor" d="M6 2h12v2H6zm-2 3h16v2H4zM3 8h18a1 1 0 0 1 1 1l-1 11a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2L2 9a1 1 0 0 1 1-1Z"/>"#,
};
pub(super) const SEARCH: Icon = Icon {
    name: "song-search",
    view: 24.0,
    body: r#"<circle cx="10" cy="10" r="7" fill="none" stroke="currentColor" stroke-width="2.4"/><path d="M15 15l6 6" stroke="currentColor" stroke-linecap="round" stroke-width="2.6"/>"#,
};

pub(super) const SETTINGS: Icon = Icon {
    name: "song-gear",
    view: 24.0,
    body: r#"<path fill="currentColor" fill-rule="evenodd" d="M10 1h4l.6 2.5 1.5.6 2.2-1.3 2.9 2.9-1.3 2.2.6 1.5L23 10v4l-2.5.6-.6 1.5 1.3 2.2-2.9 2.9-2.2-1.3-1.5.6L14 23h-4l-.6-2.5-1.5-.6-2.2 1.3-2.9-2.9 1.3-2.2-.6-1.5L1 14v-4l2.5-.6.6-1.5-1.3-2.2 2.9-2.9 2.2 1.3 1.5-.6ZM16 12a4 4 0 1 0-8 0 4 4 0 1 0 8 0Z"/>"#,
};

pub(super) struct DockDrag {
    pub index: usize,
    offset: rune::Live<[f32; 2]>,
}

impl DockDrag {
    pub fn update(s: &mut State, tx: &mut Tx, index: usize, x: f32) {
        if let Some(preview) = &mut s.dock_preview {
            preview.offset.set([x, 0.]);
            if preview.index == index {
                tx.live_only();
            } else {
                preview.index = index;
            }
        } else {
            s.dock_preview = Some(Self {
                index,
                offset: rune::Live::new([x, 0.]),
            });
        }
    }
}

// The dock overlays the scrolling viewport. Reserve the same space after the
// last row so it can always move clear of the controls.
#[derive(Clone, Copy)]
pub(super) struct DockLayout {
    pub layout: Layout,
    pub stacked: bool,
    /// The tabs are folded beside the mini player.
    pub small: bool,
    pub mini_height: f32,
    pub tab_height: f32,
    pub width: f32,
    pub blur: f32,
    /// 0 is the clearest glass, 0.5 the style's own and 1 solid.
    pub glass: f32,
    pub motion: Spring,
}

/// Whether settings, accessibility and the GPU all allow glass.
pub(super) fn translucent(cx: &rune::Cx<State>, settings: &super::settings::Settings) -> bool {
    !settings.opaque
        && !cx.system_reduced_transparency()
        && !cx.system_increased_contrast()
        && cx.blur_allowed()
        && !software_renderer(cx)
}

pub(super) fn software_renderer(cx: &rune::Cx<State>) -> bool {
    cx.gpu_adapter_info().is_some_and(|gpu| {
        // Android's Vulkan emulator reports SwiftShader as a virtual GPU.
        // Rune checks software renderer names only for GL.
        rune::gpu::fallback::is_software_adapter(gpu)
            || (gpu.backend == rune::gpu::Backend::Vulkan
                && [gpu.name.as_str(), gpu.driver.as_str()].iter().any(|name| {
                    name.as_bytes()
                        .windows(b"SwiftShader".len())
                        .any(|part| part.eq_ignore_ascii_case(b"SwiftShader"))
                }))
    })
}

/// Folds the dock while a page scrolls down, and brings it back on the way up.
#[derive(Default)]
pub(super) struct DockScroll {
    pub small: bool,
    target: bool,
    anchor: f32,
}

impl DockScroll {
    const TRIP: f32 = 24.;

    // Rune delivers scroll offsets after layout. Commit the row change from
    // poll, where animated() applies to the frame that lays out the new dock.
    pub fn poll(&mut self, tx: &mut Tx, reduced: bool) -> bool {
        if self.small == self.target {
            return false;
        }
        self.small = self.target;
        if !reduced {
            tx.animated();
            tx.motion_curve(rune::Curve::tween(0.18, rune::Easing::EASE_IN_OUT));
        }
        true
    }

    pub fn track(&mut self, pos: rune::ScrollPos, tx: &mut Tx) {
        if self.update(pos) {
            tx.wake_at(0.);
        }
    }

    fn update(&mut self, pos: rune::ScrollPos) -> bool {
        let y = pos.offset[1].clamp(0., pos.max[1].max(0.));
        let was = self.target;
        if y <= Self::TRIP {
            self.target = false;
            self.anchor = y;
            return was;
        }
        // Only a finger or wheel folds it: a restored position or a jump does not.
        if !matches!(
            pos.source,
            rune::ScrollSource::Direct | rune::ScrollSource::Momentum
        ) {
            self.anchor = y;
            return false;
        }
        let ahead = if was {
            self.anchor - y
        } else {
            y - self.anchor
        };
        if ahead > Self::TRIP {
            self.target = !was;
        }
        if ahead > Self::TRIP || ahead < 0. {
            self.anchor = y;
        }
        self.target != was
    }

    pub fn follow(s: &mut State, pos: rune::ScrollPos, tx: &mut Tx) {
        s.dock_scroll.track(pos, tx);
        tx.live_only();
    }
}

impl DockLayout {
    pub fn sheet_radius(self, progress: f32) -> f32 {
        self.mini_theme().mini_radius.min(self.mini_height * 0.5) * (1. - progress)
    }

    pub fn reduced_motion(cx: &rune::Cx<State>, settings: &super::settings::Settings) -> bool {
        settings.reduce_dock_motion || cx.is_reduced_motion()
    }

    const INSET: f32 = 16.0;

    /// From the window's edge to the mini player.
    pub fn inset(self) -> f32 {
        if self.small {
            Self::INSET + self.mini_height + 8.
        } else {
            Self::INSET
        }
    }

    /// Whether scrolling folds the tabs beside the mini player.
    pub fn shrinks(self) -> bool {
        self.liquid_glass()
            && !self.stacked
            && self.tab_height > 0.
            && self.mini_height > 0.
            && self.width >= 340.
    }

    pub fn shrink(&mut self) {
        self.small = true;
    }

    /// The bar and the expanding sheet must use the same sleeve geometry.
    pub fn mini_theme(self) -> girabrani_themes::Dock {
        let mut theme = self.layout.tokens().dock;
        if self.tab_height == 0. {
            theme.mini_radius = 20.;
            theme.art_inset = 10.;
            theme.art_corners = [10.; 4];
        }
        theme
    }

    pub fn liquid_glass(self) -> bool {
        self.layout.style == Style::Liquid && self.blur > 0. && !self.layout.metal
    }

    /// The page runs on under the dock, so its glass has something to bend.
    pub fn floats(self) -> bool {
        self.liquid_glass() || self.layout.tonal && self.blur > 0. && self.glass < 1.
    }

    /// HyperOS frosts the page that runs on under its dock, without bending it.
    pub fn frosted(self) -> bool {
        self.layout.style == Style::Miuix && self.blur > 0. && self.glass < 1.
    }

    /// Keep secondary labels and active tabs distinct from the artwork behind the dock.
    pub fn ink(self, color: Color) -> Color {
        if self.layout.dark && (self.floats() || self.frosted()) {
            color.mix(Color::WHITE, if self.layout.tonal { 0.65 } else { 0.55 })
        } else if self.floats() {
            color.mix(Color::BLACK, 0.50)
        } else if self.frosted() {
            // Covers show through light frost, which eats into the accent's contrast.
            color.mix(Color::BLACK, 0.25)
        } else {
            color
        }
    }

    pub fn fade_under_dock(self, viewport: El, reserved: f32) -> El {
        // The glass needs something to bend, so the page runs under it at full strength and
        // fades only below the tabs.
        let edge = rune::ScrollFade::strength(reserved * 0.5);
        viewport
            .scroll_fade(rune::ScrollFade::strength(16.).with_end(edge))
            .scroll_margin(reserved)
    }

    /// A floating menu's surface: the dock's, dense enough to read over any page.
    pub fn menu_surface(self, base: El, radius: f32) -> El {
        Self {
            stacked: true,
            ..self
        }
        .surface(base, radius)
    }

    fn density(self, opacity: f32) -> f32 {
        // Text on stacked surfaces sits right over the page, so they never get clearer.
        let glass = if self.stacked {
            self.glass.max(0.5)
        } else {
            self.glass
        };
        if glass < 0.5 {
            opacity * (0.4 + 1.2 * glass)
        } else {
            opacity + (1. - opacity) * (2. * glass - 1.)
        }
    }

    fn glass_surface(self, base: El, radius: f32) -> El {
        let tokens = self.layout.tokens();
        let tint = Color::srgb(tokens.dock.surface);
        if self.glass == 1. {
            return base.radius(radius).fill(tint);
        }
        // Keep a contrast floor even when the user opts for clearer glass.
        let blur_scale = self.blur / tokens.blur * self.density(1.);
        let opacity = self
            .density(if self.layout.dark { 0.64 } else { 0.42 })
            .max(0.32);
        if self.layout.inline_glass {
            // Replace the diffused light below the tint with a contrast floor.
            let density = 0.78 + 0.22 * opacity;
            return super::lens::tinted(base, radius, tint.alpha(density)).continuous_corners();
        }
        let panel =
            self.layout
                .glass_face(base, self.layout.dark, radius, self.stacked, blur_scale);
        panel.child(
            el().absolute(0., 0.)
                .w_full()
                .h_full()
                .radius(radius)
                .continuous_corners()
                .fill(tint.alpha(opacity))
                .paint_order(-1)
                .inert(),
        )
    }

    pub fn new(
        cx: &rune::Cx<State>,
        layout: Layout,
        width: f32,
        settings: &super::settings::Settings,
    ) -> Self {
        let tokens = layout.tokens();
        let dock = tokens.dock;
        let stacked = width < 206.0 + 135.0 * layout.scale;
        let caption = 40.0 * layout.scale;
        let mini_height =
            dock.art_size.max(caption) + 2.0 * dock.art_inset + if stacked { 52.0 } else { 0.0 };
        let blur = if translucent(cx, settings) {
            tokens.blur * settings.blur_scale()
        } else {
            0.0
        };
        Self {
            layout,
            stacked,
            small: false,
            mini_height,
            width,
            blur,
            glass: f32::from(settings.glass()) / 100.,
            tab_height: 64.0 + 16.0 * (layout.scale - 1.0),
            motion: if Self::reduced_motion(cx, settings) {
                Spring::NONE
            } else {
                let duration = if layout.style == Style::Liquid {
                    0.34
                } else {
                    0.28
                };
                Spring::new(duration, dock.bounce)
            },
        }
    }

    pub fn height(self) -> f32 {
        if self.tab_height == 0. || self.small {
            self.mini_height
        } else if self.mini_height == 0. {
            self.tab_height
        } else {
            self.mini_height + 8.0 + self.tab_height
        }
    }

    pub fn surface(self, base: El, radius: f32) -> El {
        if self.liquid_glass() {
            return self.glass_surface(base, radius);
        }
        let theme = self.layout.tokens();
        let dock = theme.dock;
        let surface = Color::srgb(dock.surface);
        if self.floats() {
            // Text sits right on this surface, so its tone stays dense.
            let tone = surface
                .mix(self.layout.background, 0.45)
                .mix(self.layout.accent, 0.10);
            return self.layout.tonal_glass(
                base,
                radius,
                tone.alpha(
                    self.density(if self.layout.dark { 0.76 } else { 0.56 })
                        .max(0.4),
                ),
            );
        }
        let mut panel = base.radius(radius);
        if self.blur > 0.0 && self.layout.inline_glass {
            panel = panel.fill(surface.alpha(self.density(dock.opacity).max(0.92)));
        } else if self.blur > 0.0 {
            panel = panel
                .fill(surface.alpha(self.density(dock.opacity)))
                .backdrop_blur(rune::BackdropBlur::new(self.blur).saturate(dock.saturation));
        } else {
            panel = panel.fill(surface);
        }
        match self.layout.style {
            Style::Liquid if self.layout.metal => {
                super::look::metal::rim(panel, radius).shadow(3., 14., Color::BLACK.alpha(0.13))
            }
            Style::Liquid => panel
                .border_gradient(
                    1.0,
                    Color::WHITE.alpha(0.62),
                    self.layout.primary.alpha(0.10),
                )
                .shadow(3.0, 14.0, Color::BLACK.alpha(0.09)),
            Style::Material => panel.border(0.75, self.layout.primary.alpha(0.05)),
            Style::Miuix => panel
                .continuous_corners()
                .border(
                    1.0,
                    Color::WHITE.alpha(if self.layout.dark { 0.12 } else { 0.6 }),
                )
                .shadow(5.0, 12.0, Color::BLACK.alpha(0.18)),
        }
    }

    fn tabs(self, s: &State, strings: &Strings) -> El {
        let layout = self.layout;
        let detached = layout.style.offers_detached_search() && s.settings.detached_search;
        let destinations = [
            (Tab::Home, "tab-home", strings.home, &HOME),
            (Tab::Library, "tab-library", strings.library, &LIBRARY_NOTE),
            (Tab::Search, "tab-search", strings.search_short, &SEARCH),
        ];
        // Only the contiguous slots in the capsule participate in its drag.
        let slots = destinations.len() - usize::from(detached);
        let count = slots as f32;
        let margin: f32 = if self.width >= 360.0 && layout.scale == 1.0 {
            28.0
        } else {
            14.0
        };
        let gap = 10.;
        let accessory = if detached { self.tab_height + gap } else { 0. };
        let width = ((self.width - margin.max(Self::INSET) * 2.0 - 8.0 - accessory) / count)
            .clamp(48.0, 76.0 * layout.scale.max(1.));
        let font_size = (11.5 * layout.scale).min((width - 6.0) / 4.4);
        let height = self.tab_height - 8.0;
        // Settings overlays the current page so Back restores its scroll position.
        let selected = s.tab as usize;
        let drag = s.dock_preview.as_ref();
        let preview = drag.map_or(selected, |d| d.index);
        let magnify = drag.is_some() && self.motion != Spring::NONE;
        let refract = magnify
            && !self.layout.inline_glass
            && self.blur > 0.
            && (layout.style == Style::Liquid || self.floats());
        let elastic = self.motion != Spring::NONE;
        let mut bar = row()
            .key("nav-bar")
            .padding(4.0)
            .h(self.tab_height)
            .claims_drag_axis(true)
            .touch_drag_axis(true)
            .drag_threshold(6.0)
            .on_press(|_: &mut State| {})
            .on_drag(move |s: &mut State, drag, tx| {
                let x = drag.start_x + drag.dx - 4.0 - width / 2.;
                let target = x.clamp(0., width * (count - 1.));
                let index = (target / width).round() as usize;
                if drag.phase == rune::Phase::Up {
                    s.dock_preview = None;
                    if !drag.cancelled() && (index != selected || s.settings.open) {
                        destinations[index].0.select(s, tx);
                    }
                    return;
                }
                // Cap the resistance at four points outside either end.
                let overshoot = x - target;
                let offset = if elastic {
                    target + 4. * overshoot / (overshoot.abs() + 24.)
                } else {
                    target
                };
                DockDrag::update(s, tx, index, offset);
            });
        if selected < slots || drag.is_some() {
            bar = bar.child(self.indicator(width, height, selected, drag));
        }
        for (index, (destination, key, name, symbol)) in
            destinations.into_iter().take(slots).enumerate()
        {
            let highlighted = index == preview;
            let tint = if highlighted {
                self.ink(layout.accent)
            } else {
                layout.primary
            };
            let stack = col()
                .center()
                .gap(1.0)
                .scale(if highlighted && magnify { 1.12 } else { 1.0 })
                .scale_motion(self.motion);
            let caption = Layout::player_text(
                name,
                font_size,
                if highlighted { 600.0 } else { 400.0 },
                tint,
            )
            .truncate()
            .max_w(width - 4.0);
            // Keep the lettering above the lens when its rim crosses a word.
            let caption = if refract {
                let foreground = el()
                    .transition(rune::Transition::none())
                    .size(width, height)
                    .absolute(4. + index as f32 * width, 4.)
                    .paint_order(2)
                    .center()
                    .inert()
                    .child(
                        stack
                            .clone()
                            .child(el().size(24., 24.))
                            .child(caption.clone()),
                    );
                bar = bar.child(foreground);
                caption.opacity(0.)
            } else {
                caption
            };
            let content = stack.child(icon(symbol, 24.0).color(tint)).child(caption);
            let tab = el()
                .key(key)
                .size(width, height)
                .center()
                .radius(height / 2.0)
                .role("tab")
                .a11y_selected(index == selected)
                .label(name)
                .focusable(true)
                .press_scale(if elastic { 1.08 } else { 1. })
                .press_scale_snap_reduced_motion(true)
                .on_press(move |s: &mut State, tx: &mut Tx| destination.select(s, tx))
                .child(content);
            bar = bar.child(tab);
        }
        if refract && let Some(preview) = drag {
            let overlay = el()
                .size(width, height)
                .absolute(4., 4.)
                .scale(1.22)
                .paint_order(1)
                .live_offset(&preview.offset)
                .inert();
            bar = bar.child(super::lens::overlay(overlay));
        }
        let panel = self.surface(bar, self.tab_height / 2.);
        if detached {
            let search = self.search_button(strings, selected == slots, preview == slots);
            row()
                .role("tablist")
                .gap(gap)
                .center_y()
                .child(panel)
                .child(search)
        } else if layout.style == Style::Material {
            panel
                .role("tablist")
                .shadow(3.0, 10.0, Color::BLACK.alpha(0.12))
        } else {
            panel.role("tablist")
        }
    }

    /// The folded tabs: where you are. Pressing it brings them back.
    fn current_tab(self, s: &State, strings: &Strings) -> El {
        let (name, symbol) = match s.tab {
            Tab::Home => (strings.home, &HOME),
            Tab::Library | Tab::Search => (strings.library, &LIBRARY_NOTE),
        };
        let size = self.mini_height;
        let tint = if s.tab == Tab::Search {
            self.layout.primary
        } else {
            self.ink(self.layout.accent)
        };
        let button = el()
            .key("dock-tabs")
            .size(size, size)
            .center()
            .role("button")
            .label(name)
            .focusable(true)
            .press_scale(self.button_press(size))
            .press_scale_snap_reduced_motion(true)
            .on_press(|s: &mut State| s.dock_scroll.target = false)
            .child(icon(symbol, 26.).color(tint));
        self.surface(button, size / 2.)
    }

    fn button_press(self, size: f32) -> f32 {
        if self.motion == Spring::NONE {
            1.
        } else if self.liquid_glass() && self.glass < 1. {
            self.layout.glass_press(size)
        } else {
            1.08
        }
    }

    fn search_button(self, strings: &Strings, selected: bool, highlighted: bool) -> El {
        let size = if self.small {
            self.mini_height
        } else {
            self.tab_height
        };
        let tint = if highlighted {
            self.ink(self.layout.accent)
        } else {
            self.layout.primary
        };
        let button = el()
            .key("tab-search")
            .size(size, size)
            .center()
            .role("tab")
            .a11y_selected(selected)
            .label(strings.search_short)
            .focusable(true)
            .press_scale(self.button_press(size))
            .press_scale_snap_reduced_motion(true)
            .on_press(|s: &mut State, tx: &mut Tx| Tab::Search.select(s, tx))
            .child(
                el().size(size - 8., size - 8.)
                    .radius(size / 2.)
                    .fill(tint.alpha(if highlighted { 0.13 } else { 0. }))
                    .center()
                    .child(icon(&SEARCH, 27.).color(tint)),
            );
        self.surface(button, size / 2.)
    }

    fn indicator(self, width: f32, height: f32, selected: usize, drag: Option<&DockDrag>) -> El {
        let layout = self.layout;
        let fill = if self.floats() && layout.tonal && layout.dark {
            layout.accent.alpha(0.10)
        } else if self.blur == 0.0 || layout.style == Style::Material {
            layout.accent.alpha(0.15)
        } else {
            layout.primary.alpha(0.10)
        };
        let lens = el()
            .key("selection")
            .size(width, height)
            .radius(height / 2.0)
            .absolute(4.0, 4.0)
            .scale(match drag {
                Some(_) if self.motion == Spring::NONE => 1.,
                Some(_) if layout.style == Style::Miuix => 1.06,
                Some(_) => 1.22,
                None => 1.,
            })
            .scale_motion(self.motion)
            .inert();
        let lens = match drag {
            Some(preview) => lens.live_offset(&preview.offset),
            None => lens
                .offset(selected as f32 * width, 0.)
                .offset_motion(self.motion),
        };
        let indicator = if drag.is_some() && self.floats() && !self.layout.inline_glass {
            // The clear lens drawn above supplies its own edge and shadow.
            lens.fill(layout.primary.alpha(0.035))
        } else if drag.is_some() && self.blur > 0.0 && layout.style != Style::Miuix {
            let surface = Color::srgb(layout.tokens().dock.surface);
            lens.gradient(surface.alpha(0.9), surface.alpha(0.58))
                .border_gradient(1.0, Color::WHITE.alpha(0.85), layout.primary.alpha(0.18))
                .shadow(3.0, 8.0, Color::BLACK.alpha(0.15))
        } else if self.liquid_glass() {
            lens.fill(layout.primary.alpha(if layout.dark { 0.10 } else { 0.07 }))
        } else {
            lens.fill(fill)
        };
        if layout.metal {
            super::look::metal::rim(indicator, height / 2.)
        } else {
            indicator
        }
    }

    pub fn draw(
        self,
        s: &State,
        strings: &Strings,
        travel: f32,
        progress: f32,
        resume: bool,
    ) -> El {
        if self.mini_height == 0. {
            return el()
                .w(self.width)
                .h(self.tab_height)
                .center()
                .child(self.tabs(s, strings));
        }
        // Move the mini-player with the sheet, keeping its original drag target
        // in place so reversing the gesture never transfers pointer capture.
        let lift = super::player::motion::lift(progress);
        let fade = |element| super::player::sheet_fade(element, 1. - lift);
        let transport = if resume {
            s.pages.youtube_home.mini(self, strings)
        } else {
            el().key("mini-drag")
                .w_full()
                .h(self.mini_height)
                .claims_drag_axis(false)
                .touch_drag_axis(false)
                .drag_threshold(8.0)
                .on_drag(move |s: &mut State, drag, tx| s.player.drag(drag, travel, tx))
                .child(fade(
                    super::controls::transport(s, self, strings, s.player.open || progress > 0.)
                        .offset(0., -travel * progress)
                        .offset_motion(Spring::NONE),
                ))
        };
        let dock = col()
            .w(self.width)
            .h(self.height())
            .px(self.inset())
            .gap(8.0)
            .center()
            .child(transport);
        if self.small {
            return dock
                .child(fade(self.current_tab(s, strings)).pin(
                    Some(Self::INSET),
                    Some(0.),
                    None,
                    None,
                ))
                .child(
                    fade(self.search_button(strings, s.tab == Tab::Search, s.tab == Tab::Search))
                        .pin(None, Some(0.), Some(Self::INSET), None),
                );
        }
        if self.tab_height == 0. {
            return dock;
        }
        dock.child(fade(self.tabs(s, strings)))
    }
}

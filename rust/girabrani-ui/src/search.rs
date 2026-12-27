use super::{
    Layout, State,
    library::{self, Page},
    pages::Route,
    strings::Strings,
};
use crate::held::{Holds, Target};
use rune::{El, Tx, col, row};
use std::sync::Arc;

mod index;
mod lyrics;
mod phrase;
pub(super) use index::Cache;
pub(super) use lyrics::LyricSearch;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Filter {
    #[default]
    All,
    Songs,
    Lyrics,
    Albums,
    Artists,
    Playlists,
    Metadata,
}

impl State {
    pub(super) fn remember_search(&mut self) {
        let query = self.search_query.text.trim();
        if query.is_empty() || query.len() > 256 {
            return;
        }
        let key = query.to_lowercase();
        self.pages
            .searches
            .retain(|term| term.to_lowercase() != key);
        self.pages.searches.insert(0, query.into());
        self.pages.searches.truncate(8);
        self.save_settings();
    }
}

pub(super) enum CollectionArt<'a> {
    Artist(usize),
    Cover(usize, Option<usize>),
    Catalog(Option<&'a crate::art::Sleeve>, &'static rune::Icon),
}

pub(super) enum Image {
    Playlist(Option<usize>),
    Song(usize, Option<std::ops::Range<usize>>),
    Credit,
}

pub(super) fn suggest_album(s: &State, layout: Layout, t: &Strings, width: f32) -> El {
    let first = if s.visible_in_library(s.selected) {
        s.selected
    } else {
        s.library_ids().next().unwrap_or(0)
    };
    collection(s, layout, t, width, None, &s.suggested_release(first))
}

fn collection(
    s: &State,
    layout: Layout,
    t: &Strings,
    width: f32,
    artist: Option<(usize, &'static str)>,
    tracks: &Arc<[usize]>,
) -> El {
    let first = tracks[0];
    let (key, name, kind, image) = match artist {
        Some((i, name)) => (
            format!("found-artist-{i}"),
            t.artist_name(name),
            t.artist,
            CollectionArt::Artist(i),
        ),
        None => {
            let key = if s.search_query.text.trim().is_empty() {
                "suggest-album".into()
            } else if girabrani_library::local_count() > 0 {
                format!("found-album-{first}")
            } else {
                "found-album".into()
            };
            // The search page stays mounted below a release. Only the
            // foreground surface should own its transition identifier.
            let source = s.pages.current().is_none().then_some(first);
            (
                key,
                library::album_key(first).title,
                t.album,
                CollectionArt::Cover(s.release_cover(first), source),
            )
        }
    };
    let count = tracks.len();
    let songs = format!("{count} {}", t.song_count[usize::from(count != 1)]);
    let credit = (artist.is_none() && girabrani_library::local_track(first).is_some())
        .then(|| library::album_credit(library::album_key(first), s, tracks, t));
    let description = format!("{} · {songs}", credit.unwrap_or(kind));
    let open = row()
        .key(key.clone())
        .role("button")
        .focusable(true)
        .label(format!("{name}, {description}"))
        .on_press(move |s: &mut State, tx: &mut Tx| {
            s.remember_search();
            if let Some((_, artist_name)) = artist {
                Page::Artist(artist_name).open(s, tx);
            } else {
                s.open_album(first, tx);
            }
        })
        .holds(Some(match artist {
            Some((_, name)) => Target::Artist(name),
            None => Target::Album(first),
        }));
    // Resolve the playback order only when the button is pressed.
    let release =
        (artist.is_none() && girabrani_library::local_count() > 0).then(|| tracks.clone());
    let play = row()
        .key(format!("play-{key}"))
        .role("button")
        .focusable(true)
        .label(format!("{}, {kind}, {name}", t.play))
        .on_press(move |s: &mut State, tx: &mut Tx| {
            tx.blur();
            s.remember_search();
            let ids = if let Some(release) = &release {
                let mut ids = release.to_vec();
                library::sort_album(&mut ids);
                ids
            } else {
                let mut ids = s.matching_tracks("");
                ids.retain(|&id| artist.is_none_or(|(i, _)| s.catalog.artist_index(id) == i));
                ids
            };
            s.play_collection(ids, false);
        });
    let subtitle = if let Some(credit) = credit {
        if width < 300. * layout.scale {
            credit
        } else {
            &description
        }
    } else if s.search_query.text.trim().is_empty() {
        &songs
    } else if width < 220. * layout.scale {
        kind
    } else {
        &description
    };
    layout.search_collection(open, play, name, subtitle, image, width)
}

fn result(
    key: &str,
    name: &str,
    kind: &str,
    image: Image,
    l: Layout,
    held: Option<Target>,
    open: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let button = row()
        .key(key)
        .role("button")
        .focusable(true)
        .label(format!("{name}, {kind}"))
        .on_press(move |s: &mut State, tx: &mut Tx| {
            s.remember_search();
            open(s, tx);
        })
        .holds(held);
    l.search_result(button, name, kind, image)
}

pub(super) fn playback(tracks: &Arc<[usize]>, layout: Layout, t: &Strings) -> El {
    let action = |key: &str, name: &str, symbol, shuffle| {
        let ids = tracks.clone();
        row()
            .key(key)
            .size(48., 48.)
            .center()
            .radius(24.)
            .press_fill(layout.accent.alpha(0.12))
            .role("button")
            .focusable(true)
            .label(format!("{name}, {} · {}", t.tracks, ids.len()))
            .on_press(move |s: &mut State, tx: &mut Tx| {
                tx.blur();
                s.remember_search();
                s.play_collection(ids.to_vec(), shuffle);
            })
            .child(rune::icon(symbol, 21.).color(layout.accent))
    };
    let save = row()
        .key("save-search")
        .size(48., 48.)
        .center()
        .radius(24.)
        .press_fill(layout.accent.alpha(0.12))
        .role("button")
        .focusable(true)
        .label(format!("{} · {}", t.smart, t.saved_query))
        .on_press(State::save_search_as_list)
        .child(rune::icon(&super::pages::ADD, 21.).color(layout.accent));
    row()
        .child(action(
            "play-results",
            t.play,
            &crate::controls::PLAYER_PLAY,
            false,
        ))
        .child(action(
            "shuffle-results",
            t.shuffle,
            &crate::look::SHUFFLE,
            true,
        ))
        .child(save)
}

/// One row above the songs, by position in what it names.
#[derive(Clone, Copy, Debug, Hash)]
enum Match {
    Artist(usize),
    Album(usize),
    List(usize),
    Metadata(usize),
    Lyric { search: usize, at: usize },
}

/// Rows of one shape. Only those near the viewport are built.
pub(super) struct Matches {
    entries: Arc<index::Entries>,
    items: Arc<[Match]>,
    layout: Layout,
    strings: &'static Strings,
    width: f32,
}

impl Matches {
    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn version(&self) -> impl std::hash::Hash + use<> {
        (self.entries.revision, self.items.clone())
    }

    pub fn key(&self, at: usize) -> String {
        format!("{:?}", self.items[at])
    }

    pub fn row(&self, s: &State, at: usize) -> Option<El> {
        let (l, t) = (self.layout, self.strings);
        Some(match self.items[at] {
            Match::Lyric { search, at } => {
                if search != s.lyric_search.id {
                    return None;
                }
                let (index, snippet) = s.lyric_search.hits.get(at)?;
                let i = *index;
                let title = &s.catalog.tracks()[i].title;
                result(
                    &format!("found-lyric-{i}"),
                    &format!("{title} · {}", s.playback_credit(i)),
                    &snippet.text,
                    Image::Song(s.cover_id(i), snippet.highlight.clone()),
                    l,
                    Some(Target::Track(i)),
                    move |s, tx| {
                        if s.lyric_search.id == search {
                            tx.blur();
                            let ids = s.lyric_search.hits.iter().map(|hit| hit.0).collect();
                            s.select_track(i, Some(ids));
                        }
                    },
                )
            }
            Match::Artist(i) => {
                let entry = &self.entries.artists[i];
                let artist = Some((entry.index, entry.name));
                collection(s, l, t, self.width, artist, &entry.tracks)
            }
            Match::Album(i) => {
                collection(s, l, t, self.width, None, &self.entries.albums[i].tracks)
            }
            Match::List(i) => {
                let list = s.pages.lists.get(i)?;
                result(
                    &format!("found-list-{i}"),
                    &list.name,
                    t.playlist,
                    Image::Playlist(s.playlist_ids(list).last().map(|&id| s.cover_id(id))),
                    l,
                    Some(Target::List(i)),
                    move |s, tx| s.show(Route::List(i), tx),
                )
            }
            Match::Metadata(i) => {
                let entry = &self.entries.metadata[i];
                let (kind, track) = (entry.kind, entry.track);
                let (key, label) = match kind {
                    1 => (format!("found-meta-1-{track}"), t.year),
                    2 => (format!("found-meta-2-{track}"), t.composer),
                    3 => (format!("found-folder-{track}"), t.folder),
                    _ => (format!("found-genre-{track}"), t.genres),
                };
                result(
                    &key,
                    &entry.name,
                    label,
                    Image::Credit,
                    l,
                    None,
                    move |s, tx| s.show(Route::Group(kind, track), tx),
                )
            }
        })
    }
}

/// Song rows share Library's sorting, favorites and transport controls.
pub(super) fn groups(
    s: &State,
    l: Layout,
    t: &'static Strings,
    songs: bool,
    width: f32,
) -> (El, bool) {
    use Filter::*;
    let query = girabrani_library::fold(s.search_query.text.trim());
    let (entries, found) = s.found(t);
    let positions = |items: &[usize], kind: fn(usize) -> Match| -> Vec<Match> {
        items.iter().map(|&i| kind(i)).collect()
    };
    let playlists = s
        .pages
        .lists
        .iter()
        .enumerate()
        .filter(|(_, list)| girabrani_library::fold(&list.name).contains(&query))
        .map(|(i, _)| Match::List(i))
        .collect();
    let mut groups = vec![
        (Artists, t.artists, positions(&found.artists, Match::Artist)),
        (Albums, t.albums, positions(&found.albums, Match::Album)),
        (Playlists, t.playlists, playlists),
        (
            Metadata,
            t.metadata,
            positions(&found.metadata, Match::Metadata),
        ),
    ];
    groups.retain(|(_, _, rows)| !rows.is_empty());
    let mut filters = vec![(All, t.all)];
    if songs {
        filters.push((Songs, t.tracks));
    }
    filters.push((Lyrics, t.lyric_filter));
    filters.extend(groups.iter().map(|(kind, title, _)| (*kind, *title)));
    let active = if filters.iter().any(|(kind, _)| *kind == s.search_filter) {
        s.search_filter
    } else {
        All
    };
    let mut body = col().w_full().gap(12.);
    let mut strip = row()
        .key("search-filters")
        .w_full()
        .gap(4.)
        .px(6.)
        .scroll_x()
        .scroll_mouse_drag(true);
    for (kind, title) in filters {
        let selected = kind == active;
        let chip = row()
            .key(format!("filter-{kind:?}"))
            .role("radio")
            .checked(selected)
            .label(title)
            .focusable(true)
            .min_h(48.)
            .center()
            .on_press(move |s: &mut State, tx: &mut Tx| {
                s.search_filter = kind;
                tx.scroll_to_instant("viewport", 0., 0.);
            });
        strip = strip.child(l.search_filter(chip, title, selected));
    }
    body = body.child(strip);
    let empty = groups.is_empty() && !songs && active == All;
    let mut highlights = Vec::new();
    let mut details = Vec::new();
    if active == Lyrics {
        let search = &s.lyric_search;
        if search.scanning {
            body = body.child(crate::navigation::section(t.scanning_lyrics, l));
        } else if search.hits.is_empty() {
            body =
                body.child(l.empty_state(&crate::navigation::SEARCH, t.empty, t.lyric_search_hint));
        }
        details.extend((0..search.hits.len()).map(|at| Match::Lyric {
            search: search.id,
            at,
        }));
    }
    for (kind, _, rows) in groups {
        if active != All && active != kind {
            continue;
        }
        if kind == Artists || kind == Albums {
            highlights.extend(rows);
        } else {
            details.extend(rows);
        }
    }
    if !highlights.is_empty() || !details.is_empty() {
        let rows = |items: Vec<Match>| Matches {
            entries: entries.clone(),
            items: items.into(),
            layout: l,
            strings: t,
            width,
        };
        body = body.child(l.search_matches(s, rows(highlights), rows(details), width));
    }
    (body, empty || songs && matches!(active, All | Songs))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Style, Tab,
        tests::{album_runtime, tap},
    };
    use girabrani_library::Playlist;
    use rune::TextEdit;

    #[test]
    fn artist_and_album_rows_follow_visible_tracks_in_catalog_order() {
        let mut s = State {
            catalog: girabrani_library::Catalog::album(),
            ..State::default()
        };
        let artists = s.artist_rows();
        let album = s.suggested_release(1);
        assert_eq!(&*artists, &[0, 1, 3, 4]);
        assert_eq!(&*album, &[0, 1, 2, 3, 4, 5, 6, 7]);
        assert!(Arc::ptr_eq(&artists, &s.artist_rows()));
        assert!(Arc::ptr_eq(&album, &s.suggested_release(2)));

        s.ratings[2] = 4;
        s.ratings[1] = 5;
        s.settings.filter.minimum_rating = 4;
        assert_eq!(&*s.artist_rows(), &[2, 1]);
        assert_eq!(&*s.suggested_release(1), &[1, 2]);
        s.ratings[0] = 5;
        assert_eq!(&*s.artist_rows(), &[0, 1]);
        assert_eq!(&*s.suggested_release(2), &[0, 1, 2]);

        s.collection = Page::Artist("Luce");
        let queue = s.artist_tracks();
        assert_eq!(&*queue, &[0, 2]);
        assert!(Arc::ptr_eq(&queue, &s.artist_tracks()));
        s.settings.reverse_sort = true;
        assert_eq!(&*s.artist_tracks(), &[2, 0]);
        s.collection = Page::Artist("Echo Park");
        assert_eq!(&*s.artist_tracks(), &[1]);
    }

    #[test]
    #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
    fn search_play_keeps_the_results_and_clear_keeps_the_queue() {
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            let mut rt = album_runtime(430., 840., 1.);
            rt.update(move |s, _| {
                s.style = style;
                s.tab = Tab::Search;
                s.output = Some(crate::Output::new(std::sync::Arc::new(|_, _, _| {})));
                s.search_query = TextEdit::new("Luce");
            });
            rt.frame(0.016);
            tap(&mut rt, "filter-Artists");
            tap(&mut rt, "play-found-artist-0");
            assert_eq!(rt.state.queue, [0, 2]);
            assert_eq!(rt.state.selected, 0);
            assert!(rt.state.tab == Tab::Search && !rt.state.player.open);
            assert_eq!(rt.state.search_query.text, "Luce");
            tap(&mut rt, "clear-search");
            assert!(rt.state.search_query.text.is_empty());
            assert_eq!(rt.state.search_filter, Filter::All);
            assert_eq!(rt.state.queue, [0, 2]);
            tap(&mut rt, "history-0");
            assert!(rt.find("result-0").is_some());
            tap(&mut rt, "filter-Songs");
            tap(&mut rt, "save-search");
            assert!(rt.find("list-query").is_some());
            tap(&mut rt, "smart");
            assert_eq!(rt.state.pages.current(), Some(Route::Editor(None)));
            assert!(rt.find("include-0").is_some());
            tap(&mut rt, "smart");
            assert!(rt.find("list-query").is_some());
            tap(&mut rt, "save-list");
            let list = &rt.state.pages.lists[0];
            assert_eq!(rt.state.playlist_ids(list), [0, 2]);
            assert_eq!(list.name, "Luce");
            let mut restored = State::default();
            restored.restore(&rt.state.snapshot());
            restored.pages.composers[1] = "Luce".into();
            assert_eq!(restored.playlist_ids(&restored.pages.lists[0]), [0, 1, 2]);
            tap(&mut rt, "sort");
            tap(&mut rt, "reverse-sort");
            tap(&mut rt, "order-0");
            tap(&mut rt, "play-results");
            assert_eq!(rt.state.queue, [2, 0]);
            restored.restore(&rt.state.snapshot());
            assert_eq!(restored.playlist_ids(&restored.pages.lists[0]), [2, 0]);
            tap(&mut rt, "sort");
            tap(&mut rt, "reverse-sort");
            tap(&mut rt, "order-0");
            tap(&mut rt, "shuffle-results");
            assert_eq!(rt.state.before_shuffle.as_deref(), Some(&[0, 2][..]));
            tap(&mut rt, "play-results");
            assert_eq!(rt.state.queue, [0, 2]);
            assert_eq!(rt.state.search_filter, Filter::Songs);
            assert_eq!(rt.state.pages.searches, ["Luce"]);
            tap(&mut rt, "clear-search");
            tap(&mut rt, "clear-history");
            assert!(rt.state.pages.searches.is_empty());
            tap(&mut rt, "play-suggest-album");
            assert_eq!(rt.state.queue, (0..8).collect::<Vec<_>>());
        }
    }

    #[test]
    fn album_suggestion_returns_to_empty_search() {
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            let mut rt = album_runtime(430., 1180., 1.);
            rt.update(move |s, _| {
                s.style = style;
                s.tab = Tab::Search;
            });
            rt.frame(0.016);
            tap(&mut rt, "suggest-album");
            assert_eq!(rt.state.collection, Page::Album);
            tap(&mut rt, "back");
            assert!(rt.state.tab == Tab::Search);
            assert!(rt.state.search_query.text.is_empty());
            assert!(rt.find("suggest-album").is_some());
        }
    }

    #[test]
    fn results_filter_and_return_to_the_search_source() {
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            let mut rt = album_runtime(540., 1180., 1.);
            rt.update(move |s, _| {
                s.style = style;
                s.tab = Tab::Search;
                s.search_query = TextEdit::new("luce");
                s.pages.lists.push(Playlist {
                    name: "LUCE".into(),
                    ..Default::default()
                });
                s.pages.composers[0] = "Luce".into();
                s.pages.composers[2] = "Luce".into();
            });
            rt.frame(0.016);
            assert!(rt.find("found-meta-2-2").is_none());
            tap(&mut rt, "filter-Songs");
            assert!(rt.find("found-list-0").is_none());
            assert!(rt.find("result-0").is_some());
            tap(&mut rt, "filter-Artists");
            assert!(rt.find("result-0").is_none());
            tap(&mut rt, "found-artist-0");
            assert_eq!(rt.state.collection, Page::Artist("Luce"));
            tap(&mut rt, "back");
            assert!(rt.state.tab == Tab::Search);
            tap(&mut rt, "filter-All");
            tap(&mut rt, "found-list-0");
            assert_eq!(rt.state.pages.current(), Some(Route::List(0)));
            tap(&mut rt, "page-back");
            tap(&mut rt, "found-meta-2-0");
            assert_eq!(rt.state.pages.current(), Some(Route::Group(2, 0)));
            assert_eq!(rt.state.pages.searches, ["luce"]);
            tap(&mut rt, "page-back");
            rt.update(|s, _| s.search_query = TextEdit::new("sessions"));
            rt.frame(0.016);
            tap(&mut rt, "found-album");
            assert_eq!(rt.state.collection, Page::Album);
            tap(&mut rt, "back");
            assert_eq!(rt.state.search_query.text, "sessions");
            assert_eq!(rt.state.query.text, "echo park");
        }
    }
}

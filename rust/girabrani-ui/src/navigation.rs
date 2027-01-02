use super::home_order::Section;
use super::{Layout, State, art, strings::Strings, track_row};
use crate::held::{Holds, Target};
use crate::knob::Press;
use girabrani_themes::Style;
use rune::{Color, El, Icon, Spring, Tx, col, el, icon, row};
use std::sync::Arc;

mod picks;
mod releases;

const RECENT_ROWS: usize = 4;
const RECENT_LIMIT: usize = 1 + RECENT_ROWS * 3;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Tab {
    Home,
    #[default]
    Library,
    Search,
}

impl Tab {
    const ALL: [Self; 3] = [Self::Home, Self::Library, Self::Search];

    pub(super) fn destination(self, t: &Strings) -> (&'static str, &'static str, &'static Icon) {
        match self {
            Self::Home => ("tab-home", t.home, &HOME),
            Self::Library => ("tab-library", t.library, &LIBRARY),
            Self::Search => ("tab-search", t.search_short, &SEARCH),
        }
    }

    pub fn title(self, strings: &Strings) -> &'static str {
        match self {
            Self::Home => strings.home,
            Self::Library => strings.tracks,
            Self::Search => strings.search_short,
        }
    }

    pub(super) fn select(self, state: &mut State, tx: &mut Tx) {
        if self != state.tab || state.pages.current().is_some() {
            state.forward.clear();
        }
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
    layout.home_title(title).px(10.0).py(8.0)
}

// Keep track selection separate from layout. A resize or a cover change
// should never have to scan the library for the same recommendations.
#[derive(PartialEq)]
struct HomeStamp {
    catalog: u64,
    suggestions: u64,
    ratings: u64,
    filter: girabrani_library::LibraryFilter,
    favorites: Option<u64>,
    plays: Option<u64>,
    recent: Option<(u64, usize, Option<usize>)>,
    personalize_albums: bool,
}

pub(super) struct HomeRows {
    revision: u64,
    stamp: HomeStamp,
    has_visible: bool,
    suggested: Vec<usize>,
    saved: Arc<[usize]>,
    frequent: Vec<usize>,
    artists: Vec<usize>,
    recent: Vec<usize>,
    oldest: Option<usize>,
    related: Vec<usize>,
    pins: Vec<crate::library::Page>,
    from_artists: Vec<usize>,
    releases: Vec<usize>,
}

impl State {
    fn home_rows(&self) -> std::cell::Ref<'_, HomeRows> {
        let stamp = HomeStamp {
            catalog: self.catalog.revision(),
            suggestions: self.radio.revision,
            ratings: self.ratings.revision(),
            filter: self.settings.filter,
            favorites: (!self.settings.hide_saved).then(|| self.favorites.revision()),
            plays: (!self.settings.hide_frequent).then(|| self.play_counts.revision()),
            recent: (!self.settings.hide_recent).then(|| {
                (
                    self.play_counts.revision(),
                    self.recently_played.len(),
                    self.recently_played.first().copied(),
                )
            }),
            personalize_albums: !self.hides_home(Section::Albums)
                && !self.hides_home(Section::ForYou)
                && girabrani_library::local_count() > 0,
        };
        let pins = if stamp.personalize_albums && !self.hides_home(Section::Pinned) {
            self.pages.pinned_collections.as_slice()
        } else {
            &[]
        };
        if self
            .home_rows
            .borrow()
            .as_ref()
            .is_none_or(|rows| rows.stamp != stamp || rows.pins != pins)
        {
            let visible: Vec<_> = self.library_ids().collect();
            let mut saved = Vec::new();
            let mut frequent = Vec::new();
            for &i in &visible {
                if stamp.favorites.is_some() && self.favorites[i] {
                    saved.push(i);
                }
                if stamp.plays.is_some() && self.play_counts[i] > 1 {
                    frequent.push(i);
                }
            }
            let rank = |&i: &usize| (std::cmp::Reverse(self.play_counts[i]), i);
            if frequent.len() > 3 {
                frequent.select_nth_unstable_by_key(3, rank);
                frequent.truncate(3);
            }
            frequent.sort_unstable_by_key(rank);
            let mut seen = std::collections::HashSet::new();
            let artists = visible
                .iter()
                .copied()
                .filter(|&i| seen.insert(self.catalog.artist_index(i)))
                .take(12)
                .collect();
            // A filter can hide a long stretch of history. Resolve it only on a change.
            let mut history = self
                .recently_played
                .iter()
                .copied()
                .filter(|&i| i < self.catalog.tracks().len() && self.visible_in_library(i));
            let mut recent = Vec::new();
            let mut oldest = None;
            let mut related = Vec::new();
            if stamp.recent.is_some() {
                recent.extend(history.by_ref().take(RECENT_LIMIT));
                oldest = history
                    .rev()
                    .chain(recent.iter().copied().rev())
                    .find(|&i| self.suggest(i) && Some(&i) != recent.first());
                if let Some(&first) = recent.first()
                    && self.suggest(first)
                    && !self.catalog.artist(first).trim().is_empty()
                {
                    let artist = self.catalog.artist_index(first);
                    related.extend(
                        visible
                            .iter()
                            .copied()
                            .filter(|&i| {
                                self.catalog.artist_index(i) == artist
                                    && !recent.contains(&i)
                                    && Some(i) != oldest
                            })
                            .take(12),
                    );
                }
            }
            let has_visible = !visible.is_empty();
            let mut suggested = visible;
            if !self.radio.less.is_empty() {
                suggested.retain(|&i| self.suggest(i));
            }
            let (releases, from_artists) = releases::latest(self, &suggested, &stamp, pins);
            self.home_rows.replace(Some(HomeRows {
                revision: girabrani_library::next_revision(),
                stamp,
                has_visible,
                suggested,
                saved: saved.into(),
                frequent,
                artists,
                recent,
                oldest,
                related,
                pins: pins.to_vec(),
                from_artists,
                releases,
            }));
        }
        std::cell::Ref::map(self.home_rows.borrow(), |rows| rows.as_ref().unwrap())
    }
}

#[test]
fn home_rows_follow_filters_ratings_play_counts_and_replaced_catalogs() {
    let mut s = State {
        catalog: crate::Catalog::album(),
        ..Default::default()
    };
    s.favorites[2] = true;
    s.play_counts[..5].copy_from_slice(&[2, 4, 5, 4, 9]);
    let saved = s.home_rows().saved.clone();
    assert_eq!(&*saved, &[2]);
    assert_eq!(s.home_rows().frequent, [4, 2, 1]);
    assert!(Arc::ptr_eq(&saved, &s.home_rows().saved));
    s.play_counts[0] = 7;
    assert_eq!(s.home_rows().frequent, [4, 0, 2]);
    s.settings.filter.minimum_rating = 3;
    assert!(!s.home_rows().has_visible);
    s.ratings[2] = 4;
    assert_eq!(s.home_rows().artists, [2]);
    assert_eq!(&*s.home_rows().saved, &[2]);
    s.settings.hide_frequent = true;
    assert!(s.home_rows().frequent.is_empty());
    s.favorites[2] = false;
    assert!(s.home_rows().saved.is_empty());
    s.catalog = crate::Catalog::default();
    assert!(!s.home_rows().has_visible);
}

#[test]
fn phone_recents_show_a_swipeable_row_and_follow_the_current_track() {
    use crate::tests::{album_runtime, tap};
    use girabrani_platform::Status;
    for style in [Style::Liquid, Style::Material, Style::Miuix] {
        let mut rt = album_runtime(390., 1060., 1.);
        rt.update(move |s, _| {
            s.style = style;
            s.tab = Tab::Home;
            s.query = Default::default();
            s.sync_playback(2, Status::Paused, 8500);
            s.recently_played = (0..7).collect();
            s.settings.track_action = 2;
        });
        rt.frame(0.016);
        let entries = rt.elements();
        let rect = |name| {
            entries
                .iter()
                .find(|e| !e.exiting && e.key.as_deref() == Some(name))
                .unwrap_or_else(|| panic!("missing {name} in {style:?}"))
                .rect
        };
        let [x, y, w, _] = rect("recent-1");
        let [left, _, width, _] = rect("home-listening");
        let fourth = rect("recent-4");
        let fifth = rect("recent-5");
        assert!(fourth[0] >= x + 3. * w);
        assert!(fourth[0] < left + width && fourth[0] + w > left + width);
        assert!(fifth[0] >= fourth[0] + w && (fifth[1] - y).abs() < 1.);
        let badge = rect("recent-current");
        assert_eq!(&badge[..2], &rect("recent-2")[..2]);
        assert_eq!(&badge[2..], &[w, w]);
        tap(&mut rt, "recent-3");
        assert_eq!(rt.state.additions, [3]);
        assert_eq!(rt.state.selected, 2);
        rt.update(|s, _| s.sync_playback(1, Status::Playing, 0));
        rt.frame(0.016);
        assert_eq!(rt.state.home_rows().recent[0], 1);
        assert!(rt.find("recent-current").is_none());
        rt.update(|s, _| s.settings.hide_recent = true);
        rt.frame(0.016);
        assert!(rt.find("recent-columns").is_none());
        assert!(rt.state.home_rows().recent.is_empty());
        assert!(rt.panic_report().is_none());
    }
}

#[test]
fn cached_shelves_follow_edits_without_changing_their_length() {
    for width in [390., 960., 1280.] {
        let mut rt = crate::tests::album_runtime(width, 820., 1.);
        rt.update(|s, _| {
            s.tab = Tab::Home;
            s.pages.pins = vec![0];
            s.pages.lists.push(girabrani_library::Playlist {
                name: "Evening".into(),
                tracks: vec![0, 2],
                rule: None,
            });
        });
        rt.frame(0.016);
        assert!(rt.find("pinned-0").is_some());
        rt.update(|s, _| {
            s.pages.pins[0] = 2;
            s.pages.lists[0].name = "Morning".into();
        });
        rt.frame(0.016);
        assert!(rt.find("pinned-0").is_none());
        assert!(rt.find("pinned-2").is_some());
        assert!(
            rt.elements()
                .iter()
                .any(|e| !e.exiting && e.text.as_deref() == Some("Morning"))
        );
        rt.update(|s, _| {
            s.tab = Tab::Search;
            s.pages.searches = vec!["Dune".into()];
        });
        rt.frame(0.016);
        assert!(rt.find("history-0").is_some());
        rt.update(|s, _| s.pages.searches[0] = "Halo".into());
        rt.frame(0.016);
        crate::tests::tap(&mut rt, "history-0");
        assert_eq!(rt.state.search_query.text, "Halo");
    }
}

#[test]
fn wide_liquid_home_follows_the_playhead_and_saved_resume_point() {
    use girabrani_platform::Status;
    let mut rt = crate::tests::album_runtime(1360., 820., 1.);
    rt.update(|s, _| {
        s.style = Style::Liquid;
        s.tab = Tab::Home;
        s.query = Default::default();
        s.sync_playback(1, Status::Paused, 8500);
        s.recently_played = vec![1, 2, 3];
        s.settings.resume_track = true;
    });
    let stamp = |rt: &rune::Runtime<State>| {
        rt.elements()
            .into_iter()
            .find(|e| !e.exiting && e.key.as_deref() == Some("listening-time"))
            .and_then(|e| e.text)
    };
    rt.frame(0.016);
    assert_eq!(stamp(&rt).as_deref(), Some("0:08 / 0:17"));
    rt.update(|s, _| s.player.preview = Some(12000));
    rt.frame(0.016);
    assert_eq!(stamp(&rt).as_deref(), Some("0:12 / 0:17"));
    rt.update(|s, _| {
        s.settings.hide_vinyl = true;
        s.sync_playback(2, Status::Paused, 3000);
    });
    rt.frame(0.016);
    assert_eq!(stamp(&rt).as_deref(), Some("0:08 / 0:17"));
    rt.update(|s, _| s.settings.resume_track = false);
    rt.frame(0.016);
    assert!(stamp(&rt).is_none());
    rt.update(|s, _| {
        s.settings.resume_track = true;
        s.settings.track_action = 2;
    });
    rt.frame(0.016);
    assert!(stamp(&rt).is_none());
    crate::tests::tap(&mut rt, "recent-1");
    assert_eq!(rt.state.additions, [1]);
    assert_eq!(rt.state.selected, 2);
}

#[test]
fn wide_material_home_keeps_four_recents_beside_the_featured_track() {
    let mut rt = crate::tests::album_runtime(1560., 960., 1.);
    rt.update(|s, _| {
        s.style = Style::Material;
        s.tab = Tab::Home;
        s.query = Default::default();
        s.recently_played = (0..7).collect();
    });
    rt.frame(0.016);
    let (x, y) = rt.find("recent-0").unwrap();
    let (first, top) = rt.find("recent-1").unwrap();
    let (last, bottom) = rt.find("recent-4").unwrap();
    assert!(first > x && first == last && top < y && bottom > y);
    assert!(rt.find("recent-5").unwrap().0 > first);
    assert!(rt.find("recent-columns").is_none());
}

#[test]
fn smart_shortcuts_follow_history_order_rule_changes_and_library_filters() {
    use girabrani_library::{MatchMode, Playlist, Rule};
    let mut s = State {
        catalog: crate::Catalog::album(),
        recently_played: vec![1, 2, 3, 4, 0],
        ..Default::default()
    };
    let mut list = Playlist {
        rule: Some(Rule::Group {
            mode: MatchMode::All,
            rules: vec![Rule::Recent, Rule::Search(String::new())],
        }),
        ..Default::default()
    };
    assert_eq!(s.shortcut_tracks(2, &list), (5, vec![1, 2, 3, 4]));
    s.recently_played.swap(0, 4);
    assert_eq!(s.shortcut_tracks(2, &list), (5, vec![0, 2, 3, 4]));
    list.rule = Some(Rule::MostPlayed);
    s.play_counts[..3].copy_from_slice(&[4, 1, 4]);
    assert_eq!(s.shortcut_tracks(2, &list), (3, vec![0, 2, 1]));
    s.play_counts[1] = 8;
    assert_eq!(s.shortcut_tracks(2, &list), (3, vec![1, 0, 2]));
    s.settings.filter.minimum_rating = 4;
    s.ratings[2] = 5;
    assert_eq!(s.shortcut_tracks(2, &list), (1, vec![2]));
    list.rule = Some(Rule::Favorites);
    assert_eq!(s.shortcut_tracks(2, &list), (0, vec![]));
    s.favorites[2] = true;
    assert_eq!(s.shortcut_tracks(2, &list), (1, vec![2]));
    list.rule = None;
    list.tracks = vec![3, 1];
    assert_eq!(s.shortcut_tracks(2, &list), (2, vec![3, 1]));
}

#[test]
fn short_home_keeps_the_upcoming_credit_above_the_dock() {
    for style in [Style::Liquid, Style::Material, Style::Miuix] {
        let mut rt = crate::tests::album_runtime(320., 640., 1.);
        rt.update(move |s, _| {
            s.style = style;
            s.tab = Tab::Home;
            s.query = Default::default();
            s.sync_playback(0, girabrani_platform::Status::Paused, 0);
        });
        rt.set_safe_area([40., 0., 16., 0.]);
        for size in [
            (320., 640.),
            (320., 800.),
            (360., 800.),
            (374., 832.),
            (412., 812.),
        ] {
            rt.set_viewport(size, 1.);
            rt.frame(0.016);
            let [_, top, _, height] = rt.presented("next-shelf").unwrap().0;
            let [_, dock, _, _] = rt.presented("dock").unwrap().0;
            assert!(
                top + height <= dock,
                "{style:?} at {size:?}, shelf ends at {}, dock at {}",
                top + height,
                dock
            );
        }
    }
}

#[test]
fn fresh_home_keeps_sleeves_apart_and_respects_the_section_order() {
    for style in [Style::Liquid, Style::Material, Style::Miuix] {
        let mut rt = crate::tests::album_runtime(430., 840., 1.);
        rt.update(move |s, _| {
            s.style = style;
            s.tab = Tab::Home;
            s.query = Default::default();
        });
        rt.frame(0.016);
        let y = |key| rt.find(key).unwrap().1;
        assert!(y("home-next") < y("home-artists") && y("home-artists") < y("explore-strip"));
        let mut jackets: Vec<_> = rt
            .elements()
            .into_iter()
            .filter(|e| !e.exiting && e.key.as_deref() == Some("sleeve"))
            .map(|e| e.rect)
            .collect();
        jackets.sort_by(|a, b| a[0].total_cmp(&b[0]));
        assert!(jackets.len() >= 2);
        for pair in jackets.windows(2) {
            assert!(pair[0][0] + pair[0][2] < pair[1][0], "{style:?}: {pair:?}");
        }
    }
}

#[test]
fn home_shows_upcoming_unless_the_queue_is_visible() {
    use crate::tests::{album_runtime, tap};
    for style in [Style::Liquid, Style::Material, Style::Miuix] {
        let mut rt = album_runtime(1440., 900., 1.);
        rt.update(move |s, _| {
            s.style = style;
            s.tab = Tab::Home;
            s.set_queue(vec![1, 2, 3]);
            s.pages.pulled = Some(3);
        });
        rt.frame(0.016);
        assert!(rt.find("desktop-queue").is_some());
        assert!(rt.find("home-next").is_none());
        tap(&mut rt, "desktop-show-lyrics");
        assert!(rt.find("home-next").is_some());
        tap(&mut rt, "desktop-show-queue");
        assert!(rt.find("home-next").is_none());
        tap(&mut rt, "desktop-queue-handle");
        assert!(rt.find("next-3").is_some());
        tap(&mut rt, "desktop-queue-handle");
        assert!(rt.find("home-next").is_none());
        rt.set_viewport((390., 844.), 1.);
        rt.frame(0.016);
        assert!(rt.find("next-3").is_some());
        assert_eq!(rt.state.pages.pulled, Some(3));
    }
}

#[test]
fn upcoming_shelf_refreshes_after_a_same_length_queue_edit() {
    let mut rt = crate::tests::album_runtime(390., 866., 1.);
    rt.update(|s, _| {
        s.tab = Tab::Home;
        s.set_queue(vec![1, 2, 3]);
    });
    rt.frame(1. / 120.);
    rt.frame(1. / 120.);
    assert!(rt.find("next-2").is_some());
    for replacement in [0, 4, 5, 6, 7, 2, 4] {
        rt.update(move |s, _| s.set_queue(vec![1, replacement, 3]));
        rt.frame(1. / 120.);
        for id in 0..8 {
            assert_eq!(
                rt.find(&format!("next-{id}")).is_some(),
                id == replacement || id == 3
            );
        }
    }
    rt.update(|s, _| {
        s.settings.filter.minimum_rating = 4;
        s.ratings[3] = 5;
    });
    rt.frame(1. / 120.);
    assert!(rt.find("next-4").is_none());
    assert!(rt.find("next-3").is_some());
}

// Scroll, playback and dock gestures all update the root view. Reuse unchanged
// shelves across those updates, including when a tablet gains a sidebar.
pub(super) fn memo_shelf(
    s: &State,
    l: Layout,
    t: &Strings,
    width: f32,
    key: &str,
    content: impl std::hash::Hash,
    build: impl FnOnce() -> El,
) -> El {
    let appearance = (
        l.style as u8,
        l.dark,
        l.theme,
        l.dynamic,
        l.scale.to_bits(),
        l.pixel_scale.to_bits(),
        width.to_bits(),
        &s.pages.fonts.app,
        std::ptr::from_ref(t),
        (
            l.metal,
            l.glass,
            l.inline_glass,
            l.tonal,
            l.reduced_motion,
            l.show_vinyl,
        ),
    );
    let library = (
        s.catalog.revision(),
        s.pages.covers.revision(),
        s.pages.artwork.saved.revision(),
        art::home_revision(),
    );
    rune::memo(key, (appearance, library, content), build)
}

#[derive(Hash)]
struct PlaylistTile<'a> {
    name: &'a str,
    count: usize,
    covers: Vec<usize>,
}

/// The playlists and artists shelves.
fn collection_shortcuts(
    s: &State,
    layout: Layout,
    strings: &Strings,
    width: f32,
    artist_ids: &[usize],
    previews: &[PlaylistTile<'_>],
) -> (Option<El>, Option<El>) {
    use super::pages::Route;
    let mut playlists = None;
    if !previews.is_empty() {
        let tiles = previews
            .iter()
            .enumerate()
            .map(|(i, list)| {
                let covers = &list.covers;
                let tile = if layout.style == Style::Liquid {
                    let count = super::library::song_count(list.count, strings);
                    let cover = covers
                        .first()
                        .map(|&id| (super::art::tile(id), super::art::palette(id)));
                    layout.tall_card(list.name, &count, cover, width, &super::player::LIST)
                } else {
                    layout.shortcut(list.name, covers)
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
    if s.hides_home(Section::Artists) || artist_ids.is_empty() {
        return (playlists, None);
    }
    let artists = memo_shelf(
        s,
        layout,
        strings,
        width,
        "artists-shelf",
        artist_ids,
        || artist_shelf(s, layout, strings, width, artist_ids),
    );
    (playlists, Some(artists))
}

fn artist_shelf(
    s: &State,
    layout: Layout,
    strings: &Strings,
    width: f32,
    artist_ids: &[usize],
) -> El {
    use super::library::Page;
    let mut artists = Vec::new();
    for &i in artist_ids {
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
    shelf(layout, strings, names, [width, stride], artists)
}

// Use the same seek preview and per-track resume policy as playback. Only
// whole seconds belong in the shelf cache, even during a continuous drag.
fn listening_seconds(s: &State, i: usize) -> Option<u32> {
    if s.player.has_session && s.selected == i {
        let (ms, _) = crate::controls::mini_position(s, girabrani_library::duration_ms(i));
        return Some(ms / 1000);
    }
    let saved = s.resume_at(i);
    (saved > 0 && s.settings.track_action != 2).then_some(saved / 1000)
}

fn track_action(s: &State, t: &Strings, pause: bool) -> (&'static str, &'static Icon) {
    match s.settings.track_action {
        2 => (t.enqueue, &super::pages::ADD),
        1 => (t.expand, &super::library::CHEVRON),
        _ if pause => (t.pause, &super::controls::PAUSE),
        _ if s.settings.pause_on_select => (t.song, &super::library::CHEVRON),
        _ => (t.play, &super::controls::PLAY),
    }
}

fn featured(
    s: &State,
    l: Layout,
    t: &Strings,
    size: [f32; 2],
    i: usize,
    context: &str,
    elapsed: Option<u32>,
) -> El {
    let title = &s.catalog.tracks()[i].title;
    let artist = s.playback_credit(i);
    let pause = s.selected == i && s.status.active() && s.settings.track_action == 0;
    let (action, symbol) = track_action(s, t, pause);
    let words = [title, artist, context];
    let total = girabrani_library::duration_ms(i) / 1000;
    let card = l.home_hero(words, s.cover_id(i), size, (symbol, action), elapsed, total);
    card.role("button")
        .a11y_selected(s.player.has_session && s.selected == i)
        .focusable(true)
        .tab_always(true)
        .press_on_return()
        .label(format!("{context}, {title}, {artist}, {action}"))
        .on_press(move |s: &mut State| {
            if pause && s.selected == i {
                s.request(i, false);
            } else {
                s.select_track(i, None);
            }
        })
        .draggable_track(i)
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
                    s.open_album_from(index, true, tx);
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

/// The selected song when it is eligible for recommendations.
fn current_song(s: &State, ids: &[usize]) -> usize {
    if s.visible_in_library(s.selected) && s.suggest(s.selected) {
        s.selected
    } else {
        ids[0]
    }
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
    if !l.wide_content(width) {
        return l.home_shelf(title, items);
    }
    let heading = row()
        .w_full()
        .min_h(34.)
        .center_y()
        .gap(8.)
        .child(l.home_title(title).grow(1.).min_w(0.))
        .children(overflow.then(|| arrows(l, t, key, stride * 3.)));
    col().w_full().gap(10.).child(heading).child(l.shelf(items))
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
fn upcoming_shelf(s: &State, l: Layout, t: &Strings, [width, height]: [f32; 2]) -> Option<El> {
    let visible = |&i: &usize| s.visible_in_library(i);
    let next: Vec<_> = if s.queue.is_empty() {
        (s.selected + 1..s.catalog.tracks().len())
            .filter(visible)
            .take(18)
            .collect()
    } else {
        let after = s.queue_position(s.selected)? + 1;
        s.queue[after..]
            .iter()
            .copied()
            .filter(visible)
            .take(18)
            .collect()
    };
    let first = *next.first()?;
    let pulled = s.pages.pulled.filter(|i| next.contains(i)).unwrap_or(first);
    let front = next.iter().position(|&i| i == pulled)?;
    Some(memo_shelf(
        s,
        l,
        t,
        width,
        "next-shelf",
        (&next, front, height.to_bits(), l.show_vinyl),
        || upcoming_records(s, l, t, [width, height], &next, front),
    ))
}

fn upcoming_records(
    s: &State,
    l: Layout,
    t: &Strings,
    [width, height]: [f32; 2],
    next: &[usize],
    front: usize,
) -> El {
    let count = next.len();
    let size = super::look::Crate::upcoming(l, width, height);
    let sleeve = |i: usize| super::look::Sleeve {
        release: None,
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
    let order = next.to_vec();
    // Playback can remount the shelf (for example when Recent appears).
    // Restore the pulled record before drawing, without interrupting a drag.
    let offset = size.offset(front, count);
    let crate_of = l
        .records(
            "home-next",
            records,
            front,
            &sleeve(next[front]),
            move |s, at| {
                s.pages.pulled = order.get(at).copied();
            },
        )
        .key(format!("upcoming-{}-{count}-{}", next[0], l.show_vinyl))
        .on_mount_any(move |tx| tx.scroll_to_instant("home-next", offset, 0.));
    col()
        .key("next-shelf")
        .w_full()
        .child(l.home_title(t.upcoming))
        .child(crate_of)
}

#[derive(Clone, Copy)]
pub(super) struct HomeSpace {
    pub size: [f32; 2],
    pub queue_visible: bool,
}

fn listening_shelves(
    s: &State,
    l: Layout,
    t: &Strings,
    space: HomeSpace,
    rows: &HomeRows,
) -> [Vec<El>; 3] {
    let [width, _] = space.size;
    let ids = &rows.suggested;
    let (opening, recent) = picks::shelves(s, l, t, space, rows);
    let song = |i: usize, side: f32, prefix: &str| {
        l.home_cover(
            s.cover_id(i),
            side,
            &s.catalog.tracks()[i].title,
            s.playback_credit(i),
            None,
        )
        .key(format!("{prefix}-{i}"))
        .on_press(move |s: &mut State| s.select_track(i, None))
        .holds(Some(Target::Track(i)))
    };
    let releases = &rows.releases;
    let side = l.shelf_side(width);
    let others: Vec<_> = ids
        .iter()
        .copied()
        .filter(|i| !recent.contains(i))
        .take(if s.settings.hide_discover { 0 } else { 12 })
        .collect();
    let explore = (!others.is_empty()).then(|| {
        memo_shelf(s, l, t, width, "explore-shelf", &others, || {
            let songs = others.iter().map(|&i| song(i, side, "tile")).collect();
            let names = [t.explore, "explore-strip"];
            shelf(l, t, names, [width, side + 12.], songs).key("explore-shelf")
        })
    });
    let album_count = releases.len() + rows.from_artists.len();
    if album_count > 1 && !s.hides_home(Section::Albums) {
        let side = if l.style == Style::Liquid {
            side.min((width - 20.) / 3. - 12.).clamp(94., 136.)
        } else {
            side
        };
        let mut albums = Vec::new();
        for (ids, key, names) in [
            (
                &rows.from_artists,
                "from-artists-shelf",
                [t.new_from_artists, "home-from-artists"],
            ),
            (releases, "albums-shelf", [t.new_albums, "home-albums"]),
        ] {
            // The recommendations already have a minimum of two. Keep a lone
            // album left in the general shelf after the split.
            if ids.is_empty() {
                continue;
            }
            albums.push(memo_shelf(s, l, t, width, key, ids, || {
                let mut cards = Vec::with_capacity(ids.len());
                for &i in ids {
                    let album = super::library::album_key(i);
                    let tracks = art::release_tracks(i);
                    let artist = super::library::album_credit(album, s, &tracks, t);
                    let card = l
                        .home_cover(s.release_cover(i), side, album.title, artist, Some(i))
                        .key(format!("new-album-{i}"))
                        .press_on_return()
                        .on_press(move |s: &mut State, tx: &mut Tx| s.open_album(i, tx))
                        .holds(Some(Target::Album(i)));
                    cards.push(card);
                }
                shelf(l, t, names, [width, side + 12.], cards).key(key)
            }));
        }
        return [opening, albums, explore.into_iter().collect()];
    }
    // Keep Explore in its own position even when no albums qualify. On a
    // fresh library it would otherwise repeat the adjacent queue covers.
    [opening, Vec::new(), explore.into_iter().collect()]
}

pub(super) fn home(s: &State, layout: Layout, strings: &Strings, space: HomeSpace) -> El {
    let [width, height] = space.size;
    let rows = s.home_rows();
    if !rows.has_visible {
        return super::library::filtered_library(layout, strings);
    }
    // Only the featured song shows a timer. Seeking within the same second
    // must not rebuild a feed of records or invalidate the virtual song list.
    let seconds = rows.recent.first().and_then(|&i| listening_seconds(s, i));
    let sections = s
        .settings
        .home
        .sections()
        .map(|sec| (sec as u8, s.hides_home(sec)));
    let playback = (
        (!space.queue_visible).then_some((s.queue_revision, s.pages.pulled)),
        s.selected,
        s.player.has_session,
        s.status as u8,
        s.settings.track_action,
        s.settings.pause_on_select,
        seconds,
        s.radio
            .station
            .as_ref()
            .and_then(|(station, _)| station.first()),
    );
    // A rename or reorder need not change the length of a playlist. Hash only
    // what its tile displays, never the entire playlist or playback queue.
    let lists: Vec<_> = s
        .pages
        .lists
        .iter()
        .take(if s.settings.hide_lists { 0 } else { 6 })
        .enumerate()
        .map(|(i, list)| {
            let (count, covers) = s.shortcut_covers(i, list);
            PlaylistTile {
                name: &list.name,
                count,
                covers,
            }
        })
        .collect();
    let anniversary = girabrani_library::release_anniversary();
    let version = (
        rows.revision,
        height.to_bits(),
        sections,
        playback,
        &s.pages.pins,
        &lists,
        anniversary,
    );
    memo_shelf(s, layout, strings, width, "home-feed", version, || {
        feed(s, layout, strings, space, &rows, &lists, anniversary)
    })
}

fn feed(
    s: &State,
    layout: Layout,
    strings: &Strings,
    space: HomeSpace,
    rows: &HomeRows,
    lists: &[PlaylistTile<'_>],
    anniversary: Option<(usize, i32)>,
) -> El {
    use super::pages::Route;
    let [width, height] = space.size;
    let [mut opening, mut albums, explore] = listening_shelves(s, layout, strings, space, rows);
    if !s.settings.hide_recent
        && let Some((station, _)) = &s.radio.station
        && let Some(&seed) = station
            .first()
            .filter(|&&i| i < s.catalog.tracks().len() && s.visible_in_library(i))
    {
        let title = &s.catalog.tracks()[seed].title;
        let credit = format!("{title} · {}", s.playback_credit(seed));
        let button = layout
            .quick_pick(s.cover_id(seed), strings.resume_radio, &credit, None, None)
            .key("resume-radio")
            .tab_always(true)
            .press_on_return()
            .child(icon(&crate::radio::ICON, 24.).color(layout.accent))
            .on_press(State::resume_radio);
        opening.insert(0, button);
    }
    if let Some((i, years)) = anniversary
        && s.visible_in_library(i)
        && s.suggest(i)
    {
        let age = format!("{years} {}", strings.years_ago[usize::from(years != 1)]);
        let track = featured(s, layout, strings, [width - 32., height], i, &age, None)
            .key(format!("anniversary-{i}"));
        albums.push(
            col()
                .key("anniversary-section")
                .w_full()
                .gap(12.)
                .child(layout.home_title(strings.on_this_day))
                .child(track),
        );
    }
    let (playlists, artists) =
        collection_shortcuts(s, layout, strings, width, &rows.artists, lists);
    let highlights = (!rows.suggested.is_empty() && !s.hides_home(Section::ForYou)).then(|| {
        let current = current_song(s, &rows.suggested);
        memo_shelf(
            s,
            layout,
            strings,
            width,
            "home-highlights",
            current,
            || {
                let [album, artist] = for_you(s, strings, current).map(|item| {
                    let link =
                        layout.recommendation(item.kind, item.name, item.image, item.round, width);
                    item.open(s, link)
                });
                col()
                    .key("home-highlights")
                    .w_full()
                    .gap(10.)
                    .child(layout.home_title(strings.for_you))
                    .child(layout.highlights(album, artist, width))
            },
        )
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
                .draggable_track(i)
        })
        .collect::<Vec<_>>();
    if !pins.is_empty() && !s.hides_home(Section::Pinned) {
        pinned = Some(
            group()
                .child(section(strings.pinned, layout))
                .child(layout.shortcuts(pins, width).px(6.)),
        );
    }
    if !rows.saved.is_empty() {
        favorites = Some(super::library::track_rows(
            s,
            group().child(section(strings.favorites, layout)),
            rows.saved.clone(),
            layout.height,
            move |rows, s, at, ids| {
                let index = ids[at];
                rows.child(track_row(s, index, layout).key(format!("saved-{index}")))
            },
        ));
    }

    if !rows.frequent.is_empty() {
        most_played = Some(
            group().child(section(strings.frequent, layout)).children(
                rows.frequent
                    .iter()
                    .copied()
                    .map(|index| track_row(s, index, layout).key(format!("frequent-{index}"))),
            ),
        );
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
    let suggestions = (
        &s.pages.searches,
        s.ratings.revision(),
        s.settings.filter.minimum_rating,
        s.settings.filter.minimum_seconds,
        s.selected,
        // A release page takes over the matched album transition.
        s.pages.current().is_none(),
    );
    memo_shelf(
        s,
        layout,
        strings,
        width,
        "search-suggestions",
        suggestions,
        || search_suggestions(s, layout, strings, width),
    )
}

fn search_suggestions(s: &State, layout: Layout, strings: &Strings, width: f32) -> El {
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
            .key("history-heading")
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
            let query = search_suggestion(row(), format!("history-{i}"), term, layout);
            recent = recent.child(layout.recent_query(query, term, width));
        }
        rows = col()
            .w_full()
            .child(heading)
            .child(recent)
            .child(rows.key("artist-heading").pt(8.));
    }
    // Keep suggestions bounded. Search still covers the full library and
    // the section headings open the complete artist and song collections.
    let mut seen = std::collections::HashSet::new();
    let credits = s
        .library_ids()
        .filter(|&i| seen.insert(s.catalog.artist_index(i)))
        .take(8)
        .map(|index| {
            let credit = s.catalog.artist_index(index);
            let name = strings.artist_name(s.catalog.artist(index));
            let tile = layout.artist_shortcut(name, credit, width);
            search_suggestion(tile, format!("artist-{index}"), name, layout)
        });
    let strip = row().key("artist-strip").px(6.).children(credits);
    rows = rows.child(layout.shelf(strip));
    let songs = s
        .library_ids()
        .take(8)
        .map(|i| {
            let title = &s.catalog.tracks()[i].title;
            let artist = s.playback_credit(i);
            let button = search_suggestion(row(), format!("suggest-song-{i}"), title, layout)
                .label(format!("{title}, {artist}"));
            layout.song_suggestion(button, title, artist, art::sleeve(s.cover_id(i)))
        })
        .collect();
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
        rows = rows
            .child(link)
            .child(layout.genre_tiles(tiles, width).key("genre-suggestions"));
    }
    rows.child(heading(super::library::Page::Albums, "search-albums"))
        .child(
            el().key("album-suggestion")
                .w_full()
                .px(6.)
                .child(super::search::suggest_album(s, layout, strings, width)),
        )
        .child(heading(super::library::Page::Songs, "search-songs"))
        .child(
            layout
                .song_suggestions(songs, width)
                .key("song-suggestions"),
        )
}

fn search_suggestion(button: El, key: String, value: &str, layout: Layout) -> El {
    let query = value.to_owned();
    button
        .key(key)
        .role("button")
        .focusable(true)
        .press_on_return()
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

pub(super) const HOME_OUTLINE: Icon = Icon {
    name: "compact-home-outline",
    view: 24.,
    body: r#"<path d="M3.3 10.1 11 3.7Q12 2.9 13 3.7L20.7 10.1V19Q20.7 21 18.7 21H14.6V14.6H9.4V21H5.3Q3.3 21 3.3 19Z" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round" stroke-linecap="round"/>"#,
};
const RECORDS_FILLED: Icon = Icon {
    name: "compact-records",
    view: 24.,
    body: r#"<path d="M4.6 4v16M10.6 4v16M15.9 5l4.4 14.5" fill="none" stroke="currentColor" stroke-width="3.3" stroke-linecap="round"/>"#,
};
pub(super) const RECORDS_OUTLINE: Icon = Icon {
    name: "compact-records-thin",
    view: 24.,
    body: r#"<path d="M4.6 4v16M10.6 4v16M15.9 5l4.4 14.5" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round"/>"#,
};
pub(super) const SEARCH_OUTLINE: Icon = Icon {
    name: "compact-search",
    view: 24.,
    body: r#"<circle cx="10.4" cy="10.4" r="7" fill="none" stroke="currentColor" stroke-width="2"/><path d="M15.5 15.5 21 21" stroke="currentColor" stroke-linecap="round" stroke-width="2.2"/>"#,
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

// One spring drives both faces, including while the finger is still down.
// Retargeting preserves momentum through reversals and the handoff to a tab.
struct LensMotion {
    rect: rune::Live<[f32; 4]>,
    search: rune::Live<[f32; 2]>,
    size: [f32; 2],
    span: f32,
    x: f32,
    target: f32,
    velocity: f32,
    time: f64,
}

impl LensMotion {
    fn new([width, height]: [f32; 2], span: f32, x: f32, time: f64) -> Self {
        Self {
            rect: rune::Live::new([4. + x, 4., width, height]),
            search: rune::Live::new([0.; 2]),
            size: [width, height],
            span,
            x,
            target: x,
            velocity: 0.,
            time,
        }
    }

    fn advance(&mut self, now: f64) -> bool {
        let dt = (now - self.time).max(0.) as f32;
        self.time = now;
        if self.x == self.target && self.velocity == 0. {
            return false;
        }
        if dt == 0. {
            return true;
        }
        (self.x, self.velocity) = DockLens::slide().sample(self.x, self.velocity, self.target, dt);
        let moving = (self.x - self.target).abs() > 0.02 || self.velocity.abs() > 0.2;
        if !moving {
            self.x = self.target;
            self.velocity = 0.;
        }
        self.place();
        moving
    }

    fn retarget(&mut self, target: f32, dragging: bool) {
        // Couple part of the displacement directly to the hand. Apply it
        // once per change of position, independent of the input sample rate.
        // The spring carries the remaining distance and all release velocity.
        if dragging && target != self.target {
            self.x += 0.38 * (target - self.target);
            self.place();
        }
        self.target = target;
    }

    fn place(&self) {
        // A swipe in either direction stretches the lens along the strip.
        let [width, height] = self.size;
        let speed = self.velocity.abs() / (9. * self.span.max(width));
        let w = width / (1. - (0.65 * speed).min(0.18));
        let h = height * (1. - (0.24 * speed).min(0.18));
        // Pull the detached button only once the lens is dragged past
        // the last stop. The same spring returns both on release.
        let pull = ((self.x - self.span) * 3.2).clamp(0., super::lens::SEARCH_GAP * 0.8);
        self.search.set([-pull, 0.]);
        self.rect.set([
            4. + self.x + (width - w) * 0.5,
            4. + (height - h) * 0.5,
            w,
            h,
        ]);
    }
}

#[cfg(test)]
#[test]
fn dock_drag_moves_on_first_contact_and_preserves_release_momentum() {
    let mut lens = LensMotion::new([78., 52.], 156., 0., 0.);
    lens.retarget(70., true);
    assert!(lens.x > 0. && lens.x < 70.);
    let first = lens.x;
    lens.retarget(70., true);
    assert_eq!(lens.x, first);
    lens.advance(1. / 120.);
    let before = (lens.x, lens.velocity);
    assert!(before.0 > first && before.1 > 0.);
    lens.retarget(78., false);
    assert_eq!(before, (lens.x, lens.velocity));
    for frame in 2..=90 {
        lens.advance(f64::from(frame) / 120.);
    }
    assert_eq!((lens.x, lens.velocity), (78., 0.));
}

#[derive(Default)]
pub(super) struct DockLens {
    phase: LensPhase,
    capture_frames: u8,
    scrolling: bool,
    motion: Option<LensMotion>,
}

#[derive(Default)]
enum LensPhase {
    #[default]
    Rest,
    Pressed,
    Travelling(f64),
    Settling(f64),
    Rebounding(f64),
}

impl DockLens {
    // The lift spring first returns to unit scale after 186 ms. The
    // selection keeps bouncing, but the lens no longer refracts anything.
    const SETTLE: f64 = 0.19;
    const REBOUND: f64 = 0.30;
    const SCROLL_END: rune::WakeKey = rune::WakeKey::new(6);

    pub(super) fn switching(&self) -> bool {
        matches!(
            self.phase,
            LensPhase::Travelling(_) | LensPhase::Settling(_) | LensPhase::Rebounding(_)
        )
    }

    pub(super) fn slide() -> Spring {
        Spring::from_stiffness_damping(900., 2. * 0.94 * 900_f32.sqrt(), 1.)
    }

    fn lift() -> Spring {
        Spring::from_stiffness_damping(340., 2. * 0.72 * 340_f32.sqrt(), 1.)
    }

    fn follow(
        &mut self,
        tx: &mut Tx,
        size: [f32; 2],
        span: f32,
        start: f32,
        target: f32,
        dragging: bool,
    ) -> &LensMotion {
        let now = tx.clock();
        if self
            .motion
            .as_ref()
            .is_some_and(|m| m.size != size || m.span != span)
        {
            self.motion = None;
        }
        let motion = self
            .motion
            .get_or_insert_with(|| LensMotion::new(size, span, start, now));
        motion.advance(now);
        motion.retarget(target, dragging);
        tx.wake_at(now);
        motion
    }

    fn capture_page(&mut self, tx: &mut Tx) {
        // Poll can run before the first paint. Keep sampling through that
        // frame so a slow page switch cannot reuse the previous page.
        self.capture_frames = 2;
        tx.wake_at(tx.clock());
    }

    fn travel(
        &mut self,
        tx: &mut Tx,
        size: [f32; 2],
        start: f32,
        target: f32,
        span: f32,
        tap: bool,
    ) {
        // Keep the glass raised until the slide is within 3% of the
        // strip's travel. Even a tap on the current tab needs a press frame.
        let motion = self.follow(tx, size, span, start, target, false);
        let threshold = span * 0.03;
        if !tap && (motion.x - target).abs() <= threshold && motion.velocity.abs() < threshold * 10.
        {
            self.release(tx);
            return;
        }
        let duration =
            Self::slide().settling_duration_from(motion.x, motion.velocity, target, threshold);
        let end = tx.clock() + f64::from(duration.max(0.09));
        self.phase = LensPhase::Travelling(end);
        tx.wake_at(end);
    }

    fn release(&mut self, tx: &mut Tx) {
        let end = tx.clock() + Self::SETTLE;
        self.phase = LensPhase::Settling(end);
        tx.wake_at(end);
    }

    pub fn poll(&mut self, tx: &mut Tx, scroll: &DockScroll) -> bool {
        if let Some(motion) = &mut self.motion
            && motion.advance(tx.clock())
        {
            tx.wake_at(tx.clock());
        }
        // A resting lens samples every painted frame anyway. Only a held
        // lens needs a deadline to resume reusing its backdrop after motion.
        let moving = tx.clock() < scroll.settle_at;
        let scrolling = moving && matches!(self.phase, LensPhase::Pressed);
        let changed = self.scrolling != scrolling;
        self.scrolling = scrolling;
        if scrolling {
            tx.wake_at_key(Self::SCROLL_END, scroll.settle_at);
        } else if changed {
            tx.cancel_wake(Self::SCROLL_END);
        }
        let captured = self.capture_frames == 1;
        self.capture_frames = self.capture_frames.saturating_sub(1);
        if self.capture_frames > 0 {
            tx.wake_at(tx.clock());
        }
        match self.phase {
            LensPhase::Rest | LensPhase::Pressed => return captured || changed,
            LensPhase::Travelling(_) | LensPhase::Settling(_) | LensPhase::Rebounding(_)
                if moving && self.capture_frames == 0 =>
            {
                self.phase = LensPhase::Rest;
            }
            LensPhase::Travelling(end) | LensPhase::Settling(end) | LensPhase::Rebounding(end)
                if tx.clock() < end =>
            {
                tx.wake_at(end);
                return captured;
            }
            LensPhase::Travelling(_) => {
                self.release(tx);
                tx.animated();
            }
            LensPhase::Settling(end) if tx.clock() < end + Self::REBOUND => {
                let rest = end + Self::REBOUND;
                self.phase = LensPhase::Rebounding(rest);
                tx.wake_at(rest);
            }
            LensPhase::Settling(_) | LensPhase::Rebounding(_) => self.phase = LensPhase::Rest,
        }
        if matches!(self.phase, LensPhase::Rest) {
            self.motion = None;
        }
        true
    }
}

#[test]
fn held_dock_only_wakes_for_the_latest_scroll_end() {
    let mut state = State {
        style: Style::Liquid,
        ..State::default()
    };
    state.dock_lens.phase = LensPhase::Pressed;
    let mut rt = rune::Runtime::new(state, |_, _| el(), (390., 866.), rune::Env::default());
    rt.poll = Some(|s, _, tx| s.dock_lens.poll(tx, &s.dock_scroll));
    rt.frame(0.);
    for _ in 0..3 {
        rt.update(|s, tx| {
            let mut pos = rune::ScrollPos::default();
            pos.source = rune::ScrollSource::Direct;
            DockScroll::follow_motion(s, pos, tx);
        });
        rt.frame(0.04);
    }
    // Drain the immediate wake from the last post-layout scroll offset.
    rt.frame(0.);
    assert!(rt.state.dock_lens.scrolling);
    let remaining = rt.core().poll_wake_deadline().unwrap() - rt.clock();
    assert!((remaining - 0.14).abs() < 0.001, "{remaining}");
    rt.frame(0.15);
    assert!(!rt.state.dock_lens.scrolling);
    assert_eq!(rt.core().poll_wake_deadline(), None);
}

pub(super) struct DockDrag {
    pub index: usize,
    offset: rune::Live<[f32; 2]>,
}

impl DockDrag {
    pub fn update(s: &mut State, tx: &mut Tx, index: usize, x: f32, glass: bool) {
        if let Some(preview) = &mut s.dock_preview {
            preview.offset.set([x, 0.]);
            // The moving lens colors the ink itself. Crossing a tab boundary
            // only needs a new view when individual tabs draw their highlight.
            if glass || preview.index == index {
                tx.live_only();
            }
            preview.index = index;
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
    pub minimal: bool,
    pub plain_mini: bool,
    /// The tabs are folded beside the mini player.
    pub small: bool,
    pub cover_only: bool,
    pub can_toggle_queue: bool,
    /// Sample the whole dock once, before drawing any of its controls.
    pub(super) shared_frost: bool,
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

pub(super) fn cache_backdrop(cx: &rune::Cx<State>) -> bool {
    cfg!(target_os = "android")
        && !software_renderer(cx)
        && backdrop_fits(cx.window_width(), cx.window_height(), cx.env().scale)
}

// Rune budgets 16 MiB for SDR layers. Include the one-pixel border on each
// edge and round to its allocation size. Larger screens paint directly.
fn backdrop_fits(width: f32, height: f32, scale: f32) -> bool {
    const PIXEL_BUDGET: f32 = 16. * 1024. * 1024. / 4.;
    let extent = |points: f32| ((points * scale + 2.) / 64.).ceil() * 64.;
    extent(width) * extent(height) <= PIXEL_BUDGET
}

#[test]
fn backdrop_budget_uses_native_pixels_in_both_orientations() {
    for (width, height) in [(412., 914.), (914., 412.)] {
        assert!(backdrop_fits(width, height, 2.625));
        assert!(!backdrop_fits(width, height, 3.5));
    }
    assert!(backdrop_fits(2046., 2046., 1.));
    assert!(!backdrop_fits(2047., 2046., 1.));
}

pub(super) fn software_renderer(cx: &rune::Cx<State>) -> bool {
    // Rune's native CPU fallback clears the adapter. Compositor effects
    // would otherwise draw blank instead of using the software controls.
    if cx.renderer_kind().is_cpu() {
        return true;
    }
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
    settle_at: f64,
}

impl DockScroll {
    const TRIP: f32 = 24.;
    const FOLD_SECONDS: f32 = 0.18;

    fn fold_curve() -> rune::Curve {
        rune::Curve::tween(Self::FOLD_SECONDS, rune::Easing::EASE_IN_OUT)
    }

    pub fn after_cover_unfold(element: El) -> El {
        element
            .transition(rune::Transition::opacity())
            .enter_delay(Self::FOLD_SECONDS)
            .transition_motion(
                rune::Curve::tween(0.08, rune::Easing::EASE_OUT),
                rune::Anim::INSTANT,
            )
    }

    // The expanded controls need the space vacated by the compact player.
    pub fn reveal(element: El, start: f32) -> El {
        let mut transition = rune::Transition::opacity();
        transition.insertion.opacity_window = (start, 1.);
        element
            .transition(transition)
            .transition_motion(Self::fold_curve(), rune::Anim::INSTANT)
    }

    // Rune delivers scroll offsets after layout. Commit the row change from
    // poll, where animated() applies to the frame that lays out the new dock.
    pub fn poll(&mut self, tx: &mut Tx, reduced: bool) -> bool {
        if self.small == self.target {
            return false;
        }
        self.small = self.target;
        if !reduced {
            tx.animated();
            tx.motion_curve(Self::fold_curve());
        }
        true
    }

    pub fn track(s: &mut State, pos: rune::ScrollPos, tx: &mut Tx) {
        Self::motion(s, pos, tx);
        if s.dock_scroll.update(pos) {
            tx.wake_at(0.);
        }
    }

    // Scroll offsets arrive after poll and may stop without a final
    // zero-velocity sample. Only an active lens needs to observe the change.
    pub fn motion(s: &mut State, pos: rune::ScrollPos, tx: &mut Tx) {
        if s.settings.blur_scale() >= 1.
            && matches!(
                pos.source,
                rune::ScrollSource::Direct
                    | rune::ScrollSource::Momentum
                    | rune::ScrollSource::EdgeReturn
            )
        {
            s.dock_scroll.settle_at = tx.clock() + f64::from(Self::FOLD_SECONDS);
            if !matches!(s.dock_lens.phase, LensPhase::Rest) {
                tx.wake_at(0.);
            }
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
        Self::track(s, pos, tx);
        tx.live_only();
    }

    pub fn follow_motion(s: &mut State, pos: rune::ScrollPos, tx: &mut Tx) {
        Self::motion(s, pos, tx);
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

    fn row_inset(self) -> f32 {
        if self.cover_only {
            self.width - Self::INSET - self.mini_height
        } else if self.small {
            Self::INSET + self.mini_height + 8.
        } else {
            Self::INSET
        }
    }

    /// Limit only the transport, never the tabs or the page behind it.
    /// The moving sleeve and its resting position use the same inset.
    pub fn inset(self) -> f32 {
        let edge = self.row_inset();
        if !self.minimal || self.small {
            return edge;
        }
        let limit = if self.tab_height == 0. { 640. } else { 400. };
        let extra = (self.layout.scale - 1.).max(0.) * 96.;
        edge.max((self.width - limit - extra) * 0.5)
    }

    pub fn minimal_rows(self) -> bool {
        self.minimal && self.tab_height > 0. && !self.small
    }

    /// The mobile dock is always an overlay. Opacity, blur and the GPU
    /// fallback only change the controls, never the size of the viewport.
    pub fn edge_to_edge(self) -> bool {
        self.tab_height > 0. || self.minimal
    }

    pub fn overlays_content(self) -> bool {
        self.edge_to_edge() || self.floats() || self.frosted()
    }

    /// Keep buttons above the gesture area, but let the list itself extend
    /// through it. The safe area then travels with the final row.
    pub fn scroll_insets(self, bottom: f32, reserved: f32) -> (f32, f32) {
        if self.edge_to_edge() {
            (0., reserved + bottom)
        } else {
            (bottom, reserved)
        }
    }

    /// Whether scrolling folds the tabs beside the mini player.
    pub fn shrinks(self) -> bool {
        self.liquid_glass()
            && !self.stacked
            && self.tab_height > 0.
            && self.mini_height > 0.
            && self.width >= 340.
            && (!self.minimal
                || self.width >= 2. * self.mini_height + 178. + 48. * self.layout.scale)
    }

    pub fn shrink(&mut self, cover_only: bool) {
        self.small = true;
        self.cover_only = cover_only;
    }

    pub fn watch_scroll(self, viewport: El) -> El {
        if self.shrinks() {
            viewport.on_scroll_offset_state(DockScroll::follow)
        } else if self.refracting_tabs() {
            viewport.on_scroll_offset_state(DockScroll::follow_motion)
        } else {
            viewport
        }
    }

    /// The bar and the expanding sheet must use the same sleeve geometry.
    pub fn mini_theme(self) -> girabrani_themes::Dock {
        let mut theme = self.layout.tokens().dock;
        if self.cover_only {
            theme.mini_radius = self.mini_height / 2.;
            theme.art_size = self.mini_height - 2. * theme.art_inset;
            theme.art_corners = [theme.art_size / 2.; 4];
        } else if self.minimal {
            theme.mini_radius = self.mini_height / 2.;
            theme.art_size = if self.small { 48. } else { 56. };
            theme.art_inset = if self.small { 4. } else { 10. };
            theme.art_corners = [theme.art_size / 2.; 4];
        } else if self.tab_height == 0. {
            theme.mini_radius = self.layout.sidebar_radius() + 6.;
            theme.art_inset = 10.;
            theme.art_size = 52.;
        }
        theme
    }

    pub fn liquid_glass(self) -> bool {
        // Metal finishes the rim of the mini player. Its centre
        // still needs the scrolling page underneath for the glass to sample.
        self.layout.style == Style::Liquid
            && self.blur > 0.
            && (!self.layout.metal || self.glass < 1.)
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

    /// The floating navigation bar samples the page at full opacity, even
    /// when folded. Only the desktop player retains a bottom fade.
    pub fn bottom_fade(self, reserved: f32) -> f32 {
        if self.tab_height > 0. {
            0.
        } else {
            reserved + 36.
        }
    }

    pub fn scroll_under_dock(self, viewport: El, reserved: f32) -> El {
        let edge = rune::ScrollFade::strength(self.bottom_fade(reserved));
        let edge = if self.tab_height > 0. {
            edge
        } else if self.minimal && !self.plain_mini && self.refracting_tabs() {
            edge.stops(&[(0.20, 0.26), (0.76, 0.46), (0.94, 0.80)])
        } else if self.minimal {
            // Larger headings occupy more of the area behind the song title.
            let alpha = 0.16 / self.layout.scale.max(1.);
            edge.stops(&[(0.12, 0.75 * alpha), (0.82, alpha), (0.92, 0.55)])
        } else {
            edge.stops(&[(0.35, 0.), (0.70, 0.035), (0.86, 0.20)])
        };
        let fade = if cfg!(target_os = "android") || self.layout.style == Style::Liquid {
            edge.end_only()
        } else {
            rune::ScrollFade::strength(16.).with_end(edge)
        };
        viewport.scroll_fade(fade).scroll_margin(reserved)
    }

    /// Menus must keep text and destructive actions readable over artwork.
    pub fn menu_surface(self, base: El, radius: f32) -> El {
        let l = self.layout;
        if l.style == Style::Material {
            return base
                .radius(radius)
                .continuous_corners()
                .fill(l.surface().mix(l.accent, if l.dark { 0.045 } else { 0.07 }))
                .border(1., l.primary.alpha(0.08));
        }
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
        if self.layout.inline_controls {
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

    pub(super) fn extra_row(width: f32, height: f32, scale: f32) -> f32 {
        // On short phones leave more of the page visible above the dock.
        let credit = if height < 760. { 88. } else { 135. };
        if width < 206. + credit * scale {
            Self::STACK_HEIGHT
        } else {
            0.
        }
    }

    pub fn new(
        cx: &rune::Cx<State>,
        layout: Layout,
        width: f32,
        settings: &super::settings::Settings,
    ) -> Self {
        let tokens = layout.tokens();
        let dock = tokens.dock;
        let extra = Self::extra_row(width, cx.window_height(), layout.scale);
        let minimal = settings.minimal_player;
        let stacked = !minimal && extra > 0.;
        let caption = 40.0 * layout.scale;
        let mini_height = if minimal {
            crate::look::ACTION_TARGET + 12. + (21. * layout.scale).ceil()
        } else {
            dock.art_size.max(caption) + 2.0 * dock.art_inset + extra
        };
        let blur = if translucent(cx, settings) {
            tokens.blur * settings.blur_scale()
        } else {
            0.0
        };
        Self {
            layout,
            stacked,
            minimal,
            plain_mini: settings.plain_mini_player,
            small: false,
            cover_only: false,
            can_toggle_queue: false,
            shared_frost: false,
            mini_height,
            width,
            blur,
            glass: f32::from(settings.glass()) / 100.,
            // The compact Miuix capsule still leaves a 48 pt touch target.
            tab_height: if layout.style == Style::Miuix {
                56. + 16. * (layout.scale - 1.).max(0.)
            } else {
                64. + 16. * (layout.scale - 1.)
            },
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

    /// Keep the scroll range stable as the viewport grows into the folded
    /// tab row. Otherwise Rune clamps the offset and can reopen the dock.
    pub fn folded_space(self) -> f32 {
        if self.small { self.tab_height + 8. } else { 0. }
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

    // Material surfaces follow the same transparency setting as the preview.
    fn tonal_panel(self, base: El, radius: f32, tone: Color) -> El {
        if !self.floats() {
            return base.radius(radius).fill(tone);
        }
        let opacity = self.density(if self.layout.dark { 0.90 } else { 0.85 });
        self.layout
            .tonal_glass(base, radius, tone.alpha(opacity.max(0.55)))
    }

    pub fn surface(self, base: El, radius: f32) -> El {
        self.dock_surface(base, radius, None)
    }

    fn dock_surface(self, base: El, radius: f32, wash: Option<Color>) -> El {
        if self.layout.style == Style::Material {
            return self.tonal_panel(base, radius, self.layout.container());
        }
        if self.liquid_glass() {
            let surface = self.glass_surface(base, radius);
            return self.finish_glass(Self::mini_wash(surface, radius, wash, 0.52), radius);
        }
        let theme = self.layout.tokens();
        let dock = theme.dock;
        let neutral = Color::srgb(dock.surface);
        let surface = wash.map_or(neutral, |tone| neutral.mix(tone, 0.76));
        let mut panel = base.radius(radius);
        if self.blur > 0.0 && self.layout.inline_glass {
            panel = panel.fill(surface.alpha(self.density(dock.opacity).max(0.92)));
        } else if self.blur > 0.0 {
            panel = panel
                .fill(surface.alpha(self.density(dock.opacity.max(0.80))))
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
                    0.8,
                    Color::WHITE.alpha(if self.layout.dark { 0.24 } else { 0.72 }),
                    self.layout.primary.alpha(0.06),
                )
                .shadow(
                    4.0,
                    16.0,
                    Color::BLACK.alpha(if self.layout.dark { 0.22 } else { 0.09 }),
                ),
            Style::Material => panel,
            Style::Miuix => panel
                .continuous_corners()
                .border(
                    1.0,
                    Color::WHITE.alpha(if self.layout.dark { 0.07 } else { 0.4 }),
                )
                .shadow(3., 10., Color::BLACK.alpha(0.12)),
        }
    }

    pub fn refracting_tabs(self) -> bool {
        let supported = match self.layout.style {
            Style::Liquid => self.layout.inline_controls,
            _ => (self.tab_height > 0. || self.minimal) && super::lens::INLINE_CONTROLS,
        };
        supported && self.glass < 1. && self.blur >= self.layout.tokens().blur
    }

    fn finish_glass(self, glass: El, radius: f32) -> El {
        if self.layout.metal {
            super::look::metal::rim(glass, radius)
        } else {
            glass
        }
    }

    // Tint only the inside of the strip. Its lens and the navigation row
    // continue to share the original, uncolored backdrop.
    fn mini_wash(glass: El, radius: f32, wash: Option<Color>, opacity: f32) -> El {
        glass.children(wash.map(|tone| {
            el().absolute(0., 0.)
                .w_full()
                .h_full()
                .radius(radius)
                .continuous_corners()
                .fill(tone.alpha(opacity))
                .paint_order(-1)
                .inert()
        }))
    }

    pub(super) fn mini_surface(self, base: El, radius: f32, wash: Option<Color>) -> El {
        if self.minimal {
            if self.plain_mini {
                return base;
            }
            // A strip with zero destinations gets the same optics as the
            // tabs without participating in their marker or drag gesture.
            let glass = self.tab_surface(base, radius, 0.);
            let tint = wash
                .or(self.layout.tint)
                .or(self.layout.dynamic.then_some(self.layout.background));
            return Self::mini_wash(glass, radius, tint, 0.20);
        }
        let desktop = self.tab_height == 0.;
        let base = if desktop {
            base.border(1., self.layout.primary.alpha(0.10)).shadow(
                4.,
                16.,
                Color::BLACK.alpha(if self.layout.dark { 0.24 } else { 0.08 }),
            )
        } else {
            base
        };
        let wash = if desktop {
            wash.map(|color| self.layout.desktop_frame().mix(color, 0.44))
        } else {
            wash
        };
        if self.layout.style == Style::Material {
            let l = self.layout;
            let tone = l
                .surface()
                .mix(l.container(), if l.dark { 0.20 } else { 0.40 });
            let tone = wash.map_or(tone, |color| {
                color.mix(l.accent, if desktop { 0.015 } else { 0.06 })
            });
            return self.tonal_panel(base, radius, tone);
        }
        let base = if self.cover_only {
            base
        } else {
            base.continuous_corners()
        };
        if !self.liquid_glass() || !self.refracting_tabs() || self.stacked {
            let panel = self.dock_surface(base, radius, wash);
            if !self.layout.dark && !self.layout.metal && self.layout.style != Style::Miuix {
                return panel.border(1., self.layout.primary.alpha(0.10));
            }
            return panel;
        }
        // Diffuse small lettering behind the track details more than behind the tabs.
        let glass = super::lens::strip(
            base.radius(radius),
            self.layout.dark,
            self.density(if self.layout.dark { 0.68 } else { 0.72 })
                .max(0.40),
            1.45 * self.blur / self.layout.tokens().blur,
            0.,
            self.shared_frost,
        );
        self.finish_glass(Self::mini_wash(glass, radius, wash, 0.52), radius)
    }

    fn tab_surface(self, base: El, radius: f32, count: f32) -> El {
        if !self.refracting_tabs() {
            if self.blur > 0. && self.glass < 1. {
                return self.finish_glass(self.glass_surface(base, radius), radius);
            }
            if self.layout.style == Style::Material {
                return base.radius(radius).fill(self.layout.surface());
            }
            return self.surface(base, radius);
        }
        let glass = super::lens::strip(
            base.radius(radius),
            self.layout.dark,
            self.density(0.4),
            self.blur / self.layout.tokens().blur,
            count,
            self.shared_frost,
        );
        self.finish_glass(glass, radius)
    }
}

impl DockLayout {
    fn tab_font(self, width: f32) -> f32 {
        (12. * self.layout.scale).min((width - 6.) / 4.4)
    }

    // The marker can be smaller than the full draggable slot.
    fn tab_highlight(self, slot: El, width: f32, height: f32) -> El {
        let l = self.layout;
        let marker = match l.style {
            Style::Liquid => el()
                .size(22., 2.5)
                .absolute((width - 22.) * 0.5, height - 4.5)
                .radius(1.25)
                .fill(self.ink(l.accent)),
            Style::Miuix => {
                let tone = if l.theme.is_some() {
                    l.accent
                } else if l.dark {
                    Color::WHITE
                } else {
                    Color::BLACK
                };
                el().size(width, height)
                    .radius(height * 0.5)
                    .fill(tone.alpha(if l.dark { 0.12 } else { 0.06 }))
            }
            Style::Material => self.wave_marker(width, height),
        };
        slot.child(marker.inert())
    }

    const WAVE_STEP: f32 = 5.;

    fn wave_bars(self, width: f32) -> usize {
        let scale = self.layout.scale.max(1.);
        if width >= 104. * scale {
            2
        } else if width >= 91. * scale {
            1
        } else {
            0
        }
    }

    // The deeper accent stays saturated against the dark strip.
    fn bubble_tint(self) -> Color {
        Color::srgb(self.layout.style.themed(false, self.layout.theme).accent)
    }

    // The bars and glass share the moving slot, below the icon and label.
    fn wave_marker(self, width: f32, height: f32) -> El {
        let l = self.layout;
        let accent = l.accent;
        let bars = self.wave_bars(width);
        let inset = if bars == 0 {
            2.
        } else {
            bars as f32 * Self::WAVE_STEP
        };
        let body = height - if bars == 0 { 4. } else { 10. };
        let face = el()
            .size(width - 2. * inset, body)
            .absolute(inset, (height - body) * 0.5)
            .radius(body * if bars == 0 { 0.5 } else { 0.36 });
        let face = if self.floats() {
            // The moving lens supplies the refraction. Keep the resting
            // colour even under the label, with light only on the rim.
            face.key("tab-bubble")
                .transition(rune::Transition::none())
                .fill(self.bubble_tint().alpha(if l.dark { 0.60 } else { 0.22 }))
                .border_gradient(1., Color::WHITE.alpha(0.36), accent.alpha(0.24))
        } else {
            face.fill(accent)
        };
        if bars == 0 {
            return face;
        }
        let mut wave = rune::Shape::with_capacity(bars * 2);
        for i in 0..bars {
            let x = inset - Self::WAVE_STEP * (i + 1) as f32;
            let h = body * if i == 0 { 0.58 } else { 0.28 };
            for left in [x, width - x - 3.] {
                wave = wave.rounded_rect([left, (height - h) * 0.5, 3., h], 1.5, accent);
            }
        }
        el().size(width, height)
            .absolute(0., 0.)
            .shape(wave)
            .child(face)
    }

    // Keep the three gesture stops fixed as the label moves between tabs.
    // When the text needs more room, put every label below its icon.
    fn compact_tab(self, tab: Tab, name: &str, width: f32, selected: bool, lifted: bool) -> El {
        let l = self.layout;
        let symbol = match (tab, selected) {
            (Tab::Home, true) => &HOME,
            (Tab::Home, false) => &HOME_OUTLINE,
            (Tab::Library, true) => &RECORDS_FILLED,
            (Tab::Library, false) => &RECORDS_OUTLINE,
            (Tab::Search, true) => &SEARCH,
            (Tab::Search, false) => &SEARCH_OUTLINE,
        };
        // Miuix keeps all labels visible and moves a translucent highlight
        // behind them. During a drag the lens itself colors the foreground.
        if l.style == Style::Miuix {
            let ink = if selected && !lifted {
                l.accent
            } else {
                l.primary
            };
            let size = (11. * l.scale).min((width - 8.) / 4.4);
            return col().center().child(icon(symbol, 25.).color(ink)).child(
                Layout::player_text(name, size, if selected { 650. } else { 500. }, ink)
                    .max_w(width - 8.)
                    .truncate(),
            );
        }
        let ink = if lifted || (selected && self.floats()) {
            l.primary
        } else if selected {
            crate::look::playback_ink(l.accent)
        } else {
            l.secondary
        };
        let weight = if selected { 700. } else { 540. };
        let bars = self.wave_bars(width);
        if bars > 0 {
            let content = width - 2. * (Self::WAVE_STEP * bars as f32 + 4.);
            row()
                .center()
                .gap(5.)
                .child(icon(symbol, if selected { 20. } else { 26. }).color(ink))
                .children(selected.then(|| {
                    Layout::player_text(name, 13. * l.scale, weight, ink)
                        .max_w(content - 20. - 5.)
                        .truncate()
                        .transition(rune::Transition::none())
                }))
        } else {
            col()
                .center()
                .gap(3.)
                .child(icon(symbol, 26.).color(ink))
                .child(
                    Layout::player_text(name, self.tab_font(width), weight, ink)
                        .max_w(width - 8.)
                        .truncate(),
                )
        }
    }

    const BUTTON_SCALE: f32 = 1.08;

    fn tabs(mut self, s: &State, strings: &Strings) -> El {
        let layout = self.layout;
        let detached = layout.style.offers_detached_search() && s.settings.detached_search;
        let join =
            detached && self.refracting_tabs() && !layout.metal && self.motion != Spring::NONE;
        // Sample outside the moving tab shell. In a layer created by a
        // press or a route transition there may be no page pixels to read.
        let row_frost = !self.shared_frost
            && (join || !detached && self.refracting_tabs() && layout.style != Style::Liquid);
        self.shared_frost |= row_frost;
        let destinations = Tab::ALL.map(|tab| tab.destination(strings));
        // Only the contiguous slots in the capsule participate in its drag.
        let slots = destinations.len() - usize::from(detached);
        let count = slots as f32;
        let margin: f32 = if self.width >= 360.0 && layout.scale == 1.0 {
            28.0
        } else {
            14.0
        };
        let gap = super::lens::SEARCH_GAP;
        let accessory = if detached { self.tab_height + gap } else { 0. };
        let width = if self.cover_only {
            ((self.width - 8. - accessory) / count).clamp(48., 68.)
        } else if layout.style != Style::Liquid {
            let max_slot = if layout.style == Style::Miuix {
                84.
            } else {
                106.
            };
            ((self.width - Self::INSET * 2. - 8.) / count)
                .clamp(crate::look::ACTION_TARGET, max_slot * layout.scale.max(1.))
        } else {
            ((self.width - margin.max(Self::INSET) * 2.0 - 8.0 - accessory) / count)
                .clamp(48.0, 76.0 * layout.scale.max(1.))
        };
        // Settings overlays the current page so Back restores its scroll position.
        let selected = s.tab as usize;
        let panel = self.tab_strip(
            s,
            width,
            selected,
            &destinations[..slots],
            |s, tx, index| {
                Tab::ALL[index].select(s, tx);
            },
        );
        if detached {
            let preview = s.dock_preview.as_ref().map_or(selected, |d| d.index);
            let mut search = self.search_button(strings, selected == slots, preview == slots);
            if join {
                // Translate the artwork and icon together. Rune keeps the
                // resting hit target and springs back on release or cancel.
                let growth = self.tab_height * (Self::BUTTON_SCALE - 1.) * 0.5;
                search = search
                    .press_offset(growth - gap, 0.)
                    .press_motion(Spring::new(0.16, 0.02), Spring::new(0.32, 0.22));
                if let Some(motion) = &s.dock_lens.motion {
                    search = search.live_offset(&motion.search);
                }
            }
            let tabs = row()
                .role("tablist")
                .gap(gap)
                .center_y()
                .child(panel)
                .child(search);
            if row_frost {
                super::lens::dock_frost(
                    tabs,
                    layout.dark,
                    1.25 * self.blur / layout.tokens().blur,
                    false,
                    0.,
                )
            } else {
                tabs
            }
        } else if row_frost {
            let row = el()
                .size(width * count + 8., self.tab_height)
                .center()
                .child(panel.role("tablist"));
            super::lens::dock_frost(
                row,
                layout.dark,
                self.blur / layout.tokens().blur,
                false,
                0.,
            )
        } else {
            panel.role("tablist")
        }
    }

    pub(super) fn listening_tabs(self, s: &State, width: f32, t: &Strings) -> El {
        let pitch = (width - 8.) / 2.;
        let selected = usize::from(s.desktop_lyrics);
        let preview = s.dock_preview.as_ref();
        let active = preview.map_or(selected, |drag| drag.index);
        let select = |s: &mut State, tx: &mut Tx, index| {
            if s.player.finder.take().is_some() {
                tx.blur();
            }
            s.desktop_lyrics = index == 1;
        };
        let l = self.layout;
        // Move just the marker, keeping the labels and their hit areas fixed.
        let (marker, radius) = match l.style {
            Style::Liquid => (
                el().size(44., 3.)
                    .radius(1.5)
                    .fill(l.accent)
                    .absolute(4. + (pitch - 44.) / 2., 46.),
                10.,
            ),
            Style::Material => (
                el().size(pitch, 40.)
                    .radius(20.)
                    .fill(l.accent.alpha(0.18))
                    .absolute(4., 6.),
                22.,
            ),
            Style::Miuix => (
                el().size(pitch, 44.)
                    .radius(14.)
                    .continuous_corners()
                    .fill(if l.dark {
                        l.primary.alpha(0.10)
                    } else {
                        Color::WHITE
                    })
                    .absolute(4., 4.),
                14.,
            ),
        };
        let marker = marker.key("listening-selection").inert();
        let marker = match preview {
            Some(drag) => marker.live_offset(&drag.offset),
            None => marker
                .offset(selected as f32 * pitch, 0.)
                .offset_motion(self.motion),
        };
        let mut bar = self
            .draggable_strip([pitch, 44.], 2, selected, false, select)
            .key("listening-tabs")
            .role("tablist")
            .child(marker);
        if l.style == Style::Miuix {
            bar = bar
                .radius(18.)
                .continuous_corners()
                .fill(l.primary.alpha(0.055));
        }
        for (index, (key, title, symbol)) in [
            ("desktop-show-queue", t.queue, &crate::player::QUEUE),
            ("desktop-show-lyrics", t.lyrics, &crate::player::LYRICS),
        ]
        .into_iter()
        .enumerate()
        {
            let ink = if index == active {
                l.accent
            } else {
                l.secondary
            };
            let size = 19. * l.scale.clamp(1., 1.4);
            bar = bar.child(
                row()
                    .key(key)
                    .size(pitch, 44.)
                    .gap(7.)
                    .center()
                    .radius(radius)
                    .role("tab")
                    .a11y_selected(index == selected)
                    .label(title)
                    .focusable(true)
                    .press_on_return()
                    .hover_fill(l.primary.alpha(0.05))
                    .press_fill(l.primary.alpha(0.09))
                    .on_press(move |s: &mut State, tx: &mut Tx| select(s, tx, index))
                    .child(icon(symbol, size).color(ink))
                    .child(
                        l.home_label(title, 15., 630., ink)
                            .max_w(pitch - size - 15.)
                            .truncate(),
                    ),
            );
        }
        bar
    }

    // The listening panel and bottom navigation share drag stops, cancellation
    // and live offsets. Only the bottom navigation raises a lens over the strip.
    fn draggable_strip(
        self,
        [width, height]: [f32; 2],
        slots: usize,
        selected: usize,
        glass: bool,
        select: impl Fn(&mut State, &mut Tx, usize) + 'static,
    ) -> El {
        let count = slots as f32;
        let elastic = self.motion != Spring::NONE;
        row()
            .padding(4.)
            .h(height + 8.)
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
                    if glass {
                        // Lift from the last displayed position, including when
                        // the finger leaves the strip between two tabs.
                        let stop = if drag.cancelled() {
                            selected.min(slots - 1)
                        } else {
                            index
                        };
                        s.dock_lens.travel(
                            tx,
                            [width, height],
                            target,
                            stop as f32 * width,
                            width * (count - 1.),
                            false,
                        );
                    }
                    if !drag.cancelled() && (index != selected || s.settings.open) {
                        if glass {
                            s.dock_lens.capture_page(tx);
                        }
                        select(s, tx, index);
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
                if glass {
                    s.dock_lens.phase = LensPhase::Pressed;
                    s.dock_lens.follow(
                        tx,
                        [width, height],
                        width * (count - 1.),
                        selected.min(slots - 1) as f32 * width,
                        offset,
                        true,
                    );
                }
                DockDrag::update(s, tx, index, offset, glass);
            })
    }

    fn tab_strip(
        self,
        s: &State,
        width: f32,
        selected: usize,
        destinations: &[(&str, &str, &'static Icon)],
        select: impl Fn(&mut State, &mut Tx, usize) + Copy + 'static,
    ) -> El {
        let layout = self.layout;
        let slots = destinations.len();
        let count = slots as f32;
        let font_size = self.tab_font(width);
        let height = self.tab_height - 8.0;
        let drag = s.dock_preview.as_ref();
        let preview = drag.map_or(selected, |d| d.index);
        let magnify = drag.is_some() && self.motion != Spring::NONE;
        let elastic = self.motion != Spring::NONE;
        let glass = elastic && self.refracting_tabs();
        let lifted = drag.is_some()
            || matches!(
                s.dock_lens.phase,
                LensPhase::Pressed | LensPhase::Travelling(_)
            );
        let active = glass
            && (drag.is_some()
                || (selected < slots && !matches!(s.dock_lens.phase, LensPhase::Rest)));
        let tab_lens = active && (lifted || matches!(s.dock_lens.phase, LensPhase::Settling(_)));
        let refract = magnify
            && !tab_lens
            && !self.layout.inline_glass
            && self.blur > 0.
            && layout.style == Style::Liquid;
        // Grow the shell around its centre while the finger holds the lens.
        // The layout and the distance between drag stops stay fixed.
        let mut bar = self
            .draggable_strip([width, height], slots, selected, glass, select)
            .key("nav-bar")
            .scale(if tab_lens && lifted {
                super::lens::TAB_SHELL_SCALE
            } else {
                1.
            })
            .scale_motion(if glass {
                DockLens::slide()
            } else {
                self.motion
            });
        // Both faces of the glass need the same animated bounds. Otherwise
        // the smaller resting highlight shows through as a second ring.
        let glass_shape = glass.then(|| {
            let shape = el()
                .size(width, height)
                .absolute(4., 4.)
                .scale(if tab_lens && lifted {
                    super::lens::TAB_LENS_SCALE
                } else {
                    1.
                })
                .scale_motion(DockLens::lift())
                .inert();
            if active
                && let Some(motion) = &s.dock_lens.motion
                && motion.size == [width, height]
            {
                return shape.live_rect(&motion.rect);
            }
            match drag {
                Some(preview) => shape.live_offset(&preview.offset),
                None => shape
                    .offset(selected.min(slots - 1) as f32 * width, 0.)
                    .offset_motion(DockLens::slide()),
            }
        });
        if selected < slots || drag.is_some() {
            let indicator = if let Some(shape) = &glass_shape {
                let face = shape.clone().key("selection");
                self.tab_highlight(face, width, height)
                    .opacity(if lifted { 0. } else { 1. })
                    .opacity_motion(DockLens::slide())
            } else {
                self.indicator(width, height, selected, drag)
            };
            bar = bar.child(indicator);
        }
        for (index, &(key, name, symbol)) in destinations.iter().enumerate() {
            let content = if layout.style == Style::Liquid {
                // In glass mode only the live lens moves. Keep the glyph
                // widths fixed until the new selection is committed.
                let highlighted = index == if glass { selected } else { preview };
                let tint = if tab_lens && lifted {
                    layout.primary
                } else if highlighted {
                    self.ink(layout.accent)
                } else {
                    layout.primary.alpha(0.80)
                };
                let stack = col()
                    .center()
                    .gap(2.)
                    .scale(if highlighted && magnify && !tab_lens {
                        1.12
                    } else {
                        1.0
                    })
                    .scale_motion(self.motion);
                let caption = Layout::player_text(
                    name,
                    font_size,
                    if highlighted { 640. } else { 500. },
                    tint,
                )
                .truncate()
                .max_w(width - 4.0);
                // The general-purpose lens bends too strongly for lettering.
                let caption = if refract && !self.cover_only {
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
                                .child(
                                    el().size(crate::look::ACTION_ICON, crate::look::ACTION_ICON),
                                )
                                .child(caption.clone()),
                        );
                    bar = bar.child(foreground);
                    caption.opacity(0.)
                } else {
                    caption
                };
                stack
                    .child(icon(symbol, crate::look::ACTION_ICON).color(tint))
                    .children((!self.cover_only).then_some(caption))
            } else {
                // While the lens follows a drag, keep the caption on its original tab.
                let current = if glass { selected } else { preview };
                self.compact_tab(
                    Tab::ALL[index],
                    name,
                    width,
                    index == current,
                    tab_lens && lifted,
                )
            };
            let tab = el()
                .key(key)
                .size(width, height)
                .center()
                .radius(height / 2.0)
                .role("tab")
                .a11y_selected(index == selected)
                .label(name)
                .focusable(true)
                .press_on_return()
                .press_scale(if elastic && !glass { 1.08 } else { 1. })
                .press_scale_snap_reduced_motion(true)
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    if glass {
                        // A quick tap can start and end within one frame.
                        s.dock_lens.travel(
                            tx,
                            [width, height],
                            selected.min(slots - 1) as f32 * width,
                            index as f32 * width,
                            width * (count - 1.),
                            true,
                        );
                        s.dock_lens.capture_page(tx);
                    }
                    select(s, tx, index);
                })
                .child(content);
            let tab = if glass {
                tab.on_pressing_change(|s: &mut State, down, tx| {
                    if down {
                        s.dock_lens.phase = LensPhase::Pressed;
                    } else if matches!(s.dock_lens.phase, LensPhase::Pressed) {
                        s.dock_lens.release(tx);
                    }
                })
            } else {
                tab
            };
            bar = bar.child(tab);
        }
        if let Some(shape) = glass_shape {
            // Keep the same transform at rest so a tap travels from the
            // previous selection, even if no press frame was presented.
            let overlay = shape.key("tab-lens").paint_order(1);
            bar = bar.child(if tab_lens {
                let color = if layout.style == Style::Material {
                    super::lens::TabColor::Glass(self.bubble_tint())
                } else {
                    super::lens::TabColor::Ink(self.ink(layout.accent))
                };
                super::lens::tab_lens(overlay, layout.dark, color)
            } else {
                overlay
            });
        } else if refract && let Some(preview) = drag {
            let overlay = el()
                .size(width, height)
                .absolute(4., 4.)
                .scale(1.22)
                .paint_order(1)
                .live_offset(&preview.offset)
                .inert();
            bar = bar.child(super::lens::overlay(overlay));
        }
        self.tab_surface(bar, self.tab_height / 2., count)
    }

    /// The folded tabs: where you are. Pressing it brings them back.
    fn current_tab(self, s: &State, strings: &Strings) -> El {
        // Search already has its own button on the other end of the dock.
        let tab = if s.tab == Tab::Search {
            Tab::Library
        } else {
            s.tab
        };
        let (_, name, symbol) = tab.destination(strings);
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
            .on_press(|s: &mut State| s.dock_scroll.target = false)
            .child(icon(symbol, 26.).color(tint).mount_whole());
        self.round_button(button, size)
    }

    fn round_button(self, button: El, size: f32) -> El {
        // The round surface is already a lens. In the folded row the
        // buttons only lift, keeping clear of the transport between them.
        let scale = if self.motion == Spring::NONE {
            1.
        } else {
            Self::BUTTON_SCALE
        };
        let button = button
            .press_scale(scale)
            .press_scale_snap_reduced_motion(true);
        self.tab_surface(button, size / 2., 1.)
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
        let face = el()
            .size(size - 8., size - 8.)
            .center()
            .child(icon(&SEARCH, crate::look::ACTION_ICON).color(tint));
        let face = if highlighted {
            self.tab_highlight(face, size - 8., size - 8.)
        } else {
            face
        };
        let button = el()
            .key("tab-search")
            .size(size, size)
            .center()
            .role("tab")
            .a11y_selected(selected)
            .label(strings.search_short)
            .focusable(true)
            .on_press(|s: &mut State, tx: &mut Tx| Tab::Search.select(s, tx))
            .child(face.mount_whole());
        self.round_button(button, size)
    }

    fn indicator(self, width: f32, height: f32, selected: usize, drag: Option<&DockDrag>) -> El {
        let layout = self.layout;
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
        if layout.style != Style::Liquid
            || (!layout.metal && (drag.is_none() || self.motion == Spring::NONE))
        {
            return self.tab_highlight(lens, width, height);
        }
        let indicator = if drag.is_some() && self.floats() && !self.layout.inline_glass {
            // The clear lens drawn above supplies its own edge and shadow.
            lens.fill(layout.primary.alpha(0.035))
        } else if drag.is_some() && self.blur > 0.0 {
            let surface = Color::srgb(layout.tokens().dock.surface);
            lens.gradient(surface.alpha(0.9), surface.alpha(0.58))
                .border_gradient(1.0, Color::WHITE.alpha(0.85), layout.primary.alpha(0.18))
                .shadow(3.0, 8.0, Color::BLACK.alpha(0.15))
        } else {
            lens.fill(layout.primary.alpha(if layout.dark { 0.10 } else { 0.07 }))
        };
        if layout.metal {
            super::look::metal::rim(indicator, height / 2.)
        } else {
            indicator
        }
    }

    pub fn draw(
        mut self,
        s: &State,
        strings: &Strings,
        travel: f32,
        progress: f32,
        resume: bool,
    ) -> El {
        // A scroll, a page switch and the player sheet all move pixels under
        // the dock. Keep sampling them even during a simultaneous lens drag.
        use super::player::motion::LIFT_END;
        // Two glass rows share one capture. A standalone minimal strip on
        // desktop samples only its own bounds, even in a very wide window.
        let share = if self.minimal {
            !self.plain_mini && self.tab_height > 0. && self.mini_height > 0.
        } else {
            self.liquid_glass()
        };
        self.shared_frost = share && self.refracting_tabs() && !self.stacked && progress < LIFT_END;
        if self.mini_height == 0. {
            let dock = el().w(self.width).h(self.tab_height).center();
            return self.backdrop(dock, s, 0.).child(self.tabs(s, strings));
        }
        // Move the mini-player with the sheet, keeping its original drag target
        // in place so reversing the gesture never transfers pointer capture.
        let lift = super::player::motion::lift(progress);
        let fade = |element| super::player::sheet_fade(element, 1. - lift);
        let transport = if resume {
            s.pages.youtube_home.mini(self, strings)
        } else {
            let drag = if self.minimal && !self.small {
                el().w(self.width - 2. * self.inset())
            } else {
                el().w_full()
            };
            drag.key("mini-drag")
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
        // A newly mounted row inherits any unfinished parent translation on
        // reversal. Keep the bottom row fixed and move just the player.
        let artwork_fold = !resume && s.settings.fold_to_cover && self.shrinks();
        let fixed = artwork_fold || self.refracting_tabs() && self.shrinks();
        let space = if fixed { self.folded_space() } else { 0. };
        // The artwork must climb above Search before growing across the
        // screen. Reverse that path on the way down, keeping the tabs fixed.
        let transport = if artwork_fold {
            use rune::AnimExt;
            let ease = if self.cover_only {
                rune::Easing::cubic(0.90, 0., 1., 0.04)
            } else {
                rune::Easing::cubic(0., 0.96, 0.10, 1.)
            };
            // Replace the unfinished lift on reversal. Adding the two
            // asymmetric curves would carry the cover above the open row.
            let lift = rune::Curve::tween(DockScroll::FOLD_SECONDS, ease)
                .merge()
                .velocity(rune::Velocity::Zero);
            transport.offset(0., space).offset_motion(lift)
        } else {
            transport
        };
        let dock = col()
            .w(self.width)
            .h(self.height() + space)
            .pt(if artwork_fold { 0. } else { space })
            .pb(if artwork_fold {
                self.tab_height + 8.
            } else {
                0.
            })
            .pl(self.row_inset())
            .pr(if self.cover_only {
                Self::INSET
            } else {
                self.row_inset()
            })
            .gap(8.0)
            .center();
        // Cover the entire visible lift with one fixed-size backdrop. Resizing
        // the texture to the current offset would reallocate it every frame.
        let extra = if progress > 0. { travel * LIFT_END } else { 0. };
        let dock = self.backdrop(dock, s, extra).child(if fixed {
            transport.paint_order(1)
        } else {
            transport
        });
        if artwork_fold {
            let (width, layout) = if self.cover_only {
                let width = self.inset() - Self::INSET - 10.;
                (
                    width,
                    Self {
                        width,
                        tab_height: self.mini_height,
                        ..self
                    },
                )
            } else {
                (self.width - 2. * Self::INSET, self)
            };
            let tabs = el()
                .key("dock-row")
                .size(width, layout.tab_height)
                .pin(Some(Self::INSET), None, None, Some(0.))
                .center()
                .child(fade(layout.tabs(s, strings).mount_whole()));
            return dock.child(tabs);
        }
        if self.small {
            let search = s.tab == Tab::Search;
            return dock
                .child(fade(self.current_tab(s, strings)).pin(
                    Some(Self::INSET),
                    None,
                    None,
                    Some(0.),
                ))
                .child(fade(self.search_button(strings, search, search)).pin(
                    None,
                    None,
                    Some(Self::INSET),
                    Some(0.),
                ));
        }
        if self.tab_height == 0. {
            return dock;
        }
        let tabs = self.tabs(s, strings);
        // Keep the row mounted when the window switches between stacked
        // and folding layouts, or transparency is toggled mid-gesture.
        if fixed || self.layout.inline_controls && self.layout.style == Style::Liquid {
            let row = el()
                .key("dock-row")
                .w_full()
                .h(self.tab_height)
                .center()
                .child(fade(tabs.mount_whole()));
            return dock.child(if fixed {
                DockScroll::reveal(row, 0.45)
            } else {
                row
            });
        }
        dock.child(fade(tabs))
    }

    fn backdrop(self, dock: El, s: &State, extra: f32) -> El {
        if !self.shared_frost {
            return dock;
        }
        let reuse = extra == 0.
            && self.tab_height > 0.
            && self.motion != Spring::NONE
            && !self.small
            && !s.dock_lens.scrolling
            && s.dock_lens.capture_frames == 0
            && !matches!(s.dock_lens.phase, LensPhase::Rest);
        super::lens::dock_frost(
            dock,
            self.layout.dark,
            1.25 * self.blur / self.layout.tokens().blur,
            reuse,
            extra,
        )
    }
}

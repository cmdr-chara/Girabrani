use super::{Layout, State, art, strings::Strings, track_row};
use crate::held::{Holds, Target};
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
        if state
            .pages
            .current()
            .is_some_and(super::pages::Route::shows_dock)
        {
            state.pages.clear();
        }
        if state.settings.open {
            state.settings.close();
            if self == state.tab {
                tx.blur();
                return;
            }
        }
        if self != state.tab {
            // A tab change swaps the entire surface. Never blend the previous
            // tab's rows into the new header or search field.
            tx.instant();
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

fn collection_shortcuts(
    s: &State,
    layout: Layout,
    strings: &Strings,
    width: f32,
    ids: &[usize],
    mut top: El,
) -> El {
    use super::{library::Page, pages::Route};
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
                    layout.tall_card(&list.name, &count, covers.first().copied(), width)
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
        top = top.child(col().w_full().gap(8.).child(link).child(lists));
    }
    if s.settings.hide_discover || ids.is_empty() {
        return top;
    }
    let mut artists = row().key("home-artists");
    let mut seen = std::collections::HashSet::new();
    for &i in ids
        .iter()
        .filter(|&&i| seen.insert(s.catalog.artist_index(i)))
        .take(12)
    {
        let artist = s.catalog.artist(i);
        let name = strings.artist_name(artist);
        artists = artists.child(
            layout
                .artist_shortcut(name, s.catalog.artist_index(i), width)
                .key(format!("shortcut-artist-{i}"))
                .label(format!("{}, {name}", strings.artist))
                .on_press(move |s: &mut State, tx: &mut Tx| Page::Artist(artist).open(s, tx))
                .holds(Some(Target::Artist(artist))),
        );
    }
    top.child(layout.home_shelf(strings.artists, artists))
}

fn featured_song(s: &State, l: Layout, t: &Strings, width: f32, i: usize, context: &str) -> El {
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
    l.featured_track(title, artist, context, s.cover_id(i), width, symbol)
        .role("button")
        .focusable(true)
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

fn listening_shelves(
    s: &State,
    l: Layout,
    t: &Strings,
    width: f32,
    ids: &[usize],
) -> (El, Option<El>) {
    let mut top = l.home_sections(width).key("home-sections");
    let mut recent = Vec::new();
    if !s.settings.hide_recent {
        recent.extend(
            s.recently_played
                .iter()
                .copied()
                .filter(|&i| s.visible_in_library(i))
                .take(4),
        );
    }
    let history = !recent.is_empty();
    if !history && !s.settings.hide_discover {
        recent.extend(ids.first().copied());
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
    if let Some((&first, rest)) = recent.split_first() {
        top =
            top.child(featured_song(s, l, t, width, first, title).key(format!("{prefix}-{first}")));
        if !rest.is_empty() {
            let mut cards = row().key("home-listening");
            for &i in rest {
                cards = cards.child(song(i, l.shelf_side(width), prefix));
            }
            top = top.child(l.home_shelf(t.recent, cards).key("listening-shelf"));
        }
    }
    if s.settings.hide_discover {
        return (top, None);
    }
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
    let explore = others.peek().is_some().then(|| {
        let mut songs = row().key("explore-strip");
        for i in others {
            songs = songs.child(song(i, side, "tile"));
        }
        l.home_shelf(t.explore, songs).key("explore-shelf")
    });
    if releases.len() > 1 {
        let mut albums = row().key("home-albums");
        for i in releases {
            let key = super::library::album_key(i);
            let tracks = art::release_tracks(i);
            let artist = super::library::album_credit(key, s, &tracks, t);
            let card = l
                .home_cover(s.release_cover(i), side, key.title, artist)
                .key(format!("new-album-{i}"))
                .on_press(move |s: &mut State, tx: &mut Tx| s.open_album(i, tx))
                .holds(Some(Target::Album(i)));
            albums = albums.child(card);
        }
        let shelf = l.home_shelf(t.new_albums, albums).key("albums-shelf");
        return (top.child(shelf), explore);
    }
    if let Some(songs) = explore {
        top = top.child(songs);
    }
    (top, None)
}

pub(super) fn home(s: &State, layout: Layout, strings: &Strings, width: f32) -> El {
    use super::{library::Page, pages::Route};
    let ids: Vec<_> = s.library_ids().collect();
    if ids.is_empty() {
        return super::library::filtered_library(layout, strings);
    }
    let (mut top, explore) = listening_shelves(s, layout, strings, width, &ids);
    if let Some((i, years)) = girabrani_library::release_anniversary()
        && s.visible_in_library(i)
    {
        let age = format!("{years} {}", strings.years_ago[usize::from(years != 1)]);
        let track =
            featured_song(s, layout, strings, width, i, &age).key(format!("anniversary-{i}"));
        top = top.child(
            col()
                .key("anniversary-section")
                .w_full()
                .gap(12.)
                .child(layout.home_title(strings.on_this_day))
                .child(track),
        );
    }
    top = collection_shortcuts(s, layout, strings, width, &ids, top);
    let current = if s.visible_in_library(s.selected) {
        s.selected
    } else {
        ids[0]
    };
    let artist = s.catalog.artist(current);
    let artist_name = strings.artist_name(artist);
    let artist_link = layout
        .recommendation(
            strings.artist,
            artist_name,
            art::portrait(s.catalog.artist_index(current)),
            true,
            width,
        )
        .key("home-artist")
        .role("button")
        .focusable(true)
        .label(format!("{}, {artist_name}", strings.artist))
        .on_press(move |s: &mut State, tx: &mut Tx| Page::Artist(artist).open(s, tx))
        .holds(Some(Target::Artist(artist)));
    let album = super::library::album_key(current).title;
    let album_link = layout
        .recommendation(
            strings.album,
            album,
            art::large(s.release_cover(current)),
            false,
            width,
        )
        .key("home-album")
        .role("button")
        .focusable(true)
        .label(format!("{}, {album}", strings.album))
        .on_press(move |s: &mut State, tx: &mut Tx| s.open_album(current, tx))
        .holds(Some(Target::Album(current)));
    top = top.child(
        col()
            .key("home-highlights")
            .w_full()
            .gap(8.)
            .child(layout.home_title(strings.for_you))
            .child(layout.highlights(album_link, artist_link, width)),
    );
    let listening = layout
        .listening(strings, width)
        .key("page-Stats")
        .role("button")
        .focusable(true)
        .label(format!("{}, {}", strings.listening, strings.listening_hint))
        .on_press(|s: &mut State, tx: &mut Tx| s.show(Route::Stats, tx));
    top = top.child(listening);
    if let Some(songs) = explore {
        top = top.child(songs);
    }
    let mut feed = col().key("home-feed").w_full().gap(8.).child(top);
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
    if !pins.is_empty() {
        feed = feed
            .child(section(strings.pinned, layout))
            .child(layout.shortcuts(pins, width).px(6.));
    }
    if !s.settings.hide_saved {
        let saved: Vec<_> = ids.iter().copied().filter(|&i| s.favorites[i]).collect();
        if !saved.is_empty() {
            feed = feed.child(section(strings.favorites, layout));
            feed = super::library::track_rows(
                s,
                feed,
                saved.into(),
                layout.height,
                move |rows, s, at, ids| {
                    let index = ids[at];
                    rows.child(track_row(s, index, layout).key(format!("saved-{index}")))
                },
            );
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
            feed = feed.child(section(strings.frequent, layout));
            for index in frequent {
                feed = feed.child(track_row(s, index, layout).key(format!("frequent-{index}")));
            }
        }
    }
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
            let query = search_suggestion(format!("history-{i}"), term);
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
        let button = search_suggestion(format!("artist-{index}"), name);
        credits.push(layout.artist_suggestion(button, name, credit, width));
    }
    let songs = s
        .library_ids()
        .take(8)
        .map(|i| {
            let title = &s.catalog.tracks()[i].title;
            let artist = s.playback_credit(i);
            let button = search_suggestion(format!("suggest-song-{i}"), title)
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

fn search_suggestion(key: String, value: &str) -> El {
    let query = value.to_owned();
    row()
        .key(key)
        .role("button")
        .focusable(true)
        .label(value)
        .press_scale(0.97)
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
    pub mini_height: f32,
    pub tab_height: f32,
    pub width: f32,
    pub blur: f32,
    /// 0 is the clearest glass, 0.5 the style's own and 1 solid.
    pub glass: f32,
    pub motion: Spring,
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

impl DockLayout {
    pub const INSET: f32 = 16.0;

    pub fn liquid_glass(self) -> bool {
        self.layout.style == Style::Liquid && self.blur > 0. && !self.layout.metal
    }

    pub fn fade_under_dock(self, viewport: El, reserved: f32) -> El {
        let edge = rune::ScrollFade::strength(reserved + self.mini_height.min(24.))
            .blur(self.blur.min(16.));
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
        let dock = self.layout.tokens().dock;
        let tint = Color::srgb(dock.surface);
        // Large type can put a full shelf heading directly behind the track title.
        let opacity = match (self.stacked, self.layout.dark) {
            (true, _) => 0.9,
            (false, true) => 0.54,
            (false, false) => 0.78,
        };
        let saturation = if self.layout.dark {
            1.30
        } else {
            dock.saturation * 1.25
        };
        let backing = base
            .radius(radius)
            .border_gradient(
                1.,
                Color::WHITE.alpha(if self.layout.dark { 0.32 } else { 0.64 }),
                self.layout.primary.alpha(0.08),
            )
            .shadow(2., 10., Color::BLACK.alpha(0.08))
            .backdrop_blur(rune::BackdropBlur::new(self.blur * 0.22).saturate(saturation));
        super::lens::surface(backing, self.layout.dark, radius).child(
            el().absolute(0., 0.)
                .w_full()
                .h_full()
                .radius(radius)
                .fill(tint.alpha(self.density(opacity)))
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
        let blur = if settings.opaque
            || cx.system_reduced_transparency()
            || cx.system_increased_contrast()
            || !cx.blur_allowed()
            || software_renderer(cx)
        {
            0.0
        } else {
            tokens.blur * settings.blur_scale()
        };
        Self {
            layout,
            stacked,
            mini_height,
            width,
            blur,
            glass: f32::from(settings.glass()) / 100.,
            tab_height: 64.0 + 16.0 * (layout.scale - 1.0),
            motion: if settings.reduce_dock_motion || cx.is_reduced_motion() {
                Spring::NONE
            } else {
                Spring::new(0.34, dock.bounce)
            },
        }
    }

    pub fn height(self) -> f32 {
        if self.tab_height == 0. {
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
        let mut panel = base.radius(radius);
        if self.blur > 0.0 {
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
                    Color::WHITE.alpha(if self.layout.dark { 0.12 } else { 0.86 }),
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
        let refract = layout.style == Style::Liquid && self.blur > 0. && magnify;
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
                layout.accent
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
                .press_scale(1.08)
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

    fn search_button(self, strings: &Strings, selected: bool, highlighted: bool) -> El {
        let size = self.tab_height;
        let tint = if highlighted {
            self.layout.accent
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
            .press_scale(1.08)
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
        let fill = if self.blur == 0.0 || layout.style == Style::Material {
            layout.accent.alpha(0.15)
        } else {
            layout.primary.alpha(0.10)
        };
        let lens = el()
            .key("selection")
            .size(width, height)
            .radius(height / 2.0)
            .absolute(4.0, 4.0)
            .scale(if drag.is_some() && self.motion != Spring::NONE {
                1.22
            } else {
                1.0
            })
            .scale_motion(self.motion)
            .inert();
        let lens = match drag {
            Some(preview) => lens.live_offset(&preview.offset),
            None => lens
                .offset(selected as f32 * width, 0.)
                .offset_motion(self.motion),
        };
        let indicator = if drag.is_some() && self.blur > 0.0 {
            let surface = Color::srgb(layout.tokens().dock.surface);
            lens.gradient(surface.alpha(0.9), surface.alpha(0.58))
                .border_gradient(1.0, Color::WHITE.alpha(0.85), layout.primary.alpha(0.18))
                .shadow(3.0, 8.0, Color::BLACK.alpha(0.15))
        } else if self.liquid_glass() {
            lens.fill(layout.primary.alpha(0.07)).border_gradient(
                1.,
                Color::WHITE.alpha(0.32),
                layout.primary.alpha(0.13),
            )
        } else {
            lens.fill(fill)
        };
        if layout.metal {
            super::look::metal::rim(indicator, height / 2.)
        } else {
            indicator
        }
    }

    pub fn draw(self, s: &State, strings: &Strings, travel: f32, progress: f32) -> El {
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
        let transport = el()
            .key("mini-drag")
            .w_full()
            .h(self.mini_height)
            .claims_drag_axis(false)
            .touch_drag_axis(false)
            .drag_threshold(8.0)
            .on_drag(move |s: &mut State, drag, tx| s.player.drag(drag, travel, tx))
            .child(
                super::controls::transport(s, self, strings, s.player.open || progress > 0.)
                    .offset(0., -travel * progress)
                    .offset_motion(Spring::NONE)
                    .opacity(1. - lift)
                    .opacity_motion(Spring::NONE),
            );
        let dock = col()
            .w(self.width)
            .h(self.height())
            .px(Self::INSET)
            .gap(8.0)
            .center()
            .child(transport);
        if self.tab_height == 0. {
            return dock;
        }
        dock.child(
            self.tabs(s, strings)
                .opacity(1. - lift)
                .opacity_motion(Spring::NONE),
        )
    }
}

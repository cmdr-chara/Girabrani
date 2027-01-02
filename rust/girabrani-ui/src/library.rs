use super::{
    Layout, State, art, label,
    look::Place,
    navigation::{Tab, memo_shelf, section},
    player,
    settings::{ArtistPage, ArtworkStyle},
    strings::Strings,
    track_row,
};
use crate::held::{Holds, Target};
use girabrani_library::{Sort, duration_ms};
use rune::{El, Icon, TextStyle, Tx, col, el, icon, row, text};
use std::sync::Arc;

impl State {
    pub(super) fn playback_credit(&self, index: usize) -> &'static str {
        girabrani_library::local_track(index).map_or_else(
            || self.catalog.artist(index),
            |track| track.playback_credit(),
        )
    }

    pub(super) fn track_credit(&self, index: usize) -> std::borrow::Cow<'static, str> {
        let artist = self.catalog.artist(index);
        let Some(track) = girabrani_library::local_track(index) else {
            return artist.into();
        };
        if artist == "—"
            || (cfg!(any(
                target_os = "android",
                target_os = "ios",
                target_env = "ohos"
            )) && track.album.is_none())
        {
            let credit = track.playback_credit();
            return match track.album.as_deref() {
                Some(album) => format!("{credit} · {album}").into(),
                None => credit.into(),
            };
        }
        let album = album_key(index);
        if let Some(credit) = track.album_artist.as_deref().filter(|&name| name != artist) {
            format!("{artist} · {} ({credit})", album.title).into()
        } else {
            format!("{artist} · {}", album.title).into()
        }
    }

    pub(super) fn matching_tracks(&self, query: &str) -> Vec<usize> {
        self.matching_rows(query).to_vec()
    }

    pub(super) fn sort_label(&self, t: &Strings) -> std::borrow::Cow<'static, str> {
        let primary = t.order[self.order as usize];
        match self.settings.secondary_sort {
            Some(key) => format!("{primary} · {}", t.order[key as usize]).into(),
            None => primary.into(),
        }
    }

    pub(super) fn visible_in_library(&self, index: usize) -> bool {
        let filter = self.settings.filter;
        let duration = if filter.minimum_seconds == 0 {
            0
        } else {
            duration_ms(index)
        };
        filter.includes(self.ratings[index], duration)
    }

    pub(super) fn library_ids(&self) -> impl Iterator<Item = usize> + Clone + '_ {
        (0..self.catalog.tracks().len()).filter(|&i| self.visible_in_library(i))
    }

    pub(super) fn playlist_ids(&self, list: &girabrani_library::Playlist) -> Vec<usize> {
        let mut ids = list.resolve(
            &self.favorites,
            &self.ratings,
            &self.play_counts,
            &self.recently_played,
            |query| self.matching_tracks(query),
        );
        if list.rule.is_some() {
            ids.retain(|&i| self.visible_in_library(i));
        }
        ids
    }
}

pub(super) use girabrani_library::{ALBUM_TITLE, AlbumKey, album_key, album_order};

/// An album and its visible tracks.
pub(super) type Release = (AlbumKey, Vec<usize>);

pub(super) fn releases(
    ids: impl Iterator<Item = usize>,
) -> std::collections::BTreeMap<AlbumKey, Vec<usize>> {
    let mut albums = std::collections::BTreeMap::new();
    for i in ids {
        albums.entry(album_key(i)).or_insert_with(Vec::new).push(i);
    }
    albums
}

pub(super) fn album_artist(s: &State, index: usize) -> &'static str {
    album_key(index)
        .artist
        .unwrap_or_else(|| s.catalog.artist(index))
}

pub(super) fn album_credit(
    key: AlbumKey,
    s: &State,
    tracks: &[usize],
    t: &Strings,
) -> &'static str {
    if let Some(artist) = key.artist {
        return t.artist_name(artist);
    }
    if let Some(&first) = tracks.first() {
        let artist = s.catalog.artist(first);
        if tracks.iter().all(|&i| s.catalog.artist(i) == artist) {
            return t.artist_name(artist);
        }
    }
    t.various_artists
}

pub(super) fn sort_album(ids: &mut [usize]) {
    ids.sort_by_key(|&i| album_order(i));
}

impl State {
    pub(super) fn open_album(&mut self, index: usize, tx: &mut Tx) {
        self.open_album_from(index, false, tx);
    }

    pub(super) fn open_album_from(&mut self, index: usize, featured: bool, tx: &mut Tx) {
        if girabrani_library::local_count() > 0 {
            self.show(super::pages::Route::Release(index), tx);
            if self.pages.stack.len() == 1 {
                let key = if featured {
                    "featured-art".into()
                } else {
                    format!("sleeve-{index}")
                };
                tx.read_layout(key, |s: &mut State, rect, tx| {
                    s.pages.start_album(rect, tx);
                });
            }
        } else {
            Page::Album.open(self, tx);
        }
    }

    pub(super) fn release_cover(&self, index: usize) -> usize {
        let ids = art::release_tracks(index);
        let Some(&first) = ids.first() else {
            return if girabrani_library::local_count() == 0 {
                self.album_cover()
            } else {
                self.cover_id(index)
            };
        };
        for &i in ids.iter() {
            if self.cover_id(i) != i {
                return self.cover_id(i);
            }
        }
        ids.iter()
            .copied()
            .find(|&i| art::has_local_cover(i))
            .unwrap_or(first)
    }
}

pub(super) fn related(s: &State, l: Layout, t: &'static Strings, width: f32, index: usize) -> El {
    let key = album_key(index);
    let artist = album_artist(s, index);
    let mut others = s
        .library_ids()
        .filter(|&i| album_key(i) != key && album_artist(s, i) == artist)
        .peekable();
    if artist.is_empty() || artist == "—" || others.peek().is_none() {
        return el().h(0.);
    }
    col()
        .key("related-albums")
        .w_full()
        .pt(16.)
        .gap(12.)
        .child(section(&format!("{} {artist}", t.more_by), l))
        .child(release_tiles(
            s,
            l,
            t,
            width,
            releases(others).into_iter().collect(),
        ))
}

fn release_tiles(
    s: &State,
    l: Layout,
    t: &'static Strings,
    width: f32,
    albums: Arc<[Release]>,
) -> El {
    let (columns, side) = l.album_grid(width);
    let columns = if s.settings.album_list { 1 } else { columns };
    let body = col()
        .w_full()
        .gap(if s.settings.album_list { 0. } else { 20. });
    let lines = albums.len().div_ceil(columns);
    let line = move |s: &State, at: usize, albums: &[Release]| {
        let mut line = row().w_full().gap(14.);
        for (key, tracks) in albums.iter().skip(at * columns).take(columns) {
            let first = tracks[0];
            let credit = album_credit(*key, s, tracks, t);
            let cover = s.release_cover(first);
            let tile = if s.settings.album_list {
                l.media_row(
                    key.title,
                    Some(credit),
                    l.release_source(
                        el().size(48., 48.).radius(8.).pixels(art::sleeve(cover)),
                        Some(first),
                    ),
                )
            } else {
                let image = el()
                    .size(side, side)
                    .radius(l.tokens().cover_radius)
                    .pixels(art::tile(cover));
                l.shelf_tile(
                    key.title,
                    Some(credit),
                    l.release_source(image, Some(first)),
                    side,
                )
            };
            line = line.child(
                tile.key(format!("release-{first}"))
                    .press_on_return()
                    .label(format!("{}, {credit}", key.title))
                    .on_press(move |s: &mut State, tx: &mut Tx| s.open_album(first, tx))
                    .holds(Some(Target::Album(first))),
            );
        }
        line
    };
    if lines <= 24 && (s.settings.album_list || albums.len() <= 40) {
        return body.children((0..lines).map(|at| line(s, at, &albums)));
    }
    let gap = if s.settings.album_list { 0. } else { 20. };
    let height = if s.settings.album_list {
        l.height
    } else {
        side + 64. * l.scale
    };
    let version = (s.album_keys(&albums), columns);
    let keys = albums.clone();
    col()
        .key("release-rows")
        .w_full()
        .growth(rune::GrowthSpec::default())
        .virtual_rows_version(version)
        .virtual_rows_key_with(
            lines,
            height + gap,
            move |_: &State, at, emit| {
                let first = keys[at * columns].1[0];
                crate::row_key(format_args!("releases-{first}"), emit)
            },
            move |s: &State, at| {
                col()
                    .w_full()
                    .pt(if at > 0 { gap } else { 0. })
                    .child(line(s, at, &albums))
            },
        )
        .virtual_overscan(0.5, 0.25)
}

pub(super) fn track_album(index: usize) -> &'static str {
    girabrani_library::local_track(index)
        .map_or(ALBUM_TITLE, |track| track.album.as_deref().unwrap_or(""))
}

pub(super) fn song_count(count: usize, t: &Strings) -> String {
    format!("{count} {}", t.song_count[usize::from(count != 1)])
}

pub(super) fn track_summary(ids: &[usize], strings: &Strings) -> String {
    let seconds = collection_duration(ids) / 1000;
    format!(
        "{} · {}",
        song_count(ids.len(), strings),
        player::total_time(seconds as u32)
    )
}

pub(super) const CHEVRON: Icon = Icon {
    name: "song-chevron",
    view: 24.0,
    body: r#"<path d="m9 5 7 7-7 7" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="2" fill="none"/>"#,
};
pub(super) const ARTIST: Icon = Icon {
    name: "song-artist",
    view: 24.,
    body: r#"<circle cx="12" cy="7" r="4" fill="currentColor"/><path fill="currentColor" d="M3 20q0-7 9-7t9 7q0 1-1 1H4q-1 0-1-1Z"/>"#,
};
pub(super) const ALBUM: Icon = Icon {
    name: "song-album",
    view: 24.,
    body: r#"<path fill="currentColor" fill-rule="evenodd" d="M12 2a10 10 0 1 0 0 20 10 10 0 1 0 0-20Zm0 6a4 4 0 1 0 0 8 4 4 0 1 0 0-8Zm0 3a1 1 0 1 0 0 2 1 1 0 1 0 0-2Z"/>"#,
};
pub(super) const NOTE: Icon = Icon {
    name: "song-note",
    view: 24.,
    body: r#"<path fill="currentColor" d="M9 5 21 2v14a4 3.5 0 1 1-2-3V7l-8 2v10a4 3.5 0 1 1-2-3Z"/>"#,
};
pub(super) const SORT: Icon = Icon {
    name: "song-sort",
    view: 24.0,
    body: r#"<path d="M4 6h16M4 12h11M4 18h6" stroke="currentColor" stroke-width="2" stroke-linecap="round" fill="none"/>"#,
};
pub(super) const REVERSE_SORT: Icon = Icon {
    name: "song-reverse-sort",
    view: 24.0,
    body: r#"<path d="M4 6h6M4 12h11M4 18h16" stroke="currentColor" stroke-width="2" stroke-linecap="round" fill="none"/>"#,
};

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Page {
    #[default]
    Overview,
    Songs,
    Artists,
    Artist(&'static str),
    Albums,
    Album,
    Release(usize),
    AlbumArtist(&'static str),
    Favorites,
}

pub(super) struct Visit {
    page: Page,
    tab: Tab,
    query: rune::TextEdit,
    favorites_only: bool,
    pub(super) offset: f32,
    library_offset: f32,
    pub(super) pages: Vec<(super::pages::Route, f32)>,
    playlist_folder: Option<String>,
    player_returns: Vec<usize>,
}

impl Visit {
    pub(super) fn take(s: &mut State) -> Self {
        Self {
            page: s.collection,
            tab: s.tab,
            query: std::mem::take(&mut s.query),
            favorites_only: s.favorites_only,
            offset: s.scroll_positions[s.tab as usize],
            library_offset: s.scroll_positions[Tab::Library as usize],
            pages: std::mem::take(&mut s.pages.stack),
            playlist_folder: s.pages.open_folder.take(),
            player_returns: std::mem::take(&mut s.pages.player_returns),
        }
    }

    pub(super) fn restore(self, s: &mut State, tx: &mut Tx) {
        s.tab = self.tab;
        s.collection = self.page;
        super::pages::sources::load_artist(s);
        s.query = self.query;
        s.favorites_only = self.favorites_only;
        s.pages.stack = self.pages;
        s.pages.open_folder = self
            .playlist_folder
            .filter(|folder| s.pages.list_folders.values().any(|name| name == folder));
        s.pages.player_returns = self.player_returns;
        if let Some((_, offset)) = s.pages.stack.last() {
            tx.scroll_to_instant("page-body", 0., *offset);
        }
        if self.tab != Tab::Library {
            s.scroll_positions[Tab::Library as usize] = self.library_offset;
        }
        tx.blur();
        tx.scroll_to_instant("viewport", 0.0, self.offset);
    }
}

impl Page {
    pub fn title(self, strings: &Strings) -> &'static str {
        match self {
            Self::Overview => strings.library,
            Self::Songs => strings.tracks,
            Self::Artists => strings.artists,
            Self::Artist(name) => strings.artist_name(name),
            Self::Albums => strings.albums,
            Self::Album => ALBUM_TITLE,
            Self::Release(index) => album_key(index).title,
            Self::AlbumArtist(name) => strings.artist_name(name),
            Self::Favorites => strings.favorites,
        }
    }

    pub fn cover(self, s: &State) -> usize {
        if let Self::Release(i) = self {
            return s.release_cover(i);
        }
        if let Self::Artist(name) = self
            && let Some(i) = s.library_ids().find(|&i| s.catalog.artist(i) == name)
        {
            return s.release_cover(i);
        }
        if let Self::AlbumArtist(name) = self
            && let Some(i) = s.library_ids().find(|&i| album_artist(s, i) == name)
        {
            return s.release_cover(i);
        }
        s.album_cover()
    }

    pub(super) fn open(self, s: &mut State, tx: &mut Tx) {
        if let Self::Release(i) = self {
            return s.open_album(i, tx);
        }
        let from = s.tab;
        if from != Tab::Library && s.history.last().is_some_and(|v| v.tab == from) {
            Self::back(s, tx);
        }
        s.forward.clear();
        Self::remember(s, tx);
        s.tab = Tab::Library;
        s.collection = self;
        super::pages::sources::load_artist(s);
        s.album_scrolled = false;
        s.favorites_only = false;
        tx.blur();
        tx.scroll_to_instant("viewport", 0.0, 0.0);
    }

    pub(super) fn remember(s: &mut State, tx: &mut Tx) {
        let from = s.tab;
        let visit = Visit::take(s);
        s.history.push(visit);
        if s.history.last().is_some_and(|v| !v.pages.is_empty()) {
            tx.read_scroll_offset("page-body", |s: &mut State, pos, _| {
                if let (Some(pos), Some(entry)) =
                    (pos, s.history.last_mut().and_then(|v| v.pages.last_mut()))
                {
                    entry.1 = pos.offset[1];
                }
            });
        }
        tx.read_scroll_offset("viewport", move |s: &mut State, pos, _| {
            if let Some(pos) = pos
                && let Some(visit) = s.history.last_mut()
            {
                visit.offset = pos.offset[1];
                s.scroll_positions[from as usize] = visit.offset;
            }
        });
    }

    pub fn back(s: &mut State, tx: &mut Tx) {
        if let Some(visit) = s.history.pop() {
            s.forward.clear();
            visit.restore(s, tx);
        }
    }
}

fn albums(s: &State, l: Layout, t: &'static Strings, width: f32) -> El {
    let mut toggle = l.filter_strip().key("album-layout");
    for (index, name) in t.album_layout.iter().enumerate() {
        let list = index == 1;
        let button = l
            .filter_tab(name, list == s.settings.album_list, false)
            .key(if list { "album-list" } else { "album-grid" })
            .on_press(move |s: &mut State| {
                s.settings.album_list = list;
                s.save_settings();
            });
        toggle = toggle.child(button);
    }
    if girabrani_library::local_count() > 0 {
        return col()
            .w_full()
            .px(10.)
            .gap(16.)
            .child(toggle)
            .child(release_tiles(s, l, t, width, s.library_releases()));
    }
    let cover = s.album_cover();
    let tile = if s.settings.album_list {
        l.media_row(
            ALBUM_TITLE,
            Some(t.various_artists),
            el().size(48., 48.).radius(8.).pixels(art::sleeve(cover)),
        )
    } else {
        let side = l.collection_tile_width(width);
        l.album_tile(cover, t.various_artists, side)
    };
    col().w_full().px(10.).gap(16.).child(toggle).child(
        tile.key("album")
            .role("button")
            .focusable(true)
            .press_on_return()
            .label(format!("{ALBUM_TITLE}, {}", t.various_artists))
            .on_press(|s: &mut State, tx: &mut Tx| Page::Album.open(s, tx))
            .holds(Target::of(Page::Album)),
    )
}

/// What a record on the Library shelf stands for.
#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Shelf {
    #[default]
    Songs,
    Albums,
    Artists,
}

/// The library as records on a shelf. A touch pulls one out, another plays or opens it.
fn library_shelf(s: &State, l: Layout, t: &Strings, width: f32) -> Option<El> {
    const RECORDS: usize = 40;
    let shelf = s.pages.shelf;
    let local = girabrani_library::local_count();
    // Imported songs have stable IDs in import order, so the newest come first.
    let ids: Vec<usize> = match shelf {
        Shelf::Songs if local == 0 => s.library_ids().take(RECORDS).collect(),
        Shelf::Songs => (0..local)
            .rev()
            .filter(|&i| s.visible_in_library(i))
            .take(RECORDS)
            .collect(),
        Shelf::Albums => Vec::new(),
        Shelf::Artists => s.artist_rows().iter().copied().take(RECORDS).collect(),
    };
    let releases = (shelf == Shelf::Albums).then(|| s.library_releases());
    let releases = releases.as_deref().unwrap_or_default();
    let first = match releases.first() {
        Some((_, tracks)) => tracks[0],
        None => *ids.first()?,
    };
    let known = |i: &usize| {
        ids.contains(i)
            || releases
                .iter()
                .take(RECORDS)
                .any(|(_, tracks)| tracks[0] == *i)
    };
    let pulled = s.pages.shelf_pulled.filter(known).unwrap_or(first);
    let room = width - 12. - 2. * l.shelf_card_inset();
    let size = super::look::Crate::new(l, room, l.wide_content(width));
    let entries: Vec<(usize, [&str; 2])> = match shelf {
        Shelf::Songs => ids
            .iter()
            .map(|&i| {
                let title = s.catalog.tracks()[i].title.as_ref();
                (i, [title, s.playback_credit(i)])
            })
            .collect(),
        Shelf::Albums => releases
            .iter()
            .take(RECORDS)
            .map(|(key, tracks)| (tracks[0], [key.title, album_credit(*key, s, tracks, t)]))
            .collect(),
        Shelf::Artists => ids
            .iter()
            .map(|&i| (i, [t.artist_name(s.catalog.artist(i)), ""]))
            .collect(),
    };
    let front = entries.iter().position(|(i, _)| *i == pulled)?;
    let count = entries.len();
    let sleeve = |at: usize| {
        let (i, [title, credit]) = entries[at];
        super::look::Sleeve {
            release: (shelf == Shelf::Albums).then_some(i),
            cover: if shelf == Shelf::Songs {
                s.cover_id(i)
            } else {
                s.release_cover(i)
            },
            title,
            credit,
            action: if shelf == Shelf::Songs {
                &super::controls::PLAY
            } else {
                &CHEVRON
            },
        }
    };
    #[cfg(any(target_os = "android", test))]
    art::request_shelf(
        [
            Some(front),
            (front + 1 < count).then_some(front + 1),
            front.checked_sub(1),
        ]
        .map(|at| at.map(|at| sleeve(at).cover)),
        s.handle.clone(),
    );
    let version = (shelf as u8, front, &entries);
    let crate_of = memo_shelf(s, l, t, width, "library-records", version, || {
        let records = (0..count)
            .map(|at| {
                let i = entries[at].0;
                l.record(size, &sleeve(at), at, front)
                    .key(format!("library-cover-{i}"))
                    .press_on_return()
                    .on_press(move |s: &mut State, tx: &mut Tx| {
                        if at != front {
                            s.pages.shelf_pulled = Some(i);
                            tx.scroll_to("library-covers", size.offset(at, count), 0.);
                            return;
                        }
                        match shelf {
                            Shelf::Songs => s.select_track(i, None),
                            Shelf::Albums => s.open_album(i, tx),
                            Shelf::Artists => Page::Artist(s.catalog.artist(i)).open(s, tx),
                        }
                    })
                    .holds(match shelf {
                        Shelf::Songs => Some(Target::Track(i)),
                        Shelf::Albums => Some(Target::Album(i)),
                        Shelf::Artists => Some(Target::Artist(s.catalog.artist(i))),
                    })
            })
            .collect();
        let order: Vec<usize> = entries.iter().map(|(i, _)| *i).collect();
        l.records(
            "library-covers",
            records,
            front,
            &sleeve(front),
            move |s, at| s.pages.shelf_pulled = order.get(at).copied(),
        )
    });
    let choices = [
        (Shelf::Songs, t.tracks),
        (Shelf::Albums, t.albums),
        (Shelf::Artists, t.artists),
    ];
    let mut strip = l.filter_strip().key("library-filters");
    for (n, (value, name)) in choices.into_iter().enumerate() {
        let choice = l
            .filter_tab(name, shelf == value, l.scale > 1.5)
            .key(format!("library-shelf-{n}"))
            .on_press(move |s: &mut State, tx: &mut Tx| {
                s.pages.shelf = value;
                s.pages.shelf_pulled = None;
                tx.scroll_to_instant("library-covers", 0., 0.);
            });
        strip = strip.child(choice);
    }
    let content = col().w_full().child(strip).child(crate_of);
    Some(el().w_full().px(6.).pb(16.).child(l.shelf_card(content)))
}

/// The first visit after skipping import still has the regular tabs and settings.
pub(super) fn empty_library(l: Layout, t: &Strings, width: f32, height: f32) -> El {
    let compact = height < 490. * l.scale.max(1.);
    let side = (height * 0.23).clamp(72., 176.).min(width * 0.48);
    let record = player::blank_record(side)
        .center()
        .child(l.blank_label(side * 0.35, None).radius(side * 0.175))
        .inert();
    #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
    let route = crate::pages::Route::OpenMusic;
    #[cfg(any(target_os = "android", target_os = "ios", target_env = "ohos"))]
    let route = crate::pages::Route::ImportMusic;
    let add = l
        .welcome_action(t.open_music, crate::look::welcome::Tone::Accent)
        .key("empty-add-music")
        .role("button")
        .label(t.open_music)
        .focusable(true)
        .press_on_return()
        .focus_ring(2., 4., l.primary)
        .cursor(rune::Cursor::Pointer)
        .w((240. * l.scale).min(width - 48.))
        .on_press(move |s: &mut State, tx: &mut Tx| s.show(route, tx));
    col()
        .key("empty-library")
        .w_full()
        .min_h(if compact {
            (height - 180.).max(0.)
        } else {
            height * 0.68
        })
        .py(if compact { 8. } else { 20. })
        .center()
        .gap(if compact { 12. } else { 24. })
        .children((height >= 380. * l.scale.max(1.)).then_some(record))
        .child(
            l.home_title(t.empty_library)
                .w_full()
                .align(rune::Align::Center),
        )
        .child(add)
        .child(
            l.welcome_action(t.services, crate::look::welcome::Tone::Cream)
                .key("empty-services")
                .role("button")
                .label(t.services)
                .focusable(true)
                .press_on_return()
                .w((240. * l.scale).min(width - 48.))
                .on_press(|s: &mut State, tx: &mut Tx| s.show(crate::pages::Route::Services, tx)),
        )
}

pub(super) fn filtered_library(l: Layout, t: &Strings) -> El {
    l.empty_state(&super::settings::TUNE, t.empty, t.filtered_out)
        .child(
            row()
                .key("review-filters")
                .focusable(true)
                .role("button")
                .label(t.review_filters)
                .min_h(48.)
                .px(16.)
                .center()
                .radius(24.)
                .fill(l.accent.alpha(0.1))
                .press_fill(l.accent.alpha(0.18))
                .on_press(super::settings::show_library)
                .child(
                    l.preference_label(t.review_filters, 16., 600., l.accent)
                        .align(rune::Align::Center),
                ),
        )
}

fn categories(s: &State, layout: Layout, strings: &Strings, width: f32) -> El {
    let totals = s.library_totals();
    let items = [
        ("artists", Page::Artists, totals.artists),
        ("albums", Page::Albums, totals.albums),
        ("songs", Page::Songs, totals.songs),
        ("saved", Page::Favorites, totals.favorites),
    ];
    // Keep the vector badges while the user scrolls the covers or changes shelves.
    let counts = items.map(|(_, _, total)| total);
    let grid = memo_shelf(s, layout, strings, width, "category-grid", counts, || {
        let line = layout.category_line(width, totals.songs);
        let count = items.len();
        let tiles = items
            .into_iter()
            .enumerate()
            .map(|(index, (key, page, total))| {
                let name = page.title(strings);
                layout
                    .category(page, name, total, Place { index, count, line })
                    .key(key)
                    .focusable(true)
                    .press_on_return()
                    .role("button")
                    .label(format!("{name}, {total}"))
                    .on_press(move |s: &mut State, tx: &mut Tx| page.open(s, tx))
            })
            .collect();
        layout.categories(tiles, line)
    });
    el().w_full().px(6.).pb(12.).child(grid)
}

const SELECT_TRACKS: Icon = Icon {
    name: "song-select-tracks",
    view: 24.,
    body: r#"<path d="M3 6l2 2 4-5M12 6h9M3 13l2 2 4-5M12 13h9M5 20h16" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

pub(super) fn with_selection(actions: El, ids: &Arc<[usize]>, l: Layout, t: &Strings) -> El {
    let selection = select_button(ids, l, t);
    row()
        .w_full()
        .gap(8.)
        .center_y()
        .child(el().w(0.).grow(1.).child(actions))
        .child(selection)
}

fn select_tracks(ids: &Arc<[usize]>) -> El {
    let tracks = ids.clone();
    el().key("select-tracks")
        .on_press(move |s: &mut State, tx: &mut Tx| {
            s.pages.select_tracks(&tracks);
            s.show(super::pages::Route::SelectTracks, tx);
        })
}

fn select_button(ids: &Arc<[usize]>, l: Layout, t: &Strings) -> El {
    select_tracks(ids)
        .size(48., 48.)
        .center()
        .radius(24.)
        .role("button")
        .focusable(true)
        .press_on_return()
        .label(t.select_tracks)
        .help(t.select_tracks)
        .hover_fill(l.primary.alpha(0.07))
        .press_fill(l.accent.alpha(0.12))
        .child(icon(&SELECT_TRACKS, 23.).color(l.accent))
}

pub(super) fn collection_actions(
    ids: &Arc<[usize]>,
    layout: Layout,
    strings: &Strings,
    desktop: bool,
    album_width: Option<f32>,
) -> El {
    let play = |shuffle| {
        // All three actions share the same list until the listener starts playback.
        let tracks = ids.clone();
        move |s: &mut State| {
            if s.play_collection(tracks.to_vec(), shuffle) && !desktop {
                s.player.expand();
            }
        }
    };
    let (play_key, shuffle_key) = if album_width.is_some() {
        ("play-album", "shuffle-album")
    } else {
        ("play-artist", "shuffle-artist")
    };
    let actions = layout.collection_actions(
        strings,
        row().key(play_key).on_press(play(false)),
        row().key(shuffle_key).on_press(play(true)),
        album_width.map(|width| width - 56.),
        desktop,
    );
    if desktop || album_width.is_none() {
        actions.child(select_button(ids, layout, strings))
    } else {
        with_selection(actions, ids, layout, strings)
    }
}

fn sort_button(s: &State, layout: Layout, strings: &Strings, compact: bool) -> El {
    let order = s.sort_label(strings);
    let sort = row()
        .key("sort")
        .center()
        .gap(6.0)
        .min_h(48.0)
        .px(10.0)
        .radius(18.0)
        .press_fill(layout.accent.alpha(0.10))
        .role("button")
        .label(format!("{} {order}", strings.sort))
        .focusable(true)
        .press_on_return()
        .help(strings.sort)
        .hover_fill(layout.accent.alpha(0.16))
        .on_press(|s: &mut State| s.settings.choose_order())
        .child(
            icon(
                if s.settings.reverse_sort {
                    &REVERSE_SORT
                } else {
                    &SORT
                },
                20.0,
            )
            .color(layout.accent),
        );
    if compact {
        sort.min_w(48.).radius(24.)
    } else {
        sort.child(label(&order, 14.0 * layout.scale, 600.0, layout.accent))
    }
}

fn pinned(s: &State, layout: Layout, t: &Strings, width: f32) -> El {
    let mut tiles = Vec::new();
    for &page in &s.pages.pinned_collections {
        let name = page.title(t);
        let tile = layout
            .shortcut(name, &[page.cover(s)])
            .key(match page {
                Page::Artist(_) => format!("pinned-artist-{name}"),
                Page::Release(i) => format!("pinned-release-{i}"),
                _ => format!("pinned-{name}"),
            })
            .label(name)
            .on_press(move |s: &mut State, tx: &mut Tx| page.open(s, tx))
            .holds(Target::of(page));
        tiles.push(tile);
    }
    col()
        .w_full()
        .pb(16.)
        .child(section(t.pinned, layout))
        .child(layout.shortcuts(tiles, width).px(6.))
}

pub(super) fn toggle_pin(s: &mut State, page: Page) {
    let pins = &mut s.pages.pinned_collections;
    if let Some(index) = pins.iter().position(|&item| item == page) {
        pins.remove(index);
    } else {
        pins.push(page);
    }
    s.save_settings();
}

pub(super) fn artist_tools(s: &State, l: Layout, t: &Strings) -> El {
    let ids = s.artist_tracks();
    if ids.is_empty() {
        return el().inert();
    }
    let shuffle = l
        .cover_action("shuffle-artist", &super::look::SHUFFLE, t.shuffle)
        .on_press(|s: &mut State| {
            if s.play_collection(s.artist_tracks().to_vec(), true) {
                s.player.expand();
            }
        });
    let tags = l
        .cover_action("collection-tags", &player::LYRICS, t.bulk)
        .on_press(move |s: &mut State, tx: &mut Tx| s.edit_collection_tags(&ids, tx));
    row()
        .gap(4.)
        .child(super::pages::design::button(l, t))
        .child(shuffle)
        .child(tags)
}

pub(super) fn artist_info(s: &State, name: &str, l: Layout, t: &Strings) -> El {
    let ids = s.artist_tracks();
    let count: u64 = ids.iter().map(|&i| u64::from(s.play_counts[i])).sum();
    col()
        .w_full()
        .gap(12.)
        .child(section(name, l))
        .child(l.preference_label(&track_summary(&ids, t), 17., 440., l.primary))
        .child(l.preference_label(&format!("{} · {count}", t.played), 17., 440., l.secondary))
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .child(sort_button(s, l, t, false))
                .child(select_button(&ids, l, t)),
        )
}

fn artist_albums(s: &State, l: Layout, t: &'static Strings, width: f32) -> El {
    if girabrani_library::local_count() > 0 {
        return col()
            .w_full()
            .px(10.)
            .py(8.)
            .child(section(t.albums, l))
            .child(release_tiles(
                s,
                l,
                t,
                width,
                releases(s.artist_tracks().iter().copied())
                    .into_iter()
                    .collect(),
            ));
    }
    let tile = l
        .album_tile(
            s.album_cover(),
            t.various_artists,
            l.collection_tile_width(width).min(150. * l.scale.max(1.)),
        )
        .key("artist-album")
        .on_press(|s: &mut State, tx: &mut Tx| Page::Album.open(s, tx))
        .holds(Target::of(Page::Album));
    col()
        .w_full()
        .px(10.)
        .py(8.)
        .child(section(t.albums, l))
        .child(el().pl(10.).child(tile))
}

pub(super) fn artist_detail(s: &State, l: Layout, t: &'static Strings, width: f32) -> El {
    const INFO: Icon = Icon {
        name: "artist-info",
        view: 24.,
        body: r#"<g fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="9"/><path d="M12 11v6M12 7v2"/></g>"#,
    };
    let queue = s.artist_tracks();
    if queue.is_empty() {
        return section(t.empty, l);
    }
    let page = s.collection;
    let name = page.title(t);
    let pinned = s.pages.pinned_collections.contains(&page);
    let info = l
        .action(el().key("artist-info"), &INFO)
        .role("button")
        .focusable(true)
        .label(t.artist_info)
        .on_press(move |s: &mut State, tx: &mut Tx| {
            s.show(super::pages::Route::ArtistInfo(name), tx)
        });
    let pin = l
        .action(
            el().key("collection-pin"),
            if pinned {
                &player::SAVED
            } else {
                &player::STAR
            },
        )
        .role("button")
        .focusable(true)
        .label(if pinned {
            t.unpin_collection
        } else {
            t.pin_collection
        })
        .on_press(move |s: &mut State| toggle_pin(s, page));
    let play = el()
        .key("play-artist")
        .role("button")
        .focusable(true)
        .label(t.play)
        .size(60., 60.)
        .center()
        .radius(30.)
        .fill(l.accent)
        .child(icon(&super::controls::PLAY, 28.).color(l.media_background()))
        .on_press(|s: &mut State| {
            if s.play_collection(s.artist_tracks().to_vec(), false) {
                s.player.expand();
            }
        });
    let controls = row()
        .w_full()
        .center()
        .gap(20.)
        .py(6.)
        .child(info)
        .child(play)
        .child(pin);
    let first = queue[0];
    let release = l
        .media_row(
            album_key(first).title,
            Some(t.album),
            el().size(76., 76.)
                .radius(12.)
                .pixels(art::large(s.release_cover(first))),
        )
        .key("artist-release")
        .padding(14.)
        .radius(20.)
        .fill(l.primary.alpha(0.06))
        .border(0.75, l.primary.alpha(0.12))
        .on_press(move |s: &mut State, tx: &mut Tx| s.open_album(first, tx))
        .holds(Some(Target::Album(first)));
    let mut ids = queue.to_vec();
    ids.sort_by_key(|&i| std::cmp::Reverse(s.play_counts[i]));
    let body = col()
        .w_full()
        .child(controls)
        .child(el().w_full().px(20.).py(10.).child(release))
        .child(section(t.top_songs, l).px(20.));
    let body = track_rows(s, body, ids.into(), l.height, move |body, s, at, ids| {
        let i = ids[at];
        let tracks = queue.clone();
        let count = s.play_counts[i];
        let album = album_key(i).title;
        let detail = if count > 0 {
            format!("{album} · {count} {}", t.played)
        } else {
            album.to_owned()
        };
        let track = &s.catalog.tracks()[i];
        let tap = l
            .media_row(
                &track.title,
                Some(&detail),
                el().size(48., 48.)
                    .radius(8.)
                    .pixels(art::sleeve(s.cover_id(i))),
            )
            .key(track.key.clone())
            .min_w(0.)
            .grow(1.)
            .on_press(move |s: &mut State| {
                s.select_track(i, Some(tracks.to_vec()));
            })
            .draggable_track(i);
        body.child(
            row()
                .w_full()
                .center_y()
                .px(20.)
                .child(tap)
                .child(super::pages::more(i, l, t)),
        )
        .child(l.divider(82.))
    });
    body.child(artist_albums(s, l, t, width))
}

pub(super) fn collection_meta(ids: &[usize], t: &Strings) -> String {
    duration_label(ids.len(), collection_duration(ids), t)
}

pub(super) fn collection_duration(ids: &[usize]) -> u64 {
    ids.iter().map(|&i| u64::from(duration_ms(i))).sum()
}

pub(super) fn duration_label(count: usize, duration: u64, t: &Strings) -> String {
    if duration < 60_000 {
        return format!("{} · 0:{:02}", song_count(count, t), duration / 1000);
    }
    let minutes = duration / 60_000;
    format!("{} · {minutes} min", song_count(count, t))
}

pub(super) fn watch_banner(scroll: El, secondary: bool, threshold: f32) -> El {
    scroll.on_scroll_offset_state(move |s: &mut State, pos, tx| {
        // The playlist reserves the full dock throughout the gesture. Track
        // the glass backdrop, but don't schedule an invisible fold on every
        // direction change or alter the fold restored on Back.
        if secondary && matches!(s.pages.current(), Some(crate::pages::Route::List(_))) {
            crate::navigation::DockScroll::motion(s, pos, tx);
        } else {
            crate::navigation::DockScroll::track(s, pos, tx);
        }
        let collapsed = pos.offset[1] > threshold;
        let flag = if secondary {
            &mut s.pages.album_scrolled
        } else {
            &mut s.album_scrolled
        };
        if *flag == collapsed {
            tx.live_only();
        } else {
            *flag = collapsed;
        }
    })
}

pub(super) fn compact_header(
    s: &State,
    l: Layout,
    t: &Strings,
    title: &str,
    tracks: Arc<[usize]>,
    width: f32,
) -> El {
    let here = s.player.has_session && tracks.contains(&s.selected);
    let playing = here && s.status.active();
    let (symbol, label) = if playing {
        (&super::controls::PAUSE, t.pause)
    } else {
        (&super::controls::PLAY, t.play)
    };
    row()
        .w(width)
        .h(56.)
        .pl(64.)
        .pr(8.)
        .gap(8.)
        .center_y()
        .fill(l.background)
        .child(
            l.home_label(title, 17., 680., l.primary)
                .truncate()
                .min_w(0.)
                .grow(1.),
        )
        .child(
            // The compact header is opaque, so glass would have nothing to bend.
            Layout { glass: false, ..l }
                .cover_action("collection-transport", symbol, label)
                .disabled(tracks.is_empty())
                .on_press(move |s: &mut State| {
                    if s.player.has_session && tracks.contains(&s.selected) {
                        s.request(s.selected, !s.status.active());
                    } else {
                        s.play_collection(tracks.to_vec(), false);
                    }
                }),
        )
}

/// Only display tags that describe the release as a whole.
pub(super) fn release_meta(s: &State, ids: &[usize], t: &Strings) -> String {
    fn shared<'a>(mut values: impl Iterator<Item = &'a str>) -> Option<&'a str> {
        let value = values.next()?.trim();
        (!value.is_empty() && values.all(|other| other.trim() == value)).then_some(value)
    }
    let genre = shared(ids.iter().map(|&i| {
        girabrani_library::local_track(i)
            .and_then(|file| file.genre.as_deref())
            .unwrap_or_default()
    }));
    let year = shared(ids.iter().map(|&i| s.pages.years[i].as_str()));
    let summary = track_summary(ids, t);
    [genre, year, Some(summary.as_str())]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ")
}

pub(super) fn release_detail(
    s: &State,
    l: Layout,
    t: &'static Strings,
    title: &super::look::Heading,
    credit: &'static str,
    ids: Arc<[usize]>,
    release: Option<usize>,
) -> El {
    let page = match release {
        Some(i) => art::release_tracks(i).first().copied().map(Page::Release),
        None => Some(Page::Album),
    };
    let pin = page.map(|page| {
        let pinned = s.pages.pinned_collections.contains(&page);
        let button = el()
            .key("collection-pin")
            .on_press(move |s: &mut State| toggle_pin(s, page));
        l.release_pin(button, t, pinned)
    });
    let scope = ids.clone();
    let edit = el()
        .key("collection-tags")
        .on_press(move |s: &mut State, tx: &mut Tx| s.edit_collection_tags(&scope, tx));
    let manage = row()
        .center_y()
        .gap(2.)
        .children(pin)
        .child(l.release_action(edit, t.bulk, &super::look::EDIT, false))
        .child(l.release_action(select_tracks(&ids), t.select_tracks, &SELECT_TRACKS, false));
    let play = |key, shuffle| {
        let tracks = ids.clone();
        el().key(key).on_press(move |s: &mut State| {
            if s.play_collection(tracks.to_vec(), shuffle) {
                if release.is_some() {
                    s.pages.clear();
                }
                s.player.expand();
            }
        })
    };
    let (start, mix) = if release.is_some() {
        ("play-list", "shuffle-list")
    } else {
        ("play-album", "shuffle-album")
    };
    let listen = row()
        .center_y()
        .gap(8.)
        .child(l.release_action(play(mix, true), t.shuffle, &super::look::SHUFFLE, false))
        .child(l.release_play(play(start, false), t));
    let controls = row()
        .key("album-actions")
        .w_full()
        .flex_wrap()
        .center_y()
        .justify_between()
        .gap(6.)
        .child(manage)
        .child(listen);
    let gutter = if release.is_some() { 0. } else { 20. };
    let heading = col()
        .w_full()
        .px(gutter)
        .gap(if l.scale > 1.5 { 10. } else { 16. })
        .pb(10.)
        .pt(if s.settings.artwork == ArtworkStyle::Square {
            12.
        } else {
            0.
        })
        .child(l.release_heading(title, credit, &release_meta(s, &ids, t)))
        .child(controls);
    col()
        .w_full()
        .child(heading)
        .child(track_list(s, l, t, ids, Some(credit), gutter))
}

pub(super) fn collection_detail(s: &State, layout: Layout, t: &'static Strings, width: f32) -> El {
    let page = s.collection;
    let ids: Arc<[usize]>;
    let albums;
    let (kind, subtitle) = if matches!(page, Page::Artist(_)) {
        ids = s.artist_tracks();
        let count = releases(ids.iter().copied()).len();
        albums = format!(
            "{count} {}",
            if count == 1 { t.album } else { t.albums }.to_lowercase()
        );
        (t.artist, Some(albums.as_str()))
    } else if let Page::AlbumArtist(name) = page {
        ids = s
            .library_ids()
            .filter(|&i| album_artist(s, i) == name)
            .collect();
        (t.album_artists, None)
    } else {
        ids = s.library_ids().collect();
        (t.album, Some(t.various_artists))
    };
    if ids.is_empty() {
        return section(t.empty, layout);
    }
    let title = super::pages::design::page_heading(s, page.title(t));
    if page == Page::Album {
        return release_detail(s, layout, t, &title, t.various_artists, ids, None);
    }
    let meta = collection_meta(&ids, t);
    let pin = layout
        .collection_pin(t, s.pages.pinned_collections.contains(&page))
        .on_press(move |s: &mut State| toggle_pin(s, page));
    let actions = collection_actions(&ids, layout, t, false, Some(width));
    let scope = ids.clone();
    let tags = layout
        .bulk_action(t)
        .on_press(move |s: &mut State, tx: &mut Tx| s.edit_collection_tags(&scope, tx));
    let heading = col()
        .w_full()
        .px(20.)
        .pb(9.)
        .child(layout.album_heading(kind, &title, subtitle, &meta, row().child(tags).child(pin)))
        .child(actions.pt(14.).pb(8.));
    let mut body = col().w_full().child(heading);
    if matches!(page, Page::Artist(_)) {
        body = body
            .child(artist_albums(s, layout, t, width))
            .child(section(t.tracks, layout).px(20.));
    }
    body.child(track_list(s, layout, t, ids, None, 20.))
}

// Keep small groups inline. Long lists share their playback order and let the
// enclosing scroll view mount only the visible rows plus a small overscan.
pub(super) fn track_rows(
    s: &State,
    group: El,
    ids: Arc<[usize]>,
    height: f32,
    append: impl Fn(El, &State, usize, &Arc<[usize]>) -> El + 'static,
) -> El {
    let keys = ids.clone();
    track_rows_versioned(
        s,
        group,
        ids.len(),
        height,
        s.track_keys(&ids),
        move |at| keys[at],
        move |rows, s, at, _| append(rows, s, at, &ids),
    )
}

pub(super) fn track_rows_versioned(
    s: &State,
    group: El,
    count: usize,
    height: f32,
    version: impl std::hash::Hash,
    id: impl Fn(usize) -> usize + Clone + 'static,
    append: impl Fn(El, &State, usize, usize) -> El + 'static,
) -> El {
    if count <= 24 {
        return (0..count).fold(group, |rows, at| append(rows, s, at, id(at)));
    }
    let key = id.clone();
    group.child(
        col()
            .key("track-rows")
            .w_full()
            .growth(rune::GrowthSpec::default())
            .virtual_rows_version(version)
            .virtual_rows_key_with(
                count,
                height,
                move |_: &State, at, emit| crate::row_key(format_args!("item-{}", key(at)), emit),
                move |s: &State, at| append(col().w_full(), s, at, id(at)),
            )
            .virtual_overscan(0.5, 0.25),
    )
}

fn track_button(s: &State, i: usize, ids: &Arc<[usize]>) -> El {
    let track = &s.catalog.tracks()[i];
    let tracks = ids.clone();
    row()
        .key(if s.pages.current().is_some() {
            format!("detail-{i}")
        } else {
            track.key.clone()
        })
        .role("button")
        .focusable(true)
        .label(format!("{}, {}", track.title, s.track_credit(i)))
        .press_on_return()
        .on_press(move |s: &mut State| s.select_track(i, Some(tracks.to_vec())))
        .draggable_track(i)
}

pub(super) fn playlist_rows(
    s: &State,
    l: Layout,
    t: &Strings,
    ids: Arc<[usize]>,
    width: f32,
) -> El {
    let more = t.more;
    let height = 56. * l.scale.max(1.);
    // The press handler captures the whole order. An edit elsewhere in the
    // playlist must also refresh rows that still show the same track.
    let order = s.track_keys(&ids);
    let appearance = (
        l.style as u8,
        l.primary,
        l.secondary,
        l.accent,
        l.scale.to_bits(),
        l.custom_font,
        width.to_bits(),
        more,
    );
    track_rows(s, l.song_group(), ids, height, move |songs, s, at, ids| {
        let i = ids[at];
        let selected = s.player.has_session && i == s.selected;
        let cover = s.cover_id(i);
        let image = std::ptr::from_ref(art::sleeve(cover));
        let status = selected.then_some(s.status as u8);
        let version = (&order, i, status, image, appearance, s.catalog.revision());
        songs.child(rune::memo(format!("playlist-row-{at}"), version, || {
            let ink = if selected { l.accent } else { l.primary };
            let title = l
                .home_label(&s.catalog.tracks()[i].title, 16., 600., ink)
                .truncate();
            let caption = col()
                .min_w(0.)
                .grow(1.)
                .gap(2.)
                .child(l.marked_title(title, selected.then_some(s.status)))
                .child(
                    l.home_label(&s.track_credit(i), 14., 440., l.secondary)
                        .truncate(),
                );
            let song = track_button(s, i, ids)
                .a11y_selected(selected)
                .grow(1.)
                .min_w(0.)
                .min_h(height)
                .center_y()
                .gap(10.)
                .pl(8.)
                .press_fill(l.primary.alpha(0.10))
                .child(l.heard_record(cover, 40.))
                .child(caption)
                .children((width >= 270. * l.scale).then(|| {
                    l.home_label(&player::time(duration_ms(i) / 1000), 13., 480., l.secondary)
                        .shrink_by(0.)
                }));
            l.song_line(row().w_full().center_y(), selected)
                .child(song)
                .child(super::pages::more_button(i, l, more))
        }))
    })
}

pub(super) fn track_number(index: usize, position: usize) -> usize {
    girabrani_library::local_track(index)
        .and_then(|file| file.number)
        .filter(|&n| n > 0)
        .map_or(position + 1, |n| n as usize)
}

pub(super) fn track_list(
    s: &State,
    layout: Layout,
    t: &Strings,
    ids: Arc<[usize]>,
    album_credit: Option<&'static str>,
    inset: f32,
) -> El {
    let more = t.more;
    track_rows(
        s,
        layout.song_group(),
        ids,
        layout.height,
        move |songs, s, position, ids| {
            let i = ids[position];
            let tap = track_button(s, i, ids);
            let album = album_credit.map(|credit| (track_number(i, position), ids.len(), credit));
            let song = layout.collection_row(tap, s, i, album);
            let line = row()
                .w_full()
                .px(inset)
                .pl(if album.is_some() {
                    inset
                } else {
                    inset.max(8.)
                })
                .center_y()
                .child(song)
                .child(super::pages::more_button(i, layout, more));
            let selected = s.player.has_session && i == s.selected;
            let line = if album.is_some() && layout.style == crate::Style::Liquid {
                line.a11y_selected(selected)
                    .hover_fill(layout.primary.alpha(0.06))
            } else {
                layout.song_line(line, selected)
            };
            layout.append_collection_row(songs, position, line, album.is_none())
        },
    )
}

pub(super) fn content(
    s: &State,
    layout: Layout,
    strings: &'static Strings,
    width: f32,
    desktop: bool,
    cx: &rune::Cx<State>,
) -> El {
    let video = || {
        if s.pages.current().is_none() {
            super::pages::motion::layer(s, cx)
        } else {
            el().absolute(0., 0.).inert()
        }
    };
    let searching = s.tab == Tab::Search;
    let query = if searching {
        &s.search_query.text
    } else {
        &s.query.text
    };
    let mut rows = col().w_full();
    let mut desktop_tracks = None;
    if !searching && query.trim().is_empty() && !s.favorites_only {
        match s.collection {
            Page::Overview => {
                rows = rows.children(library_shelf(s, layout, strings, width));
                if !s.pages.pinned_collections.is_empty() {
                    rows = rows.child(pinned(s, layout, strings, width));
                }
                rows = rows.child(categories(s, layout, strings, width).key("library-categories"));
                #[cfg(any(target_os = "android", target_os = "ios", target_env = "ohos"))]
                {
                    rows = rows.child(super::pages::imports::link(layout, strings));
                }
                #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
                if !desktop {
                    rows = rows.child(super::pages::music::link(
                        layout,
                        strings,
                        crate::desktop::Columns::Single,
                        None,
                    ));
                }
                if !desktop && !s.catalog.tracks().is_empty() && s.library_ids().next().is_none() {
                    rows = rows.child(filtered_library(layout, strings));
                }
                rows = rows
                    .child(super::pages::shortcuts(s, layout, strings, width).key("library-tools"));
                if !desktop || s.catalog.tracks().is_empty() {
                    return rows;
                }
                desktop_tracks = Some(s.matching_rows(query));
            }
            Page::Albums if s.library_ids().next().is_some() => {
                return albums(s, layout, strings, width);
            }
            Page::Artists if s.library_ids().next().is_some() => {
                return track_rows(
                    s,
                    rows.px(10.),
                    s.artist_rows(),
                    layout.height,
                    move |rows, s, at, ids| {
                        let index = ids[at];
                        let name = s.catalog.artist(index);
                        let avatar = el()
                            .size(48., 48.)
                            .radius(24.)
                            .pixels(art::portrait(s.catalog.artist_index(index)));
                        let item = layout
                            .media_row(strings.artist_name(name), None, avatar)
                            .key(format!("credit-{name}"))
                            .on_press(move |s: &mut State, tx: &mut Tx| {
                                Page::Artist(name).open(s, tx)
                            })
                            .holds(Some(Target::Artist(name)));
                        rows.child(item).child(layout.divider(62.))
                    },
                );
            }
            _ => {}
        }
    }
    let mut matches = desktop_tracks.unwrap_or_else(|| s.matching_rows(query));
    if searching {
        let (results, show_songs) =
            super::search::groups(s, layout, strings, !matches.is_empty(), width);
        if !show_songs {
            return results;
        }
        rows = results;
    }
    let favorite = !searching && (s.favorites_only || s.collection == Page::Favorites);
    if favorite {
        matches = matches
            .iter()
            .copied()
            .filter(|&i| s.favorites[i])
            .collect();
    }
    if !desktop
        && !searching
        && query.is_empty()
        && !s.favorites_only
        && matches!(s.collection, Page::Favorites | Page::Songs)
        && !matches.is_empty()
    {
        let actions = collection_actions(&matches, layout, strings, false, Some(width - 80.));
        let toolbar = row()
            .w_full()
            .gap(8.)
            .center_y()
            .px(4.)
            .py(8.)
            .child(el().w(0.).grow(1.).child(actions))
            .child(sort_button(s, layout, strings, true));
        return rows
            .px(6.)
            .child(toolbar)
            .child(track_list(s, layout, strings, matches, None, 0.));
    }
    if !searching && let Page::Artist(name) = s.collection {
        matches = matches
            .iter()
            .copied()
            .filter(|&i| s.catalog.artist(i) == name)
            .collect();
        if s.settings.artist_page == ArtistPage::Spotlight
            && (!query.trim().is_empty() || matches.is_empty())
        {
            rows = rows.child(section(name, layout).key("artist-heading"));
        }
    }
    let album = !searching && s.collection == Page::Album;
    if !searching
        && let Page::Artist(name) = s.collection
        && query.trim().is_empty()
        && let Some(&first) = matches.first()
    {
        let title = album_key(first).title;
        let cover = |style| {
            layout.collection_art(
                s.release_cover(first),
                style,
                width,
                10.,
                layout.media_background(),
                video(),
            )
        };
        let link = row()
            .key("artist-album")
            .role("button")
            .focusable(true)
            .label(title)
            .press_fill(layout.accent.alpha(0.12))
            .on_press(move |s: &mut State, tx: &mut Tx| s.open_album(first, tx))
            .holds(Some(Target::Album(first)));
        let actions = collection_actions(&matches, layout, strings, desktop, None);
        let header = match s.settings.artist_page {
            ArtistPage::Spotlight => {
                let credit = s.catalog.artist_index(first);
                let release = layout.album_suggestion(
                    link,
                    title,
                    strings.album,
                    art::sleeve(s.release_cover(first)),
                    width,
                );
                layout
                    .spotlight(
                        credit,
                        &super::pages::design::page_heading(s, name),
                        actions,
                        width,
                        video(),
                    )
                    .child(release)
            }
            style => {
                let art = if style == ArtistPage::Full {
                    ArtworkStyle::FullBleed
                } else {
                    ArtworkStyle::Square
                };
                let heading = super::pages::design::page_heading(s, name);
                let mut header = col().w_full().child(cover(art));
                // The toolbar already shows a plain name.
                if heading.is_custom() {
                    let font = layout.home_font(TextStyle::new(34. * layout.scale, 730.));
                    header = header.child(
                        layout
                            .masthead(&heading, font)
                            .key("artist-title")
                            .px(12.)
                            .py(8.),
                    );
                }
                header.child(actions.self_center()).child(
                    link.w_full()
                        .px(12.)
                        .min_h(48.)
                        .gap(10.)
                        .center_y()
                        .child(
                            layout
                                .preference_label(title, 18., 610., layout.primary)
                                .grow(1.)
                                .min_w(0.),
                        )
                        .child(icon(&CHEVRON, 16.).color(layout.secondary)),
                )
            }
        };
        rows = rows.child(header.key("artist-header").child(
            super::pages::design::button(layout, strings).pin(None, Some(4.), Some(4.), None),
        ));
    }
    if matches.is_empty() {
        if s.library_ids().next().is_none() {
            return rows.child(filtered_library(layout, strings));
        }
        if searching {
            return rows.child(layout.empty_state(
                &super::navigation::SEARCH,
                strings.empty,
                strings.search_hint,
            ));
        }
        if favorite && !s.favorites.contains(&true) {
            return rows.child(layout.empty_state(
                &player::HEART,
                strings.favorites,
                strings.no_favorites,
            ));
        }
        if album {
            rows = rows.child(section(ALBUM_TITLE, layout));
        }
        return rows.child(
            text(strings.empty)
                .px(12.0)
                .py(20.0)
                .font(TextStyle::new(16.0 * layout.scale, 500.0))
                .color(layout.secondary)
                .wrap_anywhere(),
        );
    }
    let narrow = width < 248. * layout.scale;
    let play_results = searching && !matches.is_empty() && !query.trim().is_empty();
    let compact_sort = if play_results {
        width < 144. + 280. * layout.scale
            || s.order == Sort::FileName
            || s.settings.secondary_sort.is_some()
    } else {
        narrow && !searching && matches!(s.collection, Page::Artist(_) | Page::Album)
    };
    let sort = || sort_button(s, layout, strings, compact_sort);
    if album {
        let subtitle = release_meta(s, &matches, strings);
        let header = if query.is_empty() {
            let actions = collection_actions(&matches, layout, strings, desktop, Some(width));
            layout.desktop_album(
                s.album_cover(),
                strings,
                (&subtitle, width),
                actions,
                sort(),
                (video(), &super::pages::design::page_heading(s, ALBUM_TITLE)),
            )
        } else {
            layout
                .collection_heading(ALBUM_TITLE, &subtitle, sort(), width < 375. * layout.scale)
                .pl(10.)
                .pb(14.)
        };
        rows = rows.child(header);
        if desktop {
            let tracks =
                super::pages::desktop_table(s, layout, strings, matches, width - 40., None);
            return rows.child(tracks.key("song-group").px(10.));
        }
    } else {
        let summary =
            if (narrow && !compact_sort) || (play_results && width < 200. + 156. * layout.scale) {
                col()
            } else {
                row().center_y().justify_between()
            };
        let actions = if play_results {
            row()
                .center_y()
                .child(super::search::playback(&matches, layout, strings))
                .child(sort())
        } else {
            sort()
        };
        let heading = if play_results {
            row()
                .center_y()
                .px(10.)
                .py(6.)
                .gap(5.)
                .child(layout.home_label(strings.tracks, 18., 610., layout.primary))
                .child(layout.home_label(
                    &format!("· {}", matches.len()),
                    14.,
                    460.,
                    layout.secondary,
                ))
        } else {
            section(&format!("{} · {}", strings.tracks, matches.len()), layout)
        };
        rows = rows.child(
            summary
                .key("track-summary")
                .w_full()
                .child(heading)
                .child(actions),
        );
    }
    let layout = if desktop {
        Layout {
            height: (layout.height - 8.).max(60.),
            ..layout
        }
    } else {
        layout
    };
    let songs = track_rows(
        s,
        layout.song_group(),
        matches,
        layout.height,
        move |songs, s, position, ids| {
            let index = ids[position];
            let track = &s.catalog.tracks()[index];
            let saved = s.favorites[index];
            let heart = player::favorite(
                &format!("save-{index}"),
                if saved {
                    strings.unfavorite
                } else {
                    strings.favorite
                },
                saved,
                layout,
            )
            .label(format!(
                "{} · {}",
                if saved {
                    strings.unfavorite
                } else {
                    strings.favorite
                },
                track.title
            ))
            .on_press(move |s: &mut State| s.toggle_favorite(index));
            let mut line = row().w_full().center_y().child(
                el().key("track-details")
                    .min_w(0.0)
                    .grow(1.0)
                    .child(track_row(s, index, layout).key(track.key.clone())),
            );
            if width >= 370.0 * layout.scale {
                let value = if s.order == Sort::Rating {
                    format!("{}/5", s.ratings[index])
                } else {
                    player::time(duration_ms(index) / 1000)
                };
                line = line.child(
                    label(&value, 13.0 * layout.scale, 500.0, layout.secondary)
                        .key("track-value")
                        .pl(8.0),
                );
            }
            let more = super::pages::more(index, layout, strings);
            let line = if width < 200. * layout.scale {
                line.child(col().key("track-actions").child(heart).child(more))
            } else {
                line.child(heart).child(more)
            };
            let line = layout.song_line(line, s.player.has_session && index == s.selected);
            layout.append_song(songs, position, line.key(format!("result-{index}")))
        },
    );
    rows.child(songs.key("song-group"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Style,
        look::ACTION_TARGET,
        tests::{album_runtime, tap},
    };

    #[test]
    fn album_actions_fit_a_small_phone_with_large_text() {
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            let mut rt = album_runtime(320., 690., 1.4);
            rt.update(move |s, _| {
                s.style = style;
                s.tab = Tab::Library;
                s.collection = Page::Album;
                s.query = rune::TextEdit::default();
            });
            rt.frame(0.016);
            let mut right = 0.;
            for key in [
                "collection-pin",
                "collection-tags",
                "select-tracks",
                "shuffle-album",
                "play-album",
            ] {
                let [x, y, w, h] = rt.presented(key).unwrap().0;
                assert!(
                    x >= right && x + w <= 320. && y + h <= 690.,
                    "{style:?}: {key}"
                );
                assert!(w >= 44. && h >= 44.);
                right = x + w;
            }
            tap(&mut rt, "collection-pin");
            assert!(rt.state.pages.pinned_collections.contains(&Page::Album));
            rt.set_system_text_scale(2.);
            rt.frame(0.016);
            let [_, y, _, h] = rt.presented("play-album").unwrap().0;
            let mini = rt.presented("mini-art").unwrap().0[1];
            assert!(
                y + h + 20. <= mini,
                "{style:?}, play ends at {}, mini at {mini}",
                y + h
            );
            tap(&mut rt, "select-tracks");
            assert_eq!(
                rt.state.pages.current(),
                Some(crate::pages::Route::SelectTracks)
            );
        }
    }

    #[test]
    fn album_summary_only_adds_shared_tags_and_uses_exact_duration() {
        let mut s = State::default();
        let t = &crate::strings::IT;
        s.pages.years[1] = "2024".into();
        assert_eq!(release_meta(&s, &[1, 2], t), "2 brani · 0:35");
        s.pages.years[2] = "2024".into();
        assert_eq!(release_meta(&s, &[1, 2], t), "2024 · 2 brani · 0:35");
        assert_eq!(track_number(6, 1), 2);
    }

    #[test]
    fn desktop_album_controls_follow_the_visible_song_when_filtered() {
        let mut rt = album_runtime(1440., 900., 1.);
        rt.update(|s, _| {
            s.tab = Tab::Library;
            s.collection = Page::Album;
            s.query = rune::TextEdit::default();
        });
        rt.frame(0.016);
        assert!(rt.find("collection-columns").is_some());
        assert!(rt.find("play-album").is_some());
        let saved = rt.state.favorites[1];
        tap(&mut rt, "save-1");
        assert_ne!(rt.state.favorites[1], saved);
        rt.update(|s, _| s.query = rune::TextEdit::new("Blue Hour"));
        rt.frame(0.016);
        assert!(rt.find("result-0").is_none());
        assert!(rt.find("result-1").is_some());
        tap(&mut rt, "save-1");
        assert_eq!(rt.state.favorites[1], saved);
        rt.update(|s, _| s.query = rune::TextEdit::default());
        rt.set_viewport((440., 956.), 1.);
        rt.frame(0.016);
        assert!(rt.find("collection-columns").is_none());
        assert_eq!(rt.state.collection, Page::Album);
    }

    #[test]
    fn material_highlight_follows_the_playing_track() {
        for width in [390., 1440.] {
            let mut rt = album_runtime(width, 1080., 1.);
            rt.update(|s, tx| {
                tx.instant();
                s.style = Style::Material;
                s.tab = Tab::Search;
                s.search_query = rune::TextEdit::new("Luce");
            });
            for current in [0, 2] {
                rt.update(move |s, tx| {
                    tx.instant();
                    s.sync_playback(current, girabrani_platform::Status::Paused, 8500);
                });
                rt.frame(0.016);
                let elements = rt.elements();
                for (id, key) in [(0, "result-0"), (2, "result-2")] {
                    let row = elements
                        .iter()
                        .find(|e| e.key.as_deref() == Some(key))
                        .unwrap();
                    assert_eq!(row.fill.a > 0., current == id, "{width}: {key}");
                }
            }
        }
    }

    #[test]
    fn album_cover_uses_one_column_and_list_mode_still_uses_the_row() {
        for (width, scale, max_side) in [
            (440., 1., 193.),
            (390., 2., 350.),
            (1360., 1., 212.),
            (1920., 1., 212.),
        ] {
            let mut rt = album_runtime(width, 956., scale);
            rt.update(|s, tx| {
                tx.instant();
                s.tab = Tab::Library;
                s.collection = Page::Albums;
                s.query = rune::TextEdit::default();
            });
            rt.frame(0.016);
            let side = rt.presented("album").unwrap().0[2];
            assert!(side <= max_side, "{width}: {side}");
            if width < 600. {
                assert_eq!(side, max_side);
            }
            tap(&mut rt, "album-list");
            assert!(rt.state.settings.album_list);
            let row = rt.presented("album-layout").unwrap().0[2];
            assert_eq!(rt.presented("album").unwrap().0[2], row, "{width}");
            tap(&mut rt, "album-grid");
            assert_eq!(rt.presented("album").unwrap().0[2], side);
        }
    }

    #[test]
    fn shelf_filters_keep_their_hit_boxes_and_category_counts_follow_edits() {
        for style in [Style::Material, Style::Miuix] {
            for (width, scale) in [(440., 1.), (390., 2.)] {
                let mut rt = album_runtime(width, 956., scale);
                rt.update(move |s, tx| {
                    tx.instant();
                    s.style = style;
                    s.settings.language = 1;
                    s.tab = Tab::Library;
                    s.query = rune::TextEdit::default();
                });
                rt.frame(0.016);
                let keys = ["library-shelf-0", "library-shelf-1", "library-shelf-2"];
                let before = keys.map(|key| rt.presented(key).unwrap().0);
                for [x, _, w, h] in before {
                    assert!(x >= 0. && x + w <= width && w >= ACTION_TARGET && h >= ACTION_TARGET);
                }
                let gap = if style == Style::Material { 2. } else { 4. };
                for pair in before.windows(2) {
                    assert!((pair[1][0] - pair[0][0] - pair[0][2] - gap).abs() < 0.1);
                }
                tap(&mut rt, "library-shelf-2");
                assert_eq!(rt.state.pages.shelf, Shelf::Artists);
                assert_eq!(before, keys.map(|key| rt.presented(key).unwrap().0));
                rt.update(|s, tx| {
                    s.favorites[0] = true;
                    tx.scroll_center_in("viewport", "saved");
                });
                rt.frame(0.016);
                let tree = rt.accessibility_tree();
                let (_, saved) = tree
                    .nodes
                    .iter()
                    .find(|(_, n)| n.author_id() == Some("saved"))
                    .unwrap();
                assert_eq!(saved.label(), Some("Preferiti, 1"));
            }
        }
    }

    #[test]
    fn liquid_shortcuts_and_filters_keep_distinct_touch_targets_at_large_scale() {
        for (width, height, scale, columns) in [
            (440., 956., 1., 4),
            (1360., 820., 1., 4),
            (390., 844., 2., 2),
        ] {
            let mut rt = album_runtime(width, height, scale);
            rt.update(|s, tx| {
                tx.instant();
                s.style = Style::Liquid;
                s.settings.language = 1;
                s.tab = Tab::Library;
                s.query = rune::TextEdit::default();
            });
            rt.frame(0.016);
            let bounds = |key| {
                let rect = rt
                    .presented(key)
                    .unwrap_or_else(|| panic!("missing {key}"))
                    .0;
                let [x, _, w, h] = rect;
                assert!(
                    x >= 0. && x + w <= width && w >= ACTION_TARGET && h >= ACTION_TARGET,
                    "{key}: {rect:?}"
                );
                rect
            };
            let tabs = ["library-shelf-0", "library-shelf-1", "library-shelf-2"].map(bounds);
            assert!(
                tabs.windows(2)
                    .all(|pair| pair[0][0] + pair[0][2] <= pair[1][0])
            );
            let shortcuts = ["artists", "albums", "songs", "saved"].map(bounds);
            for row in shortcuts.chunks(columns) {
                assert!(
                    row.windows(2)
                        .all(|pair| pair[0][1] == pair[1][1]
                            && pair[0][0] + pair[0][2] <= pair[1][0])
                );
            }
            if columns == 2 {
                assert!(shortcuts[0][1] + shortcuts[0][3] <= shortcuts[2][1]);
            }
            if width == 440. {
                let add = bounds("open-music");
                let lists = bounds("shortcut-Lists");
                assert!(shortcuts[3][1] + shortcuts[3][3] <= add[1]);
                assert!(add[1] + add[3] <= lists[1]);
                assert!(lists[1] + lists[3] <= bounds("dock")[1]);
            }
        }
    }
}

use super::{
    Layout, State, Style, art, label,
    look::Place,
    navigation::{Tab, section},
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
    let columns = if s.settings.album_list {
        1
    } else {
        (((width - 22.) / (150. * l.scale)).floor() as usize).clamp(1, 5)
    };
    let side = ((width - 26.) / columns as f32 - 14.).max(48.);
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
    let first: Arc<[usize]> = albums.iter().map(|(_, tracks)| tracks[0]).collect();
    let version = (first.clone(), columns);
    col()
        .key("release-rows")
        .w_full()
        .growth(rune::GrowthSpec::default())
        .virtual_rows_version(version)
        .virtual_rows(
            lines,
            height + gap,
            move |_: &State, at| format!("releases-{}", first[at * columns]).into(),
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
    let seconds = ids.iter().map(|&i| u64::from(duration_ms(i))).sum::<u64>() / 1000;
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
const SORT: Icon = Icon {
    name: "song-sort",
    view: 24.0,
    body: r#"<path d="M4 6h16M4 12h11M4 18h6" stroke="currentColor" stroke-width="2" stroke-linecap="round" fill="none"/>"#,
};
const REVERSE_SORT: Icon = Icon {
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
    let mut toggle = row()
        .w_full()
        .gap(4.)
        .padding(4.)
        .radius(18.)
        .fill(l.primary.alpha(0.09));
    for (index, name) in t.album_layout.iter().enumerate() {
        let list = index == 1;
        let selected = list == s.settings.album_list;
        let mut button = el()
            .key(if list { "album-list" } else { "album-grid" })
            .role("radio")
            .focusable(true)
            .label(*name)
            .checked(selected)
            .min_h(48.)
            .min_w(0.)
            .flex_basis(0.)
            .grow(1.)
            .center()
            .radius(14.)
            .on_press(move |s: &mut State| {
                s.settings.album_list = list;
                s.save_settings();
            });
        if selected {
            button = button.fill(l.surface());
        }
        toggle = toggle.child(
            button.child(
                l.preference_label(name, 15., 560., l.primary)
                    .align(rune::Align::Center),
            ),
        );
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
    let size = super::look::Crate::new(l, width - 12., l.wide_home(width));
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
    let crate_of = l.records(
        "library-covers",
        records,
        front,
        &sleeve(front),
        move |s, at| s.pages.shelf_pulled = order.get(at).copied(),
    );
    let choices = [
        (Shelf::Songs, t.tracks),
        (Shelf::Albums, t.albums),
        (Shelf::Artists, t.artists),
    ];
    let count = choices.len();
    let choices = choices
        .into_iter()
        .enumerate()
        .map(|(n, (value, name))| {
            l.segment("library-shelf", name, [n, count], shelf == value)
                .key(format!("library-shelf-{n}"))
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    s.pages.shelf = value;
                    s.pages.shelf_pulled = None;
                    tx.scroll_to_instant("library-covers", 0., 0.);
                })
        })
        .collect();
    let content = col()
        .w_full()
        .child(row().child(l.segments(choices).role("radiogroup")))
        .child(crate_of);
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
        ("artists", Page::Artists, totals.artists, &ARTIST, 0xa484ff),
        ("albums", Page::Albums, totals.albums, &ALBUM, 0x62a6ff),
        ("songs", Page::Songs, totals.songs, &NOTE, 0x42cead),
        (
            "saved",
            Page::Favorites,
            totals.favorites,
            &player::HEART,
            0xff708c,
        ),
    ];
    let line = layout.category_line(width);
    let count = items.len();
    let mut tiles: Vec<_> = items
        .into_iter()
        .enumerate()
        .map(|(index, (key, page, total, symbol, color))| {
            let name = page.title(strings);
            layout
                .category(symbol, name, total, color, Place { index, count, line })
                .key(key)
                .focusable(true)
                .role("button")
                .label(format!("{name}, {total}"))
                .on_press(move |s: &mut State, tx: &mut Tx| page.open(s, tx))
        })
        .collect();
    if line == 1 && !s.settings.hide_lists {
        // The list starts with playlists. Their shelf sits below the covers.
        let place = Place {
            index: 0,
            count: 1,
            line,
        };
        let total = s.pages.lists.len();
        let name = strings.playlists;
        tiles.insert(
            0,
            layout
                .category(&player::LIST, name, total, 0x6f8cff, place)
                .key("library-playlists")
                .focusable(true)
                .role("button")
                .label(format!("{name}, {total}"))
                .on_press(|s: &mut State, tx: &mut Tx| {
                    s.show(super::pages::Route::Lists, tx);
                }),
        );
    }
    el().w_full()
        .px(6.)
        .pb(if line == 1 && layout.style == Style::Liquid {
            0.
        } else {
            16.
        })
        .child(layout.categories(tiles, line))
}

const SELECT_TRACKS: Icon = Icon {
    name: "song-select-tracks",
    view: 24.,
    body: r#"<path d="M3 6l2 2 4-5M12 6h9M3 13l2 2 4-5M12 13h9M5 20h16" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

pub(super) fn with_selection(actions: El, ids: &[usize], l: Layout, t: &Strings) -> El {
    let selection = select_button(ids, l, t);
    row()
        .w_full()
        .gap(8.)
        .center_y()
        .child(el().w(0.).grow(1.).child(actions))
        .child(selection)
}

fn select_button(ids: &[usize], l: Layout, t: &Strings) -> El {
    let tracks = ids.to_vec();
    el().key("select-tracks")
        .size(48., 48.)
        .center()
        .radius(24.)
        .role("button")
        .focusable(true)
        .label(t.select_tracks)
        .press_fill(l.accent.alpha(0.12))
        .child(icon(&SELECT_TRACKS, 23.).color(l.accent))
        .on_press(move |s: &mut State, tx: &mut Tx| {
            s.pages.select_tracks(&tracks);
            s.show(super::pages::Route::SelectTracks, tx);
        })
}

pub(super) fn collection_actions(
    ids: &[usize],
    layout: Layout,
    strings: &Strings,
    desktop: bool,
    album_width: Option<f32>,
) -> El {
    let play = |shuffle| {
        let tracks = ids.to_vec();
        move |s: &mut State| {
            if s.play_collection(tracks.clone(), shuffle) && !desktop {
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
        sort.min_w(48.).fill(layout.accent.alpha(0.12))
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
            .holds(Some(Target::Track(i)));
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
    let duration = ids.iter().map(|&i| u64::from(duration_ms(i))).sum::<u64>();
    if duration < 60_000 {
        return format!("{} · 0:{:02}", song_count(ids.len(), t), duration / 1000);
    }
    let minutes = duration / 60_000;
    format!("{} · {minutes} min", song_count(ids.len(), t))
}

pub(super) fn watch_banner(scroll: El, secondary: bool, threshold: f32) -> El {
    scroll.on_scroll_offset_state(move |s: &mut State, pos, tx| {
        crate::navigation::DockScroll::track(s, pos, tx);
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
    tracks: Vec<usize>,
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
                        s.play_collection(tracks.clone(), false);
                    }
                }),
        )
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
        .child(layout.album_heading(
            kind,
            &super::pages::design::page_heading(s, page.title(t)),
            subtitle,
            &meta,
            row().child(tags).child(pin),
        ))
        .child(actions.pt(14.).pb(8.));
    let mut body = col().w_full().child(heading);
    if matches!(page, Page::Artist(_)) {
        body = body
            .child(artist_albums(s, layout, t, width))
            .child(section(t.tracks, layout).px(20.));
    }
    body.child(track_list(s, layout, t, ids, page == Page::Album, 20.))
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
    track_rows_versioned(s, group, ids.clone(), height, ids, append)
}

pub(super) fn track_rows_versioned(
    s: &State,
    group: El,
    ids: Arc<[usize]>,
    height: f32,
    version: impl std::hash::Hash,
    append: impl Fn(El, &State, usize, &Arc<[usize]>) -> El + 'static,
) -> El {
    if ids.len() <= 24 {
        return (0..ids.len()).fold(group, |rows, at| append(rows, s, at, &ids));
    }
    let keys = ids.clone();
    group.child(
        col()
            .key("track-rows")
            .w_full()
            .growth(rune::GrowthSpec::default())
            .virtual_rows_version(version)
            .virtual_rows(
                ids.len(),
                height,
                move |_: &State, at| format!("item-{}", keys[at]).into(),
                move |s: &State, at| append(col().w_full(), s, at, &ids),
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
        .on_press(move |s: &mut State| s.select_track(i, Some(tracks.to_vec())))
        .holds(Some(Target::Track(i)))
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
    track_rows(s, l.song_group(), ids, height, move |songs, s, at, ids| {
        let i = ids[at];
        let selected = s.player.has_session && i == s.selected;
        let ink = if selected { l.accent } else { l.primary };
        let caption = col()
            .min_w(0.)
            .grow(1.)
            .gap(2.)
            .child(
                l.home_label(&s.catalog.tracks()[i].title, 16., 600., ink)
                    .truncate(),
            )
            .child(
                l.home_label(&s.track_credit(i), 14., 440., l.secondary)
                    .truncate(),
            );
        let song = track_button(s, i, ids)
            .press_on_return()
            .a11y_selected(selected)
            .grow(1.)
            .min_w(0.)
            .min_h(height)
            .center_y()
            .gap(10.)
            .pl(8.)
            .press_fill(l.primary.alpha(0.10))
            .child(l.heard_record(s.cover_id(i), 40.))
            .child(caption)
            .children((width >= 270. * l.scale).then(|| {
                l.home_label(&player::time(duration_ms(i) / 1000), 13., 480., l.secondary)
                    .shrink_by(0.)
            }));
        songs.child(
            row()
                .w_full()
                .center_y()
                .radius(10.)
                .fill(l.playlist_row_color(at, selected))
                .child(song)
                .child(super::pages::more_button(i, l, more)),
        )
    })
}

pub(super) fn track_list(
    s: &State,
    layout: Layout,
    t: &Strings,
    ids: Arc<[usize]>,
    numbered: bool,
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
            let cover = (!numbered).then(|| s.cover_id(i));
            let song = layout.collection_row(tap, s, i, cover);
            let line = row()
                .w_full()
                .px(inset)
                .center_y()
                .child(song)
                .child(super::pages::more_button(i, layout, more));
            let line = if s.player.has_session && i == s.selected {
                line.radius(16.)
                    .fill(layout.accent.alpha(0.14))
                    .a11y_selected(true)
            } else {
                line
            };
            layout.append_collection_row(songs, position, line, cover.is_some())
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
                    let add = super::pages::imports::link(layout, strings);
                    rows = rows.child(layout.add_music(add));
                }
                #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
                if !desktop {
                    let add = super::pages::music::link(layout, strings, false, None);
                    rows = rows.child(layout.add_music(add));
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
            .py(8.)
            .child(el().w(0.).grow(1.).child(actions))
            .child(sort_button(s, layout, strings, true));
        return rows
            .px(10.)
            .child(toolbar)
            .child(track_list(s, layout, strings, matches, false, 0.));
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
        let subtitle = track_summary(&matches, strings);
        let header = if query.is_empty() {
            let actions = collection_actions(&matches, layout, strings, desktop, Some(width));
            layout.desktop_album(
                s.album_cover(),
                strings,
                &subtitle,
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
        rows = rows.child(
            summary
                .key("track-summary")
                .w_full()
                .child(section(
                    &format!("{} · {}", strings.tracks, matches.len()),
                    layout,
                ))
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
            let line = if desktop {
                line.radius(12.).hover_fill(layout.primary.alpha(0.06))
            } else {
                line
            };
            layout.append_song(songs, position, line.key(format!("result-{index}")))
        },
    );
    rows.child(songs.key("song-group"))
}

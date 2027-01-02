//! Search results kept between frames. Each part is rebuilt only when what it reads changes.
use crate::{State, library, strings::Strings};
use girabrani_library::{
    AlbumKey, Forgiving, LibraryFilter, Playlist, Rule, Sort, TextIndex, fold,
};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    sync::Arc,
};

/// The library's own rows plus the last few queries, so clearing one is immediate.
const QUERIES: usize = 4;

#[derive(Clone, Copy, PartialEq)]
struct TextStamp {
    catalog: u64,
    composers: u64,
    years: u64,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct RowStamp {
    text: TextStamp,
    ratings: u64,
    order: Sort,
    secondary: Option<Sort>,
    reverse: bool,
    filter: LibraryFilter,
}

#[derive(Default)]
pub(crate) struct Cache(RefCell<Parts>);

type CachedRows<Key> = Option<(Key, Arc<[usize]>)>;

/// One version per immutable order, never an address that could be recycled.
struct Indexed<T> {
    stamp: RowStamp,
    revision: u64,
    rows: Arc<[T]>,
}

impl<T> Indexed<T> {
    fn new(stamp: RowStamp, rows: Arc<[T]>) -> Self {
        Self {
            stamp,
            revision: girabrani_library::next_revision(),
            rows,
        }
    }
}

#[derive(Hash, PartialEq)]
pub(crate) enum RowKeys {
    Cached(u64),
    Tracks(Arc<[usize]>),
    Albums(Vec<usize>),
}

#[derive(Default)]
struct Parts {
    text: Option<(TextStamp, TextIndex)>,
    all: Option<Indexed<usize>>,
    queries: Vec<(String, Indexed<usize>)>,
    entries: Option<((RowStamp, *const Strings), Arc<Entries>)>,
    found: Option<(String, Arc<Found>)>,
    totals: Option<((RowStamp, u64), Totals)>,
    releases: Option<Indexed<library::Release>>,
    suggested: CachedRows<(RowStamp, AlbumKey)>,
    artists: CachedRows<RowStamp>,
    artist: CachedRows<(RowStamp, library::Page)>,
    genres: CachedRows<RowStamp>,
    duplicates: CachedRows<RowStamp>,
    shortcuts: Vec<Option<PlaylistPreview>>,
    // Keep the full order for just one open playlist, regardless of library size.
    playlist: Option<SavedPlaylist>,
    // Share one history snapshot across every playlist using the Recent rule.
    recent: (u64, Vec<usize>),
}

type RuleStamp = (RowStamp, u64, u64, u64);

struct PlaylistPreview {
    stamp: RuleStamp,
    rule: Rule,
    songs: (usize, Vec<usize>),
}

struct SavedPlaylist {
    catalog: u64,
    local_count: usize,
    rule: Option<Rule>,
    stamp: Option<RuleStamp>,
    revision: u64,
    detail: PlaylistDetail,
}

#[derive(Clone)]
pub(crate) struct PlaylistDetail {
    pub ids: Arc<[usize]>,
    pub duration: u64,
    pub can_export: bool,
}

/// Counts of what the library filters leave visible.
#[derive(Clone, Copy)]
pub(crate) struct Totals {
    pub artists: usize,
    pub albums: usize,
    pub songs: usize,
    pub favorites: usize,
    pub rated: usize,
}

/// Everything besides songs that a query can name.
pub(super) struct Entries {
    pub revision: u64,
    pub artists: Vec<ArtistEntry>,
    pub albums: Vec<AlbumEntry>,
    pub metadata: Vec<MetadataEntry>,
}

pub(super) struct ArtistEntry {
    key: String,
    pub index: usize,
    pub name: &'static str,
    pub tracks: Arc<[usize]>,
}

pub(super) struct AlbumEntry {
    title: String,
    artist: Option<String>,
    pub tracks: Arc<[usize]>,
}

pub(super) struct MetadataEntry {
    key: String,
    pub name: String,
    pub kind: usize,
    pub track: usize,
}

/// Positions in [`Entries`] that match one query.
#[derive(Default)]
pub(super) struct Found {
    pub artists: Vec<usize>,
    pub albums: Vec<usize>,
    pub metadata: Vec<usize>,
}

impl Entries {
    fn new(s: &State, t: &Strings) -> Self {
        let mut artists: Vec<Vec<usize>> = vec![Vec::new(); s.catalog.artists().count()];
        for id in s.library_ids() {
            artists[s.catalog.artist_index(id)].push(id);
        }
        let artists = artists
            .into_iter()
            .enumerate()
            .filter(|(_, tracks)| !tracks.is_empty())
            .map(|(index, tracks)| {
                let name = s.catalog.artist(tracks[0]);
                ArtistEntry {
                    key: fold(t.artist_name(name)),
                    index,
                    name,
                    tracks: tracks.into(),
                }
            })
            .collect();
        let albums = library::releases(s.library_ids())
            .into_iter()
            .map(|(AlbumKey { title, artist, .. }, tracks)| AlbumEntry {
                title: fold(title),
                artist: artist.map(fold),
                tracks: tracks.into(),
            })
            .collect();

        let mut metadata = Vec::new();
        let mut add = |name: &str, kind, track| {
            metadata.push(MetadataEntry {
                key: fold(name),
                name: name.into(),
                kind,
                track,
            });
        };
        for (kind, values) in [(1, &s.pages.years), (2, &s.pages.composers)] {
            let mut seen = HashSet::new();
            for i in s.library_ids() {
                if !values[i].is_empty() && seen.insert(&values[i]) {
                    add(&values[i], kind, i);
                }
            }
        }
        let mut genres = HashSet::new();
        let mut folders = HashSet::new();
        for i in s.library_ids() {
            let Some(track) = girabrani_library::local_track(i) else {
                continue;
            };
            if let Some(folder) = track.path.parent()
                && let Some(name) = folder.file_name()
                && folders.insert(folder.as_os_str())
            {
                add(&name.to_string_lossy(), 3, i);
            }
            if let Some(genre) = track.genre.as_deref()
                && genres.insert(genre)
            {
                add(genre, 4, i);
            }
        }
        Self {
            revision: girabrani_library::next_revision(),
            artists,
            albums,
            metadata,
        }
    }

    /// Typos are forgiven only when nothing holds the needle as written.
    fn find(&self, needle: &str) -> Found {
        let found = self.find_by(|text| text.contains(needle));
        if found.artists.is_empty()
            && found.albums.is_empty()
            && found.metadata.is_empty()
            && let Some(mut forgiving) = Forgiving::after_miss(needle)
        {
            return self.find_by(|text| forgiving.matches(text));
        }
        found
    }

    fn find_by<'a>(&'a self, mut hit: impl FnMut(&'a str) -> bool) -> Found {
        fn positions<'a, T>(items: &'a [T], mut hit: impl FnMut(&'a T) -> bool) -> Vec<usize> {
            (0..items.len()).filter(|&i| hit(&items[i])).collect()
        }
        Found {
            artists: positions(&self.artists, |a| hit(&a.key)),
            albums: positions(&self.albums, |a| {
                hit(&a.title) || a.artist.as_deref().is_some_and(&mut hit)
            }),
            metadata: positions(&self.metadata, |m| hit(&m.key)),
        }
    }
}

impl State {
    fn text_stamp(&self) -> TextStamp {
        TextStamp {
            catalog: self.catalog.revision(),
            composers: self.pages.composers.revision(),
            years: self.pages.years.revision(),
        }
    }

    pub(super) fn row_stamp(&self) -> RowStamp {
        RowStamp {
            text: self.text_stamp(),
            ratings: self.ratings.revision(),
            order: self.order,
            secondary: self.settings.secondary_sort,
            reverse: self.settings.reverse_sort,
            filter: self.settings.filter,
        }
    }

    fn rule_stamp(&self, rule: &Rule) -> RuleStamp {
        fn uses_history(rule: &Rule) -> bool {
            match rule {
                Rule::Recent => true,
                Rule::Group { rules, .. } => rules.iter().any(uses_history),
                _ => false,
            }
        }
        let history = if uses_history(rule) {
            let (revision, saved) = &mut self.search_cache.0.borrow_mut().recent;
            if *saved != self.recently_played {
                saved.clone_from(&self.recently_played);
                *revision = girabrani_library::next_revision();
            }
            *revision
        } else {
            0
        };
        (
            self.row_stamp(),
            self.favorites.revision(),
            self.play_counts.revision(),
            history,
        )
    }

    /// Share the same track order between the artwork, transport, metadata
    /// and virtual rows. Manual edits can reorder tracks without changing length.
    pub(crate) fn playlist_detail(&self, list: &Playlist) -> PlaylistDetail {
        let catalog = self.catalog.revision();
        let local_count = girabrani_library::local_count();
        let stamp = list.rule.as_ref().map(|rule| self.rule_stamp(rule));
        if let Some(saved) = &self.search_cache.0.borrow().playlist
            && saved.catalog == catalog
            && saved.local_count == local_count
            && saved.stamp == stamp
            && saved.rule == list.rule
            && (stamp.is_some() || saved.detail.ids.as_ref() == list.tracks)
        {
            return saved.detail.clone();
        }
        // A Search rule may borrow this same cache.
        let ids: Arc<[usize]> = if list.rule.is_some() {
            self.playlist_ids(list).into()
        } else {
            Arc::from(list.tracks.as_slice())
        };
        let detail = PlaylistDetail {
            duration: library::collection_duration(&ids),
            can_export: !ids.is_empty() && ids.iter().all(|&id| id < local_count),
            ids,
        };
        self.search_cache.0.borrow_mut().playlist = Some(SavedPlaylist {
            catalog,
            local_count,
            rule: list.rule.clone(),
            stamp,
            revision: girabrani_library::next_revision(),
            detail: detail.clone(),
        });
        detail
    }

    /// Skip hashing the entire catalog on each virtual-list update. An ad hoc
    /// subset (e.g. filtered favorites) still uses its actual ordered IDs.
    pub(crate) fn track_keys(&self, ids: &Arc<[usize]>) -> RowKeys {
        let parts = self.search_cache.0.borrow();
        if let Some(all) = &parts.all
            && Arc::ptr_eq(&all.rows, ids)
        {
            return RowKeys::Cached(all.revision);
        }
        // A broad query can still contain tens of thousands of rows. The
        // virtual list only needs to know when their order actually changes.
        if let Some((_, hit)) = parts
            .queries
            .iter()
            .find(|(_, hit)| Arc::ptr_eq(&hit.rows, ids))
        {
            return RowKeys::Cached(hit.revision);
        }
        if let Some(saved) = &parts.playlist
            && Arc::ptr_eq(&saved.detail.ids, ids)
        {
            return RowKeys::Cached(saved.revision);
        }
        RowKeys::Tracks(ids.clone())
    }

    pub(crate) fn album_keys(&self, albums: &Arc<[library::Release]>) -> RowKeys {
        if let Some(all) = &self.search_cache.0.borrow().releases
            && Arc::ptr_eq(&all.rows, albums)
        {
            return RowKeys::Cached(all.revision);
        }
        RowKeys::Albums(albums.iter().map(|(_, tracks)| tracks[0]).collect())
    }

    /// Home and the desktop sidebar need a count and at most four track IDs.
    pub(crate) fn shortcut_tracks(&self, slot: usize, list: &Playlist) -> (usize, Vec<usize>) {
        fn preview(ids: &[usize]) -> (usize, Vec<usize>) {
            (ids.len(), ids.iter().copied().take(4).collect())
        }
        let Some(rule) = &list.rule else {
            return preview(&list.tracks);
        };
        let stamp = self.rule_stamp(rule);
        if let Some(Some(saved)) = self.search_cache.0.borrow().shortcuts.get(slot)
            && saved.stamp == stamp
            && saved.rule == *rule
        {
            return saved.songs.clone();
        }
        // A Search rule may borrow this same cache.
        let songs = preview(&self.playlist_ids(list));
        let slots = &mut self.search_cache.0.borrow_mut().shortcuts;
        if slots.len() <= slot {
            slots.resize_with(slot + 1, || None);
        }
        slots[slot] = Some(PlaylistPreview {
            stamp,
            rule: rule.clone(),
            songs: songs.clone(),
        });
        songs
    }

    /// Visible songs in display order, or those matching `query`.
    pub(crate) fn matching_rows(&self, query: &str) -> Arc<[usize]> {
        let parts = &mut *self.search_cache.0.borrow_mut();
        let stamp = self.row_stamp();
        let all = match &parts.all {
            Some(all) if all.stamp == stamp => all.rows.clone(),
            _ => {
                let mut rows: Vec<_> = self.library_ids().collect();
                self.catalog.sort_rows(
                    &mut rows,
                    self.order,
                    self.settings.secondary_sort,
                    &self.ratings,
                    &self.pages.years,
                    self.settings.reverse_sort,
                );
                let rows: Arc<[usize]> = rows.into();
                parts.queries.clear();
                parts.all = Some(Indexed::new(stamp, rows.clone()));
                rows
            }
        };
        let query = query.trim();
        if query.is_empty() {
            return all;
        }
        if let Some(at) = parts.queries.iter().position(|(held, _)| held == query) {
            let hit = parts.queries.remove(at);
            let rows = hit.1.rows.clone();
            parts.queries.push(hit);
            return rows;
        }
        let hits = self.text_index(parts).matches_incremental(query);
        // A common first letter can match every file. Keep the existing display order.
        let rows = if hits.iter().all(|&hit| hit) {
            all
        } else {
            all.iter().copied().filter(|&i| hits[i]).collect()
        };
        if parts.queries.len() == QUERIES {
            parts.queries.remove(0);
        }
        parts
            .queries
            .push((query.into(), Indexed::new(stamp, rows.clone())));
        rows
    }

    // Library filters can hide a song that's still in the playback queue.
    pub(crate) fn filter_queue(&self, ids: &mut Vec<usize>, query: &str) {
        let hits = self
            .text_index(&mut self.search_cache.0.borrow_mut())
            .matches_incremental(query);
        ids.retain(|&i| hits[i]);
    }

    fn text_index<'a>(&self, parts: &'a mut Parts) -> &'a mut TextIndex {
        let stamp = self.text_stamp();
        if parts.text.as_ref().is_some_and(|(held, _)| *held != stamp) {
            parts.text = None;
        }
        let (_, text) = parts.text.get_or_insert_with(|| {
            let text = TextIndex::new(&self.catalog, &self.pages.composers, &self.pages.years);
            (stamp, text)
        });
        text
    }

    pub(crate) fn duplicate_rows(&self) -> Arc<[usize]> {
        let stamp = self.row_stamp();
        let held = &mut self.search_cache.0.borrow_mut().duplicates;
        if let Some((of, rows)) = held
            && *of == stamp
        {
            return rows.clone();
        }
        let rows: Arc<[usize]> = self.catalog.possible_duplicates(self.library_ids()).into();
        *held = Some((stamp, rows.clone()));
        rows
    }

    /// The first visible song of each of the largest genres.
    pub(crate) fn top_genres(&self) -> Arc<[usize]> {
        let stamp = self.row_stamp();
        let parts = &mut *self.search_cache.0.borrow_mut();
        if let Some((held, genres)) = &parts.genres
            && *held == stamp
        {
            return genres.clone();
        }
        let mut sizes: HashMap<&str, (usize, usize)> = HashMap::new();
        for i in self.library_ids() {
            if let Some(genre) = girabrani_library::local_track(i)
                .and_then(|track| track.genre.as_deref())
                .filter(|genre| !genre.is_empty())
            {
                sizes.entry(genre).or_insert((i, 0)).1 += 1;
            }
        }
        let mut genres: Vec<_> = sizes.into_values().collect();
        genres.sort_unstable_by_key(|&(first, count)| (std::cmp::Reverse(count), first));
        let genres: Arc<[usize]> = genres.into_iter().take(6).map(|(first, _)| first).collect();
        parts.genres = Some((stamp, genres.clone()));
        genres
    }

    pub(crate) fn library_totals(&self) -> Totals {
        let stamp = (self.row_stamp(), self.favorites.revision());
        let parts = &mut *self.search_cache.0.borrow_mut();
        if let Some((held, totals)) = parts.totals
            && held == stamp
        {
            return totals;
        }
        let ids = self.library_ids();
        let totals = Totals {
            artists: ids
                .clone()
                .map(|i| self.catalog.artist_index(i))
                .collect::<HashSet<_>>()
                .len(),
            albums: ids
                .clone()
                .map(library::album_key)
                .collect::<HashSet<_>>()
                .len(),
            songs: ids.clone().count(),
            favorites: ids.clone().filter(|&i| self.favorites[i]).count(),
            rated: ids.filter(|&i| self.ratings[i] > 0).count(),
        };
        parts.totals = Some((stamp, totals));
        totals
    }

    /// Every visible album, in title order.
    pub(crate) fn library_releases(&self) -> Arc<[library::Release]> {
        let stamp = self.row_stamp();
        let held = &mut self.search_cache.0.borrow_mut().releases;
        if let Some(all) = held
            && all.stamp == stamp
        {
            return all.rows.clone();
        }
        let releases: Arc<[_]> = library::releases(self.library_ids()).into_iter().collect();
        *held = Some(Indexed::new(stamp, releases.clone()));
        releases
    }

    /// Keep the catalog order used by the search card, including its first
    /// visible track. The artwork index uses disc order instead.
    pub(super) fn suggested_release(&self, first: usize) -> Arc<[usize]> {
        let key = library::album_key(first);
        let stamp = (self.row_stamp(), key);
        let held = &mut self.search_cache.0.borrow_mut().suggested;
        if let Some((of, rows)) = held
            && *of == stamp
        {
            return rows.clone();
        }
        let rows: Arc<[_]> = self
            .library_ids()
            .filter(|&id| library::album_key(id) == key)
            .collect();
        *held = Some((stamp, rows.clone()));
        rows
    }

    /// The artist list and shelf share the first visible song of each artist.
    pub(crate) fn artist_rows(&self) -> Arc<[usize]> {
        let stamp = self.row_stamp();
        let held = &mut self.search_cache.0.borrow_mut().artists;
        if let Some((of, rows)) = held
            && *of == stamp
        {
            return rows.clone();
        }
        let mut first = vec![None; self.catalog.artists().count()];
        for i in self.library_ids() {
            first[self.catalog.artist_index(i)].get_or_insert(i);
        }
        let rows: Arc<[_]> = first.into_iter().flatten().collect();
        *held = Some((stamp, rows.clone()));
        rows
    }

    /// Share the displayed artist's playback order between the toolbar, the
    /// track list and the album grid. Keep only the most recent artist.
    pub(crate) fn artist_tracks(&self) -> Arc<[usize]> {
        let stamp = (self.row_stamp(), self.collection);
        if let Some((held, rows)) = &self.search_cache.0.borrow().artist
            && *held == stamp
        {
            return rows.clone();
        }
        let rows: Arc<[_]> = self
            .matching_rows("")
            .iter()
            .copied()
            .filter(|&i| self.collection == library::Page::Artist(self.catalog.artist(i)))
            .collect();
        self.search_cache.0.borrow_mut().artist = Some((stamp, rows.clone()));
        rows
    }

    pub(super) fn found(&self, t: &'static Strings, needle: &str) -> (Arc<Entries>, Arc<Found>) {
        let parts = &mut *self.search_cache.0.borrow_mut();
        let stamp = (self.row_stamp(), std::ptr::from_ref(t));
        let entries = match &parts.entries {
            Some((held, entries)) if *held == stamp => entries.clone(),
            _ => {
                let entries = Arc::new(Entries::new(self, t));
                parts.found = None;
                parts.entries = Some((stamp, entries.clone()));
                entries
            }
        };
        let found = match &parts.found {
            Some((held, found)) if held == needle => found.clone(),
            _ => {
                let found = Arc::new(entries.find(needle));
                parts.found = Some((needle.into(), found.clone()));
                found
            }
        };
        (entries, found)
    }
}

#[test]
fn virtual_keys_follow_catalog_order_and_uncached_subsets() {
    let mut s = State {
        catalog: girabrani_library::Catalog::album(),
        ..State::default()
    };
    let all = s.track_keys(&s.matching_rows(""));
    let albums = s.album_keys(&s.library_releases());
    assert!(matches!(all, RowKeys::Cached(_)));
    assert!(matches!(albums, RowKeys::Cached(_)));
    assert!(all == s.track_keys(&s.matching_rows("")));
    assert!(albums == s.album_keys(&s.library_releases()));
    assert!(s.track_keys(&Arc::from([0, 1])) != s.track_keys(&Arc::from([1, 0])));
    s.settings.reverse_sort = true;
    assert!(all != s.track_keys(&s.matching_rows("")));
    s.ratings[2] = 4;
    s.settings.filter.minimum_rating = 4;
    assert!(albums != s.album_keys(&s.library_releases()));
}

#[test]
fn playlist_detail_shares_order_until_an_edit_or_catalog_change() {
    let mut s = State {
        catalog: girabrani_library::Catalog::album(),
        ..State::default()
    };
    let mut list = Playlist {
        tracks: vec![0, 1, 0],
        ..Playlist::default()
    };
    let original = s.playlist_detail(&list);
    let keys = s.track_keys(&original.ids);
    assert!(matches!(keys, RowKeys::Cached(_)));
    assert!(Arc::ptr_eq(&original.ids, &s.playlist_detail(&list).ids));
    assert_eq!(original.duration, 49_000);
    assert!(!original.can_export);
    list.tracks.swap(0, 1);
    assert!(keys != s.track_keys(&s.playlist_detail(&list).ids));
    assert_eq!(&*s.playlist_detail(&list).ids, &[1, 0, 0]);
    list.tracks[0] = 3;
    let edited = s.playlist_detail(&list);
    assert_eq!(edited.duration, 51_000);
    assert_eq!(&*original.ids, &[0, 1, 0]);
    s.catalog.rename(3, "Changed".into());
    assert!(!Arc::ptr_eq(&edited.ids, &s.playlist_detail(&list).ids));
    list.tracks.clear();
    assert_eq!(s.playlist_detail(&list).duration, 0);
}

#[test]
fn playlist_detail_tracks_smart_rules_history_and_filters() {
    let mut s = State {
        catalog: girabrani_library::Catalog::album(),
        recently_played: vec![1, 3],
        ..State::default()
    };
    let mut list = Playlist {
        rule: Some(Rule::Recent),
        ..Playlist::default()
    };
    let recent = s.playlist_detail(&list);
    assert!(Arc::ptr_eq(&recent.ids, &s.playlist_detail(&list).ids));
    s.recently_played.reverse();
    assert_eq!(&*s.playlist_detail(&list).ids, &[3, 1]);
    list.rule = Some(Rule::Search("luce".into()));
    assert_eq!(&*s.playlist_detail(&list).ids, &[0, 2]);
    s.settings.filter.minimum_rating = 4;
    assert!(s.playlist_detail(&list).ids.is_empty());
    s.ratings[2] = 5;
    assert_eq!(&*s.playlist_detail(&list).ids, &[2]);
    list.rule = Some(Rule::Favorites);
    assert!(s.playlist_detail(&list).ids.is_empty());
    s.favorites[2] = true;
    assert_eq!(&*s.playlist_detail(&list).ids, &[2]);
}

#[test]
fn full_match_reuses_rows_and_a_longer_query_narrows_them() {
    let mut s = State {
        catalog: girabrani_library::Catalog::album(),
        ..State::default()
    };
    s.settings.reverse_sort = true;
    let all = s.matching_rows("");
    // Every demo song has an e in its title or artist.
    assert!(Arc::ptr_eq(&all, &s.matching_rows("e")));
    assert_eq!(&*s.matching_rows("echo"), &[6, 1]);
    let order = s.track_keys(&s.matching_rows("echo"));
    assert!(matches!(order, RowKeys::Cached(_)));
    assert!(Arc::ptr_eq(&all, &s.matching_rows("e")));
    assert!(order == s.track_keys(&s.matching_rows("echo")));
    s.settings.reverse_sort = false;
    assert!(order != s.track_keys(&s.matching_rows("echo")));
}

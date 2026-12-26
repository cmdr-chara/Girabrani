//! Search results kept between frames. Each part is rebuilt only when what it reads changes.
use crate::{State, library, strings::Strings};
use girabrani_library::{AlbumKey, Forgiving, LibraryFilter, Sort, TextIndex, fold};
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

#[derive(Default)]
struct Parts {
    text: Option<(TextStamp, Arc<TextIndex>)>,
    all: Option<(RowStamp, Arc<[usize]>)>,
    queries: Vec<(String, Arc<[usize]>)>,
    entries: Option<((RowStamp, *const Strings), Arc<Entries>)>,
    found: Option<(String, Arc<Found>)>,
    totals: Option<((RowStamp, u64), Totals)>,
    releases: Option<(RowStamp, Arc<[library::Release]>)>,
    genres: Option<(RowStamp, Arc<[usize]>)>,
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
    pub tracks: Vec<usize>,
}

pub(super) struct AlbumEntry {
    title: String,
    artist: Option<String>,
    pub tracks: Vec<usize>,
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
                    tracks,
                }
            })
            .collect();
        let albums = library::releases(s.library_ids())
            .into_iter()
            .map(|(AlbumKey { title, artist, .. }, tracks)| AlbumEntry {
                title: fold(title),
                artist: artist.map(fold),
                tracks,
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
        if found.artists.is_empty() && found.albums.is_empty() && found.metadata.is_empty() {
            let mut forgiving = Forgiving::new(needle);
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

    /// Visible songs in display order, or those matching `query`.
    pub(crate) fn matching_rows(&self, query: &str) -> Arc<[usize]> {
        let parts = &mut *self.search_cache.0.borrow_mut();
        let stamp = self.row_stamp();
        let all = match &parts.all {
            Some((held, rows)) if *held == stamp => rows.clone(),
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
                parts.all = Some((stamp, rows.clone()));
                rows
            }
        };
        let query = query.trim();
        if query.is_empty() {
            return all;
        }
        if let Some(at) = parts.queries.iter().position(|(held, _)| held == query) {
            let hit = parts.queries.remove(at);
            let rows = hit.1.clone();
            parts.queries.push(hit);
            return rows;
        }
        let hits = self.text_index(parts).matches(query);
        let rows: Arc<[usize]> = all.iter().copied().filter(|&i| hits[i]).collect();
        if parts.queries.len() == QUERIES {
            parts.queries.remove(0);
        }
        parts.queries.push((query.into(), rows.clone()));
        rows
    }

    // Library filters can hide a song that's still in the playback queue.
    pub(crate) fn filter_queue(&self, ids: &mut Vec<usize>, query: &str) {
        let hits = self
            .text_index(&mut self.search_cache.0.borrow_mut())
            .matches(query);
        ids.retain(|&i| hits[i]);
    }

    fn text_index(&self, parts: &mut Parts) -> Arc<TextIndex> {
        let stamp = self.text_stamp();
        match &parts.text {
            Some((held, text)) if *held == stamp => text.clone(),
            _ => {
                let text = Arc::new(TextIndex::new(
                    &self.catalog,
                    &self.pages.composers,
                    &self.pages.years,
                ));
                parts.text = Some((stamp, text.clone()));
                text
            }
        }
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
        if let Some((of, releases)) = held
            && *of == stamp
        {
            return releases.clone();
        }
        let releases: Arc<[_]> = library::releases(self.library_ids()).into_iter().collect();
        *held = Some((stamp, releases.clone()));
        releases
    }

    pub(super) fn found(&self, t: &'static Strings) -> (Arc<Entries>, Arc<Found>) {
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
        let needle = fold(self.search_query.text.trim());
        let found = match &parts.found {
            Some((held, found)) if *held == needle => found.clone(),
            _ => {
                let found = Arc::new(entries.find(&needle));
                parts.found = Some((needle, found.clone()));
                found
            }
        };
        (entries, found)
    }
}

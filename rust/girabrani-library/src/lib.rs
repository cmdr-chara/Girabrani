//! Local music catalog, metadata, searches and playlists.
#![forbid(unsafe_code)]

use std::{path::PathBuf, sync::OnceLock};

mod forgiving;
pub mod m3u;
pub mod playlist;
mod text_index;
pub use forgiving::{Forgiving, fold};
pub use text_index::TextIndex;

/// Tracks for test fixtures, screenshots and the separate web demo.
pub const ALBUM: [(&str, &str); 8] = [
    ("Apertura", "Luce"),
    ("Blue Hour", "Echo Park"),
    ("Cenere", "Luce"),
    ("Dune", "Tidal Lines"),
    ("Estate", "Vela"),
    ("Faro", "Tidal Lines"),
    ("Glass Harbor", "Echo Park"),
    ("Halo", "Vela"),
];

// Complete release tags in the demo album. A year alone is never an anniversary.
const RELEASES: &[(usize, i32, u8, u8)] = &[(0, 2023, 12, 19), (1, 2022, 5, 7), (3, 2025, 8, 12)];

pub fn anniversary() -> Option<usize> {
    release_anniversary().map(|(track, _)| track)
}

/// Track and elapsed years for today's release anniversary.
pub fn release_anniversary() -> Option<(usize, i32)> {
    let today = rune_time::CivilDateTime::from_system_time(rune_time::SystemTime::now()).ok()?;
    RELEASES.iter().find_map(|&(id, year, month, day)| {
        (id < track_count()
            && local_track(id).is_none()
            && today.year > year
            && (today.month, today.day) == (month, day))
            .then_some((id, today.year - year))
    })
}

const TITLES: [&str; 8] = [
    "Aurora",
    "Blue Hour",
    "Cenere",
    "Dune",
    "Echo",
    "Faro",
    "Glass",
    "Halo",
];

/// Original companion verses for the eight instrumental studies, one line per bar.
pub const VERSES: [[&str; 8]; ALBUM.len()] = [
    [
        "La strada dorme",
        "sotto i lampioni.",
        "Apro le imposte,",
        "lascio entrare",
        "un filo di sole.",
        "Sale sui muri,",
        "trova il tuo viso",
        "e si ferma lì.",
    ],
    [
        "The last train",
        "cuts the river",
        "into blue lines.",
        "For a moment",
        "the whole city",
        "fits in the palm",
        "of your hand",
        "against the glass.",
    ],
    [
        "Sul davanzale",
        "resta la cenere",
        "di una lettera.",
        "Il vento ha letto",
        "prima di te",
        "le ultime righe",
        "e adesso sa",
        "dove cercarmi.",
    ],
    [
        "Footprints turn",
        "toward the tide.",
        "A grain of sand",
        "inside my shoe",
        "will make it home",
        "across the sea,",
        "a little piece",
        "of this July.",
    ],
    [
        "I panni stesi",
        "sopra la via",
        "fanno da vela.",
        "Seguo la scia",
        "della tua bici",
        "fino al molo,",
        "dove finisce",
        "anche l’estate.",
    ],
    [
        "Un giro di luce",
        "sfiora la costa,",
        "conta le barche,",
        "torna da me.",
        "Tra un lampo",
        "e quello dopo",
        "imparo il ritmo",
        "dei tuoi passi.",
    ],
    [
        "Under the pier",
        "we count the stars",
        "a second time.",
        "A passing boat",
        "shakes them loose",
        "and for a while",
        "the water holds",
        "a thousand more.",
    ],
    [
        "A silver ring",
        "around the moon,",
        "a little rain",
        "before the dawn.",
        "We leave our shoes",
        "beside the door",
        "and walk the roof",
        "in borrowed light.",
    ],
];

/// A provider grants read access by URI. Reopen only while a reader needs it.
#[derive(Clone)]
pub struct LinkedDocument {
    pub uri: String,
    pub open: fn(&str) -> std::io::Result<std::fs::File>,
}

/// Local files occupy stable media IDs for the lifetime of one app session.
#[derive(Clone, Default)]
pub struct LocalTrack {
    /// Track and album attenuation factors, including peak protection.
    pub replay_gain: [f32; 2],
    pub path: PathBuf,
    pub document: Option<LinkedDocument>,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub genre: Option<String>,
    pub composer: Option<String>,
    pub year: Option<String>,
    pub disc: Option<u32>,
    pub number: Option<u32>,
    pub quality: String,
    pub mono: bool,
    pub bit_depth: Option<u32>,
    pub duration_ms: u32,
}

impl LocalTrack {
    pub fn open(&self) -> std::io::Result<std::fs::File> {
        match &self.document {
            Some(doc) => (doc.open)(&doc.uri),
            None => std::fs::File::open(&self.path),
        }
    }

    /// Keep display fallbacks out of artist grouping and online queries.
    pub fn playback_credit(&self) -> &str {
        if self.artist == "—" {
            self.album_artist.as_deref().unwrap_or(&self.quality)
        } else {
            &self.artist
        }
    }
}

/// Slots never move, even when another import grows the library. Each block
/// doubles the addressable range and is allocated only on first use.
pub struct Slots<T>([OnceLock<Box<[T]>>; usize::BITS as usize]);

impl<T> Slots<T> {
    pub const fn empty() -> Self {
        Self([const { OnceLock::new() }; usize::BITS as usize])
    }
}

impl<T: Default> std::ops::Index<usize> for Slots<T> {
    type Output = T;
    fn index(&self, id: usize) -> &T {
        let position = id + 1;
        let block = position.ilog2() as usize;
        let start = 1usize << block;
        let slots = self.0[block].get_or_init(|| (0..start).map(|_| T::default()).collect());
        &slots[position - start]
    }
}

static FILES: Slots<OnceLock<LocalTrack>> = Slots::empty();
// A legacy manifest only contains display data. Keep the initial references
// valid for active decoders while publishing the remaining tags once.
static RECOVERED: Slots<OnceLock<Box<LocalTrack>>> = Slots::empty();
static FILE_COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub fn start_session(files: Vec<LocalTrack>) -> Result<(), &'static str> {
    append_tracks(0, files)
}

pub fn append_tracks(start: usize, files: Vec<LocalTrack>) -> Result<(), &'static str> {
    static IMPORT: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = IMPORT.lock().unwrap_or_else(|err| err.into_inner());
    if files.is_empty() {
        return Err("expected one or more audio files");
    }
    if local_count() != start {
        return Err("catalog changed during import");
    }
    let count = start + files.len();
    for (i, file) in files.into_iter().enumerate() {
        FILES[start + i]
            .set(file)
            .map_err(|_| "session already loaded")?;
    }
    FILE_COUNT.store(count, std::sync::atomic::Ordering::Release);
    Ok(())
}

pub fn local_track(index: usize) -> Option<&'static LocalTrack> {
    if index >= local_count() {
        return None;
    }
    RECOVERED[index]
        .get()
        .map(Box::as_ref)
        .or_else(|| FILES[index].get())
}

pub fn recover_metadata(index: usize, mut track: LocalTrack) {
    if let Some(source) = local_track(index)
        && source.path == track.path
    {
        track.document = source.document.clone();
        let _ = RECOVERED[index].set(Box::new(track));
    }
}

#[cfg(any(test, feature = "fixtures"))]
pub const ALBUM_TITLE: &str = "Girabrani Sessions";
#[cfg(not(any(test, feature = "fixtures")))]
pub const ALBUM_TITLE: &str = "";

/// Shared release identity for browsing, shuffle and automatic crossfade.
#[derive(Clone, Copy, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct AlbumKey {
    pub title: &'static str,
    pub artist: Option<&'static str>,
    folder: Option<&'static std::path::Path>,
}

pub fn album_key(index: usize) -> AlbumKey {
    let Some(track) = local_track(index) else {
        return AlbumKey {
            title: ALBUM_TITLE,
            artist: None,
            folder: None,
        };
    };
    let folder = track.path.parent();
    let title = track
        .album
        .as_deref()
        .or_else(|| folder?.file_name()?.to_str())
        .unwrap_or("—");
    let artist = track
        .album_artist
        .as_deref()
        .or_else(|| track.album.as_ref().map(|_| track.artist.as_str()));
    AlbumKey {
        title,
        artist,
        folder: if track.album_artist.is_some() && track.album.is_some() {
            None
        } else {
            folder
        },
    }
}

pub fn album_order(index: usize) -> (u32, u32) {
    let track = local_track(index);
    (
        track.and_then(|t| t.disc).unwrap_or(1),
        track.and_then(|t| t.number).unwrap_or(u32::MAX),
    )
}

pub fn local_count() -> usize {
    FILE_COUNT.load(std::sync::atomic::Ordering::Acquire)
}

/// Only tests and offscreen captures can start with a synthetic library.
pub fn track_count() -> usize {
    let count = local_count();
    if cfg!(any(test, feature = "fixtures")) && count == 0 {
        ALBUM.len()
    } else {
        count
    }
}

pub fn duration_ms(index: usize) -> u32 {
    if let Some(track) = local_track(index) {
        return track.duration_ms;
    }
    if cfg!(any(test, feature = "fixtures")) {
        study_duration_ms(index)
    } else {
        0
    }
}

/// Length of the 32 beats used to render a bundled study.
pub fn study_duration_ms(index: usize) -> u32 {
    (16 + (index % 4) as u32) * 1000
}

#[derive(Clone, Copy, Default, PartialEq)]
pub struct LibraryFilter {
    pub minimum_rating: u8,
    pub minimum_seconds: u32,
}

impl LibraryFilter {
    pub fn includes(self, rating: u8, duration_ms: u32) -> bool {
        rating >= self.minimum_rating
            && (duration_ms == 0 || duration_ms / 1000 >= self.minimum_seconds)
    }
}

pub struct Track {
    pub id: u32,
    pub key: String,
    pub title: String,
    artist_index: usize,
    title_key: String,
}

#[derive(Default)]
pub struct Catalog {
    revision: u64,
    tracks: Vec<Track>,
    artists: Vec<Artist>,
    local: Vec<LocalKeys>,
}

// Build the immutable search keys once, outside rendering. Edited tags come
// from the current session, so clearing a tag removes its old matches too.
struct LocalKeys {
    file: String,
    folder: String,
    tags: Vec<String>,
}

impl LocalKeys {
    fn new(track: &LocalTrack) -> Self {
        let name = |path: &std::path::Path| {
            path.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase()
        };
        Self {
            file: name(&track.path),
            folder: track.path.parent().map(name).unwrap_or_default(),
            tags: [&track.album, &track.album_artist, &track.genre]
                .into_iter()
                .flatten()
                .map(|tag| tag.to_lowercase())
                .collect(),
        }
    }

    fn matches(&self, needle: &str) -> bool {
        self.file.contains(needle)
            || self.folder.contains(needle)
            || self.tags.iter().any(|tag| tag.contains(needle))
    }
}

struct Artist {
    name: &'static str,
    key: String,
}

#[derive(Default)]
pub struct Matches {
    pub tracks: Vec<usize>,
    pub artists: Vec<&'static str>,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Title,
    Artist,
    Duration,
    Rating,
    Album,
    Folder,
    FileName,
    Year,
}

impl Sort {
    pub fn reverse_rows(self, rows: &mut [usize]) {
        rows.reverse();
        // Reverse the release order, keeping discs and tracks in playing order.
        if self == Self::Album {
            for release in rows.chunk_by_mut(|&a, &b| album_key(a) == album_key(b)) {
                release.reverse();
            }
        }
    }

    // Positions are persisted in user preferences and backups.
    pub const ALL: [Self; 8] = [
        Self::Title,
        Self::Artist,
        Self::Duration,
        Self::Rating,
        Self::Album,
        Self::Folder,
        Self::FileName,
        Self::Year,
    ];

    pub fn available() -> &'static [Self] {
        if local_count() == 0 {
            &[
                Self::Title,
                Self::Artist,
                Self::Duration,
                Self::Rating,
                Self::Year,
            ]
        } else {
            &Self::ALL
        }
    }
}

/// Process-wide, so a replaced value never repeats an earlier one's revision.
pub fn next_revision() -> u64 {
    static LAST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    LAST.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1
}

impl Catalog {
    /// Changes whenever the tracks or their titles do.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn album() -> Self {
        let mut catalog = Self {
            revision: next_revision(),
            ..Self::default()
        };
        let mut credits = std::collections::HashMap::new();
        let files = (0..local_count()).filter_map(local_track);
        catalog.local = files.clone().map(LocalKeys::new).collect();
        let entries = files.map(|file| (file.title.as_str(), file.artist.as_str()));
        #[cfg(any(test, feature = "fixtures"))]
        let entries =
            entries.chain(
                ALBUM
                    .into_iter()
                    .take(if local_count() == 0 { ALBUM.len() } else { 0 }),
            );
        for (i, (title, name)) in entries.enumerate() {
            let artist_index = *credits.entry(name).or_insert_with(|| {
                catalog.artists.push(Artist {
                    name,
                    key: name.to_lowercase(),
                });
                catalog.artists.len() - 1
            });
            catalog.tracks.push(Track {
                id: i as u32,
                key: format!("track-{i}"),
                title: title.into(),
                title_key: title.to_lowercase(),
                artist_index,
            });
        }
        catalog
    }

    pub fn fixture(count: usize) -> Self {
        assert!((1..=50_000).contains(&count));
        const ARTISTS: [&str; 16] = [
            "Trio 00", "Trio 01", "Trio 02", "Trio 03", "Trio 04", "Trio 05", "Trio 06", "Trio 07",
            "Trio 08", "Trio 09", "Trio 10", "Trio 11", "Trio 12", "Trio 13", "Trio 14", "Trio 15",
        ];
        let artists: Vec<_> = ARTISTS
            .into_iter()
            .take(count)
            .map(|name| Artist {
                name,
                key: name.to_lowercase(),
            })
            .collect();
        let mut tracks = Vec::with_capacity(count);
        for id in 0..count {
            let title = format!("{} {id:05}", TITLES[id % TITLES.len()]);
            tracks.push(Track {
                id: id as u32,
                key: format!("track-{id}"),
                title_key: title.to_lowercase(),
                title,
                artist_index: id % artists.len(),
            });
        }
        tracks.sort_by(|a, b| a.title_key.cmp(&b.title_key));
        Self {
            revision: next_revision(),
            tracks,
            artists,
            local: Vec::new(),
        }
    }

    pub fn tracks(&self) -> &[Track] {
        &self.tracks
    }

    pub fn artists(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.artists.iter().map(|a| a.name)
    }

    /// The display order never changes the media IDs used by the audio hosts.
    pub fn album_rows(&self, query: &str, order: Sort, ratings: &[u8]) -> Vec<usize> {
        self.rows_with_tags(query, order, ratings, &[], &[])
    }

    pub fn rows_with_tags(
        &self,
        query: &str,
        order: Sort,
        ratings: &[u8],
        composers: &[String],
        years: &[String],
    ) -> Vec<usize> {
        let mut rows = if query.trim().is_empty() {
            (0..self.tracks.len()).collect()
        } else {
            self.search_with_tags(query, composers, years).tracks
        };
        self.sort_rows(&mut rows, order, None, ratings, years, false);
        rows
    }

    /// Sort visible song IDs without changing the catalog or the playback queue.
    pub fn sort_rows(
        &self,
        rows: &mut [usize],
        primary: Sort,
        secondary: Option<Sort>,
        ratings: &[u8],
        years: &[String],
        reverse: bool,
    ) {
        let secondary = secondary.filter(|&key| key != primary);
        let legacy = secondary.is_none() && primary != Sort::Year;
        let rating = |i: usize| ratings.get(i).copied().unwrap_or(0);
        let file = |i: usize| self.local.get(i).map(|key| &key.file);
        let folder = |i: usize| {
            (
                self.local.get(i).map(|key| &key.folder),
                local_track(i).and_then(|track| track.path.parent()),
            )
        };
        let year = |i: usize| {
            years
                .get(i)
                .or_else(|| local_track(i)?.year.as_ref())
                .and_then(|tag| tag.trim().parse::<u16>().ok())
        };
        let compare = |key, a: usize, b: usize| {
            let ordering = match key {
                Sort::Title => self.tracks[a].title_key.cmp(&self.tracks[b].title_key),
                Sort::Artist => self.artist(a).cmp(self.artist(b)),
                Sort::Duration => duration_ms(a).cmp(&duration_ms(b)),
                Sort::Rating => rating(b).cmp(&rating(a)),
                Sort::Album => album_key(a).cmp(&album_key(b)),
                Sort::Folder => folder(a).cmp(&folder(b)),
                Sort::FileName => file(a).cmp(&file(b)),
                Sort::Year => match (year(a), year(b)) {
                    (Some(left), Some(right)) => left.cmp(&right),
                    // Missing years follow dated songs in either direction.
                    (left, right) => return right.cmp(&left),
                },
            };
            if reverse && !legacy {
                ordering.reverse()
            } else {
                ordering
            }
        };
        rows.sort_by(|&a, &b| {
            let mut order = compare(primary, a, b);
            if let Some(key) = secondary {
                order = order.then_with(|| compare(key, a, b));
            }
            // Disc/track and file names are implicit ties, after explicit choices.
            if primary == Sort::Album || secondary == Some(Sort::Album) {
                order = order.then_with(|| album_order(a).cmp(&album_order(b)));
            }
            if primary == Sort::Folder || secondary == Some(Sort::Folder) {
                order = order.then_with(|| compare(Sort::FileName, a, b));
            }
            if legacy {
                return order;
            }
            order
                .then_with(|| self.tracks[a].title_key.cmp(&self.tracks[b].title_key))
                .then_with(|| a.cmp(&b))
        });
        if reverse && legacy {
            primary.reverse_rows(rows);
        }
    }

    pub fn artist(&self, row: usize) -> &'static str {
        self.artists[self.artist_index(row)].name
    }

    pub fn artist_index(&self, row: usize) -> usize {
        self.tracks[row].artist_index
    }

    pub fn search(&self, query: &str) -> Matches {
        self.search_with_tags(query, &[], &[])
    }

    fn search_with_tags(&self, query: &str, composers: &[String], years: &[String]) -> Matches {
        let needle = query.trim().to_lowercase();
        if needle.is_empty() {
            return Matches::default();
        }
        // Scan each distinct credit once, then reuse its match for all member tracks.
        let mut results = Matches::default();
        let artist_hits: Vec<_> = self
            .artists
            .iter()
            .map(|artist| {
                let hit = artist.key.contains(&needle);
                if hit {
                    results.artists.push(artist.name);
                }
                hit
            })
            .collect();
        for (index, track) in self.tracks.iter().enumerate() {
            let local = self.local.get(index);
            let source = local.and_then(|_| local_track(index));
            let composer = composers.get(index).or_else(|| source?.composer.as_ref());
            let year = years.get(index).or_else(|| source?.year.as_ref());
            if artist_hits[track.artist_index]
                || track.title_key.contains(&needle)
                || local.is_some_and(|keys| keys.matches(&needle))
                || composer.is_some_and(|tag| tag.to_lowercase().contains(&needle))
                || year.is_some_and(|tag| tag.contains(&needle))
            {
                results.tracks.push(index);
            }
        }
        results
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grouped_rules_preserve_order_and_emit_each_song_once() {
        let resolve = |mode, rules| {
            let playlist = Playlist {
                rule: Some(Rule::Group { mode, rules }),
                ..Default::default()
            };
            playlist.resolve(
                &[true, false, true, true, false],
                &[4, 0, 5, 2, 0],
                &[2, 0, 3, 1, 0],
                &[3, 2, 0],
                |query| match query {
                    "Luce" => vec![0, 2, 4],
                    "Sera" => vec![4, 1],
                    _ => unreachable!(),
                },
            )
        };
        assert_eq!(
            resolve(
                MatchMode::All,
                vec![
                    Rule::Recent,
                    Rule::Minimum(4),
                    Rule::Favorites,
                    Rule::Search("Luce".into())
                ]
            ),
            [2, 0]
        );
        assert_eq!(
            resolve(
                MatchMode::Any,
                vec![
                    Rule::MostPlayed,
                    Rule::Search("Luce".into()),
                    Rule::Search("Sera".into())
                ]
            ),
            [2, 0, 3, 4, 1]
        );
        assert_eq!(
            resolve(MatchMode::All, vec![Rule::NeverPlayed, Rule::Unrated]),
            [1, 4]
        );
        assert!(resolve(MatchMode::All, vec![Rule::Minimum(1), Rule::Unrated]).is_empty());
    }

    #[test]
    fn artist_then_year_keeps_undated_songs_last_within_each_artist() {
        let catalog = Catalog::album();
        let years = ["", "2024", "1995", "", "", "invalid", "2001", ""].map(String::from);
        let mut rows = catalog.rows_with_tags("", Sort::Artist, &[], &[], &years);
        assert_eq!(rows, [1, 6, 0, 2, 3, 5, 4, 7]);
        catalog.sort_rows(
            &mut rows,
            Sort::Artist,
            Some(Sort::Year),
            &[],
            &years,
            false,
        );
        assert_eq!(rows, [6, 1, 2, 0, 3, 5, 4, 7]);
        catalog.sort_rows(&mut rows, Sort::Artist, Some(Sort::Year), &[], &years, true);
        assert_eq!(rows, [4, 7, 3, 5, 2, 0, 1, 6]);
        let by_year = catalog.rows_with_tags("", Sort::Year, &[], &[], &years);
        assert_eq!(by_year, [2, 6, 1, 0, 3, 4, 5, 7]);
    }

    #[test]
    fn tied_keys_use_title_then_id_regardless_of_input_order() {
        let mut catalog = Catalog::album();
        catalog.rename(0, "Zulu".into());
        let years = ["2000", "", "2000"].map(String::from);
        let mut rows = [0, 2];
        catalog.sort_rows(
            &mut rows,
            Sort::Year,
            Some(Sort::Artist),
            &[],
            &years,
            false,
        );
        assert_eq!(rows, [2, 0]);
        catalog.rename(0, "CENERE".into());
        catalog.sort_rows(
            &mut rows,
            Sort::Year,
            Some(Sort::Artist),
            &[],
            &years,
            false,
        );
        assert_eq!(rows, [0, 2]);
    }

    #[test]
    fn duplicates_keep_visible_order_and_require_a_different_song_within_one_second() {
        let mut catalog = Catalog::album();
        for id in 0..5 {
            catalog.rename(id, if id == 0 { "Halo" } else { "HALO" }.into());
            catalog.tracks[id].artist_index = usize::from(id == 4);
        }
        // Fixture durations are 16, 17, 18, 19, 16 seconds respectively.
        assert_eq!(
            catalog.possible_duplicates([3, 0, 4, 2, 1].into_iter()),
            [3, 0, 2, 1]
        );
        assert_eq!(
            catalog.possible_duplicates([3, 0, 4, 2].into_iter()),
            [3, 2]
        );
        assert!(
            catalog
                .possible_duplicates([0, 0, 2, 4].into_iter())
                .is_empty()
        );
        assert!(catalog.possible_duplicates(std::iter::empty()).is_empty());
    }

    #[test]
    fn lookup_preserves_title_order_and_field_boundaries() {
        let library = Catalog::fixture(50_000);
        let hits = library.search("  TRIo 12 ");
        assert_eq!(hits.artists, ["Trio 12"]);
        assert_eq!(hits.tracks.len(), 3125);
        assert!(hits.tracks.windows(2).all(|items| items[0] < items[1]));
        assert!(library.search("00000trio").tracks.is_empty());
        assert!(library.search("  ").tracks.is_empty());
        assert_eq!(library.search("AURORA").tracks.len(), 6250);
    }
}

/// Manual playlists retain their order. Smart playlists resolve against the current library.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Playlist {
    pub name: String,
    pub tracks: Vec<usize>,
    pub rule: Option<Rule>,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Rule {
    Favorites,
    Minimum(u8),
    Unrated,
    NeverPlayed,
    MostPlayed,
    Recent,
    Search(String),
    Group { mode: MatchMode, rules: Vec<Rule> },
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum MatchMode {
    All,
    Any,
}

impl Playlist {
    pub fn resolve(
        &self,
        saved: &[bool],
        ratings: &[u8],
        plays: &[u32],
        recent: &[usize],
        mut search: impl FnMut(&str) -> Vec<usize>,
    ) -> Vec<usize> {
        match &self.rule {
            None => self.tracks.clone(),
            Some(rule) => rule.resolve(saved, ratings, plays, recent, &mut search),
        }
    }
}

impl Rule {
    pub fn items(&self) -> &[Rule] {
        match self {
            Self::Group { rules, .. } => rules,
            rule => std::slice::from_ref(rule),
        }
    }

    pub fn items_mut(&mut self) -> &mut [Rule] {
        match self {
            Self::Group { rules, .. } => rules,
            rule => std::slice::from_mut(rule),
        }
    }

    fn resolve(
        &self,
        saved: &[bool],
        ratings: &[u8],
        plays: &[u32],
        recent: &[usize],
        search: &mut impl FnMut(&str) -> Vec<usize>,
    ) -> Vec<usize> {
        match self {
            Self::Favorites => (0..saved.len()).filter(|&i| saved[i]).collect(),
            Self::Minimum(score) => (0..ratings.len())
                .filter(|&i| ratings[i] >= *score)
                .collect(),
            Self::Unrated => (0..ratings.len()).filter(|&i| ratings[i] == 0).collect(),
            Self::NeverPlayed => (0..plays.len()).filter(|&i| plays[i] == 0).collect(),
            Self::MostPlayed => {
                let mut ids: Vec<_> = (0..plays.len()).filter(|&i| plays[i] > 0).collect();
                ids.sort_by_key(|&i| std::cmp::Reverse(plays[i]));
                ids
            }
            Self::Recent => recent.to_vec(),
            Self::Search(query) => search(query),
            Self::Group { mode, rules } => {
                // Preserve the first rule's order, including recency and search sorting.
                let mut matches = rules
                    .iter()
                    .map(|rule| rule.resolve(saved, ratings, plays, recent, search));
                let mut seen = std::collections::HashSet::new();
                match mode {
                    MatchMode::Any => matches.flatten().filter(|&id| seen.insert(id)).collect(),
                    MatchMode::All => {
                        let mut ids = matches.next().unwrap_or_default();
                        for other in matches {
                            seen.clear();
                            seen.extend(other);
                            ids.retain(|id| seen.remove(id));
                            if ids.is_empty() {
                                break;
                            }
                        }
                        ids
                    }
                }
            }
        }
    }
}

impl Catalog {
    pub fn rename(&mut self, index: usize, title: String) {
        self.revision = next_revision();
        let track = &mut self.tracks[index];
        track.title_key = title.trim().to_lowercase();
        track.title = title;
    }

    pub fn possible_duplicates(&self, visible: impl Iterator<Item = usize> + Clone) -> Vec<usize> {
        // Within each title and artist, a song's closest duration is a neighbor.
        // Mark both ends of each matching pair, then return the original order.
        let key = |i: usize| (&self.tracks[i].title_key, self.artist_index(i));
        let mut sorted: Vec<_> = visible.clone().collect();
        sorted.sort_unstable_by(|&a, &b| {
            key(a)
                .cmp(&key(b))
                .then_with(|| duration_ms(a).cmp(&duration_ms(b)))
        });
        let mut duplicate = vec![false; self.tracks.len()];
        for pair in sorted.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if a != b && key(a) == key(b) && duration_ms(a).abs_diff(duration_ms(b)) <= 1000 {
                duplicate[a] = true;
                duplicate[b] = true;
            }
        }
        visible.filter(|&i| duplicate[i]).collect()
    }
}

use super::look::{IconTone, PALETTE, SettingsIcon};
use super::{Layout, State, art::PreviewCover, look::Field, navigation, strings::Strings};
use crate::readings::Status;
use girabrani_library::Sort;
use girabrani_themes::Style;
use rune::{Color, El, Icon, ScrollSpec, TextEdit, Tx, col, el, prefs::Prefs, row};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, mpsc},
};

pub(super) const STYLES: [Style; 3] = [Style::Liquid, Style::Material, Style::Miuix];
const MODES: [Option<bool>; 3] = [None, Some(false), Some(true)];
// Storage IDs 0–3 predate the intermediate sizes. Keep them stable across upgrades.
const SIZES: [(&str, f32); 7] = [
    ("", 1.),
    ("100%", 1.),
    ("150%", 1.5),
    ("200%", 2.),
    ("85%", 0.85),
    ("115%", 1.15),
    ("130%", 1.3),
];
const SIZE_ORDER: [usize; 7] = [0, 4, 1, 5, 6, 2, 3];
const STORE_KEY: &str = "demo-v1";
use rune::{
    prefs::{FromPrefsValue, ToPrefsValue},
    rune_json::Value,
};
pub(super) type Snapshot = BTreeMap<String, Value>;
#[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
mod outputs;
mod session;
pub(super) use session::catalog_key;
mod storage;
pub(crate) use storage::Backup;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum ArtworkStyle {
    #[default]
    FullBleed,
    Square,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum PlayerView {
    Classic,
    Vinyl,
    Fullscreen,
    /// A record larger than the window, with an arm that seeks.
    #[default]
    Turntable,
    /// The sleeve flows with the music and can fill the window.
    Fluid,
}

/// How the open player arranges lyrics.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum LyricView {
    #[default]
    Cover,
    /// Centered verses, with the song's small cover below them.
    Verses,
    /// One large verse at a time.
    Cinema,
    /// Verses on the left and the song on the right.
    Panorama,
    /// The cover in the middle, with the verse being sung under it.
    Center,
    /// Cover, controls and verse on one card.
    Card,
    /// The cover fills the window behind the verses.
    Backdrop,
    /// Word cues around the rim of a record.
    Grooves,
    /// Strips of the cover light up as a verse is sung.
    Prism,
    Echo,
    Tide,
    Spotlight,
    Eclipse,
    Film,
    Sunburst,
}

impl LyricView {
    /// Verses run down the middle, at any window size.
    pub(super) fn centered(self) -> bool {
        matches!(self, Self::Verses | Self::Cinema) || self.animated()
    }

    pub(super) fn animated(self) -> bool {
        matches!(
            self,
            Self::Grooves
                | Self::Prism
                | Self::Echo
                | Self::Tide
                | Self::Spotlight
                | Self::Eclipse
                | Self::Film
                | Self::Sunburst
        )
    }

    /// These views have their own artwork layout on a wide stage.
    pub(super) fn custom_art(self) -> bool {
        !self.centered() && self != Self::Cover
    }

    fn available(self, roomy: bool) -> bool {
        let desktop = !cfg!(any(
            target_os = "ios",
            target_os = "android",
            target_env = "ohos"
        ));
        !matches!(self, Self::Panorama | Self::Center) || desktop && roomy
    }
}

// Indices are shared by saved settings, translated labels and picker keys.
pub(super) const LYRIC_VIEWS: &[LyricView] = &[
    LyricView::Cover,
    LyricView::Verses,
    LyricView::Cinema,
    LyricView::Panorama,
    LyricView::Center,
    LyricView::Card,
    LyricView::Backdrop,
    LyricView::Grooves,
    LyricView::Prism,
    LyricView::Echo,
    LyricView::Tide,
    LyricView::Spotlight,
    LyricView::Eclipse,
    LyricView::Film,
    LyricView::Sunburst,
];

const PLAYER_VIEWS: [PlayerView; 5] = [
    PlayerView::Classic,
    PlayerView::Vinyl,
    PlayerView::Fullscreen,
    PlayerView::Turntable,
    PlayerView::Fluid,
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum VideoMode {
    #[default]
    Synced,
    Independent,
}

pub(super) const VIDEO_MODES: [VideoMode; 2] = [VideoMode::Synced, VideoMode::Independent];

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum ArtistPage {
    #[default]
    Spotlight,
    Full,
    AlbumCover,
}

const ARTWORK_STYLES: [ArtworkStyle; 2] = [ArtworkStyle::FullBleed, ArtworkStyle::Square];
const ARTIST_PAGES: [ArtistPage; 3] = [
    ArtistPage::Spotlight,
    ArtistPage::Full,
    ArtistPage::AlbumCover,
];
const BLUR_SCALES: [f32; 4] = [0., 0.5, 1., 1.5];
const DEFAULT_BLUR: usize = 2;
pub(super) const GLASS: std::ops::RangeInclusive<u16> = 0..=100;
const DEFAULT_GLASS: u16 = 50;

#[derive(Default)]
pub(super) struct Settings {
    pub language: usize,
    pub open: bool,
    query: TextEdit,
    pane: Option<Pane>,
    direct_pane: bool,
    overview_scroll: f32,
    picker: Option<Picker>,
    pub dark: Option<bool>,
    pub metal: bool,
    pub detached_search: bool,
    pub fold_to_cover: bool,
    pub artwork: ArtworkStyle,
    pub hide_vinyl: bool,
    pub player_view: PlayerView,
    pub minimal_player: bool,
    pub plain_mini_player: bool,
    pub hide_controls_panel: bool,
    pub solid_player_titlebar: bool,
    pub hide_video: bool,
    pub video_mode: VideoMode,
    pub video_blur: usize,
    pub artist_page: ArtistPage,
    pub album_list: bool,
    blur: Option<usize>,
    pub theme: Option<girabrani_themes::Seed>,
    // Local to the theme editor. Never included in playback or settings snapshots.
    pub theme_draft: crate::pages::theme::Draft,
    pub glass: Option<u16>,
    pub opaque: bool,
    pub reduce_dock_motion: bool,
    pub hide_player_rating: bool,
    /// Android: the player over the lock screen.
    pub lock_screen: bool,
    pub filter: girabrani_library::LibraryFilter,
    lyric_size: usize,
    pub lyric_style: usize,
    pub lyric_view: LyricView,
    pub private_session: bool,
    confirming_reset: bool,
    pub hide_recent: bool,
    pub hide_saved: bool,
    pub hide_discover: bool,
    pub hide_frequent: bool,
    pub hide_lists: bool,
    pub playlist_grid: Option<bool>,
    pub hide_queue: bool,
    /// Zero follows the window. Explicit widths are stored before text scaling.
    pub sidebar_width: usize,
    pub home: super::home_order::HomeOrder,
    pub gains: [i8; 10],
    pub preamp: i8,
    pub tempo_delta: i8,
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    pub device: Option<String>,
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    output_eq: outputs::Profiles,
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    output_rates: BTreeMap<String, u32>,
    pub shuffle_mode: usize,
    pub channel_mode: usize,
    pub replay_gain: usize,
    pub auto_fade: usize,
    pub fade_between_albums: bool,
    pub equal_power: bool,
    pub manual_fade: usize,
    pub limiter: bool,
    pub balance: i8,
    pub width: u8,
    pub reverb: u8,
    pub center_cut: u8,
    pub eq_locked: bool,
    pub offset_ms: i32,
    pub line_only: bool,
    pub hide_romaji: bool,
    pub hide_lyric_notes: bool,
    pub pause_on_select: bool,
    pub current_first: bool,
    pub track_action: usize,
    pub queue_start: usize,
    pub resume_track: bool,
    pub keep_shuffle: bool,
    pub prefer_rare: bool,
    pub random_add: bool,
    pub replace_add: bool,
    pub end_add: bool,
    pub reduce_motion: bool,
    pub auto_lyrics: bool,
    pub online_lyrics: bool,
    pub center_lyrics: bool,
    pub display_remaining: bool,
    pub wave_seek: bool,
    pub skip_silence: bool,
    pub reverse_sort: bool,
    pub secondary_sort: Option<Sort>,
    pub hide_format: bool,
    size: usize,
    pub(super) failed: bool,
    writer: Option<Writer>,
}

impl Settings {
    pub(super) fn choose_player_view(&mut self, tx: &mut Tx) {
        self.picker = Some(Picker::PlayerView);
        let current = format!("player-view-{}", self.player_view as usize);
        tx.scroll_into_view_in("choice-list", current);
    }

    pub(super) fn choose_lyric_view(&mut self) {
        self.picker = Some(Picker::LyricView);
    }

    pub(super) fn choose_order(&mut self) {
        self.picker = Some(Picker::Order);
    }

    // Zero means no second key in both the picker and older snapshots.
    fn secondary_index(&self) -> usize {
        self.secondary_sort.map_or(0, |key| 1 + key as usize)
    }

    pub(super) fn previews_metal(&self) -> bool {
        self.open && matches!(self.picker, Some(Picker::Finish))
    }

    pub fn glass(&self) -> u16 {
        self.glass.unwrap_or(DEFAULT_GLASS)
    }

    pub fn blur_scale(&self) -> f32 {
        BLUR_SCALES[self.blur.unwrap_or(DEFAULT_BLUR)]
    }

    pub fn lyric_scale(&self) -> f32 {
        [1., 1.25, 1.5, 1.75, 2.][self.lyric_size]
    }

    pub(crate) fn adjust_lyric_size(s: &mut State, delta: i32) {
        s.settings.lyric_size = s
            .settings
            .lyric_size
            .saturating_add_signed(delta as isize)
            .min(4);
    }

    #[cfg(feature = "capture")]
    pub(super) fn preview(&mut self, page: &str) {
        self.open = true;
        self.pane = match page {
            "metal" => {
                self.metal = true;
                Some(Pane::Appearance)
            }
            "style-options" | "artwork-options" | "artist-options" | "blur-options"
            | "finish-options" => {
                self.picker = Some(match page {
                    "style-options" => Picker::Style,
                    "finish-options" => Picker::Finish,
                    "artwork-options" => Picker::Artwork,
                    "artist-options" => Picker::Artist,
                    "blur-options" => Picker::Blur,
                    _ => unreachable!(),
                });
                Some(Pane::Appearance)
            }
            "sound" => Some(Pane::Sound),
            "player-options" => Some(Pane::Player),
            "lyric-styles" => {
                self.picker = Some(Picker::LyricStyle);
                Some(Pane::Player)
            }
            "player-views" => {
                self.picker = Some(Picker::PlayerView);
                Some(Pane::Player)
            }
            "library-options" => Some(Pane::Library),
            "sort-options" => {
                self.choose_order();
                Some(Pane::Library)
            }
            "queue-options" => Some(Pane::Queue),
            "settings-search" => {
                self.query = TextEdit::new("AutoEQ");
                None
            }
            _ => unreachable!(),
        };
    }

    #[cfg(any(test, feature = "capture"))]
    pub(super) fn appearance_scene(s: &mut State, style: Style) {
        s.catalog = girabrani_library::Catalog::album();
        s.style = style;
        s.settings.open = true;
        s.settings.pane = Some(Pane::Appearance);
    }

    pub fn scale(&self, system: f32) -> f32 {
        if self.size == 0 {
            system.clamp(0.85, 2.)
        } else {
            SIZES[self.size].1
        }
    }

    /// Desktop always shows a section, starting from Appearance.
    fn shown_pane(&self) -> Pane {
        self.pane.unwrap_or(Pane::Appearance)
    }

    pub(super) fn close(&mut self) {
        self.confirming_reset = false;
        self.open = false;
        self.query = TextEdit::default();
        self.pane = None;
        self.direct_pane = false;
        self.picker = None;
    }

    fn back(&mut self, tx: &mut Tx) {
        tx.blur();
        if std::mem::take(&mut self.confirming_reset) {
            return;
        }
        if self.picker.take().is_some() {
            return;
        }
        if self.pane.take().is_some() && !self.direct_pane {
            tx.scroll_to_instant("preferences-list", 0., self.overview_scroll);
        } else {
            self.close();
        }
    }
}

impl State {
    /// Leaves Settings and the pages opened inside it.
    pub(super) fn close_settings(&mut self) {
        if self.settings.open {
            if self.pages.in_settings > 0 {
                self.pages.clear();
            }
            self.settings.close();
        }
    }
}

// Keep only the newest pending library snapshot while a write is in flight.
struct Writer {
    pending: Arc<Mutex<Option<session::Update>>>,
    wake: mpsc::Sender<()>,
}

impl Writer {
    fn send(&self, update: session::Update) -> Result<(), mpsc::SendError<()>> {
        let mut pending = self.pending.lock().unwrap();
        let wake = pending.is_none();
        update.enqueue(&mut pending);
        if wake {
            self.wake.send(())?;
        }
        Ok(())
    }
}

pub(super) struct Loaded {
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    system_device: Option<String>,
    artwork: crate::pages::covers::Picker,
    dictionary: crate::readings::Dictionary,
    word_sync: crate::lyrics::WordSync,
    designs: crate::pages::design::Designs,
    fonts: crate::pages::fonts::Fonts,
    listener: crate::pages::listener::Listener,
    data: Snapshot,
    baseline: mpsc::Sender<session::Save>,
    writer: Writer,
    lyrics: crate::PerTrack<crate::lyrics::TrackLyrics>,
    failed: bool,
}

pub(super) fn load(handle: rune::AppHandle<State>, mut prefs: Prefs) -> Loaded {
    let key = catalog_key();
    // Saved lyrics get their readings while they are parsed.
    let dictionary = crate::readings::Dictionary::open(prefs.path());
    let word_sync = crate::lyrics::WordSync::open(prefs.path());
    let (data, lyrics) = session::load(&prefs, &key);
    let artwork = crate::pages::covers::Picker::load(&prefs, &data);
    let designs = crate::pages::design::Designs::load(artwork.directory(), &data);
    let fonts = crate::pages::fonts::Fonts::load(artwork.directory(), &data);
    let listener = crate::pages::listener::Listener::load(artwork.directory(), &data);
    let failed = !prefs.is_persistent();
    let (baseline, initial) = mpsc::channel::<session::Save>();
    let (wake, rx) = mpsc::channel();
    let writer = Writer {
        pending: Arc::default(),
        wake,
    };
    let pending = writer.pending.clone();
    // Serialize writes off the UI thread and coalesce rapid changes.
    std::thread::spawn(move || {
        // Capture the restored defaults as well, even on a first launch.
        let Ok(initial) = initial.recv() else { return };
        let mut previous_shared = session::common_settings(&initial.into_snapshot());
        let mut previous = failed;
        while rx.recv().is_ok() {
            let Some(latest) = pending.lock().unwrap().take() else {
                continue;
            };
            let error =
                !latest.write(&mut prefs, &key, &mut previous_shared) || !prefs.is_persistent();
            if error != previous {
                handle.update(move |s, _| s.settings.failed = error);
                previous = error;
            }
        }
    });
    Loaded {
        #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
        system_device: girabrani_platform::Output::default_device(),
        artwork,
        dictionary,
        word_sync,
        designs,
        fonts,
        listener,
        data,
        lyrics,
        baseline,
        writer,
        failed,
    }
}

impl Loaded {
    pub(super) fn apply(self, s: &mut State) {
        // Completing the welcome writes the first preferences snapshot. Existing
        // sessions and windows launched with music go straight to their library.
        s.welcome = (self.data.is_empty() && girabrani_library::local_count() == 0)
            .then_some(crate::welcome::Step::Intro);
        s.restore(&self.data);
        s.pages.artwork = self.artwork;
        s.dictionary = self.dictionary;
        s.word_sync = self.word_sync;
        s.pages.motion.load(&self.data);
        s.player.video.load(&self.data);
        s.pages.designs = self.designs;
        for id in s.pages.motion.take_centered() {
            s.pages.designs.center(id);
        }
        s.pages.fonts = self.fonts;
        s.pages.listener = self.listener;
        s.pages.fonts.apply();
        #[cfg(target_os = "android")]
        s.publish_artwork();
        s.lyrics = self.lyrics;
        s.restore_session(&self.data);
        #[cfg(not(any(target_os = "ios", target_env = "ohos")))]
        if s.player.has_session {
            crate::art::promote(s);
        }
        #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
        s.restore_outputs(&self.data, self.system_device);
        if s.player.has_session
            && !s.status.active()
            && let Some(output) = &s.output
        {
            #[cfg(target_os = "android")]
            output.restore(s.selected, s.player.elapsed(), &s.queue);
            #[cfg(not(target_os = "android"))]
            output.request_in_order(s.selected, false, Some(s.player.elapsed()), &s.queue);
        }
        s.load_embedded_lyrics();
        #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
        s.load_sidecar();
        s.apply_audio_settings();
        let _ = self.baseline.send(session::Save::new(s));
        s.settings.writer = Some(self.writer);
        s.settings.failed = self.failed;
    }
}

impl State {
    fn set_secondary_sort(&mut self, index: usize) {
        self.settings.secondary_sort = index
            .checked_sub(1)
            .and_then(|i| Sort::ALL.get(i).copied())
            .filter(|&key| key != self.order);
    }

    fn panel_settings(&self) -> [(String, Value); 3] {
        let p = &self.settings;
        [
            ("hide_queue".into(), Value::Int(i64::from(p.hide_queue))),
            ("sidebar_width".into(), Value::Int(p.sidebar_width as i64)),
            (
                "playlist_grid".into(),
                Value::Int(p.playlist_grid.map_or(0, |grid| 1 + i64::from(grid))),
            ),
        ]
    }

    pub(super) fn snapshot(&self) -> Snapshot {
        let mut data = BTreeMap::<String, usize>::from([
            ("music_deferred".into(), self.music_deferred as usize),
            ("hide_saved".into(), self.settings.hide_saved as usize),
            ("hide_discover".into(), self.settings.hide_discover as usize),
            ("hide_frequent".into(), self.settings.hide_frequent as usize),
            ("hide_lists".into(), self.settings.hide_lists as usize),
            ("style".into(), self.style as usize),
            ("language".into(), self.settings.language),
            (
                "mode".into(),
                self.settings.dark.map_or(0, |dark| 1 + dark as usize),
            ),
            ("size".into(), self.settings.size),
            ("metal".into(), self.settings.metal as usize),
            (
                "detached_search".into(),
                self.settings.detached_search as usize,
            ),
            ("artwork_style".into(), self.settings.artwork as usize),
            ("hide_vinyl".into(), self.settings.hide_vinyl as usize),
            ("fold_to_cover".into(), self.settings.fold_to_cover as usize),
            ("player_view".into(), self.settings.player_view as usize),
            (
                "minimal_player".into(),
                self.settings.minimal_player as usize,
            ),
            (
                "plain_mini_player".into(),
                self.settings.plain_mini_player as usize,
            ),
            (
                "solid_player_titlebar".into(),
                self.settings.solid_player_titlebar as usize,
            ),
            ("hide_video".into(), self.settings.hide_video as usize),
            ("video_mode".into(), self.settings.video_mode as usize),
            ("video_blur".into(), self.settings.video_blur),
            (
                "hide_controls_panel".into(),
                self.settings.hide_controls_panel as usize,
            ),
            ("artist_page".into(), self.settings.artist_page as usize),
            ("album_list".into(), self.settings.album_list as usize),
            ("blur".into(), self.settings.blur.unwrap_or(DEFAULT_BLUR)),
            ("opaque".into(), self.settings.opaque as usize),
            (
                "theme".into(),
                self.settings.theme.map_or(0, |[hue, saturation]| {
                    1 + usize::from(hue) * 101 + usize::from(saturation)
                }),
            ),
            ("glass".into(), self.settings.glass().into()),
            (
                "reduce_dock_motion".into(),
                self.settings.reduce_dock_motion as usize,
            ),
            ("lock_screen".into(), self.settings.lock_screen as usize),
            (
                "hide_player_rating".into(),
                self.settings.hide_player_rating as usize,
            ),
            ("lyric_size".into(), self.settings.lyric_size),
            ("lyric_style".into(), self.settings.lyric_style),
            ("lyric_view".into(), self.settings.lyric_view as usize),
            (
                "min_rating".into(),
                self.settings.filter.minimum_rating as usize,
            ),
            (
                "min_seconds".into(),
                self.settings.filter.minimum_seconds as usize,
            ),
            ("hide_recent".into(), self.settings.hide_recent as usize),
            ("line_only".into(), self.settings.line_only as usize),
            ("hide_romaji".into(), self.settings.hide_romaji as usize),
            (
                "hide_lyric_notes".into(),
                self.settings.hide_lyric_notes as usize,
            ),
            (
                "pause_on_select".into(),
                self.settings.pause_on_select as usize,
            ),
            ("current_first".into(), self.settings.current_first as usize),
            ("track_action".into(), self.settings.track_action),
            ("limiter".into(), self.settings.limiter as usize),
            ("shuffle_mode".into(), self.settings.shuffle_mode),
            ("channel_mode".into(), self.settings.channel_mode),
            ("replay_gain".into(), self.settings.replay_gain),
            ("auto_fade".into(), self.settings.auto_fade),
            ("equal_power".into(), self.settings.equal_power as usize),
            ("center_cut".into(), self.settings.center_cut as usize),
            (
                "fade_between_albums".into(),
                self.settings.fade_between_albums as usize,
            ),
            ("manual_fade".into(), self.settings.manual_fade),
            (
                "tempo".into(),
                (100 + i16::from(self.settings.tempo_delta)) as usize,
            ),
            ("queue_start".into(), self.settings.queue_start),
            ("resume_track".into(), self.settings.resume_track as usize),
            ("keep_shuffle".into(), self.settings.keep_shuffle as usize),
            ("prefer_rare".into(), self.settings.prefer_rare as usize),
            ("random_add".into(), self.settings.random_add as usize),
            ("replace_add".into(), self.settings.replace_add as usize),
            ("end_add".into(), self.settings.end_add as usize),
            ("reduce_motion".into(), self.settings.reduce_motion as usize),
            ("auto_lyrics".into(), self.settings.auto_lyrics as usize),
            ("online_lyrics".into(), self.settings.online_lyrics as usize),
            ("center_lyrics".into(), self.settings.center_lyrics as usize),
            (
                "display_remaining".into(),
                self.settings.display_remaining as usize,
            ),
            ("hide_format".into(), self.settings.hide_format as usize),
            ("wave_seek".into(), self.settings.wave_seek as usize),
            ("skip_silence".into(), self.settings.skip_silence as usize),
            ("reverse_sort".into(), self.settings.reverse_sort as usize),
            ("sort".into(), self.order as usize),
            ("secondary_sort".into(), self.settings.secondary_index()),
        ]);
        for i in 0..girabrani_library::track_count() {
            data.insert(format!("favorite-{i}"), self.favorites[i] as usize);
            data.insert(format!("rating-{i}"), self.ratings[i] as usize);
        }
        let mut snapshot: Snapshot = data
            .into_iter()
            .chain(self.settings.home.save())
            .map(|(k, n)| (k, Value::Int(n as i64)))
            .collect();
        snapshot.extend(self.panel_settings());
        snapshot.insert("library-v1".into(), self.library_snapshot());
        let p = &self.settings;
        snapshot.insert(
            "effects-v1".into(),
            (p.preamp, p.balance, p.width, p.reverb, p.eq_locked)
                .to_prefs_value()
                .unwrap(),
        );
        let collections: Vec<_> = self
            .pages
            .pinned_collections
            .iter()
            .map(|page| match page {
                crate::library::Page::Artist(name) => format!("artist:{name}"),
                crate::library::Page::Release(i) => format!("release:{i}"),
                _ => page.title(&crate::strings::EN).to_owned(),
            })
            .collect();
        if !collections.is_empty() {
            snapshot.insert(
                "collection-pins".into(),
                collections.to_prefs_value().unwrap(),
            );
        }
        if !self.pages.list_folders.is_empty() {
            let folders: Vec<_> = self.pages.list_folders.iter().collect();
            snapshot.insert(
                "playlist-folders-v1".into(),
                folders.to_prefs_value().unwrap(),
            );
        }
        snapshot
    }

    pub(super) fn restore(&mut self, data: &Snapshot) {
        let get = |key: &str| data.get(key).and_then(usize::from_prefs_value).unwrap_or(0);
        self.music_deferred = get("music_deferred") == 1;
        if self.music_deferred && self.catalog.tracks().is_empty() {
            self.tab = crate::Tab::Home;
        }
        let (preamp, balance, width, reverb, locked) = data
            .get("effects-v1")
            .and_then(<(i8, i8, u8, u8, bool)>::from_prefs_value)
            .unwrap_or_default();
        self.settings.preamp = preamp.clamp(-24, 12);
        self.settings.balance = balance.clamp(-100, 100);
        self.settings.width = width.min(100);
        self.settings.reverb = reverb.min(100);
        self.settings.eq_locked = locked;
        self.settings.hide_saved = get("hide_saved") == 1;
        self.settings.hide_frequent = get("hide_frequent") == 1;
        self.settings.hide_discover = get("hide_discover") == 1;
        self.settings.hide_lists = get("hide_lists") == 1;
        self.settings.playlist_grid = match get("playlist_grid") {
            1 => Some(false),
            2 => Some(true),
            _ => None,
        };
        self.settings.hide_queue = get("hide_queue") == 1;
        self.settings.sidebar_width = get("sidebar_width");
        self.settings.home =
            super::home_order::HomeOrder::restore(get, self.settings.hide_discover);
        if let Some(library) = data.get("library-v1") {
            self.restore_library(library);
        }
        self.pages.reset_folders();
        if let Some(folders) = data
            .get("playlist-folders-v1")
            .and_then(Vec::<(String, String)>::from_prefs_value)
        {
            let names: std::collections::HashSet<_> =
                self.pages.lists.iter().map(|list| &list.name).collect();
            self.pages
                .list_folders
                .extend(folders.into_iter().filter(|(list, folder)| {
                    names.contains(list) && !folder.trim().is_empty() && folder.len() <= 256
                }));
        }
        self.pages.pinned_collections.clear();
        if let Some(pins) = data
            .get("collection-pins")
            .and_then(Vec::<String>::from_prefs_value)
        {
            for title in pins {
                let page = if title == crate::library::ALBUM_TITLE {
                    crate::library::Page::Album
                } else if let Some(id) = title.strip_prefix("release:")
                    && let Ok(i) = id.parse::<usize>()
                    && let Some(&first) = crate::art::release_tracks(i).first()
                {
                    crate::library::Page::Release(first)
                } else if let Some(artist) = title.strip_prefix("artist:")
                    && let Some(name) = self.catalog.artists().find(|&name| name == artist)
                {
                    crate::library::Page::Artist(name)
                } else if let Some(name) = (0..self.catalog.tracks().len())
                    .map(|i| crate::library::album_artist(self, i))
                    .find(|&name| name == title)
                {
                    crate::library::Page::AlbumArtist(name)
                } else {
                    continue;
                };
                if !self.pages.pinned_collections.contains(&page) {
                    self.pages.pinned_collections.push(page);
                }
            }
        }
        self.style = STYLES.get(get("style")).copied().unwrap_or_default();
        self.settings.language = get("language").min(2);
        self.settings.dark = MODES.get(get("mode")).copied().flatten();
        self.settings.size = get("size");
        if self.settings.size >= SIZES.len() {
            self.settings.size = 0;
        }
        self.settings.metal = get("metal") == 1;
        self.settings.hide_vinyl = get("hide_vinyl") == 1;
        self.settings.fold_to_cover = get("fold_to_cover") == 1;
        self.settings.minimal_player = get("minimal_player") == 1;
        self.settings.plain_mini_player = get("plain_mini_player") == 1;
        self.settings.detached_search =
            !data.contains_key("detached_search") || get("detached_search") == 1;
        self.settings.hide_controls_panel = get("hide_controls_panel") == 1;
        self.settings.solid_player_titlebar = get("solid_player_titlebar") == 1;
        self.settings.hide_video = get("hide_video") == 1;
        self.settings.video_mode = VIDEO_MODES
            .get(get("video_mode"))
            .copied()
            .unwrap_or_default();
        self.settings.video_blur = get("video_blur").min(BLUR_SCALES.len() - 1);
        self.settings.player_view = data
            .get("player_view")
            .and_then(usize::from_prefs_value)
            .and_then(|index| PLAYER_VIEWS.get(index))
            .copied()
            .unwrap_or_default();
        self.settings.artwork = ARTWORK_STYLES
            .get(get("artwork_style"))
            .copied()
            .unwrap_or_default();
        self.settings.album_list = get("album_list") == 1;
        self.settings.artist_page = ARTIST_PAGES
            .get(get("artist_page"))
            .copied()
            .unwrap_or_default();
        self.settings.blur = data
            .get("blur")
            .and_then(usize::from_prefs_value)
            .filter(|&i| i < BLUR_SCALES.len());
        self.settings.opaque = get("opaque") == 1;
        self.settings.theme = get("theme")
            .checked_sub(1)
            .map(|packed| [packed / 101, packed % 101].map(|part| part as u16))
            .filter(|&[hue, _]| hue <= 360);
        self.settings.glass = data
            .get("glass")
            .and_then(usize::from_prefs_value)
            .and_then(|glass| u16::try_from(glass).ok())
            .filter(|glass| GLASS.contains(glass));
        self.settings.reduce_dock_motion = get("reduce_dock_motion") == 1;
        self.settings.lock_screen = get("lock_screen") == 1;
        self.settings.hide_player_rating = get("hide_player_rating") == 1;
        self.settings.lyric_size = get("lyric_size").min(4);
        self.settings.lyric_style = get("lyric_style").min(2);
        self.settings.lyric_view = LYRIC_VIEWS
            .get(get("lyric_view"))
            .filter(|view| view.available(true))
            .copied()
            .unwrap_or_default();
        self.settings.filter.minimum_rating = get("min_rating").min(5) as u8;
        self.settings.filter.minimum_seconds = get("min_seconds").min(120) as u32;
        self.settings.hide_recent = get("hide_recent") == 1;
        self.settings.line_only = get("line_only") == 1;
        self.settings.hide_romaji = get("hide_romaji") == 1;
        self.settings.hide_lyric_notes = get("hide_lyric_notes") == 1;
        self.settings.pause_on_select = get("pause_on_select") == 1;
        self.settings.current_first = get("current_first") == 1;
        self.settings.track_action = get("track_action").min(2);
        self.settings.limiter = get("limiter") == 1;
        self.settings.shuffle_mode = get("shuffle_mode").min(4);
        self.settings.channel_mode = get("channel_mode").min(5);
        self.settings.equal_power = get("equal_power") == 1;
        self.settings.center_cut = get("center_cut").min(100) as u8;
        self.settings.replay_gain = get("replay_gain").min(2);
        self.settings.auto_fade = get("auto_fade").min(FADES.len() - 1);
        self.settings.fade_between_albums = get("fade_between_albums") == 1;
        self.settings.manual_fade = get("manual_fade").min(FADES.len() - 1);
        self.settings.tempo_delta = match get("tempo") {
            percent @ 50..=200 => (percent as i16 - 100) as i8,
            _ => 0,
        };
        self.settings.queue_start = get("queue_start").min(2);
        self.settings.resume_track = get("resume_track") == 1;
        self.settings.keep_shuffle = get("keep_shuffle") == 1;
        self.settings.prefer_rare = get("prefer_rare") == 1;
        self.settings.random_add = get("random_add") == 1;
        self.settings.replace_add = get("replace_add") == 1;
        self.settings.end_add = get("end_add") == 1;
        self.settings.reduce_motion = get("reduce_motion") == 1;
        self.settings.auto_lyrics = get("auto_lyrics") == 1;
        self.settings.online_lyrics = get("online_lyrics") == 1;
        self.settings.center_lyrics = get("center_lyrics") == 1;
        self.settings.display_remaining = get("display_remaining") == 1;
        self.settings.wave_seek = get("wave_seek") == 1;
        self.settings.skip_silence = get("skip_silence") == 1;
        self.settings.reverse_sort = get("reverse_sort") == 1;
        self.settings.hide_format = get("hide_format") == 1;
        self.order = Sort::ALL.get(get("sort")).copied().unwrap_or_default();
        self.set_secondary_sort(get("secondary_sort"));
        for i in 0..girabrani_library::track_count() {
            self.favorites[i] = get(&format!("favorite-{i}")) == 1;
            self.ratings[i] = get(&format!("rating-{i}")).min(5) as u8;
        }
    }

    pub(super) fn apply_audio_settings(&mut self) {
        if self.settings.wave_seek
            || self.settings.skip_silence
            || self.settings.player_view == PlayerView::Fluid
        {
            self.prepare_waveform();
        }
        if let Some(output) = &self.output {
            let p = &self.settings;
            #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
            output.set_crossfade(
                FADES[p.auto_fade].0,
                FADES[p.manual_fade].0,
                p.fade_between_albums,
                p.equal_power,
            );
            #[cfg(target_os = "android")]
            girabrani_platform::lock_screen(p.lock_screen, false);
            output.set_effects(girabrani_platform::Effects {
                tempo_delta: p.tempo_delta,
                replay_gain: p.replay_gain,
                channel_mode: p.channel_mode,
                limiter: p.limiter,
                gains: p.gains,
                preamp: p.preamp,
                balance: p.balance,
                width: p.width,
                reverb: p.reverb,
                center_cut: p.center_cut,
            });
        }
        self.update_tempo();
    }

    pub(super) fn save_settings(&mut self) {
        // A private session can start or end in the middle of a song.
        self.listening.tick(
            self.status == girabrani_platform::Status::Playing && !self.settings.private_session,
        );
        self.update_pause_after();
        #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
        self.load_sidecar();
        self.load_online_lyrics();
        self.apply_audio_settings();
        if let Some(writer) = &self.settings.writer
            && writer
                .send(session::Update::Full(Box::new(session::Save::new(self))))
                .is_err()
        {
            self.settings.failed = true;
        }
    }

    pub(super) fn save_panels(&mut self) {
        if let Some(writer) = &self.settings.writer
            && writer
                .send(session::Update::Panels(self.panel_settings()))
                .is_err()
        {
            self.settings.failed = true;
        }
    }

    pub(super) fn change_style(&mut self, style: Style) {
        self.style = style;
        self.save_settings();
    }

    pub(super) fn toggle_favorite(&mut self, i: usize) {
        self.favorites[i] ^= true;
        self.save_settings();
    }

    fn reset_settings(&mut self) {
        #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
        if matches!(self.settings.pane, None | Some(Pane::Sound))
            && (self.settings.device.is_some() || !self.settings.output_rates.is_empty())
        {
            self.settings.output_rates.clear();
            self.choose_device(None);
        }
        if let Some(pane) = self.settings.pane {
            let p = &mut self.settings;
            p.confirming_reset = false;
            match pane {
                Pane::Appearance => {
                    self.style = Style::default();
                    p.dark = None;
                    p.language = 0;
                    p.size = 0;
                    p.metal = false;
                    p.detached_search = true;
                    p.fold_to_cover = false;
                    p.artwork = ArtworkStyle::default();
                    p.hide_vinyl = false;
                    p.artist_page = ArtistPage::default();
                    p.blur = None;
                    p.opaque = false;
                    p.theme = None;
                    p.glass = None;
                    p.reduce_dock_motion = false;
                    p.reduce_motion = false;
                    self.pages.fonts.app = None;
                    self.pages.fonts.apply();
                }
                Pane::Library => {
                    self.order = Sort::default();
                    p.secondary_sort = None;
                    p.reverse_sort = false;
                    p.album_list = false;
                    p.playlist_grid = None;
                    p.filter = Default::default();
                    p.hide_recent = false;
                    p.hide_saved = false;
                    p.hide_frequent = false;
                    p.hide_discover = false;
                    p.hide_lists = false;
                    p.sidebar_width = 0;
                    p.home = Default::default();
                }
                Pane::Sound => {
                    #[cfg(not(any(
                        target_os = "ios",
                        target_os = "android",
                        target_env = "ohos"
                    )))]
                    p.output_eq.clear();
                    p.pause_on_select = false;
                    p.skip_silence = false;
                    p.hide_format = false;
                    p.gains = [0; 10];
                    p.preamp = 0;
                    p.tempo_delta = 0;
                    p.limiter = false;
                    p.channel_mode = 0;
                    p.replay_gain = 0;
                    p.auto_fade = 0;
                    p.fade_between_albums = false;
                    p.equal_power = false;
                    p.manual_fade = 0;
                    p.balance = 0;
                    p.width = 0;
                    p.reverb = 0;
                    p.center_cut = 0;
                    p.eq_locked = false;
                }
                Pane::Player => {
                    p.player_view = PlayerView::default();
                    p.minimal_player = false;
                    p.plain_mini_player = false;
                    p.hide_controls_panel = false;
                    p.solid_player_titlebar = false;
                    p.hide_video = false;
                    p.video_mode = VideoMode::default();
                    p.video_blur = 0;
                    p.offset_ms = 0;
                    p.line_only = false;
                    p.hide_romaji = false;
                    p.hide_lyric_notes = false;
                    p.lyric_size = 0;
                    p.lyric_style = 0;
                    p.lyric_view = LyricView::default();
                    self.pages.fonts.lyrics = None;
                    p.private_session = false;
                    p.hide_player_rating = false;
                    p.lock_screen = false;
                    p.resume_track = false;
                    p.auto_lyrics = false;
                    p.online_lyrics = false;
                    p.center_lyrics = false;
                    p.display_remaining = false;
                    p.wave_seek = false;
                }
                Pane::Queue => {
                    p.current_first = false;
                    p.queue_start = 0;
                    p.track_action = 0;
                    p.keep_shuffle = false;
                    p.shuffle_mode = 0;
                    p.prefer_rare = false;
                    p.random_add = false;
                    p.replace_add = false;
                    p.end_add = false;
                }
            }
            self.save_settings();
            return;
        }
        self.settings = Settings {
            open: true,
            writer: self.settings.writer.take(),
            failed: self.settings.failed,
            ..Settings::default()
        };
        self.order = Sort::default();
        self.pages.fonts.app = None;
        self.pages.fonts.lyrics = None;
        self.pages.fonts.apply();
        self.change_style(Style::default());
    }
}

pub(super) const TUNE: Icon = Icon {
    name: "song-settings",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M3 6h3m5 0h10M3 12h10m5 0h3M3 18h3m5 0h10"/><circle cx="8.5" cy="6" r="2.5"/><circle cx="15.5" cy="12" r="2.5"/><circle cx="8.5" cy="18" r="2.5"/></g>"#,
};

pub(super) fn show_overview(s: &mut State, tx: &mut Tx) {
    tx.blur();
    if s.settings.open {
        s.settings.close();
        tx.scroll_to_instant("preferences-list", 0., 0.);
    }
    s.settings.open = true;
}

pub(super) fn show_library(s: &mut State, tx: &mut Tx) {
    show_overview(s, tx);
    // Edit filters should return to the tab that opened it.
    s.settings.direct_pane = true;
    s.settings.pane = Some(Pane::Library);
    tx.scroll_to_instant("preferences-list", 0., 0.);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pane {
    Appearance,
    Library,
    Sound,
    Player,
    Queue,
}

impl Pane {
    fn title(self, t: &Strings) -> &'static str {
        match self {
            Self::Appearance => t.appearance,
            Self::Library => t.library,
            Self::Sound => t.sound,
            Self::Player => t.player,
            Self::Queue => t.queue,
        }
    }

    fn about(self, t: &Strings) -> &'static str {
        match self {
            Self::Appearance => t.appearance_about,
            Self::Library => t.library_about,
            Self::Sound => t.sound_about,
            Self::Player => t.player_about,
            Self::Queue => t.queue_about,
        }
    }

    const INDEX: [(Self, &'static str, SettingsIcon); 5] = [
        (
            Self::Appearance,
            "appearance",
            SettingsIcon(&PALETTE, IconTone::Violet),
        ),
        (
            Self::Library,
            "library",
            SettingsIcon(&navigation::LIBRARY, IconTone::Rose),
        ),
        (
            Self::Sound,
            "sound",
            SettingsIcon(&super::library::NOTE, IconTone::Mint),
        ),
        (
            Self::Player,
            "player",
            SettingsIcon(&super::controls::PLAY, IconTone::Blue),
        ),
        (
            Self::Queue,
            "queue",
            SettingsIcon(&super::player::LIST, IconTone::Orange),
        ),
    ];

    fn summary(self, s: &State, layout: Layout, t: &Strings) -> std::borrow::Cow<'static, str> {
        match self {
            Self::Appearance => layout.tokens().name,
            Self::Library => return s.sort_label(t),
            Self::Sound if s.catalog.tracks().is_empty() => t.audio_format,
            Self::Sound => t.track_quality(s.selected),
            Self::Player => t.player_views[s.settings.player_view as usize],
            Self::Queue if s.settings.current_first => t.current_first,
            Self::Queue => t.album_order,
        }
        .into()
    }
}

fn caption(value: &str, size: f32, layout: Layout, color: Color) -> El {
    layout.preference_label(value, size, 590., color)
}

pub(super) fn entry(key: &str, title: &str, layout: Layout) -> El {
    button(key, title, layout, rune::Align::Start)
}

pub(super) fn button(key: &str, title: &str, layout: Layout, align: rune::Align) -> El {
    button_row(key, title, layout, align, 590.)
}

fn option_row(key: &str, title: &str, layout: Layout) -> El {
    button_row(key, title, layout, rune::Align::Start, 470.).hover_fill(layout.primary.alpha(0.06))
}

fn button_row(key: &str, title: &str, layout: Layout, align: rune::Align, weight: f32) -> El {
    row()
        .w_full()
        .min_h(layout.row_height())
        .px(16.0)
        .py(if layout.dense { 6. } else { 10. })
        .center_y()
        .gap(12.0)
        .key(key)
        .role("button")
        .focusable(true)
        .press_on_return()
        .label(title)
        .radius(layout.tokens().group_radius)
        .press_fill(layout.accent.alpha(0.14))
        .child(
            layout
                .preference_label(title, layout.row_font(16.), weight, layout.primary)
                .align(align)
                .align_y(rune::Align::Center)
                .grow(1.0)
                .min_w(0.0),
        )
}

pub(super) fn toggle(
    key: &str,
    title: &str,
    active: bool,
    layout: Layout,
    change: fn(&mut Settings),
) -> El {
    layout
        .holds_knob(option_row(key, title, layout), key)
        .role("switch")
        .checked(active)
        .on_press(move |s: &mut State| {
            change(&mut s.settings);
            s.save_settings();
        })
        .child(layout.switch(key, active))
}

fn choice(key: &str, title: &str, selected: bool, layout: Layout) -> El {
    option_row(key, title, layout)
        .role("radio")
        .checked(selected)
        .child(layout.radio(selected))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Picker {
    PlayerView,
    LyricStyle,
    LyricView,
    Order,
    ThenBy,
    Language,
    Action,
    Start,
    ShuffleMode,
    ChannelMode,
    Speed,
    ReplayGain,
    AutoFade,
    ManualFade,
    Style,
    Mode,
    Finish,
    Artwork,
    Artist,
    Blur,
    VideoBlur,
    VideoMode,
    Size,
}

const SPEEDS: [(i8, &str); 5] = [
    (-25, "0.75×"),
    (0, "1×"),
    (25, "1.25×"),
    (50, "1.5×"),
    (100, "2×"),
];

const FADES: [(u32, &str); 10] = [
    (0, ""),
    (250, "250 ms"),
    (500, "500 ms"),
    (1000, "1 s"),
    (2000, "2 s"),
    (3000, "3 s"),
    (5000, "5 s"),
    (10000, "10 s"),
    (12000, "12 s"),
    (15000, "15 s"),
];

impl Picker {
    fn title(self, t: &Strings) -> &'static str {
        match self {
            Self::Style => t.ui_style,
            Self::Order => t.sort,
            Self::ThenBy => t.then_by,
            Self::Language => t.language,
            Self::Action => t.track_action,
            Self::Start => t.queue_start,
            Self::ShuffleMode => t.shuffle_mode,
            Self::ChannelMode => t.channel_mode,
            Self::Speed => t.tempo,
            Self::AutoFade => t.auto_fade,
            Self::ManualFade => t.manual_fade,
            Self::ReplayGain => "ReplayGain",
            Self::Mode => t.theme,
            Self::Finish => t.finish,
            Self::Artwork => t.artwork,
            Self::PlayerView => t.player_view,
            Self::LyricStyle => t.lyric_style,
            Self::LyricView => t.lyric_view,
            Self::Artist => t.artist_page,
            Self::Blur => t.blur,
            Self::VideoBlur => t.video_blur,
            Self::VideoMode => t.video_mode,
            Self::Size => t.text_size,
        }
    }
    fn key(self) -> &'static str {
        match self {
            Self::Style => "choose-style",
            Self::Order => "primary-sort",
            Self::ThenBy => "then-by",
            Self::Language => "choose-language",
            Self::Action => "track-action",
            Self::Start => "queue-start",
            Self::ShuffleMode => "shuffle-mode",
            Self::ChannelMode => "channel-mode",
            Self::Speed => "choose-speed",
            Self::AutoFade => "auto-fade",
            Self::ManualFade => "manual-fade",
            Self::ReplayGain => "replay-gain",
            Self::Mode => "choose-mode",
            Self::Finish => "choose-finish",
            Self::Artwork => "choose-artwork",
            Self::PlayerView => "choose-player-view",
            Self::LyricStyle => "choose-lyric-style",
            Self::LyricView => "choose-lyric-view",
            Self::Artist => "choose-artist-page",
            Self::Blur => "choose-blur",
            Self::VideoBlur => "choose-video-blur",
            Self::VideoMode => "choose-video-mode",
            Self::Size => "text-size",
        }
    }
    fn value(self, index: usize, t: &Strings) -> &'static str {
        match self {
            Self::Style => STYLES[index].tokens(false).name,
            Self::Order => t.order[index],
            Self::ThenBy if index == 0 => t.no_secondary_sort,
            Self::ThenBy => t.order[index - 1],
            Self::Language => [t.mode[0], "Italiano", "English"][index],
            Self::Action => t.actions_song[index],
            Self::Start => t.added_when[index],
            Self::ShuffleMode => t.shuffle_modes[index],
            Self::ChannelMode => t.channels[index],
            Self::Speed => SPEEDS[index].1,
            Self::AutoFade if index == 0 => t.gapless,
            Self::ManualFade if index == 0 => t.replay_modes[0],
            Self::AutoFade | Self::ManualFade => FADES[index].1,
            Self::ReplayGain => t.replay_modes[index],
            Self::Finish => t.finishes[index],
            Self::Mode => t.mode[index],
            Self::Artwork => t.artwork_styles[index],
            Self::PlayerView => t.player_views[index],
            Self::LyricStyle => t.lettering[index],
            Self::LyricView => t.lyric_views[index],
            Self::Artist => t.artist_styles[index],
            Self::Blur | Self::VideoBlur => t.blur_levels[index],
            Self::VideoMode => t.video_modes[index],
            Self::Size if index == 0 => t.mode[0],
            Self::Size => SIZES[index].0,
        }
    }
    fn current(self, s: &State) -> usize {
        match self {
            Self::Style => s.style as usize,
            Self::Order => s.order as usize,
            Self::ThenBy => s.settings.secondary_index(),
            Self::Language => s.settings.language,
            Self::Action => s.settings.track_action,
            Self::Start => s.settings.queue_start,
            Self::ShuffleMode => s.settings.shuffle_mode,
            Self::ChannelMode => s.settings.channel_mode,
            // Fine adjustments between presets leave all five choices unchecked.
            Self::Speed => SPEEDS
                .iter()
                .position(|&(delta, _)| delta == s.settings.tempo_delta)
                .unwrap_or(SPEEDS.len()),
            Self::AutoFade => s.settings.auto_fade,
            Self::ManualFade => s.settings.manual_fade,
            Self::ReplayGain => s.settings.replay_gain,
            Self::Finish => s.settings.metal as usize,
            Self::Mode => MODES
                .iter()
                .position(|&m| m == s.settings.dark)
                .unwrap_or_default(),
            Self::Size => s.settings.size,
            Self::Artwork => s.settings.artwork as usize,
            Self::PlayerView => s.settings.player_view as usize,
            Self::LyricStyle => s.settings.lyric_style,
            Self::LyricView => s.settings.lyric_view as usize,
            Self::Artist => s.settings.artist_page as usize,
            Self::Blur => s.settings.blur.unwrap_or(DEFAULT_BLUR),
            Self::VideoBlur => s.settings.video_blur,
            Self::VideoMode => s.settings.video_mode as usize,
        }
    }
    fn choose(self, s: &mut State, i: usize, tx: &mut Tx) {
        // A new hierarchy or line layout must not morph from the old one.
        if matches!(self, Self::Style | Self::Language | Self::Size) {
            tx.instant();
        }
        match self {
            Self::Style => s.style = STYLES[i],
            Self::Order => {
                s.order = Sort::ALL[i];
                if s.settings.secondary_sort == Some(s.order) {
                    s.settings.secondary_sort = None;
                }
            }
            Self::ThenBy => s.set_secondary_sort(i),
            Self::Language => s.settings.language = i,
            Self::Action => s.settings.track_action = i,
            Self::Start => s.settings.queue_start = i,
            Self::ShuffleMode => s.settings.shuffle_mode = i,
            Self::ChannelMode => s.settings.channel_mode = i,
            Self::Speed => s.settings.tempo_delta = SPEEDS[i].0,
            Self::AutoFade => s.settings.auto_fade = i,
            Self::ManualFade => s.settings.manual_fade = i,
            Self::ReplayGain => s.settings.replay_gain = i,
            Self::Finish => s.settings.metal = i == 1,
            Self::Mode => s.settings.dark = MODES[i],
            Self::Artwork => s.settings.artwork = ARTWORK_STYLES[i],
            Self::PlayerView => {
                s.player.fluid.expanded = false;
                s.settings.player_view = PLAYER_VIEWS[i];
                s.prepare_waveform();
            }
            Self::LyricStyle => s.settings.lyric_style = i,
            Self::LyricView => s.settings.lyric_view = LYRIC_VIEWS[i],
            Self::Artist => s.settings.artist_page = ARTIST_PAGES[i],
            Self::Blur => s.settings.blur = Some(i),
            Self::VideoBlur => s.settings.video_blur = i,
            Self::VideoMode => s.set_video_mode(VIDEO_MODES[i]),
            Self::Size => s.settings.size = i,
        }
        s.settings.picker = None;
        s.save_settings();
    }

    /// Few and short choices sit in the row itself. `None` when they need a list.
    fn segments(self, s: &State, l: Layout, t: &Strings, width: f32) -> Option<El> {
        let (prefix, count) = match self {
            Self::Mode => ("mode", MODES.len()),
            Self::Finish => ("finish", t.finishes.len()),
            Self::Artwork => ("artwork-style", ARTWORK_STYLES.len()),
            Self::Artist => ("artist-page", ARTIST_PAGES.len()),
            Self::Language => ("language", 3),
            Self::Blur => ("blur", BLUR_SCALES.len()),
            Self::VideoBlur => ("video-blur", BLUR_SCALES.len()),
            Self::VideoMode => ("video-mode", VIDEO_MODES.len()),
            Self::LyricStyle => ("lyric-style", t.lettering.len()),
            Self::ReplayGain => ("replay-gain", t.replay_modes.len()),
            Self::Action => ("track-action", t.actions_song.len()),
            Self::Start => ("queue-start", t.added_when.len()),
            _ => return None,
        };
        // Keep the same compact layout when switching language in place.
        // Use the same breakpoints across styles, then check the actual font
        // before committing to a fixed-height Material button group.
        let free = width - 68.;
        let mut stacked = false;
        let languages = [&crate::strings::IT, &crate::strings::EN];
        for strings in languages {
            let letters: usize = (0..count)
                .map(|i| self.value(i, strings).chars().count())
                .sum();
            let room = letters as f32 * 7.6 * l.scale + count as f32 * 28.;
            let name = self.title(strings).chars().count() as f32 * 9.6 * l.scale;
            stacked |= room + name + 16. > free;
            if room > free || stacked && width >= 600. {
                return None;
            }
        }
        let split_pair = stacked && count == 2;
        if l.style == Style::Material {
            let font = l.home_font(rune::TextStyle::new(l.row_font(16.) * l.scale, 470.));
            for strings in languages {
                let widths = (0..count)
                    .map(|i| l.material_segment_width(self.value(i, strings), split_pair));
                let buttons = if split_pair {
                    2. * widths.fold(0., f32::max)
                } else {
                    widths.sum::<f32>()
                };
                let title = if stacked {
                    0.
                } else {
                    rune::text::measure(self.title(strings), &[], font, None)
                        .0
                        .ceil()
                        + 16.
                };
                if buttons + Layout::SEGMENT_GAP * (count - 1) as f32 + title > free {
                    return None;
                }
            }
        }
        let current = self.current(s);
        let choices = (0..count).map(|i| {
            let name = self.value(i, t);
            let choice = l.segment(prefix, name, [i, count], i == current);
            let choice = if l.style == Style::Material {
                // Grow only inside the row's padding, away from adjacent options.
                choice
                    .min_w(l.material_segment_width(name, split_pair))
                    .hit_slop_xy(0., 4.)
            } else if matches!(self, Self::ReplayGain) {
                choice.h(44.).min_w(44.)
            } else {
                // The other styles use a 44-point touch target.
                let extra = if l.style == Style::Liquid { 6. } else { 5. };
                choice.hit_slop_xy(0., extra)
            };
            let choice = match (stacked, count) {
                (true, 2) => choice.w(0.).grow(1.).px(4.),
                (true, _) => choice.grow(1.),
                _ => choice,
            };
            choice
                .key(format!("{prefix}-{i}"))
                .on_press(move |s: &mut State, tx: &mut Tx| self.choose(s, i, tx))
        });
        let name = l.preference_label(self.title(t), l.row_font(16.), 470., l.primary);
        let line = if stacked {
            col()
                .gap(8.)
                .py(if l.dense { 8. } else { 10. })
                .child(name)
                .child(l.segments(choices.collect()).w_full())
        } else {
            row()
                .min_h(if l.dense { 48. } else { 56. })
                .py(if l.dense { 4. } else { 8. })
                .gap(16.)
                .center_y()
                .child(name.grow(1.).min_w(0.))
                .child(l.segments(choices.collect()))
        };
        let line = line.key(self.key()).w_full().px(16.);
        Some(line)
    }

    fn field(self, s: &State, layout: Layout, t: &Strings, width: f32) -> El {
        if let Some(line) = self.segments(s, layout, t, width) {
            return line;
        }
        let field = match self {
            Self::Speed => {
                let speed = format!(
                    "{}×",
                    (100 + i16::from(s.settings.tempo_delta)) as f32 / 100.
                );
                let value = format!("{} · {speed}", t.tempo);
                let label = layout
                    .preference_label(t.tempo, layout.row_font(16.), 470., layout.primary)
                    .min_w(72. * layout.scale);
                let button = layout
                    .speed_button(&speed)
                    .key(self.key())
                    .label(&value)
                    .on_press(move |s: &mut State| s.settings.picker = Some(self));
                return super::pages::tools::adjustment_row(
                    layout,
                    t,
                    "tempo",
                    &value,
                    label,
                    button,
                    |s, d| {
                        s.settings.tempo_delta =
                            (s.settings.tempo_delta + 5 * d as i8).clamp(-50, 100);
                    },
                );
            }
            Self::Style => Field::Style,
            Self::Order | Self::ThenBy => Field::Value,
            Self::Language => Field::Value,
            Self::Mode | Self::Finish | Self::Artwork | Self::Artist => Field::Value,
            Self::PlayerView | Self::LyricStyle | Self::LyricView => Field::Value,
            Self::Size
            | Self::Blur
            | Self::VideoBlur
            | Self::VideoMode
            | Self::Action
            | Self::Start
            | Self::ShuffleMode
            | Self::ChannelMode
            | Self::AutoFade
            | Self::ManualFade
            | Self::ReplayGain => Field::Value,
        };
        layout
            .preference(self.title(t), self.value(self.current(s), t), field, width)
            .key(self.key())
            .on_press(move |s: &mut State, tx: &mut Tx| match self {
                Self::PlayerView => s.settings.choose_player_view(tx),
                _ => s.settings.picker = Some(self),
            })
    }
    fn options(
        self,
        s: &State,
        layout: Layout,
        t: &Strings,
        window_width: f32,
    ) -> impl Iterator<Item = (String, El)> {
        let sorts = Sort::available();
        let (prefix, count) = match self {
            Self::Style => ("theme", STYLES.len()),
            Self::Order => ("order", sorts.len()),
            Self::ThenBy => ("then-order", sorts.len() + 1),
            Self::Language => ("language", 3),
            Self::Action => ("track-action", t.actions_song.len()),
            Self::Start => ("queue-start", t.added_when.len()),
            Self::ShuffleMode => (
                "shuffle-mode",
                if girabrani_library::local_count() == 0 {
                    2
                } else {
                    t.shuffle_modes.len()
                },
            ),
            Self::ChannelMode => ("channel-mode", t.channels.len()),
            Self::Speed => ("speed", SPEEDS.len()),
            Self::AutoFade | Self::ManualFade => (self.key(), FADES.len()),
            Self::ReplayGain => ("replay-gain", t.replay_modes.len()),
            Self::Finish => ("finish", t.finishes.len()),
            Self::Mode => ("mode", MODES.len()),
            Self::Artwork => ("artwork-style", ARTWORK_STYLES.len()),
            Self::PlayerView => ("player-view", PLAYER_VIEWS.len()),
            Self::LyricStyle => ("lyric-style", t.lettering.len()),
            Self::LyricView => ("lyric-view", LYRIC_VIEWS.len()),
            Self::Artist => ("artist-page", ARTIST_PAGES.len()),
            Self::Blur => ("blur", BLUR_SCALES.len()),
            Self::VideoBlur => ("video-blur", BLUR_SCALES.len()),
            Self::VideoMode => ("video-mode", VIDEO_MODES.len()),
            Self::Size => ("size", SIZES.len()),
        };
        let selected = self.current(s);
        (0..count).filter_map(move |position| {
            let i = match self {
                Self::LyricView
                    if !LYRIC_VIEWS[position].available(window_width >= crate::player::ROOMY) =>
                {
                    return None;
                }
                Self::Size => SIZE_ORDER[position],
                Self::Order => sorts[position] as usize,
                Self::ThenBy if position > 0 => {
                    let key = sorts[position - 1];
                    if key == s.order {
                        return None;
                    }
                    1 + key as usize
                }
                _ => position,
            };
            let value = self.value(i, t);
            let title = if s.settings.open
                && s.settings.pane.is_none()
                && s.settings.picker != Some(self)
            {
                format!("{} · {value}", self.title(t))
            } else {
                value.to_owned()
            };
            let key = format!("{prefix}-{i}");
            // Search can return every option on one keystroke. Load artwork
            // and font samples only when their own picker is on screen.
            let checked = i == selected;
            let visual = |preview| layout.visual_choice(&key, &title, preview, checked);
            let option = match self {
                _ if s.settings.picker != Some(self) => choice(&key, &title, checked, layout),
                Self::Style => visual(layout.style_preview(STYLES[i], PreviewCover::current(s))),
                Self::Finish => visual(layout.finish_preview(i == 1)),
                Self::Artwork => {
                    visual(layout.artwork_preview(PreviewCover::current(s), ARTWORK_STYLES[i]))
                }
                Self::Artist => visual(layout.artist_preview(s, ARTIST_PAGES[i])),
                Self::PlayerView => {
                    let preview = layout.player_preview(s, PLAYER_VIEWS[i]);
                    layout.player_choice(&key, &title, preview, checked)
                }
                Self::LyricStyle => layout.lettering_option(&key, &title, i, checked),
                Self::LyricView => {
                    let preview =
                        layout.lyric_view_preview(PreviewCover::current(s), LYRIC_VIEWS[i]);
                    layout.player_choice(&key, &title, preview, checked)
                }
                _ => choice(&key, &title, checked, layout),
            };
            let button = option.on_press(move |s: &mut State, tx: &mut Tx| self.choose(s, i, tx));
            Some((title, button))
        })
    }
}

pub(super) const CLOSE: Icon = Icon {
    name: "song-close",
    view: 24.,
    body: r#"<path d="M6 6l12 12M18 6 6 18" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>"#,
};

fn reverse_sort(s: &State, t: &Strings, layout: Layout) -> El {
    toggle(
        "reverse-sort",
        t.reverse_sort,
        s.settings.reverse_sort,
        layout,
        |p| p.reverse_sort ^= true,
    )
}

pub(super) fn with_picker(
    root: El,
    s: &State,
    cx: &rune::Cx<State>,
    layout: Layout,
    t: &Strings,
    width: f32,
) -> El {
    let Some(picker) = s.settings.picker else {
        return root;
    };
    let layout = if s.player.open && !s.catalog.tracks().is_empty() {
        layout.song_sheet(s.cover_id(s.selected))
    } else {
        layout
    };
    let close = |s: &mut State| s.settings.picker = None;
    // The scroll viewport clips outward outlines at the edges of the picker.
    let inset_focus = |item: El| item.focus_ring(2., -3., cx.focus_color());
    let header = row()
        .center_y()
        .w_full()
        .pl(12.)
        .gap(8.)
        .child(
            caption(picker.title(t), 19., layout, layout.primary)
                .grow(1.)
                .min_w(0.),
        )
        .child(inset_focus(
            layout
                .action(el().key("picker-close"), &CLOSE)
                .focusable(true)
                .role("button")
                .label(t.close)
                .on_press(close),
        ));
    let [top, _, bottom, _] = crate::safe_area(cx);
    let height = (cx.window_height() - top - bottom - 48.).max(80.);
    let mut options = col()
        .key("choice-list")
        .w_full()
        .max_h(height - 20.)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(header);
    let hint = match picker {
        Picker::Artwork => Some(t.artwork_hint),
        Picker::Artist => Some(t.artist_hint),
        _ => None,
    };
    if let Some(hint) = hint {
        options = options.child(
            layout
                .preference_label(hint, 14., 440., layout.secondary)
                .px(12.)
                .pb(8.),
        );
    }
    let mut items = picker
        .options(s, layout, t, cx.window_width())
        .map(|(_, item)| inset_focus(item));
    options = if picker == Picker::PlayerView && layout.scale <= 1.25 {
        // The widest dialog has 540 dp inside its padding. Fit all five across
        // there, otherwise wrap in pairs and center the last card separately.
        let previews = row().key("player-previews").w_full().pb(8.);
        if width >= 592. {
            options.child(previews.gap(10.).children(items.map(|item| item.w(100.))))
        } else {
            let mut pair = || row().gap(12.).children(items.by_ref().take(2));
            options.child(
                previews
                    .flex_wrap()
                    .justify_evenly()
                    .gap(12.)
                    .child(pair())
                    .child(pair())
                    .child(row().w_full().justify_center().children(items)),
            )
        }
    } else if matches!(picker, Picker::LyricView | Picker::PlayerView) {
        // Enlarged labels need room for whole words. Let their measured
        // widths determine how many previews fit per row.
        options.child(
            row()
                .w_full()
                .flex_wrap()
                .justify_center()
                .gap(10.)
                .pb(8.)
                .children(items),
        )
    } else {
        options.children(items)
    };
    if matches!(picker, Picker::Order) {
        if !s.settings.open {
            options = options.child(inset_focus(Picker::ThenBy.field(s, layout, t, width - 52.)));
        }
        options = options.child(inset_focus(reverse_sort(s, t, layout)));
    }
    let focus = if matches!(picker, Picker::Order | Picker::ThenBy) && !s.settings.open {
        "sort"
    } else {
        picker.key()
    };
    root.child(
        layout
            .choice_dialog(options, width, height, cx.is_reduced_motion())
            .pt(top + 16.)
            .pb(bottom + 16.)
            .key("picker")
            .modal(false, close)
            .focus_return(focus)
            .on_background_press(close)
            .on_back_gesture(move |s: &mut State, event, _| {
                if event == rune::BackGestureEvent::Committed {
                    close(s);
                }
                true
            }),
    )
}

fn dock_motion(s: &State, t: &Strings, layout: Layout) -> El {
    toggle(
        "dock-motion",
        t.dock_motion,
        s.settings.reduce_dock_motion,
        layout,
        |p| p.reduce_dock_motion ^= true,
    )
}

fn transparency(s: &State, t: &Strings, layout: Layout) -> El {
    toggle("opaque", t.less_glass, s.settings.opaque, layout, |p| {
        p.opaque ^= true
    })
}

fn show_vinyl(t: &Strings, layout: Layout) -> El {
    toggle("show-vinyl", t.show_vinyl, layout.show_vinyl, layout, |p| {
        p.hide_vinyl ^= true
    })
}

fn fold_to_cover(s: &State, t: &Strings, layout: Layout) -> El {
    toggle(
        "fold-to-cover",
        t.fold_to_cover,
        s.settings.fold_to_cover,
        layout,
        |p| p.fold_to_cover ^= true,
    )
}

fn search_in_bar(s: &State, t: &Strings, layout: Layout) -> El {
    toggle(
        "search-in-bar",
        t.search_in_bar,
        !s.settings.detached_search,
        layout,
        |p| p.detached_search ^= true,
    )
}

/// On a phone one column shows everything. In a window the index has its own column.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Whole,
    Detail,
}

fn open_pane(s: &mut State, pane: Pane, tx: &mut Tx) {
    s.settings.pane = Some(pane);
    s.settings.confirming_reset = false;
    s.settings.query = TextEdit::default();
    tx.blur();
    tx.scroll_to_instant("preferences-list", 0., 0.);
}

/// Every section and page of Settings in one column. A single mark slides to the open one.
fn index(s: &State, l: Layout, t: &Strings) -> El {
    let searching = !s.settings.query.text.trim().is_empty();
    let root = s.pages.stack.first().map(|(route, _)| *route);
    let page = root.filter(|&route| s.pages.in_settings > 0 && super::pages::is_destination(route));
    let shown = (page.is_none() && !searching).then(|| s.settings.shown_pane());
    let mut list = col()
        .key("preferences-index")
        .w_full()
        .grow(1.)
        .min_h(0.)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .scroll_edge_fade(12.)
        .gap(2.)
        .pb(12.);
    for (pane, key, symbol) in Pane::INDEX {
        let link = l
            .index_link(pane.title(t), symbol, shown == Some(pane))
            .key(format!("pane-{key}"))
            .on_press(move |s: &mut State, tx: &mut Tx| {
                if s.pages.in_settings > 0 {
                    s.pages.clear();
                }
                open_pane(s, pane, tx);
            });
        list = list.child(link);
    }
    for group in super::pages::DESTINATIONS {
        list = list.child(l.divider(10.).py(5.));
        for &(route, symbol) in *group {
            let link = l
                .index_link(route.title(t), symbol, page == Some(route))
                .key(format!("settings-{route:?}"))
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    s.pages.clear();
                    s.settings.confirming_reset = false;
                    s.settings.query = TextEdit::default();
                    s.show(route, tx);
                    tx.scroll_into_view(format!("settings-{route:?}"));
                });
            list = list.child(link);
        }
    }
    let asking = s.settings.confirming_reset && s.settings.pane.is_none();
    list = list.child(l.divider(10.).py(5.));
    list.children(if asking {
        vec![
            caption(t.reset_question, 14., l, l.secondary)
                .px(12.)
                .py(6.),
            l.index_link(
                t.reset,
                SettingsIcon(&super::held::TRASH, IconTone::Rose),
                false,
            )
            .key("confirm-reset")
            .on_press(State::reset_settings),
            l.index_link(t.close, SettingsIcon(&CLOSE, IconTone::Neutral), false)
                .key("cancel-reset")
                .on_press(|s: &mut State| s.settings.confirming_reset = false),
        ]
    } else {
        vec![
            l.index_link(
                t.reset,
                SettingsIcon(&super::held::TRASH, IconTone::Rose),
                false,
            )
            .key("reset")
            .on_press(|s: &mut State, tx: &mut Tx| {
                s.settings.pane = None;
                s.settings.confirming_reset = true;
                tx.scroll_into_view("cancel-reset");
            }),
        ]
    })
}

fn looks(s: &State, l: Layout, width: f32) -> El {
    let side = ((width - 16.) / 3.).clamp(44., 88.);
    let cover = PreviewCover::current(s);
    let choices = STYLES
        .into_iter()
        .enumerate()
        .map(|(i, style)| {
            l.look_choice(style, cover, side)
                .key(format!("look-{i}"))
                .on_press(move |s: &mut State| s.change_style(style))
        })
        .collect();
    l.look_picker(choices).key("settings-looks")
}

fn search(s: &State, layout: Layout, t: &Strings) -> El {
    // The global search sits immediately beside this field in a window.
    let mut font = layout.search_font();
    let placeholder = if layout.dense {
        font.size = 15. * layout.scale;
        t.settings
    } else {
        t.search_short
    };
    let field = rune::text_input(&s.settings.query, font)
        .key("settings-query")
        .label(format!("{}, {}", t.search_short, t.settings))
        .single_line()
        .color(layout.primary)
        .placeholder(placeholder, layout.secondary)
        .on_edit(|s: &mut State| {
            s.settings.confirming_reset = false;
            &mut s.settings.query
        });
    layout.search_field(field).key("settings-search").w_full()
}

fn sections(
    s: &State,
    layout: Layout,
    t: &Strings,
    width: f32,
    pane: Option<Pane>,
    part: Part,
    [window_width, available_height]: [f32; 2],
) -> El {
    let mut body = col()
        .key("preferences-list")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .px(if part == Part::Detail { 0. } else { 18. })
        .scroll_edge_fade(12.)
        .gap(10.)
        .pb(12.);
    if pane.is_none() && part != Part::Detail {
        body = body
            .gap(layout.settings_index_gap())
            .child(search(s, layout, t));
    }
    if s.settings.failed {
        body = body.child(caption(t.save_failed, 15.0, layout, layout.primary).key("save-failed"));
    }
    if pane == Some(Pane::Player) {
        body = body.child(
            layout
                .player_view_field(s, t, [width, available_height])
                .key(Picker::PlayerView.key())
                .on_press(|s: &mut State, tx: &mut Tx| s.settings.choose_player_view(tx)),
        );
    } else if let Some(pane) = pane.filter(|_| part == Part::Whole && layout.style == Style::Liquid)
    {
        body = body.child(layout.section_intro(pane.about(t)));
    }
    let query = s.settings.query.text.trim().to_lowercase();
    let overview = pane.is_none() && query.is_empty();
    let mut found = false;
    let mut links = Vec::new();
    for (group, key, symbol) in Pane::INDEX {
        if pane.is_some_and(|p| p != group) {
            continue;
        }
        let name = group.title(t);
        if overview {
            let summary = group.summary(s, layout, t);
            let open = layout
                .preference(name, &summary, Field::Destination(symbol), width)
                .key(format!("pane-{key}"))
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    tx.read_scroll_offset("preferences-list", |s: &mut State, pos, _| {
                        s.settings.overview_scroll = pos.map_or(0., |p| p.offset[1]);
                    });
                    open_pane(s, group, tx);
                });
            links.push(open);
            continue;
        }
        let mut options = Vec::new();
        // Which heading the next options go under.
        let under = std::cell::Cell::new(0);
        // Keep the explanation beside its control even in filtered results.
        let note = std::cell::Cell::new(None::<&'static str>);
        let destinations: &[super::pages::Route] = {
            use super::pages::Route::*;
            match group {
                Pane::Library => &[
                    Home,
                    Library,
                    Folders,
                    Duplicates,
                    Tags(None),
                    Artwork(None),
                ],
                Pane::Sound => &[Processing, Eq, AutoEq, Output],
                Pane::Player => &[Visual, Fonts(super::pages::fonts::Use::Lyrics)],
                Pane::Appearance => &[Theme, Fonts(super::pages::fonts::Use::App)],
                _ => &[],
            }
        };
        let all = query.is_empty() || name.to_lowercase().contains(&query);
        let mut add = |label: &str, item: El| {
            let note = note.take();
            let explained = note.is_some_and(|note| note.to_lowercase().contains(&query));
            if all || label.to_lowercase().contains(&query) || explained {
                let item = match note {
                    Some(note) => col().w_full().child(item).child(
                        layout
                            .preference_label(note, 13., 430., layout.secondary)
                            .w_full()
                            .px(16.)
                            .pb(12.),
                    ),
                    _ => item,
                };
                options.push((under.get(), item));
            }
        };
        match group {
            Pane::Appearance if pane.is_some() => {
                found = true;
                if part == Part::Detail {
                    body = body.child(looks(s, layout, width));
                }
                let rows = [
                    Picker::Style,
                    Picker::Mode,
                    Picker::Finish,
                    Picker::Artwork,
                    Picker::Artist,
                ]
                .into_iter()
                .filter(|&p| p != Picker::Style || part == Part::Whole)
                .filter(|&p| p != Picker::Finish || layout.style.offers_finish())
                .map(|picker| picker.field(s, layout, t, width))
                .chain([show_vinyl(t, layout)])
                .collect();
                body = body
                    .child(
                        layout
                            .settings_group(rows, 16.)
                            .key(format!("appearance-{:?}", layout.style)),
                    )
                    .child(layout.settings_heading(t.display))
                    .child(layout.settings_group(
                        vec![
                            Picker::Size.field(s, layout, t, width),
                            super::pages::fonts::field(
                                s,
                                super::pages::fonts::Use::App,
                                layout,
                                t,
                                width,
                            ),
                            super::pages::theme::field(s, layout, t, width),
                            Picker::Blur.field(s, layout, t, width),
                            Picker::Language.field(s, layout, t, width),
                        ],
                        16.,
                    ));
                if layout.style.offers_detached_search() {
                    body = body
                        .child(
                            layout
                                .settings_heading(t.navigation)
                                .key("navigation-title"),
                        )
                        .child(
                            layout
                                .settings_group(
                                    vec![search_in_bar(s, t, layout), fold_to_cover(s, t, layout)],
                                    16.,
                                )
                                .key("navigation-options"),
                        );
                }
                body = body.child(layout.settings_heading(t.accessibility)).child(
                    layout.settings_group(
                        vec![
                            transparency(s, t, layout),
                            toggle(
                                "reduce_motion",
                                t.reduce_motion,
                                s.settings.reduce_motion,
                                layout,
                                |p| p.reduce_motion ^= true,
                            ),
                            dock_motion(s, t, layout),
                        ],
                        16.,
                    ),
                );
                continue;
            }
            Pane::Appearance => {
                for picker in [
                    Picker::Style,
                    Picker::Mode,
                    Picker::Finish,
                    Picker::Artwork,
                    Picker::Artist,
                    Picker::Language,
                    Picker::Size,
                    Picker::Blur,
                ] {
                    if matches!(picker, Picker::Finish) && !layout.style.offers_finish() {
                        continue;
                    }
                    for (title, button) in picker.options(s, layout, t, window_width) {
                        add(&title, button);
                    }
                }
                add(t.show_vinyl, show_vinyl(t, layout));
                add(t.less_glass, transparency(s, t, layout));
                add(
                    t.reduce_motion,
                    toggle(
                        "reduce_motion",
                        t.reduce_motion,
                        s.settings.reduce_motion,
                        layout,
                        |p| p.reduce_motion ^= true,
                    ),
                );
                add(t.dock_motion, dock_motion(s, t, layout));
                if layout.style.offers_detached_search() {
                    add(t.search_in_bar, search_in_bar(s, t, layout));
                    add(t.fold_to_cover, fold_to_cover(s, t, layout));
                }
            }
            Pane::Library => {
                let filter = s.settings.filter;
                let rating = format!("{} · {}/5", t.minimum, filter.minimum_rating);
                add(
                    t.minimum,
                    super::pages::tools::adjust(layout, t, "min-rating", &rating, |s, delta| {
                        let rating = &mut s.settings.filter.minimum_rating;
                        *rating = (i32::from(*rating) + delta).clamp(0, 5) as u8;
                    }),
                );
                let duration = format!(
                    "{} · {}",
                    t.min_duration,
                    super::player::time(filter.minimum_seconds)
                );
                add(
                    t.min_duration,
                    super::pages::tools::adjust(
                        layout,
                        t,
                        "min-duration",
                        &duration,
                        |s, delta| {
                            let seconds = &mut s.settings.filter.minimum_seconds;
                            *seconds = seconds.saturating_add_signed(delta).min(120);
                        },
                    ),
                );
                if pane.is_some() {
                    let count = s.library_ids().count();
                    let visible = format!(
                        "{} · {count}/{}",
                        t.visible_songs,
                        girabrani_library::track_count()
                    );
                    add(
                        t.visible_songs,
                        caption(&visible, 15., layout, layout.secondary)
                            .px(16.)
                            .py(10.),
                    );
                }
                add(
                    t.recent,
                    toggle("recent", t.recent, !s.settings.hide_recent, layout, |p| {
                        p.hide_recent ^= true
                    }),
                );
                for picker in [Picker::Order, Picker::ThenBy] {
                    if pane.is_some() {
                        add(picker.title(t), picker.field(s, layout, t, width));
                    } else {
                        for (title, item) in picker.options(s, layout, t, window_width) {
                            add(&title, item);
                        }
                    }
                }
                if pane.is_none() {
                    add(t.reverse_sort, reverse_sort(s, t, layout));
                }
                add(
                    t.album_list,
                    toggle(
                        "album-list",
                        t.album_list,
                        s.settings.album_list,
                        layout,
                        |p| p.album_list ^= true,
                    ),
                );
            }
            Pane::Sound => {
                let terms = format!("{} tempo speed velocità", t.tempo);
                add(&terms, Picker::Speed.field(s, layout, t, width));
                add(
                    t.auto_skip_silence,
                    toggle(
                        "auto-skip-silence",
                        t.auto_skip_silence,
                        s.settings.skip_silence,
                        layout,
                        |p| p.skip_silence ^= true,
                    ),
                );
                if girabrani_library::local_count() > 0
                    || !cfg!(any(
                        target_os = "ios",
                        target_os = "android",
                        target_env = "ohos"
                    ))
                {
                    let replay = format!("ReplayGain {}", t.replay_modes.join(" "));
                    add(&replay, Picker::ReplayGain.field(s, layout, t, width));
                }
                under.set(1);
                if !cfg!(any(
                    target_os = "ios",
                    target_os = "android",
                    target_env = "ohos"
                )) {
                    let auto = format!(
                        "{} {} {} crossfade gapless",
                        t.auto_fade, t.gapless, t.fade_between_albums
                    );
                    add(&auto, Picker::AutoFade.field(s, layout, t, width));
                    if s.settings.auto_fade > 0 {
                        add(
                            &auto,
                            toggle(
                                "fade-between-albums",
                                t.fade_between_albums,
                                s.settings.fade_between_albums,
                                layout,
                                |p| p.fade_between_albums ^= true,
                            ),
                        );
                    }
                    let manual = format!("{} {} crossfade", t.manual_fade, t.replay_modes[0]);
                    add(&manual, Picker::ManualFade.field(s, layout, t, width));
                    if s.settings.auto_fade > 0 || s.settings.manual_fade > 0 {
                        add(
                            t.equal_power,
                            toggle(
                                "equal-power",
                                t.equal_power,
                                s.settings.equal_power,
                                layout,
                                |p| p.equal_power ^= true,
                            ),
                        );
                    }
                }
                under.set(2);
                let channels = format!("{} {}", t.channel_mode, t.channels.join(" "));
                add(&channels, Picker::ChannelMode.field(s, layout, t, width));
                add(
                    t.limiter,
                    toggle("limiter", t.limiter, s.settings.limiter, layout, |p| {
                        p.limiter ^= true
                    }),
                );
                for (label, item) in super::pages::tools::effects(s, layout, t) {
                    add(label, item);
                }
                under.set(0);
                add(
                    t.autoplay,
                    toggle(
                        "autoplay",
                        t.autoplay,
                        !s.settings.pause_on_select,
                        layout,
                        |p| p.pause_on_select ^= true,
                    ),
                );
                add(
                    t.format,
                    toggle("format", t.format, !s.settings.hide_format, layout, |p| {
                        p.hide_format ^= true
                    }),
                );
            }
            Pane::Player => {
                if pane.is_none() {
                    for (title, button) in Picker::PlayerView.options(s, layout, t, window_width) {
                        add(&title, button);
                    }
                }
                add(
                    t.minimal_player,
                    toggle(
                        "minimal-player",
                        t.minimal_player,
                        s.settings.minimal_player,
                        layout,
                        |p| p.minimal_player ^= true,
                    ),
                );
                if s.settings.minimal_player {
                    add(
                        t.mini_glass,
                        toggle(
                            "mini-glass",
                            t.mini_glass,
                            !s.settings.plain_mini_player,
                            layout,
                            |p| p.plain_mini_player ^= true,
                        ),
                    );
                }
                #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
                add(
                    t.transparent_titlebar,
                    toggle(
                        "transparent-titlebar",
                        t.transparent_titlebar,
                        !s.settings.solid_player_titlebar,
                        layout,
                        |p| p.solid_player_titlebar ^= true,
                    ),
                );
                if crate::player::video::AVAILABLE {
                    under.set(1);
                    add(
                        t.background_video,
                        toggle(
                            "background-video",
                            t.background_video,
                            !s.settings.hide_video,
                            layout,
                            |p| p.hide_video ^= true,
                        ),
                    );
                    add(t.video_mode, Picker::VideoMode.field(s, layout, t, width));
                    add(t.video_blur, Picker::VideoBlur.field(s, layout, t, width));
                }
                under.set(3);
                note.set(Some(t.private_hint));
                add(
                    t.private_session,
                    toggle(
                        "private-session",
                        t.private_session,
                        s.settings.private_session,
                        layout,
                        |p| p.private_session ^= true,
                    ),
                );
                under.set(0);
                if pane.is_none() || s.settings.player_view == PlayerView::Fullscreen {
                    add(
                        t.controls_panel,
                        toggle(
                            "controls-panel",
                            t.controls_panel,
                            !s.settings.hide_controls_panel,
                            layout,
                            |p| p.hide_controls_panel ^= true,
                        ),
                    );
                }
                if cfg!(any(target_os = "android", feature = "capture")) {
                    under.set(4);
                    note.set(Some(t.lock_hint));
                    add(
                        t.lock_screen,
                        toggle(
                            "lock-screen",
                            t.lock_screen,
                            s.settings.lock_screen,
                            layout,
                            |p| {
                                p.lock_screen ^= true;
                                #[cfg(target_os = "android")]
                                girabrani_platform::lock_screen(p.lock_screen, true);
                            },
                        ),
                    );
                }
                under.set(0);
                add(
                    t.player_rating,
                    toggle(
                        "player-rating",
                        t.player_rating,
                        !s.settings.hide_player_rating,
                        layout,
                        |p| p.hide_player_rating ^= true,
                    ),
                );
                under.set(3);
                add(
                    t.resume_track,
                    toggle(
                        "resume_track",
                        t.resume_track,
                        s.settings.resume_track,
                        layout,
                        |p| p.resume_track ^= true,
                    ),
                );
                under.set(2);
                #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
                if girabrani_library::local_track(0).is_some() {
                    add(
                        t.auto_lyrics,
                        toggle(
                            "auto_lyrics",
                            t.auto_lyrics,
                            s.settings.auto_lyrics,
                            layout,
                            |p| p.auto_lyrics ^= true,
                        ),
                    );
                }
                note.set(Some(t.online_hint));
                add(
                    t.online_lyrics,
                    toggle(
                        "online_lyrics",
                        t.online_lyrics,
                        s.settings.online_lyrics,
                        layout,
                        |p| p.online_lyrics ^= true,
                    ),
                );
                add(
                    t.center_lyrics,
                    toggle(
                        "center_lyrics",
                        t.center_lyrics,
                        s.settings.center_lyrics,
                        layout,
                        |p| p.center_lyrics ^= true,
                    ),
                );
                under.set(0);
                add(
                    t.wave_seek,
                    toggle(
                        "wave-seek",
                        t.wave_seek,
                        s.settings.wave_seek,
                        layout,
                        |p| {
                            p.wave_seek ^= true;
                        },
                    ),
                );
                add(
                    t.display_remaining,
                    toggle(
                        "display_remaining",
                        t.display_remaining,
                        s.settings.display_remaining,
                        layout,
                        |p| p.display_remaining ^= true,
                    ),
                );
                under.set(2);
                let size = format!("{} · {:.0}%", t.lyric_size, s.settings.lyric_scale() * 100.);
                add(
                    t.lyric_size,
                    super::pages::tools::adjust(
                        layout,
                        t,
                        "lyric-size",
                        &size,
                        Settings::adjust_lyric_size,
                    ),
                );
                if pane.is_some() {
                    add(t.lyric_view, Picker::LyricView.field(s, layout, t, width));
                } else {
                    for (title, button) in Picker::LyricView.options(s, layout, t, window_width) {
                        add(&title, button);
                    }
                }
                if pane.is_some() {
                    add(t.lyric_style, Picker::LyricStyle.field(s, layout, t, width));
                } else {
                    for (title, button) in Picker::LyricStyle.options(s, layout, t, window_width) {
                        add(&title, button);
                    }
                }
                let offset = format!("{} · {:+} ms", t.timing, s.settings.offset_ms);
                add(
                    t.timing,
                    super::pages::tools::adjust(layout, t, "offset", &offset, |s, delta| {
                        s.settings.offset_ms =
                            (s.settings.offset_ms + delta * 100).clamp(-5000, 5000);
                    }),
                );
                add(
                    t.word_highlight,
                    toggle(
                        "highlight",
                        t.word_highlight,
                        !s.settings.line_only,
                        layout,
                        |p| p.line_only ^= true,
                    ),
                );
                if s.word_sync.models == Status::Ready {
                    add(
                        t.remove_word_models,
                        entry("remove-word-models", t.remove_word_models, layout)
                            .on_press(State::remove_word_models),
                    );
                }
                if s.dictionary.status == Status::Ready {
                    add(
                        t.romaji,
                        toggle(
                            "show-romaji",
                            t.romaji,
                            !s.settings.hide_romaji,
                            layout,
                            |p| p.hide_romaji ^= true,
                        ),
                    );
                    add(
                        t.remove_dictionary,
                        entry("remove-dictionary", t.remove_dictionary, layout)
                            .on_press(State::remove_dictionary),
                    );
                } else {
                    let value = s.dictionary.status.label(t);
                    add(
                        t.romaji,
                        layout
                            .preference(t.romaji, &value, Field::Value, width)
                            .key("get-dictionary")
                            .on_press(State::download_dictionary),
                    );
                }
            }
            Pane::Queue => {
                add(
                    t.manage,
                    super::pages::Route::Queue.named("edit-queue", t.manage, layout),
                );
                add(
                    t.current_first,
                    toggle(
                        "current-first",
                        t.current_first,
                        s.settings.current_first,
                        layout,
                        |p| p.current_first ^= true,
                    ),
                );
                for (picker, choices) in [
                    (Picker::Action, t.actions_song),
                    (Picker::Start, t.added_when),
                ] {
                    let search = format!("{} {}", picker.title(t), choices.join(" "));
                    add(&search, picker.field(s, layout, t, width));
                }
                under.set(1);
                let shuffle = format!("{} {}", t.shuffle_mode, t.shuffle_modes.join(" "));
                add(&shuffle, Picker::ShuffleMode.field(s, layout, t, width));
                add(
                    t.keep_shuffle,
                    toggle(
                        "keep_shuffle",
                        t.keep_shuffle,
                        s.settings.keep_shuffle,
                        layout,
                        |p| p.keep_shuffle ^= true,
                    ),
                );
                add(
                    t.prefer_rare,
                    toggle(
                        "prefer_rare",
                        t.prefer_rare,
                        s.settings.prefer_rare,
                        layout,
                        |p| p.prefer_rare ^= true,
                    ),
                );
                under.set(2);
                add(
                    t.random_add,
                    toggle(
                        "random_add",
                        t.random_add,
                        s.settings.random_add,
                        layout,
                        |p| p.random_add ^= true,
                    ),
                );
                add(
                    t.replace_add,
                    toggle(
                        "replace_add",
                        t.replace_add,
                        s.settings.replace_add,
                        layout,
                        |p| p.replace_add ^= true,
                    ),
                );
                add(
                    t.end_add,
                    toggle("end_add", t.end_add, s.settings.end_add, layout, |p| {
                        p.end_add ^= true
                    }),
                );
            }
        }
        for &route in destinations {
            // A window already lists these pages beside the section.
            if part == Part::Detail && pane.is_some() && super::pages::is_destination(route) {
                continue;
            }
            let title = route.title(t);
            let terms: &[&str] = match route {
                super::pages::Route::Eq => &[t.bass, t.voice, t.treble, t.bands, t.flat, t.eq_lock],
                super::pages::Route::Home => &[t.frequent, t.favorites, t.explore, t.playlists],
                super::pages::Route::Theme => &[t.app_color, t.glass, t.ui_style],
                #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
                super::pages::Route::Output => &[t.device, "USB", t.sample_rate, "Hz", "Hi-Res"],
                #[cfg(any(target_os = "ios", target_os = "android", target_env = "ohos"))]
                super::pages::Route::Output => &[t.device, "USB"],
                super::pages::Route::Artwork(_) => {
                    &[t.online, "iTunes", t.pick_art, t.missing_covers]
                }
                _ => &[],
            };
            if pane.is_some()
                || title.to_lowercase().contains(&query)
                || terms
                    .iter()
                    .any(|value| value.to_lowercase().contains(&query))
            {
                options.push((3, route.link(&format!("settings-{route:?}"), layout, t)));
            }
        }
        if options.is_empty() {
            continue;
        }
        found = true;
        if pane.is_none() {
            body = body.child(navigation::section(name, layout).key(format!("title-{key}")));
        }
        if pane.is_some() {
            let headings = match group {
                Pane::Player => ["", t.video, t.lyrics, t.listening, t.lock_title],
                Pane::Sound => [t.playback, t.transitions, t.effects, "", ""],
                Pane::Queue => ["", t.shuffle, t.added, "", ""],
                _ => [""; 5],
            };
            for (at, heading) in headings.into_iter().enumerate() {
                let rows: Vec<_> = options
                    .extract_if(.., |(under, ..)| *under == at)
                    .map(|(_, row)| row)
                    .collect();
                if rows.is_empty() {
                    continue;
                }
                if !heading.is_empty() {
                    body = body.child(layout.settings_heading(heading));
                }
                body = body.child(
                    layout
                        .settings_group(rows, 16.)
                        .key(format!("options-{key}-{at}")),
                );
            }
            continue;
        }
        let rows = options.into_iter().map(|(_, row)| row).collect();
        body = body.child(
            layout
                .settings_group(rows, 16.)
                .key(format!("options-{key}")),
        );
    }
    if overview {
        use super::pages::updates::Status;
        if !matches!(
            s.update,
            Status::Idle | Status::Checking | Status::Current | Status::Failed
        ) {
            body = body.child(super::pages::updates::panel(s, layout, t));
        }
        body = body.child(layout.settings_destinations(links).key("settings-links"));
    }
    if pane.is_none()
        && let Some(extra) = super::pages::settings_links(layout, t, &query, width)
    {
        found = true;
        body = body.child(extra.key("settings-extra"));
    }
    if overview || pane.is_some() {
        let reset = if overview { t.reset } else { t.reset_section };
        // Both columns are visible on desktop. Only the one that asked shows the question.
        let asking =
            s.settings.confirming_reset && (part == Part::Whole || s.settings.pane.is_some());
        let control = if asking {
            layout.settings_group(
                vec![
                    caption(t.reset_question, 16., layout, layout.primary)
                        .px(16.)
                        .py(10.),
                    entry("confirm-reset", reset, layout).on_press(State::reset_settings),
                    entry("cancel-reset", t.close, layout)
                        .on_press(|s: &mut State| s.settings.confirming_reset = false),
                ],
                16.,
            )
        } else {
            let key = if part == Part::Detail {
                "reset-section"
            } else {
                "reset"
            };
            entry(key, reset, layout).on_press(move |s: &mut State, tx: &mut Tx| {
                if part == Part::Detail {
                    s.settings.pane = pane;
                }
                s.settings.confirming_reset = true;
                tx.scroll_into_view("cancel-reset");
            })
        };
        body = body.child(control);
    } else if !found {
        body = body.child(caption(t.empty, 16.0, layout, layout.secondary));
    }
    body
}

pub(super) fn page(
    s: &State,
    cx: &rune::Cx<State>,
    layout: Layout,
    t: &Strings,
    width: f32,
    reserved: f32,
    dock: navigation::DockLayout,
) -> El {
    let [top, right, bottom, left] = crate::safe_area(cx);
    let pane = s.settings.pane;
    let title = pane.map_or(t.settings, |p| p.title(t));
    let margin = ((cx.window_width() - left - right - width) / 2.).max(0.);
    let (bottom, reserved) = dock.scroll_insets(bottom, reserved);
    let mut body = sections(
        s,
        layout,
        t,
        width,
        pane,
        Part::Whole,
        [
            cx.window_width(),
            cx.window_height() - top - bottom - reserved,
        ],
    );
    let floats = dock.minimal || dock.shrinks();
    if floats {
        body = dock.scroll_under_dock(body.pb(reserved + 16.), reserved);
    }
    let body = dock.watch_scroll(body);
    let back = |s: &mut State, tx: &mut Tx| s.settings.back(tx);
    let button = layout
        .back_button(t)
        .key("settings-back")
        .press_on_return()
        .on_press(back);
    let heading = layout.preferences_header(title, button, pane.is_some(), width);
    let content = col()
        .key(if pane.is_some() {
            "preferences-detail"
        } else {
            "preferences-overview"
        })
        .w_full()
        .grow(1.)
        .min_h(0.)
        .child(heading)
        .child(body);
    let page = col()
        .key("preferences")
        .transition(rune::Transition::none())
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .pt(if layout.style == Style::Miuix && pane.is_none() {
            top
        } else {
            top + 6.
        })
        .pb(if floats { 0. } else { bottom + reserved + 8. })
        .pl(left + margin)
        .pr(cx.window_width() - left - margin - width)
        .modal_tx(false, back)
        .focus_return("settings")
        .on_back_gesture(move |s: &mut State, event, tx| {
            if event == rune::BackGestureEvent::Committed {
                back(s, tx);
            }
            true
        })
        .child(layout.page_content(content, pane.is_some(), cx.is_reduced_motion()));
    // On Android the root already paints this exact color behind the
    // preferences modal. Only its contents transition between panes.
    if cfg!(target_os = "android") {
        page
    } else {
        page.fill(Color::srgb(layout.tokens().background))
    }
}

/// Settings inside the desktop window. The sidebar and the player stay where they are.
pub(super) fn desktop(
    s: &State,
    cx: &rune::Cx<State>,
    layout: Layout,
    t: &'static Strings,
    [x, width]: [f32; 2],
    dock: navigation::DockLayout,
    reserved: f32,
) -> El {
    let [top, _, bottom, _] = crate::safe_area(cx);
    let layout = Layout {
        dense: true,
        ..layout
    };
    let back = |s: &mut State, tx: &mut Tx| {
        tx.blur();
        let p = &mut s.settings;
        if std::mem::take(&mut p.confirming_reset) || p.picker.take().is_some() {
            return;
        }
        if s.pages.in_settings > 0 {
            s.leave(tx);
        } else {
            p.close();
        }
    };
    let searching = !s.settings.query.text.trim().is_empty();
    let shown = (!searching).then(|| s.settings.shown_pane());
    let side = (width * 0.25).clamp(216., 268.) * layout.scale.clamp(1., 1.3);
    let detail = width - side;
    let column = (detail - 56.).min(780.);
    // Both lists scroll independently under the glass. Reserve space after
    // their last rows so keyboard focus and the reset actions clear the player.
    let floats = (dock.minimal || dock.liquid_glass() && dock.glass < 1.) && dock.mini_height > 0.;
    let viewport = |list: El| {
        if floats && dock.minimal {
            dock.scroll_under_dock(list.pb(reserved + 24.), reserved)
        } else if floats {
            let edge = rune::ScrollFade::strength(reserved);
            list.pb(reserved + 24.)
                .scroll_margin(reserved)
                .scroll_fade(rune::ScrollFade::strength(12.).with_end(edge))
        } else {
            list
        }
    };
    let page = super::desktop::settings_page(s, cx).filter(|_| !searching);
    let index = col()
        .w(side)
        .h_full()
        .px(12.)
        .gap(12.)
        .child(search(s, layout, t))
        .child(viewport(index(s, layout, t)));
    let content = if let Some(route) = page {
        super::pages::in_settings(s, route, cx, layout, t, column, viewport)
    } else {
        let title = shown.map_or(t.search_short, |pane| pane.title(t));
        col()
            .key(shown.map_or_else(
                || "preferences-results".to_owned(),
                |pane| format!("preferences-{}", pane as usize),
            ))
            .w(column)
            .h_full()
            .gap(8.)
            .child(
                row()
                    .min_h(48.)
                    .center_y()
                    .child(layout.settings_title(title).grow(1.).min_w(0.)),
            )
            .child(viewport(sections(
                s,
                layout,
                t,
                column,
                shown,
                Part::Detail,
                [
                    cx.window_width(),
                    cx.window_height() - top - bottom - reserved,
                ],
            )))
    };
    row()
        .key("preferences")
        .transition(rune::Transition::none())
        .absolute(x, 0.)
        .size(width, cx.window_height())
        .pt(top + 12.)
        .pb(if floats {
            bottom
        } else {
            bottom + reserved + 8.
        })
        .on_escape(back)
        .on_back_gesture(move |s: &mut State, event, tx| {
            if event == rune::BackGestureEvent::Committed {
                back(s, tx);
            }
            true
        })
        .child(index)
        .child(
            el().w(1.)
                .h_full()
                .fill(layout.primary.alpha(if layout.style == Style::Liquid {
                    0.08
                } else {
                    0.
                }))
                .inert(),
        )
        .child(
            col()
                .w(detail - 1.)
                .h_full()
                .pl(28.)
                .child(crate::look::entering(content, [0., 12.])),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{album_runtime, tap};

    #[test]
    fn speed_presets_and_fine_adjustments_share_one_control() {
        for style in STYLES {
            let mut rt = album_runtime(360., 780., 1.);
            rt.update(move |s, _| s.style = style);
            rt.frame(0.016);
            tap(&mut rt, "settings");
            tap(&mut rt, "pane-sound");
            assert!(rt.find("speed-2").is_none());
            tap(&mut rt, "tempo-1");
            assert_eq!(rt.state.settings.tempo_delta, 5);
            tap(&mut rt, "choose-speed");
            assert!(Picker::Speed.current(&rt.state) >= SPEEDS.len());
            tap(&mut rt, "speed-2");
            assert!(rt.state.settings.picker.is_none());
            assert_eq!(rt.state.settings.tempo_delta, 25);
            tap(&mut rt, "tempo--1");
            assert_eq!(rt.state.settings.tempo_delta, 20);
        }
    }

    #[test]
    fn closing_settings_restores_the_library_scroll_position() {
        for width in [390., 1280.] {
            let mut rt = album_runtime(width, 630., 1.);
            rt.update(|s, tx| {
                s.query = TextEdit::default();
                tx.scroll_to_instant("viewport", 0., 180.);
            });
            rt.frame(0.005);
            let before = rt.scroll_offset_f64("viewport").unwrap().1;
            assert!(before > 0.);
            crate::tests::open_settings(&mut rt);
            tap(&mut rt, "pane-sound");
            assert!(rt.find("settings-AutoEq").is_some());
            if width < 1080. {
                tap(&mut rt, "settings-back");
                tap(&mut rt, "settings-back");
            } else {
                tap(&mut rt, "tab-library");
            }
            assert!(!rt.state.settings.open);
            assert_eq!(rt.scroll_offset_f64("viewport").unwrap().1, before);
        }
    }

    #[test]
    fn animated_panes_replace_outgoing_rows_and_restore_overview_scroll() {
        for style in STYLES {
            let mut rt = album_runtime(390., 720., 1.);
            rt.set_system_reduced_motion(false);
            rt.core_mut().enable_motion_needs_cause();
            rt.update(move |s, tx| {
                s.style = style;
                show_overview(s, tx);
            });
            rt.frame(0.016);
            rt.update(|_, tx| tx.scroll_to_instant("preferences-list", 0., 88.));
            rt.frame(0.016);
            let before = rt.scroll_offset_f64("preferences-list").unwrap().1;
            assert!(before > 0.);
            tap(&mut rt, "pane-player");
            rt.frame(0.06);
            assert!(rt.state.settings.pane == Some(Pane::Player));
            assert!(
                !rt.elements()
                    .iter()
                    .any(|e| e.exiting && e.key.as_deref() == Some("pane-player"))
            );
            for _ in 0..30 {
                rt.frame(0.016);
            }
            tap(&mut rt, "settings-back");
            rt.frame(0.06);
            assert!(
                !rt.elements()
                    .iter()
                    .any(|e| e.exiting && e.key.as_deref() == Some("private-session"))
            );
            assert_eq!(rt.scroll_offset_f64("preferences-list").unwrap().1, before);
        }
    }

    #[test]
    fn metal_is_a_saved_liquid_finish_independent_of_style() {
        let mut rt = album_runtime(390., 844., 1.);
        rt.update(|s, _| {
            s.style = Style::Liquid;
            s.sync_playback(1, girabrani_platform::Status::Paused, 8500);
        });
        rt.frame(0.016);
        tap(&mut rt, "settings");
        tap(&mut rt, "pane-appearance");
        tap(&mut rt, "choose-finish");
        tap(&mut rt, "finish-1");
        let value = |picker: Picker| picker.value(picker.current(&rt.state), &crate::strings::IT);
        assert_eq!(value(Picker::Style), "Liquid Glass");
        assert_eq!(value(Picker::Finish), "Liquid Metal");
        let mut restored = State::default();
        restored.restore(&rt.state.snapshot());
        assert_eq!(restored.style, Style::Liquid);
        assert!(restored.settings.metal);
        for key in ["theme-1", "theme-2"] {
            tap(&mut rt, "choose-style");
            assert!(rt.find("theme-metal").is_none());
            tap(&mut rt, key);
            assert!(rt.find("choose-finish").is_none());
        }
        tap(&mut rt, "choose-style");
        tap(&mut rt, "theme-0");
        assert!(rt.state.settings.metal);
        tap(&mut rt, "choose-finish");
        tap(&mut rt, "finish-0");
        assert!(!rt.state.settings.metal);
        tap(&mut rt, "settings-back");
        rt.update(|s, _| s.settings.query = TextEdit::new("metal"));
        rt.frame(0.016);
        tap(&mut rt, "finish-1");
        assert!(rt.state.settings.metal);
        assert_eq!((rt.state.selected, rt.state.player.elapsed()), (1, 8500));
    }

    #[test]
    fn search_and_panes_preserve_the_playback_and_library_filter() {
        let mut rt = album_runtime(430.0, 840.0, 1.0);
        rt.update(|s, _| s.sync_playback(1, girabrani_platform::Status::Paused, 8500));
        rt.frame(0.016);
        tap(&mut rt, "settings");
        tap(&mut rt, "pane-appearance");
        tap(&mut rt, "choose-style");
        tap(&mut rt, "theme-2");
        tap(&mut rt, "choose-mode");
        tap(&mut rt, "mode-2");
        assert_eq!(rt.state.settings.dark, Some(true));
        tap(&mut rt, "settings-back");
        rt.update(|s, _| s.settings.query = TextEdit::new("priva"));
        rt.frame(0.016);
        tap(&mut rt, "private-session");
        assert!(rt.state.settings.private_session);
        rt.update(|s, _| s.settings.query = TextEdit::new("mATerial"));
        rt.frame(0.016);
        assert!(rt.find("theme-2").is_none());
        tap(&mut rt, "theme-1");
        assert_eq!(rt.state.style, Style::Material);
        assert!(rt.back_gesture(rune::BackGestureEvent::Committed));
        rt.frame(0.016);
        assert!(!rt.state.settings.open);
        assert_eq!(rt.state.query.text, "echo park");
        assert_eq!((rt.state.selected, rt.state.player.elapsed()), (1, 8500));
    }

    #[test]
    fn overview_reports_current_preferences_in_both_languages() {
        let mut rt = album_runtime(440., 956., 1.);
        for (language, t, view, current_first) in [
            (1, &crate::strings::IT, PlayerView::Turntable, false),
            (2, &crate::strings::EN, PlayerView::Fullscreen, true),
        ] {
            rt.update(move |s, tx| {
                s.style = Style::Material;
                s.settings.language = language;
                s.settings.player_view = view;
                s.settings.current_first = current_first;
                show_overview(s, tx);
            });
            rt.frame(0.016);
            let tree = rt.accessibility_tree();
            for (key, title, summary) in [
                (
                    "pane-appearance",
                    t.appearance,
                    Style::Material.tokens(false).name,
                ),
                ("pane-library", t.library, rt.state.sort_label(t).as_ref()),
                ("pane-sound", t.sound, t.track_quality(rt.state.selected)),
                ("pane-player", t.player, t.player_views[view as usize]),
                (
                    "pane-queue",
                    t.queue,
                    if current_first {
                        t.current_first
                    } else {
                        t.album_order
                    },
                ),
            ] {
                let (_, node) = tree
                    .nodes
                    .iter()
                    .find(|(_, n)| n.author_id() == Some(key))
                    .unwrap();
                assert_eq!(
                    node.label().unwrap(),
                    format!("{title}, {summary}"),
                    "{key}"
                );
            }
        }
    }

    #[test]
    fn material_segments_fit_both_languages_and_keep_selection_stable() {
        for width in [440., 1440.] {
            let mut rt = album_runtime(width, 956., 1.);
            for language in [1, 2] {
                rt.update(move |s, _| {
                    Settings::appearance_scene(s, Style::Material);
                    s.settings.language = language;
                    s.settings.dark = None;
                });
                rt.frame(0.016);
                let elements = rt.elements();
                for key in ["blur-0", "blur-1", "blur-2", "blur-3"] {
                    let [x, _, w, h] = rt.presented(key).unwrap().0;
                    let label = elements
                        .iter()
                        .find(|e| e.key.as_deref() == Some("segment-name") && e.path.contains(key))
                        .unwrap();
                    let [left, _, text_width, text_height] = label.rect;
                    assert!(left >= x + 10. && left + text_width <= x + w - 10., "{key}");
                    assert!(text_height < 24. && h == 40., "{key}");
                }
                let positions = |rt: &rune::Runtime<State>| {
                    ["mode-0", "mode-1", "mode-2"].map(|key| rt.presented(key).unwrap().0)
                };
                let before = positions(&rt);
                crate::tests::touch_edge(&mut rt, "mode-2", 23.);
                assert_eq!(rt.state.settings.dark, Some(true));
                assert_eq!(positions(&rt), before);
            }
        }
        let mut rt = album_runtime(320., 820., 2.);
        rt.update(|s, _| Settings::appearance_scene(s, Style::Material));
        rt.frame(0.016);
        assert!(rt.find("mode-0").is_none());
        tap(&mut rt, "choose-mode");
        assert!(rt.state.settings.picker == Some(Picker::Mode));
    }

    #[test]
    fn stacked_artwork_buttons_split_the_row_evenly() {
        for style in STYLES {
            let mut rt = album_runtime(320., 640., 1.);
            rt.update(move |s, _| Settings::appearance_scene(s, style));
            rt.frame(0.016);
            let [left, _, width, _] = rt.presented("choose-artwork").unwrap().0;
            let [first, _, a, _] = rt.presented("artwork-style-0").unwrap().0;
            let [second, _, b, _] = rt.presented("artwork-style-1").unwrap().0;
            assert!((a - b).abs() < 1.);
            assert!(((first - left) - (left + width - second - b)).abs() < 1.);
            assert!(first + a <= second);
        }
    }

    #[test]
    fn settings_controls_keep_the_player_and_back_stack_in_sync() {
        for style in STYLES {
            let mut rt = album_runtime(360., 780., 1.);
            rt.update(move |s, _| {
                s.style = style;
                s.sync_playback(1, girabrani_platform::Status::Paused, 8500);
            });
            rt.frame(0.016);
            tap(&mut rt, "settings");
            tap(&mut rt, "pane-appearance");
            tap(&mut rt, "choose-style");
            assert!(rt.back_gesture(rune::BackGestureEvent::Committed));
            rt.frame(0.016);
            assert!(rt.state.settings.picker.is_none());
            assert!(rt.state.settings.pane == Some(Pane::Appearance));
            tap(&mut rt, "choose-artwork");
            tap(&mut rt, "artwork-style-1");
            tap(&mut rt, "choose-artist-page");
            tap(&mut rt, "artist-page-2");
            assert!(!rt.state.settings.hide_vinyl);
            rt.update(|_, tx| tx.scroll_center_in("preferences-list", "show-vinyl"));
            rt.frame(0.016);
            tap(&mut rt, "show-vinyl");
            assert!(rt.state.settings.hide_vinyl);
            rt.update(|_, tx| tx.scroll_center_in("preferences-list", "choose-blur"));
            rt.frame(0.016);
            // Four choices do not fit a phone this narrow, so they open as a list.
            tap(&mut rt, "choose-blur");
            tap(&mut rt, "blur-1");
            if style.offers_detached_search() {
                rt.update(|_, tx| tx.scroll_center_in("preferences-list", "search-in-bar"));
                rt.frame(0.016);
                tap(&mut rt, "search-in-bar");
                assert!(rt.state.settings.detached_search);
                assert!(!rt.state.settings.fold_to_cover);
                rt.update(|_, tx| tx.scroll_center_in("preferences-list", "fold-to-cover"));
                rt.frame(0.016);
                tap(&mut rt, "fold-to-cover");
                assert!(rt.find("tab-search").unwrap().0 > rt.find("tab-library").unwrap().0);
            } else {
                assert!(rt.find("search-in-bar").is_none());
            }
            let mut restored = State::default();
            restored.restore(&rt.state.snapshot());
            assert_eq!(restored.settings.fold_to_cover, style == Style::Liquid);
            assert_eq!(
                restored.settings.detached_search,
                style.offers_detached_search()
            );
            assert!(restored.settings.artwork == ArtworkStyle::Square);
            assert!(restored.settings.hide_vinyl);
            assert!(restored.settings.artist_page == ArtistPage::AlbumCover);
            assert_eq!(restored.settings.blur_scale(), 0.5);
            rt.update(|_, tx| tx.scroll_center_in("preferences-list", "opaque"));
            rt.frame(0.016);
            tap(&mut rt, "opaque");
            assert!(rt.state.settings.opaque);
            rt.update(|_, tx| tx.scroll_center_in("preferences-list", "text-size"));
            rt.frame(0.016);
            tap(&mut rt, "text-size");
            tap(&mut rt, "size-3");
            assert_eq!(rt.state.settings.size, 3);
            tap(&mut rt, "expand");
            assert!(rt.state.player.open);
            tap(&mut rt, "collapse");
            assert!(!rt.state.player.open && rt.state.settings.open);
            tap(&mut rt, "tab-home");
            assert!(!rt.state.settings.open && rt.state.tab == navigation::Tab::Home);
            tap(&mut rt, "tab-search");
            assert!(rt.state.tab == navigation::Tab::Search);
            assert_eq!(
                rt.find("selection").is_none(),
                style.offers_detached_search()
            );
            tap(&mut rt, "settings");
            assert!(rt.state.settings.open);
            assert_eq!(
                rt.find("selection").is_none(),
                style.offers_detached_search()
            );
            assert_eq!((rt.state.selected, rt.state.player.elapsed()), (1, 8500));
        }
    }

    #[test]
    fn narrow_settings_title_fits_beside_back_at_large_text_sizes() {
        for style in STYLES {
            let mut rt = album_runtime(320., 820., 2.);
            rt.update(move |s, _| {
                Settings::appearance_scene(s, style);
                s.settings.language = 2;
            });
            rt.frame(0.016);
            let [_, y, _, _] = rt.presented("preferences-list").unwrap().0;
            assert!(y < 90., "wrapped Appearance heading in {style:?}: {y}");
        }
    }

    #[test]
    fn phone_index_opens_style_previews_on_demand_at_both_text_sizes() {
        for style in STYLES {
            for (width, height, scale) in [(440., 956., 1.), (360., 840., 2.)] {
                let mut rt = album_runtime(width, height, scale);
                rt.update(move |s, tx| {
                    s.style = style;
                    s.settings.language = 1;
                    show_overview(s, tx);
                });
                rt.frame(0.016);
                assert!(rt.find("settings-looks").is_none());
                assert!(rt.find("choose-style").is_none());
                let [_, y, _, h] = rt.presented("settings-search").unwrap().0;
                assert!(
                    y < 100.,
                    "oversized fixed heading for {style:?} at {scale}×: {y}"
                );
                let mut bottom = y + h;
                for (_, key, _) in Pane::INDEX {
                    let [x, y, w, h] = rt.presented(&format!("pane-{key}")).unwrap().0;
                    assert!(
                        x >= 0. && x + w <= width && y >= bottom && h >= 48.,
                        "{key}"
                    );
                    bottom = y + h;
                }
                if scale == 1. {
                    assert!(bottom <= rt.presented("dock").unwrap().0[1]);
                    let frame = |key| rt.presented(key).unwrap().0;
                    let [_, first, _, _] = frame("settings-Home");
                    let [_, stats, _, height] = frame("settings-Stats");
                    let [_, audio, _, _] = frame("settings-Eq");
                    let gap = match style {
                        Style::Material => 18.,
                        Style::Liquid => 16.,
                        Style::Miuix => 12.,
                    };
                    assert!(first - bottom >= gap && audio - (stats + height) >= gap);
                    let [_, back, _, back_height] = frame("settings-back");
                    assert!(back + back_height <= y);
                }
                crate::tests::touch_edge(&mut rt, "pane-appearance", 0.);
                rt.update(|_, tx| tx.focus("choose-style", true));
                rt.frame(0.016);
                rt.key(rune::KeyEvent {
                    key: rune::Key::Enter,
                    mods: Default::default(),
                });
                rt.frame(0.016);
                assert!(rt.state.settings.picker == Some(Picker::Style));
                for i in 0..STYLES.len() {
                    assert!(rt.find(&format!("theme-{i}")).is_some());
                }
            }
        }
    }

    #[test]
    fn one_mark_moves_through_the_index_without_shifting_rows() {
        let mut rt = album_runtime(1280., 820., 1.);
        rt.update(|s, tx| {
            s.style = Style::Material;
            show_overview(s, tx);
        });
        rt.frame(0.016);
        let keys = [
            "pane-appearance",
            "pane-library",
            "pane-sound",
            "pane-queue",
        ];
        let mut initial = None;
        for key in keys {
            tap(&mut rt, key);
            rt.frame(0.25);
            let elements = rt.elements();
            let rows = keys.map(|name| {
                elements
                    .iter()
                    .find(|e| e.key.as_deref() == Some(name))
                    .unwrap()
            });
            let rects = rows.map(|row| row.rect);
            assert_eq!(rects, *initial.get_or_insert(rects));
            let marks: Vec<_> = elements
                .iter()
                .filter(|e| e.key.as_deref() == Some("index-mark"))
                .collect();
            assert_eq!(marks.len(), 1);
            assert!(marks[0].path.contains(key), "{key}: {}", marks[0].path);
        }
    }

    #[test]
    fn desktop_settings_keep_the_sidebar_and_show_both_panes() {
        for style in STYLES {
            let mut rt = album_runtime(1180., 760., 1.);
            rt.update(move |s, _| {
                s.style = style;
                s.sync_playback(1, girabrani_platform::Status::Paused, 8500);
            });
            rt.frame(0.016);
            crate::tests::open_settings(&mut rt);
            for key in ["desktop-sidebar", "pane-sound", "look-0", "play"] {
                assert!(rt.find(key).is_some(), "{key}");
            }
            assert!(rt.find("desktop-queue").is_none());
            tap(&mut rt, "look-1");
            assert_eq!(rt.state.style, Style::Material);
            // The index stays put while the section beside it changes.
            tap(&mut rt, "pane-sound");
            assert!(rt.find("limiter").is_some() && rt.find("look-0").is_none());
            tap(&mut rt, "pane-queue");
            assert!(rt.find("current-first").is_some());
            rt.update(|_, tx| tx.scroll_center_in("preferences-list", "reset-section"));
            rt.frame(0.016);
            tap(&mut rt, "reset-section");
            assert!(rt.state.settings.pane == Some(Pane::Queue));
            assert!(rt.state.settings.confirming_reset);
            rt.update(|_, tx| tx.scroll_center_in("preferences-list", "cancel-reset"));
            rt.frame(0.016);
            tap(&mut rt, "cancel-reset");
            // Resetting everything asks in the index, never in the open section.
            rt.update(|_, tx| tx.scroll_center_in("preferences-index", "reset"));
            rt.frame(0.016);
            tap(&mut rt, "reset");
            assert!(rt.state.settings.pane.is_none() && rt.state.settings.confirming_reset);
            assert!(rt.back_gesture(rune::BackGestureEvent::Committed));
            rt.frame(0.016);
            assert!(rt.state.settings.open && !rt.state.settings.confirming_reset);
            rt.update(|s, _| s.settings.query = TextEdit::new("limit"));
            rt.frame(0.016);
            assert!(rt.find("limiter").is_some() && rt.find("pane-sound").is_some());
            tap(&mut rt, "desktop-favorites");
            assert!(!rt.state.settings.open);
            assert!(rt.find("desktop-queue").is_some());
            assert_eq!((rt.state.selected, rt.state.player.elapsed()), (1, 8500));
        }
    }

    #[test]
    fn desktop_settings_scroll_behind_glass_and_end_above_the_player() {
        for opaque in [false, true] {
            let mut rt = album_runtime(1360., 680., 1.);
            rt.update(move |s, _| {
                s.style = Style::Liquid;
                s.settings.opaque = opaque;
                s.sync_playback(1, girabrani_platform::Status::Paused, 8500);
                s.settings.open = true;
            });
            rt.frame(0.016);
            let [_, dock, _, height] = rt.presented("dock").unwrap().0;
            let check = |rt: &rune::Runtime<State>, key| {
                let [_, y, _, h] = rt.presented(key).unwrap().0;
                if opaque {
                    assert!(y + h <= dock, "{key}");
                } else {
                    assert!(y + h >= dock + height, "{key}");
                }
            };
            check(&rt, "preferences-index");
            check(&rt, "preferences-list");
            rt.update(|_, tx| tx.scroll_to_instant("preferences-index", 0., 10000.));
            rt.frame(0.016);
            let [_, y, _, h] = rt.presented("reset").unwrap().0;
            assert!(y + h <= dock);
            rt.update(|s, tx| s.show(crate::pages::Route::About, tx));
            rt.frame(0.016);
            check(&rt, "page-body");
        }
    }

    #[test]
    fn a_window_opens_every_settings_page_beside_the_index() {
        use crate::pages::{DESTINATIONS, Route};
        let mut rt = album_runtime(1280., 820., 1.);
        rt.update(|s, _| s.sync_playback(1, girabrani_platform::Status::Paused, 8500));
        crate::tests::open_settings(&mut rt);
        for &(route, ..) in DESTINATIONS.iter().copied().flatten() {
            let key = format!("settings-{route:?}");
            rt.update({
                let key = key.clone();
                move |_, tx| tx.scroll_center_in("preferences-index", key)
            });
            rt.frame(0.016);
            tap(&mut rt, &key);
            assert_eq!(rt.state.pages.current(), Some(route));
            for shown in ["desktop-sidebar", "preferences-index", "page-body", "play"] {
                assert!(rt.find(shown).is_some(), "{shown} beside {route:?}");
            }
            assert!(
                rt.find("secondary-page").is_none(),
                "{route:?} covers the app"
            );
            assert!(
                rt.find("page-back").is_none(),
                "{route:?} is already in the index"
            );
        }
        // A page inside a page can go back. Escape leaves one level at a time.
        rt.update(|s, tx| {
            s.pages.clear();
            s.show(Route::Library, tx);
        });
        rt.frame(0.016);
        tap(&mut rt, "page-Duplicates");
        assert!(rt.find("page-back").is_some());
        tap(&mut rt, "page-back");
        assert_eq!(rt.state.pages.current(), Some(Route::Library));
        rt.update(|_, tx| tx.scroll_to_instant("preferences-index", 0., 0.));
        rt.frame(0.016);
        tap(&mut rt, "pane-sound");
        assert!(rt.state.pages.current().is_none());
        assert!(rt.find("limiter").is_some());
        // Short choices apply in the row, without a dialog.
        tap(&mut rt, "pane-appearance");
        tap(&mut rt, "mode-2");
        assert!(rt.state.settings.dark == Some(true) && rt.state.settings.picker.is_none());
        // The sidebar leaves Settings together with its page.
        tap(&mut rt, "settings-Home");
        tap(&mut rt, "desktop-favorites");
        assert!(!rt.state.settings.open && rt.state.pages.current().is_none());
        assert_eq!(rt.state.player.elapsed(), 8500);
    }

    #[test]
    fn secondary_sort_updates_cached_results_and_resets_with_library_preferences() {
        for style in STYLES {
            let mut rt = album_runtime(430., 1240., 1.);
            rt.update(move |s, tx| {
                s.style = style;
                s.pages.years[1] = "2024".into();
                s.pages.years[6] = "2001".into();
                s.queue = vec![1, 6, 2];
                show_overview(s, tx);
            });
            rt.frame(0.016);
            tap(&mut rt, "pane-library");
            tap(&mut rt, "primary-sort");
            tap(&mut rt, "order-1");
            assert_eq!(rt.state.matching_tracks("echo"), [1, 6]);
            tap(&mut rt, "then-by");
            assert!(rt.find("then-order-2").is_none());
            tap(&mut rt, "then-order-8");
            assert_eq!(rt.state.matching_tracks("echo"), [6, 1]);
            assert_eq!(rt.state.queue, [1, 6, 2]);
            rt.update(|s, tx| {
                s.pages.years[6] = "2025".into();
                tx.scroll_center_in("preferences-list", "reset");
            });
            rt.frame(0.016);
            assert_eq!(rt.state.matching_tracks("echo"), [1, 6]);
            tap(&mut rt, "reset");
            tap(&mut rt, "confirm-reset");
            assert_eq!(rt.state.order, Sort::Title);
            assert_eq!(rt.state.settings.secondary_sort, None);
        }
    }

    #[test]
    fn quick_sort_can_remove_or_promote_the_secondary_key() {
        let mut rt = album_runtime(390., 844., 1.);
        rt.update(|s, _| {
            s.order = Sort::Artist;
            s.settings.secondary_sort = Some(Sort::Year);
            s.settings.choose_order();
        });
        rt.frame(0.016);
        tap(&mut rt, "then-by");
        tap(&mut rt, "then-order-0");
        assert_eq!(rt.state.settings.secondary_sort, None);
        rt.update(|s, _| {
            s.settings.secondary_sort = Some(Sort::Year);
            s.settings.choose_order();
        });
        rt.frame(0.016);
        tap(&mut rt, "order-7");
        assert_eq!(rt.state.order, Sort::Year);
        assert_eq!(rt.state.settings.secondary_sort, None);
    }

    #[test]
    fn library_limits_follow_sorted_search_and_keep_the_active_queue() {
        for style in STYLES {
            let mut rt = album_runtime(430., 1240., 1.);
            rt.update(move |s, tx| {
                s.style = style;
                s.ratings[1] = 4;
                s.ratings[6] = 5;
                s.queue = vec![1, 6, 2];
                s.settings.filter.minimum_seconds = 17;
                show_overview(s, tx);
            });
            rt.frame(0.016);
            tap(&mut rt, "pane-library");
            tap(&mut rt, "min-rating-1");
            assert_eq!(rt.state.library_ids().collect::<Vec<_>>(), [1, 6]);
            tap(&mut rt, "min-duration-1");
            tap(&mut rt, "settings-back");
            tap(&mut rt, "settings-back");
            assert!(rt.find("result-1").is_none());
            assert!(rt.find("result-6").is_some());
            tap(&mut rt, "tab-search");
            rt.update(|s, _| s.search_query = TextEdit::new("echo"));
            rt.frame(0.016);
            assert!(rt.find("result-1").is_none());
            assert!(rt.find("result-6").is_some());
            assert_eq!(rt.state.queue, [1, 6, 2]);
            let mut restored = State::default();
            restored.restore(&rt.state.snapshot());
            assert_eq!(restored.library_ids().collect::<Vec<_>>(), [6]);
            tap(&mut rt, "settings");
            tap(&mut rt, "pane-library");
            tap(&mut rt, "reset");
            tap(&mut rt, "confirm-reset");
            assert_eq!(
                rt.state.library_ids().count(),
                girabrani_library::track_count()
            );
            assert_eq!(rt.state.ratings[1], 4);
        }
    }

    #[test]
    fn private_listening_excludes_tracks_and_ends_on_restart() {
        use girabrani_platform::Status;
        let mut rt = album_runtime(393., 852., 1.);
        rt.update(|s, tx| {
            s.sync_playback(0, Status::Playing, 0);
            show_overview(s, tx);
        });
        rt.frame(0.016);
        tap(&mut rt, "pane-player");
        rt.update(|_, tx| tx.scroll_center_in("preferences-list", "private-session"));
        rt.frame(0.016);
        tap(&mut rt, "private-session");
        let heard = rt.state.listening.millis();
        rt.update(|s, _| {
            s.sync_playback(1, Status::Playing, 0);
            std::thread::sleep(std::time::Duration::from_millis(3));
            s.sync_playback(2, Status::Playing, 0);
            s.sync_playback(2, Status::Paused, 3400);
        });
        assert_eq!(rt.state.listening.millis(), heard);
        assert_eq!(rt.state.listening.best().unwrap().plays, 1);
        assert_eq!(rt.state.recently_played, [0]);
        assert_eq!(rt.state.play_counts[1], 0);
        assert_eq!(rt.state.play_counts[2], 0);
        let mut restored = State::default();
        restored.restore(&rt.state.snapshot());
        assert!(!restored.settings.private_session);
        tap(&mut rt, "private-session");
        rt.update(|s, _| s.sync_playback(3, Status::Playing, 0));
        assert_eq!(rt.state.recently_played, [3, 0]);
    }

    #[test]
    fn video_settings_are_independent_of_artwork_blur_and_restore_after_restart() {
        if !crate::player::video::AVAILABLE {
            return;
        }
        let mut rt = album_runtime(1360., 820., 1.);
        rt.update(|s, tx| {
            s.settings.blur = Some(1);
            show_overview(s, tx);
        });
        rt.frame(0.016);
        tap(&mut rt, "pane-player");
        assert_eq!(rt.state.settings.video_mode, VideoMode::Synced);
        assert!(!rt.state.settings.solid_player_titlebar);
        tap(&mut rt, "transparent-titlebar");
        tap(&mut rt, "choose-video-mode");
        tap(&mut rt, "video-mode-1");
        tap(&mut rt, "choose-video-blur");
        tap(&mut rt, "video-blur-3");
        tap(&mut rt, "background-video");
        let mut restored = State::default();
        restored.restore(&rt.state.snapshot());
        assert_eq!(restored.settings.blur, Some(1));
        assert_eq!(restored.settings.video_blur, 3);
        assert_eq!(restored.settings.video_mode, VideoMode::Independent);
        assert!(restored.settings.solid_player_titlebar);
        assert!(restored.settings.hide_video);
    }

    #[test]
    fn turntable_is_the_default_but_saved_player_views_take_precedence() {
        let mut state = State::default();
        assert!(state.settings.player_view == PlayerView::Turntable);
        let mut data = Snapshot::default();
        state.restore(&data);
        assert!(state.settings.player_view == PlayerView::Turntable);
        data.insert("player_view".into(), Value::Int(99));
        state.restore(&data);
        assert!(state.settings.player_view == PlayerView::Turntable);
        for (index, view) in PLAYER_VIEWS.into_iter().enumerate() {
            data.insert("player_view".into(), Value::Int(index as i64));
            state.restore(&data);
            assert!(state.settings.player_view == view);
        }
    }

    #[test]
    fn minimal_player_is_opt_in_and_the_live_preview_follows_the_preferences() {
        for width in [393., 1440.] {
            let mut rt = album_runtime(width, 892., 1.);
            rt.update(|s, tx| {
                s.sync_playback(1, girabrani_platform::Status::Paused, 8_500);
                show_overview(s, tx);
            });
            rt.frame(0.016);
            tap(&mut rt, "pane-player");
            assert!(rt.find("player-preview").is_some());
            assert!(rt.find("preview-rating").is_some());
            assert!(rt.find("preview-wave").is_none());
            assert!(!rt.state.settings.minimal_player);
            assert!(rt.find("mini-glass").is_none());
            tap(&mut rt, "minimal-player");
            assert!(rt.state.settings.minimal_player);
            assert!(rt.find("mini-play-face").is_none());
            assert!(!rt.state.settings.plain_mini_player);
            tap(&mut rt, "mini-glass");
            assert!(rt.state.settings.plain_mini_player);
            tap(&mut rt, "player-rating");
            tap(&mut rt, "wave-seek");
            assert!(rt.find("preview-wave").is_some());
            assert!(rt.find("preview-rating").is_none());
            tap(&mut rt, "player-preview");
            tap(&mut rt, "player-view-2");
            assert!(rt.find("preview-panel").is_some());
            tap(&mut rt, "controls-panel");
            assert!(rt.find("preview-panel").is_none());
            assert_eq!((rt.state.selected, rt.state.player.elapsed()), (1, 8_500));
            let mut saved = rt.state.snapshot();
            let mut restored = State::default();
            restored.restore(&saved);
            assert!(restored.settings.minimal_player);
            assert!(restored.settings.plain_mini_player);
            restored.settings.pane = Some(Pane::Player);
            restored.reset_settings();
            assert!(!restored.settings.minimal_player);
            assert!(!restored.settings.plain_mini_player);
            saved.remove("plain_mini_player");
            restored.restore(&saved);
            assert!(restored.settings.minimal_player && !restored.settings.plain_mini_player);
            saved.remove("minimal_player");
            restored.settings.minimal_player = true;
            restored.restore(&saved);
            assert!(!restored.settings.minimal_player);
        }
    }

    #[test]
    fn player_view_labels_clear_the_landscape_dock_and_expand_with_large_text() {
        let mut rt = album_runtime(852., 393., 1.);
        rt.update(|s, tx| {
            s.settings.minimal_player = true;
            s.sync_playback(1, girabrani_platform::Status::Paused, 8_500);
            show_overview(s, tx);
            open_pane(s, Pane::Player, tx);
        });
        rt.frame(0.016);
        let [_, y, _, h] = rt.presented("player-view-label").unwrap().0;
        let [_, top, _, height] = rt.presented("preferences-list").unwrap().0;
        assert!(y >= top && y + h <= rt.presented("dock").unwrap().0[1] - 12.);
        assert!((top + height - 393.).abs() <= 1.);

        let mut rt = album_runtime(320., 640., 2.);
        rt.update(|s, tx| {
            s.settings.player_view = PlayerView::Classic;
            s.settings.choose_player_view(tx);
        });
        rt.frame(0.016);
        let [x, y, w, h] = rt.presented("player-view-0").unwrap().0;
        assert!(w >= 150. && x >= 0. && x + w <= 320.);
        assert!(rt.presented("player-view-1").unwrap().0[1] >= y + h);
    }

    #[test]
    fn player_previews_fit_in_pairs_or_one_row() {
        for width in [320., 390., 430., 1200.] {
            let mut rt = album_runtime(width, 844., 1.);
            rt.update(|s, tx| s.settings.choose_player_view(tx));
            for _ in 0..30 {
                rt.frame(0.016);
            }
            let [classic, vinyl, fullscreen, deck, fluid] = [0, 1, 2, 3, 4].map(|i| {
                let rect = rt.presented(&format!("player-view-{i}")).unwrap().0;
                let [x, y, w, h] = rect;
                assert!(x >= 0. && x + w <= width && y >= 0. && y + h <= 844.);
                rect
            });
            assert_eq!(classic[1], vinyl[1]);
            assert_eq!(fullscreen[1], deck[1]);
            if width < 500. {
                assert_eq!(classic[0], fullscreen[0]);
                assert_eq!(vinyl[0], deck[0]);
                assert!(fullscreen[1] >= classic[1] + classic[3]);
                assert!(fluid[1] >= fullscreen[1] + fullscreen[3]);
                assert!((fluid[0] + fluid[2] / 2. - width / 2.).abs() < 1.);
            } else {
                assert_eq!(classic[1], deck[1]);
                assert_eq!(classic[1], fluid[1]);
            }
            tap(&mut rt, "player-view-3");
            assert!(rt.state.settings.player_view == PlayerView::Turntable);
        }
    }

    #[test]
    fn switching_player_views_preserves_the_song_and_optional_panel() {
        for style in STYLES {
            let mut rt = album_runtime(393., 852., 1.);
            rt.update(move |s, tx| {
                s.style = style;
                s.sync_playback(1, girabrani_platform::Status::Paused, 8500);
                show_overview(s, tx);
            });
            rt.frame(0.016);
            tap(&mut rt, "pane-player");
            tap(&mut rt, "choose-player-view");
            tap(&mut rt, "player-view-2");
            tap(&mut rt, "expand");
            assert!(rt.find("player-controls-panel").is_some());
            tap(&mut rt, "collapse");
            tap(&mut rt, "controls-panel");
            tap(&mut rt, "expand");
            assert!(rt.find("player-controls-panel").is_none());
            assert!(rt.find("player-output").is_none());
            tap(&mut rt, "player-actions");
            tap(&mut rt, "player-output");
            tap(&mut rt, "page-back");
            tap(&mut rt, "page-back");
            tap(&mut rt, "collapse");
            tap(&mut rt, "choose-player-view");
            tap(&mut rt, "player-view-1");
            tap(&mut rt, "expand");
            assert!(rt.find("vinyl").is_some());
            tap(&mut rt, "queue");
            tap(&mut rt, "queue");
            assert!(rt.find("vinyl").is_some());
            assert_eq!((rt.state.selected, rt.state.player.elapsed()), (1, 8500));
            let mut restored = State::default();
            restored.restore(&rt.state.snapshot());
            assert!(restored.settings.hide_controls_panel);
            assert!(restored.settings.player_view == PlayerView::Vinyl);
        }
    }

    #[test]
    fn mini_player_travels_between_dock_rows() {
        let mut rt = album_runtime(393., 852., 1.);
        rt.core_mut().enable_motion_needs_cause();
        rt.poll = Some(crate::poll);
        rt.update(show_overview);
        rt.frame(0.016);
        rt.set_system_reduced_motion(false);
        rt.frame(0.016);
        for (start, dy) in [(0., -160.), (1., 160.)] {
            let mut positions = vec![rt.find("mini-drag").unwrap().1];
            rt.touch(1, rune::TouchPhase::Started, 196., 400., start);
            for step in 1..=60 {
                let y = 400. + dy * step as f32 / 60.;
                rt.touch(
                    1,
                    rune::TouchPhase::Moved,
                    196.,
                    y,
                    start + step as f64 / 120.,
                );
                rt.frame(1. / 120.);
                positions.push(rt.find("mini-drag").unwrap().1);
            }
            rt.touch(1, rune::TouchPhase::Ended, 196., 400. + dy, start + 0.7);
            rt.frame(0.016);
            assert!((positions[0] - positions[60]).abs() > 60., "{positions:?}");
            assert!(
                positions.windows(2).all(|p| (p[1] - p[0]).abs() < 20.),
                "{positions:?}"
            );
        }
    }

    #[test]
    fn scrolling_folds_the_dock_until_the_way_back() {
        let mut rt = album_runtime(393., 852., 1.);
        rt.poll = Some(crate::poll);
        rt.update(show_overview);
        rt.frame(0.016);
        let scroll = |rt: &mut rune::Runtime<State>, dy: f32| {
            rt.wheel(196., 400., -dy);
            for _ in 0..40 {
                rt.frame(0.016);
            }
        };
        assert!(rt.find("tab-home").is_some());
        assert!(rt.find("next").is_some());
        let range = rt.scroll_max_f64("preferences-list").unwrap().1;
        scroll(&mut rt, 200.);
        assert_eq!(rt.scroll_max_f64("preferences-list").unwrap().1, range);
        assert!(rt.find("tab-home").is_none());
        assert!(rt.find("next").is_none(), "The title needs the room");
        tap(&mut rt, "dock-tabs");
        assert!(rt.find("tab-home").is_some());
        scroll(&mut rt, 60.);
        assert!(rt.find("tab-home").is_none());
        scroll(&mut rt, -60.);
        assert!(rt.find("tab-home").is_some());
        scroll(&mut rt, 60.);
        assert!(rt.find("tab-home").is_none());
        tap(&mut rt, "pane-queue");
        rt.frame(0.016);
        assert!(rt.find("tab-home").is_some());
    }

    #[test]
    fn search_finds_an_option_by_its_explanation() {
        for style in STYLES {
            let mut rt = album_runtime(393., 852., 1.);
            rt.update(move |s, tx| {
                s.style = style;
                show_overview(s, tx);
                s.settings.query = TextEdit::new("LRCLIB");
            });
            rt.frame(0.016);
            assert!(rt.find("online_lyrics").is_some());
            assert!(rt.find("center_lyrics").is_none());
        }
    }

    #[test]
    fn nested_search_and_player_preferences_survive_return_and_section_reset() {
        for style in STYLES {
            let mut rt = album_runtime(430., 1160., 1.);
            rt.update(move |s, tx| {
                s.style = style;
                show_overview(s, tx);
                s.settings.query = TextEdit::new("AutoEQ");
            });
            rt.frame(0.016);
            tap(&mut rt, "settings-AutoEq");
            assert!(rt.find("model").is_some());
            tap(&mut rt, "page-back");
            assert_eq!(rt.state.settings.query.text, "AutoEQ");
            rt.update(|s, _| s.settings.query = TextEdit::default());
            rt.frame(0.016);
            tap(&mut rt, "pane-appearance");
            rt.update(|_, tx| tx.scroll_center_in("preferences-list", "dock-motion"));
            rt.frame(0.016);
            tap(&mut rt, "dock-motion");
            tap(&mut rt, "settings-back");
            tap(&mut rt, "pane-player");
            tap(&mut rt, "player-rating");
            rt.update(|_, tx| tx.scroll_center_in("preferences-list", "lyric-size-1"));
            rt.frame(0.016);
            tap(&mut rt, "lyric-size-1");
            tap(&mut rt, "expand");
            assert!(rt.find("now-playing").is_some());
            assert!(rt.find("rating").is_none());
            tap(&mut rt, "collapse");
            let mut restored = State::default();
            restored.restore(&rt.state.snapshot());
            assert_eq!(restored.settings.lyric_scale(), 1.25);
            assert!(restored.settings.hide_player_rating);
            rt.update(|_, tx| tx.scroll_to_instant("preferences-list", 0., 2000.));
            rt.frame(0.016);
            tap(&mut rt, "reset");
            rt.update(|_, tx| tx.scroll_to_instant("preferences-list", 0., 2000.));
            rt.frame(0.016);
            tap(&mut rt, "cancel-reset");
            assert!(rt.state.settings.hide_player_rating);
            tap(&mut rt, "reset");
            tap(&mut rt, "confirm-reset");
            assert!(rt.state.settings.reduce_dock_motion);
            assert_eq!(rt.state.settings.lyric_scale(), 1.);
            tap(&mut rt, "expand");
            assert!(rt.find("rating").is_some());
        }
    }

    #[test]
    fn reopening_prefs_preserves_scores_and_reset_only_changes_preferences() {
        let path = std::env::temp_dir()
            .join(format!("girabrani-test-{}", std::process::id()))
            .join("prefs.json");
        let mut s = State::default();
        s.settings.opaque = true;
        s.settings.size = 3;
        s.settings.current_first = true;
        s.change_style(Style::Miuix);
        s.order = Sort::Rating;
        s.settings.secondary_sort = Some(Sort::Year);
        s.ratings[2] = 4;
        s.toggle_favorite(1);
        Prefs::at(&path).set(STORE_KEY, &s.snapshot()).unwrap();
        let mut restored = State::default();
        restored.restore(&Prefs::at(&path).get(STORE_KEY).unwrap());
        assert_eq!(s.snapshot(), restored.snapshot());
        restored.reset_settings();
        assert_eq!(restored.settings.secondary_sort, None);
        assert!(restored.favorites[1]);
        assert_eq!(restored.ratings[2], 4);
        assert!(!restored.settings.opaque);
        assert_eq!(restored.style, Style::Liquid);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}

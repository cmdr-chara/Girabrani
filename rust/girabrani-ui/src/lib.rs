//! Girabrani's shared player and library interface.
#![forbid(unsafe_code)]

mod art;
mod boot;
mod readings;
#[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
mod remember;
#[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
pub use art::{inspect_track, load_tracks};
#[cfg(feature = "capture")]
mod capture;
#[cfg(feature = "capture")]
pub use capture::{measure_120, measure_dock, measure_library, measure_phone, measure_settings};
mod controls;
mod desktop;
#[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
mod dropped;
mod held;
mod home_order;
mod knob;
mod lens;
mod library;
mod listening;
mod look;
mod lyrics;
mod navigation;
#[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
mod now_playing;
mod optics;
mod pages;
mod player;
mod queue;
mod radio;
mod search;
mod settings;
#[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
mod setup;
#[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
pub use setup::start_setup;
#[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
mod shortcuts;
mod strings;
mod track_reader;
mod welcome;

use girabrani_library::Catalog;
use girabrani_platform::{Output, Status};
use girabrani_themes::Style;
use navigation::Tab;
use rune::{App, AppSpec, Color, Cx, El, GrowthSpec, ScrollSpec, TextStyle, col, el, row, text};

const PREWARMED: rune::PrewarmEffects = rune::PrewarmEffects::ISOLATION
    .with(rune::PrewarmEffects::LAYER_BLUR)
    .with(rune::PrewarmEffects::BACKDROP_BLUR)
    .with(rune::PrewarmEffects::AFFINE);

/// Per-track UI data shares the stable ID space of the active catalog.
#[derive(Clone)]
struct PerTrack<T> {
    items: Vec<T>,
    revision: u64,
}

impl<T> PerTrack<T> {
    /// Changes on every mutable borrow, so results derived from the items can be reused.
    fn revision(&self) -> u64 {
        self.revision
    }
}

#[cfg(any(
    target_os = "android",
    target_os = "ios",
    target_env = "ohos",
    feature = "capture"
))]
impl<T: Default> PerTrack<T> {
    fn grow(&mut self) {
        self.revision = girabrani_library::next_revision();
        self.items
            .resize_with(girabrani_library::track_count(), T::default);
    }
}

impl<T: Default> Default for PerTrack<T> {
    fn default() -> Self {
        Self {
            items: (0..girabrani_library::track_count())
                .map(|_| T::default())
                .collect(),
            revision: girabrani_library::next_revision(),
        }
    }
}

impl<T> std::ops::Deref for PerTrack<T> {
    type Target = [T];
    fn deref(&self) -> &[T] {
        &self.items
    }
}

impl<T> std::ops::DerefMut for PerTrack<T> {
    fn deref_mut(&mut self) -> &mut [T] {
        self.revision = girabrani_library::next_revision();
        &mut self.items
    }
}

#[derive(Default)]
struct State {
    #[cfg(feature = "capture")]
    list_only: bool,
    #[cfg(feature = "capture")]
    baseline: bool,
    pages: pages::Pages,
    update: pages::updates::Status,
    held: held::Held,
    /// The switch or slider under a finger, by its key.
    /// The transport button held down, counted from the left.
    pressed_key: Option<usize>,
    pressed_knob: Option<u64>,
    /// The Home section being moved to another place.
    home_drag: Option<home_order::Section>,
    home_rows: std::cell::RefCell<Option<navigation::HomeRows>>,
    queue: Vec<usize>,
    queue_revision: u64,
    queue_cache: queue::Cache,
    additions: Vec<usize>,
    // Explicit Play Next / Play Last positions are independent of enqueue preferences.
    placed: std::collections::BTreeSet<usize>,
    resume: crate::PerTrack<u32>,
    before_shuffle: Option<Vec<usize>>,
    repeat: girabrani_core::Repeat,
    catalog: Catalog,
    library_ready: bool,
    music_deferred: bool,
    opened_files: bool,
    // The desktop picker opens the library in a different process. Its own
    // catalog stays empty even after that process has confirmed the import.
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    imported_music: bool,
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    dropping: bool,
    query: rune::TextEdit,
    search_query: rune::TextEdit,
    search_filter: search::Filter,
    search_cache: search::Cache,
    lyric_search: search::LyricSearch,
    tab: Tab,
    scroll_positions: [f32; 3],
    dock_preview: Option<navigation::DockDrag>,
    dock_lens: navigation::DockLens,
    sidebar: desktop::profile::Sidebar,
    button_lens: Option<knob::ButtonLens>,
    metal_motion: look::metal::Motion,
    title_motion: look::title::Motion,
    mini_swipe: Option<controls::MiniSwipe>,
    benchmark: bool,
    style: Style,
    settings: settings::Settings,
    #[cfg(not(target_os = "ios"))]
    bar_scheme: rune::ColorScheme,
    welcome: Option<welcome::Step>,
    /// Measured source sheet, including the gesture inset.
    welcome_sources_height: Option<f32>,
    /// Shared by the phone's three player previews during a swipe.
    welcome_gallery: std::sync::OnceLock<rune::Live<[f32; 2]>>,
    /// When the wheel of sleeves turns on its own next.
    welcome_turn: Option<f64>,
    /// The view reports Reduce Motion here, so the wheel waits for a tap instead.
    welcome_still: std::cell::Cell<bool>,
    /// How far a finger has pulled the sleeves, the players or the tonearm.
    welcome_pull: f32,
    #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
    turntable: welcome::music::Preview,
    /// When the player opens after the needle lands on the first record.
    #[cfg(any(
        target_os = "ios",
        target_os = "android",
        target_env = "ohos",
        feature = "capture"
    ))]
    needle: Option<f64>,
    welcome_track: Option<usize>,
    selected: usize,
    output: Option<Output>,
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    system_device: Option<String>,
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    now_playing: now_playing::Link,
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    mini_window: Option<rune::WindowHandle>,
    status: Status,
    player: player::Player,
    lyrics: crate::PerTrack<lyrics::TrackLyrics>,
    lyric_reader: Option<track_reader::TrackReader>,
    dictionary: readings::Dictionary,
    word_sync: lyrics::WordSync,
    waveform_reader: Option<track_reader::TrackReader>,
    handle: Option<rune::AppHandle<State>>,
    favorites: crate::PerTrack<bool>,
    ratings: crate::PerTrack<u8>,
    favorites_only: bool,
    collection: library::Page,
    album_scrolled: bool,
    dock_scroll: navigation::DockScroll,
    #[cfg(target_os = "android")]
    home_edges: std::sync::OnceLock<[rune::Live<f32>; 2]>,
    desktop_lyrics: bool,
    desktop_queue_offset: f64,
    desktop_move: Option<queue::Move>,
    desktop_verse: Option<lyrics::ScrollPosition>,
    history: Vec<library::Visit>,
    forward: Vec<desktop::history::Next>,
    order: girabrani_library::Sort,
    recently_played: Vec<usize>,
    radio: radio::Radio,
    play_counts: crate::PerTrack<u32>,
    listening: listening::Listening,
}

/// The app's own fonts, behind any the listener chooses.
const SANS: &str = "Inter";
const MONO: &str = "ui-monospace";

#[derive(Clone, Copy)]
struct Layout {
    /// Decorative discs beside covers, independent of the full player view.
    show_vinyl: bool,
    center_lyrics: bool,
    lyric_style: usize,
    /// The chosen lyrics font, for the app or for the playing release.
    lyric_font: Option<rune::Family>,
    /// The chosen app font sits in the sans slot and replaces each style's own family.
    custom_font: bool,
    /// The color chosen for this page, in place of its artwork's palette.
    tint: Option<Color>,
    /// The app's own color, in place of the style's.
    theme: Option<girabrani_themes::Seed>,
    /// The theme follows the playing song, so pages about other songs keep their own colors.
    dynamic: bool,
    style: Style,
    background: Color,
    player_blur: f32,
    /// Draw a lens only on the pressed control, sharing the dock backdrop.
    inline_controls: bool,
    button_lens: Option<(u64, f32, f32)>,
    reduced_motion: bool,
    /// High blur still allows multipass backgrounds behind the controls.
    inline_glass: bool,
    /// Buttons over artwork are glass.
    glass: bool,
    /// Material's glass takes the color of what it controls.
    tonal: bool,
    pressed_key: Option<usize>,
    pressed_knob: Option<u64>,
    metal: bool,
    /// Lower rows, for lists read with a pointer.
    dense: bool,
    dark: bool,
    /// Physical pixels per layout point, independent of the text size setting.
    pixel_scale: f32,
    scale: f32,
    primary: Color,
    secondary: Color,
    accent: Color,
    height: f32,
}

/// Rune copies short virtual row keys inline. Format into a stack buffer
/// so rebuilding a list of IDs never needs a temporary String per row.
fn row_key(key: std::fmt::Arguments<'_>, emit: &mut dyn FnMut(&str)) {
    use std::io::Write;
    let mut buffer = std::io::Cursor::new([0; 64]);
    if buffer.write_fmt(key).is_ok() {
        let bytes = &buffer.get_ref()[..buffer.position() as usize];
        emit(std::str::from_utf8(bytes).expect("a formatted key is UTF-8"));
    } else {
        // Imported font names can be longer than the stack buffer.
        emit(&key.to_string());
    }
}

#[test]
fn virtual_row_keys_preserve_ids_and_long_names() {
    for name in ["Caffè".to_owned(), "あ".repeat(40), usize::MAX.to_string()] {
        let mut keys = Vec::new();
        row_key(format_args!("item-{name}"), &mut |key| {
            keys.push(key.to_owned())
        });
        assert_eq!(keys, [format!("item-{name}")]);
    }
}

fn label(value: &str, size: f32, weight: f32, color: Color) -> El {
    text(value)
        .font(TextStyle::new(size, weight))
        .color(color)
        .truncate()
}

fn cover(id: u32, radius: f32) -> El {
    const TINTS: [(u32, u32); 6] = [
        (0xffac83, 0x8d326e),
        (0x82dccf, 0x1a4a76),
        (0xafa1fe, 0x45316b),
        (0xffce6a, 0xeb5959),
        (0x82c0ff, 0x594ac0),
        (0xf386a6, 0x8d2354),
    ];
    let (start, end) = TINTS[(id / 8 + id) as usize % TINTS.len()];
    el().size(48.0, 48.0)
        .radius(radius)
        .gradient(Color::srgb(start), Color::srgb(end))
        .center()
        .child(
            el().size(30.0, 30.0)
                .radius(15.0)
                .fill(Color::BLACK.alpha(0.56))
                .center()
                .child(el().size(11.0, 11.0).radius(5.5).fill(Color::srgb(start))),
        )
}

fn artwork(s: &State, index: usize, layout: Layout) -> El {
    let radius = layout.tokens().cover_radius;
    if s.benchmark {
        cover(s.catalog.tracks()[index].id, radius)
    } else {
        el().size(48.0, 48.0)
            .radius(radius)
            .pixels(art::sleeve(s.cover_id(index)))
    }
}

fn track_row(s: &State, index: usize, layout: Layout) -> El {
    let art = artwork(s, index, layout);
    track_row_with(s, index, layout, art, false)
}

fn track_row_with(s: &State, index: usize, layout: Layout, art: El, one_line: bool) -> El {
    let track = &s.catalog.tracks()[index];
    let artist = s.track_credit(index);
    let selected = index == s.selected && (s.benchmark || s.player.has_session);
    let tint = if selected {
        layout.accent
    } else {
        layout.primary
    };
    let line = |value: &str, size: f32, weight: f32, color: Color| {
        if s.benchmark {
            label(value, size * layout.scale, weight, color)
        } else {
            let words = layout.preference_label(value, size, weight, color);
            if one_line { words.truncate() } else { words }
        }
    };
    let caption = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(line(&track.title, 16., 560., tint))
        .child(line(&artist, 14., 440., layout.secondary));
    let item = if s.benchmark {
        row().h(layout.height)
    } else {
        row()
            .min_h(layout.height)
            .py(6.)
            .press_fill(layout.primary.alpha(0.08))
    };
    let item = if s.benchmark {
        item
    } else {
        held::Holds::draggable_track(item, index)
    };
    item.w_full()
        .gap(12.0)
        .px(12.0)
        .center_y()
        .radius(16.0)
        .fill(
            layout
                .accent
                .alpha(if selected && s.benchmark { 0.10 } else { 0.0 }),
        )
        .role("button")
        .a11y_selected(selected)
        .label(format!("{}, {}", track.title, artist))
        .focusable(true)
        .press_on_return()
        .on_press(move |s: &mut State| {
            if !s.benchmark {
                if s.tab == Tab::Search
                    && !s.settings.open
                    && !s.player.open
                    && s.pages.current().is_none()
                {
                    s.remember_search();
                    let results = s.matching_tracks(&s.search_query.text);
                    s.select_track(index, Some(results));
                    return;
                }
                if s.player.open {
                    s.request(index, !s.settings.pause_on_select);
                } else {
                    s.select_track(index, None);
                }
                return;
            }
            s.selected = index;
        })
        .child(art)
        .child(caption)
}

fn view(s: &State, cx: &mut Cx<State>) -> El {
    // Only the visible player can opt into continuous redraws in schedule_progress.
    s.player.scene_moving.set(false);
    s.player.fluid.active.set(false);
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    cx.keyboard_focus_only();
    if s.settings.reduce_motion {
        cx.reduced_motion(true);
    }
    #[cfg(feature = "capture")]
    capture::apply_motion_preference(cx);
    #[cfg(target_os = "android")]
    let was_dark = s.player.dark_header.replace(false);
    if !s.pages.designs.is_empty() {
        s.title_motion.update(cx);
    }
    let root = s.metal_motion.provide(s, cx);
    #[cfg(target_os = "android")]
    if was_dark != s.player.dark_header.get() {
        // Poll once more to update the icons even if the finger stops here.
        cx.wake_at_wall_time(cx.wall_time());
    }
    root
}

// Keep the window controls outside every page, including full-window sheets.
fn safe_area(cx: &Cx<State>) -> [f32; 4] {
    let mut insets = cx.safe_area();
    insets[0] = insets[0].max(desktop::bar_height(cx));
    insets
}

impl State {
    fn restoring_library(&self) -> bool {
        !self.library_ready && self.catalog.tracks().is_empty()
    }

    fn cover_seed(&self) -> girabrani_themes::Seed {
        art::palette(self.cover_id(self.selected)).dominant_seed()
    }

    /// The theme editor can preview a different style from the active one.
    fn song_theme(&self, style: Style) -> Option<girabrani_themes::Seed> {
        if !self.player.has_session || self.catalog.tracks().get(self.selected).is_none() {
            return None;
        }
        let [hue, saturation] = self.cover_seed();
        // Strong covers would turn every surface into the cover.
        let limit = match style {
            Style::Liquid => 84,
            Style::Material => 58,
            Style::Miuix => 46,
        };
        Some([hue, saturation.min(limit)])
    }

    fn app_theme(&self) -> Option<girabrani_themes::Seed> {
        self.settings.theme.or_else(|| self.song_theme(self.style))
    }
}

impl Layout {
    /// Someone picked the app's color, so nothing else changes it.
    fn own_color(self) -> bool {
        self.theme.is_some() && !self.dynamic
    }
}

fn appearance(s: &State, cx: &Cx<State>) -> (Layout, &'static strings::Strings) {
    let dark = s.settings.dark.unwrap_or_else(|| cx.system_dark());
    let scale = s.settings.scale(cx.system_text_scale());
    let theme = s.app_theme();
    let dynamic = s.settings.theme.is_none() && theme.is_some();
    let tokens = s.style.palette(dark, theme, dynamic);
    let inline_controls =
        cfg!(target_os = "android") || (s.style == Style::Liquid && lens::INLINE_CONTROLS);
    let italian = match s.settings.language {
        1 => true,
        2 => false,
        _ => cx.locale().is_some_and(|tag| tag.starts_with("it")),
    };
    let strings = if italian { &strings::IT } else { &strings::EN };
    let layout = Layout {
        show_vinyl: !s.settings.hide_vinyl,
        center_lyrics: s.settings.center_lyrics,
        lyric_style: s.settings.lyric_style,
        lyric_font: pages::design::lyric_font(s),
        custom_font: s.pages.fonts.app.is_some(),
        tint: None,
        theme,
        dynamic,
        style: s.style,
        background: Color::srgb(tokens.background),
        player_blur: 0.,
        inline_controls,
        button_lens: s.button_lens.map(|lens| lens.shape()),
        reduced_motion: cx.is_reduced_motion(),
        inline_glass: inline_controls && s.settings.blur_scale() <= 1.,
        glass: s.style == Style::Liquid
            && tokens.blur * s.settings.blur_scale() > 0.
            && navigation::translucent(cx, &s.settings),
        tonal: s.style == Style::Material
            && s.settings.blur_scale() > 0.
            && navigation::translucent(cx, &s.settings),
        pressed_knob: s.pressed_knob,
        dense: false,
        pressed_key: s.pressed_key,
        metal: s.settings.metal && s.style.offers_finish(),
        dark,
        pixel_scale: cx.env().scale,
        scale,
        primary: Color::srgb(if dark { 0xf9f7fc } else { 0x211f29 }),
        secondary: Color::srgb(if dark { 0xc1bccb } else { 0x615d6c }),
        accent: Color::srgb(tokens.accent),
        height: 68.0 + 42.0 * (scale - 1.0),
    };
    (layout, strings)
}

fn branded_record(side: f32, spinning: bool) -> El {
    let diameter = side * 0.36;
    let mut sticker = el()
        .key("record-label")
        .size(diameter, diameter)
        .radius(diameter / 2.)
        .pixels(art::vinyl());
    if spinning {
        sticker = sticker.looping(rune::LoopSpec::rotation(3.6));
    }
    el().size(side, side)
        .center()
        .radius(side / 2.)
        .shadow(0., side * 0.18, Color::srgb(0xff491e).alpha(0.20))
        .pixels(art::record())
        .child(sticker)
        .child(
            el().absolute(side * 0.48, side * 0.48)
                .size(side * 0.04, side * 0.04)
                .radius(side * 0.02)
                .fill(Color::BLACK)
                .border(1., Color::WHITE.alpha(0.65)),
        )
        .inert()
}

fn content(s: &State, cx: &mut Cx<State>) -> El {
    if desktop::compact(cx) {
        cx.titlebar_height(desktop::COMPACT_BAR);
    }
    let (layout, strings) = appearance(s, cx);
    let mut bar = desktop::WindowBar::default();
    // The first asynchronous read decides between onboarding and the library.
    // Building Home here also uploads its dock and artwork only to discard them.
    if s.restoring_library() {
        let surface = el()
            .key("launch-surface")
            .w_full()
            .h_full()
            .fill(layout.background)
            .transition(rune::Transition::none())
            .inert();
        return desktop::window(s, cx, layout, strings, surface, bar);
    }
    #[cfg(youtube_player)]
    if let Some(session) = &s.player.youtube {
        let layout = session.palette(layout);
        let body = session.sheet(s, cx, layout, strings);
        return desktop::window(s, cx, layout, strings, body, Default::default())
            .children(s.player.seek_hint(layout, false));
    }
    if s.library_ready
        && s.catalog.tracks().is_empty()
        && let Some(screen) = welcome::first_import(s, cx, layout, strings)
    {
        return desktop::window(s, cx, layout, strings, screen, Default::default());
    }
    let body = page(s, cx, layout, strings, &mut bar);
    let root = desktop::window(s, cx, layout, strings, body, bar);
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    let root = dropped::layer(root, s, layout, strings);
    root.children(s.player.seek_hint(layout, false))
}

fn page(
    s: &State,
    cx: &mut Cx<State>,
    layout: Layout,
    strings: &'static strings::Strings,
    window_bar: &mut desktop::WindowBar,
) -> El {
    let [top, right, bottom, left] = safe_area(cx);
    let scale = layout.scale;
    let tokens = layout.tokens();
    if let Some(step) = s.welcome {
        return welcome::page(step, s, cx, layout, strings);
    }
    #[cfg(any(
        target_os = "ios",
        target_os = "android",
        target_env = "ohos",
        feature = "capture"
    ))]
    if let pages::imports::Progress::Ready(summary) = s.pages.import {
        return welcome::ready(s, cx, layout, strings, summary);
    }
    let empty = s.catalog.tracks().is_empty();
    if empty && s.library_ready && !s.music_deferred {
        #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
        if s.pages.current() == Some(pages::Route::OpenMusic) {
            return pages::page(
                s,
                pages::Route::OpenMusic,
                cx,
                layout,
                strings,
                cx.window_width() - left - right,
                None,
            );
        }
        return welcome::empty(s, cx, layout, strings);
    }
    let searching = s.tab == Tab::Search;
    let home = !s.benchmark && s.tab == Tab::Home;
    let local_home = home && s.pages.sources.includes_local();
    let youtube_browse = (home || searching) && s.pages.sources.youtube_only();
    let youtube_home = home && youtube_browse;
    let short_youtube = youtube_home && cx.window_height() < 560.;
    let overview = !s.benchmark && s.tab == Tab::Library && s.collection == library::Page::Overview;
    let landing = home || overview;
    let in_library = !s.benchmark && s.tab == Tab::Library;
    let available = cx.window_width() - left - right;
    let columns = desktop::Columns::for_window(s, cx);
    let desktop = columns != desktop::Columns::Single;
    let preferences = desktop && s.settings.open;
    let album_artist = in_library && matches!(s.collection, library::Page::AlbumArtist(_));
    let album = in_library && (s.collection == library::Page::Album || album_artist);
    // Keep a desktop album filter editable if the window narrows with a query.
    let mobile_library = in_library && !desktop && s.query.text.is_empty() && !s.favorites_only;
    let mobile_artist = mobile_library && matches!(s.collection, library::Page::Artist(_));
    let mobile_album = mobile_artist
        || (album
            && (mobile_library || album_artist)
            && s.query.text.is_empty()
            && !s.favorites_only);
    let artwork = match (mobile_artist, s.settings.artist_page) {
        (true, settings::ArtistPage::AlbumCover) => settings::ArtworkStyle::Square,
        (true, _) => settings::ArtworkStyle::FullBleed,
        _ => s.settings.artwork,
    };
    let spotlight = if in_library
        && s.settings.artist_page == settings::ArtistPage::Spotlight
        && let library::Page::Artist(name) = s.collection
    {
        s.catalog.artists().position(|artist| artist == name)
    } else {
        None
    };
    let page_layout = if let Some(credit) = spotlight {
        layout.artist_palette(credit)
    } else if mobile_album && s.collection == library::Page::Album {
        layout.release_palette(s, s.album_cover())
    } else if mobile_album {
        layout.mobile_album_palette(s.collection.cover(s), artwork)
    } else if album {
        layout.album_palette(s.album_cover())
    } else {
        layout
    };
    let artist = in_library && matches!(s.collection, library::Page::Artist(_));
    // Keep an artist's or album's custom color out of Settings.
    let tint = (!s.settings.open && (artist || mobile_album || album))
        .then(|| pages::design::page_tint(s))
        .flatten();
    let page_layout = tint.map_or(page_layout, |color| page_layout.tinted(color));
    let background = if s.settings.open || s.benchmark {
        layout.background
    } else if tint.is_some() {
        page_layout.background
    } else if let Some(credit) = spotlight {
        page_layout.artist_background(credit)
    } else if mobile_album {
        page_layout.background
    } else {
        layout.media_background()
    };
    // Controls above the page need ink that reads on its chosen color.
    let toolbar = if tint.is_some() { page_layout } else { layout };
    let insets = columns.insets(
        s,
        available,
        scale,
        !empty && (!youtube_browse || s.status.active() || preferences),
        preferences,
    );
    let (margin, trailing, queue_width) = (insets.leading, insets.trailing, insets.queue_width);
    let show_queue = queue_width.is_some();
    let column_width = available - margin - trailing;
    // Keep the content and toolbar aligned. The player still spans the full column.
    let gutter = if desktop && !mobile_album && (landing || album) {
        ((column_width - 660. * scale.max(1.)) * 0.065).clamp(0., 28.)
    } else {
        0.
    };
    let page_top = if mobile_album { 0. } else { top + 12. };
    let mut page = col()
        .w_full()
        .h_full()
        .pt(page_top)
        .pb(bottom + 12.0)
        .pl(left + margin + gutter)
        .pr(right + trailing + gutter);
    let root_home_wash = !s.settings.open
        && !empty
        && landing
        && !(desktop && s.pages.current().is_some())
        // Material cuts the scalloped cover out with its solid page color.
        && (layout.style == Style::Liquid || (desktop && !(home && layout.style == Style::Material)))
        && !layout.own_color();
    // Keep the page's opaque background on root when switching tabs so the
    // foreground entrance fade never flashes the bare window underneath.
    if !root_home_wash && (!cfg!(target_os = "android") || desktop) {
        page = page.fill(background);
    }
    if !s.settings.open && !empty {
        if desktop && album && !mobile_album {
            page = page_layout.desktop_wash(
                page,
                s.album_cover(),
                (left + margin + column_width * 0.23) / cx.window_width(),
                [column_width, (cx.window_height() * 0.58).clamp(320., 514.)],
            );
        } else if landing && !root_home_wash {
            page = layout.home_wash(page, s.cover_id(s.selected), overview);
        }
    }
    let count = s.catalog.tracks().len();
    let nested = in_library && s.collection != library::Page::Overview;
    let main_tab = !s.benchmark && !nested;
    let compact_toolbar = album || spotlight.is_some();
    let name = if in_library {
        s.collection.title(strings)
    } else {
        s.tab.title(strings)
    };
    let width = column_width - 2. * gutter;
    let title = if local_home || (main_tab && searching) {
        pages::sources::source_button(s, layout, strings, width - 32., true)
    } else if landing {
        layout.home_page_title(name)
    } else {
        text(name)
            .font(toolbar.page_font(nested))
            .color(toolbar.primary)
            .wrap_anywhere()
    };
    let switch = if desktop && !nested {
        el().inert()
    } else if main_tab {
        let settings = el()
            .key("settings")
            .role("button")
            .focusable(true)
            .label(strings.settings)
            .on_press(settings::show_overview);
        layout.home_action(settings, &navigation::SETTINGS)
    } else {
        let switch = row()
            .key("style")
            .h(48.0)
            .center()
            .radius(24.0 * scale)
            .role("button")
            .label(format!("{}, {}", strings.switch, tokens.name))
            .focusable(true)
            .fill(toolbar.accent.alpha(0.10))
            .on_press(|s: &mut State| s.change_style(s.style.next()));
        if s.benchmark && width >= 370.0 * scale {
            switch
                .px(14.0)
                .child(label(tokens.name, 14.0 * scale, 600.0, toolbar.accent))
        } else {
            toolbar.action(switch, &player::THEME)
        }
    };
    let stacked = width < 100.0 + 135.0 * scale || (nested && width < 420.0 * scale);
    let header = if stacked {
        col().gap(6.0)
    } else {
        row().center_y().justify_between()
    };
    let query = if searching { &s.search_query } else { &s.query };
    let result_count = s.benchmark.then_some(count);
    let sources = !s.benchmark && (home || searching);
    let progress = s
        .player
        .progress(cx, navigation::DockLayout::reduced_motion(cx, &s.settings));
    // The desktop preferences pane replaces Search. Unmount its text input and
    // results together so restoring keyboard focus never targets a hidden tree.
    let covered_search = searching && preferences;
    let list = if covered_search || (sources && !s.pages.sources.includes_local()) {
        None
    } else if s.benchmark {
        let list = col()
            .key("tracks")
            .w_full()
            .growth(GrowthSpec::default())
            .virtual_rows(
                count,
                toolbar.height,
                |s: &State, i| s.catalog.tracks()[i].key.as_str().into(),
                move |s: &State, i| track_row(s, i, layout),
            )
            .virtual_rows_version(count);
        #[cfg(feature = "capture")]
        let baseline = s.baseline;
        #[cfg(not(feature = "capture"))]
        let baseline = false;
        Some(if baseline {
            list
        } else {
            list.virtual_overscan(0.5, 0.25)
        })
    } else if empty && (!overview || !query.text.trim().is_empty() || s.favorites_only) {
        Some(library::empty_library(
            page_layout,
            strings,
            width,
            cx.window_height() - top - bottom,
        ))
    } else if s.tab == Tab::Home {
        let extra = if s.settings.minimal_player {
            0.
        } else {
            navigation::DockLayout::extra_row(width, cx.window_height(), scale)
        };
        let height = cx.window_height() - top - bottom - extra;
        let space = navigation::HomeSpace {
            size: [width, height],
            queue_visible: show_queue && !s.desktop_lyrics,
        };
        Some(navigation::home(s, layout, strings, space))
    } else if searching && query.text.trim().is_empty() {
        Some(navigation::artists(s, layout, strings, width))
    } else if mobile_artist && spotlight.is_some() {
        Some(library::artist_detail(s, page_layout, strings, width))
    } else if mobile_album {
        Some(library::collection_detail(s, page_layout, strings, width))
    } else {
        let content = || library::content(s, page_layout, strings, width, desktop, cx);
        Some(if overview && mobile_library {
            // Freeze only after Android has presented the opaque page.
            // The hidden shelves intentionally lag behind edits to preserve
            // their scroll positions. Always rebuild on the first frame back.
            if s.pages.opaque
                && !s.settings.open
                && matches!(s.pages.current(), Some(pages::Route::List(_)))
            {
                rune::memo::memo_unverified("library-overview", s.catalog.revision(), content)
            } else {
                content().key("library-overview")
            }
        } else {
            content()
        })
    };
    let (switch, settings) = if youtube_home && !desktop {
        (el(), Some(switch))
    } else {
        (switch, None)
    };
    let online = if sources {
        pages::sources::panel(
            s,
            page_layout,
            strings,
            width - 32.,
            settings,
            short_youtube,
        )
    } else {
        None
    };
    let mut list = col()
        .key("results")
        .w_full()
        .px(if mobile_album { 0. } else { 10. })
        .pb(8.0)
        .children(online)
        .children(list)
        .children(pages::sources::artist_panel(
            s,
            page_layout,
            strings,
            width - 32.,
        ));
    let mut viewport = col()
        .key("viewport")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        });
    #[cfg(feature = "capture")]
    if s.list_only {
        return col()
            .w_full()
            .h_full()
            .fill(Color::srgb(tokens.background))
            .child(viewport.child(list));
    }
    let mut heading = col().gap(3.0).min_w(0.0).child(title);
    if let Some(total) = result_count {
        heading = heading.child(label(
            &total.to_string(),
            14.0 * scale,
            500.0,
            toolbar.secondary,
        ));
    }
    let heading = if nested {
        row()
            .center_y()
            .gap(10.0)
            .child(toolbar.back_button(strings).on_press(library::Page::back))
            .child(heading.grow(1.0))
    } else {
        heading
    };
    let split_tools = compact_toolbar && !mobile_album && width < 235. + 82. * scale;
    let video = || {
        if s.pages.current().is_none() {
            pages::motion::layer(s, cx)
        } else {
            el().absolute(0., 0.).inert()
        }
    };
    let (mut heading, search_switch) = if mobile_artist && let Some(credit) = spotlight {
        (
            page_layout.artist_banner(
                credit,
                &pages::design::page_heading(s, name),
                [width, cx.window_height()],
                top,
                video(),
            ),
            None,
        )
    } else if mobile_album {
        (
            page_layout.album_banner(
                s.collection.cover(s),
                artwork,
                [width, cx.window_height()],
                top,
                strings.covers,
                video(),
            ),
            None,
        )
    } else if mobile_library && nested {
        (
            toolbar.preferences_header(
                name,
                toolbar.back_button(strings).on_press(library::Page::back),
                true,
                width,
            ),
            None,
        )
    } else if main_tab {
        let mut actions = row().gap(8.).center_y();
        if home && s.pages.sources.includes_local() && s.library_ids().next().is_some() {
            let shuffle = el()
                .key("shuffle-all")
                .role("button")
                .focusable(true)
                .label(strings.shuffle_all)
                .on_press(State::shuffle_library);
            actions = actions.child(layout.home_action(shuffle, &look::SHUFFLE));
        }
        #[cfg(any(target_os = "ios", target_os = "android", target_env = "ohos"))]
        if home && s.pages.sources.includes_local() && !empty {
            let open = el()
                .key("open-music")
                .role("button")
                .focusable(true)
                .label(strings.open_music)
                .on_press(|s: &mut State, tx: &mut rune::Tx| s.show(pages::Route::ImportMusic, tx));
            actions = actions.child(layout.home_action(open, &pages::FOLDER));
        }
        (
            layout.home_heading(heading, actions.child(switch), width),
            None,
        )
    } else if split_tools {
        let actions = row()
            .w_full()
            .px(16.)
            .pb(8.)
            .center_y()
            .child(toolbar.back_button(strings).on_press(library::Page::back))
            .child(el().grow(1.))
            .child(switch);
        (actions, None)
    } else if compact_toolbar {
        (el().h(0.), Some(switch))
    } else {
        (
            header
                .key("heading")
                .w_full()
                .px(18.)
                .pb(12.)
                .child(heading)
                .child(switch),
            None,
        )
    };
    if !s.benchmark
        && !mobile_album
        && !mobile_library
        && s.tab != Tab::Home
        && !(in_library && matches!(s.collection, library::Page::Artists | library::Page::Albums))
    {
        let mut tools = row().center_y().gap(6.0).w_full().px(16.0).pb(12.0);
        if compact_toolbar && !split_tools {
            tools = tools.child(toolbar.back_button(strings).on_press(library::Page::back));
        }
        {
            let album_filter = desktop && album;
            let field = rune::text_input(query, toolbar.search_font())
                .key("search")
                .label(if album_filter {
                    strings.search_album
                } else if searching {
                    strings.search_short
                } else {
                    strings.search
                })
                .single_line()
                .color(toolbar.primary)
                .placeholder(
                    if album_filter {
                        strings.search_album
                    } else if compact_toolbar || width < 160.0 + 216.0 * scale {
                        strings.search_short
                    } else {
                        strings.search
                    },
                    toolbar.secondary,
                )
                .on_edit(move |s: &mut State| {
                    if searching {
                        s.pages.sources.reset_results();
                        if s.search_filter != search::Filter::Lyrics {
                            s.search_filter = search::Filter::All;
                        }
                        &mut s.search_query
                    } else {
                        &mut s.query
                    }
                });
            let field = field.on_submit(move |s: &mut State, tx: &mut rune::Tx| {
                if searching {
                    pages::sources::submit(s, tx);
                }
                tx.blur();
                tx.scroll_to_instant("viewport", 0., 0.);
            });
            let mut field = toolbar.search_field(field).grow(1.0).min_w(0.0);
            if album_filter {
                tools = tools.child(el().grow(1.));
                field = field.max_w(304. * scale.max(1.));
            }
            if searching && !query.text.is_empty() {
                let clear = el()
                    .key("clear-search")
                    .role("button")
                    .label(strings.clear_search)
                    .focusable(true)
                    .on_press(|s: &mut State, tx: &mut rune::Tx| {
                        s.search_query = rune::TextEdit::default();
                        s.pages.sources.reset_results();
                        s.search_filter = search::Filter::All;
                        tx.scroll_to_instant("viewport", 0., 0.);
                        tx.focus("search", false);
                    });
                field = toolbar.clearable_search(field, clear);
            }
            tools = tools.child(field);
        }
        if !searching
            && s.collection != library::Page::Favorites
            && (!overview || !query.text.trim().is_empty() || s.favorites_only)
        {
            let filter = player::favorite(
                "favorites",
                strings.favorites,
                s.favorites_only,
                page_layout,
            )
            .on_press(|s: &mut State| s.favorites_only = !s.favorites_only);
            tools = tools.child(filter);
        }
        if let Some(button) = search_switch {
            tools = tools.child(button);
        }
        // A wide main column has room for a title and a search field on
        // the same line. Resize the existing input so it keeps focus.
        let inline = desktop && main_tab && toolbar.wide_content(width);
        let header = if inline { row().center_y() } else { col() };
        let (title, tools) = if inline {
            let field_width = (width * 0.56).min(520. * scale.max(1.));
            (heading.w(0.).grow(1.).min_w(0.), tools.w(field_width))
        } else {
            (heading, tools)
        };
        heading = header.key("tools").w_full().child(title).child(tools);
    }
    // Let the header scroll away when it would crowd out the list and dock.
    if !youtube_home {
        if !s.benchmark && (nested || cx.window_height() - top - bottom < 210.0 + 265.0 * scale) {
            viewport = viewport.child(heading);
        } else {
            page = page.child(heading);
        }
    }
    if s.benchmark {
        return page.child(viewport.child(list));
    }
    let width = column_width;
    let tool = desktop::tool(s, cx);
    // A panel floats over the page it was opened from.
    let browser = if tool.is_some() {
        s.pages.under_panel().map(|(route, _)| route)
    } else {
        s.pages.current()
    }
    .filter(|route| {
        route.shows_dock() && (!desktop || route.desktop_collection()) && !s.settings.open
    });
    // On a phone the pages of Settings keep the dock, like its sections.
    let settings_page = s.pages.current().filter(|route| {
        !desktop && s.pages.all_in_settings() && s.settings.open && route.keeps_dock()
    });
    let desktop_collection = desktop && browser.is_some();
    let dock_layout = if let Some(route) = browser {
        let palette = route.palette(s, layout, desktop);
        if desktop
            && route == pages::Route::LocalTracks
            && s.player.has_session
            && !layout.own_color()
        {
            palette.album_palette(s.cover_id(s.selected))
        } else {
            palette
        }
    } else if s.settings.open {
        layout
    } else {
        page_layout
    };
    // On the landing pages keep the transport accent tied to the same song
    // when the sidebar collapses into the phone tabs.
    let sidebar_layout = if desktop || (main_tab && !s.settings.open) {
        desktop::profile::palette(s, dock_layout)
    } else {
        dock_layout
    };
    let mut dock = navigation::DockLayout::new(cx, dock_layout, width, &s.settings);
    dock.layout.accent = sidebar_layout.accent;
    if desktop {
        dock.tab_height = 0.;
        dock.can_toggle_queue = insets.can_toggle_queue;
        dock.mini_height = if dock.minimal {
            (38. * scale + 38.).max(80.)
        } else {
            let theme = dock.mini_theme();
            theme.art_size.max(35. * scale + 18.) + 2. * theme.art_inset
        };
    }
    let hide_local = youtube_browse
        && !s.player.open
        && !s.status.active()
        && !s.settings.open
        && matches!(
            s.pages.current(),
            None | Some(
                pages::Route::YouTube
                    | pages::Route::Account(girabrani_platform::services::Service::YouTube)
            )
        );
    let resume = hide_local && s.pages.youtube_home.can_resume(s);
    let idle_home = home && !desktop && !s.player.has_session && !s.player.open && !resume;
    if resume {
        dock.minimal = false;
        dock.mini_height = (40. * scale + 20.).max(64.);
    } else if empty || hide_local || idle_home {
        dock.mini_height = 0.;
    }
    viewport = viewport.scroll_edge_fade(if desktop {
        16.
    } else if cfg!(target_os = "android") {
        0.
    } else {
        8.
    });
    let clearance =
        if short_youtube || bottom > 0.0 || ((mobile_album || browser.is_some()) && dock.stacked) {
            8.0
        } else if desktop {
            16.
        } else {
            28.0
        };
    // Keep the viewport stable as the tab row folds.
    let full_reserved = dock.height() + clearance;
    let under = !matches!(browser, Some(pages::Route::List(_)));
    if under && !resume && dock.shrinks() && s.dock_scroll.small {
        dock.shrink(s.settings.fold_to_cover);
    }
    let reserved = dock.height() + clearance;
    let profile = (desktop && !s.player.open && progress == 0.)
        .then(|| desktop::profile::Reveal::new(s, dock, margin));
    let shift = profile.as_ref().map_or(0., |menu| menu.shift);
    let mut mini = dock;
    mini.width -= shift;
    s.schedule_progress(
        cx,
        show_queue && s.desktop_lyrics && !s.player.open,
        (dock.mini_height > 0.).then(|| mini.wave_width()),
    );
    let travel = (cx.window_height() - bottom - clearance - dock.height()).max(1.0);
    if layout.metal || s.settings.previews_metal() {
        // Freeze reflections during the handoff, then resume on the visible
        // controls with the same phase as the mini-player.
        let settled = if s.player.open {
            progress == 1.
                && (!s.pages.covers_player() || desktop::behind_player(s))
                && !s.player.video.watching(s.selected)
        } else {
            progress == 0.
        };
        s.metal_motion
            .update(cx, dock.motion != rune::Spring::NONE && settled);
    }
    let bar = if (empty || hide_local) && desktop && !resume {
        el().inert()
    } else {
        mini.draw(s, strings, travel, progress, resume)
    }
    .pin(
        Some(left + margin + shift),
        None,
        None,
        Some(bottom + clearance),
    );
    // The profile reveal already interpolates both edges on one clock.
    // An inherited layout spring would lag behind the menu.
    let bar = if desktop {
        bar.key("desktop-dock").motion(rune::Spring::NONE)
    } else {
        bar
    };
    // The sheet's frame driver appears before the dock while settling. Keep
    // Rune from mounting a second dock and crossfading the two full layers.
    let bar = if desktop {
        bar
    } else {
        bar.key("player-dock")
            .mount_whole()
            .transition(rune::Transition::none())
    };
    let keyboard = if searching && !s.settings.open && s.pages.current().is_none() {
        cx.keyboard_inset()
    } else {
        0.
    };
    let (page_bottom, scroll_space) = dock.scroll_insets(bottom, full_reserved);
    let inset = if keyboard > bottom + reserved {
        // The native host draws edge to edge, including behind the IME.
        // Leave the last result reachable without dismissing the keyboard.
        keyboard - page_bottom + 8.
    } else if dock.overlays_content() {
        // Only the trailing spacer changes. At the end of the Library
        // the last shortcut sits just above the visible row.
        let padding = if overview && mobile_library {
            reserved + bottom - page_bottom + 12.
        } else {
            scroll_space + 16.
        };
        list = list.pb(padding);
        // Let the page flow behind the floating dock so the glass has content
        // underneath and folding the dock never reflows the list.
        viewport = dock.scroll_under_dock(viewport, scroll_space);
        0.
    } else {
        list = list.pb(8. + dock.folded_space());
        reserved + 8.
    };
    if mobile_album && !mobile_artist {
        let threshold = page_layout.banner_threshold(width, cx.window_height(), false);
        viewport = library::watch_banner(viewport, false, threshold);
    } else if desktop && searching {
        // Desktop Search unmounts while Preferences occupies its column.
        let offset = s.scroll_positions[Tab::Search as usize];
        viewport = viewport
            .on_mount_any(move |tx| tx.scroll_to_instant("viewport", 0., offset))
            .on_scroll_offset_state(|s: &mut State, pos, tx| {
                s.scroll_positions[Tab::Search as usize] = pos.offset[1];
                tx.live_only();
            });
    } else {
        viewport = dock.watch_scroll(viewport);
    }
    // Swap the header and rows as one surface. Only the matched sleeve should
    // survive the route change, never the outgoing search results.
    page = page
        .key(if album {
            "album-page"
        } else if nested {
            "collection-page"
        } else {
            "main-page"
        })
        .mount_whole()
        .transition(rune::Transition::none())
        .pb(page_bottom + inset);
    let surface = if album {
        "album"
    } else if nested {
        "collection"
    } else {
        ["home", "library", "search"][s.tab as usize]
    };
    let content = viewport.child(list);
    #[cfg(target_os = "android")]
    let content = if local_home && !empty && !dock.minimal {
        let edges = s
            .home_edges
            .get_or_init(|| [rune::Live::new(0.), rune::Live::new(1.)]);
        let bottom_fade = if dock.tab_height > 0. {
            0.
        } else if inset > 0. {
            8.
        } else {
            dock.bottom_fade(reserved)
        };
        layout.fade_home_edges(
            content,
            s.cover_id(s.selected),
            [8., bottom_fade],
            dock.refracting_tabs(),
            edges.clone(),
        )
    } else {
        content
    };
    let page = el()
        .key(format!("surface-{surface}"))
        .w_full()
        .h_full()
        .child(page.child(content));
    // During a glass tab switch the lens animates over the destination.
    // Fading in a full-screen layer would cache the empty first frame as
    // the strip's backdrop until the lens finishes contracting.
    let page = if !desktop && dock.refracting_tabs() && s.dock_lens.switching() && !album && !nested
    {
        page.transition(rune::Transition::none())
    } else {
        look::entering(page, [0., 10.])
    };
    let revealing_album =
        matches!(browser, Some(pages::Route::Release(_))) && !desktop && s.pages.revealing_album();
    let page = page.hidden(s.settings.open || (browser.is_some() && !revealing_album));
    // At full expansion the opaque sheet reaches all four edges. Keep the
    // columns laid out so the viewport and sidebar retain their scroll
    // positions, but skip painting them until the first frame of a dismissal.
    // A detail page can hide the sheet, leaving the desktop visible again.
    let player_covers_page = progress == 1. && s.pages.current().is_none();
    let under_player = |element: El| {
        element
            .opacity(if player_covers_page { 0. } else { 1. })
            .opacity_motion(rune::Spring::NONE)
    };
    let page = if desktop {
        under_player(page)
    } else {
        // Resizing the scroll viewport would move rows under the user's
        // finger when a swipe reverses. Only clip the paint.
        let height = cx.window_height();
        let sheet_edge = travel * (1. - progress) + dock.sheet_radius(progress);
        // On Liquid Home the root paints the wash above the toolbar. Once
        // even the rounded corners cover the toolbar we can skip all rows.
        let home_covered = cfg!(target_os = "android")
            && local_home
            && root_home_wash
            && player::motion::lift(progress) == 1.
            && sheet_edge <= page_top;
        let visible = if progress == 1. || home_covered {
            0.
        } else if !cfg!(target_os = "android")
            && player::motion::lift(progress) == 1.
            && available < player::WIDE
        {
            sheet_edge
        } else {
            // On Android a moving clip resizes offscreen targets for the
            // tilted sleeves every frame. Keep them stable until covered.
            height
        };
        el().w_full()
            .h(visible)
            .clip_y()
            .opacity(if visible == 0. { 0. } else { 1. })
            .opacity_motion(rune::Spring::NONE)
            .child(page.absolute(0., 0.).h(height))
    };
    let mut root = el()
        .w_full()
        .h_full()
        .children((!covered_search).then_some(page));
    // Rune still fades colors under Reduce Motion unless the spring is disabled.
    if layout.style == Style::Liquid && layout.dynamic && layout.reduced_motion {
        root = root.motion(rune::Spring::NONE);
    }
    // Keep the source mounted for Back, but stop compositing its wash once
    // the opaque collection or queue editor fills the phone.
    let covered = cfg!(target_os = "android")
        && !desktop
        && !s.settings.open
        && s.pages.opaque
        && matches!(
            s.pages.current(),
            Some(pages::Route::Lists | pages::Route::List(_) | pages::Route::Queue)
        );
    // The page fades in over its own color, never over a bare window.
    root = if player_covers_page || covered {
        root
    } else if root_home_wash && desktop {
        layout.desktop_wash(
            root,
            s.cover_id(s.selected),
            (left + margin + width * 0.20) / cx.window_width(),
            [width, if overview { 260. } else { 460. }],
        )
    } else if root_home_wash && cfg!(target_os = "android") && !navigation::software_renderer(cx) {
        layout.mobile_wash(root, s.cover_id(s.selected), overview, cx.window_height())
    } else if root_home_wash {
        layout.home_wash(root, s.cover_id(s.selected), overview)
    } else {
        root.fill(if desktop_collection {
            dock_layout.background
        } else {
            background
        })
    };
    if let Some(driver) = s.player.frame_driver(progress) {
        root = root.child(driver);
    }
    if mobile_album && !s.settings.open {
        // Keep system icons readable as both the cover and tracks scroll behind them.
        root = page_layout.shade_status_bar(root, top);
        if s.album_scrolled && !mobile_artist {
            let tracks = s
                .library_ids()
                .filter(|&i| match s.collection {
                    library::Page::AlbumArtist(artist) => library::album_artist(s, i) == artist,
                    _ => true,
                })
                .collect();
            root = root.child(
                library::compact_header(s, page_layout, strings, name, tracks, width)
                    .absolute(left + margin, top),
            );
        }
        root = root.child(
            page_layout
                .album_back(strings)
                .absolute(left + margin + 8., top + 4.)
                .on_press(library::Page::back),
        );
        if mobile_artist && spotlight.is_some() {
            root = root.child(library::artist_tools(s, page_layout, strings).pin(
                None,
                Some(top + 4.),
                Some(right + margin + 8.),
                None,
            ));
        } else if !s.album_scrolled || mobile_artist {
            root = root.child(pages::design::button(page_layout, strings).pin(
                None,
                Some(top + 4.),
                Some(right + margin + 8.),
                None,
            ));
        }
    }
    if desktop {
        root = root.child(under_player(
            desktop::sidebar(
                s,
                sidebar_layout,
                strings,
                columns,
                cx.window_height() - top - bottom,
                (desktop::bar_height(cx) > 0.).then_some(window_bar),
            )
            .w(margin)
            .pin(Some(left), Some(top), None, Some(bottom)),
        ));
    }
    if let Some(queue_width) = queue_width {
        root = root.child(under_player(
            desktop::panel(
                s,
                dock,
                strings,
                queue_width,
                cx.window_height() - top - bottom,
                s.lyric_effects(cx),
                progress > 0. || s.player.open,
            )
            .w(queue_width)
            .pin(None, Some(top), Some(right), Some(bottom)),
        ));
    }
    if let Some(route) = browser.filter(|_| desktop) {
        let panel =
            pages::desktop_collection(s, route, cx, dock_layout, strings, width, (dock, reserved))
                .pin(
                    Some(left + margin),
                    Some(top),
                    Some(right + trailing),
                    Some(bottom),
                );
        root = root.child(panel).child(bar);
    } else if let Some(route) = browser {
        let panel = pages::page(
            s,
            route,
            cx,
            dock_layout,
            strings,
            width,
            Some((dock, reserved)),
        )
        .child(bar);
        root = root.child(panel);
    } else if preferences {
        let area = [
            left + margin,
            if show_queue {
                width
            } else {
                available - margin
            },
        ];
        let prefs = settings::desktop(s, cx, layout, strings, area, dock, reserved);
        root = root.child(prefs).child(bar);
    } else if s.settings.open {
        let prefs = settings::page(s, cx, layout, strings, width, full_reserved, dock);
        root = if let Some(route) = settings_page {
            let palette = route.palette(s, layout, desktop);
            let page = pages::page(
                s,
                route,
                cx,
                palette,
                strings,
                width,
                Some((dock, reserved)),
            );
            root.child(prefs.hidden(true)).child(page.child(bar))
        } else {
            root.child(prefs.child(bar))
        };
    } else {
        root = root.child(bar);
    }
    if desktop {
        root = root.child(desktop::content_edge(
            layout,
            left + margin,
            top,
            right,
            bottom,
            queue_width,
        ));
        let center = (top + cx.window_height() - bottom) / 2.;
        root = insets.handles(root, s, sidebar_layout, strings, [left, center, right]);
    }
    let cover = |cx: &mut Cx<State>, route: pages::Route| {
        pages::page(
            s,
            route,
            cx,
            route.palette(s, layout, desktop),
            strings,
            desktop::Columns::single_width(available, scale),
            None,
        )
    };
    let mut over = s.pages.current().filter(|_| {
        tool.is_none()
            && browser.is_none()
            && settings_page.is_none()
            && !desktop::in_settings(s, cx)
    });
    // It stays below while the player closes too.
    let root = if progress > 0. && s.pages.all_in_settings() || desktop::behind_player(s) {
        root.children(over.take().map(|route| cover(cx, route)))
    } else {
        root
    };
    let root = if s.player.open || progress > 0.0 {
        let (sheet, header) = player::sheet(s, cx, dock, strings, margin, travel, progress);
        if s.pages.current().is_none()
            || browser.is_some()
            || settings_page.is_some()
            || tool.is_some()
            || desktop::in_settings(s, cx)
            || desktop::behind_player(s)
        {
            window_bar.player = Some(header);
        }
        root.child(sheet.hidden(over.is_some()))
    } else if desktop_collection {
        root.on_escape(State::leave)
    } else if nested && browser.is_none() && !s.settings.open {
        root.on_escape(library::Page::back)
            .on_back_gesture(|s: &mut State, event, tx| {
                if event == rune::BackGestureEvent::Committed {
                    library::Page::back(s, tx);
                }
                true
            })
    } else {
        root
    };
    let root = if let Some(route) = tool {
        root.child(pages::tool_panel(s, route, cx, layout, strings))
    } else {
        root.children(over.map(|route| cover(cx, route)))
    };
    let root = root
        .children(profile.and_then(|menu| menu.menu(s, sidebar_layout, strings, cx, clearance)));
    let root = settings::with_picker(root, s, cx, layout, strings, width);
    let root = root.children(pages::tools::queue_menu(s, cx, layout, strings));
    let toast_width = (width - 32.).min(420.);
    let root = root.children(
        radio::undo(s, layout, strings, toast_width)
            .map(|button| button.absolute(left + margin + (width - toast_width) / 2., top + 12.)),
    );
    held::layer(root, s, cx, layout, strings)
}

fn album_scene(s: &mut State, style: Style) {
    s.catalog = Catalog::album();
    s.style = style;
    s.settings.detached_search = true;
    // Offscreen snapshots run scene setup but skip the native on_ready callback.
    #[cfg(feature = "capture")]
    if let Ok(route) = std::env::var("GIRABRANI_PAGE") {
        capture::preview(s, &route);
        if let Some(path) = std::env::var_os("GIRABRANI_CLIP") {
            pages::motion::preview(s, std::path::Path::new(&path));
        }
    }
}

fn poll(s: &mut State, now: f64, tx: &mut rune::Tx) -> bool {
    // Keep caption buttons and Android's system icons legible when the app
    // overrides the system theme.
    #[cfg(not(target_os = "ios"))]
    {
        use rune::ColorScheme;
        #[cfg(target_os = "android")]
        let immersive = if s.youtube_active() {
            // Liquid's video sheet always uses a dark palette.
            s.style == Style::Liquid
        } else {
            s.player.dark_header.get()
        };
        #[cfg(not(target_os = "android"))]
        let immersive = false;
        let scheme = if s.welcome == Some(welcome::Step::Intro) || immersive {
            ColorScheme::Dark
        } else {
            match s.settings.dark {
                Some(true) => ColorScheme::Dark,
                Some(false) => ColorScheme::Light,
                None => ColorScheme::System,
            }
        };
        if s.bar_scheme != scheme {
            s.bar_scheme = scheme;
            tx.set_color_scheme(scheme);
        }
    }
    s.checkpoint();
    // Native Rune snaps clock-driven scroll requests unless the frame opts into motion
    // before layout. The lyrics list issues a request only when the cue changes.
    if s.following_lyrics() {
        tx.animated();
    }
    let redraw = s.pages.finish_album_back(now)
        | controls::finish_swipe(s, now)
        | s.dock_scroll.poll(tx, s.settings.reduce_dock_motion)
        | s.dock_lens.poll(tx, &s.dock_scroll)
        | s.sidebar.poll(tx)
        | knob::ButtonLens::poll(s, tx)
        | s.player.scene_moving.get()
        | s.player.poll_record()
        | s.poll_lyric_search()
        | player::video::poll(s, now, tx)
        | held::poll(s, now, tx)
        | s.expire_undo(now)
        | look::metal::Motion::poll(s, now, tx)
        | welcome::turn(s, now, tx);
    s.title_motion.poll(now, tx);
    player::fluid::poll(s, now, tx);
    #[cfg(youtube_player)]
    let redraw = player::youtube::poll(s, now, tx) | redraw;
    #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
    let redraw = s.turntable.poll(now, tx) | redraw;
    #[cfg(any(
        target_os = "ios",
        target_os = "android",
        target_env = "ohos",
        feature = "capture"
    ))]
    let redraw = s.pages.import.poll(tx) | welcome::poll(s, now, tx) | redraw;
    redraw
}

pub fn start() {
    let initial_size = if cfg!(any(
        target_os = "android",
        target_os = "ios",
        target_env = "ohos"
    )) {
        (430., 840.)
    } else {
        (1280., 820.)
    };
    #[cfg(feature = "capture")]
    let started = std::time::Instant::now();
    #[cfg(all(
        feature = "capture",
        not(any(target_os = "android", target_os = "ios", target_env = "ohos"))
    ))]
    let view: fn(&State, &mut Cx<State>) -> El =
        if std::env::var("GIRABRANI_PAGE").as_deref() == Ok("mini-window") {
            desktop::mini::view
        } else {
            view
        };
    let spec = AppSpec::<State> {
        setup: Some(|s, waker| {
            #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
            s.player.fullscreen.reader.set_waker(waker.clone());
            s.player.pressing.set_waker(waker);
        }),
        poll: Some(poll),
        #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
        on_key: Some(shortcuts::fallback),
        min_size: Some((320.0, 440.0)),
        scenes: &[
            #[cfg(feature = "capture")]
            ("appearance", |s| {
                settings::Settings::appearance_scene(s, Style::Liquid)
            }),
            #[cfg(feature = "capture")]
            ("appearance-material", |s| {
                settings::Settings::appearance_scene(s, Style::Material)
            }),
            #[cfg(feature = "capture")]
            ("appearance-miuix", |s| {
                settings::Settings::appearance_scene(s, Style::Miuix)
            }),
            #[cfg(feature = "capture")]
            ("settings", |s| {
                s.catalog = Catalog::album();
                s.settings.open = true;
            }),
            #[cfg(feature = "capture")]
            ("settings-material", |s| {
                s.catalog = Catalog::album();
                s.settings.open = true;
                s.style = Style::Material;
            }),
            #[cfg(feature = "capture")]
            ("settings-miuix", |s| {
                s.catalog = Catalog::album();
                s.settings.open = true;
                s.style = Style::Miuix;
            }),
            #[cfg(feature = "capture")]
            ("home", |s| {
                s.catalog = Catalog::album();
                s.tab = Tab::Home;
            }),
            #[cfg(feature = "capture")]
            ("home-material", |s| {
                s.catalog = Catalog::album();
                s.tab = Tab::Home;
                s.style = Style::Material;
            }),
            #[cfg(feature = "capture")]
            ("home-miuix", |s| {
                s.catalog = Catalog::album();
                s.tab = Tab::Home;
                s.style = Style::Miuix;
            }),
            ("liquid", |s| album_scene(s, Style::Liquid)),
            ("material", |s| album_scene(s, Style::Material)),
            ("miuix", |s| album_scene(s, Style::Miuix)),
            #[cfg(feature = "capture")]
            ("lyrics", |s| s.lyrics_scene(Style::Liquid)),
            #[cfg(feature = "capture")]
            ("lyrics-material", |s| s.lyrics_scene(Style::Material)),
            #[cfg(feature = "capture")]
            ("lyrics-miuix", |s| s.lyrics_scene(Style::Miuix)),
            #[cfg(feature = "capture")]
            ("halfway", |s| {
                s.catalog = Catalog::album();
                s.sync_playback(0, Status::Paused, 8000);
            }),
            #[cfg(feature = "capture")]
            ("player", |s| {
                s.catalog = Catalog::album();
                s.player.open = true;
            }),
            #[cfg(feature = "capture")]
            ("player-material", |s| {
                s.catalog = Catalog::album();
                s.style = Style::Material;
                s.player.open = true;
            }),
            #[cfg(feature = "capture")]
            ("player-miuix", |s| {
                s.catalog = Catalog::album();
                s.style = Style::Miuix;
                s.player.open = true;
            }),
        ],
        ..AppSpec::new("Girabrani", initial_size, initial_state, view)
    };
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    if let Err(error) = rune::set_app_icon(art::ICON_PNG) {
        eprintln!("Girabrani: {error}");
    }
    #[cfg(target_os = "android")]
    let mut launch_pending = true;
    let app = App::new(spec)
        .on_frame_drawn(move |rt| {
            #[cfg(target_os = "android")]
            if launch_pending && !rt.state.restoring_library() {
                launch_pending = !girabrani_platform::content_ready();
            }
            look::metal::Motion::observe_scroll(rt);
        })
        .effect_compositor(lens::Glass::default())
        // The player draws these first. Compile them before it opens, not during its opening.
        .prewarm_effects(PREWARMED)
        .prewarm_shaders([look::metal::shader(), player::fluid::shader()])
        .chrome(rune::Chrome {
            full_size_content: false,
            ..rune::Chrome::DEFAULT
        });
    // On iOS, Windfoil's GPU-filled glyph masks can disappear after switching
    // pages or artwork. Use antialiased CoreText-style masks for the whole app.
    #[cfg(target_os = "ios")]
    let app = app.font_smoothing(rune::FontSmoothing::Off);
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    let app = if cfg!(feature = "capture") && std::env::var_os("GIRABRANI_PHONE").is_some() {
        app
    } else {
        app.titlebar(desktop::TITLEBAR)
    };
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    let app = app.on_key_capture(shortcuts::capture);
    #[cfg(feature = "capture")]
    let app = capture::instrument(app, started);
    let handle = app.handle();
    if boot::plain_launch() {
        boot::start(handle.clone(), true, false);
    }
    app.on_ready(move |_| {
        #[cfg(target_os = "android")]
        art::warm_player_parts();
        let worker = handle.clone();
        handle.update(move |state, tx| {
            state.handle = Some(worker.clone());
            #[cfg(all(feature = "capture", target_os = "ios"))]
            if std::env::var_os("GIRABRANI_PAGE").is_some() {
                album_scene(state, Style::Liquid);
            }
            if state.library_ready {
                // The restored song could not read its lyrics before the window existed.
                state.load_embedded_lyrics();
                #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
                state.load_sidecar();
                boot::opened(state, tx);
                return;
            }
            let pending = boot::pending().unwrap_or_else(|| {
                boot::start(
                    worker.clone(),
                    state.catalog.tracks().is_empty(),
                    state.benchmark,
                );
                boot::pending().expect("just started")
            });
            std::thread::spawn(move || {
                let result = pending.recv();
                worker.update(move |s, tx| {
                    tx.instant();
                    match result {
                        Ok(boot) => boot.apply(s),
                        Err(_) => {
                            s.library_ready = true;
                            s.settings.failed = true;
                        }
                    }
                    boot::opened(s, tx);
                });
            });
        });
    })
    .run();
}

rune::android_main!(start);
#[cfg(target_env = "ohos")]
rune::ohos_main!(start);

fn initial_state() -> State {
    #[cfg(feature = "capture")]
    if let Some(state) = capture::native_scene() {
        return state;
    }
    let mut state = State {
        tab: if boot::plain_launch() {
            Tab::Home
        } else {
            Tab::default()
        },
        #[cfg(feature = "capture")]
        benchmark: std::env::var_os("GIRABRANI_MEASURE").is_some(),
        #[cfg(feature = "capture")]
        list_only: std::env::var("GIRABRANI_MEASURE").as_deref() == Ok("list"),
        #[cfg(feature = "capture")]
        baseline: std::env::var_os("GIRABRANI_BASELINE").is_some(),
        ..State::default()
    };
    // Early restoration may already request a pressing before AppSpec::setup.
    state.player.pressing = rune::Latest::default().debounce(std::time::Duration::from_millis(60));
    state.populate_tags(0);
    if let Some(boot) = boot::early() {
        boot.apply(&mut state);
    }
    art::prepare_player();
    state
}

impl State {
    fn fresh_library_state(&mut self) -> State {
        // Keep the window's wake callback across a late restore or import.
        // A pressing for the previous library must not land in the new one.
        self.player.pressing.cancel();
        let mut state = initial_state();
        state.handle = self.handle.take();
        state.player.pressing = std::mem::take(&mut self.player.pressing);
        #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
        {
            self.player.fullscreen.reader.cancel();
            state.player.fullscreen.reader = std::mem::take(&mut self.player.fullscreen.reader);
        }
        state
    }

    fn populate_tags(&mut self, start: usize) {
        // A library read at launch can arrive after these slots were sized.
        let slots = self.pages.years.len().min(self.pages.composers.len());
        for i in start..girabrani_library::local_count().min(slots) {
            if let Some(track) = girabrani_library::local_track(i) {
                self.pages.years[i] = track.year.clone().unwrap_or_default();
                self.pages.composers[i] = track.composer.clone().unwrap_or_default();
            }
        }
    }
}

#[cfg(any(test, feature = "capture"))]
fn runtime(count: usize, style: Style, dark: bool, width: f32, scale: f32) -> rune::Runtime<State> {
    let state = State {
        catalog: Catalog::fixture(count),
        benchmark: true,
        style,
        ..initial_state()
    };
    let mut runtime = rune::Runtime::new(
        state,
        view,
        (width, 844.0),
        rune::Env {
            system_dark: dark,
            scale: 2.0,
        },
    );
    runtime.set_system_text_scale(scale);
    runtime.frame(0.0);
    runtime
}

/// Timings include input and scene construction. There is no display or GPU submission.
#[cfg(feature = "capture")]
pub fn measure_scroll() {
    use std::time::Instant;
    let dark = std::env::var_os("GIRABRANI_DARK").is_some();
    let scale = if std::env::var_os("GIRABRANI_LARGE").is_some() {
        2.0
    } else {
        1.0
    };
    for size in [10_000, 50_000] {
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            for hz in [60, 120] {
                let mut rt = runtime(size, style, dark, 390.0, scale);
                let dt = 1.0 / f64::from(hz);
                let mut samples = Vec::with_capacity(600);
                for frame in 0..660 {
                    let start = Instant::now();
                    rt.wheel(180.0, 400.0, -2400.0 / hz as f32);
                    rt.frame(dt);
                    let nanos = start.elapsed().as_nanos();
                    if frame >= 60 {
                        samples.push(nanos);
                    }
                }
                let offset = rt.scroll_offset_f64("viewport").unwrap().1;
                assert!(offset > 10_000.0, "scroll stalled at {offset}");
                assert!(rt.panic_report().is_none());
                if std::env::var_os("GIRABRANI_COUNT_ROWS").is_some() {
                    let mounted = rt
                        .elements()
                        .iter()
                        .filter(|el| {
                            el.key
                                .as_deref()
                                .is_some_and(|key| key.starts_with("track-"))
                        })
                        .count();
                    eprintln!("{size},{style:?},{hz},{offset},{mounted}");
                }
                for nanos in samples {
                    println!("scroll,{size},{style:?},{nanos},{hz}");
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_restore_never_mounts_home_or_starts_onboarding_early() {
        for width in [390., 1280.] {
            let state = State {
                tab: Tab::Home,
                ..State::default()
            };
            let mut rt = rune::Runtime::new(state, view, (width, 820.), rune::Env::default());
            rt.set_system_reduced_motion(true);
            rt.frame(0.);
            assert!(rt.panic_report().is_none());
            assert!(rt.find("launch-surface").is_some());
            for key in [
                "tab-home",
                "source-picker",
                "surface-home",
                "record-label",
                "first-import",
                "welcome",
                "empty-add-music",
                "pick-folder",
            ] {
                assert!(rt.find(key).is_none(), "{key} visible at {width}");
            }
            rt.update(|s, tx| {
                tx.instant();
                s.catalog = Catalog::album();
                s.library_ready = true;
            });
            rt.frame(0.016);
            assert!(rt.find("launch-surface").is_none());
            assert!(rt.find("shuffle-all").is_some());
            assert!(rt.find("first-import").is_none());
            tap(&mut rt, "tab-search");
            assert!(rt.state.tab == Tab::Search);
        }
    }

    #[test]
    fn restore_with_no_music_shows_onboarding_or_the_deferred_home() {
        let state = State {
            tab: Tab::Home,
            ..State::default()
        };
        let mut rt = rune::Runtime::new(state, view, (390., 820.), rune::Env::default());
        for i in 0..60 {
            rt.frame(i as f64 / 120.);
            assert!(rt.find("source-picker").is_none());
            assert!(rt.find("tab-home").is_none());
        }
        rt.update(|s, tx| {
            tx.instant();
            s.library_ready = true;
            s.welcome = Some(welcome::Step::Intro);
        });
        rt.frame(0.5);
        assert!(rt.find("tab-home").is_none());
        assert!(rt.find("launch-surface").is_none());
        assert!(rt.find("welcome-heading").is_some());
        rt.set_system_reduced_motion(true);
        rt.update(|s, _| {
            s.welcome = None;
            s.music_deferred = true;
        });
        rt.frame(0.516);
        assert!(rt.find("empty-add-music").is_some());
        assert!(rt.find("first-import").is_none());
    }

    pub(super) fn album_runtime(width: f32, height: f32, scale: f32) -> rune::Runtime<State> {
        let state = State {
            catalog: Catalog::album(),
            selected: 1,
            query: rune::TextEdit::new("echo park"),
            ..State::default()
        };
        let mut rt = rune::Runtime::new(state, view, (width, height), rune::Env::default());
        rt.set_system_text_scale(scale);
        rt.set_system_reduced_motion(true);
        rt.frame(0.0);
        rt
    }

    pub(crate) fn open_settings(rt: &mut rune::Runtime<State>) {
        if rt.find("desktop-profile").is_some() {
            tap(rt, "desktop-profile");
        }
        tap(rt, "settings");
    }

    pub(super) fn tap(rt: &mut rune::Runtime<State>, key: &str) {
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(rt.panic_report().is_none());
    }

    pub(super) fn touch_edge(rt: &mut rune::Runtime<State>, key: &str, offset: f32) {
        use rune::TouchPhase;
        let (x, y) = rt.find(key).unwrap();
        rt.touch(1, TouchPhase::Started, x, y + offset, 0.);
        rt.touch(1, TouchPhase::Ended, x, y + offset, 0.1);
        rt.frame(0.016);
        assert!(rt.panic_report().is_none());
    }

    #[test]
    fn format_edges_open_details_without_seeking() {
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            for (width, height) in [(320., 700.), (390., 844.)] {
                for offset in [-21., 21.] {
                    let mut rt = album_runtime(width, height, 1.);
                    rt.update(move |s, tx| {
                        tx.instant();
                        s.style = style;
                        s.sync_playback(1, Status::Paused, 8500);
                        s.player.expand();
                    });
                    rt.frame(0.016);
                    touch_edge(&mut rt, "audio-format", offset);
                    assert_eq!(rt.state.player.elapsed(), 8500);
                    assert_eq!(
                        rt.state.pages.current(),
                        Some(pages::Route::Format(1)),
                        "{style:?} {width} {offset}"
                    );
                }
            }
        }
    }

    #[test]
    fn search_keeps_focus_when_the_field_moves_below_the_title() {
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            let mut rt = album_runtime(1360., 820., 1.);
            rt.update(move |s, tx| {
                tx.instant();
                s.style = style;
                s.tab = Tab::Search;
                s.search_query = rune::TextEdit::new("Luce");
            });
            rt.frame(0.016);
            let [left, top, width, height] = rt.presented("source-picker").unwrap().0;
            let [x, y, _, h] = rt.presented("search").unwrap().0;
            assert!(
                left + width <= x && y < top + height && top < y + h,
                "{style:?}"
            );
            tap(&mut rt, "search");
            assert!(rt.ime_area().is_some());

            rt.set_viewport((440., 956.), 1.);
            rt.frame(0.016);
            let [_, top, _, height] = rt.presented("source-picker").unwrap().0;
            let [_, y, _, _] = rt.presented("search").unwrap().0;
            assert!(top + height <= y, "{style:?}");
            assert!(rt.ime_area().is_some(), "{style:?}");
            assert_eq!(rt.state.search_query.text, "Luce");
            tap(&mut rt, "source-picker");
            assert!(rt.find("source-Local").is_some(), "{style:?}");
        }
    }

    #[test]
    fn search_and_editor_carets_stay_centered_at_both_text_scales() {
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            for scale in [1., 2.] {
                let mut rt = album_runtime(430., 920., scale);
                rt.update(move |s, _| s.style = style);
                rt.frame(0.016);
                for key in ["search", "settings-query", "tag-title", "tag-composer"] {
                    match key {
                        "settings-query" => rt.update(settings::show_overview),
                        "tag-title" => rt.update(|s, tx| s.show(pages::Route::Tags(Some(1)), tx)),
                        _ => {}
                    }
                    rt.frame(0.016);
                    tap(&mut rt, key);
                    let (_, center) = rt.find(key).unwrap();
                    let [_, top, _, height] = rt.ime_area().expect("focused text input");
                    assert!(
                        (top + height * 0.5 - center).abs() <= 1.,
                        "{style:?} {scale} {key}: {top} {height} {center}"
                    );
                }
            }
        }
    }

    #[test]
    fn featured_song_respects_library_filters_and_enqueue_preference() {
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            let mut rt = album_runtime(360., 800., 1.);
            rt.update(move |s, _| {
                s.style = style;
                s.tab = Tab::Home;
                s.query = rune::TextEdit::default();
                s.sync_playback(1, Status::Paused, 8500);
                s.queue = vec![1, 0];
                s.settings.track_action = 2;
                s.settings.filter.minimum_rating = 5;
                s.ratings[2] = 5;
                s.recently_played = vec![0, 2];
            });
            rt.frame(0.016);
            assert!(rt.find("recent-0").is_none());
            assert!(rt.find("shuffle-all").is_some());
            tap(&mut rt, "recent-2");
            assert_eq!(rt.state.additions, vec![2]);
            assert_eq!(rt.state.selected, 1);
            assert_eq!(rt.state.player.elapsed(), 8500);
            rt.update(|s, _| s.settings.hide_recent = true);
            rt.frame(0.016);
            assert!(rt.find("tile-2").is_some());
            assert!(rt.find("tile-0").is_none());
        }
    }

    #[test]
    fn filtered_home_and_search_link_to_library_settings() {
        for tab in [Tab::Home, Tab::Search] {
            let mut rt = album_runtime(360., 800., 2.);
            rt.update(move |s, _| {
                s.tab = tab;
                s.query = rune::TextEdit::default();
                s.settings.filter.minimum_rating = 5;
            });
            rt.frame(0.016);
            assert!(rt.find("shuffle-all").is_none());
            rt.update(|_, tx| tx.scroll_center_in("viewport", "review-filters"));
            rt.frame(0.016);
            tap(&mut rt, "review-filters");
            assert!(rt.state.settings.open);
            assert!(rt.find("min-rating--1").is_some());
            assert!(rt.back_gesture(rune::BackGestureEvent::Committed));
            rt.frame(0.016);
            assert!(!rt.state.settings.open);
            assert!(rt.state.tab == tab);
            assert!(rt.find("review-filters").is_some());
        }
    }

    #[test]
    fn search_heading_opens_full_collection_and_back_restores_search() {
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            let mut rt = album_runtime(360., 800., 1.);
            rt.update(move |s, _| {
                s.style = style;
                s.tab = Tab::Search;
                s.query = rune::TextEdit::default();
                s.sync_playback(1, Status::Paused, 8500);
            });
            rt.frame(0.016);
            tap(&mut rt, "search-artists");
            assert_eq!(rt.state.collection, library::Page::Artists);
            tap(&mut rt, "back");
            assert!(rt.state.tab == Tab::Search);
            assert!(rt.find("search-artists").is_some());
            assert_eq!(rt.state.selected, 1);
            assert_eq!(rt.state.player.elapsed(), 8500);
        }
    }

    #[cfg(feature = "capture")]
    #[test]
    fn home_collections_return_to_the_same_idle_home() {
        use pages::Route;
        let mut rt = album_runtime(376., 798., 1.);
        rt.update(|s, _| {
            s.style = Style::Miuix;
            capture::preview(s, "recent");
        });
        rt.frame(0.016);
        tap(&mut rt, "settings");
        assert!(rt.state.settings.open);
        assert!(rt.back_gesture(rune::BackGestureEvent::Committed));
        rt.frame(0.016);
        let select = |rt: &mut rune::Runtime<State>, key: &str| {
            rt.update(|_, tx| tx.scroll_center_in("viewport", key.to_owned()));
            rt.frame(0.016);
            tap(rt, key);
        };
        select(&mut rt, "page-Stats");
        assert_eq!(rt.state.pages.current(), Some(Route::Stats));
        tap(&mut rt, "page-back");
        for i in 0..3 {
            select(&mut rt, &format!("shortcut-list-{i}"));
            assert_eq!(rt.state.pages.current(), Some(Route::List(i)));
            tap(&mut rt, "page-back");
        }
        for i in [0, 1, 3] {
            select(&mut rt, &format!("shortcut-artist-{i}"));
            assert_eq!(
                rt.state.collection,
                library::Page::Artist(rt.state.catalog.artist(i))
            );
            tap(&mut rt, "back");
        }
        assert!(rt.state.tab == Tab::Home && rt.find("expand").is_none());
        rt.update(|s, _| s.sync_playback(1, Status::Paused, 8500));
        rt.frame(0.016);
        assert!(rt.find("expand").is_some());
    }

    #[test]
    fn upcoming_keeps_the_pulled_cover_visible_after_a_track_change() {
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            let mut rt = album_runtime(390., 844., 1.);
            rt.update(move |s, _| {
                s.style = style;
                s.tab = Tab::Home;
                s.sync_playback(0, Status::Playing, 0);
                s.pages.pulled = Some(7);
            });
            rt.frame(0.016);
            rt.update(|s, _| s.sync_playback(1, Status::Playing, 0));
            for _ in 0..3 {
                rt.frame(0.016);
            }
            let [left, _, width, _] = rt.presented("home-next").unwrap().0;
            let [x, _, w, _] = rt.presented("next-7").unwrap().0;
            assert!(
                x >= left - 1. && x + w <= left + width + 1.,
                "{style:?} cover {x} + {w}, shelf {left} + {width}"
            );
        }
    }

    #[test]
    fn hiding_vinyl_reflows_only_the_shelf_and_keeps_mini_labels_in_place() {
        let mut rt = album_runtime(390., 840., 1.);
        rt.update(|s, _| {
            s.tab = Tab::Home;
            s.query = rune::TextEdit::default();
            s.sync_playback(0, Status::Paused, 0);
        });
        rt.frame(0.016);
        let front = |rt: &rune::Runtime<State>| rt.presented("next-1").unwrap().0;
        let original = front(&rt);
        assert!(original[2] > original[3]);
        let labels = rt.presented("mini-title").unwrap().0;
        assert!(rt.find("mini-vinyl").is_none());
        rt.update(|s, _| s.settings.hide_vinyl = true);
        rt.frame(0.016);
        let square = front(&rt);
        assert_eq!(square[2], square[3]);
        assert!(rt.find("mini-art").is_some());
        assert_eq!(rt.presented("mini-title").unwrap().0, labels);
        rt.update(|s, _| s.settings.hide_vinyl = false);
        rt.frame(0.016);
        assert_eq!(front(&rt)[2], original[2]);
        assert_eq!(rt.presented("mini-title").unwrap().0, labels);
    }

    #[test]
    fn a_record_leaves_the_shelf_before_it_plays_or_opens() {
        let width = |rt: &rune::Runtime<State>, key: &str| rt.presented(key).unwrap().0[2];
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            let mut rt = album_runtime(430., 840., 1.);
            rt.update(move |s, tx| {
                s.style = style;
                s.tab = Tab::Home;
                s.query = rune::TextEdit::default();
                s.output = Some(Output::new(std::sync::Arc::new(|_, _, _| {})));
                s.sync_playback(0, Status::Paused, 0);
                tx.scroll_center_in("viewport", "next-2");
            });
            rt.frame(0.016);
            rt.set_system_reduced_motion(false);
            let closed = width(&rt, "next-2");
            tap(&mut rt, "next-2");
            assert_eq!((rt.state.selected, rt.state.pages.pulled), (0, Some(2)));
            // The sleeve slides: it passes through the widths between.
            let mut widths = vec![closed];
            for _ in 0..60 {
                rt.frame(1. / 60.);
                widths.push(width(&rt, "next-2"));
            }
            let open = *widths.last().unwrap();
            assert!(open > closed + 80., "{style:?} {widths:?}");
            assert!(
                widths
                    .iter()
                    .any(|w| (closed + 20.0..open - 20.).contains(w)),
                "{style:?} {widths:?}"
            );
            rt.set_system_reduced_motion(true);
            tap(&mut rt, "next-2");
            assert_eq!(rt.state.selected, 2);

            rt.update(|s, tx| {
                s.tab = Tab::Library;
                tx.scroll_to_instant("viewport", 0., 0.);
            });
            rt.frame(0.016);
            // Flipping through the crate by hand brings later records to the front.
            let (x, y) = rt.find("library-covers").unwrap();
            rt.pointer_down(x, y);
            for step in 1..=10 {
                rt.pointer_move(x - 18. * step as f32, y);
                rt.frame(0.016);
            }
            rt.pointer_up(x - 180., y);
            rt.frame(0.016);
            assert!(
                rt.state.pages.shelf_pulled.is_some_and(|i| i > 0),
                "{style:?}"
            );
            assert_eq!(rt.state.selected, 2);
            tap(&mut rt, "library-shelf-2");
            assert_eq!(rt.state.pages.shelf, library::Shelf::Artists);
            tap(&mut rt, "library-cover-1");
            assert_eq!(rt.state.collection, library::Page::Overview);
            tap(&mut rt, "library-cover-1");
            assert_eq!(rt.state.collection, library::Page::Artist("Echo Park"));
        }
    }

    #[test]
    fn library_drill_down_and_home_links_keep_the_original_track_and_view() {
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            let mut rt = album_runtime(430.0, 840.0, 1.0);
            rt.update(move |s, tx| {
                s.style = style;
                s.query = rune::TextEdit::default();
                s.sync_playback(1, Status::Paused, 8500);
                tx.scroll_to_instant("viewport", 0.0, 26.0);
            });
            rt.frame(0.016);
            tap(&mut rt, "artists");
            tap(&mut rt, "credit-Luce");
            assert_eq!(rt.state.collection, library::Page::Artist("Luce"));
            assert!(rt.find("track-2").is_some() && rt.find("track-1").is_none());
            rt.update(|_, tx| tx.scroll_center_in("viewport", "more-2"));
            rt.frame(0.016);
            tap(&mut rt, "more-2");
            tap(&mut rt, "track-favorite");
            assert!(rt.state.favorites[2]);
            tap(&mut rt, "page-back");
            rt.update(|_, tx| tx.scroll_to_instant("viewport", 0., 0.));
            rt.frame(0.016);
            tap(&mut rt, "artist-info");
            tap(&mut rt, "sort");
            tap(&mut rt, "order-1");
            assert_eq!(rt.state.order, girabrani_library::Sort::Artist);
            tap(&mut rt, "page-back");
            tap(&mut rt, "back");
            tap(&mut rt, "back");
            assert_eq!(rt.scroll_offset_f64("viewport").unwrap().1, 26.0);
            tap(&mut rt, "albums");
            tap(&mut rt, "album");
            assert_eq!(rt.state.collection, library::Page::Album);
            assert!(rt.find("search").is_none());
            tap(&mut rt, "tab-search");
            assert!(rt.find("search").is_some());
            tap(&mut rt, "tab-library");
            assert!(rt.find("album-art").is_some());
            let back = rt.find("back").unwrap();
            rt.update(|_, tx| tx.scroll_to_instant("viewport", 0., 180.));
            rt.frame(0.016);
            assert!(rt.scroll_offset_f64("viewport").unwrap().1 > 0.);
            assert_eq!(rt.find("back"), Some(back));
            tap(&mut rt, "back");
            tap(&mut rt, "back");
            tap(&mut rt, "saved");
            assert!(rt.find("track-2").is_some() && rt.find("track-0").is_none());
            tap(&mut rt, "tab-home");
            rt.update(|_, tx| tx.scroll_center_in("viewport", "home-artist"));
            rt.frame(0.016);
            tap(&mut rt, "home-artist");
            assert_eq!(rt.state.collection, library::Page::Artist("Echo Park"));
            tap(&mut rt, "back");
            assert!(rt.state.tab == Tab::Home);
            tap(&mut rt, "home-album");
            assert_eq!(rt.state.collection, library::Page::Album);
            tap(&mut rt, "back");
            tap(&mut rt, "tab-library");
            assert_eq!(rt.state.collection, library::Page::Favorites);
            assert_eq!((rt.state.selected, rt.state.player.elapsed()), (1, 8500));
        }
    }

    #[test]
    fn navigation_restores_scroll_filters_playback_and_open_queue() {
        for scale in [1.0, 2.0] {
            let mut rt = album_runtime(360.0, 684.0, scale);
            rt.update(|s, tx| {
                s.query = rune::TextEdit::new("e");
                s.sync_playback(1, Status::Paused, 8500);
                tx.scroll_to_instant("viewport", 0.0, 56.0);
            });
            rt.frame(0.016);
            let offset = |rt: &rune::Runtime<State>| rt.scroll_offset_f64("viewport").unwrap().1;
            let library = offset(&rt);
            assert!(library > 0.0);
            tap(&mut rt, "tab-home");
            assert!(rt.find("tile-0").is_some());
            assert_eq!(offset(&rt), 0.0);
            rt.update(|_, tx| tx.scroll_to_instant("viewport", 0.0, 82.0));
            rt.frame(0.016);
            rt.update(|s, _| s.change_style(Style::Material));
            rt.frame(0.016);
            assert_eq!(rt.state.style, Style::Material);
            assert_eq!(offset(&rt), 82.0);
            tap(&mut rt, "tab-search");
            assert_eq!(offset(&rt), 0.0);
            if scale == 2.0 {
                rt.wheel(120.0, 380.0, -228.0);
                rt.frame(0.016);
            }
            tap(&mut rt, "artist-1");
            assert_eq!(rt.state.search_query.text, "Echo Park");
            tap(&mut rt, "tab-library");
            assert_eq!(offset(&rt), library);
            assert_eq!(rt.state.query.text, "e");
            tap(&mut rt, "tab-home");
            assert_eq!(offset(&rt), 82.0);
            tap(&mut rt, "tab-search");
            assert!(rt.find("track-6").is_some());
            assert!(rt.find("track-0").is_none());
            tap(&mut rt, "expand");
            if scale == 2.0 {
                rt.update(|_, tx| tx.scroll_to_instant("player-body", 0.0, 220.0));
                rt.frame(0.016);
            }
            tap(&mut rt, "queue");
            tap(&mut rt, "player-actions");
            rt.update(|_, tx| tx.scroll_center_in("page-body", "player-style"));
            rt.frame(0.016);
            tap(&mut rt, "player-style");
            assert_eq!(rt.state.style, Style::Miuix);
            assert!(rt.find("queue-1").is_some());
            tap(&mut rt, "collapse");
            assert_eq!(rt.state.selected, 1);
            assert_eq!(rt.state.player.elapsed(), 8500);
            assert!(rt.state.tab == Tab::Search);
        }
    }

    #[test]
    fn compact_phone_tabs_keep_accessible_names_and_fit_large_text() {
        let tabs = [Tab::Home, Tab::Library, Tab::Search];
        for (style, max_width) in [(Style::Material, 326.), (Style::Miuix, 262.)] {
            for (width, height, scale) in [(440., 956., 1.), (320., 820., 2.)] {
                let all_labels = style == Style::Miuix || scale > 1.;
                let mut rt = album_runtime(width, height, scale);
                rt.update(move |s, _| {
                    s.style = style;
                    s.settings.language = 1;
                    s.sync_playback(1, Status::Paused, 8500);
                });
                rt.frame(0.016);
                for selected in [Tab::Library, Tab::Home] {
                    if selected == Tab::Home {
                        tap(&mut rt, "tab-home");
                    }
                    assert!(rt.state.tab == selected);
                    let [left, top, w, h] = rt.presented("nav-bar").unwrap().0;
                    assert!((left + w * 0.5 - width * 0.5).abs() <= 1., "{style:?}");
                    assert!(left >= 0. && left + w <= width + 0.5 && top + h <= height + 0.5);
                    if scale == 1. {
                        assert!(w <= max_width + 0.5, "{style:?} bar is too wide: {w}");
                        if style == Style::Miuix {
                            assert!((h - 56.).abs() <= 0.5, "Miuix bar height: {h}");
                        }
                    } else if style == Style::Miuix {
                        assert!(h > 56., "Miuix bar should grow with the text");
                    }
                    let pitch = (w - 8.) / tabs.len() as f32;
                    let tree = rt.accessibility_tree();
                    let elements = rt.elements();
                    for (i, tab) in tabs.into_iter().enumerate() {
                        let (key, name, _) = tab.destination(&strings::IT);
                        let [x, y, tw, th] = rt.presented(key).unwrap().0;
                        assert!(tw >= 48. && th >= 48., "{style:?} {key}: {tw} × {th}");
                        assert!((tw - pitch).abs() <= 1. && (th - h + 8.).abs() <= 1.);
                        assert!((x - left - 4. - pitch * i as f32).abs() <= 1., "{key}");
                        assert!((y - top - 4.).abs() <= 1., "{key}");
                        let (_, node) = tree
                            .nodes
                            .iter()
                            .find(|(_, n)| n.author_id() == Some(key))
                            .unwrap();
                        assert_eq!(node.label(), Some(name), "{key}");
                        assert_eq!(node.is_selected(), Some(tab == selected), "{key}");
                        let caption = elements.iter().find(|e| {
                            !e.exiting && e.path.contains(key) && e.text.as_deref() == Some(name)
                        });
                        assert_eq!(caption.is_some(), all_labels || tab == selected, "{key}");
                        if let Some(label) = caption {
                            let [cx, cy, cw, ch] = label.rect;
                            assert!(cx >= x - 1. && cx + cw <= x + tw + 1., "{key}");
                            assert!(cy >= y - 1. && cy + ch <= y + th + 1., "{key}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn compact_tabs_use_the_liquid_lens_only_when_allowed() {
        for style in [Style::Material, Style::Miuix] {
            let mut rt = album_runtime(390., 844., 1.);
            rt.poll = Some(poll);
            rt.update(move |s, _| s.style = style);
            let has =
                |rt: &rune::Runtime<State>, mark| rt.effect_slots().any(|slot| slot.mark == mark);
            let check_row = |rt: &rune::Runtime<State>| {
                let mut row = rt
                    .effect_slots()
                    .filter(|s| matches!(s.mark, lens::FROST | lens::TABS));
                let capture = row.next().unwrap();
                let strip = row.next().unwrap();
                assert_eq!((capture.mark, strip.mark), (lens::FROST, lens::TABS));
                assert!(capture.backdrop && !strip.backdrop && row.next().is_none());
                assert!(capture.rect[2] + 2. * capture.bleed >= strip.rect[2]);
                capture.rect
            };
            for reduced in [false, true] {
                rt.set_system_reduced_motion(reduced);
                // Let the new style's different row height settle first.
                for _ in 0..10 {
                    rt.frame(0.08);
                }
                let at_rest = check_row(&rt);
                assert!(!has(&rt, lens::TAB_LENS));
                let bubble = rt.presented("tab-bubble");
                assert_eq!(bubble.is_some(), style == Style::Material);
                if let Some(([x, y, w, h], _)) = bubble {
                    let [left, top, width, height] = rt.presented("selection").unwrap().0;
                    assert!(x > left && x + w < left + width);
                    assert!(y > top && y + h < top + height);
                }
                let (x, y) = rt.find("tab-library").unwrap();
                rt.pointer_down(x, y);
                rt.frame(0.016);
                assert_eq!(check_row(&rt), at_rest);
                let lens = rt
                    .effect_slots()
                    .find(|slot| slot.mark == lens::TAB_LENS && slot.backdrop)
                    .map(|slot| slot.data[0].abs());
                let tone = if style == Style::Material { 2. } else { 1. };
                assert_eq!(lens, (!reduced).then_some(tone), "{style:?}");
                rt.pointer_up(x, y);
                // Advance through travel, settling and the final rebound.
                for _ in 0..10 {
                    rt.frame(0.08);
                }
                assert!(!has(&rt, lens::TAB_LENS));
                assert_eq!(check_row(&rt), at_rest);
                assert_eq!(
                    rt.presented("tab-bubble").is_some(),
                    style == Style::Material
                );
            }
            rt.set_system_reduced_transparency(true);
            rt.frame(0.016);
            assert!(!has(&rt, lens::TABS));
            assert!(!has(&rt, lens::FROST));
            assert!(rt.presented("tab-bubble").is_none());
            rt.set_system_reduced_transparency(false);
            rt.set_system_increased_contrast(true);
            rt.frame(0.016);
            assert!(!has(&rt, lens::TABS));
            assert!(rt.presented("tab-bubble").is_none());
            rt.set_system_increased_contrast(false);
            rt.update(|s, _| s.settings.glass = Some(100));
            rt.frame(0.016);
            assert!(!has(&rt, lens::TABS));
            assert!(rt.presented("tab-bubble").is_none());
            // Low blur keeps the tinted selection without the moving lens.
            for blur in [1, 0] {
                rt.update(move |s, _| {
                    s.restore(&[("blur".into(), rune::rune_json::Value::Int(blur))].into());
                    s.style = style;
                });
                rt.frame(0.016);
                assert!(!has(&rt, lens::TABS));
                assert_eq!(
                    rt.presented("tab-bubble").is_some(),
                    style == Style::Material && blur > 0
                );
            }
        }
    }

    #[test]
    fn dragging_the_dock_previews_then_commits_or_cancels() {
        use rune::TouchPhase;

        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            let mut rt = album_runtime(360.0, 800.0, 1.0);
            rt.poll = Some(poll);
            rt.update(move |s, _| {
                s.style = style;
                s.sync_playback(1, Status::Paused, 8500);
            });
            rt.frame(0.016);
            let (x, y) = rt.find("tab-library").unwrap();
            let end = rt.find("tab-search").unwrap().0;
            for (i, phase) in [TouchPhase::Cancelled, TouchPhase::Ended]
                .into_iter()
                .enumerate()
            {
                let t = i as f64;
                rt.touch(1, TouchPhase::Started, x, y, t);
                let middle = (x + end) / 2.;
                rt.touch(1, TouchPhase::Moved, middle + 4., y, t + 0.1);
                rt.frame(0.016);
                assert_eq!(rt.state.dock_preview.as_ref().unwrap().index, 2);
                rt.touch(1, TouchPhase::Moved, middle + 12., y, t + 0.15);
                rt.frame(0.016);
                assert!((rt.find("selection").unwrap().0 - middle - 12.).abs() < 1.);
                assert!(rt.state.tab == Tab::Library && !rt.state.settings.open);
                rt.touch(1, phase, end, y, t + 0.2);
                rt.frame(0.016);
                assert!(rt.state.dock_preview.is_none());
                assert_eq!(rt.state.tab == Tab::Search, phase == TouchPhase::Ended);
                assert!(!rt.state.settings.open);
            }
            let home = rt.find("tab-home").unwrap().0;
            for (t, reduced) in [(1.3, true), (1.6, false)] {
                rt.set_system_reduced_motion(reduced);
                rt.frame(0.016);
                rt.touch(1, TouchPhase::Started, end, y, t);
                rt.touch(1, TouchPhase::Moved, end + 28., y, t + 0.1);
                rt.frame(0.016);
                let edge = rt.find("selection").unwrap().0;
                if reduced {
                    assert_eq!(edge, end);
                } else {
                    for _ in 0..32 {
                        rt.frame(0.016);
                    }
                    let edge = rt.find("selection").unwrap().0;
                    let bound = rt.find("tab-search").unwrap().0;
                    assert!(
                        edge > bound && edge <= bound + 4. * lens::TAB_SHELL_SCALE,
                        "{style:?} {edge} {end} {bound}"
                    );
                }
                rt.touch(1, TouchPhase::Cancelled, end + 28., y, t + 0.2);
                rt.frame(0.016);
                assert!(rt.state.tab == Tab::Search && rt.state.dock_preview.is_none());
            }
            rt.touch(1, TouchPhase::Started, end, y, 2.0);
            rt.touch(1, TouchPhase::Moved, home, y, 2.1);
            rt.touch(1, TouchPhase::Ended, home, y, 2.2);
            rt.frame(0.016);
            assert!(!rt.state.settings.open && rt.state.tab == Tab::Home);
            assert_eq!(rt.state.query.text, "echo park");
            assert_eq!((rt.state.selected, rt.state.player.elapsed()), (1, 8500));
        }
    }

    #[test]
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    fn liquid_record_header_centers_rating_between_touch_targets() {
        for (width, height) in [(320., 640.), (374., 800.), (412., 915.), (430., 840.)] {
            let mut rt = album_runtime(width, height, 1.);
            rt.set_safe_area([48., 0., 24., 0.]);
            for view in [settings::PlayerView::Turntable, settings::PlayerView::Vinyl] {
                rt.update(|s, _| {
                    s.style = Style::Liquid;
                    s.settings.player_view = view;
                });
                rt.frame(0.);
                tap(&mut rt, "expand");
                let [left, score, right] = ["collapse", "rating", "player-output"]
                    .map(|key| rt.presented(key).expect(key).0);
                for [_, y, w, h] in [left, score, right] {
                    assert!(w >= 48. && h >= 48. && y == score[1]);
                }
                assert!(
                    (score[0] + score[2] * 0.5 - width * 0.5).abs() <= 0.5,
                    "{score:?}"
                );
                assert!(left[0] + left[2] <= score[0] && score[0] + score[2] <= right[0]);
                assert!((left[0] - (width - right[0] - right[2])).abs() <= 0.5);
                let rim_top = if let Some((art, _)) = rt.presented("stage-art") {
                    art[1]
                } else {
                    // The progress arc extends beyond the vinyl itself.
                    rt.presented("vinyl").unwrap().0[1] - 8.5
                };
                let gap = rim_top - (score[1] + score[3]);
                assert!(gap >= 7.5, "record gap at {width}×{height}: {gap}");
                if height == 640. {
                    tap(&mut rt, "rating");
                    let body = rt.presented("player-body").unwrap().0;
                    let vinyl = rt.presented("vinyl").unwrap().0;
                    let tools = rt.presented("utilities").unwrap().0;
                    assert!(vinyl[1] - 8.5 >= body[1], "{vinyl:?} in {body:?}");
                    assert!(
                        tools[1] + tools[3] <= body[1] + body[3],
                        "{tools:?} in {body:?}"
                    );
                    tap(&mut rt, "rating");
                }
                tap(&mut rt, "collapse");
            }
        }
    }

    fn inline_phone(style: Style) -> rune::Runtime<State> {
        fn phone(s: &State, cx: &mut Cx<State>) -> El {
            let (mut layout, strings) = appearance(s, cx);
            layout.inline_controls = true;
            layout.inline_glass = s.settings.blur_scale() <= 1.;
            page(s, cx, layout, strings, &mut Default::default())
        }
        let mut state = State {
            style,
            tab: Tab::Home,
            catalog: Catalog::album(),
            selected: 1,
            ..State::default()
        };
        state.settings.player_view = settings::PlayerView::Classic;
        state.sync_playback(1, Status::Paused, 8500);
        rune::Runtime::new(state, phone, (390., 866.), rune::Env::default())
    }

    fn folding_phone() -> rune::Runtime<State> {
        let mut rt = inline_phone(Style::Liquid);
        rt.state.settings.detached_search = true;
        rt.poll = Some(poll);
        rt.core_mut().enable_motion_needs_cause();
        rt.set_system_reduced_motion(false);
        rt.frame(0.);
        rt
    }

    #[test]
    fn liquid_buttons_refract_only_on_press_and_rebound_without_resizing_icons() {
        use rune::TouchPhase;
        let mut rt = inline_phone(Style::Liquid);
        rt.poll = Some(poll);
        rt.set_system_reduced_motion(false);
        rt.frame(0.);
        let bubble = |rt: &rune::Runtime<State>| {
            rt.effect_slots()
                .find(|s| s.mark == lens::BUBBLE)
                .map(|s| (s.data[2], s.data[3], s.backdrop, s.rect))
        };
        for key in ["settings", "play"] {
            let (x, y) = rt.find(key).unwrap();
            let bounds = rt.presented(key).unwrap().0;
            assert!(bubble(&rt).is_none());
            rt.touch(1, TouchPhase::Started, x, y, 0.);
            for _ in 0..3 {
                rt.frame(0.016);
            }
            let (lift, flex, backdrop, rect) = bubble(&rt).expect(key);
            assert!(lift > 0. && flex > 0. && backdrop, "{key}: {lift} {flex}");
            assert_eq!(bounds, rect);
            assert_eq!(bounds, rt.presented(key).unwrap().0);
            for _ in 0..16 {
                rt.frame(0.016);
            }
            assert!(bubble(&rt).unwrap().0 > 0.95);
            rt.touch(1, TouchPhase::Cancelled, x, y, 0.32);
            for _ in 0..3 {
                rt.frame(0.016);
            }
            assert!(bubble(&rt).unwrap().1 < 0.);
            rt.frame(0.4);
            assert!(bubble(&rt).is_none());
        }
        rt.set_system_reduced_motion(true);
        rt.frame(0.);
        let (x, y) = rt.find("play").unwrap();
        rt.touch(1, TouchPhase::Started, x, y, 1.);
        rt.frame(0.08);
        assert!(bubble(&rt).is_none());
    }

    #[test]
    fn liquid_button_groups_keep_independent_targets() {
        for width in [320., 374., 430.] {
            let mut rt = inline_phone(Style::Liquid);
            rt.state.output = Some(Output::new(std::sync::Arc::new(|_, _, _| {})));
            rt.state.set_queue(vec![1, 2]);
            rt.set_viewport((width, 800.), 1.);
            rt.set_system_reduced_motion(true);
            rt.frame(0.);
            let check = |rt: &rune::Runtime<State>, keys: &[&str]| {
                let mut edge = 0.;
                for key in keys {
                    let ([x, _, w, h], _) = rt.presented(key).unwrap();
                    assert!(x >= edge && w >= 48. && h >= 48., "{width}: {key}");
                    edge = x + w;
                }
                assert!(edge <= width);
            };
            check(&rt, &["play", "next"]);
            tap(&mut rt, "expand");
            check(
                &rt,
                &[
                    "player-shuffle",
                    "player-previous",
                    "player-play",
                    "player-next",
                    "player-repeat",
                ],
            );
            tap(&mut rt, "player-next");
            assert_eq!(rt.state.selected, 2);
            tap(&mut rt, "player-previous");
            assert_eq!(rt.state.selected, 1);
        }
    }

    #[test]
    fn folded_cover_keeps_the_three_tabs_and_opens_the_player() {
        for (width, height, detached) in
            [(390., 866., false), (390., 866., true), (340., 720., true)]
        {
            let mut rt = folding_phone();
            rt.set_viewport((width, height), 1.);
            rt.update(|s, _| {
                s.settings.fold_to_cover = true;
                s.settings.detached_search = detached;
            });
            rt.frame(0.016);
            let expanded_y = rt.presented("dock").unwrap().0[1];
            let scroll = |rt: &mut rune::Runtime<State>, dy, frames| {
                rt.wheel(196., 370., dy);
                for _ in 0..frames {
                    rt.frame(0.016);
                    let ([x, y, w, h], _) = rt.presented("dock").unwrap();
                    assert!(y >= expanded_y - 1., "dock overshot {expanded_y} at {y}");
                    let ([left, top, width, _], _) = rt.presented("tab-search").unwrap();
                    assert!(
                        left + width <= x + 1. || y + h <= top + 1.,
                        "Search overlaps dock: {x} {y} {w} {h} vs {left} {top} {width}"
                    );
                    if let Some(([left, _, width, _], opacity)) = rt.presented("mini-actions") {
                        assert!(
                            opacity == 0. || left + width <= x + w + 1.,
                            "actions {left} + {width} at {opacity}, dock {x} + {w}"
                        );
                    }
                }
            };
            let start = rt.presented("mini-art").unwrap().0;
            scroll(&mut rt, -160., 22);
            assert!(rt.find("mini-actions").is_none());
            assert!(rt.find("mini-vinyl").is_none());
            let [x, y, w, h] = rt.presented("dock").unwrap().0;
            assert!((w - h).abs() < 1. && x > width - 90. && y > start[1]);
            for key in ["tab-home", "tab-library", "tab-search"] {
                let [left, top, width, height] = rt.presented(key).unwrap().0;
                assert!(left >= 0. && left + width <= x && top >= y && top + height <= y + h + 1.);
            }
            assert_shared_frost(&rt);
            scroll(&mut rt, 160., 22);
            assert_eq!(rt.presented("mini-art").unwrap().0, start);
            assert_eq!(rt.presented("mini-actions").unwrap().1, 1.);
            for _ in 0..3 {
                scroll(&mut rt, -160., 5);
                scroll(&mut rt, 160., 4);
            }
            scroll(&mut rt, -160., 22);
            tap(&mut rt, "mini-art");
            assert!(rt.state.player.open);
        }
    }

    #[test]
    fn playlist_drag_changes_the_header_without_folding_the_dock() {
        use rune::TouchPhase;
        let mut rt = folding_phone();
        rt.set_viewport((390., 720.), 1.);
        rt.update(|s, tx| {
            s.pages.lists.push(girabrani_library::Playlist {
                name: "Mix".into(),
                tracks: (0..8).collect(),
                rule: None,
            });
            s.show(pages::Route::List(0), tx);
        });
        let dt = 1. / 120.;
        for _ in 0..60 {
            rt.frame(dt);
        }
        let dock = rt.presented("dock").unwrap().0;
        rt.touch(1, TouchPhase::Started, 180., 480., 0.);
        for step in 1..=96 {
            let distance = step.min(96 - step) as f32 * 6.;
            rt.touch(
                1,
                TouchPhase::Moved,
                180.,
                480. - distance,
                step as f64 * dt,
            );
            rt.frame(dt);
            assert!(!rt.state.dock_scroll.small);
            assert_eq!(rt.presented("dock").unwrap().0, dock);
            if step == 48 {
                assert!(rt.find("collection-transport").is_some());
            }
        }
        rt.touch(1, TouchPhase::Ended, 180., 480., 97. * dt);
        rt.frame(dt);
        assert!(rt.find("collection-transport").is_none());
        assert!(rt.panic_report().is_none());
    }

    #[test]
    fn reversing_a_fold_keeps_tabs_above_the_gesture_area() {
        let mut rt = folding_phone();
        let row = rt.find("tab-home").unwrap().1;
        rt.touch(1, rune::TouchPhase::Started, 196., 400., 0.);
        for step in 1..=52 {
            let phase = if step < 32 {
                rune::TouchPhase::Moved
            } else {
                rune::TouchPhase::Ended
            };
            if step <= 32 {
                let distance = step.min(32 - step) as f32 * 6.;
                rt.touch(1, phase, 196., 400. - distance, step as f64 / 100.);
            }
            rt.frame(0.01);
            let ([left, _, width, _], _) = rt.presented("dock").unwrap();
            let ([buttons, _, span, _], _) = rt.presented("mini-actions").unwrap();
            assert!(
                buttons + span <= left + width + 1.,
                "step {step}: {} vs {}",
                buttons + span,
                left + width
            );
            if step == 16 {
                assert!(rt.find("dock-tabs").is_some());
            }
            if let Some((_, home)) = rt.find("tab-home") {
                assert!((home - row).abs() < 1.);
                let ([x, _, width, _], _) = rt.presented("dock").unwrap();
                let ([next, _, side, _], opacity) = rt.presented("next").unwrap();
                assert!(opacity == 0. || next + side <= x + width + 1.);
            }
        }
        assert_eq!(rt.presented("tab-home").unwrap().1, 1.);
        assert_eq!(rt.presented("next").unwrap().1, 1.);
    }

    #[test]
    fn detached_search_joins_the_last_tab_and_springs_clear_on_cancel() {
        use rune::TouchPhase;
        let gap = |rt: &rune::Runtime<State>| {
            let mut tabs = rt.effect_slots().filter(|s| s.mark == lens::TABS);
            let bar = tabs.find(|s| s.data[1] > 1.).unwrap();
            let search = tabs.find(|s| s.data[1] == 1.).unwrap();
            assert!(!bar.backdrop && !search.backdrop);
            search.rect[0] - (bar.rect[0] + bar.rect[2])
        };
        let mut rt = folding_phone();
        let (x, y) = rt.find("tab-search").unwrap();
        let home = rt.find("tab-home").unwrap().0;
        let library = rt.find("tab-library").unwrap().0;
        let rest = gap(&rt);
        assert!((rest - lens::SEARCH_GAP).abs() <= 1.);
        let settle = |rt: &mut rune::Runtime<State>| {
            for _ in 0..50 {
                rt.frame(0.01);
            }
        };
        rt.touch(1, TouchPhase::Started, x, y, 0.);
        settle(&mut rt);
        assert!(gap(&rt).abs() <= 1., "pressed gap {}", gap(&rt));
        rt.touch(1, TouchPhase::Cancelled, x, y, 0.5);
        settle(&mut rt);
        assert!((gap(&rt) - rest).abs() < 0.1);
        assert!(rt.state.tab == Tab::Home);

        rt.touch(2, TouchPhase::Started, home, y, 1.);
        rt.touch(2, TouchPhase::Moved, library, y, 1.1);
        settle(&mut rt);
        assert!(gap(&rt) > 6.5);
        rt.touch(2, TouchPhase::Moved, library + 36., y, 1.6);
        settle(&mut rt);
        assert!(gap(&rt).abs() < 2., "pulled gap {}", gap(&rt));
        rt.touch(2, TouchPhase::Cancelled, library + 36., y, 2.1);
        settle(&mut rt);
        assert!((gap(&rt) - rest).abs() < 0.1);
        assert!(rt.state.tab == Tab::Home);

        rt.set_system_reduced_motion(true);
        rt.frame(0.);
        rt.touch(3, TouchPhase::Started, x, y, 3.);
        settle(&mut rt);
        assert!((gap(&rt) - rest).abs() < 0.1);
        rt.touch(3, TouchPhase::Ended, x, y, 3.5);
        rt.frame(0.01);
        assert!(rt.state.tab == Tab::Search);
    }

    #[test]
    fn detached_search_uses_the_row_frost_with_a_plain_player() {
        let mut rt = folding_phone();
        rt.update(|s, _| {
            s.settings.minimal_player = true;
            s.settings.plain_mini_player = true;
        });
        rt.frame(0.);
        let (x, y) = rt.find("tab-search").unwrap();
        rt.touch(1, rune::TouchPhase::Started, x, y, 0.);
        for _ in 0..24 {
            rt.frame(1. / 120.);
        }
        {
            let mut slots = rt.effect_slots();
            let frost = slots.next().unwrap();
            assert_eq!(frost.mark, lens::FROST);
            assert!(frost.backdrop);
            let bar = slots.next().unwrap();
            let circle = slots.next().unwrap();
            assert_eq!((bar.mark, circle.mark), (lens::TABS, lens::TABS));
            assert!(!bar.backdrop && !circle.backdrop && slots.next().is_none());
            assert_eq!(bar.rect[3], frost.rect[3]);
            assert!((circle.rect[0] - bar.rect[0] - bar.rect[2]).abs() <= 1.);
        }
        rt.touch(1, rune::TouchPhase::Cancelled, x, y, 0.2);
        rt.set_system_reduced_transparency(true);
        rt.frame(0.01);
        assert!(
            rt.effect_slots()
                .all(|slot| !matches!(slot.mark, lens::TABS | lens::FROST))
        );
    }

    #[test]
    fn detached_search_stays_round_and_clear_of_the_player() {
        use rune::TouchPhase;
        for folded in [false, true] {
            let mut rt = folding_phone();
            if folded {
                rt.touch(1, TouchPhase::Started, 196., 400., 0.);
                rt.touch(1, TouchPhase::Moved, 196., 250., 0.1);
                rt.touch(1, TouchPhase::Ended, 196., 250., 0.2);
                for _ in 0..40 {
                    rt.frame(0.016);
                }
            }
            assert_eq!(rt.find("dock-tabs").is_some(), folded);
            let (x, y) = rt.find("tab-search").unwrap();
            let [left, top, width, height] = rt.presented("dock").unwrap().0;
            rt.touch(2, TouchPhase::Started, x, y, 1.);
            for frame in 0..24 {
                rt.frame(0.016);
                assert!(rt.effect_slots().all(|slot| slot.mark != lens::BUBBLE));
                let [sx, sy, w, h] = rt
                    .effect_slots()
                    .find(|slot| {
                        slot.mark == lens::TABS && slot.data[1] == 1. && slot.rect[0] > x - 50.
                    })
                    .unwrap()
                    .rect;
                assert!((w - h).abs() <= 1. && w <= 70., "frame {frame}: {w} x {h}");
                if folded {
                    assert!(sx >= left + width + 4.);
                } else {
                    assert!(sy >= top + height + 4.);
                }
            }
            rt.touch(2, TouchPhase::Ended, x, y, 1.4);
            rt.frame(0.016);
            assert!(rt.state.tab == Tab::Search);
        }
    }

    #[test]
    fn library_shortcuts_end_just_above_the_visible_dock() {
        for folded in [true, false] {
            let mut rt = folding_phone();
            rt.update(move |s, tx| {
                s.tab = Tab::Library;
                s.collection = library::Page::Overview;
                s.query = rune::TextEdit::default();
                tx.scroll_to_instant("viewport", 0., 10000.);
            });
            rt.frame(0.016);
            if folded {
                rt.update(|s, tx| {
                    let mut pos = rune::ScrollPos::default();
                    pos.max[1] = 1000.;
                    pos.offset[1] = 1000.;
                    pos.source = rune::ScrollSource::Direct;
                    navigation::DockScroll::follow(s, pos, tx);
                });
            }
            for _ in 0..32 {
                rt.frame(0.016);
            }
            assert_eq!(rt.find("dock-tabs").is_some(), folded);
            let [_, y, _, h] = rt.presented("library-more").unwrap().0;
            let gap = rt.presented("dock").unwrap().0[1] - y - h;
            assert!((8.0..=16.0).contains(&gap), "folded {folded}, gap {gap}");
            tap(&mut rt, "library-more");
            assert!(rt.find("shortcut-Marks").is_some());
        }
    }

    #[test]
    fn folded_buttons_follow_the_lower_row() {
        let mut rt = folding_phone();
        let row = rt.find("tab-home").unwrap().1;
        rt.touch(1, rune::TouchPhase::Started, 196., 400., 0.);
        for step in 1..=40 {
            let y = 400. - 4. * step as f32;
            rt.touch(1, rune::TouchPhase::Moved, 196., y, step as f64 / 100.);
            rt.frame(0.01);
            if let Some((_, left)) = rt.find("dock-tabs") {
                let right = rt.find("tab-search").unwrap().1;
                assert!((left - right).abs() < 1.);
                assert!((left - row).abs() <= 4., "button {left}, tab row {row}");
            }
        }
        assert!(rt.find("dock-tabs").is_some());
        assert_shared_frost(&rt);
        assert_eq!(
            rt.effect_slots()
                .filter(|slot| slot.mark == lens::TABS && !slot.backdrop)
                .count(),
            3
        );
    }

    #[test]
    fn settings_dock_keeps_the_page_visible_when_returning_to_library() {
        use rune::TouchPhase;
        let mut rt = folding_phone();
        for key in ["settings", "tab-library"] {
            tap(&mut rt, key);
            for _ in 0..40 {
                for element in ["dock", "nav-bar", "tab-search"] {
                    let (_, opacity) = rt.presented(element).unwrap();
                    assert_eq!(opacity, 1., "{element} after {key}");
                }
                rt.frame(0.016);
            }
        }
        assert!(rt.state.tab == Tab::Library && !rt.state.settings.open);
        let (x, y) = rt.find("tab-library").unwrap();
        rt.touch(1, TouchPhase::Started, x, y, 2.);
        let [_, top, _, height] = rt.presented("dock").unwrap().0;
        for _ in 0..24 {
            rt.frame(0.016);
            let [_, edge, _, h] = rt.presented("tab-lens").unwrap().0;
            assert!(
                edge >= top + height + 3.,
                "lens at {edge}, player ends at {}",
                top + height
            );
            assert!(h <= 72.);
        }
        rt.touch(1, TouchPhase::Ended, x, y, 2.4);
    }

    #[test]
    fn liquid_lens_travels_on_tap_and_contracts_before_retiring() {
        use rune::TouchPhase;
        let mut rt = inline_phone(Style::Liquid);
        rt.state.settings.detached_search = false;
        rt.set_system_reduced_motion(false);
        rt.poll = Some(poll);
        rt.core_mut().enable_motion_needs_cause();
        rt.frame(0.);
        let lens_rect = |rt: &rune::Runtime<State>| {
            rt.effect_slots()
                .find(|slot| slot.mark == lens::TAB_LENS)
                .map(|slot| slot.rect)
        };
        let (home, y) = rt.find("tab-home").unwrap();
        let (library, _) = rt.find("tab-library").unwrap();
        assert!(lens_rect(&rt).is_none());
        rt.touch(1, TouchPhase::Started, library, y, 0.);
        rt.frame(0.016);
        assert!(lens_rect(&rt).is_some());
        rt.touch(1, TouchPhase::Ended, library, y, 0.02);
        rt.frame(0.016);
        assert!(rt.state.tab == Tab::Library);
        // The arriving page must be frosted even on the first tap frame.
        assert!(
            rt.effect_slots()
                .any(|s| s.mark == lens::FROST && s.backdrop)
        );
        for _ in 0..5 {
            rt.frame(0.016);
        }
        let [x, _, width, height] = lens_rect(&rt).unwrap();
        let center = x + width / 2.;
        assert!(home < center && center < library);
        assert!(
            rt.effect_slots()
                .any(|s| s.mark == lens::FROST && !s.backdrop)
        );
        // The travelling lens stretches horizontally as it accelerates.
        assert!(
            (56.0..=65.0).contains(&height) && width / height > 1.5,
            "rect {width} x {height} at {center} ({home} -> {library})"
        );
        let lift = |rt: &rune::Runtime<State>| {
            let slot = rt
                .effect_slots()
                .find(|s| s.mark == lens::TAB_LENS)
                .unwrap();
            lens::tab_lift(slot.scale, 1.)
        };
        let rising = lift(&rt);
        for _ in 0..5 {
            rt.frame(0.016);
        }
        let peak = lift(&rt);
        assert!(peak > 0.9 && rising < peak, "rising {rising}, peak {peak}");
        for _ in 0..8 {
            rt.frame(0.016);
        }
        let [x, _, width, settling] = lens_rect(&rt).unwrap();
        assert!(
            rt.effect_slots()
                .any(|s| s.mark == lens::FROST && !s.backdrop)
        );
        assert!((x + width / 2. - library).abs() < 2.);
        assert!(settling > 56. && settling < 70., "settling {settling}");
        assert!((0.1..peak).contains(&lift(&rt)), "settling {}", lift(&rt));
        rt.frame(0.3);
        assert!(lens_rect(&rt).is_none());

        // The hand-off from a live drag must not restart at the old tab.
        rt.touch(2, TouchPhase::Started, library, y, 0.6);
        rt.touch(2, TouchPhase::Moved, home, y, 0.7);
        for _ in 0..3 {
            rt.frame(0.016);
        }
        let [x, _, width, height] = lens_rect(&rt).unwrap();
        let center = x + width / 2.;
        assert!(home < center && center < library, "center {center}");
        assert!(width / height > 1.5, "returning {width} x {height}");
        for _ in 0..13 {
            rt.frame(0.016);
        }
        rt.touch(2, TouchPhase::Ended, home, y, 0.82);
        rt.frame(0.016);
        assert!(
            rt.effect_slots()
                .any(|s| s.mark == lens::FROST && s.backdrop)
        );
        let [x, _, width, height] = lens_rect(&rt).unwrap();
        assert!(
            (x + width / 2. - home).abs() < 8.,
            "{x} + {width}/2 vs {home}"
        );
        assert!(height > 70.);
        // After the first spring crossing only the selection needs to
        // animate. The strip can still use the destination's cached frost.
        rt.frame(0.24);
        assert!(lens_rect(&rt).is_none());
        assert!(
            rt.effect_slots()
                .any(|s| s.mark == lens::FROST && !s.backdrop)
        );
        rt.frame(0.32);
        assert!(
            rt.effect_slots()
                .any(|s| s.mark == lens::FROST && s.backdrop)
        );

        // Releasing off-centre should finish the slide before shrinking.
        let between = home + 0.6 * (library - home);
        rt.touch(3, TouchPhase::Started, home, y, 1.4);
        rt.touch(3, TouchPhase::Moved, between, y, 1.5);
        for _ in 0..16 {
            rt.frame(0.016);
        }
        rt.touch(3, TouchPhase::Ended, between, y, 1.8);
        for _ in 0..5 {
            rt.frame(0.016);
        }
        assert!(rt.state.tab == Tab::Library);
        let [x, _, width, height] = lens_rect(&rt).unwrap();
        assert!(
            height > 64. && height < 72. && lift(&rt) > 0.95,
            "height {height}"
        );
        assert!((x + width / 2. - library).abs() < (library - home) * 0.25);
    }

    #[test]
    fn liquid_tabs_keep_the_same_glass_when_dragged_at_default_and_high_blur() {
        use rune::TouchPhase;
        for (level, scale) in [(2, 1.), (3, 1.5)] {
            let mut rt = inline_phone(Style::Liquid);
            rt.state
                .restore(&[("blur".into(), rune::rune_json::Value::Int(level))].into());
            rt.state.settings.detached_search = false;
            rt.set_system_reduced_motion(false);
            rt.poll = Some(poll);
            rt.frame(0.);
            let marks = |rt: &rune::Runtime<State>| {
                rt.effect_slots().map(|slot| slot.mark).collect::<Vec<_>>()
            };
            let dock = [lens::FROST, lens::TABS, lens::TABS];
            let dragging = [lens::FROST, lens::TABS, lens::TAB_LENS, lens::TABS];
            assert_eq!(marks(&rt), dock);
            let slot = rt.effect_slots().nth(1).unwrap();
            assert_eq!(slot.data[2..], [0.4, scale]);
            assert_eq!(slot.rect[3], 64.);
            let [left, top, w, h] = slot.rect;
            let (x, y) = rt.find("tab-home").unwrap();
            let target = rt.find("tab-library").unwrap().0;
            rt.touch(1, TouchPhase::Started, x, y, 0.);
            rt.touch(1, TouchPhase::Moved, target, y, 0.1);
            rt.frame(0.016);
            assert_eq!(marks(&rt), dragging);
            let held = rt.effect_slots().nth(1).unwrap();
            let [x0, y0, width, height] = held.rect;
            assert!((x0 + width / 2. - (left + w / 2.)).abs() <= 1.);
            assert!((y0 + height / 2. - (top + h / 2.)).abs() <= 1.);
            assert!((width / held.scale - w).abs() <= 1.);
            assert!((height / held.scale - h).abs() <= 1.);
            assert_eq!(
                rt.effect_slots().map(|s| s.backdrop).collect::<Vec<_>>(),
                [false, false, true, false]
            );
            rt.update(|s, tx| {
                let mut pos = rune::ScrollPos::default();
                pos.source = rune::ScrollSource::Momentum;
                navigation::DockScroll::follow(s, pos, tx);
            });
            rt.frame(0.016);
            assert_eq!(marks(&rt), dragging);
            assert_eq!(
                rt.effect_slots().map(|s| s.backdrop).collect::<Vec<_>>(),
                [true, false, true, false]
            );
            rt.touch(1, TouchPhase::Ended, target, y, 0.2);
            rt.frame(0.016);
            assert!(rt.state.tab == Tab::Library);
            rt.update(|s, tx| {
                let mut pos = rune::ScrollPos::default();
                pos.source = rune::ScrollSource::Momentum;
                navigation::DockScroll::follow(s, pos, tx);
            });
            rt.frame(0.016);
            assert_eq!(marks(&rt), dock);
            assert_shared_frost(&rt);
            rt.frame(0.2);
            assert_eq!(marks(&rt), dock);
        }
    }

    fn assert_shared_frost(rt: &rune::Runtime<State>) {
        let mut slots = rt.effect_slots();
        let capture = slots.next().unwrap();
        assert_eq!(capture.mark, lens::FROST);
        assert!(capture.backdrop);
        let [left, top, width, height] = capture.rect;
        for slot in slots {
            assert_eq!(slot.mark, lens::TABS);
            assert!(!slot.backdrop);
            let [x, y, w, h] = slot.rect;
            assert!(x >= left - 1. && x + w <= left + width + 1.);
            assert!(y >= top - 1. && y + h <= top + height + 1.);
        }
    }

    #[test]
    fn home_wash_bands_meet_on_native_pixels_after_resize() {
        let mut rt = rune::Runtime::new(
            State {
                catalog: Catalog::album(),
                style: Style::Liquid,
                ..State::default()
            },
            |s, cx| {
                let (mut layout, _) = appearance(s, cx);
                layout.theme = None;
                layout.mobile_wash(
                    el().w_full().h_full(),
                    s.cover_id(0),
                    false,
                    cx.window_height(),
                )
            },
            (390., 800.),
            rune::Env::default(),
        );
        rt.set_system_reduced_motion(true);
        for (height, scale) in [(2400., 2.625), (2533., 3.), (1081., 2.625)] {
            rt.set_viewport((390., height / scale), scale);
            rt.frame(1. / 120.);
            let first = rt.presented("home-top").unwrap().0;
            let second = rt.presented("home-wash").unwrap().0;
            assert_eq!(first[1], 0.);
            assert!((first[3] - second[1]).abs() < 0.001);
            assert!((first[3] * scale - (height * 0.32).round()).abs() < 0.01);
            assert!(((second[1] + second[3]) * scale - (height * 0.68).round()).abs() < 0.01);
        }
    }

    #[test]
    fn minimal_player_samples_scrolling_home_without_rebuilding_it() {
        let mut rt = inline_phone(Style::Liquid);
        rt.check_live_only(false);
        rt.set_system_reduced_motion(true);
        rt.state.settings.minimal_player = true;
        rt.frame(0.);
        rt.frame(1. / 120.);
        let rebuilds = rt.stats.rebuilds;
        for y in [6., 24., 48., 24., 6., 0.] {
            rt.update_if(|_, tx| {
                tx.instant();
                tx.scroll_to_y_f64("viewport", y);
                false
            });
            rt.frame(1. / 120.);
            assert_eq!(rt.scroll_offset_f64("viewport").unwrap().1, y);
            assert_eq!(rt.stats.rebuilds, rebuilds);
            assert_shared_frost(&rt);
        }
    }

    #[test]
    fn phone_lists_extend_under_both_controls_and_the_gesture_area() {
        for style in [Style::Material, Style::Miuix, Style::Liquid] {
            let mut rt = inline_phone(style);
            rt.set_system_reduced_motion(true);
            rt.set_safe_area([48., 0., 24., 0.]);
            for (minimal, opaque) in [(false, false), (false, true), (true, false)] {
                rt.update(|s, _| {
                    s.settings.minimal_player = minimal;
                    s.settings.opaque = opaque;
                });
                rt.frame(0.);
                for (button, key) in [
                    ("tab-home", "viewport"),
                    ("settings", "preferences-list"),
                    ("pane-appearance", "preferences-list"),
                ] {
                    tap(&mut rt, button);
                    let [_, y, _, h] = rt.presented(key).unwrap().0;
                    assert!(
                        (y + h - 866.).abs() <= 1.,
                        "{style:?} {button} minimal={minimal} opaque={opaque}, bottom={}",
                        y + h
                    );
                    let [_, nav, _, height] = rt.presented("nav-bar").unwrap().0;
                    assert!(nav + height <= 866. - 24.);
                    assert!(rt.presented("dock").unwrap().0[1] < nav);
                }
                rt.update(|_, tx| tx.scroll_to_instant("preferences-list", 0., 100_000.));
                rt.frame(0.);
                let [_, y, _, h] = rt.presented("reset").unwrap().0;
                assert!(y + h <= rt.presented("dock").unwrap().0[1]);
            }
        }
    }

    #[test]
    fn navigation_samples_unfaded_rows_while_scrolling() {
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            let mut rt = inline_phone(style);
            rt.set_system_reduced_motion(true);
            for minimal in [false, true] {
                rt.update(|s, tx| {
                    s.settings.minimal_player = minimal;
                    tx.scroll_to_instant("viewport", 0., 24.);
                });
                rt.frame(0.016);
                let viewport = rt.core().scroll_viewport("viewport").unwrap();
                let [x, y, w, h] = rt.presented("viewport").unwrap().0;
                let (_, nav_y) = rt.find("tab-library").unwrap();
                assert!(y + h > nav_y);
                let (fade, _) =
                    rt.core()
                        .scroll_edge_fade(viewport, [0.; 4], [x, y, x + w, y + h], 1., y + h);
                assert_eq!(fade[3], 0., "{style:?}, minimal = {minimal}");
            }
        }
    }

    #[test]
    fn minimal_player_shares_the_tab_glass_and_can_leave_the_tabs_on_their_own() {
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            let mut rt = inline_phone(style);
            rt.set_system_reduced_motion(true);
            rt.update(|s, _| s.settings.minimal_player = true);
            rt.frame(0.016);
            assert_shared_frost(&rt);
            // Foldable tabs paint first so the moving cover can pass over them.
            let strip = |count: f32| {
                rt.effect_slots()
                    .find(|slot| slot.mark == lens::TABS && slot.data[1] == count)
                    .unwrap()
            };
            let mini = strip(0.);
            let nav = strip(3.);
            assert_eq!(mini.data[2..], nav.data[2..]);
            assert!(mini.rect[1] + mini.rect[3] < nav.rect[1]);
            let bounds = rt.presented("dock").unwrap().0;
            rt.update(|s, _| s.settings.plain_mini_player = true);
            rt.frame(0.016);
            assert_eq!(rt.presented("dock").unwrap().0, bounds);
            let mut tabs = rt.effect_slots().filter(|s| s.mark == lens::TABS);
            let nav = tabs.next().unwrap();
            assert!(nav.data[1] > 1. && tabs.next().is_none());
            assert_eq!(nav.backdrop, style == Style::Liquid);
            assert_eq!(rt.effect_slots().filter(|s| s.backdrop).count(), 1);
            drop(tabs);
            rt.update(|s, _| s.settings.plain_mini_player = false);
            rt.set_system_reduced_transparency(true);
            rt.frame(0.016);
            assert_eq!(rt.effect_slots().count(), 0);
            assert!(rt.find("play").is_some());
        }
    }

    #[test]
    fn desktop_minimal_glass_samples_only_the_player() {
        let mut rt = album_runtime(1360., 820., 1.);
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            rt.update(|s, _| {
                s.style = style;
                s.settings.minimal_player = true;
                s.sync_playback(1, Status::Paused, 8_500);
            });
            rt.frame(0.016);
            let strip = rt
                .effect_slots()
                .find(|slot| slot.mark == lens::TABS && slot.data[1] == 0.)
                .unwrap();
            assert!(strip.backdrop && strip.rect[2] <= 640.);
            assert!(rt.effect_slots().all(|slot| slot.mark != lens::FROST));
        }
    }

    #[test]
    fn lifting_and_reversing_the_mini_player_share_one_live_backdrop() {
        use rune::TouchPhase;
        let mut rt = inline_phone(Style::Liquid);
        rt.set_system_reduced_motion(false);
        rt.frame(0.);
        let (x, y) = rt.find("expand").unwrap();
        rt.touch(1, TouchPhase::Started, x, y, 0.);
        let mut reach = None;
        for (step, distance) in [40., 110., 64.].into_iter().enumerate() {
            rt.touch(
                1,
                TouchPhase::Moved,
                x,
                y - distance,
                (step + 1) as f64 * 0.08,
            );
            rt.frame(0.016);
            let mut slots = rt.effect_slots();
            let frost = slots.next().unwrap();
            assert_eq!(frost.mark, lens::FROST);
            assert!(frost.backdrop);
            assert_eq!(*reach.get_or_insert(frost.bleed), frost.bleed);
            let mut strips = 0;
            for slot in slots.filter(|s| s.mark == lens::TABS) {
                assert!(!slot.backdrop);
                assert!(slot.rect[1] - slot.bleed >= frost.rect[1] - frost.bleed - 1.);
                strips += 1;
            }
            assert!(strips >= 2);
        }
        rt.touch(1, TouchPhase::Cancelled, x, y, 0.3);
        rt.set_system_reduced_motion(true);
        rt.frame(0.016);
        assert_shared_frost(&rt);
    }

    #[test]
    fn resting_dock_leaves_no_timers_after_momentum() {
        let mut rt = folding_phone();
        for _ in 0..40 {
            rt.update(|s, tx| {
                let mut pos = rune::ScrollPos::default();
                pos.source = rune::ScrollSource::Momentum;
                navigation::DockScroll::follow_motion(s, pos, tx);
            });
            rt.frame(1. / 120.);
        }
        assert_eq!(rt.core().poll_wake_deadline(), None);
    }

    #[test]
    fn liquid_dock_keeps_sampling_during_scroll_and_momentum() {
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            let mut rt = inline_phone(style);
            rt.set_system_reduced_motion(true);
            rt.frame(0.);
            assert!(rt.find("tab-library").is_some());
            let marks = |rt: &rune::Runtime<State>| {
                rt.effect_slots().map(|slot| slot.mark).collect::<Vec<_>>()
            };
            if style == Style::Liquid {
                assert_eq!(marks(&rt), [lens::FROST, lens::TABS, lens::TABS]);
                rt.update(|s, _| s.settings.detached_search = true);
                rt.frame(0.016);
                let surfaces = [lens::FROST, lens::TABS, lens::TABS, lens::TABS];
                assert_eq!(marks(&rt), surfaces);
                rt.poll = Some(poll);
                let scroll = |rt: &mut rune::Runtime<State>, source| {
                    rt.update(|s, tx| {
                        let mut pos = rune::ScrollPos::default();
                        pos.source = source;
                        navigation::DockScroll::follow(s, pos, tx);
                    });
                    rt.frame(0.016);
                };
                scroll(&mut rt, rune::ScrollSource::Direct);
                assert_eq!(marks(&rt), surfaces);
                assert_shared_frost(&rt);
                rt.frame(0.12);
                scroll(&mut rt, rune::ScrollSource::Momentum);
                rt.frame(0.1);
                assert_eq!(marks(&rt), surfaces);
                assert_shared_frost(&rt);
                rt.frame(0.1);
                assert_eq!(marks(&rt), surfaces);
                rt.update(|s, _| {
                    s.restore(&[("blur".into(), rune::rune_json::Value::Int(1))].into())
                });
                rt.frame(0.016);
                assert!(marks(&rt).is_empty());
                rt.update(|s, _| {
                    s.restore(&[("blur".into(), rune::rune_json::Value::Int(2))].into())
                });
                rt.frame(0.016);
            } else {
                // Compact tabs sample just the capsule, leaving the mini player alone.
                assert_eq!(marks(&rt), [lens::FROST, lens::TABS], "{style:?} dock");
                assert_shared_frost(&rt);
                let strip = rt.effect_slots().nth(1).unwrap();
                assert_eq!(strip.data[1], 3.);
            }
            tap(&mut rt, "expand");
            assert!(rt.find("collapse").is_some());
            if style == Style::Liquid {
                assert_eq!(marks(&rt), [lens::BUBBLE; 3]);
            } else {
                assert!(marks(&rt).is_empty(), "{style:?} player");
            }
        }
    }

    #[test]
    fn liquid_dock_respects_glass_density_and_keeps_stacked_controls_readable() {
        let mut rt = album_runtime(390., 800., 1.);
        let surface = |rt: &rune::Runtime<State>| {
            rt.effect_slots()
                .find(|slot| slot.mark == lens::TABS && slot.data[1] > 1.)
                .map(|slot| slot.data[2])
        };
        rt.frame(0.016);
        assert_eq!(surface(&rt), Some(0.4));
        rt.update(|s, _| s.settings.glass = Some(0));
        rt.frame(0.016);
        assert_eq!(surface(&rt), Some(0.4 * 0.4));
        rt.set_viewport((320., 800.), 1.);
        rt.frame(0.016);
        assert_eq!(surface(&rt), Some(0.4));
        rt.update(|s, _| s.settings.glass = Some(100));
        rt.frame(0.016);
        assert_eq!(surface(&rt), None);
    }

    #[test]
    fn dock_lens_follows_slow_drags_after_a_stationary_press() {
        use rune::TouchPhase;
        for touch in [true, false] {
            let mut rt = folding_phone();
            rt.set_viewport((393., 780.), 2.);
            rt.update(|s, _| s.settings.minimal_player = true);
            let dt = 1. / 120.;
            rt.frame(dt);
            let (start, y) = rt.find("tab-home").unwrap();
            let (end, _) = rt.find("tab-library").unwrap();
            if touch {
                rt.touch(1, TouchPhase::Started, start, y, 0.);
            } else {
                rt.pointer_down(start, y);
            }
            for frame in 1..=64 {
                let t = ((frame as f32 - 6.) / 35.).clamp(0., 1.);
                let x = start + (end - start) * (0.5 - 0.5 * (t * std::f32::consts::PI).cos());
                let py = y - 8. * (t * std::f32::consts::PI).sin();
                if frame > 6 {
                    if touch {
                        rt.touch(1, TouchPhase::Moved, x, py, f64::from(frame) * dt);
                    } else {
                        rt.pointer_move(x, py);
                    }
                }
                rt.frame(dt);
            }
            let (x, _) = rt.find("tab-lens").unwrap();
            assert!(
                (x - end).abs() < 3.,
                "touch={touch} start={start} end={end} center={x}"
            );
            if touch {
                rt.touch(1, TouchPhase::Ended, end, y, 65. * dt);
            } else {
                rt.pointer_up(end, y);
            }
            rt.frame(dt);
            assert!(rt.state.tab == Tab::Library);
        }
    }

    #[test]
    fn dock_lens_tracks_the_drag_and_respects_accessibility() {
        use rune::TouchPhase;
        let mut rt = album_runtime(360., 800., 1.);
        rt.poll = Some(poll);
        rt.set_system_reduced_motion(false);
        rt.frame(0.016);
        let marks =
            |rt: &rune::Runtime<State>| rt.effect_slots().map(|slot| slot.mark).collect::<Vec<_>>();
        let resting = [lens::FROST, lens::TABS, lens::TABS];
        assert_eq!(marks(&rt), resting);
        // On Android the native CPU painter has no adapter. The dock
        // must stay usable if Rune falls back after a surface failure.
        rt.set_renderer_kind(rune::RendererKind::Cpu);
        rt.frame(0.016);
        assert!(marks(&rt).is_empty());
        assert!(rt.find("tab-library").is_some());
        rt.set_renderer_kind(rune::RendererKind::Gpu);
        rt.frame(0.016);
        assert_eq!(marks(&rt), resting);
        let (x, y) = rt.find("tab-library").unwrap();
        let search = rt.find("tab-search").unwrap().0;
        rt.touch(1, TouchPhase::Started, x, y, 0.);
        // Search is at the right edge, where the dock resists overshoot.
        for (i, offset) in [-28., -12., 0.].into_iter().enumerate() {
            let target = search + offset;
            rt.touch(1, TouchPhase::Moved, target, y, 0.1 * (i + 1) as f64);
            rt.frame(0.016);
            for _ in 0..18 {
                rt.frame(0.016);
            }
            let slot = rt
                .effect_slots()
                .find(|slot| slot.mark == lens::TAB_LENS)
                .unwrap();
            assert!(slot.backdrop);
            let [left, _, width, _] = slot.rect;
            let edge = rt.find("tab-search").unwrap().0;
            assert!((left + width * 0.5 - edge - offset * lens::TAB_SHELL_SCALE).abs() < 1.);
        }
        use rune::gpu::{AdapterInfo, Backend, DeviceType};
        let mut gpu = AdapterInfo::new(DeviceType::VirtualGpu, Backend::Vulkan);
        gpu.name = "SwiftShader Device (LLVM 10.0.0)".into();
        rt.core_mut().set_gpu_adapter_info(Some(gpu.clone().into()));
        rt.frame(0.016);
        assert_eq!(rt.effect_slots().count(), 0);
        gpu.name = "Hardware-backed virtual GPU".into();
        rt.core_mut().set_gpu_adapter_info(Some(gpu.into()));
        rt.frame(0.016);
        assert_eq!(
            marks(&rt),
            [lens::FROST, lens::TABS, lens::TAB_LENS, lens::TABS]
        );
        rt.set_system_increased_contrast(true);
        rt.frame(0.016);
        assert_eq!(rt.effect_slots().count(), 0);
        rt.set_system_increased_contrast(false);
        rt.set_system_reduced_transparency(true);
        rt.frame(0.016);
        assert_eq!(rt.effect_slots().count(), 0);
        rt.set_system_reduced_transparency(false);
        rt.set_system_reduced_motion(true);
        rt.frame(0.016);
        assert_eq!(marks(&rt), resting);
        rt.touch(1, TouchPhase::Ended, search, y, 0.4);
        rt.frame(0.016);
        assert!(rt.state.tab == Tab::Search);
    }

    #[test]
    fn cover_swipes_change_tracks_and_open_lyrics_without_stealing_seek() {
        use rune::TouchPhase;

        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            let mut rt = album_runtime(430., 840., 1.);
            rt.update(move |s, _| {
                s.style = style;
                s.settings.player_view = settings::PlayerView::Classic;
                s.output = Some(Output::new(std::sync::Arc::new(|_, _, _| {})));
                s.settings.wave_seek = true;
                s.sync_playback(1, Status::Paused, 0);
                s.player.expand();
            });
            rt.frame(0.016);
            let mut clock = 0.;
            let mut swipe = |rt: &mut rune::Runtime<State>, key, dx, dy| {
                let (x, y) = rt.find(key).unwrap();
                rt.touch(1, TouchPhase::Started, x, y, clock);
                rt.touch(1, TouchPhase::Moved, x + dx, y + dy, clock + 0.12);
                rt.touch(1, TouchPhase::Ended, x + dx, y + dy, clock + 0.18);
                rt.frame(0.016);
                clock += 0.3;
            };
            let key = if rt.find("cover-area").is_some() {
                "cover-area"
            } else {
                "player-art"
            };
            swipe(&mut rt, key, -18., 0.);
            assert_eq!(rt.state.selected, 1);
            swipe(&mut rt, key, -120., 5.);
            assert_eq!(rt.state.selected, 2, "{style:?}");
            swipe(&mut rt, key, 120., 0.);
            assert_eq!(rt.state.selected, 1);
            rt.update(|s, _| {
                s.settings.shuffle_mode = 1;
                s.before_shuffle = Some((0..8).collect());
                s.set_queue(vec![1, 6, 0, 2, 3, 5, 4, 7]);
            });
            swipe(&mut rt, key, -255., 0.);
            assert_eq!(rt.state.selected, 0);
            swipe(&mut rt, key, 255., 0.);
            assert_eq!(rt.state.selected, 1);
            assert_eq!(rt.state.queue, [1, 6, 0, 2, 3, 5, 4, 7]);
            assert!(rt.state.status == Status::Paused);
            assert!(rt.find("wave-rail").is_some());
            swipe(&mut rt, "seek", 90., 0.);
            assert!(rt.state.player.elapsed() > girabrani_library::duration_ms(1) / 2);
            swipe(&mut rt, key, 2., -110.);
            assert!(rt.find("lyrics-list").is_some(), "{style:?}");
            tap(&mut rt, "audio-format");
            assert_eq!(rt.state.pages.current(), Some(pages::Route::Format(1)));
            assert!(rt.find("format-tier").is_some());
            tap(&mut rt, "copy-format");
            tap(&mut rt, "page-Visual");
            assert_eq!(rt.state.pages.current(), Some(pages::Route::Visual));
            swipe(&mut rt, "analysis-seek", -80., 0.);
            assert!(rt.state.player.elapsed() < girabrani_library::duration_ms(1) / 2);
            tap(&mut rt, "seek-peak");
            assert_eq!(
                rt.state.player.elapsed(),
                girabrani_audio::analyze(1).unwrap().peak_ms
            );
        }
    }

    #[test]
    fn desktop_cover_follows_the_sheet_all_the_way_to_the_mini_player() {
        use rune::TouchPhase;
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            let mut rt = album_runtime(1920., 1080., 1.);
            rt.update(move |s, tx| {
                tx.instant();
                s.style = style;
                s.settings.player_view = settings::PlayerView::Classic;
                s.sync_playback(1, Status::Paused, 8500);
            });
            rt.frame(0.016);
            rt.set_system_reduced_motion(false);
            let (mx, my) = rt.find("mini-art").unwrap();
            let (x, y) = rt.find("expand").unwrap();
            rt.touch(1, TouchPhase::Started, x, y, 0.);
            for (step, distance) in [24., 110., 330., 790., 420., 120., 32., 2.]
                .into_iter()
                .enumerate()
            {
                rt.touch(
                    1,
                    TouchPhase::Moved,
                    x,
                    y - distance,
                    0.1 * (step + 1) as f64,
                );
                rt.frame(0.016);
                let (ax, ay) = rt
                    .find("player-art")
                    .expect("visible during the whole gesture");
                assert!(
                    ay <= my + 1. && ax >= mx - 1.,
                    "{style:?} {distance} art {ax},{ay} vs {mx},{my}"
                );
                if distance < 4. {
                    assert!(
                        (ax - mx).abs() < 2. && (ay - my).abs() < 4.,
                        "{style:?} {ax},{ay} vs {mx},{my}"
                    );
                }
            }
            rt.touch(1, TouchPhase::Ended, x, y, 1.);
        }
    }

    #[test]
    fn desktop_player_keeps_the_covered_home_scroll() {
        let mut rt = album_runtime(1280., 620., 1.);
        rt.update(|s, _| {
            s.tab = Tab::Home;
            s.sync_playback(1, Status::Paused, 8500);
        });
        rt.frame(0.016);
        rt.update(|_, tx| tx.scroll_to_instant("viewport", 0., 82.));
        rt.frame(0.016);
        let before = rt.scroll_offset_f64("viewport").unwrap();
        assert!(before.1 > 0.);
        tap(&mut rt, "expand");
        assert!(rt.state.player.open);
        rt.update(|s, _| s.sync_playback(2, Status::Paused, 0));
        rt.frame(0.016);
        tap(&mut rt, "collapse");
        assert!(!rt.state.player.open);
        assert_eq!(rt.scroll_offset_f64("viewport").unwrap(), before);
        assert!(rt.find("desktop-profile").is_some());
        assert!(rt.find("mini-song-2").is_some());
    }

    #[test]
    fn home_keeps_its_scroll_and_refreshes_after_a_covered_track_change() {
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            let mut rt = album_runtime(390., 866., 1.);
            rt.update(move |s, _| {
                s.tab = Tab::Home;
                s.style = style;
                s.settings.player_view = settings::PlayerView::Turntable;
                s.sync_playback(1, Status::Paused, 8500);
            });
            rt.frame(0.016);
            rt.update(|_, tx| tx.scroll_to_instant("viewport", 0., 82.));
            rt.frame(0.016);
            let offset = rt.scroll_offset_f64("viewport").unwrap();
            assert!(offset.1 > 0.);
            assert!(rt.find("next-2").is_some());
            tap(&mut rt, "expand");
            assert!(rt.state.player.open);
            rt.update(|s, _| s.sync_playback(2, Status::Paused, 0));
            rt.frame(0.016);
            tap(&mut rt, "collapse");
            assert!(!rt.state.player.open);
            assert_eq!(rt.state.selected, 2);
            assert_eq!(rt.scroll_offset_f64("viewport").unwrap(), offset);
            assert!(rt.find("next-2").is_none());
            assert!(rt.find("next-3").is_some());
            assert!(rt.find("mini-song-2").is_some());
            tap(&mut rt, "expand");
            assert!(rt.state.player.open);
            assert!(rt.find("stage-song-2").is_some());
        }
    }

    #[test]
    fn dragging_player_tracks_vertical_travel_without_moving_library() {
        use rune::TouchPhase;

        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            let mut rt = album_runtime(430., 840., 1.);
            rt.set_system_reduced_motion(false);
            rt.update(move |s, _| {
                s.style = style;
                s.sync_playback(1, Status::Paused, 8500);
            });
            rt.frame(0.016);
            let library = rt.find("settings").unwrap();
            for (t, key, direction) in [(0., "expand", -1.), (1., "collapse", 1.)] {
                let (x, y) = rt.find(key).unwrap();
                rt.touch(1, TouchPhase::Started, x, y, t);
                let mut previous = None;
                for (step, distance) in [80., 240., 400., 320., 710.].into_iter().enumerate() {
                    let time = t + (step + 1) as f64 * 0.08;
                    rt.touch(1, TouchPhase::Moved, x, y + distance * direction, time);
                    rt.frame(0.016);
                    let handle = rt.find("collapse").expect("sheet follows the drag").1;
                    let origin = handle - distance * direction;
                    if distance < 700. {
                        let first = *previous.get_or_insert(origin);
                        assert!(
                            (first - origin).abs() < 2.,
                            "{style:?} {key}: {first} {origin}"
                        );
                    }
                    assert_eq!(rt.find("settings").unwrap(), library);
                }
                rt.touch(1, TouchPhase::Ended, x, y + 710. * direction, t + 0.5);
                rt.frame(0.016);
                assert_eq!(rt.state.player.open, direction < 0.);
                assert_eq!(rt.state.player.elapsed(), 8500);
                assert_eq!(rt.state.status, Status::Paused);
            }
        }
    }

    #[test]
    fn short_player_flick_respects_cancellation_and_reduced_motion() {
        use rune::TouchPhase;
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            for phase in [TouchPhase::Cancelled, TouchPhase::Ended] {
                let mut rt = album_runtime(430., 840., 1.);
                rt.set_system_reduced_motion(false);
                rt.update(move |s, _| s.style = style);
                rt.frame(0.016);
                let (x, y) = rt.find("expand").unwrap();
                rt.touch(1, TouchPhase::Started, x, y, 0.);
                rt.touch(1, TouchPhase::Moved, x, y - 40., 0.025);
                rt.frame(0.016);
                rt.touch(1, phase, x, y - 80., 0.05);
                rt.frame(0.016);
                assert_eq!(rt.state.player.open, phase == TouchPhase::Ended);
                rt.set_system_reduced_motion(true);
                rt.frame(0.016);
                let settled = rt.find("collapse");
                rt.set_system_reduced_motion(false);
                rt.frame(0.016);
                assert_eq!(rt.find("collapse"), settled);
            }
        }
    }

    #[test]
    fn swiping_the_mini_player_skips_without_opening_it() {
        use rune::TouchPhase;
        // No output is attached. Only a committed skip should attempt playback.
        for (dx, phase, expected) in [
            (-110.0, TouchPhase::Ended, Status::Failed),
            (110.0, TouchPhase::Ended, Status::Failed),
            (28.0, TouchPhase::Ended, Status::Paused),
            (-110.0, TouchPhase::Cancelled, Status::Paused),
        ] {
            let mut rt = album_runtime(360.0, 684.0, 1.0);
            rt.update(|s, _| s.set_queue(vec![4, 1, 3]));
            rt.set_system_reduced_motion(false);
            rt.frame(0.016);
            let (x, y) = rt.find("expand").unwrap();
            rt.touch(1, TouchPhase::Started, x, y, 0.0);
            rt.touch(1, TouchPhase::Moved, x + dx * 0.5, y, 0.05);
            rt.frame(0.016);
            let commits = rt.stats.commits;
            rt.touch(1, TouchPhase::Moved, x + dx, y, 0.1);
            rt.frame(0.016);
            assert_eq!(rt.stats.commits, commits);
            let swipe = rt.state.mini_swipe.as_ref().unwrap();
            assert_eq!(swipe.neighbors, [Some(4), Some(3)]);
            assert_eq!(swipe.offset.get(), [dx * 1.5, 0.]);
            let [left, _, width, _] = rt.presented("expand").unwrap().0;
            let key = if dx < 0. {
                "mini-next"
            } else {
                "mini-previous"
            };
            let [x0, _, w, h] = rt.presented(key).unwrap().0;
            assert!(
                x0 < left + width && x0 + w > left && h >= 32.,
                "{key} {x0} {w} {h}"
            );
            assert_eq!(rt.state.selected, 1);
            rt.touch(1, phase, x + dx, y, 0.2);
            rt.frame(0.016);
            assert!(!rt.state.player.open);
            assert_eq!(rt.state.mini_swipe.as_ref().unwrap().offset.get(), [0.; 2]);
            assert_eq!(rt.state.status, expected);
        }
    }

    #[test]
    fn mini_skips_respect_system_and_dock_motion_preferences() {
        for system in [false, true] {
            let mut rt = album_runtime(390., 844., 1.);
            rt.set_system_reduced_motion(system);
            rt.update(move |s, tx| {
                tx.instant();
                s.style = Style::Material;
                s.settings.reduce_dock_motion = !system;
                s.sync_playback(1, Status::Paused, 8500);
            });
            rt.frame(0.016);
            let position = rt.presented("mini-art").unwrap();
            for song in [3, 2, 1] {
                rt.update(move |s, _| s.sync_playback(song, Status::Paused, 0));
                rt.frame(0.016);
                assert_eq!(rt.presented("mini-art").unwrap(), position);
                assert_eq!(rt.presented(&format!("mini-song-{song}")).unwrap().1, 1.);
            }
        }
    }

    #[test]
    fn mini_swipe_replaces_only_the_committed_track() {
        use rune::TouchPhase;

        for (phase, expected, minimal) in [
            (TouchPhase::Ended, 3, false),
            (TouchPhase::Cancelled, 1, false),
            (TouchPhase::Ended, 3, true),
            (TouchPhase::Cancelled, 1, true),
        ] {
            let mut rt = album_runtime(390., 844., 1.);
            rt.update(|s, tx| {
                tx.instant();
                s.style = Style::Material;
                s.settings.minimal_player = minimal;
                s.output = Some(Output::new(std::sync::Arc::new(|_, _, _| {})));
                s.sync_playback(1, Status::Paused, 8500);
                s.repeat = girabrani_core::Repeat::All;
                s.replace_queue(vec![1, 3]);
            });
            rt.set_system_reduced_motion(false);
            rt.frame(0.016);
            let controls = |rt: &rune::Runtime<State>| {
                ["play", "next"].map(|key| rt.presented(key).unwrap().0)
            };
            let resting = controls(&rt);
            let left = rt.presented("mini-art").unwrap().0[0];
            let (x, y) = rt.find("expand").unwrap();
            rt.touch(1, TouchPhase::Started, x, y, 0.);
            rt.touch(1, TouchPhase::Moved, x - 115., y, 0.1);
            rt.frame(0.016);
            assert_eq!(rt.state.selected, 1);
            assert!(rt.presented("mini-next").is_some());
            assert_eq!(controls(&rt), resting);
            rt.touch(1, phase, x - 115., y, 0.2);
            for dt in [0.016, 0.05, 0.2] {
                rt.frame(dt);
                assert_eq!(rt.state.selected, expected);
                assert_eq!(controls(&rt), resting);
                if expected == 3 && dt == 0.016 {
                    let incoming = rt.presented("mini-art").unwrap().0[0];
                    assert!(
                        incoming > left,
                        "{incoming} should enter from the right of {left}"
                    );
                }
                for id in [1, 3] {
                    let visible = rt
                        .presented(&format!("mini-strip-{id}"))
                        .is_some_and(|(_, opacity)| opacity > 0.01);
                    assert_eq!(visible, id == expected);
                }
            }
        }
    }

    #[test]
    fn empty_library_offers_import_after_skipping_welcome() {
        let mut rt = album_runtime(393., 852., 1.);
        rt.update(|s, _| {
            s.catalog = Catalog::default();
            s.library_ready = true;
            s.welcome = Some(welcome::Step::Intro);
        });
        rt.frame(0.016);
        assert!(rt.find("welcome-demo").is_none());
        tap(&mut rt, "welcome-skip");
        for key in ["pick-folder", "pick-music", "pick-playlist"] {
            assert!(rt.find(key).is_some(), "{key}");
        }
        tap(&mut rt, "pick-folder");
        rt.resolve_file_dialog(None).unwrap();
        rt.frame(0.016);
        assert_eq!(rt.state.pages.current(), Some(pages::Route::OpenMusic));
        assert!(!rt.state.player.open);
    }

    #[test]
    fn swiping_the_style_preview_only_commits_on_release() {
        let mut rt = album_runtime(374., 832., 1.);
        rt.update(|s, _| {
            s.catalog = Catalog::default();
            s.library_ready = true;
            s.welcome = Some(welcome::Step::Style);
        });
        rt.frame(0.016);
        let (x, y) = rt.find("welcome-gallery").unwrap();
        rt.touch(1, rune::TouchPhase::Started, x, y, 0.);
        rt.touch(1, rune::TouchPhase::Moved, x - 30., y, 0.05);
        rt.frame(0.016);
        let commits = rt.stats.commits;
        for i in 1..=6 {
            let dx = 30. + 10. * i as f32;
            rt.touch(
                1,
                rune::TouchPhase::Moved,
                x - dx,
                y,
                0.05 + 0.01 * i as f64,
            );
            rt.frame(0.01);
        }
        assert_eq!(rt.stats.commits, commits);
        assert_eq!(rt.state.welcome_gallery.get().unwrap().get(), [-90., 0.]);
        rt.touch(1, rune::TouchPhase::Ended, x - 90., y, 0.12);
        rt.frame(0.016);
        assert_eq!(rt.state.welcome_track, Some(2));
        assert_eq!(rt.state.welcome_gallery.get().unwrap().get(), [0.; 2]);
    }

    #[test]
    fn welcome_artwork_wraps_without_adding_songs_or_changing_playback() {
        let mut rt = album_runtime(393., 852., 1.);
        rt.update(|s, _| {
            s.catalog = Catalog::default();
            s.library_ready = true;
            s.welcome = Some(welcome::Step::Intro);
        });
        rt.frame(0.016);
        // Turning the wheel picks the sleeve that the next screens show.
        tap(&mut rt, "wheel-next");
        assert_eq!(rt.state.welcome_track, Some(2));
        let (x, y) = rt.find("welcome-wheel").unwrap();
        rt.touch(1, rune::TouchPhase::Started, x, y, 0.);
        rt.touch(1, rune::TouchPhase::Moved, x, y + 90., 0.12);
        rt.touch(1, rune::TouchPhase::Ended, x, y + 90., 0.18);
        rt.frame(0.016);
        assert_eq!(rt.state.welcome_track, Some(1));
        assert_eq!(rt.state.welcome_pull, 0.);
        // A busy phone can deliver a flick without any moves in between. It still
        // rolls the wheel, and never counts as a tap.
        for (id, dy, track) in [(2, -60., 2), (3, 60., 1)] {
            let at = f64::from(id as u32);
            rt.touch(id, rune::TouchPhase::Started, x, y, at);
            rt.touch(id, rune::TouchPhase::Ended, x, y + dy, at + 0.1);
            rt.frame(0.016);
            assert!(rt.state.welcome == Some(welcome::Step::Intro));
            assert_eq!(rt.state.welcome_track, Some(track));
        }
        tap(&mut rt, "welcome-start");
        for (index, style) in settings::STYLES.into_iter().enumerate() {
            tap(&mut rt, &format!("welcome-style-{index}"));
            assert!(rt.state.style == style);
            tap(&mut rt, "welcome-forward");
            assert_eq!(
                rt.state.welcome_track,
                Some((index + 2) % art::PREVIEW_COVERS)
            );
        }
        for _ in settings::STYLES.len()..art::PREVIEW_COVERS {
            tap(&mut rt, "welcome-forward");
        }
        tap(&mut rt, "welcome-previous");
        assert_eq!(rt.state.welcome_track, Some(0));
        tap(&mut rt, "welcome-next");
        assert!(rt.find("welcome-platter").is_some());
        tap(&mut rt, "welcome-back");
        assert_eq!(rt.state.welcome_track, Some(0));
        tap(&mut rt, "welcome-previous");
        assert_eq!(rt.state.welcome_track, Some(art::PREVIEW_COVERS - 1));
        tap(&mut rt, "welcome-skip");
        assert!(rt.state.welcome_track.is_none());
        assert!(rt.state.catalog.tracks().is_empty());
        assert!(rt.state.queue.is_empty());
        assert!(!rt.state.player.open);
    }

    #[test]
    fn welcome_actions_remain_reachable_with_large_text() {
        let mut rt = album_runtime(320., 640., 2.);
        rt.update(|s, _| {
            s.catalog = Catalog::default();
            s.library_ready = true;
            s.settings.language = 1;
            s.welcome = Some(welcome::Step::Intro);
        });
        rt.frame(0.016);
        for key in ["welcome-start", "welcome-next"] {
            rt.update(|_, tx| tx.scroll_to_instant("welcome-scroll", 0., 5000.));
            rt.frame(0.016);
            let (_, y) = rt.find(key).unwrap();
            assert!((56.0..640.).contains(&y), "{key} is at {y}");
            let (_, header_y) = rt.find("welcome-skip").unwrap();
            assert!((0.0..56.).contains(&header_y));
            tap(&mut rt, key);
            let (_, y) = rt.find("welcome-back").unwrap();
            assert!((0.0..64.).contains(&y), "missing back button at {y}");
        }
        assert!(rt.find("pick-music").is_some());
    }

    #[test]
    fn welcome_controls_fit_a_desktop_window() {
        for (width, height) in [(880., 620.), (1180., 760.), (2200., 1200.)] {
            let mut rt = album_runtime(width, height, 1.);
            rt.update(|s, _| {
                s.catalog = Catalog::default();
                s.library_ready = true;
                s.welcome = Some(welcome::Step::Intro);
            });
            rt.frame(0.016);
            for (keys, next) in [
                (&["welcome-wheel", "welcome-skip"][..], "welcome-start"),
                (
                    &["welcome-style-0", "welcome-style-2", "welcome-forward"][..],
                    "welcome-next",
                ),
                (&["pick-music", "pick-playlist"][..], "pick-folder"),
            ] {
                for key in keys.iter().chain([&next]) {
                    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
                    assert!((0.0..width).contains(&x) && (0.0..height - 24.).contains(&y));
                }
                if next != "pick-folder" {
                    tap(&mut rt, next);
                }
            }
        }
    }

    #[test]
    fn about_discloses_credits_on_demand() {
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            let mut rt = album_runtime(320., 720., 1.);
            rt.update(move |s, tx| {
                s.style = style;
                s.show(pages::Route::About, tx);
            });
            rt.frame(0.016);
            assert!(rt.find("check-updates").is_some());
            assert!(rt.find("app-license").is_none());
            tap(&mut rt, "about-licenses");
            rt.frame(0.016);
            assert!(rt.find("app-license").is_some());
            tap(&mut rt, "about-licenses");
            rt.frame(0.016);
            assert!(rt.find("app-license").is_none());
        }
    }

    #[test]
    fn welcome_offers_import_and_preserves_playback_on_replay() {
        use rune::TouchPhase;

        for replay in [false, true] {
            let mut rt = album_runtime(393., 852., 1.);
            rt.state.output = Some(Output::new(std::sync::Arc::new(|_, _, _| {})));
            rt.update(move |s, tx| {
                if replay {
                    s.set_queue(vec![6, 1]);
                    s.sync_playback(1, Status::Paused, 8500);
                    s.show(pages::Route::About, tx);
                } else {
                    s.welcome = Some(welcome::Step::Intro);
                }
            });
            rt.frame(0.016);
            if replay {
                tap(&mut rt, "show-welcome");
            }
            tap(&mut rt, "welcome-start");
            let (x, y) = rt.find("welcome-gallery").unwrap();
            rt.touch(1, TouchPhase::Started, x, y, 0.);
            rt.touch(1, TouchPhase::Moved, x - 90., y, 0.12);
            rt.touch(1, TouchPhase::Ended, x - 90., y, 0.18);
            rt.frame(0.016);
            assert_eq!(rt.state.welcome_track, Some(2));
            for key in ["welcome-style-2", "welcome-next"] {
                tap(&mut rt, key);
            }
            tap(
                &mut rt,
                if replay {
                    "welcome-continue"
                } else {
                    "pick-music"
                },
            );
            assert!(rt.state.welcome.is_none());
            assert!(rt.state.welcome_track.is_none());
            assert!(rt.state.style == Style::Miuix);
            if replay {
                assert_eq!(rt.state.pages.current(), Some(pages::Route::About));
                assert_eq!(rt.state.queue, [6, 1]);
                assert_eq!(rt.state.selected, 1);
                assert_eq!(rt.state.player.elapsed(), 8500);
                assert!(rt.state.status == Status::Paused);
            } else {
                assert_eq!(rt.state.pages.current(), Some(pages::Route::OpenMusic));
                assert!(!rt.state.player.open);
            }
        }
    }

    #[test]
    fn short_windows_scroll_the_header_and_keep_transport_in_view() {
        for (width, height) in [(320.0, 440.0), (720.0, 320.0)] {
            let mut rt = album_runtime(width, height, 2.0);
            let (_, play) = rt.find("play").unwrap();
            assert!(play + 24.0 <= height);
            rt.wheel(120.0, 80.0, -360.0);
            rt.frame(0.016);
            assert!(rt.scroll_offset_f64("viewport").unwrap().1 > 0.0);
            assert_eq!(rt.find("play").unwrap().1, play);
            assert!(rt.find("track-1").unwrap().1 < play);
        }
    }

    #[test]
    fn compact_lyric_card_keeps_the_timer_and_verse_inside_the_artwork_edges() {
        let mut rt = album_runtime(960., 540., 1.);
        rt.update(|s, _| {
            s.lyrics_scene(Style::Liquid);
            s.settings.lyric_view = settings::LyricView::Card;
        });
        rt.frame(0.016);
        tap(&mut rt, "timer");
        assert!(rt.find("timer-0").is_none());
        let [_, top, _, height] = rt.presented("player-art").unwrap().0;
        for key in ["favorite", "timer-15", "timer-end", "seek", "lyrics-panel"] {
            let [_, y, _, h] = rt.presented(key).expect(key).0;
            assert!(
                y >= top && y + h <= top + height,
                "{key}: {y} + {h} in {top} + {height}"
            );
        }
        tap(&mut rt, "timer-end");
        tap(&mut rt, "timer");
        tap(&mut rt, "timer-0");
        tap(&mut rt, "timer");
        assert!(rt.find("timer-0").is_none());
    }

    #[test]
    fn player_modes_preserve_the_paused_track_and_respect_queue_boundaries() {
        use girabrani_core::Step;
        let mut rt = album_runtime(360., 684., 1.);
        rt.state.output = Some(Output::new(std::sync::Arc::new(|_, _, _| {})));
        rt.update(|s, _| {
            s.sync_playback(1, Status::Paused, 8500);
            s.set_queue(vec![6, 1]);
        });
        rt.frame(0.016);
        tap(&mut rt, "expand");
        tap(&mut rt, "player-shuffle");
        assert_eq!(rt.state.queue, [1, 6]);
        tap(&mut rt, "player-shuffle");
        assert_eq!(rt.state.queue, [6, 1]);
        assert_eq!(rt.state.step(Step::Ended), None);
        tap(&mut rt, "player-repeat");
        assert_eq!(rt.state.step(Step::Ended), Some(6));
        tap(&mut rt, "player-repeat");
        assert_eq!(rt.state.step(Step::Ended), Some(1));
        assert_eq!(rt.state.step(Step::Next), Some(6));
        tap(&mut rt, "player-repeat");
        assert_eq!(rt.state.step(Step::Ended), None);
        tap(&mut rt, "player-next");
        tap(&mut rt, "player-repeat");
        assert_eq!(rt.state.step(Step::Ended), Some(6));
        tap(&mut rt, "timer");
        tap(&mut rt, "timer-15");
        tap(&mut rt, "timer");
        tap(&mut rt, "timer-0");
        assert_eq!((rt.state.selected, rt.state.player.elapsed()), (1, 8500));
        assert_eq!(rt.state.status, Status::Paused);

        tap(&mut rt, "player-previous");
        assert_eq!((rt.state.selected, rt.state.player.elapsed()), (1, 0));
        tap(&mut rt, "player-previous");
        assert_eq!(rt.state.selected, 6);
        tap(&mut rt, "player-repeat");
        tap(&mut rt, "player-repeat");
        assert_eq!(rt.state.step(Step::Previous), None);
        rt.state.seek(2_000);
        tap(&mut rt, "player-previous");
        assert_eq!((rt.state.selected, rt.state.player.elapsed()), (6, 0));
        tap(&mut rt, "player-next");
        assert_eq!(rt.state.selected, 1);
        assert_eq!(rt.state.status, Status::Paused);
    }

    #[test]
    fn material_classic_keeps_the_playing_title_below_the_photo() {
        for (width, height) in [(360., 800.), (390., 866.), (430., 956.)] {
            let mut rt = album_runtime(width, height, 1.);
            rt.update(|s, _| {
                s.style = Style::Material;
                s.settings.artwork = settings::ArtworkStyle::FullBleed;
                s.settings.player_view = settings::PlayerView::Classic;
                s.sync_playback(1, Status::Playing, 8500);
                s.player.open = true;
            });
            rt.frame(0.016);
            let elements = rt.elements();
            let rect = |key: &str| {
                elements
                    .iter()
                    .find(|e| e.key.as_deref() == Some(key))
                    .unwrap()
                    .rect
            };
            let [_, top, _, size] = rect("player-art");
            let title = rect("song-title-1")[1];
            assert!(
                title >= top + size + 12.,
                "{width}: photo ends at {}, title at {title}",
                top + size
            );
        }
    }

    #[test]
    fn fullscreen_art_fills_the_phone_with_or_without_the_controls_panel() {
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            for plain in [false, true] {
                let mut rt = album_runtime(390., 866., 1.);
                rt.update(move |s, _| {
                    s.style = style;
                    s.settings.player_view = settings::PlayerView::Fullscreen;
                    s.settings.hide_controls_panel = plain;
                    s.player.open = true;
                });
                rt.frame(0.016);
                let art = rt
                    .elements()
                    .into_iter()
                    .find(|e| e.key.as_deref() == Some("player-art"))
                    .unwrap();
                assert_eq!(art.rect, [0., 0., 390., 866.], "{style:?} {plain}");
            }
        }
    }

    #[test]
    fn fullscreen_queue_handle_opens_on_swipe_and_tap_without_seeking() {
        use rune::TouchPhase;
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            for scale in [1., 2.] {
                let mut rt = album_runtime(393., 852., scale);
                rt.update(move |s, _| {
                    s.style = style;
                    s.settings.player_view = settings::PlayerView::Fullscreen;
                    s.settings.hide_controls_panel = true;
                    s.sync_playback(1, Status::Paused, 8500);
                    s.player.expand();
                });
                rt.frame(0.016);
                assert!(rt.find("timer").is_none());
                tap(&mut rt, "player-actions");
                tap(&mut rt, "timer");
                tap(&mut rt, "timer-15");
                assert!(rt.find("timer-options").is_none());
                tap(&mut rt, "player-actions");
                tap(&mut rt, "lyrics");
                assert!(rt.find("lyrics-panel").is_some());
                tap(&mut rt, "panel-art");
                let (x, y) = rt.find("queue").unwrap();
                assert!(y < 852., "{style:?} {scale} {y}");
                rt.touch(1, TouchPhase::Started, x, y, 0.);
                rt.touch(1, TouchPhase::Moved, x, y - 80., 0.1);
                rt.touch(1, TouchPhase::Ended, x, y - 110., 0.2);
                rt.frame(0.016);
                assert!(rt.find("panel-reorder").is_some(), "{style:?} {scale}");
                tap(&mut rt, "panel-art");
                tap(&mut rt, "queue");
                assert!(rt.find("panel-reorder").is_some());
                assert_eq!((rt.state.selected, rt.state.player.elapsed()), (1, 8500));
            }
        }
    }

    #[test]
    fn a_settling_player_asks_for_every_display_frame() {
        let mut rt = album_runtime(390., 844., 1.);
        rt.set_system_reduced_motion(false);
        rt.frame(0.005);
        rt.update(|s, _| s.player.expand());
        for _ in 0..10 {
            std::thread::sleep(std::time::Duration::from_millis(5));
            let before = rt.stats.commits;
            rt.frame(0.005);
            assert!(rt.animating());
            assert!(rt.stats.commits > before, "the sheet skipped a frame");
        }
        std::thread::sleep(std::time::Duration::from_millis(40));
        for _ in 0..120 {
            std::thread::sleep(std::time::Duration::from_millis(10));
            rt.frame(0.010);
        }
        assert!(rt.state.player.frame_driver(1.).is_none());
        assert!(!rt.animating(), "the player keeps drawing after it settles");
    }

    #[test]
    fn a_playing_record_turns_without_rebuilding() {
        let mut rt = album_runtime(390., 844., 1.);
        // Measure 100 ms of simulated playback even on a slow debug build.
        rt.set_wall_time(std::time::SystemTime::now());
        rt.set_system_reduced_motion(false);
        rt.update(|s, _| {
            s.settings.player_view = settings::PlayerView::Vinyl;
            s.sync_playback(0, Status::Playing, 0);
            s.player.open = true;
        });
        for _ in 0..4 {
            rt.frame(0.005);
        }
        let before = rt.stats.commits;
        for _ in 0..20 {
            rt.frame(0.005);
            assert!(rt.animating());
        }
        assert!(rt.stats.commits - before <= 2);
        rt.update(|s, _| s.sync_playback(0, Status::Paused, 1000));
        for _ in 0..200 {
            rt.frame(0.016);
        }
        assert!(!rt.animating(), "a paused record keeps drawing");
    }

    #[test]
    fn the_record_keeps_its_angle_through_skips_and_gapless_changes() {
        use settings::PlayerView::{Turntable, Vinyl};
        for view in [Turntable, Vinyl] {
            let mut rt = album_runtime(1280., 820., 1.);
            rt.set_system_reduced_motion(false);
            rt.update(move |s, _| {
                s.settings.player_view = view;
                s.sync_playback(0, Status::Playing, 2000);
                s.player.open = true;
            });
            for _ in 0..200 {
                rt.frame(0.016);
            }
            let mut last = rt.presented_pose("player-art").unwrap().rotation();
            for (index, status, position) in [
                (1, Status::Buffering, 0),
                (1, Status::Playing, 0),
                (2, Status::Playing, 500),
            ] {
                rt.update(move |s, _| s.sync_playback(index, status, position));
                for _ in 0..4 {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    rt.frame(0.005);
                    let angle = rt.presented_pose("player-art").unwrap().rotation();
                    let delta = (angle - last).sin();
                    assert!(delta > 0. && delta < 0.25, "{status:?}: {last} -> {angle}");
                    last = angle;
                }
            }
        }
    }

    #[test]
    fn a_record_keeps_turning_behind_a_desktop_tool() {
        use settings::PlayerView::{Turntable, Vinyl};
        for (view, route) in [
            (Turntable, pages::Route::Track(0)),
            (Turntable, pages::Route::Eq),
            (Vinyl, pages::Route::Track(0)),
        ] {
            let mut rt = album_runtime(1280., 820., 1.);
            rt.set_system_reduced_motion(false);
            rt.update(move |s, tx| {
                s.settings.player_view = view;
                s.sync_playback(0, Status::Playing, 0);
                s.player.open = true;
                s.show(route, tx);
            });
            for _ in 0..200 {
                rt.frame(0.016);
            }
            assert!(rt.find("desktop-tool").is_some());
            let mut last = rt.presented_pose("player-art").unwrap().rotation();
            let mut turned = 0;
            for _ in 0..20 {
                std::thread::sleep(std::time::Duration::from_millis(5));
                rt.frame(0.005);
                let angle = rt.presented_pose("player-art").unwrap().rotation();
                turned += usize::from(angle != last);
                last = angle;
            }
            assert!(turned >= 18, "{turned} of 20 frames turn behind {route:?}");
        }
    }

    #[test]
    fn liquid_albums_keep_small_type_legible_on_both_sleeve_tones() {
        fn inspect(s: &State, cx: &mut Cx<State>) -> El {
            let (l, _) = appearance(s, cx);
            for id in 0..s.catalog.tracks().len() {
                let page = l.release_palette(s, id);
                let base = page.background.luminance() + 0.05;
                for ink in [page.primary, page.secondary, page.accent] {
                    let fg = ink.luminance() + 0.05;
                    assert!(fg.max(base) / fg.min(base) >= 4.5, "cover {id}");
                }
                if let Some(forced) = s.settings.dark {
                    assert_eq!(page.dark, forced);
                }
            }
            el()
        }
        let state = State {
            catalog: Catalog::album(),
            style: Style::Liquid,
            ..Default::default()
        };
        let mut rt = rune::Runtime::new(state, inspect, (440., 956.), rune::Env::default());
        for mode in [None, Some(true), Some(false)] {
            rt.update(move |s, _| s.settings.dark = mode);
            rt.frame(0.016);
            assert!(rt.panic_report().is_none());
        }
    }

    #[test]
    fn playback_and_queue_share_the_cover_without_overriding_saved_colors() {
        fn inspect(s: &State, cx: &mut Cx<State>) -> El {
            let (layout, _) = appearance(s, cx);
            assert!(layout.tinted(0x647546).playback(s).is_none());
            if !s.player.has_session || s.settings.theme.is_some() {
                assert!(layout.playback(s).is_none());
            } else {
                let active = layout.playback(s).unwrap();
                let queue = pages::Route::Queue.palette(s, layout, true);
                let colors = art::palette(s.cover_id(s.selected)).surface_colors(layout.dark);
                let cover = s.cover_id(s.selected);
                let album = layout.mobile_album_palette(cover, settings::ArtworkStyle::FullBleed);
                assert_eq!(album.accent, layout.album_palette(cover).accent);
                assert_eq!(album.accent, active.accent);
                assert_eq!(active.background, queue.background);
                assert_eq!(active.accent, queue.accent);
                assert_eq!(active.accent, Color::srgb(colors.accent));
                assert_eq!(active.primary, Color::srgb(colors.primary));
                assert_eq!(active.secondary, Color::srgb(colors.secondary));
            }
            el()
        }
        let state = State {
            catalog: Catalog::album(),
            ..Default::default()
        };
        let mut rt = rune::Runtime::new(state, inspect, (390., 844.), rune::Env::default());
        rt.frame(0.);
        for style in settings::STYLES {
            for dark in [false, true] {
                for track in [0, 1, 2, 6] {
                    rt.update(move |s, _| {
                        s.style = style;
                        s.settings.theme = None;
                        s.settings.dark = Some(dark);
                        s.sync_playback(track, Status::Paused, 0);
                    });
                    rt.frame(0.016);
                }
                rt.update(|s, _| s.settings.theme = Some([215, 65]));
                rt.frame(0.016);
            }
        }
    }

    #[test]
    fn home_follows_the_song_until_someone_picks_a_color() {
        let mut rt = album_runtime(1280., 820., 1.);
        rt.update(|s, _| {
            s.style = Style::Material;
            s.tab = Tab::Home;
            s.sync_playback(1, Status::Paused, 0);
        });
        rt.frame(0.016);
        let blue = rt.state.app_theme().unwrap();
        rt.update(|s, _| s.sync_playback(0, Status::Paused, 0));
        assert_ne!(rt.state.app_theme().unwrap()[0], blue[0]);
        rt.update(|s, _| s.style = Style::Liquid);
        assert_eq!(rt.state.app_theme(), rt.state.song_theme(Style::Liquid));
        // An empty library has no cover to take a color from.
        rt.update(|s, _| {
            s.style = Style::Material;
            s.catalog = girabrani_library::Catalog::default();
        });
        assert!(rt.state.app_theme().is_none());
    }

    #[test]
    fn liquid_settings_follow_playback_until_a_custom_color_is_chosen() {
        for width in [390., 1360.] {
            let mut rt = album_runtime(width, 860., 1.);
            rt.update(|s, tx| {
                s.style = Style::Liquid;
                settings::show_overview(s, tx);
            });
            assert!(rt.state.app_theme().is_none());
            rt.update(|s, _| s.sync_playback(1, Status::Paused, 0));
            rt.frame(0.016);
            let blue = rt.state.app_theme().unwrap();
            rt.update(|s, _| s.sync_playback(0, Status::Playing, 0));
            rt.frame(0.016);
            let [red, _] = rt.state.app_theme().unwrap();
            assert!(!(15..=345).contains(&red), "Apertura hue: {red}");
            assert!((205..=230).contains(&blue[0]), "Blue Hour hue: {}", blue[0]);
            assert!(rt.state.settings.theme.is_none());
            rt.update(|s, _| {
                s.settings.theme = Some([140, 64]);
                s.sync_playback(1, Status::Paused, 0);
            });
            rt.frame(0.016);
            assert_eq!(rt.state.app_theme(), Some([140, 64]));
            rt.update(|s, _| s.settings.theme = None);
            assert_eq!(rt.state.app_theme(), Some(blue));
            rt.update(|s, _| s.style = Style::Miuix);
            assert_eq!(rt.state.app_theme().unwrap()[0], blue[0]);
            rt.update(|s, _| {
                s.style = Style::Liquid;
                s.close_settings();
            });
            assert_eq!(rt.state.app_theme(), Some(blue));
            assert_eq!(rt.state.song_theme(Style::Liquid), Some(blue));
        }
    }

    #[test]
    fn material_keys_give_way_to_the_pressed_one_and_play_follows_the_music() {
        let mut rt = album_runtime(1100., 760., 1.);
        rt.update(|s, _| {
            s.style = Style::Material;
            s.output = Some(Output::new(std::sync::Arc::new(|_, _, _| {})));
            s.sync_playback(1, Status::Paused, 2000);
            s.player.open = true;
        });
        let settle = |rt: &mut rune::Runtime<State>| {
            for _ in 0..90 {
                rt.frame(0.016);
            }
        };
        let keys = ["player-previous", "player-play", "player-next"];
        let widths = |rt: &rune::Runtime<State>| keys.map(|key| rt.presented(key).unwrap().0[2]);
        settle(&mut rt);
        let rest = widths(&rt);
        for (at, key) in keys.into_iter().enumerate() {
            let (x, y) = rt.find(key).unwrap();
            rt.pointer_down(x, y);
            settle(&mut rt);
            let held = widths(&rt);
            assert!(held[at] > rest[at] + 10., "{key} does not grow: {held:?}");
            assert!((held.iter().sum::<f32>() - rest.iter().sum::<f32>()).abs() < 1.);
            // Letting go elsewhere presses nothing and restores every key.
            rt.pointer_move(x, y + 300.);
            rt.pointer_up(x, y + 300.);
            settle(&mut rt);
            assert_eq!(widths(&rt), rest);
            assert_eq!(rt.state.selected, 1);
        }
        tap(&mut rt, "player-next");
        assert_eq!(rt.state.selected, 2);
        assert!(rt.state.pressed_key.is_none());
    }

    #[test]
    fn vinyl_fits_the_player_and_settles_when_paused() {
        for (width, height) in [(360., 640.), (430., 840.), (700., 900.), (1280., 820.)] {
            let mut rt = album_runtime(width, height, 1.);
            rt.set_system_reduced_motion(false);
            rt.update(|s, _| {
                s.settings.player_view = settings::PlayerView::Vinyl;
                s.sync_playback(1, Status::Playing, 2000);
                // The opening spring uses wall time, independent of rt.frame's clock.
                s.player.open = true;
            });
            for _ in 0..240 {
                rt.frame(0.016);
            }
            assert!(rt.animating(), "the playing record should turn at {width}");
            let elements = rt.elements();
            let [x, _, w, _] = elements
                .iter()
                .find(|e| e.key.as_deref() == Some("vinyl"))
                .unwrap()
                .rect;
            assert!(x >= 0. && x + w * 1.05 <= width, "{width}: {x} + {w}");
            for (selected, status) in [(2, Status::Playing), (2, Status::Paused)] {
                rt.update(move |s, _| s.sync_playback(selected, status, 0));
                for _ in 0..240 {
                    rt.frame(0.016);
                }
                assert!(rt.panic_report().is_none());
            }
            assert!(!rt.animating(), "a paused record keeps drawing");
        }
    }

    #[test]
    fn desktop_settings_keep_the_sidebar() {
        let mut rt = album_runtime(1280., 820., 1.);
        open_settings(&mut rt);
        assert!(rt.find("preferences").is_some() && rt.find("desktop-queue").is_some());
        tap(&mut rt, "desktop-favorites");
        assert!(!rt.state.settings.open);
        assert!(rt.state.collection == library::Page::Favorites);
        open_settings(&mut rt);
        tap(&mut rt, "tab-home");
        assert!(!rt.state.settings.open && rt.state.tab == Tab::Home);
        for key in ["open-music", "desktop-lists"] {
            open_settings(&mut rt);
            tap(&mut rt, key);
            assert!(!rt.state.settings.open && rt.state.pages.current().is_some());
            rt.update(|s, tx| s.leave(tx));
            rt.frame(0.016);
            assert!(rt.state.pages.current().is_none() && !rt.state.settings.open);
        }
    }

    #[test]
    fn search_results_follow_ratings_and_metadata_edits() {
        let mut rt = album_runtime(390., 844., 1.);
        rt.update(|s, _| {
            assert!(s.matching_tracks("nadir").is_empty());
            s.pages.composers[2] = "Nadir".into();
            assert_eq!(s.matching_tracks("NADIR "), [2]);
            s.pages.years[3] = "1907".into();
            assert_eq!(s.matching_tracks("1907"), [3]);

            s.settings.filter = Default::default();
            s.order = girabrani_library::Sort::Rating;
            for rating in s.ratings.iter_mut() {
                *rating = 0;
            }
            s.ratings[4] = 5;
            let best = s.matching_tracks("");
            assert!(best[0] == 4 || best[best.len() - 1] == 4);
            s.settings.reverse_sort ^= true;
            assert_ne!(s.matching_tracks("")[0], best[0]);
        });
    }

    #[test]
    fn long_song_list_keeps_playback_and_scroll_responsive() {
        let mut rt = album_runtime(390., 844., 1.);
        rt.update(|s, _| {
            s.catalog = Catalog::fixture(1000);
            s.ratings.items.resize(1000, 0);
            s.favorites.items.resize(1000, false);
            s.pages.covers.items.resize(1000, None);
            s.pages.artwork.saved.items.resize(1000, None);
            s.query = Default::default();
            s.tab = Tab::Library;
            s.collection = library::Page::Songs;
            s.sync_playback(0, Status::Playing, 0);
        });
        rt.frame(0.016);
        let mut timings = Vec::new();
        for n in 1..=15 {
            let now = std::time::Instant::now();
            rt.update(move |s, _| s.sync_playback(n % 8, Status::Playing, 250));
            rt.wheel(180., 400., -120.);
            rt.frame(0.016);
            assert!(rt.panic_report().is_none());
            timings.push(now.elapsed().as_micros());
        }
        timings.sort();
        eprintln!("Median {} us, {} elements", timings[7], rt.elements().len());
        assert!(rt.elements().len() < 1000);
        assert!(rt.scroll_offset_f64("viewport").unwrap().1 > 500.);
    }

    #[test]
    fn skipping_between_lyrics_queue_and_actions_preserves_the_current_song() {
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            for scale in [1., 2.] {
                let mut rt = album_runtime(430., 900., scale);
                rt.update(move |s, _| {
                    s.style = style;
                    s.sync_playback(1, Status::Paused, 8500);
                    s.player.expand();
                });
                rt.frame(0.016);
                tap(&mut rt, "lyrics");
                for i in 0..32 {
                    rt.update(move |s, _| s.sync_playback(i % 8, Status::Buffering, 0));
                    rt.frame(0.016);
                    assert!(rt.panic_report().is_none());
                }
                tap(&mut rt, "queue");
                assert!(rt.find("queue-0").is_some());
                tap(&mut rt, "lyrics");
                tap(&mut rt, "player-actions");
                assert_eq!(rt.state.pages.current(), Some(pages::Route::Track(7)));
            }
        }
    }

    #[test]
    fn panel_reorders_the_visible_queue_around_the_paused_song() {
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            let mut rt = album_runtime(430., 840., 1.);
            rt.update(move |s, _| {
                s.style = style;
                s.settings.player_view = settings::PlayerView::Classic;
                s.sync_playback(1, Status::Paused, 8500);
                s.settings.current_first = true;
                s.set_queue(vec![0, 1, 6, 2]);
            });
            rt.frame(0.016);
            tap(&mut rt, "expand");
            let play = rt.find("player-play");
            tap(&mut rt, "queue");
            assert_eq!(rt.find("player-play"), play);
            assert!(rt.find("queue-item-1").is_none());
            tap(&mut rt, "panel-reorder");
            tap(&mut rt, "shift-0--1");
            assert_eq!(rt.state.queue, [2, 1, 6, 0]);
            tap(&mut rt, "shift-6-1");
            assert_eq!(rt.state.queue, [2, 1, 0, 6]);
            tap(&mut rt, "player-shuffle");
            assert_eq!(rt.state.queue[0], 1);
            tap(&mut rt, "player-shuffle");
            assert_eq!(rt.state.queue, [2, 1, 0, 6]);
            tap(&mut rt, "lyrics");
            assert_eq!(rt.find("player-play"), play);
            tap(&mut rt, "panel-art");
            assert!(rt.find("player-art").is_some());
            assert_eq!((rt.state.selected, rt.state.player.elapsed()), (1, 8500));
            assert_eq!(rt.state.status, Status::Paused);
        }
    }

    #[test]
    fn rating_favorite_and_query_survive_back_and_theme_switch() {
        for (width, height, scale) in [
            (360.0, 684.0, 1.0),
            (360.0, 800.0, 1.0),
            (430.0, 840.0, 2.0),
            (1024.0, 720.0, 1.0),
        ] {
            let mut rt = album_runtime(width, height, scale);
            tap(&mut rt, "expand");
            assert!(rt.state.player.open);
            tap(&mut rt, "favorite");
            assert!(rt.state.favorites[1]);
            tap(&mut rt, "rating");
            let (_, favorite_y) = rt.find("favorite").unwrap();
            for score in 1..=5 {
                let (x, y) = rt.find(&format!("score-{score}")).unwrap();
                assert!(
                    x >= 24. && x <= width - 24.,
                    "score {score} at {x} on {width}"
                );
                assert!(
                    y >= favorite_y + 48.,
                    "score {score} overlaps the title row"
                );
            }
            let (_, queue_center) = rt.find("queue").unwrap();
            assert!(
                queue_center + 24.0 <= height - 16.0,
                "{width}x{height}, queue center {queue_center}"
            );
            tap(&mut rt, "score-4");
            assert_eq!(rt.state.ratings[1], 4);
            tap(&mut rt, "queue");
            assert!(rt.find("queue-0").is_some());
            assert!(rt.back_gesture(rune::BackGestureEvent::Committed));
            rt.frame(0.016);
            assert!(rt.find("player-art").is_some());
            tap(&mut rt, "collapse");
            assert!(!rt.state.player.open);
            tap(&mut rt, "favorites");
            tap(&mut rt, "expand");
            tap(&mut rt, "player-actions");
            tap(&mut rt, "player-style");
            tap(&mut rt, "collapse");
            assert_eq!(rt.state.style, Style::Material);
            assert_eq!(rt.state.query.text, "echo park");
            assert!(rt.find("track-1").is_some());
            assert!(rt.find("track-6").is_none());
            tap(&mut rt, "expand");
            tap(&mut rt, "rating");
            tap(&mut rt, "score-4");
            assert_eq!(rt.state.ratings[1], 0);
            assert!(rt.state.favorites[1]);
            assert!(rt.back_gesture(rune::BackGestureEvent::Committed));
            assert!(!rt.state.player.open);
        }
    }

    #[test]
    #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
    fn dragging_seek_while_paused_commits_once_on_release() {
        use rune::TouchPhase;
        use std::{
            sync::{Arc, mpsc},
            time::Duration,
        };
        let mut rt = album_runtime(360.0, 800.0, 1.0);
        rt.update(|s, _| s.settings.player_view = settings::PlayerView::Classic);
        let (tx, rx) = mpsc::channel();
        rt.state.output = Some(Output::new(Arc::new(move |index, status, ms| {
            let _ = tx.send((index, status, ms));
        })));
        tap(&mut rt, "expand");
        let (x, y) = rt.find("seek").unwrap();
        rt.touch(1, TouchPhase::Started, x - 50.0, y, 0.0);
        rt.touch(1, TouchPhase::Moved, x, y, 0.1);
        rt.frame(0.016);
        let [left, top, w, h] = rt.presented("seek-hint").unwrap().0;
        assert!((left + w / 2. - x).abs() < 2. && top + h < y - 44.);
        assert!(rx.try_recv().is_err());
        rt.touch(1, TouchPhase::Ended, x, y, 0.2);
        rt.frame(0.016);
        assert!(rt.find("seek-hint").is_none());
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)),
            Ok((1, Status::Paused, 8500))
        );
        tap(&mut rt, "collapse");
        tap(&mut rt, "expand");
        assert_eq!(rt.state.player.elapsed(), 8500);
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn playback_glides_to_the_next_verse() {
        let mut rt = album_runtime(510., 1040., 1.);
        rt.core_mut().enable_motion_needs_cause();
        rt.poll = Some(poll);
        tap(&mut rt, "expand");
        rt.state.sync_playback(0, Status::Paused, 0);
        tap(&mut rt, "lyrics");
        rt.set_system_reduced_motion(false);
        rt.frame(0.016);
        let offset = |rt: &rune::Runtime<State>| rt.scroll_offset_f64("lyrics-list").unwrap().1;
        let start = offset(&rt);
        rt.update(|s, _| s.sync_playback(0, Status::Playing, 2000));
        for _ in 0..5 {
            rt.frame(0.016);
        }
        let midway = offset(&rt);
        assert!(rt.find("active-0-1-0").is_some());
        for _ in 0..15 {
            rt.frame(0.016);
        }
        assert!(start < midway && midway < offset(&rt));
    }

    #[test]
    #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
    fn lyrics_follow_seeks_and_preserve_transport_across_panels() {
        use std::{
            sync::{Arc, mpsc},
            time::Duration,
        };
        for width in [360.0, 768.0, 1200.0] {
            let mut rt = album_runtime(width, 800.0, 1.0);
            rt.update(|s, _| s.settings.player_view = settings::PlayerView::Classic);
            let (tx, rx) = mpsc::channel();
            rt.state.output = Some(Output::new(Arc::new(move |index, status, ms| {
                let _ = tx.send((index, status, ms));
            })));
            tap(&mut rt, "expand");
            let play_y = rt.find("player-play").unwrap().1;
            assert!(rt.find("lyric-preview").is_none());
            rt.update(|s, _| s.sync_playback(1, Status::Playing, 0));
            rt.frame(0.016);
            if width < 720. {
                assert!(rt.find("lyric-preview").is_none());
                tap(&mut rt, "lyrics");
            } else {
                tap(&mut rt, "lyric-preview");
            }
            rt.update(|s, _| s.sync_playback(1, Status::Paused, 0));
            rt.frame(0.016);
            assert!(rt.find("lyric-preview").is_none());
            assert!(rt.find("active-1-0-0").is_some());
            if width >= 720.0 {
                assert!(rt.find("player-art").is_some());
            } else {
                assert_eq!(rt.find("player-play").unwrap().1, play_y);
            }
            tap(&mut rt, "lyric-2");
            assert_eq!(
                rx.recv_timeout(Duration::from_secs(2)),
                Ok((1, Status::Paused, 4250))
            );
            assert!(rt.find("active-1-2-0").is_some());
            rt.update(|s, _| s.sync_playback(1, Status::Paused, 16000));
            rt.frame(0.016);
            rt.frame(0.016);
            assert!(rt.find("active-1-7-0").is_some());
            if width == 360.0 {
                assert!(rt.scroll_offset_f64("lyrics-list").unwrap().1 > 0.0);
            }
            tap(&mut rt, "player-actions");
            tap(&mut rt, "player-style");
            tap(&mut rt, "queue");
            assert!(rt.find("lyrics-list").is_none());
            assert!(rt.find("queue-1").is_some());
            tap(&mut rt, "lyrics");
            assert_eq!(rt.state.player.elapsed(), 16000);
            assert!(rt.back_gesture(rune::BackGestureEvent::Committed));
            rt.frame(0.016);
            assert!(rt.find("player-art").is_some());
            assert!(rt.find("lyrics-list").is_none());
        }
    }

    #[test]
    #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
    fn lyrics_import_tracks_original_selection_and_preserves_last_good_document() {
        use std::{
            sync::{Arc, mpsc},
            time::Duration,
        };
        let size = (360.0, 800.0);
        let app = App::new(AppSpec::new("Girabrani", size, initial_state, view));
        let handle = app.handle();
        let mut rt = app.headless_runtime(size, rune::Env::default());
        rt.state.handle = Some(handle);
        rt.state.catalog = Catalog::album();
        rt.state.sync_playback(0, Status::Paused, 0);
        rt.set_system_reduced_motion(true);
        rt.frame(0.0);
        tap(&mut rt, "expand");
        tap(&mut rt, "lyrics");
        tap(&mut rt, "open-lyrics");
        assert!(rt.file_dialog_handles());
        rt.update(|s, _| s.sync_playback(1, Status::Paused, 2300));
        let answer = |rt: &mut rune::Runtime<State>, bytes: Vec<u8>| {
            rt.resolve_file_dialog_handle(Some(rune::FileHandle::from_bytes("test.lrc", bytes)))
                .unwrap();
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
            loop {
                rt.frame(0.016);
                if !rt.state.lyrics[0].loading {
                    break;
                }
                assert!(std::time::Instant::now() < deadline);
                std::thread::yield_now();
            }
        };
        let mut document = String::new();
        for second in 0..16 {
            for tenth in 0..10 {
                document.push_str(&format!(
                    "[00:{second:02}.{tenth}]One <00:{second:02}.{tenth}50>two\n"
                ));
            }
        }
        answer(&mut rt, document.into_bytes());
        assert_eq!(&*rt.state.lines()[0].text, "The last train");
        rt.update(|s, _| s.sync_playback(0, Status::Paused, 12870));
        for _ in 0..3 {
            rt.frame(0.016);
        }
        assert_eq!(rt.state.lines().len(), 160);
        assert!(rt.find("lyric-128").is_some());
        assert!(rt.find("lyric-0").is_none());
        assert_eq!(rt.state.lines()[128].word_at(12870).unwrap().bytes, 4..7);
        let (tx, rx) = mpsc::channel();
        rt.state.output = Some(Output::new(Arc::new(move |index, status, ms| {
            let _ = tx.send((index, status, ms));
        })));
        tap(&mut rt, "lyric-127");
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)),
            Ok((0, Status::Paused, 12700))
        );
        tap(&mut rt, "open-lyrics");
        answer(&mut rt, vec![0xff]);
        assert!(rt.find("lyrics-status").is_some());
        assert_eq!(rt.state.lines().len(), 160);
        tap(&mut rt, "open-lyrics");
        answer(&mut rt, b"Plain text\n\nSecond stanza".to_vec());
        rt.frame(0.016);
        assert_eq!(rt.state.lines().len(), 3);
        assert_eq!(rt.state.lines()[0].start_ms, None);
        assert!(rt.find("lyric-0").is_some());
        assert!(rt.find("lyrics-status").is_none());
        tap(&mut rt, "open-lyrics");
        rt.resolve_file_dialog_handle(None).unwrap();
        rt.frame(0.016);
        assert_eq!(rt.state.lines().len(), 3);
        tap(&mut rt, "restore-lyrics");
        assert_eq!(&*rt.state.lines()[0].text, "La strada dorme");
        assert_eq!(rt.state.player.elapsed(), 12700);
    }

    #[test]
    fn artist_filter_preserves_track_keys_and_current_song() {
        let state = State {
            catalog: Catalog::album(),
            selected: 2,
            query: rune::TextEdit::new("echo park"),
            ..State::default()
        };
        let mut rt = rune::Runtime::new(
            state,
            view,
            (360.0, 800.0),
            rune::Env {
                system_dark: true,
                scale: 2.0,
            },
        );
        for scale in [1.0, 2.0] {
            rt.set_system_text_scale(scale);
            rt.frame(0.0);
            assert!(rt.find("track-1").is_some());
            assert!(rt.find("track-6").is_some());
            assert!(rt.find("track-2").is_none());
            assert_eq!(rt.state.selected, 2);
            for key in [
                "search",
                "tab-home",
                "tab-library",
                "tab-search",
                "play",
                "next",
            ] {
                let (x, y) = rt.find(key).unwrap();
                assert!((0.0..360.0).contains(&x) && (0.0..800.0).contains(&y));
            }
        }
    }

    #[test]
    fn fast_scroll_and_reversal_keep_visible_rows_mounted() {
        for scale in [1.0, 2.0] {
            let mut rt = runtime(50_000, Style::Liquid, false, 390.0, scale);
            let height = 68.0 + 42.0 * (scale - 1.0);
            for delta in [-640.0, -950.0, -380.0, 800.0, 420.0, -740.0] {
                rt.wheel(180.0, 400.0, delta);
                rt.frame(1.0 / 60.0);
                let offset = rt.scroll_offset_f64("viewport").unwrap().1 as f32;
                let elements = rt.elements();
                let viewport = elements
                    .iter()
                    .find(|e| e.key.as_deref() == Some("viewport"))
                    .unwrap();
                let first = (offset / height).floor() as usize;
                let end = ((offset + viewport.rect[3]) / height).ceil() as usize;
                for track in &rt.state.catalog.tracks()[first..end] {
                    assert!(
                        elements.iter().any(|el| {
                            el.key.as_ref() == Some(&track.key)
                                && el.focusable
                                && el.role == "button"
                        }),
                        "missing row {} at {offset}",
                        track.key
                    );
                }
            }
        }
    }

    #[test]
    fn mounted_nodes_stay_bounded_and_style_keeps_selection() {
        for dark in [false, true] {
            for scale in [1.0, 2.0] {
                let mut rt = runtime(50_000, Style::Liquid, dark, 390.0, scale);
                let (x, y) = rt.find("track-8").unwrap();
                rt.pointer_down(x, y);
                rt.pointer_up(x, y);
                rt.frame(1.0 / 60.0);
                for next in [Style::Material, Style::Miuix, Style::Liquid] {
                    let (x, y) = rt.find("style").unwrap();
                    rt.pointer_down(x, y);
                    rt.pointer_up(x, y);
                    rt.frame(1.0 / 60.0);
                    assert_eq!(rt.state.style, next);
                    assert_eq!(rt.state.selected, 1);
                    assert!(rt.elements().len() < 1000);
                    assert!(rt.find("track-49999").is_none());
                    assert!(rt.panic_report().is_none());
                }
            }
        }
    }
}

//! Secondary routes keep the originating tab, settings pane or player mounted.
use super::{Layout, State, art, library, player, settings::entry, strings::Strings};
use crate::held::{Holds, Target};
use girabrani_library::{Playlist, Rule, duration_ms};
use girabrani_platform::services::Service;
use rune::{El, ScrollSpec, TextEdit, Tx, col, el, row};

mod album_back;
mod collections;
mod desktop;
mod panel;
pub(crate) mod updates;
pub(super) use desktop::{desktop_collection, desktop_table};
pub(super) use panel::tool_panel;
pub(super) mod design;
pub(super) mod fonts;
pub(crate) mod format;
pub(crate) mod listener;
pub(super) mod motion;
pub(crate) mod theme;
pub(super) const FOLDER: rune::Icon = rune::Icon {
    name: "song-music-folder",
    view: 24.,
    body: r#"<path d="M2 7V5a2 2 0 0 1 2-2h5l3 3h8a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2ZM2 9h20" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round" fill="none"/>"#,
};
pub(crate) mod covers;
#[cfg(any(
    target_os = "ios",
    target_os = "android",
    target_env = "ohos",
    feature = "capture"
))]
pub(crate) mod imports;
#[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
pub(super) mod music;
mod playlists;
mod services;
#[cfg(youtube_player)]
pub(crate) use services::accounts::edits as youtube_edits;
pub(crate) use services::sources;
#[cfg(youtube_player)]
pub(crate) use services::videos::EXTERNAL;
#[cfg(feature = "capture")]
pub(super) use services::videos::preview as preview_videos;
pub(super) mod tools;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Route {
    Design,
    Fonts(fonts::Use),
    Theme,
    Motion,
    ArtistInfo(&'static str),
    Browse,
    Folders,
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    OpenMusic,
    LocalTracks,
    #[cfg(any(
        target_os = "ios",
        target_os = "android",
        target_env = "ohos",
        feature = "capture"
    ))]
    ImportMusic,
    Facets(usize),
    Group(usize, usize),
    Release(usize),
    Ratings,
    Marks,
    TrackMarks(usize),
    Stats,
    Listener,
    Card,
    Duplicates,
    Lists,
    Services,
    Account(Service),
    YouTube,
    List(usize),
    Editor(Option<usize>),
    ListRule,
    SelectTracks,
    AddSelection,
    Delete(usize),
    Add(usize),
    Track(usize),
    Tags(Option<usize>),
    ReviewTags,
    Artwork(Option<usize>),
    Online(Option<usize>),
    Info(usize),
    AudioFile(usize),
    Format(usize),
    Processing,
    Home,
    Library,
    Queue,
    Backup,
    About,
    Output,
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    OutputRate,
    Eq,
    Visual,
    AutoEq,
    Profile(usize),
}

#[derive(Default)]
enum QueueMenu {
    #[default]
    Closed,
    Actions,
    Sort,
    Track {
        id: usize,
        filtered: bool,
    },
    ConfirmClear,
}

#[derive(Default)]
enum QueueGesture {
    #[default]
    Idle,
    Moving(crate::queue::Move),
    Swiping {
        id: usize,
        offset: f32,
    },
    RevealRemove(usize),
}

#[derive(Default)]
pub(super) struct Pages {
    queue_search: bool,
    queue_menu: QueueMenu,
    queue_gesture: QueueGesture,
    queue_query: TextEdit,
    queue_section: usize,
    pub(super) motion: motion::Covers,
    pub(super) designs: design::Designs,
    credit_editor: design::CreditEditor,
    pub(super) fonts: fonts::Fonts,
    pub(super) listener: listener::Listener,
    format: format::Details,
    #[cfg(any(
        target_os = "ios",
        target_os = "android",
        target_env = "ohos",
        feature = "capture"
    ))]
    pub(crate) import: imports::Progress,
    tools_open: bool,
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    devices: Option<Vec<girabrani_platform::DeviceInfo>>,
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    device_request: u64,
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    music: music::Picker,
    playlist_transfer: playlists::Transfer,
    services: services::Panel,
    pub(crate) sources: sources::Sources,
    pub(crate) youtube_home: sources::youtube_home::Home,
    pub(crate) artist_sources: sources::Sources,
    accounts: services::accounts::Sessions,
    videos: services::videos::Browser,
    track_playlists: std::cell::RefCell<Option<tools::TrackPlaylists>>,
    /// Depths of track information sheets that opened a playlist over the full player.
    pub(super) player_returns: Vec<usize>,
    pub(super) stack: Vec<(Route, f32)>,
    /// The full-screen secondary page has finished sliding over its parent.
    pub(super) opaque: bool,
    /// How many pages of the stack opened from Settings. A window shows them in its own column.
    pub(super) in_settings: usize,
    /// The page on screen took the place of another one, instead of opening over the app.
    swapped: bool,
    pub lists: Vec<Playlist>,
    pub(crate) list_folders: std::collections::BTreeMap<String, String>,
    playlist_groups: std::cell::RefCell<Option<std::sync::Arc<PlaylistGroups>>>,
    pub(crate) open_folder: Option<String>,
    folder_name: TextEdit,
    draft: Playlist,
    previous_rule: Option<Rule>,
    rule_index: usize,
    list_queries: Vec<TextEdit>,
    track_choices: Vec<(usize, bool)>,
    name: TextEdit,
    composer: TextEdit,
    year: TextEdit,
    selection: Vec<usize>,
    tag_scope: Vec<usize>,
    pub pinned_collections: Vec<library::Page>,
    pub covers: crate::PerTrack<Option<usize>>,
    pub composers: crate::PerTrack<String>,
    pub years: crate::PerTrack<String>,
    pub marked: Vec<(usize, u32)>,
    pub pins: Vec<usize>,
    /// The record pulled out of the shelf on Home.
    pub pulled: Option<usize>,
    pub shelf: library::Shelf,
    pub shelf_pulled: Option<usize>,
    model: TextEdit,
    model_matches: std::cell::OnceCell<Vec<usize>>,
    limit: usize,
    pub searches: Vec<String>,
    pub backup: Option<super::settings::Backup>,
    pub transfer: Option<bool>,
    pub busy: bool,
    clear_history: bool,
    licenses_open: bool,
    pub(super) album_scrolled: bool,
    album_origin: Option<album_back::Origin>,
    collection_dock: Option<crate::navigation::DockScroll>,
    album_back: Option<album_back::Gesture>,
    pub artwork: covers::Picker,
    profile: Option<(usize, tools::ProfileState)>,
    envelopes: crate::PerTrack<Option<tools::Envelope>>,
}

impl Pages {
    pub(super) fn select_tracks(&mut self, ids: &[usize]) {
        self.track_choices = ids.iter().map(|&id| (id, true)).collect();
    }

    fn chosen_tracks(&self) -> Vec<usize> {
        self.track_choices
            .iter()
            .filter_map(|&(id, checked)| checked.then_some(id))
            .collect()
    }

    #[cfg(feature = "capture")]
    pub(super) fn preview_queue(&mut self, search: bool) {
        if search {
            self.queue_search = true;
            self.queue_query = TextEdit::new("Luce");
        } else {
            self.queue_menu = QueueMenu::Actions;
        }
    }

    #[cfg(all(
        any(test, feature = "capture"),
        not(any(target_os = "ios", target_os = "android", target_env = "ohos"))
    ))]
    pub(super) fn preview_output(&mut self) {
        self.devices = Some(vec![girabrani_platform::DeviceInfo {
            name: "Studio DAC".into(),
            default_rate: 48_000,
            rates: vec![44_100, 48_000, 88_200, 96_000, 176_400, 192_000],
        }]);
    }

    #[cfg(feature = "capture")]
    pub(super) fn preview_tags(&mut self) {
        self.selection = vec![1, 3, 6];
        self.years[1] = "2022".into();
        self.years[3] = "2025".into();
        self.year = TextEdit::new("2025");
    }

    pub fn current(&self) -> Option<Route> {
        self.stack.last().map(|v| v.0)
    }

    /// Nested tools replace each other over the same collection.
    pub(super) fn under_panel(&self) -> Option<(Route, f32)> {
        self.stack
            .iter()
            .rev()
            .copied()
            .find(|(route, _)| !route.desktop_tool())
    }

    /// Every open page was opened in Settings.
    pub(super) fn all_in_settings(&self) -> bool {
        self.in_settings > 0 && self.in_settings == self.stack.len()
    }
    pub(crate) fn covers_player(&self) -> bool {
        self.current().is_some_and(|route| !route.shows_dock())
    }
    pub fn clear(&mut self) {
        self.open_folder = None;
        self.collection_dock = None;
        self.album_origin = None;
        self.album_back = None;
        self.services = Default::default();
        self.accounts.reset_form();
        self.artwork.reset_results();
        self.videos = Default::default();
        self.playlist_transfer = playlists::Transfer::Idle;
        self.motion.cancel();
        self.designs.cancel();
        self.fonts.cancel();
        self.stack.clear();
        self.player_returns.clear();
        self.in_settings = 0;
        self.backup = None;
    }
}

pub(super) struct PlaylistGroups {
    count: usize,
    pub folders: Vec<(String, Vec<usize>)>,
    pub root: Vec<usize>,
    pub revision: u64,
}

impl PlaylistGroups {
    pub fn folder(&self, active: Option<&str>) -> Option<&[usize]> {
        let active = active?;
        let i = self
            .folders
            .binary_search_by(|(name, _)| name.as_str().cmp(active))
            .ok()?;
        Some(&self.folders[i].1)
    }
}

impl Pages {
    // Both the sidebar and the collection use original slots. Building the
    // grouping only after edits keeps large libraries out of the scroll path.
    pub(super) fn playlist_groups(&self) -> Option<std::sync::Arc<PlaylistGroups>> {
        if self.list_folders.is_empty() {
            return None;
        }
        let mut cache = self.playlist_groups.borrow_mut();
        if let Some(groups) = cache.as_ref().filter(|g| g.count == self.lists.len()) {
            return Some(groups.clone());
        }
        let mut folders = std::collections::BTreeMap::<String, Vec<usize>>::new();
        let mut root = Vec::new();
        for (i, list) in self.lists.iter().enumerate() {
            if let Some(folder) = self.list_folders.get(&list.name) {
                folders.entry(folder.clone()).or_default().push(i);
            } else {
                root.push(i);
            }
        }
        let groups = std::sync::Arc::new(PlaylistGroups {
            count: self.lists.len(),
            folders: folders.into_iter().collect(),
            root,
            revision: girabrani_library::next_revision(),
        });
        *cache = Some(groups.clone());
        Some(groups)
    }

    pub(super) fn reset_folders(&mut self) {
        self.list_folders.clear();
        self.playlist_groups.take();
        self.open_folder = None;
    }
}

impl State {
    pub(super) fn save_search_as_list(&mut self, tx: &mut Tx) {
        self.remember_search();
        self.show(Route::Editor(None), tx);
        let query = self.search_query.text.trim();
        self.pages.name = TextEdit::new(query);
        self.pages.list_queries = vec![TextEdit::new(query)];
        self.pages.draft.rule = Some(Rule::Search(query.into()));
    }

    pub(super) fn album_cover(&self) -> usize {
        if self.pages.artwork.saved[0].is_some() || girabrani_library::local_track(0).is_some() {
            return self.cover_id(0);
        }
        // Glass Harbor supplies the default cover for Girabrani Sessions.
        self.pages.covers[0].unwrap_or(6)
    }

    pub(super) fn shortcut_covers(&self, slot: usize, list: &Playlist) -> (usize, Vec<usize>) {
        let (count, mut covers) = self.shortcut_tracks(slot, list);
        for id in &mut covers {
            *id = self.cover_id(*id);
        }
        (count, covers)
    }

    pub(super) fn cover_id(&self, i: usize) -> usize {
        if self.pages.artwork.saved.get(i).is_some_and(Option::is_some) {
            return girabrani_library::track_count() + i;
        }
        self.pages.covers.get(i).copied().flatten().unwrap_or(i)
    }

    pub(super) fn show(&mut self, route: Route, tx: &mut Tx) {
        // Nested routes reuse the same page. Its old content leaves at once, so the
        // outgoing text never shows through, and the new content settles in.
        self.pages.swapped = !self.pages.stack.is_empty();
        if self.pages.swapped {
            let parent = self.pages.stack.len() - 1;
            tx.read_scroll_offset("page-body", move |s: &mut State, pos, tx| {
                if let (Some(entry), Some(pos)) = (s.pages.stack.get_mut(parent), pos) {
                    entry.1 = pos.offset[1];
                    if let Some((_, offset)) = s.pages.under_panel() {
                        tx.scroll_to_instant(panel::BELOW, 0., offset);
                    }
                }
            });
        }
        self.prepare_page(route);
        tx.blur();
        tx.scroll_to_instant("page-body", 0., 0.);
    }

    pub(super) fn prepare_page(&mut self, route: Route) {
        if self.pages.current() == Some(Route::Design) {
            design::save_credit(self);
        }
        if route.desktop_collection() {
            self.forward.clear();
        }
        self.pages.album_back = None;
        if self.pages.stack.is_empty() {
            self.pages.album_origin = None;
            // The new page reports zero scroll on mount. Keep that report
            // separate from the collection's folded dock and scroll anchor.
            if matches!(route, Route::Release(_)) {
                self.pages.collection_dock = Some(std::mem::take(&mut self.dock_scroll));
            }
        }
        if route == Route::Motion {
            self.pages.motion.failed = false;
        }
        self.pages.clear_history = false;
        self.pages.licenses_open = false;
        self.pages.album_scrolled = false;
        self.pages.playlist_transfer = playlists::Transfer::Idle;
        match route {
            Route::Design => design::begin(self),
            Route::Lists => self.pages.open_folder = None,
            Route::Theme => self.settings.theme_draft = theme::Draft::current(self),
            Route::Queue => {
                self.pages.queue_search = false;
                self.pages.queue_menu = QueueMenu::Closed;
                self.pages.queue_gesture = QueueGesture::Idle;
                self.pages.queue_section = 0;
                self.pages.queue_query = TextEdit::default();
            }
            Route::Info(_) => {
                self.pages.track_playlists.take();
            }
            Route::Fonts(_) => self.prepare_fonts(),
            Route::Format(i) => self.prepare_format(i),
            Route::Stats | Route::Listener | Route::Card => self.pages.listener.open(route),
            Route::Artwork(_) => self.pages.artwork.reset_results(),
            Route::Online(index) => self.prepare_artwork(index),
            #[cfg(any(test, feature = "capture"))]
            Route::Visual
                if !self.catalog.tracks().is_empty()
                    && self.handle.is_none()
                    && (cfg!(test) || rune::is_headless()) =>
            {
                self.pages.envelopes[self.selected] = girabrani_audio::analyze(self.selected)
                    .ok()
                    .map(|data| tools::Envelope::Ready(Box::new(data)));
            }
            #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
            Route::Output => self.refresh_outputs(),
            Route::Tags(track) => {
                self.pages.tag_scope =
                    track.map_or_else(|| self.library_ids().collect(), |i| vec![i]);
                self.pages.selection.clone_from(&self.pages.tag_scope);
                self.pages.name =
                    TextEdit::new(track.map_or("", |i| &self.catalog.tracks()[i].title));
                self.pages.composer = TextEdit::new(track.map_or("", |i| &self.pages.composers[i]));
                self.pages.year = TextEdit::new(track.map_or("", |i| &self.pages.years[i]));
            }
            Route::Editor(index) => {
                let folder = match index {
                    Some(i) => self.pages.list_folders.get(&self.pages.lists[i].name),
                    None if self.pages.current() == Some(Route::Lists) => {
                        self.pages.open_folder.as_ref()
                    }
                    None => None,
                };
                self.pages.folder_name = TextEdit::new(folder.map_or("", String::as_str));
                self.pages.previous_rule = None;
                self.pages.draft = index
                    .map(|i| self.pages.lists[i].clone())
                    .unwrap_or_default();
                self.pages.name = TextEdit::new(&self.pages.draft.name);
                self.pages.rule_index = 0;
                self.pages.list_queries = self
                    .pages
                    .draft
                    .rule
                    .as_ref()
                    .unwrap_or(&Rule::Favorites)
                    .items()
                    .iter()
                    .map(|rule| match rule {
                        Rule::Search(query) => TextEdit::new(query),
                        _ => TextEdit::default(),
                    })
                    .collect();
            }
            Route::AutoEq => {
                self.pages.limit = 30;
                self.pages.model = TextEdit::default();
                self.pages.model_matches.take();
            }
            Route::Backup => {
                self.pages.backup = None;
                self.pages.transfer = None;
            }
            _ => {}
        }
        self.pages.stack.push((route, 0.));
        #[cfg(target_os = "android")]
        if matches!(route, Route::Release(_)) {
            crate::art::promote(self);
        }
        let depth = self.pages.stack.len();
        if self.settings.open
            && !self.player.open
            && self.pages.in_settings + 1 == depth
            && route.fits_settings()
        {
            self.pages.in_settings = depth;
        }
        self.prepare_waveform();
    }

    pub(super) fn leave(&mut self, tx: &mut Tx) {
        if self.pages.current() == Some(Route::Lists) && self.pages.open_folder.take().is_some() {
            tx.scroll_to_instant("page-body", 0., 0.);
            return;
        }
        self.pages.album_back = None;
        match self.pages.current() {
            #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
            Some(Route::OpenMusic) => self.turntable = Default::default(),
            Some(Route::Motion) => self.pages.motion.cancel(),
            Some(Route::Online(_) | Route::Artwork(_)) => self.pages.artwork.reset_results(),
            Some(Route::Services) => self.pages.services = Default::default(),
            Some(Route::Account(_)) => {
                self.pages.accounts.leave_form();
                self.pages.services.failed = false;
            }
            Some(Route::YouTube) => {
                self.pages.videos = Default::default();
                self.pages.services.failed = false;
            }
            Some(Route::Design) => {
                design::save_credit(self);
                self.pages.designs.cancel();
            }
            Some(Route::Theme) => self.settings.theme_draft = Default::default(),
            Some(Route::Listener | Route::Card) => self.pages.listener.cancel(),
            Some(Route::Fonts(_)) => self.pages.fonts.cancel(),
            _ => {}
        }
        let _removed = self.pages.stack.pop();
        if _removed.is_some_and(|(route, _)| route.desktop_collection()) {
            self.forward.clear();
        }
        #[cfg(target_os = "android")]
        if matches!(_removed, Some((Route::Release(_), _)))
            || matches!(self.pages.current(), Some(Route::Release(_)))
        {
            crate::art::promote(self);
        }
        if self.pages.stack.is_empty() {
            self.pages.album_origin = None;
            if let Some(scroll) = self.pages.collection_dock.take() {
                self.dock_scroll = scroll;
            }
        }
        // A nested playlist editor may have changed the song's membership.
        if matches!(self.pages.current(), Some(Route::Info(_))) {
            self.pages.track_playlists.take();
            if self.pages.player_returns.last() == Some(&self.pages.stack.len()) {
                self.pages.player_returns.pop();
                self.player.open = true;
            }
        }
        self.pages.in_settings = self.pages.in_settings.min(self.pages.stack.len());
        self.pages.playlist_transfer = playlists::Transfer::Idle;
        self.prepare_waveform();
        tx.blur();
        self.pages.swapped = !self.pages.stack.is_empty();
        if let Some((_, y)) = self.pages.stack.last() {
            tx.scroll_to_instant("page-body", 0., *y);
        }
    }

    pub(super) fn edit_collection_tags(&mut self, tracks: &[usize], tx: &mut Tx) {
        self.show(Route::Tags(None), tx);
        self.pages.tag_scope = tracks.to_vec();
        self.pages.selection = tracks.to_vec();
    }
}

impl Route {
    pub(crate) fn desktop_collection(self) -> bool {
        matches!(
            self,
            Self::LocalTracks
                | Self::Release(_)
                | Self::Group(..)
                | Self::Facets(_)
                | Self::Folders
                | Self::Browse
                | Self::Lists
                | Self::List(_)
                | Self::Ratings
                | Self::Stats
                | Self::Marks
        )
    }

    /// Short tasks can stay over the library even on a phone. After sign-in
    /// the provider's library needs a full page again.
    pub(super) fn compact_panel(self, s: &State) -> bool {
        match self {
            Self::Account(service) => s.pages.accounts.get(service).is_none(),
            Self::Services
            | Self::Delete(_)
            | Self::Add(_)
            | Self::AddSelection
            | Self::TrackMarks(_)
            | Self::Online(_) => true,
            _ => false,
        }
    }

    /// Pages that open in a panel over a wide window, instead of taking all of it.
    pub(crate) fn desktop_tool(self) -> bool {
        match self {
            Self::Design | Self::Motion => false,
            #[cfg(any(
                target_os = "ios",
                target_os = "android",
                target_env = "ohos",
                feature = "capture"
            ))]
            Self::ImportMusic => false,
            _ => !self.desktop_collection(),
        }
    }

    fn symbol(self) -> &'static rune::Icon {
        use super::{held, look, navigation, settings};
        match self {
            Self::Folders | Self::Facets(3) => &FOLDER,
            Self::Facets(0 | 2 | 5) => &library::ARTIST,
            Self::Facets(1) | Self::Queue => &player::LIST,
            Self::Stats => &STATS,
            Self::Duplicates | Self::Online(_) => &navigation::SEARCH,
            Self::Tags(_) => &look::EDIT,
            Self::Artwork(_) => &PICTURE,
            Self::Backup => &ARCHIVE,
            Self::Visual => &WAVE,
            Self::Info(_) | Self::AudioFile(_) | Self::About => &INFO,
            Self::Processing | Self::Eq => &settings::TUNE,
            Self::Output => &SPEAKER,
            Self::AutoEq | Self::Services | Self::Account(_) => &HEADPHONES,
            Self::Home => &navigation::HOME,
            Self::Delete(_) => &held::TRASH,
            _ => &library::NOTE,
        }
    }

    fn intro(self, t: &Strings) -> Option<&'static str> {
        let about = match self {
            Self::Home => 0,
            Self::Library => 1,
            Self::Output => 2,
            Self::AutoEq => 3,
            Self::Backup => 4,
            Self::Services => 5,
            Self::Processing => 6,
            Self::Theme => 7,
            _ => return None,
        };
        Some(t.page_about[about])
    }

    /// Pages of Settings that leave the player and the tabs in reach on a phone.
    pub(super) fn keeps_dock(self) -> bool {
        self.fits_settings() && !matches!(self, Self::Eq | Self::Visual | Self::Editor(_))
    }

    fn cover(self, s: &State) -> Option<usize> {
        match self {
            Self::List(i) => {
                let list = &s.pages.lists[i];
                let first = if list.rule.is_none() {
                    list.tracks.first().copied()
                } else {
                    s.playlist_detail(list).ids.first().copied()
                };
                first.map(|id| s.cover_id(id))
            }
            Self::Group(_, i) => Some(s.cover_id(i)),
            Self::Release(i) => Some(s.release_cover(i)),
            _ => None,
        }
    }

    /// The song whose colors these tools wear.
    fn song(self, s: &State) -> Option<usize> {
        match self {
            Self::Track(id) | Self::Info(id) | Self::AudioFile(id) | Self::Format(id) => Some(id),
            Self::Visual => (!s.catalog.tracks().is_empty()).then_some(s.selected),
            Self::Eq => s.player.has_session.then_some(s.selected),
            _ => None,
        }
    }

    /// The queue follows playback in every style. Other full pages keep their own background outside Liquid.
    fn wears_song(self, s: &State, l: Layout) -> Option<usize> {
        if self == Self::Queue {
            return s.player.has_session.then_some(s.selected);
        }
        if l.style != crate::Style::Liquid {
            return self
                .song(s)
                .filter(|_| matches!(self, Self::Track(_) | Self::Eq));
        }
        // Keep small tools on the same palette as their parent track, even
        // when editing a different song from the one playing.
        match self {
            Self::Tags(Some(id))
            | Self::Artwork(Some(id))
            | Self::Online(Some(id))
            | Self::Add(id)
            | Self::TrackMarks(id) => Some(id),
            #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
            Self::OutputRate => Self::Output.wears_song(s, l),
            Self::Processing | Self::Output => s
                .pages
                .stack
                .iter()
                .rev()
                .find_map(|(route, _)| match route {
                    Self::Info(id) | Self::Track(id) => Some(*id),
                    _ => None,
                })
                .or_else(|| s.player.has_session.then_some(s.selected)),
            Self::Tags(None)
            | Self::Artwork(None)
            | Self::Online(None)
            | Self::ReviewTags
            | Self::AddSelection
            | Self::SelectTracks
            | Self::About
            | Self::Profile(_)
            | Self::AutoEq => s.player.has_session.then_some(s.selected),
            _ => self.song(s),
        }
    }

    pub(super) fn palette(self, s: &State, l: Layout, desktop: bool) -> Layout {
        if self == Self::Motion && l.style == crate::Style::Liquid {
            motion::palette(s, l)
        } else if let Some(color) = design::tint(s, self) {
            l.tinted(color)
        } else if !desktop && let Self::Release(i) = self {
            l.release_palette(s, s.release_cover(i))
        } else if let Some(id) = self.cover(s) {
            l.mobile_album_palette(id, s.settings.artwork)
        } else if let Some(id) = self.wears_song(s, l) {
            l.song_sheet(s.cover_id(id))
        } else if self.shows_dock() && self != Self::Stats {
            Layout {
                background: l.media_background(),
                ..l
            }
        } else {
            l
        }
    }

    /// Pages that read well in one column. The rest bring a cover or an editor of their own.
    fn fits_settings(self) -> bool {
        match self {
            Self::Track(_)
            | Self::Group(..)
            | Self::Release(_)
            | Self::Lists
            | Self::List(_)
            | Self::Design
            | Self::Motion => false,
            #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
            Self::OpenMusic | Self::LocalTracks => false,
            _ => true,
        }
    }

    pub(super) fn shows_dock(self) -> bool {
        #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
        if self == Self::LocalTracks {
            return true;
        }
        matches!(
            self,
            Self::Browse
                | Self::Folders
                | Self::Facets(_)
                | Self::Group(..)
                | Self::Release(_)
                | Self::Lists
                | Self::List(_)
                | Self::Ratings
                | Self::Stats
                | Self::Marks
        )
    }

    pub(super) fn title(self, t: &Strings) -> &'static str {
        match self {
            Self::Design => t.customize,
            Self::Fonts(target) => target.title(t),
            Self::Theme => t.theme_editor,
            Self::Motion => t.motion_cover,
            Self::ArtistInfo(_) => t.artist_info,
            Self::Browse => t.browse,
            Self::Folders => t.folders,
            #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
            Self::OpenMusic => t.open_music,
            Self::LocalTracks => t.local_tracks,
            #[cfg(any(
                target_os = "ios",
                target_os = "android",
                target_env = "ohos",
                feature = "capture"
            ))]
            Self::ImportMusic => t.open_music,
            Self::Release(_) => t.album,
            Self::Facets(k) | Self::Group(k, _) => [
                t.album_artists,
                t.years,
                t.composers,
                t.folders,
                t.genres,
                t.artist,
            ][k],
            Self::Ratings => t.ratings,
            Self::Marks | Self::TrackMarks(_) => t.marks,
            Self::Stats => t.stats,
            Self::Listener => t.edit_profile,
            Self::Card => t.card,
            Self::Duplicates => t.duplicates,
            Self::Lists => t.playlists,
            Self::Services => t.services,
            Self::Account(service) => service.name(),
            Self::YouTube => "YouTube",
            Self::List(_) => t.playlist,
            Self::Editor(None) => t.new_list,
            Self::Editor(Some(_)) => t.edit_playlist,
            Self::ListRule => t.rule,
            Self::SelectTracks => t.select_tracks,
            Self::Delete(_) => t.delete,
            Self::Add(_) | Self::AddSelection => t.add_to,
            Self::Track(_) => t.more,
            Self::Tags(None) => t.bulk,
            Self::Tags(Some(_)) => t.tags,
            Self::ReviewTags => t.review_tags,
            Self::Artwork(_) => t.covers,
            Self::Online(_) => t.online,
            Self::Info(_) => t.info,
            Self::AudioFile(_) => t.audio_file,
            Self::Format(_) => t.audio_format,
            Self::Processing => t.processing,
            Self::Home => t.custom,
            Self::Library => t.library_data,
            Self::Queue => t.queue,
            Self::Backup => t.backup,
            Self::About => t.about,
            Self::Output => t.output,
            #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
            Self::OutputRate => t.sample_rate,
            Self::Eq => t.eq,
            Self::Visual => t.visual,
            Self::AutoEq => "AutoEQ",
            Self::Profile(_) => t.profile,
        }
    }

    pub fn link(self, key: &str, l: Layout, t: &Strings) -> El {
        self.named(key, self.title(t), l)
    }

    pub fn named(self, key: &str, name: &str, l: Layout) -> El {
        entry(key, name, l)
            .on_press(move |s: &mut State, tx: &mut Tx| s.show(self, tx))
            .child(rune::icon(&library::CHEVRON, 16.).color(l.secondary))
    }
}

fn note(value: &str, l: Layout) -> El {
    l.preference_label(value, 15., 460., l.secondary)
        .w_full()
        .px(16.)
        .py(8.)
}

fn field_hint(value: &str, l: Layout) -> El {
    l.preference_label(value, 14., 450., l.secondary)
        .w_full()
        .px(16.)
}

fn section(title: &str, l: Layout) -> El {
    l.settings_heading(title)
}

fn action(key: &str, name: &str, l: Layout) -> El {
    if l.style == crate::Style::Liquid {
        l.pill(key, name).w_full()
    } else {
        super::settings::button(key, name, l, rune::Align::Center).fill(l.accent.alpha(0.12))
    }
}

fn destructive_action(key: &str, name: &str, l: Layout) -> El {
    let destructive = rune::Color::srgb(l.tokens().destructive);
    action(
        key,
        name,
        Layout {
            primary: destructive,
            accent: destructive,
            ..l
        },
    )
}

const RESTORE: rune::Icon = rune::Icon {
    name: "restore",
    view: 24.,
    body: r#"<path d="M3 4v6h6M3 10a9 9 0 1 1 1 7" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

fn reset_action(key: &str, name: &str, l: Layout) -> El {
    row()
        .key(key)
        .role("button")
        .label(name)
        .focusable(true)
        .press_on_return()
        .min_h(44.)
        .gap(7.)
        .px(6.)
        .center_y()
        .radius(10.)
        .hover_fill(l.primary.alpha(0.06))
        .press_fill(l.primary.alpha(0.10))
        .child(rune::icon(&RESTORE, 17.).color(l.secondary))
        .child(
            l.preference_label(name, 14., 520., l.secondary)
                .min_w(0.)
                .shrink(),
        )
}

fn text_action(key: &str, name: &str, l: Layout) -> El {
    crate::settings::button(
        key,
        name,
        Layout {
            primary: l.accent,
            ..l
        },
        rune::Align::Center,
    )
    .min_h(46.)
    .hover_fill(l.accent.alpha(0.07))
}

/// One detail: its name over its value.
fn fact(name: &str, value: &str, ink: rune::Color, l: Layout) -> El {
    col()
        .w_full()
        .pl(16.)
        .pr(4.)
        .py(8.)
        .gap(3.)
        .radius(12.)
        .child(l.preference_label(name, 13., 500., l.secondary))
        .child(l.preference_label(value, 17., 600., ink))
}

/// Details side by side, in as many columns as the width allows. Material and HyperOS
/// list them on their cards.
fn fact_columns(l: Layout, width: f32) -> usize {
    if l.style == crate::Style::Liquid && width >= 360. * l.scale {
        2
    } else {
        1
    }
}

fn facts(items: Vec<El>, l: Layout, width: f32) -> El {
    if l.style != crate::Style::Liquid {
        return l.settings_group(items, 16.);
    }
    let columns = fact_columns(l, width);
    let mut grid = col().w_full().gap(6.);
    let mut items = items.into_iter().peekable();
    while items.peek().is_some() {
        let mut line = row().w_full();
        for _ in 0..columns {
            line = line.child(col().w(0.).min_w(0.).grow(1.).children(items.next()));
        }
        grid = grid.child(line);
    }
    l.settings_group(vec![grid.py(6.)], 0.)
}

fn media_context(artwork: El, title: &str, detail: &str, l: Layout) -> El {
    row()
        .w_full()
        .gap(12.)
        .center_y()
        .px(4.)
        .child(artwork)
        .child(
            col()
                .grow(1.)
                .min_w(0.)
                .gap(3.)
                .child(l.preference_label(title, 16., 620., l.primary))
                .child(l.preference_label(detail, 14., 450., l.secondary)),
        )
}

fn track_context(s: &State, id: usize, l: Layout) -> El {
    media_context(
        crate::artwork(s, id, l),
        &s.catalog.tracks()[id].title,
        &s.track_credit(id),
        l,
    )
}

/// A page about one song. A wide panel keeps the cover beside it, a phone above it.
fn about_song(
    s: &State,
    i: usize,
    l: Layout,
    width: f32,
    badge: Option<El>,
    body: impl FnOnce(f32) -> El,
) -> El {
    let title = &s.catalog.tracks()[i].title;
    let credit = s.track_credit(i);
    if width < 600. * l.scale {
        let header = l.track_header(s.cover_id(i), title, &credit, width, None);
        let badge = badge.map(|badge| row().px(4.).child(badge));
        let header = col().w_full().gap(6.).child(header).children(badge);
        return col().w_full().gap(18.).child(header).child(body(width));
    }
    let side = (width * 0.3).clamp(220., 280.);
    let song = l
        .track_sidebar(s.cover_id(i), title, &credit, side)
        .children(badge.map(|badge| row().mt(6.).child(badge)));
    row().w_full().gap(24.).child(song).child(
        col()
            .w(0.)
            .min_w(0.)
            .grow(1.)
            .child(body(width - side - 24.)),
    )
}

/// The blank record that stands for music still to come.
fn blank_record(side: f32, l: Layout) -> El {
    player::blank_record(side)
        .center()
        .child(l.blank_label(side * 0.346, None).radius(side * 0.173))
        .inert()
}

fn field(
    key: &str,
    name: &str,
    value: &TextEdit,
    l: Layout,
    edit: fn(&mut State) -> &mut TextEdit,
) -> El {
    let input = rune::text_input(value, l.search_font())
        .single_line()
        .on_edit(edit);
    form_field(key, name, input, l)
}

/// Keep the label visible while editing, including when the input is masked.
fn form_field(key: &str, name: &str, input: El, l: Layout) -> El {
    let input = input.key(key).label(name).color(l.primary);
    col()
        .key(format!("{key}-field"))
        .w_full()
        .gap(8.)
        .child(l.preference_section(name).pt(4.))
        .child(l.input_field(input, false).w_full())
}

pub(super) fn routes(l: Layout, t: &Strings, items: &[Route]) -> El {
    commands(items.iter().map(|&r| link(r, l, t)).collect(), l)
}

fn commands(rows: Vec<El>, l: Layout) -> El {
    l.settings_group(rows, 51.)
}

fn link(r: Route, l: Layout, t: &Strings) -> El {
    let button = row()
        .key(format!("page-{r:?}"))
        .on_press(move |s: &mut State, tx: &mut Tx| s.show(r, tx));
    command(button, r.symbol(), r.title(t), l)
}

fn command(button: El, symbol: &'static rune::Icon, name: &str, l: Layout) -> El {
    l.tool_row(button, symbol, name, "").min_h(52.).px(16.)
}

pub(super) const STATS: rune::Icon = rune::Icon {
    name: "listening-stats",
    view: 24.,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="4" stroke-linecap="round" d="M5 13v7M12 5v15M19 10v10"/>"#,
};

pub(crate) const COPY: rune::Icon = rune::Icon {
    name: "copy-details",
    view: 24.,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round" stroke-linecap="round"><rect x="9" y="9" width="12" height="12" rx="3"/><path d="M5 15a2 2 0 0 1-2-2V6a3 3 0 0 1 3-3h7a2 2 0 0 1 2 2"/></g>"#,
};
const WAVE: rune::Icon = rune::Icon {
    name: "audio-wave",
    view: 24.,
    body: r#"<path fill="none" stroke="currentColor" stroke-linecap="round" stroke-width="2" d="M2 12h4l3-8 5 16 3-8h5"/>"#,
};
const SPEAKER: rune::Icon = rune::Icon {
    name: "speaker",
    view: 24.,
    body: r#"<path fill="currentColor" d="M2 9h4l6-5v16l-6-5H2z"/><path fill="none" stroke="currentColor" stroke-linecap="round" stroke-width="2" d="M16 8q4 4 0 8M19 5q6 7 0 14"/>"#,
};
pub(crate) const INFO: rune::Icon = rune::Icon {
    name: "app-info",
    view: 24.,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="9"/><path d="M12 7v2m0 2v6"/></g>"#,
};
const PICTURE: rune::Icon = rune::Icon {
    name: "choose-picture",
    view: 24.,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round" stroke-linecap="round"><rect x="3" y="4" width="18" height="16" rx="3"/><path d="m4 17 5-5 4 4 3-3 4 4"/></g><circle cx="15.5" cy="8.8" r="1.7" fill="currentColor"/>"#,
};
const LOOP: rune::Icon = rune::Icon {
    name: "loop-points",
    view: 24.,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M8 4H5v16h3M16 4h3v16h-3M9.5 12h5"/></g>"#,
};

const ARCHIVE: rune::Icon = rune::Icon {
    name: "backup-archive",
    view: 24.,
    body: r#"<path fill="currentColor" fill-rule="evenodd" d="M2 3h20v5H2zM4 10h16v11H4zM9 12v2h6v-2z"/>"#,
};
const HEADPHONES: rune::Icon = rune::Icon {
    name: "headphones",
    view: 24.,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 15v-3a8 8 0 0 1 16 0v3"/><path d="M4 14h3v6H6q-2 0-2-2zM20 14h-3v6h1q2 0 2-2z"/></g>"#,
};

pub(super) fn is_destination(route: Route) -> bool {
    DESTINATIONS
        .iter()
        .any(|group| group.iter().any(|&(listed, ..)| listed == route))
}

type Destination = (Route, super::look::SettingsIcon);

/// Pages listed in Settings, in groups.
pub(super) const DESTINATIONS: &[&[Destination]] = {
    use super::{
        look::{IconTone, SettingsIcon},
        navigation, settings,
    };
    use Route::*;
    &[
        &[
            (Home, SettingsIcon(&navigation::HOME, IconTone::Orange)),
            (Library, SettingsIcon(&library::ALBUM, IconTone::Blue)),
            (Stats, SettingsIcon(&STATS, IconTone::Violet)),
        ],
        &[
            (Eq, SettingsIcon(&settings::TUNE, IconTone::Mint)),
            (Visual, SettingsIcon(&WAVE, IconTone::Rose)),
            (Output, SettingsIcon(&SPEAKER, IconTone::Blue)),
            (AutoEq, SettingsIcon(&HEADPHONES, IconTone::Violet)),
        ],
        &[
            (Backup, SettingsIcon(&ARCHIVE, IconTone::Blue)),
            (About, SettingsIcon(&INFO, IconTone::Neutral)),
        ],
    ]
};

pub(super) fn settings_links(l: Layout, t: &Strings, query: &str, width: f32) -> Option<El> {
    use super::look::Field;
    use Route::*;
    let mut body = col().w_full().gap(l.settings_index_gap());
    let mut found = false;
    for group in DESTINATIONS {
        let mut links = Vec::new();
        for &(route, symbol) in *group {
            let title = route.title(t);
            // Other search matches are supplied by the individual preference panes.
            if !query.is_empty()
                && (!matches!(route, Stats | Backup | About)
                    || (route == About && query == "brani")
                    || !title.to_lowercase().contains(query))
            {
                continue;
            }
            links.push(
                l.preference(title, "", Field::Destination(symbol), width)
                    .key(format!("settings-{route:?}"))
                    .on_press(move |s: &mut State, tx: &mut Tx| s.show(route, tx)),
            );
        }
        if !links.is_empty() {
            body = body.child(l.settings_destinations(links));
            found = true;
        }
    }
    found.then_some(body)
}

pub(super) const ADD: rune::Icon = rune::Icon {
    name: "add-playlist",
    view: 24.,
    body: r#"<path d="M4 12h16M12 4v16" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>"#,
};

fn playlist_shelf(s: &State, l: Layout, t: &Strings, width: f32) -> El {
    let mut heading = l
        .section_link(t.playlists)
        .key("shortcut-Lists")
        .min_h(crate::look::ACTION_TARGET)
        .press_on_return()
        .on_press(|s: &mut State, tx: &mut Tx| s.show(Route::Lists, tx));
    if !s.settings.hide_lists && !s.pages.lists.is_empty() {
        let count = s.pages.lists.len();
        heading = heading
            .label(format!("{}, {count}", t.playlists))
            .child(el().grow(1.))
            .child(l.home_label(&count.to_string(), 15., 500., l.secondary));
    }
    let mut body = col().w_full().gap(8.).child(heading);
    if !s.pages.lists.is_empty() {
        let side = l.shelf_side(width);
        let mut shelf = row()
            .key("library-playlist-shelf")
            .w_full()
            .gap(12.)
            .scroll_x()
            .scroll_edge_fade(20.)
            .scroll_mouse_drag(true);
        for (i, list) in s.pages.lists.iter().enumerate().take(12) {
            let (count, covers) = s.shortcut_covers(i, list);
            let tile = l
                .shelf_tile(
                    &list.name,
                    Some(&library::song_count(count, t)),
                    l.playlist_art(&covers, side, l.tokens().cover_radius),
                    side,
                )
                .key(format!("library-list-{i}"))
                .press_on_return()
                .on_press(move |s: &mut State, tx: &mut Tx| s.show(Route::List(i), tx))
                .holds(Some(Target::List(i)));
            shelf = shelf.child(tile);
        }
        body = body.child(shelf);
    }
    let mut actions = Vec::new();
    for (name, key, symbol, smart) in [
        (t.new_list, "library-new", &ADD, false),
        (t.smart, "library-smart", &STATS, true),
    ] {
        let button = l
            .playlist_action(symbol, name)
            .key(key)
            .press_on_return()
            .on_press(move |s: &mut State, tx: &mut Tx| {
                s.show(Route::Editor(None), tx);
                if smart {
                    s.pages.draft.rule = Some(Rule::Favorites);
                }
            });
        actions.push(button);
    }
    body.child(l.shortcuts(actions, width).key("library-playlist-actions"))
}

pub(super) fn shortcuts(s: &State, l: Layout, t: &Strings, width: f32) -> El {
    let link = |route: Route, symbol, count: Option<usize>| {
        let name = if route == Route::Browse {
            t.browse_metadata
        } else {
            route.title(t)
        };
        let label = count.map_or_else(|| name.to_owned(), |n| format!("{name}, {n}"));
        l.library_link(symbol, name, count)
            .key(format!("shortcut-{route:?}"))
            .role("button")
            .focusable(true)
            .label(label)
            .on_press(move |s: &mut State, tx: &mut Tx| s.show(route, tx))
    };
    let totals = s.library_totals();
    let mut body = col()
        .w_full()
        .px(6.)
        .pb(16.)
        .gap(16.)
        .child(playlist_shelf(s, l, t, width))
        .child(link(Route::Services, &HEADPHONES, None));
    if girabrani_library::local_count() > 0 {
        body = body.child(
            l.library_link(&library::ALBUM, t.folders, None)
                .key("library-folder")
                .role("button")
                .focusable(true)
                .on_press(|s: &mut State, tx: &mut Tx| s.show(Route::Folders, tx)),
        );
    } else if let Some(first) = s.library_ids().next() {
        let ids: Vec<_> = s.library_ids().collect();
        let covers: Vec<_> = ids.iter().take(4).map(|&i| s.cover_id(i)).collect();
        let folder = l
            .media_row(
                library::ALBUM_TITLE,
                Some(&library::song_count(ids.len(), t)),
                l.playlist_art(&covers, 52., 10.),
            )
            .key("library-folder")
            .on_press(move |s: &mut State, tx: &mut Tx| s.show(Route::Group(3, first), tx));
        body = body.child(
            col()
                .w_full()
                .gap(8.)
                .child(l.home_title(t.folders))
                .child(folder),
        );
    }
    let toggle = l
        .library_link(&MORE, t.library_tools, None)
        .key("library-more")
        .role("button")
        .focusable(true)
        .label(t.library_tools)
        .checked(s.pages.tools_open)
        .on_press(|s: &mut State| s.pages.tools_open = !s.pages.tools_open);
    body = body.child(l.library_links(vec![toggle]));
    if !s.pages.tools_open {
        return body.pb(0.);
    }
    let saved = l.library_links(vec![
        link(Route::Marks, &BOOKMARK, Some(s.pages.marked.len())),
        link(Route::Ratings, &player::SAVED, Some(totals.rated)),
    ]);
    let tools = l.library_links(vec![
        link(
            Route::Browse,
            &super::navigation::LIBRARY,
            Some(totals.songs),
        ),
        link(Route::Duplicates, &super::navigation::SEARCH, None),
        link(Route::Tags(None), &super::settings::TUNE, None),
    ]);
    body.child(saved).child(tools)
}

const BOOKMARK: rune::Icon = rune::Icon {
    name: "bookmark",
    view: 24.,
    body: r#"<path fill="currentColor" d="M5 4q0-2 2-2h10q2 0 2 2v18l-7-4-7 4Z"/>"#,
};
pub(super) const MORE: rune::Icon = rune::Icon {
    name: "track-more",
    view: 24.,
    body: r#"<g fill="currentColor"><circle cx="5" cy="12" r="1.75"/><circle cx="12" cy="12" r="1.75"/><circle cx="19" cy="12" r="1.75"/></g>"#,
};

pub(super) fn more(i: usize, l: Layout, t: &Strings) -> El {
    more_button(i, l, t.more)
}

pub(super) fn more_button(i: usize, l: Layout, label: &'static str) -> El {
    el().size(48., 48.)
        .radius(24.)
        .center()
        .key(format!("more-{i}"))
        .role("button")
        .focusable(true)
        .press_on_return()
        .label(label)
        .help(label)
        .hover_fill(l.primary.alpha(0.07))
        .press_fill(l.accent.alpha(0.15))
        .on_press(move |s: &mut State, tx: &mut Tx| s.show(Route::Track(i), tx))
        .child(rune::icon(&MORE, 22.).color(l.secondary))
}

fn content(
    s: &State,
    r: Route,
    cx: &rune::Cx<State>,
    l: Layout,
    t: &'static Strings,
    width: f32,
) -> El {
    use Route::*;
    match r {
        Design => {
            let (preview, controls) = design::editor(s, l, t, width, 224.);
            col().w_full().gap(12.).child(preview).child(controls)
        }
        Fonts(target) => fonts::page(s, target, l, t),
        Theme => theme::page(s, cx, l, t, width),
        Motion => motion::editor(s, l, t, cx),
        Services => services::page(s, l, t),
        Account(service) => services::accounts::page(s, service, l, t, width),
        YouTube => services::videos::page(s, l, t, width, None),
        ArtistInfo(name) => library::artist_info(s, name, l, t),
        #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
        OpenMusic => music::picker(s, l, t, width),
        LocalTracks => collections::browser(s, r, l, t, width),
        #[cfg(any(
            target_os = "ios",
            target_os = "android",
            target_env = "ohos",
            feature = "capture"
        ))]
        ImportMusic => imports::page(s, l, t, width),
        Browse => {
            let mut destinations = vec![Folders, Facets(0), Facets(1), Facets(2)];
            if girabrani_library::local_count() > 0 {
                destinations.push(Facets(4));
            }
            destinations.extend([Stats, Duplicates, Tags(None)]);
            routes(l, t, &destinations)
        }
        Folders | Facets(_) | Group(..) | Release(_) | Ratings | Marks | TrackMarks(_)
        | Duplicates => collections::browser(s, r, l, t, width),
        Stats => listener::page(s, l, t, width),
        Listener => listener::editor(s, l, t, width),
        Card => listener::card_page(s, l, t, width, listener::CardHost::Inline).1,
        Lists | List(_) | Editor(_) | ListRule | Delete(_) | Add(_) | AddSelection => {
            collections::playlists(s, r, l, t, width).key(format!("playlist-{r:?}"))
        }
        Track(i) => desktop::track_actions(s, i, l, t, width),
        Eq => tools::equalizer(s, l, t, width, cx.window_height() - 120.),
        Format(i) => format::page(s, i, l, t, width),
        SelectTracks => collections::track_selection(s, l, t),
        Tags(index) => collections::tags(s, index, l, t),
        ReviewTags => collections::review_tags(s, l, t),
        Artwork(index) => covers::grid(s, index, l, t, width),
        #[cfg(target_os = "android")]
        About => {
            let body = tools::content(s, r, l, t, width);
            let Some(gpu) = cx.gpu_adapter_info() else {
                return body;
            };
            body.child(note(&format!("{} · {:?}", gpu.name, gpu.backend), l))
        }
        _ => tools::content(s, r, l, t, width),
    }
}

/// A page inside the Settings column of a window. The sidebar and the player stay in place.
pub(super) fn in_settings(
    s: &State,
    r: Route,
    cx: &rune::Cx<State>,
    l: Layout,
    t: &'static Strings,
    width: f32,
    viewport: impl FnOnce(El) -> El,
) -> El {
    let nested = s.pages.in_settings > 1 || !is_destination(r);
    let back = nested.then(|| page_back(l, t));
    let header = row()
        .w_full()
        .min_h(48.)
        .gap(8.)
        .center_y()
        .children(back)
        .child(l.settings_title(r.title(t)).grow(1.).min_w(0.))
        .children(collections::confirmation(s, r, l, t));
    let body = content(s, r, cx, l, t, width);
    col()
        .key(format!("settings-page-{r:?}"))
        .w(width)
        .h_full()
        .gap(8.)
        .child(header)
        .child(viewport(
            col()
                .key("page-body")
                .w_full()
                .grow(1.)
                .min_h(0.)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .scroll_edge_fade(12.)
                .pb(24.)
                .child(body),
        ))
}

fn page_back(l: Layout, t: &Strings) -> El {
    l.back_button(t)
        .key("page-back")
        .press_on_return()
        .on_press(State::leave)
}

// Keep the wash behind an entering sheet until Rune has actually presented
// the whole opaque page. A clock delay can finish early on a busy device.
fn watch_coverage(page: El, size: [f32; 2]) -> El {
    page.on_drawn_layout_tx(move |s: &mut State, _, tx| {
        if s.pages.opaque {
            tx.live_only();
            return;
        }
        tx.read_presented("secondary-page", move |s: &mut State, frame, tx| {
            if let Some(([0., 0., width, height], 1.)) = frame
                && width >= size[0]
                && height >= size[1]
                && s.pages.current().is_some()
            {
                s.pages.opaque = true;
            } else {
                tx.live_only();
            }
        });
    })
    .on_unmount(|s: &mut State, _| s.pages.opaque = false)
}

pub(super) fn page(
    s: &State,
    r: Route,
    cx: &rune::Cx<State>,
    l: Layout,
    t: &'static Strings,
    width: f32,
    dock: Option<(super::navigation::DockLayout, f32)>,
) -> El {
    use Route::*;
    let [top, right, bottom, left] = crate::safe_area(cx);
    #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
    if r == OpenMusic
        && !s.music_deferred
        && s.catalog.tracks().is_empty()
        && s.pages.music.is_pristine()
    {
        let back = page_back(l, t);
        return super::welcome::music::screen(s, cx, l, t, None)
            .absolute(0., 0.)
            .key("secondary-page")
            .modal_tx(false, State::leave)
            .children(super::welcome::skip_music(s, cx, l, t))
            .child(back.absolute(left + 16., top + 8.));
    }
    let available = cx.window_width() - left - right;
    let split_editor = r == Design
        && dock.is_none()
        && available >= 900. * l.scale.max(1.)
        && cx.window_height() - top - bottom >= 540.;
    let width = if split_editor {
        available.min(1100. * l.scale.max(1.))
    } else {
        width
    };
    let margin = ((available - width) / 2.).max(0.);
    let cover = r.cover(s);
    let video_banner = r == YouTube && s.pages.videos.collection();
    let full_bleed = cover.is_some() || video_banner;
    let inner = if full_bleed { width } else { width - 36. };
    let preview = r == Card && l.style == crate::Style::Liquid;
    let mut side = None;
    let (l, body) = if split_editor {
        let size = (inner * 0.395)
            .min(cx.window_height() - top - bottom - 124.)
            .floor();
        let (artwork, controls) = design::editor(s, l, t, inner - size - 40., size);
        side = Some(
            col()
                .w(size)
                .h_full()
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(artwork),
        );
        (l, controls)
    } else if preview {
        // Leave room for the toolbar, safe areas and scroll padding.
        let height = (cx.window_height() - top - bottom - 6. - 64. - 32.).max(0.);
        listener::card_page(s, l, t, inner, listener::CardHost::Page { height })
    } else if video_banner {
        (l, services::videos::page(s, l, t, width, Some(top)))
    } else {
        (l, content(s, r, cx, l, t, inner))
    };
    let part = col().key(format!("content-{r:?}")).w_full().child(body);
    let body = super::look::swapping(part, s.pages.swapped);
    let below = s.pages.current() != Some(r);
    let mut scroll = col()
        .key(if below { panel::BELOW } else { "page-body" })
        .grow(1.)
        .min_h(0.)
        .w_full()
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .px(if full_bleed { 0. } else { 18. })
        .pb(32.)
        .gap(12.);
    let mut inset = 0.;
    let playlist = matches!(r, List(_));
    let tags = matches!(r, Tags(_) | ReviewTags);
    let mut page_bottom = bottom;
    if let Some((dock, reserved)) = dock {
        if dock.edge_to_edge() || !playlist && !tags && dock.overlays_content() && !dock.stacked {
            let (edge, full) = dock.scroll_insets(bottom, reserved + dock.folded_space());
            page_bottom = edge;
            scroll = dock.scroll_under_dock(scroll, full).pb(full + 16.);
        } else {
            inset = reserved + 8.;
            if !playlist && !tags && cover.is_none() && dock.shrinks() {
                scroll = scroll.pb(32. + dock.folded_space());
            }
        }
        if !playlist && !tags && cover.is_none() {
            scroll = dock.watch_scroll(scroll);
        }
    }
    inset = inset.max(cx.keyboard_inset() - page_bottom);
    if tags && !dock.is_some_and(|(dock, _)| dock.edge_to_edge()) {
        scroll = scroll.scroll_edge_fade(16.);
    }
    let scroll_title =
        !video_banner && !preview && cx.window_height() - top - bottom - inset < 300. * l.scale;
    let scroll = if let Some(id) = cover {
        let release = match r {
            Release(i) => Some(i),
            _ => None,
        };
        let mut height = cx.window_height();
        if playlist {
            height -= page_bottom + inset;
        }
        scroll.gap(0.).child(
            l.group_banner(
                (id, release),
                s.settings.artwork,
                [width, height, top],
                playlist,
                if playlist || release.is_some() {
                    motion::banner(s, cx)
                } else {
                    None
                },
                playlist && crate::navigation::cache_backdrop(cx),
            )
            .key("collection-banner"),
        )
    } else if scroll_title {
        scroll.child(
            super::navigation::section(r.title(t), l)
                .key("scroll-title")
                .px(0.),
        )
    } else {
        scroll
    };
    let intro = r
        .intro(t)
        .filter(|_| !scroll_title && l.style == crate::Style::Liquid);
    let title = if scroll_title { "" } else { r.title(t) };
    let scroll = scroll.children(intro.map(|about| l.section_intro(about)));
    // Only a first-level album has the originating collection mounted behind it.
    let reveal = matches!(r, Release(_))
        && dock.is_some()
        && s.pages.stack.len() == 1
        && !s.settings.open
        && !cx.is_reduced_motion();
    let modal = |page: El| {
        let page = if cfg!(any(target_os = "android", test)) {
            watch_coverage(page, [cx.window_width(), cx.window_height()])
        } else {
            page
        };
        page.key("secondary-page")
            .modal_tx(false, State::leave)
            .on_back_gesture(move |s: &mut State, event, tx| {
                if event == rune::BackGestureEvent::Committed {
                    s.leave(tx);
                } else if reveal {
                    album_back::handle(s, event, width, tx);
                }
                true
            })
    };
    let mut page = l
        .page_content(col(), true, cx.is_reduced_motion())
        .absolute(0., 0.)
        .w_full()
        .h_full()
        .pt(if full_bleed { 0. } else { top + 6. })
        .pb(page_bottom + inset)
        .pl(left + margin)
        .pr(right + margin);
    page = if r == Queue && s.player.has_session {
        page.gradient(l.background, l.queue_base())
    } else if r.shows_dock() || r.wears_song(s, l).is_some() || r == Motion {
        page.fill(l.background)
    } else {
        page.fill(rune::Color::srgb(l.tokens().background))
    };
    if preview {
        page = listener::card_background(page, l);
    }
    if below {
        page = page.key("under-panel").inert();
    } else if !reveal {
        page = modal(page);
    }
    let floating_back = || {
        l.album_back(t)
            .key(if below {
                "under-panel-back"
            } else {
                "page-back"
            })
            .press_on_return()
            .absolute(left + margin + 8., top + 4.)
            .on_press(State::leave)
    };
    if video_banner {
        return l
            .shade_status_bar(page.child(scroll.child(body)), top)
            .child(floating_back());
    }
    if cover.is_some() {
        let mut viewport = cx.window_height();
        if playlist {
            viewport -= page_bottom + inset;
        }
        let threshold = l.banner_threshold(width, viewport, playlist);
        let scroll = library::watch_banner(scroll, true, threshold);
        page = l.shade_status_bar(page.child(scroll.child(body.px(20.))), top);
        if !s.pages.album_scrolled && matches!(r, Release(_) | List(_)) {
            page = page.child(design::button(l, t).pin(
                None,
                Some(top + 4.),
                Some(right + margin + 8.),
                None,
            ));
        }
        if s.pages.album_scrolled {
            let header = match r {
                Release(i) => {
                    let key = library::album_key(i);
                    let mut ids: Vec<_> = s
                        .library_ids()
                        .filter(|&id| library::album_key(id) == key)
                        .collect();
                    library::sort_album(&mut ids);
                    Some((key.title, ids.into()))
                }
                List(i) => {
                    let list = &s.pages.lists[i];
                    Some((list.name.as_str(), s.playlist_detail(list).ids))
                }
                _ => None,
            };
            if let Some((title, tracks)) = header {
                page = page.child(
                    library::compact_header(s, l, t, title, tracks, width)
                        .absolute(left + margin, top),
                );
            }
        }
        page = page.child(floating_back());
        // Keep the dock inside the modal hit area but outside the moving album.
        if reveal {
            if let Some(origin) = &s.pages.album_origin {
                let banner = if s.settings.artwork == crate::settings::ArtworkStyle::Square {
                    let side = (width * 0.72).min(248.) / l.scale.max(1.);
                    [left + margin + (width - side) / 2., top + 52., side, side]
                } else {
                    [
                        left + margin,
                        0.,
                        width,
                        l.banner_height(width, cx.window_height(), top, false),
                    ]
                };
                page = origin.transition(page, banner, s.pages.album_back.is_some());
            }
            if let Some(gesture) = &s.pages.album_back {
                page = gesture.bind(page);
            }
            page = modal(el().absolute(0., 0.).w_full().h_full().child(page));
        }
        return page;
    }
    let mut toolbar = l;
    if matches!(r, Editor(_)) && l.style != crate::Style::Liquid && width < 360. {
        toolbar.scale *= 20. / 26.;
    }
    let header = if preview {
        listener::card_header(l, t)
    } else {
        let back = page_back(l, t);
        let back = if below {
            back.key("under-panel-back")
        } else {
            back
        };
        toolbar
            .preferences_header(title, back, true, width)
            .key("page-header")
    };
    page = page.child(
        header.children(collections::confirmation(s, r, l, t).map(|button| {
            if l.style == crate::Style::Liquid {
                button.pin(None, Some(8.), Some(16.), None)
            } else {
                button
            }
        })),
    );
    let content = if let Some(side) = side {
        // Scroll the controls independently so a change is visible even at the bottom of the form.
        row()
            .key("design-columns")
            .w_full()
            .grow(1.)
            .min_h(0.)
            .px(18.)
            .pt(16.)
            .gap(40.)
            .child(side)
            .child(scroll.px(0.).w(0.).min_w(0.).h_full().child(body))
    } else {
        scroll.child(body)
    };
    let page = page.child(content);
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    if r == OpenMusic && !s.pages.music.files.is_empty() {
        return page.child(music::footer(s, l, t, width));
    }
    page
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{album_runtime, tap};
    use girabrani_platform::Status;

    #[test]
    fn update_button_keeps_its_label_readable_on_hover_and_press() {
        for dark in [true, false] {
            let mut rt = album_runtime(1360., 820., 1.);
            rt.update(move |s, tx| {
                s.style = crate::Style::Liquid;
                s.settings.dark = Some(dark);
                s.show(Route::About, tx);
            });
            rt.frame(0.016);
            let (x, y) = rt.find("check-updates").unwrap();
            let mut previous = None;
            for state in ["rest", "hover", "press"] {
                match state {
                    "hover" => rt.pointer_move(x, y),
                    "press" => rt.pointer_down(x, y),
                    _ => {}
                }
                rt.frame(0.016);
                rt.frame(0.5);
                let elements = rt.elements();
                let part = |key| {
                    elements
                        .iter()
                        .find(|e| e.path.contains("check-updates") && e.key.as_deref() == Some(key))
                        .unwrap()
                };
                let fill = part("check-updates").effective_fill.unwrap();
                let ink = part("action-label").text_color.unwrap();
                assert_eq!(part("action-icon").text_color, Some(ink));
                let a = fill.luminance() + 0.05;
                let b = ink.luminance() + 0.05;
                assert!(
                    fill.a >= 0.99 && a.max(b) / a.min(b) >= 4.5,
                    "{state}: {fill:?} {ink:?}"
                );
                assert_ne!(previous, Some(fill), "{state}");
                previous = Some(fill);
            }
        }
    }

    #[test]
    fn liquid_about_and_profile_actions_line_up_with_their_content() {
        for (width, height) in [
            (320., 640.),
            (390., 844.),
            (844., 390.),
            (1100., 540.),
            (1360., 820.),
        ] {
            let mut rt = album_runtime(width, height, 1.);
            rt.update(|s, tx| {
                s.style = crate::Style::Liquid;
                s.show(Route::About, tx);
            });
            rt.frame(0.016);
            let [left, _, column, _] = rt.presented("about-sleeve").unwrap().0;
            let [x, _, w, h] = rt.presented("check-updates").unwrap().0;
            assert_eq!((x, w), (left, column));
            assert!(h >= 52.);

            rt.update(|s, tx| s.show(Route::Listener, tx));
            rt.frame(0.016);
            let [left, _, column, _] = rt.presented("listener-name-field").unwrap().0;
            let [x, _, w, _] = rt.presented("choose-photo").unwrap().0;
            assert_eq!((x, w), (left, column));

            rt.update(|s, tx| s.show(Route::Card, tx));
            rt.frame(0.016);
            let [left, top, side, tall] = rt.presented("share-card").unwrap().0;
            let [x, y, w, h] = rt.presented("card-save").unwrap().0;
            let [copy_x, copy_y, copy_w, copy_h] = rt.presented("card-copy").unwrap().0;
            assert_eq!((x, w), (copy_x, copy_w));
            assert!(y + h <= copy_y && copy_y + copy_h <= height);
            assert!(top + tall <= height);
            if width < 600. {
                assert_eq!((x, w), (left, side));
                assert!(top + tall <= y);
            } else {
                assert!(x >= left + side);
            }
            if width >= 1080. {
                let [_, close_y, _, close_h] = rt.presented("page-back").unwrap().0;
                assert!((close_y - top).abs() < 1. && close_y + close_h <= y);
            }
            rt.update(|_, tx| tx.focus("page-back", true));
            rt.frame(0.016);
            rt.key(rune::KeyEvent {
                key: rune::Key::Enter,
                mods: rune::Mods::default(),
            });
            rt.frame(0.016);
            assert_ne!(rt.state.pages.current(), Some(Route::Card));
        }
    }

    #[test]
    fn full_page_only_covers_its_parent_after_the_entrance() {
        let mut rt = album_runtime(412., 914., 1.);
        rt.set_system_reduced_motion(false);
        rt.frame(1. / 120.);
        rt.update(|s, tx| {
            tx.animated();
            s.show(Route::Lists, tx);
        });
        rt.frame(1. / 120.);
        assert!(!rt.state.pages.opaque);
        for _ in 0..36 {
            rt.frame(1. / 120.);
            if rt.state.pages.opaque {
                assert_eq!(
                    rt.presented("secondary-page"),
                    Some(([0., 0., 412., 914.], 1.))
                );
            }
        }
        assert!(rt.state.pages.opaque);
        rt.update(State::leave);
        rt.frame(1. / 120.);
        assert!(!rt.state.pages.opaque);
    }

    #[test]
    fn liquid_page_actions_fill_the_column_without_squeezing_inline_search() {
        for width in [390., 1360.] {
            let mut rt = album_runtime(width, 844., 1.);
            rt.update(|s, tx| {
                s.style = crate::Style::Liquid;
                s.show(Route::Motion, tx);
            });
            rt.frame(0.016);
            let [left, _, column, _] = rt.presented("content-Motion").unwrap().0;
            let [x, _, w, h] = rt.presented("choose-video").unwrap().0;
            assert_eq!((x, w), (left, column));
            assert!(h >= 48.);

            rt.update(|s, tx| s.show(Route::Lists, tx));
            rt.frame(0.016);
            let [left, _, column, _] = rt.presented("playlist-Lists").unwrap().0;
            let [x, _, w, _] = rt.presented("create-list").unwrap().0;
            assert_eq!((x, w), (left, column));

            rt.update(|s, tx| s.show(Route::Online(Some(1)), tx));
            rt.frame(0.016);
            let [x, _, w, _] = rt.presented("art-query").unwrap().0;
            let [submit, _, _, _] = rt.presented("search-art").unwrap().0;
            assert!(w >= 120. && x + w <= submit);
        }
    }

    #[test]
    fn a_panel_floats_over_the_page_it_was_opened_from() {
        for style in [
            crate::Style::Liquid,
            crate::Style::Material,
            crate::Style::Miuix,
        ] {
            let mut rt = album_runtime(1440., 620., 1.);
            rt.update(move |s, tx| {
                s.style = style;
                s.play_counts.fill(3);
                s.show(Route::Stats, tx);
            });
            rt.frame(0.016);
            rt.update(|_, tx| tx.scroll_to_instant("page-body", 0., 90.));
            rt.frame(0.016);
            rt.update(|s, tx| s.show(Route::Track(2), tx));
            for _ in 0..3 {
                rt.frame(0.016);
            }
            assert!(rt.find("desktop-tool").is_some());
            assert_eq!(rt.scroll_offset_f64(panel::BELOW).unwrap().1, 90.);
            tap(&mut rt, "page-back");
            rt.frame(0.016);
            assert_eq!(rt.state.pages.current(), Some(Route::Stats));
            assert_eq!(rt.scroll_offset_f64("page-body").unwrap().1, 90.);
        }
    }

    #[test]
    fn nested_service_panels_keep_the_underlying_scroll_position() {
        for width in [390., 1440.] {
            let mut rt = album_runtime(width, 620., 1.);
            rt.update(|s, tx| {
                s.play_counts.fill(3);
                s.show(Route::Stats, tx);
            });
            rt.frame(0.016);
            rt.update(|_, tx| tx.scroll_to_instant("page-body", 0., 90.));
            rt.frame(0.016);
            rt.update(|s, tx| s.show(Route::Services, tx));
            rt.frame(0.016);
            tap(&mut rt, "account-Tidal");
            rt.frame(0.016);
            assert!(rt.find("account-token").is_some());
            assert_eq!(rt.scroll_offset_f64(panel::BELOW).unwrap().1, 90.);
            tap(&mut rt, "page-back");
            tap(&mut rt, "page-back");
            rt.frame(0.016);
            assert_eq!(rt.state.pages.current(), Some(Route::Stats));
            assert_eq!(rt.scroll_offset_f64("page-body").unwrap().1, 90.);
        }
    }

    #[test]
    fn playlist_folders_preserve_indices_and_edit_in_place() {
        for width in [412., 1360.] {
            let mut rt = album_runtime(width, 892., 1.);
            rt.update(|s, tx| {
                s.style = crate::Style::Liquid;
                for (id, name) in ["Uno", "Due", "Tre"].into_iter().enumerate() {
                    s.pages.lists.push(Playlist {
                        name: name.into(),
                        tracks: vec![id],
                        ..Default::default()
                    });
                }
                s.pages.list_folders.insert("Due".into(), "Viaggio".into());
                s.pages.list_folders.insert("Tre".into(), "Viaggio".into());
                s.show(Route::Lists, tx);
            });
            rt.frame(0.016);
            assert!(rt.find("playlist-1").is_none());
            tap(&mut rt, "playlist-list-view");
            assert_eq!(rt.state.settings.playlist_grid, Some(false));
            rt.frame(0.016);
            tap(&mut rt, "playlist-folder-1");
            rt.frame(0.016);
            assert!(rt.find("playlist-0").is_none());
            assert!(rt.find("playlist-2").is_some());
            tap(&mut rt, "playlist-1");
            assert_eq!(rt.state.pages.current(), Some(Route::List(1)));
            rt.update(|s, tx| s.show(Route::Editor(Some(1)), tx));
            assert_eq!(rt.state.pages.folder_name.text, "Viaggio");
            rt.update(|s, _| s.pages.name = TextEdit::new("Sera"));
            rt.frame(0.016);
            tap(&mut rt, "save-list");
            assert_eq!(rt.state.pages.lists[1].tracks, [1]);
            assert!(!rt.state.pages.list_folders.contains_key("Due"));
            assert_eq!(rt.state.pages.list_folders["Sera"], "Viaggio");
            rt.update(State::leave);
            rt.update(|s, tx| s.show(Route::Editor(None), tx));
            assert_eq!(rt.state.pages.folder_name.text, "Viaggio");
            rt.update(State::leave);
            rt.update(State::leave);
            assert_eq!(rt.state.pages.current(), Some(Route::Lists));
            assert!(rt.state.pages.open_folder.is_none());
        }
    }

    #[test]
    fn playlist_grid_keeps_the_last_cover_aligned_and_switches_to_rows_for_large_text() {
        use crate::Style;

        for (style, width, scale, grid) in [
            (Style::Liquid, 412., 1., true),
            (Style::Material, 412., 1., true),
            (Style::Liquid, 1360., 1., true),
            (Style::Liquid, 320., 1., false),
            (Style::Liquid, 390., 2., false),
            (Style::Material, 412., 1.6, false),
            (Style::Miuix, 412., 1., false),
        ] {
            let mut rt = album_runtime(width, 892., scale);
            rt.update(move |s, tx| {
                s.style = style;
                s.pages.lists = (0..5)
                    .map(|i| Playlist {
                        name: format!("Mix {i}"),
                        tracks: vec![i],
                        ..Default::default()
                    })
                    .collect();
                s.show(Route::Lists, tx);
            });
            rt.frame(0.016);
            let rect = |key: &str| rt.presented(key).unwrap().0;
            let [left, _, column, _] = rect("playlist-Lists");
            let [x, y, w, h] = rect("playlist-0");
            let [next_x, next_y, ..] = rect("playlist-1");
            assert!(if grid {
                next_x >= x + w && next_y == y
            } else {
                next_x == x && next_y >= y + h
            });
            let [last_x, _, last_w, _] = rect("playlist-4");
            assert!(
                (w - last_w).abs() <= 1.,
                "{style:?} {width} {scale}: {w} != {last_w} in {column}, {last_x}"
            );
            assert!(last_x >= left - 1. && last_x + last_w <= left + column + 1.);
            rt.update(|_, tx| tx.scroll_center_in("page-body", "playlist-4"));
            rt.frame(0.016);
            tap(&mut rt, "playlist-4");
            assert_eq!(rt.state.pages.current(), Some(Route::List(4)));
        }
    }

    #[test]
    fn playlist_keeps_library_scroll_and_refreshes_the_order_behind_a_visible_row() {
        let mut rt = album_runtime(390., 720., 1.);
        rt.update(|s, _| {
            s.style = crate::Style::Liquid;
            s.tab = crate::Tab::Library;
            s.query = TextEdit::default();
            s.settings.pause_on_select = true;
            s.settings.track_action = 0;
            s.output = Some(crate::Output::new(std::sync::Arc::new(|_, _, _| {})));
            s.pages.lists.push(Playlist {
                name: "Mix".into(),
                tracks: (0..8).collect(),
                ..Default::default()
            });
        });
        rt.frame(0.016);
        rt.update(|_, tx| {
            tx.scroll_to_instant("viewport", 0., 80.);
            tx.scroll_to_instant("library-covers", 48., 0.);
        });
        rt.frame(0.016);
        let vertical = rt.scroll_offset_f64("viewport").unwrap().1;
        let shelf = rt.scroll_offset_f64("library-covers").unwrap().0;
        assert!(vertical > 0. && shelf > 0.);
        rt.update(|s, tx| s.show(Route::List(0), tx));
        rt.frame(0.016);
        rt.frame(0.016);
        assert!(rt.state.pages.opaque);
        rt.update(|s, tx| {
            s.pages.lists[0].tracks.swap(6, 7);
            s.pages.lists[0].name = "Mix 2".into();
            tx.scroll_center_in("page-body", "detail-0");
        });
        rt.frame(0.016);
        rt.frame(0.016);
        tap(&mut rt, "detail-0");
        assert_eq!(rt.state.queue, [0, 1, 2, 3, 4, 5, 7, 6]);
        tap(&mut rt, "page-back");
        rt.frame(0.016);
        assert!(
            rt.elements().iter().any(|e| {
                e.path.contains("library-list-0") && e.text.as_deref() == Some("Mix 2")
            })
        );
        assert_eq!(rt.scroll_offset_f64("viewport").unwrap().1, vertical);
        assert_eq!(rt.scroll_offset_f64("library-covers").unwrap().0, shelf);
    }

    #[test]
    fn liquid_playlist_and_queue_keep_the_playback_position_after_wrap() {
        let mut rt = album_runtime(1080., 540., 1.);
        crate::desktop::simulate_titlebar(&mut rt);
        rt.update(|s, tx| {
            s.style = crate::Style::Liquid;
            s.settings.current_first = true;
            s.settings.language = 1;
            s.output = Some(crate::Output::new(std::sync::Arc::new(|_, _, _| {})));
            s.pages.lists.push(Playlist {
                name: "Sera".into(),
                tracks: vec![4, 1, 6, 3],
                ..Default::default()
            });
            s.sync_playback(1, Status::Paused, 8500);
            s.show(Route::List(0), tx);
        });
        rt.frame(0.016);
        let [_, y, _, height] = rt.presented("detail-3").unwrap().0;
        assert!(y + height <= rt.presented("dock").unwrap().0[1]);
        tap(&mut rt, "detail-1");
        assert_eq!(rt.state.queue, [4, 1, 6, 3]);
        assert_eq!(rt.state.player.queue_playlist.as_deref(), Some("Sera"));
        assert!(rt.elements().iter().any(|e| {
            e.path.contains("desktop-queue-origin") && e.text.as_deref() == Some("2 di 4")
        }));
        // Short queues omit printed row numbers. Their accessible positions
        // still follow the playlist even as the visible order wraps around.
        let tree = rt.accessibility_tree();
        let mut previous_y = f32::NEG_INFINITY;
        for (track, number) in [(6, 3), (3, 4), (4, 1)] {
            let key = format!("desktop-item-{track}");
            let (_, row) = tree
                .nodes
                .iter()
                .find(|(_, node)| node.author_id() == Some(key.as_str()))
                .unwrap_or_else(|| panic!("missing queue row {key}"));
            assert_eq!(row.position_in_set(), Some(number - 1), "{key}");
            let (_, y) = rt.find(&format!("desktop-track-{track}")).unwrap();
            assert!(y > previous_y, "{key} out of order");
            previous_y = y;
        }
        rt.update(|s, _| s.pages.lists[0].tracks = vec![6]);
        rt.frame(0.016);
        tap(&mut rt, "play-album");
        assert_eq!(rt.state.queue, [6]);
        assert!(rt.find("desktop-queue-empty").is_some());
        assert!(rt.find("desktop-current").is_some());
    }

    #[test]
    fn liquid_playlist_actions_clear_the_toolbar_and_dock() {
        for (width, height) in [(320., 640.), (390., 844.), (640., 320.), (844., 390.)] {
            let mut rt = album_runtime(width, height, 1.);
            rt.update(|s, tx| {
                s.sync_playback(1, girabrani_platform::Status::Paused, 8500);
                s.pages.lists.push(Playlist {
                    name: "Sera".into(),
                    tracks: (0..8).collect(),
                    rule: None,
                });
                s.show(Route::List(0), tx);
            });
            rt.frame(0.016);
            let rect = |key| rt.presented(key).unwrap().0;
            let [_, top, _, back] = rect("page-back");
            assert!(rect("playlist-heading")[1] >= top + back, "{width}");
            let [_, y, _, h] = rect("playlist-playback");
            assert!(y + h <= rect("mini-drag")[1], "{width}");
            rt.update(|_, tx| tx.scroll_to_instant("page-body", 0., 3000.));
            rt.frame(0.016);
            rt.frame(0.016);
            assert!(rt.find("delete-list").unwrap().1 + 50. < rt.find("play").unwrap().1);
        }
    }

    #[test]
    fn playlist_end_scrolls_clear_of_transport() {
        for style in [
            crate::Style::Liquid,
            crate::Style::Material,
            crate::Style::Miuix,
        ] {
            for scale in [1., 2.] {
                let mut rt = album_runtime(390., 780., scale);
                rt.update(move |s, tx| {
                    s.style = style;
                    s.output = Some(crate::Output::new(std::sync::Arc::new(|_, _, _| {})));
                    s.settings.pause_on_select = true;
                    s.pages.lists.push(Playlist {
                        name: "Luna".into(),
                        tracks: (0..8).collect(),
                        rule: None,
                    });
                    s.show(Route::List(0), tx);
                });
                rt.frame(0.016);
                let play = rt.find("play").unwrap().1;
                rt.wheel(180., 320., -3000.);
                rt.frame(0.016);
                assert!(rt.scroll_offset_f64("page-body").unwrap().1 > 0.);
                rt.frame(0.016);
                assert!(rt.find("collection-transport").is_some());
                assert!(rt.find("delete-list").unwrap().1 + 50. < play);
                assert_eq!(rt.find("play").unwrap().1, play);
                tap(&mut rt, "detail-7");
                assert_eq!(rt.state.selected, 7);
            }
        }
    }

    #[test]
    fn save_upcoming_captures_order_while_playback_advances() {
        for style in [
            crate::Style::Liquid,
            crate::Style::Material,
            crate::Style::Miuix,
        ] {
            let mut rt = album_runtime(390., 920., 1.);
            rt.update(move |s, tx| {
                s.style = style;
                s.queue = vec![4, 1, 3, 0];
                s.settings.current_first = true;
                s.show(Route::Queue, tx);
            });
            rt.frame(0.016);
            tap(&mut rt, "save-upcoming");
            assert_eq!(rt.state.pages.draft.tracks, [3, 0]);
            rt.update(|s, _| {
                s.pages.name = TextEdit::new(" Sera ");
                s.sync_playback(3, Status::Paused, 1234);
            });
            rt.frame(0.016);
            tap(&mut rt, "save-list");
            assert_eq!(rt.state.pages.current(), Some(Route::Queue));
            assert_eq!(rt.state.pages.lists[0].tracks, [3, 0]);
            assert_eq!(rt.state.queue, [4, 1, 3, 0]);
            assert_eq!(rt.state.player.elapsed(), 1234);
            tap(&mut rt, "save-upcoming");
            rt.update(|s, _| s.pages.name = TextEdit::new("sera"));
            rt.frame(0.016);
            assert!(rt.find("duplicate-name").is_some());
            tap(&mut rt, "save-list");
            assert_eq!(rt.state.pages.lists.len(), 1);
            tap(&mut rt, "page-back");
            rt.update(|s, _| s.sync_playback(0, Status::Paused, 0));
            rt.frame(0.016);
            tap(&mut rt, "save-upcoming");
            assert_eq!(rt.state.pages.current(), Some(Route::Queue));
        }
    }

    #[test]
    fn collection_selection_moves_tracks_in_display_order_and_preserves_the_paused_song() {
        for style in [
            crate::Style::Liquid,
            crate::Style::Material,
            crate::Style::Miuix,
        ] {
            let mut rt = album_runtime(430., 1150., 1.);
            rt.update(move |s, tx| {
                s.style = style;
                s.sync_playback(1, Status::Paused, 4250);
                s.queue = vec![3, 1, 5, 6];
                s.pages.lists.push(Playlist {
                    name: "Sera".into(),
                    tracks: vec![1, 6, 4, 2],
                    rule: None,
                });
                s.pages.lists.push(Playlist {
                    name: "Luna".into(),
                    tracks: vec![4, 7],
                    rule: None,
                });
                s.show(Route::List(0), tx);
            });
            rt.frame(0.016);
            tap(&mut rt, "select-tracks");
            tap(&mut rt, "choose-track-4");
            tap(&mut rt, "selection-next");
            assert_eq!(rt.state.queue, [3, 1, 6, 2, 5]);
            assert_eq!(rt.state.pages.current(), Some(Route::List(0)));
            rt.update(|s, _| {
                s.settings.queue_start = 1;
                s.settings.replace_add = true;
                s.enqueue(&[7]);
                s.shuffle_queue();
            });
            rt.frame(0.016);
            tap(&mut rt, "select-tracks");
            tap(&mut rt, "selection-toggle");
            tap(&mut rt, "choose-track-2");
            tap(&mut rt, "choose-track-4");
            tap(&mut rt, "selection-add");
            assert_eq!(rt.state.additions, [4, 2]);
            assert!(rt.state.queue.ends_with(&[4, 2]));
            rt.state.restore_queue();
            assert_eq!(rt.state.queue, [3, 1, 6, 2, 5, 4]);
            assert_eq!(rt.state.selected, 1);
            assert_eq!(rt.state.player.elapsed(), 4250);
            assert_eq!(rt.state.status, Status::Paused);
            tap(&mut rt, "select-tracks");
            tap(&mut rt, "choose-track-6");
            tap(&mut rt, "selection-playlist");
            tap(&mut rt, "playlist-1");
            tap(&mut rt, "playlist-1");
            assert_eq!(rt.state.pages.lists[1].tracks, [4, 7, 1, 2]);
            tap(&mut rt, "create-list");
            assert_eq!(rt.state.pages.draft.tracks, [1, 4, 2]);
            tap(&mut rt, "raise-2");
            assert_eq!(rt.state.pages.draft.tracks, [1, 2, 4]);
            tap(&mut rt, "lower-1");
            assert_eq!(rt.state.pages.draft.tracks, [2, 1, 4]);
        }
    }

    #[test]
    fn queue_drag_previews_before_release_and_swipe_requires_a_tap() {
        use crate::tests::touch_edge;
        use rune::TouchPhase::{Cancelled, Ended, Moved, Started};
        for (width, style) in [
            (320., crate::Style::Liquid),
            (390., crate::Style::Material),
            (1280., crate::Style::Miuix),
        ] {
            let mut rt = album_runtime(width, 820., 1.);
            rt.update(move |s, tx| {
                s.style = style;
                s.replace_queue(vec![3, 1, 5, 0, 2]);
                s.show(Route::Queue, tx);
            });
            rt.frame(0.016);
            touch_edge(&mut rt, "queue-grip-1", 0.);
            assert!(rt.find("drop-1").is_none());
            assert!(rt.find("queue-down").is_some());
            rt.pointer_down(4., 4.);
            rt.pointer_up(4., 4.);
            rt.frame(0.016);
            assert!(rt.find("queue-menu").is_none());
            for end in [Cancelled, Ended] {
                let (x, y) = rt.find("queue-grip-3").unwrap();
                let target = rt.find("queue-grip-5").unwrap().1;
                assert!(target < 820.);
                rt.touch(1, Started, x, y, 0.);
                for step in 1..=10 {
                    rt.touch(
                        1,
                        Moved,
                        x,
                        y + (target - y) * step as f32 / 10.,
                        0.02 * step as f64,
                    );
                    rt.frame(0.016);
                }
                assert_eq!(rt.state.queue, [3, 1, 5, 0, 2]);
                // Rows differ in height, so check the order it previews.
                let row = |id| rt.find(&format!("queue-grip-{id}")).unwrap().1;
                assert!(row(5) < row(3) && row(3) < row(0));
                rt.touch(1, end, x, target, 0.25);
                rt.frame(0.016);
                assert!(rt.find("queue-menu").is_none());
            }
            assert_eq!(rt.state.queue, [1, 5, 3, 0, 2]);
            for id in [1, 5] {
                let (x, y) = rt.find(&format!("queue-entry-{id}")).unwrap();
                rt.touch(2, Started, x, y, 1.);
                rt.touch(2, Moved, x - 54., y, 1.1);
                rt.frame(0.016);
                rt.touch(2, Ended, x - 68., y, 1.2);
                rt.frame(0.016);
                assert_eq!(rt.state.pages.current(), Some(Route::Queue));
                assert!(rt.find("drop-1").is_none());
            }
            assert_eq!(rt.state.queue, [1, 5, 3, 0, 2]);
            touch_edge(&mut rt, "drop-5", 0.);
            assert_eq!(rt.state.queue, [1, 3, 0, 2]);
            touch_edge(&mut rt, "queue-entry-1", 0.);
            assert_eq!(rt.state.pages.current(), Some(Route::Track(1)));
        }
    }

    #[test]
    fn queue_menu_dismisses_without_editing_and_sorts_only_upcoming_tracks() {
        use crate::tests::touch_edge;
        for (width, height) in [(320., 640.), (390., 844.), (1280., 820.)] {
            let mut rt = album_runtime(width, height, 1.);
            rt.update(|s, tx| {
                s.replace_queue(vec![3, 1, 5, 0, 2]);
                s.show(Route::Queue, tx);
            });
            rt.frame(0.016);
            touch_edge(&mut rt, "queue-sort", 0.);
            let title = format!("queue-sort-{}", girabrani_library::Sort::Title as usize);
            assert!(rt.find(&title).is_none());
            touch_edge(&mut rt, "queue-sort-by", 0.);
            touch_edge(&mut rt, "queue-sort-back", 0.);
            touch_edge(&mut rt, "clear-upcoming", 0.);
            touch_edge(&mut rt, "cancel-upcoming", 0.);
            assert_eq!(rt.state.queue, [3, 1, 5, 0, 2]);
            touch_edge(&mut rt, "queue-sort", 0.);
            touch_edge(&mut rt, "queue-sort-by", 0.);
            touch_edge(&mut rt, &title, 0.);
            assert_eq!(rt.state.queue, [3, 1, 0, 2, 5]);
            assert!(rt.find("queue-menu").is_none());
        }
    }

    #[test]
    fn queue_sections_keep_the_current_track_and_remove_only_upcoming_ids() {
        for style in [
            crate::Style::Liquid,
            crate::Style::Material,
            crate::Style::Miuix,
        ] {
            let mut rt = album_runtime(390., 1400., 1.);
            rt.update(move |s, tx| {
                s.style = style;
                s.replace_queue(vec![3, 1, 5, 0, 2]);
                s.additions = vec![5, 2];
                s.show(Route::Queue, tx);
            });
            rt.frame(0.016);
            assert!(rt.find("queue-query").is_none());
            assert!(rt.find("queue-reverse").is_none());
            tap(&mut rt, "queue-sort");
            tap(&mut rt, "queue-reverse");
            assert_eq!(rt.state.queue, [3, 1, 2, 0, 5]);
            assert!(rt.find("queue-reverse").is_none());
            tap(&mut rt, "queue-sort");
            tap(&mut rt, "queue-alternate");
            assert_eq!(rt.state.queue[..2], [3, 1]);
            tap(&mut rt, "queue-tools");
            assert!(rt.ime_area().is_some());
            tap(&mut rt, "queue-section-1");
            assert!(rt.find("queue-entry-3").is_some());
            assert!(rt.find("queue-entry-1").is_none());
            tap(&mut rt, "queue-grip-3");
            assert!(rt.find("queue-down").is_none());
            assert!(rt.find("queue-next").is_some());
            rt.pointer_down(4., 4.);
            rt.pointer_up(4., 4.);
            rt.frame(0.016);
            tap(&mut rt, "queue-section-3");
            assert!(rt.find("queue-entry-5").is_some());
            assert!(rt.find("queue-entry-2").is_some());
            assert!(rt.find("queue-entry-0").is_none());
            assert!(rt.find("queue-sort").is_none());
            tap(&mut rt, "queue-section-2");
            tap(&mut rt, "queue-sort");
            tap(&mut rt, "clear-upcoming");
            assert_eq!(rt.state.queue.len(), 5);
            tap(&mut rt, "confirm-upcoming");
            assert_eq!(rt.state.queue, [3, 1]);
            assert!(rt.state.additions.is_empty());
            rt.state.restore_queue();
            assert_eq!(rt.state.queue, [3, 1]);
            tap(&mut rt, "queue-sort");
            tap(&mut rt, "extend-queue");
            assert_eq!(rt.state.queue[..2], [3, 1]);
            assert_eq!(rt.state.queue[2], 6);
            assert_eq!(rt.state.queue.len(), 8);
            tap(&mut rt, "queue-sort");
            assert!(rt.find("extend-queue").is_none());
            assert_eq!(rt.state.selected, 1);
        }
    }

    #[test]
    fn shuffle_restores_the_edited_selection_without_reinstating_removed_tracks() {
        use girabrani_core::Step;
        let mut rt = album_runtime(430., 1100., 1.);
        rt.update(|s, tx| {
            s.queue = vec![3, 1, 5];
            s.show(Route::Queue, tx);
        });
        rt.frame(0.016);
        tap(&mut rt, "queue-grip-3");
        tap(&mut rt, "queue-down");
        assert_eq!(rt.state.step(Step::Next), Some(3));
        tap(&mut rt, "shuffle");
        assert_eq!(rt.state.queue[0], 1);
        tap(&mut rt, "queue-grip-3");
        tap(&mut rt, "drop-3");
        tap(&mut rt, "unshuffle");
        assert_eq!(rt.state.queue, [1, 5]);
        rt.state.insert_next(&[4]);
        assert_eq!(rt.state.step(Step::Next), Some(4));
        assert_eq!(rt.state.step(Step::Previous), None);
        rt.state.repeat = girabrani_core::Repeat::All;
        assert_eq!(rt.state.step(Step::Previous), Some(5));
    }

    #[test]
    fn equalizer_presets_and_catalog_search_survive_navigation() {
        let mut rt = album_runtime(430., 990., 1.);
        rt.update(|s, tx| s.show(Route::Eq, tx));
        rt.frame(0.016);
        tap(&mut rt, "bass");
        rt.update(|_, tx| tx.focus("eq-band-0", true));
        rt.frame(0.016);
        rt.key(rune::KeyEvent {
            key: rune::Key::Down,
            mods: rune::Mods::default(),
        });
        rt.frame(0.016);
        assert_eq!(rt.state.settings.gains[0], 5);
        tap(&mut rt, "eq-catalog");
        let elements = rt.elements();
        let search = elements
            .iter()
            .find(|e| e.key.as_deref() == Some("model"))
            .unwrap();
        assert!(search.label.is_some());
        assert!(!elements.iter().any(|e| {
            e.path.contains("secondary-page/") && e.role == "text" && e.text == search.label
        }));
        tap(&mut rt, "model");
        rt.paste("1custom sa0");
        rt.frame(0.016);
        assert!(rt.find("model-0").is_some());
        rt.paste("3");
        rt.frame(0.016);
        assert!(rt.find("model-0").is_none());
        tap(&mut rt, "model-1");
        assert_eq!(rt.state.pages.current(), Some(Route::Profile(1)));
        tap(&mut rt, "page-back");
        assert_eq!(rt.state.pages.model.text, "1custom sa03");
        tap(&mut rt, "page-back");
        assert_eq!(rt.state.settings.gains[0], 5);
        tap(&mut rt, "eq-catalog");
        tap(&mut rt, "model");
        rt.paste("HYPETHESONICS");
        rt.frame(0.016);
        assert!(rt.find("model-0").is_none());
        assert!(rt.find("model-3").is_some());
    }

    #[test]
    fn artist_pins_stay_distinct_from_legacy_album_artist_pins() {
        let mut rt = album_runtime(390., 868., 1.);
        let album_artist = library::Page::AlbumArtist("Echo Park");
        rt.update(move |s, _| {
            s.query = TextEdit::default();
            s.pages.pinned_collections.push(album_artist);
        });
        rt.frame(0.016);
        tap(&mut rt, "albums");
        tap(&mut rt, "album-list");
        tap(&mut rt, "back");
        tap(&mut rt, "artists");
        tap(&mut rt, "credit-Echo Park");
        tap(&mut rt, "collection-pin");
        let mut restored = State::default();
        restored.restore(&rt.state.snapshot());
        assert!(restored.settings.album_list);
        assert_eq!(
            restored.pages.pinned_collections,
            [album_artist, library::Page::Artist("Echo Park")]
        );
    }

    #[test]
    fn album_artist_scopes_tags_pins_and_playback_and_restores_the_browser() {
        let mut rt = album_runtime(390., 1140., 1.);
        rt.update(|s, tx| {
            s.query = TextEdit::default();
            s.output = Some(crate::Output::new(std::sync::Arc::new(|_, _, _| {})));
            s.show(Route::Browse, tx);
        });
        rt.frame(0.016);
        tap(&mut rt, "page-Facets(0)");
        tap(&mut rt, "group-1");
        let page = library::Page::AlbumArtist("Echo Park");
        assert_eq!(rt.state.collection, page);
        assert!(rt.find("search").is_none());
        tap(&mut rt, "collection-pin");
        let mut restored = State::default();
        restored.restore(&rt.state.snapshot());
        assert_eq!(restored.pages.pinned_collections, [page]);
        tap(&mut rt, "collection-tags");
        assert_eq!(rt.state.pages.selection, [1, 6]);
        tap(&mut rt, "select-all");
        assert!(rt.state.pages.selection.is_empty());
        tap(&mut rt, "select-all");
        assert_eq!(rt.state.pages.selection, [1, 6]);
        assert!(rt.find("tag-0").is_none());
        tap(&mut rt, "page-back");
        tap(&mut rt, "more-1");
        assert_eq!(rt.state.pages.current(), Some(Route::Track(1)));
        tap(&mut rt, "page-back");
        tap(&mut rt, "track-6");
        assert_eq!(rt.state.selected, 6);
        assert_eq!(rt.state.queue, [1, 6]);
        tap(&mut rt, "tab-search");
        tap(&mut rt, "tab-library");
        tap(&mut rt, "back");
        assert_eq!(rt.state.pages.current(), Some(Route::Facets(0)));
        tap(&mut rt, "page-back");
        tap(&mut rt, "page-back");
        tap(&mut rt, "pinned-Echo Park");
        assert_eq!(rt.state.collection, page);
        tap(&mut rt, "collection-pin");
        assert!(rt.state.pages.pinned_collections.is_empty());
        tap(&mut rt, "shuffle-album");
        assert_eq!(rt.state.before_shuffle, Some(vec![1, 6]));
    }

    #[test]
    fn bulk_tags_mount_only_visible_tracks_and_clear_the_keyboard() {
        let mut rt = album_runtime(374., 832., 1.);
        rt.update(|s, tx| {
            s.catalog = crate::Catalog::fixture(1000);
            s.ratings.items.resize(1000, 0);
            s.pages.years.items.resize(1000, String::new());
            s.pages.composers.items.resize(1000, String::new());
            s.show(Route::Tags(None), tx);
            s.pages.year = TextEdit::new("2025");
        });
        rt.frame(0.016);
        assert!(rt.find("tag-0").is_some());
        assert!(rt.find("tag-999").is_none());
        tap(&mut rt, "tag-0");
        assert_eq!(rt.state.pages.selection.len(), 999);
        rt.set_keyboard_inset(340.);
        rt.frame(0.016);
        let elements = rt.elements();
        let body = elements
            .iter()
            .find(|e| e.key.as_deref() == Some("page-body"))
            .unwrap();
        assert!(body.rect[1] + body.rect[3] <= 832. - 340.);
        rt.set_keyboard_inset(0.);
        rt.frame(0.016);
        tap(&mut rt, "apply-tags");
        assert!(rt.find("change-0-year").is_none());
        assert!(rt.find("change-1-year").is_some());
        assert!(rt.find("change-999-year").is_none());
        rt.update(|_, tx| tx.scroll_to_instant("page-body", 0., 200_000.));
        for _ in 0..3 {
            rt.frame(0.016);
        }
        assert!(rt.find("change-999-year").is_some());
    }

    #[test]
    fn bulk_tags_and_covers_change_only_the_selection() {
        let mut rt = album_runtime(430., 1140., 1.);
        rt.update(|s, tx| s.show(Route::Tags(None), tx));
        rt.frame(0.016);
        tap(&mut rt, "select-all");
        tap(&mut rt, "tag-1");
        rt.update(|s, _| s.pages.year = TextEdit::new("202"));
        rt.frame(0.016);
        tap(&mut rt, "apply-tags");
        assert_eq!(rt.state.pages.current(), Some(Route::Tags(None)));
        rt.update(|s, _| s.pages.year = TextEdit::new("2025"));
        rt.frame(0.016);
        tap(&mut rt, "apply-tags");
        assert!(rt.state.pages.years[1].is_empty());
        tap(&mut rt, "confirm-tags");
        assert_eq!(rt.state.pages.years[1], "2025");
        assert!(rt.state.pages.years[0].is_empty());
        rt.update(|s, tx| s.show(Route::Artwork(Some(1)), tx));
        rt.frame(0.016);
        tap(&mut rt, "cover-4");
        assert_eq!(rt.state.cover_id(1), 4);
        tap(&mut rt, "original");
        assert_eq!(rt.state.cover_id(1), 1);
        tap(&mut rt, "page-back");
        rt.update(|s, tx| s.show(Route::Home, tx));
        rt.frame(0.016);
        tap(&mut rt, "show-recent");
        let mut restored = State::default();
        restored.restore(&rt.state.snapshot());
        assert!(restored.settings.hide_recent);
        assert_eq!(restored.pages.years[1], "2025");
    }

    #[test]
    fn review_preserves_drafts_and_applies_only_changed_fields() {
        for style in [
            crate::Style::Liquid,
            crate::Style::Material,
            crate::Style::Miuix,
        ] {
            let mut rt = album_runtime(390., 1150., 2.);
            rt.update(move |s, tx| {
                s.style = style;
                s.pages.years[1] = "2020".into();
                s.pages.composers[1] = "Luce".into();
                s.show(Route::Tags(None), tx);
                s.pages.selection = vec![1, 3];
                s.pages.year = TextEdit::new("2020");
            });
            rt.frame(0.016);
            tap(&mut rt, "apply-tags");
            assert_eq!(rt.state.pages.current(), Some(Route::ReviewTags));
            assert!(rt.find("unchanged-1").is_some());
            assert!(rt.find("change-3-year").is_some());
            tap(&mut rt, "page-back");
            assert_eq!(rt.state.pages.year.text, "2020");
            assert!(rt.state.pages.years[3].is_empty());
            rt.update(|s, _| s.pages.year = TextEdit::new("2024"));
            rt.frame(0.016);
            tap(&mut rt, "apply-tags");
            tap(&mut rt, "confirm-tags");
            assert!(rt.state.pages.current().is_none());
            let mut restored = State::default();
            restored.restore(&rt.state.snapshot());
            assert_eq!(restored.pages.composers[1], "Luce");
            assert_eq!(restored.pages.years[1], "2024");
            assert_eq!(restored.pages.years[3], "2024");
            assert!(restored.pages.years[2].is_empty());
        }
    }

    #[test]
    #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
    fn bookmark_seek_and_lyric_offset_keep_playback_paused() {
        use std::{
            sync::{Arc, mpsc},
            time::Duration,
        };
        let mut rt = album_runtime(430., 940., 1.);
        let (tx, rx) = mpsc::channel();
        rt.state.output = Some(crate::Output::new(Arc::new(move |i, status, ms| {
            let _ = tx.send((i, status, ms));
        })));
        rt.update(|s, tx| {
            s.pages.marked = vec![(2, 100), (1, 4250)];
            s.settings.offset_ms = 500;
            s.show(Route::Marks, tx);
        });
        rt.frame(0.016);
        tap(&mut rt, "remove-0");
        tap(&mut rt, "jump-0");
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)),
            Ok((1, Status::Paused, 4250))
        );
        tap(&mut rt, "lyrics");
        tap(&mut rt, "lyric-2");
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)),
            Ok((1, Status::Paused, 4750))
        );
    }

    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    #[test]
    fn rate_picker_preserves_playback_and_returns_to_output() {
        for style in [
            crate::Style::Liquid,
            crate::Style::Material,
            crate::Style::Miuix,
        ] {
            let mut rt = album_runtime(430., 930., 1.);
            rt.update(move |s, tx| {
                s.style = style;
                s.sync_playback(1, Status::Paused, 8500);
                s.system_device = Some("Studio DAC".into());
                s.pages.preview_output();
                s.show(Route::Output, tx);
            });
            rt.frame(0.016);
            for rate in [Some(96_000), None] {
                tap(&mut rt, "output-rate");
                tap(
                    &mut rt,
                    &format!("sample-rate-{}", rate.unwrap_or_default()),
                );
                assert_eq!(rt.state.output_rate(), rate);
                assert_eq!(rt.state.pages.current(), Some(Route::Output));
                assert_eq!(rt.state.player.elapsed(), 8500);
                assert_eq!(rt.state.selected, 1);
            }
        }
    }

    #[test]
    fn smart_list_updates_and_roundtrips_in_all_styles() {
        for style in [
            crate::Style::Liquid,
            crate::Style::Material,
            crate::Style::Miuix,
        ] {
            let mut rt = album_runtime(430., 930., 1.);
            rt.update(move |s, _| {
                s.query = TextEdit::default();
                s.style = style;
                s.sync_playback(1, Status::Paused, 8500);
            });
            rt.frame(0.016);
            rt.update(|_, tx| tx.scroll_center_in("viewport", "shortcut-Lists"));
            rt.frame(0.016);
            tap(&mut rt, "shortcut-Lists");
            tap(&mut rt, "create-list");
            rt.update(|s, _| s.pages.name = TextEdit::new("Notte"));
            rt.frame(0.016);
            tap(&mut rt, "smart");
            tap(&mut rt, "choose-rule");
            tap(&mut rt, "rule-minimum");
            tap(&mut rt, "rule-4");
            tap(&mut rt, "save-list");
            tap(&mut rt, "playlist-0");
            assert_eq!(rt.state.pages.current(), Some(Route::List(0)));
            assert!(rt.find("detail-1").is_none());
            rt.update(|s, _| s.ratings[1] = 5);
            rt.frame(0.016);
            assert!(rt.find("detail-1").is_some());
            let mut restored = State::default();
            restored.restore(&rt.state.snapshot());
            assert_eq!(restored.pages.lists, rt.state.pages.lists);
            tap(&mut rt, "edit-list");
            rt.update(|s, _| {
                s.play_counts[2] = 3;
                s.play_counts[3] = 1;
                s.recently_played = vec![3, 2];
            });
            for (key, expected) in [
                ("rule-frequent", vec![2, 3]),
                ("rule-unplayed", vec![0, 1, 4, 5, 6, 7]),
                ("rule-unrated", vec![0, 2, 3, 4, 5, 6, 7]),
                ("rule-recent", vec![3, 2]),
            ] {
                tap(&mut rt, "choose-rule");
                tap(&mut rt, key);
                assert_eq!(rt.state.playlist_ids(&rt.state.pages.draft), expected);
            }
            tap(&mut rt, "save-list");
            restored.restore(&rt.state.snapshot());
            assert_eq!(restored.pages.lists[0].rule, Some(Rule::Recent));
            tap(&mut rt, "delete-list");
            tap(&mut rt, "confirm-delete");
            assert!(rt.state.pages.lists.is_empty());
            tap(&mut rt, "page-back");
            assert_eq!(rt.state.pages.current(), None);
            assert_eq!(rt.state.player.elapsed(), 8500);
        }
    }

    #[test]
    fn a_desktop_playlist_keeps_the_queue_and_can_be_edited_and_deleted() {
        for style in [
            crate::Style::Liquid,
            crate::Style::Material,
            crate::Style::Miuix,
        ] {
            let mut rt = album_runtime(1440., 820., 1.);
            rt.update(move |s, tx| {
                s.style = style;
                s.pages.lists = vec![
                    Playlist {
                        name: "Sera".into(),
                        tracks: vec![1, 6],
                        ..Default::default()
                    },
                    Playlist {
                        name: "Vuota".into(),
                        ..Default::default()
                    },
                ];
                s.sync_playback(1, Status::Paused, 8500);
                s.show(Route::Lists, tx);
            });
            rt.frame(0.016);
            tap(&mut rt, "playlist-0");
            assert_eq!(rt.state.pages.current(), Some(Route::List(0)));
            assert!(rt.find("desktop-collection").is_some());
            assert!(rt.find("desktop-queue").is_some());
            assert!(rt.find("detail-6").is_some());
            tap(&mut rt, "edit-list");
            assert!(rt.find("desktop-tool").is_some());
            rt.update(|s, _| s.pages.name = TextEdit::new("Notte"));
            rt.frame(0.016);
            tap(&mut rt, "save-list");
            assert_eq!(rt.state.pages.lists[0].name, "Notte");
            assert_eq!(rt.state.pages.current(), Some(Route::List(0)));
            tap(&mut rt, "delete-list");
            tap(&mut rt, "confirm-delete");
            assert_eq!(rt.state.pages.current(), Some(Route::Lists));
            tap(&mut rt, "playlist-0");
            assert!(rt.find("desktop-collection").is_some());
            tap(&mut rt, "delete-list");
            tap(&mut rt, "confirm-delete");
            assert!(rt.state.pages.lists.is_empty());
            assert_eq!(rt.state.player.elapsed(), 8500);
        }
    }

    #[test]
    fn track_info_opens_matching_playlists_and_returns_to_the_same_song() {
        for style in [
            crate::Style::Liquid,
            crate::Style::Material,
            crate::Style::Miuix,
        ] {
            let mut rt = album_runtime(430., 1180., 1.);
            rt.update(move |s, tx| {
                s.style = style;
                s.pages.lists = vec![
                    Playlist {
                        name: "Altro".into(),
                        tracks: vec![3],
                        ..Default::default()
                    },
                    Playlist {
                        name: "Sera".into(),
                        tracks: vec![2, 1],
                        ..Default::default()
                    },
                    Playlist {
                        name: "Mix".into(),
                        rule: Some(Rule::Favorites),
                        ..Default::default()
                    },
                    Playlist {
                        name: "Luce".into(),
                        rule: Some(Rule::Search("Luce".into())),
                        ..Default::default()
                    },
                ];
                s.favorites[1] = true;
                s.sync_playback(3, Status::Paused, 4250);
                s.player.open = true;
                s.show(Route::Info(1), tx);
            });
            rt.frame(0.016);
            assert!(rt.find("track-playlist-0").is_none());
            assert!(rt.find("track-playlist-3").is_none());
            for index in [1, 2] {
                tap(&mut rt, &format!("track-playlist-{index}"));
                assert_eq!(rt.state.pages.current(), Some(Route::List(index)));
                assert!(!rt.state.player.open);
                tap(&mut rt, "page-back");
                assert_eq!(rt.state.pages.current(), Some(Route::Info(1)));
                assert!(rt.state.player.open);
            }
            assert_eq!(rt.state.selected, 3);
            assert_eq!(rt.state.player.elapsed(), 4250);
            rt.update(|s, _| s.settings.filter.minimum_rating = 4);
            rt.frame(0.016);
            assert!(rt.find("track-playlist-1").is_some());
            assert!(rt.find("track-playlist-2").is_none());
            rt.update(|s, _| s.ratings[1] = 5);
            rt.frame(0.016);
            assert!(rt.find("track-playlist-2").is_some());
            rt.update(|s, _| s.pages.composers[1] = "Luce".into());
            rt.frame(0.016);
            assert!(rt.find("track-playlist-3").is_some());
        }
    }

    #[test]
    fn deleting_from_the_playlist_index_keeps_the_index_open() {
        for width in [390., 1440.] {
            let mut rt = album_runtime(width, 844., 1.);
            rt.update(|s, tx| {
                s.pages.lists.push(Playlist {
                    name: "Sera".into(),
                    tracks: vec![1],
                    ..Default::default()
                });
                s.show(Route::Lists, tx);
                s.show(Route::Delete(0), tx);
            });
            rt.frame(0.016);
            tap(&mut rt, "confirm-delete");
            assert!(rt.state.pages.lists.is_empty());
            assert_eq!(rt.state.pages.current(), Some(Route::Lists));
            assert!(rt.find("create-list").is_some());
        }
    }

    #[test]
    fn deleting_a_playlist_from_track_info_keeps_the_underlying_collection_valid() {
        let mut rt = album_runtime(1440., 900., 1.);
        rt.update(|s, tx| {
            for name in ["Sera", "Notte"] {
                s.pages.lists.push(Playlist {
                    name: name.into(),
                    tracks: vec![1],
                    ..Default::default()
                });
            }
            s.show(Route::List(1), tx);
            s.show(Route::Info(1), tx);
        });
        rt.frame(0.016);
        for expected in [Route::List(0), Route::Lists] {
            tap(&mut rt, "track-playlist-0");
            tap(&mut rt, "delete-list");
            tap(&mut rt, "confirm-delete");
            assert_eq!(rt.state.pages.current(), Some(Route::Info(1)));
            assert_eq!(rt.state.pages.stack[0].0, expected);
            assert!(rt.find("track-playlist-1").is_none());
        }
        assert!(rt.find("no-track-playlists").is_some());
        assert!(rt.find("track-playlist-0").is_none());
    }

    #[test]
    fn track_menu_favorite_label_and_back_match_across_widths() {
        let label = |rt: &rune::Runtime<State>| {
            rt.elements()
                .into_iter()
                .find(|e| e.key.as_deref() == Some("track-favorite"))
                .unwrap()
                .label
                .unwrap()
        };
        for width in [390., 1440.] {
            let mut rt = album_runtime(width, 900., 1.);
            rt.update(|s, tx| {
                s.settings.language = 1;
                s.show(Route::Track(1), tx);
            });
            rt.frame(0.016);
            assert_eq!(label(&rt), crate::strings::IT.favorite);
            tap(&mut rt, "track-favorite");
            assert_eq!(label(&rt), crate::strings::IT.unfavorite);
            rt.update(|_, tx| tx.focus("page-back", true));
            rt.frame(0.016);
            rt.key(rune::KeyEvent {
                key: rune::Key::Enter,
                mods: rune::Mods::default(),
            });
            rt.frame(0.016);
            assert!(rt.state.pages.current().is_none());
            assert!(rt.state.favorites[1]);
        }
    }

    #[test]
    fn track_menu_preserves_identity_and_filters_bookmarks_across_styles() {
        for style in [
            crate::Style::Liquid,
            crate::Style::Material,
            crate::Style::Miuix,
        ] {
            let mut rt = album_runtime(430., 1380., 1.);
            rt.update(move |s, tx| {
                s.style = style;
                s.pages.marked = vec![(3, 4500), (1, 8200), (1, 1000)];
                s.show(Route::Track(1), tx);
                s.sync_playback(3, Status::Paused, 2000);
            });
            rt.frame(0.016);
            tap(&mut rt, "track-score-4");
            tap(&mut rt, "track-favorite");
            assert!(rt.state.favorites[1]);
            assert_eq!(rt.state.ratings[1], 4);
            assert_eq!(rt.state.ratings[3], 0);
            tap(&mut rt, "track-marks");
            assert!(rt.find("jump-0").is_none());
            assert!(rt.find("jump-2").unwrap().1 < rt.find("jump-1").unwrap().1);
            tap(&mut rt, "remove-2");
            assert_eq!(rt.state.pages.marked, [(3, 4500), (1, 8200)]);
            tap(&mut rt, "page-back");
            tap(&mut rt, "page-Info(1)");
            tap(&mut rt, "file-Group(5, 1)");
            assert_eq!(rt.state.pages.current(), Some(Route::Group(5, 1)));
            tap(&mut rt, "page-back");
            tap(&mut rt, "file-Release(1)");
            assert_eq!(rt.state.pages.current(), Some(Route::Release(1)));
            tap(&mut rt, "page-back");
            tap(&mut rt, "page-Processing");
            assert!(rt.find("page-Eq").is_some());
            tap(&mut rt, "page-back");
            tap(&mut rt, "page-AudioFile(1)");
            tap(&mut rt, "file-Group(5, 1)");
            assert_eq!(rt.state.pages.current(), Some(Route::Group(5, 1)));
            tap(&mut rt, "page-back");
            assert_eq!(rt.state.selected, 3);
            tap(&mut rt, "edit-file-tags");
            assert_eq!(rt.state.pages.current(), Some(Route::Tags(Some(1))));
            assert_eq!(rt.state.player.elapsed(), 2000);
        }
    }

    #[test]
    fn actions_return_to_the_player_and_keep_original_media_id() {
        let mut rt = album_runtime(430., 900., 1.);
        rt.update(|s, _| s.sync_playback(1, Status::Paused, 4250));
        rt.frame(0.016);
        tap(&mut rt, "expand");
        tap(&mut rt, "player-actions");
        tap(&mut rt, "bookmark");
        assert_eq!(rt.state.pages.marked, vec![(1, 4250)]);
        rt.update(|_, tx| tx.scroll_center_in("page-body", "page-Tags(Some(1))"));
        rt.frame(0.016);
        tap(&mut rt, "page-Tags(Some(1))");
        rt.update(|s, _| {
            s.pages.name = TextEdit::new("Blue Hour II");
            s.pages.year = TextEdit::new("2026");
            s.sync_playback(3, Status::Paused, 2000);
        });
        rt.frame(0.016);
        tap(&mut rt, "apply-tags");
        assert_eq!(rt.state.catalog.search("hour ii").tracks, [1]);
        assert_eq!(rt.state.pages.years[1], "2026");
        assert!(rt.back_gesture(rune::BackGestureEvent::Committed));
        rt.frame(0.016);
        assert!(rt.state.player.open && rt.state.pages.current().is_none());
        assert_eq!(rt.state.selected, 3);
    }

    #[test]
    fn the_player_menu_changes_the_player_view() {
        for style in [
            crate::Style::Liquid,
            crate::Style::Material,
            crate::Style::Miuix,
        ] {
            let mut rt = album_runtime(430., 900., 1.);
            rt.update(move |s, _| {
                s.style = style;
                s.settings.player_view = crate::settings::PlayerView::Fullscreen;
                s.sync_playback(1, Status::Paused, 4250);
                s.player.expand();
            });
            rt.frame(0.016);
            tap(&mut rt, "player-actions");
            tap(&mut rt, "player-view");
            for _ in 0..60 {
                rt.frame(0.016);
            }
            let (x, _) = rt.find("player-view-2").unwrap();
            assert!(x < 400., "the current view is on screen");
            tap(&mut rt, "player-view-1");
            assert!(rt.state.settings.player_view == crate::settings::PlayerView::Vinyl);
            assert!(rt.state.player.open && rt.state.pages.current().is_none());
        }
    }
}

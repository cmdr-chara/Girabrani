//! Library slots are meaningful only for the exact ordered set of media.
use super::*;
use crate::lyrics::TrackLyrics;
use girabrani_core::Repeat;
use girabrani_library::{duration_ms, local_track};
use std::sync::Arc;

const SHARED: &str = "preferences-v1";
const SESSION: &str = "session-v1";
const TUNING: &str = "tuning-v1";

type Session = (
    Option<(usize, u32)>,
    Vec<usize>,
    Option<Vec<usize>>,
    u8,
    Vec<usize>,
    Vec<u32>,
);

pub(crate) fn catalog_key() -> String {
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    if let Some(key) = crate::remember::session() {
        return key;
    }
    #[cfg(any(target_os = "ios", target_os = "android", target_env = "ohos"))]
    if girabrani_library::local_count() > 0 {
        return "mobile-library-v1".to_owned();
    }
    let paths: Vec<_> = (0..girabrani_library::track_count())
        .map_while(local_track)
        .map(|track| {
            (
                track
                    .path
                    .canonicalize()
                    .unwrap_or_else(|_| track.path.clone()),
                track.duration_ms,
            )
        })
        .collect();
    if paths.is_empty() {
        "empty-library-v1".to_owned()
    } else {
        format!("local-v1-{paths:?}")
    }
}

fn shared(key: &str) -> bool {
    !matches!(
        key,
        "library-v1"
            | "collection-pins"
            | "playlist-folders-v1"
            | "queue-placed-v1"
            | "cover-cache"
            | "video-covers-v1"
            | "page-designs-v1"
            | "page-titles-v1"
            | "page-credits-v1"
            | SESSION
            | "queue-playlist"
            | "last-radio-v1"
            | "suggest-less-v1"
            | "lyrics-v1"
            | "positions-v1"
            | "listening-v1"
            | "replay-v1"
            | "playing-addition"
    ) && !key.starts_with("favorite-")
        && !key.starts_with("rating-")
}

pub(super) fn common_settings(data: &Snapshot) -> Snapshot {
    data.iter()
        .filter(|(k, _)| shared(k))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

// Other windows can keep checkpointing their playback after a preference
// changes. Only publish fields edited since this window's last write.
fn publish_changes(prefs: &mut Prefs, previous: &Snapshot, current: &Snapshot) -> bool {
    if previous == current && prefs.contains(SHARED) {
        return true;
    }
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    let _guard = if let Some(path) = prefs.path() {
        // Rune locks individual keys. Serialize the entire read/merge/write here.
        if let Some(parent) = path.parent()
            && std::fs::create_dir_all(parent).is_err()
        {
            return false;
        }
        let lock = std::fs::File::options()
            .create(true)
            .write(true)
            .truncate(false)
            .open(path.with_extension("shared.lock"));
        let Ok(file) = lock else { return false };
        if file.lock().is_err() {
            return false;
        }
        Some(file)
    } else {
        None
    };
    prefs.reload();
    let mut merged = prefs
        .get::<Snapshot>(SHARED)
        .unwrap_or_else(|| previous.clone());
    for key in previous.keys() {
        if !current.contains_key(key) {
            merged.remove(key);
        }
    }
    for (key, value) in current {
        if previous.get(key) != Some(value) {
            merged.insert(key.clone(), value.clone());
        }
    }
    prefs.set(SHARED, &merged).is_ok()
}

pub(super) fn load(prefs: &Prefs, key: &str) -> (Snapshot, crate::PerTrack<TrackLyrics>) {
    let mut data: Snapshot = prefs.get(key).unwrap_or_default();
    if let Some(common) = prefs
        .get::<Snapshot>(SHARED)
        .or_else(|| prefs.get(STORE_KEY))
    {
        data.retain(|key, _| !shared(key));
        data.extend(common.into_iter().filter(|(k, _)| shared(k)));
    }
    let lyrics = take_lyrics(&mut data);
    (data, lyrics)
}

pub(super) fn take_lyrics(data: &mut Snapshot) -> crate::PerTrack<TrackLyrics> {
    let mut lyrics = crate::PerTrack::<TrackLyrics>::default();
    if let Some(sources) = data
        .remove("lyrics-v1")
        .as_ref()
        .and_then(Vec::<Option<String>>::from_prefs_value)
    {
        for (track, source) in lyrics.iter_mut().zip(sources) {
            if let Some(text) = source {
                track.replace(girabrani_lyrics::read_document(text.as_bytes()));
            }
        }
    }
    lyrics
}

// Layout changes only update shared preferences. Leave the catalog, queue
// and lyrics out of the input handler.
pub(super) enum Update {
    Full(Box<Save>),
    Panels([(String, Value); 3]),
}

impl Update {
    pub(super) fn enqueue(self, pending: &mut Option<Self>) {
        match (pending.as_mut(), self) {
            (Some(Self::Full(save)), Self::Panels(fields)) => save.data.extend(fields),
            (_, update) => *pending = Some(update),
        }
    }

    pub(super) fn write(self, prefs: &mut Prefs, key: &str, previous: &mut Snapshot) -> bool {
        match self {
            Self::Full(save) => save.write(prefs, key, previous),
            Self::Panels(fields) => {
                let mut common = previous.clone();
                common.extend(fields);
                if !publish_changes(prefs, previous, &common) {
                    return false;
                }
                *previous = common;
                true
            }
        }
    }
}

// Text conversion and disk I/O happen only after coalescing pending writes.
pub(super) struct Save {
    #[cfg(any(target_os = "ios", target_os = "android", target_env = "ohos"))]
    local: bool,
    data: Snapshot,
    session: Session,
    positions: (Vec<u32>, Vec<usize>),
    recordings: Vec<(i32, usize, u32)>,
    lyrics: Vec<Option<Arc<str>>>,
}

impl Save {
    pub(super) fn new(s: &State) -> Self {
        let mut data = s.snapshot();
        if let Some(station) = &s.radio.station {
            data.insert("last-radio-v1".into(), station.to_prefs_value().unwrap());
        }
        let less: Vec<_> = s.radio.less.iter().cloned().collect();
        data.insert("suggest-less-v1".into(), less.to_prefs_value().unwrap());
        if s.pages.artwork.saved.iter().any(Option::is_some) {
            data.insert(
                "cover-cache".into(),
                s.pages.artwork.saved.items.to_prefs_value().unwrap(),
            );
        }
        s.pages.motion.save(&mut data);
        s.player.video.save(&mut data);
        s.pages.designs.save(&mut data);
        s.pages.fonts.save(&mut data);
        s.pages.listener.save(&mut data);
        #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
        s.save_outputs(&mut data);
        let current = s.player.has_session.then(|| {
            let length = duration_ms(s.selected);
            let elapsed = s.player.elapsed();
            (
                s.selected,
                if length == 0 {
                    elapsed
                } else {
                    elapsed.min(length)
                },
            )
        });
        let session: Session = (
            current,
            s.queue.clone(),
            s.before_shuffle.clone(),
            s.repeat as u8,
            s.recently_played.clone(),
            s.play_counts.items.clone(),
        );
        if let Some(name) = &s.player.queue_playlist {
            data.insert("queue-playlist".into(), Value::String(name.clone()));
        }
        if !s.placed.is_empty() {
            data.insert(
                "queue-placed-v1".into(),
                s.placed
                    .iter()
                    .copied()
                    .collect::<Vec<_>>()
                    .to_prefs_value()
                    .unwrap(),
            );
        }
        data.insert(
            "playing-addition".into(),
            Value::Bool(s.player.playing_addition),
        );
        data.insert(
            "listening-v1".into(),
            s.listening.save().to_prefs_value().unwrap(),
        );
        data.insert(
            TUNING.into(),
            (s.settings.gains, s.settings.offset_ms)
                .to_prefs_value()
                .unwrap(),
        );
        Self {
            #[cfg(any(target_os = "ios", target_os = "android", target_env = "ohos"))]
            local: girabrani_library::local_count() > 0,
            data,
            session,
            positions: (s.resume.items.clone(), s.additions.clone()),
            recordings: s.listening.recordings().collect(),
            lyrics: s.lyrics.iter().map(|t| t.source.clone()).collect(),
        }
    }

    pub(super) fn into_snapshot(mut self) -> Snapshot {
        // Only expand per-track numbers into preference values for the snapshot
        // the writer will actually persist. Queues can span the entire library.
        self.data
            .insert(SESSION.into(), self.session.to_prefs_value().unwrap());
        self.data.insert(
            "positions-v1".into(),
            self.positions.to_prefs_value().unwrap(),
        );
        if !self.recordings.is_empty() {
            self.data.insert(
                "replay-v1".into(),
                self.recordings.to_prefs_value().unwrap(),
            );
        }
        if self.lyrics.iter().any(Option::is_some) {
            let sources = self.lyrics.iter().map(|v| v.as_deref()).collect::<Vec<_>>();
            self.data
                .insert("lyrics-v1".into(), sources.to_prefs_value().unwrap());
        }
        self.data
    }

    pub(super) fn write(self, prefs: &mut Prefs, key: &str, previous: &mut Snapshot) -> bool {
        #[cfg(any(target_os = "ios", target_os = "android", target_env = "ohos"))]
        let key = if self.local { "mobile-library-v1" } else { key };
        let data = self.into_snapshot();
        let common = common_settings(&data);
        if !publish_changes(prefs, previous, &common) {
            return false;
        }
        *previous = common;
        prefs.set(key, &data).is_ok()
    }
}

impl State {
    pub(super) fn restore_session(&mut self, data: &Snapshot) {
        self.radio = crate::radio::Radio {
            less: data
                .get("suggest-less-v1")
                .and_then(Vec::<String>::from_prefs_value)
                .unwrap_or_default()
                .into_iter()
                .collect(),
            revision: girabrani_library::next_revision(),
            ..Default::default()
        };
        if let Some((gains, offset)) = data
            .get(TUNING)
            .and_then(<([i8; 10], i32)>::from_prefs_value)
        {
            self.settings.gains = gains.map(|gain| gain.clamp(-12, 12));
            self.settings.offset_ms = offset.clamp(-5000, 5000);
        }
        let Some((current, order, original, repeat, recent, counts)) =
            data.get(SESSION).and_then(Session::from_prefs_value)
        else {
            return;
        };
        let valid = |ids: &[usize]| {
            let mut seen = std::collections::HashSet::new();
            ids.len() <= girabrani_library::track_count()
                && ids
                    .iter()
                    .all(|&id| id < girabrani_library::track_count() && seen.insert(id))
        };
        let mut queued: std::collections::HashSet<_> = order.iter().copied().collect();
        if counts.len() != girabrani_library::track_count()
            || queued.len() != order.len()
            || queued.iter().any(|&i| i >= counts.len())
            || !valid(&recent)
            || original.as_ref().is_some_and(|ids| {
                !valid(ids) || ids.len() != order.len() || ids.iter().any(|id| !queued.contains(id))
            })
        {
            return;
        }
        self.recently_played = recent;
        self.radio.station = data
            .get("last-radio-v1")
            .and_then(<(Vec<usize>, usize)>::from_prefs_value)
            .filter(|(tracks, current)| {
                tracks.len() <= crate::radio::LIMIT && valid(tracks) && tracks.contains(current)
            });
        self.play_counts.items = counts;
        if let Some(days) = data
            .get("listening-v1")
            .and_then(Vec::<(i32, u32, u32)>::from_prefs_value)
        {
            self.listening.restore(days);
            if let Some(rows) = data
                .get("replay-v1")
                .and_then(Vec::<(i32, usize, u32)>::from_prefs_value)
            {
                self.listening
                    .restore_recordings(rows, girabrani_library::track_count());
            }
        }
        self.repeat = match repeat {
            1 => Repeat::All,
            2 => Repeat::One,
            _ => Repeat::Off,
        };
        if let Some(output) = &self.output {
            output.set_repeat(self.repeat);
        }
        let (index, ms) = current.unwrap_or((self.selected, 0));
        if index >= girabrani_library::track_count()
            || !order.is_empty() && !queued.contains(&index)
        {
            return;
        }
        let live = self.player.has_session;
        self.player.playing_addition = current.is_some()
            && (!live || self.selected == index)
            && data.get("playing-addition") == Some(&Value::Bool(true));
        if !live || queued.contains(&self.selected) {
            self.before_shuffle = original;
            self.player.queue_playlist = match data.get("queue-playlist") {
                Some(Value::String(name)) if !order.is_empty() => Some(name.clone()),
                _ => None,
            };
            self.replace_queue(order);
            self.placed = data
                .get("queue-placed-v1")
                .and_then(Vec::<usize>::from_prefs_value)
                .unwrap_or_default()
                .into_iter()
                .filter(|id| queued.contains(id) && *id != if live { self.selected } else { index })
                .collect();
        } else {
            // Playback started before restore. Validate additions against the
            // queue that actually survived, not the saved order.
            queued.clear();
            queued.extend(self.queue.iter().copied());
        }
        if let Some((positions, additions)) = data
            .get("positions-v1")
            .and_then(<(Vec<u32>, Vec<usize>)>::from_prefs_value)
        {
            if positions.len() != self.resume.len() {
                return;
            }
            self.resume.items = (0..positions.len())
                .map(|i| {
                    if duration_ms(i) == 0 || positions[i] < duration_ms(i) {
                        positions[i]
                    } else {
                        0
                    }
                })
                .collect();
            if valid(&additions)
                && additions.iter().all(|id| {
                    queued.contains(id) && *id != if live { self.selected } else { index }
                })
            {
                self.additions = additions;
                self.queue_cache.manual.take();
            }
        }
        if live || current.is_none() {
            return;
        }
        self.selected = index;
        let length = duration_ms(index);
        let position = if length != 0 && ms >= length { 0 } else { ms };
        self.sync_playback(index, girabrani_platform::Status::Paused, position);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn radio_restores_only_valid_stations_and_keeps_older_sessions_readable() {
        let mut saved = State::default();
        saved.radio.station = Some((vec![3, 1, 4], 1));
        saved.radio.less.insert("Luce".to_owned());
        let mut data = Save::new(&saved).into_snapshot();
        let mut restored = State::default();
        restored.restore_session(&data);
        assert_eq!(restored.radio.station, saved.radio.station);
        assert_eq!(restored.radio.less, saved.radio.less);
        for tracks in [vec![3usize, 1, 1], vec![3, 1, 99], vec![3, 4]] {
            data.insert(
                "last-radio-v1".into(),
                (tracks, 1usize).to_prefs_value().unwrap(),
            );
            restored.restore_session(&data);
            assert!(restored.radio.station.is_none());
        }
        data.remove("last-radio-v1");
        data.remove("suggest-less-v1");
        restored.restore_session(&data);
        assert!(restored.radio.station.is_none() && restored.radio.less.is_empty());
    }

    #[test]
    fn restore_checks_additions_against_the_surviving_queue() {
        for live in [false, true] {
            for additions in [vec![1], vec![3], vec![1, 1], vec![99], vec![0, 2]] {
                let mut saved = State::default();
                saved.player.has_session = true;
                saved.queue = vec![0, 1];
                saved.additions = additions.clone();
                let mut restored = State::default();
                restored.selected = if live { 2 } else { 0 };
                restored.player.has_session = live;
                restored.queue = vec![2, 3];
                restored.restore_session(&Save::new(&saved).into_snapshot());
                let valid = if live { 3 } else { 1 };
                assert_eq!(
                    restored.additions,
                    if additions == [valid] {
                        additions
                    } else {
                        vec![]
                    }
                );
            }
        }
    }

    #[test]
    fn panel_changes_coalesce_without_overwriting_a_pending_playback_checkpoint() {
        let mut prefs = Prefs::memory();
        let mut state = State {
            catalog: girabrani_library::Catalog::album(),
            queue: vec![2, 1],
            ..Default::default()
        };
        state.sync_playback(2, girabrani_platform::Status::Paused, 500);
        let mut previous = common_settings(&Save::new(&state).into_snapshot());
        let (wake, updates) = mpsc::channel();
        let pending = Arc::default();
        state.settings.writer = Some(Writer {
            pending: Arc::clone(&pending),
            wake,
        });
        let mut flush = || {
            updates.try_recv().unwrap();
            assert!(updates.try_recv().is_err());
            let update = pending.lock().unwrap().take().unwrap();
            assert!(update.write(&mut prefs, "library", &mut previous));
            let (data, _) = load(&prefs, "library");
            let mut restored = State::default();
            restored.restore(&data);
            restored.restore_session(&data);
            restored
        };
        state.settings.sidebar_width = 225;
        state.save_panels();
        state.save_settings();
        state.settings.hide_queue = true;
        state.save_panels();
        let restored = flush();
        assert_eq!(restored.queue, [2, 1]);
        assert!(restored.settings.hide_queue);
        assert_eq!(restored.settings.sidebar_width, 225);

        // A later layout-only update must leave the saved queue alone.
        state.queue.clear();
        state.settings.playlist_grid = Some(false);
        for width in [245, 255, 265] {
            state.settings.sidebar_width = width;
            state.save_panels();
        }
        let restored = flush();
        assert_eq!(restored.queue, [2, 1]);
        assert!(restored.settings.hide_queue);
        assert_eq!(restored.settings.sidebar_width, 265);
        assert_eq!(restored.settings.playlist_grid, Some(false));
    }

    #[test]
    fn playback_checkpoint_does_not_reset_another_windows_preferences() {
        let folder = std::env::temp_dir().join(format!("girabrani-windows-{}", std::process::id()));
        let path = folder.join("prefs.json");
        let mut first = Prefs::at(&path);
        let mut second = Prefs::at(&path);
        let mut a = State::default();
        let mut b = State::default();
        let mut baseline_a = common_settings(&Save::new(&a).into_snapshot());
        let mut baseline_b = baseline_a.clone();
        a.settings.wave_seek = true;
        a.settings.skip_silence = true;
        assert!(Save::new(&a).write(&mut first, "a", &mut baseline_a));
        b.queue = vec![0, 2];
        assert!(Save::new(&b).write(&mut second, "b", &mut baseline_b));
        b.style = Style::Miuix;
        assert!(Save::new(&b).write(&mut second, "b", &mut baseline_b));
        a.queue = vec![2, 0];
        assert!(Save::new(&a).write(&mut first, "a", &mut baseline_a));
        let reopened = Prefs::at(&path);
        for (key, queue) in [("a", [2, 0]), ("b", [0, 2])] {
            let (data, _) = load(&reopened, key);
            let mut restored = State::default();
            restored.restore(&data);
            restored.restore_session(&data);
            assert!(restored.settings.wave_seek);
            assert!(restored.settings.skip_silence);
            assert_eq!(restored.style, Style::Miuix);
            assert_eq!(restored.queue, queue);
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn local_sets_share_settings_but_keep_their_own_queue_and_lyrics() {
        let mut prefs = Prefs::memory();
        let mut s = State {
            catalog: girabrani_library::Catalog::album(),
            style: Style::Miuix,
            queue: vec![2, 1],
            ..Default::default()
        };
        s.sync_playback(2, girabrani_platform::Status::Paused, 1234);
        s.player.queue_playlist = Some("Sera".into());
        s.placed.insert(1);
        s.settings.playlist_grid = Some(false);
        s.pages.lists.push(girabrani_library::Playlist {
            name: "Sera".into(),
            tracks: vec![2, 1],
            ..Default::default()
        });
        s.pages
            .list_folders
            .insert("Sera".into(), "In viaggio".into());
        s.settings.auto_fade = 5;
        s.settings.fade_between_albums = true;
        s.settings.equal_power = true;
        s.listening.played(2);
        s.settings.manual_fade = 2;
        s.settings.shuffle_mode = 3;
        s.settings.channel_mode = 1;
        s.settings.limiter = true;
        s.lyrics[2].replace(girabrani_lyrics::read_document(&b"[00:01]verse"[..]));
        assert!(Save::new(&s).write(&mut prefs, "first", &mut Snapshot::new()));
        for key in ["first", "other"] {
            let (data, lyrics) = load(&prefs, key);
            let mut restored = State::default();
            restored.restore(&data);
            restored.restore_session(&data);
            assert_eq!(restored.style, Style::Miuix);
            assert_eq!(restored.settings.auto_fade, 5);
            assert_eq!(restored.settings.playlist_grid, Some(false));
            assert_eq!(restored.placed.contains(&1), key == "first");
            assert_eq!(
                restored.pages.list_folders.get("Sera").map(String::as_str),
                (key == "first").then_some("In viaggio")
            );
            assert!(restored.settings.fade_between_albums);
            assert!(restored.settings.equal_power);
            assert_eq!(
                restored
                    .listening
                    .recordings()
                    .map(|(_, i, n)| (i, n))
                    .next(),
                (key == "first").then_some((2, 1))
            );
            assert_eq!(restored.settings.manual_fade, 2);
            assert_eq!(restored.settings.shuffle_mode, 3);
            assert_eq!(restored.settings.channel_mode, 1);
            assert!(restored.settings.limiter);
            assert_eq!(lyrics[2].source.is_some(), key == "first");
            assert_eq!(
                restored.player.queue_playlist.as_deref(),
                (key == "first").then_some("Sera")
            );
            if key == "first" {
                assert_eq!(restored.queue, [2, 1]);
                assert_eq!(restored.player.elapsed(), 1234);
            } else {
                assert!(!restored.player.has_session);
            }
        }
    }
}

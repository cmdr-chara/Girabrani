use super::navigation::DockLayout;
use super::{Layout, State, look, player, strings::Strings};
use girabrani_core::Step;
use girabrani_platform::{Status, queue_targets_from};
use girabrani_themes::MiniPlay;
use rune::{Color, El, Icon, col, el, row};
use std::collections::HashSet;

pub(super) fn move_track(ids: &mut [usize], id: usize, to: usize) {
    if let Some(from) = ids.iter().position(|&i| i == id)
        && to < ids.len()
    {
        if from < to {
            ids[from..=to].rotate_left(1);
        } else if from > to {
            ids[to..=from].rotate_right(1);
        }
    }
}

const PREVIOUS: Icon = Icon {
    name: "song-previous",
    view: 24.0,
    body: r#"<path fill="currentColor" d="M4 4h3v16H4zM20 4v16L8 12z"/>"#,
};
const NEXT: Icon = Icon {
    name: "song-next",
    view: 24.0,
    body: r#"<path fill="currentColor" d="M17 4h3v16h-3zM4 4v16l12-8z"/>"#,
};
pub(super) const SKIP_BACK: Icon = Icon {
    name: "player-skip-back",
    view: 24.,
    body: r#"<path fill="currentColor" d="M21.5 5.5 12 12l9.5 6.5zM12 5.5 2.5 12l9.5 6.5z"/>"#,
};
pub(super) const SKIP_FORWARD: Icon = Icon {
    name: "player-skip-forward",
    view: 24.,
    body: r#"<path fill="currentColor" d="M2.5 5.5 12 12l-9.5 6.5zM12 5.5 21.5 12 12 18.5z"/>"#,
};
pub(super) const PLAYER_PLAY: Icon = Icon {
    name: "player-play",
    view: 24.,
    body: r#"<path fill="currentColor" d="M7 4.5 20 12 7 19.5Z"/>"#,
};
pub(super) const PLAYER_PAUSE: Icon = Icon {
    name: "player-pause-rounded",
    view: 24.,
    body: r#"<rect x="5.5" y="4" width="4.5" height="16" rx="1.5" fill="currentColor"/><rect x="14" y="4" width="4.5" height="16" rx="1.5" fill="currentColor"/>"#,
};
pub(super) const PLAY: Icon = Icon {
    name: "song-play",
    view: 24.0,
    body: r#"<path fill="currentColor" d="M6 3v18l15-9z"/>"#,
};
pub(super) const PAUSE: Icon = Icon {
    name: "song-pause",
    view: 24.0,
    body: r#"<path fill="currentColor" d="M5 4h5v16H5zM14 4h5v16h-5z"/>"#,
};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum QueueGroup<'a> {
    Artist(&'a str),
    Album(girabrani_library::AlbumKey),
    Folder(Option<&'a std::path::Path>),
    Genre(Option<&'a str>),
}

impl State {
    fn queue_group(&self, index: usize, mode: usize) -> QueueGroup<'_> {
        let track = girabrani_library::local_track(index);
        match mode {
            1 => QueueGroup::Artist(self.catalog.artist(index)),
            3 => QueueGroup::Folder(track.and_then(|file| file.path.parent())),
            4 => QueueGroup::Genre(track.and_then(|file| file.genre.as_deref())),
            _ => QueueGroup::Album(girabrani_library::album_key(index)),
        }
    }

    // A group is a contiguous run in the actual play order. Never rebuild the
    // queue from the library, which could bring back filtered or removed songs.
    fn adjacent_group(&self, step: Step) -> Option<usize> {
        let mode = if self.before_shuffle.is_some() {
            self.settings.shuffle_mode
        } else {
            2
        };
        let order = self.queue_order();
        let at = order.iter().position(|&id| id == self.selected)?;
        let current = self.queue_group(self.selected, mode);
        let different = |&id: &usize| self.queue_group(id, mode) != current;
        let wrap = self.repeat != girabrani_core::Repeat::Off;
        if step == Step::Next {
            return order[at + 1..].iter().copied().find(different).or_else(|| {
                if wrap {
                    order[..at].iter().copied().find(different)
                } else {
                    None
                }
            });
        }
        let end = order[..at].iter().rposition(different).or_else(|| {
            if wrap {
                order.iter().rposition(different)
            } else {
                None
            }
        })?;
        let previous = self.queue_group(order[end], mode);
        let start = order[..end]
            .iter()
            .rposition(|&id| self.queue_group(id, mode) != previous)
            .map_or(0, |i| i + 1);
        Some(order[start])
    }

    pub(super) fn swipe_cover(&mut self, step: Step, long: bool) {
        if long && let Some(index) = self.adjacent_group(step) {
            self.command(index, self.status.active(), Some(self.resume_at(index)));
        } else {
            self.skip(step);
        }
    }

    pub(super) fn step(&self, step: Step) -> Option<usize> {
        queue_targets_from::<1>(
            &self.queue,
            self.selected,
            self.queue_position(self.selected),
            step,
            self.repeat,
        )[0]
    }

    pub(super) fn skip(&mut self, step: Step) {
        if let Some(index) = self.step(step) {
            self.command(index, self.status.active(), Some(self.resume_at(index)));
        } else if step == Step::Previous {
            self.seek(0);
        }
    }

    pub(super) fn press_skip(&mut self, step: Step) {
        if step == Step::Previous && self.player.elapsed() > girabrani_core::RESTART_THRESHOLD_MS {
            self.seek(0);
        } else {
            self.skip(step);
        }
    }

    pub(super) fn queue_order(&self) -> Vec<usize> {
        if self.queue.is_empty() {
            (0..self.catalog.tracks().len()).collect()
        } else {
            self.queue.clone()
        }
    }

    // A collection command or session restore can replace the order without
    // issuing set_order. Invalidate Home once, without hashing it every frame.
    pub(super) fn replace_queue(&mut self, ids: Vec<usize>) {
        if ids.is_empty() {
            self.placed.clear();
        }
        self.queue = ids;
        self.queue_revision = girabrani_library::next_revision();
        self.queue_cache = Default::default();
    }

    pub(super) fn set_queue(&mut self, ids: Vec<usize>) {
        if let Some(output) = &self.output {
            output.set_order(&ids);
        }
        if ids.is_empty() {
            self.player.queue_playlist = None;
        }
        self.replace_queue(ids);
        #[cfg(not(any(target_os = "ios", target_env = "ohos")))]
        if self.player.has_session {
            super::art::promote(self);
        }
    }

    // Reordering preserves membership, including temporary additions.
    pub(super) fn reorder_queue(&mut self, edit: impl FnOnce(&mut [usize])) {
        let mut ids = self.queue_order();
        edit(&mut ids);
        self.set_queue(ids);
        self.save_settings();
    }

    pub(super) fn toggle_shuffle(&mut self) {
        if self.before_shuffle.is_some() {
            self.restore_queue();
        } else {
            self.shuffle_queue();
        }
    }

    fn shuffle_tracks(&self, ids: &mut [usize], current: Option<usize>) {
        use std::hash::{BuildHasher, RandomState};
        let random = RandomState::new();
        let count = |i: usize| {
            if self.settings.prefer_rare {
                self.play_counts[i]
            } else {
                0
            }
        };
        if self.settings.shuffle_mode == 0 {
            ids.sort_by_cached_key(|&i| (Some(i) != current, count(i), random.hash_one(i)));
            return;
        }
        // Shuffle whole groups, keeping disc/track order within albums. Use
        // the least played song in each group to prioritize unplayed music.
        let group = |i| self.queue_group(i, self.settings.shuffle_mode);
        let mut groups = std::collections::HashMap::new();
        for &id in ids.iter() {
            let key = group(id);
            let entry = groups
                .entry(key)
                .or_insert((count(id), random.hash_one(key)));
            entry.0 = entry.0.min(count(id));
        }
        let first = current.map(group);
        ids.sort_by_cached_key(|&i| {
            let key = group(i);
            let order = (self.settings.shuffle_mode == 2).then(|| super::library::album_order(i));
            (Some(i) != current, Some(key) != first, groups[&key], order)
        });
    }

    pub(super) fn organize_upcoming(
        &mut self,
        sort: Option<girabrani_library::Sort>,
        alternate: bool,
    ) {
        let mut order = self.queue_order();
        let Some(at) = order.iter().position(|&i| i == self.selected) else {
            return;
        };
        if order.len() < at + 3 {
            return;
        }
        self.before_shuffle.get_or_insert_with(|| order.clone());
        let upcoming = &mut order[at + 1..];
        if let Some(sort) = sort {
            self.catalog.sort_rows(
                upcoming,
                sort,
                None,
                &self.ratings,
                &self.pages.years,
                false,
            );
        } else if alternate {
            use std::collections::{BinaryHeap, HashMap, VecDeque};
            let mut groups = HashMap::<_, VecDeque<_>>::new();
            for (pos, &i) in upcoming.iter().enumerate() {
                groups
                    .entry(self.catalog.artist_index(i))
                    .or_default()
                    .push_back((pos, i));
            }
            // Prefer the largest remaining group, retaining play order within each artist.
            let priority = |artist, tracks: &VecDeque<(usize, usize)>| {
                (tracks.len(), std::cmp::Reverse(tracks[0].0), artist)
            };
            let mut heap: BinaryHeap<_> = groups
                .iter()
                .map(|(&a, tracks)| priority(a, tracks))
                .collect();
            let mut previous = self.catalog.artist_index(self.selected);
            for slot in upcoming {
                let first = heap.pop().unwrap();
                let artist = if first.2 == previous && !heap.is_empty() {
                    let other = heap.pop().unwrap();
                    heap.push(first);
                    other.2
                } else {
                    first.2
                };
                let tracks = groups.get_mut(&artist).unwrap();
                *slot = tracks.pop_front().unwrap().1;
                if !tracks.is_empty() {
                    heap.push(priority(artist, tracks));
                }
                previous = artist;
            }
        } else {
            upcoming.reverse();
        }
        self.set_queue(order);
        self.save_settings();
    }

    pub(super) fn affinity(&self, seed: usize) -> impl Fn(usize) -> u8 + '_ {
        let album = girabrani_library::album_key(seed);
        let artist = self.catalog.artist(seed);
        let genre = |i| girabrani_library::local_track(i).and_then(|file| file.genre.as_deref());
        let tag = genre(seed).filter(|g| !g.is_empty());
        move |i| {
            4 * u8::from(artist != "—" && self.catalog.artist(i) == artist)
                + 2 * u8::from(album.title != "—" && girabrani_library::album_key(i) == album)
                + u8::from(tag.is_some() && genre(i) == tag)
        }
    }

    fn similar_tracks(&self, order: &[usize]) -> impl Iterator<Item = (usize, u8)> + '_ {
        let queued: HashSet<_> = order.iter().copied().collect();
        let seed = self.selected;
        let affinity = self.affinity(seed);
        self.library_ids()
            .filter(move |i| !queued.contains(i) && *i != seed)
            .filter_map(move |i| {
                let score = affinity(i);
                (score > 0).then_some((i, score))
            })
    }

    pub(super) fn can_extend_queue(&self, order: &[usize]) -> bool {
        order.len() < self.catalog.tracks().len() && self.similar_tracks(order).next().is_some()
    }

    pub(super) fn extend_queue(&mut self) {
        let mut order = self.queue_order();
        // A large artist or genre can match most of the library. Keep just
        // the best ten, with the least desirable candidate at the root.
        let mut extra = std::collections::BinaryHeap::with_capacity(10);
        for (i, score) in self.similar_tracks(&order) {
            let rank = (
                std::cmp::Reverse((score, self.favorites[i], self.ratings[i])),
                self.play_counts[i],
                i,
            );
            if extra.len() < 10 {
                extra.push(rank);
            } else if let Some(mut worst) = extra.peek_mut()
                && rank < *worst
            {
                *worst = rank;
            }
        }
        if !extra.is_empty() {
            order.extend(extra.into_sorted_vec().into_iter().map(|(_, _, i)| i));
            self.publish_queue_edit(order);
        }
    }

    pub(super) fn clear_upcoming(&mut self) {
        let mut order = self.queue_order();
        let Some(at) = order.iter().position(|&i| i == self.selected) else {
            return;
        };
        order.truncate(at + 1);
        let keep: HashSet<_> = order.iter().copied().collect();
        self.additions.retain(|i| keep.contains(i));
        self.placed.retain(|i| keep.contains(i));
        self.publish_queue_edit(order);
    }

    pub(super) fn shuffle_queue(&mut self) {
        if self.before_shuffle.is_none() {
            self.before_shuffle = Some(self.queue_order());
        }
        let mut ids = self.queue_order();
        self.shuffle_tracks(&mut ids, Some(self.selected));
        self.set_queue(ids);
        self.save_settings();
    }

    pub(super) fn restore_queue(&mut self) {
        if let Some(original) = self.before_shuffle.take() {
            self.set_queue(original);
            self.save_settings();
        }
    }

    fn update_unshuffled_order(&mut self, order: &[usize]) {
        if let Some(original) = &mut self.before_shuffle {
            let mut remaining: HashSet<_> = order.iter().copied().collect();
            original.retain(|id| remaining.remove(id));
            original.extend(order.iter().copied().filter(|id| remaining.contains(id)));
        }
    }

    fn publish_queue_edit(&mut self, order: Vec<usize>) {
        self.update_unshuffled_order(&order);
        self.set_queue(order);
        self.save_settings();
    }

    pub(super) fn insert_next(&mut self, tracks: &[usize]) {
        self.place_in_queue(tracks, false);
    }

    fn placement(&self, tracks: &[usize], last: bool) -> Option<(Vec<usize>, HashSet<usize>)> {
        let mut incoming = HashSet::new();
        let mut order = self.queue_order();
        let tracks = tracks
            .iter()
            .copied()
            .filter(|&id| id != self.selected && incoming.insert(id))
            .collect::<Vec<_>>();
        if tracks.is_empty() {
            return None;
        }
        order.retain(|id| !incoming.contains(id));
        let at = order.iter().position(|&id| id == self.selected)?;
        let position = if last { order.len() } else { at + 1 };
        order.splice(position..position, tracks);
        Some((order, incoming))
    }

    // An explicit drop position takes precedence over automatic enqueue preferences.
    pub(super) fn place_in_queue(&mut self, tracks: &[usize], last: bool) {
        let Some((order, incoming)) = self.placement(tracks, last) else {
            return;
        };
        self.additions.retain(|id| !incoming.contains(id));
        self.placed.extend(incoming);
        self.publish_queue_edit(order);
    }

    /// Play a single result, then continue with the previously upcoming songs.
    /// Send the song and its order together so a rejected request leaves the
    /// queue, its additions and the unshuffled order intact.
    pub(super) fn play_from_queue_search(&mut self, id: usize) -> bool {
        if id == self.selected {
            self.request(id, true);
            return self.status != Status::Failed;
        }
        let Some((order, _)) = self.placement(&[id], false) else {
            return false;
        };
        let position = self.resume_at(id);
        if !self.send_command(id, true, Some(position), &order) {
            self.command_failed();
            return false;
        }
        self.update_unshuffled_order(&order);
        self.replace_queue(order);
        self.sync_playback(id, Status::Buffering, position);
        self.save_settings();
        true
    }

    pub(super) fn shuffle_library(&mut self) {
        self.play_collection(self.library_ids().collect(), true);
    }

    pub(super) fn select_track(&mut self, index: usize, tracks: Option<Vec<usize>>) {
        if self.settings.track_action == 2 {
            self.enqueue(&[index]);
            return;
        }
        let play = !self.settings.pause_on_select;
        if let Some(tracks) = tracks {
            let shuffle = self.settings.keep_shuffle && self.before_shuffle.is_some();
            if self.start_collection(tracks, index, play, None) && shuffle {
                self.shuffle_queue();
            }
        } else {
            self.request(index, play);
        }
        if self.settings.track_action == 1 && self.status != Status::Failed {
            self.pages.clear();
            self.player.expand();
        }
    }

    pub(super) fn enqueue(&mut self, tracks: &[usize]) {
        use std::hash::{BuildHasher, RandomState};
        let mut incoming = HashSet::new();
        let tracks = tracks
            .iter()
            .copied()
            .filter(|&id| (!self.player.has_session || id != self.selected) && incoming.insert(id))
            .collect::<Vec<_>>();
        let Some(&index) = tracks.first() else { return };
        if !self.player.has_session {
            self.start_collection(tracks, index, !self.settings.pause_on_select, None);
            return;
        }
        let mut order = self.queue_order();
        let prior: HashSet<_> = self.additions.iter().copied().collect();
        order.retain(|id| !incoming.contains(id) && !prior.contains(id));
        if self.settings.replace_add {
            self.additions.clear();
        }
        self.additions.retain(|id| !incoming.contains(id));
        self.placed.retain(|id| !incoming.contains(id));
        self.additions.extend(tracks);
        if self.settings.random_add {
            let rng = RandomState::new();
            self.additions.sort_by_key(|id| rng.hash_one(id));
        }
        let start = if self.settings.queue_start == 1 {
            order.len()
        } else {
            order
                .iter()
                .position(|id| *id == self.selected)
                .map_or(order.len(), |n| n + 1)
        };
        order.splice(start..start, self.additions.iter().copied());
        self.publish_queue_edit(order);
        if self.settings.queue_start == 2 {
            self.request(index, true);
        }
    }

    pub(super) fn resume_at(&self, index: usize) -> u32 {
        if self.settings.resume_track && index != self.selected {
            self.resume[index]
        } else {
            0
        }
    }

    pub(super) fn play_collection(&mut self, mut tracks: Vec<usize>, shuffle: bool) -> bool {
        if tracks.is_empty() {
            return false;
        }
        let shuffle = shuffle || (self.settings.keep_shuffle && self.before_shuffle.is_some());
        let original = shuffle.then(|| tracks.clone());
        if shuffle {
            self.shuffle_tracks(&mut tracks, None);
        }
        let first = tracks[0];
        self.start_collection(tracks, first, true, original)
    }

    pub(super) fn start_collection(
        &mut self,
        tracks: Vec<usize>,
        index: usize,
        play: bool,
        original: Option<Vec<usize>>,
    ) -> bool {
        let position = self.resume_at(index);
        if !self.send_command(index, play, Some(position), &tracks) {
            self.command_failed();
            return false;
        }
        self.before_shuffle = original;
        self.additions.clear();
        self.placed.clear();
        self.player.playing_addition = false;
        self.player.queue_playlist = match self.pages.current() {
            Some(super::pages::Route::List(i)) => Some(self.pages.lists[i].name.clone()),
            _ => None,
        };
        self.replace_queue(tracks);
        self.sync_playback(
            index,
            if play {
                Status::Buffering
            } else {
                Status::Paused
            },
            position,
        );
        true
    }

    pub(super) fn request(&mut self, index: usize, play: bool) {
        let position =
            (index != self.selected && self.settings.resume_track).then(|| self.resume_at(index));
        self.command(index, play, position);
    }

    pub(super) fn seek(&mut self, position_ms: u32) {
        #[cfg(youtube_player)]
        if let Some(session) = &self.player.youtube {
            session.seek(position_ms);
            return;
        }
        let target = position_ms.min(girabrani_library::duration_ms(self.selected));
        self.command(self.selected, self.status.active(), Some(target));
    }

    pub(super) fn send_command(
        &self,
        index: usize,
        play: bool,
        position: Option<u32>,
        order: &[usize],
    ) -> bool {
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        if play {
            girabrani_platform::services::close_stream();
        }
        self.output
            .as_ref()
            .is_some_and(|output| output.request_in_order(index, play, position, order))
    }

    fn command_failed(&mut self) {
        // The backend rejected the command before changing tracks.
        let position = self
            .player
            .elapsed()
            .min(girabrani_library::duration_ms(self.selected));
        self.sync_playback(self.selected, Status::Failed, position);
    }

    pub(super) fn command(&mut self, index: usize, play: bool, position: Option<u32>) {
        let order = if self.queue.contains(&index) {
            &self.queue[..]
        } else {
            &[]
        };
        if self.send_command(index, play, position, order) {
            let target = position.unwrap_or_else(|| {
                if self.selected == index {
                    self.player.elapsed()
                } else {
                    0
                }
            });
            let status = if play {
                Status::Buffering
            } else {
                Status::Paused
            };
            self.sync_playback(index, status, target);
        } else {
            self.command_failed();
        }
    }
}

#[cfg(test)]
#[test]
fn shuffle_by_artist_keeps_groups_contiguous_and_current_first() {
    let mut s = State {
        catalog: girabrani_library::Catalog::album(),
        selected: 2,
        ..Default::default()
    };
    s.settings.shuffle_mode = 1;
    s.shuffle_queue();
    assert_eq!(&s.queue[..2], &[2, 0]);
    for pair in s.queue.as_chunks::<2>().0 {
        assert_eq!(s.catalog.artist(pair[0]), s.catalog.artist(pair[1]));
    }
    s.restore_queue();
    assert_eq!(s.queue, (0..8).collect::<Vec<_>>());
}

/// Keep the seek preview in sync with the mini player’s timeline and clock.
pub(crate) fn mini_position(s: &State, total: u32) -> (u32, f32) {
    let value = s
        .player
        .preview
        .unwrap_or_else(|| s.player.elapsed())
        .min(total);
    (value, value as f32 / total.max(1) as f32)
}

#[test]
fn every_queue_move_preserves_membership_and_the_order_of_other_tracks() {
    for len in 0..=32 {
        let order: Vec<_> = (0..len).rev().collect();
        for id in 0..=len {
            for to in 0..=len {
                let mut moved = order.clone();
                move_track(&mut moved, id, to);
                if to >= len || id >= len {
                    assert_eq!(moved, order);
                    continue;
                }
                assert_eq!(moved.remove(to), id);
                assert!(moved.iter().eq(order.iter().filter(|&&i| i != id)));
            }
        }
    }
}

#[test]
fn mini_position_follows_seek_preview_and_handles_unknown_duration() {
    let mut s = State::default();
    for total in [0, 1, 12_000, 60_000, u32::MAX] {
        for preview in [0, 1, 15_000, total, total.saturating_add(1), u32::MAX] {
            s.player.preview = Some(preview);
            let (position, fraction) = mini_position(&s, total);
            assert_eq!(position, preview.min(total));
            assert!((0.0..=1.0).contains(&fraction));
            assert!((fraction as f64 - position as f64 / total.max(1) as f64).abs() < 1e-7);
        }
    }
    s.player.preview = None;
    assert_eq!(mini_position(&s, 60_000), (0, 0.));
}

#[test]
fn mini_progress_fits_under_the_labels_across_layouts() {
    use girabrani_themes::Style;
    let total = girabrani_library::duration_ms(1);
    for (window, scale) in [(320., 1.), (390., 2.), (430., 1.), (960., 1.), (1360., 1.)] {
        let mut rt = crate::tests::album_runtime(window, 840., scale);
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            rt.update(move |s, tx| {
                tx.instant();
                s.style = style;
                s.sync_playback(1, Status::Paused, total / 2);
            });
            rt.frame(0.016);
            let bounds = |key| rt.presented(key).unwrap().0;
            let [x, y, width, height] = bounds("mini-progress");
            let [left, top, w, h] = bounds("dock");
            let [title_x, title_y, title_w, title_h] = bounds("mini-title");
            let [art_x, art_y, art_w, art_h] = bounds("mini-art");
            let [play_x, play_y, play_w, play_h] = bounds("play");
            let [face_x, face_y, face_w, face_h] = bounds("mini-play-face");
            let [actions_x, actions_y, _, _] = bounds("mini-actions");
            let [artist_x, artist_y, artist_w, artist_h] = bounds("mini-artist");
            let [_, _, played, _] = bounds("mini-progress-value");
            let desktop = window >= 960.;
            assert_eq!(rt.find("mini-seek").is_some(), desktop);
            assert_eq!(rt.find("mini-thumb").is_some(), desktop);
            assert_eq!(rt.find("mini-time").is_some(), desktop);
            assert!(rt.find("mini-vinyl").is_none());
            assert_eq!(art_w, art_h);
            assert!(art_x > left && art_y > top && art_y + art_h < top + h);
            assert!(play_w >= look::ACTION_TARGET && play_h >= look::ACTION_TARGET);
            assert_eq!(face_w, face_h);
            assert!(face_w >= 38. && face_w < play_w);
            assert!((face_x + face_w * 0.5 - play_x - play_w * 0.5).abs() <= 1.);
            assert!((face_y + face_h * 0.5 - play_y - play_h * 0.5).abs() <= 1.);
            if desktop {
                let [_, seek_y, _, seek_h] = bounds("mini-seek");
                assert!(seek_h >= 24. && seek_y >= top && seek_y + seek_h <= top + h);
                let [thumb, _, side, _] = bounds("mini-thumb");
                assert!((thumb + side * 0.5 - x - played).abs() <= 1.);
            }
            assert!(
                (played - width * 0.5).abs() <= 1.,
                "{style:?} {window}: {played}/{width}"
            );
            assert!(title_w > 0. && (title_x - x).abs() <= 1.);
            assert!(left < x && x + width <= left + w);
            assert!(top <= title_y && y + height <= top + h);
            assert!(artist_y + artist_h <= y && art_x + art_w < x);
            assert!(x + width < actions_x || y + height < actions_y);
            if let Some(([clock_x, clock_y, clock_w, clock_h], _)) = rt.presented("mini-time") {
                assert!(artist_x + artist_w < clock_x);
                assert!(title_y + title_h <= clock_y && clock_y + clock_h <= y);
                assert!((clock_x + clock_w - x - width).abs() <= 1.);
                assert!((title_w - width).abs() <= 1.);
            }
        }
    }
}

#[test]
fn minimal_player_keeps_separate_controls_and_full_size_artwork() {
    use crate::tests::{album_runtime, tap};
    for (width, height, scale) in [(320., 640., 2.), (393., 852., 1.), (1360., 820., 1.)] {
        for style in crate::settings::STYLES {
            let mut rt = album_runtime(width, height, scale);
            if width == 393. {
                rt.set_safe_area([48., 0., 24., 0.]);
            }
            rt.update(|s, _| {
                s.settings.minimal_player = true;
                s.style = style;
                s.output = Some(crate::Output::new(std::sync::Arc::new(|_, _, _| {})));
                s.replace_queue(vec![1, 4, 2]);
                s.sync_playback(1, Status::Paused, 8_500);
            });
            rt.frame(0.016);
            let bounds = |key| rt.presented(key).unwrap().0;
            let [x, y, w, h] = bounds("dock");
            let [ax, _, aw, _] = bounds("mini-art");
            let [tx, ty, tw, th] = bounds("mini-title");
            let [_, start, _, size] = bounds("viewport");
            assert!(
                (start + size - height).abs() <= 1.,
                "blank dock inset at {width}"
            );
            let desktop = width >= 1000.;
            assert!(aw >= 56. && ax + aw <= tx && tx + tw <= x + w);
            assert!(if desktop { w >= 500. } else { w >= width - 36. });
            assert_eq!(rt.find("mini-seek").is_some(), desktop);
            let mut left = if desktop { tx + tw } else { ax + aw };
            for key in ["previous", "play", "next"] {
                let [bx, by, bw, bh] = bounds(key);
                assert!(
                    bx >= left - 0.5 && bw >= 48. && bh >= 48.,
                    "{key} at {width}"
                );
                assert!(bx + bw <= x + w && by + bh <= y + h);
                assert!(
                    desktop || ty + th <= by + 1.,
                    "{width}: {} vs {by}",
                    ty + th
                );
                left = bx + bw;
            }
            tap(&mut rt, "next");
            assert_eq!(rt.state.selected, 4);
            tap(&mut rt, "previous");
            assert_eq!(rt.state.selected, 1);
            assert!(!rt.state.player.open);
            tap(&mut rt, "mini-art");
            assert!(rt.state.player.open);
            tap(&mut rt, "collapse");
            assert!(!rt.state.player.open);
            tap(&mut rt, "mini-title");
            assert!(rt.state.player.open);
        }
    }
}

#[test]
fn mini_thumb_stays_inside_the_seek_target_at_both_ends() {
    let mut rt = crate::tests::album_runtime(960., 800., 1.);
    for value in [0, girabrani_library::duration_ms(1)] {
        rt.update(move |s, tx| {
            tx.instant();
            s.sync_playback(1, Status::Paused, value);
        });
        rt.frame(0.016);
        let [left, _, width, _] = rt.presented("mini-seek").unwrap().0;
        let [x, _, side, _] = rt.presented("mini-thumb").unwrap().0;
        let edge = if value == 0 {
            left
        } else {
            left + width - side
        };
        assert!((x - edge).abs() <= 1., "{value} ms: {x} vs {edge}");
    }
}

#[test]
fn reversing_the_sheet_returns_the_cover_to_its_mini_player_slot() {
    use girabrani_themes::Style;
    use rune::TouchPhase;
    for style in [Style::Liquid, Style::Material, Style::Miuix] {
        for (window, height, scale, minimal) in [
            (320., 660., 1., false),
            (390., 840., 2., false),
            (430., 920., 1., false),
            (393., 852., 1., true),
            (1440., 900., 1., true),
        ] {
            let mut rt = crate::tests::album_runtime(window, height, scale);
            rt.update(move |s, tx| {
                tx.instant();
                s.style = style;
                s.settings.minimal_player = minimal;
                s.settings.player_view = crate::settings::PlayerView::Classic;
                s.sync_playback(1, Status::Paused, 8500);
            });
            rt.frame(0.016);
            let (x, y) = rt.find("expand").unwrap();
            let (art_x, art_y) = rt.find("mini-art").unwrap();
            rt.set_system_reduced_motion(false);
            rt.touch(1, TouchPhase::Started, x, y, 0.);
            for (step, distance) in [18., 64., 2.].into_iter().enumerate() {
                rt.touch(
                    1,
                    TouchPhase::Moved,
                    x,
                    y - distance,
                    (step + 1) as f64 * 0.1,
                );
                rt.frame(0.016);
                let (left, moved) = rt.find("player-art").unwrap();
                assert!(moved <= art_y + 1., "{style:?} {window}: {moved} > {art_y}");
                if distance == 2. {
                    assert!(
                        (left - art_x).abs() <= 2.,
                        "{style:?} {window}: {left} vs {art_x}"
                    );
                    assert!(
                        (moved - art_y).abs() <= 4.,
                        "{style:?} {window}: {moved} vs {art_y}"
                    );
                }
            }
            rt.touch(1, TouchPhase::Cancelled, x, y, 0.4);
        }
    }
}

pub(super) fn mini_play(layout: Layout, kind: MiniPlay, playing: bool) -> El {
    let symbol = if playing { &PLAYER_PAUSE } else { &PLAYER_PLAY };
    let fill = if kind == MiniPlay::Plain && !layout.own_color() && layout.tint.is_none() {
        layout.primary
    } else {
        layout.accent
    };
    let ink = look::playback_ink(fill);
    let face = el()
        .key("mini-play-face")
        .size(40., 40.)
        .fill(fill)
        .center();
    let face = match kind {
        MiniPlay::Plain => face.radius(20.),
        MiniPlay::Rounded => face.radius(20.).continuous_corners(),
        MiniPlay::Ring => {
            let face = face.radius(if playing { 20. } else { 14. });
            if layout.reduced_motion {
                face
            } else {
                face.motion(rune::Spring::new(0.28, 0.28))
            }
        }
    };
    face.child(look::swapped(symbol, look::ACTION_ICON).color(ink))
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Transport {
    Compact,
    Minimal,
    /// Beside the folded tabs, where only play fits next to the title.
    Small,
    Desktop,
    Expanded,
    Player(f32),
    Fullscreen(f32),
}

const ACTION_GAP: f32 = 8.;
const STACK_GAP: f32 = 4.;
const STACK_INSET: f32 = 8.;

impl DockLayout {
    pub(super) const STACK_HEIGHT: f32 = look::ACTION_TARGET + STACK_GAP;

    // Keep the title, buttons and rail aligned inside the curved right end.
    fn minimal_trailing(self) -> f32 {
        if self.plain_mini {
            6.
        } else {
            self.mini_height * 0.25
        }
    }

    pub(super) fn mini_row(self) -> f32 {
        self.mini_height - if self.stacked { Self::STACK_HEIGHT } else { 0. }
    }

    pub(super) fn wave_width(self) -> f32 {
        if self.cover_only {
            return 1.;
        }
        if self.minimal_rows() {
            let theme = self.mini_theme();
            return (self.width
                - 2. * (self.inset() + theme.art_inset)
                - theme.art_size
                - Layout::MINI_ART_GAP
                - self.minimal_trailing())
            .max(1.);
        }
        let theme = self.mini_theme();
        let actions = match self.transport() {
            _ if self.stacked => 2. * STACK_INSET,
            Transport::Desktop => {
                let buttons = if self.can_toggle_queue { 7. } else { 6. };
                buttons * look::ACTION_TARGET + ACTION_GAP
            }
            Transport::Minimal => {
                let buttons = if self.can_toggle_queue { 4. } else { 3. };
                buttons * look::ACTION_TARGET + ACTION_GAP
            }
            Transport::Small => look::ACTION_TARGET + ACTION_GAP,
            _ => 2. * look::ACTION_TARGET + ACTION_GAP,
        };
        let width = self.width
            - 2. * (self.inset() + theme.art_inset)
            - theme.art_size
            - Layout::MINI_ART_GAP
            - actions;
        width.max(1.)
    }

    fn transport(self) -> Transport {
        if self.small {
            Transport::Small
        } else if self.minimal {
            Transport::Minimal
        } else if self.tab_height == 0. {
            Transport::Desktop
        } else {
            Transport::Compact
        }
    }
}

pub(super) fn buttons(s: &State, layout: Layout, strings: &Strings, transport: Transport) -> El {
    let expanded = !matches!(
        transport,
        Transport::Compact | Transport::Small | Transport::Desktop | Transport::Minimal
    );
    let compact = matches!(transport, Transport::Compact | Transport::Small);
    let plain = matches!(transport, Transport::Fullscreen(_));
    let tokens = layout.tokens();
    let playing = s.transport_playing();
    let can_skip = || {
        #[cfg(youtube_player)]
        if let Some(session) = &s.player.youtube {
            return session.next().is_some();
        }
        s.step(Step::Next).is_some()
    };
    let full = &tokens.player;
    let player = matches!(transport, Transport::Player(_) | Transport::Fullscreen(_));
    let shifts = player && layout.style == girabrani_themes::Style::Material;
    let island = player && layout.style == girabrani_themes::Style::Miuix;
    let (side, play_width, gap) = match transport {
        Transport::Player(width) | Transport::Fullscreen(width) if shifts => {
            // A connected group keeps two narrow seams at every width.
            let span = (width - 6.).min(280.);
            let side = (span * 0.275).max(look::ACTION_TARGET + 3.);
            (side, (span - 2. * side).max(look::ACTION_TARGET), 3.)
        }
        Transport::Player(width) | Transport::Fullscreen(width) if island => {
            let play = (width - 96.).clamp(48., Layout::TRANSPORT_HEIGHT);
            let side = ((width - play) * 0.5).clamp(48., 56.);
            (
                side,
                play,
                ((width - play - 2. * side) * 0.5).clamp(0., 18.),
            )
        }
        Transport::Fullscreen(width) => {
            let side = (width * 0.24).clamp(48., 84.);
            let play = (width * 0.36).clamp(48., 132.);
            (
                side,
                play,
                ((width - play - 2. * side) * 0.5).clamp(0., 36.),
            )
        }
        Transport::Player(width) => {
            let extra = width - 2. * full.side_size - full.play_width;
            (full.side_size, full.play_width, (extra / 2.).clamp(0., 12.))
        }
        Transport::Expanded => (full.side_size, full.play_width, 20.),
        _ => (look::ACTION_TARGET, look::ACTION_TARGET, 0.),
    };
    let bare = layout.inline_buttons();
    // Borrow only the width each neighbour can spare above its touch target.
    let expansion = match layout.pressed_key {
        Some(1) => 2. * (side - look::ACTION_TARGET),
        _ => play_width - look::ACTION_TARGET,
    }
    .clamp(0., 18.);
    let button =
        |key: &'static str, name: &'static str, symbol: &'static Icon, step: Option<Step>| {
            let primary = step.is_none();
            let place = match step {
                Some(Step::Previous) => 0,
                None => 1,
                Some(_) => 2,
            };
            let held = layout.pressed_key == Some(place);
            let grown = match layout.pressed_key {
                _ if !shifts => 0.,
                Some(_) if held => expansion,
                Some(1) => -expansion * 0.5,
                Some(_) if primary => -expansion,
                _ => 0.,
            };
            let mut control = el()
                .size(look::ACTION_TARGET, look::ACTION_TARGET)
                .radius(look::ACTION_TARGET / 2.)
                .key(key);
            let glyph = if transport == Transport::Minimal {
                let (symbol, size) = match step {
                    Some(Step::Previous) => (&SKIP_BACK, 25.),
                    Some(_) => (&SKIP_FORWARD, 25.),
                    None if playing => (&PLAYER_PAUSE, 30.),
                    None => (&PLAYER_PLAY, 30.),
                };
                look::swapped(symbol, size).color(layout.primary)
            } else if expanded {
                control = control.key(format!("player-{key}"));
                let symbol = match step {
                    Some(Step::Previous) => &SKIP_BACK,
                    Some(Step::Next | Step::Ended) => &SKIP_FORWARD,
                    None if playing => &PLAYER_PAUSE,
                    None => &PLAYER_PLAY,
                };
                if shifts || island {
                    let width = if primary { play_width } else { side };
                    let (face, ink) = layout.player_transport_key(
                        control,
                        width + grown,
                        place,
                        playing,
                        s.player_cover(),
                    );
                    control = face;
                    let size = if primary { 36. } else { 27. };
                    look::swapped(symbol, size).color(ink)
                } else {
                    control = if bare {
                        let width = if primary { play_width } else { side };
                        let height = if plain { 64. } else { width };
                        control.size(width, height).radius(height / 2.)
                    } else if plain {
                        layout.fullscreen_button(
                            control,
                            if primary { play_width } else { side },
                            primary,
                        )
                    } else if primary {
                        control
                            .size(play_width, full.side_size.max(60.0))
                            .radius(full.play_radius)
                    } else {
                        control.size(side, side).radius(side / 2.0)
                    };
                    let filled = primary && (plain || full.play_fill);
                    if !bare && !plain {
                        if full.immersive && primary {
                            control = control.size(play_width, play_width);
                        }
                        control = control.fill(layout.accent.alpha(if filled {
                            1.
                        } else {
                            full.side_fill
                        }));
                        if primary {
                            control = layout.play_button(control, full.play_radius);
                        }
                    }
                    let size = if plain {
                        if primary { 34. } else { 23. }
                    } else if primary {
                        full.play_icon
                    } else if full.immersive {
                        30.
                    } else {
                        24.
                    };
                    look::swapped(symbol, size).color(
                        if bare || (full.immersive && layout.player_blur > 0.) {
                            layout.primary
                        } else if primary && plain {
                            Color::BLACK
                        } else if filled || (primary && full.immersive && !layout.metal) {
                            layout.background
                        } else {
                            layout.primary
                        },
                    )
                }
            } else if primary {
                mini_play(layout, tokens.dock.play, playing)
            } else if transport == Transport::Compact && tokens.dock.play == MiniPlay::Ring {
                // Echo the rounded trailing key of the expanded Material player.
                el().size(44., 40.)
                    .corners([9., 20., 20., 9.])
                    .fill(layout.accent.alpha(if layout.dark { 0.14 } else { 0.10 }))
                    .center()
                    .child(rune::icon(symbol, 22.).color(layout.accent))
            } else if tokens.dock.play == MiniPlay::Plain
                || (transport == Transport::Desktop && s.youtube_active())
            {
                let symbol = if step == Some(Step::Previous) {
                    &SKIP_BACK
                } else {
                    &SKIP_FORWARD
                };
                look::swapped(symbol, if compact { 22. } else { 23. }).color(layout.primary)
            } else {
                look::swapped(symbol, look::ACTION_ICON).color(layout.primary)
            };
            if matches!(transport, Transport::Desktop | Transport::Minimal) {
                control = control.hover_fill(layout.primary.alpha(0.09));
            }
            if shifts {
                control = control.on_pressing_change(move |s: &mut State, pressing, _| {
                    if pressing {
                        s.pressed_key = Some(place);
                    } else if s.pressed_key == Some(place) {
                        s.pressed_key = None;
                    }
                });
            }
            let control = control
                .center()
                .role("button")
                .label(name)
                .focusable(true)
                .tab_always(s.youtube_active())
                .press_on_return()
                .disabled(step == Some(Step::Next) && !can_skip())
                .press_fill(layout.accent.alpha(0.17))
                .press_scale(if shifts {
                    1.
                } else if expanded && full.immersive {
                    0.96
                } else {
                    0.91
                })
                .press_scale_snap_reduced_motion(true)
                .mount_whole()
                .on_press(move |s: &mut State| s.transport_press(step))
                .child(glyph);
            layout.press_lens(control)
        };
    let mut actions = row().gap(gap).center_y();
    if !compact {
        actions = actions.child(button(
            "previous",
            strings.previous,
            &PREVIOUS,
            Some(Step::Previous),
        ));
    }
    let mut actions = actions.child(button(
        "play",
        if playing { strings.pause } else { strings.play },
        if playing { &PAUSE } else { &PLAY },
        None,
    ));
    if transport != Transport::Small {
        let next = button("next", strings.next, &NEXT, Some(Step::Next));
        actions = actions.child(
            if transport == Transport::Compact && layout.inline_buttons() {
                // Next fits only once the right end of the player has expanded.
                crate::navigation::DockScroll::reveal(
                    el().key("next-slot").size(side, side).child(next),
                    0.90,
                )
            } else {
                next
            },
        );
    }
    if transport != Transport::Desktop || s.youtube_active() {
        return actions;
    }
    let (shuffle, repeat) = player::playback_modes(s, layout, strings, "mini");
    let favorite = player::current_favorite("mini-favorite", s, layout, strings);
    let hover = layout.primary.alpha(0.09);
    row()
        .center_y()
        .child(layout.press_lens(favorite.hover_fill(hover)))
        .child(shuffle.hover_fill(hover))
        .child(actions)
        .child(repeat.hover_fill(hover))
}

fn dock_buttons(s: &State, dock: DockLayout, strings: &Strings) -> El {
    let actions = buttons(s, dock.layout, strings, dock.transport());
    if !dock.can_toggle_queue || s.youtube_active() {
        return actions;
    }
    actions.child(
        dock.layout
            .press_lens(crate::desktop::toggle(s, dock.layout, strings)),
    )
}

fn caption<'a>(s: &'a State, strings: &'a Strings) -> &'a str {
    if s.status == Status::Failed {
        strings.failed
    } else {
        s.playback_credit(s.selected)
    }
}

pub(crate) fn current_credit<'a>(
    s: &'a State,
    strings: &'a Strings,
) -> (&'a str, std::borrow::Cow<'a, str>) {
    let track = &s.catalog.tracks()[s.selected];
    let (title, artist) = player::song_credit(&track.title, s.playback_credit(s.selected));
    if s.status == Status::Failed {
        (title, strings.failed.into())
    } else {
        (title, artist)
    }
}

fn mini_labels(layout: Layout, title: &str, credit: El) -> El {
    col()
        .w_full()
        .min_w(0.)
        .gap(1.)
        .child(layout.mini_title(title).key("mini-title"))
        .child(credit)
}

// Only the sleeve and this line travel on a track swipe. The three
// transport keys below it have independent, stationary 48 pt targets.
fn minimal_line(dock: DockLayout, title: &str, credit: &str) -> El {
    let layout = dock.layout;
    let line = if credit.is_empty() {
        title.to_owned()
    } else {
        format!("{title} · {credit}")
    };
    col()
        .grow(1.)
        .min_w(0.)
        .pb(look::ACTION_TARGET - 4.)
        .pr(dock.minimal_trailing())
        .child(
            Layout::player_text(&line, 16. * layout.scale, 630., layout.primary)
                .key("mini-title")
                .w_full()
                .align(rune::Align::Center)
                .truncate(),
        )
}

fn minimal_controls(s: &State, dock: DockLayout, strings: &Strings) -> El {
    let theme = dock.mini_theme();
    let start = theme.art_inset + theme.art_size + Layout::MINI_ART_GAP;
    let right = theme.art_inset + dock.minimal_trailing();
    let bottom = if dock.plain_mini { 2. } else { 9. };
    let actions = dock_buttons(s, dock, strings).w_full().justify_between();
    let total = girabrani_library::duration_ms(s.selected);
    el().absolute(0., 0.)
        .w_full()
        .h_full()
        .child(
            el().pin(Some(start), None, Some(right), Some(5.))
                .h(look::ACTION_TARGET)
                .child(actions),
        )
        .children((total > 0).then(|| {
            let (_, fraction) = mini_position(s, total);
            el().pin(Some(start), None, Some(right), Some(bottom))
                .inert()
                .child(dock.layout.mini_progress(fraction, false))
        }))
}

fn mini_info(s: &State, dock: DockLayout, strings: &Strings, lifting: bool) -> El {
    let layout = dock.layout;
    let (title, artist) = current_credit(s, strings);
    if dock.minimal_rows() {
        return minimal_line(dock, title, &artist);
    }
    let desktop = dock.tab_height == 0.;
    let total = girabrani_library::duration_ms(s.selected);
    let (value, fraction) = mini_position(s, total);
    let ink = dock.ink(layout.secondary);
    let artist = layout.mini_artist(&artist, ink).key("mini-artist");
    // Keep the entire first line for the title. The desktop clock shares
    // the artist's baseline and reserves the longest stamp as playback advances.
    let credit = if desktop && total > 0 {
        let width = dock.wave_width() / layout.scale;
        let span = if total >= 3_600_000 { 62. } else { 40. };
        let clock = (width >= 88. + span).then(|| {
            let mut stamp = player::total_time(value / 1000);
            let span = if width >= 104. + 2. * span {
                stamp.push_str(" / ");
                stamp.push_str(&player::total_time(total / 1000));
                2. * span + 10.
            } else {
                span
            };
            Layout::player_text(&stamp, 12. * layout.scale, 560., ink)
                .key("mini-time")
                .w(span * layout.scale)
                .align(rune::Align::End)
                .truncate()
        });
        row()
            .w_full()
            .gap(8.)
            .items_end()
            .child(artist.min_w(0.).grow(1.))
            .children(clock)
    } else {
        artist
    };
    // The strip owns the transition, including the cover and progress bar.
    let meta = mini_labels(layout, title, credit).transition(rune::Transition::none());
    let labels = if lifting {
        meta
    } else {
        meta.key(format!("mini-song-{}", s.selected))
    };
    let progress = layout.mini_progress(fraction, desktop && total > 0);
    let rail = if desktop {
        player::seek_slider("mini-seek", strings, value, total)
            .claims_drag_axis(true)
            .h(24.)
            .center()
            .child(progress)
    } else {
        progress.mt(5.)
    };
    col().grow(1.).min_w(0.).child(labels).child(rail)
}

// During lift the cover is painted by the sheet. Leave room for its moving
// right edge and keep the same metadata and transport aligned beside it.
pub(super) fn lifted_transport(
    s: &State,
    dock: DockLayout,
    strings: &Strings,
    edge: f32,
    panel_header: bool,
) -> El {
    let layout = dock.layout;
    let theme = dock.mini_theme();
    let info = if panel_header {
        el().grow(1.).min_h(40. * layout.scale)
    } else {
        mini_info(s, dock, strings, true)
    };
    let start = edge + Layout::MINI_ART_GAP;
    if dock.minimal_rows() {
        return row()
            .h(dock.mini_height)
            .center_y()
            .pl(start)
            .pr(theme.art_inset)
            .child(info)
            .child(minimal_controls(s, dock, strings))
            .inert();
    }
    let actions = dock_buttons(s, dock, strings);
    let panel = if dock.stacked {
        col()
            .center()
            .pl(theme.art_inset)
            .gap(STACK_GAP)
            .child(
                row()
                    .w_full()
                    .center_y()
                    .pl(start - theme.art_inset)
                    .pr(STACK_INSET)
                    .h(dock.mini_row() - 2. * theme.art_inset)
                    .child(info),
            )
            .child(actions)
    } else {
        row()
            .center_y()
            .pl(start)
            .gap(ACTION_GAP)
            .child(info)
            .child(actions)
    };
    panel.h(dock.mini_height).pr(theme.art_inset).inert()
}

pub(super) struct MiniSwipe {
    song: usize,
    width: f32,
    pub(super) neighbors: [Option<usize>; 2],
    pub(super) offset: rune::Live<[f32; 2]>,
    settle: Option<f64>,
    arrival: Option<(usize, f32)>,
}

impl MiniSwipe {
    fn start(s: &State, width: f32) -> Self {
        let neighbors = [Step::Previous, Step::Next].map(|step| {
            s.step(step)
                .filter(|&i| i != s.selected && i < s.catalog.tracks().len())
        });
        Self {
            song: s.selected,
            width: width.max(1.),
            neighbors,
            offset: rune::Live::new([0.; 2]),
            settle: None,
            arrival: None,
        }
    }

    fn follow(&self, dx: f32) {
        let x = if self.neighbors[usize::from(dx < 0.)].is_some() {
            (dx * 1.5).clamp(-self.width, self.width)
        } else {
            (dx * 0.32).clamp(-40., 40.)
        };
        self.offset.snap([x, 0.]);
    }

    fn bind(&self, mut strip: El, s: &State, dock: DockLayout) -> El {
        let l = dock.layout;
        let theme = dock.mini_theme();
        let inset = if dock.stacked { STACK_INSET } else { 0. };
        for (neighbor, direction, key) in [
            (self.neighbors[0], -1., "mini-previous"),
            (self.neighbors[1], 1., "mini-next"),
        ] {
            let Some(i) = neighbor else { continue };
            let Some(track) = s.catalog.tracks().get(i) else {
                continue;
            };
            let cover = s.cover_id(i);
            let art = el()
                .size(theme.art_size, theme.art_size)
                .corners(theme.art_corners)
                .pixels(super::art::sleeve(cover));
            if dock.cover_only {
                strip = strip.child(art.key(key).absolute(direction * self.width, 0.).inert());
                continue;
            }
            let (title, credit) = player::song_credit(&track.title, s.playback_credit(i));
            let labels = if dock.minimal_rows() {
                minimal_line(dock, title, &credit)
            } else {
                let total = girabrani_library::duration_ms(i);
                let fraction = s.resume_at(i).min(total) as f32 / total.max(1) as f32;
                col()
                    .min_w(0.)
                    .grow(1.)
                    .child(mini_labels(
                        l,
                        title,
                        l.mini_artist(&credit, dock.ink(l.secondary)),
                    ))
                    .child(l.mini_progress(fraction, false).mt(5.))
            };
            let preview = row()
                .key(key)
                .mount_whole()
                .transition(rune::Transition::none())
                .absolute(direction * self.width, 0.)
                .w(self.width - 2. * inset)
                .h_full()
                .center_y()
                .gap(Layout::MINI_ART_GAP)
                .inert();
            strip = strip.child(preview.child(art).child(labels));
        }
        strip.live_offset(self.offset.smooth(dock.motion))
    }
}

pub(super) fn finish_swipe(s: &mut State, now: f64) -> bool {
    if s.mini_swipe
        .as_ref()
        .is_some_and(|swipe| swipe.settle.is_some_and(|end| now >= end))
    {
        s.mini_swipe = None;
        return true;
    }
    false
}

pub(super) fn transport(s: &State, dock: DockLayout, strings: &Strings, lifted: bool) -> El {
    let playback = dock.layout.playback(s);
    let dock = DockLayout {
        layout: playback.unwrap_or(dock.layout),
        ..dock
    };
    let theme = dock.mini_theme();
    let track = &s.catalog.tracks()[s.selected];
    let caption = caption(s, strings);
    // Use the same cached image for the dock and sheet so first lift doesn't
    // need to decode and upload a new texture.
    let cover_id = s.cover_id(s.selected);
    // While the sleeve travels left the rest of the strip has no room yet.
    let reveal = |element| {
        if s.settings.fold_to_cover && dock.shrinks() && dock.motion != rune::Spring::NONE {
            crate::navigation::DockScroll::after_cover_unfold(element)
        } else {
            element
        }
    };
    let cover = el()
        .pixels(&super::art::player_image(cover_id))
        .key("mini-art")
        .size(theme.art_size, theme.art_size)
        .corners(theme.art_corners);
    // Keep the hit target and the clip stationary while the track slides.
    let mut sliding = row()
        .key(format!("mini-strip-{}", s.selected))
        .w_full()
        .center_y()
        .gap(Layout::MINI_ART_GAP)
        .child(cover)
        .children((!dock.cover_only).then(|| reveal(mini_info(s, dock, strings, false))));
    let mut entry = None;
    if let Some(swipe) = &s.mini_swipe {
        if let Some((track, offset)) = swipe.arrival {
            entry = (track == s.selected).then_some(offset);
        } else if swipe.song == s.selected {
            sliding = swipe.bind(sliding, s, dock);
        }
    }
    // Finish a swipe from the exact position of the preview. A button or
    // automatic skip gets a small entrance without moving the controls.
    let reduced = lifted || dock.motion == rune::Spring::NONE;
    let (effect, opacity) = match entry {
        Some(x) => (rune::Transition::offset(x, 0.), 1.),
        None => (rune::Transition::offset(5., 0.), 0.78),
    };
    let sliding = look::mini_incoming(sliding, effect, opacity, reduced);
    let [top, _, _, bottom] = theme.art_corners;
    let mut info = row()
        .key("expand")
        .role("button")
        .focusable(true)
        .press_on_return()
        .label(format!("{}, {}, {}", strings.expand, track.title, caption))
        .a11y_action("previous", strings.previous, |s: &mut State, _| {
            s.press_skip(Step::Previous)
        })
        .a11y_action("next", strings.next, |s: &mut State, _| s.skip(Step::Next))
        .on_press(|s: &mut State, tx: &mut rune::Tx| {
            tx.blur();
            s.player.expand();
        })
        .center_y()
        .clip_corners(if dock.cover_only {
            theme.art_corners
        } else {
            [top, 0., 0., bottom]
        })
        .press_scale(0.98)
        .press_scale_snap_reduced_motion(true)
        .opacity(if lifted { 0. } else { 1. })
        .opacity_motion(rune::Spring::NONE)
        .child(sliding);
    let panel = if dock.stacked {
        info = info
            .w_full()
            .h(dock.mini_row() - 2. * theme.art_inset)
            .px(STACK_INSET);
        col().center().gap(STACK_GAP)
    } else {
        info = info.grow(1.0).min_w(0.0);
        row().center_y().gap(ACTION_GAP)
    };
    let panel = if dock.minimal_rows() {
        panel.px(theme.art_inset)
    } else {
        panel.padding(theme.art_inset)
    };
    let panel = panel
        .w_full()
        .h(dock.mini_height)
        .key("dock")
        .claims_drag_axis(true)
        .touch_drag_axis(true)
        .drag_threshold(10.0)
        .on_drag(move |s: &mut State, drag, tx| {
            let animated = dock.motion != rune::Spring::NONE && dock.tab_height > 0.;
            if drag.phase == rune::Phase::Down && animated {
                let dx = drag.dx;
                tx.read_layout("expand", move |s: &mut State, rect, _| {
                    if let Some([_, _, width, _]) = rect {
                        let swipe = MiniSwipe::start(s, width);
                        swipe.follow(dx);
                        s.mini_swipe = Some(swipe);
                    }
                });
                return;
            }
            if drag.phase != rune::Phase::Up {
                if let Some(swipe) = &s.mini_swipe {
                    swipe.follow(drag.dx);
                }
                tx.live_only();
                return;
            }
            let fling = drag.velocity()[0] * drag.dx.signum() > 500.0;
            let next = drag.dx < 0.;
            let step = if next { Step::Next } else { Step::Previous };
            let valid = s.mini_swipe.as_ref().is_none_or(|swipe| {
                swipe.song == s.selected
                    && swipe.neighbors[usize::from(next)]
                        == s.step(step).filter(|&i| i != s.selected)
            });
            let skip = valid && !drag.cancelled() && (drag.dx.abs() > drag.w * 0.25 || fling);
            if skip {
                s.skip(step);
            } else {
                tx.live_only();
            }
            if let Some(swipe) = &mut s.mini_swipe {
                if skip && swipe.song != s.selected {
                    // Both neighbours may be the same song in a two-track loop.
                    // Keep the side the listener actually pulled into view.
                    let distance = if next { swipe.width } else { -swipe.width };
                    swipe.arrival = Some((s.selected, distance + swipe.offset.get()[0]));
                } else {
                    swipe.offset.set([0.; 2]);
                }
                let end = tx.clock() + 0.4;
                swipe.settle = Some(end);
                tx.wake_at(end);
            }
        })
        .child(info)
        .children((!dock.cover_only).then(|| {
            let actions = if dock.minimal_rows() {
                minimal_controls(s, dock, strings)
            } else {
                dock_buttons(s, dock, strings)
            };
            reveal(actions)
                .key("mini-actions")
                .opacity(if lifted { 0. } else { 1. })
                .opacity_motion(rune::Spring::NONE)
        }));
    let radius = theme.mini_radius.min(dock.mini_height / 2.);
    dock.mini_surface(panel, radius, playback.map(|l| l.background))
}

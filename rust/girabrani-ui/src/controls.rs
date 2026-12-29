use super::navigation::DockLayout;
use super::{Layout, State, look, player, strings::Strings};
use girabrani_core::Step;
use girabrani_platform::{Status, queue_target};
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
        queue_target(&self.queue, self.selected, step, self.repeat)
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

    pub(super) fn displayed_queue(&self) -> Vec<usize> {
        let mut ids = self.queue_order();
        if self.settings.current_first
            && let Some(at) = ids.iter().position(|&i| i == self.selected)
        {
            ids.rotate_left(at);
        }
        ids
    }

    // A collection command or session restore can replace the order without
    // issuing set_order. Invalidate Home once, without hashing it every frame.
    pub(super) fn replace_queue(&mut self, ids: Vec<usize>) {
        self.queue = ids;
        self.queue_revision = girabrani_library::next_revision();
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
        let mut extra: Vec<_> = self.similar_tracks(&order).collect();
        if !extra.is_empty() {
            extra.sort_unstable_by_key(|&(i, score)| {
                (
                    std::cmp::Reverse((score, self.favorites[i], self.ratings[i])),
                    self.play_counts[i],
                    i,
                )
            });
            order.extend(extra.into_iter().take(10).map(|(i, _)| i));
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

    fn publish_queue_edit(&mut self, order: Vec<usize>) {
        if let Some(original) = &mut self.before_shuffle {
            let mut remaining: HashSet<_> = order.iter().copied().collect();
            original.retain(|id| remaining.remove(id));
            original.extend(order.iter().copied().filter(|id| remaining.contains(id)));
        }
        self.set_queue(order);
        self.save_settings();
    }

    pub(super) fn insert_next(&mut self, tracks: &[usize]) {
        self.place_in_queue(tracks, false);
    }

    // An explicit drop position takes precedence over automatic enqueue preferences.
    pub(super) fn place_in_queue(&mut self, tracks: &[usize], last: bool) {
        let mut incoming = HashSet::new();
        let mut order = self.queue_order();
        let tracks = tracks
            .iter()
            .copied()
            .filter(|&id| id != self.selected && incoming.insert(id))
            .collect::<Vec<_>>();
        if tracks.is_empty() {
            return;
        }
        order.retain(|id| !incoming.contains(id));
        let Some(at) = order.iter().position(|&id| id == self.selected) else {
            return;
        };
        self.additions.retain(|id| !incoming.contains(id));
        let position = if last { order.len() } else { at + 1 };
        order.splice(position..position, tracks);
        self.publish_queue_edit(order);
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

    fn resume_at(&self, index: usize) -> u32 {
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
        #[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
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

/// Show the seek preview in the clock, waveform and progress ring.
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

fn mini_play(s: &State, layout: Layout, symbol: &'static Icon) -> El {
    use std::f32::consts::{FRAC_PI_2, TAU};
    let tokens = layout.tokens();
    match tokens.dock.play {
        MiniPlay::Plain => look::swapped(symbol, 25.0).color(layout.primary),
        MiniPlay::Rounded => el()
            .size(46.0, 46.0)
            .radius(16.0)
            .continuous_corners()
            .fill(layout.primary.alpha(0.08))
            .center()
            .child(look::swapped(symbol, 26.0).color(layout.primary)),
        MiniPlay::Ring => {
            let track = rune::Path::arc([24.0, 24.0], 21.5, -FRAC_PI_2, TAU - FRAC_PI_2);
            let mut ring = rune::Shape::new().stroke_path(
                &track,
                3.0,
                rune::LineCap::Round,
                layout.accent.alpha(0.16),
            );
            let (_, amount) = mini_position(s, girabrani_library::duration_ms(s.selected));
            if amount > 0.0 {
                let arc = rune::Path::arc([24.0, 24.0], 21.5, -FRAC_PI_2, TAU * amount - FRAC_PI_2);
                ring = ring.stroke_path(&arc, 3.0, rune::LineCap::Round, layout.accent);
            }
            el().size(48.0, 48.0).shape(ring).center().child(
                el().size(36.0, 36.0)
                    .radius(18.0)
                    .fill(layout.accent)
                    .center()
                    .child(look::swapped(symbol, 20.0).color(Color::srgb(tokens.background))),
            )
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Transport {
    Compact,
    /// Beside the folded tabs, where only play fits next to the title.
    Small,
    Desktop,
    Expanded,
    Player(f32),
    Fullscreen(f32),
}

impl DockLayout {
    /// How far the record stands out of the mini-player's sleeve.
    fn peek(self) -> f32 {
        if self.cover_only || !self.layout.show_vinyl {
            return 0.;
        }
        (self.mini_theme().art_size * 0.24).round()
    }

    pub(super) fn wave_width(self) -> f32 {
        if self.cover_only {
            return 1.;
        }
        let theme = self.mini_theme();
        let actions = match self.transport() {
            _ if self.stacked => 16., // Extra padding around the stacked title.
            Transport::Desktop => 7. * 48. + 6.,
            Transport::Small => 48.,
            _ => 2. * 48. + 6.,
        };
        let width = self.width
            - 2. * (self.inset() + theme.art_inset)
            - theme.art_size
            - self.peek()
            - 10.
            - actions;
        width.max(1.)
    }

    fn transport(self) -> Transport {
        if self.tab_height == 0. {
            Transport::Desktop
        } else if self.small {
            Transport::Small
        } else {
            Transport::Compact
        }
    }
}

pub(super) fn buttons(s: &State, layout: Layout, strings: &Strings, transport: Transport) -> El {
    let expanded = !matches!(
        transport,
        Transport::Compact | Transport::Small | Transport::Desktop
    );
    let compact = matches!(transport, Transport::Compact | Transport::Small);
    let plain = matches!(transport, Transport::Fullscreen(_));
    let tokens = layout.tokens();
    let playing = s.transport_playing();
    let can_skip = || {
        #[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
        if let Some(session) = &s.player.youtube {
            return session.next().is_some();
        }
        s.step(Step::Next).is_some()
    };
    let full = &tokens.player;
    let (side, play_width, gap) = match transport {
        Transport::Fullscreen(width) => {
            let side = (width * 0.24).clamp(48., 84.);
            let play = (width * 0.36).clamp(48., 132.);
            (
                side,
                play,
                ((width - play - 2. * side) * 0.5).clamp(0., 36.),
            )
        }
        Transport::Player(width) if full.immersive => {
            let extra = width - 2. * full.side_size - full.play_width;
            (full.side_size, full.play_width, (extra / 2.).clamp(0., 12.))
        }
        Transport::Player(width) => {
            let max = full.side_size * 2. + full.play_width;
            let buttons = (width - 8.).min(max);
            let side = (buttons * full.side_size / max).max(48.);
            (side, (buttons - 2. * side).max(48.), 4.)
        }
        Transport::Expanded => (full.side_size, full.play_width, 20.),
        _ => (48., 48., 0.),
    };
    let bare = transport != Transport::Desktop && layout.inline_buttons();
    // Material keys give way to the one under the finger, and Play changes shape with the music.
    let shifts = layout.style == girabrani_themes::Style::Material
        && matches!(transport, Transport::Player(_) | Transport::Fullscreen(_));
    let button = |key: &'static str,
                  name: &'static str,
                  symbol: &'static Icon,
                  step: Option<Step>| {
        let primary = step.is_none();
        let place = match step {
            Some(Step::Previous) => 0,
            None => 1,
            Some(_) => 2,
        };
        let held = layout.pressed_key == Some(place);
        let grown = match layout.pressed_key {
            _ if !shifts => 0.,
            Some(_) if held => 18.,
            Some(1) => -9.,
            Some(_) if primary => -18.,
            _ => 0.,
        };
        let mut control = el().size(48.0, 48.0).radius(24.0).key(key);
        let glyph = if expanded {
            control = control.key(format!("player-{key}"));
            control = if bare {
                let width = if primary { play_width } else { side };
                let height = if plain { 64. } else { width };
                control.size(width, height).radius(height / 2.)
            } else if plain {
                layout.fullscreen_button(control, if primary { play_width } else { side }, primary)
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
                control =
                    control.fill(
                        layout
                            .accent
                            .alpha(if filled { 1. } else { full.side_fill }),
                    );
                if primary {
                    control = layout.play_button(control, full.play_radius);
                }
            }
            let symbol = match step {
                Some(Step::Previous) => &SKIP_BACK,
                Some(Step::Next | Step::Ended) => &SKIP_FORWARD,
                None if playing => &PLAYER_PAUSE,
                None => &PLAYER_PLAY,
            };
            let size = if plain {
                if primary { 34. } else { 23. }
            } else if primary {
                full.play_icon
            } else if full.immersive {
                30.
            } else {
                24.
            };
            let mut tone = None;
            if shifts {
                let (width, height) = if primary {
                    (play_width, if plain { 64. } else { 60_f32.max(side) })
                } else {
                    (side, if plain { 64. } else { side })
                };
                let radius = if held {
                    15.
                } else if primary && playing {
                    20.
                } else {
                    height / 2.
                };
                // Paused, the key is lit. Playing, it steps back into the picture.
                let (fill, ink) = if !primary {
                    layout.key_tone()
                } else if playing {
                    let away = if layout.dark {
                        Color::BLACK
                    } else {
                        Color::WHITE
                    };
                    let quiet = layout.accent.mix(away, 0.62);
                    (quiet.alpha(0.5), layout.primary)
                } else {
                    let ink = if layout.dark {
                        layout.key_tone().1
                    } else {
                        layout.background
                    };
                    (layout.accent.alpha(0.8), ink)
                };
                control = el()
                    .key(format!("player-{key}"))
                    .size(width + grown, height)
                    .motion(rune::Spring::new(0.34, 0.28));
                control = layout.tonal_glass(control, radius, fill);
                tone = Some(ink);
            }
            look::swapped(symbol, size).color(if let Some(ink) = tone {
                ink
            } else if bare {
                layout.primary
            } else if primary && plain {
                Color::BLACK
            } else if filled || (primary && full.immersive && !layout.metal) {
                layout.background
            } else {
                layout.primary
            })
        } else if transport == Transport::Desktop
            && (tokens.dock.play == MiniPlay::Plain || s.youtube_active())
        {
            if primary {
                el().size(42., 42.)
                    .radius(21.)
                    .center()
                    .fill(layout.primary)
                    .child(
                        look::swapped(if playing { &PLAYER_PAUSE } else { &PLAYER_PLAY }, 25.)
                            .color(layout.background),
                    )
            } else {
                look::swapped(
                    if step == Some(Step::Previous) {
                        &SKIP_BACK
                    } else {
                        &SKIP_FORWARD
                    },
                    23.,
                )
                .color(layout.primary)
            }
        } else if compact && tokens.dock.play == MiniPlay::Plain {
            let symbol = if !primary {
                &SKIP_FORWARD
            } else if playing {
                &PLAYER_PAUSE
            } else {
                &PLAYER_PLAY
            };
            if primary && !bare {
                let face = el()
                    .size(38., 38.)
                    .radius(19.)
                    .center()
                    .fill(layout.primary);
                face.child(look::swapped(symbol, 22.).color(layout.background))
            } else {
                look::swapped(symbol, if primary { 25. } else { 22. }).color(layout.primary)
            }
        } else if primary {
            mini_play(s, layout, symbol)
        } else {
            look::swapped(symbol, 24.0).color(layout.primary)
        };
        if transport == Transport::Desktop {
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
        .child(favorite.hover_fill(hover))
        .child(shuffle.hover_fill(hover))
        .child(actions)
        .child(repeat.hover_fill(hover))
}

fn dock_buttons(s: &State, dock: DockLayout, strings: &Strings) -> El {
    let actions = buttons(s, dock.layout, strings, dock.transport());
    if dock.transport() != Transport::Desktop || s.youtube_active() {
        return actions;
    }
    actions.child(crate::desktop::toggle(s, dock.layout, strings))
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

fn mini_info(s: &State, dock: DockLayout, strings: &Strings) -> El {
    let layout = dock.layout;
    let desktop = dock.transport() == Transport::Desktop;
    let total = girabrani_library::duration_ms(s.selected);
    let (value, fraction) = mini_position(s, total);
    let stamp = player::time(value / 1000);
    let ink = dock.ink(layout.secondary);
    let (title, artist) = current_credit(s, strings);
    let mut title = row().w_full().center_y().gap(6.).child(
        Layout::player_text(
            title,
            if desktop { 16. } else { 15. } * layout.scale,
            680.,
            layout.primary,
        )
        .min_w(0.)
        .grow(1.)
        .truncate(),
    );
    if !desktop && dock.wave_width() > 116. * layout.scale && total > 0 {
        title = title.child(Layout::player_text(&stamp, 12. * layout.scale, 560., ink));
    }
    let meta = look::arriving(col(), "mini-song", s.selected)
        .grow(1.0)
        .min_w(0.0)
        .gap(1.0)
        .child(title)
        .child(Layout::player_text(&artist, 13. * layout.scale, 480., ink).truncate());
    if desktop {
        let stamp = format!("{} / {}", stamp, player::time(total / 1000));
        let labels = row()
            .w_full()
            .gap(8.)
            .center_y()
            .child(meta)
            .child(Layout::player_text(
                &stamp,
                12. * layout.scale,
                490.,
                dock.ink(layout.secondary),
            ));
        let seek = player::seek_slider(strings, value, total)
            .key("mini-seek")
            .disabled(total == 0)
            .claims_drag_axis(true)
            .h(20.)
            .center()
            .child(
                row()
                    .w_full()
                    .center_y()
                    .inert()
                    .child(el().grow(fraction).h(5.).radius(2.5).fill(layout.accent))
                    .child(el().size(11., 11.).radius(5.5).fill(layout.accent))
                    .child(
                        el().grow(1. - fraction)
                            .h(5.)
                            .radius(2.5)
                            .fill(layout.primary.alpha(0.16)),
                    ),
            );
        return col().grow(1.).min_w(0.).child(labels).child(seek);
    }
    meta.child(player::progress_wave(
        layout,
        dock.wave_width(),
        fraction,
        0.,
    ))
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
        mini_info(s, dock, strings)
    };
    let actions = dock_buttons(s, dock, strings);
    let panel = if dock.stacked {
        col()
            .center()
            .gap(4.)
            .child(
                row()
                    .w_full()
                    .center_y()
                    .pl(edge + dock.peek() + 10.)
                    .pr(8.)
                    .min_h(theme.art_size)
                    .child(info),
            )
            .child(actions)
    } else {
        row()
            .center_y()
            .pl(edge + dock.peek() + 10.)
            .gap(6.)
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
            let labels = col()
                .min_w(0.)
                .grow(1.)
                .gap(1.)
                .child(Layout::player_text(title, 15. * l.scale, 680., l.primary).truncate())
                .child(
                    Layout::player_text(&credit, 13. * l.scale, 480., dock.ink(l.secondary))
                        .truncate(),
                );
            let mut preview = row()
                .key(key)
                .absolute(direction * self.width, 0.)
                .w(self.width)
                .h_full()
                .center_y()
                .gap(10.)
                .inert();
            if dock.liquid_glass() {
                let tint = Color::srgb(super::art::palette(cover).vinyl_colors()[0]);
                preview = preview
                    .radius(theme.art_size * 0.2)
                    .gradient(tint.alpha(0.18), tint.alpha(0.04));
            }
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
    let record = (dock.layout.show_vinyl && !dock.cover_only).then(|| {
        let disc = theme.art_size * 0.92;
        el().key("mini-vinyl")
            .absolute(
                theme.art_size + dock.peek() - disc,
                (theme.art_size - disc) * 0.5,
            )
            .size(disc, disc)
            .radius(disc * 0.5)
            .pixels(&s.player.mini_record(cover_id))
            .inert()
    });
    // Keep the hit target and the clip stationary while the track slides.
    let mut sliding = row()
        .key(format!("mini-strip-{}", s.selected))
        .w_full()
        .center_y()
        .gap(10.)
        .child(
            el().size(theme.art_size + dock.peek(), theme.art_size)
                .children(record)
                .child(cover),
        )
        .children((!dock.cover_only).then(|| reveal(mini_info(s, dock, strings))));
    if let Some(swipe) = &s.mini_swipe {
        if swipe.song == s.selected {
            sliding = swipe.bind(sliding, s, dock);
        } else if swipe.settle.is_some()
            && let Some(index) = swipe.neighbors.iter().position(|&i| i == Some(s.selected))
        {
            let distance = if index == 0 {
                -swipe.width
            } else {
                swipe.width
            };
            sliding = sliding
                .transition(rune::Transition::offset(
                    distance + swipe.offset.get()[0],
                    0.,
                ))
                .transition_motion(look::PANEL_SWITCH, rune::Anim::INSTANT);
        }
    }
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
        info = info.w_full().px(8.0);
        col().center().gap(4.0)
    } else {
        info = info.grow(1.0).min_w(0.0);
        row().center_y().gap(6.0)
    };
    let panel = panel
        .w_full()
        .h(dock.mini_height)
        .key("dock")
        .padding(theme.art_inset)
        .claims_drag_axis(true)
        .touch_drag_axis(true)
        .drag_threshold(10.0)
        .on_drag(move |s: &mut State, drag, tx| {
            let animated =
                dock.motion != rune::Spring::NONE && dock.transport() != Transport::Desktop;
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
            if valid && !drag.cancelled() && (drag.dx.abs() > drag.w * 0.25 || fling) {
                s.skip(step);
            } else {
                tx.live_only();
            }
            if let Some(swipe) = &mut s.mini_swipe {
                if swipe.song == s.selected {
                    swipe.offset.set([0.; 2]);
                }
                let end = tx.clock() + 0.4;
                swipe.settle = Some(end);
                tx.wake_at(end);
            }
        })
        .child(info)
        .children((!dock.cover_only).then(|| {
            reveal(dock_buttons(s, dock, strings))
                .key("mini-actions")
                .opacity(if lifted { 0. } else { 1. })
                .opacity_motion(rune::Spring::NONE)
        }));
    let radius = theme.mini_radius.min(dock.mini_height / 2.);
    let panel = if dock.liquid_glass() {
        let hue = super::art::palette(cover_id).vinyl_colors()[0];
        let tint = Color::srgb(hue);
        panel.child(
            el().absolute(0., 0.)
                .w_full()
                .h_full()
                .radius(radius)
                .continuous_corners()
                .paint_order(-1)
                .inert()
                .linear_gradient(
                    std::f32::consts::FRAC_PI_2,
                    [
                        (0., tint.alpha(0.23)),
                        (0.52, tint.alpha(0.06)),
                        (1., tint.alpha(0.)),
                    ],
                ),
        )
    } else {
        panel
    };
    dock.mini_surface(panel, radius)
}

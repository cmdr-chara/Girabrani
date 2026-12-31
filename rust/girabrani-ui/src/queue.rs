//! Shared queue data for the player, desktop sidebar and queue editor.
//! Changing the cursor or dragging a row never copies the playback order.
use crate::State;
use girabrani_library::{LibraryFilter, duration_ms, next_revision};
use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    sync::{Arc, OnceLock},
};

#[derive(Default)]
pub(super) struct Cache {
    cursor: Cell<Option<usize>>,
    snapshot: RefCell<Option<Snapshot>>,
    filtered: RefCell<Option<Filtered>>,
    extend: RefCell<Option<Extension>>,
}

#[derive(Clone)]
pub(super) struct Snapshot {
    stamp: (u64, u64),
    selected: usize,
    pub ids: Arc<[usize]>,
    pub current: Option<usize>,
    /// Only the editor and desktop sidebar need cumulative durations.
    prefix: Arc<OnceLock<Vec<u64>>>,
}

impl State {
    /// Transport buttons and playback ticks need only this cursor, even when
    /// none of the queue panels are open. replace_queue clears it on every edit.
    pub(super) fn queue_position(&self, id: usize) -> Option<usize> {
        if self.queue.is_empty() {
            return None;
        }
        let cursor = &self.queue_cache.cursor;
        if let Some(at) = cursor.get()
            && self.queue.get(at) == Some(&id)
        {
            return Some(at);
        }
        let at = self.queue.iter().position(|&i| i == id);
        cursor.set(at);
        at
    }

    pub(super) fn queue_snapshot(&self) -> Snapshot {
        let stamp = (self.queue_revision, self.catalog.revision());
        let current = if self.queue.is_empty() {
            (self.selected < self.catalog.tracks().len()).then_some(self.selected)
        } else {
            self.queue_position(self.selected)
        };
        let mut cache = self.queue_cache.snapshot.borrow_mut();
        if let Some(snapshot) = cache.as_mut().filter(|q| q.stamp == stamp) {
            snapshot.selected = self.selected;
            snapshot.current = current;
            return snapshot.clone();
        }
        let ids: Arc<[usize]> = if self.queue.is_empty() {
            (0..self.catalog.tracks().len()).collect()
        } else {
            self.queue.as_slice().into()
        };
        let snapshot = Snapshot {
            stamp,
            selected: self.selected,
            current,
            ids,
            prefix: Default::default(),
        };
        *cache = Some(snapshot.clone());
        snapshot
    }
}

struct Filtered {
    stamp: ((u64, u64, usize), u64, u64),
    section: usize,
    query: String,
    additions: Vec<usize>,
    rows: Rows,
}

#[derive(Clone)]
pub(super) struct Rows {
    pub ids: Arc<[usize]>,
    pub current: Option<usize>,
    pub revision: u64,
}

struct Extension {
    stamp: (u64, u64, usize),
    ratings: u64,
    filter: LibraryFilter,
    available: bool,
}

impl Snapshot {
    pub fn version(&self) -> (u64, u64, usize) {
        (self.stamp.0, self.stamp.1, self.selected)
    }

    pub fn upcoming(&self) -> &[usize] {
        self.current.map_or(&[], |at| &self.ids[at + 1..])
    }

    fn durations(&self) -> &[u64] {
        self.prefix.get_or_init(|| {
            let mut prefix = Vec::with_capacity(self.ids.len() + 1);
            let mut total = 0;
            prefix.push(total);
            for &id in &*self.ids {
                total += u64::from(duration_ms(id));
                prefix.push(total);
            }
            prefix
        })
    }

    pub fn total_ms(&self) -> u64 {
        self.durations()[self.ids.len()]
    }

    pub fn after_ms(&self, at: usize) -> u64 {
        self.total_ms() - self.durations()[at + 1]
    }

    pub fn duration_at(&self, at: usize) -> u64 {
        let prefix = self.durations();
        prefix[at + 1] - prefix[at]
    }

    /// The upcoming header follows the preview, even across the playing song.
    pub fn preview_after_ms(&self, at: usize, moving: Option<Move>) -> u64 {
        let after = self.after_ms(at);
        match moving {
            Some(m) if m.from <= at && at < m.to => {
                after + self.duration_at(m.from) - self.duration_at(at + 1)
            }
            Some(m) if m.to <= at && at < m.from => {
                after + self.duration_at(at) - self.duration_at(m.from)
            }
            _ => after,
        }
    }

    pub fn player_rows(&self, current_first: bool) -> PlayerRows {
        PlayerRows {
            ids: self.ids.clone(),
            current: self.current,
            current_first,
        }
    }

    pub fn can_extend(&self, s: &State) -> bool {
        let mut cache = s.queue_cache.extend.borrow_mut();
        if let Some(saved) = cache.as_ref()
            && saved.stamp == self.version()
            && saved.ratings == s.ratings.revision()
            && saved.filter == s.settings.filter
        {
            return saved.available;
        }
        let available = s.can_extend_queue(&self.ids);
        *cache = Some(Extension {
            stamp: self.version(),
            ratings: s.ratings.revision(),
            filter: s.settings.filter,
            available,
        });
        available
    }

    pub fn rows(&self, s: &State, section: usize, query: &str) -> Rows {
        let query = query.trim();
        if section == 0 && query.is_empty() {
            return Rows {
                ids: self.ids.clone(),
                current: self.current,
                revision: self.stamp.0,
            };
        }
        let mut cache = s.queue_cache.filtered.borrow_mut();
        let stamp = (
            self.version(),
            s.pages.composers.revision(),
            s.pages.years.revision(),
        );
        // Restoring a session can change additions without replacing a live queue.
        let additions: &[usize] = if section == 3 { &s.additions } else { &[] };
        if let Some(saved) = cache.as_ref()
            && saved.stamp == stamp
            && saved.section == section
            && saved.query == query
            && saved.additions == additions
        {
            return saved.rows.clone();
        }
        let mut ids = match (section, self.current) {
            (1, Some(at)) => self.ids[..at].to_vec(),
            (2 | 3, Some(at)) => self.ids[at + 1..].to_vec(),
            _ => self.ids.to_vec(),
        };
        if section == 3 && self.current.is_some() {
            let added: HashSet<_> = additions.iter().copied().collect();
            ids.retain(|i| added.contains(i));
        }
        if !query.is_empty() {
            s.filter_queue(&mut ids, query);
        }
        let rows = Rows {
            current: ids.iter().position(|&id| id == self.selected),
            ids: ids.into(),
            revision: next_revision(),
        };
        *cache = Some(Filtered {
            stamp,
            section,
            query: query.into(),
            additions: additions.to_vec(),
            rows: rows.clone(),
        });
        rows
    }
}

/// The playing song has its own header. Map only visible rows to the
/// original queue, optionally showing upcoming songs before earlier ones.
#[derive(Clone)]
pub(super) struct PlayerRows {
    ids: Arc<[usize]>,
    current: Option<usize>,
    current_first: bool,
}

impl PlayerRows {
    pub fn len(&self) -> usize {
        self.ids.len() - usize::from(self.current.is_some())
    }

    pub fn slot(&self, at: usize) -> usize {
        match self.current {
            Some(now) if self.current_first => (now + 1 + at) % self.ids.len(),
            Some(now) if at >= now => at + 1,
            _ => at,
        }
    }

    pub fn id(&self, at: usize) -> usize {
        self.ids[self.slot(at)]
    }
}

/// Match the sidebar, where the current song has its own heading.
pub(super) fn numbered(
    layout: crate::Layout,
    width: f32,
    count: usize,
    current: Option<usize>,
) -> bool {
    count > 24 + usize::from(current.is_some())
        && width >= 196. * layout.scale + layout.number_width(count)
}

#[derive(Clone, Copy, PartialEq, Debug, Hash)]
pub(super) struct Move {
    pub id: usize,
    pub from: usize,
    pub to: usize,
}

impl Move {
    /// Index before the drag for a row in the preview.
    pub fn source(self, at: usize) -> usize {
        if at == self.to {
            self.from
        } else if self.from <= at && at < self.to {
            at + 1
        } else if self.to < at && at <= self.from {
            at - 1
        } else {
            at
        }
    }

    pub fn destination(self, at: usize) -> usize {
        Self {
            from: self.to,
            to: self.from,
            ..self
        }
        .source(at)
    }
}

/// Only measure neighbors reached by the gesture. A tie stays on the nearer side.
pub(super) fn landing(len: usize, from: usize, dy: f32, height: impl Fn(usize) -> f32) -> usize {
    let mut left = dy.abs();
    let mut to = from;
    let delta = if dy > 0. { 1 } else { -1 };
    while let Some(next) = to.checked_add_signed(delta).filter(|&n| n < len) {
        let h = height(next);
        if left <= h * 0.5 {
            break;
        }
        left -= h;
        to = next;
    }
    to
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playback_uses_only_the_cursor_even_after_edits_and_when_the_track_is_absent() {
        use girabrani_core::{Repeat, Step};
        let mut s = State::default();
        for order in [vec![6, 2, 1, 4], vec![6, 4, 1, 2], vec![], vec![4]] {
            s.replace_queue(order);
            for selected in [4, 0, 1, 2, 6, 4] {
                s.selected = selected;
                for repeat in [Repeat::Off, Repeat::One, Repeat::All] {
                    s.repeat = repeat;
                    for step in [Step::Previous, Step::Next, Step::Ended] {
                        assert_eq!(
                            s.step(step),
                            girabrani_platform::queue_target(&s.queue, selected, step, repeat),
                        );
                    }
                }
            }
            assert!(s.queue_cache.snapshot.borrow().is_none());
        }
    }

    #[test]
    fn cursor_and_rotation_reuse_the_same_order_and_durations() {
        let mut s = State {
            catalog: crate::Catalog::album(),
            selected: 2,
            ..Default::default()
        };
        s.replace_queue(vec![6, 2, 1, 4]);
        let original = s.queue_snapshot();
        let show = |current_first| {
            let rows = original.player_rows(current_first);
            (0..rows.len())
                .map(|i| (rows.slot(i), rows.id(i)))
                .collect::<Vec<_>>()
        };
        assert_eq!(show(false), [(0, 6), (2, 1), (3, 4)]);
        assert_eq!(show(true), [(2, 1), (3, 4), (0, 6)]);
        assert!(original.prefix.get().is_none());
        let total = original.total_ms();
        s.selected = 1;
        let next = s.queue_snapshot();
        assert_eq!(next.total_ms(), total);
        assert_eq!(next.current, Some(2));
        assert_eq!(next.upcoming(), [4]);
        assert!(Arc::ptr_eq(&original.ids, &next.ids));
        assert!(Arc::ptr_eq(&original.prefix, &next.prefix));
        assert_ne!(original.version(), next.version());
        s.replace_queue(vec![6, 1, 2, 4]);
        let reordered = s.queue_snapshot();
        assert_ne!(next.version(), reordered.version());
        assert_eq!(reordered.upcoming(), [2, 4]);
        assert_eq!(original.upcoming(), [1, 4]);
    }

    #[test]
    fn filtered_rows_reuse_hits_until_the_section_additions_or_metadata_change() {
        let mut s = State {
            catalog: crate::Catalog::album(),
            selected: 2,
            additions: vec![1],
            ..Default::default()
        };
        s.replace_queue(vec![6, 2, 1, 4]);
        let queue = s.queue_snapshot();
        assert_eq!(&*queue.rows(&s, 1, "").ids, &[6]);
        assert_eq!(&*queue.rows(&s, 2, "").ids, &[1, 4]);
        let added = queue.rows(&s, 3, "");
        assert_eq!(&*added.ids, &[1]);
        s.additions = vec![4];
        let changed = queue.rows(&s, 3, "");
        assert_ne!(added.revision, changed.revision);
        assert_eq!(&*changed.ids, &[4]);
        s.pages.composers[1] = "Prova".into();
        let found = queue.rows(&s, 0, "Prova");
        assert_eq!(&*found.ids, &[1]);
        assert!(Arc::ptr_eq(&found.ids, &queue.rows(&s, 0, " Prova ").ids));
        s.pages.composers[2] = "Prova".into();
        let more = queue.rows(&s, 0, "Prova");
        assert_eq!(&*more.ids, &[2, 1]);
        assert_eq!(more.current, Some(0));
        assert_ne!(found.revision, more.revision);
    }

    #[test]
    fn extension_obeys_the_library_filter_and_keeps_the_ten_best_matches_in_order() {
        let mut s = State {
            catalog: crate::Catalog::fixture(128),
            ..Default::default()
        };
        s.replace_queue(vec![0, 1]);
        s.ratings.items = (0..128).map(|i| i % 5).collect();
        s.favorites.items = (0..128).map(|i| i % 2 == 0).collect();
        s.play_counts.items = (0..128).map(|i| i % 3).collect();
        let queue = s.queue_snapshot();
        s.settings.filter.minimum_rating = 5;
        assert!(!queue.can_extend(&s));
        s.ratings[30] = 5;
        assert!(queue.can_extend(&s));
        s.settings.filter.minimum_rating = 0;
        let mut expected = (2..128).collect::<Vec<_>>();
        expected.sort_unstable_by_key(|&i| {
            (
                std::cmp::Reverse((s.affinity(s.selected)(i), s.favorites[i], s.ratings[i])),
                s.play_counts[i],
                i,
            )
        });
        s.extend_queue();
        assert_eq!(&s.queue[..2], &[0, 1]);
        assert_eq!(&s.queue[2..], &expected[..10]);
    }

    #[test]
    fn every_drag_preview_matches_the_committed_order_and_time_after_each_row() {
        let mut s = State::default();
        s.replace_queue(vec![0, 4, 3, 2, 1, 5]);
        let queue = s.queue_snapshot();
        for (from, &id) in queue.ids.iter().enumerate() {
            for to in 0..queue.ids.len() {
                let m = Move { id, from, to };
                let mut order = s.queue_order();
                crate::controls::move_track(&mut order, id, to);
                for (at, &expected) in order.iter().enumerate() {
                    assert_eq!(queue.ids[m.source(at)], expected);
                    assert_eq!(m.destination(m.source(at)), at);
                    let sum: u64 = order[at + 1..]
                        .iter()
                        .map(|&i| u64::from(duration_ms(i)))
                        .sum();
                    assert_eq!(queue.preview_after_ms(at, Some(m)), sum);
                }
            }
        }
        let measured = std::cell::Cell::new(0);
        let at = landing(50_000, 25_000, 60., |_| {
            measured.set(measured.get() + 1);
            48.
        });
        assert_eq!(at, 25_001);
        assert_eq!(measured.get(), 2);
    }
}

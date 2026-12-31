//! Share a small, reorderable list of preview requests between the view and
//! the decoder threads. The channel carries one wake per accepted request.
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, mpsc};

const LIMIT: usize = 128;
// A fling through the grid must leave room for the player and Home.
const RESERVED: usize = 4;

#[derive(Default)]
struct Pending {
    ids: VecDeque<usize>,
    urgent: usize,
    recent: u8,
}

pub(super) struct Sender {
    wake: mpsc::SyncSender<()>,
    pending: Arc<Mutex<Pending>>,
}

pub(super) struct Receiver {
    wake: Mutex<mpsc::Receiver<()>>,
    pending: Arc<Mutex<Pending>>,
}

pub(super) fn channel() -> (Sender, Receiver) {
    let (wake, wait) = mpsc::sync_channel(LIMIT);
    let pending = Arc::new(Mutex::new(Pending::default()));
    (
        Sender {
            wake,
            pending: pending.clone(),
        },
        Receiver {
            wake: Mutex::new(wait),
            pending,
        },
    )
}

impl Sender {
    pub(super) fn request(&self, id: usize, urgent: bool) -> bool {
        let mut jobs = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        if jobs.ids.len() >= if urgent { LIMIT } else { LIMIT - RESERVED }
            || self.wake.try_send(()).is_err()
        {
            return false;
        }
        if urgent {
            jobs.ids.push_front(id);
            jobs.urgent += 1;
        } else {
            jobs.ids.push_back(id);
        }
        true
    }

    /// The thumbnail may have been queued before a tap opened the player.
    pub(super) fn promote(&self, id: usize) {
        let mut jobs = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(at) = jobs.ids.iter().position(|&i| i == id)
            && at >= jobs.urgent
        {
            jobs.ids.remove(at);
            jobs.ids.push_front(id);
            jobs.urgent += 1;
        }
    }
}

impl Receiver {
    pub(super) fn next(&self) -> Option<usize> {
        self.wake
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .recv()
            .ok()?;
        let mut jobs = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        if jobs.urgent > 0 {
            jobs.urgent -= 1;
            return jobs.ids.pop_front();
        }
        // Prefer the newly visible rows while scrolling, but keep making
        // progress on earlier requests even during a continuous drag.
        if jobs.recent < 3 {
            jobs.recent += 1;
            jobs.ids.pop_back()
        } else {
            jobs.recent = 0;
            jobs.ids.pop_front()
        }
    }
}

#[test]
fn promotion_reorders_without_duplicating_or_starving_earlier_rows() {
    let (tx, rx) = channel();
    for i in 0..6 {
        assert!(tx.request(i, false));
    }
    tx.promote(2);
    tx.promote(2);
    assert!(tx.request(6, true));
    drop(tx);
    let order: Vec<_> = std::iter::from_fn(|| rx.next()).collect();
    assert_eq!(order, [6, 2, 5, 4, 3, 0, 1]);
}

#[test]
fn saturated_grid_leaves_space_for_playback_and_accepts_retries() {
    let (tx, rx) = channel();
    for i in 0..LIMIT - RESERVED {
        assert!(tx.request(i, false));
    }
    assert!(!tx.request(LIMIT, false));
    assert!(tx.request(LIMIT, true));
    assert_eq!(rx.next(), Some(LIMIT));
    assert!(rx.next().is_some());
    assert!(tx.request(LIMIT + 1, false));
}

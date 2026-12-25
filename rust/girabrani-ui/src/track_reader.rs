//! One reader per expensive operation. A burst of skips replaces the target
//! instead of queuing open files, decoders or threads for intermediate tracks.
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
    mpsc::{SyncSender, sync_channel},
};
use std::time::Duration;

const IDLE: usize = usize::MAX;

pub(crate) struct TrackReader {
    target: Arc<AtomicUsize>,
    wake: SyncSender<()>,
}

impl TrackReader {
    pub fn new(mut read: impl FnMut(usize, &dyn Fn() -> bool) + Send + 'static) -> Self {
        let (wake, requests) = sync_channel(1);
        let target = Arc::new(AtomicUsize::new(IDLE));
        let wanted = target.clone();
        std::thread::spawn(move || {
            while requests.recv().is_ok() {
                while requests.recv_timeout(Duration::from_millis(150)).is_ok() {}
                let index = wanted.load(Ordering::Acquire);
                if index != IDLE {
                    let current = || wanted.load(Ordering::Acquire) == index;
                    read(index, &current);
                }
            }
        });
        Self { target, wake }
    }

    /// Whether this starts a read, rather than the one already running for the same track.
    pub fn request(&self, index: usize) -> bool {
        let starts = self.target.swap(index, Ordering::AcqRel) != index;
        if starts {
            let _ = self.wake.try_send(());
        }
        starts
    }

    pub fn cancel(&self) {
        self.target.store(IDLE, Ordering::Release);
    }
}

impl Drop for TrackReader {
    fn drop(&mut self) {
        self.cancel();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rapid_skips_supersede_an_active_read_and_coalesce_pending_tracks() {
        let (started, events) = std::sync::mpsc::channel();
        let (release, wait) = sync_channel(1);
        let reader = TrackReader::new(move |i, current| {
            started.send((i, current())).unwrap();
            if i == 0 {
                wait.recv().unwrap();
                started.send((i, current())).unwrap();
            }
        });
        let next = || events.recv_timeout(Duration::from_secs(3)).unwrap();
        reader.request(0);
        assert_eq!(next(), (0, true));
        for i in 1..=1000 {
            reader.request(i);
        }
        release.send(()).unwrap();
        assert_eq!(next(), (0, false));
        assert_eq!(next(), (1000, true));
    }
}

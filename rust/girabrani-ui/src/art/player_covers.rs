//! Android playback prefetches sharp images independently of the thumbnail cache.
//! Reusing a preview as the full image permanently capped some tracks at 320 px.
use super::{Pixels, album_mate, landscape, raster, refresh_home};
use girabrani_library::local_track;
use std::sync::{Mutex, OnceLock};

const AHEAD: usize = 5;
type Queue = [Option<usize>; AHEAD + 2];

pub(super) fn window(s: &crate::State) -> Queue {
    use girabrani_core::Step;
    let next =
        girabrani_platform::queue_targets::<AHEAD>(&s.queue, s.selected, Step::Next, s.repeat);
    // Prioritize the current track and both adjacent tracks before the rest
    // of the lookahead. A burst of skips then consumes already decoded covers.
    let mut tracks = [None; AHEAD + 2];
    tracks[0] = Some(s.selected);
    tracks[1] = next[0];
    tracks[2] = s.step(Step::Previous);
    tracks[3..].copy_from_slice(&next[1..]);
    tracks.map(|track| track.map(|id| s.cover_id(id)))
}

#[derive(Default)]
struct Cache {
    wanted: Queue,
    images: Vec<(usize, Pixels)>,
}

impl Cache {
    fn select(&mut self, ids: Queue) {
        if self.wanted == ids {
            return;
        }
        self.wanted = ids;
        self.images.retain(|(i, _)| ids.contains(&Some(*i)));
    }

    fn image(&self, index: usize) -> Option<Pixels> {
        self.images
            .iter()
            .find(|(i, _)| *i == index)
            .map(|(_, pixels)| pixels.clone())
    }

    fn publish(&mut self, index: usize, pixels: Pixels) -> bool {
        // The queue can change while a ContentResolver read is in progress.
        if !self.wanted.contains(&Some(index)) || self.images.iter().any(|(i, _)| *i == index) {
            return false;
        }
        self.images.push((index, pixels));
        self.wanted[0] == Some(index)
    }
}

fn cache() -> std::sync::MutexGuard<'static, Cache> {
    static CACHE: Mutex<Cache> = Mutex::new(Cache {
        wanted: [None; AHEAD + 2],
        images: Vec::new(),
    });
    CACHE.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn image(index: usize) -> Option<Pixels> {
    cache().image(index)
}

pub(super) fn request(ids: Queue, handle: Option<rune::AppHandle<crate::State>>) {
    static READER: OnceLock<rune::Latest<()>> = OnceLock::new();
    let ids = ids.map(|id| id.filter(|&i| i < girabrani_library::local_count()));
    let reader = READER.get_or_init(Default::default);
    {
        let mut cache = cache();
        // A failed read (e.g. before the media permission grant) can be retried
        // at the next playback event, even if the queue hasn't changed.
        if cache.wanted == ids
            && (reader.is_pending() || ids[0].is_none_or(|i| cache.image(i).is_some()))
        {
            return;
        }
        cache.select(ids);
    }
    reader.request(ids, move |wanted| {
        for i in wanted.into_iter().flatten() {
            if cache().wanted != wanted {
                break;
            }
            if image(i).is_some() {
                continue;
            }
            // At most 28 MiB for seven cached 1024 px covers. Never upscale
            // a disk thumbnail into this slot, even for the first tracks.
            let Some(pixels) = load(i, 1024) else {
                continue;
            };
            if cache().publish(i, pixels) {
                refresh_home();
                if let Some(handle) = &handle {
                    handle.update(|_, tx| tx.instant());
                }
            }
        }
    });
}

pub(super) fn load(index: usize, side: u32) -> Option<Pixels> {
    let track = local_track(index)?;
    let (track, file) = match track.open() {
        Ok(file) => (track, file),
        Err(_) => {
            let mate = local_track(album_mate(index)?)?;
            (mate, mate.open().ok()?)
        }
    };
    let mut image = None;
    girabrani_audio::read_metadata(&track.path, file, |bytes| {
        image = raster(bytes, side).map(|rgba| Pixels::from_rgba(side, side, rgba));
    })
    .ok()?;
    Some(image.unwrap_or_else(|| {
        if side <= 128 {
            landscape::fallback(track, true).thumb
        } else {
            landscape::fallback(track, false).full
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn neighbors(ids: [Option<usize>; 3]) -> Queue {
        let mut wanted = [None; AHEAD + 2];
        wanted[..3].copy_from_slice(&ids);
        wanted
    }

    #[test]
    fn rapid_skips_reuse_the_original_decodes_in_playback_order() {
        use girabrani_core::Repeat;
        let mut s = crate::State::default();
        for len in 1..=12 {
            s.queue = (0..len).rev().collect();
            for start in 0..len {
                for repeat in [Repeat::Off, Repeat::One, Repeat::All] {
                    s.repeat = repeat;
                    s.selected = s.queue[start];
                    let mut cache = Cache::default();
                    cache.select(window(&s));
                    for id in cache.wanted.into_iter().flatten() {
                        cache.publish(id, Pixels::from_rgba(1, 1, vec![id as u8; 4]));
                    }
                    let original = cache.images.clone();
                    for offset in 0..=AHEAD {
                        if start + offset >= len && repeat == Repeat::Off {
                            break;
                        }
                        s.selected = s.queue[(start + offset) % len];
                        cache.select(window(&s));
                        let expected = original.iter().find(|(id, _)| *id == s.selected).unwrap();
                        assert_eq!(cache.image(s.selected).unwrap().id(), expected.1.id());
                        assert!(cache.images.len() <= AHEAD + 2);
                    }
                }
            }
        }
    }

    #[test]
    fn empty_queue_has_no_player_image() {
        request(Queue::default(), None);
        assert!(image(0).is_none());
    }

    #[test]
    fn every_cache_transition_keeps_only_wanted_unique_images() {
        // Include missing neighbors and repeated IDs (repeat-one). Four IDs
        // allow a completion outside any set of three distinct targets.
        let queues = (0..125).map(|code| {
            neighbors([1, 5, 25].map(|base| match code / base % 5 {
                4 => None,
                id => Some(id),
            }))
        });
        let pixels = [0, 1, 2, 3].map(|i| Pixels::from_rgba(1, 1, vec![i; 4]));
        for old in queues.clone() {
            for wanted in queues.clone() {
                let mut cache = Cache::default();
                cache.select(old);
                for id in old.into_iter().flatten() {
                    cache.publish(id, pixels[id].clone());
                }
                cache.select(wanted);
                for (id, picture) in pixels.iter().enumerate() {
                    let keep = wanted.contains(&Some(id));
                    let ready = keep && old.contains(&Some(id));
                    assert_eq!(cache.image(id).is_some(), ready);
                    assert_eq!(
                        cache.publish(id, picture.clone()),
                        !ready && wanted[0] == Some(id)
                    );
                    assert!(!cache.publish(id, Pixels::default()));
                    assert_eq!(cache.image(id).map(|p| p.id()), keep.then(|| picture.id()));
                }
                assert_eq!(
                    cache.images.len(),
                    (0..4).filter(|i| wanted.contains(&Some(*i))).count()
                );
            }
        }
    }

    #[test]
    fn skip_reuses_the_prefetched_image_and_rejects_late_decodes() {
        let mut cache = Cache::default();
        cache.select(neighbors([Some(2), Some(17), Some(1)]));
        let next = Pixels::from_rgba(1, 1, vec![255; 4]);
        assert!(!cache.publish(17, next.clone()));
        cache.select(neighbors([Some(17), Some(23), Some(2)]));
        assert_eq!(cache.image(17).unwrap().id(), next.id());
        assert!(!cache.publish(1, Pixels::default()));
        assert!(cache.image(1).is_none());
        cache.select([Some(23); AHEAD + 2]);
        assert!(cache.image(17).is_none());
        assert!(cache.publish(23, next.clone()));
        assert!(!cache.publish(23, next));
        assert_eq!(cache.images.len(), 1);
    }
}

//! Android playback and the Library shelf prefetch sharp images independently of thumbnails.
//! Reusing a preview as the full image permanently capped some tracks at 320 px.
use super::{Pixels, album_mate, landscape, raster, refresh_home};
use girabrani_library::local_track;
use std::sync::{Mutex, OnceLock};

const AHEAD: usize = 5;
const BANNER: usize = 1;
type Queue = [Option<usize>; AHEAD + 3];

pub(super) fn window(s: &crate::State) -> Queue {
    use girabrani_core::Step;
    let next = girabrani_platform::queue_targets_from::<AHEAD>(
        &s.queue,
        s.selected,
        s.queue_position(s.selected),
        Step::Next,
        s.repeat,
    );
    // Load visible images first. Browsing an album must not evict the
    // adjacent tracks or shorten playback lookahead.
    let mut tracks = Queue::default();
    tracks[0] = Some(s.selected);
    tracks[2] = next[0];
    tracks[3] = s.step(Step::Previous);
    tracks[4..].copy_from_slice(&next[1..]);
    let mut covers = tracks.map(|track| track.map(|id| s.cover_id(id)));
    if let Some(crate::pages::Route::Release(id)) = s.pages.current() {
        covers[BANNER] = Some(s.release_cover(id));
    }
    covers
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

    fn insert(&mut self, index: usize, pixels: Pixels) -> bool {
        // The queue can change while a ContentResolver read is in progress.
        if !self.wanted.contains(&Some(index)) || self.images.iter().any(|(i, _)| *i == index) {
            return false;
        }
        self.images.push((index, pixels));
        true
    }

    fn publish(&mut self, index: usize, pixels: Pixels) -> bool {
        self.insert(index, pixels) && self.wanted[..=BANNER].contains(&Some(index))
    }
}

fn cache() -> std::sync::MutexGuard<'static, Cache> {
    static CACHE: Mutex<Cache> = Mutex::new(Cache {
        wanted: [None; AHEAD + 3],
        images: Vec::new(),
    });
    CACHE.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn image(index: usize) -> Option<Pixels> {
    cache().image(index)
}

// Keep a separate window for the three nearest sleeves. Flicking through the
// Library must neither cancel a playback read nor evict the upcoming tracks.
fn shelf() -> std::sync::MutexGuard<'static, Cache> {
    static SHELF: OnceLock<Mutex<Cache>> = OnceLock::new();
    SHELF
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

pub(super) fn shelf_image(index: usize) -> Option<Pixels> {
    shelf().image(index).or_else(|| image(index))
}

pub(crate) fn request_shelf(
    ids: [Option<usize>; 3],
    handle: Option<rune::AppHandle<crate::State>>,
) {
    static READER: OnceLock<rune::Latest<()>> = OnceLock::new();
    let mut wanted = Queue::default();
    wanted[..ids.len()].copy_from_slice(&ids.map(|id| id.filter(|&i| local_track(i).is_some())));
    {
        let mut cache = shelf();
        if cache.wanted == wanted {
            return;
        }
        cache.select(wanted);
    }
    let reader = READER.get_or_init(Default::default);
    reader.request(wanted, move |wanted| {
        for i in wanted.into_iter().flatten() {
            if shelf().wanted != wanted {
                return;
            }
            if shelf().image(i).is_some() {
                continue;
            }
            // A 184 dp jacket is about 600 physical pixels on a dense phone.
            let original = super::original(i).full.get().filter(|p| p.size().0 >= 640);
            let Some(pixels) = image(i)
                .or_else(|| original.cloned())
                .or_else(|| load(i, 640))
            else {
                continue;
            };
            let added = shelf().insert(i, pixels);
            if added && let Some(handle) = &handle {
                handle.update(|_, tx| tx.instant());
            }
        }
    });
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
            && (reader.is_pending()
                || ids[..=BANNER]
                    .iter()
                    .flatten()
                    .all(|&i| cache.image(i).is_some()))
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
            // At most 32 MiB for eight cached 1024 px covers. Never upscale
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
        let mut wanted = Queue::default();
        wanted[0] = ids[0];
        wanted[2..4].copy_from_slice(&ids[1..]);
        wanted
    }

    #[test]
    fn shelf_keeps_the_next_original_and_discards_late_reads() {
        let mut cache = Cache::default();
        let mut window = Queue::default();
        window[..3].copy_from_slice(&[Some(14), Some(15), Some(13)]);
        cache.select(window);
        let pixels = Pixels::from_rgba(640, 640, vec![255; 640 * 640 * 4]);
        assert!(cache.insert(13, pixels.clone()));
        window[..3].copy_from_slice(&[Some(13), Some(14), Some(12)]);
        cache.select(window);
        assert_eq!(cache.image(13).unwrap().id(), pixels.id());
        assert!(!cache.insert(15, pixels));
        assert!(cache.image(15).is_none());
    }

    #[test]
    fn album_outside_playback_refreshes_the_banner_and_keeps_the_queue() {
        let mut s = crate::State::default();
        s.replace_queue((0..10).collect());
        let playback = window(&s);
        s.pages.stack.push((crate::pages::Route::Release(12), 0.));
        let mut cache = Cache::default();
        cache.select(window(&s));
        let cover = s.release_cover(12);
        assert_eq!(cache.wanted[BANNER], Some(cover));
        assert_eq!(cache.wanted[2..], playback[2..]);
        assert!(cache.publish(cover, Pixels::default()));
        cache.select(playback);
        assert!(cache.image(cover).is_none());
        assert!(!cache.publish(cover, Pixels::default()));
    }

    #[test]
    fn rapid_skips_reuse_the_original_decodes_in_playback_order() {
        use girabrani_core::Repeat;
        let mut s = crate::State::default();
        for len in 1..=12 {
            s.replace_queue((0..len).rev().collect());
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
        cache.select([Some(23); AHEAD + 3]);
        assert!(cache.image(17).is_none());
        assert!(cache.publish(23, next.clone()));
        assert!(!cache.publish(23, next));
        assert_eq!(cache.images.len(), 1);
    }
}

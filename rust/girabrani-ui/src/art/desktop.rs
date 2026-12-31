//! Keep player artwork ahead of the actual queue, including shuffle. Album
//! tiles share the same live image, but have a bounded, lower-resolution cache.
use super::{TRACKS, album_mate, has_local_cover, large, pending_preview, raster, sleeve};
use girabrani_library::local_track;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, mpsc};

const GRID: u32 = 384;
const PLAYER: u32 = 640;
// 48 tiles and three player images take at most 32 MiB of RGBA data.
// Replaying the welcome tour temporarily adds at most seven 640px covers.
const LIMIT: usize = 48;
// One listening card and one anniversary card.
const FEATURED_LIMIT: usize = 2;

#[derive(Clone, Default)]
struct Targets {
    player: [Option<usize>; 3],
    carousel: [Option<usize>; 7],
    featured: VecDeque<(usize, u32)>,
    tiles: VecDeque<usize>,
}

impl Targets {
    fn touch(&mut self, i: usize) -> bool {
        if let Some(at) = self.tiles.iter().position(|&id| id == i) {
            self.tiles.remove(at);
            self.tiles.push_back(i);
            return false;
        }
        if self.tiles.len() == LIMIT {
            self.tiles.pop_front();
        }
        self.tiles.push_back(i);
        true
    }

    fn feature(&mut self, i: usize, pixels: f32) -> bool {
        let side = if pixels > GRID as f32 { PLAYER } else { GRID };
        if let Some(at) = self.featured.iter().position(|&(id, _)| id == i) {
            // A song can also appear in the anniversary banner. Keep the
            // sharper of the two so they never alternate sizes on each frame.
            let (_, previous) = self.featured.remove(at).unwrap();
            self.featured.push_back((i, previous.max(side)));
            return side > previous;
        }
        if self.featured.len() == FEATURED_LIMIT {
            self.featured.pop_front();
        }
        self.featured.push_back((i, side));
        true
    }

    fn side(&self, i: usize) -> Option<u32> {
        if self.player.contains(&Some(i)) || self.carousel.contains(&Some(i)) {
            Some(PLAYER)
        } else if let Some(&(_, side)) = self.featured.iter().find(|&&(id, _)| id == i) {
            Some(side)
        } else {
            self.tiles.contains(&i).then_some(GRID)
        }
    }
}

struct Worker {
    targets: Arc<Mutex<Targets>>,
    wake: mpsc::SyncSender<()>,
}

fn update(edit: impl FnOnce(&mut Targets) -> bool) {
    static WORKER: OnceLock<Worker> = OnceLock::new();
    let worker = WORKER.get_or_init(|| {
        let targets = Arc::new(Mutex::new(Targets::default()));
        let requests = targets.clone();
        let (wake, rx) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let mut resident = HashMap::new();
            let mut refresh = false;
            while refresh || rx.recv().is_ok() {
                refresh = false;
                let wanted = requests.lock().unwrap_or_else(|e| e.into_inner()).clone();
                resident.retain(|&i, _| {
                    if wanted.side(i).is_some() {
                        return true;
                    }
                    sleeve(i).with_rgba(|w, h, bytes| large(i).set(w, h, bytes.to_vec()));
                    false
                });
                // Re-read the latest targets between decodes, never a backlog of skips.
                let mut folder = Folder::default();
                for i in wanted
                    .player
                    .into_iter()
                    .chain(wanted.carousel)
                    .flatten()
                    .chain(wanted.featured.iter().rev().map(|&(i, _)| i))
                    .chain(wanted.tiles.iter().rev().copied())
                {
                    if rx.try_recv().is_ok() {
                        // This pass is obsolete. Refresh before doing any more file I/O.
                        refresh = true;
                        break;
                    }
                    let side = wanted.side(i).unwrap();
                    if resident.get(&i) == Some(&side) {
                        continue;
                    }
                    if let Some((size, pixels)) = load(i, side, &mut folder) {
                        large(i).set(size, size, pixels);
                    }
                    resident.insert(i, side);
                }
            }
        });
        Worker { targets, wake }
    });
    let changed = edit(&mut worker.targets.lock().unwrap_or_else(|e| e.into_inner()));
    if changed {
        let _ = worker.wake.try_send(());
    }
}

/// A cover still being read shows a shared placeholder, which must never be written to.
fn ready(i: usize) -> bool {
    i >= TRACKS && local_track(i).is_some() && pending_preview(i).is_none()
}

pub(super) fn request_tile(i: usize) {
    if ready(i) {
        update(|targets| targets.touch(i));
    }
}

pub(super) fn request_featured(i: usize, pixels: f32) {
    if ready(i) {
        update(|targets| targets.feature(i, pixels));
    }
}

pub(crate) fn clear_featured() {
    if girabrani_library::local_count() > TRACKS {
        update(|targets| !std::mem::take(&mut targets.featured).is_empty());
    }
}

fn local_images<const N: usize>(mut ids: [Option<usize>; N]) -> [Option<usize>; N] {
    for id in &mut ids {
        *id = id.filter(|&i| ready(i));
    }
    ids
}

pub(super) fn request_player(ids: [Option<usize>; 3]) {
    let ids = local_images(ids);
    update(|targets| {
        let changed = targets.player != ids;
        targets.player = ids;
        changed
    });
}

pub(crate) fn request_carousel(ids: [Option<usize>; 7]) {
    if girabrani_library::local_count() <= TRACKS {
        return;
    }
    let ids = local_images(ids);
    update(|targets| {
        let changed = targets.carousel != ids;
        targets.carousel = ids;
        changed
    });
}

fn load(i: usize, side: u32, folder: &mut Folder) -> Option<(u32, Vec<u8>)> {
    let resize = |image: &rune::Pixels| {
        image
            .with_rgba(|w, h, bytes| {
                let size = side.min(w).min(h);
                rune::downsample_rgba(w, h, bytes, size, size)
                    .ok()
                    .map(|pixels| (size, pixels))
            })
            .flatten()
    };
    // When leaving the queue, retain a sharp grid image without reopening the file.
    if side == GRID && large(i).size().0 >= PLAYER {
        return resize(large(i));
    }
    let track = local_track(i)?;
    if !has_local_cover(i) && track.path.is_file() {
        let cover = super::landscape::fallback(track, false);
        return resize(&cover.full);
    }
    let track = if has_local_cover(i) {
        track
    } else {
        local_track(album_mate(i)?)?
    };
    folder
        .read_original(track, side)
        .map(|pixels| (side, pixels))
}

pub(super) type FolderImages = HashMap<std::ffi::OsString, Vec<(usize, PathBuf)>>;

fn folder_images(folder: &Path) -> Option<FolderImages> {
    let mut images = FolderImages::new();
    for entry in std::fs::read_dir(folder).ok()?.flatten() {
        let path = entry.path();
        let (Some(stem), Some(extension)) = (path.file_stem(), path.extension()) else {
            continue;
        };
        if let Some(format) = ["jpg", "jpeg", "png"]
            .iter()
            .position(|ext| extension.eq_ignore_ascii_case(ext))
        {
            images
                .entry(stem.to_ascii_lowercase())
                .or_default()
                .push((format, path));
        }
    }
    for candidates in images.values_mut() {
        candidates.sort_unstable();
    }
    Some(images)
}

pub(super) fn folder_cover_among<T>(
    track: &Path,
    images: &FolderImages,
    mut decode: impl FnMut(&[u8]) -> Option<T>,
) -> Option<T> {
    use std::{ffi::OsStr, io::Read};
    let song = track.file_stem().map(OsStr::to_ascii_lowercase);
    let common = ["cover", "folder", "front", "albumart"]
        .map(OsStr::new)
        .into_iter()
        .filter(|&name| Some(name) != song.as_deref());
    song.as_deref()
        .into_iter()
        .chain(common)
        .filter_map(|stem| images.get(stem))
        .flatten()
        .find_map(|(_, path)| {
            if !path.is_file() {
                return None;
            }
            let mut bytes = Vec::new();
            std::fs::File::open(path)
                .ok()?
                .take(super::MAX_COVER_BYTES as u64 + 1)
                .read_to_end(&mut bytes)
                .ok()?;
            decode(&bytes)
        })
}

/// Readers working on a large folder share one scan. When they move to
/// different folders each holds its own index until the next folder change.
#[derive(Clone, Default)]
pub(super) struct Folder {
    current: Option<Arc<Directory>>,
    latest: Arc<Mutex<Option<Arc<Directory>>>>,
}

struct Directory {
    path: PathBuf,
    images: Mutex<Option<Arc<FolderImages>>>,
}

impl Folder {
    pub(super) fn images(&mut self, track: &Path) -> Option<Arc<FolderImages>> {
        let path = track.parent()?.join(".");
        if self.current.as_ref().is_none_or(|dir| dir.path != path) {
            let mut latest = self.latest.lock().unwrap_or_else(|e| e.into_inner());
            if latest.as_ref().is_none_or(|dir| dir.path != path) {
                *latest = Some(Arc::new(Directory {
                    path,
                    images: Mutex::new(None),
                }));
            }
            self.current = latest.clone();
        }
        let current = self.current.as_ref()?;
        let mut images = current.images.lock().unwrap_or_else(|e| e.into_inner());
        if images.is_none() {
            *images = Some(Arc::new(folder_images(&current.path)?));
        }
        images.clone()
    }

    pub(super) fn read_original(
        &mut self,
        track: &girabrani_library::LocalTrack,
        side: u32,
    ) -> Option<Vec<u8>> {
        let mut image = None;
        if let Ok(file) = track.open() {
            // Imports already verified the audio. Skip decoding a packet for an artwork request.
            let _ = girabrani_audio::read_metadata(&track.path, file, |bytes| {
                image = raster(bytes, side)
            });
        }
        image.or_else(|| {
            let images = self.images(&track.path)?;
            folder_cover_among(&track.path, &images, |bytes| raster(bytes, side))
        })
    }
}

// Keep one window-sized image separate from the queue. The aperture in
// Spotlight reveals a crop of the entire window, even when it is small.
#[derive(Clone, PartialEq)]
pub(crate) struct Source {
    id: usize,
    custom: Option<PathBuf>,
    side: u32,
}

#[derive(Default)]
pub(crate) struct Fullscreen {
    pub(crate) reader: rune::Latest<Option<(Source, rune::Pixels)>>,
    ready: Option<(Source, rune::Pixels)>,
}

impl Fullscreen {
    pub(crate) fn poll(&mut self, open: bool) -> bool {
        if !open {
            if self.ready.take().is_some() || self.reader.is_busy() {
                self.reader.cancel();
            }
            return false;
        }
        if let Some(result) = self.reader.take() {
            self.ready = result;
            return true;
        }
        false
    }

    pub(super) fn image(&self, s: &crate::State, id: usize, pixels: f32) -> Option<rune::Pixels> {
        if pixels <= PLAYER as f32 {
            return None;
        }
        let custom = if id >= girabrani_library::track_count() {
            let picker = &s.pages.artwork;
            Some(picker.directory()?.join(picker.saved[s.selected].as_ref()?))
        } else {
            local_track(id)?;
            None
        };
        // Quantize resize events and cap the resident texture at 16 MiB.
        let side = (pixels.ceil() as u32)
            .clamp(1024, 2048)
            .next_multiple_of(512);
        let key = Source { id, custom, side };
        self.reader.request_if_changed(&key, |source| {
            let data = if let Some(path) = &source.custom {
                let bytes = crate::pages::covers::read(std::fs::File::open(path).ok()?)?;
                raster(&bytes, source.side)?
            } else {
                let track = local_track(source.id)?;
                let mut folder = Folder::default();
                folder.read_original(track, source.side).or_else(|| {
                    let mate = local_track(album_mate(source.id)?)?;
                    folder.read_original(mate, source.side)
                })?
            };
            let image = rune::Pixels::from_rgba(source.side, source.side, data);
            Some((source, image))
        });
        let (source, image) = self.ready.as_ref()?;
        (source.id == id && source.custom == key.custom).then(|| image.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_cards_follow_physical_size_and_share_the_sharpest_requested_art() {
        let mut wanted = Targets::default();
        let cover = 57;
        assert!(wanted.feature(cover, 328.));
        assert_eq!(wanted.side(cover), Some(GRID));
        assert!(wanted.feature(cover, 328. * 1.5));
        assert_eq!(wanted.side(cover), Some(PLAYER));
        assert!(!wanted.feature(cover, 328.));
        wanted.touch(cover);
        assert_eq!(wanted.side(cover), Some(PLAYER));
        wanted.featured.clear();
        assert_eq!(wanted.side(cover), Some(GRID));
        wanted.player[0] = Some(cover);
        wanted.feature(cover, 328.);
        assert_eq!(wanted.side(cover), Some(PLAYER));
        wanted.featured.clear();
        assert_eq!(wanted.side(cover), Some(PLAYER));
    }

    #[test]
    fn home_covers_survive_grid_churn_and_stay_bounded() {
        let mut wanted = Targets::default();
        for i in 0..FEATURED_LIMIT {
            assert!(wanted.feature(i, 480.));
        }
        for i in 0..(2 * LIMIT) {
            wanted.touch(i);
        }
        assert_eq!(wanted.side(0), Some(PLAYER));
        assert!(!wanted.feature(0, 480.));
        assert!(wanted.feature(FEATURED_LIMIT, 328.));
        assert_eq!(wanted.featured.len(), FEATURED_LIMIT);
        assert_eq!(wanted.side(0), Some(PLAYER));
        assert_eq!(wanted.side(1), None);
        assert_eq!(wanted.side(FEATURED_LIMIT), Some(GRID));
    }

    #[test]
    fn carousel_shares_player_images_and_releases_only_its_own_covers() {
        let mut wanted = Targets {
            player: [Some(71), Some(18), Some(97)],
            carousel: [45, 44, 46, 43, 47, 42, 48].map(Some),
            ..Default::default()
        };
        wanted.touch(44);
        for i in 42..=48 {
            assert_eq!(wanted.side(i), Some(PLAYER));
        }
        wanted.carousel = [None; 7];
        assert_eq!(wanted.side(45), None);
        assert_eq!(wanted.side(44), Some(GRID));
        assert_eq!(wanted.side(71), Some(PLAYER));
    }

    #[test]
    fn revisiting_a_tile_keeps_it_sharp_without_evicting_the_player() {
        let mut wanted = Targets {
            player: [Some(71), Some(18), Some(97)],
            ..Default::default()
        };
        for i in 0..LIMIT {
            assert!(wanted.touch(i));
        }
        assert!(!wanted.touch(0));
        assert!(wanted.touch(LIMIT));
        assert_eq!(wanted.tiles.len(), LIMIT);
        assert_eq!(wanted.side(0), Some(GRID));
        assert_eq!(wanted.side(1), None);
        assert_eq!(wanted.side(18), Some(PLAYER));
        wanted.player = [Some(71), Some(97), None];
        assert_eq!(wanted.side(18), Some(GRID));
        assert_eq!(wanted.side(71), Some(PLAYER));
    }
}

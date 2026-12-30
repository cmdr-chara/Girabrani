//! Artwork for local media and offscreen captures.
use girabrani_library::Slots;
use girabrani_themes::Artwork;
use rune::{Color, Pixels};
use std::sync::{Arc, Mutex, OnceLock, RwLock};

const TRACKS: usize = girabrani_library::ALBUM.len();
#[derive(Default)]
struct Original {
    requested: std::sync::atomic::AtomicBool,
    #[cfg(target_os = "android")]
    needs_record: std::sync::atomic::AtomicBool,
    thumb: OnceLock<Pixels>,
    full: OnceLock<Pixels>,
    local: OnceLock<()>,
    palette: OnceLock<Artwork>,
    hero_palette: OnceLock<Artwork>,
    custom: OnceLock<Cover>,
    colors: std::sync::Mutex<Option<(Artwork, Artwork)>>,
}

static ORIGINALS: Slots<Original> = Slots::empty();
static ARTIST_COVERS: RwLock<Vec<usize>> = RwLock::new(Vec::new());
type Releases = std::collections::BTreeMap<crate::library::AlbumKey, Arc<[usize]>>;
static RELEASE_TRACKS: RwLock<Releases> = RwLock::new(Releases::new());

// A loaded preview can replace a placeholder with a different Pixels handle.
// Refresh the memoized Home feed after publishing the image or its album index.
static HOME_REVISION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub(super) fn home_revision() -> u64 {
    HOME_REVISION.load(std::sync::atomic::Ordering::Acquire)
}

fn refresh_home() {
    HOME_REVISION.fetch_add(1, std::sync::atomic::Ordering::Release);
}

pub(super) fn release_tracks(index: usize) -> Arc<[usize]> {
    RELEASE_TRACKS
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .get(&crate::library::album_key(index))
        .cloned()
        .unwrap_or_default()
}

fn original(i: usize) -> &'static Original {
    static STUDIES: Slots<Original> = Slots::empty();
    if girabrani_library::local_track(i).is_some() {
        &ORIGINALS[i]
    } else {
        &STUDIES[i]
    }
}

pub(crate) fn has_local_cover(index: usize) -> bool {
    original(index).local.get().is_some()
}

// Each original keeps its own slot. A separate mutable slot holds the user
// override, so restoring the original never needs a decoder or network request.
mod overrides {
    use super::*;

    pub(super) fn slot(i: usize) -> &'static Cover {
        original(i).custom.get_or_init(|| Cover {
            full: Pixels::default(),
            thumb: Pixels::default(),
        })
    }

    pub(super) fn colors(i: usize) -> (Artwork, Artwork) {
        let mut cached = original(i).colors.lock().unwrap_or_else(|e| e.into_inner());
        *cached.get_or_insert_with(|| {
            let thumb = &slot(i).thumb;
            let normal = extract(thumb);
            (
                normal,
                thumb.with_rgba(Artwork::from_image).unwrap_or(normal),
            )
        })
    }

    pub(crate) fn install_cover(i: usize, cover: &Cover) {
        let target = slot(i);
        cover
            .full
            .with_rgba(|w, h, bytes| target.full.set(w, h, bytes.to_vec()));
        cover
            .thumb
            .with_rgba(|w, h, bytes| target.thumb.set(w, h, bytes.to_vec()));
        *original(i).colors.lock().unwrap_or_else(|e| e.into_inner()) = None;
        refresh_home();
    }
}
pub(crate) use overrides::install_cover;

/// Media3 requests artwork on its own worker, even when the activity is
/// suspended. Never send the temporary landscape returned by pending_preview:
/// there may be no UI frame to publish a replacement after a background skip.
#[cfg(target_os = "android")]
fn session_thumbnail(id: usize) -> Option<Pixels> {
    if let Some(thumb) = original(id).thumb.get() {
        return Some(thumb.clone());
    }
    let track = girabrani_library::local_track(id)?;
    if let Some(image) = player_covers::image(id) {
        return home_thumbnail(&image);
    }
    if let Some(cached) = read_disk_cache(id, track) {
        return Some(cached.image.thumb);
    }
    // A long queue can advance beyond both the visible rows and the
    // player's prefetch window. Decode just the thumbnail in that case.
    player_covers::load(id, 128)
}

#[cfg(target_os = "android")]
impl super::State {
    pub(crate) fn publish_artwork(&self) {
        // Stable pixel slots let the service encode just the requested track,
        // independent of the UI thread and of subsequent catalog growth.
        let count = girabrani_library::track_count();
        let sleeves: Vec<_> = (0..count).map(|i| self.cover_id(i)).collect();
        girabrani_platform::session_artwork(Arc::new(move |index, chosen| {
            let id = *sleeves.get(index)?;
            let image = if chosen {
                overrides::slot(id.checked_sub(count)?).full.clone()
            } else if id >= count {
                overrides::slot(id - count).thumb.clone()
            } else {
                session_thumbnail(id)?
            };
            image.with_rgba(|w, h, rgba| rune::image::encode_png_rgba8(w, h, rgba).ok())?
        }));
    }

    // A color change tints a million pixels. Do it while the mini player is
    // showing, once the selected cover has arrived and rapid skips have settled.
    pub(crate) fn prepare_record(&self) {
        use crate::settings::PlayerView;
        if !matches!(
            self.settings.player_view,
            PlayerView::Vinyl | PlayerView::Turntable
        ) {
            return;
        }
        let id = self.cover_id(self.selected);
        if id < girabrani_library::local_count() && ORIGINALS[id].thumb.get().is_some() {
            self.player.request_record(palette(id).vinyl_colors());
        }
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
mod desktop;
#[cfg(any(target_os = "android", test))]
mod player_covers;
#[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
pub(super) use desktop::{Fullscreen, clear_featured, request_carousel};
#[cfg(any(target_os = "android", test))]
pub(super) use player_covers::request_shelf;
mod landscape;

/// Share one small sleeve across a synthetic library.
#[cfg(feature = "capture")]
pub(super) fn preview_covers(count: usize) {
    let image = landscape::fallback(&Default::default(), true).thumb;
    for i in 0..count {
        ORIGINALS[i].thumb.get_or_init(|| image.clone());
        ORIGINALS[i].full.get_or_init(|| image.clone());
    }
    refresh_home();
}

#[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
pub fn load_tracks(paths: &[std::path::PathBuf]) -> Result<(), (usize, String)> {
    let progress = girabrani_platform::music::OpenProgress::requested(paths.len());
    load_with(paths, |_, error| Err(error), progress.as_ref())
}

/// `unreadable` may supply the details of a file that cannot be opened.
#[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
pub(super) fn load_with(
    paths: &[std::path::PathBuf],
    unreadable: impl Fn(usize, String) -> Result<girabrani_library::LocalTrack, String> + Sync,
    progress: Option<&girabrani_platform::music::OpenProgress>,
) -> Result<(), (usize, String)> {
    let unreadable = &unreadable;
    let workers = std::thread::available_parallelism().map_or(1, |n| n.get());
    let share = paths.len().div_ceil(workers).max(1);
    let read = std::thread::scope(|scope| {
        let full = Arc::new(std::sync::Mutex::new(FullCover::default()));
        let landscapes = Arc::default();
        let shares: Vec<_> = paths
            .chunks(share)
            .enumerate()
            .map(|(n, paths)| {
                let mut covers = CoverCache {
                    shared_full: Some(Arc::clone(&full)),
                    landscapes: Arc::clone(&landscapes),
                    ..Default::default()
                };
                scope.spawn(move || {
                    let inspect = |(i, path): (usize, &std::path::PathBuf)| {
                        let at = n * share + i;
                        match prepare_track(at, path, &mut covers) {
                            Ok((track, original)) => {
                                install_original(at, original);
                                if let Some(progress) = progress {
                                    progress.prepared();
                                }
                                Ok((track, true))
                            }
                            Err(error) => Ok((unreadable(at, error).map_err(|e| (at, e))?, false)),
                        }
                    };
                    paths
                        .iter()
                        .enumerate()
                        .map(inspect)
                        .collect::<Result<Vec<_>, _>>()
                })
            })
            .collect();
        shares
            .into_iter()
            .map(|share| {
                share
                    .join()
                    .unwrap_or_else(|e| std::panic::resume_unwind(e))
            })
            .collect::<Result<Vec<_>, _>>()
    })?;
    let (tracks, readable): (Vec<_>, Vec<_>) = read.into_iter().flatten().unzip();
    girabrani_library::start_session(tracks).map_err(|error| (0, error.to_owned()))?;
    index_covers(&girabrani_library::Catalog::album());
    for at in (0..readable.len()).filter(|&at| !readable[at]) {
        install_offline(at);
    }
    Ok(())
}

/// A song on the same album that has its own cover.
fn album_mate(index: usize) -> Option<usize> {
    release_tracks(index)
        .iter()
        .copied()
        .find(|&i| has_local_cover(i))
}

/// Gives a file that cannot be opened the cover of its album, if another song still has it.
#[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
fn install_offline(at: usize) {
    let Some(track) = girabrani_library::local_track(at) else {
        return;
    };
    let image = match album_mate(at) {
        Some(mate) => Cover {
            thumb: sleeve(mate).clone(),
            full: if at < TRACKS {
                large(mate).clone()
            } else {
                Pixels::default()
            },
        },
        None => landscape::fallback(track, at >= TRACKS),
    };
    let local = false;
    install_original(at, PreparedCover { image, local });
}

pub(super) fn index_covers(catalog: &girabrani_library::Catalog) {
    let index = cover_index(catalog);
    #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
    let first: Vec<_> = index
        .0
        .values()
        .take(15)
        .filter_map(|ids| ids.iter().copied().find(|&i| has_local_cover(i)))
        .collect();
    install_index(index);
    #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
    for i in first {
        desktop::request_tile(i);
    }
}

pub(super) fn cover_index(catalog: &girabrani_library::Catalog) -> (Releases, Vec<usize>) {
    let count = catalog.tracks().len().min(girabrani_library::local_count());
    let mut albums = crate::library::releases(0..count);
    let mut representatives = vec![0; count];
    for ids in albums.values_mut() {
        crate::library::sort_album(ids);
        let cover = ids
            .iter()
            .copied()
            .find(|&i| has_local_cover(i))
            .unwrap_or(ids[0]);
        for &i in ids.iter() {
            representatives[i] = cover;
        }
    }
    let mut covers = Vec::new();
    for (i, cover) in representatives.into_iter().enumerate() {
        let credit = catalog.artist_index(i);
        if credit == covers.len() {
            covers.push(cover);
        } else if !has_local_cover(covers[credit]) && has_local_cover(cover) {
            covers[credit] = cover;
        }
    }
    let releases = albums
        .into_iter()
        .map(|(key, ids)| (key, ids.into()))
        .collect();
    (releases, covers)
}

pub(super) fn install_index((releases, covers): (Releases, Vec<usize>)) {
    *RELEASE_TRACKS.write().unwrap_or_else(|e| e.into_inner()) = releases;
    *ARTIST_COVERS.write().unwrap_or_else(|e| e.into_inner()) = covers;
    refresh_home();
}

#[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
pub fn inspect_track(
    index: usize,
    path: &std::path::Path,
) -> Result<girabrani_library::LocalTrack, String> {
    let (track, original) = prepare_track(index, path, &mut CoverCache::default())?;
    install_original(index, original);
    Ok(track)
}

pub(super) struct PreparedCover {
    #[cfg(target_os = "android")]
    home: Option<Pixels>,
    image: Cover,
    local: bool,
}

// The first TRACKS full covers are immutable. Parallel readers can share a
// decode, but must release the lock before rasterizing unrelated images.
#[derive(Default)]
struct FullCover {
    bytes: Vec<u8>,
    image: Arc<OnceLock<Option<Cover>>>,
}

impl FullCover {
    fn slot(&mut self, bytes: &[u8]) -> Arc<OnceLock<Option<Cover>>> {
        if self.bytes != bytes {
            self.bytes = bytes.to_vec();
            self.image = Arc::default();
        }
        Arc::clone(&self.image)
    }
}

#[derive(Default)]
pub(super) struct CoverCache {
    shared_full: Option<Arc<std::sync::Mutex<FullCover>>>,
    landscapes: Arc<landscape::Cache>,
    bytes: Vec<u8>,
    image: Option<Cover>,
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    folder: Option<(std::path::PathBuf, Arc<[std::path::PathBuf]>)>,
}

impl CoverCache {
    /// Lists each folder once, so a folder of loose tracks isn't read again for every one.
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    fn beside(&mut self, track: &std::path::Path, preview: bool) -> Option<Cover> {
        let folder = track.parent()?.join(".");
        if self.folder.as_ref().is_none_or(|(held, _)| *held != folder) {
            self.folder = Some((folder.clone(), folder_images(&folder)?.into()));
        }
        let images = Arc::clone(&self.folder.as_ref()?.1);
        folder_cover_among(track, &images, |bytes| self.decode(bytes, preview))
    }

    fn decode(&mut self, bytes: &[u8], preview: bool) -> Option<Cover> {
        if !preview && let Some(full) = &self.shared_full {
            let slot = full.lock().unwrap_or_else(|e| e.into_inner()).slot(bytes);
            return slot.get_or_init(|| decode_cover(bytes)).clone();
        }
        // Keep only the last encoded image per reader for previews and serial imports.
        let needs_full = !preview
            && self
                .image
                .as_ref()
                .is_none_or(|image| image.full.size().0 == 0);
        if self.bytes != bytes || needs_full {
            self.bytes.clear();
            self.bytes.extend_from_slice(bytes);
            self.image = decode_sized(bytes, preview);
        }
        let image = self.image.as_ref()?;
        // Allocate the mutable player bitmap only when this track is shown.
        let full = if preview {
            Pixels::default()
        } else {
            image.full.clone()
        };
        Some(Cover {
            full,
            thumb: image.thumb.clone(),
        })
    }
}

pub(super) fn prepare_track(
    index: usize,
    path: &std::path::Path,
    covers: &mut CoverCache,
) -> Result<(girabrani_library::LocalTrack, PreparedCover), String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    prepare_file(index, path, file, covers, true)
}

fn prepare_file(
    index: usize,
    path: &std::path::Path,
    file: std::fs::File,
    covers: &mut CoverCache,
    verify: bool,
) -> Result<(girabrani_library::LocalTrack, PreparedCover), String> {
    let preview = index >= TRACKS;
    let mut decoded = None;
    let cover = |bytes: &[u8]| decoded = covers.decode(bytes, preview);
    let track = if verify {
        girabrani_audio::inspect_file(path, file, cover)
    } else {
        girabrani_audio::read_metadata(path, file, cover)
    }
    .map_err(|error| error.to_string())?;
    // Mobile storage contains only the copied audio. Scanning the same directory
    // for sidecar images once per track makes a large folder quadratic.
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    let decoded = decoded.or_else(|| covers.beside(path, preview));
    let local = decoded.is_some();
    let image = decoded.unwrap_or_else(|| covers.landscapes.cover(&track, preview));
    Ok((
        track,
        PreparedCover {
            #[cfg(target_os = "android")]
            home: if preview {
                None
            } else {
                home_thumbnail(&image.full)
            },
            image,
            local,
        },
    ))
}

// Only the first TRACKS originals keep full-size art. Prepare a smaller copy
// on the reader thread so scrolling them into view doesn't upload 640px each.
#[cfg(target_os = "android")]
static HOME_TILES: [OnceLock<Pixels>; TRACKS] = [const { OnceLock::new() }; TRACKS];

#[cfg(target_os = "android")]
fn home_thumbnail(full: &Pixels) -> Option<Pixels> {
    const SIDE: u32 = 320;
    full.with_rgba(|w, h, bytes| {
        let rgba = rune::downsample_rgba(w, h, bytes, SIDE, SIDE).ok()?;
        Some(Pixels::from_rgba(SIDE, SIDE, rgba))
    })?
}

pub(super) fn install_original(index: usize, cover: PreparedCover) {
    let slot = &ORIGINALS[index];
    if cover.local {
        slot.local.get_or_init(|| ());
    }
    if index < TRACKS {
        #[cfg(target_os = "android")]
        if let Some(tile) = cover.home {
            HOME_TILES[index].get_or_init(|| tile);
        }
        slot.full.get_or_init(|| cover.image.full);
    }
    slot.thumb.get_or_init(|| {
        // Prepare the requested vinyl and its palette together. Until the
        // thumbnail is published the UI can keep drawing the placeholder.
        #[cfg(target_os = "android")]
        if slot.needs_record.load(std::sync::atomic::Ordering::Acquire) {
            let colors = slot.palette.get_or_init(|| extract(&cover.image.thumb));
            small_record(colors.vinyl_colors());
        }
        cover.image.thumb
    });
    refresh_home();
}

static PREVIEWS: std::sync::Mutex<Option<std::sync::mpsc::SyncSender<usize>>> =
    std::sync::Mutex::new(None);

/// Remembered songs are on screen before their files have been read again.
#[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
static REREADING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Shows a placeholder for covers not read yet, until [`reread`] ends.
#[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
pub(super) fn expect_reread() {
    REREADING.store(true, std::sync::atomic::Ordering::Release);
}

/// Reads the remembered files again on a few threads, away from the first frames. Returns the
/// tracks as they are now, with `None` for a file that cannot be opened.
#[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
pub(super) fn reread(
    handle: &rune::AppHandle<crate::State>,
    count: usize,
) -> Vec<Option<girabrani_library::LocalTrack>> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let workers = std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).max(1));
    let next = AtomicUsize::new(0);
    let full = Arc::new(std::sync::Mutex::new(FullCover::default()));
    let landscapes = Arc::default();
    let mut tracks: Vec<_> = (0..count).map(|_| None).collect();
    std::thread::scope(|scope| {
        let readers: Vec<_> = (0..workers)
            .map(|_| {
                let mut covers = CoverCache {
                    shared_full: Some(Arc::clone(&full)),
                    landscapes: Arc::clone(&landscapes),
                    ..Default::default()
                };
                let next = &next;
                scope.spawn(move || {
                    let mut read = Vec::new();
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        if i >= count {
                            return read;
                        }
                        let Some(source) = girabrani_library::local_track(i) else {
                            continue;
                        };
                        if let Ok((track, cover)) = prepare_track(i, &source.path, &mut covers) {
                            install_original(i, cover);
                            if ORIGINALS[i].requested.load(Ordering::Acquire) {
                                handle.update(|_, tx| tx.instant());
                            }
                            read.push((i, track));
                        }
                    }
                })
            })
            .collect();
        for reader in readers {
            for (i, track) in reader.join().unwrap_or_default() {
                tracks[i] = Some(track);
            }
        }
    });
    tracks
}

/// Ends the placeholders. Files that cannot be opened borrow the cover of their album.
#[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
pub(super) fn finish_reread(tracks: &[Option<girabrani_library::LocalTrack>]) {
    for at in (0..tracks.len()).filter(|&at| tracks[at].is_none()) {
        install_offline(at);
    }
    REREADING.store(false, std::sync::atomic::Ordering::Release);
    *PREVIEWS.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

#[cfg(target_os = "android")]
pub(super) fn retry_device_previews() {
    for i in 0..girabrani_library::local_count() {
        if ORIGINALS[i].thumb.get().is_none()
            && girabrani_library::local_track(i)
                .and_then(|track| track.document.as_ref())
                .is_some_and(|doc| doc.uri.starts_with("content://media/"))
        {
            ORIGINALS[i]
                .requested
                .store(false, std::sync::atomic::Ordering::Release);
        }
    }
}

#[cfg(target_os = "android")]
fn disk_cache_dir() -> Option<&'static std::path::Path> {
    static DIR: OnceLock<Option<std::path::PathBuf>> = OnceLock::new();
    DIR.get_or_init(|| {
        let dir = rune::android::cache_dir()?.join("art-v1");
        std::fs::create_dir_all(&dir).ok()?;
        Some(dir)
    })
    .as_deref()
}

#[cfg(target_os = "android")]
fn disk_cache_path(
    track: &girabrani_library::LocalTrack,
    large: bool,
) -> Option<std::path::PathBuf> {
    let dir = disk_cache_dir()?;
    let mut hash: u64 = 0xcbf29ce484222325;
    let mut feed = |bytes: &[u8]| {
        for &b in bytes {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(0x100000001b3);
        }
        hash ^= 0xff;
        hash = hash.wrapping_mul(0x100000001b3);
    };
    if let Some(doc) = &track.document {
        feed(doc.uri.as_bytes());
    }
    feed(track.path.to_string_lossy().as_bytes());
    feed(&track.duration_ms.to_le_bytes());
    let suffix = if large { "h" } else { "t" };
    Some(dir.join(format!("{hash:016x}-{suffix}.png")))
}

#[cfg(target_os = "android")]
fn read_disk_cache(index: usize, track: &girabrani_library::LocalTrack) -> Option<PreparedCover> {
    let want_large = index < TRACKS;
    let path = disk_cache_path(track, want_large)?;
    let bytes = std::fs::read(&path).ok()?;
    let decoded = rune::image::png_rgba8(&bytes).ok()?;
    let side = decoded.width();
    let pixels = Pixels::from_rgba(side, decoded.height(), decoded.into_raw());
    if want_large {
        let thumb = pixels
            .with_rgba(|w, h, rgba| {
                let small = rune::downsample_rgba(w, h, rgba, 160, 160).ok()?;
                Some(Pixels::from_rgba(160, 160, small))
            })
            .flatten()
            .unwrap_or_else(|| pixels.clone());
        Some(PreparedCover {
            home: Some(pixels.clone()),
            image: Cover {
                thumb,
                full: pixels,
            },
            local: true,
        })
    } else {
        Some(PreparedCover {
            home: None,
            image: Cover {
                thumb: pixels,
                full: Pixels::default(),
            },
            local: true,
        })
    }
}

#[cfg(target_os = "android")]
fn write_disk_cache(index: usize, track: &girabrani_library::LocalTrack, cover: &PreparedCover) {
    if !cover.local {
        return;
    }
    let want_large = index < TRACKS;
    let Some(path) = disk_cache_path(track, want_large) else {
        return;
    };
    let source = if want_large {
        cover.home.as_ref().unwrap_or(&cover.image.thumb)
    } else {
        &cover.image.thumb
    };
    let Some(png) = source
        .with_rgba(|w, h, rgba| rune::image::encode_png_rgba8(w, h, rgba).ok())
        .flatten()
    else {
        return;
    };
    let tmp = path.with_extension("tmp");
    if std::fs::write(&tmp, &png).is_ok() {
        let _ = std::fs::rename(&tmp, &path);
    }
}

pub(super) fn start_previews(handle: rune::AppHandle<crate::State>) {
    let (send, receive) = std::sync::mpsc::sync_channel(128);
    *PREVIEWS.lock().unwrap_or_else(|e| e.into_inner()) = Some(send);
    refresh_home();
    let workers = if cfg!(target_os = "android") { 4 } else { 1 };
    let receive = Arc::new(Mutex::new(receive));
    for _ in 0..workers {
        let receive = Arc::clone(&receive);
        let handle = handle.clone();
        std::thread::spawn(move || {
            let mut covers = CoverCache::default();
            loop {
                let Ok(i) = receive.lock().unwrap_or_else(|e| e.into_inner()).recv() else {
                    break;
                };
                let Some(track) = girabrani_library::local_track(i) else {
                    continue;
                };
                if ORIGINALS[i].thumb.get().is_some() {
                    continue;
                }
                #[cfg(target_os = "android")]
                let cached = read_disk_cache(i, track);
                #[cfg(not(target_os = "android"))]
                let cached: Option<PreparedCover> = None;
                let cover = if let Some(hit) = cached {
                    hit
                } else {
                    let file = track.open();
                    #[cfg(target_os = "android")]
                    if file
                        .as_ref()
                        .is_err_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied)
                        && track
                            .document
                            .as_ref()
                            .is_some_and(|doc| doc.uri.starts_with("content://media/"))
                    {
                        // Retry after a successful permission request. Do not lock
                        // a temporary fallback into the permanent image slot.
                        continue;
                    }
                    let decoded = file
                        .ok()
                        .and_then(|file| {
                            prepare_file(i, &track.path, file, &mut covers, false).ok()
                        })
                        .map(|(_, cover)| cover);
                    // The album cover it may borrow is known once every file has been read.
                    #[cfg(not(any(
                        target_os = "android",
                        target_os = "ios",
                        target_env = "ohos"
                    )))]
                    let Some(cover) = decoded else {
                        continue;
                    };
                    #[cfg(any(target_os = "android", target_os = "ios", target_env = "ohos"))]
                    let cover = decoded.unwrap_or_else(|| PreparedCover {
                        #[cfg(target_os = "android")]
                        home: None,
                        image: landscape::fallback(track, i >= TRACKS),
                        local: false,
                    });
                    #[cfg(target_os = "android")]
                    write_disk_cache(i, track, &cover);
                    cover
                };
                install_original(i, cover);
                handle.update(move |s, tx| {
                    tx.instant();
                    #[cfg(target_os = "android")]
                    if s.player.has_session && s.cover_id(s.selected) == i {
                        s.prepare_record();
                        s.publish_artwork();
                    }
                    #[cfg(not(target_os = "android"))]
                    let _ = s;
                });
            }
        });
    }
}

fn pending_preview(index: usize) -> Option<&'static Pixels> {
    use std::sync::atomic::Ordering;
    #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
    if !REREADING.load(Ordering::Acquire) {
        return None;
    }
    let Some(track) = girabrani_library::local_track(index) else {
        return None;
    };
    if ORIGINALS[index].thumb.get().is_some() {
        return None;
    }
    #[cfg(target_os = "android")]
    {
        static SYNC_HITS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        if !ORIGINALS[index].requested.load(Ordering::Acquire)
            && SYNC_HITS.load(Ordering::Relaxed) < 24
            && let Some(hit) = read_disk_cache(index, track)
        {
            SYNC_HITS.fetch_add(1, Ordering::Relaxed);
            install_original(index, hit);
            return None;
        }
    }
    let _ = track;
    let requested = &ORIGINALS[index].requested;
    if !requested.swap(true, Ordering::AcqRel)
        && !PREVIEWS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .is_some_and(|send| send.try_send(index).is_ok())
    {
        requested.store(false, Ordering::Release);
    }
    static PLACEHOLDER: OnceLock<Pixels> = OnceLock::new();
    Some(PLACEHOLDER.get_or_init(|| landscape::fallback(&Default::default(), true).thumb))
}

pub(super) fn home_tile(index: usize) -> &'static Pixels {
    #[cfg(target_os = "android")]
    {
        HOME_TILES
            .get(index)
            .and_then(OnceLock::get)
            .unwrap_or_else(|| tile(index))
    }
    #[cfg(not(target_os = "android"))]
    large(index)
}

/// Album tiles are much larger than song rows. Upgrade only the visible grid
/// and its overscan, keeping the pixel handle stable while the image arrives.
pub(super) fn tile(index: usize) -> &'static Pixels {
    // The player and record shelf have bounded caches on Android. Reuse the
    // preview until their original arrives instead of uploading a copy.
    #[cfg(target_os = "android")]
    if index >= TRACKS
        && index < girabrani_library::local_count()
        && ORIGINALS[index].full.get().is_none()
    {
        return sleeve(index);
    }
    let image = large(index);
    #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
    desktop::request_tile(index);
    image
}

/// The Home row shares the player's image handles. Request the actual card
/// size first, ahead of the album and discovery shelves farther down the page.
pub(super) fn featured(index: usize, _pixels: f32) -> Pixels {
    let image = player_image(index);
    #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
    desktop::request_featured(index, _pixels);
    image
}

pub(super) fn record_image(index: usize, distance: usize) -> Pixels {
    #[cfg(any(target_os = "android", test))]
    if distance <= 1
        && let Some(image) = player_covers::shelf_image(index)
    {
        return image;
    }
    if cfg!(target_os = "android") && distance != 0 {
        home_tile(index).clone()
    } else {
        tile(index).clone()
    }
}

pub(super) fn player_image(index: usize) -> Pixels {
    #[cfg(target_os = "android")]
    return player_covers::image(index).unwrap_or_else(|| tile(index).clone());
    #[cfg(not(target_os = "android"))]
    large(index).clone()
}

pub(super) fn fullscreen(s: &crate::State, cx: &rune::Cx<crate::State>) -> Pixels {
    let id = s.cover_id(s.selected);
    #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
    if s.player.open {
        let pixels = cx.window_width().max(cx.window_height()) * cx.env().scale;
        if let Some(image) = s.player.fullscreen.image(s, id, pixels) {
            return image;
        }
    }
    #[cfg(any(target_os = "android", target_os = "ios", target_env = "ohos"))]
    let _ = cx;
    player_image(id)
}

#[cfg(not(any(target_os = "ios", target_env = "ohos")))]
pub(super) fn promote(s: &crate::State) {
    let minimum = if cfg!(target_os = "android") {
        0
    } else {
        TRACKS
    };
    if girabrani_library::local_count() <= minimum {
        return;
    }
    #[cfg(target_os = "android")]
    player_covers::request(player_covers::window(s), s.handle.clone());
    #[cfg(not(target_os = "android"))]
    {
        use girabrani_core::Step;
        let ids = [Some(s.selected), s.step(Step::Next), s.step(Step::Previous)]
            .map(|id| id.map(|i| s.cover_id(i)));
        desktop::request_player(ids);
    }
}

#[cfg(any(target_os = "ios", target_env = "ohos"))]
pub(super) fn promote(index: usize) {
    use crate::track_reader::TrackReader;
    static WORKER: OnceLock<TrackReader> = OnceLock::new();
    if girabrani_library::local_count() <= TRACKS {
        return;
    }
    let worker = WORKER.get_or_init(|| {
        let mut previous = None;
        TrackReader::new(move |i, current| {
            if let Some(old) = previous.take() {
                sleeve(old).with_rgba(|w, h, bytes| large(old).set(w, h, bytes.to_vec()));
            }
            if i < TRACKS {
                return;
            }
            let Some(track) = girabrani_library::local_track(i) else {
                return;
            };
            // An offline file keeps showing the cover it shares with its album.
            let offline = !has_local_cover(i) && track.open().is_err();
            let mate = offline.then(|| album_mate(i)).flatten();
            let source = mate.and_then(girabrani_library::local_track);
            let track = source.unwrap_or(track);
            let mut image = None;
            if mate.is_some() || has_local_cover(i) || ORIGINALS[i].thumb.get().is_none() {
                if let Ok(file) = track.open() {
                    let _ = girabrani_audio::read_metadata(&track.path, file, |bytes| {
                        if current() {
                            image = decode_cover(bytes);
                        }
                    });
                }
            }
            if current() {
                let local = image.is_some() && mate.is_none();
                let cover = image.unwrap_or_else(|| landscape::fallback(track, false));
                if local {
                    ORIGINALS[i].local.get_or_init(|| ());
                }
                ORIGINALS[i].thumb.get_or_init(|| cover.thumb);
                cover
                    .full
                    .with_rgba(|w, h, bytes| large(i).set(w, h, bytes.to_vec()));
                refresh_home();
                previous = Some(i);
            }
        })
    });
    worker.request(index);
}

#[cfg(all(
    test,
    not(any(target_os = "ios", target_os = "android", target_env = "ohos"))
))]
fn folder_cover(track: &std::path::Path, preview: bool) -> Option<Cover> {
    let folder = track.parent()?.join(".");
    let images = folder_images(&folder)?;
    folder_cover_among(track, &images, |bytes| decode_sized(bytes, preview))
}

#[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
fn folder_images(folder: &std::path::Path) -> Option<Vec<std::path::PathBuf>> {
    let entries = std::fs::read_dir(folder).ok()?.flatten();
    let is_image = |path: &std::path::PathBuf| {
        path.extension().is_some_and(|found| {
            ["jpg", "jpeg", "png"]
                .iter()
                .any(|ext| found.eq_ignore_ascii_case(ext))
        })
    };
    Some(entries.map(|entry| entry.path()).filter(is_image).collect())
}

#[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
fn folder_cover_among<T>(
    track: &std::path::Path,
    images: &[std::path::PathBuf],
    mut decode: impl FnMut(&[u8]) -> Option<T>,
) -> Option<T> {
    use std::io::Read;
    let mut candidates = Vec::new();
    for path in images {
        let Some(extension) = path.extension() else {
            continue;
        };
        let Some(format) = ["jpg", "jpeg", "png"]
            .iter()
            .position(|ext| extension.eq_ignore_ascii_case(ext))
        else {
            continue;
        };
        let Some(stem) = path.file_stem() else {
            continue;
        };
        let priority = if track
            .file_stem()
            .is_some_and(|name| stem.eq_ignore_ascii_case(name))
        {
            0
        } else if let Some(index) = ["cover", "folder", "front", "albumart"]
            .iter()
            .position(|name| stem.eq_ignore_ascii_case(name))
        {
            index + 1
        } else {
            continue;
        };
        if path.is_file() {
            candidates.push((priority, format, path));
        }
    }
    candidates.sort_unstable();
    candidates.into_iter().find_map(|(_, _, path)| {
        let mut bytes = Vec::new();
        std::fs::File::open(path)
            .ok()?
            .take(8 * 1024 * 1024 + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        decode(&bytes)
    })
}

#[cfg(all(
    test,
    not(any(target_os = "ios", target_os = "android", target_env = "ohos"))
))]
#[test]
fn sidecar_precedes_folder_art_and_invalid_images_are_skipped() {
    use std::fs;
    let folder = std::env::temp_dir().join(format!("girabrani-art-{}", std::process::id()));
    fs::create_dir(&folder).unwrap();
    let track = folder.join("song.flac");
    let signature = |cover: Cover| {
        cover
            .thumb
            .with_rgba(|_, _, pixels| pixels.to_vec())
            .unwrap()
    };
    let album = include_bytes!("../assets/luce.png");
    let song = include_bytes!("../assets/vela.png");
    fs::write(folder.join("Cover.jpg"), b"corrupt").unwrap();
    fs::write(folder.join("FoLdEr.PNG"), album).unwrap();
    assert_eq!(
        signature(folder_cover(&track, false).unwrap()),
        signature(decode_cover(album).unwrap())
    );
    fs::write(folder.join("song.png"), song).unwrap();
    let source = girabrani_library::LocalTrack {
        path: track.clone(),
        ..Default::default()
    };
    let fullscreen = desktop::read_original(&source, 2048).unwrap();
    assert_eq!(fullscreen.len(), 2048 * 2048 * 4);
    assert_eq!(fullscreen, raster(song, 2048).unwrap());
    assert_eq!(
        signature(folder_cover(&track, false).unwrap()),
        signature(decode_cover(song).unwrap())
    );
    fs::remove_file(folder.join("Cover.jpg")).unwrap();
    let full = Arc::default();
    let reader = || CoverCache {
        shared_full: Some(Arc::clone(&full)),
        ..Default::default()
    };
    let first = reader().beside(&folder.join("first.flac"), false).unwrap();
    let second = reader().beside(&folder.join("second.flac"), false).unwrap();
    assert_eq!(
        first.full.with_rgba(|_, _, rgba| rgba.as_ptr()).unwrap(),
        second.full.with_rgba(|_, _, rgba| rgba.as_ptr()).unwrap()
    );
    assert_eq!(
        signature(reader().beside(&track, false).unwrap()),
        signature(decode_cover(song).unwrap())
    );
    fs::remove_dir_all(folder).unwrap();
}

#[derive(Clone)]
pub(crate) struct Cover {
    pub full: Pixels,
    pub thumb: Pixels,
}

pub(crate) fn decode_cover(bytes: &[u8]) -> Option<Cover> {
    decode_sized(bytes, false)
}

fn copy_pixels(image: &Pixels) -> Option<Pixels> {
    image.with_rgba(|w, h, rgba| Pixels::from_rgba(w, h, rgba.to_vec()))
}

fn raster(bytes: &[u8], side: u32) -> Option<Vec<u8>> {
    let limits = rune::image::ImageLimits::new()
        .with_max_encoded_bytes(8 * 1024 * 1024)
        .with_max_source_side(8192)
        .with_max_source_pixels(16_777_216)
        .with_max_source_alloc(96 * 1024 * 1024);
    rune::image::raster_rgba_cover(bytes, side, limits).ok()
}

fn decode_sized(bytes: &[u8], preview: bool) -> Option<Cover> {
    let square = |side| raster(bytes, side).map(|rgba| Pixels::from_rgba(side, side, rgba));
    let thumb = square(128)?;
    let full = if preview {
        Pixels::default()
    } else {
        square(640)?
    };
    Some(Cover { full, thumb })
}

fn decode(bytes: &[u8]) -> Pixels {
    let image = rune::image::png_rgba8(bytes).expect("valid bundled artwork");
    Pixels::from_rgba(image.width(), image.height(), image.into_raw())
}

// These sleeves are just artwork. They never add tracks to the local catalog.
const WELCOME_ART: [&[u8]; TRACKS] = [
    include_bytes!("../assets/apertura.png"),
    include_bytes!("../assets/blue-hour.png"),
    include_bytes!("../assets/cenere.png"),
    include_bytes!("../assets/dune.png"),
    include_bytes!("../assets/estate.png"),
    include_bytes!("../assets/faro.png"),
    include_bytes!("../assets/glass-harbor.png"),
    include_bytes!("../assets/halo.png"),
];
pub(super) const PREVIEW_COVERS: usize = WELCOME_ART.len();

pub(super) fn welcome_cover(index: usize) -> &'static Pixels {
    static ART: [OnceLock<Pixels>; PREVIEW_COVERS] = [const { OnceLock::new() }; PREVIEW_COVERS];
    ART[index].get_or_init(|| decode(WELCOME_ART[index]))
}

pub(super) fn welcome_palette(index: usize) -> Artwork {
    static COLORS: [OnceLock<Artwork>; PREVIEW_COVERS] =
        [const { OnceLock::new() }; PREVIEW_COVERS];
    *COLORS[index].get_or_init(|| extract(welcome_cover(index)))
}

/// Decode the welcome sleeves on workers, front first. Decoding one as it rolls into
/// view would hold the frame.
pub(super) fn prepare_welcome() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    const ORDER: [usize; PREVIEW_COVERS] = [1, 0, 2, 7, 3, 6, 4, 5];
    for _ in 0..3 {
        std::thread::spawn(|| {
            while let Some(&index) = ORDER.get(NEXT.fetch_add(1, Ordering::Relaxed)) {
                welcome_palette(index);
            }
        });
    }
}

/// Decode the parts of the record player before it first opens.
pub(super) fn prepare_player() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        std::thread::spawn(|| {
            small_light();
            record();
            tonearm();
            pivot();
            vinyl();
        });
    });
}

/// Settings can preview a cover before the listener has imported any tracks.
#[derive(Clone, Copy)]
pub(crate) struct PreviewCover(Option<usize>);

impl PreviewCover {
    pub fn current(s: &crate::State) -> Self {
        Self(
            s.catalog
                .tracks()
                .get(s.selected)
                .map(|_| s.cover_id(s.selected)),
        )
    }

    pub fn album(s: &crate::State) -> Self {
        Self((!s.catalog.tracks().is_empty()).then(|| s.album_cover()))
    }

    pub fn sleeve(self) -> &'static Pixels {
        static THUMB: OnceLock<Pixels> = OnceLock::new();
        self.0.map_or_else(
            || THUMB.get_or_init(|| decode(include_bytes!("../assets/blue-hour-thumb.png"))),
            sleeve,
        )
    }

    pub fn large(self) -> &'static Pixels {
        self.0.map_or_else(|| welcome_cover(1), large)
    }

    pub fn palette(self) -> Artwork {
        static COLORS: OnceLock<Artwork> = OnceLock::new();
        self.0
            .map_or_else(|| *COLORS.get_or_init(|| extract(self.sleeve())), palette)
    }
}

pub(super) const ICON_PNG: &[u8] = include_bytes!("../../../docs/images/vinyl.png");

pub fn vinyl() -> &'static Pixels {
    static ICON: OnceLock<Pixels> = OnceLock::new();
    ICON.get_or_init(|| decode(ICON_PNG))
}

// Separate orthographic renders keep the bearing fixed as the arm swings.
pub fn record() -> &'static Pixels {
    static RECORD: OnceLock<Pixels> = OnceLock::new();
    RECORD.get_or_init(|| press([0x1a1b20, 0xb9c0d0].map(Color::srgb)))
}

type RecordCache = Mutex<Vec<([u32; 3], Arc<OnceLock<Pixels>>)>>;

fn cached_record(
    cache: &RecordCache,
    capacity: usize,
    colors: [u32; 3],
    make: impl FnOnce() -> Pixels,
) -> Pixels {
    // Tinting the next disc must not lock out a frame using a cached one.
    let record = {
        let mut made = cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, record)) = made.iter().find(|(of, _)| *of == colors) {
            record.clone()
        } else {
            if made.len() == capacity {
                made.remove(0);
            }
            let record = Arc::new(OnceLock::new());
            made.push((colors, record.clone()));
            record
        }
    };
    record.get_or_init(make).clone()
}

/// The record pressed in the colors of its cover.
pub fn pressed(colors: [u32; 3]) -> Pixels {
    static MADE: RecordCache = Mutex::new(Vec::new());
    cached_record(&MADE, 3, colors, || press(pressing(colors)))
}

fn small_light() -> &'static (u32, u32, Vec<u8>) {
    static LIGHT: OnceLock<(u32, u32, Vec<u8>)> = OnceLock::new();
    LIGHT.get_or_init(|| quarter(record_light()))
}

pub(super) fn sleeve_record(index: usize) -> Pixels {
    #[cfg(target_os = "android")]
    if index < girabrani_library::local_count() && ORIGINALS[index].thumb.get().is_none() {
        ORIGINALS[index]
            .needs_record
            .store(true, std::sync::atomic::Ordering::Release);
    }
    small_record(palette(index).vinyl_colors())
}

/// A smaller pressing for the crates and lists, where many records stand together.
pub fn small_record(colors: [u32; 3]) -> Pixels {
    static MADE: RecordCache = Mutex::new(Vec::new());
    cached_record(&MADE, 48, colors, || {
        let (width, height, light) = small_light();
        press_from([*width, *height], light, pressing(colors))
    })
}

/// Averages each block of 4 by 4 pixels, so fine grooves don't shimmer.
fn quarter(image: &rune::image::RgbaImage) -> (u32, u32, Vec<u8>) {
    let (width, height) = (image.width() as usize, image.height() as usize);
    let raw = image.as_raw();
    let mut small = Vec::with_capacity(width * height / 4);
    for y in 0..height / 4 {
        for x in 0..width / 4 {
            for channel in 0..4 {
                let sum: u32 = (0..16)
                    .map(|n| (y * 4 + n / 4) * width + x * 4 + n % 4)
                    .map(|pixel| u32::from(raw[pixel * 4 + channel]))
                    .sum();
                small.push((sum / 16) as u8);
            }
        }
    }
    (width as u32 / 4, height as u32 / 4, small)
}

fn pressing(colors: [u32; 3]) -> [Color; 2] {
    let [vivid, light, dominant] = colors.map(Color::srgb);
    [
        dominant.mix(vivid, 0.6).mix(Color::BLACK, 0.18),
        light.mix(Color::WHITE, 0.28),
    ]
}

fn record_light() -> &'static rune::image::RgbaImage {
    static LIGHT: OnceLock<rune::image::RgbaImage> = OnceLock::new();
    LIGHT.get_or_init(|| {
        rune::image::png_rgba8(include_bytes!("../assets/record.png")).expect("valid record")
    })
}

/// The render keeps its light apart: red is the vinyl itself, green the light that
/// takes its color, blue the light that stays white. Each is stored as a square root.
fn press(colors: [Color; 2]) -> Pixels {
    let light = record_light();
    press_from([light.width(), light.height()], light.as_raw(), colors)
}

fn press_from([width, height]: [u32; 2], light: &[u8], colors: [Color; 2]) -> Pixels {
    let [ink, tint] = colors.map(|color| {
        let [r, g, b, _] = color.premul_srgb(1.);
        [r, g, b].map(|channel| channel.clamp(0., 1.).powf(2.2))
    });
    let square: [f32; 256] = std::array::from_fn(|i| (i as f32 / 255.).powi(2));
    static ENCODED: OnceLock<[u8; 4096]> = OnceLock::new();
    let encoded = ENCODED.get_or_init(|| {
        std::array::from_fn(|i| ((i as f32 / 4095.).powf(1. / 2.2) * 255.).round() as u8)
    });
    let mut rgba = light.to_vec();
    for pixel in rgba.chunks_exact_mut(4).filter(|pixel| pixel[3] > 0) {
        let [body, sheen, white] = [0, 1, 2].map(|i| square[usize::from(pixel[i])]);
        for i in 0..3 {
            let lit = body * ink[i] + sheen * tint[i] + white;
            pixel[i] = encoded[(lit.min(1.) * 4095.) as usize];
        }
    }
    Pixels::from_rgba(width, height, rgba)
}

const ARM: &[u8] = include_bytes!("../assets/tonearm.png");
const PIVOT: &[u8] = include_bytes!("../assets/pivot.png");

#[cfg(target_os = "android")]
fn player_parts() -> &'static [rune::Image; 2] {
    static PARTS: OnceLock<[rune::Image; 2]> = OnceLock::new();
    PARTS.get_or_init(|| {
        static CACHE: OnceLock<rune::ImageCache> = OnceLock::new();
        let cache = CACHE.get_or_init(|| rune::ImageCache::new(Arc::new(|| {})));
        [cache.load(ARM), cache.load(PIVOT)]
    })
}

#[cfg(target_os = "android")]
pub(super) fn warm_player_parts() {
    // Decoding can finish before Rune registers the GPU upload worker.
    // Retry with the same image handles once the window is ready.
    for image in player_parts() {
        if !image.is_resident() {
            image.warm();
        }
    }
}

pub fn tonearm() -> &'static Pixels {
    #[cfg(target_os = "android")]
    return player_parts()[0].pixels();
    #[cfg(not(target_os = "android"))]
    {
        static IMAGE: OnceLock<Pixels> = OnceLock::new();
        IMAGE.get_or_init(|| decode(ARM))
    }
}

pub fn pivot() -> &'static Pixels {
    #[cfg(target_os = "android")]
    return player_parts()[1].pixels();
    #[cfg(not(target_os = "android"))]
    {
        static IMAGE: OnceLock<Pixels> = OnceLock::new();
        IMAGE.get_or_init(|| decode(PIVOT))
    }
}

pub fn portrait(credit: usize) -> &'static Pixels {
    artist_image(credit, large)
}

pub(super) fn portrait_tile(credit: usize) -> &'static Pixels {
    artist_image(credit, home_tile)
}

fn artist_image(credit: usize, load: fn(usize) -> &'static Pixels) -> &'static Pixels {
    if let Some(&i) = ARTIST_COVERS
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .get(credit)
    {
        return load(i);
    }
    #[cfg(any(test, feature = "capture"))]
    {
        const IMAGES: [&[u8]; 4] = [
            include_bytes!("../assets/luce.png"),
            include_bytes!("../assets/echo-park.png"),
            include_bytes!("../assets/tidal-lines.png"),
            include_bytes!("../assets/vela.png"),
        ];
        static PORTRAITS: [OnceLock<Pixels>; IMAGES.len()] =
            [const { OnceLock::new() }; IMAGES.len()];
        let index = credit % IMAGES.len();
        PORTRAITS[index].get_or_init(|| decode(IMAGES[index]))
    }
    #[cfg(not(any(test, feature = "capture")))]
    vinyl()
}

#[derive(Clone)]
pub(crate) struct Sleeve {
    pub pixels: Pixels,
    pub palette: Artwork,
}

impl Sleeve {
    pub fn new(pixels: Pixels) -> Self {
        Self {
            palette: extract(&pixels),
            pixels,
        }
    }

    pub fn decode(bytes: &[u8]) -> Option<Pixels> {
        let limits = rune::image::ImageLimits::new()
            .with_max_encoded_bytes(512 * 1024)
            .with_max_source_side(2048)
            .with_max_source_pixels(2_100_000)
            .with_max_source_alloc(16 * 1024 * 1024);
        let (w, h, rgba) = rune::image::raster_rgba_contain(bytes, 480, 360, limits).ok()?;
        Some(Pixels::from_rgba(w, h, rgba))
    }
}

fn extract(pixels: &Pixels) -> Artwork {
    pixels
        .with_rgba(|_, _, bytes| Artwork::from_rgba(bytes))
        .unwrap_or_else(|| Artwork::from_rgba(&[]))
}

pub fn palette(index: usize) -> Artwork {
    if index >= girabrani_library::track_count() {
        return overrides::colors(index - girabrani_library::track_count()).0;
    }
    if let Some(placeholder) = pending_preview(index) {
        static COLOR: OnceLock<Artwork> = OnceLock::new();
        return *COLOR.get_or_init(|| extract(placeholder));
    }
    *original(index)
        .palette
        .get_or_init(|| extract(sleeve(index)))
}

pub fn hero_palette(index: usize) -> Artwork {
    if index >= girabrani_library::track_count() {
        return overrides::colors(index - girabrani_library::track_count()).1;
    }
    if pending_preview(index).is_some() {
        return palette(index);
    }
    *original(index).hero_palette.get_or_init(|| {
        sleeve(index)
            .with_rgba(Artwork::from_image)
            .unwrap_or_else(|| palette(index))
    })
}

pub fn portrait_palette(credit: usize) -> Artwork {
    if let Some(&i) = ARTIST_COVERS
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .get(credit)
    {
        return palette(i);
    }
    static PALETTES: [OnceLock<Artwork>; 4] = [const { OnceLock::new() }; 4];
    *PALETTES[credit % PALETTES.len()].get_or_init(|| extract(portrait(credit)))
}

pub fn sleeve(index: usize) -> &'static Pixels {
    if index >= girabrani_library::track_count() {
        return &overrides::slot(index - girabrani_library::track_count()).thumb;
    }
    if let Some(placeholder) = pending_preview(index) {
        return placeholder;
    }
    #[cfg(any(test, feature = "capture"))]
    {
        const THUMBNAILS: [&[u8]; TRACKS] = [
            include_bytes!("../assets/apertura-thumb.png"),
            include_bytes!("../assets/blue-hour-thumb.png"),
            include_bytes!("../assets/cenere-thumb.png"),
            include_bytes!("../assets/dune-thumb.png"),
            include_bytes!("../assets/estate-thumb.png"),
            include_bytes!("../assets/faro-thumb.png"),
            include_bytes!("../assets/glass-harbor-thumb.png"),
            include_bytes!("../assets/halo-thumb.png"),
        ];
        original(index)
            .thumb
            .get_or_init(|| decode(THUMBNAILS[index]))
    }
    #[cfg(not(any(test, feature = "capture")))]
    original(index).thumb.get().unwrap_or_else(|| vinyl())
}

pub fn large(index: usize) -> &'static Pixels {
    if index >= girabrani_library::track_count() {
        return &overrides::slot(index - girabrani_library::track_count()).full;
    }
    if let Some(placeholder) = pending_preview(index) {
        return placeholder;
    }
    if index >= TRACKS && girabrani_library::local_track(index).is_some() {
        return original(index)
            .full
            .get_or_init(|| copy_pixels(sleeve(index)).unwrap_or_default());
    }
    #[cfg(any(test, feature = "capture"))]
    {
        original(index)
            .full
            .get_or_init(|| decode(WELCOME_ART[index]))
    }
    #[cfg(not(any(test, feature = "capture")))]
    original(index).full.get().unwrap_or_else(|| vinyl())
}

#[cfg(test)]
mod tests {
    use super::*;
    use girabrani_themes::Style;

    #[test]
    fn only_identical_encoded_covers_share_a_decode() {
        let mut full = FullCover::default();
        let first = full.slot(&[50, 0, 0]);
        assert!(Arc::ptr_eq(&first, &full.slot(&[50, 0, 0])));
        assert!(!Arc::ptr_eq(&first, &full.slot(&[51, 0, 0])));
    }

    #[test]
    fn serial_import_can_upgrade_a_thumbnail() {
        let bytes = WELCOME_ART[0];
        let mut cache = CoverCache::default();
        assert_eq!(cache.decode(bytes, true).unwrap().full.size().0, 0);
        assert_eq!(cache.decode(bytes, false).unwrap().full.size(), (640, 640));
        assert_eq!(cache.decode(bytes, true).unwrap().full.size().0, 0);
    }

    #[test]
    fn generated_art_shares_only_the_same_landscape() {
        let cache = landscape::Cache::default();
        let mut track = girabrani_library::LocalTrack {
            album: Some("First".into()),
            ..Default::default()
        };
        let preview = cache.cover(&track, true);
        assert_eq!(preview.full.size(), (0, 0));
        let first = cache.cover(&track, false);
        track.title = "Next song".into();
        let second = cache.cover(&track, false);
        let pixels = |image: &Pixels| image.with_rgba(|_, _, rgba| rgba.as_ptr()).unwrap();
        assert_eq!(pixels(&preview.thumb), pixels(&first.thumb));
        assert_eq!(pixels(&first.full), pixels(&second.full));
        assert_eq!(cache.cover(&track, true).full.size(), (0, 0));
        track.album = Some("Other".into());
        let other = cache.cover(&track, false);
        assert_ne!(pixels(&first.full), pixels(&other.full));
    }

    #[test]
    fn parallel_readers_reuse_full_pixels() {
        let full = Arc::default();
        let reader = || CoverCache {
            shared_full: Some(Arc::clone(&full)),
            ..Default::default()
        };
        let first = reader().decode(WELCOME_ART[0], false).unwrap().full;
        let second = reader().decode(WELCOME_ART[0], false).unwrap().full;
        assert_eq!(
            first.with_rgba(|_, _, rgba| rgba.as_ptr()).unwrap(),
            second.with_rgba(|_, _, rgba| rgba.as_ptr()).unwrap()
        );
    }

    fn luminance(rgb: u32) -> f32 {
        let linear = |shift: u32| {
            let channel = ((rgb >> shift) & 255) as f32 / 255.0;
            if channel <= 0.04045 {
                channel / 12.92
            } else {
                ((channel + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(16) + 0.7152 * linear(8) + 0.0722 * linear(0)
    }

    #[test]
    fn album_text_contrasts_with_player_gradients() {
        for i in 0..TRACKS {
            for dark in [false, true] {
                let colors = Style::Liquid.sheet_colors(hero_palette(i), dark, true);
                let bg = luminance(colors.base);
                let fg = luminance(colors.primary);
                assert!((bg.max(fg) + 0.05) / (bg.min(fg) + 0.05) >= 7., "track {i}");
            }
            for style in [Style::Liquid, Style::Material, Style::Miuix] {
                for dark in [false, true] {
                    let colors = style.player_colors(palette(i), dark);
                    let lights = style.player_lights(palette(i), dark);
                    for bg in [colors.base, colors.top]
                        .into_iter()
                        .chain(lights)
                        .map(luminance)
                    {
                        for fg in [colors.primary, colors.secondary, colors.accent].map(luminance) {
                            let ratio = (bg.max(fg) + 0.05) / (bg.min(fg) + 0.05);
                            assert!(
                                ratio >= 4.5,
                                "track {i}, {style:?}, dark={dark}, ratio={ratio}, bg={bg}, fg={fg}"
                            );
                        }
                    }
                }
            }
        }
    }
}

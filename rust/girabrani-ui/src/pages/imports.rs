//! Keep durable, seekable Android documents in place. Stage private copies
//! for transient handles and publish only validated tracks.
use super::*;
use crate::knob::Press;
use girabrani_library::{Catalog, LinkedDocument, LocalTrack, local_count};
use rune::{FileDialogOptions, FileHandle, prefs::Prefs};
use std::{
    collections::HashMap,
    fs,
    io::{self, Read, Seek, Write},
    path::{Component, Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const MANIFEST: &str = "music-files-v1";
const LINKED_MANIFEST: &str = "music-files-v2";
// Stable slot, content URI and display data for a temporarily offline source.
type Links = Vec<(usize, String, String, String, u32)>;
const STALL_TIMEOUT: Duration = Duration::from_secs(60);
const PROGRESS_INTERVAL: Duration = Duration::from_millis(200);
const EXTENSIONS: &[&str] = &["mp3", "m4a", "flac", "wav", "aac", "ogg", "oga", "opus"];
/// Linked songs use lazy cover previews, even when their tags are already ready.
type Batch = Vec<(LocalTrack, Option<art::PreparedCover>)>;

#[derive(Default)]
pub(crate) enum Progress {
    #[default]
    Idle,
    Working(Arc<Job>, Instant),
    Stalled,
    Ready(Summary),
    Done(usize, usize, usize),
    NoMatch,
    Empty,
    #[cfg(target_os = "android")]
    PermissionDenied,
    #[cfg(target_os = "android")]
    UpToDate,
    Failed,
}

// The worker never holds this lock while talking to a document provider.
// Taking the final commit and cancelling a job are mutually exclusive.
pub(crate) struct Job(Mutex<Transfer>);

struct Transfer {
    updated: Instant,
    current: usize,
    total: usize,
    name: String,
    bytes: u64,
    waiting_for_picker: bool,
    closed: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct Summary {
    pub first: usize,
    pub added: usize,
    pub lists: usize,
    pub skipped: usize,
}

impl Job {
    fn new() -> Self {
        Self(Mutex::new(Transfer {
            updated: Instant::now(),
            current: 0,
            total: 0,
            name: String::new(),
            bytes: 0,
            waiting_for_picker: false,
            closed: false,
        }))
    }

    fn file(&self, current: usize, total: usize, name: &str) -> io::Result<()> {
        let mut state = self.0.lock().unwrap();
        if state.closed {
            return Err(io::ErrorKind::Interrupted.into());
        }
        state.current = current;
        state.waiting_for_picker = false;
        state.total = total;
        state.name = name.to_owned();
        state.bytes = 0;
        state.updated = Instant::now();
        Ok(())
    }

    fn advance(&self, bytes: usize) -> bool {
        let mut state = self.0.lock().unwrap();
        state.waiting_for_picker = false;
        state.updated = Instant::now();
        state.bytes += bytes as u64;
        !state.closed
    }

    fn close(&self) -> bool {
        let mut state = self.0.lock().unwrap();
        state.updated = Instant::now();
        !std::mem::replace(&mut state.closed, true)
    }
}

// A stalled read can return after the user has already started another import.
// Keep all uncommitted files isolated until every source has been processed.
struct Staging {
    path: PathBuf,
    library: PathBuf,
    rollback: Vec<PathBuf>,
    covers: art::CoverCache,
    prefetch: Option<metadata::Prefetch>,
}

impl Staging {
    fn new(library: PathBuf) -> io::Result<Self> {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        fs::create_dir_all(&library)?;
        loop {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = library.with_file_name(format!(".music-import-{id}"));
            match fs::create_dir(&path) {
                Ok(()) => {
                    return Ok(Self {
                        path,
                        library,
                        rollback: Vec::new(),
                        covers: art::CoverCache::default(),
                        prefetch: None,
                    });
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
    }

    fn commit(
        &mut self,
        prefs: &mut Prefs,
        names: Vec<String>,
        links: Links,
        start: usize,
    ) -> io::Result<()> {
        for name in &names[start..] {
            let staged = self.path.join("tracks").join(name);
            if !staged.try_exists()? {
                continue; // Already on disk from an interrupted older import.
            }
            let target = self.library.join(name);
            fs::create_dir_all(target.parent().unwrap())?;
            fs::rename(staged, &target)?;
            self.rollback.push(target);
        }
        if links.is_empty() {
            prefs.set(MANIFEST, &names).map_err(io::Error::other)?;
        } else {
            prefs
                .set(LINKED_MANIFEST, &(names, links))
                .map_err(io::Error::other)?;
        }
        self.rollback.clear();
        Ok(())
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        for file in &self.rollback {
            let _ = fs::remove_file(file);
        }
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn valid_name(name: &str) -> bool {
    let path = Path::new(name);
    path.components()
        .all(|part| matches!(part, Component::Normal(_)))
        && !name.contains(['\\', '\0'])
        && path
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|ext| {
                EXTENSIONS
                    .iter()
                    .any(|known| known.eq_ignore_ascii_case(ext))
            })
}

fn directory(prefs: &Prefs) -> io::Result<std::path::PathBuf> {
    let root = prefs
        .path()
        .and_then(Path::parent)
        .ok_or(io::ErrorKind::NotFound)?;
    Ok(root.join("Music"))
}

fn manifest(prefs: &Prefs) -> io::Result<(Vec<String>, Links)> {
    let (names, links): (Vec<String>, Links) = if prefs.contains(LINKED_MANIFEST) {
        prefs
            .get(LINKED_MANIFEST)
            .ok_or(io::ErrorKind::InvalidData)?
    } else if prefs.contains(MANIFEST) {
        (
            prefs.get(MANIFEST).ok_or(io::ErrorKind::InvalidData)?,
            Vec::new(),
        )
    } else {
        return Ok(Default::default());
    };
    if !names.iter().all(|name| valid_name(name))
        || links
            .iter()
            .any(|(id, uri, ..)| *id >= names.len() || !uri.starts_with("content://"))
        || links.windows(2).any(|pair| pair[0].0 >= pair[1].0)
    {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok((names, links))
}

// Keep the audio index out of the frequently rewritten playback preferences.
// Slots are append-only. A stale or incomplete cache must never change a path
// or grant access to a document outside the validated manifest.
#[cfg(any(target_os = "android", test))]
mod device;
mod metadata;

#[cfg(any(target_os = "android", target_os = "ios", target_env = "ohos", test))]
struct Restored {
    tracks: Vec<LocalTrack>,
    missing: Vec<usize>,
}

#[cfg(any(target_os = "android", target_os = "ios", target_env = "ohos", test))]
fn read_library(prefs: &Prefs) -> io::Result<Restored> {
    #[cfg(target_os = "android")]
    let document = girabrani_platform::folder::linked_document;
    #[cfg(not(target_os = "android"))]
    let document = |uri| LinkedDocument {
        uri,
        open: |_| Err(io::ErrorKind::Unsupported.into()),
    };
    restore_tracks(prefs, document)
}

/// What a file name alone says about a song.
fn unread(path: PathBuf) -> LocalTrack {
    LocalTrack {
        replay_gain: [1.; 2],
        quality: "—".into(),
        artist: "—".into(),
        title: path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        path,
        ..Default::default()
    }
}

#[cfg(any(target_os = "android", target_os = "ios", target_env = "ohos", test))]
fn restore_tracks(prefs: &Prefs, document: fn(String) -> LinkedDocument) -> io::Result<Restored> {
    let dir = directory(prefs)?;
    let (names, links) = manifest(prefs)?;
    let mut links = links.into_iter().peekable();
    let mut tracks = Vec::with_capacity(names.len());
    let mut missing = Vec::new();
    for (i, name) in names.into_iter().enumerate() {
        let path = dir.join(name);
        let mut track = unread(path);
        if let Some((_, uri, title, artist, duration_ms)) = links.next_if(|entry| entry.0 == i) {
            track.document = Some(document(uri));
            track.title = title;
            track.artist = artist;
            track.duration_ms = duration_ms;
        }
        tracks.push(track);
    }
    metadata::load(&dir, &mut tracks, &mut missing);
    Ok(Restored { tracks, missing })
}

fn same_file(a: &Path, b: &Path) -> io::Result<bool> {
    let mut a = fs::File::open(a)?;
    let mut b = fs::File::open(b)?;
    let mut left = a.metadata()?.len();
    if b.metadata()?.len() != left {
        return Ok(false);
    }
    let (mut x, mut y) = ([0; 16384], [0; 16384]);
    while left > 0 {
        let n = left.min(x.len() as u64) as usize;
        a.read_exact(&mut x[..n])?;
        b.read_exact(&mut y[..n])?;
        if x[..n] != y[..n] {
            return Ok(false);
        }
        left -= n as u64;
    }
    Ok(true)
}

type Selected = (PathBuf, FileHandle, Option<LinkedDocument>);
type Selection = Vec<Selected>;

enum Incoming {
    Copy(bool),
    Link(LinkedDocument, fs::File),
    Known(usize),
}

struct Imported {
    batch: Batch,
    prefetch: Option<metadata::Prefetch>,
    lists: Vec<Playlist>,
    skipped: usize,
    audio_files: usize,
}

// Compare while reading the provider. Even a non-seekable stream can be
// imported in one pass: on a mismatch, recover its matching prefix locally.
fn copy_changed(
    mut input: impl Read,
    existing: &Path,
    temp: &Path,
    job: &Job,
    buffer: &mut [u8],
    compare: &mut [u8],
) -> io::Result<bool> {
    let mut previous = match fs::File::open(existing) {
        Ok(file) => Some(file),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let mut matched = 0;
    let mut output = None;
    loop {
        let n = match input.read(buffer) {
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            result => result?,
        };
        if !job.advance(n) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        if let Some(old) = &mut previous {
            if n == 0 && matched == old.metadata()?.len() {
                return Ok(false);
            }
            if n > 0 && old.read_exact(&mut compare[..n]).is_ok() && buffer[..n] == compare[..n] {
                matched += n as u64;
                continue;
            }
        }
        if output.is_none() {
            let mut out = fs::File::create(temp)?;
            if let Some(mut old) = previous.take() {
                old.rewind()?;
                if io::copy(&mut old.take(matched), &mut out)? != matched {
                    return Err(io::ErrorKind::UnexpectedEof.into());
                }
            }
            output = Some(out);
        }
        if n == 0 {
            return Ok(true);
        }
        output.as_mut().unwrap().write_all(&buffer[..n])?;
    }
}

fn prepare_source(
    stage: &mut Staging,
    relative: &Path,
    temp: &Path,
    incoming: Incoming,
    index: usize,
    known: &HashMap<PathBuf, usize>,
    batch: &mut Batch,
) -> io::Result<usize> {
    let mut target = stage.library.join(relative);
    if let Incoming::Known(id) = incoming {
        return Ok(id);
    }
    if let Incoming::Copy(false) = incoming {
        if let Some(&id) = known.get(&target) {
            return Ok(id);
        }
        // A previous import may have stopped before publishing its manifest.
        let (track, cover) =
            art::prepare_track(index, &target, &mut stage.covers).map_err(io::Error::other)?;
        batch.push((track, Some(cover)));
        return Ok(index);
    }
    let mut staged = stage.path.join("tracks").join(relative);
    let mut suffix = 2;
    while known.contains_key(&target) || staged.try_exists()? || target.try_exists()? {
        let existing = if staged.try_exists()? {
            &staged
        } else {
            &target
        };
        if matches!(incoming, Incoming::Copy(true))
            && (existing == &staged || suffix > 2)
            && existing.is_file()
            && same_file(temp, existing)?
        {
            fs::remove_file(temp)?;
            if let Some(&id) = known.get(&target) {
                return Ok(id);
            }
            let (track, cover) =
                art::prepare_track(index, &target, &mut stage.covers).map_err(io::Error::other)?;
            batch.push((track, Some(cover)));
            return Ok(index);
        }
        let stem = relative.file_stem().unwrap().to_string_lossy();
        let ext = relative.extension().unwrap().to_string_lossy();
        target.set_file_name(format!("{stem} ({suffix}).{ext}"));
        staged.set_file_name(target.file_name().unwrap());
        suffix += 1;
    }
    if let Incoming::Link(doc, file) = incoming {
        stage
            .prefetch
            .get_or_insert_with(metadata::Prefetch::new)
            .offer(index, &target, file);
        let mut track = unread(target);
        track.document = Some(doc);
        batch.push((track, None));
        return Ok(index);
    }
    fs::create_dir_all(staged.parent().unwrap())?;
    fs::rename(temp, &staged)?;
    let mut track = art::prepare_track(index, &staged, &mut stage.covers)
        .inspect_err(|_| {
            let _ = fs::remove_file(&staged);
        })
        .map_err(io::Error::other)?;
    track.0.path = target;
    batch.push((track.0, Some(track.1)));
    Ok(index)
}

fn playlist_file(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("m3u") || ext.eq_ignore_ascii_case("m3u8"))
}

// Keep open handles and temporary copies bounded even when an early song
// stalls. Each reader has a rendezvous channel. Only the consumer assigns
// slots, resolves name collisions and decodes artwork, in selection order.
fn read_audio(
    files: &Selection,
    job: &Job,
    dir: &Path,
    scratch: &Path,
    linked: &HashMap<&str, usize>,
    mut accept: impl FnMut(&Path, PathBuf, io::Result<Incoming>),
) -> io::Result<usize> {
    let audio: Vec<_> = files
        .iter()
        .filter(|(path, ..)| !playlist_file(path))
        .collect();
    // Concurrent copies overlap provider latency with disk writes. Links
    // already overlap their descriptor probe with the metadata reader.
    let limit = if cfg!(any(target_os = "android", test))
        && audio.iter().all(|(_, _, doc)| doc.is_none())
    {
        2
    } else {
        1
    };
    let width = audio.len().min(limit);
    std::thread::scope(|scope| {
        let mut readers = Vec::with_capacity(width);
        let audio = &audio;
        for lane in 0..width {
            let (send, receive) = std::sync::mpsc::sync_channel(0);
            readers.push(receive);
            scope.spawn(move || {
                let mut buffer = Vec::new();
                let mut compare = Vec::new();
                for i in (lane..audio.len()).step_by(width) {
                    if job.0.lock().unwrap().closed {
                        break;
                    }
                    let (relative, file, document) = audio[i];
                    let temp = scratch.join(format!("incoming-{i}"));
                    let mut read = || -> io::Result<Incoming> {
                        if !relative.to_str().is_some_and(valid_name) {
                            return Err(io::ErrorKind::InvalidInput.into());
                        }
                        let target = dir.join(relative);
                        let input: Box<dyn Read + Send> = if let Some(doc) = document {
                            if let Some(&id) = linked.get(doc.uri.as_str()) {
                                return Ok(Incoming::Known(id));
                            }
                            #[cfg(any(target_os = "android", test))]
                            if !linked.is_empty()
                                && let Some(alias) = device::storage_id(&doc.uri)
                                && let Some(&id) = linked.get(alias.as_str())
                            {
                                return Ok(Incoming::Known(id));
                            }
                            let mut input = (doc.open)(&doc.uri)?;
                            if !target.try_exists()? && input.rewind().is_ok() {
                                return Ok(Incoming::Link(doc.clone(), input));
                            }
                            Box::new(input)
                        } else {
                            file.reader()?
                        };
                        buffer.resize(256 * 1024, 0);
                        compare.resize(buffer.len(), 0);
                        copy_changed(input, &target, &temp, job, &mut buffer, &mut compare)
                            .map(Incoming::Copy)
                    };
                    let result = read();
                    if send.send((temp, result)).is_err() {
                        break;
                    }
                }
            });
        }
        for (i, (path, file, _)) in audio.iter().enumerate() {
            job.file(i + 1, files.len(), file.name())?;
            // Drop other workers' waiting descriptors on cancel, even if a
            // provider is still blocking the next read in selection order.
            let (temp, result) = loop {
                let received = readers[i % width].recv_timeout(PROGRESS_INTERVAL);
                if job.0.lock().unwrap().closed {
                    return Err(io::ErrorKind::Interrupted.into());
                }
                match received {
                    Ok(item) => break item,
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
                    Err(_) => return Err(io::ErrorKind::BrokenPipe.into()),
                }
            };
            accept(path, temp, result);
        }
        Ok(audio.len())
    })
}

fn import(prefs: &mut Prefs, start: usize, files: &Selection, job: &Job) -> io::Result<Imported> {
    let dir = directory(prefs)?;
    let mut stage = Staging::new(dir.clone())?;
    let (mut names, mut links) = manifest(prefs)?;
    if names.len() != start {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut known: HashMap<_, _> = names
        .iter()
        .enumerate()
        .map(|(id, name)| (dir.join(name), id))
        .collect();
    let mut paths = HashMap::new();
    let linked: HashMap<_, _> = links
        .iter()
        .map(|(i, uri, ..)| (uri.as_str(), *i))
        .collect();
    #[cfg(target_os = "android")]
    let aliases = if !linked.is_empty() && girabrani_platform::folder::device_permitted() {
        device::aliases(&names, &links)
    } else {
        Vec::new()
    };
    #[cfg(target_os = "android")]
    let linked = {
        let mut slots = linked;
        slots.extend(aliases.iter().map(|(alias, id)| (alias.as_str(), *id)));
        slots
    };
    let mut batch = Vec::new();
    let mut skipped = 0;
    let scratch = stage.path.clone();
    let audio_files = read_audio(
        files,
        job,
        &dir,
        &scratch,
        &linked,
        |relative: &Path, temp: PathBuf, source: io::Result<Incoming>| {
            if let Some(tags) = &mut stage.prefetch {
                tags.drain(start, &mut batch);
            }
            let result = source.and_then(|incoming| {
                prepare_source(
                    &mut stage,
                    relative,
                    &temp,
                    incoming,
                    names.len(),
                    &known,
                    &mut batch,
                )
            });
            let Ok(id) = result else {
                let _ = fs::remove_file(temp);
                skipped += 1;
                return;
            };
            paths.insert(relative.to_owned(), id);
            if id == names.len() {
                let target = &batch[id - start].0.path;
                names.push(
                    target
                        .strip_prefix(&dir)
                        .unwrap()
                        .to_string_lossy()
                        .into_owned(),
                );
                known.insert(target.clone(), id);
            } else {
                skipped += 1;
            }
        },
    )?;
    let mut lists = Vec::new();
    for (i, (relative, file, _)) in files
        .iter()
        .filter(|(path, ..)| playlist_file(path))
        .enumerate()
    {
        job.file(audio_files + i + 1, files.len(), file.name())?;
        let name = relative.file_stem().unwrap_or_default().to_string_lossy();
        let result = file.reader().and_then(|input| {
            girabrani_library::m3u::import_paths(input, relative, &names, &paths)
        });
        match result {
            Ok((tracks, missing))
                if !tracks.is_empty() && !name.trim().is_empty() && name.len() <= 256 =>
            {
                lists.push(Playlist {
                    name: name.trim().into(),
                    tracks,
                    rule: None,
                });
                skipped += missing;
            }
            _ => skipped += 1,
        }
    }
    if !job.close() {
        return Err(io::ErrorKind::Interrupted.into());
    }
    if !batch.is_empty() {
        for (offset, (track, _)) in batch.iter().enumerate() {
            if let Some(doc) = &track.document {
                links.push((
                    start + offset,
                    doc.uri.clone(),
                    track.title.clone(),
                    track.artist.clone(),
                    track.duration_ms,
                ));
            }
        }
        stage.commit(prefs, names, links, start)?;
        if let Some(tags) = &mut stage.prefetch {
            tags.drain(start, &mut batch);
        }
        metadata::save(
            &dir,
            batch
                .iter()
                .enumerate()
                .filter(|(offset, (_, cover))| {
                    cover.is_some()
                        || stage
                            .prefetch
                            .as_ref()
                            .is_some_and(|tags| tags.loaded(start + offset))
                })
                .map(|(offset, (track, _))| (start + offset, track)),
        );
    }
    Ok(Imported {
        batch,
        prefetch: stage.prefetch.take(),
        lists,
        skipped,
        audio_files,
    })
}

fn publish(start: usize, batch: Batch) -> Result<Catalog, &'static str> {
    let (files, covers): (Vec<_>, Vec<_>) = batch.into_iter().unzip();
    girabrani_library::append_tracks(start, files)?;
    for (i, cover) in covers.into_iter().enumerate() {
        if let Some(cover) = cover {
            art::install_original(start + i, cover);
        }
    }
    let catalog = Catalog::album();
    art::index_covers(&catalog);
    Ok(catalog)
}

#[cfg(any(target_os = "android", target_os = "ios", target_env = "ohos"))]
pub(crate) fn restore(prefs: &Prefs) -> io::Result<Vec<usize>> {
    if local_count() > 0 {
        return Ok(Vec::new());
    }
    let Restored { tracks, missing } = read_library(prefs)?;
    if !tracks.is_empty() {
        girabrani_library::start_session(tracks).map_err(io::Error::other)?;
    }
    Ok(missing)
}

#[cfg(any(target_os = "android", target_os = "ios", target_env = "ohos"))]
pub(crate) use metadata::recover;

impl State {
    fn finish_import(&mut self, start: usize, imported: Imported, tx: &mut Tx) {
        let Imported {
            batch,
            prefetch: _,
            lists,
            skipped,
            audio_files,
        } = imported;
        let added = batch.len();
        let onboarding = self.welcome == Some(crate::welcome::Step::Music);
        let mut count = 0;
        if added > 0 && !self.install_tracks(start, batch, tx) {
            self.pages.import = Progress::Failed;
            return;
        }
        'lists: for mut list in lists {
            let original = list.name.clone();
            let mut suffix = 2;
            while let Some(existing) = self
                .pages
                .lists
                .iter()
                .find(|old| old.name.eq_ignore_ascii_case(&list.name))
            {
                if existing.rule.is_none() && existing.tracks == list.tracks {
                    continue 'lists;
                }
                list.name = format!("{original} ({suffix})");
                suffix += 1;
            }
            if list.name.len() <= 256 {
                self.pages.lists.push(list);
                count += 1;
            }
        }
        self.pages.import = if audio_files == 0 && count == 0 {
            if skipped == 0 {
                Progress::Empty
            } else {
                Progress::NoMatch
            }
        } else {
            Progress::Done(added, count, skipped)
        };
        if added == 0 && count == 0 {
            return;
        }
        if onboarding {
            crate::welcome::finish(self, tx);
        } else {
            self.save_settings();
        }
        // The first import also covers users who skipped the welcome. A later
        // background import must not take over a screen the user navigated to.
        if start == 0 || onboarding || self.pages.current() == Some(Route::ImportMusic) {
            let first = if added > 0 {
                start
            } else {
                // Only playlists with at least one resolved track are imported.
                self.pages.lists[self.pages.lists.len() - count].tracks[0]
            };
            self.pages.import = Progress::Ready(Summary {
                first,
                added,
                lists: count,
                skipped,
            });
            tx.animated();
            tx.blur();
        }
    }

    fn install_tracks(&mut self, start: usize, batch: Batch, tx: &mut Tx) -> bool {
        let Ok(mut catalog) = publish(start, batch) else {
            return false;
        };
        if start == 0 {
            #[cfg(any(target_os = "android", target_os = "ios", target_env = "ohos"))]
            if let Some(handle) = self.handle.clone() {
                art::start_previews(handle);
            }
            let directory = self.pages.artwork.directory.take();
            *self = State {
                settings: std::mem::take(&mut self.settings),
                style: self.style,
                handle: self.handle.take(),
                output: self.output.take(),
                catalog,
                library_ready: true,
                tab: crate::Tab::Home,
                ..crate::initial_state()
            };
            self.pages.artwork.directory = directory;
            self.replace_queue((0..local_count()).collect());
            if let Some(output) = &self.output {
                output.set_repeat(self.repeat);
                output.set_pause_after(None);
            }
            self.update_tempo();
            self.command(0, false, Some(0));
        } else {
            tx.instant();
            for (i, track) in self.catalog.tracks().iter().enumerate().take(start) {
                catalog.rename(i, track.title.clone());
            }
            self.catalog = catalog;
            self.resume.grow();
            self.ratings.grow();
            self.favorites.grow();
            self.play_counts.grow();
            self.lyrics.grow();
            self.pages.covers.grow();
            self.pages.artwork.saved.grow();
            self.pages.envelopes.grow();
            self.pages.years.grow();
            self.pages.composers.grow();
            self.populate_tags(start);
        }
        #[cfg(target_os = "android")]
        self.publish_artwork();
        true
    }
}

impl Progress {
    /// Files finished and files found, once the scan has counted them.
    pub(crate) fn copied(&self) -> Option<(usize, usize)> {
        let Self::Working(job, _) = self else {
            return None;
        };
        let state = job.0.lock().unwrap();
        (state.total > 0).then(|| (state.current.saturating_sub(1), state.total))
    }

    pub(crate) fn busy(&self) -> bool {
        matches!(self, Self::Working(..))
    }

    fn start(&mut self, tx: &mut Tx) -> Arc<Job> {
        let job = Arc::new(Job::new());
        *self = Self::Working(job.clone(), Instant::now());
        tx.wake_after(PROGRESS_INTERVAL);
        job
    }

    // Time spent choosing a folder or responding to the OS permission
    // dialog does not count towards the provider read timeout.
    #[cfg(any(target_os = "android", test))]
    fn picker(&mut self, tx: &mut Tx) -> Arc<Job> {
        let job = self.start(tx);
        job.0.lock().unwrap().waiting_for_picker = true;
        job
    }

    fn owns(&self, job: &Arc<Job>) -> bool {
        matches!(self, Self::Working(active, _) if Arc::ptr_eq(active, job))
    }

    pub(crate) fn cancel(&mut self) -> bool {
        if let Self::Working(job, _) = self
            && job.close()
        {
            #[cfg(any(target_os = "android", target_os = "ios"))]
            girabrani_platform::folder::cancel();
            *self = Self::Idle;
            return true;
        }
        false
    }

    pub(crate) fn poll(&mut self, tx: &mut Tx) -> bool {
        let Self::Working(job, last) = self else {
            return false;
        };
        let mut state = job.0.lock().unwrap();
        if !state.closed && !state.waiting_for_picker && state.updated.elapsed() >= STALL_TIMEOUT {
            state.closed = true;
            drop(state);
            #[cfg(any(target_os = "android", target_os = "ios"))]
            girabrani_platform::folder::cancel();
            *self = Self::Stalled;
            return true;
        }
        tx.wake_after(PROGRESS_INTERVAL);
        if state.updated > *last && last.elapsed() >= PROGRESS_INTERVAL {
            *last = Instant::now();
            return true;
        }
        false
    }

    pub(crate) fn message(&self, t: &Strings) -> Option<String> {
        match *self {
            Self::Empty => Some(t.no_audio.into()),
            Self::NoMatch => Some(t.playlist_no_match.into()),
            Self::Stalled => Some(t.import_status[3].into()),
            Self::Done(n, lists, missed) => {
                let mut message = t.import_music[2].replace("%1$d", &n.to_string());
                if lists > 0 {
                    message.push_str(&format!("   ·   {} {}", t.playlists, lists));
                }
                if missed > 0 {
                    message.push_str("   ·   ");
                    message.push_str(&t.import_music[3].replace("%1$d", &missed.to_string()));
                }
                Some(message)
            }
            #[cfg(target_os = "android")]
            Self::PermissionDenied => Some(t.device_denied.to_owned()),
            #[cfg(target_os = "android")]
            Self::UpToDate => Some(t.device_current.to_owned()),
            Self::Failed => Some(t.file_failed.to_owned()),
            _ => None,
        }
    }
}

fn run_import(handle: rune::AppHandle<State>, files: Selection, job: Arc<Job>) {
    let start = local_count();
    let mut prefs = Prefs::open("dev.cmdrchara.girabrani");
    let result = import(&mut prefs, start, &files, &job);
    deliver(handle, job, start, result);
}

fn deliver(
    handle: rune::AppHandle<State>,
    job: Arc<Job>,
    start: usize,
    mut result: io::Result<Imported>,
) {
    let prefetch = result
        .as_mut()
        .ok()
        .and_then(|imported| imported.prefetch.take());
    let unread: Vec<_> = result
        .iter()
        .flat_map(|imported| imported.batch.iter().enumerate())
        .filter(|(offset, (_, cover))| {
            cover.is_none()
                && !prefetch
                    .as_ref()
                    .is_some_and(|tags| tags.loaded(start + offset))
        })
        .map(|(offset, _)| start + offset)
        .collect();
    let (installed, ready) = std::sync::mpsc::sync_channel(1);
    let app = handle.clone();
    app.update(move |s, tx| {
        if s.pages.import.owns(&job) {
            match result {
                Ok(imported) => {
                    s.finish_import(start, imported, tx);
                    let _ = installed.send(());
                }
                Err(_) => s.pages.import = Progress::Failed,
            }
        }
    });
    // The songs are on screen. Read remaining tags in pages, as after a restore.
    if !unread.is_empty() && ready.recv().is_ok() {
        #[cfg(any(target_os = "android", target_os = "ios", target_env = "ohos"))]
        recover(handle, unread, prefetch);
        #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
        drop(prefetch);
    }
}

fn selection(files: Vec<FileHandle>) -> Selection {
    files
        .into_iter()
        .map(|file| (PathBuf::from(file.name()), file, None))
        .collect()
}

fn choose_files(tx: &mut Tx, title: &str, playlist: bool) {
    let options = FileDialogOptions {
        title: title.into(),
        ..Default::default()
    };
    let options = if playlist {
        options.filter("M3U", &["m3u", "m3u8"])
    } else {
        let audio = options.filter("Audio", EXTENSIONS);
        // Android's media provider can label the same WAV as audio/x-wav.
        #[cfg(target_os = "android")]
        let audio = audio.filter("WAV", &["audio/x-wav"]);
        audio
    };
    tx.pick_files(options, move |s: &mut State, result, tx| {
        let files = match result {
            Ok(None) => return,
            Ok(Some(files)) => files,
            Err(_) => {
                s.pages.import = Progress::Failed;
                return;
            }
        };
        if s.pages.import.busy() {
            return;
        }
        let Some(handle) = s.handle.clone() else {
            return;
        };
        let job = s.pages.import.start(tx);
        std::thread::spawn(move || run_import(handle, selection(files), job));
    });
}

#[cfg(any(target_os = "android", target_os = "ios", target_env = "ohos"))]
impl rune::FileHandleProvider for FolderDocument {
    fn reader(&self) -> io::Result<Box<dyn io::Read + Send>> {
        Ok(Box::new(self.0.open()?))
    }
}

#[cfg(any(target_os = "android", target_os = "ios", target_env = "ohos"))]
struct FolderDocument(girabrani_platform::folder::Document);

#[cfg(any(target_os = "android", target_os = "ios", target_env = "ohos"))]
fn choose_folder(s: &mut State, tx: &mut Tx, link: bool) {
    if s.pages.import.busy() {
        return;
    }
    let Some(handle) = s.handle.clone() else {
        return;
    };
    #[cfg(not(target_env = "ohos"))]
    {
        #[cfg(target_os = "android")]
        let job = s.pages.import.picker(tx);
        #[cfg(not(target_os = "android"))]
        let job = s.pages.import.start(tx);
        let scan = job.clone();
        let started = girabrani_platform::folder::choose(
            link,
            move || scan.advance(0),
            move |result| import_folder(handle, job, result),
        );
        if !started {
            s.pages.import = Progress::Failed;
        }
    }
    #[cfg(target_env = "ohos")]
    {
        let _ = link;
        tx.open_folder(
            FileDialogOptions::default(),
            move |s: &mut State, result, tx| {
                let root = match result {
                    Ok(Some(root)) if !s.pages.import.busy() => root,
                    Ok(_) => return,
                    Err(_) => {
                        s.pages.import = Progress::Failed;
                        return;
                    }
                };
                let job = s.pages.import.start(tx);
                std::thread::spawn(move || {
                    let files = girabrani_platform::folder::scan(root, &|| job.advance(0));
                    import_folder(handle, job, files);
                });
            },
        );
    }
}

#[cfg(any(target_os = "android", target_os = "ios", target_env = "ohos"))]
fn import_folder(
    handle: rune::AppHandle<State>,
    job: Arc<Job>,
    result: girabrani_platform::folder::Selection,
) {
    match result {
        Ok(Some(mut documents)) => {
            documents.sort_by(|a, b| a.relative.cmp(&b.relative));
            let files = documents
                .into_iter()
                .filter_map(|doc| {
                    let path = doc.relative.clone();
                    if !valid_name(path.to_str()?) && !playlist_file(&path) {
                        return None;
                    }
                    let name = path.file_name()?.to_str()?.to_owned();
                    let document = doc.link();
                    Some((
                        path,
                        FileHandle::from_provider(name, FolderDocument(doc)),
                        document,
                    ))
                })
                .collect();
            run_import(handle, files, job);
        }
        other => {
            handle.update(move |s, _| {
                if s.pages.import.owns(&job) {
                    s.pages.import = if other.is_err() {
                        Progress::Failed
                    } else {
                        Progress::Idle
                    };
                }
            });
        }
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
fn choose_folder(s: &mut State, tx: &mut Tx, _link: bool) {
    crate::welcome::finish(s, tx);
    s.show(Route::OpenMusic, tx);
}

#[cfg(any(target_os = "android", target_os = "ios", target_env = "ohos"))]
pub(crate) fn link(l: Layout, t: &Strings) -> El {
    let item = row()
        .key("open-music")
        .role("button")
        .focusable(true)
        .label(t.open_music)
        .on_press(|s: &mut State, tx: &mut Tx| s.show(Route::ImportMusic, tx));
    l.library_actions(vec![(&FOLDER, t.open_music, item)])
}

pub(crate) fn progress_panel(s: &State, l: Layout, t: &Strings) -> Option<El> {
    let Progress::Working(job, _) = &s.pages.import else {
        return None;
    };
    let state = job.0.lock().unwrap();
    let [scanning, template, cancel, _, saving] = t.import_status;
    let title = if state.closed {
        saving.to_owned()
    } else if state.total == 0 {
        scanning.to_owned()
    } else {
        template
            .replace("%1$d", &state.current.to_string())
            .replace("%2$d", &state.total.to_string())
    };
    let mut panel = col()
        .key("import-progress")
        .w_full()
        .gap(10.)
        .px(16.)
        .py(16.)
        .radius(l.tokens().group_radius)
        .fill(l.surface())
        .child(l.preference_label(&title, 17., 640., l.primary));
    if state.total > 0 && !state.closed {
        panel = panel
            .child(
                crate::label(&state.name, 14. * l.scale, 480., l.secondary)
                    .truncate()
                    .w_full()
                    .min_w(0.),
            )
            .child(
                row()
                    .w_full()
                    .h(5.)
                    .radius(3.)
                    .fill(l.accent.alpha(0.16))
                    .child(
                        el().h_full()
                            .radius(3.)
                            .fill(l.accent)
                            .grow((state.current - 1) as f32),
                    )
                    .child(el().grow((state.total - state.current + 1) as f32)),
            );
    }
    if !state.closed {
        panel = panel.child(
            crate::settings::button("cancel-import", cancel, l, rune::Align::Center)
                .fill(l.accent.alpha(0.14))
                .on_press(|s: &mut State, _: &mut Tx| {
                    s.pages.import.cancel();
                }),
        );
    }
    Some(panel)
}

#[cfg(target_os = "android")]
const COPY_FOLDER: rune::Icon = rune::Icon {
    name: "copy-music-folder",
    view: 24.,
    body: r#"<path d="M3 16V5a2 2 0 0 1 2-2h5l2 2h6m-9 4h11a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H8a1 1 0 0 1-1-1V10a1 1 0 0 1 1-1ZM11 15h6m-3-3v6" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

pub(crate) fn actions(s: &State, l: Layout, t: &Strings, setup_width: Option<f32>) -> El {
    if let Some(panel) = progress_panel(s, l, t) {
        return panel;
    }
    let choose = t.import_music[0];
    let playlist = t.import_playlist;
    let tiled = setup_width.is_some_and(|width| width >= 264. * l.scale);
    let button = |key: &str, name: &str, icon: &'static rune::Icon, index: usize| {
        let control = if setup_width.is_some() {
            let hint = t.source_hints[index];
            let tile = tiled && index >= 2;
            l.welcome_source(name, hint, icon, index == 0, tile)
                .label(format!("{name}. {hint}"))
        } else if index != 1 {
            let short = [t.music_compact[1], "", t.audio_files, t.playlist_file][index];
            return source(key, name, short, icon, l);
        } else {
            row()
                .label(name)
                .w_full()
                .min_h(56.)
                .px(18.)
                .py(12.)
                .gap(14.)
                .center_y()
                .radius(l.tokens().group_radius)
                .fill(l.surface())
                .pressed(l, 0.98)
                .press_scale_snap_reduced_motion(true)
                .child(rune::icon(icon, 23.).color(l.accent))
                .child(
                    l.preference_label(name, 17., 610., l.primary)
                        .min_w(0.)
                        .grow(1.),
                )
        };
        control.key(key).role("button").focusable(true)
    };
    let pair = || if tiled { row() } else { col() }.w_full().gap(10.);
    let folder = button("pick-folder", t.choose_folder, &FOLDER, 0)
        .on_press(|s: &mut State, tx: &mut Tx| choose_folder(s, tx, cfg!(target_os = "android")));
    #[cfg(target_os = "android")]
    let copy = Some(
        button("copy-folder", t.copy_folder, &COPY_FOLDER, 1)
            .on_press(|s: &mut State, tx: &mut Tx| choose_folder(s, tx, false)),
    );
    #[cfg(not(target_os = "android"))]
    let copy = None::<El>;
    #[cfg(target_os = "android")]
    let device = Some(
        l.welcome_source(t.device_music, t.device_hint, &library::NOTE, false, false)
            .key("device-music")
            .role("button")
            .focusable(true)
            .label(format!("{}. {}", t.device_music, t.device_hint))
            .on_press(device::choose),
    );
    #[cfg(not(target_os = "android"))]
    let device = None::<El>;
    let [music, playlist] = [
        button(
            "pick-music",
            if tiled { t.audio_files } else { choose },
            &library::NOTE,
            2,
        )
        .on_press(move |_: &mut State, tx: &mut Tx| choose_files(tx, choose, false)),
        button(
            "pick-playlist",
            if tiled { t.playlist } else { playlist },
            &crate::player::LIST,
            3,
        )
        .on_press(move |_: &mut State, tx: &mut Tx| choose_files(tx, playlist, true)),
    ];
    let mut body = col().w_full().gap(10.);
    body = if setup_width.is_some() {
        body.child(folder)
            .children(device)
            .children(copy)
            .child(pair().child(music).child(playlist))
    } else {
        let tiles = row().w_full().gap(10.);
        body.child(tiles.child(folder).child(music).child(playlist))
            .children(device)
            .children(copy)
    };
    if let Some(message) = s.pages.import.message(t) {
        body = body.child(note(&message, l).key("result"));
    }
    body
}

pub(super) fn page(s: &State, l: Layout, t: &'static Strings, width: f32) -> El {
    let body = col().w_full().gap(12.).child(actions(s, l, t, None));
    let hint = note(t.import_music[1], l);
    if local_count() == 0 {
        let side = (width * 0.62).min(260.);
        return body
            .child(blank_record(side, l).self_center().mt(32.))
            .child(hint.align(rune::Align::Center).mt(12.));
    }
    body.child(hint)
        .child(section(t.local_tracks, l).key("local-heading"))
        .child(collections::browser(s, Route::LocalTracks, l, t, width).key("local-files"))
}

#[cfg(feature = "capture")]
pub(crate) fn preview(progress: &mut Progress) {
    let job = progress.start(&mut Tx::default());
    job.file(37, 92, "Registrazione dal vivo.flac").unwrap();
    job.advance(12_700_000);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_first_import_takes_over_home_and_cancel_allows_retry() {
        use crate::tests::{album_runtime, tap};
        for width in [390., 1280.] {
            let mut rt = album_runtime(width, 820., 1.);
            rt.update(|s, tx| {
                s.library_ready = true;
                s.catalog = Catalog::default();
                s.selected = 0;
                s.music_deferred = true;
                s.tab = crate::Tab::Home;
                let job = s.pages.import.start(tx);
                job.file(2, 5, "Track.flac").unwrap();
            });
            rt.frame(0.016);
            assert!(rt.find("first-import").is_some());
            assert!(rt.find("record-label").is_some());
            assert!(rt.find("import-progress").is_some());
            assert_eq!(rt.state.pages.import.copied(), Some((1, 5)));
            tap(&mut rt, "cancel-import");
            assert!(rt.find("first-import").is_none());
            assert!(rt.find("empty-add-music").is_some());
            rt.update(|s, tx| {
                s.pages.import.start(tx);
            });
            rt.frame(0.016);
            assert!(rt.find("first-import").is_some());
            rt.update(|s, _| s.pages.import = Progress::Failed);
            rt.frame(0.016);
            assert!(rt.find("first-import").is_none());
            rt.update(|s, tx| {
                s.catalog = Catalog::album();
                s.pages.import.start(tx);
                s.show(Route::ImportMusic, tx);
            });
            rt.frame(0.016);
            assert!(rt.panic_report().is_none());
            assert!(rt.find("first-import").is_none());
            assert!(rt.find("import-progress").is_some());
        }
    }

    #[test]
    fn rescan_skips_writes_and_preserves_matching_prefixes() {
        let root = std::env::temp_dir().join(format!("girabrani-compare-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let old = root.join("track");
        let temp = root.join("incoming");
        fs::write(&old, b"12345678").unwrap();
        let copy = |source: &[u8]| {
            copy_changed(source, &old, &temp, &Job::new(), &mut [0; 4], &mut [0; 4]).unwrap()
        };
        assert!(!copy(b"12345678"));
        assert!(!temp.exists());
        for changed in ["1234", "12345678abc", "1234567x"] {
            assert!(copy(changed.as_bytes()));
            assert_eq!(fs::read(&temp).unwrap(), changed.as_bytes());
        }
        assert_eq!(fs::read(&old).unwrap(), b"12345678");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn import_summary_waits_for_a_destination_with_reduced_motion() {
        use crate::tests::{album_runtime, tap};
        for (button, destination) in [("import-home", None), ("import-lists", Some(Route::Lists))] {
            let mut rt = album_runtime(393., 852., 1.);
            rt.update(|s, tx| {
                s.finish_import(
                    0,
                    Imported {
                        batch: vec![],
                        prefetch: None,
                        lists: vec![Playlist {
                            name: "Mix".into(),
                            tracks: vec![1, 0],
                            rule: None,
                        }],
                        skipped: 0,
                        audio_files: 2,
                    },
                    tx,
                );
            });
            rt.frame(0.016);
            assert!(matches!(rt.state.pages.import, Progress::Ready(_)));
            tap(&mut rt, button);
            assert!(matches!(rt.state.pages.import, Progress::Idle));
            assert!(rt.state.tab == crate::Tab::Home);
            assert_eq!(rt.state.pages.current(), destination);
            assert!(!rt.state.player.open);
        }
    }

    #[test]
    fn needle_plays_the_import_then_opens_the_player() {
        use crate::tests::{album_runtime, tap};
        for key in ["import-play", "needle"] {
            let mut rt = album_runtime(393., 852., 1.);
            rt.state.output = Some(crate::Output::new(Arc::new(|_, _, _| {})));
            rt.update(|s, _| {
                s.pages.import = Progress::Ready(Summary {
                    first: 2,
                    added: 3,
                    lists: 0,
                    skipped: 0,
                });
            });
            rt.frame(0.016);
            tap(&mut rt, key);
            assert_eq!(rt.state.queue, [2, 3, 4]);
            assert_eq!(rt.state.selected, 2);
            let due = rt.state.needle.expect("the needle is landing");
            assert!(matches!(rt.state.pages.import, Progress::Ready(_)));
            rt.update(move |s, tx| {
                assert!(!crate::welcome::poll(s, due - 0.1, tx));
                assert!(!s.player.open);
                assert!(crate::welcome::poll(s, due, tx));
            });
            rt.frame(0.016);
            assert!(matches!(rt.state.pages.import, Progress::Idle));
            assert!(rt.state.needle.is_none() && rt.state.player.open);
            assert_eq!(rt.state.selected, 2);
        }
    }

    #[test]
    fn picker_does_not_time_out_until_the_provider_is_active() {
        let mut progress = Progress::Idle;
        let mut tx = Tx::default();
        let job = progress.picker(&mut tx);
        job.0.lock().unwrap().updated -= STALL_TIMEOUT;
        progress.poll(&mut tx);
        assert!(progress.busy());
        assert!(job.advance(0));
        job.0.lock().unwrap().updated -= STALL_TIMEOUT;
        progress.poll(&mut tx);
        assert!(matches!(progress, Progress::Stalled));
    }

    #[test]
    fn stalled_scan_releases_the_picker_and_ignores_late_progress() {
        let mut progress = Progress::Idle;
        let mut tx = Tx::default();
        let job = progress.start(&mut tx);
        job.0.lock().unwrap().updated -= STALL_TIMEOUT;
        assert!(progress.poll(&mut tx));
        assert!(matches!(progress, Progress::Stalled));
        let retry = progress.start(&mut tx);
        assert!(!job.advance(1024));
        assert!(progress.owns(&retry));
        assert!(progress.cancel());
        assert!(!progress.busy());
    }

    #[test]
    fn parallel_reads_can_finish_out_of_order_but_keep_the_selection_order() {
        use std::sync::mpsc::{self, Receiver, Sender};
        struct First(Mutex<Receiver<()>>);
        struct Second(Sender<()>);
        impl rune::FileHandleProvider for First {
            fn reader(&self) -> io::Result<Box<dyn Read + Send>> {
                self.0
                    .lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(5))
                    .map_err(io::Error::other)?;
                Ok(Box::new(io::Cursor::new([1u8])))
            }
        }
        impl rune::FileHandleProvider for Second {
            fn reader(&self) -> io::Result<Box<dyn Read + Send>> {
                self.0.send(()).map_err(io::Error::other)?;
                Ok(Box::new(io::Cursor::new([2u8])))
            }
        }
        let (send, receive) = mpsc::channel();
        let files = selection(vec![
            FileHandle::from_provider("A.wav", First(Mutex::new(receive))),
            FileHandle::from_bytes("Mix.m3u", b"B.wav\nA.wav".to_vec()),
            FileHandle::from_provider("B.wav", Second(send)),
            FileHandle::from_bytes("C.wav", vec![3]),
            FileHandle::from_bytes("D.wav", vec![4]),
            FileHandle::from_bytes("E.wav", vec![5]),
        ]);
        let root = std::env::temp_dir().join(format!("girabrani-lanes-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let mut bytes = vec![];
        let count = read_audio(
            &files,
            &Job::new(),
            &root,
            &root,
            &HashMap::new(),
            |_, temp, incoming| {
                assert!(matches!(incoming.unwrap(), Incoming::Copy(true)));
                bytes.extend(fs::read(temp).unwrap());
            },
        )
        .unwrap();
        assert_eq!(count, 5);
        assert_eq!(bytes, [1, 2, 3, 4, 5]);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn cancel_during_provider_read_discards_staged_audio_and_allows_retry() {
        struct StopOnOpen(Arc<Job>);
        impl rune::FileHandleProvider for StopOnOpen {
            fn reader(&self) -> io::Result<Box<dyn Read + Send>> {
                self.0.close();
                Ok(Box::new(io::Cursor::new(vec![1, 2, 3])))
            }
        }

        let root = std::env::temp_dir().join(format!("girabrani-stop-{}", std::process::id()));
        let mut prefs = Prefs::at(root.join("prefs.json"));
        let mut progress = Progress::Idle;
        let job = progress.start(&mut Tx::default());
        let first = FileHandle::from_bytes("First.wav", girabrani_audio::study_wav(0));
        let stop = FileHandle::from_provider("Stop.wav", StopOnOpen(job.clone()));
        let mut files = selection(vec![first, stop]);
        assert!(import(&mut prefs, 0, &files, &job).is_err());
        assert!(!root.join("Music/First.wav").exists());
        assert!(manifest(&prefs).unwrap().0.is_empty());
        files.pop();
        let next = progress.start(&mut Tx::default());
        assert!(!progress.owns(&job));
        assert_eq!(import(&mut prefs, 0, &files, &next).unwrap().batch.len(), 1);
        assert!(!progress.cancel());
        assert_eq!(manifest(&prefs).unwrap().0, ["First.wav"]);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn stalled_provider_and_missing_copies_keep_their_slots() {
        fn slow_document(uri: String) -> LinkedDocument {
            LinkedDocument {
                uri,
                open: |_| panic!("startup must not contact the provider"),
            }
        }
        let root = std::env::temp_dir().join(format!("girabrani-restore-{}", std::process::id()));
        let mut prefs = Prefs::at(root.join("prefs.json"));
        let names = vec!["Gone.wav", "Live.wav", "Last.wav"];
        let links: Links = vec![
            (
                1,
                "content://slow".into(),
                "Live".into(),
                "Band".into(),
                43000,
            ),
            (
                2,
                "content://last".into(),
                "Last".into(),
                "Band".into(),
                31000,
            ),
        ];
        prefs.set(LINKED_MANIFEST, &(names, links)).unwrap();
        let restored = restore_tracks(&prefs, slow_document).unwrap();
        assert_eq!(restored.missing, [0, 1, 2]);
        let batch = restored.tracks;
        assert_eq!(batch.len(), 3);
        assert_eq!(batch[0].title, "Gone");
        assert_eq!(batch[1].duration_ms, 43000);
        assert_eq!(batch[2].document.as_ref().unwrap().uri, "content://last");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn cached_library_restores_without_audio_and_recovers_only_stale_slots() {
        let root = std::env::temp_dir().join(format!("girabrani-index-{}", std::process::id()));
        let path = root.join("prefs.json");
        let mut prefs = Prefs::at(&path);
        let dir = directory(&prefs).unwrap();
        let mut names: Vec<_> = (0..1000).map(|i| format!("Album/{i}.wav")).collect();
        let tracks: Vec<_> = names
            .iter()
            .enumerate()
            .map(|(i, name)| LocalTrack {
                path: dir.join(name),
                title: format!("Title {i}"),
                artist: "Band".into(),
                album: Some("Studio".into()),
                number: Some(i as u32 + 1),
                duration_ms: 93_000,
                replay_gain: [0.8, 0.9],
                ..Default::default()
            })
            .collect();
        prefs.set(MANIFEST, &names).unwrap();
        metadata::save(&dir, tracks.iter().enumerate());
        let start = Instant::now();
        let restored = read_library(&Prefs::at(&path)).unwrap();
        eprintln!("Restored 1000 cached slots in {:?}", start.elapsed());
        assert!(restored.missing.is_empty());
        let last = &restored.tracks[999];
        assert_eq!(last.title, "Title 999");
        assert_eq!(last.album.as_deref(), Some("Studio"));
        assert_eq!(last.number, Some(1000));
        assert_eq!(last.replay_gain, [0.8, 0.9]);
        names[512] = "New.wav".into();
        prefs.set(MANIFEST, &names).unwrap();
        let restored = read_library(&prefs).unwrap();
        assert_eq!(restored.missing, [512]);
        assert_eq!(restored.tracks[512].title, "New");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn linked_folder_keeps_playlist_slots_without_copying_audio() {
        fn document(uri: String) -> LinkedDocument {
            LinkedDocument {
                uri,
                open: |uri| fs::File::open(uri.strip_prefix("content://").unwrap()),
            }
        }
        let root = std::env::temp_dir().join(format!("girabrani-link-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let path = root.join("prefs.json");
        let mut prefs = Prefs::at(&path);
        let old = selection(vec![FileHandle::from_bytes(
            "First.wav",
            girabrani_audio::study_wav(0),
        )]);
        import(&mut prefs, 0, &old, &Job::new()).unwrap();
        let source = root.join("Live.wav");
        fs::write(&source, girabrani_audio::study_wav(1)).unwrap();
        let files = vec![
            (
                "Show/Live.wav".into(),
                FileHandle::from_bytes("Live.wav", vec![]),
                Some(document(format!("content://{}", source.display()))),
            ),
            (
                "Mix.m3u8".into(),
                FileHandle::from_bytes("Mix.m3u8", b"Show/Live.wav\nFirst.wav".to_vec()),
                None,
            ),
        ];
        let result = import(&mut prefs, 1, &files, &Job::new()).unwrap();
        assert_eq!(result.lists[0].tracks, [1, 0]);
        let prefetch = result.prefetch.unwrap();
        let cached = prefetch.loaded(1);
        if cached {
            assert!(result.batch[0].0.duration_ms > 0);
            assert!(result.batch[0].0.document.is_some());
        } else {
            let tags: Vec<_> = prefetch.finish().into_iter().collect();
            assert_eq!(tags.len(), 1);
            assert_eq!(tags[0].0, 1);
            assert_eq!(tags[0].1.path, root.join("Music/Show/Live.wav"));
            assert!(tags[0].1.duration_ms > 0);
        }
        assert!(!root.join("Music/Show/Live.wav").exists());
        let mut prefs = Prefs::at(&path);
        let restored = restore_tracks(&prefs, document).unwrap();
        assert_eq!(restored.missing, if cached { vec![] } else { vec![1] });
        let restored = restored.tracks;
        assert_eq!(restored[1].title, "Live");
        assert!(restored[0].document.is_none());
        assert!(restored[1].document.is_some());
        assert!(girabrani_audio::file_waveform(&restored[1]).is_ok());
        fs::remove_file(source).unwrap();
        let offline = restore_tracks(&prefs, document).unwrap().tracks;
        assert_eq!(offline[1].duration_ms, restored[1].duration_ms);
        assert!(offline[0].open().is_ok());
        let rescan = import(&mut prefs, 2, &files, &Job::new()).unwrap();
        assert!(rescan.batch.is_empty());
        assert!(rescan.prefetch.is_none());
        assert_eq!(rescan.lists[0].tracks, [1, 0]);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn nested_playlists_resolve_relative_tracks_in_order_on_first_import_and_rescan() {
        let root = std::env::temp_dir().join(format!("girabrani-tree-{}", std::process::id()));
        let mut prefs = Prefs::at(root.join("prefs.json"));
        let files = vec![
            (
                "Mix/Sera.M3U8".into(),
                FileHandle::from_bytes(
                    "Sera.M3U8",
                    b"#EXTM3U\n../Live/Intro.wav\n../Studio/Intro.wav\nmissing.wav\n".to_vec(),
                ),
                None,
            ),
            (
                "Studio/Intro.wav".into(),
                FileHandle::from_bytes("Intro.wav", girabrani_audio::study_wav(0)),
                None,
            ),
            (
                "Live/Intro.wav".into(),
                FileHandle::from_bytes("Intro.wav", girabrani_audio::study_wav(1)),
                None,
            ),
            (
                "Preferiti.m3u".into(),
                FileHandle::from_bytes(
                    "Preferiti.m3u",
                    b"Studio\\Intro.wav\nLive/Intro.wav\nIntro.wav\n".to_vec(),
                ),
                None,
            ),
        ];
        for start in [0, 2] {
            let result = import(&mut prefs, start, &files, &Job::new()).unwrap();
            assert_eq!(result.batch.len(), 2 - start);
            assert_eq!(result.lists[0].name, "Sera");
            assert_eq!(result.lists[0].tracks, [1, 0]);
            assert_eq!(result.lists[1].tracks, [0, 1]);
            assert_eq!(result.skipped, 2 + start);
        }
        assert_eq!(read_library(&prefs).unwrap().tracks.len(), 2);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn mobile_import_roundtrips_document_copies_and_skips_invalid_or_duplicate_tracks() {
        let root = std::env::temp_dir().join(format!("girabrani-import-{}", std::process::id()));
        let path = root.join("prefs.json");
        let mut prefs = Prefs::at(&path);
        let wav =
            |name: &str, index| FileHandle::from_bytes(name, girabrani_audio::study_wav(index));
        let files = selection(vec![
            wav("Notte.wav", 0),
            wav("Notte.wav", 0),
            FileHandle::from_bytes("bad.wav", vec![1, 2]),
            wav("Notte.wav", 1),
        ]);
        let batch = import(&mut prefs, 0, &files, &Job::new()).unwrap().batch;
        assert_eq!(batch.len(), 2);
        assert_eq!(batch[0].0.title, "Notte");
        assert!(!valid_name("../outside.wav"));
        assert!(!root.join("Music/bad.wav").exists());
        assert!(import(&mut prefs, 0, &files, &Job::new()).is_err());
        let more = selection((0..8).map(|i| wav(&format!("Track {i}.wav"), i)).collect());
        assert_eq!(
            import(&mut prefs, 2, &more, &Job::new())
                .unwrap()
                .batch
                .len(),
            8
        );
        fs::remove_dir_all(root.join("Music")).unwrap();
        let restored = read_library(&Prefs::at(&path)).unwrap().tracks;
        assert_eq!(restored.len(), 10);
        assert_eq!(restored[1].title, "Notte (2)");
        assert_eq!(restored[9].duration_ms, 19_000);
        fs::remove_dir_all(root).unwrap();
    }
}

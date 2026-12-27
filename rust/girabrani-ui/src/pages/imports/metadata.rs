use super::*;

// Each page is independently replaceable so an interrupted migration or a
// later import only invalidates the slots that still need to be inspected.
const PAGE: usize = 512;
type Tags = (
    (String, Option<String>),
    (String, String, Option<String>, Option<String>),
    (Option<String>, Option<String>, Option<String>),
    (Option<u32>, Option<u32>),
    (String, bool, Option<u32>, u32, [f32; 2]),
);

fn page(dir: &Path, number: usize) -> Prefs {
    Prefs::at(
        dir.with_file_name("music-index")
            .join(format!("{number}.json")),
    )
}

fn identity(dir: &Path, track: &LocalTrack) -> (String, Option<String>) {
    let name = track.path.strip_prefix(dir).unwrap_or(&track.path);
    (
        name.to_string_lossy().into_owned(),
        track.document.as_ref().map(|d| d.uri.clone()),
    )
}

pub(super) fn save<'a>(dir: &Path, tracks: impl Iterator<Item = (usize, &'a LocalTrack)>) {
    static WRITE: Mutex<()> = Mutex::new(());
    let mut tracks = tracks.peekable();
    while let Some(&(first, _)) = tracks.peek() {
        let _guard = WRITE.lock().unwrap_or_else(|e| e.into_inner());
        let mut prefs = page(dir, first / PAGE);
        let mut entries: Vec<Option<Tags>> = prefs.get("tags-v1").unwrap_or_default();
        while let Some((i, track)) = tracks.next_if(|(i, _)| i / PAGE == first / PAGE) {
            let offset = i % PAGE;
            if entries.len() <= offset {
                entries.resize(offset + 1, None);
            }
            entries[offset] = Some((
                identity(dir, track),
                (
                    track.title.clone(),
                    track.artist.clone(),
                    track.album.clone(),
                    track.album_artist.clone(),
                ),
                (
                    track.genre.clone(),
                    track.composer.clone(),
                    track.year.clone(),
                ),
                (track.disc, track.number),
                (
                    track.quality.clone(),
                    track.mono,
                    track.bit_depth,
                    track.duration_ms,
                    track.replay_gain,
                ),
            ));
        }
        // The original manifest remains authoritative even if storage is full.
        let _ = prefs.set("tags-v1", &entries);
    }
}

#[cfg(any(target_os = "android", target_os = "ios", target_env = "ohos", test))]
pub(super) fn load(dir: &Path, tracks: &mut [LocalTrack], missing: &mut Vec<usize>) {
    for (number, chunk) in tracks.chunks_mut(PAGE).enumerate() {
        let entries: Vec<Option<Tags>> = page(dir, number).get("tags-v1").unwrap_or_default();
        let mut entries = entries.into_iter();
        for (offset, track) in chunk.iter_mut().enumerate() {
            let Some((_, names, tags, order, audio)) = entries
                .next()
                .flatten()
                .filter(|entry| entry.0 == identity(dir, track))
            else {
                missing.push(number * PAGE + offset);
                continue;
            };
            (track.title, track.artist, track.album, track.album_artist) = names;
            (track.genre, track.composer, track.year) = tags;
            (track.disc, track.number) = order;
            (
                track.quality,
                track.mono,
                track.bit_depth,
                track.duration_ms,
                track.replay_gain,
            ) = audio;
        }
    }
}

#[cfg(any(target_os = "android", target_os = "ios", target_env = "ohos"))]
pub(crate) fn recover(handle: rune::AppHandle<State>, mut missing: Vec<usize>) {
    use girabrani_library::local_track;
    if missing.is_empty() {
        return;
    }
    let Ok(dir) = directory(&Prefs::open("dev.cmdrchara.girabrani")) else {
        return;
    };
    // Private files can be indexed even while a linked provider is offline.
    missing.sort_by_key(|&i| local_track(i).is_some_and(|track| track.document.is_some()));
    let mut pending = Vec::new();
    let mut last = Instant::now();
    let mut reading_links = false;
    for i in missing {
        if !reading_links && local_track(i).is_some_and(|source| source.document.is_some()) {
            // Commit completed copies before touching a potentially offline provider.
            publish_tags(&handle, &dir, std::mem::take(&mut pending));
            reading_links = true;
        }
        if let Some(source) = local_track(i)
            && let Ok(file) = source.open()
            && let Ok(mut track) = girabrani_audio::read_metadata(&source.path, file, |_| {})
        {
            track.document = source.document.clone();
            pending.push((i, track));
        }
        if pending.len() >= PAGE || last.elapsed() >= Duration::from_secs(1) {
            publish_tags(&handle, &dir, std::mem::take(&mut pending));
            last = Instant::now();
        }
    }
    publish_tags(&handle, &dir, pending);
}

#[cfg(any(target_os = "android", target_os = "ios", target_env = "ohos"))]
fn publish_tags(handle: &rune::AppHandle<State>, dir: &Path, tracks: Vec<(usize, LocalTrack)>) {
    if tracks.is_empty() {
        return;
    }
    save(dir, tracks.iter().map(|(i, track)| (*i, track)));
    // Publish between frames so duration and album sort keys cannot change
    // while a list is being sorted on the render thread.
    let (published, ready) = std::sync::mpsc::sync_channel(1);
    handle.update(move |s, tx| {
        tx.instant();
        for (i, track) in tracks {
            let Some(previous) = girabrani_library::local_track(i) else {
                continue;
            };
            if s.catalog.tracks()[i].title == previous.title {
                s.catalog.rename(i, track.title.clone());
            }
            if s.pages.years[i].is_empty() {
                s.pages.years[i] = track.year.clone().unwrap_or_default();
            }
            if s.pages.composers[i].is_empty() {
                s.pages.composers[i] = track.composer.clone().unwrap_or_default();
            }
            girabrani_library::recover_metadata(i, track);
        }
        let _ = published.send(());
    });
    if ready.recv().is_err() {
        return;
    }
    // Build search keys and album groups off the render thread. Wait for the
    // swap before indexing another page so only one pending catalog exists.
    let mut catalog = Catalog::album();
    let mut covers = art::cover_index(&catalog);
    let (done, wait) = std::sync::mpsc::sync_channel(1);
    handle.update(move |s, tx| {
        tx.instant();
        if s.catalog.tracks().len() != catalog.tracks().len() {
            // An import appended slots while the worker was indexing.
            catalog = Catalog::album();
            covers = art::cover_index(&catalog);
        }
        for (i, old) in s.catalog.tracks().iter().enumerate() {
            if old.title != catalog.tracks()[i].title {
                catalog.rename(i, old.title.clone());
            }
        }
        art::install_index(covers);
        s.catalog = catalog;
        let _ = done.send(());
    });
    let _ = wait.recv();
}

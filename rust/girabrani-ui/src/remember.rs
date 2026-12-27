//! The music last opened from the app, so a launch without files can show it again.
use crate::State;
use girabrani_library::{Catalog, LocalTrack, local_track};
use rune::prefs::Prefs;
use std::sync::OnceLock;

const KEY: &str = "library-v2";
/// Written before albums were remembered.
const NAMES: &str = "library-v1";
const AUDIO: &str = "library-audio-v1";

/// Path, title, artist and duration, enough to keep a row for a file that is offline.
type Names = (String, String, String, u32);
/// Album, album artist, genre, composer, year, and the disc and track numbers. They keep an
/// offline file in its album.
type Details = (
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    (Option<u32>, Option<u32>),
);
type Entry = (Names, Details);
/// Quality, mono, bit depth and replay gain, saved beside the entries.
type Audio = (String, bool, Option<u32>, [f32; 2]);

static SESSION: OnceLock<String> = OnceLock::new();

/// Settings key of the restored music. It stays the same while some files are offline, so
/// ratings, playlists and the queue still match their tracks.
pub(super) fn session() -> Option<String> {
    SESSION.get().cloned()
}

fn store(prefs: &Prefs) -> Option<Prefs> {
    Some(Prefs::at(prefs.path()?.with_file_name("last-library.json")))
}

fn entry(track: &LocalTrack) -> Entry {
    let path = std::path::absolute(&track.path).unwrap_or_else(|_| track.path.clone());
    (
        (
            path.to_string_lossy().into_owned(),
            track.title.clone(),
            track.artist.clone(),
            track.duration_ms,
        ),
        (
            track.album.clone(),
            track.album_artist.clone(),
            track.genre.clone(),
            track.composer.clone(),
            track.year.clone(),
            (track.disc, track.number),
        ),
    )
}

fn audio(track: &LocalTrack) -> Audio {
    (
        track.quality.clone(),
        track.mono,
        track.bit_depth,
        track.replay_gain,
    )
}

fn entries() -> (Vec<Entry>, Vec<Audio>) {
    (0..girabrani_library::local_count())
        .map_while(local_track)
        .map(|track| (entry(track), audio(track)))
        .unzip()
}

pub(super) fn save(prefs: &Prefs, session: &str) {
    let (tracks, audio) = entries();
    write(prefs, session, &tracks, &audio);
}

fn write(prefs: &Prefs, session: &str, tracks: &[Entry], audio: &[Audio]) {
    if let Some(mut store) = store(prefs) {
        let _ = store.set(KEY, &(session, tracks));
        let _ = store.set(AUDIO, &(session, audio));
    }
}

fn read(prefs: &Prefs) -> Option<(String, Vec<Entry>)> {
    let store = store(prefs)?;
    store.get(KEY).or_else(|| {
        let (session, names) = store.get::<(String, Vec<Names>)>(NAMES)?;
        let tracks = names
            .into_iter()
            .map(|names| (names, Details::default()))
            .collect();
        Some((session, tracks))
    })
}

fn offline((names, details): &Entry) -> LocalTrack {
    let (path, title, artist, duration_ms) = names;
    let (album, album_artist, genre, composer, year, (disc, number)) = details.clone();
    LocalTrack {
        album,
        album_artist,
        genre,
        composer,
        year,
        disc,
        number,
        replay_gain: [1.; 2],
        path: path.into(),
        title: title.clone(),
        artist: artist.clone(),
        quality: "—".into(),
        duration_ms: *duration_ms,
        ..Default::default()
    }
}

/// Lists the remembered music at once, from its saved details. [`refresh`] then reads the files.
pub(super) fn restore(prefs: &Prefs) -> bool {
    let Some((session, tracks)) = read(prefs) else {
        return false;
    };
    let audio = store(prefs)
        .and_then(|store| store.get::<(String, Vec<Audio>)>(AUDIO))
        .filter(|(of, audio)| *of == session && audio.len() == tracks.len())
        .map(|(_, audio)| audio)
        .unwrap_or_default();
    let mut files: Vec<_> = tracks.iter().map(offline).collect();
    for (file, audio) in files.iter_mut().zip(audio) {
        (file.quality, file.mono, file.bit_depth, file.replay_gain) = audio;
    }
    crate::art::expect_reread();
    let loaded = girabrani_library::start_session(files).is_ok();
    if loaded {
        let _ = SESSION.set(session);
    }
    loaded
}

/// Reads the remembered files again once they are listed: covers, and tags changed since.
pub(super) fn refresh(handle: rune::AppHandle<State>) {
    let count = girabrani_library::local_count();
    crate::art::start_previews(handle.clone());
    std::thread::spawn(move || {
        let tracks = crate::art::reread(&handle, count);
        let changed: Vec<_> = tracks
            .iter()
            .enumerate()
            .filter_map(|(i, track)| {
                let known = local_track(i)?;
                let track = track.clone().unwrap_or_else(|| offline(&entry(known)));
                (entry(&track) != entry(known) || audio(&track) != audio(known))
                    .then_some((i, track))
            })
            .collect();
        let retagged = !changed.is_empty();
        if retagged && !publish(&handle, changed) {
            return;
        }
        crate::art::finish_reread(&tracks);
        index(&handle, retagged);
        if retagged
            && let Some(session) = session()
            && let Ok(prefs) = std::panic::catch_unwind(|| Prefs::open("dev.cmdrchara.girabrani"))
        {
            save(&prefs, &session);
        }
    });
}

/// Swaps the tags between frames, so no list is sorted by keys that change under it.
fn publish(handle: &rune::AppHandle<State>, tracks: Vec<(usize, LocalTrack)>) -> bool {
    let (published, ready) = std::sync::mpsc::sync_channel(1);
    handle.update(move |s, tx| {
        tx.instant();
        for (i, track) in tracks {
            let Some(previous) = local_track(i) else {
                continue;
            };
            // Titles and tags edited in the app win over the file.
            if s.catalog
                .tracks()
                .get(i)
                .is_some_and(|t| t.title == previous.title)
            {
                s.catalog.rename(i, track.title.clone());
            }
            for (kept, old, new) in [
                (s.pages.years.get_mut(i), &previous.year, &track.year),
                (
                    s.pages.composers.get_mut(i),
                    &previous.composer,
                    &track.composer,
                ),
            ] {
                if let Some(kept) = kept
                    && *kept == old.as_deref().unwrap_or_default()
                {
                    *kept = new.clone().unwrap_or_default();
                }
            }
            girabrani_library::recover_metadata(i, track);
        }
        let _ = published.send(());
    });
    ready.recv().is_ok()
}

/// Groups the covers, and the catalog when tags changed, off the UI thread.
fn index(handle: &rune::AppHandle<State>, retagged: bool) {
    let mut catalog = Catalog::album();
    let mut covers = crate::art::cover_index(&catalog);
    handle.update(move |s, tx| {
        tx.instant();
        if s.catalog.tracks().len() != catalog.tracks().len() {
            // More files were opened meanwhile.
            catalog = Catalog::album();
            covers = crate::art::cover_index(&catalog);
        }
        crate::art::install_index(covers);
        if retagged {
            for (i, old) in s.catalog.tracks().iter().enumerate() {
                if old.title != catalog.tracks()[i].title {
                    catalog.rename(i, old.title.clone());
                }
            }
            s.catalog = catalog;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_offline_file_keeps_its_place_and_details() {
        let path = std::path::absolute("gone/a.mp3").unwrap();
        let details = (
            Some("Sera".into()),
            None,
            Some("Ambient".into()),
            None,
            Some("2025".into()),
            (None, Some(3)),
        );
        let saved: Entry = (
            (
                path.to_string_lossy().into_owned(),
                "Aria".into(),
                "Luce".into(),
                9000,
            ),
            details,
        );
        let track = offline(&saved);
        assert_eq!(entry(&track), saved);
        assert_eq!(track.album.as_deref(), Some("Sera"));
        assert_eq!(track.path, path);
        assert_eq!(
            (&*track.title, &*track.artist, track.duration_ms),
            ("Aria", "Luce", 9000)
        );
        assert!(track.open().is_err());
    }

    #[test]
    fn a_library_saved_without_albums_still_opens() {
        let dir = std::env::temp_dir().join(format!("girabrani-remember-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let prefs = Prefs::at(dir.join("prefs.json"));
        let names: Names = ("/gone/a.mp3".into(), "Aria".into(), "Luce".into(), 9000);
        let old = ("key".to_owned(), vec![names.clone()]);
        store(&prefs).unwrap().set(NAMES, &old).unwrap();
        let expected = vec![(names.clone(), Details::default())];
        assert_eq!(read(&prefs), Some(("key".into(), expected)));

        let mut details = Details::default();
        details.0 = Some("Sera".into());
        let tracks = vec![(names, details)];
        write(&prefs, "key", &tracks, &[]);
        assert_eq!(read(&prefs), Some(("key".into(), tracks)));
        std::fs::remove_dir_all(dir).unwrap();
    }
}

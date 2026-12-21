//! The music last opened from the app, so a launch without files can show it again.
use girabrani_library::{LocalTrack, local_track};
use rune::prefs::Prefs;
use std::{path::PathBuf, sync::OnceLock};

const KEY: &str = "library-v2";
/// Written before albums were remembered.
const NAMES: &str = "library-v1";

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

fn entries() -> Vec<Entry> {
    (0..girabrani_library::local_count())
        .map_while(local_track)
        .map(entry)
        .collect()
}

pub(super) fn save(prefs: &Prefs, session: &str) {
    write(prefs, session, &entries());
}

fn write(prefs: &Prefs, session: &str, tracks: &[Entry]) {
    if let Some(mut store) = store(prefs) {
        let _ = store.set(KEY, &(session, tracks));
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

/// Loads the remembered music as this window's library.
pub(super) fn restore(prefs: &Prefs) -> bool {
    let Some((session, tracks)) = read(prefs) else {
        return false;
    };
    let paths: Vec<PathBuf> = tracks
        .iter()
        .map(|(names, _)| names.0.clone().into())
        .collect();
    let loaded =
        !paths.is_empty() && crate::art::load_with(&paths, |i, _| Ok(offline(&tracks[i]))).is_ok();
    if loaded {
        let _ = SESSION.set(session.clone());
        // Tags may have changed since the files were opened. Later they could be offline.
        if let Some(prefs) = prefs.path().map(Prefs::at) {
            std::thread::spawn(move || {
                let current = entries();
                if current != tracks {
                    write(&prefs, &session, &current);
                }
            });
        }
    }
    loaded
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
        write(&prefs, "key", &tracks);
        assert_eq!(read(&prefs), Some(("key".into(), tracks)));
        std::fs::remove_dir_all(dir).unwrap();
    }
}

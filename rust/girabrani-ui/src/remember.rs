//! The music last opened from the app, so a launch without files can show it again.
use girabrani_library::{LocalTrack, local_track};
use rune::prefs::Prefs;
use std::{path::PathBuf, sync::OnceLock};

const KEY: &str = "library-v1";

/// Path, title, artist and duration, enough to keep a row for a file that is offline.
type Entry = (String, String, String, u32);

static SESSION: OnceLock<String> = OnceLock::new();

/// Settings key of the restored music. It stays the same while some files are offline, so
/// ratings, playlists and the queue still match their tracks.
pub(super) fn session() -> Option<String> {
    SESSION.get().cloned()
}

fn store(prefs: &Prefs) -> Option<Prefs> {
    Some(Prefs::at(prefs.path()?.with_file_name("last-library.json")))
}

pub(super) fn save(prefs: &Prefs, session: &str) {
    let tracks: Vec<Entry> = (0..girabrani_library::local_count())
        .map_while(local_track)
        .map(|track| {
            let path = std::path::absolute(&track.path).unwrap_or_else(|_| track.path.clone());
            (
                path.to_string_lossy().into_owned(),
                track.title.clone(),
                track.artist.clone(),
                track.duration_ms,
            )
        })
        .collect();
    if let Some(mut store) = store(prefs) {
        let _ = store.set(KEY, &(session, tracks));
    }
}

fn offline((path, title, artist, duration_ms): &Entry) -> LocalTrack {
    LocalTrack {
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
    let Some((session, tracks)) =
        store(prefs).and_then(|store| store.get::<(String, Vec<Entry>)>(KEY))
    else {
        return false;
    };
    let paths: Vec<PathBuf> = tracks.iter().map(|entry| entry.0.clone().into()).collect();
    let loaded =
        !paths.is_empty() && crate::art::load_with(&paths, |i, _| Ok(offline(&tracks[i]))).is_ok();
    if loaded {
        let _ = SESSION.set(session);
    }
    loaded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_offline_file_keeps_its_place_and_details() {
        let entry: Entry = ("/gone/a.mp3".into(), "Aria".into(), "Luce".into(), 9000);
        let track = offline(&entry);
        assert_eq!(track.path, PathBuf::from("/gone/a.mp3"));
        assert_eq!(
            (&*track.title, &*track.artist, track.duration_ms),
            ("Aria", "Luce", 9000)
        );
        assert!(track.open().is_err());
    }
}

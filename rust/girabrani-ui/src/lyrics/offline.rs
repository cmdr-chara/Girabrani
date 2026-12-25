use super::{Line, State, demo_lines, online};
use girabrani_library::LocalTrack;
use std::path::PathBuf;

/// Settings the search worker needs to read the same lyrics as the player.
#[derive(Clone, PartialEq)]
pub(crate) struct OfflineLyrics {
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    auto_lyrics: bool,
    cache: Option<PathBuf>,
}

impl OfflineLyrics {
    pub(crate) fn new(s: &State) -> Self {
        Self {
            #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
            auto_lyrics: s.settings.auto_lyrics,
            cache: if s.settings.online_lyrics && !s.settings.private_session {
                online::cache_folder(s)
            } else {
                None
            },
        }
    }

    pub(crate) fn read(&self, index: usize, imported: Option<&str>, title: &str) -> Vec<Line> {
        if let Some(lines) = imported.and_then(|text| girabrani_lyrics::read(text.as_bytes())) {
            return lines;
        }
        match girabrani_library::local_track(index) {
            Some(track) => self.read_local(track, title),
            None => demo_lines(index).to_vec(),
        }
    }

    fn read_local(&self, track: &LocalTrack, title: &str) -> Vec<Line> {
        #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
        let sidecar = if self.auto_lyrics {
            super::read_sidecar(&track.path)
        } else {
            None
        };
        #[cfg(any(target_os = "ios", target_os = "android", target_env = "ohos"))]
        let sidecar: Option<Vec<Line>> = None;
        let own = sidecar
            .or_else(|| girabrani_audio::embedded_lyrics(track))
            .unwrap_or_default();
        let Some(folder) = &self.cache else {
            return own;
        };
        let detail = online::detail(&own);
        if detail < 3
            && let Some(query) = online::query_for(title, &track.artist, track)
            && let Some(lines) = online::read_cached(&online::cached(folder, &query))
            && online::detail(&lines) > detail
        {
            return lines;
        }
        own
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_override_demo_verses_and_extra_rows_have_no_demo() {
        let reader = OfflineLyrics::new(&State::default());
        let lines = reader.read(0, Some("[00:02]Scelta"), "Luna");
        assert_eq!(lines[0].text.as_ref(), "Scelta");
        assert_eq!(lines[0].start_ms, Some(2000));
        let demo = reader.read(0, None, "Luna");
        assert_eq!(demo[0].text.as_ref(), girabrani_library::VERSES[0][0]);
        assert!(reader.read(usize::MAX, None, "Luna").is_empty());
    }

    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    #[test]
    fn cached_lyrics_need_permission_and_better_timing_than_the_sidecar() {
        use crate::pages::covers::Picker;
        use std::fs;

        let dir = std::env::temp_dir().join(format!("girabrani-offline-{}", std::process::id()));
        let prefs = rune::prefs::Prefs::at(dir.join("prefs.json"));
        let mut s = State::default();
        s.pages.artwork = Picker::load(&prefs, &Default::default());
        let track = LocalTrack {
            path: dir.join("song.mp3"),
            artist: "Vela".into(),
            ..Default::default()
        };
        let query = online::query_for("Luna", &track.artist, &track).unwrap();
        let file = online::cached(&dir.join("lyrics"), &query);
        online::keep(&file, "[00:01]Cache").unwrap();
        fs::write(track.path.with_extension("txt"), "Testo").unwrap();
        let read = |s: &State| OfflineLyrics::new(s).read_local(&track, "Luna");
        s.settings.auto_lyrics = false;
        assert!(read(&s).is_empty());
        s.settings.auto_lyrics = true;
        assert_eq!(read(&s)[0].text.as_ref(), "Testo");
        s.settings.online_lyrics = true;
        assert_eq!(read(&s)[0].text.as_ref(), "Cache");
        s.settings.private_session = true;
        assert_eq!(read(&s)[0].text.as_ref(), "Testo");
        s.settings.private_session = false;
        fs::write(track.path.with_extension("lrc"), "[00:01]Locale").unwrap();
        assert_eq!(read(&s)[0].text.as_ref(), "Locale");
        fs::remove_dir_all(dir).unwrap();
    }
}

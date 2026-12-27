//! Lyrics from LRCLIB for songs that lack them, or lack the time of each word.
use super::{Layout, Line, State, Strings};
use girabrani_library::LocalTrack;
use girabrani_platform::{LyricsAnswer, LyricsQuery, online_lyrics};
use rune::{El, TextStyle, col, icon, row, text};
use std::{
    fs,
    hash::{DefaultHasher, Hasher},
    path::{Path, PathBuf},
};

#[derive(Default)]
pub(super) enum Found {
    #[default]
    Unasked,
    Searching,
    Lines(Vec<Line>),
    /// LRCLIB has nothing, or nothing that can be read.
    Nothing,
    /// No answer. The next time the song plays it is looked for again.
    Failed,
}

impl Found {
    pub(super) fn lines(&self) -> Option<&[Line]> {
        match self {
            Self::Lines(lines) => Some(lines),
            _ => None,
        }
    }

    pub(super) fn lines_mut(&mut self) -> Option<&mut Vec<Line>> {
        match self {
            Self::Lines(lines) => Some(lines),
            _ => None,
        }
    }

    pub(super) fn searching(&self) -> bool {
        matches!(self, Self::Searching)
    }

    /// Lines stay on disk, so only the song on screen keeps them in memory.
    pub(super) fn release(&mut self) -> bool {
        let shown = matches!(self, Self::Lines(_));
        if !matches!(self, Self::Nothing) {
            *self = Self::Unasked;
        }
        shown
    }
}

/// How closely lyrics follow the song: not at all, by line or by word.
pub(super) fn detail(lines: &[Line]) -> u8 {
    if lines.iter().any(|line| !line.words.is_empty()) {
        3
    } else if lines.first().is_some_and(|line| line.start_ms.is_some()) {
        2
    } else {
        u8::from(!lines.is_empty())
    }
}

/// The best lyrics of a record, as LRC or plain text.
fn choose(record: &str) -> Option<String> {
    let record = rune::rune_json::parse_owned(record).ok()?;
    let text = |key| {
        let value = record.get(key)?.as_str()?;
        (!value.trim().is_empty()).then_some(value)
    };
    text("lyricsfile")
        .filter(|_| record.get("hasWordSync").and_then(|v| v.as_bool()) == Some(true))
        .and_then(girabrani_lyrics::from_lyricsfile)
        .or_else(|| text("syncedLyrics").map(str::to_owned))
        .or_else(|| text("plainLyrics").map(str::to_owned))
}

pub(super) fn query_for(title: &str, artist: &str, local: &LocalTrack) -> Option<LyricsQuery> {
    // Without tags the title is a file name, which would find the wrong song.
    (artist != "—").then(|| LyricsQuery {
        title: title.to_owned(),
        artist: artist.to_owned(),
        album: local.album.clone(),
        duration_ms: local.duration_ms,
    })
}

pub(super) fn cache_folder(s: &State) -> Option<PathBuf> {
    s.pages
        .artwork
        .directory()
        .map(|covers| covers.with_file_name("lyrics"))
}

pub(super) fn cached(folder: &Path, query: &LyricsQuery) -> PathBuf {
    let mut hash = DefaultHasher::new();
    for part in [
        &query.title,
        &query.artist,
        query.album.as_ref().unwrap_or(&String::new()),
    ] {
        hash.write(part.as_bytes());
        hash.write_u8(0xff);
    }
    hash.write_u32(query.duration_ms / 1000);
    folder.join(format!("{:016x}.lrc", hash.finish()))
}

pub(super) fn read_cached(file: &Path) -> Option<Vec<Line>> {
    girabrani_lyrics::read(fs::File::open(file).ok()?)
}

pub(super) fn keep(file: &Path, lyrics: &str) -> Option<()> {
    fs::create_dir_all(file.parent()?).ok()?;
    let partial = file.with_extension("partial");
    fs::write(&partial, lyrics).ok()?;
    fs::rename(partial, file).ok()
}

/// `None` when LRCLIB could not be asked, so the song is tried again another time.
pub(super) fn find(
    query: &LyricsQuery,
    folder: Option<&Path>,
    ask: impl FnOnce(&LyricsQuery) -> LyricsAnswer,
) -> Option<Option<Vec<Line>>> {
    let file = folder.map(|folder| cached(folder, query));
    if let Some(lines) = file.as_deref().and_then(read_cached) {
        return Some(Some(lines));
    }
    match ask(query) {
        LyricsAnswer::Found(record) => {
            let found = choose(&record)
                .and_then(|lyrics| girabrani_lyrics::read_document(lyrics.as_bytes()));
            if let (Some((lyrics, _)), Some(file)) = (&found, &file) {
                let _ = keep(file, lyrics);
            }
            Some(found.map(|(_, lines)| lines))
        }
        LyricsAnswer::Missing => Some(None),
        LyricsAnswer::Unavailable => None,
    }
}

impl State {
    /// Looks once the song's own lyrics are known, and only if they lack word timing.
    pub(crate) fn load_online_lyrics(&mut self) {
        let index = self.selected;
        if !self.settings.online_lyrics || self.settings.private_session {
            return;
        }
        let Some(local) = girabrani_library::local_track(index) else {
            return;
        };
        let track = &self.lyrics[index];
        #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
        let pending = track.embedded_pending || track.sidecar_pending;
        #[cfg(any(target_os = "ios", target_os = "android", target_env = "ohos"))]
        let pending = track.embedded_pending;
        if pending
            || track.loading
            || track.imported.is_some()
            || !matches!(track.online, Found::Unasked)
            || self.own_lines().is_some_and(|lines| detail(lines) == 3)
        {
            return;
        }
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let title = &self.catalog.tracks()[index].title;
        let Some(query) = query_for(title, self.catalog.artist(index), local) else {
            return;
        };
        let folder = cache_folder(self);
        self.lyrics[index].online = Found::Searching;
        std::thread::spawn(move || {
            let found = find(&query, folder.as_deref(), online_lyrics);
            handle.update(move |s, _| {
                let current = s.selected == index;
                let Some(track) = s.lyrics.get_mut(index) else {
                    return;
                };
                // Skipping away already let go of this search.
                if !track.online.searching() {
                    return;
                }
                track.online = match found {
                    Some(Some(lines)) if current => Found::Lines(lines),
                    Some(Some(_)) => Found::Unasked,
                    Some(None) => Found::Nothing,
                    None => Found::Failed,
                };
                track.revision += 1;
                #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
                if current {
                    s.load_synced_words();
                }
            });
        });
    }
}

/// Lets the listener turn the search on where its absence shows.
pub(super) fn offer(s: &State, layout: Layout, strings: &Strings, width: f32) -> Option<El> {
    let track = girabrani_library::local_track(s.selected)?;
    if s.settings.online_lyrics || s.settings.private_session || track.artist == "—" {
        return None;
    }
    Some(
        col()
            .w((width - 32.).clamp(0., 380. * layout.scale))
            .center()
            .gap(8.)
            .child(
                row()
                    .key("online-lyrics")
                    .role("button")
                    .focusable(true)
                    .press_on_return()
                    .label(strings.online_lyrics)
                    .center()
                    .gap(8.)
                    .min_h(48.)
                    .px(16.)
                    .py(10.)
                    .radius(24.)
                    .fill(layout.primary.alpha(0.12))
                    .press_fill(layout.accent.alpha(0.2))
                    .child(icon(&crate::navigation::SEARCH, 20.).color(layout.primary))
                    .child(
                        text(strings.online_lyrics)
                            .font(TextStyle::new(15. * layout.scale, 600.))
                            .color(layout.primary)
                            .wrap_anywhere(),
                    )
                    .on_press(|s: &mut State| {
                        s.settings.online_lyrics = true;
                        s.save_settings();
                    }),
            )
            .child(
                text(strings.online_hint)
                    .font(TextStyle::new(13. * layout.scale, 440.))
                    .color(layout.secondary)
                    .align(rune::Align::Center)
                    .wrap_anywhere(),
            ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query() -> LyricsQuery {
        LyricsQuery {
            title: "Luna".into(),
            artist: "Vela".into(),
            album: None,
            duration_ms: 9000,
        }
    }

    const RECORD: &str = r#"{"hasWordSync":true,"plainLyrics":"Sale piano",
        "syncedLyrics":"[00:01.00] Sale piano",
        "lyricsfile":"lines:\n- text: Sale piano\n  start_ms: 1000\n  end_ms: 3000\n  words:\n  - text: 'Sale '\n    start_ms: 1000\n  - text: piano\n    start_ms: 2000\n"}"#;

    #[test]
    fn the_most_detailed_lyrics_win_and_are_read_from_disk_the_next_time() {
        let folder = std::env::temp_dir().join(format!("girabrani-online-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let lines = find(&query(), Some(&folder), |_| {
            LyricsAnswer::Found(RECORD.into())
        });
        assert_eq!(detail(&lines.unwrap().unwrap()), 3);
        let again = find(&query(), Some(&folder), |_| panic!("asked twice"));
        assert_eq!(detail(&again.unwrap().unwrap()), 3);
        let by_line = RECORD.replace("true", "false");
        let other = LyricsQuery {
            duration_ms: 12_000,
            ..query()
        };
        let lines = find(&other, Some(&folder), |_| LyricsAnswer::Found(by_line));
        assert_eq!(detail(&lines.unwrap().unwrap()), 2);
        let _ = fs::remove_dir_all(folder);
    }

    #[test]
    fn a_failed_search_is_tried_again_but_a_missing_song_is_not() {
        assert!(find(&query(), None, |_| LyricsAnswer::Unavailable).is_none());
        assert!(
            find(&query(), None, |_| LyricsAnswer::Missing)
                .unwrap()
                .is_none()
        );
        let instrumental = r#"{"instrumental":true,"plainLyrics":null,"syncedLyrics":null}"#;
        let answer = LyricsAnswer::Found(instrumental.into());
        assert!(find(&query(), None, |_| answer).unwrap().is_none());
    }

    #[test]
    fn online_lyrics_replace_only_less_detailed_ones_and_only_when_allowed() {
        let read = |text: &str| girabrani_lyrics::read(text.as_bytes()).unwrap();
        let mut s = State::default();
        assert!(!s.settings.online_lyrics);
        let i = s.selected;
        s.lyrics[i].embedded = Some(read("[00:01.00]Mia"));
        s.lyrics[i].online = Found::Lines(read("[00:01.00]<00:01.00>Loro<00:02.00>"));
        assert_eq!(s.lines()[0].text.as_ref(), "Mia");
        s.settings.online_lyrics = true;
        assert_eq!(s.lines()[0].text.as_ref(), "Loro");
        s.lyrics[i].online = Found::Lines(read("[00:01.00]Loro"));
        assert_eq!(s.lines()[0].text.as_ref(), "Mia");
        s.lyrics[i].online = Found::Lines(read("[00:01.00]<00:01.00>Loro<00:02.00>"));
        s.lyrics[i].imported = Some(read("Scelta"));
        assert_eq!(s.lines()[0].text.as_ref(), "Scelta");
    }
}

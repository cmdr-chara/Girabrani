//! The time of each word, found in the audio of songs whose lyrics lack it.
use super::{Layout, Line, State, Strings, TrackLyrics, online};
use crate::readings::Status;
use girabrani_lyrics::Word;
use rune::{El, Icon, TextStyle, col, el, icon, row, text};
use std::{
    cell::Cell,
    fmt::Write,
    fs,
    hash::{DefaultHasher, Hasher},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

pub(super) const SYNC: Icon = Icon {
    name: "song-sync-words",
    view: 24.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" d="M3 10v4M7 6v12M11 9v6M15 5h6M15 12h6M15 19h6"/>"#,
};

/// Lets a listener stop a download or a song under way.
type Stop = Arc<AtomicBool>;

#[derive(Default)]
pub(crate) struct WordSync {
    pub(crate) models: Status,
    folder: Option<PathBuf>,
    /// The song the models are wanted for.
    asked: Option<usize>,
    /// Only the version of the lyrics the listener asked to restore.
    restore: Option<(usize, u64)>,
    running: Option<(usize, u8)>,
    failed: Option<usize>,
    stop: Stop,
    /// The last song checked, its revision and whether its words can be found.
    readable: Cell<Option<(usize, u64, bool)>>,
}

impl WordSync {
    pub(crate) fn open(prefs: Option<&Path>) -> Self {
        let folder = prefs.map(|prefs| prefs.with_file_name("word-models"));
        let ready = folder
            .as_deref()
            .is_some_and(girabrani_platform::has_word_models);
        Self {
            models: if ready {
                Status::Ready
            } else {
                Status::Missing
            },
            folder,
            ..Self::default()
        }
    }

    pub(super) fn busy(&self) -> bool {
        self.running.is_some() || matches!(self.models, Status::Loading(_))
    }
}

fn same_text(one: &[Line], other: &[Line]) -> bool {
    one.len() == other.len() && one.iter().zip(other).all(|(a, b)| a.text == b.text)
}

/// One line per verse: when it starts, then the bytes and times of its words.
fn write(lines: &[Line]) -> String {
    let mut out = String::new();
    for line in lines {
        let _ = write!(out, "{}", line.start_ms.unwrap_or(-1));
        for word in &line.words {
            let (from, to) = (word.bytes.start, word.bytes.end);
            let end = word.end_ms.unwrap_or(word.start_ms);
            let _ = write!(out, " {from}-{to}@{}-{end}", word.start_ms);
        }
        out.push('\n');
    }
    out
}

/// `None` unless every word still falls inside the verse it was written for.
fn read(saved: &str, lines: &[Line]) -> Option<Vec<Line>> {
    if saved.lines().count() != lines.len() {
        return None;
    }
    saved
        .lines()
        .zip(lines)
        .map(|(saved, line)| {
            let mut parts = saved.split(' ');
            let start: i64 = parts.next()?.parse().ok()?;
            let words = parts
                .map(|part| {
                    let (bytes, time) = part.split_once('@')?;
                    let (from, to) = bytes.split_once('-')?;
                    let (start, end) = time.split_once('-')?;
                    let bytes = from.parse().ok()?..to.parse().ok()?;
                    line.text.get(bytes.clone())?;
                    Some(Word {
                        bytes,
                        start_ms: start.parse().ok()?,
                        end_ms: Some(end.parse().ok()?),
                    })
                })
                .collect::<Option<_>>()?;
            Some(Line {
                start_ms: (start >= 0).then_some(start),
                words,
                ..line.clone()
            })
        })
        .collect()
}

impl TrackLyrics {
    /// Gives the lyrics they were found for their words.
    fn sync(&mut self, before: Vec<Line>, after: Vec<Line>) {
        let found = self.sources().find(|lines| {
            let timed = lines.iter().map(|line| line.start_ms);
            online::detail(lines) < 3
                && same_text(lines, &before)
                && timed.eq(before.iter().map(|line| line.start_ms))
        });
        if let Some(lines) = found {
            *lines = after;
            self.unsynced.retain(|old| !same_text(old, &before));
            self.unsynced.push(before);
            self.revision += 1;
        }
    }

    /// The lyrics behind these ones, when their words were found in the audio.
    fn before(&self, lines: &[Line]) -> Option<usize> {
        if online::detail(lines) < 3 {
            return None;
        }
        self.unsynced.iter().position(|old| same_text(old, lines))
    }

    fn unsync(&mut self, before: usize) -> Vec<Line> {
        let before = self.unsynced.remove(before);
        let found = self
            .sources()
            .find(|lines| online::detail(lines) == 3 && same_text(lines, &before));
        if let Some(lines) = found {
            *lines = before.clone();
            self.revision += 1;
        }
        before
    }
}

impl State {
    /// Where the words found for these lyrics are kept.
    fn synced_file(&self, index: usize, lines: &[Line]) -> Option<PathBuf> {
        let local = girabrani_library::local_track(index)?;
        let mut hash = DefaultHasher::new();
        for part in [
            &self.catalog.tracks()[index].title,
            self.catalog.artist(index),
        ] {
            hash.write(part.as_bytes());
            hash.write_u8(0xff);
        }
        hash.write_u32(local.duration_ms);
        for line in lines {
            hash.write_i64(line.start_ms.unwrap_or(-1));
            hash.write(line.text.as_bytes());
            hash.write_u8(0xff);
        }
        let folder = self.pages.artwork.directory()?.with_file_name("lyrics");
        Some(folder.join(format!("{:016x}.words", hash.finish())))
    }

    /// Words found earlier come back with the lyrics they belong to.
    pub(super) fn load_synced_words(&mut self) {
        let index = self.selected;
        let lines = self.lines();
        if !matches!(online::detail(lines), 1 | 2) {
            return;
        }
        let (Some(file), Some(handle)) = (self.synced_file(index, lines), self.handle.clone())
        else {
            return;
        };
        let before = lines.to_vec();
        std::thread::spawn(move || {
            let Some(after) = fs::read_to_string(file)
                .ok()
                .and_then(|saved| read(&saved, &before))
            else {
                return;
            };
            handle.update(move |s, _| {
                if let Some(track) = s.lyrics.get_mut(index) {
                    track.sync(before, after);
                }
            });
        });
    }

    fn can_sync(&self) -> bool {
        if self.word_sync.folder.is_none()
            || girabrani_library::local_track(self.selected).is_none()
            || !matches!(online::detail(self.lines()), 1 | 2)
        {
            return false;
        }
        let revision = self.lyrics[self.selected].revision;
        if let Some((index, at, readable)) = self.word_sync.readable.get()
            && (index, at) == (self.selected, revision)
        {
            return readable;
        }
        let readable = girabrani_align::readable(self.lines());
        self.word_sync
            .readable
            .set(Some((self.selected, revision, readable)));
        readable
    }

    fn synced(&self) -> bool {
        self.lyrics[self.selected].before(self.lines()).is_some()
    }

    fn sync_words(&mut self) {
        if self.word_sync.busy() || self.youtube_active() {
            return;
        }
        self.word_sync.failed = None;
        self.word_sync.asked = None;
        self.word_sync.restore = None;
        if self.synced() {
            self.word_sync.restore = Some((self.selected, self.lyrics[self.selected].revision));
            return;
        }
        if !matches!(online::detail(self.lines()), 1 | 2) {
            return;
        }
        if self.word_sync.models == Status::Ready {
            self.find_words();
        } else {
            self.word_sync.asked = Some(self.selected);
        }
    }

    fn unsync_words(&mut self) {
        let index = self.selected;
        let Some(before) = self.lyrics[index].before(self.lines()) else {
            return;
        };
        let before = self.lyrics[index].unsync(before);
        let file = self.synced_file(index, &before);
        if let Some(file) = file {
            std::thread::spawn(move || fs::remove_file(file));
        }
    }

    fn get_word_models(&mut self) {
        if self.word_sync.busy() {
            return;
        }
        let (Some(folder), Some(handle)) = (self.word_sync.folder.clone(), self.handle.clone())
        else {
            self.word_sync.models = Status::Failed;
            return;
        };
        let stop = Stop::default();
        self.word_sync.stop = stop.clone();
        self.word_sync.models = Status::Loading(0);
        std::thread::spawn(move || {
            let mut shown = 0;
            let done = girabrani_platform::download_word_models(&folder, |percent| {
                if percent != shown {
                    shown = percent;
                    handle.update(move |s, _| s.word_sync.models = Status::Loading(percent));
                }
                !stop.load(Ordering::Relaxed)
            });
            let stopped = stop.load(Ordering::Relaxed);
            handle.update(move |s, _| {
                s.word_sync.models = match done {
                    Ok(()) => Status::Ready,
                    Err(_) if stopped => Status::Missing,
                    Err(_) => Status::Failed,
                };
                if done.is_ok() && s.word_sync.asked.take() == Some(s.selected) && s.can_sync() {
                    s.find_words();
                }
            });
        });
    }

    pub(crate) fn remove_word_models(&mut self) {
        if self.word_sync.busy() {
            return;
        }
        self.word_sync.models = Status::Missing;
        if let Some(folder) = self.word_sync.folder.clone() {
            std::thread::spawn(move || fs::remove_dir_all(folder));
        }
    }

    fn find_words(&mut self) {
        let index = self.selected;
        let before = self.lines().to_vec();
        let (Some(models), Some(handle), Some(track)) = (
            self.word_sync.folder.clone(),
            self.handle.clone(),
            girabrani_library::local_track(index),
        ) else {
            return;
        };
        let file = self.synced_file(index, &before);
        let stop = Stop::default();
        self.word_sync.stop = stop.clone();
        self.word_sync.running = Some((index, 0));
        std::thread::spawn(move || {
            let going = || !stop.load(Ordering::Relaxed);
            let mut shown = 0;
            let found = girabrani_audio::samples_while(track, going)
                .map_err(Into::into)
                .and_then(|(samples, rate)| {
                    let samples = girabrani_align::at_rate(samples, rate);
                    girabrani_align::Aligner::open(&models)?.align(&samples, &before, |percent| {
                        if percent != shown {
                            shown = percent;
                            handle.update(move |s, _| {
                                s.word_sync.running = Some((index, percent));
                            });
                        }
                        going()
                    })
                });
            let after = found
                .ok()
                .flatten()
                .filter(|lines| lines.iter().any(|line| !line.words.is_empty()));
            if let (Some(lines), Some(file)) = (&after, &file) {
                let _ = online::keep(file, &write(lines));
            }
            let stopped = !going();
            handle.update(move |s, _| {
                s.word_sync.running = None;
                match after {
                    Some(after) => {
                        if let Some(track) = s.lyrics.get_mut(index) {
                            track.sync(before, after);
                        }
                    }
                    None if !stopped => s.word_sync.failed = Some(index),
                    None => {}
                }
            });
        });
    }
}

/// Restoring generated timings requires a separate, explicitly labelled action.
pub(super) fn action(s: &State, t: &Strings) -> Option<(El, bool)> {
    if s.youtube_active() {
        return None;
    }
    let synced = s.synced();
    if !synced && !s.can_sync() {
        return None;
    }
    let label = if synced { t.synced_words } else { t.sync_words };
    let button = el()
        .key("sync-words")
        .role("button")
        .focusable(true)
        .press_on_return()
        .help(label)
        .label(label)
        .checked(synced)
        .disabled(s.word_sync.busy())
        .on_press(State::sync_words);
    Some((button, synced))
}

/// What the search for words is doing or needs, above the lyrics.
pub(super) fn notice(s: &State, l: Layout, t: &Strings) -> Option<El> {
    if s.youtube_active() {
        return None;
    }
    let sync = &s.word_sync;
    let here = Some(s.selected);
    let restore = sync.restore == Some((s.selected, s.lyrics[s.selected].revision)) && s.synced();
    let (title, value, download) = if let Some((index, percent)) = sync.running {
        if index != s.selected {
            return None;
        }
        (t.syncing_words, Some(format!("{percent}%")), false)
    } else if let Status::Loading(percent) = sync.models {
        (t.getting_dictionary, Some(format!("{percent}%")), false)
    } else if restore {
        (t.remove_word_timing, None, false)
    } else if sync.asked == here {
        match sync.models {
            Status::Failed => (t.dictionary_failed, None, true),
            _ => (t.get_word_models, None, true),
        }
    } else if sync.failed == here {
        (t.sync_failed, None, false)
    } else {
        return None;
    };
    let label = value.map_or_else(|| title.to_owned(), |value| format!("{title} · {value}"));
    let words = |value: &str, size: f32, weight: f32| {
        let label = text(value.to_owned())
            .font(TextStyle::new(size * l.scale, weight))
            .color(l.primary)
            .wrap_anywhere();
        if s.player.visualizer.is_some() {
            label.text_shadow(0., 1., 3., rune::Color::BLACK)
        } else {
            label
        }
    };
    let mut body = row()
        .key("word-sync-status")
        .label(label.clone())
        .min_h(48.)
        .shrink()
        .min_w(0.)
        .px(16.)
        .py(8.)
        .gap(10.)
        .center_y()
        .radius(24.)
        .child(icon(if restore { &super::RESTORE } else { &SYNC }, 20.).color(l.primary));
    let mut lines = col()
        .shrink()
        .min_w(0.)
        .gap(2.)
        .child(words(&label, 14., 600.));
    if download {
        lines = lines.child(words(t.word_models_hint, 12.5, 440.).opacity(0.78));
    }
    if download || restore {
        body = body
            .role("button")
            .focusable(true)
            .press_on_return()
            .fill(l.primary.alpha(0.1))
            .hover_fill(l.primary.alpha(0.16))
            .press_fill(l.accent.alpha(0.2));
        body = if restore {
            body.key("restore-word-timing").on_press(|s: &mut State| {
                if s.word_sync.restore.take() == Some((s.selected, s.lyrics[s.selected].revision)) {
                    s.unsync_words();
                }
            })
        } else {
            body.on_press(State::get_word_models)
        };
    }
    let close = el()
        .key("dismiss-word-sync")
        .role("button")
        .focusable(true)
        .press_on_return()
        .label(if sync.busy() { t.stop_sync } else { t.dismiss })
        .size(48., 48.)
        .radius(24.)
        .center()
        .hover_fill(l.primary.alpha(0.06))
        .press_fill(l.accent.alpha(0.2))
        .on_press(|s: &mut State| {
            s.word_sync.stop.store(true, Ordering::Relaxed);
            s.word_sync.asked = None;
            s.word_sync.restore = None;
            s.word_sync.failed = None;
        })
        .child(icon(&crate::settings::CLOSE, 16.).color(l.primary));
    Some(
        row()
            .w_full()
            .justify_center()
            .center_y()
            .child(body.child(lines))
            .child(close),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<Line> {
        girabrani_lyrics::read(text.as_bytes()).unwrap()
    }

    #[test]
    fn tapping_synced_words_keeps_timings_until_explicit_restore() {
        use crate::tests::{album_runtime, tap};
        for style in [
            crate::Style::Liquid,
            crate::Style::Material,
            crate::Style::Miuix,
        ] {
            let mut rt = album_runtime(320., 640., 1.);
            rt.update(move |s, _| {
                s.lyrics_scene(style);
                let original = lines("[00:01]Uno due");
                s.lyrics[0].imported = Some(original.clone());
                s.lyrics[0].sync(original, lines("[00:01]<00:01>Uno <00:02>due<00:03>"));
            });
            rt.frame(0.016);
            for key in ["collapse", "sync-words", "open-lyrics", "restore-lyrics"] {
                let [x, _, w, _] = rt.presented(key).expect(key).0;
                assert!(
                    x >= 0. && x + w <= 320. && w >= 44.,
                    "{style:?} {key}: {x} {w}"
                );
            }
            tap(&mut rt, "sync-words");
            assert_eq!(rt.state.lines()[0].words.len(), 2);
            tap(&mut rt, "dismiss-word-sync");
            assert!(rt.state.synced());
            tap(&mut rt, "sync-words");
            tap(&mut rt, "restore-word-timing");
            assert!(rt.state.lines()[0].words.is_empty());
        }
    }

    #[test]
    fn enhanced_lyrics_cannot_be_replaced_by_a_sync_request() {
        let mut s = State::default();
        s.lyrics[s.selected].imported = Some(lines("[00:01]<00:01>Uno <00:02>due<00:03>"));
        s.sync_words();
        assert!(s.word_sync.asked.is_none());
        assert!(s.word_sync.restore.is_none());
        assert_eq!(s.lines()[0].words.len(), 2);
    }

    #[test]
    fn progress_does_not_replace_the_current_verse() {
        use crate::settings::LyricView;
        use crate::tests::album_runtime;
        for view in [LyricView::Card, LyricView::Center, LyricView::Prism] {
            let mut rt = album_runtime(390., 844., 1.);
            rt.update(move |s, _| {
                s.lyrics_scene(crate::Style::Liquid);
                s.settings.lyric_view = view;
                s.lyrics[0].embedded = Some(lines("[00:01]Uno due"));
            });
            rt.frame(0.016);
            let verse = ["cinema-0", "display-line-0", "lyric-0"]
                .into_iter()
                .find(|key| rt.find(key).is_some())
                .expect("the current verse");
            rt.update(|s, _| s.word_sync.running = Some((0, 3)));
            rt.frame(0.016);
            assert!(rt.find("word-sync-status").is_some());
            assert!(rt.find(verse).is_some(), "missing {verse} at 3%");
        }
    }

    #[test]
    fn timed_lyrics_offer_word_sync_in_single_verse_views() {
        use crate::settings::LyricView;
        use crate::tests::{album_runtime, tap};
        for view in [LyricView::Card, LyricView::Center, LyricView::Cover] {
            let mut rt = album_runtime(1360., 820., 1.);
            rt.update(move |s, _| {
                s.lyrics_scene(crate::Style::Liquid);
                s.settings.lyric_view = view;
                s.lyrics[s.selected].replace(girabrani_lyrics::read_document(
                    &b"[00:01.00]Uno due\n[00:04.00]Tre quattro"[..],
                ));
                s.sync_words();
            });
            rt.frame(0.016);
            assert!(rt.find("word-sync-status").is_some());
            tap(&mut rt, "open-visualizer");
            assert!(rt.find("word-sync-status").is_some());
            tap(&mut rt, "dismiss-word-sync");
            assert!(rt.state.word_sync.asked.is_none());
            assert!(rt.find("word-sync-status").is_none());
        }
    }

    #[test]
    fn found_words_are_kept_and_read_only_for_the_verses_they_belong_to() {
        let plain = lines("[00:01.00]Però sole\n[00:03.00]Mare");
        let synced = lines("[00:01.00]<00:01.00>Però <00:01.50>sole<00:02.00>\n[00:03.00]Mare");
        let back = read(&write(&synced), &plain).unwrap();
        assert_eq!(back[0].words.len(), 2);
        assert_eq!(&back[0].text[back[0].words[1].bytes.clone()], "sole");
        assert_eq!(back[0].words[1].end_ms, Some(2000));
        assert!(back[1].words.is_empty());
        assert!(read(&write(&synced), &plain[..1]).is_none());
        // These bytes would cut a letter in half.
        assert!(read("1000 0-4@1-2\n3000", &plain).is_none());
    }

    #[test]
    fn synced_words_can_be_undone_and_never_touch_other_lyrics() {
        let mut s = State::default();
        let i = s.selected;
        let plain = lines("[00:01.00]Uno due");
        let synced = lines("[00:01.00]<00:01.00>Uno <00:01.50>due<00:02.00>");
        s.lyrics[i].embedded = Some(plain.clone());
        s.lyrics[i].sync(plain.clone(), synced.clone());
        assert!(s.synced() && s.lines()[0].words.len() == 2);
        s.unsync_words();
        assert!(!s.synced() && s.lines()[0].words.is_empty());
        // The listener chose another file while the words were being found.
        s.lyrics[i].imported = Some(lines("[00:01.00]Altro"));
        s.lyrics[i].sync(plain, synced);
        assert!(!s.synced() && s.lines()[0].text.as_ref() == "Altro");
        // Going back to the song's own lyrics brings their words, which can still be undone.
        s.lyrics[i].sync(
            lines("[00:01.00]Altro"),
            lines("[00:01.00]<00:01.00>Altro<00:02.00>"),
        );
        s.lyrics[i].replace(None);
        assert!(s.synced() && s.lines()[0].words.len() == 2);
        s.unsync_words();
        assert!(s.lines()[0].words.is_empty());
    }
}

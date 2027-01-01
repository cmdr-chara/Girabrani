use super::{Layout, State, player::time, readings::Status, settings::LyricView, strings::Strings};
use girabrani_lyrics::Line;
use rune::{
    El, FileDialogOptions, GrowthSpec, Icon, ScrollSpec, TextStyle, Tx, col, el, icon, row, text,
};

mod display;
pub(super) use display::moving;
pub(super) use display::visualizer;
mod offline;
mod online;
#[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
pub(crate) mod streaming;
pub(crate) use offline::OfflineLyrics;
mod words;
pub(crate) use words::WordSync;

const OPEN: Icon = Icon {
    name: "song-open-lyrics",
    view: 24.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round" stroke-linecap="round" d="M3 7V5a2 2 0 0 1 2-2h5l3 3h6a2 2 0 0 1 2 2v1M3 7v12a1 1 0 0 0 1 1h15l3-10H6L3 19"/>"#,
};
const RESTORE: Icon = Icon {
    name: "song-restore-lyrics",
    view: 24.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round" stroke-linecap="round" d="M3 4v6h6M3 10a9 9 0 1 1 2 8"/>"#,
};

const VIEW: Icon = Icon {
    name: "song-lyrics-view",
    view: 24.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" d="M8 6h8M4 12h16M8 18h8"/>"#,
};

#[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
fn read_sidecar(audio: &std::path::Path) -> Option<Vec<Line>> {
    ["lrc", "LRC", "txt", "TXT"].iter().find_map(|ext| {
        let path = audio.with_extension(ext);
        if !path.is_file() {
            return None;
        }
        girabrani_lyrics::read(std::fs::File::open(path).ok()?)
    })
}

pub(super) fn demo_lines(index: usize) -> &'static [Line] {
    #[cfg(any(test, feature = "capture"))]
    {
        use girabrani_library::{ALBUM, VERSES, duration_ms};
        use std::sync::OnceLock;
        static DEMOS: [OnceLock<Vec<Line>>; ALBUM.len()] = [const { OnceLock::new() }; ALBUM.len()];
        if let Some(demo) = DEMOS.get(index)
            && girabrani_library::local_track(index).is_none()
        {
            return demo
                .get_or_init(|| girabrani_lyrics::by_bar(&VERSES[index], duration_ms(index)));
        }
    }
    #[cfg(not(any(test, feature = "capture")))]
    let _ = index;
    &[]
}

#[derive(Default)]
pub(super) struct TrackLyrics {
    pub(super) source: Option<std::sync::Arc<str>>,
    imported: Option<Vec<Line>>,
    embedded: Option<Vec<Line>>,
    sidecar: Option<Vec<Line>>,
    online: online::Found,
    embedded_pending: bool,
    /// The lyrics as they were before their words were found in the audio.
    unsynced: Vec<Vec<Line>>,
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    sidecar_requested: bool,
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    sidecar_pending: bool,
    pub(super) revision: u64,
    pub(super) loading: bool,
    failed: bool,
}

impl TrackLyrics {
    fn local_pending(&self) -> bool {
        #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
        if self.sidecar_pending {
            return true;
        }
        self.embedded_pending
    }

    pub(super) fn release_embedded(&mut self) {
        let online = self.online.release();
        if self.embedded.take().is_some() || online {
            self.revision += 1;
        }
    }

    pub(crate) fn restore_import(&mut self, restored: Self) {
        self.revision += 1;
        self.source = restored.source;
        self.imported = restored.imported;
        self.loading = false;
        self.failed = false;
    }

    pub(super) fn replace(&mut self, document: Option<(String, Vec<Line>)>) {
        self.revision += 1;
        (self.source, self.imported) = document
            .map(|(source, lines)| (source.into(), lines))
            .unzip();
        self.failed = false;
        self.loading = false;
    }
}

impl TrackLyrics {
    fn sources(&mut self) -> impl Iterator<Item = &mut Vec<Line>> {
        [&mut self.imported, &mut self.sidecar, &mut self.embedded]
            .into_iter()
            .flatten()
            .chain(self.online.lines_mut())
    }
}

impl State {
    /// Spells out the lyrics read before the dictionary arrived.
    pub(super) fn add_readings(&mut self) {
        // The song on screen first, then the rest away from the interface.
        if let Some(track) = self.lyrics.get_mut(self.selected) {
            track
                .sources()
                .for_each(|l| girabrani_lyrics::add_readings(l));
        }
        let mut waiting: Vec<(usize, u64, usize, Vec<Line>)> = Vec::new();
        for (index, track) in self.lyrics.iter_mut().enumerate() {
            let revision = track.revision;
            for (at, lines) in track.sources().enumerate() {
                let unread = lines.iter().all(|line| line.reading.is_none());
                if unread && girabrani_lyrics::wants_readings(lines) {
                    waiting.push((index, revision, at, lines.clone()));
                }
            }
        }
        let Some(handle) = self.handle.clone().filter(|_| !waiting.is_empty()) else {
            return;
        };
        std::thread::spawn(move || {
            for (.., lines) in &mut waiting {
                girabrani_lyrics::add_readings(lines);
            }
            handle.update(move |s, _| {
                for (index, revision, at, read) in waiting {
                    if let Some(track) = s.lyrics.get_mut(index)
                        && track.revision == revision
                        && let Some(lines) = track.sources().nth(at)
                    {
                        *lines = read;
                    }
                }
            });
        });
    }

    pub(super) fn forget_readings(&mut self) {
        for track in self.lyrics.iter_mut() {
            for line in track.sources().flatten() {
                line.reading = None;
            }
        }
    }

    /// The song is in Japanese and only a dictionary can tell how it sounds.
    pub(super) fn lacks_readings(&self) -> bool {
        self.dictionary.status != Status::Ready && girabrani_lyrics::wants_readings(self.lines())
    }

    pub(super) fn load_embedded_lyrics(&mut self) {
        let index = self.selected;
        if girabrani_library::local_track(index).is_none() {
            return;
        }
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let reader = self.lyric_reader.get_or_insert_with(|| {
            crate::track_reader::TrackReader::new(move |index, current| {
                let lines = girabrani_library::local_track(index)
                    .and_then(girabrani_audio::embedded_lyrics);
                if !current() {
                    return;
                }
                handle.update(move |s, _| {
                    if s.selected == index
                        && let Some(track) = s.lyrics.get_mut(index)
                    {
                        track.embedded_pending = false;
                        if lines.is_some() {
                            track.embedded = lines;
                            if !track.loading && track.imported.is_none() {
                                track.revision += 1;
                            }
                        }
                        s.load_online_lyrics();
                        s.load_synced_words();
                    }
                });
            })
        });
        if reader.request(index) {
            self.lyrics[index].embedded_pending = true;
        }
    }

    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    pub(super) fn load_sidecar(&mut self) {
        let index = self.selected;
        let Some(track) = self.lyrics.get_mut(index) else {
            return;
        };
        if !self.settings.auto_lyrics || track.sidecar_requested {
            return;
        }
        let (Some(file), Some(handle)) =
            (girabrani_library::local_track(index), self.handle.clone())
        else {
            return;
        };
        track.sidecar_requested = true;
        track.sidecar_pending = true;
        std::thread::spawn(move || {
            let lines = read_sidecar(&file.path);
            handle.update(move |s, _| {
                s.lyrics[index].sidecar = lines;
                s.lyrics[index].sidecar_pending = false;
                if !s.lyrics[index].loading && s.lyrics[index].imported.is_none() {
                    s.lyrics[index].revision += 1;
                }
                s.load_online_lyrics();
                if s.selected == index {
                    s.load_synced_words();
                }
            });
        });
    }

    /// What the listener has: a chosen file, one beside the song, or its tags.
    fn own_lines(&self) -> Option<&[Line]> {
        let track = &self.lyrics[self.selected];
        track
            .imported
            .as_deref()
            .or_else(|| {
                track
                    .sidecar
                    .as_deref()
                    .filter(|_| self.settings.auto_lyrics)
            })
            .or(track.embedded.as_deref())
    }

    pub(super) fn lines(&self) -> &[Line] {
        let track = &self.lyrics[self.selected];
        let own = self.own_lines();
        track
            .online
            .lines()
            .filter(|lines| {
                self.settings.online_lyrics
                    && track.imported.is_none()
                    && online::detail(lines) > own.map_or(0, online::detail)
            })
            .or(own)
            .unwrap_or_else(|| demo_lines(self.selected))
    }

    fn pick_lyrics(&mut self, tx: &mut Tx, title: &str) {
        // Playback can advance while the OS picker is open. Bind to the original media ID.
        let index = self.selected;
        let options = FileDialogOptions {
            title: title.into(),
            ..Default::default()
        }
        .filter("LRC / TXT", &["lrc", "txt"]);
        tx.pick_file(options, move |s: &mut State, result, _| {
            let track = &mut s.lyrics[index];
            let file = match result {
                Ok(Some(file)) => file,
                Ok(None) => return,
                Err(_) => {
                    track.failed = true;
                    return;
                }
            };
            if file.extension().is_some_and(|ext| {
                !ext.eq_ignore_ascii_case("lrc") && !ext.eq_ignore_ascii_case("txt")
            }) {
                track.failed = true;
                return;
            }
            let Some(handle) = s.handle.clone() else {
                track.failed = true;
                return;
            };
            track.loading = true;
            track.failed = false;
            track.revision += 1;
            let revision = track.revision;
            std::thread::spawn(move || {
                let lines = file.reader().ok().and_then(girabrani_lyrics::read_document);
                handle.update(move |s, _| {
                    let Some(track) = s.lyrics.get_mut(index) else {
                        return;
                    };
                    if track.revision != revision {
                        return;
                    }
                    if let Some(lines) = lines {
                        track.replace(Some(lines));
                        s.save_settings();
                        if s.selected == index {
                            s.load_synced_words();
                        }
                    } else {
                        track.loading = false;
                        track.failed = true;
                    }
                });
            });
        });
    }
}

/// A second line at the same timestamp can be a translation or an annotation.
/// Generated readings have a separate control and never replace the supplied text.
fn notes_button(s: &State, l: Layout, t: &Strings) -> Option<(El, El)> {
    const TRANSLATE: Icon = Icon {
        name: "lyric-translation",
        view: 24.,
        body: r#"<path fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" d="M2 5h13M8.5 2.5V5M12 5Q10 13 3 16M5 8q2 4 6 6M12 21l5-12 5 12M14 17h6"/>"#,
    };
    if !displayed_lyrics(s).1.iter().any(|line| line.note.is_some()) {
        return None;
    }
    let shown = !s.settings.hide_lyric_notes;
    let button = el()
        .key("lyric-notes")
        .role("button")
        .focusable(true)
        .press_on_return()
        .label(t.lyric_notes)
        .help(t.lyric_notes)
        .checked(shown)
        .on_press(|s: &mut State| {
            s.settings.hide_lyric_notes ^= true;
            s.desktop_verse = None;
            s.save_settings();
        });
    let mark = el()
        .size(34., 34.)
        .center()
        .radius(17.)
        .fill(l.primary.alpha(if shown { 0.16 } else { 0. }))
        .child(icon(&TRANSLATE, 22.).color(if shown { l.accent } else { l.primary }));
    Some((button, mark))
}

pub(super) fn notes_toggle(s: &State, l: Layout, t: &Strings) -> Option<El> {
    let (button, mark) = notes_button(s, l, t)?;
    Some(
        button
            .size(44., 44.)
            .radius(22.)
            .center()
            .hover_fill(l.primary.alpha(0.08))
            .press_fill(l.primary.alpha(0.15))
            .child(mark),
    )
}

/// The switch for pronunciations, and whether they show. Songs without any have none.
pub(super) fn romaji(s: &State, t: &Strings) -> Option<(El, bool)> {
    let lacking = s.lacks_readings();
    if !lacking && s.lines().iter().all(|line| line.reading.is_none()) {
        return None;
    }
    let shown = !lacking && !s.settings.hide_romaji;
    let button = el()
        .key("romaji")
        .role("button")
        .focusable(true)
        .label(t.romaji)
        .checked(shown)
        .on_press(|s: &mut State| {
            if s.lacks_readings() {
                s.download_dictionary();
            } else {
                s.settings.hide_romaji ^= true;
                s.save_settings();
            }
        });
    Some((button, shown))
}

pub(super) fn actions(
    s: &State,
    layout: Layout,
    strings: &Strings,
    railed: bool,
    available: f32,
    expand: (El, El),
) -> El {
    let button = |key: &str, name: &str| {
        el().key(key)
            .role("button")
            .focusable(true)
            .press_on_return()
            .label(name)
            .help(name)
    };
    let symbol = |mark: &'static Icon, active: bool| {
        icon(mark, 22.).color(if active {
            layout.accent
        } else {
            layout.primary
        })
    };
    let mut actions = vec![expand];
    let track = &s.lyrics[s.selected];
    if !s.lines().is_empty() || track.local_pending() {
        actions.extend(notes_button(s, layout, strings));
        if let Some((sync, synced)) = words::action(s, strings) {
            actions.push((sync, symbol(&words::SYNC, synced)));
        }
        if !railed && let Some((reading, shown)) = romaji(s, strings) {
            let ink = if shown { layout.accent } else { layout.primary };
            actions.push((
                reading,
                text("あA").font(TextStyle::new(14., 700.)).color(ink),
            ));
        }
        let name = format!(
            "{}, {}",
            strings.lyric_view, strings.lyric_views[s.settings.lyric_view as usize]
        );
        let arrange =
            button("lyric-view", &name).on_press(|s: &mut State| s.settings.choose_lyric_view());
        actions.push((arrange, symbol(&VIEW, false)));
        let title = strings.open_lyrics;
        let open = button("open-lyrics", title)
            .disabled(track.loading)
            .on_press(move |s: &mut State, tx: &mut Tx| s.pick_lyrics(tx, title));
        actions.push((open, symbol(&OPEN, false)));
        if track.imported.is_some() || track.loading {
            let restore =
                button("restore-lyrics", strings.restore_lyrics).on_press(|s: &mut State| {
                    s.lyrics[s.selected].replace(None);
                    s.save_settings();
                });
            actions.push((restore, symbol(&RESTORE, false)));
        }
    }
    layout.lyric_buttons(actions, available)
}

// Both the one-line preview and full lyrics keep completed words lit during pauses.
fn sung_end(line: &Line, position: u32) -> Option<usize> {
    if line.words.is_empty() {
        return None;
    }
    let count = line
        .words
        .partition_point(|word| word.start_ms <= i64::from(position));
    Some(line.words[..count].last().map_or(0, |word| word.bytes.end))
}

// Use the playback clock for the transition, including when paused or scrubbing.
// A final enhanced-LRC word can have a start cue but no closing timestamp.
pub(super) fn lighting_word(line: &Line, position: u32) -> Option<(usize, f32)> {
    let word = line.word_at(position)?;
    let duration = word.end_ms.map_or(240, |end| end - word.start_ms);
    let elapsed = i64::from(position) - word.start_ms;
    (elapsed < duration).then(|| (word.bytes.start, elapsed as f32 / duration as f32))
}

// A gap between line starts alone says nothing about how long a note is held.
fn interlude(lines: &[Line], current: usize, position: u32) -> Option<String> {
    let line = lines.get(current)?;
    let end = if line.text.is_empty() {
        line.start_ms?
    } else {
        line.words.last()?.end_ms?
    };
    let next = lines[current + 1..]
        .iter()
        .find(|cue| !cue.text.is_empty())?
        .start_ms?;
    let now = i64::from(position);
    if next - end < 3000 || !(end..next).contains(&now) {
        return None;
    }
    let seconds = u32::try_from(next - now).ok()?.div_ceil(1000);
    Some(time(seconds))
}

pub(super) fn preview(s: &State, layout: Layout, strings: &Strings, position: u32) -> El {
    let lines = s.lines();
    let position = position.saturating_add_signed(-s.settings.offset_ms);
    let active = girabrani_lyrics::active(lines, position);
    let line = lines
        .get(active.unwrap_or(0))
        .filter(|line| !line.text.is_empty());
    let countdown = active.and_then(|i| interlude(lines, i, position));
    let content = countdown
        .as_deref()
        .unwrap_or_else(|| line.map_or("•••", |line| line.text.as_ref()));
    let end = line
        .filter(|_| countdown.is_none() && active.is_some() && !s.settings.line_only)
        .and_then(|line| sung_end(line, position));
    let name = if line.is_none() {
        strings.lyrics.to_owned()
    } else {
        format!("{}, {content}", strings.lyrics)
    };
    let button = row()
        .key("lyric-preview")
        .w_full()
        .center_y()
        .role("button")
        .focusable(true)
        .label(name);
    layout.lyric_preview(button, content, end)
}

#[derive(Clone, Copy)]
pub(super) struct ScrollPosition {
    track: usize,
    revision: u64,
    cue: Option<usize>,
    viewport: [f32; 3],
    offset: f64,
}

/// The verse being sung on its own, or the whole panel when nothing says which one it is.
pub(super) fn current(
    s: &State,
    mut layout: Layout,
    strings: &Strings,
    [width, height]: [f32; 2],
    effects: bool,
) -> El {
    let position = s.player.preview.unwrap_or_else(|| s.player.elapsed());
    if s.lines().first().is_none_or(|line| line.start_ms.is_none()) {
        return panel(s, layout, strings, width, height, position, effects);
    }
    with_notice(s, layout, strings, width, height, |room| {
        layout.scale *= s.settings.lyric_scale();
        layout.center_lyrics = true;
        let position = position.saturating_add_signed(-s.settings.offset_ms);
        single(s, layout, [width, room], position, effects)
    })
}

pub(crate) fn single(
    s: &State,
    layout: Layout,
    [width, height]: [f32; 2],
    position: u32,
    effects: bool,
) -> El {
    let lines = displayed_lyrics(s).1;
    let current = girabrani_lyrics::active(lines, position);
    let index = current.unwrap_or(0);
    let height = height.max(48.);
    let verse = match current.and_then(|i| interlude(lines, i, position)) {
        Some(time) => layout.verse(
            row().key("lyric-countdown").w_full(),
            (&time, None),
            Some(0),
            None,
            None,
            false,
        ),
        None => lyric_row(
            (&lines[index], note(s, &lines[index])),
            layout,
            Some(current.map_or(1, |_| 0)),
            (!s.settings.line_only).then_some(position),
            0.,
            effects,
        )
        .key(format!("cinema-{index}")),
    };
    // A verse too long for the window can still be read by scrolling.
    col()
        .size(width, height)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(
            col()
                .w_full()
                .min_h(height)
                .center()
                .child(crate::look::entering(verse, [0., 10.])),
        )
}

fn sync_prompt(notice: El, width: f32, height: f32) -> El {
    col()
        .key("sync-prompt")
        .size(width, height)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(col().w_full().min_h(height).center().child(notice))
}

pub(super) fn panel(
    s: &State,
    layout: Layout,
    strings: &Strings,
    width: f32,
    height: f32,
    position: u32,
    effects: bool,
) -> El {
    with_notice(s, layout, strings, width, height, |room| {
        verses(s, layout, strings, width, room, position, effects)
    })
}

fn with_notice(
    s: &State,
    layout: Layout,
    strings: &Strings,
    width: f32,
    height: f32,
    content: impl FnOnce(f32) -> El,
) -> El {
    let Some(notice) = words::notice(s, layout, strings) else {
        return content(height);
    };
    let preferred = if s.word_sync.busy() {
        56.
    } else if width < 460. {
        136.
    } else {
        96.
    };
    let reserved = (preferred * layout.scale).min(height - 48.).max(48.);
    let mut panel = col().size(width, height);
    if height < 96. {
        panel = panel.scroll(ScrollSpec {
            stick_bottom: false,
        });
    }
    panel
        .child(sync_prompt(notice, width, reserved))
        .child(content((height - reserved).max(48.)))
}

fn displayed_lyrics(s: &State) -> (&TrackLyrics, &[Line], usize) {
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
    if let Some(session) = &s.player.youtube {
        return session.lyrics();
    }
    (&s.lyrics[s.selected], s.lines(), s.selected)
}

pub(super) fn has_verses(s: &State) -> bool {
    !displayed_lyrics(s).1.is_empty()
}

pub(crate) fn verses(
    s: &State,
    layout: Layout,
    strings: &Strings,
    width: f32,
    height: f32,
    position: u32,
    effects: bool,
) -> El {
    let (track, lines, index) = displayed_lyrics(s);
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
    if lines.is_empty() && s.youtube_active() {
        return streaming::empty(s, track, layout, strings, width, height);
    }
    let position = position.saturating_add_signed(-s.settings.offset_ms);
    let current = girabrani_lyrics::active(lines, position);
    let waiting = lines.is_empty() && !track.failed && !track.loading && track.local_pending();
    if s.settings.lyric_view.animated()
        && (s.player.open || s.youtube_active())
        && (lines.first().is_some_and(|line| line.start_ms.is_some())
            || (waiting && s.settings.lyric_view == LyricView::Grooves))
    {
        return display::stage(
            s,
            layout,
            [width, height],
            position,
            effects,
            lines,
            current,
        );
    }
    if waiting {
        return el().size(width, height);
    }
    if lines.is_empty() && !track.failed && !track.loading {
        let title = strings.open_lyrics;
        let online = online::offer(s, layout, strings, width);
        let body = col()
            .key("lyrics-empty")
            .w_full()
            .min_h(height)
            .center()
            .gap(12.)
            .child(
                text(if track.online.searching() {
                    strings.searching_lyrics
                } else {
                    strings.no_lyrics
                })
                .font(TextStyle::new(17. * layout.scale, 560.))
                .color(layout.secondary)
                .wrap_anywhere(),
            )
            .child(
                row()
                    .key("open-lyrics")
                    .role("button")
                    .focusable(true)
                    .label(title)
                    .center()
                    .gap(8.)
                    .min_h(48.)
                    .px(16.)
                    .py(10.)
                    .radius(24.)
                    .fill(layout.primary.alpha(0.12))
                    .press_fill(layout.accent.alpha(0.2))
                    .child(icon(&OPEN, 20.).color(layout.primary))
                    .child(
                        text(title)
                            .font(TextStyle::new(15. * layout.scale, 600.))
                            .color(layout.primary)
                            .wrap_anywhere(),
                    )
                    .on_press(move |s: &mut State, tx: &mut Tx| s.pick_lyrics(tx, title)),
            )
            .children(online);
        // A short window scrolls to what the search sends.
        return col()
            .size(width, height)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(body);
    }
    let countdown = current.and_then(|i| interlude(lines, i, position));
    let show_countdown = countdown.is_some();
    let mut verse_layout = layout;
    if !layout.dense && width < 480. {
        // Leave space for two display lines and their translation on short phones.
        // Apply the listener's own lyrics zoom on top of this responsive size.
        let fit = (width / 200.).min((height - 16.) / 114.).max(1.);
        verse_layout.scale = verse_layout.scale.min(fit);
    }
    verse_layout.scale *= s.settings.lyric_scale();
    if layout.dense {
        // Only the verses use smaller type in the listening sidebar. Keep
        // notices and the empty state's controls at the user's text size.
        verse_layout.scale *= 0.66;
    } else if width >= 480. && height >= 520. && verse_layout.scale <= 1. {
        verse_layout.scale *= (width / 510.).clamp(1.18, 1.45);
    }
    let view = if s.player.open && !s.youtube_active() {
        s.settings.lyric_view
    } else {
        LyricView::Cover
    };
    verse_layout.center_lyrics |= view.centered();
    if view == LyricView::Cinema && lines.first().is_some_and(|line| line.start_ms.is_some()) {
        verse_layout.scale *= if width >= 480. { 1.25 } else { 1.1 };
        return single(s, verse_layout, [width, height], position, effects);
    }
    let line_height = verse_layout.verse_height(height);
    // Let the first and last cues reach the same focus point as the middle ones.
    let timed = lines.first().is_some_and(|line| line.start_ms.is_some());
    let visible_rows = if timed { 1 } else { lines.len() };
    let padding = ((height - line_height * visible_rows as f32) / 2.).max(0.);
    let mut list = col()
        .key("lyrics-list")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .py(padding)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .scroll_fade(verse_layout.verse_fade(height));
    let rows = col()
        .key(format!(
            "verse-{index}-{}-{}",
            track.revision, s.settings.hide_lyric_notes
        ))
        .w_full()
        .growth(GrowthSpec::default())
        .virtual_rows_key_with(
            lines.len(),
            line_height,
            |_: &State, i, emit| crate::row_key(format_args!("lyric-{i}"), emit),
            move |s: &State, i| {
                let Some(line) = displayed_lyrics(s).1.get(i) else {
                    return el().h(line_height);
                };
                if current == Some(i)
                    && let Some(time) = countdown.as_deref()
                {
                    return verse_layout.verse(
                        row()
                            .key("lyric-countdown")
                            .min_h(line_height)
                            .w_full()
                            .center_y(),
                        (time, None),
                        Some(0),
                        None,
                        None,
                        false,
                    );
                }
                lyric_row(
                    (line, note(s, line)),
                    verse_layout,
                    current.map(|at| at.abs_diff(i)),
                    (!s.settings.line_only).then_some(position),
                    line_height,
                    effects,
                )
            },
        )
        .virtual_overscan(0.5, 0.25);
    // The trigger lives outside the virtual rows so distant seeks can mount their target.
    // Word changes preserve manual scrolling. Reflow or a new cue can recenter the list.
    let desktop = !s.player.open && s.desktop_lyrics && !s.youtube_active();
    let viewport = [width, height, verse_layout.scale];
    if desktop {
        let revision = track.revision;
        let track = s.selected;
        list = list.on_scroll_offset_state(move |s: &mut State, pos, tx| {
            s.desktop_verse = Some(ScrollPosition {
                track,
                revision,
                cue: current,
                viewport,
                offset: pos.offset[1].into(),
            });
            tx.live_only();
        });
    }
    if let Some(saved) = s.desktop_verse.filter(|saved| {
        desktop
            && saved.track == s.selected
            && saved.revision == track.revision
            && saved.cue == current
            && saved.viewport == viewport
    }) {
        list = list.on_mount_any(move |tx| tx.scroll_to_y_f64("lyrics-list", saved.offset));
    } else if let Some(i) = current.filter(|&i| show_countdown || !lines[i].text.is_empty()) {
        // Opening mid-song and dragging the scrubber must position instantly.
        // A tapped line should glide to the same focus point even while paused.
        let follow =
            s.following_lyrics() || (s.player.preview.is_none() && s.player.tapped_lyric.is_some());
        let trigger = el()
            .key(format!("active-{index}-{i}-{}", track.revision))
            .absolute(0.0, 0.0)
            .size(0.0, 0.0)
            .on_mount_any(move |tx| {
                let key = format!("lyric-{i}");
                if follow {
                    tx.scroll_center_in("lyrics-list", key);
                } else {
                    tx.scroll_center_in_instant("lyrics-list", key);
                }
            });
        // A change of type size or secondary text moves the same cue on screen.
        list = list.child(
            el().absolute(0., 0.)
                .key(format!(
                    "verse-size-{}-{}",
                    verse_layout.scale.to_bits(),
                    s.settings.hide_lyric_notes
                ))
                .child(trigger),
        );
    } else if current.is_none() {
        list = list.child(
            el().key(format!("start-{index}-{}", track.revision))
                .absolute(0.0, 0.0)
                .size(0.0, 0.0)
                .on_mount_any(|tx| tx.scroll_to_y_f64("lyrics-list", 0.0)),
        );
    }
    let mut body = col().size(width, height);
    if track.failed || track.loading {
        let status = if track.loading {
            strings.loading
        } else {
            strings.lyrics_failed
        };
        let mut notice = text(status)
            .key("lyrics-status")
            .font(TextStyle::new(14.0 * layout.scale, 520.0))
            .wrap_anywhere()
            .color(layout.primary)
            .px(8.0)
            .py(4.0);
        if track.failed {
            notice = notice
                .role("button")
                .focusable(true)
                .label(format!("{status} {}", strings.dismiss))
                .min_h(48.0)
                .press_fill(layout.accent.alpha(0.14))
                .on_press(|s: &mut State| {
                    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
                    if let Some(session) = &mut s.player.youtube {
                        session.current_lyrics().dismiss_error();
                        return;
                    }
                    s.lyrics[s.selected].failed = false;
                });
        }
        body = body.child(notice);
    }
    if !s.youtube_active() && !s.settings.hide_romaji && s.lacks_readings() {
        body = body.child(offer(s, layout, strings));
    }
    body.child(list.child(rows))
}

/// Offers the dictionary over Japanese lyrics. Closing it is remembered.
fn offer(s: &State, l: Layout, t: &Strings) -> El {
    let status = s.dictionary.status;
    let label = |value: &str, weight: f32| {
        text(value.to_owned())
            .font(TextStyle::new(14. * l.scale, weight))
            .color(l.primary)
            .wrap_anywhere()
    };
    let value = status.label(t);
    let get = row()
        .key("get-dictionary")
        .role("button")
        .focusable(true)
        .label(format!("{}, {value}", t.show_reading))
        .min_h(48.)
        .px(16.)
        .gap(10.)
        .center_y()
        .radius(24.)
        .hover_fill(l.primary.alpha(0.06))
        .press_fill(l.accent.alpha(0.2))
        .disabled(matches!(status, Status::Loading(_)))
        .on_press(State::download_dictionary)
        .child(label("あA", 700.))
        .child(label(t.show_reading, 600.))
        .child(label(&value, 460.).opacity(0.78));
    let close = el()
        .key("dismiss-dictionary")
        .role("button")
        .focusable(true)
        .label(t.dismiss)
        .size(48., 48.)
        .radius(24.)
        .center()
        .hover_fill(l.primary.alpha(0.06))
        .press_fill(l.accent.alpha(0.2))
        .on_press(|s: &mut State| {
            s.settings.hide_romaji = true;
            s.save_settings();
        })
        .child(icon(&crate::settings::CLOSE, 16.).color(l.primary));
    row().w_full().justify_center().child(
        row()
            .center_y()
            .radius(24.)
            .fill(l.primary.alpha(0.10))
            .child(get.min_w(0.))
            .child(close),
    )
}

/// The line under a verse: the file's own, or its reading.
fn note<'a>(s: &State, line: &'a Line) -> Option<&'a str> {
    let reading = line.reading.as_deref().filter(|_| !s.settings.hide_romaji);
    line.note
        .as_deref()
        .filter(|_| !s.settings.hide_lyric_notes)
        .or(reading)
}

fn lyric_row(
    (line, note): (&Line, Option<&str>),
    layout: Layout,
    distance: Option<usize>,
    position: Option<u32>,
    height: f32,
    effects: bool,
) -> El {
    let selected = distance == Some(0);
    let item = lyric_button(line, note, layout, height, selected);
    if line.text.is_empty() {
        return item;
    }
    let position = position.filter(|_| selected);
    let sung_end = position.and_then(|ms| sung_end(line, ms));
    let lighting = position
        .filter(|_| effects)
        .and_then(|ms| lighting_word(line, ms));
    layout.verse(
        item,
        (&line.text, note),
        distance,
        sung_end,
        lighting,
        effects,
    )
}

fn lyric_button(
    line: &Line,
    note: Option<&str>,
    layout: Layout,
    height: f32,
    selected: bool,
) -> El {
    let mut item = row().w_full().min_h(height).py(6.).center_y();
    if !line.text.is_empty()
        && let Some(ms) = line.start_ms.and_then(|ms| u32::try_from(ms).ok())
    {
        if layout.dense {
            item = item
                .press_on_return()
                .hover_fill(layout.primary.alpha(0.06));
        }
        item = item
            .role("button")
            .focusable(true)
            .label(match note {
                Some(note) => format!("{}, {}, {note}", time(ms / 1000), line.text),
                None => format!("{}, {}", time(ms / 1000), line.text),
            })
            .a11y_selected(selected)
            .press_fill(layout.accent.alpha(0.14))
            .on_press(move |s: &mut State, tx: &mut Tx| {
                let target = ms.saturating_add_signed(s.settings.offset_ms);
                if !s.youtube_active() {
                    s.player.tapped_lyric = Some(target);
                }
                tx.animated();
                s.seek(target);
            });
    }
    item
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wrapped_bilingual_cue_fits_the_short_phone_viewport() {
        for style in [
            crate::Style::Liquid,
            crate::Style::Material,
            crate::Style::Miuix,
        ] {
            let mut rt = crate::tests::album_runtime(320., 700., 2.);
            rt.update(move |s, _| {
                s.lyrics_scene(style);
                let cues =
                    "[00:00]Before\n[00:08]the whole city\n[00:08]la città intera\n[00:12]After";
                s.lyrics[0].replace(girabrani_lyrics::read_document(cues.as_bytes()));
            });
            for _ in 0..10 {
                rt.frame(0.064);
            }
            let [_, y, _, h] = rt.presented("lyric-1").unwrap().0;
            let [_, top, _, height] = rt.presented("lyrics-list").unwrap().0;
            assert!(
                y >= top - 1. && y + h <= top + height + 1.,
                "{style:?}: {y} + {h} in {top} + {height}"
            );
        }
    }

    #[test]
    fn bilingual_lyrics_toggle_without_losing_the_current_cue_or_seeking() {
        use crate::tests::{album_runtime, tap};
        for (width, height) in [(320., 690.), (440., 956.), (1360., 820.)] {
            let mut rt = album_runtime(width, height, 1.);
            rt.update(|s, _| {
                s.lyrics_scene(crate::Style::Liquid);
                s.desktop_lyrics = width > 800.;
                s.player.open = !s.desktop_lyrics;
                let cues = "[00:00]One\n[00:00]Uno\n[00:02]Two\n[00:02]Due\n\
                    [00:04]Three\n[00:04]Tre\n[00:06]Four\n[00:06]Quattro\n\
                    [00:08]Five\n[00:08]Cinque\n[00:10]Six\n[00:10]Sei\n\
                    [00:12]Seven\n[00:12]Sette\n[00:14]Eight\n[00:14]Otto";
                s.lyrics[0].replace(girabrani_lyrics::read_document(cues.as_bytes()));
            });
            for frame in 0..3 {
                if frame > 0 {
                    tap(&mut rt, "lyric-notes");
                }
                assert_eq!(rt.state.settings.hide_lyric_notes, frame == 1, "{width}");
                // Rune retains the outgoing line until its exit transition finishes.
                for _ in 0..10 {
                    rt.frame(0.064);
                }
                let has_text = |text| {
                    rt.elements()
                        .iter()
                        .any(|e| e.text.as_deref() == Some(text))
                };
                assert!(has_text("Five"));
                assert_eq!(has_text("Cinque"), frame != 1, "{width}");
                assert_eq!(rt.state.player.elapsed(), 8850);
                let center = |key| rt.find(key).unwrap().1;
                assert!(
                    (center("lyric-4") - center("lyrics-list")).abs() <= 2.,
                    "{width}, {frame}"
                );
                if frame == 1 {
                    let mut restored = State::default();
                    restored.restore(&rt.state.snapshot());
                    assert!(restored.settings.hide_lyric_notes);
                    assert!(!restored.settings.hide_romaji);
                }
            }
            rt.update(|s, _| s.lyrics[0].replace(None));
            rt.frame(0.016);
            assert!(rt.find("lyric-notes").is_none());
        }
    }

    #[test]
    fn grooves_keep_the_record_in_place_while_skipping_between_local_tracks() {
        use girabrani_platform::Status;

        let mut state = State {
            library_ready: true,
            ..State::default()
        };
        state.lyrics_scene(crate::Style::Liquid);
        state.settings.lyric_view = LyricView::Grooves;
        let mut rt = rune::Runtime::new(state, crate::view, (1920., 1080.), rune::Env::default());
        for _ in 0..15 {
            rt.frame(0.08);
        }
        let disc = rt.presented("lyrics-disc").unwrap().0;
        let label = rt.presented("lyrics-record-label").unwrap().0;
        assert_eq!(disc[2], disc[3]);
        for id in 1..=5 {
            rt.update(move |s, _| {
                s.sync_playback(id, Status::Buffering, 0);
                // Hide the built-in demo verses until the tag reader completes.
                s.lyrics[id].embedded = Some(vec![]);
                s.lyrics[id].embedded_pending = true;
            });
            for frame in 0..24 {
                if frame == 9 {
                    rt.update(move |s, _| {
                        let track = &mut s.lyrics[id];
                        track.embedded_pending = false;
                        track.embedded = girabrani_lyrics::read(b"[00:00]Next verse".as_slice());
                        s.sync_playback(id, Status::Playing, 0);
                    });
                }
                rt.frame(1. / 60.);
                assert_eq!(rt.presented("lyrics-disc").unwrap().0, disc);
                assert_eq!(rt.presented("lyrics-record-label").unwrap().0, label);
                assert!(rt.find("lyrics-empty").is_none());
                assert!(rt.find("lyric-view").is_some());
                assert_eq!(rt.find("lyrics-waiting").is_some(), frame < 9);
            }
        }
        rt.update(|s, _| s.lyrics[s.selected].embedded = Some(vec![]));
        rt.frame(1. / 60.);
        assert!(rt.find("lyrics-empty").is_some());
        assert!(rt.find("open-lyrics").is_some());
    }

    #[test]
    fn manual_lyrics_override_embedded_until_restored() {
        let mut state = crate::initial_state();
        let id = state.selected;
        state.lyrics[id].replace(girabrani_lyrics::read_document("Manual".as_bytes()));
        state.lyrics[id].embedded = girabrani_lyrics::read("[00:01.23]Embedded".as_bytes());
        assert_eq!(&*state.lines()[0].text, "Manual");
        state.lyrics[id].replace(None);
        assert_eq!(state.lines()[0].start_ms, Some(1230));
        assert_eq!(&*state.lines()[0].text, "Embedded");
    }

    #[test]
    fn countdown_needs_a_known_end_and_a_next_verse() {
        let lines =
            girabrani_lyrics::read(&b"[00:00]One<00:01.20>\n[00:06]Two\n[00:12]Three"[..]).unwrap();
        assert_eq!(interlude(&lines, 0, 1199), None);
        assert_eq!(interlude(&lines, 0, 1200).as_deref(), Some("0:05"));
        assert_eq!(interlude(&lines, 0, 5999).as_deref(), Some("0:01"));
        assert_eq!(interlude(&lines, 1, 9000), None);
        assert_eq!(interlude(&lines, 2, 15000), None);
    }

    #[test]
    fn word_lighting_follows_cues_in_both_seek_directions() {
        let lines =
            girabrani_lyrics::read("[00:01]È <00:01.40>qui\n[00:02]Solo verso".as_bytes()).unwrap();
        let line = &lines[0];
        assert_eq!(lighting_word(line, 999), None);
        assert_eq!(lighting_word(line, 1200), Some((0, 0.5)));
        assert_eq!(lighting_word(line, 1520), Some(("È ".len(), 0.5)));
        assert_eq!(lighting_word(line, 1640), None);
        let long = girabrani_lyrics::read(&b"[00:01]<00:01>Held<00:05>"[..]).unwrap();
        assert_eq!(lighting_word(&long[0], 3000), Some((0, 0.5)));
        assert_eq!(sung_end(line, 1640), Some(line.text.len()));
        assert_eq!(lighting_word(line, 1400), Some(("È ".len(), 0.)));
        assert_eq!(sung_end(line, 1200), Some("È ".len()));
        assert_eq!(sung_end(&lines[1], 2100), None);
        assert_eq!(lighting_word(&lines[1], 2100), None);
    }
}

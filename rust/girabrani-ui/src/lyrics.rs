use super::{
    Layout, State,
    player::time,
    settings::{LYRIC_VIEWS, LyricView},
    strings::Strings,
};
use girabrani_lyrics::Line;
use rune::{
    El, FileDialogOptions, GrowthSpec, Icon, ScrollSpec, TextStyle, Tx, col, el, icon, row, text,
};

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

#[derive(Default)]
pub(super) struct TrackLyrics {
    pub(super) source: Option<std::sync::Arc<str>>,
    imported: Option<Vec<Line>>,
    embedded: Option<Vec<Line>>,
    sidecar: Option<Vec<Line>>,
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    sidecar_requested: bool,
    revision: u64,
    pub(super) loading: bool,
    failed: bool,
}

impl TrackLyrics {
    pub(super) fn release_embedded(&mut self) {
        if self.embedded.take().is_some() {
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

impl State {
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
                let Some(lines) = girabrani_library::local_track(index)
                    .and_then(girabrani_audio::embedded_lyrics)
                    .filter(|_| current())
                else {
                    return;
                };
                handle.update(move |s, _| {
                    if s.selected == index
                        && let Some(track) = s.lyrics.get_mut(index)
                    {
                        track.embedded = Some(lines);
                        if !track.loading && track.imported.is_none() {
                            track.revision += 1;
                        }
                    }
                });
            })
        });
        reader.request(index);
    }

    #[cfg(not(any(target_os = "ios", target_os = "android")))]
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
        std::thread::spawn(move || {
            let lines = ["lrc", "LRC", "txt", "TXT"].iter().find_map(|ext| {
                let path = file.path.with_extension(ext);
                if !path.is_file() {
                    return None;
                }
                girabrani_lyrics::read(std::fs::File::open(path).ok()?)
            });
            handle.update(move |s, _| {
                s.lyrics[index].sidecar = lines;
                if !s.lyrics[index].loading && s.lyrics[index].imported.is_none() {
                    s.lyrics[index].revision += 1;
                }
            });
        });
    }

    pub(super) fn lines(&self) -> &[Line] {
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
            .unwrap_or_else(|| {
                #[cfg(any(test, feature = "capture"))]
                {
                    use girabrani_library::{ALBUM, VERSES, duration_ms};
                    use std::sync::OnceLock;
                    static DEMOS: [OnceLock<Vec<Line>>; ALBUM.len()] =
                        [const { OnceLock::new() }; ALBUM.len()];
                    if girabrani_library::local_track(self.selected).is_some() {
                        return &[];
                    }
                    DEMOS[self.selected].get_or_init(|| {
                        girabrani_lyrics::by_bar(&VERSES[self.selected], duration_ms(self.selected))
                    })
                }
                #[cfg(not(any(test, feature = "capture")))]
                &[]
            })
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
                    } else {
                        track.loading = false;
                        track.failed = true;
                    }
                });
            });
        });
    }
}

pub(super) fn actions(s: &State, layout: Layout, strings: &Strings) -> El {
    let button = |key: &str, name: &str, symbol: &'static Icon| {
        let action = el()
            .key(key)
            .size(48.0, 48.0)
            .radius(24.0)
            .center()
            .role("button")
            .focusable(true)
            .label(name)
            .fill(layout.primary.alpha(0.10))
            .press_fill(layout.accent.alpha(0.16))
            .child(icon(symbol, 22.0).color(layout.primary));
        layout.player_header_action(action)
    };
    let track = &s.lyrics[s.selected];
    let title = strings.open_lyrics;
    let open = button("open-lyrics", title, &OPEN)
        .disabled(track.loading)
        .on_press(move |s: &mut State, tx: &mut Tx| s.pick_lyrics(tx, title));
    let view = s.settings.lyric_view as usize;
    let next = LYRIC_VIEWS[(view + 1) % LYRIC_VIEWS.len()];
    let name = format!("{}, {}", strings.lyric_view, strings.lyric_views[view]);
    let arrange = button("lyric-view", &name, &VIEW).on_press(move |s: &mut State| {
        s.settings.lyric_view = next;
        s.save_settings();
    });
    let mut actions = row().gap(6.0).child(arrange).child(open);
    if track.imported.is_some() || track.loading {
        actions = actions.child(
            button("restore-lyrics", strings.restore_lyrics, &RESTORE).on_press(|s: &mut State| {
                s.lyrics[s.selected].replace(None);
                s.save_settings();
            }),
        );
    }
    actions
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
    offset: f64,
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
    let track = &s.lyrics[s.selected];
    let lines = s.lines();
    if lines.is_empty() && !track.failed && !track.loading {
        let title = strings.open_lyrics;
        return col()
            .size(width, height)
            .center()
            .gap(12.)
            .child(
                text(strings.no_lyrics)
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
            );
    }
    let position = position.saturating_add_signed(-s.settings.offset_ms);
    let current = girabrani_lyrics::active(lines, position);
    let countdown = current.and_then(|i| interlude(lines, i, position));
    let show_countdown = countdown.is_some();
    let mut verse_layout = layout;
    verse_layout.scale *= s.settings.lyric_scale();
    if width >= 480. && height >= 520. && verse_layout.scale <= 1. {
        verse_layout.scale *= (width / 510.).clamp(1.18, 1.45);
    }
    let view = if s.player.open {
        s.settings.lyric_view
    } else {
        LyricView::Cover
    };
    verse_layout.center_lyrics |= view != LyricView::Cover;
    if view == LyricView::Cinema && lines.first().is_some_and(|line| line.start_ms.is_some()) {
        verse_layout.scale *= if width >= 480. { 1.25 } else { 1.1 };
        let index = current.unwrap_or(0);
        let height = height.max(48.);
        let verse = match countdown.as_deref() {
            Some(time) => verse_layout.verse(
                row().key("lyric-countdown").w_full(),
                (time, None),
                Some(0),
                None,
                None,
                false,
            ),
            None => lyric_row(
                &lines[index],
                verse_layout,
                Some(current.map_or(1, |_| 0)),
                (!s.settings.line_only).then_some(position),
                0.,
                effects,
            )
            .key(format!("cinema-{index}")),
        };
        let mut enter = rune::Transition::opacity();
        enter.removal.opacity = 0.;
        // A verse too long for the window can still be read by scrolling.
        return col()
            .size(width, height)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(col().w_full().min_h(height).center().child(
                verse.transition(enter).transition_motion(
                    rune::Curve::tween(0.22, rune::Easing::EASE_OUT),
                    rune::Anim::INSTANT,
                ),
            ));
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
        .scroll_fade(verse_layout.verse_fade(height, effects));
    let rows = col()
        .key(format!("verse-{}-{}", s.selected, track.revision))
        .w_full()
        .growth(GrowthSpec::default())
        .virtual_rows(
            lines.len(),
            line_height,
            |_: &State, i| format!("lyric-{i}").into(),
            move |s: &State, i| {
                let Some(line) = s.lines().get(i) else {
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
                    line,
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
    // Only cue changes recenter the list. Word changes preserve manual scrolling.
    let desktop = !s.player.open && s.desktop_lyrics;
    if desktop {
        let revision = track.revision;
        let track = s.selected;
        list = list.on_scroll_offset_state(move |s: &mut State, pos, tx| {
            s.desktop_verse = Some(ScrollPosition {
                track,
                revision,
                cue: current,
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
    }) {
        list = list.on_mount_any(move |tx| tx.scroll_to_y_f64("lyrics-list", saved.offset));
    } else if let Some(i) = current.filter(|&i| show_countdown || !lines[i].text.is_empty()) {
        // Opening mid-song and dragging the scrubber must position instantly.
        // A tapped line should glide to the same focus point even while paused.
        let follow =
            s.following_lyrics() || (s.player.preview.is_none() && s.player.tapped_lyric.is_some());
        list = list.child(
            el().key(format!("active-{}-{i}-{}", s.selected, track.revision))
                .absolute(0.0, 0.0)
                .size(0.0, 0.0)
                .on_mount_any(move |tx| {
                    let key = format!("lyric-{i}");
                    if follow {
                        tx.scroll_center_in("lyrics-list", key);
                    } else {
                        tx.scroll_center_in_instant("lyrics-list", key);
                    }
                }),
        );
    } else if current.is_none() {
        list = list.child(
            el().key(format!("start-{}-{}", s.selected, track.revision))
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
                .on_press(|s: &mut State| s.lyrics[s.selected].failed = false);
        }
        body = body.child(notice);
    }
    body.child(list.child(rows))
}

fn lyric_row(
    line: &Line,
    layout: Layout,
    distance: Option<usize>,
    position: Option<u32>,
    height: f32,
    effects: bool,
) -> El {
    let mut item = row().w_full().min_h(height).py(6.).center_y();
    if line.text.is_empty() {
        return item;
    }
    let selected = distance == Some(0);
    let position = position.filter(|_| selected);
    let sung_end = position.and_then(|ms| sung_end(line, ms));
    let lighting = position
        .filter(|_| effects)
        .and_then(|ms| lighting_word(line, ms));
    if let Some(ms) = line.start_ms.and_then(|ms| u32::try_from(ms).ok()) {
        item = item
            .role("button")
            .focusable(true)
            .label(match &line.note {
                Some(note) => format!("{}, {}, {note}", time(ms / 1000), line.text),
                None => format!("{}, {}", time(ms / 1000), line.text),
            })
            .a11y_selected(selected)
            .press_fill(layout.accent.alpha(0.14))
            .on_press(move |s: &mut State, tx: &mut Tx| {
                let target = ms.saturating_add_signed(s.settings.offset_ms);
                s.player.tapped_lyric = Some(target);
                tx.animated();
                s.seek(target);
            });
    }
    layout.verse(
        item,
        (&line.text, line.note.as_deref()),
        distance,
        sung_end,
        lighting,
        effects,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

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

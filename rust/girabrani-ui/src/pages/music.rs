//! Desktop file selection. Only the launched window owns the new catalog.
use super::*;
use girabrani_platform::music;
use rune::{FileDialogOptions, icon};
use std::path::PathBuf;

const PAGE: usize = 24;

#[cfg(feature = "capture")]
pub(crate) fn preview(s: &mut State) {
    let paths = girabrani_library::ALBUM
        .iter()
        .map(|(title, artist)| {
            PathBuf::from(format!(
                "{}/{artist} - {title}.flac",
                girabrani_library::ALBUM_TITLE
            ))
        })
        .collect();
    s.pages.music.replace(paths);
    s.pages.music.selected = vec![1, 0, 3];
}

#[derive(Default)]
pub(super) struct Picker {
    pub(super) files: Vec<PathBuf>,
    folder: Option<String>,
    selected: Vec<usize>,
    query: TextEdit,
    results: std::cell::OnceCell<Vec<usize>>,
    offset: usize,
    busy: bool,
    error: Option<music::OpenError>,
    skipped: usize,
    empty: bool,
}

impl Picker {
    pub(super) fn is_pristine(&self) -> bool {
        self.files.is_empty() && !self.busy && !self.empty && self.error.is_none()
    }

    fn replace(&mut self, files: Vec<PathBuf>) {
        let count = files.len();
        let folder = files
            .first()
            .and_then(|file| file.parent())
            .filter(|dir| files.iter().all(|file| file.parent() == Some(*dir)))
            .and_then(|dir| dir.file_name())
            .map(|name| name.to_string_lossy().into_owned());
        *self = Self {
            files,
            folder,
            selected: (0..count).collect(),
            empty: count == 0,
            ..Self::default()
        };
    }

    fn toggle(&mut self, i: usize) {
        if self.busy || i >= self.files.len() {
            return;
        }
        if let Some(position) = self.selected.iter().position(|&id| id == i) {
            self.selected.remove(position);
        } else {
            self.selected.push(i);
        }
        self.error = None;
    }

    fn matches(&self) -> Vec<usize> {
        let query = self.query.text.trim();
        if query.is_empty() {
            return (self.offset..self.files.len()).take(PAGE + 1).collect();
        }
        self.results
            .get_or_init(|| {
                let query = query.to_lowercase();
                self.files
                    .iter()
                    .enumerate()
                    .filter_map(|(i, path)| {
                        let name = path.file_name()?.to_string_lossy();
                        let folder = path.parent().and_then(|dir| dir.file_name());
                        (name.to_lowercase().contains(&query)
                            || folder.is_some_and(|name| {
                                name.to_string_lossy().to_lowercase().contains(&query)
                            }))
                        .then_some(i)
                    })
                    .collect()
            })
            .iter()
            .copied()
            .skip(self.offset)
            .take(PAGE + 1)
            .collect()
    }
}

impl State {
    fn scan_music(&mut self, source: PathBuf, playlist: bool) {
        let Some(handle) = self.handle.clone() else {
            return;
        };
        self.pages.music.busy = true;
        self.pages.music.error = None;
        std::thread::spawn(move || {
            let result = if playlist {
                music::read_playlist(&source)
            } else {
                music::folder_tracks(&source).map(|paths| (paths, 0))
            };
            handle.update(move |s, tx| {
                let p = &mut s.pages.music;
                p.busy = false;
                match result {
                    Ok((paths, skipped)) => {
                        p.replace(paths);
                        p.skipped = skipped;
                    }
                    Err(error) => p.error = Some(error.into()),
                }
                if s.pages.current() == Some(Route::OpenMusic) {
                    tx.scroll_to_instant("page-body", 0., 0.);
                }
            });
        });
    }

    fn open_selection(&mut self) {
        let p = &mut self.pages.music;
        let Some(handle) = self.handle.clone() else {
            return;
        };
        if p.busy || p.selected.is_empty() {
            return;
        }
        let paths: Vec<_> = p.selected.iter().map(|&i| p.files[i].clone()).collect();
        p.busy = true;
        p.error = None;
        std::thread::spawn(move || {
            let result = music::open_window(&paths);
            handle.update(move |s, tx| {
                s.pages.music.busy = false;
                s.pages.music.error = result.err();
                if s.pages.music.error.is_none() && s.pages.current() == Some(Route::OpenMusic) {
                    s.leave(tx);
                }
            });
        });
    }
}

pub(crate) fn actions(s: &State, l: Layout, t: &Strings, width: f32, setup: bool) -> El {
    let p = &s.pages.music;
    let unit = (width / 492.).clamp(0.73, 1.1) * l.scale;
    let tiled = width >= 390. * unit;
    let [files, folder, ..] = t.music_picker;
    let show_picker = |s: &mut State, tx: &mut Tx| {
        s.turntable = Default::default();
        if s.welcome.is_some() {
            crate::welcome::finish(s, tx);
        }
        if s.pages.current() != Some(Route::OpenMusic) {
            s.show(Route::OpenMusic, tx);
            // The same chooser is now in a modal. Keep its original keyboard target.
            if let Some(source) = tx.focused().map(str::to_owned) {
                tx.focus(source, tx.focus_visible());
            }
        }
    };
    let choose = |key: &str, name: &'static str, short, symbol| {
        if !setup {
            return source(key, name, short, symbol, l).disabled(p.busy);
        }
        let main = key == "pick-folder";
        l.desktop_source(
            if main { name } else { short },
            main.then_some(t.music_picker[3]),
            symbol,
            unit,
            tiled,
        )
        .key(key)
        .role("button")
        .label(name)
        .focusable(true)
        .press_on_return()
        .disabled(p.busy)
    };
    let playlist = t.open_playlist;
    let [music, folder, playlist] = [
        choose("pick-music", files, t.audio_files, &library::NOTE).on_press(
            move |s: &mut State, tx: &mut Tx| {
                show_picker(s, tx);
                let options = FileDialogOptions {
                    title: files.into(),
                    ..Default::default()
                }
                .filter("Audio", music::AUDIO_EXTENSIONS);
                tx.open_files(options, |s: &mut State, result, tx| match result {
                    Ok(Some(paths)) => {
                        s.pages.music.replace(paths);
                        tx.scroll_to_instant("page-body", 0., 0.);
                    }
                    Ok(None) => {}
                    Err(_) => s.pages.music.error = Some(music::OpenError::Failed),
                });
            },
        ),
        choose("pick-folder", folder, t.music_compact[1], &FOLDER).on_press(
            move |s: &mut State, tx: &mut Tx| {
                show_picker(s, tx);
                let options = FileDialogOptions {
                    title: folder.into(),
                    ..Default::default()
                };
                tx.open_folder(options, |s: &mut State, result, _| match result {
                    Ok(Some(path)) => s.scan_music(path, false),
                    Ok(None) => {}
                    Err(_) => s.pages.music.error = Some(music::OpenError::Failed),
                });
            },
        ),
        choose(
            "pick-playlist",
            t.open_playlist,
            t.playlist_file,
            &crate::player::LIST,
        )
        .on_press(move |s: &mut State, tx: &mut Tx| {
            show_picker(s, tx);
            let options = FileDialogOptions {
                title: playlist.into(),
                ..Default::default()
            }
            .filter("M3U", &["m3u", "m3u8"]);
            tx.open_file(options, |s: &mut State, result, _| match result {
                Ok(Some(path)) => s.scan_music(path, true),
                Ok(None) => {}
                Err(_) => s.pages.music.error = Some(music::OpenError::Failed),
            });
        }),
    ];
    if !setup {
        return row()
            .w_full()
            .gap(10.)
            .child(folder)
            .child(music)
            .child(playlist);
    }
    let files = if tiled { row() } else { col() };
    col()
        .w_full()
        .gap(24. * unit)
        .child(folder)
        .child(files.w_full().gap(18. * unit).child(music).child(playlist))
}

/// The places to look in, then what they hold. A wide panel keeps the record beside them.
pub(super) fn picker(s: &State, l: Layout, t: &Strings, width: f32) -> El {
    if width < 600. * l.scale {
        return files(s, l, t, width, true);
    }
    let side = (width * 0.3).clamp(220., 280.);
    row()
        .w_full()
        .gap(32.)
        .pt(8.)
        .child(
            col()
                .w(side)
                .gap(18.)
                .child(blank_record(side, l))
                .children(s.pages.music.folder.as_ref().map(|folder| {
                    l.home_label(folder, 22., 700., l.primary)
                        .w_full()
                        .align(rune::Align::Center)
                        .max_lines(2)
                })),
        )
        .child(
            col()
                .w(0.)
                .min_w(0.)
                .grow(1.)
                .child(files(s, l, t, width - side - 32., false)),
        )
}

fn files(s: &State, l: Layout, t: &Strings, width: f32, record: bool) -> El {
    let p = &s.pages.music;
    let compact = width < 300. * l.scale;
    let [_, _, _, hint, empty] = t.music_picker;
    let mut body = col().w_full().child(actions(s, l, t, width, false));
    if p.skipped > 0 && !p.busy && p.error.is_none() {
        body = body.child(note(
            &t.playlist_skipped.replace("%1$d", &p.skipped.to_string()),
            l,
        ));
    }
    if p.files.is_empty() {
        let message = if p.busy {
            t.loading
        } else if p.error.is_some() {
            t.file_failed
        } else if p.empty {
            empty
        } else {
            hint
        };
        let message = note(message, l);
        if !record {
            let place = (!p.busy && p.error.is_none()).then(|| note(t.music_source_hint, l));
            return body.child(col().w_full().mt(12.).children(place).child(message));
        }
        let side = (width * 0.62).min(260.);
        return body
            .child(blank_record(side, l).self_center().mt(44.))
            .child(message.align(rune::Align::Center).mt(24.));
    }
    if p.files.len() > 8 {
        let input = rune::text_input(&p.query, l.search_font())
            .key("music-search")
            .label(t.search_short)
            .single_line()
            .color(l.primary)
            .placeholder(t.search_short, l.secondary)
            .on_edit(|s: &mut State| {
                s.pages.music.offset = 0;
                s.pages.music.results.take();
                &mut s.pages.music.query
            });
        body = body.child(l.input_field(input, false).w_full().mt(12.));
    }
    let ids = p.matches();
    if let Some(folder) = p.folder.as_ref().filter(|_| record) {
        body = body.child(
            l.preference_label(folder, 14., 450., l.secondary)
                .w_full()
                .px(8.)
                .mt(14.),
        );
    }
    let total = p.results.get().map_or(p.files.len(), Vec::len);
    let mut heading = row().center_y().w_full().min_h(56.).px(8.).child(
        l.preference_label(&library::song_count(total, t), 16., 580., l.primary)
            .grow(1.)
            .min_w(0.),
    );
    if total > 0 {
        let clear = p.results.get().map_or(!p.selected.is_empty(), |matches| {
            let selected: std::collections::HashSet<_> = p.selected.iter().collect();
            matches.iter().all(|id| selected.contains(id))
        });
        let title = if clear { t.select_none } else { t.select_all };
        let caption = if compact {
            t.music_compact[if clear { 4 } else { 3 }]
        } else {
            title
        };
        heading = heading.child(
            l.preference_label(caption, 14., 520., l.accent)
                .min_h(48.)
                .min_w(0.)
                .align_y(rune::Align::Center)
                .key("music-all")
                .role("button")
                .label(title)
                .focusable(true)
                .disabled(p.busy)
                .on_press(move |s: &mut State| {
                    let p = &mut s.pages.music;
                    if let Some(matches) = p.results.get() {
                        if clear {
                            p.selected.retain(|id| matches.binary_search(id).is_err());
                        } else {
                            let mut selected: std::collections::HashSet<_> =
                                p.selected.iter().copied().collect();
                            p.selected
                                .extend(matches.iter().copied().filter(|&id| selected.insert(id)));
                        }
                    } else if clear {
                        p.selected.clear();
                    } else {
                        p.selected.extend(0..p.files.len());
                    }
                    p.error = None;
                }),
        );
    }
    body = body.child(heading);
    if ids.is_empty() {
        return body.child(note(t.empty, l));
    }
    let mut rows = l.song_group();
    for (position, &i) in ids.iter().take(PAGE).enumerate() {
        rows = l.append_song(rows, position, file_row(p, i, l));
    }
    body = body.child(rows);
    if p.offset > 0 || ids.len() > PAGE {
        let page = |key: &str, name, offset, disabled| {
            action(key, name, l).disabled(disabled || p.busy).on_press(
                move |s: &mut State, tx: &mut Tx| {
                    s.pages.music.offset = offset;
                    tx.scroll_to_instant("page-body", 0., 0.);
                },
            )
        };
        body = body
            .child(page(
                "music-prev",
                t.previous,
                p.offset.saturating_sub(PAGE),
                p.offset == 0,
            ))
            .child(page(
                "music-next",
                t.next,
                p.offset + PAGE,
                ids.len() <= PAGE,
            ));
    }
    body
}

fn file_row(p: &Picker, i: usize, l: Layout) -> El {
    let path = &p.files[i];
    let title = path.file_stem().unwrap_or_default().to_string_lossy();
    let format = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_uppercase();
    let parent = path
        .parent()
        .and_then(|dir| dir.file_name())
        .unwrap_or_default()
        .to_string_lossy();
    let detail = if parent.is_empty() || p.folder.is_some() {
        format
    } else {
        format!("{format} · {parent}")
    };
    let position = p.selected.iter().position(|&id| id == i);
    let marker = el()
        .size(
            if position.is_some_and(|n| n >= 99) {
                56.
            } else {
                32.
            },
            32.,
        )
        .radius(16.)
        .center();
    let marker = match position {
        Some(n) => {
            marker
                .fill(l.accent)
                .child(crate::label(&(n + 1).to_string(), 16., 650., l.background))
        }
        None => marker
            .fill(l.surface())
            .child(icon(&library::NOTE, 16.).color(l.secondary)),
    };
    l.media_row(&title, Some(&detail), marker)
        .key(format!("music-file-{i}"))
        .role("checkbox")
        .checked(position.is_some())
        .px(8.)
        .disabled(p.busy)
        .on_press(move |s: &mut State| s.pages.music.toggle(i))
}

pub(super) fn footer(s: &State, l: Layout, t: &Strings, width: f32) -> El {
    let p = &s.pages.music;
    let count = p.selected.len();
    let open = if width < 300. * l.scale {
        t.music_compact[2]
    } else {
        t.music_picker[2]
    };
    let title = format!("{open} · {count}");
    let mut footer = col().w_full().px(18.).py(12.).child(l.divider(0.));
    if let Some(error) = &p.error {
        let message = match error {
            music::OpenError::InvalidTrack(index) => {
                t.unreadable_track.replace("%1$d", &(index + 1).to_string())
            }
            music::OpenError::Failed => t.file_failed.to_owned(),
        };
        footer = footer.child(note(&message, l));
    }
    footer.child(
        action("open-selection", if p.busy { t.loading } else { &title }, l)
            .mt(8.)
            .disabled(count == 0 || p.busy)
            .on_press(State::open_selection),
    )
}

pub(crate) fn link(l: Layout, t: &Strings, sidebar: bool, active: Option<Route>) -> El {
    let mut links = vec![];
    if girabrani_library::local_track(0).is_some() {
        links.push((
            "local-tracks",
            t.local_tracks,
            &library::NOTE,
            Route::LocalTracks,
        ));
    }
    links.push(("open-music", t.open_music, &FOLDER, Route::OpenMusic));
    if sidebar {
        return links.into_iter().fold(
            col().w_full().gap(3.),
            |list, (key, title, symbol, route)| {
                list.child(
                    l.desktop_link(title, symbol, active == Some(route))
                        .key(key)
                        .on_press(move |s: &mut State, tx: &mut Tx| {
                            crate::desktop::show(s, route, tx)
                        }),
                )
            },
        );
    }
    let items = links
        .into_iter()
        .map(|(key, title, symbol, route)| {
            let item = row()
                .key(key)
                .role("button")
                .label(title)
                .focusable(true)
                .on_press(move |s: &mut State, tx: &mut Tx| s.show(route, tx));
            (symbol, title, item)
        })
        .collect();
    l.library_actions(items)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Style,
        tests::{album_runtime, tap},
    };

    #[test]
    fn local_picker_keeps_order_on_cancel_and_does_not_change_playback() {
        for (style, width) in [
            (Style::Liquid, 430.),
            (Style::Material, 1250.),
            (Style::Miuix, 430.),
        ] {
            let mut rt = album_runtime(width, 840., 1.);
            rt.update(move |s, _| {
                s.style = style;
                s.query = TextEdit::default();
                s.queue = vec![1, 0];
            });
            rt.frame(0.016);
            tap(&mut rt, "open-music");
            tap(&mut rt, "pick-music");
            assert!(rt.file_dialog_multiple());
            rt.resolve_file_dialog_files(Some(vec!["One.flac".into(), "Two.opus".into()]))
                .unwrap();
            rt.frame(0.016);
            assert_eq!(rt.state.pages.music.selected, [0, 1]);
            tap(&mut rt, "music-file-0");
            tap(&mut rt, "music-file-0");
            tap(&mut rt, "pick-folder");
            rt.resolve_file_dialog(None).unwrap();
            rt.frame(0.016);
            assert_eq!(rt.state.pages.music.selected, [1, 0]);
            tap(&mut rt, "page-back");
            assert_eq!(rt.state.queue, [1, 0]);
            assert_eq!(rt.state.selected, 1);
        }
    }

    #[test]
    fn filtered_files_keep_their_positions_across_pages_and_large_selections() {
        let mut p = Picker::default();
        p.replace(
            (0..125)
                .map(|i| PathBuf::from(format!("Album {i}/Track {i}.Flac")))
                .collect(),
        );
        assert_eq!(p.selected.len(), 125);
        p.query = TextEdit::new("ALBUM 124");
        assert_eq!(p.matches(), [124]);
        p.query = TextEdit::default();
        p.results.take();
        p.selected.clear();
        p.offset = PAGE;
        assert_eq!(p.matches()[0], PAGE);
        p.toggle(PAGE);
        p.offset = 0;
        p.query = TextEdit::new("TRACK 58");
        assert_eq!(p.matches(), [58]);
        p.toggle(58);
        for i in 0..10 {
            p.toggle(i);
        }
        assert_eq!(p.selected, [PAGE, 58, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
    }
}

//! A track's silent video is a reference to the original file. Only the
//! expanded player owns a decoder. It never replaces the audio or album art.
use super::{
    Color, Cx, El, Icon, Layout, Panel, ScrollSpec, State, Status, Strings, col, el, icon, row,
};
use crate::settings::{self, Snapshot};
use rune::{
    PlayerState, SurfaceFit, Tx,
    prefs::{FromPrefsValue, ToPrefsValue},
};
use std::{collections::BTreeMap, path::Path};

pub(crate) const AVAILABLE: bool = cfg!(any(target_os = "windows", target_os = "macos"));
pub(crate) const STORE: &str = "player-videos-v1";
const BLUR: [f32; 4] = [0., 4., 12., 28.];
const VIDEO: Icon = Icon {
    name: "background-video",
    view: 24.,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.9" stroke-linejoin="round" d="M5 4h14a2 2 0 012 2v12a2 2 0 01-2 2H5a2 2 0 01-2-2V6a2 2 0 012-2Z"/><path fill="currentColor" d="M10 8l6 4-6 4Z"/>"#,
};
const EXPAND: Icon = Icon {
    name: "watch-video",
    view: 24.,
    body: r#"<path fill="none" stroke="currentColor" stroke-linecap="round" stroke-width="2" d="M4 9V4h5m6 0h5v5m0 6v5h-5m-6 0H4v-5"/>"#,
};

#[derive(Default)]
pub(crate) struct Video {
    links: BTreeMap<String, String>,
    active: Option<Decoder>,
    // Some(true) means this button put the window into fullscreen.
    cinema: Option<bool>,
    pub(super) editing: bool,
    loading: bool,
    failed: bool,
    revision: u64,
}

struct Decoder {
    track: usize,
    revision: u64,
    player: rune::Player,
    ready: bool,
}

fn track_key(i: usize) -> Option<&'static str> {
    #[cfg(any(test, feature = "capture"))]
    if i == 1 && girabrani_library::local_count() == 0 {
        return Some("fixture-blue-hour");
    }
    girabrani_library::local_track(i)?.path.to_str()
}

fn offset(ms: u32, duration: Option<f64>) -> f64 {
    let seconds = f64::from(ms) / 1000.;
    duration
        .filter(|&d| d.is_finite() && d > 0.)
        .map_or(seconds, |d| seconds % d)
}

impl Video {
    pub(crate) fn load(&mut self, data: &Snapshot) {
        if let Some(entries) = data
            .get(STORE)
            .and_then(Vec::<(String, String)>::from_prefs_value)
        {
            self.links = entries
                .into_iter()
                .filter(|(song, path)| {
                    Path::new(song).is_absolute() && Path::new(path).is_absolute()
                })
                .collect();
        }
    }

    pub(crate) fn save(&self, data: &mut Snapshot) {
        if !self.links.is_empty() {
            let entries: Vec<_> = self
                .links
                .iter()
                .map(|(song, path)| (song.as_str(), path.as_str()))
                .collect();
            data.insert(STORE.into(), entries.to_prefs_value().unwrap());
        }
    }

    fn path(&self, index: usize) -> Option<&str> {
        self.links.get(track_key(index)?).map(String::as_str)
    }

    fn stop(&mut self, track: usize, revision: u64, tx: &mut Tx) {
        if self
            .active
            .as_ref()
            .is_some_and(|a| a.track == track && a.revision == revision)
        {
            if let Some(active) = self.active.take() {
                active.player.pause();
            }
            self.leave(tx);
        }
    }

    fn leave(&mut self, tx: &mut Tx) {
        if self.cinema.take() == Some(true) {
            tx.set_full_screen(false);
        }
    }

    pub(super) fn sync(&self, index: usize, status: Status, ms: u32) {
        let Some(active) = &self.active else { return };
        let player = &active.player;
        if active.track != index || !active.ready {
            return;
        }
        let target = offset(ms, player.duration());
        if (target - player.time()).abs() > 0.18 {
            player.seek(target);
        }
        if status == Status::Playing {
            player.play();
        } else {
            player.pause();
        }
    }

    pub(super) fn track_changed(&mut self) {
        self.editing = false;
        self.failed = false;
        self.loading = false;
        self.revision += 1;
    }

    pub(crate) fn watching(&self, index: usize) -> bool {
        self.cinema.is_some()
            && self
                .active
                .as_ref()
                .is_some_and(|a| a.track == index && a.ready)
    }
}

pub(crate) fn poll(s: &mut State, now: f64, tx: &mut Tx) -> bool {
    let Some(active) = &mut s.player.video.active else {
        return false;
    };
    if active.track != s.selected || !s.player.open {
        s.player.video.leave(tx);
        return false;
    }
    match active.player.state() {
        PlayerState::Loading => {
            tx.wake_at(now + 0.05);
            false
        }
        PlayerState::Failed(_) => {
            let changed = !s.player.video.failed;
            s.player.video.failed = true;
            s.player.video.leave(tx);
            changed
        }
        _ if !active.ready => {
            active.ready = true;
            s.player
                .video
                .sync(s.selected, s.status, s.player.elapsed());
            true
        }
        _ => false,
    }
}

fn enabled(s: &State, cx: &Cx<State>) -> bool {
    AVAILABLE
        && !s.settings.hide_video
        && !s.settings.reduce_motion
        && !cx.is_reduced_motion()
        && s.player.open
        && s.pages.current().is_none()
        && s.player.panel == Panel::Cover
}

pub(super) fn layer(s: &State, cx: &Cx<State>) -> Option<El> {
    if !enabled(s, cx) {
        return None;
    }
    let track = s.selected;
    let video = &s.player.video;
    let path = video.path(track)?.to_owned();
    let revision = video.revision;
    let plane = || {
        el().absolute(0., 0.)
            .w_full()
            .h_full()
            .inert()
            .transition(rune::Transition::none())
    };
    let mut node = plane()
        .key(format!("backdrop-{track}-{revision}"))
        .on_visible(move |s: &mut State, visible, tx| {
            let video = &mut s.player.video;
            if !visible {
                video.stop(track, revision, tx);
            } else if s.selected == track
                && video.revision == revision
                && s.player.open
                && !video
                    .active
                    .as_ref()
                    .is_some_and(|a| a.track == track && a.revision == revision)
            {
                let player = rune::Player::video_only(rune::MediaSource::File(path.clone().into()));
                player.set_muted(true);
                player.set_looping(true);
                player.preload();
                if s.status == Status::Playing {
                    player.play();
                }
                video.active = Some(Decoder {
                    track,
                    revision,
                    player,
                    ready: false,
                });
                video.failed = false;
                tx.wake_at(0.);
            }
        })
        .on_unmount(move |s: &mut State, tx| s.player.video.stop(track, revision, tx));
    if let Some(active) = &video.active
        && active.track == track
        && active.revision == revision
        && !matches!(active.player.state(), PlayerState::Failed(_))
    {
        if video.watching(track) {
            node = node
                .fill(Color::BLACK)
                .child(plane().video(&active.player, SurfaceFit::Fit));
        } else {
            let blur = if cx.blur_allowed() {
                BLUR[s.settings.video_blur]
            } else {
                0.
            };
            node = node
                .child(plane().video(&active.player, SurfaceFit::Fill).blur(blur))
                .child(plane().fill(Color::BLACK.alpha(if active.ready { 0.50 } else { 0. })));
        }
    }
    Some(node)
}

pub(super) fn header(mut bar: El, s: &State, l: Layout, t: &Strings, cx: &Cx<State>) -> El {
    if !AVAILABLE || s.player.panel != Panel::Cover || track_key(s.selected).is_none() {
        return bar;
    }
    let video = &s.player.video;
    let linked = video.path(s.selected).is_some();
    if !linked && girabrani_library::local_track(s.selected).is_none() {
        return bar;
    }
    let button = |key: &str, name: &str, symbol: &'static Icon, selected: bool| {
        el().key(key)
            .size(48., 48.)
            .center()
            .role("button")
            .focusable(true)
            .press_on_return()
            .label(name)
            .press_scale(0.94)
            .press_scale_snap_reduced_motion(true)
            .child(
                el().size(36., 36.)
                    .radius(18.)
                    .center()
                    .fill(if selected {
                        l.accent
                    } else {
                        l.primary.alpha(0.10)
                    })
                    .child(icon(symbol, 20.).color(if selected {
                        l.background
                    } else {
                        l.primary
                    })),
            )
    };
    if enabled(s, cx)
        && linked
        && video
            .active
            .as_ref()
            .is_some_and(|a| a.track == s.selected && a.ready)
        && !video.failed
    {
        let fullscreen = cx.is_full_screen();
        bar = bar.child(
            button("watch-video", t.watch_video, &EXPAND, false).on_press(
                move |s: &mut State, tx: &mut Tx| {
                    s.player.video.cinema = Some(!fullscreen);
                    if !fullscreen {
                        tx.set_full_screen(true);
                    }
                    tx.focus("show-player", false);
                },
            ),
        );
    }
    bar.child(
        button("player-video", t.background_video, &VIDEO, linked)
            .on_press(|s: &mut State| s.player.video.editing = true),
    )
}

#[cfg(any(test, feature = "capture"))]
pub(crate) fn preview(s: &mut State, path: &Path) {
    let track = s.selected;
    let key = track_key(track).expect("select a track for video capture");
    let ms = s.player.elapsed();
    let video = &mut s.player.video;
    video
        .links
        .insert(key.into(), path.to_string_lossy().into_owned());
    #[cfg(all(feature = "capture", not(test)))]
    if std::env::var("GIRABRANI_VIDEO_MODE").as_deref() == Ok("load") {
        return;
    }
    let player = rune::Player::video_only(rune::MediaSource::File(path.into()));
    player.set_muted(true);
    player.set_looping(true);
    player.seek(f64::from(ms) / 1000.);
    video.active = Some(Decoder {
        track,
        revision: video.revision,
        player,
        ready: true,
    });
    #[cfg(all(feature = "capture", not(test)))]
    match std::env::var("GIRABRANI_VIDEO_MODE").as_deref() {
        Ok("cinema") => video.cinema = Some(false),
        Ok("editor") => video.editing = true,
        Ok("blur") => s.settings.video_blur = 2,
        _ => {}
    }
}

pub(super) fn cinema(root: El, t: &Strings) -> El {
    let close = |s: &mut State, tx: &mut Tx| {
        s.player.video.leave(tx);
        tx.focus("watch-video", true);
    };
    root.child(
        el().absolute(0., 0.)
            .w_full()
            .h_full()
            .key("show-player")
            .role("button")
            .focusable(true)
            .press_on_return()
            .label(t.show_player)
            .on_press(close),
    )
    .modal_tx(false, close)
    .on_back_gesture(move |s: &mut State, event, tx| {
        if event == rune::BackGestureEvent::Committed {
            close(s, tx);
        }
        true
    })
}

fn choose(s: &mut State, tx: &mut Tx, title: &'static str) {
    let Some((handle, song)) = s.handle.clone().zip(track_key(s.selected)) else {
        s.player.video.failed = true;
        return;
    };
    let video = &mut s.player.video;
    let revision = video.revision;
    video.loading = true;
    video.failed = false;
    let options = rune::FileDialogOptions {
        title: title.into(),
        ..Default::default()
    }
    .filter("Video", &["mp4", "mov", "m4v"]);
    tx.pick_file(options, move |s: &mut State, result, _| {
        if s.player.video.revision != revision {
            return;
        }
        let Ok(Some(file)) = result else {
            s.player.video.loading = false;
            s.player.video.failed = result.is_err();
            return;
        };
        std::thread::spawn(move || {
            let path = file
                .path()
                .filter(|path| path.is_absolute())
                .filter(|path| {
                    rune::probe_media(rune::MediaSource::File(path.to_path_buf()))
                        .is_ok_and(|info| info.natural_size.is_some())
                })
                .and_then(|path| path.to_str())
                .map(str::to_owned);
            handle.update(move |s, _| {
                let video = &mut s.player.video;
                if video.revision != revision {
                    return;
                }
                video.loading = false;
                if let Some(path) = path {
                    video.links.insert(song.into(), path);
                    video.revision += 1;
                    video.editing = false;
                    s.settings.hide_video = false;
                    s.save_settings();
                } else {
                    video.failed = true;
                }
            });
        });
    });
}

pub(super) fn editor(s: &State, cx: &Cx<State>, l: Layout, t: &Strings) -> El {
    let video = &s.player.video;
    let close = |s: &mut State| s.player.video.editing = false;
    let pick = t.pick_clip;
    let caption = |text: &str| {
        l.preference_label(text, 14., 480., l.secondary)
            .w_full()
            .px(14.)
            .wrap_anywhere()
    };
    let [top, right, bottom, left] = crate::safe_area(cx);
    let height = (cx.window_height() - top - bottom - 40.).max(96.);
    let mut options = col()
        .w_full()
        .gap(6.)
        .max_h(height - 20.)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(
            row()
                .w_full()
                .center_y()
                .pl(14.)
                .child(
                    l.preference_label(t.background_video, 20., 680., l.primary)
                        .grow(1.)
                        .min_w(0.),
                )
                .child(
                    l.action(el().key("video-close"), &settings::CLOSE)
                        .focusable(true)
                        .press_on_return()
                        .role("button")
                        .label(t.close)
                        .on_press(close),
                ),
        )
        .child(caption(&s.catalog.tracks()[s.selected].title))
        .child(caption(t.video_hint));
    if video.failed {
        options = options.child(caption(t.clip_error));
    }
    options = options.child(
        settings::entry(
            "pick-player-video",
            if video.loading { t.loading } else { pick },
            l,
        )
        .fill(l.accent.alpha(0.16))
        .disabled(video.loading)
        .press_on_return()
        .on_press(move |s: &mut State, tx: &mut Tx| choose(s, tx, pick)),
    );
    if let Some(path) = video.path(s.selected) {
        let filename = Path::new(path)
            .file_name()
            .unwrap_or_default()
            .to_string_lossy();
        options = options
            .child(caption(&filename))
            .child(
                settings::toggle(
                    "enable-player-video",
                    t.background_video,
                    !s.settings.hide_video,
                    l,
                    |p| p.hide_video ^= true,
                )
                .press_on_return(),
            )
            .child(caption(t.video_blur));
        for (i, label) in t.blur_levels.iter().enumerate() {
            let selected = s.settings.video_blur == i;
            options = options.child(
                settings::entry(&format!("backdrop-blur-{i}"), label, l)
                    .press_on_return()
                    .role("radio")
                    .checked(selected)
                    .child(l.radio(selected))
                    .on_press(move |s: &mut State| {
                        s.settings.video_blur = i;
                        s.save_settings();
                    }),
            );
        }
        options = options.child(
            settings::entry("unlink-video", t.unlink_video, l)
                .press_on_return()
                .on_press(|s: &mut State| {
                    if let Some(song) = track_key(s.selected) {
                        s.player.video.links.remove(song);
                        s.player.video.track_changed();
                        s.save_settings();
                    }
                }),
        );
    }
    l.choice_dialog(
        options,
        (cx.window_width() - left - right).min(460.),
        height,
        cx.is_reduced_motion() || s.settings.reduce_motion,
    )
    .pt(top)
    .pb(bottom)
    .key("video-editor")
    .modal(false, close)
    .focus_return("player-video")
    .on_background_press(close)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{album_runtime, tap};
    use rune::{Key, KeyEvent, Mods, TouchPhase};

    #[test]
    fn video_offsets_wrap_the_clip_without_changing_the_song_clock() {
        assert_eq!(offset(193_250, Some(64.)), 1.25);
        assert_eq!(offset(12_500, Some(0.)), 12.5);
        assert_eq!(offset(6_750, None), 6.75);
    }

    #[test]
    fn video_references_round_trip_without_opening_a_decoder() {
        let path = std::env::temp_dir();
        let mut video = Video::default();
        video.links.insert(
            path.join("track.flac").to_string_lossy().into_owned(),
            path.join("clip.mp4").to_string_lossy().into_owned(),
        );
        let mut data = Snapshot::new();
        video.save(&mut data);
        let mut restored = Video::default();
        restored.load(&data);
        assert_eq!(restored.links, video.links);
        assert!(restored.active.is_none());
    }

    #[test]
    fn video_only_view_returns_via_touch_or_escape_and_respects_reduced_motion() {
        if !AVAILABLE {
            return;
        }
        let mut rt = album_runtime(1360., 860., 1.);
        rt.set_system_reduced_motion(false);
        rt.update(|s, tx| {
            tx.instant();
            s.sync_playback(1, Status::Paused, 8_500);
            s.player.open = true;
            preview(s, Path::new("example.mp4"));
        });
        rt.frame(0.016);
        rt.frame(0.5);
        let key = |rt: &mut rune::Runtime<State>, key| {
            rt.key(KeyEvent {
                key,
                mods: Mods::default(),
            });
            rt.frame(0.016);
            rt.frame(0.016);
        };
        let player = &rt.state.player.video.active.as_ref().unwrap().player;
        assert!(player.is_video_only() && player.looping() && player.muted());
        assert!(rt.find("watch-video").is_some());
        let focus = |rt: &rune::Runtime<State>| {
            rt.elements()
                .into_iter()
                .find(|e| e.focused)
                .and_then(|e| e.key)
        };
        for _ in 0..5 {
            if focus(&rt).as_deref() == Some("watch-video") {
                break;
            }
            key(&mut rt, Key::Tab);
        }
        assert_eq!(focus(&rt).as_deref(), Some("watch-video"));
        key(&mut rt, Key::Enter);
        assert!(rt.find("show-player").is_some());
        assert!(rt.find("player-art").is_none());
        key(&mut rt, Key::Escape);
        assert!(rt.state.player.open && rt.find("watch-video").is_some());
        tap(&mut rt, "watch-video");
        let (x, y) = rt.find("show-player").unwrap();
        rt.touch(1, TouchPhase::Started, x, y, 0.);
        rt.touch(1, TouchPhase::Ended, x, y, 0.1);
        rt.frame(0.016);
        assert!(rt.find("player-art").is_some());
        tap(&mut rt, "player-video");
        rt.frame(0.3);
        tap(&mut rt, "backdrop-blur-3");
        assert_eq!(rt.state.settings.video_blur, 3);
        tap(&mut rt, "backdrop-blur-0");
        assert_eq!(rt.state.settings.video_blur, 0);
        key(&mut rt, Key::Escape);
        assert!(!rt.state.player.video.editing && rt.state.player.open);
        rt.set_system_reduced_motion(true);
        rt.frame(0.016);
        rt.frame(0.016);
        assert!(rt.find("watch-video").is_none());
        assert!(rt.state.player.video.active.is_none());
        assert_eq!((rt.state.selected, rt.state.player.elapsed()), (1, 8500));
    }
}

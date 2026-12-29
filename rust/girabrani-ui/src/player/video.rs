//! A track's silent video is a reference to the original file. Only the
//! expanded player owns a decoder. It never replaces the audio or album art.
use super::{
    Color, Cx, El, Icon, Layout, Panel, ScrollSpec, State, Status, Strings, col, el, icon, row,
};
use crate::knob::Press;
use crate::settings::{self, Snapshot, VIDEO_MODES, VideoMode};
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
pub(super) const EXPAND: Icon = Icon {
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

impl State {
    pub(crate) fn set_video_mode(&mut self, mode: VideoMode) {
        self.settings.video_mode = mode;
        self.sync_video();
    }

    pub(super) fn sync_video(&self) {
        let Some(active) = &self.player.video.active else {
            return;
        };
        if active.track != self.selected || !active.ready {
            return;
        }
        let player = &active.player;
        let synced = self.settings.video_mode == VideoMode::Synced;
        let rate = if synced {
            1. + f32::from(self.player.tempo_delta) / 100.
        } else {
            1.
        };
        if player.rate() != rate {
            player.set_rate(rate);
        }
        if synced {
            let target = offset(self.player.elapsed(), player.duration());
            if (target - player.time()).abs() > 0.18 {
                player.seek(target);
            }
        } else if self.status == Status::Buffering {
            // Seeking the song briefly reports Buffering. Leave this clock alone.
            return;
        }
        let playing = self.status == Status::Playing;
        if playing != player.is_playing() {
            if playing {
                player.play()
            } else {
                player.pause()
            }
        }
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
            s.sync_video();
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
        && !crate::desktop::hides_player(s, cx)
        && s.player.panel == Panel::Cover
}

pub(super) fn layer(s: &State, cx: &Cx<State>, progress: f32) -> Option<El> {
    // Keep an existing decoder through the return animation, but never start
    // one for an uncommitted drag from the mini-player.
    if !enabled(s, cx) || (!s.player.open && s.player.video.active.is_none()) {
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
        let watching = video.watching(track);
        let blur = if !watching && cx.blur_allowed() {
            BLUR[s.settings.video_blur]
        } else {
            0.
        };
        // Keep the frame centred. Ease the wallpaper crop back to the
        // complete picture without starting a second video surface.
        let (fit, zoom) = framing(
            active.player.natural_size(),
            cx.window_width(),
            cx.window_height(),
            watching,
        );
        let reveal = rune::Curve::tween(0.28, rune::Easing::EASE_OUT);
        // The sheet shrinks vertically under the pointer. Clip a window-sized
        // picture instead of fitting the video into an increasingly thin strip.
        let frame = plane()
            .key("video-frame")
            .size(cx.window_width(), cx.window_height())
            .opacity(super::motion::reveal(progress, 0.38, 0.93))
            .opacity_motion(rune::Spring::NONE)
            .fill(Color::BLACK)
            .child(
                plane()
                    .video(&active.player, fit)
                    .scale(zoom)
                    .scale_motion(reveal)
                    .blur(blur),
            )
            .child(
                plane()
                    .fill(Color::BLACK)
                    .opacity(if active.ready && !watching { 0.50 } else { 0. })
                    .opacity_motion(reveal),
            );
        node = node.clip_rounded(0.).child(frame);
    }
    Some(node)
}

fn framing(size: Option<(u32, u32)>, w: f32, h: f32, watching: bool) -> (SurfaceFit, f32) {
    if watching {
        return (SurfaceFit::Fit, 1.);
    }
    if let Some((x, y)) = size
        && x > 0
        && y > 0
        && w > 0.
        && h > 0.
    {
        let ratio = (x as f32 * h) / (y as f32 * w);
        let zoom = ratio.max(ratio.recip());
        // Let the renderer crop at source for extreme aspect ratios.
        if zoom <= 2. {
            return (SurfaceFit::Fit, zoom);
        }
    }
    (SurfaceFit::Fill, 1.)
}

pub(super) fn foreground(element: El, header: bool) -> El {
    let motion = if header {
        rune::Transition::offset(0., -12.).combined(rune::Transition::opacity())
    } else {
        rune::Transition::scale(0.965).combined(rune::Transition::offset(0., 18.))
    };
    element.transition(motion).transition_motion(
        rune::Curve::tween(0.23, rune::Easing::EASE_OUT),
        rune::Curve::tween(0.15, rune::Easing::EASE_OUT),
    )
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
    let button =
        |key: &str, name: &str, symbol: &'static Icon, selected: bool, text: Option<&str>| {
            let ink = if selected { l.background } else { l.primary };
            // Text and the selected state need a fill of their own.
            if l.glass && !selected && text.is_none() {
                let button = el().key(key).role("button").focusable(true).label(name);
                return l.player_header_action(button, symbol).press_on_return();
            }
            let face = row()
                .h(36.)
                .radius(18.)
                .center()
                .fill(if selected {
                    l.accent
                } else {
                    l.primary.alpha(0.10)
                })
                .child(icon(symbol, 20.).color(ink));
            let face = if let Some(text) = text {
                face.px(14.)
                    .gap(8.)
                    .child(crate::label(text, 14. * l.scale, 600., ink))
            } else {
                face.w(36.)
            };
            el().key(key)
                .h(48.)
                .px(6.)
                .center()
                .role("button")
                .focusable(true)
                .press_on_return()
                .label(name)
                .hover_fill(l.primary.alpha(0.08))
                .radius(24.)
                .pressed(l, 0.94)
                .press_scale_snap_reduced_motion(true)
                .child(face)
        };
    if s.player.open
        && enabled(s, cx)
        && linked
        && video
            .active
            .as_ref()
            .is_some_and(|a| a.track == s.selected && a.ready)
        && !video.failed
    {
        let fullscreen = cx.is_full_screen();
        bar = bar.child(
            button(
                "watch-video",
                t.watch_video,
                &EXPAND,
                false,
                (l.scale <= 1.5 && cx.window_width() >= 540. + 200. * l.scale)
                    .then_some(t.full_screen),
            )
            .on_press(move |s: &mut State, tx: &mut Tx| {
                tx.animated();
                s.player.video.cinema = Some(!fullscreen);
                if !fullscreen {
                    tx.set_full_screen(true);
                }
                tx.focus("show-player", false);
            }),
        );
    }
    bar.child(
        button("player-video", t.background_video, &VIDEO, linked, None)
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
        tx.animated();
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

fn choices(
    l: Layout,
    width: f32,
    key: &str,
    labels: &[&str],
    selected: usize,
    select: fn(&mut State, usize),
) -> El {
    let columns = if labels.len() == 4 && width >= 390. * l.scale {
        4
    } else if width >= 238. * l.scale {
        2
    } else {
        1
    };
    let radius = l.tokens().group_radius.min(16.);
    let mut group = col()
        .w_full()
        .gap(4.)
        .radius(radius)
        .padding(4.)
        .fill(l.primary.alpha(0.06));
    for (r, chunk) in labels.chunks(columns).enumerate() {
        let mut line = row().w_full().gap(4.);
        for (c, label) in chunk.iter().enumerate() {
            let i = r * columns + c;
            let checked = i == selected;
            line = line.child(
                el().key(format!("{key}-{i}"))
                    .w(0.)
                    .min_w(0.)
                    .grow(1.)
                    .min_h(44.)
                    .px(4.)
                    .py(6.)
                    .center()
                    .radius(radius - 4.)
                    .role("radio")
                    .label(*label)
                    .checked(checked)
                    .focusable(true)
                    .press_on_return()
                    .fill(l.accent.alpha(if checked { 0.19 } else { 0. }))
                    .hover_fill(l.accent.alpha(0.12))
                    .press_fill(l.accent.alpha(0.24))
                    .child(
                        l.preference_label(
                            label,
                            14.,
                            610.,
                            if checked {
                                l.accent.mix(l.primary, 0.30)
                            } else {
                                l.primary
                            },
                        )
                        .w_full()
                        .align(rune::Align::Center),
                    )
                    .on_press(move |s: &mut State| {
                        select(s, i);
                        s.save_settings();
                    }),
            );
        }
        group = group.child(line);
    }
    group
}

pub(crate) fn pick_button(key: &str, label: &str, l: Layout) -> El {
    let ink = l.on_accent();
    row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .press_on_return()
        .w_full()
        .min_h(52.)
        .py(10.)
        .center()
        .gap(8.)
        .radius(l.tokens().group_radius.min(26.))
        .fill(l.accent)
        .hover_fill(ink.alpha(0.08))
        .press_fill(ink.alpha(0.14))
        .child(icon(&VIDEO, 22.).color(ink))
        .child(l.preference_label(label, 17., 650., ink))
}

pub(super) fn editor(s: &State, cx: &Cx<State>, l: Layout, t: &Strings) -> El {
    let cover = s.cover_id(s.selected);
    let l = if l.style == crate::Style::Liquid {
        l.song_sheet(cover)
    } else {
        l
    };
    let video = &s.player.video;
    let close = |s: &mut State, tx: &mut Tx| {
        s.player.video.editing = false;
        tx.focus("player-video", true);
    };
    let path = video.path(s.selected);
    let reduced = cx.is_reduced_motion() || s.settings.reduce_motion;
    let caption = |text: &str| l.preference_label(text, 14., 480., l.secondary).w_full();
    let [top, right, bottom, left] = crate::safe_area(cx);
    let height = (cx.window_height() - top - bottom - 40.).max(96.);
    let width = (cx.window_width() - left - right).min(492.);
    // Each side has a 16 px margin, 10 px dialog inset and 10 px content inset.
    let inner = width - 72.;
    let title = &s.catalog.tracks()[s.selected].title;
    let credit = format!("{title} · {}", s.catalog.artist(s.selected));
    let header = row()
        .w_full()
        .center_y()
        .gap(12.)
        .child(
            el().key("video-cover")
                .size(56., 56.)
                .radius(12.)
                .pixels(crate::art::sleeve(cover)),
        )
        .child(
            col()
                .min_w(0.)
                .grow(1.)
                .gap(4.)
                .child(l.preference_label(t.background_video, 20., 680., l.primary))
                .child(caption(&credit).truncate()),
        )
        .child(
            l.action(el().key("video-close"), &settings::CLOSE)
                .focusable(true)
                .press_on_return()
                .role("button")
                .label(t.close)
                .on_press(close),
        );
    let pick = t.pick_clip;
    let label = if video.loading { t.loading } else { pick };
    let choose_video = pick_button("pick-player-video", label, l)
        .disabled(video.loading)
        .on_press(move |s: &mut State, tx: &mut Tx| choose(s, tx, pick));
    let compact = path.is_some() && height < 560.;
    let mut options = col()
        .key("video-options")
        .w_full()
        .padding(10.)
        .gap(if compact { 8. } else { 16. })
        .max_h(height - 20.)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(header);
    let mut source = col().w_full().gap(8.).child(choose_video);
    if let Some(path) = path {
        let filename = Path::new(path)
            .file_name()
            .unwrap_or_default()
            .to_string_lossy();
        source = source.child(caption(&filename).align(rune::Align::Center));
    } else {
        source = source.child(caption(t.video_hint).align(rune::Align::Center));
    }
    if reduced {
        source = source.child(caption(t.still_video_hint).align(rune::Align::Center));
    }
    if video.failed {
        source = source.child(caption(t.clip_error).align(rune::Align::Center));
    }
    options = options.child(source);
    if path.is_some() {
        let group = |title: &str| {
            col()
                .w_full()
                .gap(8.)
                .child(l.preference_label(title, 15., 620., l.primary))
        };
        options = options
            .child(
                settings::toggle(
                    "enable-player-video",
                    t.background_video,
                    !s.settings.hide_video,
                    l,
                    |p| p.hide_video ^= true,
                )
                .padding(0.)
                .min_h(44.)
                .press_on_return(),
            )
            .child(
                group(t.video_mode)
                    .child(choices(
                        l,
                        inner,
                        "backdrop-mode",
                        &t.video_modes,
                        s.settings.video_mode as usize,
                        |s, i| s.set_video_mode(VIDEO_MODES[i]),
                    ))
                    .child(caption(t.video_mode_hints[s.settings.video_mode as usize])),
            )
            .child(group(t.video_blur).child(choices(
                l,
                inner,
                "backdrop-blur",
                &t.blur_levels,
                s.settings.video_blur,
                |s, i| s.settings.video_blur = i,
            )));
        options = options.child(
            settings::button("unlink-video", t.unlink_video, l, rune::Align::Center)
                .min_h(44.)
                .fill(l.primary.alpha(0.06))
                .hover_fill(l.primary.alpha(0.08))
                .press_on_return()
                .on_press(|s: &mut State, tx: &mut Tx| {
                    if let Some(song) = track_key(s.selected) {
                        s.player.video.links.remove(song);
                        s.player.video.track_changed();
                        tx.focus("player-video", true);
                        s.save_settings();
                    }
                }),
        );
    }
    l.choice_dialog(options, width, height, reduced)
        .pt(top)
        .pb(bottom)
        .key("video-editor")
        .modal_tx(false, close)
        .focus_return("player-video")
        .on_background_press(close)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{album_runtime, tap};
    use rune::{Key, KeyEvent, Mods, TouchPhase};

    #[test]
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    fn escape_returns_focus_to_video_after_opening_with_the_mouse() {
        let mut rt = album_runtime(1360., 820., 1.);
        rt.update(|s, tx| {
            tx.instant();
            s.sync_playback(1, Status::Paused, 8500);
            s.player.open = true;
            s.settings.hide_video = true;
            s.player
                .video
                .links
                .insert(track_key(1).unwrap().into(), "loop.mp4".into());
        });
        rt.frame(0.016);
        rt.frame(0.5);
        tap(&mut rt, "player-video");
        rt.frame(0.016);
        assert!(rt.state.player.video.editing);
        rt.key(KeyEvent {
            key: Key::Escape,
            mods: Mods::default(),
        });
        rt.frame(0.016);
        rt.frame(0.016);
        assert!(!rt.state.player.video.editing && rt.state.player.open);
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.focused && e.key.as_deref() == Some("player-video"))
        );
    }

    #[test]
    fn video_editor_fits_short_and_narrow_windows_and_keeps_actions_reachable() {
        for (width, height) in [(960., 540.), (390., 844.), (320., 700.)] {
            let mut rt = album_runtime(width, height, 1.);
            rt.set_system_reduced_motion(false);
            rt.update(|s, tx| {
                tx.instant();
                s.sync_playback(1, Status::Paused, 8500);
                s.player.open = true;
                s.settings.hide_video = true;
                let video = &mut s.player.video;
                video.editing = true;
                video
                    .links
                    .insert(track_key(1).unwrap().into(), "loop.mp4".into());
            });
            rt.frame(0.016);
            rt.frame(0.5);
            let [x, y, w, h] = rt.presented("choice-panel").unwrap().0;
            assert!(x >= 0. && y >= 0. && x + w <= width && y + h <= height);
            for key in [
                "video-close",
                "pick-player-video",
                "backdrop-blur-3",
                "unlink-video",
            ] {
                let [left, top, width, height] = rt.presented(key).unwrap().0;
                assert!(left >= x && left + width <= x + w, "{key}");
                assert!(top >= y && top + height <= y + h, "{key}");
            }
            tap(&mut rt, "backdrop-mode-1");
            assert_eq!(rt.state.settings.video_mode, VideoMode::Independent);
            tap(&mut rt, "backdrop-blur-3");
            assert_eq!(rt.state.settings.video_blur, 3);
            tap(&mut rt, "unlink-video");
            assert!(rt.state.player.video.path(1).is_none());
            assert!(!rt.state.player.video.editing);
            rt.frame(0.5);
            rt.update(|s, _| s.player.video.editing = true);
            rt.frame(0.016);
            rt.frame(0.5);
            tap(&mut rt, "video-close");
            assert!(!rt.state.player.video.editing && rt.state.player.open);
        }
    }

    #[test]
    fn cinema_uncrops_the_background_without_stretching_the_picture() {
        let size = Some((1920, 1080));
        assert_eq!(
            framing(size, 1440., 1080., false),
            (SurfaceFit::Fit, 4. / 3.)
        );
        assert_eq!(framing(size, 1920., 1080., false), (SurfaceFit::Fit, 1.));
        assert_eq!(framing(size, 1440., 1080., true), (SurfaceFit::Fit, 1.));
        assert_eq!(framing(size, 390., 844., false), (SurfaceFit::Fill, 1.));
        assert_eq!(framing(None, 0., 0., true), (SurfaceFit::Fit, 1.));
    }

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
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    fn independent_video_keeps_its_clock_while_seeking_and_still_pauses() {
        let mut rt = album_runtime(1080., 720., 1.);
        rt.update(|s, _| {
            s.sync_playback(1, Status::Paused, 8_500);
            preview(s, Path::new("example.mp4"));
            s.set_video_mode(VideoMode::Independent);
            let player = s.player.video.active.as_ref().unwrap().player.clone();
            s.sync_playback(1, Status::Playing, 8_500);
            assert!(player.is_playing());
            s.sync_playback(1, Status::Buffering, 14_000);
            assert!(player.is_playing());
            s.sync_playback(1, Status::Playing, 14_000);
            s.sync_playback(1, Status::Paused, 14_100);
            assert!(!player.is_playing());
            assert_eq!(player.time(), 8.5);
            s.settings.tempo_delta = 10;
            s.update_tempo();
            assert_eq!(player.rate(), 1.);
            s.set_video_mode(VideoMode::Synced);
            assert_eq!(player.time(), 14.1);
            assert_eq!(player.rate(), 1.1);
            s.set_video_mode(VideoMode::Independent);
            assert_eq!(player.rate(), 1.);
        });
    }

    #[test]
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    fn desktop_audio_tools_keep_the_same_background_video() {
        let mut rt = album_runtime(1360., 820., 1.);
        rt.set_system_reduced_motion(false);
        rt.update(|s, tx| {
            tx.instant();
            s.sync_playback(1, Status::Paused, 8_500);
            s.player.open = true;
            preview(s, Path::new("tests/fixtures/blank.mp4"));
        });
        rt.frame(0.016);
        rt.frame(0.5);
        for key in ["player-eq", "player-actions"] {
            tap(&mut rt, key);
            rt.frame(0.25);
            assert!(rt.find("desktop-tool").is_some());
            assert!(rt.presented("video-frame").is_some());
            assert!(rt.state.player.video.active.as_ref().unwrap().ready);
            tap(&mut rt, "page-back");
            rt.frame(0.25);
            assert!(rt.state.player.open && rt.state.pages.current().is_none());
            assert_eq!(rt.state.player.elapsed(), 8500);
        }
    }

    #[test]
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    fn dragging_the_video_down_crops_the_frame_then_fades_into_the_dock() {
        let mut rt = album_runtime(1360., 820., 1.);
        rt.set_system_reduced_motion(false);
        rt.update(|s, tx| {
            tx.instant();
            s.sync_playback(1, Status::Paused, 8_500);
            s.player.open = true;
            preview(s, Path::new("tests/fixtures/blank.mp4"));
        });
        rt.frame(0.016);
        rt.frame(0.4);
        let (x, y) = rt.find("collapse").unwrap();
        rt.touch(1, TouchPhase::Started, x, y, 0.);
        for (step, distance) in [24., 224., 530., 190., 0.].into_iter().enumerate() {
            rt.touch(
                1,
                TouchPhase::Moved,
                x,
                y + distance,
                (step + 1) as f64 * 0.2,
            );
            rt.frame(0.016);
            assert!(rt.state.player.video.active.is_some());
            let frame = rt.presented("video-frame");
            if distance > 500. {
                // Fully transparent layers can be culled by the renderer.
                assert!(frame.is_none_or(|(_, alpha)| alpha < 0.01));
                continue;
            }
            let ([_, _, w, h], alpha) = frame.unwrap_or_else(|| panic!("no frame at {distance}"));
            assert_eq!((w, h), (1360., 820.));
            if distance == 0. {
                assert!(alpha > 0.99);
            }
        }
        rt.touch(1, TouchPhase::Ended, x, y, 1.1);
        rt.frame(0.016);
        assert!(rt.state.player.open);
        assert_eq!(rt.state.player.elapsed(), 8500);
    }

    #[test]
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    fn fullscreen_survives_the_native_titlebar_and_viewport_change() {
        let mut rt = album_runtime(1360., 860., 1.);
        rt.headless_chrome(rune::Chrome::DEFAULT, Some(crate::desktop::TITLEBAR), false);
        rt.set_system_reduced_motion(false);
        rt.update(|s, tx| {
            tx.instant();
            s.sync_playback(1, Status::Paused, 8_500);
            s.player.open = true;
            preview(s, Path::new("example.mp4"));
        });
        rt.frame(0.016);
        rt.frame(0.5);
        assert!(rt.find("window-titlebar").is_some());
        tap(&mut rt, "watch-video");
        assert!(rt.take_full_screen_request().is_some());
        assert!(rt.find("show-player").is_some());
        // The native host confirms the request on the next resize event.
        rt.set_full_screen(true);
        rt.set_viewport((1920., 1080.), 1.);
        for _ in 0..5 {
            rt.frame(0.016);
        }
        assert!(rt.find("window-titlebar").is_none());
        // A system resize must not cut off the exit of the player controls.
        let (_, opacity) = rt.presented("player-body").expect("still fading out");
        assert!(opacity > 0. && opacity < 1., "body opacity {opacity}");
        rt.frame(0.25);
        assert!(rt.presented("player-body").is_none());
        assert!(rt.take_full_screen_request().is_none());
        assert!(
            rt.state.player.video.watching(1),
            "the decoder disappeared when the titlebar went away"
        );
        assert!(rt.find("player-art").is_none());
        tap(&mut rt, "show-player");
        assert!(rt.take_full_screen_request().is_some());
        rt.set_full_screen(false);
        rt.set_viewport((1360., 860.), 1.);
        rt.frame(0.016);
        assert!(rt.find("window-titlebar").is_some());
        let (x, y) = rt.find("watch-video").unwrap();
        assert!(x < 1360. && y >= 40., "button at ({x}, {y}) after resize");
        let ([_, _, width, _], _) = rt.presented("player-body").unwrap();
        assert!(width <= 1360., "body still {width}px wide after resize");
        tap(&mut rt, "watch-video");
        assert!(rt.take_full_screen_request().is_some());
        assert!(rt.state.player.video.watching(1));
        assert_eq!(rt.state.player.elapsed(), 8500);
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
        tap(&mut rt, "backdrop-mode-1");
        assert_eq!(rt.state.settings.video_mode, VideoMode::Independent);
        rt.update(|s, _| s.sync_playback(1, Status::Paused, 13_500));
        assert_eq!(
            rt.state.player.video.active.as_ref().unwrap().player.time(),
            8.5
        );
        tap(&mut rt, "backdrop-mode-0");
        assert_eq!(
            rt.state.player.video.active.as_ref().unwrap().player.time(),
            13.5
        );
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
        assert_eq!((rt.state.selected, rt.state.player.elapsed()), (1, 13_500));
    }
}

use super::navigation::DockLayout;
use super::settings::{LyricView, PlayerView};
use super::{Layout, State, art, label, strings::Strings};
use crate::knob::Press;
use crate::queue::picker;
use girabrani_core::Step;
use girabrani_platform::Status;
use rune::{BackGestureEvent, Color, Cx, El, Icon, Phase, ScrollSpec, col, el, icon, row};
use std::time::{Duration, Instant};

mod actions;
mod landscape;
pub(crate) use actions::upcoming;
pub(super) use actions::{QUEUE, playback_modes, utilities};
#[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
pub(crate) use landscape::setup_turntable;
pub(crate) mod fluid;
pub(super) mod motion;
pub(crate) mod video;
mod visuals;
#[cfg(youtube_player)]
pub(crate) mod youtube;
pub(super) use visuals::{blank_record, preview_record, stage_record};

const ART_GAP: f32 = 16.0;
// The 40 dp rating capsule is inset another 4 dp inside the header.
const RECORD_GAP: f32 = 8.;

// Favorites are independent of the five-star rating.
pub(super) const HEART: Icon = Icon {
    name: "favorite-outline",
    view: 24.,
    body: r#"<path d="M12 20.7C10 19 2 14 2 8.3A5.2 5.2 0 0 1 12 6.4A5.2 5.2 0 0 1 22 8.3C22 14 14 19 12 20.7Z" stroke="currentColor" stroke-width="2" stroke-linejoin="round" fill="none"/>"#,
};
pub(super) const HEART_FILLED: Icon = Icon {
    name: "favorite-filled",
    view: 24.,
    body: r#"<path d="M12 21.3C10 19.6 1.6 14.3 1.6 8.3A5.5 5.5 0 0 1 12 5.8A5.5 5.5 0 0 1 22.4 8.3C22.4 14.3 14 19.6 12 21.3Z" fill="currentColor"/>"#,
};

// The two variants share the rounded polygon from AppIcons.star().
macro_rules! star_path {
    () => { "M11.46 4.18Q12.00 3.00 12.54 4.18L14.38 8.17Q14.70 8.88 15.47 8.97L19.84 9.48Q21.13 9.63 20.18 10.51L16.95 13.49Q16.37 14.02 16.53 14.78L17.39 19.10Q17.64 20.37 16.51 19.73L12.68 17.58Q12.00 17.20 11.32 17.58L7.49 19.73Q6.36 20.37 6.61 19.10L7.47 14.78Q7.63 14.02 7.05 13.49L3.82 10.51Q2.87 9.63 4.16 9.48L8.53 8.97Q9.30 8.88 9.62 8.17Z" };
}

pub(super) const STAR: Icon = Icon {
    name: "song-star",
    view: 24.0,
    body: concat!(
        r#"<path fill="none" stroke="currentColor" stroke-width="2.2" d=""#,
        star_path!(),
        r#""/>"#
    ),
};
pub(super) const SAVED: Icon = Icon {
    name: "song-star-filled",
    view: 24.0,
    body: concat!(r#"<path fill="currentColor" d=""#, star_path!(), r#""/>"#),
};
pub(super) const LIST: Icon = Icon {
    name: "song-list",
    view: 24.0,
    body: r#"<path fill="currentColor" d="M3 5h3v3H3zm0 6h3v3H3zm0 6h3v3H3zM9 5h12v2H9zm0 6h12v2H9zm0 6h12v2H9z"/>"#,
};
pub(super) const LYRICS: Icon = Icon {
    name: "song-lyrics",
    view: 24.0,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round" stroke-linecap="round" d="M5 4h14q2 0 2 2v10q0 2-2 2h-9l-5 3v-3q-2 0-2-2V6q0-2 2-2M7 9h10M7 13h7"/>"#,
};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Panel {
    #[default]
    Cover,
    Queue,
    Lyrics,
}

#[derive(Default)]
pub(super) struct Player {
    #[cfg(youtube_player)]
    pub(crate) youtube: Option<youtube::Session>,
    #[cfg(target_os = "ios")]
    route_picker: std::cell::OnceCell<Option<rune::NativeView>>,
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    pub glass: std::cell::OnceCell<Option<rune::NativeView>>,
    pub has_session: bool,
    pub(crate) video: video::Video,
    pub queue_playlist: Option<String>,
    pub open: bool,
    #[cfg(target_os = "android")]
    pub dark_header: std::cell::Cell<bool>,
    motion: motion::Motion,
    panel: Panel,
    pub(crate) finder: Option<picker::Finder>,
    pub(crate) queue_scroll: f64,
    reordering: bool,
    rating_open: bool,
    timer_open: bool,
    sleep_until: Option<Instant>,
    stop_after_song: bool,
    pub(crate) playing_addition: bool,
    pub segment: Option<(u32, Option<u32>)>,
    last_saved: Option<Instant>,
    skipped_pause: Option<u32>,
    tempo_delta: i8,
    position_ms: u32,
    started: Option<Instant>,
    spin: std::cell::RefCell<Option<visuals::Spin>>,
    pub(super) pressing: rune::Latest<([u32; 3], rune::Pixels)>,
    #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
    pub(crate) fullscreen: art::Fullscreen,
    record: Option<([u32; 3], rune::Pixels)>,
    /// Visible lyrics or a visualizer depend on the playhead this frame.
    pub(super) scene_moving: std::cell::Cell<bool>,
    spin_offset_ms: u32,
    pub preview: Option<u32>,
    seek_hint: Option<SeekHint>,
    pub tapped_lyric: Option<u32>,
    pub(crate) visualizer: Option<LyricView>,
    pub(crate) visualizer_controls: bool,
    pub(crate) fluid: fluid::Motion,
}

impl State {
    pub(crate) fn youtube_active(&self) -> bool {
        #[cfg(youtube_player)]
        return self.player.youtube.is_some();
        #[cfg(not(youtube_player))]
        false
    }

    pub(crate) fn transport_playing(&self) -> bool {
        #[cfg(youtube_player)]
        if let Some(session) = &self.player.youtube {
            return session.progress.playing;
        }
        self.status.active()
    }

    pub(crate) fn transport_elapsed(&self) -> u32 {
        #[cfg(youtube_player)]
        if let Some(session) = &self.player.youtube {
            return session.progress.elapsed;
        }
        self.player.elapsed()
    }

    pub(crate) fn transport_press(&mut self, step: Option<Step>) {
        #[cfg(youtube_player)]
        if let Some(session) = &mut self.player.youtube {
            self.player.preview = None;
            session.press(step);
            return;
        }
        if let Some(step) = step {
            self.press_skip(step);
        } else {
            self.request(self.selected, !self.status.active());
        }
    }

    pub(super) fn player_cover(&self) -> bool {
        self.player.panel == Panel::Cover
    }

    pub(super) fn plain_player(&self) -> bool {
        self.player_cover()
            && self.settings.player_view == PlayerView::Fullscreen
            && self.settings.hide_controls_panel
    }

    fn record_header(&self) -> bool {
        self.player.panel == Panel::Cover
            && matches!(
                self.settings.player_view,
                PlayerView::Vinyl | PlayerView::Turntable
            )
    }

    fn centered_record_rating(&self) -> bool {
        self.record_header()
            && self.style == crate::Style::Liquid
            && !self.settings.hide_player_rating
            && !video::AVAILABLE
    }

    fn queue_source(&self) -> &str {
        self.player
            .queue_playlist
            .as_deref()
            .unwrap_or_else(|| super::library::album_key(self.selected).title)
    }

    pub(crate) fn update_pause_after(&self) {
        if let Some(output) = &self.output {
            let last_added =
                self.settings.end_add && self.player.playing_addition && self.additions.is_empty();
            output.set_pause_after(
                (self.player.stop_after_song || last_added).then_some(self.selected),
            );
        }
    }

    pub(super) fn mark_loop(&mut self) {
        let ms = self
            .player
            .elapsed()
            .min(girabrani_library::duration_ms(self.selected));
        self.player.segment = match self.player.segment {
            None => Some((ms, None)),
            Some((a, None)) if ms >= a.saturating_add(250) => Some((a, Some(ms))),
            _ => None,
        };
        #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
        if let Some(output) = &self.output {
            output.set_loop(
                self.player
                    .segment
                    .and_then(|(a, b)| Some((self.selected, a, b?))),
            );
        }
    }

    pub(super) fn update_tempo(&mut self) {
        let delta = self.settings.tempo_delta;
        if delta == self.player.tempo_delta {
            return;
        }
        let length = girabrani_library::duration_ms(self.selected);
        let elapsed = self.player.elapsed();
        let position = if length == 0 {
            elapsed
        } else {
            elapsed.min(length)
        };
        self.player.position_ms = position;
        self.player.started = (self.status == Status::Playing).then(Instant::now);
        self.player.tempo_delta = delta;
        self.sync_video();
        // A paused player won't get a new audio callback after a rate change.
        #[cfg(all(target_os = "linux", not(target_env = "ohos")))]
        self.publish_playback();
        if let Some(output) = &self.output {
            #[cfg(any(target_os = "android", target_os = "ios"))]
            output.set_tempo((100 + i16::from(delta)) as u32);
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            if self.status.active() {
                // Drop queued frames at the old speed and re-anchor the audio clock.
                output.request_in_order(self.selected, true, Some(position), &self.queue);
            }
        }
    }

    pub(super) fn checkpoint(&mut self) {
        if self.status != Status::Playing || self.player.preview.is_some() {
            return;
        }
        #[cfg(any(target_os = "ios", target_os = "android", target_env = "ohos"))]
        if let Some((a, Some(b))) = self.player.segment
            && self.player.elapsed() >= b
        {
            self.seek(a);
            return;
        }
        if self.settings.skip_silence {
            let end = crate::pages::tools::silence_end(self);
            // Some decoders seek to an earlier packet. Never retry the same pause.
            if let Some(target) = end
                && self.player.skipped_pause != end
                && target.saturating_sub(self.player.elapsed()) >= 100
            {
                self.player.skipped_pause = end;
                self.seek(target);
                return;
            }
            if end.is_none() {
                self.player.skipped_pause = None;
            }
        }
        if self
            .player
            .last_saved
            .is_some_and(|at| at.elapsed() >= Duration::from_secs(10))
        {
            self.player.last_saved = Some(Instant::now());
            self.save_settings();
        }
    }

    #[cfg(any(test, feature = "capture"))]
    pub(super) fn lyrics_scene(&mut self, style: girabrani_themes::Style) {
        self.catalog = girabrani_library::Catalog::album();
        self.style = style;
        self.player.open = true;
        self.player.panel = Panel::Lyrics;
        self.sync_playback(0, Status::Paused, 8850);
    }

    pub(super) fn sync_playback(&mut self, index: usize, status: Status, position_ms: u32) {
        self.player.has_session = true;
        if !self.settings.private_session
            && let Some((tracks, current)) = &mut self.radio.station
            && *current != index
            && self.queue == *tracks
            && tracks.contains(&index)
        {
            *current = index;
        }
        // The song clock restarts at a skip, but the turntable keeps moving
        // until the decoder reports the new track's first playback position.
        if (self.selected != index || self.status == Status::Buffering)
            && let Some(spin) = self.player.spin.get_mut()
        {
            self.player.spin_offset_ms = spin.offset_at(position_ms);
        }
        if status == Status::Playing
            && !self.settings.private_session
            && self.recently_played.first() != Some(&index)
        {
            self.play_counts[index] = self.play_counts[index].saturating_add(1);
            self.recently_played.retain(|&id| id != index);
            self.recently_played.insert(0, index);
            self.listening.played(index);
        }
        self.listening
            .tick(status == Status::Playing && !self.settings.private_session);
        if !self.queue.is_empty() && self.queue_position(index).is_none() {
            self.additions.clear();
            self.set_queue(Vec::new());
            self.before_shuffle = None;
        }
        if self.selected != index || self.player.tapped_lyric != Some(position_ms) {
            self.player.tapped_lyric = None;
        }
        if self.selected != index {
            self.player.skipped_pause = None;
            self.player.seek_hint = None;
            self.player.video.track_changed();
            self.lyrics[self.selected].release_embedded();
            let elapsed = self.player.elapsed();
            // Manual skips update the selection while buffering. A playing-to-playing
            // transition comes from the desktop decoder, including a natural fade.
            let completed = cfg!(not(any(
                target_os = "ios",
                target_os = "android",
                target_env = "ohos"
            ))) && self.status == Status::Playing
                && status == Status::Playing;
            let length = girabrani_library::duration_ms(self.selected);
            self.resume[self.selected] =
                if !completed && (length == 0 || elapsed.saturating_add(1000) < length) {
                    elapsed
                } else {
                    0
                };
            self.player.playing_addition = self.additions.contains(&index);
            if self.player.playing_addition {
                self.additions.retain(|&id| id != index);
            }
            if self.placed.remove(&index) || self.player.playing_addition {
                self.queue_cache.manual.take();
            }
            self.player.stop_after_song = false;
            self.player.segment = None;
            #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
            if let Some(output) = &self.output {
                output.set_loop(None);
            }
            self.player.preview = None;
            self.player.rating_open = false;
            self.player.timer_open = false;
        }
        if status == Status::Paused && position_ms == 0 && self.status == Status::Playing {
            self.player.stop_after_song = false;
        }
        self.selected = index;
        self.load_embedded_lyrics();
        #[cfg(not(any(target_os = "ios", target_env = "ohos")))]
        art::promote(self);
        #[cfg(any(target_os = "ios", target_env = "ohos"))]
        art::promote(index);
        #[cfg(target_os = "android")]
        self.prepare_record();
        self.prepare_waveform();
        self.status = status;
        self.player.position_ms = position_ms;
        self.player.started = (status == Status::Playing).then(Instant::now);
        self.sync_video();
        self.player.last_saved = self.player.started;
        #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
        self.publish_playback();
        // Persist the last confirmed position even if the output disappeared.
        if status != Status::Buffering {
            self.save_settings();
        }
    }
}

impl State {
    pub(super) fn following_lyrics(&self) -> bool {
        ((self.player.open && self.player.panel == Panel::Lyrics)
            || (!self.player.open && self.desktop_lyrics))
            && !self.settings.reduce_motion
            && self.status == Status::Playing
            && self.player.preview.is_none()
    }

    pub(super) fn schedule_progress(&self, cx: &mut Cx<State>, sidebar: bool, rail: Option<f32>) {
        if self.status == Status::Playing && self.player.preview.is_none() {
            let mut delay = if self.settings.skip_silence {
                60
            } else if let Some(width) = rail
                && !sidebar
                && !self.player.open
                && self.player.segment.is_none()
            {
                self.player
                    .dock_delay(girabrani_library::duration_ms(self.selected), width)
            } else {
                250
            };
            if (sidebar || (self.player.open && self.player.panel != Panel::Queue))
                && !crate::desktop::hides_player(self, cx)
                && !self.player.video.watching(self.selected)
            {
                let elapsed = self.player.elapsed();
                let position = elapsed.saturating_add_signed(-self.settings.offset_ms);
                let lines = self.lines();
                // While a positive offset holds the first verse at zero, wait for
                // its actual start instead of repeatedly polling the first cue.
                let lead = i64::from(self.settings.offset_ms) - i64::from(elapsed);
                if (sidebar || self.player.panel == Panel::Lyrics)
                    && self.lyric_effects(cx)
                    && ((self.player.open && self.player.visualizer.is_some())
                        || (lead <= 0 && super::lyrics::moving(self, lines, position)))
                {
                    // The display drives the playhead until the animation or word ends.
                    self.player.scene_moving.set(true);
                } else if let Some(until) =
                    (lead > 0 && !lines.is_empty()).then_some(lead).or_else(|| {
                        girabrani_lyrics::next_change(lines, position)
                            .map(|next| next - i64::from(position))
                    })
                {
                    let speed = 100 + i64::from(self.player.tempo_delta);
                    delay = delay.min((until.saturating_mul(100) / speed).clamp(1, 250) as u64);
                }
            }
            cx.wake_at_wall_time(cx.wall_time() + Duration::from_millis(delay));
        } else if self.player.open
            && let Some(deadline) = self.player.sleep_until
            && let Some(remaining) = deadline.checked_duration_since(Instant::now())
        {
            // Keep the displayed minutes current even while playback is paused.
            let minutes = remaining.as_millis().div_ceil(60_000);
            let next = remaining - Duration::from_secs(minutes.saturating_sub(1) as u64 * 60);
            cx.wake_at_wall_time(cx.wall_time() + next);
        }
    }

    pub(super) fn lyric_effects(&self, cx: &Cx<State>) -> bool {
        !self.settings.reduce_motion
            && !cx.is_reduced_motion()
            && !cx.system_increased_contrast()
            && !cx.system_reduced_transparency()
            && !self.settings.opaque
    }
}

impl Player {
    // Wake for the next displayed second or one point of seek-bar movement.
    // Keep the usual 250 ms cadence for short tracks and very wide bars.
    fn dock_delay(&self, duration_ms: u32, width: f32) -> u64 {
        let speed = (100 + i16::from(self.tempo_delta)) as u64;
        let step = u64::from(duration_ms) * 100 / speed / width.ceil().max(1.) as u64;
        if step <= 250 {
            return 250;
        }
        let next_second = 1000 - u64::from(self.elapsed() % 1000);
        (next_second * 100)
            .div_ceil(speed)
            .clamp(16, step.min(1000))
    }

    #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
    pub(crate) fn show_queue(&mut self) {
        if !self.open {
            self.expand();
        }
        self.reset_panel();
        self.panel = Panel::Queue;
    }

    #[cfg(any(test, feature = "capture"))]
    pub(super) fn queue_scene(&mut self) {
        self.open = true;
        self.panel = Panel::Queue;
    }

    pub fn elapsed(&self) -> u32 {
        let percent = (100 + i16::from(self.tempo_delta)) as u128;
        let elapsed = self
            .started
            .map_or(0, |t| t.elapsed().as_millis() * percent / 100);
        self.position_ms
            .saturating_add(elapsed.min(u32::MAX as u128) as u32)
    }

    fn reset_panel(&mut self) {
        self.finder = None;
        self.fluid.expanded = false;
        self.visualizer = None;
        self.video.editing = false;
        self.tapped_lyric = None;
        self.panel = Panel::Cover;
        self.reordering = false;
        self.rating_open = false;
        self.timer_open = false;
        self.preview = None;
    }

    pub(crate) fn back(&mut self) {
        self.tapped_lyric = None;
        if self.finder.take().is_some() {
            return;
        } else if self.fluid.expanded {
            self.fluid.expanded = false;
        } else if self.visualizer.is_some() {
            self.visualizer = None;
        } else if self.video.editing {
            self.video.editing = false;
        } else if self.timer_open {
            self.timer_open = false;
        } else if self.rating_open {
            self.rating_open = false;
        } else if self.reordering {
            self.reordering = false;
        } else if self.panel != Panel::Cover {
            self.panel = Panel::Cover;
        } else {
            self.close();
        }
        self.preview = None;
    }
}

const STAR_SIZE: f32 = 48.0;
const PREVIEW_HEIGHT: f32 = 48.;

pub(super) fn favorite(key: &str, name: &str, saved: bool, layout: Layout) -> El {
    mark(
        key,
        name,
        saved,
        layout,
        if saved { &HEART_FILLED } else { &HEART },
    )
}

pub(super) fn current_favorite(key: &str, s: &State, layout: Layout, t: &Strings) -> El {
    let saved = s.favorites[s.selected];
    let label = if saved { t.unfavorite } else { t.favorite };
    favorite(key, label, saved, layout).on_press(|s: &mut State| s.toggle_favorite(s.selected))
}

fn mark(key: &str, name: &str, saved: bool, layout: Layout, symbol: &'static Icon) -> El {
    el().key(key)
        .size(STAR_SIZE, STAR_SIZE)
        .radius(STAR_SIZE / 2.0)
        .center()
        .role("button")
        .focusable(true)
        .label(name)
        .checked(saved)
        .pressed(layout, 0.94)
        .press_scale_snap_reduced_motion(true)
        .press_fill(layout.accent.alpha(0.16))
        .mount_whole()
        .child(super::look::swapped(symbol, 24.0).color(if saved {
            layout.accent
        } else {
            layout.primary
        }))
}

pub(super) const THEME: Icon = Icon {
    name: "song-appearance",
    view: 24.0,
    body: r#"<circle cx="12" cy="12" r="9" fill="none" stroke="currentColor" stroke-width="2"/><path fill="currentColor" d="M12 3A9 9 0 0 1 12 21Z"/>"#,
};

/// The narrowest player with a rail of tools and the wide arrangements.
pub(super) const ROOMY: f32 = 900.;
pub(super) const WIDE: f32 = 720.;

fn header(
    s: &State,
    strings: &Strings,
    layout: Layout,
    travel: f32,
    hero: bool,
    railed: bool,
    cx: &Cx<State>,
) -> El {
    const DOWN: Icon = Icon {
        name: "player-collapse",
        view: 24.,
        body: r#"<path d="M5 9l7 6 7-6" stroke="currentColor" fill="none" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#,
    };
    let collapse = el()
        .grow(1.0)
        .h(48.0)
        .center_y()
        .key("collapse")
        .focusable(true)
        .role("button")
        .label(strings.collapse)
        .on_press(|s: &mut State| s.player.close())
        .touch_drag_axis(false)
        .on_drag(move |s: &mut State, drag, tx| s.player.drag(drag, travel, tx));
    let fluid = s.player.panel == Panel::Cover && s.settings.player_view == PlayerView::Fluid;
    let show_score = !fluid
        && s.player.panel == Panel::Cover
        && s.settings.player_view != PlayerView::Fullscreen
        && !s.settings.hide_player_rating;
    let liquid_record = s.record_header() && layout.style == crate::Style::Liquid;
    // Equal flexible sides keep the score centered without narrowing the drag
    // target. Desktop video actions share this row and need their own space.
    let balanced = s.centered_record_rating();
    let collapse = if balanced {
        collapse.w(0.).min_w(48.)
    } else if s.player.panel == Panel::Lyrics {
        collapse.min_w(48.)
    } else {
        collapse
    };
    let collapse = if liquid_record {
        layout
            .press_lens_in(collapse, || el().size(48., 48.))
            .child(layout.record_header_icon(&DOWN).ml(4.))
    } else {
        layout.collapse_face(
            collapse,
            &DOWN,
            hero || show_score || cx.window_width() >= 720.,
        )
    };
    let bar = if s.player.panel == Panel::Lyrics && cx.window_width() >= WIDE {
        row().px(24.)
    } else if liquid_record && cx.window_width() >= ROOMY && cx.window_height() >= 500. {
        row().px(24.).gap(4.).offset(0., 10.)
    } else {
        row().px(16.)
    };
    let bar = bar.w_full().child(collapse);
    if fluid {
        return bar.child(fluid::toggle(s, layout, strings));
    }
    let mut header = video::header(bar, s, layout, strings, cx);
    if show_score {
        header = header.child(
            rating(s, layout, strings, hero)
                .mount_whole()
                .transition(rune::Transition::none()),
        );
    }
    if s.record_header() {
        let output = visuals::route_button(s, layout, strings);
        header = header.child(if balanced {
            row().w(0.).min_w(48.).grow(1.).justify_end().child(output)
        } else {
            output
        });
    }
    if s.player.panel == Panel::Lyrics {
        let expand = el()
            .key("open-visualizer")
            .role("button")
            .focusable(true)
            .tab_always(true)
            .press_on_return()
            .label(strings.visualizer)
            .help(strings.visualizer)
            .on_press(|s: &mut State| {
                let selected = s.settings.lyric_view;
                s.player.visualizer = Some(if selected.animated() {
                    selected
                } else {
                    LyricView::Spotlight
                });
                s.player.visualizer_controls = false;
                s.prepare_waveform();
            });
        header = header.child(
            super::lyrics::actions(
                s,
                layout,
                strings,
                railed,
                cx.window_width() - 80.,
                (
                    expand,
                    rune::icon(&video::EXPAND, 22.).color(layout.primary),
                ),
            )
            .key("lyric-actions")
            .mount_whole()
            .transition(rune::Transition::none()),
        );
    }
    header
}

pub(super) fn queue_origin(
    s: &State,
    layout: Layout,
    t: &Strings,
    key: &'static str,
) -> Option<El> {
    queue_link(s, layout, t, key, false)
}

fn queue_link(
    s: &State,
    layout: Layout,
    t: &Strings,
    key: &'static str,
    compact: bool,
) -> Option<El> {
    let name = s.player.queue_playlist.as_deref()?;
    let index = s.queue_position(s.selected)?;
    let position = format!("{} {} {}", index + 1, t.queue_of, s.queue.len());
    let title = format!("{} {name}", t.queue_from);
    let mut matching = s
        .pages
        .lists
        .iter()
        .enumerate()
        .filter(|(_, list)| list.name == name);
    let (list, _) = matching.next()?;
    if matching.next().is_some() {
        return None;
    }
    Some(
        row()
            .key(key)
            .w_full()
            .min_h(44.)
            .center_y()
            .gap(8.)
            .role("button")
            .label(format!("{title} · {position}"))
            .focusable(true)
            .press_on_return()
            .radius(12.)
            .px(8.)
            .hover_fill(layout.accent.alpha(0.08))
            .press_fill(layout.accent.alpha(0.15))
            .on_press(move |s: &mut State, tx: &mut rune::Tx| {
                if s.player.open {
                    s.player.close();
                }
                crate::desktop::show(s, crate::pages::Route::List(list), tx);
            })
            .child(
                layout
                    .home_label(
                        if compact { name } else { &title },
                        14.,
                        600.,
                        layout.accent,
                    )
                    .grow(1.)
                    .min_w(0.)
                    .truncate(),
            )
            .children(
                (!compact).then(|| layout.home_label(&position, 13., 500., layout.secondary)),
            ),
    )
}

fn queue_heading(
    s: &State,
    layout: Layout,
    t: &Strings,
    width: f32,
    count: usize,
    current: Option<usize>,
    tight: bool,
) -> El {
    let toggle = |key: &str, name: &str| el().key(key).role("button").focusable(true).label(name);
    let mut actions = row()
        .center_y()
        .child(picker::button(layout, t, "queue-find"));
    if count > 1 {
        let reorder = toggle("panel-reorder", t.reorder)
            .on_press(|s: &mut State| s.player.reordering ^= true);
        actions = actions.child(layout.queue_toggle(reorder, s.player.reordering));
    }
    let manage = toggle("manage-queue", t.manage)
        .min_h(48.)
        .px(8.)
        .center()
        .help(t.manage)
        .press_on_return()
        .on_press(|s: &mut State, tx: &mut rune::Tx| s.show(super::pages::Route::Queue, tx));
    if tight {
        let name = queue_link(s, layout, t, "queue-origin", true).unwrap_or_else(|| {
            rune::text(t.queue)
                .font(layout.section_font())
                .color(layout.primary)
                .truncate()
        });
        return row()
            .w_full()
            .center_y()
            .child(name.grow(1.).min_w(0.))
            .child(actions)
            .child(
                manage
                    .w(48.)
                    .child(icon(&crate::look::EDIT, 22.).color(layout.accent)),
            );
    }
    let manage = if width < 144. + 166. * layout.scale {
        manage
            .w(48.)
            .child(icon(&crate::look::EDIT, 22.).color(layout.accent))
    } else {
        manage.child(label(t.manage, 15. * layout.scale, 600., layout.accent))
    };
    let title = if layout.style == crate::Style::Liquid
        && s.player.queue_playlist.is_none()
        && width >= 144. + 220. * layout.scale
        && count < 99
        && let Some(at) = current
    {
        format!("{} · {} {} {}", t.queue, at + 1, t.queue_of, count + 1)
    } else if s.player.queue_playlist.is_none() && width >= 144. + 220. * layout.scale {
        format!("{} · {count}", t.queue)
    } else {
        t.queue.to_owned()
    };
    let name = rune::text(title)
        .font(layout.section_font())
        .color(layout.primary);
    let actions = actions.child(manage);
    row()
        .w_full()
        .center_y()
        .child(name.grow(1.).min_w(0.).truncate())
        .child(actions)
}

fn reorder_buttons(
    layout: Layout,
    t: &Strings,
    ids: &crate::queue::PlayerRows,
    at: usize,
    title: &str,
) -> El {
    use super::pages::tools::{MOVE_DOWN, MOVE_UP};
    let index = ids.id(at);
    let mut actions = row().key("move-actions").center_y();
    for (name, delta, symbol) in [(t.up, -1, &MOVE_UP), (t.down, 1, &MOVE_DOWN)] {
        let target = at
            .checked_add_signed(delta)
            .filter(|&to| to < ids.len())
            .map(|to| ids.id(to));
        let button = layout
            .queue_action(format!("shift-{index}-{delta}"), symbol)
            .role("button")
            .focusable(true)
            .label(format!("{name} · {title}"))
            .disabled(target.is_none())
            .opacity(if target.is_some() { 1. } else { 0.24 })
            .on_press(move |s: &mut State, tx: &mut rune::Tx| {
                // The visible order can wrap around the playing song. Swap by
                // identity to keep the playback cursor in its original slot.
                if let Some(other) = target {
                    s.reorder_queue(|queue| {
                        let from = queue.iter().position(|&id| id == index);
                        let to = queue.iter().position(|&id| id == other);
                        if let (Some(from), Some(to)) = (from, to) {
                            queue.swap(from, to);
                        }
                    });
                    tx.scroll_into_view_in("queue-list", format!("queue-item-{index}"));
                }
            });
        actions = actions.child(button);
    }
    actions
}

fn media(
    s: &State,
    layout: Layout,
    strings: &'static Strings,
    width: f32,
    side: f32,
    cx: &Cx<State>,
) -> El {
    if s.player.panel == Panel::Lyrics {
        let position = s.player.preview.unwrap_or_else(|| s.player.elapsed());
        let lyrics = super::lyrics::panel(
            s,
            layout,
            strings,
            width,
            side,
            position,
            s.lyric_effects(cx),
        );
        return layout.player_panel(lyrics.key("lyrics-panel"), false);
    }
    if s.player.panel == Panel::Queue {
        if let Some(find) = &s.player.finder {
            // Only the results viewport ends at the keyboard. Leave the field,
            // transport and outer player at their resting positions.
            let visible = if cx.keyboard_inset() > 0. {
                let top = cx
                    .layout_with("queue-finder", |[_, y, _, _]| y)
                    .unwrap_or_default();
                (cx.window_height() - cx.keyboard_inset() - top - 6.)
                    .max(96.)
                    .min(side)
            } else {
                side
            };
            let body = col()
                .key("queue-find-slot")
                .size(width, side)
                .child(find.view(s, layout, strings, [width, visible]).h(visible));
            return layout.player_panel(body, true);
        }
        // Fit whole rows below the fixed heading without shrinking the touch targets.
        let heading_height = (28. * layout.scale).max(48.);
        let queue = s.queue_snapshot();
        let count = queue.ids.len();
        let ids = queue.player_rows(s.settings.current_first);
        let divider = queue
            .current
            .filter(|&at| !s.settings.current_first && at > 0 && at < ids.len());
        let divider_height = 24. * layout.scale + 8.;
        let origin = queue_origin(s, layout, strings, "queue-origin");
        let available = side - heading_height - if origin.is_some() { 44. } else { 0. };
        let compact = layout.style == crate::Style::Liquid;
        let minimum = if compact {
            (48. * layout.scale).max(48.)
        } else {
            (layout.height - 10.).max(62.)
        };
        let tight = origin.is_some() && available < minimum + divider_height;
        let (origin, available) = if tight {
            (None, side - heading_height)
        } else {
            (origin, available)
        };
        let available = if divider
            .is_some_and(|at| (at + 1) as f32 * (minimum + 4.) + divider_height <= available)
        {
            available - divider_height - 4.
        } else {
            available
        };
        // A section title occupies part of the only visible row on short
        // screens. Let the labels set its natural height in that case.
        let grouped = tight && ids.len() > 0 && ids.quick(s, 0);
        let available = if grouped {
            available - divider_height
        } else {
            available
        };
        let minimum = if grouped { 48. } else { minimum };
        let rows = ((available + 4.) / (minimum + 4.)).floor().max(1.);
        let layout = Layout {
            height: ((available + 4.) / rows - 4.).max(minimum),
            ..layout
        };
        let offset = s.player.queue_scroll;
        let mut list = col()
            .key("queue-list")
            .on_mount_any(move |tx| tx.scroll_to_y_f64("queue-list", offset))
            .on_scroll_offset_state(|s: &mut State, pos, tx| {
                s.player.queue_scroll = pos.offset[1].into();
                tx.live_only();
            })
            .w_full()
            .grow(1.)
            .min_h(0.)
            .gap(4.)
            .scroll(ScrollSpec {
                stick_bottom: false,
            });
        let heading = queue_heading(s, layout, strings, width, ids.len(), queue.current, tight)
            .h(heading_height);
        if ids.len() == 0 {
            list = list.child(
                layout
                    .preference_label(strings.queue_empty, 16., 500., layout.secondary)
                    .pt(16.),
            );
        } else {
            let keys = ids.clone();
            let rows = col()
                .key("queue-rows")
                .w_full()
                .growth(rune::GrowthSpec::default())
                .virtual_rows_version((s.queue_revision, queue.current, s.settings.current_first))
                .virtual_rows_key_with(
                    ids.len(),
                    layout.height + 4.,
                    move |_: &State, at, emit| {
                        crate::row_key(format_args!("queue-item-{}", keys.id(at)), emit)
                    },
                    move |s: &State, at| {
                        let index = ids.id(at);
                        let quick = !s.player.reordering
                            && width >= 265. * layout.scale.max(1.)
                            && ids.quick(s, at);
                        let actions = if s.player.reordering && ids.len() > 1 {
                            reorder_buttons(
                                layout,
                                strings,
                                &ids,
                                at,
                                &s.catalog.tracks()[index].title,
                            )
                        } else {
                            super::pages::more(index, layout, strings)
                        };
                        let cover = s.cover_id(index);
                        let art = if s.benchmark {
                            super::artwork(s, index, layout)
                        } else if compact {
                            layout.heard_record(cover, 38.)
                        } else if divider.is_some_and(|now| at < now) {
                            layout.heard_record(cover, 48.)
                        } else {
                            layout.waiting_record(cover, 50.)
                        };
                        let numbered = compact
                            && width >= 242. * layout.scale + layout.number_width(count)
                            && !s.player.reordering;
                        let art = if numbered {
                            // The playing track already has its own header above this list.
                            let number = ids.slot(at) + 1;
                            row()
                                .center_y()
                                .gap(8.)
                                .child(layout.queue_number(number, count))
                                .child(art)
                        } else {
                            art
                        };
                        let song = super::track_row_with(s, index, layout, art, true)
                            .py(5.)
                            .key(format!("queue-{index}"));
                        let song = if compact { song.px(4.).gap(10.) } else { song };
                        let entry =
                            if s.player.reordering && width < 196. + 92. * layout.scale {
                                col().w_full().child(song).child(actions.self_center())
                            } else {
                                row()
                                    .w_full()
                                    .center_y()
                                    .child(el().key("queue-song").grow(1.).min_w(0.).child(song))
                                    .children(
                                        (numbered
                                            && width
                                                >= (if quick { 354. } else { 310. })
                                                    * layout.scale.max(1.))
                                        .then(|| {
                                            let duration =
                                                time(girabrani_library::duration_ms(index) / 1000);
                                            layout
                                                .home_label(&duration, 13., 480., layout.secondary)
                                                .key("queue-time")
                                        }),
                                    )
                                    .children(quick.then(|| {
                                        crate::queue::quick_action(s, layout, strings, index)
                                    }))
                                    .child(actions)
                            };
                        let mut item = col().w_full().gap(4.).pb(4.);
                        if let Some(section) = ids.section(s, layout, strings, at, None) {
                            item = item.child(section);
                        } else if divider == Some(at) {
                            item = item.child(
                                row().key("upcoming").center_y().h(divider_height).child(
                                    layout.preference_label(
                                        strings.upcoming,
                                        15.,
                                        600.,
                                        layout.secondary,
                                    ),
                                ),
                            );
                        }
                        item.child(layout.queue_row(entry, false))
                    },
                )
                .virtual_overscan(0.5, 0.25);
            list = list.child(rows);
        }
        let queue = col()
            .size(width, side)
            .key("queue-panel")
            .child(heading)
            .children(origin)
            .child(list);
        return layout.player_panel(queue, true);
    }
    cover(s, strings, layout, side)
}

#[test]
fn dock_wakes_for_the_clock_and_short_tracks() {
    let mut player = Player::default();
    assert_eq!(player.dock_delay(600_000, 400.), 1000);
    assert_eq!(player.dock_delay(200_000, 400.), 500);
    assert_eq!(player.dock_delay(30_000, 400.), 250);
    player.position_ms = 1750;
    player.tempo_delta = 100;
    assert_eq!(player.dock_delay(30_000, 400.), 250);
    assert_eq!(player.dock_delay(600_000, 400.), 125);
    player.tempo_delta = -50;
    assert_eq!(player.dock_delay(600_000, 400.), 500);
}

#[test]
fn player_transport_fits_phone_widths_and_large_text() {
    use crate::Style;
    for (width, height, scale) in [(320., 640., 1.), (390., 844., 2.), (440., 956., 1.)] {
        let mut rt = crate::tests::album_runtime(width, height, scale);
        for style in [Style::Material, Style::Miuix] {
            rt.update(move |s, tx| {
                tx.instant();
                s.style = style;
                s.settings.artwork = crate::settings::ArtworkStyle::FullBleed;
                s.settings.player_view = PlayerView::Classic;
                s.sync_playback(1, Status::Paused, 8_500);
                s.player.open = true;
            });
            rt.frame(0.016);
            let rect = |key| rt.presented(key).unwrap().0;
            let [prev, play, next] = ["player-previous", "player-play", "player-next"].map(rect);
            for [x, y, w, h] in [prev, play, next] {
                assert!(x >= 0. && x + w <= width + 0.5);
                assert!(w >= 48. && h >= 48. && y + h <= rect("utilities")[1]);
            }
            assert!((play[0] + play[2] * 0.5 - width * 0.5).abs() <= 1.);
            assert!(prev[0] + prev[2] <= play[0] + 0.5);
            assert!(next[0] + 0.5 >= play[0] + play[2]);
            if style == Style::Material {
                assert!(play[2] > prev[2] && play[3] == prev[3]);
                assert!((play[0] - prev[0] - prev[2] - 3.).abs() <= 1.);
                if width == 440. {
                    // The corners belong to the visible photo, even on a tall screen.
                    assert!((rect("player-art")[2] - width).abs() <= 1.);
                }
            } else {
                assert_eq!(play[2], play[3]);
            }
        }
    }
}

#[test]
fn compact_mixed_queue_keeps_a_whole_track_at_large_text_sizes() {
    for style in [
        crate::Style::Liquid,
        crate::Style::Material,
        crate::Style::Miuix,
    ] {
        let mut rt = crate::tests::album_runtime(320., 640., 1.6);
        rt.update(move |s, tx| {
            tx.instant();
            s.style = style;
            s.pages.lists.push(girabrani_library::Playlist {
                name: "Sera".into(),
                tracks: vec![1, 4],
                ..Default::default()
            });
            s.player.queue_playlist = Some("Sera".into());
            s.sync_playback(1, Status::Paused, 8_500);
            s.replace_queue(vec![1, 5, 4]);
            s.additions = vec![5];
            s.player.queue_scene();
        });
        rt.frame(0.016);
        let [_, y, _, h] = rt.presented("queue-list").unwrap().0;
        let [_, top, _, height] = rt.presented("queue-5").unwrap().0;
        assert!(
            height >= 44. && top >= y && top + height <= y + h + 1.,
            "{style:?}: {top} + {height} outside {y} + {h}"
        );
        for key in ["manage-queue", "panel-reorder", "queue-origin"] {
            assert!(rt.find(key).is_some());
        }
    }
}

#[test]
fn fullscreen_queue_source_keeps_player_controls_in_view() {
    for (width, height, scale) in [(440., 956., 1.), (320., 640., 1.), (390., 956., 2.)] {
        let mut rt = crate::tests::album_runtime(width, height, scale);
        rt.update(|s, tx| {
            tx.instant();
            s.style = crate::Style::Material;
            s.settings.language = 1;
            s.settings.player_view = PlayerView::Fullscreen;
            s.settings.hide_controls_panel = false;
            s.sync_playback(1, Status::Paused, 8_500);
            s.player.queue_scene();
        });
        rt.frame(0.016);
        let panel = rt.presented("queue-panel").unwrap().0;
        let play = rt.find("player-play").unwrap();
        rt.update(|s, tx| {
            tx.instant();
            s.settings.hide_controls_panel = true;
        });
        rt.frame(0.016);
        let rect = |key| rt.presented(key).unwrap().0;
        let source = rect("queue-source")[3];
        let [_, top, _, body] = rect("player-body");
        let [_, y, _, tools] = rect("utilities");
        assert!(y + tools <= top + body + 1., "{width}×{height} at {scale}×");
        assert!((rect("queue-panel")[3] + source - panel[3]).abs() <= 1.);
        assert!((rt.find("player-play").unwrap().1 - play.1).abs() <= 1.);
    }
}

#[test]
fn large_queue_materializes_only_the_viewport_after_lyrics() {
    let mut state = State {
        benchmark: true,
        catalog: girabrani_library::Catalog::fixture(50_000),
        ..State::default()
    };
    state.player.panel = Panel::Lyrics;
    let view = |s: &State, cx: &mut Cx<State>| {
        let layout = Layout {
            show_vinyl: !s.settings.hide_vinyl,
            center_lyrics: false,
            lyric_style: 0,
            lyric_font: None,
            custom_font: false,
            tint: None,
            theme: None,
            dynamic: false,
            style: s.style,
            background: Color::BLACK,
            player_blur: 0.,
            inline_controls: false,
            button_lens: None,
            reduced_motion: false,
            inline_glass: false,
            glass: false,
            pressed_knob: None,
            dense: false,
            pressed_key: None,
            tonal: false,
            metal: false,
            dark: true,
            pixel_scale: 1.,
            scale: 1.,
            primary: Color::WHITE,
            secondary: Color::WHITE,
            accent: Color::WHITE,
            height: 68.,
        };
        media(s, layout, &crate::strings::IT, 360., 360., cx).size(360., 360.)
    };
    let mut rt = rune::Runtime::new(state, view, (360., 360.), rune::Env::default());
    rt.frame(0.);
    assert!(rt.find("lyrics-panel").is_some());
    rt.update(|s, _| s.player.panel = Panel::Queue);
    rt.frame(0.016);
    assert!(rt.panic_report().is_none());
    assert!(rt.find("queue-1").is_some());
    assert!(rt.find("queue-49999").is_none());
}

fn cover_gestures(visual: El, vinyl: bool) -> El {
    visual.on_drag(move |s: &mut State, drag, tx| {
        if drag.phase == Phase::Down {
            drag.data = s.selected as f32;
        }
        if vinyl && visuals::turn_record(s, drag, tx) {
            return;
        }
        if drag.phase != Phase::Up || drag.cancelled() || drag.data as usize != s.selected {
            return;
        }
        let dx = drag.dx.abs();
        let dy = drag.dy.abs();
        let threshold = (drag.w * 0.2).clamp(40., 84.);
        if dx > dy * 1.25 && dx >= threshold {
            let step = if drag.dx < 0. {
                Step::Next
            } else {
                Step::Previous
            };
            s.swipe_cover(step, dx >= (drag.w * 0.55).max(128.));
        } else if -drag.dy >= threshold && dy > dx * 1.25 && s.player.panel == Panel::Cover {
            tx.animated();
            s.player.reset_panel();
            s.player.panel = Panel::Lyrics;
        }
    })
}

fn cover(s: &State, strings: &Strings, layout: Layout, side: f32) -> El {
    artwork(s, strings, side)
        .radius(layout.tokens().player.radius)
        .shadow(6.0, 18.0, Color::BLACK.alpha(0.13))
}

fn artwork(s: &State, strings: &Strings, side: f32) -> El {
    el().size(side, side)
        .key("player-art")
        .transition_motion(
            rune::Curve::tween(0.16, rune::Easing::EASE_OUT),
            rune::Anim::INSTANT,
        )
        .role("img")
        .label(format!(
            "{}, {}",
            strings.artwork,
            s.catalog.tracks()[s.selected].title
        ))
        .pixels_fit(
            &art::player_image(s.cover_id(s.selected)),
            rune::SurfaceFit::Fill,
        )
}

pub(super) fn time(seconds: u32) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

pub(super) fn total_time(seconds: u32) -> String {
    if seconds < 3600 {
        time(seconds)
    } else {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    }
}

/// One continuous stroke, with flat endpoints against the playhead and track start.
pub(super) fn progress_wave(layout: Layout, width: f32, fraction: f32, expansion: f32) -> El {
    let edge = width * fraction;
    let height = 7. + expansion * 21.;
    let mid = height * 0.5;
    let gap = 2. + expansion * 5.;
    let stroke = 1.6
        + expansion
            * if layout.style == crate::Style::Material {
                2.4
            } else {
                1.4
            };
    let wavelength = 16. + expansion * 16.;
    let amplitude = 2.2 + expansion * 3.2;
    let ink = if layout.tokens().player.immersive {
        layout.primary
    } else {
        layout.accent
    };
    let mut wave = el().size(width, height).inert();
    let end = edge - gap * expansion;
    if end > 0. {
        let stride = if cfg!(target_os = "android") { 3. } else { 1.5 };
        let steps = (end / stride).ceil() as u32;
        let mut points = Vec::with_capacity(steps as usize + 1);
        points.push([0., mid]);
        for i in 1..=steps {
            let x = (i as f32 * stride).min(end);
            let envelope = (x.min(end - x) / (wavelength * 0.4)).min(1.);
            let y = amplitude * envelope * (x * std::f32::consts::TAU / wavelength).sin();
            points.push([x, mid + y]);
        }
        wave = wave.shape(rune::Shape::new().stroke(points, stroke, ink));
    }
    let start = (edge + gap).min(width);
    wave.child(
        el().size(width - start, stroke)
            .absolute(start, mid - stroke / 2.)
            .radius(stroke / 2.)
            .fill(layout.primary.alpha(0.23)),
    )
}

pub(super) fn rail(
    layout: Layout,
    width: f32,
    fraction: f32,
    player: &Player,
    expansion: f32,
) -> El {
    if layout.style == crate::Style::Miuix {
        let height = 3. + expansion * 2.;
        let diameter = if player.preview.is_some() { 18. } else { 12. };
        let edge = width * fraction;
        let left = (edge - diameter / 2.).clamp(0., (width - diameter).max(0.));
        return el()
            .size(width, height)
            .radius(height * 0.5)
            .fill(layout.primary.alpha(0.16))
            .inert()
            .child(
                el().size(edge, height)
                    .radius(height * 0.5)
                    .fill(layout.accent),
            )
            .child(
                el().absolute(left, (height - diameter) * 0.5)
                    .size(diameter, diameter)
                    .radius(diameter * 0.5)
                    .fill(layout.accent),
            );
    }
    let tokens = layout.tokens().player;
    let (w, h) = if player.preview.is_some() {
        (8., 28.)
    } else if tokens.wave {
        (5., 26.)
    } else {
        (tokens.thumb.0.min(5.), 24.)
    };
    let thumb = if layout.style == crate::Style::Material {
        el().size(w, h).radius(w * 0.5).fill(layout.accent).inert()
    } else {
        layout.seek_thumb(player, w, h)
    };
    progress_wave(layout, width, fraction, expansion).child(thumb.absolute(
        (width * fraction - w / 2.).clamp(0., (width - w).max(0.)),
        (7. + expansion * 21. - h) / 2.,
    ))
}

/// Read the cached envelope once for either the full seek rail or its miniature.
/// The preview has no playhead or pointer gesture of its own.
pub(super) fn wave_bars(
    s: &State,
    layout: Layout,
    [width, height]: [f32; 2],
    fraction: f32,
) -> Option<El> {
    let samples = super::pages::tools::samples(s)?;
    let peak = samples.iter().copied().fold(0.001_f32, f32::max);
    let step = width / samples.len() as f32;
    let scale = height / 36.;
    let bar = (step * 0.64).clamp(scale, 5.);
    let edge = fraction * width;
    // The bars share a single paint node. Only the draggable playhead needs layout.
    let mut bars = rune::Shape::with_capacity(samples.len());
    for (i, sample) in samples.iter().enumerate() {
        let center = (i as f32 + 0.5) * step;
        let amplitude = (3. + 26. * sample / peak) * scale;
        let color = if center <= edge {
            layout.accent
        } else {
            layout.primary.alpha(0.32)
        };
        bars = bars.rounded_rect(
            [center - bar / 2., (height - amplitude) / 2., bar, amplitude],
            bar / 2.,
            color,
        );
    }
    Some(el().size(width, height).shape(bars))
}

fn wave_rail(s: &State, layout: Layout, width: f32, fraction: f32) -> Option<El> {
    let graph = wave_bars(s, layout, [width, 36.], fraction)?.key("wave-rail");
    let edge = fraction * width;
    let thumb_width = if s.player.preview.is_some() { 5. } else { 3. };
    Some(
        graph.child(layout.seek_thumb(&s.player, thumb_width, 36.).absolute(
            (edge - thumb_width / 2.).clamp(0., (width - thumb_width).max(0.)),
            0.,
        )),
    )
}

pub(super) const POPOUT_SEEK: &str = "popout-seek";

struct SeekHint {
    key: &'static str,
    point: [f32; 2],
    ms: u32,
    total: u32,
}

impl SeekHint {
    // Stay clear of the mini player's metadata and the finger on a touch screen.
    fn new(key: &'static str, point: [f32; 2], ms: u32, total: u32, touch: bool) -> Self {
        let [x, top] = point;
        let lift = match key {
            "mini-seek" => 40.,
            "window-progress" | POPOUT_SEEK => 0.,
            _ if touch => 88.,
            _ => 12.,
        };
        Self {
            key,
            point: [x, top - lift],
            ms,
            total,
        }
    }
}

impl Player {
    fn clear_hint(&mut self, key: &str) {
        self.seek_hint.take_if(|hint| hint.key == key);
    }

    pub(super) fn seek_hint(&self, layout: Layout, popout: bool) -> Option<El> {
        let hint = self.seek_hint.as_ref()?;
        // Both windows share playback state, but pointer coordinates are window-local.
        if (hint.key == POPOUT_SEEK) != popout {
            return None;
        }
        let [x, y] = hint.point;
        let stamp = format!(
            "{} / {}",
            total_time(hint.ms / 1000),
            total_time(hint.total / 1000)
        );
        Some(
            el().key("seek-hint")
                .anchored_rect([x, y, 1., 1.], rune::Side::Top, rune::Align::Center, 10.)
                .anchored_margin(8.)
                .raise()
                .inert()
                .transition(rune::Transition::none())
                .motion(rune::Spring::NONE)
                .radius(16.)
                .px(12.)
                .py(7.)
                .fill(layout.primary)
                .shadow(3., 10., Color::BLACK.alpha(0.22))
                .child(Layout::player_text(
                    &stamp,
                    14. * layout.scale,
                    650.,
                    layout.background,
                )),
        )
    }
}

pub(super) fn seek_slider(key: &'static str, strings: &Strings, value: u32, total: u32) -> El {
    let slider = seek_control(strings, value, total).key(key);
    if total == 0 {
        return slider.disabled(true);
    }
    slider
        .on_pointer_move_local(move |s: &mut State, event, _| {
            if !event.pressing && s.player.preview.is_none() {
                let fraction = (event.x / event.w.max(1.)).clamp(0., 1.);
                s.player.seek_hint = Some(SeekHint::new(
                    key,
                    [event.window_x, event.window_y - event.y],
                    (fraction * total as f32) as u32,
                    total,
                    false,
                ));
            }
        })
        .on_hover_change(move |s: &mut State, inside, _| {
            if !inside && s.player.preview.is_none() {
                s.player.clear_hint(key);
            }
        })
        .on_unmount(move |s: &mut State, _| s.player.clear_hint(key))
        .on_drag(move |s: &mut State, drag, tx| {
            let fraction = drag.x / drag.w.max(1.);
            seek_drag(s, drag, tx, fraction, total);
            if let Some(ms) = s.player.preview {
                s.player.seek_hint = Some(SeekHint::new(
                    key,
                    [drag.window[0], drag.window[1] - drag.y],
                    ms,
                    total,
                    drag.touch,
                ));
            } else {
                s.player.clear_hint(key);
            }
        })
}

fn seek_control(strings: &Strings, value: u32, total: u32) -> El {
    el().role("slider")
        .label(strings.seek)
        .focusable(true)
        .a11y_value(time(value / 1000))
        .range_value(value as f64 / 1000.0, 0.0, total as f64 / 1000.0)
        .range_step(1.0)
        .on_step(|s: &mut State, step, _| {
            s.seek(
                s.transport_elapsed()
                    .saturating_add_signed(step.saturating_mul(1000)),
            )
        })
        .on_step_limit(move |s: &mut State, end, _| s.seek(if end { total } else { 0 }))
        .on_set_value(|s: &mut State, seconds, _| s.seek((seconds * 1000.0) as u32))
        .touch_drag_axis(true)
        .w_full()
}

fn seek_drag(s: &mut State, drag: &mut rune::Drag, tx: &mut rune::Tx, fraction: f32, total: u32) {
    tx.instant();
    let ms = (fraction.clamp(0.0, 1.0) * total as f32) as u32;
    if drag.phase == Phase::Down {
        drag.data = s.selected as f32;
    }
    if drag.phase == Phase::Up {
        s.player.preview = None;
        if !drag.cancelled() && drag.data as usize == s.selected {
            s.seek(ms);
        }
    } else if drag.data as usize == s.selected {
        s.player.preview = Some(ms);
    }
}

const FORMAT_TARGET: f32 = 44.;

/// What the song is made of, with a wave when it is lossless. Opens the details.
fn quality_badge(s: &State, l: Layout, t: &Strings, text: impl FnOnce(&str) -> El) -> El {
    use super::pages::{Route, format};
    let mut quality = format::line(s.selected, t);
    if quality.is_empty() {
        quality = t.track_quality(s.selected).to_owned();
    }
    let tier = format::tier(s.selected, t);
    let detail = tier.map_or_else(|| quality.clone(), |tier| format!("{tier} · {quality}"));
    row()
        .key("audio-format")
        .role("button")
        .label(format!("{} · {detail}", t.audio_format))
        .focusable(true)
        .press_on_return()
        .on_press(|s: &mut State, tx: &mut rune::Tx| s.show(Route::Format(s.selected), tx))
        .min_w(FORMAT_TARGET)
        .min_h(FORMAT_TARGET)
        .center_y()
        .gap(5.)
        .children(
            tier.map(|_| {
                icon(&format::LOSSLESS, 16. * l.scale.min(1.25)).color(l.player_secondary())
            }),
        )
        .child(text(&quality))
}

fn timeline(s: &State, layout: Layout, strings: &Strings, width: f32, motion: &DetailMotion) -> El {
    let total = girabrani_library::duration_ms(s.selected);
    let value = s
        .player
        .preview
        .unwrap_or_else(|| s.player.elapsed())
        .min(total);
    let fraction = value as f32 / total.max(1) as f32;
    let track = if s.settings.wave_seek {
        wave_rail(s, layout, width, fraction)
    } else {
        None
    }
    .unwrap_or_else(|| {
        rail(
            layout,
            motion.wave_width,
            fraction,
            &s.player,
            motion.controls,
        )
    });
    let elapsed = time(value / 1000);
    let remaining = if s.settings.display_remaining {
        time(total / 1000)
    } else {
        format!("-{}", time((total - value) / 1000))
    };
    let slider = seek_slider("seek", strings, value, total)
        .h(48.0)
        .center()
        .child(track);
    let small = |value: &str| {
        Layout::player_text(value, 13.0 * layout.scale, 500.0, layout.player_secondary())
            .truncate()
            .min_h(18. * layout.scale)
    };
    let times = row()
        .w_full()
        .center_y()
        .justify_between()
        .child(row().grow(1.).w(0.).child(small(&elapsed)));
    let end = row().grow(1.).w(0.).justify_end().child(small(&remaining));
    let result = col().w_full().child(slider);
    if s.plain_player() || s.settings.hide_format {
        return result.child(times.child(end));
    }
    let quality = quality_badge(s, layout, strings, small);
    if width < 300.0 * layout.scale || layout.scale > 1.3 {
        result.child(times.child(end)).child(quality.self_center())
    } else {
        result.child(times.child(quality).child(end))
    }
}

fn rating(s: &State, layout: Layout, strings: &Strings, hero: bool) -> El {
    let score = s.ratings[s.selected];
    let value = if score == 0 {
        "–/5".to_owned()
    } else {
        format!("{score}/5")
    };
    let button = row()
        .key("rating")
        .center()
        .gap(6.0)
        .px(6.0)
        .h(48.0)
        .radius(12.0)
        .role("button")
        .focusable(true)
        .label(strings.rate)
        .a11y_value(&value)
        .press_fill(layout.accent.alpha(0.16))
        .on_press(|s: &mut State| {
            s.player.timer_open = false;
            s.player.rating_open ^= true;
        })
        .min_w(48.);
    if s.settings.player_view == PlayerView::Fullscreen {
        // This variant shares its horizontal space with the transport buttons.
        return button
            .child(icon(if score == 0 { &STAR } else { &SAVED }, 18.).color(layout.primary))
            .child(Layout::player_text(
                &value,
                13. * layout.scale,
                550.,
                layout.primary,
            ));
    }
    let button = if layout.style == crate::Style::Liquid {
        button
            .radius(24.)
            .press_scale(0.96)
            .press_scale_snap_reduced_motion(true)
    } else {
        button
    };
    if s.record_header() && layout.style == crate::Style::Liquid {
        return button.child(layout.record_header_face(Layout::stars(
            score,
            Color::WHITE,
            20.,
            4.,
        )));
    }
    button.child(layout.rating_stars(score, hero))
}

pub(super) fn rating_picker(
    s: &State,
    index: usize,
    layout: Layout,
    strings: &Strings,
    in_player: bool,
) -> El {
    let score = s.ratings[index];
    let prefix = if in_player { "score" } else { "track-score" };
    let mut picker = row().w_full().justify_evenly();
    for value in 1..=5 {
        let name = if score == value {
            strings.clear_rating.to_owned()
        } else {
            format!("{}, {value}/5", strings.rate)
        };
        picker = picker.child(
            mark(
                &format!("{prefix}-{value}"),
                &name,
                value <= score,
                layout,
                if value <= score { &SAVED } else { &STAR },
            )
            .on_press(move |s: &mut State, tx: &mut rune::Tx| {
                let rating = &mut s.ratings[index];
                *rating = if *rating == value { 0 } else { value };
                s.save_settings();
                if in_player {
                    s.player.rating_open = false;
                    tx.focus("rating", tx.focus_visible());
                }
            }),
        );
    }
    picker
}

struct DetailMotion {
    title: f32,
    controls: f32,
    lift: f32,
    relaxed: bool,
    /// The tools are in the rail, not under the transport.
    railed: bool,
    wave_width: f32,
}

/// Put trailing guest credits on the artist line. Keep the original tags for
/// navigation, lyric lookup and accessibility.
pub(super) fn song_credit<'a>(
    title: &'a str,
    artist: &'a str,
) -> (&'a str, std::borrow::Cow<'a, str>) {
    if let Some((song, guest)) = title
        .strip_suffix(')')
        .and_then(|s| s.rsplit_once(" (feat. "))
        && !song.is_empty()
        && !guest.is_empty()
        && !guest.contains(['(', ')'])
        && !artist.is_empty()
        && artist != "—"
    {
        if artist.contains(guest) {
            return (song, artist.into());
        }
        return (song, format!("{artist} feat. {guest}").into());
    }
    (title, artist.into())
}

fn artist_link(s: &State, credit: El) -> El {
    let name = s.playback_credit(s.selected);
    let artist = s.catalog.artist(s.selected);
    if name.trim().is_empty() || name == "—" || s.status == Status::Failed {
        return credit;
    }
    let page = if artist == name {
        crate::library::Page::Artist(name)
    } else if girabrani_library::local_track(s.selected)
        .is_some_and(|track| track.album_artist.as_deref() == Some(name))
    {
        crate::library::Page::AlbumArtist(name)
    } else {
        return credit;
    };
    credit
        .key("player-artist")
        .role("button")
        .label(name)
        .focusable(true)
        .press_on_return()
        .press_fill(Color::WHITE.alpha(0.10))
        .on_press(move |s: &mut State, tx: &mut rune::Tx| {
            s.player.close();
            s.settings.open = false;
            page.open(s, tx);
        })
}

fn details(
    s: &State,
    layout: Layout,
    strings: &Strings,
    width: f32,
    motion: DetailMotion,
    panel_header: bool,
    show_preview: bool,
) -> (El, El) {
    let selected = s.selected;
    let alternate = s.player.panel == Panel::Cover && s.settings.player_view != PlayerView::Classic;
    let fullscreen = alternate && s.settings.player_view == PlayerView::Fullscreen;
    let toggle = layout.press_lens(current_favorite("favorite", s, layout, strings));
    let full_size = if panel_header && width < 180. * layout.scale {
        18.
    } else if panel_header {
        21.
    } else {
        layout.tokens().player.title
    };
    let (song, credit) = song_credit(
        &s.catalog.tracks()[selected].title,
        s.playback_credit(selected),
    );
    let roomy_title =
        s.player.panel == Panel::Cover && motion.railed && motion.relaxed && width >= 360.;
    let wide_record = s.record_header() && motion.railed && width >= 360.;
    let full_size = if s.plain_player() {
        26.
    } else if roomy_title {
        if song.chars().count() > 24 { 35. } else { 44. }
    } else if wide_record {
        34.
    } else if fullscreen {
        24.
    } else if alternate {
        29.
    } else if !panel_header
        && layout.style == crate::Style::Material
        && width >= 320. * layout.scale
    {
        32.
    } else {
        full_size
    };
    let start = Layout::MINI_TITLE_SIZE;
    let title_size = (start + (full_size - start) * motion.lift) * layout.scale;
    let weight = match layout.style {
        crate::Style::Material if !panel_header => 760.,
        crate::Style::Miuix if !panel_header => 600.,
        _ => 700.,
    };
    let title = Layout::player_text(
        song,
        title_size,
        660. + (weight - 660.) * motion.lift,
        layout.primary,
    );
    let title = if panel_header && width < 180. * layout.scale {
        title.truncate()
    } else {
        title.max_lines(2).wrap_anywhere()
    };
    let title = super::look::arriving(title, "song-title", selected);
    let title = if motion.lift < 1. {
        title.transition(rune::Transition::none())
    } else {
        title
    };
    let artist = if panel_header
        || alternate && !roomy_title
        || song == super::library::track_album(selected)
    {
        Layout::player_text(
            &credit,
            (13. + 3. * motion.lift) * layout.scale,
            500. - 20. * motion.lift,
            layout.secondary,
        )
        .truncate()
    } else if let Some(track) = girabrani_library::local_track(selected)
        && track.artist == "—"
        && track.album_artist.is_none()
    {
        // The seek bar already identifies the codec and sample rate.
        layout.player_credit(
            &strings.channel_info(track),
            super::library::track_album(selected),
            width,
        )
    } else {
        layout.player_credit(&credit, super::library::track_album(selected), width)
    };
    let artist = if motion.lift > 0.9 {
        artist_link(s, artist)
    } else {
        artist
    };
    let mut info = if alternate {
        let action = if s.plain_player() {
            actions::more(strings)
                .size(48., 48.)
                .radius(24.)
                .press_fill(layout.primary.alpha(0.15))
                .child(icon(&super::pages::MORE, 24.).color(layout.primary))
        } else {
            toggle
        };
        let credit = col()
            .w(0.)
            .grow(1.)
            .gap(if wide_record { 8. } else { 5. })
            .child(title)
            .child(artist);
        let thumbnail = (s.settings.player_view == PlayerView::Fluid && width >= 300.)
            .then(|| artwork(s, strings, 48.).radius(12.));
        col().w_full().child(
            row()
                .w_full()
                .center_y()
                .gap(8.)
                .children(thumbnail)
                .child(credit)
                .child(action),
        )
    } else if panel_header {
        let image = artwork(s, strings, 64.)
            .key("panel-art")
            .role("button")
            .focusable(true)
            .on_press(|s: &mut State| s.player.reset_panel());
        let toggle = toggle
            .opacity(motion.lift)
            .opacity_motion(rune::Spring::NONE);
        layout.panel_info(image, title, artist, toggle, motion.lift)
    } else {
        layout.player_info(title, artist, toggle)
    };
    // Keep the song's header mounted while only the listening content changes.
    if s.player.panel != Panel::Cover {
        info = info.key(format!("queue-{selected}"));
        if s.player.panel == Panel::Queue
            && s.settings.player_view == PlayerView::Fullscreen
            && s.settings.hide_controls_panel
            && s.player.queue_playlist.is_none()
        {
            let source = format!("{} {}", strings.playing_from, s.queue_source());
            info = info.child(
                Layout::player_text(&source, 14. * layout.scale, 500., layout.secondary)
                    .key("queue-source")
                    .pt(6.)
                    .wrap_anywhere()
                    .max_lines(2),
            );
        }
    }
    if s.player.rating_open {
        info = info.child(rating_picker(s, selected, layout, strings, true));
    } else if s.player.timer_open {
        info = info.child(actions::timer_choices(s, layout, strings, width));
    }
    if s.status == Status::Failed {
        info = info.child(label(
            strings.failed,
            14.0 * layout.scale,
            550.0,
            layout.accent,
        ));
    }
    let panels = if s.plain_player() {
        col()
            .w_full()
            .child(actions::queue_handle(s, layout, strings))
    } else if motion.railed {
        el().h(0.)
    } else {
        utilities(s, layout, strings, width)
    };
    // On the full-screen cover keep the current cue when paused. The lyric
    // strip has its own fixed height so the seek bar never follows the words.
    let preview = (show_preview && (fullscreen || s.status.active() || s.player.preview.is_some()))
        .then(|| {
            let position = s.player.preview.unwrap_or_else(|| s.player.elapsed());
            let preview = super::lyrics::preview(s, layout, strings, position)
                .h(PREVIEW_HEIGHT)
                .on_press(|s: &mut State| {
                    s.player.reset_panel();
                    s.player.panel = Panel::Lyrics;
                });
            el().key(format!("preview-{selected}"))
                .w_full()
                .mount_whole()
                .transition(rune::Transition::none())
                .child(preview)
        });
    if alternate {
        let play = if fullscreen {
            visuals::transport(s, layout, strings, width)
        } else {
            actions::transport(s, layout, strings, width)
        };
        let face = info
            .gap(if roomy_title || wide_record { 12. } else { 0. })
            .children(preview)
            .child(timeline(s, layout, strings, width, &motion).key("timeline"))
            .child(play.key("transport").mt(10.))
            .opacity(motion.title)
            .opacity_motion(rune::Spring::NONE);
        return (
            face,
            panels
                .key("utilities")
                .mt(14.)
                .opacity(motion.controls)
                .opacity_motion(rune::Spring::NONE),
        );
    }
    let relaxed = motion.relaxed;
    let (top, spacing, utility_gap) = if relaxed {
        (16., 24., 20.)
    } else if panel_header && width < 180. * layout.scale {
        // Make room for the second transport row on narrow, large-text phones.
        (4., 6., 4.)
    } else {
        (12., 16., 12.)
    };
    let transport = actions::transport(s, layout, strings, width);
    let mut playback = col().w(width);
    if let Some(preview) = preview {
        playback = playback.child(preview);
    } else {
        playback = playback.pt(top);
    }
    let playback = playback
        .child(timeline(s, layout, strings, width, &motion).key("timeline"))
        .child(transport.key("transport").mt(spacing))
        .child(panels.key("utilities").mt(utility_gap));
    (
        info.opacity(motion.title)
            .opacity_motion(rune::Spring::NONE),
        playback
            .opacity(motion.controls)
            .opacity_motion(rune::Spring::NONE),
    )
}

/// The title bar follows the same frame as the moving sheet, including reversals.
pub(super) struct SheetHeader {
    pub top: f32,
    pub primary: Color,
    pub accent: Color,
}

// The sheet drives the fade directly. On Android fade individual paints
// during travel to avoid a resizing offscreen target for each group.
// At zero keep Rune's opacity so invisible controls stay out of hit testing.
pub(super) fn sheet_fade(element: El, alpha: f32) -> El {
    let element = if cfg!(target_os = "android") && alpha > 0. && alpha < 1. {
        element.dim(alpha)
    } else {
        element.opacity(alpha)
    };
    element.opacity_motion(rune::Spring::NONE)
}

pub(super) fn sheet(
    s: &State,
    cx: &mut Cx<State>,
    dock: DockLayout,
    strings: &'static Strings,
    leading: f32,
    travel: f32,
    progress: f32,
) -> (El, SheetHeader) {
    let layout = dock.layout;
    let [top, right, bottom, left] = crate::safe_area(cx);
    let width = cx.window_width() - left - right;
    let top = if s.player.panel == Panel::Lyrics && width >= WIDE {
        top + (cx.window_height() - 420.).clamp(0., 12.)
    } else {
        top
    };
    let viewport = cx.window_height() - top - bottom - 48.;
    let relaxed = viewport > 600. && layout.scale <= 1.3;
    let footer = if viewport > 600. { 16. } else { 12. };
    let height = viewport - footer;
    let mut tokens = layout.tokens();
    tokens.dock = dock.mini_theme();
    let cover_id = s.cover_id(s.selected);
    let view = if s.player.panel == Panel::Cover {
        s.settings.player_view
    } else {
        PlayerView::Classic
    };
    let alternate = view != PlayerView::Classic;
    // The turntable needs room. Without it the usual record takes its place.
    let vinyl = matches!(view, PlayerView::Vinyl | PlayerView::Turntable);
    let fullscreen = view == PlayerView::Fullscreen;
    let fluid = view == PlayerView::Fluid;
    let focused = fluid && s.player.fluid.expanded;
    let reduced = cx.is_reduced_motion();
    let hidden = crate::desktop::hides_player(s, cx);
    let full_bleed = !alternate && s.settings.artwork == super::settings::ArtworkStyle::FullBleed;
    let stage = landscape::Stage::new(
        s,
        layout,
        [top, bottom + footer, left],
        crate::desktop::bar_height(cx),
        width,
        height,
    );
    let lyric_view = s.settings.lyric_view;
    let listening = s.player.panel == Panel::Lyrics;
    let centered = listening && lyric_view.centered();
    let showing_panel = s.player.panel != Panel::Cover;
    // A window has room for the tools at its edge, away from the song.
    let railed = width >= ROOMY && height >= 430. && stage.is_none() && !s.plain_player();
    let edge_room = if railed { 116. } else { 0. };
    let compact_art = listening
        && !railed
        && stage.is_none()
        && matches!(lyric_view, LyricView::Card | LyricView::Backdrop);
    let wide = width >= WIDE && !centered && !compact_art;
    // Keep the header gap outside the scroll viewport, and the progress
    // arc (7 dp beyond the record plus half a 3 dp stroke) inside it.
    let (record_gap, rim) = if stage.is_none() && !wide && s.centered_record_rating() {
        (RECORD_GAP, 9.)
    } else {
        (0., 0.)
    };
    let record_inset = record_gap + rim;
    let height = height - record_inset;
    let arrangement = if railed && listening && lyric_view.custom_art() {
        lyric_view
    } else {
        LyricView::Cover
    };
    let backdrop = listening
        && (lyric_view.animated()
            || ((compact_art || railed) && lyric_view == LyricView::Backdrop));
    let compact_card = compact_art && lyric_view == LyricView::Card;
    let hero = tokens.player.immersive && full_bleed && !wide && !showing_panel;
    let palette = if hero {
        art::hero_palette(cover_id)
    } else {
        art::palette(cover_id)
    };
    let colors = layout.style.sheet_colors(palette, layout.dark, hero);
    let mut layout = Layout {
        player_blur: if !s.pages.covers_player() || crate::desktop::behind_player(s) {
            dock.blur
        } else {
            0.
        },
        background: Color::srgb(colors.base),
        primary: Color::srgb(colors.primary),
        secondary: Color::srgb(colors.secondary),
        accent: Color::srgb(colors.accent),
        ..layout
    };
    let movie = if fluid {
        None
    } else {
        video::layer(s, cx, progress)
    };
    let video_controls = movie.is_some();
    let turntable = stage.as_ref().is_some_and(landscape::Stage::dark);
    if alternate || turntable || backdrop || movie.is_some() {
        layout.dark = true;
        layout.primary = Color::WHITE;
        layout.secondary = Color::WHITE.alpha(0.83);
        layout.accent = Color::srgb(palette.surface_colors(true).accent);
        layout.background = if turntable {
            Color::srgb(palette.vinyl_colors()[2]).mix(Color::BLACK, 0.8)
        } else {
            Color::srgb(colors.base).mix(Color::BLACK, 0.76)
        };
    }
    let mut tint = Color::srgb(colors.top);
    // A wide player keeps its wallpaper. A sideways phone can still show
    // the dark turntable behind the queue even when the app theme is light.
    let queue_background = !wide && s.player.panel == Panel::Queue && !turntable && !video_controls;
    if queue_background {
        let sheet = dock.layout.song_sheet(cover_id);
        tint = sheet.background;
        layout = Layout {
            background: sheet.queue_base(),
            dark: sheet.dark,
            primary: sheet.primary,
            secondary: sheet.secondary,
            accent: sheet.accent,
            ..layout
        };
    }
    let bg = layout.background;
    let split_panel = wide && showing_panel;
    let gap = if split_panel && listening {
        (width * 0.075).clamp(40., 136.)
    } else if width >= 990. {
        72.
    } else {
        40.
    };
    let available = width - 56. - gap - edge_room;
    // The card's cover and the column beside it.
    let card = (height - 60.).min(width * 0.40).min(560.);
    let card_column = (width - edge_room - 48. - card).min(480.);
    let pane = if arrangement == LyricView::Card {
        card_column - 56.
    } else if split_panel {
        // As wide as the cover can be, so the artwork, title and controls share both edges.
        let cover = height - 284. - 76. * layout.scale + if railed { 66. } else { 0. };
        (available * 0.43)
            .min(if listening { 480. } else { 380. })
            .min(cover.max(320. * layout.scale))
    } else if wide {
        ((width - 96.0 - edge_room) / 2.0).min(490.0)
    } else {
        (width - 48.0).max(width.min(256.0)).min(480.0)
    };
    let text_width = if centered {
        (width - 48. - edge_room).clamp(pane, 960.)
    } else {
        pane
    };
    // With room to spare, the song sits beside the controls and leaves more verses visible.
    let beside = (width - pane) / 2. - 48.;
    let beside = (centered && lyric_view == LyricView::Verses && beside >= 220. * layout.scale)
        .then_some(beside);
    let stacked_actions = pane < 200. * layout.scale;
    let mut controls = 284.0 + 76.0 * layout.scale;
    // Reserve the same row for the transport on the cover, lyrics and queue.
    if layout.style != crate::Style::Liquid {
        controls += Layout::TRANSPORT_HEIGHT - 60.;
    }
    if beside.is_some() {
        controls -= 88.;
    }
    if railed {
        controls -= 66.;
    }
    if stacked_actions {
        controls += STAR_SIZE;
        if !showing_panel {
            // Both the title and album can take a second line at large text sizes.
            controls += tokens.player.title * layout.scale;
        }
    }
    let picker = if s.player.timer_open {
        actions::timer_height(s, layout, pane)
    } else if s.player.rating_open {
        STAR_SIZE + 4.
    } else {
        0.0
    };
    if actions::stacked_transport(layout, pane) {
        controls += 56.;
    }
    let stacked = actions::stacked_transport(layout, pane) || (fullscreen && pane < 316.);
    let extra = if stacked { 60. } else { 0. };
    let reserved = if s.plain_player() {
        294. + (layout.scale - 1.) * 124.
    } else if fullscreen {
        // Account for two title lines, the glass insets and the utility row.
        374. + (layout.scale - 1.) * 126. + extra
    } else if fluid {
        // Leave room for two lines alongside the sleeve and favorite button.
        370. + (layout.scale - 1.) * 126. + extra
    } else {
        334. + (layout.scale - 1.) * 126. + extra
    };
    let show_preview = if fullscreen {
        !s.plain_player()
            && !video_controls
            && stage.is_none()
            && layout.scale <= 1.3
            && pane >= 256. * layout.scale
            && height - reserved - picker >= 164. + PREVIEW_HEIGHT
            && s.lines()
                .first()
                .is_some_and(|line| line.start_ms.is_some())
    } else {
        !alternate
            && !showing_panel
            && (wide || !tokens.player.immersive)
            && height - controls - picker >= 142. + PREVIEW_HEIGHT
    };
    let preview_height = if show_preview { PREVIEW_HEIGHT } else { 0. };
    let controls = controls + preview_height;
    let side = if alternate && !wide {
        let room = height - picker - reserved - preview_height;
        let limit = if vinyl {
            (width - 64.).min(520.)
        } else {
            width * 1.19
        };
        // On short phones the picker can borrow space from the disc.
        let minimum = if fluid {
            96.
        } else if record_inset > 0. {
            164. - record_inset - picker
        } else {
            164.
        };
        room.max(minimum).min(limit.max(142.))
    } else if vinyl && railed {
        // Keep the progress arc and the tonearm clear of both viewport edges.
        height - 64.
    } else if wide && !showing_panel {
        height.max(142.)
    } else {
        (height - controls - picker).max(142.)
    };
    let side = if alternate && !wide {
        side
    } else {
        side.min(pane)
    };
    let extent = (height - controls - picker + top + 48.0).min(width * 1.32);
    let effects =
        !cx.system_reduced_transparency() && !cx.system_increased_contrast() && !s.settings.opaque;
    let blur_background = effects && dock.blur > 0. && !layout.inline_glass;
    let extent = layout.artwork_extent(extent, width, cx.window_height());
    let immersive = !wide
        && full_bleed
        && s.player.panel == Panel::Cover
        && effects
        && extent >= width * 0.72
        && layout.scale <= 1.2;
    // Material has a hard lower edge. Measure the controls independently of
    // the photo, including wrapped credits and the live lyric preview.
    let material_cover = immersive && layout.style == girabrani_themes::Style::Material;
    let extent = if material_cover {
        let space = cx
            .layout_size("material-player-controls")
            .map_or(side, |[_, controls]| {
                (height - controls - ART_GAP).max(side)
            });
        extent.min(top + 48. + space)
    } else {
        extent
    };
    // Crop the top and bottom on shorter phones, keeping the photo edge-to-edge.
    // SurfaceFit::Fill already crops the square sleeve to the window. Keep
    // both of Material's asymmetric bottom corners inside the viewport.
    let art_width = if material_cover {
        width
    } else {
        extent.max(width)
    };
    // The sheet and mini-player track the same distance, including on reversal.
    let remaining = 1.0 - progress;
    let offset = travel * remaining;
    #[cfg(target_os = "android")]
    if offset <= top * 0.5 && !hidden {
        // The Android icons sit halfway down the status bar. Follow the
        // actual sheet edge even when a drag pauses or reverses.
        s.player
            .dark_header
            .set(immersive || alternate || turntable || tokens.player.immersive);
    }
    let sheet_header = SheetHeader {
        top: offset,
        primary: layout.primary,
        accent: layout.accent,
    };
    if listening
        && s.player.open
        && let Some(scene) = s.player.visualizer
    {
        let visual = crate::lyrics::visualizer::view(s, cx, layout, strings, scene);
        return (
            visual,
            SheetHeader {
                top: 0.,
                primary: Color::WHITE,
                accent: layout.accent,
            },
        );
    }
    let lift = motion::lift(progress);
    let surface = motion::reveal(progress, 0., 0.055);
    let expanded = motion::reveal(progress, 0.20, 0.58);
    let compact = 1. - lift;
    let radius = dock.sheet_radius(progress);
    // The navigation rail and queue are different widths on desktop.
    let margin = leading + dock.inset();
    let mini_width = if dock.cover_only {
        dock.mini_height
    } else {
        dock.width - 2. * dock.inset()
    };
    let inset = margin + tokens.dock.art_inset + if dock.stacked { 8. } else { 0. };
    // Interpolate between the two actual left edges. Recentring a changing
    // width here would swing the cover to the right before it fills the sheet.
    let grow = progress * progress * (2. - progress);
    let reveal = |size: f32| tokens.dock.art_size + (size - tokens.dock.art_size) * grow;
    let art_x = |size: f32| inset + ((width - size) / 2. - inset) * grow;
    let record_rail = vinyl && railed;
    let column_gap = if record_rail { 64. } else { 40. };
    // The 54 px tool rail and its 18 px inset sit outside the two columns.
    let row_x = art_x(side + column_gap + pane + if record_rail { 72. } else { 0. });
    let sleeve = reveal(side);
    let panel_header = !wide && showing_panel;
    // The heading above a panel grows out of the mini player. One below lyrics fades in.
    let below = centered && lyric_view == LyricView::Verses;
    let grows = panel_header && !below && stage.is_none();
    let handoff = if showing_panel { 0.11 } else { 0.23 };
    let ink = if surface < 1. {
        let mini = dock.layout.playback(s).unwrap_or(dock.layout);
        Layout {
            primary: mini.primary.mix(layout.primary, surface),
            secondary: mini.secondary.mix(layout.secondary, surface),
            accent: mini.accent.mix(layout.accent, surface),
            ..layout
        }
    } else {
        layout
    };
    let motion = DetailMotion {
        title: if grows {
            1.
        } else {
            motion::reveal(progress, handoff, handoff + 0.10)
        },
        lift: if grows { lift } else { 1. },
        controls: expanded,
        wave_width: pane + (dock.wave_width().min(pane) - pane) * (1. - expanded),
        relaxed,
        railed,
    };
    let mini_y = (dock.mini_row() - tokens.dock.art_size) * 0.5;
    let body_y = (mini_y - top - 48. - record_inset) * compact;
    let expanded_y = top + 48. + (height - side).max(0.) * 0.5;
    let height = if compact_card {
        // Leave room inside the rounded lower corners for the action row.
        height - 12.
    } else if showing_panel {
        height
    } else if !wide {
        // Reserve the final controls layout throughout the gesture.
        height - (side - sleeve)
    } else {
        (height - offset).max(0.)
    };
    let (body, moving_art) = if focused {
        (fluid::compact(s, layout, strings, width, height), None)
    } else if let Some(stage) = &stage {
        (
            sheet_fade(stage.body(s, layout, strings, cx), expanded),
            None,
        )
    } else {
        let (info, playback) = details(s, ink, strings, pane, motion, panel_header, show_preview);
        let (info, playback) = if fullscreen && !s.settings.hide_controls_panel {
            (
                visuals::glass(info, pane, blur_background, expanded),
                playback,
            )
        } else {
            (info, playback)
        };
        let visual = if arrangement == LyricView::Backdrop {
            el().h(0.)
        } else if wide && showing_panel {
            let side = match arrangement {
                LyricView::Center => (height - controls - picker - 96.).clamp(150., 420.),
                LyricView::Card => card,
                _ => side,
            };
            cover(s, strings, layout, side)
        } else if vinyl {
            let x = if wide {
                0.
            } else {
                art_x(side) - (width - sleeve) / 2.
            };
            visuals::record(s, strings, sleeve, grow, reduced, wide, hidden)
                .offset(x, 0.)
                .offset_motion(rune::Spring::NONE)
        } else if fluid {
            el().size(if wide { sleeve } else { pane }, sleeve)
                .key("cover-area")
                .on_press(|s: &mut State| s.player.fluid.expanded = true)
        } else if fullscreen || immersive {
            el().size(pane, sleeve).key("cover-area")
        } else if !showing_panel {
            cover(s, strings, layout, sleeve)
                .corners(
                    tokens
                        .dock
                        .art_corners
                        .map(|corner| corner + (tokens.player.radius - corner) * grow),
                )
                .offset(
                    if wide {
                        0.
                    } else {
                        art_x(side) - (width - sleeve) / 2.
                    },
                    0.0,
                )
                .offset_motion(rune::Spring::NONE)
        } else {
            let minimum = if listening {
                // Two wrapped lines at the user's lyric size, plus row padding.
                (92. * layout.scale * s.settings.lyric_scale() + 12.).max(166.)
            } else {
                166.
            };
            // The fullscreen queue can add a two-line source below the title.
            // Measure just that row, including its padding, independent of the sheet lift.
            let source = if listening {
                0.
            } else {
                cx.layout_with("queue-source", |[_, _, _, h]| h)
                    .unwrap_or_default()
            };
            let panel_height = (height - controls - picker - source).max(minimum);
            if compact_card {
                super::lyrics::current(
                    s,
                    layout,
                    strings,
                    [text_width, panel_height],
                    s.lyric_effects(cx),
                )
                .key("lyrics-panel")
            } else {
                media(s, layout, strings, text_width, panel_height, cx)
            }
        };
        // The immersive artwork sits behind the scrolling body. Its spacer is the hit target.
        let visual = if wide && !alternate && !backdrop && !reduced && progress == 1. {
            visual
                .matched("listening-cover")
                .matched_motion(crate::look::PANEL_SWITCH)
        } else {
            visual
        };
        let visual = if !panel_header && progress >= 0.99 {
            cover_gestures(visual, vinyl && !showing_panel)
        } else {
            visual
        };
        // The full-size controls impose a minimum row height even when the sheet
        // has almost closed. Let the moving sleeve follow the two real endpoints
        // outside that scroll view, keeping its space in the row for the title.
        let (visual, moving_art) = if wide && !showing_panel && progress < 1. {
            let x = left + row_x;
            let y = mini_y + (expanded_y - mini_y) * grow;
            let moving = visual
                .absolute(x, y)
                .transition(rune::Transition::none())
                .inert();
            (el().size(sleeve, sleeve), Some(moving))
        } else {
            (visual, None)
        };
        let main = if panel_header {
            let playback = playback.w(pane).self_center();
            let (above, playback) = if let Some(side) = beside {
                let controls = row()
                    .self_center()
                    .gap(24.)
                    .center_y()
                    .child(info.w(side))
                    .child(playback)
                    .child(el().w(side));
                (None, controls)
            } else if below {
                let info = info.w(pane).self_center().mb(8.);
                (None, col().w_full().child(info).child(playback))
            } else {
                let info = info
                    .w(pane)
                    .self_center()
                    .mt(12. * lift)
                    .offset((inset - (width - pane) / 2.) * compact, 0.)
                    .offset_motion(rune::Spring::NONE);
                (Some(info), playback)
            };
            let panel = col()
                .w(if beside.is_some() {
                    width - 48.
                } else {
                    text_width
                })
                .min_h(height)
                .children(above)
                .child(
                    col()
                        .key("panel-content")
                        .opacity(lift)
                        .opacity_motion(rune::Spring::NONE)
                        .w_full()
                        .grow(1.)
                        .center()
                        .child(visual),
                )
                .child(playback);
            if compact_card {
                col()
                    .key("lyrics-card")
                    .px(12.)
                    .pb(12.)
                    .radius(30.)
                    .fill(layout.background.alpha(0.72))
                    .border(1., layout.primary.alpha(0.14))
                    .child(panel)
            } else {
                panel
            }
        } else if wide && fullscreen {
            col()
                .w_full()
                .min_h(height)
                .justify_end()
                .pl((width * 0.06).min(80.))
                .pb(24.)
                .child(visual.absolute(0., 0.).w_full().h_full())
                .child(col().w(pane).child(info).child(playback))
        } else if wide && !showing_panel {
            let mut details = col().w(pane).child(info).child(playback);
            if railed && relaxed && height > 550. && !s.player.rating_open && !s.player.timer_open {
                details = details.children(actions::upcoming(s, layout, strings));
            }
            let gap = 10. + (column_gap - 10.) * grow;
            let center_x = (width - sleeve - gap - pane) / 2.;
            row()
                .gap(gap)
                .offset(row_x - center_x, 0.)
                .offset_motion(rune::Spring::NONE)
                .child(col().min_h(height).center().child(visual))
                .child(col().min_h(height).center().child(details))
        } else if arrangement == LyricView::Center {
            let verse = super::lyrics::current(
                s,
                layout,
                strings,
                [(width - 48. - edge_room).min(900.), 104.],
                s.lyric_effects(cx),
            );
            col()
                .center()
                .gap(14.)
                .child(visual)
                .child(verse.key("lyrics-panel"))
                .child(col().w(pane).child(info).child(playback))
        } else if arrangement == LyricView::Card {
            // A two-row timer can exceed the spare room in a square card.
            let card_height = card.max((410. + picker).min(height));
            let verse_height = (card_height - 306. - picker).clamp(48., 160.);
            let verse = Layout {
                scale: layout.scale * 0.72,
                ..layout
            };
            let verse = super::lyrics::current(
                s,
                verse,
                strings,
                [pane, verse_height],
                s.lyric_effects(cx),
            );
            let song = col()
                .w(card_column)
                .h(card_height)
                .px(28.)
                .center()
                .gap(if verse_height < 112. { 8. } else { 16. })
                .child(col().w(pane).child(info).child(playback))
                .child(layout.divider(0.))
                .child(verse.key("lyrics-panel"));
            row()
                .center_y()
                .clip_rounded(30.)
                .continuous_corners()
                .fill(layout.background.alpha(0.62))
                .border(1., layout.primary.alpha(0.10))
                .shadow(16., 50., Color::BLACK.alpha(0.30))
                .child(visual.radius(0.).h(card_height))
                .child(song)
        } else if backdrop {
            col()
                .w(pane)
                .h(height)
                .justify_end()
                .pb(26.)
                .child(col().w(pane).child(info).child(playback))
        } else if split_panel {
            // One block with fixed gaps, whatever the window's height.
            col()
                .w(pane)
                .self_center()
                .gap(24.)
                .child(row().w_full().child(visual))
                .child(col().w(pane).child(info).child(playback))
        } else {
            let mut controls = col().w(pane).child(info).child(playback);
            if material_cover {
                controls = controls.key("material-player-controls");
            }
            // The mini sleeve starts at the top of its row. Introduce the
            // player's spare room gradually, otherwise centred artwork jumps
            // down as soon as the sheet takes over on tall screens.
            let slot = col().w_full().center();
            let slot = if alternate || immersive {
                slot.grow(1.)
            } else {
                slot.grow(lift).flex_basis(sleeve).min_h(sleeve)
            };
            col()
                .w(pane)
                .min_h(height)
                .self_center()
                .gap(if alternate { 8. } else { ART_GAP })
                .child(slot.child(visual))
                .child(controls)
        };
        let body = if matches!(arrangement, LyricView::Center | LyricView::Card) {
            col().w_full().min_h(height).center().child(main)
        } else if split_panel {
            let limit = if listening {
                (pane * 1.75).min(760.)
            } else {
                540.
            };
            let panel_width = (available - pane).min(limit);
            let panel = media(
                s,
                layout,
                strings,
                panel_width,
                height.clamp(200.0, if listening { 960. } else { 720. }),
                cx,
            );
            let row = row().w_full().center().gap(gap);
            if arrangement == LyricView::Panorama {
                row.child(panel).child(main)
            } else {
                row.child(main).child(panel)
            }
        } else {
            main.self_center()
        };
        let body = if split_panel {
            body.opacity(motion::reveal(progress, handoff, 0.23))
                .opacity_motion(rune::Spring::NONE)
        } else {
            body
        };
        // Cover and side panel place the transport in different columns. Don't
        // retain a second copy of the controls as the lyrics slide into place.
        let body = if wide {
            let body = body.key(if split_panel {
                format!("listening-layout-{}", arrangement as usize)
            } else if vinyl {
                "vinyl-layout".to_owned()
            } else {
                "cover-layout".to_owned()
            });
            crate::look::entering(body, [0., 0.])
        } else {
            body
        };
        (body, moving_art)
    };
    let bottom_gap = cx.window_height() - travel - dock.mini_height;
    let backdrop_compact = if wide {
        1. - motion::reveal(progress, 0., 0.46)
    } else {
        compact
    };
    let panel_height = cx.window_height() - offset - bottom_gap * backdrop_compact;
    let lower_radius = radius * backdrop_compact;
    let corners = [radius, radius, lower_radius, lower_radius];
    let record_background = cfg!(target_os = "android")
        && (turntable || vinyl)
        && !video_controls
        && !fullscreen
        && !backdrop;
    let mut background = el()
        .absolute((margin + left) * backdrop_compact, 0.)
        .w(cx.window_width() - (cx.window_width() - mini_width) * backdrop_compact)
        .h(panel_height)
        .corners(corners)
        .inert();
    if !record_background {
        background = background.gradient(if immersive { bg } else { tint }, bg);
    }
    if fluid {
        let bounds = if wide {
            [left + (width + side - pane) * 0.5 + 32., cx.window_height()]
        } else {
            [cx.window_width(), top + side + 96.]
        };
        background = background
            .fill(bg)
            .child(fluid::field(s, cx, bounds))
            .child(Layout::artwork_shade(&[
                (0., Color::BLACK.alpha(0.68)),
                (0.22, Color::TRANSPARENT),
            ]));
    } else if let Some(movie) = movie {
        background = background.child(movie);
    } else if listening && lyric_view.animated() {
        background = visuals::backdrop(background, cover_id, false, width, blur_background).child(
            el().absolute(0., 0.)
                .w_full()
                .h_full()
                .fill(Color::BLACK.alpha(0.55)),
        );
    } else if fullscreen && !wide {
        // The moving cover itself fills the sheet, including behind the controls.
        background = background.fill(bg);
    } else if fullscreen || backdrop {
        background = visuals::cover_field(background, &art::fullscreen(s, cx));
        if compact_art {
            // The verses run across the brightest part of the cover in portrait.
            background = background.child(
                el().absolute(0., 0.)
                    .w_full()
                    .h_full()
                    .fill(Color::BLACK.alpha(0.24)),
            );
        }
    } else if alternate || turntable {
        background = visuals::backdrop(
            background,
            cover_id,
            vinyl || turntable,
            width,
            blur_background,
        );
        if turntable && (!record_background || showing_panel) {
            // Verses need a calmer field than a title and a few controls.
            background = background.child(
                el().key("stage-shade")
                    .absolute(0., 0.)
                    .w_full()
                    .h_full()
                    .fill(Color::BLACK)
                    .opacity(if showing_panel { 0.30 } else { 0.08 }),
            );
        }
    } else if effects && !queue_background {
        if split_panel {
            background = layout.player_backdrop(background, s.cover_id(s.selected));
            background = layout.listening_background(background, palette, width, panel_height);
        } else if !immersive {
            background = layout.player_backdrop(background, s.cover_id(s.selected));
        } else {
            background = layout.player_glow(background, palette, width, panel_height);
        }
    }
    // A rounded ancestor forces Rune to rasterize the rotating groove into a
    // disc-sized layer. In portrait the turntable sits below the header, so
    // only the background reaches the rounded corners.
    let clip_background = cfg!(target_os = "android")
        && turntable
        && stage.as_ref().is_some_and(|stage| stage.tall)
        && !video_controls;
    // A single radial paint already respects the background's own corners.
    if clip_background && (!record_background || showing_panel) {
        background = background.clip_corners(corners);
    }
    // At rest the platter and its shadow can share the opaque background's
    // texture. As soon as the sheet moves, the record travels independently.
    let platter = if clip_background
        && record_background
        && progress == 1.
        && !showing_panel
        && crate::navigation::cache_backdrop(cx)
    {
        stage.as_ref().and_then(|stage| stage.stationary_platter(s))
    } else {
        None
    };
    let cached_platter = platter.is_some();
    if let Some(platter) = platter {
        background = background.child(platter).clip_x().cache();
    } else if showing_panel
        && progress == 1.
        && !video_controls
        && !fluid
        && !backdrop
        && crate::navigation::cache_backdrop(cx)
    {
        // Only the wallpaper stays still. Keep scrolling rows, timed words
        // and the live queue outside this layer, even during playback.
        background = background.cache();
    }
    let mut root = col()
        .key("now-playing")
        // The gesture drives the whole sheet, including the background fade.
        .mount_whole()
        .transition(rune::Transition::none())
        .offset(0.0, offset)
        .offset_motion(rune::Spring::NONE)
        .radius(radius)
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .pt(top)
        .pb(bottom + footer)
        .pl(left)
        .pr(right)
        .child(sheet_fade(background, surface));
    root = if clip_background {
        root.clip_y()
    } else {
        root.clip_rounded(radius)
    };
    if video_controls {
        // Windows can resize a frame after the controls reappear. Follow
        // that viewport immediately, keeping the explicit fades and zoom.
        root = root.motion(rune::Spring::NONE);
    }
    if s.player.video.watching(s.selected) && s.player.open {
        return (video::cinema(root, strings), sheet_header);
    }
    if fullscreen && !wide {
        // Grow out of the mini sleeve to the window edges, beyond the safe area.
        let x = (left + inset) * (1. - grow);
        root = root.child(
            artwork(s, strings, reveal(cx.window_width()))
                .pixels_fit(&art::fullscreen(s, cx), rune::SurfaceFit::Fill)
                .h(reveal(cx.window_height()))
                .absolute(x, mini_y * compact)
                .corners(tokens.dock.art_corners.map(|v| v * (1. - grow)))
                .inert(),
        );
    } else if immersive {
        let extent = reveal(extent);
        let x = left + art_x(art_width);
        let art_width = reveal(art_width);
        let (corners, fade) = layout.sleeve_shape(tokens.dock.art_corners, grow);
        let fade = extent * fade * grow;
        root = root
            .child(
                el().size(art_width, extent)
                    .absolute(x, mini_y * compact)
                    .clip_fade(0., 0., 0., fade)
                    .child(artwork(s, strings, extent).w(art_width).corners(corners))
                    .child(layout.cover_fade(bg, progress)),
            )
            .child(
                layout
                    .cover_header(palette.header_scrim, extent, top)
                    .w_full()
                    .transition(rune::Transition::none())
                    .opacity(expanded)
                    .opacity_motion(rune::Spring::NONE)
                    .absolute(0.0, 0.0)
                    .inert(),
            );
    }
    if fullscreen && (!wide || s.settings.hide_controls_panel) {
        // Shade the system icons and controls while keeping the artwork visible.
        let plain = s.settings.hide_controls_panel;
        let controls_start = ((top + side + 48.) / cx.window_height()).min(0.88);
        root = root.child(sheet_fade(
            Layout::artwork_shade(&[
                (0., Color::BLACK.alpha(0.48)),
                (0.16, Color::TRANSPARENT),
                (controls_start * 0.7, Color::TRANSPARENT),
                (
                    controls_start,
                    Color::BLACK.alpha(if plain { 0.62 } else { 0.12 }),
                ),
                (1., Color::BLACK.alpha(0.62)),
            ]),
            expanded,
        ));
    }
    let controls = |element, header| {
        if video_controls {
            video::foreground(element, header)
        } else {
            element
        }
    };
    if let Some(stage) = &stage {
        // Keep the platter and arm mounted through reversals. Draw the fine
        // groove as the sheet settles, after the record has slid into place.
        let groove = if cfg!(target_os = "android") {
            motion::reveal(progress, 0.95, 0.999)
        } else {
            1.
        };
        let motion = visuals::RecordMotion {
            reduced,
            hidden,
            groove_reveal: groove,
            cached_platter,
        };
        for part in stage.backdrop(s, layout, strings, motion, expanded) {
            let part = if cfg!(target_os = "android") && expanded == 0. {
                part.hidden(true)
            } else {
                part
            };
            root = root.child(
                sheet_fade(part, expanded)
                    .transition(rune::Transition::opacity())
                    .transition_motion(
                        crate::look::PANEL_SWITCH,
                        rune::Curve::tween(0.18, rune::Easing::EASE_OUT),
                    ),
            );
        }
    }
    let header = header(
        s,
        strings,
        layout,
        travel,
        immersive || alternate || stage.is_some(),
        railed,
        cx,
    )
    .key("player-header");
    root = root
        .children(moving_art)
        .child(controls(sheet_fade(header, expanded), true))
        .child(controls(
            {
                let area = col()
                    .key("player-body")
                    .mt(record_gap)
                    .offset(0., body_y)
                    .offset_motion(rune::Spring::NONE)
                    .w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .child(if rim > 0. { body.mt(rim) } else { body });
                // The sideways layout always fits, and its record lies underneath.
                if stage.is_some() {
                    area
                } else {
                    area.scroll(ScrollSpec {
                        stick_bottom: false,
                    })
                }
            },
            false,
        ));
    if railed && !focused && !s.player.video.watching(s.selected) {
        // Centered against the window's edge, whatever the song's layout.
        root = root.child(controls(
            col()
                .key("player-rail")
                .pin(None, Some(top), Some(right + 24.), Some(bottom))
                .justify_center()
                .child(actions::rail(s, layout, strings))
                .opacity(expanded)
                .opacity_motion(rune::Spring::NONE),
            false,
        ));
    }
    // The turntable fades in as a whole, without a growing album sleeve.
    // Keep the compact controls legible until the record has appeared.
    let mini = if stage.is_some() && !wide {
        1. - motion::reveal(progress, 0.20, 0.41)
    } else {
        1. - motion::reveal(progress, handoff * 0.60, handoff)
    };
    if mini > 0. && dock.mini_height > 0. {
        let edge = if showing_panel || stage.is_some() {
            inset + tokens.dock.art_size
        } else if fullscreen && !wide {
            (left + inset) * (1. - grow) - left + reveal(cx.window_width())
        } else if immersive {
            art_x(art_width) + reveal(art_width)
        } else if wide {
            row_x + sleeve
        } else {
            art_x(side) + sleeve
        };
        if split_panel || below || stage.is_some() || fluid {
            root = root.child(
                artwork(s, strings, tokens.dock.art_size)
                    .key("lifted-art")
                    .absolute(left + inset, mini_y)
                    .corners(tokens.dock.art_corners)
                    .transition(rune::Transition::none())
                    .opacity(mini)
                    .opacity_motion(rune::Spring::NONE)
                    .inert(),
            );
        }
        if !dock.cover_only {
            let transport = super::controls::lifted_transport(
                s,
                DockLayout {
                    layout: ink,
                    ..dock
                },
                strings,
                edge - margin,
                grows,
            )
            .key("lifted-transport")
            .w(mini_width)
            .absolute(left + margin, 0.)
            .transition(rune::Transition::none());
            root = root.child(sheet_fade(transport, mini));
        }
    }
    if !s.player.open {
        return (root.inert(), sheet_header);
    }
    if s.player.video.editing {
        root = root.child(video::editor(s, cx, dock.layout, strings));
    }
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    let root = crate::dropped::target(root);
    let root = root
        .modal(false, |s: &mut State| s.player.back())
        .focus_return("expand")
        .on_back_gesture(|s: &mut State, event, _| {
            if event == BackGestureEvent::Committed {
                s.player.back();
            }
            true
        });
    (root, sheet_header)
}

#[cfg(test)]
mod lyric_view_tests {
    use super::*;

    #[test]
    fn lyric_edge_blur_follows_the_blur_setting_independently_of_motion() {
        let view = |s: &State, cx: &mut Cx<State>| {
            let layout = crate::appearance(s, cx).0;
            let fade = layout.verse_fade(600.);
            let plain = rune::ScrollFade::strength(64.);
            el().size(48., 48.)
                .key(if fade == plain { "plain" } else { "blurred" })
        };
        let mut rt = rune::Runtime::new(State::default(), view, (390., 844.), rune::Env::default());
        for reduced in [false, true] {
            for (blur, expected) in [(0, "plain"), (2, "blurred")] {
                rt.update(move |s, _| {
                    s.restore(&[("blur".into(), rune::rune_json::Value::Int(blur))].into());
                    s.style = girabrani_themes::Style::Liquid;
                    s.settings.reduce_motion = reduced;
                });
                rt.frame(0.016);
                assert!(
                    rt.find(expected).is_some(),
                    "blur={blur}, reduced={reduced}"
                );
            }
        }
    }

    #[test]
    fn fullscreen_lyric_preview_keeps_the_seek_bar_still_and_opens_the_words() {
        use crate::tests::{album_runtime, tap};
        for (width, height) in [(390., 844.), (1200., 800.)] {
            let mut rt = album_runtime(width, height, 1.);
            rt.update(|s, tx| {
                tx.instant();
                s.settings.player_view = PlayerView::Fullscreen;
                s.settings.hide_format = true;
                s.settings.offset_ms = 0;
                s.lyrics[1].replace(girabrani_lyrics::read_document(
                    b"[00:00]Short cue\n[00:04]A much longer second cue that goes past the edge of the controls".as_slice(),
                ));
                s.sync_playback(1, Status::Paused, 1200);
                s.player.expand();
            });
            rt.frame(0.016);
            assert!(rt.find("audio-format").is_none());
            assert!(
                rt.elements()
                    .iter()
                    .any(|e| e.text.as_deref() == Some("Short cue"))
            );
            let seek = rt.find("seek").unwrap();
            let play = rt.find("player-play").unwrap();
            assert!(rt.find("lyric-preview").unwrap().1 < seek.1);
            rt.update(|s, _| s.sync_playback(1, Status::Playing, 6000));
            rt.frame(0.016);
            assert!(rt.elements().iter().any(|e| {
                e.text
                    .as_deref()
                    .is_some_and(|line| line.starts_with("A much longer"))
            }));
            assert_eq!(rt.find("seek"), Some(seek));
            assert_eq!(rt.find("player-play"), Some(play));
            tap(&mut rt, "lyric-preview");
            assert!(rt.find("lyrics-panel").is_some());
            assert!(rt.find("lyric-preview").is_none());
            assert!(rt.find("player-play").is_some());
            assert_eq!(rt.state.selected, 1);
        }
    }

    #[test]
    fn fullscreen_preview_respects_space_minimal_controls_and_untimed_lyrics() {
        use crate::tests::album_runtime;
        for (width, height, scale, plain) in [
            (320., 568., 1., false),
            (393., 852., 2., false),
            (393., 852., 1., true),
        ] {
            let mut rt = album_runtime(width, height, scale);
            rt.update(move |s, _| {
                s.settings.player_view = PlayerView::Fullscreen;
                s.settings.hide_controls_panel = plain;
                s.lyrics[1].replace(girabrani_lyrics::read_document(
                    b"[00:00]A timed line".as_slice(),
                ));
                s.sync_playback(1, Status::Playing, 1200);
                s.player.expand();
            });
            rt.frame(0.016);
            assert!(rt.panic_report().is_none());
            assert!(rt.find("lyric-preview").is_none());
        }
        let mut rt = album_runtime(390., 844., 1.);
        rt.update(|s, _| {
            s.settings.player_view = PlayerView::Fullscreen;
            s.lyrics[1].replace(girabrani_lyrics::read_document(b"Plain text".as_slice()));
            s.sync_playback(1, Status::Playing, 1200);
            s.player.expand();
        });
        rt.frame(0.016);
        assert!(rt.find("lyric-preview").is_none());
        assert!(rt.find("audio-format").is_some());
    }

    #[test]
    fn grooves_light_follows_the_rim_across_verse_changes() {
        let mut state = State {
            library_ready: true,
            ..State::default()
        };
        state.lyrics_scene(crate::Style::Liquid);
        state.settings.lyric_view = LyricView::Grooves;
        state.settings.offset_ms = 0;
        let cues = "[00:00]One <00:00.50>two <00:01.00>three\n[00:02]Four\n[00:03]Five";
        state.lyrics[0].replace(girabrani_lyrics::read_document(cues.as_bytes()));
        state.player.position_ms = 0;
        let mut rt = rune::Runtime::new(state, crate::view, (1920., 1080.), rune::Env::default());
        rt.set_system_reduced_motion(false);
        for _ in 0..15 {
            rt.frame(0.08);
        }
        let [x, y, side, _] = rt.presented("lyrics-record").unwrap().0;
        let mut previous = 0_f32;
        let mut rotation = 0.;
        let mut previous_step = 0.;
        for frame in 0..=180 {
            rt.update(move |s, _| s.player.position_ms = frame * 1000 / 60);
            rt.frame(1. / 60.);
            let [left, top, w, h] = rt.presented("lyrics-light").unwrap().0;
            let dx = left + w / 2. - (x + side / 2.);
            let dy = top + h / 2. - (y + side / 2.);
            let angle = dx.atan2(-dy);
            let delta = angle - previous;
            let step = delta.sin().atan2(delta.cos());
            assert!(
                (dx.hypot(dy) - side * 0.47).abs() < 1.,
                "frame {frame}: {dx}, {dy}, {side}"
            );
            assert!((-0.001..0.16).contains(&step), "frame {frame}: {step}");
            rotation += step;
            if frame == 120 || frame == 180 {
                let turns = if frame == 120 { 1. } else { 2. };
                assert!((rotation - turns * std::f32::consts::TAU).abs() < 0.001);
            }
            if frame == 121 {
                assert!((step - previous_step).abs() < 0.02);
            }
            previous_step = step;
            previous = angle;
        }
        rt.update(|s, _| s.player.preview = Some(500));
        rt.frame(1. / 60.);
        let (light_x, light_y) = rt.find("lyrics-light").unwrap();
        assert!((light_x - (x + side * 0.97)).abs() < 1.);
        assert!((light_y - (y + side * 0.5)).abs() < 1.);
        rt.update(|s, _| s.settings.reduce_motion = true);
        rt.frame(1. / 60.);
        assert!(rt.find("lyrics-light").is_none());
    }

    #[test]
    fn lyrics_drive_display_frames_only_while_visible_and_moving() {
        let mut state = State {
            library_ready: true,
            catalog: girabrani_library::Catalog::album(),
            status: Status::Playing,
            ..State::default()
        };
        state.lyrics[0].replace(Some((
            "test.lrc".into(),
            girabrani_lyrics::read(b"[00:01]<00:01>First<00:02>\n[00:04]Last".as_slice()).unwrap(),
        )));
        state.player.open = true;
        state.player.panel = Panel::Lyrics;
        state.player.position_ms = 1500;
        state.settings.offset_ms = 0;
        state.settings.line_only = false;
        let mut rt = rune::Runtime::new(state, crate::view, (390., 840.), rune::Env::default());
        rt.set_system_reduced_motion(false);
        let check = |rt: &mut rune::Runtime<State>, expected| {
            rt.frame(1. / 120.);
            assert!(rt.panic_report().is_none());
            assert_eq!(rt.state.player.scene_moving.get(), expected);
            assert_eq!(rt.state.player.frame_driver(1.).is_some(), expected);
        };
        check(&mut rt, true);
        // The simulated playhead is stationary. Let the initial transitions settle
        // to confirm the display still has a driver for the next lyric frame.
        for _ in 0..160 {
            rt.frame(1. / 120.);
        }
        assert!(rt.animating());
        rt.update(|s, _| s.settings.offset_ms = 2000);
        check(&mut rt, false);
        rt.update(|s, _| s.settings.offset_ms = 0);
        check(&mut rt, true);
        rt.update(|s, _| s.player.position_ms = 2400);
        check(&mut rt, false);
        rt.update(|s, _| {
            s.settings.lyric_view = LyricView::Echo;
            s.player.position_ms = 4900;
        });
        check(&mut rt, true);
        rt.update(|s, _| s.player.position_ms = 9000);
        check(&mut rt, false);
        rt.update(|s, _| s.player.visualizer = Some(LyricView::Grooves));
        check(&mut rt, true);
        rt.update(|s, _| s.player.preview = Some(1500));
        check(&mut rt, false);
        rt.update(|s, _| {
            s.player.preview = None;
            s.status = Status::Paused;
        });
        check(&mut rt, false);
        rt.update(|s, _| {
            s.status = Status::Playing;
            s.settings.reduce_motion = true;
        });
        check(&mut rt, false);
        rt.update(|s, tx| {
            s.settings.reduce_motion = false;
            s.player.visualizer = None;
            s.player.position_ms = 4900;
            s.show(crate::pages::Route::Eq, tx);
        });
        check(&mut rt, false);
    }

    #[test]
    fn lyric_views_change_from_the_player_and_are_remembered() {
        use crate::view;
        for size in [(430., 840.), (1200., 800.)] {
            let mut state = State {
                library_ready: true,
                ..State::default()
            };
            state.catalog = girabrani_library::Catalog::album();
            state.player.open = true;
            state.player.panel = Panel::Lyrics;
            let mut rt = rune::Runtime::new(state, view, size, rune::Env::default());
            let settle = |rt: &mut rune::Runtime<State>| {
                (0..60).for_each(|_| {
                    rt.frame(0.016);
                })
            };
            settle(&mut rt);
            assert!(rt.find("lyrics-list").is_some());
            let tap = |rt: &mut rune::Runtime<State>, key: &str| {
                let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
                rt.touch(1, rune::TouchPhase::Started, x, y, 0.);
                rt.touch(1, rune::TouchPhase::Ended, x, y, 0.05);
                settle(rt);
            };
            // A full-window composition is temporary. Cycling it and leaving
            // must restore the chosen lyrics layout and keep the same song.
            let song = rt.state.selected;
            tap(&mut rt, "open-visualizer");
            assert!(rt.find("visualizer-seek").is_none());
            tap(&mut rt, "visualizer-canvas");
            assert!(rt.find("visualizer-seek").is_some());
            tap(&mut rt, "next-visualizer");
            assert!(rt.state.player.visualizer == Some(LyricView::Eclipse));
            tap(&mut rt, "exit-visualizer");
            assert!(rt.find("lyrics-list").is_some());
            assert_eq!(rt.state.selected, song);
            assert!(rt.state.settings.lyric_view == LyricView::Cover);
            for (expected, cinema) in [
                (LyricView::Verses, false),
                (LyricView::Cinema, true),
                (LyricView::Card, true),
                (LyricView::Backdrop, false),
                (LyricView::Grooves, false),
                (LyricView::Prism, false),
                (LyricView::Echo, false),
                (LyricView::Tide, false),
                (LyricView::Spotlight, false),
                (LyricView::Eclipse, false),
                (LyricView::Film, false),
                (LyricView::Sunburst, false),
                (LyricView::Cover, false),
            ] {
                tap(&mut rt, "lyric-view");
                // Only a window offers the arrangements that need its width.
                assert_eq!(rt.find("lyric-view-3").is_some(), size.0 >= ROOMY);
                assert_eq!(rt.find("lyric-view-4").is_some(), size.0 >= ROOMY);
                tap(&mut rt, &format!("lyric-view-{}", expected as usize));
                assert!(rt.state.settings.lyric_view == expected);
                assert_eq!(
                    rt.find("lyrics-card").is_some(),
                    expected == LyricView::Card && size.0 < ROOMY
                );
                assert_eq!(rt.find("cinema-0").is_some(), cinema);
                assert_eq!(rt.find("display-line-0").is_some(), expected.animated());
                assert_eq!(
                    rt.find("lyrics-list").is_some(),
                    !cinema && !expected.animated()
                );
                assert!(rt.find("favorite").is_some());
                let mut restored = State::default();
                restored.restore(&rt.state.snapshot());
                assert!(restored.settings.lyric_view == expected);
            }
        }
    }

    #[test]
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    fn every_arrangement_keeps_the_song_its_verse_and_the_tools_on_screen() {
        use crate::settings::LYRIC_VIEWS;
        for size in [(920., 620.), (1280., 820.), (1920., 1080.)] {
            // Material has the largest keys and the tallest header.
            for style in [
                girabrani_themes::Style::Liquid,
                girabrani_themes::Style::Material,
            ] {
                let mut state = State {
                    library_ready: true,
                    style,
                    ..State::default()
                };
                state.catalog = girabrani_library::Catalog::album();
                state.settings.player_view = PlayerView::Classic;
                state.player.open = true;
                state.player.panel = Panel::Lyrics;
                state.sync_playback(0, Status::Paused, 5_000);
                let mut rt = rune::Runtime::new(state, crate::view, size, rune::Env::default());
                for &view in LYRIC_VIEWS {
                    rt.update(move |s, _| s.settings.lyric_view = view);
                    (0..12).for_each(|_| {
                        rt.frame(0.08);
                    });
                    for key in [
                        "player-play",
                        "seek",
                        "favorite",
                        "lyrics-panel",
                        "lyrics",
                        "queue",
                        "player-actions",
                        "lyric-view",
                        "collapse",
                    ] {
                        let [x, y, w, h] = rt.presented(key).expect(key).0;
                        assert!(
                            x >= -1. && y >= -1. && x + w <= size.0 + 1. && y + h <= size.1 + 1.,
                            "{key} in {} at {size:?}: {x} {y} {w} {h}",
                            view as usize
                        );
                    }
                    // Nothing runs under the tools.
                    let rail = rt.presented("player-rail").unwrap().0;
                    let [x, _, w, _] = rt.presented("lyrics-panel").unwrap().0;
                    assert!(x + w <= rail[0], "{} at {size:?}", view as usize);
                }
            }
        }
    }

    #[test]
    fn japanese_lyrics_show_their_reading_until_it_is_turned_off() {
        let mut state = State {
            library_ready: true,
            ..State::default()
        };
        state.catalog = girabrani_library::Catalog::album();
        state.player.open = true;
        state.player.panel = Panel::Lyrics;
        state.sync_playback(0, Status::Paused, 1_000);
        let verses = "[00:00]私は東京へ行く\n[00:09]Hello";
        state.lyrics[0].replace(girabrani_lyrics::read_document(verses.as_bytes()));
        let mut rt = rune::Runtime::new(state, crate::view, (1280., 820.), rune::Env::default());
        let reads = |rt: &rune::Runtime<State>| {
            let elements = rt.elements();
            let mut texts = elements.iter().filter_map(|e| e.text.as_deref());
            texts.any(|text| text == "Watashi wa toukyou e iku")
        };
        // Without the dictionary the song offers it, and closing the offer is remembered.
        rt.frame(0.016);
        assert!(rt.find("get-dictionary").is_some() && !reads(&rt));
        (0..30).for_each(|_| {
            rt.frame(0.016);
        });
        let (x, y) = rt.find("dismiss-dictionary").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        (0..30).for_each(|_| {
            rt.frame(0.016);
        });
        assert!(rt.state.settings.hide_romaji && rt.find("get-dictionary").is_none());
        rt.update(|s, _| {
            s.settings.hide_romaji = false;
            s.dictionary.status = crate::readings::Status::Ready;
            let mut lines = girabrani_lyrics::read_document("[00:00]私は東京へ行く".as_bytes());
            lines.as_mut().unwrap().1[0].reading = Some("Watashi wa toukyou e iku".into());
            s.lyrics[0].replace(lines);
        });
        rt.frame(0.016);
        assert!(reads(&rt));
        (0..30).for_each(|_| {
            rt.frame(0.016);
        });
        let (x, y) = rt.find("romaji").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.016);
        assert!(rt.state.settings.hide_romaji);
        // The old line fades out first.
        (0..30).for_each(|_| {
            rt.frame(0.016);
        });
        assert!(!reads(&rt));
        // Songs without Japanese have nothing to turn off.
        rt.update(|s, _| {
            s.dictionary.status = crate::readings::Status::Missing;
            s.lyrics[0].replace(girabrani_lyrics::read_document(&b"[00:00]Hello"[..]))
        });
        rt.frame(0.016);
        assert!(rt.find("romaji").is_none() && rt.find("get-dictionary").is_none());
    }

    #[test]
    fn spotlight_keeps_its_track_during_word_gaps_and_replaces_lines_immediately() {
        let mut state = State {
            library_ready: true,
            ..State::default()
        };
        state.lyrics_scene(crate::Style::Liquid);
        state.settings.lyric_view = LyricView::Spotlight;
        state.settings.offset_ms = 0;
        let cues = "[00:00]<00:00.10>One <00:00.50><00:00.70>two<00:00.90>\n[00:01]<00:01.10>New <00:01.50>line\n[00:02]End";
        state.lyrics[0].replace(girabrani_lyrics::read_document(cues.as_bytes()));
        state.player.position_ms = 200;
        let mut rt = rune::Runtime::new(state, crate::view, (1920., 1080.), rune::Env::default());
        rt.set_system_reduced_motion(false);
        for _ in 0..15 {
            rt.frame(0.08);
        }
        let track = rt.presented("spotlight-track").unwrap().0;
        for ms in (200..=1300).step_by(16) {
            rt.update(move |s, _| s.player.position_ms = ms);
            rt.frame(0.016);
            let rect = rt.presented("spotlight-track").expect("missing track").0;
            assert!(
                (rect[1] - track[1]).abs() < 1.,
                "{ms}: {rect:?} vs {track:?}"
            );
            assert!(
                !rt.elements()
                    .iter()
                    .any(|item| item.exiting && item.key.as_deref() == Some("display-scroll-0"))
            );
        }
    }

    #[test]
    fn metal_player_samples_the_backdrop_inside_the_rims() {
        let mut state = State {
            library_ready: true,
            ..State::default()
        };
        state.lyrics_scene(crate::Style::Liquid);
        state.settings.metal = true;
        state.settings.lyric_view = LyricView::Spotlight;
        state.lyrics[0].replace(girabrani_lyrics::read_document(b"[00:00]Canto".as_slice()));
        let mut rt = rune::Runtime::new(state, crate::view, (1360., 820.), rune::Env::default());
        rt.set_chrome_insets(rune::ChromeInsets::new(0., 0., 40.));
        rt.set_system_reduced_motion(true);
        rt.frame(0.016);
        let [x, y, w, _] = rt.presented("lyric-glass").unwrap().0;
        assert_eq!((y, x + w), (52., 1336.));
        for opaque in [false, true] {
            rt.update(move |s, _| s.settings.opaque = opaque);
            rt.frame(0.016);
            for key in ["collapse-glass", "lyric-view", "lyrics", "player-play"] {
                let (x, y) = rt.find(key).unwrap();
                let glass = rt.effect_slots().any(|slot| {
                    let [left, top, width, height] = slot.rect;
                    matches!(slot.mark, crate::lens::SURFACE | crate::lens::BUBBLE)
                        && slot.backdrop
                        && (left..=left + width).contains(&x)
                        && (top..=top + height).contains(&y)
                });
                assert_eq!(glass, !opaque, "{key}");
            }
            let selected = rt.presented("lyrics").unwrap().0;
            let selection = rt.effect_slots().any(|slot| {
                slot.mark == crate::lens::BUBBLE && slot.backdrop && slot.rect == selected
            });
            assert_eq!(selection, !opaque);
        }
    }

    #[test]
    fn record_header_uses_glass_at_rest_when_transparency_is_enabled() {
        for opaque in [false, true] {
            let mut state = State {
                library_ready: true,
                style: crate::Style::Liquid,
                catalog: crate::Catalog::album(),
                ..State::default()
            };
            state.settings.opaque = opaque;
            state.settings.player_view = PlayerView::Vinyl;
            state.player.open = true;
            let mut rt =
                rune::Runtime::new(state, crate::view, (1200., 800.), rune::Env::default());
            rt.frame(0.016);
            for key in ["rating", "player-output"] {
                let (x, y) = rt.find(key).unwrap();
                let glass = rt.effect_slots().any(|slot| {
                    let [left, top, width, height] = slot.rect;
                    slot.mark == crate::lens::BUBBLE
                        && slot.backdrop
                        && (left..=left + width).contains(&x)
                        && (top..=top + height).contains(&y)
                });
                assert_eq!(glass, !opaque, "{key}");
            }
        }
    }

    #[test]
    fn lyric_buttons_use_temporary_liquid_lenses_and_persistent_material_glass() {
        for (style, opaque, expected) in [
            // Liquid draws joined lenses instead of blurred surfaces.
            (girabrani_themes::Style::Liquid, false, 0),
            (girabrani_themes::Style::Liquid, true, 0),
            // Collapse, three transport keys and four lyric actions.
            (girabrani_themes::Style::Material, false, 8),
            (girabrani_themes::Style::Material, true, 0),
        ] {
            let mut state = State {
                library_ready: true,
                style,
                ..State::default()
            };
            state.catalog = girabrani_library::Catalog::album();
            state.settings.opaque = opaque;
            state.player.open = true;
            state.player.panel = Panel::Lyrics;
            state.lyrics[0].replace(girabrani_lyrics::read_document(&b"[00:00]Luce"[..]));
            let mut rt =
                rune::Runtime::new(state, crate::view, (1200., 800.), rune::Env::default());
            (0..60).for_each(|_| {
                rt.frame(0.016);
            });
            for key in [
                "lyric-view",
                "open-visualizer",
                "open-lyrics",
                "restore-lyrics",
                "collapse",
            ] {
                assert!(rt.find(key).is_some());
            }
            let glass = rt
                .effect_slots()
                .filter(|slot| slot.mark == crate::lens::SURFACE)
                .count();
            assert_eq!(glass, expected, "{style:?}, opaque={opaque}");
            if style == girabrani_themes::Style::Liquid {
                for (key, count) in [("collapse-glass", 1.), ("lyric-glass", 4.)] {
                    let rect = rt.presented(key).unwrap().0;
                    let joined = rt.effect_slots().any(|slot| {
                        slot.mark == crate::lens::BUBBLE
                            && slot.backdrop
                            && slot.rect == rect
                            && slot.data[2] == -count
                    });
                    assert_eq!(joined, !opaque, "{key}");
                }
            }
            let pressed = |rt: &rune::Runtime<State>| {
                rt.effect_slots()
                    .any(|slot| slot.mark == crate::lens::BUBBLE && slot.data[2] > 0.)
            };
            assert!(!pressed(&rt));
            rt.poll = Some(crate::poll);
            rt.set_system_reduced_motion(false);
            let (x, y) = rt.find("collapse").unwrap();
            rt.pointer_down(x, y);
            rt.frame(0.04);
            rt.frame(0.04);
            assert_eq!(
                pressed(&rt),
                style == girabrani_themes::Style::Liquid && !opaque && crate::lens::INLINE_CONTROLS
            );
        }
    }
}

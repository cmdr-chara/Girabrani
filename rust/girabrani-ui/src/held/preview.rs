//! The first songs of an album or playlist, played one after another like a story.
use super::{Open, Target, enters};
use crate::{Layout, State, Status, art, library, strings::Strings};
use girabrani_library::duration_ms;
use rune::{
    Color, Drag, El, Icon, Live, Phase, Spring, Transition, Tween, Tx, WakeKey, col, el, icon, row,
};
use std::time::Duration;

const WAKE: WakeKey = WakeKey::new(2);
const SONGS: usize = 5;
const EXCERPT_MS: u32 = 15_000;
/// Time to reach the menu before the preview interrupts the music.
const PAUSE: f64 = 0.6;
const SWIPE: f32 = 48.;

macro_rules! speaker {
    ($name:literal, $waves:literal) => {
        Icon {
            name: $name,
            view: 24.,
            body: concat!(
                r#"<path d="M4 9.5v5h3.5L12 18V6L7.5 9.5Z" fill="currentColor"/><path d=""#,
                $waves,
                r#"" fill="none" stroke="currentColor" stroke-linecap="round" stroke-width="2"/>"#
            ),
        }
    };
}
const SOUND: Icon = speaker!("held-sound", "M15 9q2 3 0 6M18 6.5q4 5.5 0 11");
const MUTED: Icon = speaker!("held-muted", "m16 9.5 5 5m0-5-5 5");

/// What the listener was playing before the preview took the output.
struct Interrupted {
    index: usize,
    playing: bool,
    position_ms: u32,
}

pub(super) struct Preview {
    tracks: Vec<usize>,
    at: usize,
    /// When the current excerpt began on the window's clock. `None` while waiting to start.
    began: Option<f64>,
    /// When the first song starts, or the current one ends.
    due: f64,
    ended: bool,
    fill: Tween<f32>,
    offset: Live<[f32; 2]>,
    sounded: bool,
    interrupted: Option<Interrupted>,
}

fn excerpt(track: usize) -> (u32, u32) {
    let whole = duration_ms(track);
    let length = if whole == 0 {
        EXCERPT_MS
    } else {
        whole.min(EXCERPT_MS)
    };
    // Skip the intro of songs long enough to have one.
    let start = (whole / 10 * 3).min(whole.saturating_sub(length));
    (start, length)
}

fn songs(s: &State, target: Target) -> Vec<usize> {
    let mut tracks = target.tracks(s);
    tracks.truncate(SONGS);
    tracks
}

impl Preview {
    pub fn new(s: &State, target: Target, tx: &mut Tx) -> Option<Self> {
        let mut preview = Self::still(s, target)?;
        preview.due = tx.clock() + PAUSE;
        tx.wake_at_key(WAKE, preview.due);
        Some(preview)
    }

    /// The preview before its first song starts.
    pub fn still(s: &State, target: Target) -> Option<Self> {
        if !matches!(
            target,
            Target::Album(_) | Target::List(_) | Target::Replay(_)
        ) {
            return None;
        }
        let tracks = songs(s, target);
        if tracks.is_empty() {
            return None;
        }
        Some(Self {
            tracks,
            at: 0,
            began: None,
            due: f64::INFINITY,
            ended: false,
            fill: Tween::linear(0., 0., Duration::from_millis(1)),
            offset: Live::new([0.; 2]),
            sounded: false,
            interrupted: None,
        })
    }

    pub fn sounded(&self) -> bool {
        self.sounded
    }

    pub fn finish(self, s: &mut State, resume: bool) {
        if !self.sounded {
            return;
        }
        if resume {
            if let Some(before) = self.interrupted {
                s.command(before.index, before.playing, Some(before.position_ms));
            } else {
                s.send_command(self.tracks[self.at], false, Some(0), &[]);
            }
        }
    }
}

fn current(s: &mut State) -> Option<&mut Preview> {
    s.held.open.as_mut()?.preview.as_mut()
}

/// Plays or silences the excerpt on screen, from where its bar is.
fn sound(s: &mut State, now: f64) {
    let muted = s.held.muted;
    let Some(preview) = current(s) else { return };
    let track = preview.tracks[preview.at];
    let Some(began) = preview.began else { return };
    if muted || preview.ended {
        if preview.sounded {
            s.send_command(track, false, None, &[track]);
        }
        return;
    }
    if !std::mem::replace(&mut preview.sounded, true) && s.player.has_session {
        let before = Interrupted {
            index: s.selected,
            playing: s.status.active(),
            position_ms: s.player.elapsed(),
        };
        // Freeze the player where it is. The queue and its position stay untouched.
        s.sync_playback(before.index, Status::Paused, before.position_ms);
        if let Some(preview) = current(s) {
            preview.interrupted = Some(before);
        }
    }
    if !s.held.echo.contains(&track) {
        s.held.echo.push(track);
    }
    let (start, _) = excerpt(track);
    let played = ((now - began).max(0.) * 1000.) as u32;
    s.send_command(track, true, Some(start + played), &[track]);
}

fn start(s: &mut State, at: usize, now: f64, tx: &mut Tx) {
    let Some(preview) = current(s) else { return };
    preview.at = at;
    preview.began = Some(now);
    preview.ended = false;
    let (_, length) = excerpt(preview.tracks[at]);
    let length = Duration::from_millis(length.into());
    preview.fill = Tween::linear(0., 1., length);
    preview.due = now + length.as_secs_f64();
    tx.wake_at_key(WAKE, preview.due);
    sound(s, now);
}

pub(super) fn poll(s: &mut State, now: f64, tx: &mut Tx) -> bool {
    let Some(preview) = current(s) else {
        return false;
    };
    if preview.ended {
        return false;
    }
    if now + 0.001 < preview.due {
        return false;
    }
    if preview.began.is_none() {
        start(s, 0, now, tx);
    } else if preview.at + 1 < preview.tracks.len() {
        let next = preview.at + 1;
        start(s, next, now, tx);
    } else {
        preview.ended = true;
        sound(s, now);
    }
    true
}

/// Moves one song. Past either end it stays on the first or last.
fn step(s: &mut State, forward: bool, tx: &mut Tx) {
    let Some(preview) = current(s) else { return };
    let last = preview.tracks.len() - 1;
    let at = if forward {
        (preview.at + 1).min(last)
    } else {
        preview.at.saturating_sub(1)
    };
    start(s, at, tx.clock(), tx);
}

/// The collections beside this one, in the order the library shows them.
fn neighbor(s: &State, target: Target, forward: bool) -> Option<Target> {
    let all: Vec<Target> = match target {
        Target::List(_) => (0..s.pages.lists.len()).map(Target::List).collect(),
        Target::Album(_) => library::releases(s.library_ids())
            .into_values()
            .map(|ids| Target::Album(ids[0]))
            .collect(),
        _ => return None,
    };
    let same = |other: &Target| match (target, *other) {
        (Target::Album(a), Target::Album(b)) => library::album_key(a) == library::album_key(b),
        (a, b) => a == b,
    };
    let at = all.iter().position(same)?;
    let mut rest: Box<dyn Iterator<Item = &Target>> = if forward {
        Box::new(all[at + 1..].iter())
    } else {
        Box::new(all[..at].iter().rev())
    };
    rest.find(|&&target| !songs(s, target).is_empty()).copied()
}

fn turn(s: &mut State, forward: bool, tx: &mut Tx) {
    let Some(target) = s.held.open.as_ref().map(|open| open.target) else {
        return;
    };
    let Some(next) = neighbor(s, target, forward) else {
        return;
    };
    let tracks = songs(s, next);
    if let Some(open) = &mut s.held.open {
        open.target = next;
        open.choice = None;
        if let Some(preview) = &mut open.preview {
            preview.tracks = tracks;
        }
    }
    start(s, 0, tx.clock(), tx);
}

impl Preview {
    #[allow(clippy::too_many_arguments)]
    /// The collection and the song playing. `stacked` gives each detail its own line.
    pub fn caption(
        &self,
        s: &State,
        open: &Open,
        l: Layout,
        t: &Strings,
        ink: Color,
        stacked: bool,
    ) -> El {
        let (name, detail) = open.target.names(s, t);
        let song = &s.catalog.tracks()[self.tracks[self.at]].title;
        let line = |value: &str, size: f32, weight: f32, alpha: f32| {
            l.home_label(value, size, weight, ink.alpha(alpha))
                .truncate()
        };
        let caption = col().gap(1.).child(line(&name, 19., 700., 1.)).inert();
        if stacked {
            caption
                .child(line(song, 14., 480., 0.82))
                .child(line(&detail, 13., 480., 0.64))
        } else {
            caption.child(line(&format!("{song} · {detail}"), 13., 480., 0.82))
        }
    }

    pub fn card(
        &self,
        s: &State,
        open: &Open,
        t: &Strings,
        [x, y, side]: [f32; 3],
        caption: Option<El>,
        reduced: bool,
    ) -> El {
        let track = self.tracks[self.at];
        let (name, _) = open.target.names(s, t);
        let song = &s.catalog.tracks()[track].title;
        let cover = match open.target {
            Target::Album(i) => s.release_cover(i),
            _ => s.cover_id(track),
        };
        let image = el()
            .key(format!("held-cover-{cover}"))
            .absolute(0., 0.)
            .size(side, side)
            .pixels(art::large(cover))
            .inert();
        let image = if reduced {
            image.transition(Transition::none())
        } else {
            image
        };
        let shade = el()
            .absolute(0., 0.)
            .size(side, side)
            .linear_gradient(
                std::f32::consts::PI,
                [
                    (0., Color::BLACK.alpha(0.42)),
                    (0.2, Color::BLACK.alpha(0.)),
                    (0.5, Color::BLACK.alpha(0.)),
                    (1., Color::BLACK.alpha(0.72)),
                ],
            )
            .paint_order(1)
            .inert();
        let gap = 5.;
        let count = self.tracks.len();
        let width = (side - 28. - gap * (count - 1) as f32) / count as f32;
        let bars = (0..count).map(|i| {
            let bar = el()
                .size(width, 3.)
                .clip_rounded(1.5)
                .fill(Color::WHITE.alpha(0.34));
            let full = el()
                .key(format!("held-bar-{i}-{}", i == self.at))
                .absolute(0., 0.)
                .size(width, 3.)
                .fill(Color::WHITE)
                .origin(0., 0.5)
                .transition(Transition::none());
            if i < self.at || (i == self.at && (self.ended || (reduced && self.began.is_some()))) {
                bar.child(full)
            } else if i == self.at && self.began.is_some() {
                bar.child(full.live_w_frac(&self.fill))
            } else {
                bar
            }
        });
        let bars = row()
            .absolute(14., 14.)
            .gap(gap)
            .paint_order(2)
            .children(bars)
            .inert();
        let muted = s.held.muted;
        let toggle = el()
            .key("held-sound")
            .size(48., 48.)
            .radius(24.)
            .center()
            .role("switch")
            .checked(!muted)
            .focusable(true)
            .label(t.preview_sound)
            .paint_order(3)
            .pin(None, None, Some(6.), Some(6.))
            .press_fill(Color::WHITE.alpha(0.2))
            .on_press(|s: &mut State, tx: &mut Tx| {
                s.held.muted ^= true;
                sound(s, tx.clock());
            })
            .child(icon(if muted { &MUTED } else { &SOUND }, 24.).color(Color::WHITE));
        let offset = self.offset.clone();
        let touch = el()
            .key("held-story")
            .absolute(0., 0.)
            .size(side, side)
            .paint_order(2)
            .role("button")
            .focusable(true)
            .label(format!("{name}, {song}"))
            .on_drag(move |s: &mut State, drag: &mut Drag, tx| match drag.phase {
                Phase::Move => {
                    offset.set([drag.dx * 0.5, 0.]);
                    tx.live_only();
                }
                Phase::Up => {
                    offset.set([0.; 2]);
                    if drag.cancelled() {
                    } else if drag.dx.abs() > SWIPE {
                        turn(s, drag.dx < 0., tx);
                    } else if drag.dx.abs() < 8. {
                        step(s, drag.x > drag.w * 0.35, tx);
                    }
                }
                _ => {}
            })
            .on_key(|s: &mut State, key, tx| {
                match key.key {
                    rune::Key::Right => step(s, true, tx),
                    rune::Key::Left => step(s, false, tx),
                    _ => return false,
                }
                true
            });
        let [from_x, from_y, w, _] = open.rect;
        // Grow out of the cover that was pressed.
        let from = if w > 0. {
            let small = (w.min(side) / side).max(0.2);
            Transition::offset(
                from_x + w / 2. - (x + side / 2.),
                from_y + w.min(side) / 2. - (y + side / 2.),
            )
            .combined(Transition::scale(small))
            .combined(Transition::opacity())
            .allow_small_scale()
        } else {
            Transition::scale(0.8).combined(Transition::opacity())
        };
        let settle = if reduced {
            Spring::NONE
        } else {
            Spring::new(0.3, 0.1)
        };
        enters(el(), reduced, from)
            .key("held-preview")
            .absolute(x, y)
            .size(side, side)
            .live_offset(self.offset.smooth(settle))
            .child(
                el().size(side, side)
                    .clip_rounded(24.)
                    .continuous_corners()
                    .shadow(14., 40., Color::BLACK.alpha(0.36))
                    .child(image)
                    .child(shade)
                    .child(bars)
                    .child(touch)
                    .children(caption)
                    .child(toggle),
            )
    }
}

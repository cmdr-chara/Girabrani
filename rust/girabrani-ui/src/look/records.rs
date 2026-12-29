use super::*;
use crate::{State, art};
use rune::Tx;

/// A sleeve turns to face you and stops where it is stopped.
const FLIP: rune::Spring = rune::Spring::new(0.30, 0.);
/// How far the sleeves beside the front one turn away, in radians.
const LEAN: f32 = 0.92;
const DEPTH: f32 = 1100.;
/// A waiting sleeve and its record, against the sleeve alone.
const WAITING_REACH: f32 = 1.34;
/// The playing sleeve and its record, against the sleeve alone.
const PLAYING_REACH: f32 = 1.24;
/// The playing record's size against its sleeve.
const PLAYING_DISC: f32 = 0.96;

pub(crate) struct Sleeve<'a> {
    pub release: Option<usize>,
    pub cover: usize,
    pub title: &'a str,
    pub credit: &'a str,
    pub action: &'static Icon,
}

/// Sizes of one crate of records, from the room it has.
#[derive(Clone, Copy)]
pub(crate) struct Crate {
    side: f32,
    room: f32,
    show_vinyl: bool,
}

impl Crate {
    pub(crate) fn new(l: Layout, room: f32, wide: bool) -> Self {
        let side: f32 = if wide { 212. } else { 184. };
        let room = room - if l.style == Style::Miuix { 28. } else { 0. };
        Self {
            side: side.min(room * 0.6),
            room,
            show_vinyl: l.show_vinyl,
        }
    }

    pub(crate) fn upcoming(l: Layout, width: f32, height: f32) -> Self {
        let mut size = Self::new(l, width - 32., l.wide_home(width));
        if !l.wide_home(width) {
            // Reserve the header, credits, dock and gaps around the 30% feature.
            // Liquid stacks the title below its record and needs another line.
            let available = if l.short_home(width, height) {
                height * 0.20
            } else if l.style == Style::Liquid {
                (height * 0.20).min(height * 0.70 - 380.)
            } else {
                (height * 0.23).min(height * 0.70 - 364.)
            };
            // Leave the bottom of the Miuix card clear of the viewport fade.
            let card = if l.style == Style::Miuix { 10. } else { 0. };
            size.side = size.side.min((available - card).max(104.));
        }
        size
    }

    /// How far a record stands out of its sleeve.
    fn peek(self) -> f32 {
        if self.show_vinyl { self.side * 0.3 } else { 0. }
    }

    /// Where a point beside the turned sleeve's middle lands.
    fn near(self, x: f32) -> f32 {
        x * LEAN.cos() / (1. - x * LEAN.sin() / DEPTH)
    }

    /// The strip of a turned sleeve and its record that its neighbor leaves in view.
    fn step(self) -> f32 {
        self.side * 0.42
    }

    fn front(self) -> f32 {
        self.side + self.peek()
    }

    /// Where the crate scrolls to bring a record to the front.
    pub(crate) fn offset(self, at: usize, count: usize) -> f32 {
        let last = count.saturating_sub(1).max(1) as f32;
        let hidden = last * self.step() + self.front() - self.room;
        hidden.max(0.) * at as f32 / last
    }
}

#[test]
fn every_pulled_sleeve_fits_the_visible_strip() {
    for room in (240..=480).step_by(8) {
        for side in [104., 128., 152., 184.] {
            let size = Crate {
                room: room as f32,
                side,
                show_vinyl: true,
            };
            for count in 1..=18 {
                let mut previous = 0.;
                for at in 0..count {
                    let offset = size.offset(at, count);
                    let left = at as f32 * size.step() - offset;
                    assert!(offset >= previous);
                    assert!(left >= -0.001 && left + size.front() <= size.room + 0.001);
                    previous = offset;
                }
            }
        }
    }
}

impl Layout {
    /// A song's color, taken from its cover.
    pub(crate) fn card(self, cover: usize) -> (Color, Color) {
        let [vivid, light, dark] = art::palette(cover).vinyl_colors().map(Color::srgb);
        let paper = match self.style {
            Style::Liquid => vivid.mix(dark, 0.42),
            Style::Material => vivid.mix(light, 0.22),
            Style::Miuix => vivid.mix(dark, 0.18),
        };
        let ink = if paper.luminance() > 0.18 {
            Color::srgb(0x111116)
        } else {
            Color::WHITE
        };
        (paper, ink)
    }

    fn small_disc(self, cover: usize, side: f32) -> El {
        let label = side * 0.36;
        el().size(side, side)
            .radius(side * 0.5)
            .center()
            .pixels(&art::sleeve_record(cover))
            .child(
                el().size(label, label)
                    .radius(label * 0.5)
                    .pixels(art::sleeve(cover)),
            )
    }

    fn sleeve_radius(self, side: f32) -> f32 {
        side * match self.style {
            Style::Liquid => 0.06,
            Style::Material => 0.2,
            Style::Miuix => 0.14,
        }
    }

    /// A song still to come: its sleeve faces you with the record standing out beside it.
    pub(crate) fn waiting_record(self, cover: usize, side: f32) -> El {
        if !self.show_vinyl {
            return self.heard_record(cover, side);
        }
        let disc = (side * 0.92).round();
        let width = (side * WAITING_REACH).round();
        el().size(width, side)
            .shrink_by(0.)
            .inert()
            .child(
                self.small_disc(cover, disc)
                    .absolute(width - disc, (side - disc) * 0.5),
            )
            .child(
                el().absolute(0., 0.)
                    .size(side, side)
                    .clip_rounded(self.sleeve_radius(side))
                    .continuous_corners()
                    .shadow(1., 5., Color::BLACK.alpha(0.22))
                    .pixels(art::tile(cover)),
            )
    }

    /// A song already heard, its record back in the sleeve.
    pub(crate) fn heard_record(self, cover: usize, side: f32) -> El {
        el().size(side, side)
            .shrink_by(0.)
            .inert()
            .radius(self.sleeve_radius(side))
            .pixels(art::sleeve(cover))
    }

    /// The song on now: a large sleeve with its record standing out beside it.
    pub(crate) fn playing_record(
        self,
        cover: usize,
        side: f32,
        disc: impl FnOnce(f32) -> El,
    ) -> El {
        let width = side * self.playing_reach();
        el().size(width, side)
            .shrink_by(0.)
            .children(self.show_vinyl.then(|| {
                let size = side * PLAYING_DISC;
                el().absolute(width - size, (side - size) * 0.5)
                    .size(size, size)
                    .child(disc(size))
            }))
            .child(
                el().absolute(0., 0.)
                    .size(side, side)
                    .clip_rounded(self.sleeve_radius(side))
                    .continuous_corners()
                    .shadow(5., 16., Color::BLACK.alpha(0.30))
                    .pixels(&art::player_image(cover)),
            )
    }

    pub(crate) fn playing_reach(self) -> f32 {
        if self.show_vinyl { PLAYING_REACH } else { 1. }
    }

    /// One record of a crate. The front one faces you, the others lean away from it with
    /// their records pointing toward the next sleeve.
    pub(crate) fn record(self, size: Crate, sleeve: &Sleeve, at: usize, front: usize) -> El {
        let Crate { side, room, .. } = size;
        let (peek, step) = (size.peek(), size.step());
        let away = at as f32 - front as f32;
        let turn = away.clamp(-1., 1.);
        let slot = if at == front { size.front() } else { step };
        let edge = size.near(side * 0.5 + peek);
        let middle = match at.cmp(&front) {
            std::cmp::Ordering::Less => -size.near(-side * 0.5),
            std::cmp::Ordering::Equal => side * 0.5,
            std::cmp::Ordering::Greater => step - edge,
        };
        let place = el()
            // Commit the new hit area once. Animate its presentation without
            // reflowing every sibling on each frame of the turn.
            .w(slot)
            .frame_motion(FLIP)
            .shrink_by(0.)
            .h(side)
            .paint_order(-(at.abs_diff(front) as i16))
            .role("button")
            .focusable(true)
            .label(format!("{}, {}", sleeve.title, sleeve.credit))
            .focus_ring(2., 2., self.accent)
            .pressed(self, 0.98)
            .press_scale_snap_reduced_motion(true);
        // Records that cannot be in view keep their place and draw nothing.
        if at.abs_diff(front) as f32 > room / step + 2. {
            return place;
        }
        let radius = match self.style {
            Style::Liquid => 8.,
            Style::Material => 24.,
            Style::Miuix => 16.,
        };
        // Keep the vinyl on the same side throughout the turn. Crossing
        // behind its own jacket used to leave a hole between the two covers.
        // On Android a perspective transform renders an extra texture for
        // every sleeve on every frame. Project the two horizontal edges once
        // and let the compositor interpolate the rectangles in the main pass.
        let project = |x: f32| {
            if cfg!(target_os = "android") && turn != 0. {
                turn * size.near(turn * x)
            } else {
                x
            }
        };
        let half = side * 0.5;
        let left = project(-half);
        let width = project(half) - left;
        let record = size.show_vinyl.then(|| {
            let disc = side * 0.94;
            let disc_left = project(half + peek - disc);
            let disc_width = project(half + peek) - disc_left;
            el().absolute(half + peek + disc_left, (side - disc) * 0.5)
                .size(disc_width, disc)
                .frame_motion(FLIP)
                .pixels(&art::sleeve_record(sleeve.cover))
        });
        let image = if at == front || !cfg!(target_os = "android") {
            art::tile(sleeve.cover)
        } else {
            art::home_tile(sleeve.cover)
        };
        // Round the two paints directly. Clipping the whole subtree adds a
        // second mask inside the perspective layer on every moving sleeve.
        let jacket = || {
            el().size(width, side)
                .frame_motion(FLIP)
                .radius(radius)
                .continuous_corners()
        };
        let (dy, blur) = if cfg!(target_os = "android") {
            (2., 6.)
        } else {
            (4., 14.)
        };
        let mut cover = jacket()
            .absolute(half + peek + left, 0.)
            .shadow(dy, blur, Color::BLACK.alpha(0.28))
            .pixels(image);
        if self.style == Style::Liquid && (!cfg!(target_os = "android") || at == front) {
            cover = cover.child(if cfg!(target_os = "android") {
                jacket()
                    .absolute(0., 0.)
                    .gradient(Color::WHITE.alpha(0.18), Color::WHITE.alpha(0.))
            } else {
                jacket().absolute(0., 0.).linear_gradient(
                    std::f32::consts::FRAC_PI_4 * 3.,
                    [
                        (0., Color::WHITE.alpha(0.26)),
                        (0.34, Color::WHITE.alpha(0.05)),
                        (0.35, Color::WHITE.alpha(0.)),
                        (1., Color::WHITE.alpha(0.)),
                    ],
                )
            });
        }
        if at == front {
            cover = self.release_source(cover, sleeve.release);
            let (paper, ink) = self.card(sleeve.cover);
            cover = cover.child(
                el().key("action")
                    .transition(rune::Transition::opacity())
                    .pin(None, None, Some(12.), Some(12.))
                    .size(46., 46.)
                    .radius(if self.style == Style::Material {
                        16.
                    } else {
                        23.
                    })
                    .fill(paper)
                    .center()
                    .child(icon(sleeve.action, 22.).color(ink)),
            );
        }
        let sleeve = el()
            .key("sleeve")
            .absolute(0., 0.)
            .size(side + peek * 2., side)
            .inert()
            .offset(middle - side * 0.5 - peek, 0.)
            .offset_motion(FLIP);
        #[cfg(not(target_os = "android"))]
        let sleeve = sleeve
            .perspective(DEPTH)
            .rotate_y(-turn * LEAN)
            .rotate_y_motion(FLIP);
        place.child(sleeve.children(record).child(cover))
    }

    /// A crate you flip through: scrolling brings each record to the front in turn.
    pub(crate) fn records(
        self,
        key: &'static str,
        records: Vec<El>,
        front: usize,
        sleeve: &Sleeve,
        choose: impl Fn(&mut State, usize) + 'static,
    ) -> El {
        let count = records.len();
        let shelf = row()
            .key(key)
            .w_full()
            .pt(12.)
            .pb(8.)
            .scroll_x()
            .scroll_edge_fade(super::home::SHELF_FADE)
            .scroll_mouse_drag(true)
            .on_scroll_offset_state(move |s: &mut State, pos, tx: &mut Tx| {
                use rune::ScrollSource::{Direct, Momentum};
                crate::navigation::DockScroll::motion(s, pos, tx);
                let by_hand = matches!(pos.source, Direct | Momentum);
                if by_hand && pos.max[0] > 1. {
                    let part = (pos.offset[0] / pos.max[0]).clamp(0., 1.);
                    let at = (part * (count - 1) as f32).round() as usize;
                    if at != front {
                        tx.animated();
                        choose(s, at);
                        return;
                    }
                }
                tx.live_only();
            })
            .children(records);
        col()
            .w_full()
            .child(shelf)
            .child(
                self.home_label(sleeve.title, 18., 700., self.primary)
                    .truncate(),
            )
            .child(
                self.home_label(
                    if sleeve.credit.is_empty() {
                        " "
                    } else {
                        sleeve.credit
                    },
                    14.,
                    450.,
                    self.secondary,
                )
                .truncate()
                .pt(3.),
            )
    }
}

use super::*;
use crate::{State, art};
use rune::Tx;

/// A sleeve turns to face you and stops where it is stopped.
const FLIP: rune::Spring = rune::Spring::new(0.30, 0.);
/// How far the sleeves beside the front one turn away, in radians.
#[cfg(not(target_os = "android"))]
const LEAN: f32 = 0.22;
#[cfg(not(target_os = "android"))]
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
        Self {
            side: side.min(room * 0.6),
            room,
            show_vinyl: l.show_vinyl,
        }
    }

    pub(crate) fn upcoming(l: Layout, width: f32, height: f32) -> Self {
        let mut size = Self::new(l, width - 2. * PAGE_INSET, l.wide_content(width));
        if !l.wide_content(width) {
            // Reserve the header, listening card, credits and floating dock.
            let available = if l.short_home(width, height) {
                height * 0.20
            } else if l.style == Style::Liquid {
                (height * 0.20).min(height * 0.70 - 380.)
            } else {
                (height * 0.23).min(height * 0.70 - 364.)
            };
            size.side = size.side.min(available.max(104.));
        }
        size
    }

    /// How far a record stands out of its sleeve.
    fn peek(self) -> f32 {
        if self.show_vinyl { self.side * 0.3 } else { 0. }
    }

    /// One slot includes the breathing room on either side of the jacket.
    fn step(self) -> f32 {
        self.side * 0.74
    }

    fn jacket(self, selected: bool) -> f32 {
        if selected {
            self.side
        } else {
            (self.step() - TILE_GAP).max(0.)
        }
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
                    assert_eq!(size.jacket(true), side);
                    assert!(size.jacket(false) + TILE_GAP <= size.step() + 0.001);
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
    pub(crate) fn small_disc(self, cover: usize, side: f32) -> El {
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

    /// Keep the cover at full size. The extra space to its right belongs
    /// to the record and disappears when the vinyl option is off.
    pub(crate) fn record_sleeve(self, jacket: El, cover: usize, side: f32, span: f32) -> El {
        let mut sleeve = el().size(span, side).shrink_by(0.).inert();
        if self.show_vinyl && span > side {
            let disc = side * 0.97;
            sleeve = sleeve.child(
                el().absolute(span - disc, (side - disc) / 2.)
                    .size(disc, disc)
                    .radius(disc / 2.)
                    .pixels(&art::sleeve_record(cover)),
            );
        }
        sleeve.child(jacket.absolute(0., 0.))
    }

    pub(super) fn sleeve_radius(self, side: f32) -> f32 {
        match self.style {
            Style::Liquid => (side * 0.13).min(16.),
            Style::Material => side * 0.2,
            Style::Miuix => side * 0.14,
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

    /// Only the selected record slides out. The rest remain in their jackets.
    pub(crate) fn record(self, size: Crate, sleeve: &Sleeve, at: usize, front: usize) -> El {
        let Crate { side, room, .. } = size;
        let (peek, step) = (size.peek(), size.step());
        let selected = at == front;
        let slot = if selected { size.front() } else { step };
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
            Style::Liquid => self.sleeve_radius(side),
            Style::Material => 24.,
            Style::Miuix => 16.,
        };
        let record = (size.show_vinyl && selected).then(|| {
            let disc = side * 0.94;
            el().key("vinyl")
                .absolute(side + peek - disc, (side - disc) * 0.5)
                .size(disc, disc)
                .inert()
                .pixels(&art::sleeve_record(sleeve.cover))
        });
        let jacket = size.jacket(selected);
        let x = if selected { 0. } else { (slot - jacket) * 0.5 };
        let mut cover = el()
            .key("sleeve")
            .absolute(x, (side - jacket) * 0.5)
            .size(jacket, jacket)
            .frame_motion(FLIP)
            .radius(radius)
            .continuous_corners()
            .inert()
            .pixels(&art::record_image(sleeve.cover, at.abs_diff(front)));
        if at == front {
            cover = self.release_source(cover, sleeve.release);
            cover = cover.shadow(3., 8., Color::BLACK.alpha(0.18));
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
                    .fill(Color::BLACK.alpha(0.62))
                    .center()
                    .child(icon(sleeve.action, 22.).color(Color::WHITE)),
            );
        }
        // A slight turn reinforces focus. Android keeps both sides flat to
        // avoid rendering a texture per sleeve during the gesture.
        #[cfg(not(target_os = "android"))]
        let cover = cover
            .perspective(DEPTH)
            .rotate_y((front as f32 - at as f32).clamp(-1., 1.) * LEAN)
            .rotate_y_motion(FLIP);
        place.children(record).child(cover)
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
                self.home_label(sleeve.title, 17., 600., self.primary)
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

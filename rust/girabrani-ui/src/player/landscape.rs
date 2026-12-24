//! Lyrics and the queue on a phone held sideways. The usual controls need more
//! height than there is, so they become one row that always stays on screen.
use super::*;
use std::f32::consts::{FRAC_PI_2, TAU};

const EDGE: f32 = 24.;
const GAP: f32 = 28.;
/// Height of the transport, and of the seek bar with its times on the same row.
const KEYS: f32 = 70.;
const SEEK: f32 = 48.;
/// Half the angle the curved seek bar covers.
const SWEEP: f32 = 0.48;
/// Distance from the record's rim to the seek bar.
const RIM: f32 = 18.;

/// Where the song's artwork sits, in the coordinates of the whole window.
#[derive(Clone, Copy)]
enum Art {
    /// A record larger than the window, cut by its left edge.
    Record {
        radius: f32,
        center: [f32; 2],
    },
    Cover {
        side: f32,
    },
    None,
}

#[derive(Clone, Copy)]
pub(super) struct Stage {
    art: Art,
    /// Left edge and width of the lyrics.
    x: f32,
    width: f32,
    /// Left edge and width of the song's title, level with the header buttons.
    title: (f32, f32),
    top: f32,
    height: f32,
    scale: f32,
}

impl Stage {
    /// `width` and `height` are the room left by the safe area, header and footer.
    pub(super) fn new(
        s: &State,
        layout: Layout,
        [top, bottom, left]: [f32; 3],
        width: f32,
        height: f32,
    ) -> Option<Self> {
        let short = height < 390. + 76. * layout.scale && width > height * 1.3 && width >= 520.;
        if s.player.panel == Panel::Cover || !short {
            return None;
        }
        let window = top + 48. + height + bottom;
        let centered = s.player.panel == Panel::Lyrics && s.settings.lyric_view != LyricView::Cover;
        let art = if centered {
            Art::None
        } else if s.settings.player_view == PlayerView::Vinyl {
            let edge = (window * 0.90).min(width * 0.42) + left;
            let radius = window * 0.74;
            Art::Record {
                radius,
                center: [edge - radius, window * 0.5],
            }
        } else {
            Art::Cover {
                side: (height - SEEK - 8.).min(width * 0.38),
            }
        };
        let x = match art {
            Art::Record { radius, center } => center[0] + radius + RIM + GAP,
            Art::Cover { side } => left + EDGE + side + GAP,
            Art::None => left + EDGE,
        };
        let end = left + width - EDGE;
        let actions = match s.player.panel {
            Panel::Lyrics if !s.lines().is_empty() => 162.,
            _ => 0.,
        };
        let title_x = x.max(left + 72.);
        Some(Self {
            art,
            x: x - left,
            width: end - x,
            title: (title_x, (end - title_x - actions).max(0.)),
            top,
            height,
            scale: layout.scale.min(1.25),
        })
    }

    /// The artwork, the curved seek bar and the title. They reach past the body,
    /// under the header and the display's cutout.
    pub(super) fn backdrop(
        &self,
        s: &State,
        layout: Layout,
        t: &Strings,
        reduced: bool,
    ) -> Vec<El> {
        let mut parts = Vec::with_capacity(4);
        if let Art::Record { radius, center } = self.art {
            let record = visuals::large_record(s, t, radius * 2., reduced)
                .absolute(center[0] - radius, center[1] - radius);
            parts.push(open_player(record, s, t));
            parts.extend(arc(s, layout, t, center, radius + RIM));
        }
        let failed = s.status == Status::Failed;
        let (credit, ink) = if failed {
            (t.failed, layout.accent)
        } else {
            (s.playback_credit(s.selected), layout.secondary)
        };
        let mut heading = row().key("stage-title").center_y().gap(12.);
        if matches!(self.art, Art::None) {
            heading = heading.child(artwork(s, t, 40.).radius(8.));
        }
        let name = &s.catalog.tracks()[s.selected].title;
        parts.push(
            heading
                .absolute(self.title.0, self.top)
                .size(self.title.1, 48.)
                .child(
                    col()
                        .w(0.)
                        .grow(1.)
                        .child(
                            Layout::player_text(name, 17. * self.scale, 700., layout.primary)
                                .truncate(),
                        )
                        .child(Layout::player_text(credit, 13. * self.scale, 480., ink).truncate()),
                )
                .inert(),
        );
        parts
    }

    pub(super) fn body(&self, s: &State, layout: Layout, t: &'static Strings, effects: bool) -> El {
        let straight = |width| timeline(s, layout, t, width);
        let mut below = KEYS + 8.;
        if matches!(self.art, Art::None) {
            below += SEEK;
        }
        let words = media(
            s,
            layout,
            t,
            self.width,
            (self.height - below).max(96.),
            effects,
        );
        let mut column = col().w(self.width).h(self.height).child(words);
        if matches!(self.art, Art::None) {
            column = column.child(straight(self.width.min(640.)).self_center());
        }
        let column = column.child(keys(s, layout, t, self.width).mt(8.).self_center());
        let body = row().w_full().h(self.height);
        if let Art::Cover { side } = self.art {
            let sleeve = open_player(cover(s, t, layout, side), s, t);
            return body
                .pl(EDGE)
                .gap(GAP)
                .child(
                    col()
                        .w(side)
                        .h(self.height)
                        .justify_center()
                        .gap(8.)
                        .child(sleeve)
                        .child(straight(side)),
                )
                .child(column);
        }
        body.pl(self.x).child(column)
    }
}

/// Pressing the artwork leaves the lyrics or the queue.
fn open_player(art: El, s: &State, t: &Strings) -> El {
    let title = &s.catalog.tracks()[s.selected].title;
    art.key("stage-art")
        .role("button")
        .label(format!("{}, {title}", t.artwork))
        .focusable(true)
        .on_press(|s: &mut State| s.player.reset_panel())
}

struct Progress {
    value: u32,
    total: u32,
    fraction: f32,
    times: [String; 2],
}

fn progress(s: &State) -> Progress {
    let total = girabrani_library::duration_ms(s.selected);
    let value = s
        .player
        .preview
        .unwrap_or_else(|| s.player.elapsed())
        .min(total);
    let end = if s.settings.display_remaining {
        time(total / 1000)
    } else {
        format!("-{}", time((total - value) / 1000))
    };
    Progress {
        value,
        total,
        fraction: value as f32 / total.max(1) as f32,
        times: [time(value / 1000), end],
    }
}

fn clock(layout: Layout, value: &str) -> El {
    Layout::player_text(
        value,
        13. * layout.scale.min(1.25),
        500.,
        layout.player_secondary(),
    )
    .truncate()
}

fn timeline(s: &State, layout: Layout, t: &Strings, width: f32) -> El {
    let now = progress(s);
    // Fixed columns, so the bar holds still as the digits change.
    let digits = now.times[0].len().max(now.times[1].len()) as f32;
    let side = (digits * 8.5 + 4.) * layout.scale.min(1.25);
    let span = (width - 2. * side - 16.).max(48.);
    let track = if s.settings.wave_seek {
        wave_rail(s, layout, span, now.fraction)
    } else {
        None
    }
    .unwrap_or_else(|| rail(layout, span, now.fraction, &s.player, 1.));
    row()
        .key("timeline")
        .w(width)
        .h(SEEK)
        .center_y()
        .gap(8.)
        .child(row().w(side).child(clock(layout, &now.times[0])))
        .child(
            seek_slider(t, now.value, now.total)
                .key("seek")
                .w(span)
                .h(SEEK)
                .center()
                .child(track),
        )
        .child(
            row()
                .w(side)
                .justify_end()
                .child(clock(layout, &now.times[1])),
        )
}

/// The seek bar follows the record's rim. The song starts at the bottom.
fn arc(s: &State, layout: Layout, t: &Strings, center: [f32; 2], radius: f32) -> [El; 3] {
    const TOUCH: f32 = 24.;
    let now = progress(s);
    let (sin, cos) = SWEEP.sin_cos();
    let origin = [center[0] + radius * cos - TOUCH, center[1] - radius * sin];
    let size = [radius * (1. - cos) + TOUCH * 2., 2. * radius * sin];
    let point = |angle: f32, radius: f32| {
        [
            center[0] + radius * angle.cos() - origin[0],
            center[1] + radius * angle.sin() - origin[1],
        ]
    };
    let at = SWEEP - 2. * SWEEP * now.fraction;
    let space = 7. / radius;
    let mut shape = rune::Shape::new();
    let rest = at - space;
    if rest > -SWEEP {
        let mut path = rune::Path::new().move_to(point(rest, radius));
        for i in 1..=48 {
            path = path.line_to(point(rest + (-SWEEP - rest) * i as f32 / 48., radius));
        }
        shape = shape.stroke_path(&path, 3., rune::LineCap::Round, layout.primary.alpha(0.23));
    }
    let played = (SWEEP - at - space) * radius;
    if played > 0. {
        let mut path = rune::Path::new().move_to(point(SWEEP, radius));
        for i in 1..=(played / 1.5).ceil() as u32 {
            let along = (i as f32 * 1.5).min(played);
            let envelope = (along.min(played - along) / 12.8).min(1.);
            let wave = 4. * envelope * (along * TAU / 32.).sin();
            path = path.line_to(point(SWEEP - along / radius, radius + wave));
        }
        let ink = if layout.tokens().player.immersive {
            layout.primary
        } else {
            layout.accent
        };
        shape = shape.stroke_path(&path, 3., rune::LineCap::Round, ink);
    }
    let [x, y] = point(at, radius);
    let (w, h) = if s.player.preview.is_some() {
        (8., 28.)
    } else {
        (5., 26.)
    };
    let slider = seek_slider(t, now.value, now.total)
        .key("seek")
        .touch_drag_axis(false)
        .on_drag(move |s: &mut State, drag, tx| {
            let from = [
                origin[0] + drag.x - center[0],
                origin[1] + drag.y - center[1],
            ];
            let angle = from[1].atan2(from[0].max(1.));
            seek_drag(s, drag, tx, (SWEEP - angle) / (2. * SWEEP), now.total);
        })
        .absolute(origin[0], origin[1])
        .size(size[0], size[1])
        .child(el().size(size[0], size[1]).shape(shape).inert())
        .child(
            layout
                .seek_thumb(&s.player, w, h)
                .absolute(x - w / 2., y - h / 2.)
                .rotate(at + FRAC_PI_2)
                .rotate_motion(rune::Spring::NONE),
        );
    // Beyond the bar's two ends, where the rim curves away from the lyrics.
    let label = |value: &str, y: f32| {
        clock(layout, value)
            .absolute(center[0] + radius * cos + 14., y)
            .inert()
    };
    [
        slider,
        label(&now.times[0], origin[1] + size[1] - 10.),
        label(&now.times[1], origin[1] - 8.),
    ]
}

/// The transport keeps the middle. Other actions join it in pairs as the width allows.
fn keys(s: &State, layout: Layout, t: &Strings, width: f32) -> El {
    const KEY: f32 = 48.;
    let full = layout.tokens().player;
    let natural = 2. * full.side_size + full.play_width + 16.;
    let pairs = ((width - natural) / (2. * KEY + 8.)).floor().clamp(1., 2.);
    let transport = super::super::controls::buttons(
        s,
        layout,
        t,
        super::super::controls::Transport::Player((width - pairs * (2. * KEY + 8.)).min(natural)),
    );
    let (shuffle, repeat) = playback_modes(s, layout, t, "player");
    let favorite = current_favorite("favorite", s, layout, t);
    let lyrics = actions::panel_button(s, layout, t, Panel::Lyrics);
    let more = actions::more(t)
        .size(KEY, KEY)
        .radius(KEY / 2.)
        .press_fill(layout.primary.alpha(0.15))
        .child(icon(&crate::pages::MORE, 22.).color(layout.primary));
    let queue = actions::panel_button(s, layout, t, Panel::Queue);
    let keys = row().h(KEYS).center_y().gap(4.);
    if pairs < 2. {
        // The button for the open panel is also the way out of it.
        let panel = if s.player.panel == Panel::Queue {
            queue
        } else {
            lyrics
        };
        return keys.child(favorite).child(transport).child(panel);
    }
    let mut keys = keys.child(favorite).child(more);
    if width >= natural + 6. * KEY + 24. {
        keys = keys.child(shuffle).child(transport).child(repeat);
    } else {
        keys = keys.child(transport);
    }
    keys.child(lyrics).child(queue)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::TouchPhase;

    fn open(size: (f32, f32), scale: f32, view: PlayerView) -> rune::Runtime<State> {
        let mut state = State {
            library_ready: true,
            ..State::default()
        };
        state.catalog = girabrani_library::Catalog::album();
        state.settings.player_view = view;
        state.player.open = true;
        state.player.panel = Panel::Lyrics;
        let mut rt = rune::Runtime::new(state, crate::view, size, rune::Env::default());
        rt.set_system_text_scale(scale);
        // A status bar above, a cutout at the left and a home bar below.
        rt.set_safe_area([24., 0., 20., 40.]);
        settle(&mut rt);
        rt
    }

    fn settle(rt: &mut rune::Runtime<State>) {
        for _ in 0..60 {
            rt.frame(0.016);
        }
    }

    fn tap(rt: &mut rune::Runtime<State>, key: &str) {
        let (x, y) = rt.find(key).unwrap();
        rt.touch(1, TouchPhase::Started, x, y, 0.);
        rt.touch(1, TouchPhase::Ended, x, y, 0.05);
        settle(rt);
    }

    #[test]
    fn a_sideways_phone_keeps_every_control_on_screen() {
        for size in [(915., 412.), (844., 390.), (667., 375.), (568., 320.)] {
            for scale in [1., 2.] {
                for view in [PlayerView::Classic, PlayerView::Vinyl] {
                    let mut rt = open(size, scale, view);
                    for lyrics in [LyricView::Cover, LyricView::Verses, LyricView::Cinema] {
                        rt.state.settings.lyric_view = lyrics;
                        settle(&mut rt);
                        for key in [
                            "seek",
                            "favorite",
                            "player-previous",
                            "player-play",
                            "player-next",
                            "lyrics",
                            "collapse",
                            "lyric-view",
                        ] {
                            let [x, y, w, h] = rt.presented(key).expect(key).0;
                            assert!(
                                x >= 40. && y >= 24. && x + w <= size.0 && y + h <= size.1 - 20.,
                                "{key} at {size:?}, text {scale}: {x} {y} {w} {h}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_curved_bar_seeks_from_the_bottom_up() {
        let mut rt = open((915., 412.), 1., PlayerView::Vinyl);
        let total = girabrani_library::duration_ms(rt.state.selected) as f32;
        let [x, y, w, h] = rt.presented("seek").unwrap().0;
        let middle = (x + w - 24., y + h / 2.);
        rt.touch(1, TouchPhase::Started, x + 24., y + h - 2., 0.);
        rt.frame(0.016);
        rt.touch(1, TouchPhase::Moved, middle.0, middle.1, 0.1);
        rt.frame(0.016);
        let held = rt.state.player.preview.unwrap() as f32 / total;
        assert!((held - 0.5).abs() < 0.02, "{held}");
        rt.touch(1, TouchPhase::Moved, x + 24., y + 2., 0.2);
        rt.frame(0.016);
        assert!(rt.state.player.preview.unwrap() as f32 / total > 0.95);
        rt.touch(1, TouchPhase::Moved, middle.0, middle.1, 0.3);
        rt.frame(0.016);
        rt.touch(1, TouchPhase::Ended, middle.0, middle.1, 0.4);
        rt.frame(0.016);
        assert!(rt.state.player.preview.is_none());
    }

    #[test]
    fn panels_change_in_place_and_turning_the_phone_restores_the_usual_player() {
        let mut rt = open((915., 412.), 1., PlayerView::Vinyl);
        assert!(rt.find("stage-title").is_some());
        tap(&mut rt, "queue");
        assert!(rt.find("queue-panel").is_some());
        assert!(rt.find("stage-title").is_some());
        rt.set_viewport((412., 915.), 1.);
        settle(&mut rt);
        assert!(rt.find("queue-panel").is_some());
        assert!(rt.find("stage-title").is_none());
        rt.set_viewport((915., 412.), 1.);
        settle(&mut rt);
        tap(&mut rt, "queue");
        assert!(rt.state.player.panel == Panel::Cover);
        assert!(rt.find("stage-title").is_none());
        assert!(rt.find("vinyl").is_some());
        tap(&mut rt, "lyrics");
        rt.touch(1, TouchPhase::Started, 150., 300., 0.);
        rt.touch(1, TouchPhase::Ended, 150., 300., 0.05);
        settle(&mut rt);
        assert!(rt.state.player.panel == Panel::Cover);
    }
}

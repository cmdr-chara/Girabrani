//! Lyrics and the queue on a phone held sideways. The usual controls need more
//! height than there is, so they become one row that always stays on screen.
//! The turntable view uses the same record in windows of any size.
use super::*;
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, SQRT_2};

const EDGE: f32 = 24.;
const GAP: f32 = 28.;
/// Height of the transport, and of the seek bar with its times on the same row.
const KEYS: f32 = 70.;
const SEEK: f32 = 48.;
/// The needle's distance from the record's center at the two ends of a song,
/// as fractions of its radius.
const OUTER: f32 = 0.93;
const INNER: f32 = 0.52;

/// Where the song's artwork sits, in the coordinates of the whole window.
#[derive(Clone, Copy)]
enum Art {
    /// A turntable on the right. Its arm is the seek bar.
    Record(Turntable),
    Cover {
        side: f32,
    },
    None,
}

/// The arm hangs from beyond the record's upper left and swings in towards the label.
#[derive(Clone, Copy)]
struct Turntable {
    radius: f32,
    center: [f32; 2],
    pivot: [f32; 2],
    /// From the pivot to the needle.
    reach: f32,
}

impl Turntable {
    fn new(radius: f32, center: [f32; 2]) -> Self {
        let away = radius * 1.11 / SQRT_2;
        Self {
            radius,
            center,
            pivot: [center[0] - away, center[1] - away],
            reach: radius * 0.96,
        }
    }

    fn place_record(&self, layer: El) -> El {
        layer.absolute(self.center[0] - self.radius, self.center[1] - self.radius)
    }

    /// The arm's direction, clockwise from pointing right, when the needle is
    /// `groove` of the radius from the center.
    fn direction(&self, groove: f32) -> f32 {
        let (far, reach, groove) = (self.radius * 1.11, self.reach, self.radius * groove);
        let cos = (far * far + reach * reach - groove * groove) / (2. * far * reach);
        FRAC_PI_4 + cos.clamp(-1., 1.).acos()
    }

    fn arm(&self, fraction: f32) -> f32 {
        let (from, to) = (self.direction(OUTER), self.direction(INNER));
        from + (to - from) * fraction
    }

    fn fraction(&self, at: [f32; 2]) -> f32 {
        let (from, to) = (self.direction(OUTER), self.direction(INNER));
        let angle = (at[1] - self.pivot[1]).max(1.).atan2(at[0] - self.pivot[0]);
        ((angle - from) / (to - from)).clamp(0., 1.)
    }

    fn needle(&self, fraction: f32) -> [f32; 2] {
        let (sin, cos) = self.arm(fraction).sin_cos();
        [
            self.pivot[0] + self.reach * cos,
            self.pivot[1] + self.reach * sin,
        ]
    }

    /// The needle's distance from the center, as a fraction of the radius.
    fn groove(&self, fraction: f32) -> f32 {
        let [x, y] = self.needle(fraction);
        (x - self.center[0]).hypot(y - self.center[1]) / self.radius
    }
}

/// Setup follows the same groove as the player's seek control, without drag targets.
#[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
pub(crate) fn setup_turntable(side: f32, progress: f32, spinning: bool, reduced: bool) -> El {
    let colors = [0xff491e, 0xffc58e, 0x341208];
    let radius = side * 0.5;
    let deck = Turntable::new(radius, [radius, radius]);
    let needle = deck.groove(progress);
    let angle = deck.arm(progress) - FRAC_PI_2;
    let mut line = visuals::groove(colors, side, OUTER, 1.)
        .scale(needle / OUTER)
        .scale_motion(if reduced {
            rune::Spring::NONE
        } else {
            rune::Spring::new(0.36, 0.08)
        });
    if spinning {
        line = line.looping(rune::LoopSpec::rotation(3.6));
    }
    el().size(side, side)
        .child(crate::branded_record(side, spinning))
        .child(visuals::glow(colors, side, needle))
        .child(line)
        .child(
            el().absolute(deck.pivot[0], deck.pivot[1])
                .size(0., 0.)
                .children(visuals::seek_arm(deck.reach / 0.95, angle, reduced)),
        )
        .inert()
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
    panel: Panel,
    /// The record sits above the song instead of beside it.
    pub(super) tall: bool,
}

impl Stage {
    /// `width` and `height` are the room left by the safe area, header and footer.
    /// The turntable may reach under a phone's status bar, but not under the title `bar`.
    pub(super) fn new(
        s: &State,
        layout: Layout,
        [top, bottom, left]: [f32; 3],
        bar: f32,
        width: f32,
        height: f32,
    ) -> Option<Self> {
        let panel = s.player.panel;
        let view = s.settings.player_view;
        let deck = view == PlayerView::Turntable;
        let lyric_view = s.settings.lyric_view;
        let centered = panel == Panel::Lyrics && lyric_view.centered();
        let short = height < 390. + 76. * layout.scale && width > height * 1.3 && width >= 520.;
        let wide = deck
            && !centered
            && !(panel == Panel::Lyrics && lyric_view.custom_art())
            && width >= 760. * layout.scale.clamp(1., 1.25)
            && width > height * 1.15;
        if panel == Panel::Cover && deck && !short && !wide {
            return Self::tall(s, layout, [top, left], width, height);
        }
        if !short && !wide || panel == Panel::Cover && !deck {
            return None;
        }
        let room = top + 48. + height + bottom - bar;
        let art = if centered {
            Art::None
        } else if deck || view == PlayerView::Vinyl {
            let clearance = if deck {
                (room - 380.).min(width - 820.).clamp(0., 80.)
            } else {
                0.
            };
            let reach = (room - clearance) * 0.64;
            let radius = reach.min(width * 0.30);
            let center = [left + width - radius * 0.58, bar + clearance + reach];
            Art::Record(Turntable::new(radius, center))
        } else {
            Art::Cover {
                side: (height - SEEK - 8.).min(width * 0.38),
            }
        };
        let x = match art {
            Art::Cover { side } => left + EDGE + side + GAP,
            _ => left + EDGE,
        };
        let end = left + width - EDGE;
        let (words_end, title_end) = match art {
            Art::Record(deck) => {
                let edge = deck.pivot[0] - deck.reach * 0.27;
                (edge, edge + 4.)
            }
            _ => (end, 0.),
        };
        let actions = match s.player.panel {
            Panel::Lyrics if !s.lines().is_empty() => 162.,
            _ => 0.,
        };
        let title_x = x.max(left + 72.);
        let title_width = if title_end > 0. {
            title_end - title_x
        } else {
            end - title_x - actions
        };
        Some(Self {
            art,
            x: x - left,
            width: words_end - x,
            title: (title_x, title_width.max(0.)),
            top,
            height,
            scale: layout.scale.min(1.25),
            panel,
            tall: false,
        })
    }

    /// Upright, the record reaches past the right edge and the arm starts under the header.
    fn tall(
        s: &State,
        layout: Layout,
        [top, left]: [f32; 2],
        width: f32,
        height: f32,
    ) -> Option<Self> {
        let room = (width - 2. * EDGE).min(480.);
        // Allow the title to wrap above the time scale without touching the platter.
        let mut controls = 210. + 84. * layout.scale;
        if !s.settings.hide_format {
            controls += FORMAT_TARGET - 16. * layout.scale.min(1.25);
        }
        if actions::stacked_transport(layout, room) {
            controls += 56.;
        }
        if s.player.timer_open {
            controls += actions::timer_height(s, layout, room) + 8.;
        } else if s.player.rating_open {
            controls += STAR_SIZE + 44.;
        }
        let radius = ((height - controls) / 1.86).min(width * 0.62).min(420.);
        if radius < 120. {
            return None;
        }
        let center_y = top + 52. + radius * 0.957;
        // Fit between the rating and the original bottom edge above the title.
        let (radius, center_y) = if s.centered_record_rating() {
            let start = top + 48. + RECORD_GAP;
            let radius = (center_y + radius - start) * 0.5;
            (radius, start + radius)
        } else {
            (radius, center_y)
        };
        let center = [left + width * 0.5 + radius * 0.16, center_y];
        Some(Self {
            art: Art::Record(Turntable::new(radius, center)),
            x: (width - room) / 2.,
            width: room,
            title: (left, 0.),
            top,
            height,
            scale: layout.scale,
            panel: Panel::Cover,
            tall: true,
        })
    }

    /// The record always plays in the dark, like the usual vinyl player.
    pub(super) fn dark(&self) -> bool {
        matches!(self.art, Art::Record(_))
    }

    pub(super) fn stationary_platter(&self, s: &State) -> Option<El> {
        let Art::Record(deck) = self.art else {
            return None;
        };
        let colors = art::palette(s.cover_id(s.selected)).vinyl_colors();
        // The live record takes over in the same frame. An exit fade would
        // leave a second platter and shadow behind during a reversal.
        Some(
            deck.place_record(visuals::vinyl(deck.radius * 2.).pixels(&s.player.platter(colors)))
                .transition(rune::Transition::none()),
        )
    }

    /// The artwork, the turntable's arm and the title. They reach past the body,
    /// under the header and the display's cutout.
    pub(super) fn backdrop(
        &self,
        s: &State,
        layout: Layout,
        t: &Strings,
        motion: visuals::RecordMotion,
        shown: f32,
    ) -> Vec<El> {
        let mut parts = Vec::with_capacity(4);
        let now = progress(s);
        if let Art::Record(deck) = self.art {
            let record = deck.place_record(visuals::lit_record(
                s,
                t,
                deck.radius * 2.,
                deck.groove(now.fraction),
                motion,
            ));
            parts.push(if self.panel == Panel::Cover {
                cover_gestures(record.key("stage-art"), true)
            } else {
                open_player(record, s, t)
            });
            parts.extend(arm(s, layout, t, deck, &now));
            // The record rolls in from the side as the player opens.
            let away = deck.radius * 0.5 * (1. - shown);
            parts = parts
                .into_iter()
                .map(|part| part.offset(away, 0.).offset_motion(rune::Spring::NONE))
                .collect();
        }
        if self.panel == Panel::Cover {
            return parts;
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
        let mut line = row().w_full().child(artist_link(
            s,
            Layout::player_text(credit, 13. * self.scale, 480., ink)
                .truncate()
                .min_w(0.),
        ));
        if matches!(self.art, Art::Record(_)) {
            let [from, to] = &now.times;
            line = line.child(clock(layout, &format!(" · {from} · {to}")).key("stage-time"));
        }
        let name = &s.catalog.tracks()[s.selected].title;
        parts.push(
            heading
                .absolute(self.title.0, self.top)
                .size(self.title.1, 48.)
                .child(
                    crate::look::arriving(col(), "stage-song", s.selected)
                        .w(0.)
                        .grow(1.)
                        .child(
                            Layout::player_text(name, 17. * self.scale, 700., layout.primary)
                                .truncate(),
                        )
                        .child(line),
                ),
        );
        parts
    }

    pub(super) fn body(
        &self,
        s: &State,
        layout: Layout,
        t: &'static Strings,
        cx: &Cx<State>,
    ) -> El {
        // The list has its own entrance. Keep the transport in place.
        match self.panel {
            Panel::Cover => {
                crate::look::entering(self.song(s, layout, t).key("stage-cover"), [-16., 0.])
            }
            Panel::Lyrics => self.words(s, layout, t, cx).key("stage-lyrics"),
            Panel::Queue => self.words(s, layout, t, cx).key("stage-queue"),
        }
    }

    /// The song's name and its controls, beside or below the record.
    fn song(&self, s: &State, layout: Layout, t: &Strings) -> El {
        let compact = !self.tall && self.height < 340. * self.scale;
        let inset = if self.tall || compact {
            0.
        } else {
            (self.width * 0.085).clamp(12., 72.)
        };
        let spacious = !self.tall && self.height >= 390. && self.width >= 520.;
        let width = (self.width - inset).min(if spacious { 480. } else { 520. });
        let size = if self.tall {
            30.
        } else if compact {
            28.
        } else {
            (self.width * 0.082).clamp(34., 54.)
        };
        let title = &s.catalog.tracks()[s.selected].title;
        let (title, credit, ink) = if s.status == Status::Failed {
            (title.as_ref(), t.failed.into(), layout.accent)
        } else {
            let (title, credit) = song_credit(title, s.playback_credit(s.selected));
            (title, credit, layout.secondary)
        };
        let song = crate::look::arriving(col(), "stage-song", s.selected)
            .w(0.)
            .grow(1.)
            .gap(if spacious { 8. } else { 4. })
            .child(
                Layout::player_text(title, size * self.scale, 720., layout.primary)
                    .max_lines(2)
                    .wrap_anywhere(),
            )
            .child(artist_link(
                s,
                Layout::player_text(&credit, (size * 0.42).max(16.) * self.scale, 490., ink)
                    .truncate(),
            ));
        let mut heading = row().w_full().center_y().gap(12.).child(song);
        if !compact {
            heading = heading.child(current_favorite("favorite", s, layout, t));
        }
        let mut column = col().w(width).child(heading);
        if compact {
            let [from, to] = progress(s).times;
            let mut times = row()
                .w_full()
                .center_y()
                .gap(12.)
                .child(clock(layout, &format!("{from} · {to}")));
            if !s.settings.hide_format {
                times = times.child(quality_badge(s, layout, t, |value| clock(layout, value)));
            }
            column = column.child(times.mt(12.));
        } else {
            column = column.child(
                timeline(s, layout, t, width, "deck-timeline-seek").mt(if spacious {
                    20.
                } else {
                    10.
                }),
            );
            if !s.settings.hide_format {
                column = column
                    .child(quality_badge(s, layout, t, |value| clock(layout, value)).self_center());
            }
        }
        if s.player.rating_open {
            column = column.child(rating_picker(s, s.selected, layout, t, true).mt(8.));
        } else if s.player.timer_open {
            column = column.child(actions::timer_choices(s, layout, t, width).mt(8.));
        }
        let body = col().w_full().h(self.height).pl(self.x + inset);
        if compact {
            let words = col().w_full().grow(1.).min_h(0.).justify_center();
            return body.child(words.child(column)).child(
                row()
                    .w(self.width)
                    .justify_center()
                    .mt(8.)
                    .child(keys(s, layout, t, self.width)),
            );
        }
        let gap = if self.tall { 6. } else { 18. };
        let column = column
            .child(
                actions::transport(s, layout, t, width)
                    .key("transport")
                    .mt(gap),
            )
            .child(
                actions::utilities(s, layout, t, width)
                    .key("utilities")
                    .mt(gap.min(18.)),
            );
        if self.tall {
            body.justify_end().child(column)
        } else {
            body.justify_center().child(column)
        }
    }

    fn words(&self, s: &State, layout: Layout, t: &'static Strings, cx: &Cx<State>) -> El {
        let straight = |width| timeline(s, layout, t, width, "seek");
        let mut below = KEYS + 8.;
        if matches!(self.art, Art::None) {
            below += SEEK;
        }
        let words = media(s, layout, t, self.width, (self.height - below).max(96.), cx);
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

fn timeline(s: &State, layout: Layout, t: &Strings, width: f32, key: &'static str) -> El {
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
            seek_slider(key, t, now.value, now.total)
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

/// The needle travels from the rim to the label over the song. Dragging it seeks.
fn arm(s: &State, layout: Layout, t: &Strings, deck: Turntable, now: &Progress) -> Vec<El> {
    const TOUCH: f32 = 34.;
    let held = s.player.preview.is_some();
    let total = now.total;
    // The lower half of the arm, over everything it sweeps.
    let (start, end) = (deck.needle(0.), deck.needle(1.));
    let top = deck.pivot[1] + deck.reach * 0.42;
    let origin = [start[0] - TOUCH, top];
    let size = [end[0] - start[0] + 2. * TOUCH, start[1] + TOUCH - top];
    let slider = seek_control(t, now.value, total)
        .key("seek")
        .on_drag(move |s: &mut State, drag, tx| {
            let at = [origin[0] + drag.x, origin[1] + drag.y];
            seek_drag(s, drag, tx, deck.fraction(at), total);
        })
        .absolute(origin[0], origin[1])
        .size(size[0], size[1])
        .radius(TOUCH);
    let length = deck.reach / 0.95;
    let angle = deck.arm(now.fraction) - FRAC_PI_2;
    let mut parts = Vec::with_capacity(3);
    parts.push(
        el().absolute(deck.pivot[0], deck.pivot[1])
            .size(0., 0.)
            .children(visuals::seek_arm(length, angle, held))
            .inert(),
    );
    parts.push(slider);
    if held {
        let [x, y] = deck.needle(now.fraction);
        parts.push(
            el().key("needle-time")
                .absolute(x + 26., y - 18.)
                .h(36.)
                .px(13.)
                .center()
                .radius(18.)
                .fill(Color::BLACK.alpha(0.72))
                .child(Layout::player_text(
                    &now.times[0],
                    17. * layout.scale.min(1.25),
                    700.,
                    Color::WHITE,
                ))
                .inert(),
        );
    }
    parts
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
        open_panel(size, scale, view, Panel::Lyrics)
    }

    fn open_panel(
        size: (f32, f32),
        scale: f32,
        view: PlayerView,
        panel: Panel,
    ) -> rune::Runtime<State> {
        let mut state = State {
            library_ready: true,
            ..State::default()
        };
        state.catalog = girabrani_library::Catalog::album();
        state.settings.player_view = view;
        state.player.open = true;
        state.player.panel = panel;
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
    fn hand_turn_previews_then_seeks_or_cancels_on_phone_and_desktop() {
        for size in [(412., 892.), (1360., 820.)] {
            for view in [PlayerView::Turntable, PlayerView::Vinyl] {
                let mut rt = open_panel(size, 1., view, Panel::Cover);
                rt.update(|s, _| {
                    // The Home shelf has a decorative record with the same key.
                    s.settings.hide_vinyl = true;
                    s.output = Some(crate::Output::new(std::sync::Arc::new(|_, _, _| {})));
                    s.sync_playback(1, Status::Paused, 5_000);
                });
                settle(&mut rt);
                let [x, y, w, h] = rt
                    .presented("stage-art")
                    .or_else(|| rt.presented("vinyl"))
                    .unwrap()
                    .0;
                let (x, y, radius) = (x + w * 0.5, y + h * 0.5, w.min(h) * 0.40);
                for (id, phase) in [(1, TouchPhase::Cancelled), (2, TouchPhase::Ended)] {
                    let start = id as f64;
                    rt.touch(id, TouchPhase::Started, x, y - radius, start);
                    rt.touch(
                        id,
                        TouchPhase::Moved,
                        x + radius * 0.7,
                        y - radius * 0.7,
                        start + 0.08,
                    );
                    rt.touch(id, TouchPhase::Moved, x + radius, y, start + 0.16);
                    rt.frame(1. / 120.);
                    assert_eq!(
                        rt.state.player.preview,
                        Some(11_000),
                        "{size:?} {x} {y} {radius}"
                    );
                    assert_eq!(rt.state.player.elapsed(), 5_000);
                    rt.touch(id, phase, x + radius, y, start + 0.20);
                    rt.frame(1. / 120.);
                    assert_eq!(rt.state.player.preview, None);
                    assert_eq!(rt.state.selected, 1);
                    assert_eq!(
                        rt.state.player.elapsed(),
                        if id == 1 { 5_000 } else { 11_000 }
                    );
                }
            }
        }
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
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    fn the_turntable_stays_below_the_title_bar() {
        for size in [(915., 412.), (844., 390.), (760., 400.), (568., 440.)] {
            let mut rt = open(size, 1., PlayerView::Vinyl);
            rt.set_safe_area([0.; 4]);
            rt.headless_chrome(rune::Chrome::DEFAULT, Some(crate::desktop::TITLEBAR), false);
            settle(&mut rt);
            let [_, _, _, bar] = rt.presented("window-titlebar").unwrap().0;
            for key in ["stage-art", "tonearm"] {
                let [_, y, _, _] = rt.presented(key).expect(key).0;
                assert!(y >= bar, "{key} at {size:?}: {y} under {bar}");
            }
        }
    }

    #[test]
    fn the_turntable_fits_every_window_and_its_record_stays_for_lyrics_and_queue() {
        for size in [
            (430., 840.),
            (700., 900.),
            (915., 412.),
            (1080., 720.),
            (1568., 850.),
        ] {
            let mut rt = open(size, 1., PlayerView::Turntable);
            rt.update(|s, _| s.player.panel = Panel::Cover);
            settle(&mut rt);
            for key in [
                "seek",
                "favorite",
                "player-play",
                "lyrics",
                "queue",
                "collapse",
            ] {
                let [x, y, w, h] = rt.presented(key).expect(key).0;
                assert!(
                    x >= 0. && y >= 24. && x + w <= size.0 + 1. && y + h <= size.1 - 20.,
                    "{key} at {size:?}: {x} {y} {w} {h}"
                );
            }
            let [_, y, w, h] = rt.presented("stage-art").unwrap().0;
            assert!(
                w > size.0.min(size.1) * 0.6,
                "small record at {size:?}: {w}"
            );
            if size.0 < size.1 {
                let title = rt.presented("stage-song-0").unwrap().0;
                assert!(
                    title[1] >= y + h * 0.95,
                    "the record hides the title at {size:?}"
                );
                continue;
            }
            let record = rt.presented("stage-art").unwrap().0;
            for panel in ["lyrics", "queue"] {
                tap(&mut rt, panel);
                assert_eq!(rt.presented("stage-art").unwrap().0, record);
            }
            tap(&mut rt, "queue");
            assert!(rt.state.player.panel == Panel::Cover);
        }
        let mut restored = State::default();
        let mut state = State::default();
        state.settings.player_view = PlayerView::Turntable;
        restored.restore(&state.snapshot());
        assert!(restored.settings.player_view == PlayerView::Turntable);
    }

    #[test]
    fn the_stationary_platter_stays_under_the_live_record_when_seeking() {
        let state = State {
            catalog: girabrani_library::Catalog::album(),
            library_ready: true,
            ..State::default()
        };
        let view = |s: &State, cx: &mut Cx<State>| {
            let (layout, strings) = crate::appearance(s, cx);
            let stage = Stage::tall(s, layout, [24., 0.], 412., 820.).unwrap();
            // Exercise both paint paths on the same host, including a return
            // to direct painting when the user starts dismissing the sheet.
            let cached_platter = s.player.preview.is_some();
            let motion = visuals::RecordMotion {
                reduced: cx.is_reduced_motion(),
                hidden: false,
                groove_reveal: 1.,
                cached_platter,
            };
            let mut base = el().absolute(0., 0.).w_full().h_full().inert();
            if cached_platter {
                base = base
                    .child(stage.stationary_platter(s).unwrap())
                    .clip_x()
                    .cache();
            }
            el().w_full()
                .h_full()
                .mount_whole()
                .transition(rune::Transition::none())
                .child(base)
                .children(stage.backdrop(s, layout, strings, motion, 1.))
        };
        let mut rt = rune::Runtime::new(state, view, (412., 914.), rune::Env::default());
        settle(&mut rt);
        let bounds = rt.presented("stage-art").unwrap().0;
        for preview in [Some(10_000), Some(70_000), None, Some(10_000), None] {
            rt.update(move |s, _| s.player.preview = preview);
            rt.frame(1. / 120.);
            assert_eq!(rt.presented("stage-art").unwrap().0, bounds);
            let platters = rt.instances().iter().filter(|item| {
                // The groove lighting can share the same bounding box.
                item.kind() == Some(rune::render::Kind::Image)
                    && item
                        .rect
                        .into_iter()
                        .zip(bounds)
                        .all(|(a, b)| (a - b).abs() <= 1.)
            });
            assert_eq!(platters.count(), 1, "during platter handoff at {preview:?}");
            let shadows = rt.instances().iter().filter(|item| {
                item.kind() == Some(rune::render::Kind::Shadow)
                    && (item.rect[2] - bounds[2]).abs() <= 1.
            });
            assert_eq!(shadows.count(), 1, "during platter handoff at {preview:?}");
        }
    }

    #[test]
    fn needle_and_seek_are_inverses_across_turntable_sizes() {
        for radius in [48., 96., 155.5, 212., 512.] {
            let deck = Turntable::new(radius, [12. + radius, 90. + radius]);
            let mut previous = OUTER;
            for tick in 0..=1024 {
                let fraction = tick as f32 / 1024.;
                let groove = deck.groove(fraction);
                assert!(groove <= previous + 1e-6 && groove >= INNER - 1e-6);
                assert!((deck.fraction(deck.needle(fraction)) - fraction).abs() < 2e-6);
                previous = groove;
            }
        }
    }

    #[test]
    fn dragging_the_arm_moves_through_the_song() {
        let deck = Turntable::new(260., [760., 250.]);
        for fraction in [0., 0.3, 0.5, 1.] {
            assert!((deck.fraction(deck.needle(fraction)) - fraction).abs() < 0.001);
        }
        assert!((deck.groove(0.) - OUTER).abs() < 0.001);
        assert!((deck.groove(1.) - INNER).abs() < 0.001);

        let mut rt = open((915., 412.), 1., PlayerView::Vinyl);
        let total = girabrani_library::duration_ms(rt.state.selected) as f32;
        let [x, y, w, h] = rt.presented("seek").unwrap().0;
        let low = y + h - 40.;
        let mut last = -1.;
        rt.touch(1, TouchPhase::Started, x + 20., low, 0.);
        for step in 1..=8 {
            let at = x + 20. + (w - 40.) * step as f32 / 8.;
            rt.touch(1, TouchPhase::Moved, at, low, 0.02 * f64::from(step));
            rt.frame(0.016);
            let heard = rt.state.player.preview.unwrap() as f32 / total;
            assert!(heard >= last, "{heard} after {last}");
            last = heard;
        }
        assert!(last > 0.95);
        assert!(rt.find("needle-time").is_some());
        rt.touch(1, TouchPhase::Ended, x + w - 20., low, 0.3);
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
        rt.touch(1, TouchPhase::Started, 860., 330., 0.);
        rt.touch(1, TouchPhase::Ended, 860., 330., 0.05);
        settle(&mut rt);
        assert!(rt.state.player.panel == Panel::Cover);
    }
}

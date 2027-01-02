//! Alternate cover treatments use the same sheet, gestures and transport as Classic.
use super::*;
use rune::{Curve, Tween};
use std::f32::consts::{PI, TAU};

pub(super) fn glass(content: El, width: f32, blur: bool, progress: f32) -> El {
    let mut panel = col()
        .key("player-controls-panel")
        .w(width + 24.)
        .self_center()
        .px(12.)
        .pt(16.)
        .pb(12.)
        .radius(30.)
        .continuous_corners()
        .fill(Color::BLACK.alpha(if blur { 0.51 } else { 0.84 }))
        .border_gradient(1., Color::WHITE.alpha(0.32), Color::WHITE.alpha(0.08))
        .shadow(12., 36., Color::BLACK.alpha(0.22))
        .opacity(progress)
        .opacity_motion(rune::Spring::NONE);
    if blur {
        panel = panel.backdrop_blur(rune::BackdropBlur::new(25.).saturate(1.35));
    }
    panel.child(content)
}

pub(super) fn route_button(state: &State, l: Layout, t: &Strings) -> El {
    #[cfg(target_os = "ios")]
    if (state.pages.current().is_none()
        || (state.plain_player()
            && state.pages.current() == Some(crate::pages::Route::Track(state.selected))))
        && state.player.open
        && let Some(view) = state
            .player
            .route_picker
            .get_or_init(girabrani_platform::glass::route_picker)
    {
        return el().key("player-output").size(48., 48.).native_view(view);
    }
    const ROUTE: Icon = Icon {
        name: "player-output",
        view: 24.,
        body: r#"<path d="M5.7 19a10 10 0 1 1 12.6 0M8 16a6 6 0 1 1 8 0" stroke="currentColor" stroke-width="1.8" fill="none" stroke-linecap="round"/><path d="M12 15l5 7H7z" fill="currentColor"/><circle cx="12" cy="11" r="2" fill="currentColor"/>"#,
    };
    let button = el()
        .size(48., 48.)
        .radius(24.)
        .center()
        .key("player-output")
        .focusable(true)
        .role("button")
        .label(t.output)
        .press_fill(l.primary.alpha(0.18))
        .on_press(|s: &mut State, tx: &mut rune::Tx| {
            #[cfg(target_os = "android")]
            if girabrani_platform::show_output_switcher() {
                return;
            }
            s.show(crate::pages::Route::Output, tx);
        });
    if state.record_header() && l.style == crate::Style::Liquid {
        button
            .press_scale(0.94)
            .press_scale_snap_reduced_motion(true)
            .child(l.record_header_icon(&ROUTE))
    } else if l.inline_buttons() {
        l.press_lens(button)
            .child(icon(&ROUTE, 24.).color(l.primary))
    } else {
        button.child(icon(&ROUTE, 24.).color(l.primary))
    }
}

pub(super) fn transport(s: &State, l: Layout, t: &Strings, width: f32) -> El {
    use crate::controls::{Transport, buttons};
    if s.settings.hide_controls_panel {
        return buttons(s, l, t, Transport::Fullscreen(width)).self_center();
    }
    let route = route_button(s, l, t);
    let leading = if s.settings.hide_player_rating {
        el().size(48., 48.)
    } else {
        rating(s, l, t, false)
    };
    let actions = row().center_y().w_full().justify_between().child(leading);
    if width < 316. || l.scale > 1.3 {
        return col()
            .center()
            .w_full()
            .child(buttons(s, l, t, Transport::Player(width)))
            .child(actions.child(route));
    }
    actions
        .child(buttons(s, l, t, Transport::Player(width - 116.)))
        .child(route)
}

pub(super) fn backdrop(base: El, id: usize, vinyl: bool, width: f32, blurred: bool) -> El {
    let palette = art::palette(id);
    let [vivid, light, _] = palette.vinyl_colors().map(Color::srgb);
    let colors = palette.surface_colors(true);
    let dominant = Color::srgb(colors.top);
    let ground = Color::srgb(colors.base);
    if cfg!(target_os = "android") && vinyl {
        // Fold the dark overlay into the record's light. The outside of the
        // radial gradient is already dark where the transport sits.
        return base.radial_gradient(
            [0.33, 0.3],
            width * 0.85,
            [
                (0., light.mix(vivid, 0.55).mix(Color::BLACK, 0.30)),
                (0.36, vivid.mix(Color::BLACK, 0.73)),
                (1., ground),
            ],
        );
    }
    let mut field = if vinyl {
        base.radial_gradient(
            [0.33, 0.3],
            width * 0.85,
            [
                (0., light.mix(vivid, 0.55)),
                (0.36, vivid.mix(Color::BLACK, 0.55)),
                (1., ground.mix(dominant, 0.60)),
            ],
        )
    } else {
        base.gradient(dominant, ground)
    };
    if blurred && !vinyl {
        field = field.child(
            el().absolute(0., 0.)
                .w_full()
                .h_full()
                .pixels_fit(art::sleeve(id), rune::SurfaceFit::Fill)
                .blur(42.)
                .opacity(0.62),
        );
    }
    field.child(el().absolute(0., 0.).w_full().h_full().linear_gradient(
        PI,
        [
            (0., Color::BLACK.alpha(0.58)),
            (0.33, Color::BLACK.alpha(0.22)),
            (0.68, ground.alpha(0.68)),
            (1., ground.mix(Color::BLACK, 0.36).alpha(0.96)),
        ],
    ))
}

/// The cover as large as the window, dark enough for verses to sit on it.
pub(super) fn cover_field(base: El, image: &rune::Pixels) -> El {
    let layer = || el().absolute(0., 0.).w_full().h_full();
    base.fill(Color::BLACK)
        .child(layer().pixels_fit(image, rune::SurfaceFit::Fill))
        .child(layer().fill(Color::BLACK.alpha(0.42)))
        .child(layer().linear_gradient(
            PI,
            [
                (0., Color::BLACK.alpha(0.30)),
                (0.35, Color::BLACK.alpha(0.)),
                (0.62, Color::BLACK.alpha(0.16)),
                (1., Color::BLACK.alpha(0.70)),
            ],
        ))
}

/// One turn of the record, in milliseconds of music.
const TURN: u32 = 6_000;
const HAND_TURN: f32 = 24_000.;

/// A hand turn covers 24 seconds. The printed label follows the finger
/// one-to-one, then the motor resumes at its original speed on release.
fn turn_position(position: f32, delta: f32, total: u32) -> f32 {
    let arc = (delta + PI).rem_euclid(TAU) - PI;
    (position + arc * (HAND_TURN / TAU)).clamp(0., total as f32)
}

pub(super) fn turn_record(s: &mut State, drag: &mut rune::Drag, tx: &mut rune::Tx) -> bool {
    let radius = drag.w.min(drag.h) * 0.5;
    let point = |x: f32, y: f32| (x - drag.w * 0.5, y - drag.h * 0.5);
    if drag.phase == Phase::Down {
        let (x, y) = point(drag.start_x, drag.start_y);
        let total = girabrani_library::duration_ms(s.selected);
        // Keep the label, corners and non-seekable tracks available for swipes.
        if !(radius * 0.65..=radius).contains(&x.hypot(y))
            || total == 0
            || s.status == Status::Failed
            || s.player.preview.is_some()
        {
            drag.data_xy = [0.; 2];
            return false;
        }
        let from = s.player.elapsed().min(total) as f32;
        // Scratch belongs to this pointer. The two flags mean rim hit and
        // threshold passed, so an ordinary tap never submits a seek.
        drag.data_xy = [1., 0.];
        drag.data_rect = [y.atan2(x), from, from, s.player.spin_offset_ms as f32];
        return true;
    }
    let [angle, start, pos, original] = drag.data_rect;
    if drag.data_xy[0] == 0. {
        return false;
    }
    if drag.data as usize != s.selected {
        return true;
    }
    let released = drag.phase == Phase::Up;
    if drag.data_xy[1] == 0. && drag.dx.hypot(drag.dy) < 5. {
        return true;
    }
    let (x, y) = point(drag.x, drag.y);
    let total = girabrani_library::duration_ms(s.selected);
    // Crossing the spindle must not jump to the opposite side of the song.
    let (angle, pos) = if x.hypot(y) < radius * 0.32 {
        (f32::NAN, pos)
    } else {
        let next = y.atan2(x);
        (
            next,
            if angle.is_nan() {
                pos
            } else {
                turn_position(pos, next - angle, total)
            },
        )
    };
    drag.data_xy[1] = 1.;
    drag.data_rect = [angle, start, pos, original];
    tx.instant();
    let ms = pos.round() as u32;
    let correction = 1. - TURN as f32 / HAND_TURN;
    s.player.spin_offset_ms =
        (original - (pos - start) * correction).rem_euclid(TURN as f32) as u32;
    if released {
        s.player.preview = None;
        if drag.cancelled() || total == 0 || s.status == Status::Failed {
            s.player.spin_offset_ms = original as u32;
        } else {
            s.seek(ms);
        }
    } else {
        s.player.preview = Some(ms);
    }
    true
}

#[test]
fn hand_turn_crosses_the_seam_and_stays_within_the_song() {
    let arc = TAU / 24.;
    assert_eq!(turn_position(5_000., arc - TAU, 15_000).round(), 6_000.);
    assert_eq!(turn_position(5_000., TAU - arc, 15_000).round(), 4_000.);
    assert_eq!(turn_position(10., -arc, 15_000), 0.);
    assert_eq!(turn_position(14_999., arc, 15_000), 15_000.);
}

/// How long the record takes to reach speed, and to coast to a stop.
const COAST: f32 = 1.4;
/// Longer than any track, so the turn never has to restart mid-song.
const SPIN: Duration = Duration::from_secs(4 * 3600);
/// How far the drawn turn may drift from playback before it restarts from the real position.
const DRIFT: u32 = 60;

fn turned(ms: u32) -> f32 {
    (ms % TURN) as f32 * TAU / TURN as f32
}

/// The turn a record loses while reaching speed. Easing it in and out over `COAST` gives
/// constant acceleration, since the curve starts at exactly the playing speed.
fn lag(speed: f32) -> f32 {
    -speed * COAST * 1000. * TAU / TURN as f32 * 0.5
}

fn coast() -> Curve {
    Curve::tween(COAST, rune::Easing::cubic(1. / 3., 2. / 3., 2. / 3., 1.))
}

/// A playing record turns on the display's own clock, without rebuilding the player.
pub(super) struct Spin {
    turn: Tween<f32>,
    began: Instant,
    from_ms: u32,
    speed: f32,
}

impl Spin {
    fn new(from_ms: u32, speed: f32) -> Self {
        let from = turned(from_ms);
        let turns = SPIN.as_millis() as f32 * speed / TURN as f32;
        Self {
            turn: Tween::linear(from, from + turns * TAU, SPIN),
            began: Instant::now(),
            from_ms,
            speed,
        }
    }

    fn position(&self) -> u32 {
        let elapsed = self.began.elapsed().as_secs_f64() * 1000. * f64::from(self.speed);
        (self.from_ms + (elapsed % f64::from(TURN)) as u32) % TURN
    }

    pub(super) fn offset_at(&self, ms: u32) -> u32 {
        (self.position() + TURN - ms % TURN) % TURN
    }

    fn follows(&self, ms: u32, speed: f32) -> bool {
        let drift = self.offset_at(ms);
        self.speed == speed && self.began.elapsed() < SPIN && drift.min(TURN - drift) < DRIFT
    }
}

fn platter_position(s: &State, ms: u32, held: Option<&Spin>) -> u32 {
    if s.status == Status::Buffering
        && s.player.preview.is_none()
        && let Some(spin) = held
    {
        return spin.position();
    }
    (ms % TURN + s.player.spin_offset_ms) % TURN
}

fn keep_spin(held: &mut Option<Spin>, (ms, speed): (u32, f32), turning: bool) -> Option<&Spin> {
    let last = held.take();
    if !turning {
        return None;
    }
    let spin = last
        .filter(|spin| spin.follows(ms, speed))
        .unwrap_or_else(|| Spin::new(ms, speed));
    Some(held.insert(spin))
}

impl Player {
    pub(crate) fn request_record(&self, colors: [u32; 3]) {
        self.pressing.request_if_changed(&colors, |colors| {
            #[cfg(target_os = "android")]
            art::warm_player_parts();
            (colors, art::pressed(colors))
        });
    }

    pub(crate) fn poll_record(&mut self) -> bool {
        #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
        let updated = self.fullscreen.poll(self.open);
        #[cfg(any(target_os = "android", target_os = "ios", target_env = "ohos"))]
        let updated = false;
        let Some(record) = self.pressing.take() else {
            return updated;
        };
        self.record = Some(record);
        if self.open {
            updated || self.panel == Panel::Cover
        } else {
            cfg!(target_os = "android")
        }
    }

    // Never wait for a full pressing in a frame. Use a small disc until
    // the matching full-size one lands, even after rapid skips.
    pub(super) fn platter(&self, colors: [u32; 3]) -> rune::Pixels {
        self.request_record(colors);
        if let Some(record) = &self.record
            && record.0 == colors
        {
            return record.1.clone();
        }
        art::small_record(colors)
    }
}

pub(super) fn record(
    s: &State,
    t: &Strings,
    side: f32,
    grow: f32,
    reduced: bool,
    wide: bool,
    hidden: bool,
) -> El {
    let ms = s.player.preview.unwrap_or_else(|| s.player.elapsed());
    let mut held = s.player.spin.borrow_mut();
    let platter = platter_position(s, ms, held.as_ref());
    let phase = if reduced { 0. } else { turned(platter) };
    // The mini-player's single picture becomes the printed label.
    let print = side * (1. - grow * 0.65);
    let label = artwork(s, t, print);
    let id = s.cover_id(s.selected);
    let speed = (100 + i16::from(s.player.tempo_delta)) as f32 / 100.;
    // Seeking and buffering keep the needle down and the platter powered.
    let engaged = s.status.active();
    let lag = if engaged && !reduced { lag(speed) } else { 0. };
    let duration = girabrani_library::duration_ms(s.selected).max(1);
    let arm = tonearm(
        side,
        grow,
        engaged.then(|| (ms as f32 / duration as f32).min(1.)),
    );
    let turning = engaged && s.player.preview.is_none() && !reduced && grow >= 1. && !hidden;
    let spin = keep_spin(&mut held, (platter, speed), turning);
    let colors = art::palette(id).vinyl_colors();
    // Keep the motor and its coast animation mounted across track changes.
    let record = disc(
        (colors, Some(s.player.platter(colors))),
        (side, print),
        grow,
        phase,
        lag,
        spin,
        label,
        wide && !reduced && grow >= 1.,
    );
    let mut player = el().size(side, side).key("vinyl").child(record);
    if grow >= 1. {
        // The outer scale is independent of the platter's rotation.
        let center = [side / 2.; 2];
        let radius = side / 2. + 7.;
        let start = -PI * 0.5;
        let mut rim = rune::Shape::new().stroke_path(
            &rune::Path::arc(center, radius, start, start + TAU),
            1.5,
            rune::LineCap::Round,
            Color::WHITE.alpha(0.27),
        );
        let angle = TAU * (ms as f32 / duration as f32).min(1.);
        if angle > 0. {
            rim = rim.stroke_path(
                &rune::Path::arc(center, radius, start, start + angle),
                3.,
                rune::LineCap::Round,
                Color::srgb(colors[1]).mix(Color::WHITE, 0.65),
            );
        }
        player = player.child(el().absolute(0., 0.).size(side, side).shape(rim).inert());
    }
    player.child(arm)
}

/// How much of the large record its printed picture covers.
pub(super) const PRINT: f32 = 0.44;

pub(super) struct RecordMotion {
    pub reduced: bool,
    pub hidden: bool,
    pub groove_reveal: f32,
    pub cached_platter: bool,
}

pub(super) fn vinyl(side: f32) -> El {
    el().size(side, side)
        .radius(side * 0.5)
        .shadow(10., 24., Color::BLACK.alpha(0.32))
        .inert()
}

/// A record whose grooves light up from the rim to the needle. `needle` is the
/// needle's distance from the center, as a fraction of the radius.
pub(super) fn lit_record(
    s: &State,
    t: &Strings,
    side: f32,
    needle: f32,
    RecordMotion {
        reduced,
        hidden,
        groove_reveal,
        cached_platter,
    }: RecordMotion,
) -> El {
    let ms = s.player.preview.unwrap_or_else(|| s.player.elapsed());
    let mut held = s.player.spin.borrow_mut();
    let platter = platter_position(s, ms, held.as_ref());
    let phase = if reduced { 0. } else { turned(platter) };
    let speed = (100 + i16::from(s.player.tempo_delta)) as f32 / 100.;
    let playing = s.status.active() && s.player.preview.is_none();
    let spin = keep_spin(&mut held, (platter, speed), playing && !reduced && !hidden);
    let lag = if s.status.active() && !reduced {
        lag(speed)
    } else {
        0.
    };
    let id = s.cover_id(s.selected);
    let colors = art::palette(id).vinyl_colors();
    let label = side * PRINT;
    let picture = artwork(s, t, label);
    let line = (groove_reveal > 0.).then(|| {
        // Grow an opaque stroke. A translucent path tessellates each join,
        // and fading the group would require another disc-sized texture.
        let groove = groove(colors, side, needle, groove_reveal);
        let rotating = match spin {
            Some(spin) => groove.live_rotation(&spin.turn),
            None => groove.rotate(phase).rotate_motion(rune::Spring::NONE),
        };
        rotating
            .key("platter-groove")
            .transition(rune::Transition::none())
    });
    // Screen blending needs a separate pipeline and a disc-sized target.
    // On Android composite the radial light directly over the record.
    let light = glow(colors, side, needle);
    let light = if cfg!(target_os = "android") {
        light
    } else {
        light.blend_mode(rune::BlendMode::Screen)
    };
    el().size(side, side)
        .child(disc(
            (colors, (!cached_platter).then(|| s.player.platter(colors))),
            (side, label),
            1.,
            phase,
            lag,
            spin,
            picture,
            !reduced,
        ))
        .child(light)
        .children(line)
}

/// The record beside the desktop queue. It shares its turn with the player's,
/// and rests as a plain picture while the player covers it.
pub(crate) fn stage_record(s: &State, side: f32, effects: bool, covered: bool) -> El {
    let cover = s.cover_id(s.selected);
    let colors = art::palette(cover).vinyl_colors();
    let label = side * PRINT;
    let picture = el().size(label, label).pixels(art::large(cover));
    let ms = s.player.preview.unwrap_or_else(|| s.player.elapsed());
    if covered {
        let phase = turned((ms % TURN + s.player.spin_offset_ms) % TURN);
        return el()
            .size(side, side)
            .radius(side * 0.5)
            .center()
            .pixels(&art::small_record(colors))
            .child(
                picture
                    .radius(label * 0.5)
                    .rotate(if effects { phase } else { 0. })
                    .rotate_motion(rune::Spring::NONE),
            );
    }
    let speed = (100 + i16::from(s.player.tempo_delta)) as f32 / 100.;
    let playing = effects && s.status.active() && s.player.preview.is_none();
    let mut held = s.player.spin.borrow_mut();
    let platter = platter_position(s, ms, held.as_ref());
    let spin = keep_spin(&mut held, (platter, speed), playing);
    disc(
        (colors, Some(s.player.platter(colors))),
        (side, label),
        1.,
        if effects { turned(platter) } else { 0. },
        if playing { lag(speed) } else { 0. },
        spin,
        picture,
        false,
    )
}

/// Light on the grooves already played, strongest beside the needle.
pub(super) fn glow(colors: [u32; 3], side: f32, needle: f32) -> El {
    const RIM: f32 = 0.955;
    let light = Color::srgb(colors[1]).mix(Color::WHITE, 0.25);
    let vivid = Color::srgb(colors[0]);
    let start = needle.min(RIM - 0.004);
    if cfg!(target_os = "android") {
        // The illuminated band runs from the needle to the rim. A circular
        // border paints it once even as the needle moves through the song.
        let diameter = side * RIM;
        let inset = (side - diameter) * 0.5;
        return el()
            .size(diameter, diameter)
            .absolute(inset, inset)
            .radius(diameter * 0.5)
            .border_gradient(
                (RIM - start) * side * 0.5,
                light.alpha(0.4),
                vivid.alpha(0.22),
            )
            .inert();
    }
    let near = (start + 0.07).min(RIM - 0.002);
    el().size(side, side)
        .absolute(0., 0.)
        .radius(side * 0.5)
        .radial_gradient(
            [0.5, 0.5],
            side * 0.5,
            [
                (0., light.alpha(0.)),
                (start - 0.004, light.alpha(0.)),
                (start, light.alpha(0.55)),
                (near, vivid.alpha(0.44)),
                (RIM, vivid.alpha(0.16)),
                (RIM + 0.004, vivid.alpha(0.)),
                (1., vivid.alpha(0.)),
            ],
        )
        .inert()
}

/// The needle moves every tick, but the angles and modulation only change
/// when a whole wave enters or leaves the ring. Keep just that one profile.
fn groove_points(center: f32, radius: f32) -> Vec<[f32; 2]> {
    thread_local! {
        static PROFILE: std::cell::RefCell<Vec<[f32; 3]>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    let waves = (radius * TAU / 26.).round().max(1.);
    let steps = (waves * GROOVE_SAMPLES) as usize;
    PROFILE.with_borrow_mut(|profile| {
        if profile.len() != steps + 1 {
            profile.clear();
            profile.extend((0..=steps).map(|i| {
                let angle = i as f32 / steps as f32 * TAU;
                let swell = 0.55 + 0.45 * (angle * 3.).sin() * (angle * 5.).cos();
                let (sin, cos) = angle.sin_cos();
                [cos, sin, 3.4 * swell * (angle * waves).sin()]
            }));
        }
        profile
            .iter()
            .map(|&[x, y, offset]| {
                let r = radius + offset;
                [center + r * x, center + r * y]
            })
            .collect()
    })
}

// Rune emits a stroke and join per sample during the sheet fade. Eight
// samples keep both peaks of each 26 dp wave on the Android path.
const GROOVE_SAMPLES: f32 = if cfg!(target_os = "android") { 8. } else { 16. };

/// The groove under the needle: the seek bar's wave, closed into a circle.
pub(super) fn groove(colors: [u32; 3], side: f32, needle: f32, reveal: f32) -> El {
    let ink = Color::srgb(colors[1]).mix(Color::WHITE, 0.72);
    let center = side * 0.5;
    let points = groove_points(center, center * needle);
    el().size(side, side)
        .absolute(0., 0.)
        .shape(rune::Shape::new().stroke(points, 2. * reveal, ink))
        .inert()
}

#[test]
fn groove_tracks_subpixel_seeks_and_resizes_without_rounding_the_radius() {
    for (center, radius) in [(240., 180.), (240., 179.85), (480., 370.), (240., 180.)] {
        let points = groove_points(center, radius);
        let waves = (radius * TAU / 26.).round();
        let steps = (waves * GROOVE_SAMPLES) as usize;
        assert_eq!(points.len(), steps + 1);
        for (i, &point) in points.iter().enumerate() {
            let angle = i as f32 / steps as f32 * TAU;
            let swell = 0.55 + 0.45 * (angle * 3.).sin() * (angle * 5.).cos();
            let r = radius + 3.4 * swell * (angle * waves).sin();
            let (sin, cos) = angle.sin_cos();
            assert_eq!(point, [center + r * cos, center + r * sin]);
        }
    }
}

/// The arm of the lit record, turned to `angle` about a pivot at the origin.
pub(super) fn seek_arm(length: f32, angle: f32, held: bool) -> [El; 2] {
    use crate::look::welcome::{ARM_ORIGIN, arm_image, pivot_image};
    let base = length * 0.27;
    [
        pivot_image(base).absolute(-base * 0.5, -base * 0.5).inert(),
        arm_image(length)
            .key("tonearm")
            .absolute(-length * 0.1, -length * 0.17)
            .origin(0.5, ARM_ORIGIN)
            .rotate(angle)
            .rotate_motion(if held {
                rune::Spring::NONE
            } else {
                rune::Spring::new(0.36, 0.08)
            })
            .inert(),
    ]
}

/// The onboarding turntable has its own needle. Spin the label when it drops.
pub(crate) fn preview_record(id: usize, side: f32, phase: f32, turn: Option<f64>) -> El {
    let colors = art::palette(id).vinyl_colors();
    let label = el().size(side * 0.35, side * 0.35).pixels(art::large(id));
    let label = if let Some(duration) = turn {
        label
            .key("preview-spin")
            .looping(rune::LoopSpec::rotation(duration))
    } else {
        label
    };
    el().size(side, side).child(disc(
        (colors, Some(art::pressed(colors))),
        (side, side * 0.35),
        1.,
        phase,
        0.,
        None,
        label,
        false,
    ))
}

/// Black vinyl, before it has any artwork to take its color from.
pub(crate) fn blank_record(side: f32) -> El {
    el().size(side, side)
        .radius(side * 0.5)
        .shadow(side * 0.045, side * 0.09, Color::BLACK.alpha(0.55))
        .pixels(art::record())
}

/// `played` is the fraction of the track under the needle, or `None` with the arm parked.
fn tonearm(side: f32, grow: f32, played: Option<f32>) -> El {
    const PARKED: f32 = -0.19;
    const OUTER: f32 = -0.04;
    const INNER: f32 = 0.42;
    use crate::look::welcome::{ARM_ORIGIN, arm_image, pivot_image};
    let length = side * 0.5;
    let base = length * 0.27;
    let (x, y) = (side * 0.93, side * 0.07);
    let angle = played.map_or(PARKED, |at| OUTER + (INNER - OUTER) * at);
    el().size(side, side)
        .absolute(0., 0.)
        .child(pivot_image(base).absolute(x - base * 0.5, y - base * 0.5))
        .child(
            arm_image(length)
                .key("tonearm")
                .absolute(x - length * 0.1, y - length * 0.17)
                .origin(0.5, ARM_ORIGIN)
                .rotate(angle)
                .rotate_motion(rune::Spring::new(0.36, 0.08)),
        )
        .opacity(grow * grow)
        .opacity_motion(rune::Spring::NONE)
        .inert()
}

fn disc(
    (colors, pixels): ([u32; 3], Option<rune::Pixels>),
    (side, label): (f32, f32),
    grow: f32,
    phase: f32,
    lag: f32,
    spin: Option<&Spin>,
    artwork: El,
    fly: bool,
) -> El {
    let [vivid, _, dominant] = colors.map(Color::srgb);
    let radius = side * 0.5;
    let dark = dominant.mix(vivid, 0.6).mix(Color::BLACK, 0.55);
    // Keep the full geometry and shadow while the background paints the
    // vinyl. Only opacity switches, with no spring on either handoff.
    let vinyl = match pixels {
        Some(image) => vinyl(side).pixels(&image).opacity(grow),
        None => vinyl(side).opacity(0.),
    };
    let artwork = artwork
        .radius(label * (0.2 + 0.3 * grow))
        .border(1., Color::BLACK.alpha(0.30));
    // Match the stationary sleeve, never its live rotation. Interpolating the
    // spinning child across two covers makes it rewind when the match ends.
    let mut sleeve = el().size(label, label).center();
    if fly {
        sleeve = sleeve
            .matched("listening-cover")
            .matched_motion(crate::look::PANEL_SWITCH);
    }
    el().size(side, side)
        .absolute(0., 0.)
        .transition(rune::Transition::scale(0.9))
        .center()
        .child(vinyl.absolute(0., 0.).opacity_motion(rune::Spring::NONE))
        .child(
            sleeve.child(
                el().key("vinyl-coast")
                    .size(label, label)
                    .radius(label * 0.5)
                    .fill(dark.alpha(grow))
                    .center()
                    .rotate(lag * grow)
                    .rotate_motion(if grow < 1. {
                        rune::Anim::INSTANT
                    } else {
                        coast().into()
                    })
                    .child(match spin {
                        Some(spin) => artwork.live_rotation(&spin.turn),
                        None => artwork
                            .rotate(phase * grow)
                            .rotate_motion(rune::Spring::NONE),
                    }),
            ),
        )
        .child(
            el().size(8., 8.)
                .absolute(radius - 4., radius - 4.)
                .radius(4.)
                .fill(Color::BLACK)
                .border(1., Color::WHITE.alpha(0.65))
                .opacity(grow)
                .inert(),
        )
}

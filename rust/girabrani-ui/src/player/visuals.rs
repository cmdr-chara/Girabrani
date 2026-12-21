//! Alternate cover treatments use the same sheet, gestures and transport as Classic.
use super::*;
use rune::{Curve, Live, Tween};
use std::f32::consts::{PI, TAU};

pub(super) fn glass(content: El, width: f32, blur: bool, progress: f32) -> El {
    let mut panel = col()
        .key("player-controls-panel")
        .w(width + 24.)
        .self_center()
        .px(12.)
        .pt(16.)
        .pb(12.)
        .radius(26.)
        .fill(Color::BLACK.alpha(if blur { 0.33 } else { 0.8 }))
        .border_gradient(1., Color::WHITE.alpha(0.22), Color::WHITE.alpha(0.08))
        .opacity(progress)
        .opacity_motion(rune::Spring::NONE);
    if blur {
        panel = panel.backdrop_blur(rune::BackdropBlur::new(25.).saturate(1.35));
    }
    panel.child(content)
}

pub(super) fn route_button(_state: &State, l: Layout, t: &Strings) -> El {
    #[cfg(target_os = "ios")]
    if (_state.pages.current().is_none()
        || (_state.plain_player()
            && _state.pages.current() == Some(crate::pages::Route::Track(_state.selected))))
        && _state.player.open
        && let Some(view) = _state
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
    el().size(48., 48.)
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
        })
        .child(icon(&ROUTE, 24.).color(l.primary))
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
    let [vivid, light, dominant] = art::palette(id).vinyl_colors().map(Color::srgb);
    let mut field = base.gradient(dominant, dominant.mix(Color::BLACK, 0.78));
    if blurred {
        field = field.child(
            el().absolute(0., 0.)
                .w_full()
                .h_full()
                .pixels_fit(art::sleeve(id), rune::SurfaceFit::Fill)
                .blur(42.)
                .opacity(if vinyl { 0.48 } else { 0.88 }),
        );
    }
    if vinyl {
        field = field.child(el().absolute(0., 0.).w_full().h_full().radial_gradient(
            [0.18, 0.08],
            width * 1.48,
            [
                (0., light),
                (0.42, vivid.alpha(0.82)),
                (1., dominant.alpha(0.)),
            ],
        ));
    }
    field.child(el().absolute(0., 0.).w_full().h_full().linear_gradient(
        PI,
        [
            (0., Color::BLACK.alpha(0.16)),
            (0.33, Color::TRANSPARENT),
            (0.68, Color::BLACK.alpha(if vinyl { 0.60 } else { 0.36 })),
            (1., Color::BLACK.alpha(0.68)),
        ],
    ))
}

/// One turn of the record, in milliseconds of music.
const TURN: u32 = 6_000;
/// How long the record takes to reach speed, and to coast to a stop.
const COAST: f32 = 1.4;
/// Longer than any track, so the turn never has to restart mid-song.
const SPIN: Duration = Duration::from_secs(4 * 3600);
/// How far the drawn turn may drift from playback before it restarts from the real position.
const DRIFT: f32 = 60.;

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

fn sheen_angle(phase: f32) -> f32 {
    -0.45 + phase.sin() * 0.08
}

/// A playing record turns on the display's own clock, without rebuilding the player.
pub(super) struct Spin {
    turn: Tween<f32>,
    sheen: Live<f32>,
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
            sheen: Live::new(sheen_angle(from)),
            began: Instant::now(),
            from_ms,
            speed,
        }
    }

    fn follows(&self, ms: u32, speed: f32) -> bool {
        let played = self.began.elapsed();
        let expected = self.from_ms as f32 + played.as_millis() as f32 * self.speed;
        self.speed == speed && played < SPIN && (expected - ms as f32).abs() < DRIFT
    }
}

pub(super) fn record(s: &State, t: &Strings, side: f32, grow: f32, reduced: bool) -> El {
    let ms = s.player.preview.unwrap_or_else(|| s.player.elapsed());
    let phase = if reduced { 0. } else { turned(ms) };
    let label = artwork(s, t, side * (1. - grow * 0.65));
    let id = s.cover_id(s.selected);
    let playing = s.status == Status::Playing && s.player.preview.is_none();
    let mut held = s.player.spin.borrow_mut();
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
    let spin = if reduced || !playing || grow < 1. || s.pages.current().is_some() {
        *held = None;
        None
    } else {
        let spin = match held.take() {
            Some(spin) if spin.follows(ms, speed) => spin,
            _ => Spin::new(ms, speed),
        };
        spin.sheen.set(sheen_angle(phase));
        Some(held.insert(spin))
    };
    let colors = art::palette(id).vinyl_colors();
    // The arm stays put while one record is swapped for the next.
    let record =
        disc(colors, side, grow, phase, lag, spin.as_deref(), label).key(format!("record-{id}"));
    el().size(side, side).key("vinyl").child(record).child(arm)
}

/// The onboarding turntable has its own needle. Spin the label when it drops.
pub(crate) fn preview_record(id: usize, side: f32, playing: bool) -> El {
    let colors = art::palette(id).vinyl_colors();
    let label = el().size(side * 0.35, side * 0.35).pixels(art::large(id));
    let label = if playing {
        label.looping(rune::LoopSpec::rotation(1.8))
    } else {
        label
    };
    el().size(side, side)
        .child(disc(colors, side, 1., 0., 0., None, label))
}

/// Black vinyl, before it has any artwork to take its color from.
pub(crate) fn blank_record(side: f32) -> El {
    let colors = [0x34363f, 0x9a9dab, 0x15161a];
    let label = el().size(side * 0.35, side * 0.35);
    el().size(side, side)
        .child(disc(colors, side, 1., 0., 0., None, label))
}

/// `played` is the fraction of the track under the needle, or `None` with the arm parked.
fn tonearm(side: f32, grow: f32, played: Option<f32>) -> El {
    const PARKED: f32 = -0.19;
    const OUTER: f32 = -0.04;
    const INNER: f32 = 0.42;
    let width = side * 0.12;
    let height = side * 0.62;
    let [x, y] = [width * 0.5, side * 0.09];
    let tip = y + side * 0.5;
    let unit = side / 380.;
    let metal = Color::srgb(0xe9ebef);
    let shade = Color::srgb(0x8d929b);
    let bar = |w: f32, top: f32, h: f32| [x - w * unit * 0.5, top, w * unit, h];
    let shape = rune::Shape::new()
        .rounded_rect(bar(16., y - 30. * unit, 24. * unit), 4. * unit, shade)
        .rounded_rect(
            bar(5., y - 10. * unit, tip - y - 12. * unit),
            2.5 * unit,
            metal,
        )
        .rounded_rect(bar(13., tip - 26. * unit, 28. * unit), 3. * unit, metal)
        .rounded_rect(bar(13., tip - 6. * unit, 8. * unit), 3. * unit, shade)
        .rounded_rect(bar(34., y - 17. * unit, 34. * unit), 17. * unit, shade)
        .rounded_rect(bar(24., y - 12. * unit, 24. * unit), 12. * unit, metal)
        .rounded_rect(bar(8., y - 4. * unit, 8. * unit), 4. * unit, shade);
    let angle = played.map_or(PARKED, |at| OUTER + (INNER - OUTER) * at);
    el().size(width, height)
        .key("tonearm")
        .absolute(side * 0.93 - x, side * 0.07 - y)
        .shape(shape)
        .origin(0.5, y / height)
        .rotate(angle)
        .rotate_motion(Curve::ease_in_out(0.7))
        .opacity(grow * grow)
        .opacity_motion(rune::Spring::NONE)
        .inert()
}

fn disc(
    colors: [u32; 3],
    side: f32,
    grow: f32,
    phase: f32,
    lag: f32,
    spin: Option<&Spin>,
    artwork: El,
) -> El {
    let [vivid, light, dominant] = colors.map(Color::srgb);
    let radius = side * 0.5;
    let ink = dominant.mix(vivid, 0.6);
    let highlight = light.mix(Color::WHITE, 0.28);
    let dark = ink.mix(Color::BLACK, 0.55);
    let face = el()
        .size(side, side)
        .absolute(0., 0.)
        .radius(radius)
        .shadow(10., 24., Color::BLACK.alpha(0.32))
        .radial_gradient(
            [0.5, 0.5],
            radius,
            [
                (0., dark),
                (0.34, dark),
                (0.38, ink),
                (0.42, dark.mix(ink, 0.42)),
                (0.65, ink),
                (0.9, ink.mix(light, 0.38)),
                (0.97, ink),
                (0.985, highlight),
                (1., dark),
            ],
        )
        .border(1., Color::WHITE.alpha(0.36));
    let sheen = el()
        .size(side, side)
        .absolute(0., 0.)
        .radius(radius)
        .conic_gradient(
            [0.5, 0.5],
            sheen_angle(phase),
            [
                (0., highlight.alpha(0.50)),
                (0.06, light.alpha(0.23)),
                (0.19, dark.alpha(0.36)),
                (0.31, dark.alpha(0.12)),
                (0.43, light.alpha(0.17)),
                (0.50, highlight.alpha(0.48)),
                (0.56, light.alpha(0.20)),
                (0.72, dark.alpha(0.34)),
                (0.86, dark.alpha(0.12)),
                (0.96, light.alpha(0.26)),
                (1., highlight.alpha(0.50)),
            ],
        );
    let sheen = match spin {
        // Between progress updates the sway glides instead of stepping.
        Some(spin) => sheen.live_conic_angle(spin.sheen.smooth_with(Curve::linear(0.25))),
        None => sheen,
    };
    let mut grooves = face.child(sheen);
    for i in 0..28 {
        let r = radius * (0.40 + i as f32 * 0.020);
        let ring = el()
            .size(r * 2., r * 2.)
            .absolute(radius - r, radius - r)
            .radius(r)
            .border(
                0.65,
                Color::WHITE.alpha(if i % 7 == 0 { 0.16 } else { 0.055 }),
            );
        grooves = grooves.child(ring);
    }
    // The mini-player's single picture becomes the printed label.
    let label = side * (1. - grow * 0.65);
    let artwork = artwork
        .radius(label * (0.2 + 0.3 * grow))
        .border(1., Color::BLACK.alpha(0.30));
    el().size(side, side)
        .absolute(0., 0.)
        .transition(rune::Transition::scale(0.9))
        .center()
        .child(
            grooves
                .opacity(grow)
                .opacity_motion(rune::Spring::NONE)
                .inert(),
        )
        .child(
            el().key("vinyl-coast")
                .size(label, label)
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

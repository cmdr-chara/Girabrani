use super::{Layout, State, Tab, art, pages::Route, player, settings, strings::Strings};
use rune::{Align, Anim, Color, Curve, Cx, Easing, El, ScrollSpec, Transition, Tx, col, el, row};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Step {
    Intro,
    Style,
    Music,
}

fn navigate(s: &mut State, tx: &mut Tx, step: Step) {
    s.welcome = Some(step);
    tx.blur();
    tx.scroll_to_instant("welcome-scroll", 0., 0.);
}

pub(super) fn finish(s: &mut State, tx: &mut Tx) {
    s.welcome = None;
    s.welcome_track = None;
    tx.blur();
    s.save_settings();
}

fn back(s: &mut State, tx: &mut Tx) {
    if importing(s) {
        return;
    }
    match s.welcome {
        Some(Step::Music) => navigate(s, tx, Step::Style),
        Some(Step::Style) => navigate(s, tx, Step::Intro),
        _ => finish(s, tx),
    }
}

fn center(l: Layout, value: &str, size: f32, weight: f32, ink: Color) -> El {
    l.preference_label(value, size, weight, ink)
        .w_full()
        .align(Align::Center)
}

fn primary(key: &str, title: &str, l: Layout) -> El {
    row()
        .key(key)
        .role("button")
        .label(title)
        .focusable(true)
        .w_full()
        .min_h(58.)
        .px(14.)
        .py(12.)
        .center()
        .radius(l.style.tokens(l.dark).dock_radius)
        .fill(l.accent)
        .press_scale(0.98)
        .press_scale_snap_reduced_motion(true)
        .child(center(l, title, 17., 680., l.background))
}

fn progress(step: Step, l: Layout) -> El {
    let mut dots = row().gap(6.).center().inert();
    for page in [Step::Intro, Step::Style, Step::Music] {
        let current = page == step;
        dots = dots.child(
            el().size(if current { 24. } else { 7. }, 7.)
                .radius(4.)
                .fill(if current {
                    l.accent
                } else {
                    l.secondary.alpha(0.38)
                }),
        );
    }
    dots
}

fn track(s: &State) -> usize {
    let initial = if s.pages.current() == Some(Route::About) {
        s.selected
    } else {
        1
    };
    s.welcome_track
        .unwrap_or(initial)
        .min(s.catalog.tracks().len() - 1)
}

// Layer fine, phase-shifted curves over the reflection at the foot of the sleeve.
fn reflection(l: Layout, width: f32, height: f32) -> El {
    use std::f32::consts::TAU;
    let mut shape = rune::Shape::new();
    for line in 0..16 {
        let phase = line as f32 / 15.;
        let mut path = rune::Path::new();
        for sample in 0..=96 {
            let x = sample as f32 / 96.;
            let y = 0.5
                + (TAU * (x + 0.21 * phase)).sin() * 0.24
                + (TAU * (x * 1.5 - 0.24 * phase)).cos() * 0.14;
            let point = [x * width, y * height];
            path = if sample == 0 {
                path.move_to(point)
            } else {
                path.line_to(point)
            };
        }
        let color = l.primary.mix(l.accent, phase).alpha(0.18 + phase * 0.48);
        shape = shape.stroke_path(&path, 1., rune::LineCap::Round, color);
    }
    el().size(width, height).shape(shape).inert()
}

fn intro(s: &State, l: Layout, t: &Strings, width: f32, height: f32, top: f32) -> El {
    let height_art = (height * 0.61 / l.scale.sqrt()).clamp(210., width * 1.45) + top;
    let title = (56. * l.scale).min((width - 48.) / 5.35);
    let wave = (height_art * 0.23).min(118.);
    let art = el()
        .size(width, height_art)
        .pixels_fit(art::large(s.cover_id(track(s))), rune::SurfaceFit::Fill)
        .child(el().absolute(0., 0.).w_full().h_full().linear_gradient(
            std::f32::consts::PI,
            [
                (0., Color::BLACK.alpha(0.66)),
                (0.16, Color::BLACK.alpha(0.54)),
                (0.40, Color::BLACK.alpha(0.)),
                (0.56, l.background.alpha(0.)),
                (0.86, l.background.alpha(0.87)),
                (1., l.background),
            ],
        ))
        .child(reflection(l, width, wave).absolute(0., height_art - wave))
        .inert();
    let mut actions = col().w_full().px(24.).pb(14.).child(
        primary("welcome-start", t.get_started, l)
            .on_press(|s: &mut State, tx: &mut Tx| navigate(s, tx, Step::Style)),
    );
    if s.pages.current() != Some(Route::About) {
        actions = actions.child(demo("welcome-demo", s, l, t, t.try_demo));
    }
    col()
        .w_full()
        .min_h(height + top)
        .child(art)
        .child(center(l, "Girabrani", title / l.scale, 780., l.primary))
        .child(
            col()
                .w_full()
                .px(22.)
                .mt(12.)
                .child(center(l, t.welcome, 17., 460., l.secondary)),
        )
        .child(el().grow(1.).min_h(20.))
        .child(actions)
}

fn header(s: &State, step: Step, mut l: Layout, t: &Strings, top: f32) -> El {
    let intro = step == Step::Intro;
    let replay = s.pages.current() == Some(Route::About);
    let action = if replay { t.done } else { t.skip };
    if intro {
        l.primary = Color::WHITE;
        l.secondary = Color::WHITE;
        l.accent = Color::WHITE;
    }
    let back = if intro {
        el().size(48., 48.)
    } else {
        l.back_button(t)
            .key("welcome-back")
            .disabled(importing(s))
            .on_press(back)
    };
    let mut line = row()
        .w_full()
        .center_y()
        .px(16.)
        .justify_between()
        .child(back)
        .child(
            el().absolute(0., 0.)
                .w_full()
                .h_full()
                .center()
                .inert()
                .child(progress(step, l)),
        );
    if step != Step::Music {
        line = line.child(
            row()
                .key("welcome-skip")
                .focusable(true)
                .role("button")
                .label(action)
                .min_h(48.)
                .center()
                .px(10.)
                .radius(24.)
                .press_fill(l.primary.alpha(0.12))
                .on_press(finish)
                .child(l.preference_label(action, 15., 620., l.primary)),
        );
    }
    col().w_full().pt(top + 8.).child(line)
}

fn adjacent(s: &State, delta: isize) -> usize {
    (track(s) as isize + delta).rem_euclid(s.catalog.tracks().len() as isize) as usize
}

fn preview(s: &State, l: Layout, t: &Strings, width: f32, height: f32) -> El {
    let current = track(s);
    let side = (height * 0.285 / l.scale).clamp(92., width * 0.59);
    let mut gallery = el()
        .size(width, side + 36.)
        .clip_rounded(0.)
        .key("welcome-gallery")
        .on_drag(|s: &mut State, drag, tx| {
            if drag.phase == rune::Phase::Up
                && !drag.cancelled()
                && drag.dx.abs() > 36.
                && drag.dx.abs() > drag.dy.abs() * 1.25
            {
                tx.animated();
                s.welcome_track = Some(adjacent(s, if drag.dx < 0. { 1 } else { -1 }));
            }
        });
    let count = s.catalog.tracks().len();
    for direction in [-1, 1, 0] {
        let active = direction == 0;
        if !active && count == 1 {
            continue;
        }
        let index = adjacent(s, direction);
        let sign = direction as f32;
        let size = if active { side } else { side * 0.76 };
        let offset = (width - size) * 0.5 + sign * (side * 0.5 + size * 0.5 + 12.);
        let inset = (side - size) * 0.5 + 18.;
        // The same sleeve moves between slots. With two tracks it also has a mirrored copy.
        let key = if count == 2 && direction == 1 {
            "welcome-mirror".to_owned()
        } else {
            format!("welcome-cover-{index}")
        };
        let cover = el().pixels(art::large(s.cover_id(index)));
        let motion = rune::Spring::new(0.32, 0.);
        gallery = gallery.child(
            l.preview_sleeve(cover, size)
                .key(key)
                .absolute(offset, inset)
                .rotate(sign * 0.08)
                .opacity(if active { 1. } else { 0.57 })
                .motion(motion)
                .frame_motion(motion)
                .transition(Transition::opacity())
                .transition_motion(Curve::tween(0.18, Easing::EASE_OUT), Anim::INSTANT)
                .inert(),
        );
    }
    if count > 1 {
        for (direction, key, name) in [
            (-1, "welcome-previous", t.previous),
            (1, "welcome-forward", t.next),
        ] {
            let index = adjacent(s, direction);
            let edge = ((width - side) * 0.5 - 6.).max(44.);
            let x = if direction < 0 { 0. } else { width - edge };
            gallery = gallery.child(
                el().absolute(x, 18.)
                    .size(edge, side)
                    .key(key)
                    .role("button")
                    .focusable(true)
                    .label(format!("{name}, {}", s.catalog.tracks()[index].title))
                    .on_press(move |s: &mut State, tx: &mut Tx| {
                        tx.animated();
                        s.welcome_track = Some(index);
                    }),
            );
        }
    }
    let info = col()
        .w_full()
        .px(24.)
        .center()
        .child(center(l, &s.catalog.tracks()[current].title, 19., 690., l.primary).max_lines(1))
        .child(
            center(
                l,
                t.artist_name(s.catalog.artist(current)),
                14.,
                470.,
                l.secondary,
            )
            .mt(3.)
            .max_lines(1),
        );
    col().w_full().center().child(gallery).child(info)
}

fn styles(s: &State, l: Layout, width: f32) -> El {
    let stacked = width < 324. * l.scale;
    let mut choices = if stacked { col() } else { row() }.w_full().gap(8.);
    for (index, style) in settings::STYLES.into_iter().enumerate() {
        let selected = s.style == style;
        let tokens = style.tokens(l.dark);
        let name = tokens.name;
        let label = l.preference_label(name, 14., 610., l.primary);
        let badge = l.style_sample(style, selected);
        let option = if stacked {
            row()
                .w_full()
                .px(14.)
                .center_y()
                .gap(12.)
                .child(badge)
                .child(label.grow(1.).min_w(0.))
        } else {
            col()
                .w((width - 16.) / 3.)
                .center()
                .gap(10.)
                .child(badge)
                .child(label.align(Align::Center))
        };
        choices = choices.child(
            option
                .key(format!("welcome-style-{index}"))
                .role("radio")
                .label(name)
                .checked(selected)
                .focusable(true)
                .py(14.)
                .radius(tokens.group_radius)
                .fill(if selected {
                    l.accent.alpha(0.12)
                } else {
                    l.surface()
                })
                .border(2., l.accent.alpha(if selected { 1. } else { 0. }))
                .press_scale(0.97)
                .press_scale_snap_reduced_motion(true)
                .on_press(move |s: &mut State| s.style = style),
        );
    }
    choices
}

fn sleeves(s: &State, l: Layout, width: f32, height: f32) -> El {
    let id = s.cover_id(track(s));
    let side = (height * 0.28 / l.scale.sqrt()).min(width * 0.64);
    el().size(width, side * 1.15)
        .inert()
        .child(
            player::preview_record(id, side)
                .absolute(width * 0.5 - side * 0.26, side * 0.05)
                .transition(Transition::offset(-side * 0.42, 0.))
                .transition_motion(Curve::tween(0.52, Easing::EASE_OUT), Anim::INSTANT),
        )
        .child(
            el().size(side, side)
                .absolute(width * 0.5 - side * 0.74, side * 0.05)
                .pixels(art::large(id))
                .radius(l.style.tokens(l.dark).cover_radius)
                .shadow(8., 18., Color::BLACK.alpha(0.23))
                .rotate(-0.09),
        )
}

fn importing(_s: &State) -> bool {
    #[cfg(any(target_os = "ios", target_os = "android", feature = "capture"))]
    if _s.welcome == Some(Step::Music) {
        return _s.pages.import.busy();
    }
    false
}

#[cfg(any(target_os = "ios", target_os = "android", feature = "capture"))]
fn mobile_picker(s: &State, l: Layout, t: &Strings) -> (&'static str, El) {
    let [choose, hint, ..] = t.import_music;
    let busy = importing(s);
    let mut picker = col().w_full();
    if let Some(message) = s.pages.import.message(t) {
        picker = picker.child(center(l, &message, 15., 530., l.primary).mb(12.));
    }
    let button = primary("welcome-open", if busy { t.loading } else { choose }, l)
        .disabled(busy)
        .on_press(move |_: &mut State, tx: &mut Tx| {
            crate::pages::imports::choose_audio(tx, choose);
        });
    (hint, picker.child(button))
}

#[cfg(any(target_os = "ios", target_os = "android"))]
use mobile_picker as music_picker;

#[cfg(not(any(target_os = "ios", target_os = "android")))]
fn music_picker(_s: &State, l: Layout, t: &Strings) -> (&'static str, El) {
    #[cfg(feature = "capture")]
    if _s.pages.current() == Some(Route::ImportMusic) {
        return mobile_picker(_s, l, t);
    }
    let button = primary("welcome-open", t.open_music, l).on_press(|s: &mut State, tx: &mut Tx| {
        finish(s, tx);
        s.show(Route::OpenMusic, tx);
    });
    (t.music_source_hint, button)
}

fn play_demo(s: &mut State, tx: &mut Tx) {
    let mut order: Vec<_> = (0..s.catalog.tracks().len()).collect();
    order.rotate_left(track(s));
    if s.play_collection(order, false) {
        finish(s, tx);
        Tab::Home.select(s, tx);
        s.player.expand();
    }
}

fn demo(key: &str, s: &State, l: Layout, t: &Strings, label: &str) -> El {
    let button = row()
        .w_full()
        .min_h(56.)
        .center()
        .py(10.)
        .gap(5.)
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .radius(22.)
        .press_fill(l.accent.alpha(0.1))
        .on_press(play_demo)
        .child(rune::icon(&crate::controls::PLAYER_PLAY, 23.).color(l.primary))
        .child(
            l.preference_label(label, 16., 590., l.primary)
                .min_w(0.)
                .align(Align::Center),
        );
    if s.status == girabrani_platform::Status::Failed {
        col()
            .w_full()
            .child(center(l, t.failed, 15., 530., l.primary).mt(10.))
            .child(button)
    } else {
        button
    }
}

fn source(s: &State, l: Layout, t: &Strings, picker: El) -> El {
    let secondary = if s.pages.current() == Some(Route::About) {
        settings::button("welcome-continue", t.done, l, Align::Center).on_press(finish)
    } else {
        let label = t
            .demo_track
            .replace("%1$s", &s.catalog.tracks()[track(s)].title);
        demo("welcome-continue", s, l, t, &label)
    };
    col()
        .w_full()
        .child(picker)
        .child(secondary.disabled(importing(s)))
}

fn setup(step: Step, s: &State, l: Layout, t: &Strings, width: f32, height: f32) -> El {
    let inner = width - 48.;
    let title = if step == Step::Style {
        t.choose_style
    } else {
        t.music_source
    };
    let heading = center(
        l,
        title,
        32f32.min(inner / (6.9 * l.scale)),
        740.,
        l.primary,
    );
    let body = |value| center(l, value, 16., 450., l.secondary).mt(8.);
    let padding = || col().w_full().px(24.);
    let gap = || el().grow(1.).min_h(16.);
    let sheet = col().w_full().min_h(height - 56.).pb(20.).child(gap());
    if step == Step::Style {
        let mut header = padding().child(heading);
        if s.catalog.tracks().len() > 1 {
            header = header.child(body(t.style_hint));
        }
        sheet
            .child(header)
            .child(gap())
            .child(preview(s, l, t, width, height))
            .child(gap())
            .child(padding().child(styles(s, l, inner)))
            .child(gap())
            .child(
                padding().child(
                    primary("welcome-next", t.continue_setup, l)
                        .on_press(|s: &mut State, tx: &mut Tx| navigate(s, tx, Step::Music)),
                ),
            )
    } else {
        let (hint, picker) = music_picker(s, l, t);
        sheet
            .px(24.)
            .child(sleeves(s, l, inner, height))
            .child(gap())
            .child(heading)
            .child(body(hint))
            .child(gap())
            .child(source(s, l, t, picker))
    }
}

pub(super) fn page(step: Step, s: &State, cx: &Cx<State>, l: Layout, t: &Strings) -> El {
    let [top, right, bottom, left] = cx.safe_area();
    let width = (cx.window_width() - left - right).clamp(208., 510.);
    let height = cx.window_height() - top - bottom;
    let header = header(s, step, l, t, top);
    let mut sheet = col().w(width).min_h(height + top).self_center();
    sheet = if step == Step::Intro {
        sheet
            .child(intro(s, l, t, width, height, top))
            .child(header.absolute(0., 0.))
    } else {
        sheet
            .child(header)
            .child(setup(step, s, l, t, width, height))
    };
    sheet = sheet.key(format!("welcome-step-{}", step as usize));
    let background = if step == Step::Intro {
        l.background
    } else {
        let [vivid, _, dominant] = art::palette(s.cover_id(track(s))).vinyl_colors();
        l.background.mix(
            Color::srgb(dominant)
                .mix(Color::srgb(vivid), 0.48)
                .mix(l.accent, 0.12),
            if l.dark { 0.23 } else { 0.10 },
        )
    };
    sheet = if cx.is_reduced_motion() {
        sheet.mount_whole().transition(Transition::none())
    } else {
        sheet
            .transition(Transition::offset(0., 14.).combined(Transition::opacity()))
            .transition_motion(Curve::tween(0.2, Easing::EASE_OUT), Anim::INSTANT)
    };
    col()
        .key("welcome")
        .transition(Transition::none())
        .w_full()
        .h_full()
        .pb(bottom)
        .pl(left)
        .pr(right)
        .gradient(background, l.background)
        .on_escape(back)
        .on_back_gesture(|s: &mut State, event, tx| {
            if event == rune::BackGestureEvent::Committed {
                back(s, tx);
            }
            true
        })
        .child(
            col()
                .key("welcome-scroll")
                .w_full()
                .grow(1.)
                .min_h(0.)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(sheet),
        )
}

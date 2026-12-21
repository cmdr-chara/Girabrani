use super::{
    Layout, State, art, look::welcome as design, pages::Route, player, settings, strings::Strings,
};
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
        #[cfg(any(target_os = "ios", target_os = "android", feature = "capture"))]
        s.pages.import.cancel();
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
    l.welcome_action(title, key == "welcome-start")
        .key(key)
        .role("button")
        .label(title)
        .focusable(true)
}

fn progress(step: Step, l: Layout, t: &Strings) -> El {
    let n = step as usize + 1;
    let mut line = row()
        .gap(5.)
        .center()
        .label(t.setup_step.replace("%1$d", &n.to_string()));
    for i in 0..3 {
        line = line.child(el().size(22., 4.).radius(2.).fill(if i < n {
            l.accent
        } else {
            l.secondary.alpha(0.28)
        }));
    }
    line
}

fn cover_count(s: &State) -> usize {
    match s.catalog.tracks().len() {
        0 => art::PREVIEW_COVERS,
        n => n,
    }
}

fn track(s: &State) -> usize {
    let initial = if s.pages.current() == Some(Route::About) {
        s.selected
    } else {
        1
    };
    s.welcome_track.unwrap_or(initial).min(cover_count(s) - 1)
}

fn cover(s: &State, index: usize) -> &'static rune::Pixels {
    if s.catalog.tracks().is_empty() {
        art::welcome_cover(index)
    } else {
        art::large(s.cover_id(index))
    }
}

fn intro(l: Layout, t: &Strings, width: f32, height: f32) -> El {
    let size = width.min((height * 0.56 / l.scale.sqrt()).max(170.));
    let title = (64. * l.scale).min((width - 48.) / 4.85);
    let gap = || el().grow(1.).min_h(16.);
    col()
        .w_full()
        .min_h(height)
        .pb(20.)
        .child(gap())
        .child(design::turntable(size))
        .child(gap())
        .child(
            col()
                .w_full()
                .px(24.)
                .gap(10.)
                .child(l.preference_label("Girabrani", title / l.scale, 780., Color::WHITE))
                .child(l.preference_label(t.welcome, 19., 460., Color::WHITE.alpha(0.91))),
        )
        .child(gap())
        .child(
            col().w_full().px(24.).child(
                primary("welcome-start", t.get_started, l)
                    .on_press(|s: &mut State, tx: &mut Tx| navigate(s, tx, Step::Style)),
            ),
        )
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
        l.back_button(t).key("welcome-back").on_press(back)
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
                .child(progress(step, l, t)),
        );
    if step != Step::Music {
        line = line.child(
            row()
                .key("welcome-skip")
                .focusable(true)
                .role("button")
                .label(action)
                .min_w(48.)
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
    (track(s) as isize + delta).rem_euclid(cover_count(s) as isize) as usize
}

fn preview(s: &State, l: Layout, t: &Strings, width: f32, height: f32) -> El {
    let current = track(s);
    let side = (height * 0.266 / l.scale.sqrt()).clamp(92., width * 0.56);
    let mut gallery = el()
        .size(width, side + 56.)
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
    let count = cover_count(s);
    for direction in [-1, 1, 0] {
        let active = direction == 0;
        if !active && count == 1 {
            continue;
        }
        let index = adjacent(s, direction);
        let sign = direction as f32;
        let size = if active { side } else { side * 0.76 };
        let offset = (width - size) * 0.5 + sign * (side * 0.5 + size * 0.5 + 12.);
        let inset = (side - size) * 0.5 + 28.;
        // The same sleeve moves between slots. With two tracks it also has a mirrored copy.
        let key = if count == 2 && direction == 1 {
            "welcome-mirror".to_owned()
        } else {
            format!("welcome-cover-{index}")
        };
        let cover = el().pixels(cover(s, index));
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
                el().absolute(x, 28.)
                    .size(edge, side)
                    .key(key)
                    .role("button")
                    .focusable(true)
                    .label(match s.catalog.tracks().get(index) {
                        Some(track) => format!("{name}, {}", track.title),
                        None => name.to_owned(),
                    })
                    .on_press(move |s: &mut State, tx: &mut Tx| {
                        tx.animated();
                        s.welcome_track = Some(index);
                    }),
            );
        }
    }
    if s.catalog.tracks().is_empty() {
        return gallery;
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

fn styles(l: Layout, t: &Strings) -> El {
    let mut choices = col().w_full().gap(8.);
    for (index, style) in settings::STYLES.into_iter().enumerate() {
        let hint = t.style_descriptions[index];
        choices = choices.child(
            l.welcome_option(style, hint)
                .key(format!("welcome-style-{index}"))
                .role("radio")
                .label(format!("{}. {hint}", style.tokens(l.dark).name))
                .checked(l.style == style)
                .focusable(true)
                .on_press(move |s: &mut State| s.style = style),
        );
    }
    choices
}

fn sleeves(s: &State, l: Layout, width: f32, height: f32) -> El {
    if s.catalog.tracks().is_empty() {
        let side = (height * 0.24 / l.scale.sqrt()).min(width * 0.54);
        return l.welcome_folder(side, [-1, 1, 0].map(|delta| cover(s, adjacent(s, delta))));
    }
    album_preview(s.cover_id(track(s)), l, width, height)
}

fn album_preview(id: usize, l: Layout, width: f32, height: f32) -> El {
    let side = (height * 0.28 / l.scale.sqrt()).min(width * 0.64);
    el().size(width, side * 1.15)
        .inert()
        .child(
            player::preview_record(id, side)
                .key("welcome-record")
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

#[cfg(any(target_os = "ios", target_os = "android", feature = "capture"))]
fn open_import(s: &mut State, tx: &mut Tx, playlists: bool) {
    s.pages.import = crate::pages::imports::Progress::Idle;
    s.pages.clear();
    crate::Tab::Home.select(s, tx);
    if playlists {
        s.show(Route::Lists, tx);
    }
    tx.animated();
}

#[cfg(any(target_os = "ios", target_os = "android", feature = "capture"))]
pub(super) fn ready(
    s: &State,
    cx: &Cx<State>,
    l: Layout,
    t: &Strings,
    summary: crate::pages::imports::Summary,
) -> El {
    let [top, right, bottom, left] = cx.safe_area();
    let width = (cx.window_width() - left - right).clamp(208., 510.);
    let height = cx.window_height() - top - bottom;
    let [title, home, playlists] = t.import_ready;
    let crate::pages::imports::Summary {
        first,
        added,
        lists,
        skipped,
    } = summary;
    let cover = s.cover_id(first);
    let [vivid, _, dominant] = art::palette(cover).vinyl_colors().map(Color::srgb);
    let tint = l
        .background
        .mix(dominant.mix(vivid, 0.56), if l.dark { 0.38 } else { 0.21 });
    let mut counts = Vec::new();
    if added > 0 {
        counts.push(format!("{added} {}", t.song_count[usize::from(added != 1)]));
    }
    if lists > 0 {
        let noun = if lists == 1 { t.playlist } else { t.playlists };
        counts.push(format!("{lists} {}", noun.to_lowercase()));
    }
    let mut summary = col()
        .w_full()
        .gap(10.)
        .child(center(l, title, 32., 740., l.primary))
        .child(center(l, &counts.join("  ·  "), 18., 530., l.secondary));
    if skipped > 0 {
        let message = t.import_music[3].replace("%1$d", &skipped.to_string());
        summary = summary.child(center(l, &message, 15., 450., l.secondary));
    }
    let go_home = |s: &mut State, tx: &mut Tx| open_import(s, tx, false);
    let mut actions = col()
        .w_full()
        .gap(6.)
        .child(primary("import-home", home, l).on_press(go_home));
    if lists > 0 {
        actions = actions.child(
            settings::button("import-lists", playlists, l, Align::Center)
                .on_press(|s: &mut State, tx: &mut Tx| open_import(s, tx, true)),
        );
    }
    let gap = || el().grow(1.).min_h(24.);
    let content = col()
        .w(width)
        .self_center()
        .min_h(height)
        .px(24.)
        .pb(20.)
        .child(gap())
        .child(album_preview(cover, l, width - 48., height))
        .child(gap())
        .child(summary)
        .child(gap())
        .child(actions);
    let sheet = col()
        .key("import-ready")
        .w_full()
        .h_full()
        .gradient(tint, l.background)
        .pt(top)
        .pb(bottom)
        .pl(left)
        .pr(right)
        .on_escape(go_home)
        .on_back_gesture(|s: &mut State, event, tx| {
            if event == rune::BackGestureEvent::Committed {
                open_import(s, tx, false);
            }
            true
        })
        .child(
            col()
                .w_full()
                .grow(1.)
                .min_h(0.)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(content),
        );
    let sheet = if cx.is_reduced_motion() {
        sheet.mount_whole().transition(Transition::none())
    } else {
        sheet
            .transition(Transition::opacity().combined(Transition::offset(0., 16.)))
            .transition_motion(
                Curve::tween(0.26, Easing::EASE_OUT),
                Curve::tween(0.20, Easing::EASE_OUT),
            )
    };
    el().w_full().h_full().fill(l.background).child(sheet)
}

fn importing(_s: &State) -> bool {
    #[cfg(any(target_os = "ios", target_os = "android", feature = "capture"))]
    if _s.welcome == Some(Step::Music) {
        return _s.pages.import.busy();
    }
    false
}

#[cfg(any(target_os = "ios", target_os = "android", feature = "capture"))]
fn mobile_picker(s: &State, l: Layout, t: &Strings, _: f32) -> (&'static str, El) {
    ("", crate::pages::imports::actions(s, l, t, true))
}

#[cfg(any(target_os = "ios", target_os = "android"))]
use mobile_picker as music_picker;

#[cfg(not(any(target_os = "ios", target_os = "android")))]
fn music_picker(s: &State, l: Layout, t: &Strings, width: f32) -> (&'static str, El) {
    #[cfg(feature = "capture")]
    if s.pages.current() == Some(Route::ImportMusic) {
        return mobile_picker(s, l, t, width);
    }
    (
        t.music_source_hint,
        crate::pages::music::actions(s, l, t, width),
    )
}

fn source(s: &State, l: Layout, t: &Strings, picker: El) -> El {
    if s.pages.current() != Some(Route::About) {
        return picker;
    }
    col().w_full().child(picker).child(
        settings::button("welcome-continue", t.done, l, Align::Center)
            .disabled(importing(s))
            .on_press(finish),
    )
}

pub(super) fn empty(s: &State, cx: &Cx<State>, l: Layout, t: &Strings) -> El {
    let [top, right, bottom, left] = cx.safe_area();
    let width = (cx.window_width() - left - right).clamp(208., 510.);
    let height = cx.window_height() - top - bottom;
    col()
        .w_full()
        .h_full()
        .fill(l.background)
        .pt(top)
        .pl(left)
        .pr(right)
        .pb(bottom)
        .child(
            col()
                .key("welcome-scroll")
                .w_full()
                .grow(1.)
                .min_h(0.)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(col().w(width).self_center().child(setup(
                    Step::Music,
                    s,
                    l,
                    t,
                    width,
                    height,
                ))),
        )
}

fn setup(step: Step, s: &State, l: Layout, t: &Strings, width: f32, height: f32) -> El {
    let inner = width - 48.;
    let padding = || col().w_full().px(24.);
    let gap = || el().grow(1.).min_h(12.);
    let sheet = col().w_full().min_h(height).pt(12.).pb(20.);
    if step == Step::Style {
        let mut heading = padding().child(l.welcome_title(t.choose_style));
        if cover_count(s) > 1 {
            heading = heading.child(
                l.preference_label(t.style_hint, 16., 450., l.secondary)
                    .mt(6.),
            );
        }
        sheet
            .child(heading)
            .child(gap())
            .child(preview(s, l, t, width, height))
            .child(gap())
            .child(padding().child(styles(l, t)))
            .child(gap())
            .child(
                padding().child(
                    primary("welcome-next", t.continue_setup, l)
                        .on_press(|s: &mut State, tx: &mut Tx| navigate(s, tx, Step::Music)),
                ),
            )
    } else {
        let (hint, picker) = music_picker(s, l, t, inner);
        let mut heading = col().w_full().child(l.welcome_title(t.music_source));
        if !hint.is_empty() {
            heading = heading.child(l.preference_label(hint, 16., 450., l.secondary).mt(8.));
        }
        sheet
            .px(24.)
            .child(gap())
            .child(sleeves(s, l, inner, height))
            .child(gap())
            .child(heading)
            .child(el().h(18.))
            .child(source(s, l, t, picker))
    }
}

pub(super) fn page(step: Step, s: &State, cx: &Cx<State>, l: Layout, t: &Strings) -> El {
    let [top, right, bottom, left] = cx.safe_area();
    let width = (cx.window_width() - left - right).clamp(208., 510.);
    let height = cx.window_height() - top - bottom;
    let body = if step == Step::Intro {
        intro(l, t, width, height - 56.)
    } else {
        setup(step, s, l, t, width, height - 56.)
    };
    let sheet = col()
        .w(width)
        .self_center()
        .key(format!("welcome-step-{}", step as usize))
        .child(body);
    let background = if s.catalog.tracks().is_empty() || step == Step::Intro {
        l.background.mix(l.accent, if l.dark { 0.13 } else { 0.07 })
    } else {
        let [vivid, _, dominant] = art::palette(s.cover_id(track(s))).vinyl_colors();
        l.background.mix(
            Color::srgb(dominant)
                .mix(Color::srgb(vivid), 0.48)
                .mix(l.accent, 0.12),
            if l.dark { 0.23 } else { 0.10 },
        )
    };
    let sheet = l.preferences_content(sheet, step != Step::Intro, cx.is_reduced_motion());
    let mut page = col()
        .key("welcome")
        .transition(Transition::none())
        .w_full()
        .h_full()
        .pb(bottom)
        .pl(left)
        .pr(right)
        .gradient(background, l.background);
    if step == Step::Intro {
        page = page.child(design::opening_paint());
    }
    page.on_escape(back)
        .on_back_gesture(|s: &mut State, event, tx| {
            if event == rune::BackGestureEvent::Committed {
                back(s, tx);
            }
            true
        })
        .child(header(s, step, l, t, top).w(width).self_center())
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

use super::{
    Layout, State, art,
    look::welcome::{self as design, Tone},
    pages::Route,
    player, settings,
    strings::Strings,
};
use rune::{Align, Anim, Color, Curve, Cx, Easing, El, ScrollSpec, Transition, Tx, col, el, row};

#[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
pub(super) mod music;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Step {
    Intro,
    Style,
    Music,
}

/// Wide windows put the words beside the artwork. Narrow ones stack them.
#[derive(Clone, Copy)]
pub(super) struct Frame {
    width: f32,
    height: f32,
    pub(super) wide: bool,
    pub(super) layer_masks: bool,
}

impl Frame {
    const MARGIN: f32 = 24.;
    const MAX_WIDTH: f32 = 1400.;

    fn new(cx: &Cx<State>, l: Layout) -> Self {
        let [top, right, bottom, left] = crate::safe_area(cx);
        let available = cx.window_width() - left - right;
        let height = cx.window_height() - top - bottom;
        let wide = available >= 860. * l.scale.max(1.) && height >= 520.;
        let width = if wide { available } else { available.max(208.) };
        Self {
            width,
            height,
            wide,
            // Rune's first Windows frame can run on the CPU before an adapter is
            // available. A layer mask forces a GPU surface even on GPU-less hosts.
            layer_masks: !cfg!(windows)
                || (cx.gpu_adapter_info().is_some() && !crate::navigation::software_renderer(cx)),
        }
    }

    /// Words and controls stay this narrow when the artwork has more room.
    fn column(self) -> f32 {
        self.width.min(510.)
    }

    fn text_width(self) -> f32 {
        if self.wide {
            (self.width * 0.34).clamp(320., 420.)
        } else {
            self.column() - 2. * Self::MARGIN.min(self.column() * 0.06)
        }
    }

    fn art_width(self) -> f32 {
        if self.wide {
            self.width.min(Self::MAX_WIDTH) - self.text_width() - 160.
        } else {
            self.width
        }
    }

    fn split(self, words: El, art: El) -> El {
        row()
            .w(self.width.min(Self::MAX_WIDTH))
            .self_center()
            .min_h(self.height)
            .center_y()
            .px(56.)
            .gap(48.)
            .child(words.w(self.text_width()))
            .child(el().w(self.art_width()).center().child(art))
    }
}

fn rise(item: El, order: usize) -> El {
    item.transition(Transition::offset(0., 20.).combined(Transition::opacity()))
        .transition_motion(Curve::tween(0.42, Easing::EASE_OUT), Anim::INSTANT)
        .enter_delay(0.05 + order as f32 * 0.07)
}

fn navigate(s: &mut State, tx: &mut Tx, step: Step) {
    #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
    {
        s.turntable = Default::default();
    }
    s.welcome = Some(step);
    s.welcome_gallery.take();
    s.welcome_pull = 0.;
    tx.blur();
    tx.scroll_to_instant("welcome-scroll", 0., 0.);
}

pub(super) fn finish(s: &mut State, tx: &mut Tx) {
    #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
    {
        s.turntable = Default::default();
    }
    s.welcome = None;
    s.welcome_gallery.take();
    s.welcome_turn = None;
    s.welcome_pull = 0.;
    s.welcome_track = None;
    tx.blur();
    s.save_settings();
}

fn back(s: &mut State, tx: &mut Tx) {
    if importing(s) {
        #[cfg(any(
            target_os = "ios",
            target_os = "android",
            target_env = "ohos",
            feature = "capture"
        ))]
        s.pages.import.cancel();
        return;
    }
    match s.welcome {
        Some(Step::Music) => navigate(s, tx, Step::Style),
        Some(Step::Style) => navigate(s, tx, Step::Intro),
        _ => finish(s, tx),
    }
}

fn primary(key: &str, title: &str, l: Layout, tone: Tone) -> El {
    l.welcome_action(title, tone)
        .key(key)
        .role("button")
        .label(title)
        .focusable(true)
        .press_on_return()
        .cursor(rune::Cursor::Pointer)
}

fn progress(step: Step, l: Layout, t: &Strings) -> El {
    let n = step as usize;
    l.welcome_progress(n, 3)
        .label(t.setup_step.replace("%1$d", &(n + 1).to_string()))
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

fn pulled(drag: &rune::Drag) -> f32 {
    if drag.phase == rune::Phase::Up {
        0.
    } else {
        drag.dx
    }
}

fn swiped(drag: &rune::Drag) -> bool {
    !drag.cancelled() && drag.dx.abs() > 36. && drag.dx.abs() > drag.dy.abs() * 1.25
}

fn roll(s: &mut State, tx: &mut Tx, delta: isize) {
    tx.animated();
    tx.haptic(rune::Haptic::Selection);
    s.welcome_track = Some(adjacent(s, delta));
}

/// The wheel moves by itself until someone touches it.
pub(super) fn turn(s: &mut State, now: f64, tx: &mut Tx) -> bool {
    if s.welcome != Some(Step::Intro) || s.welcome_still.get() {
        s.welcome_turn = None;
        return false;
    }
    const DWELL: f64 = 4.5;
    let due = *s.welcome_turn.get_or_insert(now + DWELL);
    if now < due {
        tx.wake_at(due);
        return false;
    }
    s.welcome_turn = Some(now + DWELL);
    tx.wake_at(now + 2.4);
    if s.welcome_pull != 0. {
        return false;
    }
    tx.animated();
    s.welcome_track = Some(adjacent(s, 1));
    true
}

fn wheel(s: &State, t: &Strings, f: Frame, height: f32, center: f32, side: f32) -> El {
    let count = cover_count(s) as isize;
    // Keys need distinct sleeves, so small libraries show fewer of them.
    let reach = ((count - 1) / 2).min(3);
    let mut covers = Vec::new();
    for slot in (1..=reach).rev().flat_map(|n| [-n, n]).chain([0]) {
        let index = adjacent(s, slot);
        covers.push((slot, index, cover(s, index)));
    }
    let turn = (s.welcome_pull / (side * 0.62)).clamp(-1., 1.);
    let wheel = design::crate_wheel(
        [f.art_width(), height],
        side,
        center,
        turn,
        covers,
        credits(s, t, track(s)),
    );
    if f.layer_masks {
        wheel.mask_fade_y(0.13, 0.12)
    } else {
        wheel
    }
}

/// Rolls under a finger, or with a tap above and below the front sleeve.
fn wheel_controls(t: &Strings, center: f32, side: f32, height: f32) -> El {
    let step = |key: &str, name: &str, delta: isize| {
        el().key(key)
            .w_full()
            .role("button")
            .label(name)
            .focusable(true)
            .press_on_return()
            .cursor(rune::Cursor::Pointer)
            .on_press(move |s: &mut State, tx: &mut Tx| {
                s.welcome_turn = Some(tx.clock() + 7.);
                roll(s, tx, delta);
            })
    };
    let above = (center - side * 0.5).max(24.);
    col()
        .key("welcome-wheel")
        .w_full()
        .h(height)
        .label(t.browse_covers)
        .touch_drag_axis(false)
        .claims_drag_axis(false)
        .on_drag(|s: &mut State, drag, tx| {
            s.welcome_turn = Some(tx.clock() + 7.);
            let up = drag.phase == rune::Phase::Up;
            s.welcome_pull = if up { 0. } else { drag.dy };
            if up {
                tx.animated();
                if !drag.cancelled() && drag.dy.abs() > 30. {
                    roll(s, tx, if drag.dy < 0. { 1 } else { -1 });
                }
            }
        })
        .child(step("wheel-previous", t.previous, -1).h(above))
        // No action here: a quick flick across the front sleeve must never count as a tap.
        .child(el().w_full().h(side))
        .child(step("wheel-next", t.next, 1).grow(1.).min_h(24.))
}

fn wheel_size(f: Frame, l: Layout) -> [f32; 3] {
    if f.wide {
        let side = (f.height * 0.5).min(f.art_width() * 0.62);
        return [f.height, f.height * 0.5, side];
    }
    let words = f.column() * 0.33 + 48. * l.scale + 60. + 70.;
    let height = (f.height - words).max(200.);
    let side = (height * 0.58).min(f.column() * 0.78);
    [height, height * 0.52, side]
}

fn intro(s: &State, l: Layout, t: &Strings, f: Frame) -> El {
    let title = if f.wide {
        (f.width * 0.066).clamp(56., f.text_width() / 5.2)
    } else {
        (f.column() * 0.165).min((f.column() - 48.) / 5.2)
    };
    let words = col()
        .w_full()
        .gap(12.)
        .child(rise(
            design::headline(t.welcome_heading, title, Color::WHITE).key("welcome-heading"),
            0,
        ))
        .child(rise(
            l.preference_label(
                t.welcome,
                if f.wide { 20. } else { 17. },
                470.,
                Color::WHITE.alpha(0.94),
            ),
            1,
        ));
    let start = rise(
        primary("welcome-start", t.get_started, l, Tone::Cream)
            .on_press(|s: &mut State, tx: &mut Tx| navigate(s, tx, Step::Style)),
        2,
    );
    let [height, center, side] = wheel_size(f, l);
    let stage = el()
        .size(f.art_width(), height)
        .child(wheel(s, t, f, height, center, side).absolute(0., 0.))
        .child(wheel_controls(t, center, side, height));
    if f.wide {
        let words = col()
            .child(words)
            .child(el().h(30.))
            .child(start.w((244. * l.scale).min(f.text_width())));
        return f.split(words, stage);
    }
    col()
        .w_full()
        .min_h(f.height)
        .pb(20.)
        .child(stage)
        .child(el().grow(1.).min_h(8.))
        .child(
            col()
                .w(f.text_width())
                .self_center()
                .child(words)
                .child(el().h(20.))
                .child(start),
        )
}

#[test]
fn welcome_title_stays_on_two_lines_at_desktop_widths() {
    let mut rt = crate::tests::album_runtime(1920., 1080., 1.);
    for language in [1, 2] {
        rt.update(move |s, _| {
            s.settings.language = language;
            s.welcome = Some(Step::Intro);
        });
        for width in [1920., 1440., 1280., 860.] {
            rt.set_viewport((width, 1080.), 1.);
            rt.frame(0.016);
            let [_, _, column, height] = rt
                .elements()
                .into_iter()
                .find(|e| e.key.as_deref() == Some("welcome-heading"))
                .unwrap()
                .rect;
            let size = (width * 0.066).clamp(56., column / 5.2);
            assert!(
                (1.8 * size..=2.2 * size).contains(&height),
                "language {language}, {width}px wide, height {height}, size {size}"
            );
        }
    }
}

fn defer_music(s: &mut State, tx: &mut Tx) {
    let keyboard = tx.focus_visible();
    if s.pages.current().is_some() {
        s.leave(tx);
    }
    s.music_deferred = true;
    s.tab = crate::Tab::Home;
    finish(s, tx);
    if keyboard {
        tx.focus("empty-add-music", true);
    }
}

fn skip_button(l: Layout, title: &str) -> El {
    row()
        .key("welcome-skip")
        .focusable(true)
        .press_on_return()
        .focus_ring(2., 2., l.accent)
        .role("button")
        .label(title)
        .min_w(48.)
        .min_h(48.)
        .center()
        .px(10.)
        .radius(24.)
        .cursor(rune::Cursor::Pointer)
        .hover_fill(l.primary.alpha(0.07))
        .press_fill(l.primary.alpha(0.12))
        .child(l.preference_label(title, 15., 620., l.primary))
}

fn defer_button(l: Layout, title: &str) -> El {
    skip_button(l, title)
        .px(16.)
        .fill(l.primary.alpha(0.06))
        .border(1., l.primary.alpha(0.14))
        .hover_fill(l.primary.alpha(0.12))
        .press_fill(l.primary.alpha(0.18))
        .on_press(defer_music)
}

pub(super) fn skip_music(s: &State, cx: &Cx<State>, l: Layout, t: &Strings) -> Option<El> {
    if s.music_deferred || !s.catalog.tracks().is_empty() || importing(s) {
        return None;
    }
    let [top, right, ..] = crate::safe_area(cx);
    let margin = if Frame::new(cx, l).wide { 48. } else { 16. };
    Some(defer_button(l, t.skip_music).pin(None, Some(top + 8.), Some(right + margin), None))
}

fn header(s: &State, step: Step, l: Layout, t: &Strings, top: f32, f: Frame) -> El {
    let intro = step == Step::Intro;
    let replay = s.pages.current() == Some(Route::About);
    // Only the style preview puts the header over full-bleed artwork.
    // The turntable and the import progress screen use the page background.
    let over = !f.wide && step == Step::Style;
    let ink = if intro || over {
        Color::WHITE
    } else {
        l.primary
    };
    // The back button takes a dark face there, so its white arrow stays visible.
    let l = Layout {
        primary: ink,
        dark: l.dark || over,
        ..l
    };
    let back = if intro {
        design::wordmark(l.scale, f.width).ml(6.)
    } else {
        l.back_button(t).key("welcome-back").on_press(back)
    };
    let mut line = row()
        .w_full()
        .center_y()
        .px(if f.wide { 48. } else { 16. })
        .justify_between()
        .child(back)
        .children((!intro || f.width >= 320.).then(|| {
            el().absolute(0., 0.)
                .w_full()
                .h_full()
                .center()
                .child(progress(step, l, t))
        }));
    if step != Step::Music {
        let skip = skip_button(l, if replay { t.close } else { t.skip });
        let skip = if f.wide {
            skip
        } else {
            skip.px(16.)
                .fill(Color::BLACK.alpha(0.22))
                .border(1., Color::WHITE.alpha(0.16))
        };
        line = line.child(skip.on_press(finish));
    } else if !replay && !importing(s) {
        let title = if f.width >= 380. * l.scale {
            t.skip_music
        } else {
            t.skip
        };
        line = line.child(defer_button(l, title));
    }
    col().w_full().pt(top + 8.).child(line)
}

fn adjacent(s: &State, delta: isize) -> usize {
    (track(s) as isize + delta).rem_euclid(cover_count(s) as isize) as usize
}

fn artwork(s: &State, index: usize) -> girabrani_themes::Artwork {
    if s.catalog.tracks().is_empty() {
        art::welcome_palette(index)
    } else {
        art::palette(s.cover_id(index))
    }
}

fn credits<'a>(s: &'a State, t: &'a Strings, index: usize) -> [&'a str; 2] {
    match s.catalog.tracks().get(index) {
        Some(track) => [&track.title, t.artist_name(s.catalog.artist(index))],
        None => {
            let (title, artist) = girabrani_library::ALBUM[index];
            [title, artist]
        }
    }
}

/// On phones each player fills the stage. In a window they stand side by side.
fn preview(s: &State, l: Layout, t: &Strings, f: Frame, room: f32) -> El {
    let width = f.art_width();
    let full = !f.wide;
    let [w, h] = if full {
        [width, room]
    } else {
        let w = (room * 0.64).min(width * 0.5);
        [w, room.min(w * 1.62)]
    };
    let step = if full { w } else { w * 0.86 };
    let count = cover_count(s);
    let motion = if full || s.welcome_pull == 0. {
        rune::Spring::new(0.46, 0.06)
    } else {
        rune::Spring::NONE
    };
    let pull = if full || count == 1 {
        0.
    } else {
        (s.welcome_pull / step).clamp(-1., 1.)
    };
    let top = if full { 0. } else { 24. };
    let mut players = el().size(width, h + top * 2.5).clip_rounded(0.).inert();
    if !full && f.layer_masks {
        players = players.mask_fade_x(0.12, 0.12);
    }
    let reach: &[isize] = if full {
        &[-1, 1, 0]
    } else {
        &[-2, 2, -1, 1, 0]
    };
    // Far players first, so the one in front is painted last.
    for &direction in reach {
        if direction != 0 && count == 1 || direction.abs() == 2 && count < 5 {
            continue;
        }
        let index = adjacent(s, direction);
        let place = direction as f32 + pull;
        let away = if full { 0. } else { place.abs().min(2.) };
        // The same player moves between slots. With two tracks it also has a mirrored copy.
        let mirrored = count == 2 && direction == 1;
        let key = if mirrored {
            "welcome-mirror".to_owned()
        } else {
            format!("welcome-cover-{index}")
        };
        let card = l
            .player_card(
                (!mirrored).then_some((index, direction == 0)),
                (cover(s, index), artwork(s, index)),
                &s.player,
                credits(s, t, index),
                [w, h],
                f,
            )
            .key(key)
            .absolute((width - w) * 0.5 + place * step, top)
            .motion(motion)
            .frame_motion(motion);
        players = players.child(if full {
            let offset = s.welcome_gallery.get_or_init(|| rune::Live::new([0.; 2]));
            card.live_offset(offset.smooth(motion))
                .transition(Transition::none())
        } else {
            card.scale(1. - away * 0.09)
                .scale_motion(motion)
                .perspective(1100.)
                .rotate_y(-place.clamp(-1., 1.) * 0.62)
                .rotate_y_motion(motion)
                .opacity(1. - away * 0.32)
                .transition(Transition::opacity())
                .transition_motion(Curve::tween(0.18, Easing::EASE_OUT), Anim::INSTANT)
        });
    }
    players
}

fn preview_controls(s: &State, t: &Strings, f: Frame, height: f32) -> El {
    let width = f.art_width();
    let [title, artist] = credits(s, t, track(s));
    let mut gallery = el()
        .size(width, height)
        .key("welcome-gallery")
        .label(format!("{title}, {artist}"))
        .touch_drag_axis(true)
        .on_drag(move |s: &mut State, drag, tx| {
            if f.wide {
                s.welcome_pull = pulled(drag);
            } else if let Some(offset) = s.welcome_gallery.get() {
                // All three cards move together. Only the release changes the track.
                if drag.phase != rune::Phase::Up {
                    if cover_count(s) > 1 {
                        offset.snap([drag.dx.clamp(-width, width), 0.]);
                    }
                    tx.live_only();
                    return;
                }
                offset.set([0.; 2]);
            }
            if drag.phase == rune::Phase::Up {
                tx.animated();
                if swiped(drag) {
                    roll(s, tx, if drag.dx < 0. { 1 } else { -1 });
                }
            }
        });
    if cover_count(s) > 1 {
        for (direction, key, name) in [
            (-1, "welcome-previous", t.previous),
            (1, "welcome-forward", t.next),
        ] {
            let edge = (width * 0.24).max(44.);
            let x = if direction < 0 { 0. } else { width - edge };
            let [title, _] = credits(s, t, adjacent(s, direction));
            gallery = gallery.child(
                el().absolute(x, 0.)
                    .size(edge, height)
                    .key(key)
                    .role("button")
                    .focusable(true)
                    .press_on_return()
                    .cursor(rune::Cursor::Pointer)
                    .label(format!("{name}, {title}"))
                    .on_press(move |s: &mut State, tx: &mut Tx| roll(s, tx, direction)),
            );
        }
    }
    gallery
}

fn compact_styles(l: Layout, f: Frame) -> bool {
    !f.wide && f.text_width() >= 264. * l.scale
}

fn styles(l: Layout, t: &Strings, f: Frame) -> El {
    let compact = compact_styles(l, f);
    let beside = f.text_width() >= 420. * l.scale;
    let mut choices = if compact { row() } else { col() }
        .w_full()
        .gap(8.)
        .role("radiogroup")
        .label(t.choose_style);
    for (index, style) in settings::STYLES.into_iter().enumerate() {
        let hint = t.style_descriptions[index];
        let segment = compact.then_some(beside);
        choices = choices.child(
            l.welcome_option(style, hint, segment)
                .key(format!("welcome-style-{index}"))
                .role("radio")
                .label(format!("{}. {hint}", style.tokens(l.dark).name))
                .checked(l.style == style)
                .focusable(true)
                .press_on_return()
                .cursor(rune::Cursor::Pointer)
                .on_press(move |s: &mut State| s.style = style),
        );
    }
    choices
}

/// Where the turntable stands. Both music screens share it, so it never jumps.
struct Deck {
    side: f32,
    left: f32,
    width: f32,
}

impl Deck {
    const PLATTER_DEPTH: f32 = 1.06;

    fn new(f: Frame, room: f32) -> Self {
        Self::fit(f, room * 0.86)
    }

    fn fit(f: Frame, max_side: f32) -> Self {
        let width = f.art_width();
        let side = max_side.min(width * if f.wide { 0.72 } else { 0.8 });
        // The arm's base reaches 14% past the record. Both stay on screen.
        let left = (width - side * 1.14) * 0.5;
        Self { side, left, width }
    }

    fn base(&self) -> f32 {
        self.side * 0.19
    }

    fn pivot(&self) -> [f32; 2] {
        [self.left + self.side * 1.04, self.side * 0.13]
    }

    fn arm(&self) -> f32 {
        self.side * 0.66
    }

    fn draw(
        &self,
        l: Layout,
        sleeve: Option<El>,
        record: El,
        angle: f32,
        held: bool,
        idle: bool,
    ) -> El {
        let Self { side, left, width } = *self;
        let [x, y] = self.pivot();
        let [base, length] = [self.base(), self.arm()];
        let depth = if sleeve.is_some() {
            1.18
        } else {
            Self::PLATTER_DEPTH
        };
        el().size(width, side * depth)
            .child(
                el().size(side, side)
                    .absolute(left, side * 0.03)
                    .key("welcome-platter")
                    .inert()
                    .child(record),
            )
            // The sleeve leans in front, clear of the label and the needle.
            .children(sleeve.map(|sleeve| sleeve.absolute(left, side * 0.74).rotate(-0.07).inert()))
            .child(
                l.tonearm_base(base)
                    .absolute(x - base * 0.5, y - base * 0.5)
                    .inert(),
            )
            .child(
                l.tonearm(length, angle, held, idle)
                    .key("needle-arm")
                    .absolute(x - length * 0.1, y - length * 0.17)
                    .inert(),
            )
    }
}

/// An empty turntable while there is no music. Its ring and label count the files.
fn waiting(s: &State, l: Layout, _t: &Strings, deck: Deck) -> El {
    let side = deck.side;
    if !s.catalog.tracks().is_empty() {
        let id = s.cover_id(track(s));
        let sleeve = sleeve(id, side * SLEEVE, l);
        #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
        return s
            .turntable
            .album(&deck, l, _t, id, sleeve, s.welcome_still.get());
        #[cfg(any(target_os = "android", target_os = "ios", target_env = "ohos"))]
        return deck.draw(
            l,
            Some(sleeve),
            player::preview_record(id, side, 0., None),
            NEEDLE_REST,
            false,
            false,
        );
    }
    #[cfg(any(
        target_os = "ios",
        target_os = "android",
        target_env = "ohos",
        feature = "capture"
    ))]
    let count = s.pages.import.copied();
    #[cfg(not(any(
        target_os = "ios",
        target_os = "android",
        target_env = "ohos",
        feature = "capture"
    )))]
    let count: Option<(usize, usize)> = None;
    let done = count.map(|(done, total)| done as f32 / total as f32);
    let small = side * 0.35;
    // On top, so the spindle hole never lands on the number.
    let label = l
        .blank_label(small, count)
        .radius(small * 0.5)
        .absolute((side - small) * 0.5, (side - small) * 0.5);
    let record = el()
        .size(side, side)
        .child(l.platter_ring(side, done))
        .child(player::blank_record(side).absolute(0., 0.))
        .child(label);
    deck.draw(l, None, record, NEEDLE_REST, false, false)
}

fn sleeve(id: usize, side: f32, l: Layout) -> El {
    el().size(side, side)
        .pixels(art::large(id))
        .radius(l.tokens().cover_radius)
        .border(1., Color::WHITE.alpha(0.14))
        .shadow(14., 36., Color::BLACK.alpha(0.34))
}

const SLEEVE: f32 = 0.42;
const NEEDLE_REST: f32 = -0.07;
#[cfg(any(
    target_os = "ios",
    target_os = "android",
    target_env = "ohos",
    feature = "capture"
))]
const NEEDLE_PLAY: f32 = 0.31;

/// Plays what was just imported. The player opens once the needle has landed.
#[cfg(any(
    target_os = "ios",
    target_os = "android",
    target_env = "ohos",
    feature = "capture"
))]
fn drop_needle(s: &mut State, tx: &mut Tx, summary: crate::pages::imports::Summary) {
    s.welcome_pull = 0.;
    tx.animated();
    if s.needle.is_some() {
        return;
    }
    let tracks = if summary.added > 0 {
        (summary.first..summary.first + summary.added).collect()
    } else {
        let start = s.pages.lists.len().saturating_sub(summary.lists);
        s.pages
            .lists
            .get(start)
            .map_or_else(|| vec![summary.first], |list| list.tracks.clone())
    };
    s.play_collection(tracks, false);
    let due = tx.clock() + 1.25;
    s.needle = Some(due);
    tx.wake_at(due);
    tx.haptic(rune::Haptic::Impact(rune::ImpactStrength::Medium));
}

#[cfg(any(
    target_os = "ios",
    target_os = "android",
    target_env = "ohos",
    feature = "capture"
))]
pub(super) fn poll(s: &mut State, now: f64, tx: &mut Tx) -> bool {
    match s.needle {
        Some(due) if now >= due => {
            open_import(s, tx, false);
            s.player.expand();
            true
        }
        Some(due) => {
            tx.wake_at(due);
            false
        }
        None => false,
    }
}

/// The first imported album on a turntable. Drag or tap the arm to play it.
#[cfg(any(
    target_os = "ios",
    target_os = "android",
    target_env = "ohos",
    feature = "capture"
))]
fn turntable(
    s: &State,
    l: Layout,
    t: &Strings,
    f: Frame,
    room: f32,
    summary: crate::pages::imports::Summary,
) -> El {
    let id = s.cover_id(summary.first);
    let deck = Deck::new(f, room);
    let side = deck.side;
    let playing = s.needle.is_some();
    let held = !playing && s.welcome_pull != 0.;
    let angle = if playing {
        NEEDLE_PLAY
    } else {
        (NEEDLE_REST - s.welcome_pull / deck.arm()).clamp(NEEDLE_REST, NEEDLE_PLAY)
    };
    let entrance = |item: El, delay: f32| {
        item.transition(Transition::scale(0.8))
            .transition_motion(rune::Spring::new(0.7, 0.18), Anim::INSTANT)
            .enter_delay(delay)
    };
    let cover = entrance(sleeve(id, side * SLEEVE, l), 0.22).key("needle-sleeve");
    let record = entrance(
        player::preview_record(id, side, 0., playing.then_some(1.8)),
        0.05,
    )
    .key("welcome-record");
    let [x, y] = deck.pivot();
    let base = deck.base();
    deck.draw(l, Some(cover), record, angle, held, !playing && !held)
        .child(
            el().key("needle")
                .role("button")
                .label(t.import_ready[1])
                .focusable(true)
                .absolute(x - side * 0.2, y - base * 0.5)
                .size(side * 0.3, deck.arm() + base)
                .touch_drag_axis(true)
                .on_press(move |s: &mut State, tx: &mut Tx| drop_needle(s, tx, summary))
                .on_drag(move |s: &mut State, drag, tx| {
                    if s.needle.is_some() {
                        return;
                    }
                    s.welcome_pull = pulled(drag);
                    if drag.phase == rune::Phase::Up {
                        tx.animated();
                        if swiped(drag) && drag.dx < 0. {
                            drop_needle(s, tx, summary);
                        }
                    }
                }),
        )
}

#[cfg(any(
    target_os = "ios",
    target_os = "android",
    target_env = "ohos",
    feature = "capture"
))]
fn open_import(s: &mut State, tx: &mut Tx, playlists: bool) {
    s.pages.import = crate::pages::imports::Progress::Idle;
    s.needle = None;
    s.welcome_pull = 0.;
    s.pages.clear();
    crate::Tab::Home.select(s, tx);
    if playlists {
        s.show(Route::Lists, tx);
    }
    tx.animated();
}

#[cfg(any(
    target_os = "ios",
    target_os = "android",
    target_env = "ohos",
    feature = "capture"
))]
pub(super) fn ready(
    s: &State,
    cx: &Cx<State>,
    l: Layout,
    t: &Strings,
    result: crate::pages::imports::Summary,
) -> El {
    let [top, right, bottom, left] = crate::safe_area(cx);
    let f = Frame::new(cx, l);
    let [title, play, home, playlists] = t.import_ready;
    let crate::pages::imports::Summary {
        first,
        added,
        lists,
        skipped,
    } = result;
    let cover = s.cover_id(first);
    let mut counts = Vec::new();
    if added > 0 {
        counts.push(format!("{added} {}", t.song_count[usize::from(added != 1)]));
    }
    if lists > 0 {
        let noun = if lists == 1 { t.playlist } else { t.playlists };
        counts.push(format!("{lists} {}", noun.to_lowercase()));
    }
    let size = if f.wide {
        60.
    } else {
        (38. * l.scale).min(f.column() * 0.108)
    };
    let mut summary = col()
        .w_full()
        .gap(12.)
        .child(rise(design::headline(title, size, l.primary), 1))
        .child(rise(
            l.preference_label(&counts.join("  ·  "), 18., 530., l.secondary),
            2,
        ));
    if skipped > 0 {
        let message = t.import_music[3].replace("%1$d", &skipped.to_string());
        summary = summary.child(l.preference_label(&message, 15., 450., l.secondary));
    }
    let go_home = |s: &mut State, tx: &mut Tx| open_import(s, tx, false);
    let beside = f.text_width() >= 300. * l.scale;
    let quiet = |key: &str, name: &str| {
        let button = settings::button(key, name, l, Align::Center);
        if beside {
            button.w(0.).grow(1.)
        } else {
            button
        }
    };
    let more = if beside { row() } else { col() }
        .w_full()
        .gap(6.)
        .child(quiet("import-home", home).on_press(go_home))
        .children((lists > 0).then(|| {
            quiet("import-lists", playlists)
                .on_press(|s: &mut State, tx: &mut Tx| open_import(s, tx, true))
        }));
    let actions = col()
        .w_full()
        .gap(6.)
        .child(
            primary("import-play", play, l, Tone::Ink)
                .on_press(move |s: &mut State, tx: &mut Tx| drop_needle(s, tx, result)),
        )
        .child(more);
    let actions = rise(actions, 3);
    let content = if f.wide {
        let words = col().child(summary).child(el().h(34.)).child(actions);
        f.split(words, turntable(s, l, t, f, f.height * 0.8, result))
    } else {
        let room = stage_room(f, l);
        col()
            .w(f.width)
            .self_center()
            .min_h(f.height + bottom)
            .child(el().h(STAGE_TOP))
            .child(turntable(s, l, t, f, room, result))
            .child(el().grow(1.).min_h(20.))
            .child(l.welcome_sheet(bottom, f.text_width(), vec![summary, actions]))
    };
    let sheet = col()
        .key("import-ready")
        .w_full()
        .h_full()
        .child(design::stage_paint(art::palette(cover), l.background, 0.34))
        .pt(top)
        .pb(if f.wide { bottom } else { 0. })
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
    #[cfg(any(
        target_os = "ios",
        target_os = "android",
        target_env = "ohos",
        feature = "capture"
    ))]
    if matches!(_s.welcome, None | Some(Step::Music)) {
        return _s.pages.import.busy();
    }
    false
}

#[cfg(any(
    target_os = "ios",
    target_os = "android",
    target_env = "ohos",
    feature = "capture"
))]
fn mobile_picker(s: &State, l: Layout, t: &Strings, width: f32) -> (&'static str, El) {
    ("", crate::pages::imports::actions(s, l, t, width))
}

#[cfg(any(target_os = "ios", target_os = "android", target_env = "ohos"))]
use mobile_picker as music_picker;

#[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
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
        settings::button("welcome-continue", t.close, l, Align::Center)
            .disabled(importing(s))
            .on_press(finish),
    )
}

/// Space above the turntable, level on both music screens.
const STAGE_TOP: f32 = 62.;

/// Android offers one more source, so its sheet is taller.
const SHEET: f32 = if cfg!(target_os = "android") {
    356.
} else {
    260.
};

fn stage_room(f: Frame, l: Layout) -> f32 {
    (f.height - STAGE_TOP - SHEET * l.scale - 20.).max(f.height * 0.3)
}

// The Android sources can wrap onto several lines. Size the bare platter
// from the actual sheet, leaving a little artwork even on very short screens.
fn source_deck(s: &State, f: Frame, l: Layout, bottom: f32) -> Deck {
    let sheet = s.welcome_sources_height.unwrap_or(SHEET * l.scale + bottom);
    let room = f.height + bottom - STAGE_TOP - sheet - 16.;
    Deck::fit(f, room.max(104.) / Deck::PLATTER_DEPTH)
}

pub(super) fn empty(s: &State, cx: &Cx<State>, l: Layout, t: &Strings) -> El {
    scene(Step::Music, s, cx, l, t, None).children(skip_music(s, cx, l, t))
}

/// Called only after restore has confirmed an empty library. A user who
/// skipped onboarding can still start their first import from Home.
pub(super) fn first_import(s: &State, cx: &Cx<State>, l: Layout, t: &Strings) -> Option<El> {
    #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
    let panel = crate::pages::music::first_import(s, l, t);
    #[cfg(any(target_os = "android", target_os = "ios", target_env = "ohos"))]
    let panel = None;
    #[cfg(any(
        target_os = "ios",
        target_os = "android",
        target_env = "ohos",
        feature = "capture"
    ))]
    let panel = panel.or_else(|| crate::pages::imports::progress_panel(s, l, t));
    let panel = panel?;
    let [top, right, bottom, left] = crate::safe_area(cx);
    let f = Frame::new(cx, l);
    let setup = s.welcome == Some(Step::Music);
    let height = (f.height - if setup { HEADER } else { 0. }).max(0.);
    let body = col()
        .w(f.text_width())
        .self_center()
        .min_h(height)
        .py(20.)
        .center()
        .gap(16.)
        .child(crate::branded_record(
            (height * 0.28).clamp(64., 132.),
            !cx.is_reduced_motion(),
        ))
        .child(crate::label("Girabrani", 28. * l.scale, 800., l.primary))
        .child(panel);
    let screen = col()
        .key("first-import")
        .w_full()
        .h_full()
        .fill(l.background)
        .pt(if setup { 0. } else { top })
        .pb(bottom)
        .pl(left)
        .pr(right)
        .children(setup.then(|| header(s, Step::Music, l, t, top, f)))
        .child(
            col()
                .w_full()
                .grow(1.)
                .min_h(0.)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(body),
        );
    #[cfg(any(
        target_os = "ios",
        target_os = "android",
        target_env = "ohos",
        feature = "capture"
    ))]
    let screen = if s.pages.import.busy() {
        screen.on_escape(back)
    } else {
        screen
    };
    Some(screen)
}

fn heading(title: &str, hint: &str, l: Layout, f: Frame) -> El {
    col()
        .w_full()
        .gap(6.)
        .child(l.welcome_title(title, f.text_width()))
        .children((!hint.is_empty()).then(|| l.preference_label(hint, 16., 450., l.secondary)))
}

fn style_height(l: Layout, f: Frame) -> f32 {
    let (title, choices, preview) = if compact_styles(l, f) {
        let choices = if f.text_width() >= 420. * l.scale {
            74.
        } else {
            100.
        };
        (70., choices, 0.43)
    } else {
        // Full rows scroll over the preview. Keep the sleeve visible above the credits.
        (44., 230. * l.scale, 0.55)
    };
    let sheet = 24. + title * l.scale + choices + 60. + 16. * 3.;
    (f.height - sheet).max(f.height * preview)
}

fn setup(step: Step, s: &State, l: Layout, t: &Strings, f: Frame, bottom: f32) -> El {
    let style = step == Step::Style;
    let (words, controls) = if style {
        // Full rows already describe every style beside its sample.
        let hint = if compact_styles(l, f) {
            settings::STYLES
                .iter()
                .position(|style| *style == l.style)
                .map_or("", |i| t.style_descriptions[i])
        } else {
            ""
        };
        (heading(t.choose_style, hint, l, f), styles(l, t, f))
    } else {
        let (hint, picker) = music_picker(s, l, t, f.text_width());
        (heading(t.music_source, hint, l, f), source(s, l, t, picker))
    };
    let next = style.then(|| {
        primary("welcome-next", t.continue_setup, l, Tone::Accent)
            .on_press(|s: &mut State, tx: &mut Tx| navigate(s, tx, Step::Music))
    });
    if f.wide {
        let room = (f.height - 96.).min(780.);
        let width = f.art_width();
        let art = if style {
            el().w(width)
                .child(preview(s, l, t, f, room).absolute(0., 0.))
                .child(preview_controls(s, t, f, room + 48.))
        } else {
            waiting(s, l, t, Deck::new(f, room * 0.92))
        };
        let words = col()
            .child(words)
            .child(el().h(20.))
            .child(controls)
            .children(next.map(|next| el().w_full().pt(24.).child(next)));
        return f.split(words, art).pb(40.);
    }
    let mut sheet = l.welcome_sheet(
        bottom,
        f.text_width(),
        vec![words, controls].into_iter().chain(next).collect(),
    );
    let stage = if style {
        // The players are painted behind the page, up to the top of the window.
        preview_controls(s, t, f, style_height(l, f) - HEADER)
    } else if s.catalog.tracks().is_empty() {
        sheet = sheet.on_layout_tx(|s: &mut State, [_, _, _, height], tx| {
            if s.welcome_sources_height == Some(height) {
                tx.live_only();
            } else {
                s.welcome_sources_height = Some(height);
            }
        });
        let deck = source_deck(s, f, l, bottom);
        el().h(STAGE_TOP - HEADER + deck.side * Deck::PLATTER_DEPTH + 16.)
    } else {
        col()
            .w_full()
            .child(el().h(STAGE_TOP - HEADER))
            .child(waiting(s, l, t, Deck::new(f, stage_room(f, l))))
            .child(el().h(20.))
    };
    col()
        .w_full()
        .min_h(f.height - HEADER + bottom)
        .child(stage)
        .child(el().grow(1.))
        .child(sheet)
}

const HEADER: f32 = 56.;

pub(super) fn page(step: Step, s: &State, cx: &Cx<State>, l: Layout, t: &Strings) -> El {
    let top = crate::safe_area(cx)[0];
    let f = Frame::new(cx, l);
    let bar = header(s, step, l, t, top, f)
        .key("welcome-header")
        .w(f.width)
        .self_center();
    let page = scene(step, s, cx, l, t, Some(bar));
    #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
    let page = if !s.catalog.tracks().is_empty() {
        // Request the front first, then both directions in order of distance.
        // The player may have a completely different queue, including shuffle.
        let reach = match step {
            Step::Intro => 3,
            Step::Style => 2,
            Step::Music => 0,
        };
        art::request_carousel(
            [0_isize, -1, 1, -2, 2, -3, 3]
                .map(|slot| (slot.abs() <= reach).then(|| s.cover_id(adjacent(s, slot)))),
        );
        page.on_unmount(|_: &mut State, _| art::request_carousel([None; 7]))
    } else {
        page
    };
    page.on_escape(back)
        .on_back_gesture(|s: &mut State, event, tx| {
            if event == rune::BackGestureEvent::Committed {
                back(s, tx);
            }
            true
        })
}

/// Artwork lights the whole window. The page scrolls over it when text is large.
fn scene(step: Step, s: &State, cx: &Cx<State>, l: Layout, t: &Strings, bar: Option<El>) -> El {
    #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
    if step == Step::Music && s.pages.current().is_none() {
        return music::screen(s, cx, l, t, bar);
    }
    let [top, right, bottom, left] = crate::safe_area(cx);
    let f = Frame::new(cx, l);
    let opening = step == Step::Intro;
    s.welcome_still.set(cx.is_reduced_motion());
    let body = if opening {
        let f = Frame {
            height: f.height - HEADER,
            ..f
        };
        intro(s, l, t, f)
    } else if f.wide {
        let f = Frame {
            height: f.height - HEADER,
            ..f
        };
        setup(step, s, l, t, f, 0.)
    } else {
        setup(step, s, l, t, f, bottom)
    };
    let sheet = col()
        .w(f.width)
        .self_center()
        .key(format!("welcome-step-{}", step as usize))
        .child(body.key(if f.wide {
            "welcome-columns"
        } else {
            "welcome-stack"
        }));
    let base = if opening {
        Color::srgb(0x08080d)
    } else {
        l.background
    };
    let mut backdrop = el()
        .key("welcome-backdrop")
        .absolute(0., 0.)
        .w_full()
        .h_full()
        .inert()
        .child(design::stage_paint(artwork(s, track(s)), base, 0.34));
    if step == Step::Music && !f.wide && s.catalog.tracks().is_empty() {
        // The sheet scrolls over the turntable, as it does over the style preview.
        let deck = source_deck(s, f, l, bottom);
        backdrop = backdrop.child(waiting(s, l, t, deck).absolute(left, top + STAGE_TOP));
    } else if step == Step::Style && !f.wide {
        let height = style_height(l, f) + top + 38.;
        let x = left + (cx.window_width() - left - right - f.width) * 0.5;
        backdrop = backdrop.child(
            el().absolute(x, 0.)
                .size(f.width, height)
                .key("welcome-players")
                .child(preview(s, l, t, f, height))
                .child(
                    el().absolute(0., 0.)
                        .size(f.width, top + 110.)
                        .gradient(Color::BLACK.alpha(0.5), Color::BLACK.alpha(0.)),
                ),
        );
    }
    let sheet = l.page_content(sheet, !opening, cx.is_reduced_motion());
    let has_bar = bar.is_some();
    col()
        .key("welcome")
        .transition(Transition::none())
        .w_full()
        .h_full()
        .pt(if has_bar { 0. } else { top })
        .pb(if opening || f.wide { bottom } else { 0. })
        .pl(left)
        .pr(right)
        .child(backdrop)
        .children(bar)
        .children((!has_bar).then(|| el().h(HEADER)))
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

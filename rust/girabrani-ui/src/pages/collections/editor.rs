use super::*;
use crate::{Style, look};
use rune::{Color, Icon, TextStyle, icon};

const SPARKLES: Icon = Icon {
    name: "smart-playlist",
    view: 24.,
    body: r#"<path fill="currentColor" d="M10 4C11.8 11 12 11.2 19 13C12 14.8 11.8 15 10 22C8.2 15 8 14.8 1 13C8 11.2 8.2 11 10 4ZM18 1C19 5 19 5 23 6C19 7 19 7 18 11C17 7 17 7 13 6C17 5 17 5 18 1Z"/>"#,
};

pub(super) fn save(l: Layout, t: &Strings, valid: bool) -> El {
    let fill = if valid {
        l.accent
    } else {
        l.primary.alpha(0.08)
    };
    let ink = if !valid {
        l.secondary.alpha(0.5)
    } else if fill.luminance() > 0.42 {
        Color::BLACK
    } else {
        Color::WHITE
    };
    let radius = if l.style == Style::Miuix { 16. } else { 24. };
    let face = if l.glass && valid {
        crate::lens::surface(el().size(48., 48.), l.dark, 24., false, 1.)
            .child(el().size(48., 48.).radius(24.).fill(fill.alpha(0.94)))
    } else if l.tonal && valid {
        l.tonal_glass(el().size(48., 48.), radius, fill.alpha(0.92))
    } else {
        el().size(48., 48.)
            .radius(radius)
            .continuous_corners()
            .fill(fill)
    };
    el().key("save-list")
        .size(48., 48.)
        .center()
        .radius(radius)
        .role("button")
        .label(t.save)
        .help(t.save)
        .focusable(true)
        .press_on_return()
        .press_scale(0.92)
        .press_scale_snap_reduced_motion(true)
        .child(face.inert())
        .child(icon(&look::CHECK, 24.).absolute(12., 12.).color(ink))
}

pub(super) fn summary(
    s: &State,
    l: Layout,
    t: &Strings,
    width: f32,
    ids: &[usize],
    switch: El,
) -> El {
    let identity = identity(s, l, t, width, ids);
    let body = col().w_full().gap(20.);
    match l.style {
        Style::Liquid => body
            .child(identity)
            .child(l.settings_group(vec![switch], 16.)),
        Style::Miuix => body
            .pt(8.)
            .child(l.settings_group(vec![identity, l.divider(16.), switch], 16.)),
        Style::Material => body.pt(8.).child(
            col()
                .w_full()
                .gap(4.)
                .child(identity)
                .child(switch.corners([8., 8., 28., 28.]).fill(l.surface())),
        ),
    }
}

fn identity(s: &State, l: Layout, t: &Strings, width: f32, ids: &[usize]) -> El {
    let side = (width * 0.28).clamp(72., 112.);
    let covers: Vec<_> = ids.iter().take(4).map(|&i| s.cover_id(i)).collect();
    let mut art = el().size(side, side);
    if l.glass
        && let Some(&first) = covers.first()
    {
        art = art.child(
            el().absolute(4., 12.)
                .size(side - 8., side - 8.)
                .pixels(art::sleeve(first))
                .blur(12.)
                .opacity(0.32)
                .inert(),
        );
    }
    let (radius, weight) = match l.style {
        Style::Liquid => (20., 700.),
        Style::Miuix => (14., 560.),
        Style::Material => (side * 0.30, 620.),
    };
    let art = art.child(l.playlist_art(&covers, side, radius).continuous_corners());
    let scale = l.scale.min(1.4);
    let name = rune::text_input(&s.pages.name, TextStyle::new(26. * scale, weight))
        .key("list-name")
        .single_line()
        .label(t.name)
        .placeholder(t.name, l.secondary)
        .color(l.primary)
        .grow(1.)
        .min_w(0.)
        .h(48. * scale)
        .align_y(rune::Align::Center)
        .on_edit(|s: &mut State| &mut s.pages.name);
    let edit = el()
        .key("edit-list-name")
        .size(44., 44.)
        .center()
        .role("button")
        .label(t.edit)
        .on_press(|_: &mut State, tx: &mut Tx| tx.focus("list-name", false))
        .child(icon(&look::EDIT, 18.).color(l.secondary));
    let title = col()
        .grow(1.)
        .min_w(0.)
        .child(row().w_full().center_y().child(name).child(edit))
        .child(el().h(1.).w_full().fill(l.primary.alpha(0.12)))
        .child(
            l.preference_label(&library::track_summary(ids, t), 14., 480., l.secondary)
                .pt(8.),
        );
    let summary = row()
        .key("list-name-field")
        .w_full()
        .center_y()
        .child(art)
        .child(title);
    match l.style {
        Style::Liquid => summary.pt(12.).px(4.).gap(20.),
        Style::Miuix => summary.padding(16.).gap(16.),
        Style::Material => {
            let radius = 28.;
            let panel = summary.padding(16.).gap(16.);
            let tint = l.container();
            let panel = if l.tonal {
                l.tonal_glass(panel, radius, tint.alpha(0.78))
            } else {
                panel.fill(tint)
            };
            panel.corners([radius, radius, 8., 8.])
        }
    }
}

pub(super) fn toggle(l: Layout, t: &Strings) -> El {
    let face = el().size(32., 32.).center();
    let symbol = icon(&SPARKLES, 24.);
    let mark = match l.style {
        Style::Liquid => face
            .radius(8.)
            .continuous_corners()
            .gradient(Color::srgb(0xb582ff), Color::srgb(0x6640da))
            .child(symbol.color(Color::WHITE)),
        Style::Miuix => face.child(symbol.color(l.accent)),
        Style::Material => face
            .radius(16.)
            .fill(l.container())
            .child(symbol.color(l.accent)),
    };
    row()
        .key("smart")
        .w_full()
        .min_h(60.)
        .px(16.)
        .py(8.)
        .gap(12.)
        .center_y()
        .label(t.smart)
        .focusable(true)
        .child(mark)
        .child(
            l.preference_label(t.smart, 16., 520., l.primary)
                .grow(1.)
                .min_w(0.),
        )
}

fn star_color(l: Layout) -> Color {
    if l.style == Style::Material {
        l.accent
    } else {
        Color::srgb(0xf5a000)
    }
}

pub(super) fn rule_row(key: &str, name: &str, item: Option<&Rule>, l: Layout) -> El {
    let (symbol, color) = match item {
        Some(Rule::Favorites) => (&player::HEART_FILLED, l.accent),
        Some(Rule::Minimum(_)) => (&player::SAVED, star_color(l)),
        Some(Rule::Unrated) => (&player::STAR, l.secondary),
        Some(Rule::Search(_)) => (&crate::navigation::SEARCH, l.secondary),
        Some(Rule::MostPlayed) => (&STATS, l.accent),
        Some(Rule::NeverPlayed) => (&crate::controls::PLAY, l.secondary),
        Some(_) => (&player::LIST, l.secondary),
        None => (&ADD, l.accent),
    };
    let ink = if item.is_some() { l.primary } else { l.accent };
    let row = row()
        .key(key)
        .w_full()
        .min_h(56.)
        .px(16.)
        .py(8.)
        .gap(12.)
        .center_y()
        .role("button")
        .label(name)
        .focusable(true)
        .radius(16.)
        .press_fill(l.primary.alpha(0.06))
        .child(icon(symbol, 24.).color(color))
        .child(
            l.preference_label(
                name,
                if l.style == Style::Liquid { 17. } else { 16. },
                500.,
                ink,
            )
            .min_w(0.),
        );
    let row = if l.style == Style::Miuix {
        row.child(el().grow(1.))
    } else {
        row
    };
    row.children(item.map(|_| icon(&library::CHEVRON, 14.).color(l.secondary.alpha(0.7))))
}

pub(super) fn remove(key: String, l: Layout) -> El {
    el().key(key)
        .size(48., 48.)
        .center()
        .press_scale(0.9)
        .press_scale_snap_reduced_motion(true)
        .child(
            el().size(22., 22.)
                .center()
                .radius(11.)
                .fill(l.secondary.alpha(0.12))
                .child(el().size(10., 2.).radius(1.).fill(l.secondary)),
        )
}

pub(super) fn star(on: bool, l: Layout) -> El {
    let color = if on {
        star_color(l)
    } else {
        l.secondary.alpha(0.3)
    };
    let symbol = if !on && l.style == Style::Material {
        &player::STAR
    } else {
        &player::SAVED
    };
    icon(symbol, 34.).color(color)
}

pub(super) fn heading(name: &str, l: Layout) -> El {
    match l.style {
        Style::Liquid => l.preference_label(name, 21., 680., l.primary).px(4.),
        Style::Material => l.preference_label(name, 20., 600., l.primary).px(8.),
        Style::Miuix => l.preference_label(name, 17., 540., l.secondary).px(12.),
    }
}

pub(super) fn preview(s: &State, l: Layout, t: &Strings, ids: &[usize]) -> El {
    let header = heading(t.playlist_preview, l).key("preview-count");
    let tracks = if ids.is_empty() {
        note(t.empty, l).py(12.)
    } else {
        songs(s, l, t, ids).py(4.)
    };
    let tracks = if l.style == Style::Liquid || ids.is_empty() {
        l.settings_group(vec![tracks], 0.)
    } else {
        tracks
    };
    col()
        .w_full()
        .gap(12.)
        .child(header)
        .child(tracks.key("preview-tracks"))
}

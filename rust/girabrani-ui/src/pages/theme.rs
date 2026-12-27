//! The app's own accent color, and how clear its glass is.
use super::*;
use crate::knob::Press;
use crate::{navigation::DockLayout, settings::GLASS};
use girabrani_themes::{Seed, hsl};

const SEEDS: [Seed; 8] = [
    [352, 78],
    [22, 84],
    [44, 86],
    [142, 52],
    [176, 62],
    [208, 78],
    [252, 64],
    [322, 66],
];

pub(crate) fn field(s: &State, l: Layout, t: &Strings, width: f32) -> El {
    let value = if s.settings.theme.is_some() {
        t.custom_color
    } else if l.dynamic {
        t.song_color
    } else {
        t.style_color
    };
    l.preference(t.app_color, value, crate::look::Field::Value, width)
        .key("app-theme")
        .on_press(|s: &mut State, tx: &mut Tx| s.show(Route::Theme, tx))
}

fn preview(s: &State, cx: &rune::Cx<State>, l: Layout, width: f32) -> El {
    let dock = DockLayout::new(cx, l, width, &s.settings);
    let cover = art::PreviewCover::current(s);
    let title = s
        .catalog
        .tracks()
        .get(s.selected)
        .map_or("Girabrani", |track| track.title.as_str());
    let bar = row()
        .w_full()
        .h(60.)
        .px(10.)
        .gap(12.)
        .center_y()
        .child(el().size(42., 42.).radius(10.).pixels(cover.sleeve()))
        .child(
            l.preference_label(title, 16., 600., l.primary)
                .min_w(0.)
                .grow(1.),
        )
        .child(el().size(30., 30.).radius(15.).fill(l.accent));
    el().key("theme-preview")
        .w_full()
        .h(190.)
        .clip_rounded(22.)
        .pixels_fit(cover.large(), rune::SurfaceFit::Fill)
        .justify_end()
        .padding(14.)
        .child(dock.surface(bar, 30.))
}

fn swatches(s: &State, l: Layout, t: &Strings) -> El {
    let choice = |key: String, name: String, theme: Option<Seed>| {
        let tokens = s.style.themed(l.dark, theme.or_else(|| s.song_theme()));
        let selected = s.settings.theme == theme;
        el().key(key)
            .size(48., 48.)
            .radius(24.)
            .center()
            .role("radio")
            .checked(selected)
            .label(name)
            .focusable(true)
            .pressed(l, 0.9)
            .press_scale_snap_reduced_motion(true)
            .border(2., l.accent.alpha(if selected { 1. } else { 0. }))
            .on_press(move |s: &mut State| {
                s.settings.theme = theme;
                s.save_settings();
            })
            .child(
                el().size(38., 38.)
                    .radius(19.)
                    .fill(rune::Color::srgb(tokens.accent)),
            )
    };
    let mut colors = row().w_full().flex_wrap().gap(6.).child(choice(
        "theme-style".into(),
        if l.dynamic {
            t.song_color
        } else {
            t.style_color
        }
        .into(),
        None,
    ));
    for (i, seed) in SEEDS.into_iter().enumerate() {
        colors = colors.child(choice(
            format!("theme-{i}"),
            format!("{} {}", t.app_color, i + 1),
            Some(seed),
        ));
    }
    colors
}

pub(super) fn page(s: &State, cx: &rune::Cx<State>, l: Layout, t: &Strings, width: f32) -> El {
    let [hue, saturation] = s.settings.theme.unwrap_or(SEEDS[0]);
    let hues: Vec<_> = (0..=12)
        .map(|i| hsl(i * 30, saturation.max(40), 50))
        .collect();
    let strengths: Vec<_> = (0..=10).map(|i| hsl(hue, i * 10, 50)).collect();
    let mut body = col()
        .w_full()
        .gap(12.)
        .child(preview(s, cx, l, width))
        .child(l.preference_section(t.app_color))
        .child(swatches(s, l, t))
        .child(design::slider(
            l,
            "theme-hue",
            t.hue,
            hue,
            360,
            &hues,
            move |s, hue| s.settings.theme = Some([hue, saturation.max(20)]),
        ))
        .child(design::slider(
            l,
            "theme-saturation",
            t.saturation,
            saturation,
            100,
            &strengths,
            move |s, saturation| s.settings.theme = Some([hue, saturation]),
        ));
    if !s.catalog.tracks().is_empty() {
        body = body.child(l.settings_group(
            vec![
                entry("theme-from-song", t.theme_from_song, l).on_press(|s: &mut State| {
                    let color = art::palette(s.cover_id(s.selected)).vinyl_colors()[0];
                    s.settings.theme = Some(girabrani_themes::seed(color));
                    s.save_settings();
                }),
            ],
            16.,
        ));
    }
    let dock = DockLayout::new(cx, l, width, &s.settings);
    if dock.blur > 0. {
        let ends = [l.background, l.surface()].map(|color| color.mix(l.accent, 0.35));
        body = body
            .child(l.preference_section(t.glass))
            .child(design::slider_between(
                l,
                "glass-density",
                t.glass,
                s.settings.glass(),
                GLASS.end().to_owned(),
                vec![(0., ends[0].alpha(0.15)), (1., ends[1])],
                l.surface(),
                |s, value| s.settings.glass = Some(value),
            ))
            .child(
                row()
                    .w_full()
                    .px(4.)
                    .child(
                        l.preference_label(t.glass_clear, 13., 500., l.secondary)
                            .grow(1.),
                    )
                    .child(l.preference_label(t.glass_solid, 13., 500., l.secondary)),
            );
    }
    body
}

#[cfg(test)]
mod tests {
    use crate::{
        Style,
        pages::Route,
        tests::{album_runtime, tap},
    };

    #[test]
    fn the_theme_changes_every_style_and_is_remembered() {
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            let mut rt = album_runtime(393., 852., 1.);
            rt.update(move |s, tx| {
                s.style = style;
                crate::settings::show_overview(s, tx);
            });
            rt.frame(0.016);
            tap(&mut rt, "pane-appearance");
            rt.update(|_, tx| tx.scroll_center_in("preferences-list", "app-theme"));
            rt.frame(0.016);
            tap(&mut rt, "app-theme");
            assert_eq!(rt.state.pages.current(), Some(Route::Theme));
            tap(&mut rt, "theme-3");
            assert_eq!(rt.state.settings.theme, Some(super::SEEDS[3]));
            rt.update(|s, _| s.settings.glass = Some(20));
            let mut restored = crate::State::default();
            restored.restore(&rt.state.snapshot());
            assert_eq!(restored.settings.theme, Some(super::SEEDS[3]));
            assert_eq!(restored.settings.glass(), 20);
            // The dock floats over the end of the page.
            rt.update(|_, tx| tx.scroll_center_in("page-body", "theme-from-song"));
            rt.frame(0.016);
            tap(&mut rt, "theme-from-song");
            assert_ne!(rt.state.settings.theme, Some(super::SEEDS[3]));
            tap(&mut rt, "theme-style");
            assert_eq!(rt.state.settings.theme, None);
        }
    }

    #[test]
    fn a_settings_page_keeps_the_player_in_reach_on_a_phone() {
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            let mut rt = album_runtime(393., 852., 1.);
            rt.update(move |s, tx| {
                s.style = style;
                crate::settings::show_overview(s, tx);
                s.show(Route::Theme, tx);
            });
            for _ in 0..60 {
                rt.frame(0.016);
            }
            tap(&mut rt, "expand");
            assert!(rt.state.player.open, "{style:?}");
            rt.update(|s, _| s.player.open = false);
            for _ in 0..90 {
                rt.frame(0.016);
            }
            assert_eq!(rt.state.pages.current(), Some(Route::Theme));
            tap(&mut rt, "page-back");
            assert_eq!(rt.state.pages.current(), None);
            assert!(rt.state.settings.open);
        }
    }
}

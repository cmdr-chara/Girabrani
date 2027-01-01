//! Preview the style, accent and glass together before saving any of them.
use super::*;
use crate::knob::Press;
use crate::{
    navigation::DockLayout,
    settings::{GLASS, STYLES},
};
use girabrani_themes::{Seed, Style, hsl};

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

#[derive(Clone, Copy, Default)]
pub(crate) struct Draft {
    style: Style,
    theme: Option<Seed>,
    glass: u16,
}

impl Draft {
    pub(super) fn current(s: &State) -> Self {
        Self {
            style: s.style,
            theme: s.settings.theme,
            glass: s.settings.glass(),
        }
    }

    fn dock(self, s: &State, cx: &rune::Cx<State>, l: Layout, width: f32) -> DockLayout {
        let theme = self.theme.or_else(|| s.song_theme(self.style));
        let dynamic = self.theme.is_none() && theme.is_some();
        let tokens = self.style.palette(l.dark, theme, dynamic);
        let metal = s.settings.metal && self.style.offers_finish();
        let translucent =
            crate::navigation::translucent(cx, &s.settings) && s.settings.blur_scale() > 0.;
        let layout = Layout {
            style: self.style,
            theme,
            dynamic,
            accent: rune::Color::srgb(tokens.accent),
            background: rune::Color::srgb(tokens.background),
            glass: self.style == Style::Liquid && translucent && tokens.blur > 0.,
            tonal: self.style == Style::Material && translucent,
            metal,
            ..l
        };
        let mut dock = DockLayout::new(cx, layout, width, &s.settings);
        dock.glass = f32::from(self.glass) / 100.;
        dock
    }

    fn save(s: &mut State, tx: &mut Tx) {
        let draft = s.settings.theme_draft;
        if draft.style != s.style {
            tx.instant();
        }
        s.style = draft.style;
        s.settings.theme = draft.theme;
        if draft.glass != s.settings.glass() {
            s.settings.glass = Some(draft.glass);
        }
        s.leave(tx);
        s.save_settings();
    }
}

pub(crate) fn field(s: &State, l: Layout, t: &Strings, width: f32) -> El {
    let value = if s.settings.theme.is_some() {
        t.custom_color
    } else if l.dynamic {
        t.song_color
    } else {
        t.style_color
    };
    l.preference(t.theme_editor, value, crate::look::Field::Value, width)
        .key("app-theme")
        .on_press(|s: &mut State, tx: &mut Tx| s.show(Route::Theme, tx))
}

fn preview(s: &State, dock: DockLayout) -> El {
    let playback = dock.layout.playback(s);
    let l = playback.unwrap_or(dock.layout);
    let theme = dock.mini_theme();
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
                .truncate()
                .min_w(0.)
                .grow(1.),
        )
        .child(
            crate::controls::mini_play(l, theme.play, false)
                .key("preview-play-face")
                .inert(),
        );
    el().key("theme-preview")
        .w_full()
        .h(190.)
        .clip_rounded(22.)
        .pixels_fit(cover.large(), rune::SurfaceFit::Fill)
        .justify_end()
        .padding(14.)
        .child(DockLayout { layout: l, ..dock }.mini_surface(
            bar,
            theme.mini_radius,
            playback.map(|l| l.background),
        ))
}

fn swatches(s: &State, l: Layout, t: &Strings, width: f32) -> El {
    let draft = s.settings.theme_draft;
    let song = s.song_theme(draft.style);
    let choice = |key: String, name: String, theme: Option<Seed>| {
        let tokens = draft.style.palette(l.dark, theme.or(song), theme.is_none());
        let selected = draft.theme == theme;
        let auto = theme.is_none() && matches!(draft.style, Style::Liquid | Style::Material);
        let width = if auto { 62. * l.scale.max(1.) } else { 38. };
        let mut swatch = el()
            .size(width, 38.)
            .radius(19.)
            .fill(rune::Color::srgb(tokens.accent));
        if auto {
            let ink = girabrani_themes::PlayerColors::filled(tokens.accent).primary;
            swatch = swatch.center().child(l.preference_label(
                t.auto_color,
                14.,
                600.,
                rune::Color::srgb(ink),
            ));
        }
        el().key(key)
            .size(width + 10., 48.)
            .radius(24.)
            .center()
            .role("radio")
            .checked(selected)
            .label(if auto {
                format!("{}, {name}", t.auto_color)
            } else {
                name
            })
            .focusable(true)
            .press_on_return()
            .pressed(l, 0.9)
            .press_scale_snap_reduced_motion(true)
            .border(2., l.accent.alpha(if selected { 1. } else { 0. }))
            .on_press(move |s: &mut State| {
                s.settings.theme_draft.theme = theme;
            })
            .child(swatch)
    };
    let default = choice(
        "theme-style".into(),
        if song.is_some() {
            t.song_color
        } else {
            t.style_color
        }
        .into(),
        None,
    );
    // Keep equal rows of swatches without shrinking any touch target.
    let columns = if width >= 48. * SEEDS.len() as f32 {
        SEEDS.len()
    } else {
        SEEDS.len() / 2
    };
    let header = row()
        .w_full()
        .center_y()
        .child(l.preference_section(t.app_color).pt(0.).grow(1.).min_w(0.))
        .child(default);
    col()
        .w_full()
        .gap(4.)
        .child(header)
        .children(SEEDS.chunks(columns).enumerate().map(|(line, colors)| {
            row()
                .w_full()
                .flex_wrap()
                .justify_between()
                .children(colors.iter().enumerate().map(|(offset, &seed)| {
                    let i = line * columns + offset;
                    choice(
                        format!("theme-{i}"),
                        format!("{} {}", t.app_color, i + 1),
                        Some(seed),
                    )
                }))
        }))
}

pub(super) fn page(s: &State, cx: &rune::Cx<State>, l: Layout, t: &Strings, width: f32) -> El {
    let draft = s.settings.theme_draft;
    // The preview card is inset, but its glass should use the same
    // stacking threshold as the real dock, especially on narrow phones.
    let [_, right, _, left] = crate::safe_area(cx);
    let dock = draft.dock(s, cx, l, cx.window_width() - left - right);
    let [hue, saturation] = dock
        .layout
        .theme
        .unwrap_or_else(|| girabrani_themes::seed(draft.style.tokens(l.dark).accent));
    let styles = STYLES.into_iter().enumerate().map(|(i, style)| {
        l.segment(
            "trial-style",
            style.tokens(l.dark).name,
            [i, STYLES.len()],
            draft.style == style,
        )
        .key(format!("trial-style-{i}"))
        .px(10.)
        .min_h(44.)
        .on_press(move |s: &mut State| s.settings.theme_draft.style = style)
    });
    let cancel = text_action("theme-cancel", t.cancel, l).on_press(State::leave);
    let save = l
        .primary_action("theme-save", &crate::look::CHECK, t.save)
        .on_press(Draft::save);
    let buttons = if width < 236. * l.scale {
        col().w_full().child(save.w_full()).child(cancel)
    } else {
        row()
            .w_full()
            .gap(8.)
            .center_y()
            .child(cancel.w(0.).grow(1.))
            .child(save.w(0.).grow(1.))
    };
    let hues: Vec<_> = (0..=12)
        .map(|i| hsl(i * 30, saturation.max(40), 50))
        .collect();
    let strengths: Vec<_> = (0..=10).map(|i| hsl(hue, i * 10, 50)).collect();
    let control = |title: &str, value: String, slider: El| {
        let caption = row()
            .w_full()
            .center_y()
            .gap(8.)
            .px(4.)
            .child(
                l.preference_label(title, 14., 540., l.primary)
                    .grow(1.)
                    .min_w(0.),
            )
            .child(l.preference_label(&value, 14., 540., l.secondary))
            .inert();
        col().w_full().child(caption).child(slider)
    };
    let mut body = col()
        .w_full()
        .gap(12.)
        .child(preview(s, dock))
        .child(buttons)
        .child(
            row()
                .w_full()
                .justify_center()
                .flex_wrap()
                .gap(6.)
                .children(styles),
        )
        .child(swatches(s, l, t, width))
        .child(control(
            t.hue,
            format!("{hue}°"),
            design::slider(l, "theme-hue", t.hue, hue, 360, &hues, move |s, hue| {
                s.settings.theme_draft.theme = Some([hue, saturation.max(20)])
            }),
        ))
        .child(control(
            t.saturation,
            format!("{saturation}%"),
            design::slider(
                l,
                "theme-saturation",
                t.saturation,
                saturation,
                100,
                &strengths,
                move |s, saturation| s.settings.theme_draft.theme = Some([hue, saturation]),
            ),
        ));
    if !s.catalog.tracks().is_empty() {
        body = body.child(l.settings_group(
            vec![entry("theme-from-song", t.theme_from_song, l).on_press(
                |s: &mut State, tx: &mut Tx| {
                    s.settings.theme_draft.theme = Some(s.cover_seed());
                    tx.scroll_into_view("theme-preview");
                },
            )],
            16.,
        ));
    }
    if dock.blur > 0. {
        let sample = dock.layout;
        let ends =
            [sample.background, sample.surface()].map(|color| color.mix(sample.accent, 0.35));
        body = body
            .child(control(
                t.glass,
                format!("{}%", draft.glass),
                design::slider_between(
                    l,
                    "glass-density",
                    t.glass,
                    draft.glass,
                    GLASS.end().to_owned(),
                    vec![(0., ends[0].alpha(0.15)), (1., ends[1])],
                    l.surface(),
                    |s, value| s.settings.theme_draft.glass = value,
                ),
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
            rt.update(|_, tx| tx.scroll_center_in("page-body", "theme-3"));
            rt.frame(0.016);
            tap(&mut rt, "theme-3");
            assert_eq!(rt.state.settings.theme_draft.theme, Some(super::SEEDS[3]));
            assert_eq!(rt.state.settings.theme, None);
            assert!(rt.find("preview-play-face").is_some());
            let elements = rt.elements();
            for value in ["142°", "52%"] {
                assert!(
                    elements
                        .iter()
                        .any(|e| !e.exiting && e.text.as_deref() == Some(value))
                );
            }
            rt.update(|s, tx| {
                s.settings.theme_draft.glass = 20;
                tx.scroll_center_in("page-body", "theme-save");
            });
            rt.frame(0.016);
            let mut restored = crate::State::default();
            restored.restore(&rt.state.snapshot());
            assert_eq!(restored.settings.theme, None);
            assert_ne!(restored.settings.glass(), 20);
            tap(&mut rt, "theme-save");
            assert_eq!(rt.state.pages.current(), None);
            restored.restore(&rt.state.snapshot());
            assert_eq!(restored.settings.theme, Some(super::SEEDS[3]));
            assert_eq!(restored.settings.glass(), 20);
            rt.update(|s, tx| s.show(Route::Theme, tx));
            rt.frame(0.016);
            // The dock floats over the end of the page.
            rt.update(|_, tx| tx.scroll_center_in("page-body", "theme-from-song"));
            rt.frame(0.016);
            tap(&mut rt, "theme-from-song");
            assert_eq!(
                rt.state.settings.theme_draft.theme,
                Some(rt.state.cover_seed())
            );
            rt.update(|_, tx| tx.scroll_center_in("page-body", "theme-style"));
            rt.frame(0.016);
            tap(&mut rt, "theme-style");
            assert_eq!(rt.state.settings.theme_draft.theme, None);
            assert_eq!(rt.state.settings.theme, Some(super::SEEDS[3]));
            rt.update(|_, tx| tx.scroll_center_in("page-body", "theme-save"));
            rt.frame(0.016);
            tap(&mut rt, "theme-save");
            restored.restore(&rt.state.snapshot());
            assert_eq!(restored.settings.theme, None);
        }
    }

    #[test]
    fn preview_is_discarded_by_back_or_cancel_and_saved_explicitly_on_both_layouts() {
        for width in [393., 1200.] {
            let mut rt = album_runtime(width, 852., 1.);
            rt.update(|s, tx| {
                s.style = Style::Liquid;
                s.settings.theme = Some(super::SEEDS[0]);
                s.settings.glass = Some(65);
                s.sync_playback(1, girabrani_platform::Status::Paused, 8500);
                crate::settings::show_overview(s, tx);
            });
            for exit in ["theme-cancel", "page-back", "theme-save"] {
                rt.update(|s, tx| s.show(Route::Theme, tx));
                rt.frame(0.016);
                assert_eq!(rt.state.settings.theme_draft.style, Style::Liquid);
                assert_eq!(rt.state.settings.theme_draft.theme, Some(super::SEEDS[0]));
                assert_eq!(rt.state.settings.theme_draft.glass, 65);
                tap(&mut rt, "trial-style-1");
                assert_eq!(rt.state.settings.theme_draft.style, Style::Material);
                assert_eq!(rt.state.style, Style::Liquid);
                rt.update(|s, _| {
                    s.settings.theme_draft.theme = None;
                    s.settings.theme_draft.glass = 85;
                });
                rt.frame(0.016);
                tap(&mut rt, exit);
                assert_eq!(rt.state.pages.current(), None);
                if exit != "theme-save" {
                    assert_eq!(rt.state.style, Style::Liquid);
                    assert_eq!(rt.state.settings.theme, Some(super::SEEDS[0]));
                    assert_eq!(rt.state.settings.glass(), 65);
                }
            }
            assert_eq!(rt.state.style, Style::Material);
            assert_eq!(rt.state.settings.theme, None);
            assert_eq!(rt.state.settings.glass(), 85);
            assert_eq!((rt.state.selected, rt.state.player.elapsed()), (1, 8500));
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

//! First-run visuals. The opening turntable uses the Girabrani launcher artwork.
use super::{Color, El, Icon, Layout, Style, col, el, icon, row};
use crate::{art, library};
use std::f32::consts::{FRAC_PI_2, PI};

const NEXT: Icon = Icon {
    name: "welcome-arrow",
    view: 24.,
    body: r#"<path d="M4 12h16M13 5l7 7-7 7" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="2.1" fill="none"/>"#,
};

pub(crate) fn opening_paint() -> El {
    el().absolute(0., 0.)
        .w_full()
        .h_full()
        .linear_gradient(
            PI,
            [
                (0., Color::srgb(0xb72a13)),
                (0.25, Color::srgb(0xff431b)),
                (0.48, Color::srgb(0xff5523)),
                (0.73, Color::srgb(0x501412)),
                (1., Color::srgb(0x200d12)),
            ],
        )
        .inert()
}

fn disc(size: f32) -> El {
    let center = size * 0.5;
    let charcoal = Color::srgb(0x121015);
    let shine = Color::srgb(0xffe6d1);
    let white = Color::WHITE;
    let black = Color::BLACK;
    let ring = |d: f32| {
        el().size(d, d)
            .radius(d / 2.)
            .absolute(center - d / 2., center - d / 2.)
    };
    let mut surface = ring(size)
        .shadow(size * 0.05, size * 0.075, black.alpha(0.52))
        .fill(charcoal)
        .border_gradient(1.6, white.alpha(0.56), black.alpha(0.9))
        .child(ring(size * 0.98).conic_gradient(
            [0.5, 0.5],
            -0.8,
            [
                (0., shine.alpha(0.44)),
                (0.036, white.alpha(0.18)),
                (0.08, black.alpha(0.25)),
                (0.19, black.alpha(0.62)),
                (0.29, white.alpha(0.07)),
                (0.36, black.alpha(0.52)),
                (0.46, shine.alpha(0.16)),
                (0.5, shine.alpha(0.39)),
                (0.535, white.alpha(0.1)),
                (0.66, black.alpha(0.6)),
                (0.78, white.alpha(0.10)),
                (0.9, black.alpha(0.4)),
                (0.96, white.alpha(0.14)),
                (1., shine.alpha(0.44)),
            ],
        ));
    // Wider gaps between bands catch the reflection of the stylus.
    for i in 0..36 {
        let d = size * (0.422 + i as f32 * 0.0154);
        let ink = if i % 9 == 0 {
            white.alpha(0.26)
        } else {
            white.alpha(0.082)
        };
        surface = surface.child(ring(d).border(0.7, ink));
    }
    let label = size * 0.365;
    surface
        .child(
            ring(size * 0.399)
                .fill(charcoal)
                .border(1., white.alpha(0.15)),
        )
        .child(
            ring(label)
                .pixels(art::vinyl())
                .border(1., shine.alpha(0.3)),
        )
        .child(
            ring(size * 0.028)
                .gradient(white, Color::srgb(0x767578))
                .shadow(1., 2., black.alpha(0.76)),
        )
}

// Dimensions are fractions of the deck width. The arm rotates around its bearing.
fn tonearm(size: f32) -> El {
    let steel = |w: f32, h: f32| {
        el().size(w, h).radius(w * 0.24).linear_gradient(
            FRAC_PI_2,
            [
                (0., Color::srgb(0x4c494b)),
                (0.26, Color::srgb(0xe4ddca)),
                (0.45, Color::WHITE),
                (0.8, Color::srgb(0x9e9a98)),
                (1., Color::srgb(0x555459)),
            ],
        )
    };
    let dark = Color::srgb(0x1e1b1c);
    let light = Color::srgb(0xf5ebdf);
    let shadow = Color::BLACK.alpha(0.55);
    let (x, y) = (size * 0.908, size * 0.144);
    let length = size * 0.51;
    let angle = 0.31f32;
    let width = size * 0.062;
    let arm = el()
        .size(width, length)
        .absolute(
            x - width * 0.5 - length * angle.sin() * 0.5,
            y - length * (1. - angle.cos()) * 0.5,
        )
        .rotate(angle)
        .child(
            steel(size * 0.024, length * 0.90)
                .absolute(size * 0.019, 0.)
                .shadow(4., 6., shadow),
        )
        .child(
            el().size(width, size * 0.113)
                .absolute(0., length - size * 0.113)
                .radius(size * 0.012)
                .rotate(0.32)
                .gradient(Color::srgb(0x4c484a), dark)
                .border(1., light.alpha(0.43))
                .shadow(3., 6., shadow)
                .child(
                    el().absolute(size * 0.008, size * 0.087)
                        .size(width - size * 0.016, size * 0.014)
                        .radius(2.)
                        .fill(Color::srgb(0xff532a)),
                ),
        );
    let hub = |d: f32| {
        el().size(d, d)
            .absolute(x - d / 2., y - d / 2.)
            .radius(d / 2.)
    };
    el().absolute(0., 0.)
        .size(size, size)
        .child(arm)
        .child(
            hub(size * 0.121)
                .fill(dark)
                .shadow(3., 8., shadow)
                .border(1., light.alpha(0.5)),
        )
        .child(hub(size * 0.098).conic_gradient(
            [0.5, 0.5],
            -0.2,
            [
                (0., light),
                (0.3, Color::srgb(0x655f60)),
                (0.5, light),
                (0.76, Color::srgb(0x777476)),
                (1., light),
            ],
        ))
        .child(hub(size * 0.058).fill(dark).border(1., Color::BLACK))
        .child(hub(size * 0.022).gradient(light, Color::srgb(0x88868b)))
}

pub(crate) fn turntable(size: f32) -> El {
    let diameter = size * 0.854;
    el().key("welcome-turntable")
        .size(size, size * 0.92)
        .self_center()
        .inert()
        .child(
            el().size(diameter, diameter)
                .absolute(size * 0.027, size * 0.025)
                .child(disc(diameter)),
        )
        .child(tonearm(size))
}

impl Layout {
    pub fn welcome_action(self, label: &str, opening: bool) -> El {
        let (bg, ink) = if opening {
            (Color::srgb(0xfff8ed), Color::srgb(0x251310))
        } else {
            (
                self.accent,
                if self.dark {
                    Color::srgb(0x0c101b)
                } else {
                    Color::WHITE
                },
            )
        };
        let radius = if opening {
            34.
        } else {
            self.style.tokens(self.dark).dock_radius
        };
        row()
            .w_full()
            .min_h(60.)
            .px(22.)
            .py(14.)
            .gap(12.)
            .center_y()
            .radius(radius)
            .fill(bg)
            .press_scale(0.98)
            .press_scale_snap_reduced_motion(true)
            .child(
                self.preference_label(label, 18., 660., ink)
                    .grow(1.)
                    .min_w(0.),
            )
            .child(icon(&NEXT, 24.).color(ink))
    }

    pub fn welcome_title(self, label: &str) -> El {
        let (size, weight) = match self.style {
            Style::Liquid => (34., 750.),
            Style::Material => (32., 570.),
            Style::Miuix => (32., 490.),
        };
        self.preference_label(label, size, weight, self.primary)
            .w_full()
    }

    pub fn welcome_option(self, style: Style, hint: &str) -> El {
        let selected = self.style == style;
        let name = style.tokens(self.dark).name;
        let ink = self.accent;
        let fill = self.surface();
        let radius = match self.style {
            Style::Liquid => 19.,
            Style::Material => 26.,
            Style::Miuix => 14.,
        };
        let mark = el().size(22., 22.).radius(11.).center();
        let mark = if selected {
            mark.fill(ink)
                .child(icon(&super::preferences::CHECK, 15.).color(self.background))
        } else {
            mark.border(1.5, self.secondary.alpha(0.47))
        };
        let text = col()
            .min_w(0.)
            .grow(1.)
            .gap(3.)
            .child(self.preference_label(name, 17., 620., self.primary))
            .child(self.preference_label(hint, 14., 450., self.secondary));
        row()
            .w_full()
            .px(16.)
            .py(12.)
            .min_h(68.)
            .center_y()
            .gap(13.)
            .radius(radius)
            .continuous_corners()
            .fill(if selected { fill.mix(ink, 0.09) } else { fill })
            .border(1.5, ink.alpha(if selected { 1. } else { 0. }))
            .press_scale(0.98)
            .press_scale_snap_reduced_motion(true)
            .children((self.scale <= 1.45).then(|| self.style_sample(style, false)))
            .child(text)
            .child(mark)
    }

    pub fn welcome_folder(self, side: f32, covers: [&'static rune::Pixels; 3]) -> El {
        let w = side * 1.26;
        let radius = self.style.tokens(self.dark).cover_radius.clamp(9., 22.);
        let ink = self.accent;
        let mut folder = el()
            .size(w, side)
            .key("welcome-folder")
            .inert()
            .self_center()
            .child(
                el().absolute(w * 0.04, side * 0.23)
                    .size(w * 0.92, side * 0.71)
                    .radius(radius)
                    .fill(ink.mix(Color::BLACK, 0.28)),
            );
        for (i, pixels) in covers.into_iter().enumerate() {
            let tilt: f32 = [-1., 1., 0.][i];
            let d = side * 0.62;
            folder = folder.child(
                el().size(d, d)
                    .absolute(
                        (w - d) * 0.5 + tilt * side * 0.22,
                        side * (0.01 + 0.07 * tilt.abs()),
                    )
                    .rotate(tilt * 0.22)
                    .radius(radius * 0.65)
                    .pixels(pixels)
                    .border(1., Color::WHITE.alpha(0.35))
                    .shadow(3., 7., Color::BLACK.alpha(0.21)),
            );
        }
        let lip = el()
            .size(w, side * 0.51)
            .absolute(0., side * 0.45)
            .radius(radius)
            .gradient(ink.mix(Color::WHITE, 0.21), ink)
            .border_gradient(1.2, Color::WHITE.alpha(0.6), Color::WHITE.alpha(0.05))
            .shadow(5., 12., ink.alpha(0.24))
            .center()
            .child(icon(&library::NOTE, side * 0.24).color(self.background));
        folder.child(lip)
    }

    #[cfg(any(target_os = "android", target_os = "ios", feature = "capture"))]
    pub fn welcome_source(self, name: &str, hint: &str, symbol: &'static Icon, main: bool) -> El {
        let bg = if main { self.accent } else { self.surface() };
        let ink = if main { self.background } else { self.primary };
        let secondary = if main {
            ink.alpha(0.94)
        } else {
            self.secondary
        };
        let radius = match self.style {
            Style::Liquid => 18.,
            Style::Material => 26.,
            Style::Miuix => 14.,
        };
        let face = el()
            .size(40., 40.)
            .radius(12.)
            .center()
            .fill(if main {
                ink.alpha(0.14)
            } else {
                self.accent.alpha(0.10)
            })
            .child(icon(symbol, 22.).color(if main { ink } else { self.accent }));
        row()
            .w_full()
            .min_h(68.)
            .px(14.)
            .py(13.)
            .gap(12.)
            .center_y()
            .radius(radius)
            .continuous_corners()
            .fill(bg)
            .press_scale(0.98)
            .press_scale_snap_reduced_motion(true)
            .children((self.scale <= 1.45).then_some(face))
            .child(
                col()
                    .min_w(0.)
                    .grow(1.)
                    .gap(4.)
                    .child(self.preference_label(name, 17., 640., ink))
                    .child(self.preference_label(hint, 14., 450., secondary)),
            )
            .children((self.scale <= 1.45).then(|| icon(&library::CHEVRON, 15.).color(secondary)))
    }
}

//! First-run visuals, shared by the welcome flow and the empty library.
use super::{Color, El, Icon, Layout, Style, TextStyle, col, el, icon, row};
use crate::knob::Press;
use crate::{controls, library, player};
use rune::{Beat, Sequence};
use std::f32::consts::PI;

const NEXT: Icon = Icon {
    name: "welcome-arrow",
    view: 24.,
    body: r#"<path d="M4 12h16M13 5l7 7-7 7" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="2.1" fill="none"/>"#,
};

pub(crate) const MARK: Icon = Icon {
    name: "girabrani-record",
    view: 28.,
    body: r#"<path fill="currentColor" fill-rule="evenodd" d="M2.4 20a13 13 0 1 1 24.5-5C18 13 11 15 2.4 20ZM14 9.5a1.8 1.8 0 1 0 0 3.6 1.8 1.8 0 1 0 0-3.6ZM4 22c8-4 15-6.5 22.4-4.5A13 13 0 0 1 4 22Z"/>"#,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tone {
    Cream,
    Accent,
    #[cfg(any(
        target_os = "android",
        target_os = "ios",
        target_env = "ohos",
        feature = "capture"
    ))]
    Ink,
}

/// One id per sleeve, so each cover travels between the screens that show it.
pub(crate) fn sleeve_id(index: usize) -> String {
    format!("welcome-sleeve-{index}")
}

pub(crate) fn wordmark(scale: f32, width: f32) -> El {
    let size = (13. * scale.sqrt()).min(width * 0.030);
    row()
        .gap(8.)
        .center_y()
        .label("Girabrani")
        .child(icon(&MARK, 31.).color(Color::WHITE))
        .child(Layout::panel_text(
            "GIRABRANI",
            TextStyle::new(size, 780.).tracking(size * 0.09),
            Color::WHITE,
        ))
}

pub(crate) fn headline(title: &str, size: f32, ink: Color) -> El {
    let font = TextStyle::new(size, 790.)
        .tracking(-size * 0.055)
        .lh(size * 0.98);
    Layout::panel_text(title, font, ink)
        .w_full()
        .wrap_anywhere()
}

fn light(origin: [f32; 2], radius: [f32; 2], color: Color, strength: f32) -> El {
    el().absolute(0., 0.).w_full().h_full().radial_gradient(
        origin,
        radius,
        [
            (0., color.alpha(strength)),
            (0.44, color.alpha(strength * 0.64)),
            (0.78, color.alpha(strength * 0.13)),
            (1., color.alpha(0.)),
        ],
    )
}

/// The room takes its light from the sleeve in front.
pub(crate) fn stage_paint(artwork: girabrani_themes::Artwork, base: Color, center: f32) -> El {
    let [vivid, bright, dominant] = artwork.vinyl_colors().map(Color::srgb);
    el().absolute(0., 0.)
        .w_full()
        .h_full()
        .inert()
        .fill(base.mix(dominant, 0.08))
        .child(light([0.65, center], [680., 560.], vivid, 0.42))
        .child(light([0.84, center - 0.2], [420., 360.], bright, 0.16))
        .child(
            el().absolute(0., 0.)
                .w_full()
                .h_full()
                .gradient(base.alpha(0.), base.alpha(0.72)),
        )
}

/// Sleeves on a wheel. The one in front faces you and the others lean away edge-on.
/// `turn` is how far a finger has rolled the wheel, in sleeves.
pub(crate) fn crate_wheel(
    [width, height]: [f32; 2],
    side: f32,
    center: f32,
    turn: f32,
    covers: Vec<(isize, usize, &'static rune::Pixels)>,
    [title, artist]: [&str; 2],
) -> El {
    let motion = if turn == 0. {
        rune::Spring::new(0.55, 0.14)
    } else {
        rune::Spring::NONE
    };
    let mut wheel = el().size(width, height).inert().clip_rounded(0.);
    for (slot, index, pixels) in covers {
        let place = slot as f32 + turn;
        let away = place.abs();
        let lean = away.min(1.);
        let drop = lean * side * 0.66 + (away - 1.).max(0.) * side * 0.235;
        let scale = 1. - lean * 0.05 + (away - 1.).max(0.) * 0.035;
        wheel = wheel.child(
            el().key(format!("wheel-{index}"))
                .size(side, side)
                .absolute(
                    (width - side) * 0.5,
                    center - side * 0.5 + place.signum() * drop,
                )
                .scale(scale)
                .scale_motion(motion)
                .perspective(side * 2.6)
                .rotate_x(-place.clamp(-1., 1.) * 1.13)
                .rotate_x_motion(motion)
                .frame_motion(motion)
                .radius(side * 0.035)
                .shadow(18., 40., Color::BLACK.alpha(0.5))
                .child(
                    el().size(side, side)
                        .radius(side * 0.035)
                        .matched(sleeve_id(index))
                        .matched_in_place()
                        .pixels(pixels)
                        .border(1., Color::WHITE.alpha(0.16)),
                )
                .child(
                    el().size(side, side)
                        .absolute(0., 0.)
                        .radius(side * 0.035)
                        .fill(
                            Color::BLACK.alpha((lean * 0.16 + (away - 1.).max(0.) * 0.13).min(0.8)),
                        )
                        .motion(motion),
                )
                .children((slot == 0 && side >= 190.).then(|| {
                    let unit = (side / 340.).clamp(0.78, 1.25);
                    col()
                        .key("sleeve-caption")
                        .absolute(0., 0.)
                        .size(side, side)
                        .radius(side * 0.035)
                        .justify_end()
                        .linear_gradient(
                            PI,
                            [
                                (0., Color::BLACK.alpha(0.)),
                                (0.58, Color::BLACK.alpha(0.)),
                                (1., Color::BLACK.alpha(0.83)),
                            ],
                        )
                        .padding(22. * unit)
                        .gap(3. * unit)
                        .child(crate::label(title, 24. * unit, 690., Color::WHITE).truncate())
                        .child(
                            crate::label(artist, 16. * unit, 490., Color::WHITE.alpha(0.84))
                                .truncate(),
                        )
                })),
        );
    }
    wheel
}

// The pivot is 17% of one arm length below its counterweight.
pub(crate) const ARM_ORIGIN: f32 = 0.17 / 1.17;

pub(crate) fn arm_image(length: f32) -> El {
    el().size(length * 0.2, length * 1.17)
        .child(
            el().absolute(length * 0.085, length * 0.13)
                .size(length * 0.03, length * 0.98)
                .shadow(length * 0.03, length * 0.035, Color::BLACK.alpha(0.65)),
        )
        .child(
            el().absolute(length * 0.025, -length * 0.0175)
                .size(length * 0.15, length * 1.20)
                .pixels(crate::art::tonearm()),
        )
}

pub(crate) fn pivot_image(side: f32) -> El {
    el().size(side, side)
        .radius(side * 0.5)
        .shadow(side * 0.09, side * 0.16, Color::BLACK.alpha(0.55))
        .pixels(crate::art::pivot())
}

impl Layout {
    pub(crate) fn on_accent(self) -> Color {
        if self.dark {
            Color::srgb(0x0c101b)
        } else {
            Color::WHITE
        }
    }

    pub fn welcome_action(self, label: &str, tone: Tone) -> El {
        let (bg, ink) = match tone {
            Tone::Cream => (Color::srgb(0xfff8ed), Color::srgb(0x251310)),
            #[cfg(any(
                target_os = "android",
                target_os = "ios",
                target_env = "ohos",
                feature = "capture"
            ))]
            Tone::Ink => (self.primary, self.background),
            Tone::Accent => (self.accent, self.on_accent()),
        };
        let radius = match self.style {
            Style::Liquid => 16.,
            Style::Material => 28.,
            Style::Miuix => 14.,
        };
        row()
            .w_full()
            .min_h(56.)
            .px(20.)
            .py(14.)
            .gap(12.)
            .center_y()
            .radius(radius)
            .fill(bg)
            .hover_fill(bg.mix(ink, 0.08))
            .press_fill(bg.mix(ink, 0.14))
            .pressed(self, 0.98)
            .press_scale_snap_reduced_motion(true)
            .child(
                self.preference_label(label, 18., 660., ink)
                    .grow(1.)
                    .min_w(0.),
            )
            .child(match tone {
                #[cfg(any(
                    target_os = "android",
                    target_os = "ios",
                    target_env = "ohos",
                    feature = "capture"
                ))]
                Tone::Ink => icon(&controls::PLAYER_PLAY, 24.).color(ink),
                _ => icon(&NEXT, 24.).color(ink),
            })
    }

    /// The arm hangs from its pivot. `angle` turns it clockwise, onto the record.
    pub fn tonearm(self, length: f32, angle: f32, held: bool, idle: bool) -> El {
        const SWAY: &[Beat] = &[
            Beat::new(0.),
            Beat::new(1.6),
            Beat::new(2.1).rotate(0.045),
            Beat::new(2.7),
            Beat::new(4.4),
        ];
        let arm = arm_image(length);
        let arm = if idle {
            arm.sequence(Sequence::new(SWAY).repeating())
        } else {
            arm
        };
        arm.origin(0.5, ARM_ORIGIN)
            .rotate(angle)
            .rotate_motion(if held {
                rune::Spring::NONE
            } else {
                rune::Spring::new(0.36, 0.08)
            })
    }

    pub fn tonearm_base(self, side: f32) -> El {
        pivot_image(side)
    }

    pub fn welcome_title(self, label: &str, width: f32) -> El {
        let (size, weight) = match self.style {
            Style::Liquid => (34., 750.),
            Style::Material => (32., 570.),
            Style::Miuix => (32., 490.),
        };
        self.preference_label(label, (width / 9.).clamp(26., size), weight, self.primary)
            .w_full()
    }

    /// The active step stretches, so its position reads without counting.
    pub fn welcome_progress(self, step: usize, total: usize) -> El {
        let mut dots = row().gap(6.).center();
        for i in 0..total {
            let active = i == step;
            dots = dots.child(
                el().key(format!("welcome-dot-{i}"))
                    .size(if active { 26. } else { 7. }, 7.)
                    .radius(3.5)
                    .fill(self.primary.alpha(match i.cmp(&step) {
                        std::cmp::Ordering::Equal => 1.,
                        std::cmp::Ordering::Less => 0.6,
                        std::cmp::Ordering::Greater => 0.26,
                    }))
                    .motion(rune::Spring::new(0.36, 0.1)),
            );
        }
        dots
    }

    fn option_radius(self) -> f32 {
        match self.style {
            Style::Liquid => 14.,
            Style::Material => 26.,
            Style::Miuix => 14.,
        }
    }

    /// A tray `segment` sets its label beside or below the sample. `None` draws a full row.
    pub fn welcome_option(self, style: Style, hint: &str, segment: Option<bool>) -> El {
        let selected = self.style == style;
        let name = style.tokens(self.dark).name;
        let ink = self.accent;
        let fill = if selected {
            self.accent.alpha(0.13)
        } else {
            self.primary.alpha(0.045)
        };
        let radius = self.option_radius();
        if let Some(beside) = segment {
            // Keep the version number with the design system's name.
            let lines = match style {
                Style::Material => "Material 3\nExpressive",
                Style::Liquid => "Liquid\nGlass",
                Style::Miuix => name,
            };
            return if beside { row() } else { col() }
                .w(0.)
                .grow(1.)
                .min_h(64.)
                .px(5.)
                .py(9.)
                .center()
                .gap(8.)
                .radius(radius)
                .continuous_corners()
                .fill(fill)
                .hover_fill(ink.alpha(0.18))
                .border(1.5, ink.alpha(if selected { 0.72 } else { 0. }))
                .pressed(self, 0.97)
                .press_scale_snap_reduced_motion(true)
                .child(
                    el().size(28., 28.)
                        .center()
                        .child(self.style_sample(style, selected).scale(0.78)),
                )
                .child(
                    self.preference_label(
                        lines,
                        14.,
                        if selected { 680. } else { 560. },
                        self.primary,
                    )
                    .min_h(if beside { 0. } else { 35. * self.scale })
                    .align(if beside {
                        rune::Align::Start
                    } else {
                        rune::Align::Center
                    }),
                );
        }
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
            .fill(fill)
            .hover_fill(ink.alpha(0.18))
            .border(1.5, ink.alpha(if selected { 0.72 } else { 0. }))
            .pressed(self, 0.98)
            .press_scale_snap_reduced_motion(true)
            .children((self.scale <= 1.45).then(|| self.style_sample(style, false)))
            .child(text)
            .child(mark)
    }

    // Scale the group as a whole so the gaps and corners follow the player keys.
    fn welcome_transport(self, width: f32, scale: f32) -> El {
        let tokens = self.tokens().player;
        let (side, play, gap) = match self.style {
            Style::Material => (77., 126., 3.),
            Style::Miuix => (56., Self::TRANSPORT_HEIGHT, 18.),
            Style::Liquid => (tokens.side_size, tokens.play_width, 18.),
        };
        let button = |symbol: &'static Icon, place: usize| {
            let primary = place == 1;
            let size = if primary { play } else { side };
            let (face, ink, glyph) = if self.style == Style::Liquid {
                let key = el().size(size, size).radius(size * 0.5);
                if primary {
                    (key.fill(self.primary), self.background, tokens.play_icon)
                } else {
                    (key, self.primary, 24.)
                }
            } else {
                let (key, ink) = self.player_transport_key(el(), size, place, false, true);
                (key, ink, if primary { 36. } else { 27. })
            };
            face.center().child(icon(symbol, glyph).color(ink))
        };
        let span = 2. * (side + gap) + play;
        let height = Self::TRANSPORT_HEIGHT;
        el().w_full().h(height * scale).child(
            row()
                .absolute((width - span) * 0.5, (scale - 1.) * height * 0.5)
                .size(span, height)
                .scale(scale)
                .center_y()
                .gap(gap)
                .child(button(&controls::SKIP_BACK, 0))
                .child(button(&controls::PLAYER_PLAY, 1))
                .child(button(&controls::SKIP_FORWARD, 2)),
        )
    }

    /// A miniature of the real player. It reads the same tokens and artwork colors.
    pub fn player_card(
        self,
        flight: Option<(usize, bool)>,
        (cover, artwork): (&'static rune::Pixels, girabrani_themes::Artwork),
        player: &player::Player,
        [title, artist]: [&str; 2],
        [w, h]: [f32; 2],
        frame: crate::welcome::Frame,
    ) -> El {
        let full = !frame.wide;
        let colors = self.style.player_colors(artwork, self.dark);
        let tokens = self.tokens().player;
        let k = if full {
            (w / 330.).min(h / 520.).min(1.3)
        } else {
            w / 330.
        };
        let base = Color::srgb(colors.base);
        let l = Self {
            background: base,
            primary: Color::srgb(colors.primary),
            secondary: Color::srgb(colors.secondary),
            accent: Color::srgb(colors.accent),
            scale: 1.,
            metal: false,
            pressed_key: None,
            ..self
        };
        let pad = 22. * k;
        // The sheet's rounded top overlaps the foot of a full-size player.
        let foot = if full { 38. } else { 0. };
        let panel = 206. * k + foot;
        let art_height = h - panel;
        let picture = el()
            .absolute(0., 0.)
            .pixels_fit(cover, rune::SurfaceFit::Fill);
        // Only the player in front takes its cover from outside. The turned ones
        // receive theirs in place, so nothing straightens and snaps on landing.
        let picture = match flight {
            Some((index, front)) => {
                let picture = picture
                    .matched(sleeve_id(index))
                    .matched_motion(rune::Spring::new(0.5, 0.12));
                if front {
                    picture
                } else {
                    picture.matched_in_place()
                }
            }
            None => picture,
        };
        let radius = match self.style {
            Style::Liquid => 38.,
            Style::Material => 32.,
            Style::Miuix => 20.,
        } * if full { 0. } else { k };
        // The cover rounds its own corners because it flies in outside the card's clip.
        let picture = match self.style {
            Style::Liquid => {
                let height = art_height + 34. * k;
                let picture = picture.size(w, height).corners([radius, radius, 0., 0.]);
                let fade = [(0., 1.), (0.62, 1.), (0.84, 0.42), (1., 0.)];
                if frame.layer_masks {
                    picture.mask_linear(PI, fade)
                } else {
                    // The cover sits on a solid color, so painting that color over
                    // it with the inverse opacity gives the same fade on the CPU.
                    picture.child(el().absolute(0., 0.).size(w, height).linear_gradient(
                        PI,
                        fade.map(|(at, opacity)| (at, base.alpha(1. - opacity))),
                    ))
                }
            }
            Style::Material => {
                picture
                    .size(w, art_height)
                    .corners([radius, radius, tokens.radius * 1.3 * k, 0.])
            }
            Style::Miuix => picture
                .size(w, art_height)
                .corners([radius, radius, 0., 0.]),
        };
        let content = w - pad * 2.;
        let info = col()
            .absolute(0., art_height)
            .size(w, panel)
            .px(pad)
            .pt(14. * k)
            .pb(14. * k + foot)
            .justify_between()
            .child(
                col()
                    .gap(2. * k)
                    .child(crate::label(
                        title,
                        tokens.title * 0.82 * k,
                        720.,
                        l.primary,
                    ))
                    .child(crate::label(artist, 14.5 * k, 470., l.secondary)),
            )
            .child(player::rail(l, content, 0.42, player, 0.8))
            .child(l.welcome_transport(content, k));
        el().size(w, h)
            .radius(radius)
            .fill(base)
            .shadow(12., 34., Color::BLACK.alpha(if full { 0. } else { 0.34 }))
            .child(
                el().size(w, h)
                    .absolute(0., 0.)
                    .clip_rounded(radius)
                    .child(picture)
                    .child(info),
            )
            .child(
                el().size(w, h)
                    .absolute(0., 0.)
                    .radius(radius)
                    .border_gradient(
                        1.2,
                        Color::WHITE.alpha(if full { 0. } else { 0.34 }),
                        Color::WHITE.alpha(if full { 0. } else { 0.07 }),
                    ),
            )
    }

    /// Words and controls rise over the stage on one surface.
    pub fn welcome_sheet(self, bottom: f32, width: f32, items: Vec<El>) -> El {
        let radius = match self.style {
            Style::Liquid => 38.,
            Style::Material => 32.,
            Style::Miuix => 24.,
        };
        let sheet = col()
            .w_full()
            .pt(24.)
            .pb(16. + bottom)
            .child(col().w(width).self_center().gap(16.).children(items))
            .corners([radius, radius, 0., 0.])
            .shadow(-6., 36., Color::BLACK.alpha(0.3));
        if self.style == Style::Liquid {
            let sheet = if self.inline_glass {
                sheet.fill(self.background.alpha(0.94))
            } else {
                sheet
                    .fill(self.background.alpha(if self.dark { 0.72 } else { 0.8 }))
                    .backdrop_blur(rune::BackdropBlur::new(26.).saturate(1.7))
            };
            sheet.border_gradient(1., Color::WHITE.alpha(0.3), Color::WHITE.alpha(0.))
        } else {
            sheet.fill(self.background)
        }
    }

    /// The ring around the platter fills as files arrive.
    pub fn platter_ring(self, side: f32, done: Option<f32>) -> El {
        let ring = side * 1.055;
        let edge = done.unwrap_or(0.).clamp(0., 1.);
        let track = Color::WHITE.alpha(if done.is_some() { 0.16 } else { 0. });
        let ink = self.accent.alpha(if done.is_some() { 1. } else { 0. });
        el().size(ring, ring)
            .absolute((side - ring) * 0.5, (side - ring) * 0.5)
            .radius(ring * 0.5)
            .conic_gradient(
                [0.5, 0.5],
                0.,
                [
                    (0., ink),
                    (edge, ink),
                    ((edge + 0.002).min(1.), track),
                    (1., track),
                ],
            )
    }

    pub fn blank_label(self, side: f32, count: Option<(usize, usize)>) -> El {
        let label = el().size(side, side).center().gradient(
            self.accent.mix(Color::WHITE, 0.06),
            self.accent.mix(Color::BLACK, 0.12),
        );
        let ink = self.on_accent();
        match count {
            Some((done, total)) => label.child(
                col()
                    .center()
                    .child(crate::label(&done.to_string(), side * 0.36, 760., ink))
                    .child(crate::label(&format!("/ {total}"), side * 0.14, 600., ink)),
            ),
            None => label.child(icon(&MARK, side * 0.46).color(ink)),
        }
    }

    /// One source control for first run, the library and the file review.
    pub fn music_source(
        self,
        name: &str,
        hint: &str,
        symbol: &'static Icon,
        main: bool,
        tiled: bool,
    ) -> El {
        let radius = match self.style {
            Style::Liquid => 14.,
            Style::Material => 22.,
            Style::Miuix => 16.,
        };
        let accent = self.selection_ink();
        let fill = if main {
            self.accent.alpha(0.13)
        } else {
            self.primary.alpha(0.055)
        };
        let line = row()
            .center_y()
            .role("button")
            .focusable(true)
            .press_on_return()
            .label(name)
            .cursor(rune::Cursor::Pointer)
            .focus_ring(2., 3., self.primary)
            .radius(radius)
            .continuous_corners()
            .fill(fill)
            .hover_fill(self.accent.alpha(0.18))
            .press_fill(self.accent.alpha(0.24))
            .pressed(self, 0.98)
            .press_scale_snap_reduced_motion(true);
        if tiled {
            return line
                .w(0.)
                .grow(1.)
                .min_h(52.)
                .center()
                .px(8.)
                .py(10.)
                .gap(8.)
                .child(icon(symbol, 20.).color(accent))
                .child(
                    self.preference_label(name, 15., 580., self.primary)
                        .min_w(0.)
                        .shrink(),
                );
        }
        let face = el()
            .size(38., 38.)
            .radius(12.)
            .center()
            .fill(if main {
                self.accent
            } else {
                self.accent.alpha(0.1)
            })
            .child(icon(symbol, 21.).color(if main { self.on_accent() } else { accent }));
        let words = col()
            .min_w(0.)
            .grow(1.)
            .gap(3.)
            .child(self.preference_label(name, 16., 620., self.primary))
            .children(
                (!hint.is_empty()).then(|| self.preference_label(hint, 14., 450., self.secondary)),
            );
        line.w_full()
            .min_h(if main { 76. } else { 56. })
            .px(14.)
            .py(11.)
            .gap(12.)
            .children((self.scale <= 1.45).then_some(face))
            .child(words)
            .children(
                (self.scale <= 1.45).then(|| icon(&library::CHEVRON, 16.).color(self.secondary)),
            )
    }
}

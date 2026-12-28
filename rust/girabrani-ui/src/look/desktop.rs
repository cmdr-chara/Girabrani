use super::*;
use crate::knob::Press;

impl Layout {
    pub fn desktop_panel(self, panel: El) -> El {
        let panel = panel.px(12.).py(16.);
        if self.style != Style::Liquid || self.theme.is_some() {
            let plain = Self { tint: None, ..self };
            return panel.fill(match self.style {
                Style::Miuix => plain.home_surface(),
                _ => plain.surface(),
            });
        }
        // The page background spans the whole window. Let its color show
        // through both panels, with a quieter tint near the bottom.
        let background = Color::srgb(if self.dark { 0x121216 } else { 0xf3f3f7 });
        panel.gradient(background.alpha(0.56), background.alpha(0.82))
    }

    pub fn home_wash(self, page: El, cover: usize) -> El {
        if self.style != Style::Liquid || self.theme.is_some() {
            return page;
        }
        self.aura(page, cover, self.home_background())
    }

    /// The cover's color over a page and the panels beside it.
    pub fn aura(self, page: El, cover: usize, bg: Color) -> El {
        if self.style != Style::Liquid || self.theme.is_some() {
            return page;
        }
        let at = self.aura_colors(cover, bg);
        if cfg!(target_os = "android") {
            return page.gradient(at(1.), at(0.5));
        }
        // Eased stops: a straight ramp shows where it ends.
        page.linear_gradient(
            std::f32::consts::PI,
            [
                (0., at(1.)),
                (0.18, at(0.88)),
                (0.38, at(0.72)),
                (0.60, at(0.58)),
                (0.82, at(0.51)),
                (1., at(0.5)),
            ],
        )
    }

    pub(super) fn aura_colors(self, cover: usize, bg: Color) -> impl Fn(f32) -> Color {
        let tint = Color::srgb(crate::art::palette(cover).vinyl_colors()[0]);
        move |share: f32| bg.mix(tint, share * if self.dark { 0.11 } else { 0.12 })
    }

    pub fn album_palette(mut self, id: usize) -> Self {
        if self.style == Style::Miuix {
            return self.home_palette();
        }
        let style = if self.dark {
            self.style
        } else {
            Style::Material
        };
        self.accent = Color::srgb(
            style
                .player_colors(crate::art::palette(id), self.dark)
                .accent,
        );
        self
    }

    /// The colors of a panel about one song: a single surface taken from its cover.
    pub fn song_sheet(self, id: usize) -> Self {
        if self.own_color() {
            return Self {
                background: self.surface(),
                ..self
            };
        }
        let style = if self.dark {
            self.style
        } else {
            Style::Material
        };
        let colors = style.player_colors(crate::art::palette(id), self.dark);
        let background = Color::srgb(colors.top).mix(Color::srgb(colors.base), 0.45);
        Self {
            background,
            tint: Some(background),
            primary: Color::srgb(colors.primary),
            secondary: Color::srgb(colors.secondary),
            accent: Color::srgb(colors.accent),
            ..self
        }
    }

    /// A large shortcut: its icon over its name, lit while it is on.
    pub fn tool_tile(self, button: El, symbol: &'static Icon, name: &str, active: bool) -> El {
        let ink = if active { self.accent } else { self.primary };
        button
            .role("button")
            .focusable(true)
            .press_on_return()
            .label(name)
            .w(0.)
            .grow(1.)
            .min_h(92.)
            .px(4.)
            .py(12.)
            .gap(9.)
            .center()
            .radius(20.)
            .continuous_corners()
            .fill(if active {
                self.accent.alpha(0.20)
            } else {
                self.primary.alpha(0.07)
            })
            .hover_fill(if active {
                self.accent.alpha(0.28)
            } else {
                self.primary.alpha(0.12)
            })
            .pressed(self, 0.97)
            .press_scale_snap_reduced_motion(true)
            .child(super::swapped(symbol, 25.).color(ink))
            .child(
                self.home_label(name, 13., 590., ink)
                    .max_lines(2)
                    .align(rune::Align::Center),
            )
    }

    /// One action on a panel: icon, name and, at the end, its current value.
    pub fn tool_row(self, button: El, symbol: &'static Icon, name: &str, value: &str) -> El {
        let labels = row()
            .w(0.)
            .grow(1.)
            .min_w(0.)
            .flex_wrap()
            .center_y()
            .gap(4.)
            .py(6.)
            .child(
                self.home_label(name, 15.5, 550., self.primary)
                    .min_w(120. * self.scale.min(1.3))
                    .grow(1.),
            )
            .children((!value.is_empty()).then(|| {
                self.home_label(value, 14.5, 480., self.primary.alpha(0.72))
                    .min_w(0.)
                    .shrink()
            }));
        button
            .role("button")
            .focusable(true)
            .press_on_return()
            .label(if value.is_empty() {
                name.to_owned()
            } else {
                format!("{name}, {value}")
            })
            .w_full()
            .min_h(46.)
            .px(12.)
            .gap(14.)
            .center_y()
            .radius(13.)
            .continuous_corners()
            .hover_fill(self.primary.alpha(0.08))
            .press_fill(self.primary.alpha(0.14))
            .child(icon(symbol, 21.).color(self.primary.alpha(0.72)))
            .child(labels)
    }

    /// A command as wide as its name.
    pub fn pill(self, key: &str, name: &str) -> El {
        row()
            .key(key)
            .role("button")
            .focusable(true)
            .press_on_return()
            .label(name)
            .min_h(48.)
            .px(24.)
            .py(10.)
            .center()
            .self_center()
            .radius(24.)
            .fill(self.accent.alpha(0.16))
            .hover_fill(self.accent.alpha(0.24))
            .press_fill(self.accent.alpha(0.30))
            .child(
                self.preference_label(name, 16., 620., self.accent)
                    .align(rune::Align::Center),
            )
    }

    /// A pill for one of a few exclusive choices.
    pub fn tool_chip(self, button: El, name: &str, active: bool) -> El {
        button
            .focusable(true)
            .press_on_return()
            .label(name)
            .h(42.)
            .px(20.)
            .center()
            .radius(21.)
            .fill(if active {
                self.accent
            } else {
                self.primary.alpha(0.08)
            })
            .hover_fill(if active {
                self.accent
            } else {
                self.primary.alpha(0.14)
            })
            .pressed(self, 0.97)
            .press_scale_snap_reduced_motion(true)
            .child(self.home_label(
                name,
                15.,
                610.,
                if active {
                    self.background
                } else {
                    self.primary
                },
            ))
    }

    pub fn album_wash(self, page: El, id: usize) -> El {
        if let Some(tint) = self.tint {
            return page.fill(tint);
        }
        let palette = crate::art::palette(id);
        let colors = Style::Liquid.player_colors(palette, true);
        let bg = self.media_background();
        if self.style == Style::Liquid {
            let tint = Color::srgb(colors.top).mix(Color::srgb(palette.vinyl_colors()[0]), 0.18);
            let top = bg.mix(tint, if self.dark { 0.74 } else { 0.19 });
            return page.linear_gradient(
                std::f32::consts::PI,
                [(0., top), (0.46, bg.mix(top, 0.36)), (0.92, bg), (1., bg)],
            );
        }
        let tint = if self.dark { colors.top } else { colors.accent };
        let strength = if self.style == Style::Material {
            0.48
        } else {
            0.28
        };
        let top = bg.mix(Color::srgb(tint), strength);
        page.gradient(top, bg.mix(top, 0.58))
    }

    pub fn desktop_link(self, title: &str, symbol: &'static Icon, active: bool) -> El {
        self.sidebar_button(title, symbol, active, true)
    }

    // Search and Settings sit outside the scrolling list. The highlight
    // should never sweep across the whole window to reach either of them.
    pub fn desktop_shortcut(self, title: &str, symbol: &'static Icon, active: bool) -> El {
        self.sidebar_button(title, symbol, active, false)
    }

    fn sidebar_button(self, title: &str, symbol: &'static Icon, active: bool, slides: bool) -> El {
        let tint = if active { self.accent } else { self.primary };
        let (radius, weight) = match self.style {
            Style::Liquid => (10., 510.),
            Style::Material => (24., 530.),
            Style::Miuix => (12., 430.),
        };
        let button = row()
            .w_full()
            .min_h(42.)
            .center_y()
            .px(11.)
            .gap(11.)
            .role("button")
            .label(title)
            .focusable(true)
            .a11y_selected(active)
            .radius(radius)
            .hover_fill(if active {
                self.accent.alpha(0.20)
            } else {
                self.primary.alpha(0.065)
            })
            .press_fill(if active {
                self.accent.alpha(0.24)
            } else {
                self.primary.alpha(0.11)
            });
        let button = if !active {
            button
        } else if slides {
            button.child(
                el().key("sidebar-selection")
                    .absolute(0., 0.)
                    .w_full()
                    .h_full()
                    .radius(radius)
                    .fill(self.accent.alpha(0.15))
                    .matched("sidebar-selection")
                    .matched_in_place()
                    .matched_motion(super::PANEL_SWITCH)
                    .inert(),
            )
        } else {
            button.fill(self.accent.alpha(0.15))
        };
        button
            .child(icon(symbol, 19.).color(if active {
                tint
            } else {
                self.primary.alpha(0.82)
            }))
            .child(
                self.home_label(title, 14.5, if active { 660. } else { weight }, tint)
                    .grow(1.)
                    .min_w(0.),
            )
    }
}

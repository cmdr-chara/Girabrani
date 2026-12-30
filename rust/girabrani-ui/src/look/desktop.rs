use super::*;
use crate::knob::Press;

impl Layout {
    pub(crate) fn desktop_frame(self) -> Color {
        if self.own_color() {
            Color::srgb(self.tokens().background)
        } else {
            Color::srgb(if self.dark { 0x18181a } else { 0xeeeeef })
        }
    }

    pub fn desktop_panel(self, panel: El, settings: &crate::settings::Settings) -> El {
        let panel = panel.px(12.).py(16.);
        if self.style == Style::Liquid {
            let frame = self.desktop_frame();
            if !self.glass || settings.glass() == 100 {
                return panel.fill(frame);
            }
            let density = f32::from(settings.glass()) / 100.;
            let bottom = frame.alpha(0.76 + 0.24 * density * density);
            return crate::lens::shifting(panel, self.dark, settings.blur_scale()).child(
                el().absolute(0., 0.)
                    .w_full()
                    .h_full()
                    .gradient(frame, bottom)
                    .paint_order(-1)
                    .inert(),
            );
        }
        if self.glass && settings.glass() < 100 {
            let density = f32::from(settings.glass()) / 100.;
            let tint = Color::srgb(self.tokens().dock.surface);
            let glass = crate::lens::shifting(panel, self.dark, settings.blur_scale());
            let radius = 24.;
            return glass.radius(radius).continuous_corners().child(
                el().absolute(0., 0.)
                    .w_full()
                    .h_full()
                    .radius(radius)
                    .continuous_corners()
                    .fill(tint.alpha(density * density))
                    .paint_order(-1)
                    .inert(),
            );
        }
        let plain = Self { tint: None, ..self };
        panel.fill(match self.style {
            Style::Miuix => plain.home_surface(),
            _ => plain.surface(),
        })
    }

    pub fn home_wash(self, page: El, cover: usize) -> El {
        if self.style != Style::Liquid || self.theme.is_some() {
            return page;
        }
        let [top, bottom] = self.home_colors(cover);
        page.gradient(top, bottom)
    }

    pub(crate) fn home_colors(self, cover: usize) -> [Color; 2] {
        let bg = self.home_background();
        let tint = Color::srgb(crate::art::palette(cover).vinyl_colors()[0]);
        [bg.mix(tint, if self.dark { 0.009 } else { 0.045 }), bg]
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

    pub fn primary_action(self, key: &str, symbol: &'static Icon, label: &str) -> El {
        let ink = self.on_accent();
        row()
            .key(key)
            .role("button")
            .label(label)
            .focusable(true)
            .press_on_return()
            .w_full()
            .min_h(52.)
            .py(10.)
            .center()
            .gap(8.)
            .radius(self.tokens().group_radius.min(26.))
            .fill(self.accent)
            .hover_fill(ink.alpha(0.08))
            .press_fill(ink.alpha(0.14))
            .child(icon(symbol, 22.).color(ink))
            .child(
                self.preference_label(label, 17., 650., ink)
                    .shrink()
                    .min_w(0.),
            )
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

    pub fn desktop_link(self, key: &str, title: &str, symbol: &'static Icon, active: bool) -> El {
        self.sidebar_button(title, symbol, active, true, self.style == Style::Liquid)
            .key(key)
    }

    // Search and Settings sit outside the scrolling list. The highlight
    // should never sweep across the whole window to reach either of them.
    pub fn desktop_shortcut(
        self,
        key: &str,
        title: &str,
        symbol: &'static Icon,
        active: bool,
    ) -> El {
        self.sidebar_button(title, symbol, active, false, self.style == Style::Liquid)
            .key(key)
    }

    pub(crate) fn sidebar_button(
        self,
        title: &str,
        symbol: &'static Icon,
        active: bool,
        slides: bool,
        compact: bool,
    ) -> El {
        let tint = if active { self.accent } else { self.primary };
        let (radius, weight) = match self.style {
            Style::Liquid => (10., 620.),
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
            .press_on_return()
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
            })
            .children((compact || self.style != Style::Liquid).then(|| {
                icon(symbol, 19.).color(if active {
                    tint
                } else {
                    self.primary.alpha(0.82)
                })
            }));
        let button = if compact {
            button.px(0.).center().help(title)
        } else {
            button.child(
                self.home_label(title, 14.5, if active { 660. } else { weight }, tint)
                    .grow(1.)
                    .min_w(0.),
            )
        };
        if !active {
            button
        } else if slides {
            // Append the highlight so the icon and label keep their child slots.
            let face = el()
                .absolute(0., 0.)
                .paint_order(-1)
                .w_full()
                .h_full()
                .radius(radius)
                .fill(self.accent.alpha(if self.glass { 0.12 } else { 0.15 }))
                .key("sidebar-selection")
                .matched("sidebar-selection")
                .matched_in_place()
                .inert();
            button.child(if self.glass {
                face.matched_motion(crate::navigation::DockLens::slide())
            } else {
                face.matched_motion(super::PANEL_SWITCH)
            })
        } else {
            button.fill(self.accent.alpha(0.15))
        }
    }
}

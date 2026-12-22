use super::*;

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
        let tint = Color::srgb(crate::art::palette(cover).vinyl_colors()[0]);
        let bg = self.home_background();
        let top = bg.mix(tint, if self.dark { 0.085 } else { 0.12 });
        page.linear_gradient(std::f32::consts::PI, [(0., top), (0.62, bg), (1., bg)])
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
        let button = if active {
            button.fill(self.accent.alpha(0.15))
        } else {
            button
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

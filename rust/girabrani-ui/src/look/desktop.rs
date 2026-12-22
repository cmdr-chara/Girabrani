use super::*;

impl Layout {
    pub fn desktop_panel(self, panel: El) -> El {
        // The app around a page keeps its own surface, whatever the page's color.
        let plain = Self { tint: None, ..self };
        let background = match self.style {
            Style::Liquid => Color::srgb(if self.dark { 0x101013 } else { 0xf4f4f7 }),
            Style::Material => plain.surface(),
            Style::Miuix => plain.home_surface(),
        };
        panel.fill(background).px(12.).py(16.)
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
        let colors = Style::Liquid.player_colors(crate::art::palette(id), true);
        let bg = self.media_background();
        let tint = if self.dark { colors.top } else { colors.accent };
        let strength = match self.style {
            Style::Liquid => 0.8,
            Style::Material => 0.48,
            Style::Miuix => 0.28,
        };
        let top = bg.mix(Color::srgb(tint), strength);
        page.gradient(top, bg.mix(top, 0.58))
    }

    pub fn desktop_link(self, title: &str, symbol: &'static Icon, active: bool) -> El {
        let tint = if active { self.accent } else { self.primary };
        let (radius, weight) = match self.style {
            Style::Liquid => (13., 560.),
            Style::Material => (24., 530.),
            Style::Miuix => (12., 430.),
        };
        let button = row()
            .w_full()
            .min_h(48.)
            .center_y()
            .px(14.)
            .gap(13.)
            .role("button")
            .label(title)
            .focusable(true)
            .radius(radius)
            .hover_fill(self.primary.alpha(0.085))
            .press_fill(self.accent.alpha(0.19));
        let button = if active {
            button.fill(self.accent.alpha(0.14))
        } else {
            button
        };
        button
            .child(icon(symbol, 20.).color(tint))
            .child(self.home_label(title, 15., weight, tint).grow(1.).min_w(0.))
    }
}

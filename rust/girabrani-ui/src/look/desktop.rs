use super::*;
use crate::desktop::Columns;

impl Layout {
    pub(crate) fn desktop_frame(self) -> Color {
        let neutral = Color::srgb(if self.dark { 0x0d0d10 } else { 0xf6f6f8 });
        if self.own_color() {
            return Color::srgb(self.tokens().background);
        }
        // Keep the frame still when moving between differently colored pages.
        match self.style {
            Style::Material => neutral.mix(Color::srgb(self.tokens().dock.surface), 0.14),
            Style::Liquid | Style::Miuix => neutral,
        }
    }

    pub(crate) fn sidebar_wash(self, [top, bottom]: [Color; 2]) -> El {
        el().key("sidebar-wash")
            .absolute(0., 0.)
            .w_full()
            .h_full()
            .inert()
            .gradient(top, bottom)
            .motion(if self.reduced_motion {
                rune::Spring::NONE
            } else {
                rune::Spring::new(0.52, 0.)
            })
    }

    pub(crate) fn sidebar_radius(self) -> f32 {
        match self.style {
            Style::Material => 11.,
            Style::Miuix => 9.,
            Style::Liquid => 10.,
        }
    }

    pub fn desktop_panel(
        self,
        panel: El,
        settings: &crate::settings::Settings,
        frame: Color,
    ) -> El {
        let panel = panel.px(12.).py(16.);
        if !self.glass || settings.glass() == 100 {
            return panel.fill(frame);
        }
        let density = f32::from(settings.glass()) / 100.;
        let bottom = frame.alpha(0.76 + 0.24 * density * density);
        crate::lens::shifting(panel, self.dark, settings.blur_scale()).child(
            el().absolute(0., 0.)
                .w_full()
                .h_full()
                .gradient(frame, bottom)
                .paint_order(-1)
                .inert(),
        )
    }

    fn wash_stops(self, cover: usize, library: bool) -> Option<[(f32, Color); 4]> {
        if self.style != Style::Liquid || self.own_color() {
            return None;
        }
        let [top, bottom] = self.home_colors(cover);
        // Library has a whole row of different covers under its filters.
        let top = if library { bottom.mix(top, 0.30) } else { top };
        Some([
            (0., top),
            (0.32, bottom.mix(top, 0.42)),
            (0.68, bottom),
            (1., bottom),
        ])
    }

    pub fn home_wash(self, page: El, cover: usize, library: bool) -> El {
        let Some(stops) = self.wash_stops(cover, library) else {
            return page;
        };
        // Keep the tint near the sleeve. The lists below it fade into the
        // same background as Search without blurring a second copy of the art.
        page.linear_gradient(std::f32::consts::PI, stops)
    }

    pub(crate) fn mobile_wash(self, root: El, cover: usize, library: bool, height: f32) -> El {
        let Some([(_, top), (middle, mid), (end, bottom), _]) = self.wash_stops(cover, library)
        else {
            return root;
        };
        // Keep the solid part of the background in the pass clear. Only
        // draw the two intervals in which the gradient actually changes.
        // Both bands meet on the same device-pixel boundary at fractional DPI.
        let [edge, end] =
            [middle, end].map(|t| (height * t * self.pixel_scale).round() / self.pixel_scale);
        let band = |key: &'static str, from: f32, to: f32, a: Color, b: Color| {
            el().key(key)
                .transition(rune::Transition::none())
                .absolute(0., from)
                .w_full()
                .h(to - from)
                .paint_order(-1)
                .gradient(a, b)
                .inert()
        };
        root.fill(bottom)
            .child(band("home-top", 0., edge, top, mid))
            .child(band("home-wash", edge, end, mid, bottom))
    }

    pub(crate) fn home_colors(self, cover: usize) -> [Color; 2] {
        let bg = self.media_background();
        let art = crate::art::palette(cover);
        let tint = Color::srgb(Style::Liquid.player_colors(art, true).top);
        [bg.mix(tint, if self.dark { 0.92 } else { 0.14 }), bg]
    }

    pub fn album_palette(mut self, id: usize) -> Self {
        if !self.own_color() && self.tint.is_none() {
            self.accent = Color::srgb(crate::art::palette(id).surface_colors(self.dark).accent);
        }
        self
    }

    /// Light the heading from the sleeve. The table settles on a neutral
    /// background at a fixed distance, independent of the window height.
    pub(crate) fn desktop_wash(self, page: El, cover: usize, center: f32, radius: [f32; 2]) -> El {
        if self.tint.is_some() || self.own_color() {
            return page.fill(self.media_background());
        }
        let base = if self.dynamic {
            self.media_background()
        } else {
            Color::srgb(if self.dark { 0x121214 } else { 0xfefefe })
        };
        let colors = crate::art::palette(cover).surface_colors(self.dark);
        let light = Color::srgb(colors.top);
        let strength = match self.style {
            Style::Liquid => 1.,
            Style::Material => 0.90,
            Style::Miuix => 0.68,
        };
        page.radial_gradient(
            [center, 0.],
            radius,
            [
                (0., base.mix(light, strength)),
                (0.50, base.mix(light, strength * 0.72)),
                (1., base),
            ],
        )
    }

    pub fn desktop_link(
        self,
        key: &str,
        title: &str,
        symbol: &'static Icon,
        active: bool,
        columns: Columns,
    ) -> El {
        self.sidebar_button(title, Some(symbol), active, true, columns)
            .key(key)
    }

    // Fixed shortcuts stay outside the scrolling selection animation.
    pub fn desktop_shortcut(
        self,
        key: &str,
        title: &str,
        symbol: &'static Icon,
        active: bool,
    ) -> El {
        self.sidebar_button(title, Some(symbol), active, false, Columns::Rail)
            .key(key)
    }

    pub(crate) fn sidebar_button(
        self,
        title: &str,
        symbol: Option<&'static Icon>,
        active: bool,
        slides: bool,
        columns: Columns,
    ) -> El {
        let compact = columns == Columns::Rail;
        let heading = symbol.is_none();
        let tint = if active {
            self.accent
        } else if heading {
            self.secondary
        } else {
            self.primary
        };
        let radius = self.sidebar_radius();
        let button = row()
            .w_full()
            .min_h(if compact { 42. } else { 36. })
            .center_y()
            .px(10.)
            .gap(10.)
            .role("button")
            .label(title)
            .focusable(true)
            .press_on_return()
            .a11y_selected(active)
            .radius(radius)
            .hover_fill(if active {
                self.accent.alpha(0.17)
            } else {
                self.primary.alpha(0.065)
            })
            .press_fill(if active {
                self.accent.alpha(0.22)
            } else {
                self.primary.alpha(0.11)
            })
            .children(symbol.map(|icon_id| {
                icon(icon_id, if compact { 19. } else { 18. }).color(if active {
                    tint
                } else {
                    self.primary.alpha(0.82)
                })
            }));
        let button = if compact {
            button.px(0.).center().help(title)
        } else {
            let (size, weight) = if heading {
                (13., 680.)
            } else {
                (14., if active { 620. } else { 490. })
            };
            button.child(
                self.home_label(title, size, weight, tint)
                    .truncate()
                    .help_when_truncated(title)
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
                .fill(self.accent.alpha(if self.dark { 0.13 } else { 0.11 }))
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

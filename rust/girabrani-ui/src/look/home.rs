use super::*;
use crate::{art, library::CHEVRON, navigation::SETTINGS, pages::STATS};

pub(crate) const SHUFFLE: Icon = Icon {
    name: "home-shuffle",
    view: 24.,
    body: r#"<path d="M3 7h4l10 10h4M3 17h4L17 7h4M18 4l3 3-3 3M18 14l3 3-3 3" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

impl Layout {
    pub fn home_page_title(self, name: &str) -> El {
        let mut font = self.page_font(false);
        if self.style == Style::Miuix {
            font.weight = 400.;
        }
        rune::text(name)
            .font(self.home_font(font))
            .color(self.primary)
            .wrap_anywhere()
    }

    pub(crate) fn home_font(self, font: TextStyle) -> TextStyle {
        if self.custom_font {
            return font;
        }
        let family = match self.style {
            Style::Miuix => rune::Family::Named("MiSans, Roboto, Helvetica Neue"),
            Style::Material => rune::Family::Named("Roboto, Inter"),
            Style::Liquid => rune::Family::Sans,
        };
        font.family(family)
    }

    pub fn home_label(self, name: &str, size: f32, weight: f32, tint: Color) -> El {
        rune::text(name)
            .font(self.home_font(TextStyle::new(size * self.scale, weight)))
            .color(tint)
            .wrap_anywhere()
    }

    pub fn home_palette(mut self) -> Self {
        if self.style == Style::Miuix && self.dark && self.theme.is_none() {
            self.accent = Color::srgb(0xb69aff);
            self.primary = Color::srgb(0xededed);
            self.secondary = Color::srgb(0xa2a2a6);
        }
        self
    }

    pub fn home_background(self) -> Color {
        if self.style == Style::Miuix && self.dark && self.theme.is_none() {
            Color::srgb(0x101010)
        } else {
            self.media_background()
        }
    }

    pub fn home_surface(self) -> Color {
        match self.style {
            Style::Liquid => self.primary.alpha(if self.dark { 0.12 } else { 0.065 }),
            Style::Miuix if self.dark && self.theme.is_none() => Color::srgb(0x212124),
            _ => self.surface(),
        }
    }

    pub fn settings_button(self, button: El) -> El {
        self.action(button, &SETTINGS)
    }

    pub fn home_heading(self, title: El, actions: El, width: f32) -> El {
        if width < 144. + 124. * self.scale {
            return col()
                .key("heading")
                .w_full()
                .px(16.)
                .pb(12.)
                .gap(6.)
                .child(row().w_full().justify_end().child(actions))
                .child(title);
        }
        row()
            .key("heading")
            .w_full()
            .px(16.)
            .pb(16.)
            .gap(8.)
            .center_y()
            .child(title.grow(1.).min_w(0.))
            .child(actions)
    }

    fn home_labels(self, name: &str, detail: &str) -> El {
        let weight = match self.style {
            Style::Liquid => 590.,
            Style::Material => 540.,
            Style::Miuix => 400.,
        };
        col()
            .grow(1.)
            .min_w(0.)
            .gap(1.)
            .child(self.home_label(name, 16., weight, self.primary))
            .child(self.home_label(detail, 14., 400., self.secondary))
    }

    pub fn home_sections(self, width: f32) -> El {
        let gap = if self.wide_home(width) { 28. } else { 24. };
        col().w_full().px(6.).gap(gap)
    }

    pub fn shelf_side(self, width: f32) -> f32 {
        // Leave part of the next cover visible to signal horizontal scrolling.
        let available = (width - 32.).max(96.);
        (available * 0.39 * self.scale)
            .min(available * 0.74)
            .min(168. * self.scale)
    }

    pub fn playlist_action(self, symbol: &'static Icon, label: &str) -> El {
        let (radius, fill) = match self.style {
            Style::Liquid => (16., self.home_surface()),
            Style::Material => (24., self.container()),
            Style::Miuix => (16., self.home_surface()),
        };
        row()
            .min_h(56.)
            .gap(8.)
            .px(12.)
            .py(10.)
            .center_y()
            .radius(radius)
            .fill(fill)
            .role("button")
            .focusable(true)
            .label(label)
            .press_fill(self.accent.alpha(0.13))
            .child(icon(symbol, 22.).color(self.accent))
            .child(
                self.home_label(label, 15., 550., self.primary)
                    .min_w(0.)
                    .grow(1.),
            )
    }

    pub fn listening(self, t: &Strings, width: f32) -> El {
        let compact = width < 300. * self.scale;
        let bars = icon(&STATS, 22.).color(self.accent);
        let glyph = match self.style {
            Style::Material if !compact => el()
                .size(40., 40.)
                .radius(20.)
                .center()
                .fill(self.container())
                .child(bars),
            _ => el().size(32., 40.).center().child(bars),
        };
        let labels = if compact {
            self.home_label(t.listening, 16., 500., self.primary)
                .grow(1.)
                .min_w(0.)
        } else {
            self.home_labels(t.listening, t.listening_hint)
        };
        let line = row()
            .w_full()
            .min_h(if self.style == Style::Miuix { 64. } else { 56. })
            .py(8.)
            .gap(if compact { 8. } else { 16. })
            .center_y()
            .press_fill(self.accent.alpha(0.11))
            .child(glyph)
            .child(labels)
            .child(icon(&CHEVRON, 16.).color(self.secondary));
        match self.style {
            Style::Material => line.px(12.).radius(24.).fill(self.surface()),
            Style::Liquid => col()
                .w_full()
                .child(line.radius(14.))
                .child(self.divider(48.)),
            Style::Miuix => line.radius(16.),
        }
    }

    pub fn home_title(self, name: &str) -> El {
        let (size, weight) = match self.style {
            Style::Liquid => (22., 700.),
            Style::Material => (22., 530.),
            Style::Miuix => (18., 670.),
        };
        self.home_label(name, size, weight, self.primary)
    }

    pub fn home_shelf(self, title: &str, items: El) -> El {
        col()
            .w_full()
            .gap(10.)
            .child(self.home_title(title))
            .child(self.shelf(items))
    }

    pub fn shelf(self, items: El) -> El {
        items
            .w_full()
            .gap(12.)
            .scroll_x()
            .scroll_edge_fade(20.)
            .scroll_mouse_drag(true)
    }

    /// Artwork that melts into the same tint as the page it opens.
    pub fn tall_card(self, name: &str, detail: &str, cover: Option<usize>, width: f32) -> El {
        let side = ((width - 32.) * 0.54).clamp(132., 220.);
        let height = side * 1.34;
        let card = col()
            .size(side, height)
            .clip_rounded(20.)
            .continuous_corners()
            .role("button")
            .focusable(true)
            .press_scale(0.97)
            .press_scale_snap_reduced_motion(true);
        let (card, primary, secondary) = if let Some(id) = cover {
            let colors = art::hero_palette(id).collection_colors(self.dark);
            let base = Color::srgb(colors.base);
            let melt = el()
                .absolute(0., 0.)
                .w_full()
                .h_full()
                .linear_gradient(
                    std::f32::consts::PI,
                    [
                        (0., base.alpha(0.)),
                        (0.42, base.alpha(0.)),
                        (0.60, base.alpha(0.52)),
                        (0.72, base.alpha(0.92)),
                        (0.8, base),
                        (1., base),
                    ],
                )
                .inert();
            let image = el()
                .absolute(0., 0.)
                .size(side, height * 0.8)
                .pixels_fit(art::large(id), rune::SurfaceFit::Fill)
                .inert();
            (
                card.fill(base).child(image).child(melt),
                Color::srgb(colors.primary),
                Color::srgb(colors.secondary),
            )
        } else {
            let glyph = icon(&crate::player::LIST, 44.).color(self.accent);
            let glyph = el()
                .absolute(0., 0.)
                .size(side, height * 0.72)
                .center()
                .child(glyph);
            (
                card.fill(self.home_surface()).child(glyph),
                self.primary,
                self.secondary,
            )
        };
        card.child(el().grow(1.)).child(
            col()
                .w_full()
                .padding(14.)
                .gap(2.)
                .child(self.home_label(name, 20., 700., primary).max_lines(2))
                .child(self.home_label(detail, 14., 450., secondary)),
        )
    }

    pub fn home_cover(self, id: usize, side: f32, title: &str, credit: &str) -> El {
        let radius = self.tokens().cover_radius.min(side * 0.14);
        let art = el()
            .size(side, side)
            .radius(radius)
            .continuous_corners()
            .pixels(art::large(id))
            .border(1., self.primary.alpha(0.08));
        col()
            .w(side)
            .gap(3.)
            .role("button")
            .focusable(true)
            .label(format!("{title}, {credit}"))
            .press_scale(0.97)
            .press_scale_snap_reduced_motion(true)
            .child(art)
            .child(
                self.home_label(title, 16., 610., self.primary)
                    .w_full()
                    .mt(5.)
                    .max_lines(2),
            )
            .child(
                self.home_label(credit, 14., 430., self.secondary)
                    .w_full()
                    .truncate(),
            )
    }

    pub fn featured_track(
        self,
        name: &str,
        artist: &str,
        context: &str,
        cover: usize,
        width: f32,
        action: &'static Icon,
    ) -> El {
        let compact = width < 304. * self.scale;
        let tone = self.style.player_colors(art::palette(cover), self.dark);
        let (radius, size, weight) = match self.style {
            Style::Liquid => (24., 30., 740.),
            Style::Material => (32., 26., 620.),
            Style::Miuix => (20., 23., 600.),
        };
        let base = col()
            .w_full()
            .clip_rounded(radius)
            .continuous_corners()
            .press_scale(0.98)
            .press_scale_snap_reduced_motion(true);
        let ink = Color::srgb(tone.primary);
        let surface = Color::srgb(tone.top);
        let over_art = self.style == Style::Liquid && !compact;
        let (primary, secondary, button) = if over_art {
            (Color::WHITE, Color::WHITE.alpha(0.9), Color::BLACK)
        } else {
            (ink, Color::srgb(tone.secondary), surface)
        };
        let play = el()
            .size(52., 52.)
            .center()
            .radius(if self.style == Style::Material {
                18.
            } else {
                26.
            })
            .fill(primary)
            .child(icon(action, 26.).color(button));
        let title = self
            .home_label(name, if compact { 20. } else { size }, weight, primary)
            .max_lines(2);
        let credit = self.home_label(artist, 16., 480., secondary).max_lines(2);
        let tag = self.home_label(context, 14., 620., primary);
        let art = el()
            .pixels_fit(art::large(cover), rune::SurfaceFit::Fill)
            .inert();
        if self.style == Style::Miuix && !compact {
            return base.fill(surface).padding(12.).child(
                row()
                    .w_full()
                    .gap(12.)
                    .center_y()
                    .child(art.size(100., 100.).radius(12.))
                    .child(
                        col()
                            .grow(1.)
                            .min_w(0.)
                            .gap(4.)
                            .child(tag)
                            .child(title)
                            .child(credit),
                    )
                    .child(play),
            );
        }
        let labels = col().min_w(0.).grow(1.).gap(2.).child(title).child(credit);
        if compact {
            let side = 64.;
            let header = row()
                .w_full()
                .center_y()
                .gap(12.)
                .child(art.size(side, side).radius(12.))
                .child(tag.min_w(0.).grow(1.));
            let info = row().w_full().center_y().gap(12.).child(labels).child(play);
            return base
                .fill(surface)
                .padding(16.)
                .gap(12.)
                .child(header)
                .child(info);
        }
        let info = row().w_full().center_y().gap(16.).child(labels).child(play);
        let height = ((width - 32.) * 0.62).clamp(196., 306.);
        if over_art {
            let scrim = el()
                .absolute(0., 0.)
                .w_full()
                .h_full()
                .linear_gradient(
                    std::f32::consts::PI,
                    [
                        (0., Color::BLACK.alpha(0.74)),
                        (0.16, Color::BLACK.alpha(0.57)),
                        (0.36, Color::BLACK.alpha(0.05)),
                        (0.58, Color::BLACK.alpha(0.52)),
                        (0.78, Color::BLACK.alpha(0.70)),
                        (1., Color::BLACK.alpha(0.88)),
                    ],
                )
                .inert();
            return base
                .min_h(height)
                .padding(20.)
                .child(art.absolute(0., 0.).w_full().h_full())
                .child(scrim)
                .child(tag)
                .child(el().grow(1.).min_h(48.))
                .child(info);
        }
        base.fill(surface)
            .child(art.w_full().h(height * 0.63).clip_rounded(24.))
            .child(
                col()
                    .w_full()
                    .px(20.)
                    .py(16.)
                    .gap(4.)
                    .child(tag)
                    .child(info),
            )
    }

    pub fn shortcuts(self, mut items: Vec<El>, width: f32) -> El {
        if items.len() >= 5 && self.wide_home(width) {
            let mut grid = col().w_full().gap(12.);
            let mut tiles = items.into_iter();
            while tiles.len() > 0 {
                let mut line = row().w_full().gap(12.);
                for _ in 0..3 {
                    let tile = tiles.next().unwrap_or_else(|| el().inert());
                    line = line.child(tile.flex_basis(0.).grow(1.).min_w(0.));
                }
                grid = grid.child(line);
            }
            return grid;
        }
        let two = width >= 320. * self.scale;
        if two && items.len() % 2 == 1 {
            items.push(el().inert());
        }
        search::columns(items, two)
    }

    pub fn shortcut(self, name: &str, covers: &[usize]) -> El {
        let (corner, art_radius, side, inset, weight) = match self.style {
            Style::Liquid => (14., 10., 52., 4., 530.),
            Style::Material => (20., 12., 48., 8., 510.),
            Style::Miuix => (20., 10., 44., 10., 400.),
        };
        let image = self.playlist_art(covers, side, art_radius);
        let tile = row()
            .center_y()
            .gap(10.)
            .padding(inset)
            .pr(10.)
            .min_h(side + 2. * inset)
            .role("button")
            .focusable(true)
            .clip_rounded(corner)
            .press_scale(0.97)
            .press_scale_snap_reduced_motion(true)
            .child(image)
            .child(
                self.home_label(name, 15., weight, self.primary)
                    .grow(1.)
                    .min_w(0.),
            );
        match self.style {
            Style::Material if !covers.is_empty() => {
                let tone = self.style.player_colors(art::palette(covers[0]), self.dark);
                tile.fill(Color::srgb(tone.top).mix(self.surface(), 0.32))
            }
            _ => tile.fill(self.home_surface()),
        }
    }

    fn wide_home(self, width: f32) -> bool {
        width >= 600. * self.scale.max(1.)
    }

    pub fn section_link(self, title: &str) -> El {
        row()
            .w_full()
            .min_h(44.)
            .gap(6.)
            .center_y()
            .focusable(true)
            .role("button")
            .label(title)
            .press_fill(self.primary.alpha(0.06))
            .child(self.home_title(title).min_w(0.))
            .child(icon(&CHEVRON, 16.).color(self.secondary))
    }

    pub fn artist_shortcut(self, name: &str, credit: usize, width: f32) -> El {
        let side = ((width - 68.) / 4.).clamp(72., 116.) * self.scale.min(1.45);
        let radius = if self.style == Style::Material {
            side * 0.32
        } else {
            side / 2.
        };
        col()
            .w(side)
            .gap(8.)
            .role("button")
            .focusable(true)
            .press_scale(0.97)
            .press_scale_snap_reduced_motion(true)
            .child(
                el().size(side, side)
                    .radius(radius)
                    .pixels(art::portrait(credit)),
            )
            .child(
                self.home_label(name, 14., 550., self.primary)
                    .w_full()
                    .align(rune::Align::Center)
                    .max_lines(2),
            )
    }

    fn highlight_link(self, image: El, name: &str, detail: &str) -> El {
        let radius = match self.style {
            Style::Liquid => 16.,
            Style::Material => 24.,
            Style::Miuix => 20.,
        };
        row()
            .flex_basis(0.)
            .grow(1.)
            .min_w(0.)
            .center_y()
            .padding(12.)
            .gap(12.)
            .radius(radius)
            .fill(self.home_surface())
            .hover_fill(self.primary.alpha(0.09))
            .press_fill(self.accent.alpha(0.16))
            .child(image)
            .child(self.home_labels(name, detail))
    }

    pub fn recommendation(
        self,
        kind: &str,
        name: &str,
        image: &rune::Pixels,
        artist: bool,
        width: f32,
    ) -> El {
        if self.wide_home(width) {
            let photo = el()
                .size(48., 48.)
                .radius(if artist { 24. } else { 10. })
                .pixels(image);
            return self.highlight_link(photo, name, kind);
        }
        let side = if self.style == Style::Material {
            64.
        } else {
            56.
        };
        let photo = el()
            .size(side, side)
            .radius(if artist { side / 2. } else { 12. })
            .pixels(image);
        let line = row()
            .w_full()
            .center_y()
            .gap(16.)
            .py(12.)
            .radius(20.)
            .press_fill(self.accent.alpha(0.12))
            .child(photo)
            .child(self.home_labels(name, kind))
            .child(icon(&CHEVRON, 16.).color(self.secondary));
        match self.style {
            Style::Liquid => line,
            Style::Material => line.px(14.).fill(self.home_surface()),
            Style::Miuix => line.px(14.),
        }
    }

    pub fn highlights(self, album: El, artist: El, width: f32) -> El {
        if self.wide_home(width) {
            return row().w_full().gap(12.).child(album).child(artist);
        }
        let group = col().w_full();
        if self.style == Style::Miuix {
            return group
                .radius(22.)
                .continuous_corners()
                .fill(self.home_surface())
                .child(album)
                .child(self.divider(86.))
                .child(artist);
        }
        group.gap(10.).child(album).child(artist)
    }
}

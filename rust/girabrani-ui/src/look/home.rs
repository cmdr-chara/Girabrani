use super::*;
use crate::knob::Press;
use crate::{art, library::CHEVRON, pages::STATS};

// A horizontal fade isolates every shelf into another render pass during
// vertical scrolling. On Android clip the sides and fade the page edges once.
pub(super) const SHELF_FADE: f32 = if cfg!(target_os = "android") { 0. } else { 20. };

pub(crate) const SHUFFLE: Icon = Icon {
    name: "home-shuffle",
    view: 24.,
    body: r#"<path d="M3 7h4l10 10h4M3 17h4L17 7h4M18 4l3 3-3 3M18 14l3 3-3 3" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

/// Pictures answer the pointer quickly and settle without a bounce.
const HOVER: rune::Spring = rune::Spring::new(0.32, 0.);

// A static mark keeps the active song visible without driving an animation on Home.
const PLAYING: Icon = Icon {
    name: "home-playing",
    view: 24.,
    body: r#"<path d="M4.5 9v6m5-11v16m5-13v10m5-7v4" stroke="currentColor" stroke-width="3" stroke-linecap="round"/>"#,
};

impl Layout {
    /// Fade over the viewport instead of isolating each card that crosses
    /// an edge. Only the two gradient opacities change during a scroll.
    #[cfg(target_os = "android")]
    pub fn fade_home_edges(
        self,
        viewport: El,
        cover: usize,
        [top, bottom]: [f32; 2],
        glass_tabs: bool,
        [start, end]: [rune::Live<f32>; 2],
    ) -> El {
        let bg = self.home_background();
        let [above, below] = if self.style == Style::Liquid && self.theme.is_none() {
            self.home_colors(cover)
        } else {
            [bg; 2]
        };
        let header = el()
            .pin(Some(0.), Some(0.), Some(0.), None)
            .h(top)
            .gradient(above, above.alpha(0.))
            .live_opacity(&start)
            .inert();
        let footer = (bottom > 0.).then(|| {
            // Let the cover color show through the floating glass without
            // letting shelf labels compete with the transport and tab labels.
            let edge = bottom.min(24.);
            let tint = below.alpha(if bottom > edge { 0.92 } else { 1. });
            // Keep the mini player legible, but leave colour for the tabs
            // to diffuse at the bottom of the viewport.
            let floor = if glass_tabs { below.alpha(0.42) } else { below };
            col()
                .pin(Some(0.), None, Some(0.), Some(0.))
                .h(bottom)
                .child(el().w_full().h(edge).gradient(below.alpha(0.), tint))
                .child(el().w_full().grow(1.).gradient(tint, floor))
                .live_opacity(&end)
                .inert()
        });
        // Match ScrollFade::strength, including the hard edge at rest.
        let viewport = viewport.scroll_edge_fade(0.).on_scroll_offset(move |pos| {
            start.set((pos.offset[1] / 15.).clamp(0., 1.));
            if bottom > 0. {
                end.set(((pos.max[1] - pos.offset[1]) / 15.).clamp(0., 1.));
            }
        });
        let mut stack = col()
            .w_full()
            .grow(1.)
            .min_h(0.)
            .child(viewport)
            .child(header);
        if let Some(footer) = footer {
            stack = stack.child(footer);
        }
        stack
    }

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

    pub(crate) fn video_title(self, title: &str, size: f32, weight: f32) -> El {
        let label = self.home_label(title, size, weight, self.primary);
        // Use a single face for mixed Japanese and Latin titles on Apple platforms.
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        if !self.custom_font
            && title
                .chars()
                .any(|c| matches!(c, '、'..='ヿ' | '一'..='鿿'))
        {
            let font = TextStyle::new(size * self.scale, weight)
                .family(rune::Family::Named("Hiragino Sans"));
            return label
                .font(font)
                .text_gradient(rune::Gradient::horizontal(self.primary, self.primary));
        }
        label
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
        match self.style {
            Style::Liquid if self.dark && self.theme.is_none() && self.tint.is_none() => {
                self.background
            }
            Style::Miuix if self.dark && self.theme.is_none() => Color::srgb(0x101010),
            _ => self.media_background(),
        }
    }

    pub fn home_surface(self) -> Color {
        match self.style {
            Style::Liquid => self.primary.alpha(if self.dark { 0.12 } else { 0.065 }),
            Style::Miuix if self.dark && self.theme.is_none() => Color::srgb(0x212124),
            _ => self.surface(),
        }
    }

    pub fn home_action(self, button: El, symbol: &'static Icon) -> El {
        if !self.glass {
            return self.action(button, symbol);
        }
        let button = button
            .size(48., 48.)
            .center()
            .radius(24.)
            .fill(Color::TRANSPARENT)
            .press_fill(self.primary.alpha(0.10))
            .press_scale(0.92)
            .press_scale_snap_reduced_motion(true)
            .child(icon(symbol, 24.).color(self.primary));
        self.press_lens(button)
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
        let gap = match self.style {
            // HyperOS spaces its cards evenly instead of leaving air between sections.
            Style::Miuix => 12.,
            Style::Liquid => 20.,
            _ if self.wide_home(width) => 32.,
            _ => 28.,
        };
        col().w_full().px(6.).gap(gap)
    }

    pub fn shelf_side(self, width: f32) -> f32 {
        // Leave part of the next cover visible to signal horizontal scrolling.
        let available = (width - 32.).max(96.);
        // Pixel keeps covers large, HyperOS denser inside its cards.
        let (share, most) = match self.style {
            Style::Liquid => (0.42, 176.),
            Style::Material => (0.45, 184.),
            Style::Miuix => (0.34, 152.),
        };
        (available * share * self.scale)
            .min(available * 0.74)
            .min(most * self.scale)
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
            Style::Liquid => (20., 680.),
            Style::Material => (24., 600.),
            Style::Miuix => (17., 620.),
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
        let items = if self.inline_glass && self.style == Style::Liquid {
            items.on_scroll_offset_state(crate::navigation::DockScroll::follow_motion)
        } else {
            items
        };
        items
            .w_full()
            .gap(12.)
            .scroll_x()
            .scroll_edge_fade(SHELF_FADE)
            .scroll_mouse_drag(true)
    }

    /// Artwork that melts into the same tint as the page it opens.
    pub fn tall_card(
        self,
        name: &str,
        detail: &str,
        cover: Option<(&rune::Pixels, girabrani_themes::Artwork)>,
        width: f32,
        symbol: &'static Icon,
    ) -> El {
        let side = ((width - 32.) * 0.54).clamp(132., 220.);
        let (card, primary, secondary) = self.tall_art(cover, side, symbol);
        card.child(el().grow(1.)).child(
            col()
                .w_full()
                .padding(14.)
                .gap(2.)
                .child(self.home_label(name, 20., 700., primary).max_lines(2))
                .child(self.home_label(detail, 14., 450., secondary)),
        )
    }

    pub fn listening_pick(
        self,
        [title, artist, context]: [&str; 3],
        cover: usize,
        side: f32,
        symbol: &'static Icon,
    ) -> El {
        let art = (art::home_tile(cover), art::palette(cover));
        let (card, primary, secondary) = self.tall_art(Some(art), side, symbol);
        let label = |text: &str, size, weight, color| {
            self.home_label(text, size, weight, color)
                .w_full()
                .truncate()
        };
        card.child(el().grow(1.)).child(
            col()
                .w_full()
                .padding(12.)
                .gap(2.)
                .child(label(context, 12., 550., secondary))
                .child(label(title, 18., 700., primary))
                .child(label(artist, 14., 450., secondary)),
        )
    }

    fn tall_art(
        self,
        cover: Option<(&rune::Pixels, girabrani_themes::Artwork)>,
        side: f32,
        symbol: &'static Icon,
    ) -> (El, Color, Color) {
        let height = side * 1.34;
        let card = col()
            .size(side, height)
            .clip_rounded(20.)
            .continuous_corners()
            .role("button")
            .focusable(true)
            .pressed(self, 0.97)
            .press_scale_snap_reduced_motion(true);
        if let Some((pixels, palette)) = cover {
            let colors = palette.collection_colors(self.dark);
            let base = Color::srgb(colors.base);
            let melt = if cfg!(target_os = "android") {
                el().absolute(0., 0.)
                    .w_full()
                    .h_full()
                    .inert()
                    .child(
                        el().absolute(0., height * 0.44)
                            .size(side, height * 0.30)
                            .gradient(base.alpha(0.), base),
                    )
                    .child(
                        el().absolute(0., height * 0.74)
                            .size(side, height * 0.26)
                            .fill(base),
                    )
            } else {
                el().absolute(0., 0.)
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
                    .inert()
            };
            let image = el()
                .absolute(0., 0.)
                .size(side, height * 0.8)
                .pixels_fit(pixels, rune::SurfaceFit::Fill)
                .inert();
            (
                card.fill(base).child(image).child(melt),
                Color::srgb(colors.primary),
                Color::srgb(colors.secondary),
            )
        } else {
            let glyph = icon(symbol, 44.).color(self.accent);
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
        }
    }

    pub fn home_cover(
        self,
        id: usize,
        side: f32,
        title: &str,
        credit: &str,
        release: Option<usize>,
    ) -> El {
        let radius = self.tokens().cover_radius.min(side * 0.14);
        let base = el().size(side, side);
        let image = self.release_source(el().size(side, side).absolute(0., 0.), release);
        let art = if cfg!(target_os = "android") {
            base.child(
                image
                    .pixels(art::home_tile(id))
                    .radius(radius)
                    .continuous_corners(),
            )
        } else {
            base.clip_rounded(radius).continuous_corners().child(
                image
                    .pixels(art::tile(id))
                    .group_scale(1.05)
                    .group_motion(HOVER, HOVER),
            )
        }
        .child(
            el().size(side, side)
                .absolute(0., 0.)
                .radius(radius)
                .border(1., self.primary.alpha(0.08))
                .inert(),
        );
        self.cover_tile(art, side, title, credit)
    }

    pub fn cover_tile(self, art: El, side: f32, title: &str, credit: &str) -> El {
        col()
            .w(side)
            .hover_group()
            .gap(3.)
            .role("button")
            .focusable(true)
            .label(format!("{title}, {credit}"))
            .pressed(self, 0.97)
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

    /// A soft twelve-sided cookie, from the Material 3 Expressive shape set. The card's
    /// own color covers the corners, so the artwork needs no second texture.
    fn cookie(self, art: El, side: f32, around: Color) -> El {
        let mut path = rune::Path::new()
            .move_to([-1., -1.])
            .line_to([side + 1., -1.])
            .line_to([side + 1., side + 1.])
            .line_to([-1., side + 1.])
            .close();
        let steps = 180;
        for i in 0..steps {
            let turn = -(i as f32) / steps as f32 * std::f32::consts::TAU;
            let r = side * (0.472 + 0.028 * (turn * 9.).cos());
            let point = [side * 0.5 + r * turn.cos(), side * 0.5 + r * turn.sin()];
            path = if i == 0 {
                path.move_to(point)
            } else {
                path.line_to(point)
            };
        }
        art.size(side, side)
            .child(
                el().size(side, side)
                    .absolute(0., 0.)
                    .shape(rune::Shape::new().fill_path_with(
                        &path.close(),
                        rune::FillRule::EvenOdd,
                        around,
                    )),
            )
    }

    /// Liquid Glass uses a shared heading above full-bleed covers.
    /// The other themes include the heading inside the first card.
    pub fn featured_track(
        self,
        [name, artist, context]: [&str; 3],
        cover: usize,
        [width, height]: [f32; 2],
        action: &'static Icon,
        verb: &str,
    ) -> El {
        let compact = width < 260. * self.scale;
        let tone = self.style.player_colors(art::palette(cover), self.dark);
        let ink = Color::srgb(tone.primary);
        let quiet = Color::srgb(tone.secondary);
        let surface = Color::srgb(tone.top);
        let art = |side: f32| {
            el().pixels_fit(
                &art::featured(cover, side * self.pixel_scale),
                rune::SurfaceFit::Fill,
            )
            .inert()
        };
        let horizontal = height == Self::SHORT_FEATURE_HEIGHT;
        let base = if horizontal { row() } else { col() }
            .w(width)
            .min_h(height)
            .pressed(self, 0.98)
            .press_scale_snap_reduced_motion(true);
        let play = |side: f32, radius: f32, fill: Color, tint: Color| {
            el().size(side, side)
                .radius(radius)
                .center()
                .fill(fill)
                .child(icon(action, side * 0.46).color(tint))
        };
        let label = |size: f32, weight: f32, tint: Color| {
            self.home_label(name, if compact { 20. } else { size }, weight, tint)
                .max_lines(2)
        };
        if horizontal {
            let material = self.style == Style::Material;
            let (bg, title, detail) = if material {
                (surface, ink, quiet)
            } else {
                (self.home_surface(), self.primary, self.secondary)
            };
            let side = height - 24.;
            let image = if material {
                self.cookie(art(side), side, surface)
            } else {
                art(side).size(side, side).radius(14.)
            };
            let words = col()
                .w(0.)
                .grow(1.)
                .gap(4.)
                .child(self.home_label(context, 13., 530., detail).truncate())
                .child(label(20., 660., title))
                .child(self.home_label(artist, 14., 460., detail).truncate());
            let cover =
                el().size(side, side).center().child(image).child(
                    play(44., 22., title, bg).absolute((side - 44.) / 2., (side - 44.) / 2.),
                );
            let card = base.center_y().padding(12.).gap(16.).fill(bg);
            return if material {
                card.radius(32.).pl(20.).child(words).child(cover)
            } else {
                card.radius(20.)
                    .continuous_corners()
                    .child(cover)
                    .child(words)
            };
        }
        match self.style {
            Style::Liquid => {
                let shade = Color::srgb(0x08080d).mix(Color::srgb(tone.base), 0.24);
                let caption = col()
                    .grow(1.)
                    .min_w(0.)
                    .gap(2.)
                    .child(
                        self.home_label(name, if compact { 18. } else { 23. }, 720., Color::WHITE)
                            .max_lines(2),
                    )
                    .child(
                        self.home_label(artist, 14., 480., Color::WHITE.alpha(0.84))
                            .truncate(),
                    );
                let inset = if compact { 13. } else { 17. };
                let fade = (height - 60. * self.scale) / height;
                base.h(height)
                    .clip_rounded(18.)
                    .continuous_corners()
                    .fill(shade)
                    .child(art(width.max(height)).absolute(0., 0.).w_full().h_full())
                    .child(
                        el().absolute(0., 0.)
                            .w_full()
                            .h_full()
                            .inert()
                            .linear_gradient(
                                std::f32::consts::PI,
                                [
                                    (0., shade.alpha(0.)),
                                    (fade * 0.45, shade.alpha(0.)),
                                    (fade * 0.82, shade.alpha(0.44)),
                                    (fade, shade.alpha(0.79)),
                                    (1., shade.alpha(0.96)),
                                ],
                            )
                            .radius(18.)
                            .border(1., Color::WHITE.alpha(0.14)),
                    )
                    .child(el().grow(1.))
                    .child(
                        row()
                            .w_full()
                            .px(inset)
                            .pb(inset)
                            .gap(8.)
                            .center_y()
                            .child(caption)
                            .children((width > 160. * self.scale).then(|| {
                                play(36., 18., Color::WHITE.alpha(0.21), Color::WHITE)
                                    .border(1., Color::WHITE.alpha(0.24))
                            })),
                    )
            }
            Style::Material => {
                // Narrow phones drop the glyph, so the label never reaches the artwork.
                let narrow = width < 340. * self.scale;
                let share = if narrow { 0.38 } else { 0.44 };
                let side = (height - 40.).min(width * share).max(96.);
                let words = col()
                    .gap(4.)
                    .child(self.home_label(context, 14., 600., quiet))
                    .child(label(if narrow { 24. } else { 30. }, 640., ink))
                    .child(self.home_label(artist, 16., 460., quiet).max_lines(1));
                let button = row()
                    .min_h(56.)
                    .px(if narrow { 20. } else { 24. })
                    .gap(10.)
                    .center()
                    .radius(28.)
                    .fill(ink)
                    .children((!narrow).then(|| icon(action, 24.).color(surface)))
                    .child(self.home_label(verb, 16., 640., surface).max_lines(1));
                let card = base.radius(36.).fill(surface).padding(20.).gap(16.);
                if compact || self.scale > 1.35 {
                    let side = side.min(140.);
                    return card
                        .child(self.cookie(art(side), side, surface))
                        .child(words)
                        .child(button);
                }
                // Fixed columns, so a title that wraps makes the card taller.
                let column = width - 56. - side;
                card.center().child(
                    row()
                        .w_full()
                        .gap(16.)
                        .center_y()
                        .child(
                            col()
                                .w(column)
                                .gap(18.)
                                .child(words.w(column))
                                .child(row().w(column).child(button.max_w(column))),
                        )
                        .child(self.cookie(art(side), side, surface)),
                )
            }
            Style::Miuix => {
                let card = self.home_surface();
                let side = width - 20.;
                base.radius(20.)
                    .continuous_corners()
                    .fill(card)
                    .padding(10.)
                    .gap(10.)
                    .child(
                        el().child(
                            art(side)
                                .size(side, (height - 86. * self.scale).clamp(84., side))
                                .radius(14.),
                        )
                        .child(
                            play(40., 20., Color::WHITE.alpha(0.94), Color::srgb(0x17181c)).pin(
                                None,
                                None,
                                Some(8.),
                                Some(8.),
                            ),
                        ),
                    )
                    .child(
                        col()
                            .px(4.)
                            .pb(2.)
                            .gap(1.)
                            .child(label(17., 560., self.primary).max_lines(1))
                            .child(
                                self.home_label(artist, 14., 400., self.secondary)
                                    .max_lines(1),
                            ),
                    )
            }
        }
    }

    fn listening_controls(
        mut self,
        face: El,
        verb: &str,
        elapsed: Option<u32>,
        total: u32,
        width: f32,
    ) -> El {
        let controls = row().center_y().gap(12.).pt(10.).child(face).inert();
        let duration = crate::player::time(total);
        let Some(position) = elapsed.filter(|_| total > 0) else {
            return controls
                .child(self.home_label(verb, 15., 620., Color::WHITE))
                .children(
                    (total > 0)
                        .then(|| self.home_label(&duration, 14., 480., Color::WHITE.alpha(0.82))),
                );
        };
        let position = position.min(total);
        let stamp = format!("{} / {duration}", crate::player::time(position));
        // Reserve the action, both gaps and space for two long timestamps.
        let wave = (width - 44. - 24. - 114. * self.scale).clamp(48., 188.);
        self.primary = Color::WHITE;
        self.accent = Color::WHITE;
        controls
            .child(crate::player::progress_wave(
                self,
                wave,
                position as f32 / total as f32,
                0.45,
            ))
            .child(
                self.home_label(&stamp, 13., 550., Color::WHITE)
                    .key("listening-time")
                    .max_lines(1),
            )
    }

    /// Keep the wide card's controls beside the title, clear of the artwork.
    pub fn home_hero(
        self,
        [name, artist, context]: [&str; 3],
        cover: usize,
        [width, height]: [f32; 2],
        (action, verb): (&'static Icon, &str),
        elapsed: Option<u32>,
        total: u32,
    ) -> El {
        let wide = self.wide_home(width + 32.);
        let compact = self.short_home(width + 32., height);
        let stacked = !compact && width < 490. * self.scale.max(1.);
        let inset = if compact {
            12.
        } else if stacked {
            14.
        } else {
            20.
        };
        let side = if compact {
            // The sleeve includes the exposed record. Leave room for the title beside it.
            ((width - inset * 2. - 10.) * 0.34).min(128.)
        } else if stacked {
            ((width - inset * 2.) / 1.76).min((height * 0.2).clamp(132., 176.))
        } else {
            (width * 0.26).min((height * 0.22).clamp(140., 230.))
        };
        let [vivid, light, dark] = art::palette(cover).vinyl_colors().map(Color::srgb);
        let ink = Color::srgb(0x090c16);
        let shade = ink.mix(dark, 0.12);
        let disc = side * 0.97;
        let label = if wide { 44. } else { (disc * 0.36).max(44.) };
        let face = el().size(label, label);
        let face = if wide {
            face.radius(22.).fill(Color::WHITE)
        } else if self.inline_buttons() {
            crate::lens::button(face, label * 0.5, false)
        } else {
            face.radius(label * 0.5)
                .fill(Color::WHITE.mix(light, 0.16))
                .border(3., Color::WHITE.alpha(0.6))
        };
        let face = face
            .center()
            .group_scale(1.08)
            .group_motion(HOVER, HOVER)
            .child(icon(action, label * 0.5).color(ink));
        let jacket = el()
            .absolute(0., 0.)
            .size(side, side)
            .clip_rounded(8.)
            .continuous_corners()
            .shadow(
                if cfg!(target_os = "android") { 3. } else { 6. },
                if cfg!(target_os = "android") { 8. } else { 16. },
                Color::BLACK.alpha(0.35),
            )
            .pixels_fit(
                &art::featured(cover, side * self.pixel_scale),
                rune::SurfaceFit::Fill,
            )
            .child(el().absolute(0., 0.).size(side, side).linear_gradient(
                std::f32::consts::FRAC_PI_2,
                [
                    (0., Color::BLACK.alpha(0.18)),
                    (0.018, Color::WHITE.alpha(0.20)),
                    (0.032, Color::BLACK.alpha(0.12)),
                    (0.042, Color::WHITE.alpha(0.08)),
                    (0.46, Color::WHITE.alpha(0.)),
                ],
            ));
        let sleeve_width = if !self.show_vinyl {
            side
        } else if wide {
            side * 1.44
        } else {
            side * 1.75
        };
        let sleeve = if self.show_vinyl {
            let record = el()
                .absolute(sleeve_width - disc, (side - disc) * 0.5)
                .size(disc, disc)
                .radius(disc * 0.5)
                .shadow(
                    if cfg!(target_os = "android") { 3. } else { 6. },
                    if cfg!(target_os = "android") { 8. } else { 16. },
                    Color::BLACK.alpha(0.35),
                )
                .center()
                .child(
                    el().absolute(0., 0.)
                        .size(disc, disc)
                        .pixels(&art::sleeve_record(cover)),
                )
                .children((!wide).then(|| face.clone()));
            el().size(sleeve_width, side).child(record).child(jacket)
        } else {
            let inset = (side * 0.07).min(12.);
            el().size(side, side)
                .child(jacket)
                .children((!wide).then(|| face.clone().pin(None, None, Some(inset), Some(inset))))
        }
        .inert();
        // Reuse the two shadowed images while scrolling the phone layout.
        // Keep the text outside the texture so glyphs stay pixel-aligned.
        #[cfg(target_os = "android")]
        let sleeve = if stacked || compact {
            sleeve.cache()
        } else {
            sleeve
        };
        let title_size = if compact {
            21.
        } else if stacked {
            26.
        } else if name.chars().count() > 20 {
            30.
        } else {
            42.
        };
        let meta = if wide || compact || total == 0 {
            context.to_owned()
        } else {
            format!("{context}  ·  {}", crate::player::time(total))
        };
        let (name, artist) = crate::player::song_credit(name, artist);
        let mut words = col()
            .min_w(0.)
            .gap(5.)
            .child(
                self.home_label(
                    &meta,
                    if compact { 13. } else { 14. },
                    560.,
                    Color::WHITE.alpha(0.94),
                )
                .max_lines(2),
            )
            .child(
                self.home_label(name, title_size, 760., Color::WHITE)
                    .max_lines(2),
            )
            .child(
                self.home_label(&artist, 16., 490., Color::WHITE.alpha(0.88))
                    .max_lines(1),
            );
        let gap = if compact || stacked { 10. } else { 16. };
        if wide {
            let available = width - 2. * inset - gap - sleeve_width;
            words = words.child(self.listening_controls(face, verb, elapsed, total, available));
        }
        let layout = if stacked {
            col().center().child(sleeve).child(words.w_full())
        } else {
            row().center_y().child(words.w(0.).grow(1.)).child(sleeve)
        };
        let card = layout.w(width).gap(gap).padding(inset);
        let card = if cfg!(target_os = "android") {
            card.radius(24.)
        } else {
            card.clip_rounded(24.)
        };
        let card = card
            .continuous_corners()
            .hover_group()
            .pressed(self, 0.985)
            .press_scale_snap_reduced_motion(true);
        if wide {
            // The light follows the jacket, even with the record tucked away.
            let center = 1. - (inset + sleeve_width - side * 0.5) / width;
            // Reserve the brightest part for the sleeve. Limit luminance under
            // the white credits and clock even when the album is mostly white.
            let ambient = vivid.mix(shade, 0.62);
            let ambient = Color::BLACK.mix(ambient, 0.14 / ambient.luminance().max(0.14));
            card.radial_gradient(
                [center, 0.76],
                [width * 0.78, side * 1.5],
                [
                    (0., light.mix(vivid, 0.32)),
                    (0.22, ambient),
                    (0.75, shade.mix(ambient, 0.22)),
                    (1., shade),
                ],
            )
        } else if cfg!(target_os = "android") && stacked {
            card.gradient(vivid.mix(ink, 0.45), shade)
        } else {
            card.linear_gradient(
                if stacked {
                    std::f32::consts::PI
                } else {
                    std::f32::consts::FRAC_PI_2
                },
                if stacked {
                    [
                        (0., vivid.mix(ink, 0.45)),
                        (0.58, shade.mix(vivid, 0.04)),
                        (1., shade),
                    ]
                } else {
                    [
                        (0., shade),
                        (0.52, shade.mix(vivid, 0.045)),
                        (1., vivid.mix(ink, 0.35)),
                    ]
                },
            )
        }
    }

    /// HyperOS places shelves inside cards on a gray page. The others sit on the page.
    pub fn shelf_card(self, shelf: El) -> El {
        if self.style != Style::Miuix {
            return shelf;
        }
        shelf
            .padding(14.)
            .radius(20.)
            .continuous_corners()
            .fill(self.home_surface())
    }

    /// One of the two small widgets beside the featured song on HyperOS.
    pub fn home_widget(self, kind: &str, name: &str, image: &rune::Pixels, round: bool) -> El {
        row()
            .w_full()
            .grow(1.)
            .min_h(0.)
            .center_y()
            .padding(12.)
            .gap(12.)
            .radius(20.)
            .continuous_corners()
            .fill(self.home_surface())
            .hover_fill(self.primary.alpha(0.05))
            .pressed(self, 0.97)
            .press_scale_snap_reduced_motion(true)
            .child(
                el().size(46., 46.)
                    .radius(if round { 23. } else { 12. })
                    .pixels(image),
            )
            .child(
                col()
                    .grow(1.)
                    .min_w(0.)
                    .gap(1.)
                    .child(self.home_label(name, 15., 540., self.primary).max_lines(2))
                    .child(
                        self.home_label(kind, 13., 400., self.secondary)
                            .max_lines(1),
                    ),
            )
    }

    /// Recent songs beside the featured one, when a window has room for both.
    pub fn quick_picks(self, title: &str, rows: Vec<El>) -> El {
        let list = col().w_full().grow(1.).justify_between().children(rows);
        let panel = col()
            .h_full()
            .gap(8.)
            .child(self.home_title(title))
            .child(list);
        match self.style {
            Style::Liquid => panel,
            Style::Material => panel.padding(18.).radius(36.).fill(self.surface()),
            Style::Miuix => panel
                .padding(16.)
                .radius(20.)
                .continuous_corners()
                .fill(self.home_surface()),
        }
    }

    pub fn quick_pick(
        self,
        id: usize,
        title: &str,
        credit: &str,
        current: Option<girabrani_platform::Status>,
        side: f32,
    ) -> El {
        let (song, artists) = crate::player::song_credit(title, credit);
        let radius = match self.style {
            Style::Liquid => 9.,
            Style::Material => 16.,
            Style::Miuix => 10.,
        };
        let tint = if current.is_some() {
            self.accent
        } else {
            self.primary
        };
        let overlay = el()
            .size(side, side)
            .absolute(0., 0.)
            .center()
            .fill(Color::BLACK.alpha(0.52))
            .inert();
        let overlay = if let Some(status) = current {
            let symbol = if status.active() {
                &PLAYING
            } else {
                &crate::controls::PAUSE
            };
            overlay
                .key("recent-current")
                .child(icon(symbol, 22.).color(Color::WHITE))
        } else {
            overlay
                .group_opacity(0., 1.)
                .group_motion(HOVER, HOVER)
                .child(icon(&crate::controls::PLAY, 22.).color(Color::WHITE))
        };
        row()
            .w_full()
            .center_y()
            .gap(10.)
            .padding(5.)
            .radius(radius + 5.)
            .role("button")
            .a11y_selected(current.is_some())
            .focusable(true)
            .label(format!("{title}, {credit}"))
            .hover_fill(self.primary.alpha(0.06))
            .press_fill(self.accent.alpha(0.14))
            .hover_group()
            .pressed(self, 0.985)
            .press_scale_snap_reduced_motion(true)
            .child(if cfg!(target_os = "android") {
                el().size(side, side)
                    .child(
                        el().size(side, side)
                            .absolute(0., 0.)
                            .radius(radius)
                            .pixels(art::home_tile(id)),
                    )
                    .child(overlay.radius(radius))
            } else {
                el().size(side, side)
                    .clip_rounded(radius)
                    .child(
                        el().size(side, side)
                            .absolute(0., 0.)
                            .pixels(art::home_tile(id)),
                    )
                    .child(overlay)
            })
            .child(
                col()
                    .grow(1.)
                    .min_w(0.)
                    .gap(2.)
                    .child(self.home_label(song, 16., 590., tint).max_lines(1))
                    .child(
                        self.home_label(&artists, 14., 430., self.secondary)
                            .max_lines(1),
                    ),
            )
    }

    pub fn shortcuts(self, mut items: Vec<El>, width: f32) -> El {
        if items.len() >= 3 && self.wide_home(width) {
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
        self.image_shortcut(
            name,
            covers.first().map(|&id| art::palette(id)),
            |side, radius| self.playlist_art(covers, side, radius),
        )
    }

    pub fn image_shortcut(
        self,
        name: &str,
        palette: Option<girabrani_themes::Artwork>,
        image: impl FnOnce(f32, f32) -> El,
    ) -> El {
        let (corner, art_radius, side, inset, weight) = match self.style {
            Style::Liquid => (14., 10., 52., 4., 530.),
            Style::Material => (20., 12., 48., 8., 510.),
            Style::Miuix => (20., 10., 44., 10., 400.),
        };
        let image = image(side, art_radius);
        let tile = row()
            .center_y()
            .gap(10.)
            .padding(inset)
            .pr(10.)
            .min_h(side + 2. * inset)
            .role("button")
            .focusable(true)
            .radius(corner)
            .pressed(self, 0.97)
            .press_scale_snap_reduced_motion(true)
            .child(image)
            .child(
                self.home_label(name, 15., weight, self.primary)
                    .grow(1.)
                    .min_w(0.),
            );
        match (self.style, palette) {
            (Style::Material, Some(palette)) => {
                let tone = self.style.player_colors(palette, self.dark);
                tile.fill(Color::srgb(tone.top).mix(self.surface(), 0.32))
            }
            _ => tile.fill(self.home_surface()),
        }
    }

    pub fn wide_home(self, width: f32) -> bool {
        width >= 600. * self.scale.max(1.)
    }

    pub const SHORT_FEATURE_HEIGHT: f32 = 112.;

    pub fn short_home(self, width: f32, height: f32) -> bool {
        width < 522. && height < 720. && self.scale <= 1.1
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

    pub fn artist_side(self, width: f32) -> f32 {
        ((width - 68.) / 4.).clamp(72., 116.) * self.scale.min(1.45)
    }

    pub fn artist_shortcut(self, name: &str, credit: usize, width: f32) -> El {
        let side = self.artist_side(width);
        let radius = if self.style == Style::Material {
            side * 0.32
        } else {
            side / 2.
        };
        let photo = el().size(side, side).pixels(art::portrait_tile(credit));
        let photo = if cfg!(target_os = "android") {
            photo.radius(radius)
        } else {
            el().size(side, side).clip_rounded(radius).child(
                photo
                    .absolute(0., 0.)
                    .group_scale(1.06)
                    .group_motion(HOVER, HOVER),
            )
        };
        col()
            .w(side)
            .gap(8.)
            .hover_group()
            .role("button")
            .focusable(true)
            .pressed(self, 0.97)
            .press_scale_snap_reduced_motion(true)
            .child(photo)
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
        let artwork = |photo: El| {
            if artist {
                photo
            } else {
                photo.key("featured-art")
            }
        };
        if self.wide_home(width) {
            let photo = el()
                .size(48., 48.)
                .radius(if artist { 24. } else { 10. })
                .pixels(image);
            return self.highlight_link(artwork(photo), name, kind);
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
            .child(artwork(photo))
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

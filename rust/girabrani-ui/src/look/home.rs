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
pub(super) const PLAYING: Icon = Icon {
    name: "home-playing",
    view: 24.,
    body: r#"<path d="M4.5 9v6m5-11v16m5-13v10m5-7v4" stroke="currentColor" stroke-width="3" stroke-linecap="round"/>"#,
};

impl Layout {
    /// Short labels above the artwork title. Keep long, localized labels in
    /// sentence case when the column is narrow or text has been enlarged.
    pub(crate) fn context_label(self, label: &str, tint: Color, width: Option<f32>) -> El {
        let fits = width.is_none_or(|w| label.chars().count() as f32 * 8.6 * self.scale <= w);
        let text = if !fits || self.scale > 1.35 || self.style == Style::Miuix {
            self.home_label(label, 13., 560., tint)
        } else {
            let size = 11.5 * self.scale;
            let font = TextStyle::new(size, 690.).tracking(size * 0.095);
            Self::panel_text(&label.to_uppercase(), self.home_font(font), tint)
        };
        if width.is_some() {
            text.truncate()
        } else {
            text.wrap_anywhere()
        }
    }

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
        let bg = self.media_background();
        let [above, below] = if self.style == Style::Liquid && !self.own_color() {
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
            let edge = bottom.min(36.);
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

    pub fn home_surface(self) -> Color {
        match self.style {
            Style::Liquid => self.primary.alpha(if self.dark { 0.12 } else { 0.065 }),
            _ => self.surface(),
        }
    }

    pub(super) fn home_control(self) -> Color {
        self.surface()
            .mix(self.accent, if self.dark { 0.055 } else { 0.12 })
    }

    pub fn home_action(self, button: El, symbol: &'static Icon) -> El {
        let button = button.press_on_return();
        if self.style == Style::Material {
            let face = self.home_control();
            return button
                .size(ACTION_TARGET, ACTION_TARGET)
                .center()
                .radius(18.)
                .fill(face)
                .hover_fill(face.mix(self.accent, 0.12))
                .press_fill(face.mix(self.accent, 0.20))
                .pressed(self, 0.91)
                .press_scale_snap_reduced_motion(true)
                .child(icon(symbol, ACTION_ICON).color(self.accent));
        }
        if self.style == Style::Miuix {
            return button
                .size(ACTION_TARGET, ACTION_TARGET)
                .center()
                .radius(24.)
                .fill(self.surface())
                .border_gradient(0.8, self.primary.alpha(0.10), self.primary.alpha(0.02))
                .hover_fill(self.surface().mix(self.primary, 0.06))
                .pressed(self, 0.92)
                .press_scale_snap_reduced_motion(true)
                .child(icon(symbol, 22.).color(self.primary));
        }
        if !self.glass || self.metal {
            return self.action(button, symbol);
        }
        let button = button
            .size(ACTION_TARGET, ACTION_TARGET)
            .center()
            .radius(24.)
            .fill(Color::TRANSPARENT)
            .press_fill(self.primary.alpha(0.10))
            .press_scale(0.92)
            .press_scale_snap_reduced_motion(true)
            .child(icon(symbol, ACTION_ICON).color(self.primary));
        self.press_lens(button)
    }

    pub fn home_heading(self, title: El, actions: El, width: f32) -> El {
        if width < 148. + 160. * self.scale {
            return col()
                .key("heading")
                .w_full()
                .px(PAGE_INSET)
                .pb(12.)
                .gap(6.)
                .child(row().w_full().justify_end().child(actions))
                .child(title);
        }
        row()
            .key("heading")
            .w_full()
            .px(PAGE_INSET)
            .pb(12.)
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
            Style::Miuix if width < 360. => TILE_GAP,
            Style::Miuix => 18.,
            _ if self.wide_content(width) => 28.,
            _ => 22.,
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
        let (radius, fill, tint) = match self.style {
            Style::Liquid => (12., self.primary.alpha(0.055), self.accent),
            Style::Material => (24., self.home_control(), self.accent),
            Style::Miuix => (18., self.home_surface(), self.accent),
        };
        let button = row()
            .min_h(ACTION_TARGET)
            .gap(8.)
            .px(12.)
            .py(10.)
            .center_y()
            .radius(radius)
            .fill(fill)
            .role("button")
            .focusable(true)
            .label(label)
            .press_on_return()
            .hover_fill(self.primary.alpha(0.09))
            .press_fill(self.accent.alpha(0.13))
            .child(icon(symbol, 22.).color(tint))
            .child(
                self.home_label(label, 15., 550., self.primary)
                    .min_w(0.)
                    .grow(1.),
            );
        match self.style {
            Style::Miuix => button
                .continuous_corners()
                .pressed(self, 0.95)
                .press_scale_snap_reduced_motion(true),
            Style::Material => button
                .pressed(self, 0.97)
                .press_scale_snap_reduced_motion(true),
            Style::Liquid => button,
        }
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
        rune::text(name)
            .font(self.home_font(self.section_font()))
            .color(self.primary)
            .wrap_anywhere()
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
            let colors = palette.surface_colors(self.dark);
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

    /// Mask the corners with the surrounding color to get the Material
    /// scalloped shape without allocating a second texture.
    pub(super) fn cookie(self, art: El, side: f32, around: Color) -> El {
        let mut path = rune::Path::new()
            .move_to([-1., -1.])
            .line_to([side + 1., -1.])
            .line_to([side + 1., side + 1.])
            .line_to([-1., side + 1.])
            .close();
        // A pair of cubic arcs per petal keeps the edge smooth at any size.
        let point = |step: usize| {
            let angle = -(step as f32) * std::f32::consts::PI / 10.;
            let (y, x) = angle.sin_cos();
            let radius = if step.is_multiple_of(2) { 0.50 } else { 0.44 };
            let at = |t: f32| {
                [
                    side * (0.5 + radius * x + t * y),
                    side * (0.5 + radius * y - t * x),
                ]
            };
            (at(-0.055), at(0.), at(0.055))
        };
        let (_, start, mut control) = point(0);
        path = path.move_to(start);
        for step in 1..=20 {
            let (before, end, after) = point(step);
            path = path.cubic_to(control, before, end);
            control = after;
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

    /// One listening card on every device. Its available column, including
    /// the user's text scale, decides when to stack the artwork above the text.
    pub fn home_hero(
        self,
        [name, artist, context]: [&str; 3],
        cover: usize,
        [width, height]: [f32; 2],
        (action, verb): (&'static Icon, &str),
        elapsed: Option<u32>,
        total: u32,
    ) -> El {
        let scale = self.scale.max(1.);
        let short = self.short_home(width + 2. * PAGE_INSET, height) || height < 460.;
        let stacked = width < 268. * scale && !short;
        let roomy = width >= 480. * scale;
        let material = self.style == Style::Material;
        let vinyl = self.show_vinyl && !material;
        let reach = if vinyl { 1.26 } else { 1. };
        let side = if stacked {
            (width / reach).min(140.)
        } else if short {
            (width * 0.4 / reach).min(96.)
        } else {
            (width * 0.46 / reach).min((height * 0.25).clamp(128., 216.))
        };
        let span = reach * side;
        let gap = if roomy { 20. } else { TILE_GAP };
        let text_width = if stacked {
            width
        } else {
            (width - span - gap).max(0.)
        };
        // The featured song can differ from the one playing in the dock.
        let accent = if self.style == Style::Liquid && !self.own_color() {
            self.album_palette(cover).accent
        } else {
            self.accent
        };
        let primary = self.primary;
        let secondary = self.secondary;
        let tokens = self.tokens();
        let card = if stacked {
            col().center()
        } else {
            row().center_y()
        }
        .w(width)
        .min_h(if short { 104. } else { 168. })
        .py(if short { 4. } else { 8. })
        .gap(gap)
        .radius(tokens.group_radius)
        .hover_group()
        .pressed(self, 0.985)
        .press_scale_snap_reduced_motion(true);
        let image = el().size(side, side).pixels_fit(
            &art::featured(cover, side * self.pixel_scale),
            rune::SurfaceFit::Fill,
        );
        let jacket = if material {
            self.cookie(image, side, self.media_background())
        } else {
            let radius = self.sleeve_radius(side).min(24.);
            image.clip_rounded(radius).continuous_corners().shadow(
                4.,
                12.,
                Color::BLACK.alpha(0.16),
            )
        };
        let mut sleeve = self
            .record_sleeve(jacket, cover, side, span)
            .key("listening-art");
        let (name, artist) = crate::player::song_credit(name, artist);
        let title_size = if short {
            20.
        } else if roomy && name.chars().count() <= 20 {
            38.
        } else {
            28.
        };
        let (size, weight, context_ink) = match self.style {
            Style::Liquid => (title_size, 710., accent),
            Style::Material => (
                title_size
                    + if short || text_width < 164. * scale {
                        0.
                    } else {
                        4.
                    },
                730.,
                accent.mix(primary, 0.24),
            ),
            Style::Miuix => (title_size, 550., secondary),
        };
        let title_font = TextStyle::new(size * self.scale, weight);
        let mut words = col()
            .w(text_width)
            .min_w(0.)
            .gap(4.)
            .child(
                self.context_label(context, context_ink, Some(text_width))
                    .pb(3.),
            )
            .child(
                Self::panel_text(name, self.home_font(title_font), primary)
                    .wrap_anywhere()
                    .key("listening-title")
                    .max_lines(2),
            )
            .child(self.home_label(&artist, 16., 440., secondary).truncate());
        if short {
            let offset = (side - ACTION_TARGET) / 2.;
            sleeve = sleeve.child(
                self.listening_button(action, accent)
                    .absolute(offset, offset),
            );
        } else {
            words = words.child(self.listening_controls(
                (action, verb),
                accent,
                text_width,
                elapsed,
                total,
            ));
        }
        #[cfg(target_os = "android")]
        let sleeve = sleeve.cache();
        card.child(sleeve).child(words)
    }

    fn listening_button(self, action: &'static Icon, accent: Color) -> El {
        el().key("listening-action")
            .size(ACTION_TARGET, ACTION_TARGET)
            .radius(ACTION_TARGET / 2.)
            .fill(accent)
            .center()
            .group_scale(1.05)
            .group_motion(HOVER, HOVER)
            .child(icon(action, ACTION_ICON).color(playback_ink(accent)))
            .inert()
    }

    /// The entire card is one accessible button. Its control shows either
    /// the configured action or the saved position for this song.
    fn listening_controls(
        self,
        (action, verb): (&'static Icon, &str),
        accent: Color,
        text_width: f32,
        elapsed: Option<u32>,
        total: u32,
    ) -> El {
        let scale = self.scale.max(1.);
        let compact = text_width < 164. * scale;
        let primary = self.primary;
        let secondary = self.secondary;
        let stamp = elapsed.filter(|_| total > 0).map(|position| {
            let mut stamp = crate::player::time(position.min(total));
            let stamp_width = if total >= 3600 { 140. } else { 88. } * scale;
            let padding = if self.style == Style::Material {
                32.
            } else {
                TILE_GAP
            };
            if text_width - ACTION_TARGET - padding >= stamp_width {
                stamp.push_str(" / ");
                stamp.push_str(&crate::player::time(total));
            }
            stamp
        });
        let label = |tint| {
            if let Some(stamp) = &stamp {
                self.home_label(stamp, 14., 480., tint)
                    .key("listening-time")
            } else {
                let name = self.home_label(verb, 15., 620., tint);
                if self.style != Style::Liquid {
                    // The configured track action may read “Aggiungi alla coda”.
                    // Let the button grow vertically for a long localized verb.
                    return name.min_w(0.).align(rune::Align::Center);
                }
                name
            }
            .min_w(0.)
            .truncate()
        };
        let controls = match self.style {
            Style::Liquid => {
                let mut detail = label(if stamp.is_some() { secondary } else { primary });
                if let Some(position) = elapsed
                    && total > 0
                    && text_width >= (ACTION_TARGET + TILE_GAP) + 72. * scale
                {
                    // This is the saved position of the featured track. It can
                    // differ from the current track in the transport.
                    let width = (text_width - ACTION_TARGET - TILE_GAP).min(124. * scale);
                    let fraction = position.min(total) as f32 / total as f32;
                    detail = col().w(width).gap(6.).child(detail).child(
                        el().w_full()
                            .h(3.)
                            .radius(1.5)
                            .fill(accent.alpha(0.19))
                            .child(el().w(width * fraction).h(3.).radius(1.5).fill(accent)),
                    );
                }
                row()
                    .w_full()
                    .center_y()
                    .gap(TILE_GAP)
                    .child(self.listening_button(action, accent))
                    .child(detail)
            }
            Style::Material => {
                let ink = playback_ink(accent);
                let glyph = icon(action, if compact { 23. } else { 27. }).color(ink);
                let key = row()
                    .key("listening-action")
                    .center()
                    .min_h(52.)
                    .min_w(ACTION_TARGET)
                    .max_w(text_width.min(196. * scale))
                    .group_scale(1.03)
                    .group_motion(HOVER, HOVER)
                    .fill(accent)
                    .child(glyph);
                if stamp.is_some() {
                    row()
                        .gap(4.)
                        .center_y()
                        .child(
                            key.w(if compact { 48. } else { 56. })
                                .corners([26., 9., 9., 26.]),
                        )
                        .child(
                            el().min_h(52.)
                                .px(if compact { 8. } else { 12. })
                                .min_w(0.)
                                .center()
                                .corners([9., 26., 26., 9.])
                                .fill(self.home_control())
                                .child(label(primary)),
                        )
                } else {
                    key.radius(26.)
                        .px(if compact { 9. } else { 18. })
                        .py(5.)
                        .gap(if compact { 5. } else { 8. })
                        .child(label(ink))
                }
            }
            Style::Miuix => {
                let face = self.primary.alpha(if self.dark { 0.11 } else { 0.065 });
                row()
                    .key("listening-action")
                    .min_h(ACTION_TARGET)
                    .max_w(text_width.min(164. * scale))
                    .px(if compact { 9. } else { 15. })
                    .py(4.)
                    .gap(if compact { 5. } else { 8. })
                    .center()
                    .radius(24.)
                    .fill(face)
                    .border_gradient(
                        1.,
                        Color::WHITE.alpha(if self.dark { 0.18 } else { 0.92 }),
                        self.primary.alpha(0.05),
                    )
                    .shadow(2., 8., Color::BLACK.alpha(0.08))
                    .group_scale(1.03)
                    .group_motion(HOVER, HOVER)
                    .child(icon(action, 22.).color(primary))
                    .child(label(primary))
            }
        };
        controls.mt(8.).inert()
    }

    pub fn shelf_card_inset(self) -> f32 {
        if self.style == Style::Miuix { 14. } else { 0. }
    }

    pub fn shelf_card(self, shelf: El) -> El {
        let inset = self.shelf_card_inset();
        if inset == 0. {
            return shelf;
        }
        shelf
            .padding(inset)
            .radius(20.)
            .continuous_corners()
            .fill(self.home_surface())
    }

    pub(crate) fn playing_badge(self, side: f32, status: girabrani_platform::Status) -> El {
        let symbol = if status.active() {
            &PLAYING
        } else {
            &crate::controls::PAUSE
        };
        el().key("recent-current")
            .size(side, side)
            .absolute(0., 0.)
            .radius(self.tokens().cover_radius.min(side * 0.14))
            .center()
            .fill(Color::BLACK.alpha(0.52))
            .child(icon(symbol, 22.).color(Color::WHITE))
            .inert()
    }

    pub fn quick_pick(
        self,
        id: usize,
        title: &str,
        credit: &str,
        current: Option<girabrani_platform::Status>,
        caption: Option<&str>,
    ) -> El {
        let side = 44.;
        let (song, artists) = crate::player::song_credit(title, credit);
        let radius = self.tokens().cover_radius;
        let tint = if current.is_some() {
            self.accent
        } else {
            self.primary
        };
        let overlay = if let Some(status) = current {
            self.playing_badge(side, status)
        } else if caption.is_some() {
            el().inert()
        } else {
            el().size(side, side)
                .absolute(0., 0.)
                .center()
                .fill(Color::BLACK.alpha(0.52))
                .inert()
                .group_opacity(0., 1.)
                .group_motion(HOVER, HOVER)
                .child(icon(&crate::controls::PLAY, 22.).color(Color::WHITE))
        };
        row()
            .w_full()
            .center_y()
            .gap(TILE_GAP)
            .padding(4.)
            .radius(radius + 4.)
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
                    .children(caption.map(|name| {
                        self.home_label(name, 13., 500., self.secondary)
                            .max_lines(1)
                    }))
                    .child(self.home_label(song, 16., 550., tint).max_lines(1))
                    .child(
                        self.home_label(&artists, 14., 430., self.secondary)
                            .max_lines(1),
                    ),
            )
    }

    pub fn shortcuts(self, mut items: Vec<El>, width: f32) -> El {
        if items.len() >= 3 && self.wide_content(width) {
            return Self::tile_grid(items, 3, TILE_GAP);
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

    /// Keep a Material portrait recognizable from the shelf to the results.
    pub(super) fn artist_corners(credit: usize, side: f32) -> [f32; 4] {
        let radius = side / 2.;
        let small = side * 0.18;
        match credit % 4 {
            0 => [radius, radius, small, small],
            1 => [small, radius, small, radius],
            2 => [radius; 4],
            _ => [radius, small, radius, small],
        }
    }

    pub fn artist_shortcut(self, name: &str, credit: usize, width: f32) -> El {
        let side = self.artist_side(width);
        let radius = side / 2.;
        let image = el().size(side, side).pixels(art::portrait_tile(credit));
        let photo = if self.style == Style::Material {
            let corners = Self::artist_corners(credit, side);
            if cfg!(target_os = "android") {
                image.corners(corners)
            } else {
                el().size(side, side).clip_corners(corners).child(
                    image
                        .absolute(0., 0.)
                        .group_scale(1.06)
                        .group_motion(HOVER, HOVER),
                )
            }
        } else if cfg!(target_os = "android") {
            image.radius(radius)
        } else {
            el().size(side, side).clip_rounded(radius).child(
                image
                    .absolute(0., 0.)
                    .group_scale(1.06)
                    .group_motion(HOVER, HOVER),
            )
        };
        let photo = if self.style == Style::Miuix {
            photo.radius(radius).border_gradient(
                1.,
                Color::WHITE.alpha(0.35),
                self.primary.alpha(0.06),
            )
        } else {
            photo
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
        if self.wide_content(width) {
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
        if self.style == Style::Material {
            let wide = self.wide_content(width);
            let line = if wide { 2 } else { 1 };
            let pair = if wide { row() } else { col() };
            let corners = |index| {
                Place {
                    index,
                    count: 2,
                    line,
                }
                .corners(26., 8.)
            };
            return pair
                .w_full()
                .gap(4.)
                .child(album.corners(corners(0)).fill(self.container()))
                .child(artist.corners(corners(1)).fill(self.expressive_secondary()));
        }
        if self.wide_content(width) {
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

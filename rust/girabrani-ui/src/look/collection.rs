use super::*;
use crate::knob::Press;
use crate::{art, library::CHEVRON, player::LIST, settings::ArtworkStyle};

pub(crate) enum PlaylistTile {
    Playlist,
    Folder,
    Picker(bool),
}

pub(crate) const PIN: Icon = Icon {
    name: "collection-pin",
    view: 24.,
    body: r#"<path fill="currentColor" d="M9 3.5h6q1 0 .6 1l-1 2.5v4l2.6 2.6q.6 .9-.4 .9H7.2q-1 0-.4-.9L9.4 11V7l-1-2.5Q8 3.5 9 3.5Z"/><path stroke="currentColor" stroke-width="2" stroke-linecap="round" d="M12 14.5v6"/>"#,
};

/// A collection's title as its page shows it: the name, in its chosen font, or a logo.
pub struct Heading<'a> {
    pub name: &'a str,
    pub font: Option<rune::Family>,
    pub logo: Option<(&'a crate::pages::design::Logo, f32, bool)>,
    pub centered: bool,
    pub credit: Option<&'a str>,
    pub credit_font: Option<rune::Family>,
    pub credit_effect: title::Effect,
    pub effect: title::Effect,
    pub active: Option<&'a crate::State>,
}

impl Heading<'_> {
    pub fn is_custom(&self) -> bool {
        self.font.is_some()
            || self.logo.is_some()
            || self.centered
            || self.credit.is_some()
            || self.effect != title::Effect::Still
    }
}

pub(crate) const EDIT: Icon = Icon {
    name: "edit-artwork",
    view: 24.,
    body: r#"<path d="M4 16 16 4a2.8 2.8 0 0 1 4 4L8 20l-5 1z M14 6l4 4" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round"/>"#,
};

impl Layout {
    pub fn shade_status_bar(self, root: El, top: f32) -> El {
        if top <= 0. {
            return root;
        }
        let shade = if self.dark {
            Color::BLACK
        } else {
            Color::WHITE
        };
        root.child(
            el().absolute(0., 0.)
                .w_full()
                .h(top * 1.5)
                .linear_gradient(
                    std::f32::consts::PI,
                    [
                        (0., shade.alpha(0.64)),
                        (0.42, shade.alpha(0.48)),
                        (1., shade.alpha(0.)),
                    ],
                )
                .inert(),
        )
    }

    pub fn media_row(self, title: &str, subtitle: Option<&str>, leading: El) -> El {
        let mut labels = col()
            .gap(2.)
            .min_w(0.)
            .grow(1.)
            .child(self.preference_label(title, 17., 420., self.primary));
        if let Some(subtitle) = subtitle {
            labels = labels.child(self.preference_label(subtitle, 15., 400., self.secondary));
        }
        row()
            .w_full()
            .center_y()
            .py(10.)
            .gap(14.)
            .min_h(64.)
            .press_fill(self.accent.alpha(0.12))
            .role("button")
            .focusable(true)
            .label(subtitle.map_or_else(|| title.to_owned(), |sub| format!("{title}, {sub}")))
            .child(leading)
            .child(labels)
    }

    pub fn shelf_tile(self, title: &str, detail: Option<&str>, image: El, side: f32) -> El {
        let mut tile = col()
            .w(side)
            .gap(4.)
            .role("button")
            .focusable(true)
            .label(title)
            .pressed(self, 0.97)
            .press_scale_snap_reduced_motion(true)
            .child(image)
            .child(self.preference_label(title, 16., 540., self.primary));
        if let Some(value) = detail {
            tile = tile.child(self.preference_label(value, 14., 400., self.secondary));
        }
        tile
    }

    /// One grid for imported albums and the sample album on wide screens.
    /// Additional columns keep covers no larger than the front sleeve on the shelf.
    pub fn album_grid(self, width: f32) -> (usize, f32) {
        // Leave the two 20pt page insets, adding back the last 14pt column gap.
        let span = width - 40. + 14.;
        let columns = if self.wide_content(width) {
            (span / (212. * self.scale.max(1.) + 14.)).ceil()
        } else {
            ((width - 22.) / (150. * self.scale)).floor()
        }
        .max(1.);
        (columns as usize, (span / columns - 14.).max(ACTION_TARGET))
    }

    pub fn collection_tile_width(self, width: f32) -> f32 {
        if self.wide_content(width) {
            return self.album_grid(width).1;
        }
        if width < 300. * self.scale {
            (width - 40.).max(ACTION_TARGET)
        } else {
            (width - 54.) / 2.
        }
    }

    pub fn album_tile(self, cover: usize, artist: &str, side: f32) -> El {
        let image = el()
            .size(side, side)
            .radius(self.tokens().cover_radius)
            .pixels(art::tile(cover));
        self.shelf_tile(crate::library::ALBUM_TITLE, Some(artist), image, side)
    }

    pub fn playlist_art(self, covers: &[usize], side: f32, radius: f32) -> El {
        let square = col().size(side, side).radius(radius);
        match covers {
            [] => square
                .center()
                .fill(self.accent.alpha(0.10))
                .child(icon(&LIST, side * 0.46).color(self.accent)),
            [first, second, third, fourth, ..] => {
                let half = side / 2.;
                let tile = |id, corners| {
                    let pixels = if side >= 144. {
                        art::tile(id)
                    } else {
                        art::sleeve(id)
                    };
                    el().size(half, half).corners(corners).pixels(pixels)
                };
                square
                    .child(
                        row()
                            .child(tile(*first, [radius, 0., 0., 0.]))
                            .child(tile(*second, [0., radius, 0., 0.])),
                    )
                    .child(
                        row()
                            .child(tile(*third, [0., 0., 0., radius]))
                            .child(tile(*fourth, [0., 0., radius, 0.])),
                    )
            }
            [first, ..] if side >= 144. => square.pixels(art::tile(*first)),
            [first, ..] => square.pixels(art::large(*first)),
        }
    }

    fn folder_art(self, covers: &[usize], side: f32, radius: f32) -> El {
        let front = side * 0.79;
        let mut stack = el().size(side, side);
        for (i, id) in covers.iter().take(3).enumerate().rev() {
            let shift = i as f32 * side * 0.077;
            stack = stack.child(
                self.playlist_art(&[*id], front, radius)
                    .absolute(side * 0.025 + shift, side * 0.18 - shift)
                    .border(1., self.background.alpha(0.65))
                    .inert(),
            );
        }
        let badge = (side * 0.28).max(23.);
        stack.child(
            el().size(badge, badge)
                .absolute(side - badge, side - badge)
                .radius(badge * 0.35)
                .fill(self.accent)
                .center()
                .child(icon(&crate::pages::FOLDER, badge * 0.57).color(playback_ink(self.accent)))
                .inert(),
        )
    }

    pub fn playlist_tile(
        self,
        title: &str,
        detail: &str,
        covers: &[usize],
        kind: PlaylistTile,
        grid_side: Option<f32>,
    ) -> El {
        let art = |side, radius| match kind {
            PlaylistTile::Folder if !covers.is_empty() => self.folder_art(covers, side, radius),
            PlaylistTile::Folder => el()
                .size(side, side)
                .radius(radius)
                .center()
                .fill(self.accent.alpha(0.10))
                .child(icon(&crate::pages::FOLDER, side * 0.46).color(self.accent)),
            _ => self.playlist_art(covers, side, radius),
        };
        if self.style != Style::Material
            && let Some(side) = grid_side
        {
            let radius = self.sleeve_radius(side);
            let image =
                art(side, radius).children((!matches!(kind, PlaylistTile::Folder)).then(|| {
                    el().absolute(0., 0.)
                        .size(side, side)
                        .radius(radius)
                        .border_gradient(0.8, self.primary.alpha(0.16), self.primary.alpha(0.04))
                        .inert()
                }));
            // Reuse the full-resolution composite while the grid scrolls.
            // Keep the labels outside so their glyphs stay aligned to pixels.
            #[cfg(target_os = "android")]
            let image = if side * self.pixel_scale <= 512. {
                image.cache()
            } else {
                image
            };
            return self
                .cover_tile(image, side, title, detail)
                .press_on_return();
        }
        let marker = match kind {
            PlaylistTile::Picker(value) => self.radio(value),
            _ => icon(&CHEVRON, 16.).color(self.secondary),
        };
        let labels = col()
            .gap(4.)
            .min_w(0.)
            .child(self.preference_label(title, 18., 620., self.primary))
            .child(self.preference_label(detail, 14., 460., self.secondary));
        let line = row().center_y().gap(12.);
        let tile = match self.style {
            Style::Liquid => line
                .px(12.)
                .py(10.)
                .child(art(80., 12.))
                .child(labels.grow(1.))
                .child(marker),
            Style::Material => match grid_side {
                Some(side) => col()
                    .padding(12.)
                    .gap(12.)
                    .child(art(side, 24.))
                    .child(line.w_full().child(labels.grow(1.)).child(marker)),
                None => line
                    .padding(12.)
                    .child(art(72., 20.))
                    .child(labels.grow(1.))
                    .child(marker),
            },
            Style::Miuix => line
                .px(14.)
                .py(10.)
                .child(art(56., 12.))
                .child(labels.grow(1.))
                .child(marker),
        };
        let tile = if self.style == Style::Liquid {
            tile.hover_fill(self.primary.alpha(0.06))
        } else {
            tile.fill(self.surface())
        };
        tile.radius(self.tokens().group_radius)
            .press_fill(self.accent.alpha(0.12))
            .focusable(true)
            .press_on_return()
            .label(format!("{title}, {detail}"))
    }

    pub fn playlist_grid(self, width: f32, count: usize) -> Option<(usize, f32)> {
        // The page has already applied its gutters. Resolve both the grid
        // and the cover size from the remaining column, even on desktop.
        let scale = self.scale.max(1.);
        let pad = match self.style {
            Style::Liquid | Style::Miuix if width >= 324. * scale => 0.,
            Style::Material if width >= 354. * scale => 24.,
            _ => return None,
        };
        if count <= 1 && !self.wide_content(width) {
            return None;
        }
        let columns = (width / (236. * scale)).round().max(2.) as usize;
        let cell = (width + TILE_GAP) / columns as f32 - TILE_GAP;
        Some((columns, cell - pad))
    }

    pub fn playlist_tiles(self, items: Vec<El>, columns: usize) -> El {
        if self.style == Style::Miuix && columns == 1 {
            return self.preference_group(items, 82.);
        }
        if columns == 1 {
            return search::columns(items, false);
        }
        Self::tile_grid(items, columns, 20.)
    }

    pub fn collection_edit(self, edit: El) -> El {
        self.action(edit, &EDIT)
    }

    /// Keep a full row of touch targets for the five stars even on small screens.
    pub fn track_header(
        self,
        id: usize,
        title: &str,
        artist: &str,
        width: f32,
        mut rating: Option<El>,
    ) -> El {
        let (side, radius) = match self.style {
            Style::Liquid => (84., 16.),
            Style::Material => (88., 22.),
            Style::Miuix => (76., 16.),
        };
        let gap = 14.;
        let room = width - side - gap;
        let art = el()
            .size(side, side)
            .clip_rounded(radius)
            .continuous_corners()
            .pixels(art::tile(id));
        let title = self.preference_label(title, 22., 660., self.primary);
        let artist = self.preference_label(artist, 16., 470., self.secondary);
        if room < 124. * self.scale {
            return col()
                .w_full()
                .center()
                .gap(4.)
                .child(art)
                .child(title.pt(6.).align(rune::Align::Center))
                .child(artist.align(rune::Align::Center))
                .children(rating);
        }
        let mut labels = col().min_w(0.).grow(1.).gap(3.).child(title).child(artist);
        if room >= 5. * ACTION_TARGET {
            labels = labels.children(rating.take().map(|stars| stars.max_w(270.)));
        }
        let header = row().w_full().gap(gap).center_y().child(art).child(labels);
        match rating {
            Some(stars) => col().w_full().gap(4.).child(header).child(stars),
            None => header,
        }
    }

    pub fn track_sidebar(self, id: usize, title: &str, artist: &str, side: f32) -> El {
        col()
            .w(side)
            .gap(4.)
            .child(
                el().size(side, side)
                    .clip_rounded(22.)
                    .continuous_corners()
                    .shadow(8., 26., Color::BLACK.alpha(0.30))
                    .pixels(art::tile(id)),
            )
            .child(
                self.home_label(title, 25., 720., self.primary)
                    .max_lines(2)
                    .pt(16.),
            )
            .child(
                self.home_label(artist, 16., 490., self.primary.alpha(0.68))
                    .max_lines(2),
            )
    }

    pub(crate) fn release_image(self, image: El, cover: usize, source: Option<usize>) -> El {
        if girabrani_library::local_count() == 0 && source.is_some() {
            return self.album_image(image, art::large(cover));
        }
        let image = image.pixels_fit(art::tile(cover), rune::SurfaceFit::Fill);
        Self::match_release(image, source)
    }

    fn match_release(image: El, source: Option<usize>) -> El {
        if let Some(index) = source {
            image
                .matched(format!("release-art-{index}"))
                .matched_motion(rune::Curve::tween(0.26, rune::Easing::EASE_IN_OUT))
        } else {
            image
        }
    }

    /// The collection stays mounted under the album, so its sleeve never
    /// unmounts for a matched flight. Capture its actual scrolled bounds instead.
    pub(crate) fn release_source(self, image: El, source: Option<usize>) -> El {
        let Some(index) = source else { return image };
        image.key(format!("sleeve-{index}"))
    }

    pub fn album_image(self, image: El, cover: &rune::Pixels) -> El {
        image
            .key("release-art")
            .matched("release-art")
            .matched_motion(rune::Curve::tween(0.26, rune::Easing::EASE_IN_OUT))
            .pixels_fit(cover, rune::SurfaceFit::Fill)
    }

    /// Full-bleed Liquid albums continue the bottom of the sleeve into the track list.
    /// An explicit appearance or page tint takes precedence over the sleeve.
    pub fn release_palette(self, s: &crate::State, id: usize) -> Self {
        let style = s.settings.artwork;
        if self.style != Style::Liquid || self.own_color() || style == ArtworkStyle::Square {
            return self.mobile_album_palette(id, style);
        }
        let edge = self
            .style
            .sheet_colors(art::hero_palette(id), self.dark, true);
        let background = Color::srgb(edge.base);
        let accent = Color::srgb(edge.accent);
        let dark = accent.luminance() > background.luminance();
        if s.settings.dark.is_some_and(|forced| forced != dark) {
            return self.mobile_album_palette(id, style);
        }
        let primary = if dark { Color::WHITE } else { Color::BLACK };
        Self {
            dark,
            background,
            primary,
            // Rune mixes in linear light. Dark text needs less of a pale sleeve
            // to keep small durations and credits readable.
            secondary: primary.mix(background, if dark { 0.32 } else { 0.12 }),
            accent,
            ..self
        }
    }

    pub fn mobile_album_palette(self, id: usize, style: ArtworkStyle) -> Self {
        if self.own_color() || style == ArtworkStyle::Square {
            return Self {
                background: self.media_background(),
                ..self.album_palette(id)
            };
        }
        let colors = art::palette(id).surface_colors(self.dark);
        let background = Color::srgb(colors.base);
        let strength = match self.style {
            Style::Liquid => 0.86,
            Style::Material => 0.78,
            Style::Miuix => 0.56,
        };
        Self {
            background: self.media_background().mix(background, strength),
            accent: Color::srgb(colors.accent),
            primary: Color::srgb(colors.primary),
            secondary: Color::srgb(colors.secondary),
            ..self
        }
    }

    /// Fills the page with the chosen color. Light and dark surfaces follow the ink on it.
    pub fn tinted(self, color: u32) -> Self {
        let colors = girabrani_themes::PlayerColors::filled(color);
        let background = Color::srgb(colors.base);
        Self {
            tint: Some(background),
            background,
            dark: colors.primary == 0xffffff,
            primary: Color::srgb(colors.primary),
            secondary: Color::srgb(colors.secondary),
            accent: Color::srgb(colors.accent),
            ..self
        }
    }

    pub fn album_back(self, t: &Strings) -> El {
        let symbol = if self.style == Style::Liquid {
            &BACK
        } else {
            &ARROW
        };
        self.cover_action("back", symbol, t.back)
    }

    pub fn cover_action(self, key: &'static str, symbol: &'static Icon, name: &str) -> El {
        let button = el()
            .key(key)
            .role("button")
            .focusable(true)
            .label(name)
            .size(48., 48.)
            .center();
        if self.inline_lenses() {
            return self.press_lens(button).child(
                self.cover_face(40.)
                    .child(icon(symbol, 22.).color(self.primary)),
            );
        }
        button
            .press_scale(if self.glass {
                self.glass_press(40.)
            } else {
                0.9
            })
            .press_scale_snap_reduced_motion(true)
            .child(
                self.cover_face(if self.glass { 40. } else { 36. })
                    .child(icon(symbol, 22.).color(self.primary)),
            )
    }

    /// A round button face that lets the artwork below bend through it.
    pub fn cover_face(self, side: f32) -> El {
        let face = el().size(side, side).center();
        if self.inline_lenses() {
            let glass = self.button_face(face, side / 2.);
            return if self.metal {
                super::metal::rim(glass, side / 2.)
            } else {
                glass
            };
        }
        if self.glass {
            // Artwork can call for light symbols in the light theme too.
            let dark = self.primary.luminance() > 0.4;
            // Covers can be brighter than any page, so these symbols need dense glass.
            self.glass_face(face, dark, side / 2., true, 1.)
        } else {
            face.radius(side / 2.).fill(self.background.alpha(0.88))
        }
    }

    pub fn album_banner(
        self,
        id: usize,
        style: ArtworkStyle,
        [width, viewport]: [f32; 2],
        top: f32,
        title: &str,
        video: El,
    ) -> El {
        let scale = self.scale.max(1.);
        if style == ArtworkStyle::Square {
            let side = (width * 0.72).min(248.) / scale;
            return self
                .square_album_cover(id, title, side, video)
                .pt(top + 52.);
        }
        let (image, fade, height) = self.banner_frame(width, viewport, top, false);
        let cover = self
            .album_cover(id, title, image.child(video))
            .size(width, height)
            .child(fade);
        self.lift_heading(cover, width, height)
    }

    /// Lets the heading below start on the faded end of the artwork.
    fn lift_heading(self, banner: El, width: f32, height: f32) -> El {
        let lift = if self.style == Style::Liquid { 44. } else { 0. };
        el().size(width, height - lift)
            .child(banner.absolute(0., 0.))
    }

    /// How far a page scrolls before its artwork has passed under the header.
    pub fn banner_threshold(self, width: f32, viewport: f32, playlist: bool) -> f32 {
        self.artwork_height(width, viewport, playlist) - 24.
    }

    fn artwork_height(self, width: f32, viewport: f32, playlist: bool) -> f32 {
        let ratio = self.banner_ratio(viewport, playlist);
        self.banner_limit(width, viewport, playlist)
            .min(viewport * ratio)
            / self.scale.max(1.)
    }

    fn banner_limit(self, width: f32, viewport: f32, playlist: bool) -> f32 {
        if self.tall_artwork(viewport, playlist) {
            width * 1.2
        } else {
            width
        }
    }

    /// Short windows keep the smaller artwork so Play stays above the mini player.
    /// A playlist's viewport already leaves out the bottom bars.
    fn tall_artwork(self, viewport: f32, playlist: bool) -> bool {
        let min = if playlist { 620. } else { 780. };
        self.style == Style::Liquid && viewport >= min * self.scale.max(1.)
    }

    fn banner_ratio(self, viewport: f32, playlist: bool) -> f32 {
        match (self.style, playlist) {
            (_, false) if self.tall_artwork(viewport, false) => 0.55,
            (Style::Liquid, true) if self.tall_artwork(viewport, true) => 0.36,
            (_, true) => 0.25,
            (Style::Liquid, _) => 0.445,
            (Style::Material, _) => 0.405,
            (Style::Miuix, _) => 0.365,
        }
    }

    /// The title of a collection page, set in `font` unless the page has its own.
    pub fn masthead(self, title: &Heading, font: TextStyle) -> El {
        let align = if title.centered {
            rune::Align::Center
        } else {
            rune::Align::Start
        };
        let active = title.active.filter(|_| !self.reduced_motion);
        let font = title.font.map_or(font, |family| font.family(family));
        let text = || {
            Self::panel_text(title.name, font, self.primary)
                .wrap_anywhere()
                .w_full()
                .align(align)
        };
        let (content, ratio) = if let Some((logo, height, cutout)) = title.logo {
            logo.element(active, cutout, text, align, height, title.name)
        } else {
            (text(), 0.)
        };
        match active {
            Some(s) => s
                .title_motion
                .apply(content, self, title, title::Part::Title, ratio),
            None => content,
        }
    }

    /// The displayed credit belongs to the page. Track grouping still uses the original artist.
    pub fn byline(self, title: &Heading, fallback: Option<&str>, desktop: bool) -> Option<El> {
        let name = title.credit.or(fallback)?;
        let (weight, ink) = if desktop {
            (600., self.accent)
        } else {
            (500., self.primary)
        };
        let font = self.home_font(TextStyle::new(18. * self.scale, weight));
        let font = title.credit_font.map_or(font, |family| font.family(family));
        let line = Self::panel_text(name, font, ink)
            .wrap_anywhere()
            .w_full()
            .align(if title.centered {
                rune::Align::Center
            } else {
                rune::Align::Start
            });
        let line = match title.active {
            Some(s) => s
                .title_motion
                .apply(line, self, title, title::Part::Credit, 0.),
            None => line,
        };
        Some(line.key("collection-credit"))
    }

    pub fn artist_banner(
        mut self,
        credit: usize,
        name: &Heading,
        [width, viewport]: [f32; 2],
        top: f32,
        video: El,
    ) -> El {
        self.background = self.artist_background(credit);
        let (image, fade, height) = self.banner_frame(width, viewport, top, false);
        let offset = (height - 56.).max(top + 52.);
        col()
            .w_full()
            .pt(offset)
            .px(24.)
            .pb(12.)
            .child(
                image
                    .absolute(0., 0.)
                    .pixels_fit(art::portrait(credit), rune::SurfaceFit::Fill)
                    .child(video)
                    .child(fade),
            )
            .child(self.masthead(name, TextStyle::new(34. * self.scale, 700.)))
    }

    pub fn group_banner(
        self,
        (cover, release): (usize, Option<usize>),
        style: ArtworkStyle,
        [width, viewport, top]: [f32; 3],
        playlist: bool,
        video: Option<El>,
        cache_banner: bool,
    ) -> El {
        let artwork = |image: El| {
            #[cfg(target_os = "android")]
            if release.is_some() && girabrani_library::local_count() > 0 {
                let image = image.pixels_fit(&art::player_image(cover), rune::SurfaceFit::Fill);
                return Self::match_release(image, release).key("banner-art");
            }
            self.release_image(image, cover, release).key("banner-art")
        };
        if style == ArtworkStyle::Square {
            let mut side = (width * 0.72).min(248.) / self.scale.max(1.);
            if playlist {
                side = side.min((viewport * 0.25 - top - 52.).max(64.));
            }
            return el().w_full().pt(top + 52.).center().child(artwork(
                el().size(side, side)
                    .clip_rounded(self.tokens().player.radius)
                    .children(video)
                    .radius(self.tokens().player.radius),
            ));
        }
        let (image, fade, height) = self.banner_frame(width, viewport, top, playlist);
        // The rectangular still and its gradient scroll as one native layer.
        // Keep the masks and live surfaces of other banners outside the cache.
        let banner = if cache_banner && video.is_none() && self.style == Style::Liquid {
            artwork(image).child(fade).cache()
        } else {
            let fade = if cache_banner { fade.cache() } else { fade };
            artwork(image).children(video).child(fade)
        };
        self.lift_heading(banner, width, height)
    }

    pub(crate) fn banner_height(self, width: f32, viewport: f32, top: f32, playlist: bool) -> f32 {
        // The Liquid heading overlaps 44 px of artwork. Keep its first line
        // below the floating back and artwork controls in landscape.
        let minimum = if self.style == Style::Liquid {
            100.
        } else {
            64.
        };
        self.artwork_height(width, viewport, playlist)
            .max(top + minimum)
    }

    fn banner_frame(self, width: f32, viewport: f32, top: f32, playlist: bool) -> (El, El, f32) {
        let corners = match self.style {
            Style::Liquid => [0.; 4],
            Style::Material => [0., 0., 64., 24.],
            Style::Miuix => [0., 0., 22., 22.],
        };
        let height = self.banner_height(width, viewport, top, playlist);
        let image = el()
            .size(width, height)
            .corners(corners)
            .clip_corners(corners);
        let bg = self.background;
        // Compose CollectionArtworkFadeStops, fading into the actual page tint.
        let fade = el()
            .absolute(0., 0.)
            .w_full()
            .h_full()
            .linear_gradient(
                std::f32::consts::PI,
                [
                    (0., bg.alpha(0.)),
                    (0.44, bg.alpha(0.)),
                    (0.56, bg.alpha(0.10)),
                    (0.7, bg.alpha(0.42)),
                    (0.82, bg.alpha(0.78)),
                    (0.93, bg.alpha(0.97)),
                    (1., bg),
                ],
            )
            .inert();
        (image, fade, height)
    }

    fn album_cover(self, id: usize, title: &str, image: El) -> El {
        el().key("album-art")
            .role("button")
            .focusable(true)
            .label(title)
            .on_press(|s: &mut crate::State, tx: &mut rune::Tx| {
                let track = if let crate::library::Page::AlbumArtist(name) = s.collection {
                    let Some(i) = s
                        .library_ids()
                        .find(|&i| crate::library::album_artist(s, i) == name)
                    else {
                        return;
                    };
                    Some(i)
                } else {
                    None
                };
                s.show(crate::pages::Route::Artwork(track), tx)
            })
            .child(self.album_image(image, art::large(id)))
    }

    fn square_album_cover(self, id: usize, title: &str, side: f32, video: El) -> El {
        let image = el()
            .size(side, side)
            .clip_rounded(self.tokens().player.radius)
            .child(video)
            .radius(self.tokens().player.radius)
            .shadow(6., 16., Color::BLACK.alpha(0.16));
        let edit = el()
            .size(34., 34.)
            .radius(17.)
            .center()
            .absolute(side - 46., 12_f32.min((side - 34.) / 2.))
            .fill(Color::BLACK.alpha(0.60))
            .child(icon(&EDIT, 18.).color(Color::WHITE));
        el().w_full().center().py(10.).child(
            self.album_cover(id, title, image)
                .size(side, side)
                .child(edit),
        )
    }

    pub fn collection_pin(self, t: &Strings, pinned: bool) -> El {
        let tint = if pinned {
            self.background
        } else {
            self.primary
        };
        let fill = if pinned {
            self.accent
        } else {
            self.primary.alpha(0.13)
        };
        el().key("collection-pin")
            .role("button")
            .focusable(true)
            .label(if pinned {
                t.unpin_collection
            } else {
                t.pin_collection
            })
            .size(48., 48.)
            .center()
            .pressed(self, 0.9)
            .press_scale_snap_reduced_motion(true)
            .child(
                el().size(36., 36.)
                    .radius(18.)
                    .fill(fill)
                    .center()
                    .child(icon(&PIN, 20.).color(tint)),
            )
    }

    pub fn bulk_action(self, t: &Strings) -> El {
        self.collection_edit(
            el().key("collection-tags")
                .role("button")
                .focusable(true)
                .label(t.bulk),
        )
    }

    pub fn release_heading(self, title: &Heading, credit: &str, meta: &str) -> El {
        let (size, weight) = match self.style {
            Style::Liquid => (27., 740.),
            Style::Material if self.scale > 1.5 => (26., 680.),
            Style::Material => (30., 680.),
            Style::Miuix => (26., 660.),
        };
        let align = if title.centered {
            rune::Align::Center
        } else {
            rune::Align::Start
        };
        col()
            .w_full()
            .gap(if self.scale > 1.5 { 4. } else { 7. })
            .child(self.masthead(title, TextStyle::new(size * self.scale, weight)))
            .children(self.byline(title, Some(credit), false))
            .child(
                self.preference_label(meta, 14., 480., self.secondary)
                    .w_full()
                    .align(align),
            )
    }

    pub fn release_pin(self, button: El, t: &Strings, pinned: bool) -> El {
        const OUTLINE: Icon = Icon {
            name: "release-pin-outline",
            view: 24.,
            body: r#"<path d="M7 3.5h10M8.5 3.5v6L5 14v1h14v-1l-3.5-4.5v-6M12 15v6" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
        };
        let label = if pinned {
            t.unpin_collection
        } else {
            t.pin_collection
        };
        let mark = if self.style == Style::Liquid && !pinned {
            &OUTLINE
        } else {
            &PIN
        };
        self.release_action(button.checked(pinned), label, mark, pinned)
    }

    pub fn release_action(
        self,
        button: El,
        label: &str,
        symbol: &'static Icon,
        active: bool,
    ) -> El {
        let radius = if self.style == Style::Material {
            15.
        } else {
            21.
        };
        let button = button
            .role("button")
            .focusable(true)
            .press_on_return()
            .label(label)
            .help(label)
            .size(48., 48.)
            .center()
            .radius(radius + 3.)
            .pressed(self, 0.91)
            .press_scale_snap_reduced_motion(true)
            .hover_fill(self.primary.alpha(0.06))
            .press_fill(self.primary.alpha(0.10));
        if self.style == Style::Liquid {
            let ink = if active {
                self.accent
            } else {
                self.primary.alpha(0.86)
            };
            return button.child(icon(symbol, 24.).color(ink));
        }
        let (fill, ink) = if active {
            (self.accent, self.background)
        } else {
            (self.primary.alpha(0.09), self.primary)
        };
        button.child(
            el().size(42., 42.)
                .center()
                .radius(radius)
                .fill(fill)
                .child(icon(symbol, 21.).color(ink)),
        )
    }

    pub fn release_play(self, button: El, t: &Strings) -> El {
        let (radius, fill) = match self.style {
            Style::Liquid => (29., self.primary),
            Style::Material => (20., self.accent),
            Style::Miuix => (29., self.accent),
        };
        button
            .role("button")
            .focusable(true)
            .press_on_return()
            .label(t.play)
            .help(t.play)
            .size(58., 58.)
            .center()
            .radius(radius)
            .fill(fill)
            .hover_fill(fill.alpha(0.88))
            .pressed(self, 0.93)
            .press_scale_snap_reduced_motion(true)
            .child(icon(&crate::controls::PLAYER_PLAY, 27.).color(self.background))
    }

    pub fn album_heading(
        self,
        kind: &str,
        title: &Heading,
        subtitle: Option<&str>,
        meta: &str,
        pin: El,
    ) -> El {
        let centered = title.centered;
        let heading = |value: &str, size, weight, tint| {
            self.preference_label(value, size, weight, tint)
                .w_full()
                .align(if centered {
                    rune::Align::Center
                } else {
                    rune::Align::Start
                })
        };
        if self.style == Style::Liquid && !centered && subtitle.is_none() {
            let labels = col()
                .w(0.)
                .grow(1.)
                .min_w(0.)
                .gap(3.)
                .child(self.context_label(kind, self.accent, None))
                .child(self.masthead(title, TextStyle::new(32. * self.scale, 730.)))
                .children(self.byline(title, None, false))
                .child(heading(meta, 14., 450., self.secondary));
            return row().w_full().gap(8.).center_y().child(labels).child(pin);
        }
        let kind = self
            .context_label(kind, self.accent, None)
            .min_w(0.)
            .grow(1.);
        let mut header = col()
            .w_full()
            .child(row().w_full().center_y().child(kind).child(pin))
            .child(
                self.masthead(title, TextStyle::new(29. * self.scale, 730.))
                    .pt(2.),
            );
        header = header.children(self.byline(title, None, false));
        if let Some(name) = subtitle {
            header = header.child(heading(name, 17., 510., self.primary).py(6.));
        }
        header.child(heading(meta, 14., 430., self.secondary).pt(2.))
    }

    pub fn collection_row(
        self,
        tap: El,
        s: &crate::State,
        index: usize,
        album: Option<(usize, usize, &str)>,
    ) -> El {
        let title = &s.catalog.tracks()[index].title;
        let selected = s.player.has_session && index == s.selected;
        let tint = if selected { self.accent } else { self.primary };
        let secondary = if selected && album.is_some() {
            tint
        } else {
            self.secondary
        };
        let mut caption = col().grow(1.).min_w(0.).gap(2.).child(self.marked_title(
            self.preference_label(title, 16., 560., tint),
            (selected && album.is_none()).then_some(s.status),
        ));
        let leading = if let Some((number, count, credit)) = album {
            let artist = s.playback_credit(index);
            if artist != credit {
                caption = caption.child(self.preference_label(artist, 14., 440., self.secondary));
            }
            let number = self
                .preference_label(&format!("{number:02}"), 14., 510., secondary)
                .w(self.number_width(count.max(number)))
                .max_lines(1)
                .shrink_by(0.)
                .align(rune::Align::End);
            if selected && self.style == Style::Liquid {
                row().center_y().child(number).child(
                    el().absolute(-4., 7. * self.scale)
                        .size(5., 5.)
                        .radius(2.5)
                        .fill(tint),
                )
            } else {
                number
            }
        } else {
            caption = caption.child(self.preference_label(
                &s.track_credit(index),
                14.,
                440.,
                self.secondary,
            ));
            self.heard_record(s.cover_id(index), 48.)
        };
        let stacked = self.scale > 1.35;
        let mut duration =
            (album.is_some() || self.style == Style::Material && !stacked).then(|| {
                let value = crate::player::time(girabrani_library::duration_ms(index) / 1000);
                self.preference_label(&value, 13., 480., secondary)
                    .shrink_by(0.)
            });
        if stacked {
            caption = caption.children(duration.take());
        }
        tap.min_h(self.height)
            .py(6.)
            .min_w(0.)
            .grow(1.)
            .center_y()
            .gap(12.)
            .radius(14.)
            .press_fill(self.primary.alpha(0.1))
            .child(leading)
            .child(caption)
            .children(duration)
    }

    pub fn append_collection_row(self, group: El, position: usize, line: El, cover: bool) -> El {
        if self.style != Style::Liquid {
            return self.append_song(group, position, line);
        }
        let inset = 20. + 12. + if cover { 48. } else { 24. * self.scale };
        group.child(line).child(self.divider(inset))
    }

    pub fn collection_heading(self, title: &str, subtitle: &str, action: El, stacked: bool) -> El {
        let (size, weight, gap) = match self.style {
            Style::Liquid => (26., 720., 4.),
            Style::Material => (28., 560., 12.),
            Style::Miuix => (23., 590., 10.),
        };
        let info = col()
            .min_w(0.)
            .gap(4.)
            .child(self.preference_label(title, size, weight, self.primary))
            .child(self.preference_label(subtitle, 14., 500., self.secondary));
        let heading = if stacked {
            col().child(info).child(row().child(action))
        } else {
            row().center_y().child(info.grow(1.)).child(action)
        };
        heading.w_full().pt(gap)
    }

    // The image spans the page while the rows beneath it retain their gutters.
    pub fn collection_art(
        self,
        id: usize,
        style: ArtworkStyle,
        width: f32,
        gutter: f32,
        background: Color,
        video: El,
    ) -> El {
        let tokens = self.tokens();
        match style {
            ArtworkStyle::FullBleed => {
                let height = (width * 0.59).min(320.);
                let fade = height * 0.4;
                el().w_full().h(height).child(
                    el().absolute(-gutter, 0.)
                        .size(width, height)
                        .pixels_fit(art::large(id), rune::SurfaceFit::Fill)
                        .child(video)
                        .child(
                            el().w_full()
                                .h(fade)
                                .absolute(0., height - fade)
                                .gradient(background.alpha(0.), background),
                        ),
                )
            }
            ArtworkStyle::Square => {
                let side = (width * 0.5).min(248.);
                let shadow = Color::BLACK.alpha(0.18);
                el().w_full().center().py(14.).child(
                    el().size(side, side)
                        .pixels(art::large(id))
                        .radius(tokens.player.radius)
                        .clip_rounded(tokens.player.radius)
                        .child(video)
                        .shadow(6., 16., shadow),
                )
            }
        }
    }

    pub fn artist_background(self, credit: usize) -> Color {
        if self.tint.is_some() || self.own_color() {
            return self.media_background();
        }
        let colors = art::portrait_palette(credit).surface_colors(self.dark);
        self.media_background().mix(Color::srgb(colors.base), 0.86)
    }

    pub fn artist_palette(mut self, credit: usize) -> Self {
        if !self.own_color() && self.tint.is_none() {
            let colors = art::portrait_palette(credit).surface_colors(self.dark);
            self.accent = Color::srgb(colors.accent);
        }
        self
    }

    pub(crate) fn marked_title(self, title: El, status: Option<girabrani_platform::Status>) -> El {
        match status {
            None | Some(girabrani_platform::Status::Failed) => title,
            Some(status) => row()
                .w_full()
                .center_y()
                .gap(5.)
                .child(self.track_marker(status))
                .child(title.min_w(0.)),
        }
    }

    /// The playing row remains recognizable without relying on color or
    /// running an animation in every visible list.
    pub(crate) fn track_marker(self, status: girabrani_platform::Status) -> El {
        let symbol = if status.active() {
            &home::PLAYING
        } else {
            &crate::controls::PAUSE
        };
        icon(symbol, 16.).color(self.accent).shrink_by(0.).inert()
    }

    pub(crate) fn playlist_buttons(self, t: &Strings, play: El, shuffle: El, width: f32) -> El {
        let button = |base: El, symbol, label: &str, ink: Color| {
            let mut button = base
                .role("button")
                .focusable(true)
                .press_on_return()
                .label(label)
                .w(0.)
                .grow(1.)
                .min_h(44.)
                .radius(22.)
                .center()
                .gap(8.)
                .pressed(self, 0.96)
                .press_scale_snap_reduced_motion(true)
                .child(icon(symbol, 18.).color(ink));
            if width >= 224. * self.scale.max(1.) {
                button = button.child(self.home_label(label, 15., 620., ink));
            }
            button
        };
        let play = button(
            play,
            &crate::controls::PLAYER_PLAY,
            t.play,
            playback_ink(self.accent),
        )
        .fill(self.accent)
        .hover_fill(self.accent.mix(self.primary, 0.10));
        let shuffle = button(shuffle, &home::SHUFFLE, t.shuffle_short, self.primary)
            .fill(self.accent.alpha(0.105))
            .border_gradient(0.8, self.accent.alpha(0.20), self.accent.alpha(0.05))
            .hover_fill(self.accent.alpha(0.17));
        row().w_full().gap(10.).child(play).child(shuffle)
    }

    pub fn collection_actions(
        self,
        t: &Strings,
        play: El,
        shuffle: El,
        album_width: Option<f32>,
        desktop: bool,
    ) -> El {
        let (side, radius) = match self.style {
            Style::Liquid => (56., 28.),
            Style::Material => (56., 20.),
            Style::Miuix => (50., 25.),
        };
        let button = |base: El, label: &'static str| {
            base.label(label)
                .role("button")
                .focusable(true)
                .press_on_return()
                .center()
                .pressed(self, 0.94)
                .press_scale_snap_reduced_motion(true)
        };
        let play = button(play, t.play);
        let shuffle = button(shuffle, t.shuffle);
        if let Some(width) = album_width
            && !desktop
        {
            let corner = match self.style {
                Style::Liquid => 16.,
                Style::Material => 20.,
                Style::Miuix => 24.,
            };
            let action = |base: El, symbol: &'static Icon, label: &str, color: Color| {
                let mut action = base
                    .w(0.)
                    .grow(1.)
                    .min_h(50.)
                    .radius(corner)
                    .gap(6.)
                    .child(icon(symbol, 19.).color(color));
                if width >= 224. * self.scale.max(1.) {
                    action = action.child(self.preference_label(label, 15., 600., color));
                }
                action
            };
            let primary = action(play, &crate::controls::PLAYER_PLAY, t.play, self.background)
                .fill(self.accent);
            let secondary = action(shuffle, &home::SHUFFLE, t.shuffle_short, self.accent)
                .fill(self.accent.alpha(0.13));
            return row().w_full().gap(12.).child(primary).child(secondary);
        }
        let show_label = album_width.is_some_and(|w| w >= 380. * self.scale.max(1.));
        let play = play.radius(radius).fill(self.accent).child(
            icon(&crate::controls::PLAY, if show_label { 21. } else { 27. })
                .color(self.media_background()),
        );
        let play = if show_label {
            play.min_h(48.).px(20.).gap(8.).child(self.home_label(
                t.play,
                15.,
                610.,
                self.media_background(),
            ))
        } else {
            play.size(side, side)
        };
        let shuffle = shuffle
            .h(48.)
            .radius(radius.min(24.))
            .fill(self.accent.alpha(0.14))
            .child(icon(&home::SHUFFLE, 20.).color(self.accent));
        let shuffle = if desktop && album_width.is_some_and(|w| w >= 800. * self.scale.max(1.)) {
            shuffle
                .px(18.)
                .gap(8.)
                .child(self.home_label(t.shuffle_short, 15., 610., self.accent))
        } else {
            shuffle.w(48.)
        };
        row().center_y().gap(10.).child(play).child(shuffle)
    }

    pub fn desktop_album(
        self,
        id: usize,
        t: &Strings,
        (subtitle, width): (&str, f32),
        actions: El,
        sort: El,
        (video, title): (El, &Heading),
    ) -> El {
        let side = (width * 0.275).clamp(162., 264.);
        let cover = self.square_album_cover(id, t.covers, side, video);
        let centered = title.centered;
        let credit = self.byline(title, Some(t.various_artists), true);
        let title = self.masthead(
            title,
            self.home_font(TextStyle::new(
                (width * 0.048).clamp(28., 48.) * self.scale,
                720.,
            )),
        );
        let details = col()
            .grow(1.)
            .min_w(0.)
            .gap(8.)
            .child(title)
            .children(credit)
            .child(self.home_label(subtitle, 14., 480., self.secondary))
            .child(el().pt(12.).child(actions));
        let details = if centered { details.center() } else { details };
        row()
            .w_full()
            .items_end()
            .gap(24.)
            .px(10.)
            .pb(18.)
            .child(cover.w(side))
            .child(details.pb(10.))
            .child(
                col()
                    .pb(10.)
                    .min_h(side)
                    .items_end()
                    .justify_between()
                    .child(crate::pages::design::button(self, t))
                    .child(sort),
            )
    }

    pub fn spotlight(
        self,
        credit: usize,
        name: &Heading,
        actions: El,
        width: f32,
        video: El,
    ) -> El {
        let portrait = art::portrait(credit);
        let compact = width < (350. * self.scale).max(350.);
        let header = col().w_full().gap(if compact { 10. } else { 16. });
        let wide = self.wide_content(width);
        let side = if compact {
            84.
        } else {
            (width * 0.39).min(164.)
        };
        let photo = el().size(side, side);
        let title = |size, weight| {
            self.masthead(
                name,
                self.home_font(TextStyle::new(size * self.scale, weight)),
            )
            .key("artist-title")
        };
        let feature = match self.style {
            _ if compact => col()
                .w_full()
                .center()
                .gap(8.)
                .child(
                    row()
                        .center_y()
                        .gap(20.)
                        .child(photo.clip_rounded(side / 2.).pixels(portrait).child(video))
                        .child(actions),
                )
                .child(title(24., 620.).align(rune::Align::Center)),
            Style::Liquid if wide => {
                let bg = self.artist_background(credit);
                let height = (width * 0.41).clamp(230., 300.);
                let span = (width * 0.70).min(height * 1.7);
                let fade = el().w_full().h_full();
                let fade = if name.centered {
                    fade.linear_gradient(
                        std::f32::consts::FRAC_PI_2,
                        [(0., bg), (0.3, bg.alpha(0.)), (0.7, bg.alpha(0.)), (1., bg)],
                    )
                } else {
                    fade.linear_gradient(
                        std::f32::consts::FRAC_PI_2,
                        [(0., bg), (0.18, bg.alpha(0.88)), (0.55, bg.alpha(0.))],
                    )
                };
                let left = if name.centered {
                    (width - span) / 2.
                } else {
                    width - span - 10.
                };
                let portrait = el()
                    .size(span, height)
                    .absolute(left, 0.)
                    .pixels_fit(portrait, rune::SurfaceFit::Fill)
                    .child(video)
                    .child(fade)
                    .child(
                        el().absolute(0., 0.)
                            .size(span, height)
                            .gradient(bg.alpha(0.), bg.alpha(0.08)),
                    )
                    .child(
                        el().absolute(0., height * 0.55)
                            .size(span, height * 0.45)
                            .gradient(bg.alpha(0.), bg),
                    );
                if name.centered {
                    return header.child(
                        col()
                            .w_full()
                            .pt(height * 0.7)
                            .px(18.)
                            .gap(16.)
                            .center()
                            .child(portrait)
                            .child(title(42., 730.))
                            .child(actions),
                    );
                }
                col()
                    .w_full()
                    .min_h(height)
                    .pt(height * 0.30)
                    .pl(18.)
                    .child(portrait)
                    .child(
                        col()
                            .w(width * 0.45)
                            .gap(16.)
                            .child(title(42., 730.))
                            .child(actions),
                    )
            }
            Style::Liquid => {
                let height = (width * 0.64).min(320.);
                let span = width.min(height * 1.65);
                let bg = self.artist_background(credit);
                let image = el()
                    .size(span, height)
                    .pixels_fit(portrait, rune::SurfaceFit::Fill)
                    .absolute((width - span) / 2. - 10., 0.)
                    .child(video)
                    .child(
                        el().w_full()
                            .h(height * 0.52)
                            .absolute(0., height * 0.48)
                            .gradient(bg.alpha(0.), bg),
                    );
                let feature = col().w_full().pt(height - 16.).child(image);
                if name.centered {
                    return header.child(
                        feature
                            .px(10.)
                            .gap(12.)
                            .center()
                            .child(title(34., 750.))
                            .child(actions),
                    );
                }
                feature.child(
                    row()
                        .w_full()
                        .px(10.)
                        .center_y()
                        .gap(8.)
                        .child(title(34., 750.).min_w(0.).grow(1.))
                        .child(actions),
                )
            }
            Style::Miuix if !wide => col()
                .w_full()
                .center()
                .gap(10.)
                .child(photo.clip_rounded(side / 2.).pixels(portrait).child(video))
                .child(title(26., 550.).align(rune::Align::Center))
                .child(actions),
            Style::Material | Style::Miuix => {
                let photo = if self.style == Style::Material {
                    photo.clip_corners([side / 2., 30., side / 2., 30.])
                } else {
                    photo.clip_rounded(side / 2.)
                };
                let photo = photo.pixels(portrait).child(video);
                if name.centered {
                    return header.child(
                        col()
                            .w_full()
                            .px(8.)
                            .gap(14.)
                            .center()
                            .child(photo)
                            .child(title(32., 610.))
                            .child(actions),
                    );
                }
                row()
                    .w_full()
                    .px(8.)
                    .center_y()
                    .gap(18.)
                    .child(photo)
                    .child(
                        col()
                            .min_w(0.)
                            .grow(1.)
                            .gap(16.)
                            .child(title(32., 610.))
                            .child(actions),
                    )
            }
        };
        header.child(feature)
    }
}

use super::*;
use crate::knob::Press;
use crate::label;

const REORDER: Icon = Icon {
    name: "queue-reorder",
    view: 24.,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" d="M7 20V4M3 8l4-4 4 4m6-4v16m-4-4 4 4 4-4"/>"#,
};

impl Layout {
    /// Scoped to playback. A page may be about a different album or own its colors.
    pub(crate) fn playback(self, s: &crate::State) -> Option<Self> {
        if self.own_color()
            || self.tint.is_some()
            || !s.player.has_session
            || s.catalog.tracks().get(s.selected).is_none()
        {
            return None;
        }
        Some(self.artwork_surface(crate::art::palette(s.cover_id(s.selected))))
    }

    pub(crate) fn artwork_surface(self, art: girabrani_themes::Artwork) -> Self {
        let c = art.surface_colors(self.dark);
        let strength = match self.style {
            Style::Liquid => 0.78,
            Style::Material => 0.65,
            Style::Miuix => 0.40,
        };
        let background = Color::srgb(c.base).mix(Color::srgb(c.top), strength);
        Self {
            background,
            tint: Some(background),
            primary: Color::srgb(c.primary),
            secondary: Color::srgb(c.secondary),
            accent: Color::srgb(c.accent),
            ..self
        }
    }

    /// A page about one song, independent of the currently playing track.
    pub fn song_sheet(self, id: usize) -> Self {
        if self.own_color() {
            return Self {
                background: self.surface(),
                ..self
            };
        }
        self.artwork_surface(crate::art::palette(id))
    }

    /// Fade the queue into the same quiet background on a page or in the player.
    pub(crate) fn queue_base(self) -> Color {
        if self.own_color() || self.tint.is_none() {
            return self.background;
        }
        let neutral = Color::srgb(self.style.tokens(self.dark).background);
        self.background.mix(neutral, 0.44)
    }

    pub fn player_text(value: &str, size: f32, weight: f32, color: Color) -> El {
        Self::panel_text(value, TextStyle::new(size, weight), color)
    }

    pub const MINI_ART_GAP: f32 = 12.;
    pub const MINI_TITLE_SIZE: f32 = 16.;

    pub fn mini_title(self, title: &str) -> El {
        Self::player_text(
            title,
            Self::MINI_TITLE_SIZE * self.scale,
            660.,
            self.primary,
        )
        .min_w(0.)
        .truncate()
    }

    pub fn mini_artist(self, artist: &str, ink: Color) -> El {
        Self::player_text(artist, 13. * self.scale, 500., ink).truncate()
    }

    /// Stretch with the metadata during a lift. Only seekable rails have a
    /// thumb, so the phone keeps its whole strip available for song swipes.
    pub fn mini_progress(self, fraction: f32, seekable: bool) -> El {
        let height = 3.;
        let radius = if seekable { 5. } else { 0. };
        // Reserve half a thumb at either end. Its centre sits directly on
        // the end of the fill without cutting a notch in the rail.
        let thumb = seekable.then(|| {
            el().key("mini-thumb")
                .pin(None, Some(height * 0.5 - radius), Some(-radius), None)
                .size(2. * radius, 2. * radius)
                .radius(radius)
                .fill(self.primary)
        });
        row()
            .key("mini-progress")
            .w_full()
            .h(height)
            .center_y()
            .radius(height * 0.5)
            .fill(self.primary.alpha(if self.style == Style::Material {
                0.15
            } else {
                0.20
            }))
            .inert()
            .child(
                el().key("mini-progress-value")
                    .min_w(radius)
                    .grow(fraction)
                    .h(height)
                    .radius(height * 0.5)
                    .fill(self.accent)
                    .children(thumb),
            )
            .child(el().min_w(radius).grow(1. - fraction))
    }

    pub fn player_secondary(self) -> Color {
        if self.style == Style::Liquid {
            self.primary.alpha(0.9)
        } else {
            self.secondary
        }
    }

    pub fn mode_icon(self, button: El, symbol: &'static Icon, active: bool) -> El {
        if self.inline_buttons() {
            let ink = if active {
                self.accent
            } else {
                self.primary.alpha(0.78)
            };
            return self
                .press_lens(button)
                .mount_whole()
                .child(super::swapped(symbol, 24.).color(ink));
        }
        let (button, ink) = match (self.style, active) {
            (_, false) => (button, self.primary),
            (Style::Liquid, true) => (button.fill(self.accent), self.background),
            (_, true) => (button.fill(self.accent.alpha(0.14)), self.accent),
        };
        button
            .mount_whole()
            .child(super::swapped(symbol, 24.).color(ink))
    }

    /// Material's glass: the same as Liquid's, with a wash of the content's tone.
    pub fn tonal_glass(self, base: El, radius: f32, tone: Color) -> El {
        if !self.tonal {
            return base.radius(radius).fill(tone);
        }
        if self.inline_glass {
            return crate::lens::tinted(base, radius, tone.alpha(0.65 + 0.35 * tone.a));
        }
        let dark = tone.luminance() < 0.35;
        crate::lens::shifting(base, dark, 1.).radius(radius).child(
            el().key("tone")
                .absolute(0., 0.)
                .w_full()
                .h_full()
                .radius(radius)
                .fill(tone)
                .paint_order(-1)
                .inert(),
        )
    }

    /// The pale glass of Material's smaller keys, and the ink that reads on it.
    pub fn key_tone(self) -> (Color, Color) {
        if self.dark {
            // Over artwork the background can stay pale, so the ink comes from the accent.
            (
                self.accent.alpha(0.42),
                self.accent.mix(Color::BLACK, 0.975),
            )
        } else {
            (self.accent.mix(Color::WHITE, 0.6).alpha(0.36), self.primary)
        }
    }

    pub fn collapse_face(self, button: El, down: &'static Icon, hero: bool) -> El {
        if self.style == Style::Liquid {
            if !hero {
                return button
                    .center()
                    .child(el().size(36., 5.).radius(2.5).fill(self.primary.alpha(0.5)));
            }
            let face = el()
                .key("collapse-glass")
                .size(40., 40.)
                .radius(20.)
                .center();
            let face = self.header_capsule(face, self.primary.luminance() > 0.4, 1, (0., 0.));
            return self
                .press_lens_in(button, || el().size(48., 48.))
                .child(face.ml(4.).child(icon(down, 22.).color(self.primary)));
        }
        let face = el().size(40., 40.).center();
        let face = if self.tonal {
            let (tone, ink) = self.key_tone();
            self.tonal_glass(face, 20., tone)
                .child(icon(down, 22.).color(ink))
        } else {
            face.radius(20.)
                .fill(Color::BLACK.alpha(0.40))
                .child(icon(down, 22.).color(Color::WHITE))
        };
        button.child(face)
    }

    pub fn player_backdrop(self, base: El, image: usize) -> El {
        // Use the small sleeve so the backdrop never decodes the full cover.
        let strength = match self.style {
            Style::Liquid => 0.36,
            Style::Material => 0.20,
            Style::Miuix => 0.14,
        };
        let wallpaper = if self.inline_glass {
            let [top, light, bottom] = crate::art::palette(image).vinyl_colors().map(Color::srgb);
            el().gradient(top.mix(light, 0.2), bottom)
        } else {
            el().pixels(crate::art::sleeve(image)).blur(52.)
        };
        base.child(
            wallpaper
                .key("player-wallpaper")
                .absolute(0., 0.)
                .w_full()
                .h_full()
                .opacity(strength)
                .opacity_motion(rune::Spring::NONE)
                .transition(rune::Transition::opacity())
                .transition_motion(
                    rune::Curve::tween(0.18, rune::Easing::EASE_OUT),
                    rune::Curve::tween(0.14, rune::Easing::EASE_OUT),
                )
                .inert(),
        )
    }

    pub fn artwork_extent(self, available: f32, width: f32, height: f32) -> f32 {
        // Use the extra room above the transport on tall phones.
        let extra = (height - 2. * width).clamp(0., 96.) * 0.45;
        match self.style {
            Style::Liquid => (height * 0.64).min(available + width * 0.24),
            Style::Miuix => available + width * 0.13 + extra,
            Style::Material => available + 26. + extra,
        }
    }

    pub fn cover_fade(self, background: Color, growth: f32) -> El {
        if self.style != Style::Liquid {
            return el().inert();
        }
        // Kotlin's PlayerArtworkHero smoothstep, sampled over the lower half.
        let stops = std::array::from_fn::<_, 15, _>(|i| {
            let t = i as f32 / 14.;
            (
                0.44 + t * 0.5,
                background.alpha(t * t * (3. - 2. * t) * growth),
            )
        });
        Self::artwork_shade(&stops)
    }

    pub(crate) fn artwork_shade(stops: &[(f32, Color)]) -> El {
        let shade = col().absolute(0., 0.).w_full().h_full().inert();
        if !cfg!(target_os = "android") {
            return shade.linear_gradient(std::f32::consts::PI, stops);
        }
        // Rune draws each gradient interval across its entire box. Paint
        // non-overlapping strips instead, keeping the original stop colors.
        let mut shade = shade.child(el().h_frac(stops[0].0));
        for &[(start, from), (end, to)] in stops.array_windows() {
            shade = shade.child(el().w_full().h_frac(end - start).gradient(from, to));
        }
        shade.child(el().w_full().grow(1.).fill(stops.last().unwrap().1))
    }

    pub fn cover_header(self, alpha: f32, height: f32, top: f32) -> El {
        if self.style != Style::Liquid {
            return el()
                .h(top + 72.)
                .gradient(Color::BLACK.alpha(0.62), Color::BLACK.alpha(0.));
        }
        let end = (height * 0.15).max(top + 52.);
        let hold = (32. / end.max(1.)).min(0.45);
        let shade = Color::BLACK.alpha(alpha.max(0.5));
        el().h(end).linear_gradient(
            std::f32::consts::PI,
            [
                (0., shade),
                (hold, shade),
                (0.7, Color::BLACK.alpha(alpha * 0.22)),
                (1., Color::BLACK.alpha(0.)),
            ],
        )
    }

    pub fn player_glow(
        self,
        base: El,
        palette: girabrani_themes::Artwork,
        width: f32,
        height: f32,
    ) -> El {
        let (first, second, strength) = match self.style {
            Style::Liquid => return base,
            Style::Material => ([0.92, 0.57], [0.06, 0.82], 0.66),
            Style::Miuix => ([0.78, 0.60], [0.16, 0.78], 0.30),
        };
        let [vivid, highlight, shadow] = self
            .style
            .player_lights(palette, self.dark)
            .map(Color::srgb);
        let light = |origin, ink: Color| {
            el().absolute(0., 0.).w_full().h_full().radial_gradient(
                origin,
                [width * 0.86, height * 0.32],
                [
                    (0., ink.alpha(strength)),
                    (0.48, ink.alpha(strength * 0.64)),
                    (1., ink.alpha(0.)),
                ],
            )
        };
        let shadow = if self.style == Style::Miuix {
            self.background
                .mix(self.accent, if self.dark { 0.018 } else { 0.055 })
        } else {
            shadow
        };
        base.gradient(shadow, shadow)
            .child(light(first, vivid))
            .child(light(second, highlight))
    }

    pub fn player_selection(self, button: El, active: bool, radius: f32, alpha: f32) -> El {
        if active && self.style == Style::Liquid && self.player_blur > 0. {
            return self.button_face(button, radius);
        }
        let tint = if self.style == Style::Material {
            self.accent
        } else {
            self.primary
        };
        button
            .radius(radius)
            .fill(tint.alpha(if active { alpha } else { 0. }))
    }

    pub fn player_utility(self, button: El, active: bool) -> El {
        let button = button
            .w(0.)
            .grow(1.)
            .h(50.)
            .center()
            .press_fill(self.accent.alpha(0.2))
            .pressed(self, 0.95)
            .press_scale_snap_reduced_motion(true);
        match self.style {
            Style::Liquid if self.inline_buttons() => self.press_lens(button.h(48.).radius(24.)),
            Style::Liquid => self.player_selection(button.h(48.), active, 16., 0.14),
            Style::Material => self
                .player_selection(button, active, 25., 0.17)
                .hover_fill(self.primary.alpha(if active { 0.22 } else { 0.09 })),
            Style::Miuix => button
                .radius(22.)
                .continuous_corners()
                .hover_fill(self.primary.alpha(0.07))
                .fill(if active {
                    self.accent.alpha(0.16)
                } else {
                    Color::TRANSPARENT
                }),
        }
    }

    fn player_surface(self, base: El, radius: f32, tint: Color) -> El {
        match self.style {
            Style::Liquid if self.player_blur > 0. => {
                let dark = self.primary.luminance() > 0.4;
                let glass = crate::lens::shifting(base.radius(radius), dark, 1.);
                if self.metal {
                    super::metal::rim(glass, radius)
                } else {
                    glass
                }
            }
            Style::Material if self.tonal => {
                let ground = if self.primary.luminance() > 0.4 {
                    Color::BLACK
                } else {
                    Color::WHITE
                };
                self.tonal_glass(base, radius, tint.mix(ground, 0.68).alpha(0.22))
            }
            Style::Miuix if self.player_blur > 0. => base
                .radius(radius)
                .continuous_corners()
                .backdrop_blur(
                    rune::BackdropBlur::new(self.player_blur)
                        .saturate(self.tokens().dock.saturation),
                )
                .fill(tint),
            _ => base.radius(radius).fill(tint),
        }
    }

    /// The column that holds the player's tools in a window.
    pub fn player_rail(self, tools: Vec<El>) -> El {
        let rail = col().padding(4.).gap(2.).children(tools);
        match self.style {
            Style::Liquid if self.player_blur <= 0. => {
                let rail = rail.radius(27.).fill(self.primary.alpha(0.07));
                if self.metal {
                    super::metal::rim(rail, 27.)
                } else {
                    rail.border(1., self.primary.alpha(0.10))
                }
            }
            Style::Liquid => self.player_surface(rail, 27., Color::TRANSPARENT),
            Style::Material => self.player_surface(rail, 27., self.accent.alpha(0.13)),
            Style::Miuix => {
                self.player_surface(rail.continuous_corners(), 20., self.primary.alpha(0.08))
            }
        }
    }

    pub fn utility_row(self, width: f32) -> El {
        // Keep the secondary actions on one quiet surface like the desktop rail.
        if self.style == Style::Material {
            return row().w_full().radius(25.).fill(self.primary.alpha(0.07));
        }
        if self.style == Style::Miuix {
            let face = self.background.mix(self.accent, 0.09);
            return row()
                .w_full()
                .radius(25.)
                .continuous_corners()
                .gradient(
                    face.mix(Color::WHITE, if self.dark { 0.08 } else { 0.56 }),
                    face,
                )
                .border_gradient(
                    1.,
                    Color::WHITE.alpha(if self.dark { 0.15 } else { 0.78 }),
                    self.primary.alpha(0.06),
                );
        }
        row().w_full().gap(((width - 240.) / 4.).clamp(0., 4.))
    }

    pub fn listening_background(
        self,
        background: El,
        palette: girabrani_themes::Artwork,
        width: f32,
        height: f32,
    ) -> El {
        let hue = Style::Liquid.player_colors(palette, true);
        let (glow, shade) = match self.style {
            Style::Liquid => (0.08, 0.24),
            Style::Material => (0.16, 0.12),
            Style::Miuix => (0.12, 0.10),
        };
        let (light, ambient, edge) = if self.dark || self.style == Style::Liquid {
            (
                Color::srgb(girabrani_themes::mix(hue.accent, hue.top, 0.5)),
                Color::srgb(hue.top),
                Color::BLACK,
            )
        } else {
            (Color::srgb(hue.accent), Color::WHITE, Color::WHITE)
        };
        let wash = el().absolute(0., 0.).w_full().h_full().radial_gradient(
            [0.30, 0.30],
            [width * 0.95, height * 1.15],
            [
                (0., light.alpha(glow)),
                (0.6, ambient.alpha(glow * 0.45)),
                (1., edge.alpha(shade)),
            ],
        );
        // Never reuse the opaque wash as the blurred sleeve. Otherwise the
        // first frame back interpolates from a full-strength, sharp image.
        background.child(
            wash.key("listening-wash")
                .transition(rune::Transition::opacity())
                .transition_motion(
                    rune::Curve::tween(0.18, rune::Easing::EASE_OUT),
                    rune::Curve::tween(0.14, rune::Easing::EASE_OUT),
                )
                .inert(),
        )
    }

    /// A round button beside the arrow that closes the player.
    pub fn player_header_action(self, button: El, symbol: &'static Icon) -> El {
        self.player_header_face(button, icon(symbol, 22.).color(self.primary))
    }

    pub fn player_header_face(self, button: El, mark: El) -> El {
        let button = button.size(48., 48.).radius(24.).center();
        if self.inline_buttons() {
            return self.press_lens(button).child(mark);
        }
        if self.glass {
            return button
                .press_scale(self.glass_press(40.))
                .press_scale_snap_reduced_motion(true)
                .child(self.cover_face(40.).child(mark));
        }
        let button = button.press_fill(self.accent.alpha(0.16));
        if self.style != Style::Liquid {
            return self
                .player_surface(button, 24., self.primary.alpha(0.10))
                .child(mark);
        }
        button
            .child(mark)
            .fill(Color::BLACK.alpha(0.32))
            .border_gradient(0.8, self.primary.alpha(0.22), self.primary.alpha(0.05))
    }

    pub(crate) const TRANSPORT_HEIGHT: f32 = 68.;

    /// The cover transport keeps the same hit boxes and animation keys as
    /// the other player panels. Material shares space between adjacent keys.
    pub fn player_transport_key(
        self,
        key: El,
        width: f32,
        place: usize,
        playing: bool,
        cover: bool,
    ) -> (El, Color) {
        let primary = place == 1;
        if self.style == Style::Miuix {
            if !primary {
                return (
                    key.size(width, width)
                        .radius(width * 0.5)
                        .hover_fill(self.primary.alpha(0.08)),
                    self.primary,
                );
            }
            let face = self.accent;
            let key = key
                .size(width, width)
                .radius(width * 0.5)
                .gradient(
                    face.mix(Color::WHITE, if self.dark { 0.10 } else { 0.045 }),
                    face,
                )
                .shadow(4., 14., face.alpha(0.20));
            return (key, super::playback_ink(face));
        }
        let height = Self::TRANSPORT_HEIGHT;
        let held = self.pressed_key == Some(place);
        let outer = height * 0.5;
        let inside = if held { 20. } else { 9. };
        let corners = match place {
            0 => [outer, inside, inside, outer],
            2 => [inside, outer, outer, inside],
            _ if held => [10.; 4],
            _ if playing => [outer; 4],
            _ => [19.; 4],
        };
        let face = if primary {
            self.accent
        } else {
            self.background
                .mix(self.accent, if self.dark { 0.14 } else { 0.19 })
        };
        let key = key
            .size(width, height)
            .motion(rune::Spring::new(0.34, 0.24));
        let key = if !cover && self.tonal {
            // The glass has a uniform radius. Keep the outside ends of the
            // connected controls round when switching to lyrics or the queue.
            let glass = self.tonal_glass(key, corners[0].min(corners[1]), face);
            if primary {
                glass
            } else {
                glass.clip_corners(corners)
            }
        } else {
            key.corners(corners).fill(face)
        };
        (key, super::playback_ink(face))
    }

    pub fn fullscreen_button(self, base: El, width: f32, primary: bool) -> El {
        let face = base.size(width, 64.).radius(32.);
        if !primary {
            return face;
        }
        let radius = match self.style {
            Style::Liquid => 32.,
            Style::Material => 22.,
            Style::Miuix => 18.,
        };
        self.play_button(
            face.radius(radius).continuous_corners().fill(self.accent),
            radius,
        )
    }

    pub fn play_button(self, button: El, radius: f32) -> El {
        if self.player_blur > 0. && self.style != Style::Material {
            self.player_surface(
                button.fill(Color::TRANSPARENT),
                radius,
                self.accent.alpha(0.78),
            )
        } else if self.metal {
            let face = button
                .gradient(self.primary.alpha(0.16), self.primary.alpha(0.035))
                .shadow(2., 8., Color::BLACK.alpha(0.12));
            super::metal::rim(face, radius)
        } else if self.style == Style::Liquid {
            button
                .fill(self.primary)
                .shadow(3., 12., Color::BLACK.alpha(0.12))
        } else {
            button
        }
    }

    pub fn seek_thumb(self, player: &crate::player::Player, width: f32, height: f32) -> El {
        let thumb = el().size(width, height).radius(width / 2.).inert();
        if self.metal {
            // A 4 pt playhead is too narrow for two animated rims. Keep
            // a single continuous highlight across the handle instead.
            if width < 8. {
                return thumb.linear_gradient(
                    std::f32::consts::FRAC_PI_2,
                    [
                        (0., self.primary.alpha(0.7)),
                        (0.45, self.primary),
                        (1., self.primary.alpha(0.8)),
                    ],
                );
            }
            return super::metal::rim(thumb.fill(self.primary), width / 2.);
        }
        if self.style == Style::Liquid {
            if self.player_blur > 0. && !self.inline_glass && player.preview.is_some() {
                #[cfg(any(target_os = "macos", target_os = "ios"))]
                if !rune::is_headless()
                    && let Some(view) = player
                        .glass
                        .get_or_init(girabrani_platform::glass::seek_thumb)
                {
                    return thumb.fill(self.primary.alpha(0.72)).native_view(view);
                }
                return crate::lens::thumb(thumb).child(
                    el().w_full()
                        .h_full()
                        .radius(width / 2.)
                        .fill(self.primary.alpha(0.72)),
                );
            }
            return thumb.fill(self.primary);
        }
        thumb
            .fill(if self.dark {
                Color::BLACK
            } else {
                Color::WHITE
            })
            .border(1.5, self.accent)
    }

    pub fn player_credit(self, artist: &str, album: &str, width: f32) -> El {
        let size = match self.style {
            Style::Liquid | Style::Miuix => 15.,
            Style::Material => 16.,
        };
        let color = self.player_secondary();
        if album.is_empty() {
            return Self::player_text(artist, size * self.scale, 450., color).truncate();
        }
        if width < 200. * self.scale {
            col()
                .w_full()
                .child(Self::player_text(artist, size * self.scale, 450., color).truncate())
                .child(Self::player_text(album, 15. * self.scale, 450., color).w_full())
        } else {
            Self::player_text(
                &format!("{artist} · {album}"),
                size * self.scale,
                400.,
                color,
            )
            .max_lines(2)
        }
    }

    pub fn lyric_preview(self, button: El, content: &str, end: Option<usize>) -> El {
        let (size, weight) = match self.style {
            Style::Liquid => (18., 580.),
            Style::Material => (17., 550.),
            Style::Miuix => (16., 500.),
        };
        let mut words = label(
            content,
            size * self.scale,
            weight,
            self.secondary.alpha(0.82),
        )
        .font(self.verse_font(size * self.scale, weight))
        .min_w(0.);
        if let Some(end) = end.filter(|&end| end > 0) {
            words = words.spans(vec![rune::Span::new(0, end).color(self.primary)]);
        }
        let button = button.radius(14.).press_fill(self.accent.alpha(0.12));
        let button = if self.style == Style::Miuix {
            button.center()
        } else {
            button
        };
        button.child(words)
    }

    pub fn verse_fade(self, height: f32) -> rune::ScrollFade {
        if height < 150. * self.scale {
            rune::ScrollFade::strength(0.)
        } else if self.glass {
            // Glass already respects the blur level and system contrast.
            // Reducing motion only changes how the lyrics move.
            rune::ScrollFade::strength((height * 0.30).min(210.)).blur(8.)
        } else {
            rune::ScrollFade::strength((height * 0.12).min(64.))
        }
    }

    pub(crate) fn verse_font(self, size: f32, weight: f32) -> TextStyle {
        let font = Self::lettering(self.lyric_style, size, weight);
        self.lyric_font.map_or(font, |family| font.family(family))
    }

    pub fn lettering(style: usize, size: f32, weight: f32) -> TextStyle {
        let font = TextStyle::new(size, weight);
        match style {
            1 => font.italic(),
            2 => font.mono(),
            _ => font,
        }
    }

    pub fn lettering_option(self, key: &str, title: &str, style: usize, selected: bool) -> El {
        if self.scale > 1.4 {
            let label = Self::panel_text(
                title,
                Self::lettering(style, 16. * self.scale, 560.),
                self.primary,
            );
            return rune::row()
                .key(key)
                .w_full()
                .center_y()
                .padding(12.)
                .gap(8.)
                .role("radio")
                .checked(selected)
                .label(title)
                .focusable(true)
                .radius(self.tokens().group_radius)
                .press_fill(self.accent.alpha(0.14))
                .child(label.wrap_anywhere().min_w(0.).grow(1.))
                .child(self.radio(selected));
        }
        let sample = el()
            .size(62., 48.)
            .center()
            .radius(12.)
            .fill(self.accent.alpha(0.12))
            .child(Self::panel_text(
                "Aa",
                Self::lettering(style, 26., 680.),
                self.accent,
            ));
        self.visual_choice(key, title, sample, selected)
    }

    pub fn verse_height(self, viewport: f32) -> f32 {
        let (line, padding) = match self.style {
            Style::Liquid => (46., 10.),
            Style::Material => (42., 10.),
            Style::Miuix => (43., 8.),
        };
        let height = line * self.scale + 2. * padding;
        // Keep an equal number of complete lines above and below the current verse.
        let pairs = ((viewport / height - 1.) / 2.).round().max(1.);
        (viewport / (pairs * 2. + 1.))
            .max(line * self.scale + 12.)
            .max(48.)
    }

    pub fn verse(
        self,
        item: El,
        (content, note): (&str, Option<&str>),
        distance: Option<usize>,
        sung_end: Option<usize>,
        lighting: Option<(usize, f32)>,
        effects: bool,
    ) -> El {
        let active = distance == Some(0);
        let (size, weight) = match self.style {
            Style::Liquid => (36., 735.),
            Style::Material => (32., 700.),
            Style::Miuix => (32., 600.),
        };
        let sung = if self.style == Style::Liquid {
            self.primary
        } else {
            self.accent
        };
        let ink = match distance {
            None => self.primary,
            Some(0) if sung_end.is_none() => sung,
            Some(0) if self.dense => self.primary.alpha(0.86),
            Some(1) if self.dense => self.primary.alpha(0.66),
            Some(_) if self.dense => self.primary.alpha(0.49),
            Some(0) if effects => self.primary.alpha(0.64),
            Some(0) => self.secondary,
            Some(1) if effects => self.primary.alpha(0.56),
            Some(2) if effects => self.primary.alpha(0.44),
            Some(_) if effects => self.primary.alpha(0.34),
            Some(1) => self.secondary.alpha(0.84),
            Some(_) => self.secondary.alpha(0.63),
        };
        let mut words = rune::text(content)
            .font(self.verse_font(
                size * self.scale,
                if active { weight } else { weight - 100. },
            ))
            .wrap_anywhere()
            .color(ink);
        if let Some(end) = sung_end.filter(|&end| end > 0) {
            let mut spans = Vec::new();
            let completed = lighting.map_or(end, |(start, _)| start);
            if completed > 0 {
                spans.push(rune::Span::new(0, completed).color(sung));
            }
            if let Some((start, progress)) = lighting {
                for (bytes, t) in filling(&content[start..end], progress) {
                    spans.push(
                        rune::Span::new(start + bytes.start, start + bytes.end)
                            .color(ink.mix(sung, t)),
                    );
                }
            }
            words = words.spans(spans);
        }
        let centered = self.center_lyrics || self.style == Style::Miuix;
        if centered {
            words = words.align(rune::Align::Center);
        }
        let mut words = rune::col().grow(1.).min_w(0.).child(words.w_full());
        if let Some(note) = note {
            let size = if self.dense { 21. } else { 18. };
            let mut note = rune::text(note)
                .font(self.verse_font(size * self.scale, if active { 560. } else { 470. }))
                .wrap_anywhere()
                .w_full()
                .color(if active || distance.is_none() {
                    self.primary.alpha(0.86)
                } else {
                    ink
                });
            if centered {
                note = note.align(rune::Align::Center);
            }
            words = words.gap(4.).child(note);
        }
        if self.dense {
            let tint = if active { 0.10 } else { 0. };
            return item
                .px(10.)
                .radius(14.)
                .fill(self.accent.alpha(tint))
                .child(words);
        }
        match self.style {
            Style::Liquid => item.px(6.).radius(20.).child(words),
            Style::Material => item.px(18.).radius(28.).child(words),
            Style::Miuix => item.px(4.).radius(18.).child(words),
        }
    }

    pub fn sleeve_shape(self, dock: [f32; 4], growth: f32) -> ([f32; 4], f32) {
        let (corners, fade) = match self.style {
            Style::Liquid => ([0.; 4], 0.),
            Style::Material => ([0., 0., 92., 32.], 0.),
            Style::Miuix => ([0.; 4], 0.36),
        };
        let corners = std::array::from_fn(|i| dock[i] + (corners[i] - dock[i]) * growth);
        (corners, fade)
    }

    pub fn queue_toggle(self, button: El, active: bool) -> El {
        let (radius, opacity) = match self.style {
            Style::Liquid => (22., 0.12),
            Style::Material => (12., 0.16),
            Style::Miuix => (16., 0.07),
        };
        let (fill, ink) = if active {
            let ink = if self.style == Style::Liquid || self.dark {
                Color::srgb(0x1b1921)
            } else {
                Color::WHITE
            };
            (self.accent, ink)
        } else {
            (self.primary.alpha(opacity), self.primary)
        };
        button
            .size(48., 48.)
            .center()
            .radius(radius)
            .checked(active)
            .press_fill(self.accent.alpha(0.24))
            .child(
                el().size(44., 36.)
                    .radius(radius)
                    .fill(fill)
                    .center()
                    .child(icon(&REORDER, 21.).color(ink)),
            )
    }

    pub fn queue_action(self, key: String, symbol: &'static Icon) -> El {
        el().key(key)
            .size(48., 48.)
            .center()
            .radius(24.)
            .press_fill(self.accent.alpha(0.12))
            .child(icon(symbol, 20.).color(self.secondary))
    }

    pub fn queue_command(self, key: &str, name: &str, symbol: &'static Icon) -> El {
        let base = self
            .queue_action(key.into(), symbol)
            .role("button")
            .focusable(true)
            .press_on_return()
            .label(name);
        match self.style {
            Style::Liquid => base.fill(self.secondary.alpha(0.10)),
            Style::Material => base.radius(16.).fill(self.container()),
            Style::Miuix => base.radius(14.).fill(self.surface()),
        }
    }

    pub fn panel_info(self, art: El, title: El, artist: El, favorite: El, lift: f32) -> El {
        let dock = self.tokens().dock;
        let side = if self.scale > 1.2 { 48. } else { 64. };
        let side = dock.art_size + (side - dock.art_size) * lift;
        let art = art
            .size(side, side)
            .pressed(self, 0.96)
            .press_scale_snap_reduced_motion(true);
        let corners = match self.style {
            Style::Liquid => [12.; 4],
            Style::Material => [18., 18., 28., 10.],
            Style::Miuix => [9.; 4],
        };
        let art = art.corners(std::array::from_fn(|i| {
            dock.art_corners[i] + (corners[i] - dock.art_corners[i]) * lift
        }));
        let art = if self.style == Style::Liquid {
            art.shadow(4., 12., Color::BLACK.alpha(0.2 * lift))
        } else {
            art
        };
        let start = Self::MINI_ART_GAP;
        let gap = if self.scale > 1.5 { 6. } else { 12. };
        let info = row()
            .w_full()
            .center_y()
            .gap(start + (gap - start) * lift)
            .child(art)
            .child(
                col()
                    .grow(1.)
                    .min_w(0.)
                    .gap(1. + 2. * lift)
                    // Match the space occupied by the progress rail at rest.
                    .pb(8. * (1. - lift))
                    .child(title)
                    .child(artist),
            );
        let group = col().w_full().child(info.child(favorite));
        match self.style {
            Style::Material => group
                .px(if self.scale > 1.5 { 4. } else { 10. } * lift)
                .py(if self.scale > 1.5 { 6. } else { 10. } * lift)
                .radius(28.)
                .fill(self.accent.alpha(0.10 * lift)),
            _ => group,
        }
    }

    pub fn record_header_face(self, face: El) -> El {
        let face = face.h(40.).radius(20.).center();
        self.header_capsule(face, true, 1, (0., 0.))
    }

    pub fn record_header_icon(self, symbol: &'static Icon) -> El {
        self.record_header_face(el().w(40.))
            .child(icon(symbol, 24.).color(Color::WHITE))
    }

    pub fn rating_stars(self, score: u8, over_art: bool) -> El {
        if self.style == Style::Material && over_art {
            let face = self.background.mix(self.accent, 0.11);
            return Self::stars(score, self.primary, 17., 2.)
                .h(38.)
                .radius(19.)
                .fill(face.alpha(0.94));
        }
        let (bg, ink) = if over_art {
            (Color::BLACK.alpha(0.54), Color::WHITE)
        } else {
            (self.primary.alpha(0.08), self.primary)
        };
        let stars = Self::stars(score, ink, 17., 2.).h(36.);
        if self.style == Style::Liquid {
            self.header_capsule(stars.radius(18.), ink.luminance() > 0.4, 1, (0., 0.))
        } else {
            self.player_surface(stars, 18., bg)
        }
    }

    pub fn stars(score: u8, ink: Color, side: f32, gap: f32) -> El {
        let mut stars = row().px(12.).gap(gap).center();
        for n in 1..=5 {
            let filled = n <= score;
            let star = if filled {
                &crate::player::SAVED
            } else {
                &crate::player::STAR
            };
            stars = stars.child(icon(star, side).color(ink.alpha(if filled { 1. } else { 0.78 })));
        }
        stars
    }

    pub fn player_info(self, title: El, artist: El, favorite: El) -> El {
        let credit = col().min_w(0.).grow(1.).gap(5.).child(title).child(artist);
        let song =
            row()
                .w_full()
                .gap(12.)
                .center_y()
                .child(credit)
                .child(if self.inline_buttons() {
                    favorite
                } else {
                    favorite.fill(self.primary.alpha(0.09))
                });
        // Ratings and sleep timer options are appended beneath this row.
        col().w_full().child(song)
    }

    pub(crate) fn number_width(self, count: usize) -> f32 {
        let digits = count.max(1).ilog10() + 1;
        (10. * digits as f32 + 2.).max(24.) * self.scale
    }

    pub(crate) fn queue_number(self, position: usize, count: usize) -> El {
        self.home_label(&position.to_string(), 13., 490., self.secondary)
            .w(self.number_width(count))
            .max_lines(1)
            .shrink_by(0.)
            .align(rune::Align::Center)
    }

    pub fn queue_row(self, item: El, selected: bool) -> El {
        let base = item.radius(18.);
        let tint = match self.style {
            Style::Liquid if !selected => 0.,
            Style::Liquid => 0.13,
            Style::Material if selected => 0.19,
            Style::Material => 0.07,
            Style::Miuix if selected => 0.12,
            Style::Miuix => 0.04,
        };
        base.fill(self.accent.alpha(tint))
    }

    pub fn player_panel(self, panel: El) -> El {
        let mut travel = match self.style {
            Style::Liquid => rune::Transition::offset(0., 16.),
            Style::Material => rune::Transition::scale(0.975),
            Style::Miuix => rune::Transition::offset(12., 0.),
        };
        // Keep the first lines readable throughout the handoff.
        travel.insertion.opacity = 0.45;
        // Only the incoming panel animates. A retained outgoing list would
        // otherwise paint over the new cover or the lyrics.
        panel
            .transition(travel)
            .transition_motion(super::PANEL_SWITCH, rune::Anim::INSTANT)
    }
}

/// How lit each letter of a word is while it is being sung, as the light crosses it.
/// Joined scripts and combined symbols light up whole, since their letters share a shape.
fn filling(word: &str, progress: f32) -> Vec<(std::ops::Range<usize>, f32)> {
    let ease = |t: f32| t * t * (3. - 2. * t);
    let joined = word.chars().any(|c| {
        matches!(u32::from(c), 0x300..=0x36f | 0x590..=0x1cff | 0x200d | 0x3099..=0x309a
            | 0xfe00..=0xfe0f | 0x1f000..)
    });
    if joined {
        return vec![(0..word.len(), ease(progress))];
    }
    /// Letters the edge of the light spans.
    const EDGE: f32 = 1.6;
    let count = word.trim_end().chars().count().max(1) as f32;
    let front = progress * (count - 1. + EDGE);
    word.char_indices()
        .enumerate()
        .map(|(i, (at, c))| {
            let t = ((front - i as f32) / EDGE).clamp(0., 1.);
            (at..at + c.len_utf8(), ease(t))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::filling;

    #[test]
    fn light_crosses_a_word_letter_by_letter() {
        let lit = |word, at| {
            filling(word, at)
                .into_iter()
                .map(|(_, t)| t)
                .collect::<Vec<_>>()
        };
        assert!(lit("città", 0.).iter().all(|&t| t == 0.));
        assert!(lit("città", 1.).iter().all(|&t| t == 1.));
        let half = lit("時はまくら", 0.5);
        assert!(half.is_sorted_by(|a, b| a >= b));
        assert_eq!((half[0], half[4]), (1., 0.));
        assert_eq!(filling("città", 0.5).last().unwrap().0, 4..6);
        // Arabic letters join, so the word stays one piece.
        assert_eq!(filling("سلام", 0.5), [(0..8, 0.5)]);
    }
}

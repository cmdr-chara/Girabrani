//! Visual tokens for the shared Rune screens and playback controls.
#![forbid(unsafe_code)]

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    #[default]
    Liquid,
    Material,
    Miuix,
}

pub struct Tokens {
    pub name: &'static str,
    pub accent: u32,
    pub destructive: u32,
    pub background: u32,
    pub cover_radius: f32,
    pub group_radius: f32,
    pub dock_radius: f32,
    pub blur: f32,
    pub dock: Dock,
    pub player: PlayerTokens,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MiniPlay {
    Plain,
    Ring,
    Rounded,
}

#[derive(Clone, Copy)]
pub struct Dock {
    pub play: MiniPlay,
    pub surface: u32,
    pub opacity: f32,
    pub saturation: f32,
    pub mini_radius: f32,
    pub art_size: f32,
    pub art_inset: f32,
    pub art_corners: [f32; 4],
    pub bounce: f32,
}

pub struct PlayerTokens {
    pub immersive: bool,
    pub wave: bool,
    pub side_size: f32,
    pub title: f32,
    pub radius: f32,
    pub play_width: f32,
    pub play_icon: f32,
    pub play_radius: f32,
    pub play_fill: bool,
    pub side_fill: f32,
    pub rail: f32,
    pub thumb: (f32, f32),
}

impl Style {
    pub fn offers_finish(self) -> bool {
        self == Self::Liquid
    }

    pub fn offers_detached_search(self) -> bool {
        self == Self::Liquid
    }

    pub fn next(self) -> Self {
        match self {
            Self::Liquid => Self::Material,
            Self::Material => Self::Miuix,
            Self::Miuix => Self::Liquid,
        }
    }

    /// This style in the listener's own color. Its accent reads on every surface.
    pub fn themed(self, dark: bool, theme: Option<Seed>) -> Tokens {
        self.palette(dark, theme, false)
    }

    /// Liquid settings use deeper washes for artwork than for a saved accent.
    pub fn palette(self, dark: bool, theme: Option<Seed>, dynamic: bool) -> Tokens {
        let mut tokens = self.tokens(dark);
        let Some([hue, saturation]) = theme else {
            return tokens;
        };
        let (background, surface, steps) = match (self, dark, dynamic) {
            (Self::Liquid, true, true) => ((70, 10), (54, 16), 69..=100),
            (Self::Liquid, false, true) => ((84, 94), (72, 98), 0..=44),
            (Self::Material, true, _) => ((70, 8), (55, 15), 80..=100),
            (_, true, _) => ((50, 7), (40, 14), 60..=100),
            (_, false, _) => ((50, 96), (40, 98), 0..=46),
        };
        let wash =
            |(strength, lightness): (u16, u16)| hsl(hue, saturation * strength / 100, lightness);
        tokens.background = wash(background);
        tokens.dock.surface = wash(surface);
        let reads = |&color: &u32| {
            [tokens.background, tokens.dock.surface]
                .iter()
                .all(|&under| contrast(color, under) >= 4.5)
        };
        let accents = steps.map(|light| hsl(hue, saturation, light));
        tokens.accent = if dark {
            accents.into_iter().find(reads)
        } else {
            accents.rev().find(reads)
        }
        .unwrap_or(tokens.accent);
        tokens
    }

    pub fn tokens(self, dark: bool) -> Tokens {
        match self {
            Self::Liquid => Tokens {
                name: "Liquid Glass",
                accent: if dark { 0xff7186 } else { 0xc8173c },
                destructive: if dark { 0xff8091 } else { 0xb81333 },
                background: if dark { 0x17161c } else { 0xf2f2f7 },
                cover_radius: 10.0,
                group_radius: 22.0,
                dock_radius: 26.0,
                blur: 14.0,
                dock: Dock {
                    play: MiniPlay::Plain,
                    surface: if dark { 0x26262c } else { 0xffffff },
                    opacity: 0.76,
                    saturation: 1.65,
                    mini_radius: 40.0,
                    art_size: 50.0,
                    art_inset: 4.0,
                    art_corners: [25.0, 10.0, 10.0, 25.0],
                    bounce: 0.19,
                },
                player: PlayerTokens {
                    immersive: true,
                    wave: false,
                    side_size: 52.0,
                    title: 28.0,
                    radius: 12.0,
                    play_width: 68.0,
                    play_icon: 40.,
                    play_radius: 34.0,
                    play_fill: false,
                    side_fill: 0.0,
                    rail: 6.0,
                    thumb: (6.0, 18.0),
                },
            },
            Self::Material => Tokens {
                name: "Material Glass",
                accent: if dark { 0xb3c6fc } else { 0x435b91 },
                destructive: if dark { 0xffb4ab } else { 0xba1a1a },
                background: if dark { 0x0c192c } else { 0xf4f6ff },
                cover_radius: 18.0,
                group_radius: 28.0,
                dock_radius: 18.0,
                blur: 6.0,
                dock: Dock {
                    play: MiniPlay::Ring,
                    surface: if dark { 0x323139 } else { 0xeae9ef },
                    opacity: 0.91,
                    saturation: 1.12,
                    mini_radius: 40.0,
                    art_size: 56.0,
                    art_inset: 4.0,
                    art_corners: [28.0, 11.0, 11.0, 28.0],
                    bounce: 0.08,
                },
                player: PlayerTokens {
                    immersive: false,
                    wave: true,
                    side_size: 54.0,
                    title: 28.0,
                    radius: 38.0,
                    play_width: 96.0,
                    play_icon: 30.,
                    play_radius: 24.0,
                    play_fill: true,
                    side_fill: 0.14,
                    rail: 4.0,
                    thumb: (5.0, 22.0),
                },
            },
            Self::Miuix => Tokens {
                name: "Miuix",
                accent: if dark { 0x80b9ff } else { 0x1460d1 },
                destructive: if dark { 0xff8585 } else { 0xb81724 },
                background: if dark { 0x101114 } else { 0xf6f6f8 },
                cover_radius: 7.0,
                group_radius: 16.0,
                dock_radius: 40.0,
                blur: 28.0,
                dock: Dock {
                    play: MiniPlay::Rounded,
                    surface: if dark { 0x28282d } else { 0xffffff },
                    opacity: if dark { 0.6 } else { 0.74 },
                    saturation: 1.8,
                    mini_radius: 24.0,
                    art_size: 52.0,
                    art_inset: 8.0,
                    art_corners: [16.0; 4],
                    bounce: 0.04,
                },
                player: PlayerTokens {
                    immersive: false,
                    wave: false,
                    side_size: 52.0,
                    title: 28.0,
                    radius: 22.0,
                    play_width: 84.0,
                    play_icon: 28.,
                    play_radius: 24.0,
                    play_fill: true,
                    side_fill: 0.0,
                    rail: 10.0,
                    thumb: (11.0, 11.0),
                },
            },
        }
    }
}

/// Colors sampled once from the decoded sleeve. No display readback.
#[derive(Clone, Copy)]
pub struct Artwork {
    highlight: u32,
    shade: u32,
    vivid: u32,
    dominant: u32,
    liquid: PlayerColors,
    sheet: [PlayerColors; 2],
    collection: [PlayerColors; 2],
    pub header_scrim: f32,
}

// Match ArtworkTint.seedOf in Compose without retaining the sampled pixels.
#[derive(Default, Clone, Copy)]
struct HueBucket {
    weight: f32,
    channels: [u32; 3],
    count: u32,
}

impl HueBucket {
    fn sample(buckets: &mut [Self; 24], rgb: [u32; 3], chroma: u32) {
        let [r, g, b] = rgb.map(|c| c as f32 / 255.);
        let high = r.max(g).max(b);
        let lightness = (high + r.min(g).min(b)) / 2.;
        if !(0.08..=0.94).contains(&lightness) {
            return;
        }
        let delta = chroma as f32 / 255.;
        let saturation = delta / (1. - (2. * lightness - 1.).abs());
        if saturation < 0.12 {
            return;
        }
        let hue = if high == r {
            ((g - b) / delta).rem_euclid(6.)
        } else if high == g {
            (b - r) / delta + 2.
        } else {
            (r - g) / delta + 4.
        };
        let bucket = &mut buckets[(hue * 4.) as usize % 24];
        bucket.weight += saturation * (1. - (lightness - 0.5).abs() * 1.6);
        bucket.count += 1;
        for (sum, value) in bucket.channels.iter_mut().zip(rgb) {
            *sum += value;
        }
    }

    fn tone(self, min: u32, max: u32) -> u32 {
        // Normalizing the sums gives the same hue as normalizing the mean.
        // Bound both ends of each tone so even vivid yellow stays readable.
        let [r, g, b] = self.channels;
        let low = r.min(g).min(b);
        let range = r.max(g).max(b) - low;
        if range == 0 {
            return (min + max) / 2 * 0x010101;
        }
        let [r, g, b] = self.channels.map(|c| min + (c - low) * (max - min) / range);
        r << 16 | g << 8 | b
    }

    // HSL at a fixed hue is linear between the low and high RGB channels.
    fn hsl(self, saturation: f32, lightness: f32) -> u32 {
        let spread = saturation * lightness.min(1. - lightness);
        self.tone(
            ((lightness - spread) * 255.).round() as u32,
            ((lightness + spread) * 255.).round() as u32,
        )
    }

    fn sheet(self, dark: bool, edge: Option<u32>) -> PlayerColors {
        let dark = match edge.map(luminance) {
            Some(y) if y < 0.12 => true,
            Some(y) if y > 0.45 => false,
            _ => dark,
        };
        let edge_lightness = edge.map(|rgb| {
            let channels = [rgb >> 16, (rgb >> 8) & 255, rgb & 255];
            (*channels.iter().max().unwrap() + *channels.iter().min().unwrap()) as f32 / 510.
        });
        let max = *self.channels.iter().max().unwrap() as f32;
        let min = *self.channels.iter().min().unwrap() as f32;
        let range = self.count as f32 * 255.;
        let saturation = (max - min) / (range - (range - max - min).abs()).max(1.);
        let (base, mut lightness, ink_saturation) = if dark {
            let level = edge_lightness.unwrap_or(0.15).clamp(0.05, 0.2);
            let scale = edge_lightness.map_or(1., |l| (l / 0.2).clamp(0.35, 1.));
            (
                self.hsl(saturation.min(0.55) * 0.75 * scale, level),
                0.80,
                (saturation * 0.9 + 0.15).min(0.75),
            )
        } else {
            let level = edge_lightness.unwrap_or(0.90).clamp(0.82, 0.95);
            (
                self.hsl(saturation.min(0.6) * 0.65, level),
                0.24,
                (saturation * 0.9 + 0.2).min(0.8),
            )
        };
        let background = luminance(base) + 0.05;
        let mut primary = self.hsl(ink_saturation, lightness);
        for _ in 0..7 {
            let ink = luminance(primary) + 0.05;
            if ink.max(background) / ink.min(background) >= 7.
                || (dark && lightness >= 0.97)
                || (!dark && lightness <= 0.04)
            {
                break;
            }
            lightness = (lightness + if dark { 0.03 } else { -0.03 }).clamp(0., 1.);
            primary = self.hsl(ink_saturation, lightness);
        }
        PlayerColors {
            base,
            top: base,
            primary,
            secondary: mix(base, primary, 0.68),
            accent: primary,
        }
    }

    fn liquid_colors(self) -> PlayerColors {
        PlayerColors {
            base: self.tone(30, 72),
            top: self.tone(35, 80),
            primary: self.tone(221, 255),
            secondary: self.tone(185, 229),
            accent: self.tone(169, 255),
        }
    }
}

impl Artwork {
    /// The winning hue bucket covers a broad area of the sleeve. The most
    /// saturated single pixel can be a tiny reflection of a different color.
    pub fn dominant_seed(self) -> Seed {
        seed(self.dominant)
    }

    /// Raw cover colours for the record and its reflections, away from text.
    pub fn vinyl_colors(self) -> [u32; 3] {
        [self.vivid, self.highlight, self.dominant]
    }

    /// Sample the same 16 × 16 cell centers as Girabrani's ImageBitmap.samplePixels.
    pub fn from_image(width: u32, height: u32, rgba: &[u8]) -> Self {
        let (width, height) = (width as usize, height as usize);
        if width == 0 || height == 0 || width > rgba.len() / 4 / height {
            return Self::from_rgba(&[]);
        }
        let (pixels, _) = rgba.as_chunks::<4>();
        let samples = (0..256).map(|i| {
            let x = (2 * (i % 16) + 1) * (width - 1) / 32;
            let y = (2 * (i / 16) + 1) * (height - 1) / 32;
            &pixels[y * width + x]
        });
        let mut artwork = Self::sample(samples.clone());
        // Kotlin protects white status icons using the 90th percentile of the top quarter.
        let mut header = [0u32; 64];
        for (color, &[r, g, b, _]) in header.iter_mut().zip(samples) {
            *color = u32::from_be_bytes([0, r, g, b]);
        }
        header.sort_by_cached_key(|&rgb| luminance(rgb).to_bits());
        let bright = header[(header.len() - 1) * 9 / 10];
        artwork.header_scrim = (0..=56)
            .map(|i| i as f32 / 100.)
            .find(|&alpha| luminance(mix(bright, 0, alpha)) + 0.05 <= 1.05 / 4.5)
            .unwrap_or(0.56);
        artwork
    }

    pub fn collection_colors(self, dark: bool) -> PlayerColors {
        self.collection[dark as usize]
    }

    pub fn from_rgba(rgba: &[u8]) -> Self {
        let (pixels, _) = rgba.as_chunks::<4>();
        let stride = pixels.len().div_ceil(1024).max(1);
        Self::sample(pixels.iter().step_by(stride))
    }

    fn sample<'a>(pixels: impl ExactSizeIterator<Item = &'a [u8; 4]>) -> Self {
        let mut highlight = 0xb6a6ff;
        let mut shade = 0x211f29;
        let mut best = 0;
        let mut vivid = 0x6441dc;
        let mut saturation = 0;
        let mut darkest = u32::MAX;
        let mut hues = [HueBucket::default(); 24];
        let bottom_start = pixels.len() * 3 / 4;
        let mut bottom = [0u32; 3];
        let mut count = 0;
        for (index, pixel) in pixels.enumerate() {
            if pixel[3] < 128 {
                continue;
            }
            let [r, g, b] = [pixel[0], pixel[1], pixel[2]].map(u32::from);
            if index >= bottom_start {
                for (sum, channel) in bottom.iter_mut().zip([r, g, b]) {
                    *sum += channel;
                }
                count += 1;
            }
            let rgb = r << 16 | g << 8 | b;
            let light = (3 * r + 6 * g + b) / 10;
            let chroma = r.max(g).max(b) - r.min(g).min(b);
            HueBucket::sample(&mut hues, [r, g, b], chroma);
            let score = chroma + light;
            if chroma > saturation {
                saturation = chroma;
                vivid = rgb;
            }
            if score > best {
                highlight = rgb;
                best = score;
            }
            if light < darkest {
                shade = rgb;
                darkest = light;
            }
        }
        let dominant = hues.into_iter().fold(HueBucket::default(), |best, sample| {
            if sample.weight > best.weight {
                sample
            } else {
                best
            }
        });
        let edge = (count > 0).then(|| {
            let [r, g, b] = bottom.map(|sum| sum / count);
            r << 16 | g << 8 | b
        });
        Self {
            highlight,
            shade,
            vivid,
            dominant: dominant.tone(5, 206),
            liquid: dominant.liquid_colors(),
            sheet: [false, true].map(|dark| dominant.sheet(dark, edge)),
            // Collection pages follow system appearance even on very bright covers.
            collection: [false, true].map(|dark| dominant.sheet(dark, None)),
            header_scrim: 0.,
        }
    }
}

#[derive(Clone, Copy)]
pub struct PlayerColors {
    pub top: u32,
    pub base: u32,
    pub primary: u32,
    pub secondary: u32,
    pub accent: u32,
}

fn contrast(a: u32, b: u32) -> f32 {
    let (a, b) = (luminance(a) + 0.05, luminance(b) + 0.05);
    a.max(b) / a.min(b)
}

/// Hue in degrees, saturation and lightness in percent.
/// Hue in degrees and saturation in percent.
pub type Seed = [u16; 2];

pub fn seed(rgb: u32) -> Seed {
    let [r, g, b] = [16, 8, 0].map(|shift| ((rgb >> shift) & 255) as f32 / 255.);
    let (high, low) = (r.max(g).max(b), r.min(g).min(b));
    let spread = high - low;
    if spread == 0. {
        return [0, 0];
    }
    let hue = if high == r {
        ((g - b) / spread).rem_euclid(6.)
    } else if high == g {
        (b - r) / spread + 2.
    } else {
        (r - g) / spread + 4.
    };
    let saturation = spread / (1. - (high + low - 1.).abs());
    [
        (hue * 60.).round() as u16,
        (saturation * 100.).round().min(100.) as u16,
    ]
}

pub fn hsl(hue: u16, saturation: u16, lightness: u16) -> u32 {
    let light = f32::from(lightness.min(100)) / 100.;
    let spread = f32::from(saturation.min(100)) / 100. * light.min(1. - light);
    let channel = |shift: f32| {
        let k = (shift + f32::from(hue) / 30.) % 12.;
        ((light - spread * (k - 3.).min(9. - k).clamp(-1., 1.)) * 255.).round() as u32
    };
    channel(0.) << 16 | channel(8.) << 8 | channel(4.)
}

impl PlayerColors {
    /// A page filled with exactly the chosen color. The ink is whichever of black and white
    /// reads better on it, so every choice stays legible.
    pub fn filled(base: u32) -> Self {
        const LIGHT: u32 = 0xffffff;
        const DARK: u32 = 0x000000;
        let primary = if contrast(LIGHT, base) >= contrast(DARK, base) {
            LIGHT
        } else {
            DARK
        };
        let secondary = [0.24, 0.16, 0.08]
            .into_iter()
            .map(|fade| mix(primary, base, fade))
            .find(|&ink| contrast(ink, base) >= 4.5)
            .unwrap_or(primary);
        Self {
            top: base,
            base,
            primary,
            secondary,
            accent: primary,
        }
    }
}

fn luminance(rgb: u32) -> f32 {
    let linear = |shift: u32| {
        let value = ((rgb >> shift) & 255) as f32 / 255.;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(16) + 0.7152 * linear(8) + 0.0722 * linear(0)
}

pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let channel = |shift: u32| {
        let left = ((a >> shift) & 255) as f32;
        let right = ((b >> shift) & 255) as f32;
        (left + (right - left) * t).round() as u32
    };
    channel(16) << 16 | channel(8) << 8 | channel(0)
}

impl Style {
    pub fn sheet_colors(self, art: Artwork, dark: bool, hero: bool) -> PlayerColors {
        if self == Self::Liquid && hero {
            art.sheet[dark as usize]
        } else {
            self.player_colors(art, dark)
        }
    }

    /// Two cover-derived lights and a shadow for the immersive player.
    pub fn player_lights(self, art: Artwork, dark: bool) -> [u32; 3] {
        let base = self.player_colors(art, dark).base;
        if !dark && self != Self::Liquid {
            return [
                mix(base, art.vivid, 0.12),
                mix(base, art.highlight, 0.16),
                mix(base, 0xffffff, 0.62),
            ];
        }
        // Yellow needs more dimming than blue behind the same pale text.
        let dim = |rgb: u32| {
            let [r, g, b] = [16, 8, 0].map(|shift: u32| ((rgb >> shift) & 255) as f32);
            let brightness = (0.2126 * r * r + 0.7152 * g * g + 0.0722 * b * b).sqrt();
            mix(0, rgb, (62. / brightness.max(1.)).min(0.78))
        };
        // Keep the dominant hue distinct from a bright detail in the photograph.
        [
            dim(art.dominant),
            dim(art.highlight),
            mix(base, 0x070509, 0.74),
        ]
    }

    pub fn player_colors(self, art: Artwork, dark: bool) -> PlayerColors {
        let Artwork {
            highlight,
            shade,
            vivid,
            liquid,
            ..
        } = art;
        let ink = mix(shade, 0x080812, 0.82);
        let deep = mix(vivid, shade, 0.25);
        // Bound the brightest channel of the foreground on light surfaces.
        let peak = (deep >> 16).max((deep >> 8) & 255).max(deep & 255);
        let accent = mix(0, deep, (109.0 / peak.max(1) as f32).min(1.0));
        let (base, top, primary, accent) = match self {
            Self::Liquid => return liquid,
            _ if dark => (
                ink,
                mix(ink, highlight, 0.15),
                0xffffff,
                mix(highlight, 0xffffff, 0.55),
            ),
            Self::Material => (
                mix(highlight, 0xfffafa, 0.82),
                mix(highlight, 0xfffafa, 0.75),
                ink,
                mix(accent, ink, 0.13),
            ),
            Self::Miuix => (0xf8f8fa, mix(highlight, 0xffffff, 0.76), 0x1a1921, accent),
        };
        PlayerColors {
            base,
            top,
            primary,
            secondary: mix(primary, base, 0.20),
            accent,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_theme_keeps_its_accent_and_text_readable() {
        assert_eq!(seed(hsl(208, 80, 50)), [208, 80]);
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            for hue in (0..=360).step_by(6) {
                for saturation in (0..=100).step_by(10) {
                    for (dark, ink) in [(true, 0xc1bccb), (false, 0x615d6c)] {
                        for dynamic in [false, true] {
                            let tokens = style.palette(dark, Some([hue, saturation]), dynamic);
                            for under in [tokens.background, tokens.dock.surface] {
                                assert!(
                                    contrast(tokens.accent, under) >= 4.5,
                                    "{hue} {saturation}"
                                );
                                assert!(contrast(ink, under) >= 4.5, "{hue} {saturation}");
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn every_chosen_page_color_keeps_its_text_readable() {
        assert_eq!(hsl(0, 100, 50), 0xff0000);
        assert_eq!(hsl(120, 100, 50), 0x00ff00);
        assert_eq!(hsl(240, 0, 100), 0xffffff);
        for hue in (0..=360).step_by(6) {
            for saturation in [0, 50, 100] {
                for lightness in (0..=100).step_by(4) {
                    let colors = PlayerColors::filled(hsl(hue, saturation, lightness));
                    for ink in [colors.primary, colors.secondary, colors.accent] {
                        assert!(contrast(ink, colors.base) >= 4.5, "{hue} {lightness}");
                    }
                }
            }
        }
    }
}

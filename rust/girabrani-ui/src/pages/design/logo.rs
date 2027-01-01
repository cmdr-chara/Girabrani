//! Decoded off the UI thread. Keep the original file for reversible edits.
use super::{State, covers, motion};
use rune::{Align, El, Pixels, SurfaceFit, el, image};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

const SIZE: [u32; 2] = [960, 336];

pub(crate) enum Logo {
    Image {
        original: Pixels,
        cutout: Option<Pixels>,
    },
    Animated {
        frames: Pixels,
        poster: Pixels,
    },
    Video(PathBuf),
}

impl Logo {
    pub(super) fn load(directory: &Path, name: &str) -> Option<Self> {
        let hash = name.strip_prefix("clip-").unwrap_or(name);
        if hash.len() != 16 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        if name.starts_with("clip-") {
            let path = directory.join(format!("{hash}.mp4"));
            return (motion::AVAILABLE && path.is_file()).then_some(Self::Video(path));
        }
        Self::decode(&covers::read(fs::File::open(directory.join(hash)).ok()?)?)
    }

    pub(super) fn import(directory: &Path, file: rune::FileHandle) -> Option<(String, Self)> {
        if motion::AVAILABLE
            && file.extension().is_some_and(|ext| {
                ext.eq_ignore_ascii_case("mp4") || ext.eq_ignore_ascii_case("mov")
            })
        {
            let hash = motion::cache(directory, file)?;
            return Some((
                format!("clip-{hash}"),
                Self::Video(directory.join(format!("{hash}.mp4"))),
            ));
        }
        let bytes = covers::read(file.reader().ok()?)?;
        let logo = Self::decode(&bytes)?;
        Some((covers::store(directory, &bytes)?, logo))
    }

    pub(super) fn decode(bytes: &[u8]) -> Option<Self> {
        let limits = image::ImageLimits::new()
            .with_max_encoded_bytes(8 * 1024 * 1024)
            .with_max_source_side(8192)
            .with_max_source_pixels(16_777_216)
            .with_max_source_alloc(96 * 1024 * 1024);
        let [width, height] = SIZE;
        if bytes.starts_with(b"GIF89a") || bytes.starts_with(b"GIF87a") {
            let cache = image::ImageCache::new(Arc::new(|| {}));
            let gif = cache.load_resized_with_limits(
                bytes,
                SIZE.map(|n| n as f32),
                1.,
                SurfaceFit::Fit,
                limits.with_stream_animations_over(2 * 1024 * 1024),
            );
            gif.wait().ok()?;
            if gif.is_animated() {
                let paused = image::AnimationControl::new();
                paused.pause();
                paused.seek_frame(0);
                return Some(Self::Animated {
                    frames: gif.pixels().clone(),
                    poster: gif.controlled(&paused),
                });
            }
        }
        let (w, h, mut rgba) = if bytes
            .strip_prefix(&[0xef, 0xbb, 0xbf])
            .unwrap_or(bytes)
            .trim_ascii_start()
            .starts_with(b"<")
        {
            let options = image::SvgRasterOptions::new(width)
                .limits(limits)
                .reject_dropped_text(true);
            image::svg_rgba_with_options(bytes, &options).ok()?
        } else {
            image::raster_rgba_contain(bytes, width, height, limits).ok()?
        };
        let (w, h) = (w as usize, h as usize);
        let original = trim(w, h, &rgba)?;
        let cutout = remove_background(w, h, &mut rgba);
        Some(Self::Image { original, cutout })
    }

    pub(super) fn can_cutout(&self) -> bool {
        matches!(
            self,
            Self::Image {
                cutout: Some(_),
                ..
            }
        )
    }

    /// Also return the aspect ratio so title effects traverse the visible ink,
    /// even when the logo only takes up a small part of a wide heading.
    pub(crate) fn element(
        &self,
        active: Option<&State>,
        cutout: bool,
        text: impl FnOnce() -> El,
        align: Align,
        height: f32,
        name: &str,
    ) -> (El, f32) {
        let image = el().w_full().h(height).role("img").label(name);
        let pixels = match self {
            Self::Image {
                original,
                cutout: alternative,
            } => {
                if cutout {
                    alternative.as_ref().unwrap_or(original)
                } else {
                    original
                }
            }
            Self::Animated { frames, poster } => {
                if active.is_some() {
                    frames
                } else {
                    poster
                }
            }
            Self::Video(path) => {
                let Some(s) = active else { return (text(), 0.) };
                let slot = &s.pages.motion.logo;
                let key = format!(
                    "logo-{}-{}",
                    path.file_stem().unwrap_or_default().to_string_lossy(),
                    s.pages.current() == Some(super::Route::Design)
                );
                let base = if slot.failed() {
                    image.child(text())
                } else {
                    image
                };
                let video = slot.surface(base, key, path.clone(), SurfaceFit::Fit, |covers| {
                    &mut covers.logo
                });
                // The page and the shader can both supply an outer key.
                return (
                    el().w_full()
                        .child(video.surface_anchor(align, Align::Center)),
                    0.,
                );
            }
        };
        let (w, h) = pixels.size();
        (
            image
                .pixels_fit(pixels, SurfaceFit::Fit)
                .surface_anchor(align, Align::Center),
            w as f32 / h.max(1) as f32,
        )
    }
}

/// Suggest a color key only for opaque, matching corners. Feather JPEG noise and
/// antialiased edges, leaving existing transparency and the original file alone.
fn remove_background(w: usize, h: usize, rgba: &mut [u8]) -> Option<Pixels> {
    let bg = [rgba[0], rgba[1], rgba[2]];
    let distance = |p: &[u8]| (0..3).map(|i| p[i].abs_diff(bg[i])).max().unwrap();
    for index in [0, w - 1, w * (h - 1), w * h - 1] {
        let p = &rgba[4 * index..][..4];
        if p[3] < 250 || distance(p) > 18 {
            return None;
        }
    }
    for p in rgba.as_chunks_mut::<4>().0 {
        let alpha = (distance(p) as f32 - 16.) / 48.;
        p[3] = (p[3] as f32 * alpha.clamp(0., 1.)).round() as u8;
    }
    trim(w, h, rgba)
}

/// Drops the transparent border, so logos line up with the text around them.
pub(super) fn trim(w: usize, h: usize, rgba: &[u8]) -> Option<rune::Pixels> {
    let solid = |x: usize, y: usize| rgba[(y * w + x) * 4 + 3] > 8;
    let top = (0..h).find(|&y| (0..w).any(|x| solid(x, y)))?;
    let bottom = (top..h).rev().find(|&y| (0..w).any(|x| solid(x, y)))?;
    let left = (0..w).find(|&x| (top..=bottom).any(|y| solid(x, y)))?;
    let right = (left..w)
        .rev()
        .find(|&x| (top..=bottom).any(|y| solid(x, y)))?;
    let pixels: Vec<u8> = (top..=bottom)
        .flat_map(|y| &rgba[(y * w + left) * 4..(y * w + right + 1) * 4])
        .copied()
        .collect();
    let size = [right - left + 1, bottom - top + 1].map(|n| n as u32);
    Some(rune::Pixels::from_rgba(size[0], size[1], pixels))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vector_logo_keeps_original_and_a_trimmed_alternative() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50">
            <rect width="100" height="50" fill="white"/>
            <rect x="25" y="10" width="50" height="30" fill="black"/>
        </svg>"#;
        let Logo::Image {
            original,
            cutout: Some(cutout),
        } = Logo::decode(svg).unwrap()
        else {
            panic!()
        };
        let size = |p: &Pixels| p.with_rgba(|w, h, _| (w, h)).unwrap();
        assert_eq!(size(&original), (960, 480));
        assert_eq!(size(&cutout), (480, 288));
        assert!(Logo::decode(b"<svg></svg>").is_none());
        assert!(Logo::decode(b"GIF89a").is_none());
        assert!(Logo::load(Path::new("."), "clip-../../secret.txt").is_none());
    }

    #[test]
    fn background_removal_ignores_transparent_and_mismatched_corners() {
        let mut rgba = [255; 4 * 3 * 3];
        rgba[0] = 100;
        assert!(remove_background(3, 3, &mut rgba).is_none());
        rgba[0] = 255;
        rgba[3] = 0;
        assert!(remove_background(3, 3, &mut rgba).is_none());
        rgba[3] = 255;
        assert!(remove_background(3, 3, &mut rgba).is_none());
    }

    #[test]
    fn animated_gif_keeps_a_separate_poster() {
        // Two one-pixel frames alternating between black and white.
        let mut gif = b"GIF89a\x01\0\x01\0\x80\0\0\0\0\0\xff\xff\xff".to_vec();
        for code in [0x44, 0x4c] {
            gif.extend_from_slice(b"!\xf9\x04\0\x0a\0\0\0,\0\0\0\0\x01\0\x01\0\0\x02\x02");
            gif.extend_from_slice(&[code, 1, 0]);
        }
        gif.push(b';');
        assert!(matches!(Logo::decode(&gif), Some(Logo::Animated { .. })));
    }
}

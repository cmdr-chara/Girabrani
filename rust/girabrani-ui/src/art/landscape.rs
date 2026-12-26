//! A small series of landscape prints for local tracks without artwork.
//! Use the same seed when promoting a thumbnail to the player.
use super::{Cover, Pixels};
use girabrani_library::LocalTrack;
use std::sync::{Arc, Mutex, OnceLock};

type Rgb = [f32; 3];
const PALETTES: [(Rgb, Rgb, Rgb); 6] = [
    ([22., 16., 65.], [192., 53., 111.], [255., 185., 99.]),
    ([7., 23., 57.], [15., 96., 146.], [107., 243., 219.]),
    ([27., 16., 65.], [99., 77., 209.], [255., 175., 216.]),
    ([49., 15., 39.], [239., 75., 44.], [255., 216., 119.]),
    ([7., 34., 44.], [49., 139., 124.], [251., 219., 145.]),
    ([17., 15., 63.], [42., 80., 209.], [255., 146., 106.]),
];

fn seed(track: &LocalTrack) -> u32 {
    let release = track.album.as_ref().unwrap_or(&track.title);
    track
        .album_artist
        .as_ref()
        .unwrap_or(&track.artist)
        .bytes()
        .chain([0])
        .chain(release.bytes())
        .fold(0x811c9dc5_u32, |hash, b| {
            (hash ^ u32::from(b)).wrapping_mul(16777619)
        })
}

// The render depends only on the seed and size. Share the last print between
// readers, releasing the lock before drawing either size.
#[derive(Default)]
pub(super) struct Cache(Mutex<Arc<Print>>);

#[derive(Default)]
struct Print {
    seed: u32,
    thumb: OnceLock<Pixels>,
    full: OnceLock<Pixels>,
}

impl Cache {
    pub(super) fn cover(&self, track: &LocalTrack, preview: bool) -> Cover {
        let seed = seed(track);
        let print = {
            let mut last = self.0.lock().unwrap_or_else(|e| e.into_inner());
            if last.seed != seed {
                *last = Arc::new(Print {
                    seed,
                    ..Default::default()
                });
            }
            Arc::clone(&last)
        };
        print.cover(preview)
    }
}

impl Print {
    fn cover(&self, preview: bool) -> Cover {
        let thumb = self.thumb.get_or_init(|| render(self.seed, 128)).clone();
        let full = if preview {
            Pixels::default()
        } else {
            self.full.get_or_init(|| render(self.seed, 512)).clone()
        };
        Cover { full, thumb }
    }
}

pub(super) fn fallback(track: &LocalTrack, preview: bool) -> Cover {
    Print {
        seed: seed(track),
        ..Default::default()
    }
    .cover(preview)
}

fn mix(a: Rgb, b: Rgb, amount: f32) -> Rgb {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * amount)
}

fn render(seed: u32, side: u32) -> Pixels {
    let (night, dusk, dawn) = PALETTES[seed as usize % PALETTES.len()];
    let [_, horizontal, vertical, phase] = seed.to_le_bytes().map(|v| f32::from(v) / 255.);
    let sun = (0.29 + horizontal * 0.42, 0.29 + vertical * 0.16);
    let radius = 0.12 + 0.09 * phase;
    let mut noise = seed;
    let mut bytes = vec![0; (side * side * 4) as usize];
    for col in 0..side {
        let x = (col as f32 + 0.5) / side as f32;
        let hills: [f32; 5] = std::array::from_fn(|i| {
            let layer = i as f32;
            let angle = x * (5. + layer) + phase * 10. + layer * 2.4;
            0.49 + layer * 0.095
                + 0.09 * angle.sin()
                + 0.018 * (3.1 * angle).sin()
                + 0.005 * (9. * angle).cos()
        });
        for row in 0..side {
            let y = (row as f32 + 0.5) / side as f32;
            let distance = ((x - sun.0).powi(2) + (y - sun.1).powi(2)).sqrt();
            let sky = mix(night, dusk, (y * 2.).min(1.));
            let glow = (0.32 + y - distance).clamp(0., 1.);
            let mut color = mix(sky, dawn, glow);
            if distance < radius {
                color = mix(
                    [255., 250., 218.],
                    dawn,
                    (y - sun.1 + radius) / (2. * radius),
                );
            }
            for (i, ridge) in hills.iter().enumerate().rev() {
                if y > *ridge {
                    let haze = (y - ridge) * 1.4;
                    color = mix(night, dusk, (0.73 - i as f32 * 0.19 + haze).clamp(0., 1.));
                    break;
                }
            }
            noise = noise.wrapping_mul(1664525).wrapping_add(1013904223);
            let grain = (noise >> 24) as f32 * 0.075 - 9.5;
            let offset = ((row * side + col) * 4) as usize;
            bytes[offset..offset + 3].copy_from_slice(&color.map(|v| (v + grain) as u8));
            bytes[offset + 3] = 255;
        }
    }
    Pixels::from_rgba(side, side, bytes)
}

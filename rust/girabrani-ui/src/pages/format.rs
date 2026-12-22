//! What the song on screen is made of: codec, resolution, bitrate and size.
use super::*;

#[derive(Default)]
pub(super) struct Details {
    size: Option<(usize, u64)>,
    copied: bool,
}

struct Quality {
    codec: &'static str,
    /// In kHz.
    rate: Option<&'static str>,
    bits: Option<u32>,
}

impl Quality {
    fn new(i: usize, t: &Strings) -> Self {
        let mut quality = Self {
            codec: "",
            rate: None,
            bits: girabrani_library::local_track(i).and_then(|file| file.bit_depth),
        };
        for part in t.track_quality(i).split(" · ").filter(|part| *part != "—") {
            if let Some(rate) = part.strip_suffix(" kHz") {
                quality.rate = Some(rate);
            } else if let Some(bits) = part.strip_suffix("-bit") {
                quality.bits = bits.parse().ok();
            } else {
                quality.codec = part;
            }
        }
        quality
    }

    fn tier(&self) -> Option<&'static str> {
        let lossless =
            ["FLAC", "ALAC", "WAV", "AIFF"].contains(&self.codec) || self.codec.starts_with("PCM ");
        let rate = self.rate.and_then(|rate| rate.parse::<f32>().ok());
        lossless.then_some(if rate.is_some_and(|rate| rate > 48.) {
            "Hi-Res Lossless"
        } else {
            "Lossless"
        })
    }
}

impl State {
    /// Reads the file size away from the frame loop.
    pub(super) fn prepare_format(&mut self, i: usize) {
        self.pages.format = Details::default();
        let Some(file) = girabrani_library::local_track(i) else {
            return;
        };
        let size = move || Some((i, file.open().ok()?.metadata().ok()?.len()));
        let Some(handle) = self.handle.clone() else {
            self.pages.format.size = size();
            return;
        };
        std::thread::spawn(move || {
            let size = size();
            handle.update(move |s, _| {
                if s.pages.current() == Some(Route::Format(i)) {
                    s.pages.format.size = size;
                }
            });
        });
    }
}

fn fields(s: &State, i: usize, t: &Strings) -> Vec<(&'static str, String)> {
    let quality = Quality::new(i, t);
    let mut fields = Vec::new();
    if !quality.codec.is_empty() {
        fields.push((t.codec, quality.codec.to_owned()));
    }
    if let Some(rate) = quality.rate {
        fields.push((t.sample_rate, format!("{rate} kHz")));
    }
    if let Some(bits) = quality.bits {
        fields.push((t.bit_depth, format!("{bits} bit")));
    }
    if let Some(file) = girabrani_library::local_track(i)
        && !quality.codec.is_empty()
    {
        fields.push((
            t.channel_mode,
            t.channels[usize::from(file.mono)].to_owned(),
        ));
    }
    let ms = duration_ms(i);
    let size = s.pages.format.size.filter(|(track, _)| *track == i);
    if let Some((_, bytes)) = size {
        // Includes tags and artwork, so it is an average for the whole file.
        let rate = bytes.saturating_mul(8) / u64::from(ms.max(1));
        fields.push((t.bitrate, format!("≈ {rate} kbps")));
        fields.push((t.file_size, format!("{:.1} MB", bytes as f64 / 1e6)));
    }
    fields.push((t.duration, player::time(ms / 1000)));
    fields
}

pub(super) fn page(s: &State, i: usize, l: Layout, t: &Strings) -> El {
    let track = &s.catalog.tracks()[i];
    let center = |value: &str, size, weight, tint| {
        l.preference_label(value, size, weight, tint)
            .w_full()
            .align(rune::Align::Center)
    };
    let mut header = col()
        .w_full()
        .gap(5.)
        .py(8.)
        .child(crate::artwork(s, i, l).size(112., 112.).self_center())
        .child(center(&track.title, 22., 680., l.primary).pt(8.))
        .child(center(&s.track_credit(i), 14., 450., l.secondary));
    if let Some(tier) = Quality::new(i, t).tier() {
        header = header.child(
            l.preference_label(tier, 13., 620., l.accent)
                .key("format-tier")
                .self_center()
                .px(12.)
                .py(5.)
                .radius(14.)
                .fill(l.accent.alpha(0.12)),
        );
    }
    let fields = fields(s, i, t);
    let rows = fields
        .iter()
        .map(|(name, value)| {
            row()
                .w_full()
                .center_y()
                .px(16.)
                .py(13.)
                .gap(12.)
                .child(
                    l.preference_label(name, 15., 450., l.secondary)
                        .grow(1.)
                        .min_w(0.),
                )
                .child(l.preference_label(value, 16., 580., l.primary))
        })
        .collect();
    let mut text = format!("{} · {}", track.title, s.track_credit(i));
    for (name, value) in &fields {
        text.push_str(&format!("\n{name}: {value}"));
    }
    let (copy, symbol) = if s.pages.format.copied {
        (t.copied, " ✓")
    } else {
        (t.copy, "")
    };
    col()
        .w_full()
        .gap(12.)
        .child(header)
        .child(l.preference_group(rows, 16.))
        .child(
            action("copy-format", &format!("{copy}{symbol}"), l).on_press(
                move |s: &mut State, tx: &mut Tx| {
                    tx.copy(text.clone());
                    s.pages.format.copied = true;
                },
            ),
        )
        .child(routes(l, t, &[Route::Visual, Route::AudioFile(i)]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_lossless_codecs_get_a_tier() {
        let tier = |codec, rate| {
            Quality {
                codec,
                rate: Some(rate),
                bits: None,
            }
            .tier()
        };
        assert_eq!(tier("FLAC", "96"), Some("Hi-Res Lossless"));
        assert_eq!(tier("ALAC", "44.1"), Some("Lossless"));
        assert_eq!(tier("MP3", "48"), None);
    }
}

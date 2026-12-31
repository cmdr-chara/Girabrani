//! What the song on screen is made of: codec, resolution, bitrate and size.
use super::*;

pub(crate) const LOSSLESS: rune::Icon = rune::Icon {
    name: "lossless-wave",
    view: 24.,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" d="M2 12c2.5-9 4-9 6.5 0s4.5 9 7 0 4-9 6.5 0"/>"#,
};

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

    /// Resolution first, the way the player spells it out.
    fn line(&self) -> String {
        let bits = self.bits.map(|bits| format!("{bits}-bit"));
        let rate = self.rate.map(|rate| format!("{rate} kHz"));
        let codec = (!self.codec.is_empty()).then(|| self.codec.to_owned());
        [bits, rate, codec]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ")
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

/// "24-bit · 96 kHz · FLAC", with whatever the file does not say left out.
pub(crate) fn line(i: usize, t: &Strings) -> String {
    Quality::new(i, t).line()
}

/// The badge a lossless song wears, in the player and on its page.
pub(crate) fn tier(i: usize, t: &Strings) -> Option<&'static str> {
    Quality::new(i, t).tier()
}

pub(super) fn page(s: &State, i: usize, l: Layout, t: &Strings, width: f32) -> El {
    let badge = tier(i, t).map(|tier| {
        row()
            .key("format-tier")
            .center_y()
            .min_w(0.)
            .shrink()
            .gap(6.)
            .child(rune::icon(&LOSSLESS, 18. * l.scale).color(l.accent))
            .child(
                l.preference_label(tier, 14., 620., l.accent)
                    .min_w(0.)
                    .shrink(),
            )
    });
    let fields = fields(s, i, t);
    let mut text = format!("{} · {}", s.catalog.tracks()[i].title, s.track_credit(i));
    for (name, value) in &fields {
        text.push_str(&format!("\n{name}: {value}"));
    }
    let (copy, symbol) = if s.pages.format.copied {
        (t.copied, &crate::look::CHECK)
    } else {
        (t.copy, &COPY)
    };
    about_song(s, i, l, width, badge, |width| {
        let copy = command(
            row()
                .key("copy-format")
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    tx.copy(text.clone());
                    s.pages.format.copied = true;
                }),
            symbol,
            copy,
            l,
        );
        let details = fields
            .iter()
            .map(|(name, value)| tools::audio_detail(name, value, false, l, width))
            .collect();
        col()
            .w_full()
            .gap(16.)
            .child(facts(details, l, width))
            .child(commands(
                vec![
                    link(Route::Visual, l, t),
                    link(Route::AudioFile(i), l, t),
                    copy,
                ],
                l,
            ))
    })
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

    #[test]
    fn line_spells_out_what_the_file_says() {
        let line = |bits, rate, codec| Quality { codec, rate, bits }.line();
        assert_eq!(line(Some(24), Some("96"), "FLAC"), "24-bit · 96 kHz · FLAC");
        assert_eq!(line(None, Some("44.1"), "MP3"), "44.1 kHz · MP3");
        assert_eq!(line(None, None, ""), "");
    }
}

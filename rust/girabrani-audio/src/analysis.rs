//! One pass over the decoded source, before any player effects or resampling.
use symphonia::core::errors::{Error, Result};

pub struct Analysis {
    // Quantized RMS of the low and high bands, indexed by source time.
    dynamics: Vec<[u8; 2]>,
    window_ms: u32,
    pub estimated_bpm: Option<u16>,
    pub peaks: [f32; 64],
    pub peak: f32,
    pub peak_ms: u32,
    pub rms: f32,
    pub clip_events: u64,
    pub first_clip_ms: Option<u32>,
    pub silence_ms: Option<(u32, u32)>,
    pub leading_ms: Option<u32>,
    pub trailing_ms: Option<(u32, u32)>,
    /// Ordered silence intervals [start, end) followed by sound.
    pub skippable_ms: Vec<(u32, u32)>,
}

impl Analysis {
    /// Interpolate the envelope at the playhead, including reverse scrubbing.
    pub fn dynamics_at(&self, ms: u32) -> [f32; 2] {
        let frame = ms as f32 / self.window_ms as f32;
        let i = frame as usize;
        let Some(a) = self.dynamics.get(i) else {
            return [0.; 2];
        };
        let b = self.dynamics.get(i + 1).unwrap_or(a);
        std::array::from_fn(|band| {
            let left = f32::from(a[band]);
            (left + (f32::from(b[band]) - left) * frame.fract()) / 255.
        })
    }
}

pub fn analyze(index: usize) -> Result<Analysis> {
    analyze_while(index, || true)
}

pub fn analyze_while(index: usize, current: impl Fn() -> bool) -> Result<Analysis> {
    if let Some(track) = girabrani_library::local_track(index) {
        return analyze_file(track, current);
    }
    let duration = girabrani_library::study_duration_ms(index);
    let frames = duration * (super::RATE / 1000);
    let study = super::study(index);
    let mut samples = (0..frames).map(|i| [f32::from(study(i)) / 32768.; 2]);
    measure(super::RATE, duration, || Ok(samples.next()))
}

/// The longest audio `samples_while` keeps in memory.
const MAX_SAMPLES_SECONDS: u64 = 30 * 60;
/// The most audio reserved up front, whatever duration the file declares.
const RESERVED_SECONDS: u64 = 10 * 60;

/// Every frame of a file and its sample rate, before any player effects.
pub fn samples_while(
    track: &girabrani_library::LocalTrack,
    current: impl Fn() -> bool,
) -> Result<(Vec<[f32; 2]>, u32)> {
    let mut decoder = super::FileStream::from_track(track)?;
    let rate = decoder.sample_rate();
    let declared = u64::from(track.duration_ms) * u64::from(rate) / 1000;
    let samples = collect_samples(rate, declared, || decoder.next_frame(), current)?;
    Ok((samples, rate))
}

// The declared duration comes from the file, so it only sizes the first
// reservation. Fail instead of aborting when memory runs out.
fn collect_samples(
    rate: u32,
    declared: u64,
    mut next: impl FnMut() -> Result<Option<[f32; 2]>>,
    current: impl Fn() -> bool,
) -> Result<Vec<[f32; 2]>> {
    let out_of_memory = |_| Error::IoError(std::io::ErrorKind::OutOfMemory.into());
    let limit = MAX_SAMPLES_SECONDS * u64::from(rate);
    let reserved = declared.min(RESERVED_SECONDS * u64::from(rate));
    let mut samples = Vec::new();
    samples
        .try_reserve_exact(usize::try_from(reserved).unwrap_or(usize::MAX))
        .map_err(out_of_memory)?;
    while let Some(frame) = next()? {
        if samples.len().is_multiple_of(4096) && !current() {
            return Err(Error::IoError(std::io::ErrorKind::Interrupted.into()));
        }
        if samples.len() as u64 >= limit {
            return Err(Error::Unsupported("audio longer than 30 minutes"));
        }
        samples.try_reserve(1).map_err(out_of_memory)?;
        samples.push(frame);
    }
    Ok(samples)
}

pub(super) fn analyze_file(
    track: &girabrani_library::LocalTrack,
    current: impl Fn() -> bool,
) -> Result<Analysis> {
    let mut decoder = super::FileStream::from_track(track)?;
    let mut frames = 0_u64;
    measure(decoder.sample_rate(), track.duration_ms, || {
        if frames.is_multiple_of(4096) && !current() {
            return Err(Error::IoError(std::io::ErrorKind::Interrupted.into()));
        }
        frames += 1;
        decoder.next_frame()
    })
}

// Correlate positive energy changes at 100 Hz, favouring the first strong
// repetition over integer multiples. Ignore weak or isolated onsets.
fn estimate_bpm(levels: &[f32]) -> Option<u16> {
    if levels.len() < 800 {
        return None;
    }
    let mut onsets: Vec<_> = levels.windows(2).map(|w| (w[1] - w[0]).max(0.)).collect();
    let mean = onsets.iter().sum::<f32>() / onsets.len() as f32;
    for v in &mut onsets {
        *v -= mean;
    }
    let energy: f32 = onsets.iter().map(|v| v * v).sum();
    let peak = onsets.iter().copied().fold(0_f32, f32::max);
    if peak < 0.001 || energy < 6. * peak * peak {
        return None;
    }
    let mut best = 0.25;
    let mut tempo = None;
    let correlations = (32..=101)
        .map(|n| {
            onsets
                .iter()
                .zip(&onsets[n..])
                .map(|(a, b)| a * b)
                .sum::<f32>()
        })
        .collect::<Vec<_>>();
    for (lag, &[left, center, right]) in (33..).zip(correlations.array_windows()) {
        let score = (center + 0.75 * (left + right)) / energy;
        if center >= left && center >= right && score > best {
            let offset = (right.max(0.) - left.max(0.)) / (left.max(0.) + center + right.max(0.));
            tempo = Some((6000. / (lag as f32 + offset)).round() as u16);
            best = score * 1.08;
        }
    }
    tempo
}

fn measure(
    rate: u32,
    duration_ms: u32,
    mut next: impl FnMut() -> Result<Option<[f32; 2]>>,
) -> Result<Analysis> {
    let total = (u64::from(duration_ms) * u64::from(rate) / 1000).max(1);
    let time = |frame: u64| (frame * 1000 / u64::from(rate)) as u32;
    let min_silence = (u64::from(rate) * 250).div_ceil(1000);
    let mut analysis = Analysis {
        dynamics: Vec::new(),
        window_ms: duration_ms.div_ceil(45_000).max(40),
        estimated_bpm: None,
        peaks: [0.; 64],
        peak: 0.,
        peak_ms: 0,
        rms: 0.,
        clip_events: 0,
        first_clip_ms: None,
        silence_ms: None,
        leading_ms: None,
        trailing_ms: None,
        skippable_ms: Vec::new(),
    };
    let mut frames = 0_u64;
    let mut energy = 0.;
    let mut quiet = 0;
    let mut longest = (0, 0);
    let mut runs = [0_u8; 2];
    let mut levels = Vec::new();
    let mut block_energy = 0.;
    let mut next_block = u64::from(rate).div_ceil(100);
    // Split at 180 Hz in the existing decoder pass. No analysis in the output
    // callback, and cap the envelope even for incorrect container durations.
    let alpha = 1. - (-std::f32::consts::TAU * 180. / rate as f32).exp();
    let mut low = [0.; 2];
    let mut bands = [0.; 2];
    let mut window_start = 0;
    let window = u64::from(rate) * u64::from(analysis.window_ms);
    let mut boundary = window.div_ceil(1000);
    while let Some(samples) = next()? {
        let peak = samples[0].abs().max(samples[1].abs());
        if analysis.dynamics.len() < 45_000 {
            for channel in 0..2 {
                low[channel] += alpha * (samples[channel] - low[channel]);
                let high = samples[channel] - low[channel];
                bands[0] += low[channel] * low[channel];
                bands[1] += high * high;
            }
            if frames + 1 >= boundary {
                let count = (frames + 1 - window_start) as f32 * 2.;
                analysis
                    .dynamics
                    .push(bands.map(|power| ((power / count).sqrt() * 510.) as u8));
                window_start = frames + 1;
                bands = [0.; 2];
                boundary = (window * (analysis.dynamics.len() as u64 + 1)).div_ceil(1000);
            }
        }
        if levels.len() < 12_000 {
            block_energy += peak * peak;
            if frames + 1 >= next_block {
                levels.push((block_energy * 100. / rate as f32).sqrt());
                block_energy = 0.;
                next_block = ((levels.len() as u64 + 1) * u64::from(rate)).div_ceil(100);
            }
        }
        let bin = (frames * 64 / total).min(63) as usize;
        analysis.peaks[bin] = analysis.peaks[bin].max(peak.min(1.));
        if peak > analysis.peak {
            analysis.peak = peak;
            analysis.peak_ms = time(frames);
        }
        // Three consecutive full-scale samples on either channel. Count a
        // simultaneous run on both channels once, including positive PCM16.
        let clipped = runs.iter().any(|&n| n >= 3);
        for (run, sample) in runs.iter_mut().zip(samples) {
            energy += f64::from(sample).powi(2);
            *run = if sample.abs() >= 32767. / 32768. {
                run.saturating_add(1)
            } else {
                0
            };
        }
        if !clipped && runs.contains(&3) {
            analysis.clip_events += 1;
            analysis
                .first_clip_ms
                .get_or_insert_with(|| time(frames - 2));
        }
        if peak < 0.001 {
            quiet += 1;
        } else {
            if quiet >= min_silence {
                analysis
                    .skippable_ms
                    .push((time(frames - quiet), time(frames)));
                if quiet == frames {
                    analysis.leading_ms = Some(time(frames));
                }
            }
            quiet = 0;
        }
        frames += 1;
        if quiet > longest.1 {
            longest = (frames - quiet, quiet);
        }
    }
    if frames == 0 {
        return Err(Error::DecodeError("no audio frames"));
    }
    if window_start < frames && analysis.dynamics.len() < 45_000 {
        let count = (frames - window_start) as f32 * 2.;
        analysis
            .dynamics
            .push(bands.map(|power| ((power / count).sqrt() * 510.) as u8));
    }
    // Use the actual decoded end, even when container duration is approximate.
    if longest.1 >= min_silence {
        analysis.silence_ms = Some((time(longest.0), time(longest.0 + longest.1)));
    }
    if quiet < frames && quiet >= min_silence {
        analysis.trailing_ms = Some((time(frames - quiet), time(frames)));
    }
    analysis.rms = (energy / (2. * frames as f64)).sqrt() as f32;
    analysis.estimated_bpm = estimate_bpm(&levels);
    Ok(analysis)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dynamics_follow_the_source_bands_across_silence_and_seeks() {
        let mut pcm = (0..4800).map(|i| {
            let hz = match i {
                0..1600 => 60.,
                1600..3200 => 0.,
                _ => 2500.,
            };
            let sample = (std::f32::consts::TAU * hz * i as f32 / 8000.).sin() * 0.4;
            [sample, -sample]
        });
        let analysis = measure(8000, 600, || Ok(pcm.next())).unwrap();
        let [low, high] = analysis.dynamics_at(480);
        assert!(high > 3. * low);
        assert_eq!(analysis.dynamics_at(300), [0.; 2]);
        let [low, high] = analysis.dynamics_at(80);
        assert!(low > 2. * high);
        assert_eq!(analysis.dynamics_at(600), [0.; 2]);
    }

    #[test]
    fn estimates_a_steady_pulse_but_not_silence_or_a_constant_tone() {
        for (period, expected) in [
            (500, Some(120)),
            (750, Some(80)),
            (400, Some(150)),
            (1, None),
            (20000, None),
        ] {
            let mut pcm = (0..16000).map(|i| [if i % period < 45 { 0.6 } else { 0. }; 2]);
            assert_eq!(
                measure(1000, 16000, || Ok(pcm.next()))
                    .unwrap()
                    .estimated_bpm,
                expected
            );
        }
        assert_eq!(estimate_bpm(&[0.; 1000]), None);
    }

    #[test]
    fn separates_isolated_peaks_from_runs_and_tracks_trailing_silence() {
        let mut pcm = [[0.5; 2]; 1000];
        pcm[5] = [1., 0.];
        pcm[100..105].fill([1.; 2]);
        pcm[210..214].fill([0., -1.]);
        pcm[500..].fill([0.; 2]);
        let mut frames = pcm.into_iter();
        let result = measure(1000, 1000, || Ok(frames.next())).unwrap();
        assert_eq!(result.peak_ms, 5);
        assert_eq!(result.clip_events, 2);
        assert_eq!(result.first_clip_ms, Some(100));
        assert_eq!(result.silence_ms, Some((500, 1000)));
        assert_eq!(result.trailing_ms, Some((500, 1000)));
        assert_eq!(result.leading_ms, None);
        assert!(result.skippable_ms.is_empty());
        assert!((result.rms - (260. / 2000_f32).sqrt()).abs() < 0.0001);
    }

    #[test]
    fn separates_edge_silence_from_a_longer_pause_and_uses_the_decoded_end() {
        let mut pcm = [[0.; 2]; 1500];
        pcm[250..450].fill([0.5; 2]);
        pcm[1000..1200].fill([0.5; 2]);
        let mut frames = pcm.into_iter();
        let result = measure(1000, 1600, || Ok(frames.next())).unwrap();
        assert_eq!(result.leading_ms, Some(250));
        assert_eq!(result.silence_ms, Some((450, 1000)));
        assert_eq!(result.trailing_ms, Some((1200, 1500)));
        assert_eq!(result.skippable_ms, [(0, 250), (450, 1000)]);
    }

    #[test]
    fn keeps_shorter_pauses_but_requires_both_channels_quiet_for_250_ms() {
        let mut pcm = [[0.; 2]; 1300];
        pcm[0] = [0.5; 2];
        pcm[250] = [0., 0.001];
        pcm[501] = [0.001, 0.];
        pcm[900] = [0.5; 2];
        let mut frames = pcm.into_iter();
        let result = measure(1000, 1300, || Ok(frames.next())).unwrap();
        assert_eq!(result.silence_ms, Some((901, 1300)));
        assert_eq!(result.skippable_ms, [(251, 501), (502, 900)]);
    }

    #[test]
    fn keeps_thirty_minutes_of_audio_and_rejects_more() {
        let rate = 10;
        let limit = MAX_SAMPLES_SECONDS * u64::from(rate);
        let mut left = limit;
        let samples = collect_samples(
            rate,
            u64::MAX,
            || {
                Ok((left > 0).then(|| {
                    left -= 1;
                    [0.; 2]
                }))
            },
            || true,
        )
        .unwrap();
        assert_eq!(samples.len() as u64, limit);

        let mut read = 0_u64;
        let longer = collect_samples(
            rate,
            u64::MAX,
            || {
                read += 1;
                Ok(Some([0.; 2]))
            },
            || true,
        );
        assert!(matches!(longer, Err(Error::Unsupported(_))));
        assert_eq!(read, limit + 1);
    }

    #[test]
    fn a_declared_duration_of_weeks_does_not_size_the_buffer() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/oversized-streaminfo.flac");
        // STREAMINFO declares 2^35 samples at 48 kHz, about 8 days.
        let track = crate::inspect(&path).unwrap();
        assert!(track.duration_ms > 700_000_000);
        let (samples, rate) = samples_while(&track, || true).unwrap();
        assert_eq!(rate, 48_000);
        assert!(!samples.is_empty() && samples.len() < rate as usize);
        assert!(samples.capacity() as u64 <= RESERVED_SECONDS * u64::from(rate));
    }

    #[test]
    fn a_silent_file_has_no_skip_destination() {
        let mut frames = [[0.; 2]; 500].into_iter();
        let result = measure(1000, 600, || Ok(frames.next())).unwrap();
        assert_eq!(result.silence_ms, Some((0, 500)));
        assert_eq!(result.leading_ms, None);
        assert_eq!(result.trailing_ms, None);
        assert!(result.skippable_ms.is_empty());
    }
}

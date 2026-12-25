//! One pass over the decoded source, before any player effects or resampling.
use symphonia::core::errors::{Error, Result};

pub struct Analysis {
    pub peaks: [f32; 64],
    pub peak: f32,
    pub peak_ms: u32,
    pub rms: f32,
    pub clip_events: u64,
    pub first_clip_ms: Option<u32>,
    pub silence_ms: Option<(u32, u32)>,
    pub leading_ms: Option<u32>,
    pub trailing_ms: Option<(u32, u32)>,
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

/// Every frame of a file and its sample rate, before any player effects.
pub fn samples_while(
    track: &girabrani_library::LocalTrack,
    current: impl Fn() -> bool,
) -> Result<(Vec<[f32; 2]>, u32)> {
    let mut decoder = super::FileStream::from_track(track)?;
    let rate = decoder.sample_rate();
    let mut samples =
        Vec::with_capacity((u64::from(track.duration_ms) * u64::from(rate) / 1000) as usize);
    while let Some(frame) = decoder.next_frame()? {
        if samples.len().is_multiple_of(4096) && !current() {
            return Err(Error::IoError(std::io::ErrorKind::Interrupted.into()));
        }
        samples.push(frame);
    }
    Ok((samples, rate))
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

fn measure(
    rate: u32,
    duration_ms: u32,
    mut next: impl FnMut() -> Result<Option<[f32; 2]>>,
) -> Result<Analysis> {
    let total = (u64::from(duration_ms) * u64::from(rate) / 1000).max(1);
    let time = |frame: u64| (frame * 1000 / u64::from(rate)) as u32;
    let mut analysis = Analysis {
        peaks: [0.; 64],
        peak: 0.,
        peak_ms: 0,
        rms: 0.,
        clip_events: 0,
        first_clip_ms: None,
        silence_ms: None,
        leading_ms: None,
        trailing_ms: None,
    };
    let mut frames = 0_u64;
    let mut energy = 0.;
    let mut quiet = 0;
    let mut longest = (0, 0);
    let mut leading = 0;
    let mut runs = [0_u8; 2];
    while let Some(samples) = next()? {
        let peak = samples[0].abs().max(samples[1].abs());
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
        frames += 1;
        quiet = if peak < 0.001 { quiet + 1 } else { 0 };
        if quiet == frames {
            leading = quiet;
        }
        if quiet > longest.1 {
            longest = (frames - quiet, quiet);
        }
    }
    if frames == 0 {
        return Err(Error::DecodeError("no audio frames"));
    }
    // Use the actual decoded end, even when container duration is approximate.
    if time(longest.1) >= 250 {
        analysis.silence_ms = Some((time(longest.0), time(longest.0 + longest.1)));
    }
    if leading < frames && time(leading) >= 250 {
        analysis.leading_ms = Some(time(leading));
    }
    if quiet < frames && time(quiet) >= 250 {
        analysis.trailing_ms = Some((time(frames - quiet), time(frames)));
    }
    analysis.rms = (energy / (2. * frames as f64)).sqrt() as f32;
    Ok(analysis)
}

#[cfg(test)]
mod tests {
    use super::*;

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
    }
}

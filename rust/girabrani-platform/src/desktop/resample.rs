//! Moves a song onto the output's clock with a windowed sinc. Equal rates pass through untouched.
use std::{error::Error, sync::Arc};

type Frame = [f32; 2];

const PHASES: usize = 512;
/// Zero crossings on each side of the kernel.
const REACH: usize = 32;
const BETA: f64 = 9.;

pub(super) struct Resampler {
    from: u64,
    to: u64,
    kernel: Option<Kernel>,
    /// The frames around the playhead, which sits at `half - 1`.
    window: Vec<Frame>,
    head: usize,
    /// Frames of the song from the playhead on.
    left: usize,
    phase: u64,
    ended: bool,
}

#[derive(Clone)]
struct Kernel {
    half: usize,
    /// One row of `2 * half` weights for every phase, and one more to interpolate towards.
    weights: Arc<[f32]>,
}

impl Kernel {
    fn new(from: u32, to: u32) -> Self {
        // Going down, the filter must also remove what the slower clock cannot hold.
        let ratio = (f64::from(to) / f64::from(from)).min(1.);
        let half = (REACH as f64 / ratio).ceil() as usize;
        let cutoff = ratio * 0.94;
        let mut weights = Vec::with_capacity((PHASES + 1) * 2 * half);
        for phase in 0..=PHASES {
            let start = weights.len();
            let offset = phase as f64 / PHASES as f64;
            for tap in 0..2 * half {
                let x = tap as f64 - (half - 1) as f64 - offset;
                let edge = (x / half as f64).clamp(-1., 1.);
                let window = bessel(BETA * (1. - edge * edge).sqrt()) / bessel(BETA);
                weights.push((sinc(x * cutoff) * cutoff * window) as f32);
            }
            let sum: f32 = weights[start..].iter().sum();
            weights[start..].iter_mut().for_each(|w| *w /= sum);
        }
        Self {
            half,
            weights: weights.into(),
        }
    }
}

fn sinc(x: f64) -> f64 {
    if x == 0. {
        1.
    } else {
        (std::f64::consts::PI * x).sin() / (std::f64::consts::PI * x)
    }
}

/// The zeroth order modified Bessel function, which shapes a Kaiser window.
fn bessel(x: f64) -> f64 {
    let (mut sum, mut term) = (1., 1.);
    for k in 1..40 {
        term *= (x / (2. * f64::from(k))).powi(2);
        sum += term;
    }
    sum
}

impl Resampler {
    pub fn new(
        from: u32,
        to: u32,
        mut read: impl FnMut() -> Result<Option<Frame>, Box<dyn Error>>,
    ) -> Result<Self, Box<dyn Error>> {
        let kernel = (from != to).then(|| Kernel::new(from, to));
        let half = kernel.as_ref().map_or(1, |k| k.half);
        let first = read()?;
        let mut this = Self {
            from: from.into(),
            to: to.into(),
            kernel,
            // Hold the edge samples so that a splice does not dip to silence.
            window: vec![first.unwrap_or_default(); 2 * half],
            head: 0,
            left: usize::from(first.is_some()),
            phase: 0,
            ended: first.is_none(),
        };
        for i in half..2 * half {
            let frame = this.pull(&mut read)?;
            this.window[i] = frame.unwrap_or(this.window[i - 1]);
        }
        Ok(this)
    }

    pub fn is_empty(&self) -> bool {
        self.left == 0
    }

    fn pull(
        &mut self,
        read: &mut impl FnMut() -> Result<Option<Frame>, Box<dyn Error>>,
    ) -> Result<Option<Frame>, Box<dyn Error>> {
        if self.ended {
            return Ok(None);
        }
        let frame = read()?;
        self.ended = frame.is_none();
        self.left += usize::from(frame.is_some());
        Ok(frame)
    }

    pub fn next(
        &mut self,
        mut read: impl FnMut() -> Result<Option<Frame>, Box<dyn Error>>,
    ) -> Result<Option<Frame>, Box<dyn Error>> {
        if self.is_empty() {
            return Ok(None);
        }
        let frame = match &self.kernel {
            None => self.window[self.head],
            Some(kernel) => self.mix(kernel),
        };
        self.phase += self.from;
        while self.phase >= self.to {
            self.phase -= self.to;
            self.left = self.left.saturating_sub(1);
            let last = self.window[(self.head + self.window.len() - 1) % self.window.len()];
            let incoming = self.pull(&mut read)?.unwrap_or(last);
            self.window[self.head] = incoming;
            self.head = (self.head + 1) % self.window.len();
            if self.is_empty() {
                break;
            }
        }
        Ok(Some(frame))
    }

    fn mix(&self, kernel: &Kernel) -> Frame {
        let place = self.phase as f64 * PHASES as f64 / self.to as f64;
        let row = place as usize;
        let t = (place - row as f64) as f32;
        let taps = 2 * kernel.half;
        let near = &kernel.weights[row * taps..][..taps];
        let far = &kernel.weights[(row + 1) * taps..][..taps];
        let (newer, older) = self.window.split_at(self.head);
        let mut sum = [0.; 2];
        for ((frame, a), b) in older.iter().chain(newer).zip(near).zip(far) {
            let weight = a + (b - a) * t;
            sum[0] += frame[0] * weight;
            sum[1] += frame[1] * weight;
        }
        sum
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn convert(from: u32, to: u32, hz: f64) -> Vec<f64> {
        let mut i = 0;
        let mut read = || {
            let phase = std::f64::consts::TAU * hz * f64::from(i) / f64::from(from);
            i += 1;
            Ok((i <= from).then_some([(phase.sin() * 0.5) as f32; 2]))
        };
        let mut resampler = Resampler::new(from, to, &mut read).unwrap();
        let mut out = Vec::new();
        while let Some([left, _]) = resampler.next(&mut read).unwrap() {
            out.push(f64::from(left));
        }
        out
    }

    /// Everything in `out` that is not the tone, relative to it, in decibels.
    fn noise(out: &[f64], to: u32, hz: f64) -> f64 {
        let body = &out[out.len() / 4..out.len() * 3 / 4];
        let step = std::f64::consts::TAU * hz / f64::from(to);
        let (mut error, mut power) = (0., 0.);
        for (i, value) in body.iter().enumerate() {
            let tone = (step * (i + out.len() / 4) as f64).sin() * 0.5;
            error += (value - tone).powi(2);
            power += tone * tone;
        }
        10. * (error / power).log10()
    }

    #[test]
    fn equal_rates_pass_every_sample_through_untouched() {
        let samples: Vec<Frame> = (0..1000).map(|i| [i as f32 / 997., -0.3]).collect();
        let mut source = samples.clone().into_iter();
        let mut read = || Ok(source.next());
        let mut resampler = Resampler::new(44_100, 44_100, &mut read).unwrap();
        let mut out = Vec::new();
        while let Some(frame) = resampler.next(&mut read).unwrap() {
            out.push(frame);
        }
        assert_eq!(out, samples);
    }

    #[test]
    fn converted_tones_stay_clean_and_keep_their_length() {
        for (from, to) in [(44_100, 48_000), (48_000, 44_100), (96_000, 48_000)] {
            for hz in [1_000., 10_000., 17_000.] {
                let out = convert(from, to, hz);
                assert!(out.len().abs_diff(to as usize) <= 1, "{from} {to}");
                let noise = noise(&out, to, hz);
                assert!(noise < -90., "{from} {to} {hz} {noise}");
            }
        }
    }

    #[test]
    fn tones_above_the_slower_clock_do_not_fold_back() {
        let out = convert(96_000, 44_100, 30_000.);
        let peak = out[2_000..40_000].iter().fold(0_f64, |a, b| a.max(b.abs()));
        assert!(peak < 5e-5, "{peak}");
    }

    #[test]
    fn empty_and_tiny_songs_end() {
        for count in [0, 1, 5] {
            let mut left = count;
            let mut read = || {
                left -= i32::from(left >= 0);
                Ok((left >= 0).then_some([0.25; 2]))
            };
            let mut resampler = Resampler::new(44_100, 48_000, &mut read).unwrap();
            assert_eq!(resampler.is_empty(), count == 0);
            let mut out = 0;
            while let Some([left, _]) = resampler.next(&mut read).unwrap() {
                assert!((left - 0.25).abs() < 1e-4);
                out += 1;
            }
            assert!((count..=count + 1).contains(&out));
        }
    }
}

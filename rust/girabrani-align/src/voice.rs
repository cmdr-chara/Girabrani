//! The two models: one keeps only the voice, the other hears its letters.
use super::{Aligner, Failure, letters};
use rten::Model;
use rten_tensor::{NdTensor, NdTensorView, prelude::*};
use rustfft::{Fft, FftPlanner, num_complex::Complex};
use std::sync::Arc;

pub(crate) const RATE: u32 = 16_000;
/// Samples at `RATE` for every step the listening model reports.
pub(crate) const STEP: usize = 320;

/// The separator takes fixed windows of 7.8 seconds, as samples and as a spectrogram.
const WINDOW: usize = 343_980;
const SIZE: usize = 4096;
const HOP: usize = 1024;
const BANDS: usize = SIZE / 2;
const FRAMES: usize = 336;
const PAD: usize = 1536;
/// Which of the four parts it returns is the voice.
const VOICE: usize = 3;

type Failed<T> = Result<Option<T>, Failure>;

struct Spectrum {
    forward: Arc<dyn Fft<f32>>,
    backward: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
}

impl Spectrum {
    fn new() -> Self {
        let mut planner = FftPlanner::new();
        let turn = std::f32::consts::TAU / SIZE as f32;
        Self {
            forward: planner.plan_fft_forward(SIZE),
            backward: planner.plan_fft_inverse(SIZE),
            window: (0..SIZE)
                .map(|i| 0.5 - 0.5 * (turn * i as f32).cos())
                .collect(),
        }
    }

    /// Frames of one channel, written as a real and an imaginary plane.
    fn split(&self, samples: &[f32], out: &mut [f32]) {
        // The model was trained on audio mirrored at both ends, twice.
        let inner = mirror(samples, PAD, PAD + FRAMES * HOP - WINDOW);
        let padded = mirror(&inner, SIZE / 2, SIZE / 2);
        let scale = 1. / (SIZE as f32).sqrt();
        let (real, imaginary) = out.split_at_mut(BANDS * FRAMES);
        let mut frame = vec![Complex::default(); SIZE];
        for t in 0..FRAMES {
            let from = (t + 2) * HOP;
            for (i, value) in frame.iter_mut().enumerate() {
                *value = Complex::new(padded[from + i] * self.window[i], 0.);
            }
            self.forward.process(&mut frame);
            for band in 0..BANDS {
                real[band * FRAMES + t] = frame[band].re * scale;
                imaginary[band * FRAMES + t] = frame[band].im * scale;
            }
        }
    }

    /// Adds the samples behind the two planes to `out`.
    fn join(&self, real: &[f32], imaginary: &[f32], out: &mut [f32]) {
        let mut sum = vec![0.; (FRAMES + 3) * HOP + SIZE];
        let mut weight = vec![0.; sum.len()];
        let scale = 1. / (SIZE as f32).sqrt();
        let mut frame = vec![Complex::default(); SIZE];
        for t in 0..FRAMES + 4 {
            frame.fill(Complex::default());
            if let Some(t) = t.checked_sub(2).filter(|t| *t < FRAMES) {
                for band in 0..BANDS {
                    let at = band * FRAMES + t;
                    let value = Complex::new(real[at], imaginary[at]);
                    frame[band] = value;
                    if band > 0 {
                        frame[SIZE - band] = value.conj();
                    }
                }
                frame[0].im = 0.;
                self.backward.process(&mut frame);
            }
            for i in 0..SIZE {
                sum[t * HOP + i] += frame[i].re * scale * self.window[i];
                weight[t * HOP + i] += self.window[i] * self.window[i];
            }
        }
        let from = SIZE / 2 + PAD;
        for (i, out) in out.iter_mut().enumerate() {
            *out += sum[from + i] / weight[from + i].max(1e-8);
        }
    }
}

fn mirror(samples: &[f32], before: usize, after: usize) -> Vec<f32> {
    let last = samples.len() - 1;
    let mut out = Vec::with_capacity(samples.len() + before + after);
    out.extend((1..=before).rev().map(|i| samples[i]));
    out.extend_from_slice(samples);
    out.extend((1..=after).map(|i| samples[last - i]));
    out
}

fn run<const IN: usize>(
    model: &Model,
    inputs: [(&str, rten::ValueOrView); IN],
    outputs: &[&str],
    options: &rten::RunOptions,
) -> Result<Vec<rten::Value>, Failure> {
    let mut named = Vec::with_capacity(IN);
    for (name, value) in inputs {
        named.push((model.node_id(name)?, value));
    }
    let outputs = outputs
        .iter()
        .map(|name| model.node_id(name))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(model.run(named, &outputs, Some(options.clone()))?)
}

impl Aligner {
    /// The voice alone, in mono.
    pub(crate) fn isolate(
        &self,
        audio: &[[f32; 2]],
        mut progress: impl FnMut(f32) -> bool,
    ) -> Failed<Vec<f32>> {
        let count = audio.len().max(1) as f64;
        let level = |frame: &[f32; 2]| f64::from(frame[0] + frame[1]) / 2.;
        let mean = audio.iter().map(level).sum::<f64>() / count;
        let spread = (audio
            .iter()
            .map(|frame| (level(frame) - mean).powi(2))
            .sum::<f64>()
            / count)
            .sqrt()
            .max(1e-8);
        let (mean, spread) = (mean as f32, spread as f32);
        let spectrum = Spectrum::new();
        let mut voice = vec![0.; audio.len()];
        let mut weight = vec![0.; audio.len()];
        for start in (0..audio.len()).step_by(WINDOW * 3 / 4) {
            if !progress(start as f32 / audio.len() as f32) {
                return Ok(None);
            }
            let piece = &audio[start..audio.len().min(start + WINDOW)];
            let mut samples = vec![0.; 2 * WINDOW];
            for (i, frame) in piece.iter().enumerate() {
                samples[i] = (frame[0] - mean) / spread;
                samples[WINDOW + i] = (frame[1] - mean) / spread;
            }
            let plane = BANDS * FRAMES;
            let mut spectra = vec![0.; 4 * plane];
            for (side, out) in spectra.chunks_exact_mut(2 * plane).enumerate() {
                spectrum.split(&samples[side * WINDOW..(side + 1) * WINDOW], out);
            }
            let mut parts = run(
                &self.separator,
                [
                    ("mix", NdTensor::from_data([1, 2, WINDOW], samples).into()),
                    (
                        "mag",
                        NdTensor::from_data([1, 4, BANDS, FRAMES], spectra).into(),
                    ),
                ],
                &["spec", "wave"],
                &self.options,
            )?;
            let wave: NdTensor<f32, 4> = parts.pop().ok_or("no wave")?.try_into()?;
            let spec: NdTensor<f32, 5> = parts.pop().ok_or("no spectrum")?.try_into()?;
            let (wave, spec) = (wave.to_vec(), spec.to_vec());
            let mut mono = vec![0.; WINDOW];
            for side in 0..2 {
                let at = (VOICE * 2 + side) * WINDOW;
                for (out, value) in mono.iter_mut().zip(&wave[at..at + WINDOW]) {
                    *out += value;
                }
                let at = (VOICE * 4 + side * 2) * plane;
                let (real, imaginary) = spec[at..at + 2 * plane].split_at(plane);
                spectrum.join(real, imaginary, &mut mono);
            }
            for i in 0..piece.len() {
                // Windows overlap by a quarter. Their middles count the most.
                let near = (i + 1).min(WINDOW - i) as f32;
                voice[start + i] += (mono[i] / 2. * spread + mean) * near;
                weight[start + i] += near;
            }
        }
        for (value, weight) in voice.iter_mut().zip(weight) {
            *value /= weight;
        }
        Ok(Some(voice))
    }

    /// How likely each letter is at every step, as logarithms.
    pub(crate) fn listen(
        &self,
        voice: &[f32],
        mut progress: impl FnMut(f32) -> bool,
    ) -> Failed<Vec<[f32; letters::COUNT]>> {
        const PIECE: usize = 20 * RATE as usize;
        const AROUND: usize = 2 * RATE as usize;
        // The first layers need this much more than whole steps.
        const EXTRA: usize = 400;
        let length = voice.len().next_multiple_of(STEP);
        let mut heard = Vec::with_capacity(length / STEP);
        for start in (0..length).step_by(PIECE) {
            if !progress(start as f32 / length as f32) {
                return Ok(None);
            }
            let from = start.saturating_sub(AROUND);
            let to = length.min(start + PIECE + AROUND);
            let mut piece = voice[from..to.min(voice.len())].to_vec();
            piece.resize(to - from + EXTRA, 0.);
            let size = piece.len();
            let mut out = run(
                &self.listener,
                [("audio", NdTensor::from_data([1, size], piece).into())],
                &["logits"],
                &self.options,
            )?;
            let scores: NdTensor<f32, 3> = out.pop().ok_or("no letters")?.try_into()?;
            let scores: NdTensorView<f32, 2> = scores.slice(0);
            if scores.size(1) != letters::COUNT {
                return Err("unexpected letters".into());
            }
            let first = (start - from) / STEP;
            let count = (length.min(start + PIECE) - start) / STEP;
            for step in first..(first + count).min(scores.size(0)) {
                let row: [f32; letters::COUNT] = std::array::from_fn(|i| scores[[step, i]]);
                let top = row.iter().copied().fold(f32::MIN, f32::max);
                let total = row.iter().map(|v| (v - top).exp()).sum::<f32>().ln() + top;
                heard.push(row.map(|v| v - total));
            }
        }
        Ok(Some(heard))
    }
}

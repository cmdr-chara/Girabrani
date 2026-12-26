//! Shared stereo processing. The desktop transport worker sends fixed-size
//! coefficient updates to the callback. Native players supply decoded PCM.
use std::f64::consts::TAU;

use crate::BANDS;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Effects {
    pub tempo_delta: i8,
    pub replay_gain: usize,
    pub channel_mode: usize,
    pub limiter: bool,
    pub gains: [i8; 10],
    pub preamp: i8,
    pub balance: i8,
    pub width: u8,
    pub center_cut: u8,
    pub reverb: u8,
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub(super) static MOBILE: std::sync::LazyLock<std::sync::Mutex<Effects>> =
    std::sync::LazyLock::new(Default::default);

#[cfg(any(target_os = "android", target_os = "ios"))]
impl crate::Output {
    pub fn set_effects(&self, mut settings: Effects) {
        // Native players handle tempo.
        settings.tempo_delta = 0;
        let mut current = MOBILE.lock().unwrap_or_else(|e| e.into_inner());
        if *current == settings {
            return;
        }
        *current = settings;
        #[cfg(target_os = "ios")]
        crate::ios::update_filters(settings != Effects::default());
    }
}

#[derive(Clone, Copy, Default)]
struct Peak {
    b0: f64,
    b1: f64,
    b2: f64,
    a2: f64,
}

#[derive(Default)]
struct Filters {
    bands: [Peak; 10],
    count: usize,
    channels: [f32; 2],
    width: f32,
    center_cut: f32,
    wet: f32,
    channel_mode: usize,
    release: f32,
}

pub fn replay_factor(index: usize, mode: usize) -> f32 {
    girabrani_library::local_track(index)
        .and_then(|track| track.replay_gain.get(mode.checked_sub(1)?))
        .copied()
        .unwrap_or(1.)
}

impl Filters {
    fn new(settings: Effects, rate: u32, index: usize) -> Self {
        let attenuation = replay_factor(index, settings.replay_gain);
        let volume = attenuation * 10_f32.powf(f32::from(settings.preamp.clamp(-24, 12)) / 20.);
        let balance = f32::from(settings.balance.clamp(-100, 100)) / 100.;
        let mut result = Self {
            channels: [
                volume * (1. - balance.max(0.)),
                volume * (1. + balance.min(0.)),
            ],
            width: f32::from(settings.width.min(100)) / 200.,
            center_cut: f32::from(settings.center_cut.min(100)) / 200.,
            wet: f32::from(settings.reverb.min(100)) / 300.,
            channel_mode: settings.channel_mode,
            release: if settings.limiter {
                (-1. / (rate as f32 * 0.075)).exp()
            } else {
                0.
            },
            ..Self::default()
        };
        // Audio EQ Cookbook peaking filters at octave centers, Q = sqrt(2).
        for (hz, gain) in BANDS.into_iter().zip(settings.gains) {
            if gain == 0 || 2 * hz >= rate {
                continue;
            }
            let a = 10_f64.powf(f64::from(gain.clamp(-12, 12)) / 40.);
            let omega = TAU * f64::from(hz) / f64::from(rate);
            let alpha = omega.sin() / (2. * 2_f64.sqrt());
            let scale = 1. / (1. + alpha / a);
            result.bands[result.count] = Peak {
                b0: (1. + alpha * a) * scale,
                b1: -2. * omega.cos() * scale,
                b2: (1. - alpha * a) * scale,
                a2: (1. - alpha / a) * scale,
            };
            result.count += 1;
        }
        result
    }
}

#[cfg(any(not(target_os = "ios"), test))]
pub(crate) use live::{LiveProcessor, Updates, processor};

#[cfg(any(not(target_os = "ios"), test))]
mod live {
    use super::{Effects, Filters, Processor};
    use rtrb::{Consumer, Producer, RingBuffer};

    pub(crate) struct Updates {
        index: usize,
        rate: u32,
        sent: Effects,
        tx: Producer<Filters>,
    }

    impl Updates {
        #[cfg(target_os = "android")]
        pub(crate) fn matches(&self, rate: u32, index: usize) -> bool {
            self.rate == rate && self.index == index
        }

        pub(crate) fn send(&mut self, settings: Effects) {
            if self.sent != settings
                && self
                    .tx
                    .push(Filters::new(settings, self.rate, self.index))
                    .is_ok()
            {
                self.sent = settings;
            }
        }
    }

    pub(crate) struct LiveProcessor {
        processor: Processor,
        rx: Consumer<Filters>,
    }

    impl LiveProcessor {
        pub(crate) fn begin(&mut self, mut reset: bool) -> &mut Processor {
            while let Ok(filters) = self.rx.pop() {
                self.processor.filters = filters;
                reset = true;
            }
            if reset {
                self.processor.valid = 0;
                self.processor.gain = 1.;
                self.processor.history = Default::default();
            }
            &mut self.processor
        }
    }

    pub(crate) fn processor(
        settings: Effects,
        rate: u32,
        index: usize,
    ) -> (Updates, LiveProcessor) {
        let (tx, rx) = RingBuffer::new(2);
        (
            Updates {
                index,
                rate,
                sent: settings,
                tx,
            },
            LiveProcessor {
                processor: Processor::new(settings, rate, index),
                rx,
            },
        )
    }
}

pub(super) struct Processor {
    filters: Filters,
    history: [[[f64; 2]; 2]; 10],
    delay: Vec<[f32; 2]>,
    cursor: usize,
    valid: usize,
    gain: f32,
}

impl Processor {
    pub(super) fn new(settings: Effects, rate: u32, index: usize) -> Self {
        Self {
            filters: Filters::new(settings, rate, index),
            history: Default::default(),
            delay: vec![[0.; 2]; (rate as usize * 43 / 1000).max(1)],
            cursor: 0,
            valid: 0,
            gain: 1.,
        }
    }

    #[cfg(any(target_os = "android", target_os = "ios", test))]
    pub(super) fn pcm16(&mut self, samples: &mut [u8]) {
        for bytes in samples.as_chunks_mut::<4>().0 {
            let left = i16::from_le_bytes([bytes[0], bytes[1]]);
            let right = i16::from_le_bytes([bytes[2], bytes[3]]);
            let frame = self.frame([f32::from(left) / 32768., f32::from(right) / 32768.]);
            for (out, value) in bytes.as_chunks_mut::<2>().0.iter_mut().zip(frame) {
                out.copy_from_slice(&((value * 32768.).round() as i16).to_le_bytes());
            }
        }
    }

    pub(super) fn frame(&mut self, mut frame: [f32; 2]) -> [f32; 2] {
        let f = &self.filters;
        if f.count == 0
            && f.channels == [1.; 2]
            && f.width == 0.
            && f.center_cut == 0.
            && f.wet == 0.
            && f.channel_mode == 0
            && f.release == 0.
        {
            return frame;
        }
        for (band, memory) in f.bands[..f.count].iter().zip(&mut self.history) {
            for (sample, state) in frame.iter_mut().zip(memory) {
                let x = f64::from(*sample);
                let y = band.b0 * x + state[0];
                state[0] = band.b1 * (x - y) + state[1];
                state[1] = band.b2 * x - band.a2 * y;
                *sample = y as f32;
            }
        }
        let side = (frame[0] - frame[1]) * f.width;
        let cut = (frame[0] + frame[1]) * f.center_cut;
        frame[0] += side - cut;
        frame[1] -= side + cut;
        if f.wet > 0. {
            let tap = self.delay[self.cursor];
            if self.valid == self.delay.len() {
                frame[0] += f.wet * tap[1];
                frame[1] += f.wet * tap[0];
            } else {
                self.valid += 1;
            }
            self.delay[self.cursor] = frame;
            self.cursor = (self.cursor + 1) % self.delay.len();
        }
        frame = match f.channel_mode {
            1 => [(frame[0] + frame[1]) * 0.5; 2],
            2 => [frame[1], frame[0]],
            3 => [frame[0]; 2],
            4 => [frame[1]; 2],
            5 => [(frame[0] - frame[1]) * 0.5; 2],
            _ => frame,
        };
        frame[0] *= f.channels[0];
        frame[1] *= f.channels[1];
        if f.release > 0. {
            // Instant attack, linked stereo release to preserve the image.
            let peak = frame[0].abs().max(frame[1].abs());
            let target = 1. / peak.max(1.);
            self.gain = target.min(1. - (1. - self.gain) * f.release);
            frame[0] *= self.gain;
            frame[1] *= self.gain;
        }
        frame.map(|value| value.clamp(-1., 1.))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn center_cut_preserves_side_and_scales_mono() {
        for (amount, level) in [(0, 0.5), (50, 0.25), (100, 0.)] {
            let mut dsp = Processor::new(
                Effects {
                    center_cut: amount,
                    ..Default::default()
                },
                48000,
                0,
            );
            assert_eq!(dsp.frame([0.5; 2]), [level; 2]);
            assert_eq!(dsp.frame([0.5, -0.5]), [0.5, -0.5]);
        }
    }

    #[test]
    fn channel_mapping_and_stereo_linked_peak_control() {
        for (mode, expected) in [
            (1, [0.375, 0.375]),
            (2, [0.25, 0.5]),
            (3, [0.5, 0.5]),
            (4, [0.25, 0.25]),
            (5, [0.125, 0.125]),
        ] {
            let mut dsp = Processor::new(
                Effects {
                    channel_mode: mode,
                    ..Default::default()
                },
                48000,
                0,
            );
            assert_eq!(dsp.frame([0.5, 0.25]), expected);
        }
        let mut dsp = Processor::new(
            Effects {
                limiter: true,
                ..Default::default()
            },
            48000,
            0,
        );
        assert_eq!(dsp.frame([2., -0.5]), [1., -0.25]);
        let [left, right] = dsp.frame([0.5, 0.5]);
        assert_eq!(left, right);
        assert!((0.25..0.251).contains(&left));
    }

    #[test]
    fn mobile_pcm_preserves_signed_samples_and_applies_balance_between_buffers() {
        let (mut updates, mut dsp) = processor(Effects::default(), 48000, 0);
        let mut bytes = [0, 128, 255, 127, 255, 255, 1, 0];
        let original = bytes;
        dsp.begin(false).pcm16(&mut bytes);
        assert_eq!(bytes, original);
        updates.send(Effects {
            balance: -100,
            ..Effects::default()
        });
        dsp.begin(false).pcm16(&mut bytes);
        assert_eq!(bytes, [0, 128, 0, 0, 255, 255, 0, 0]);
    }

    #[test]
    fn neutral_is_transparent_and_updates_affect_both_channels() {
        let (mut updates, mut dsp) = processor(Effects::default(), 48000, 0);
        assert_eq!(dsp.begin(false).frame([0.1, -0.2]), [0.1, -0.2]);
        let mut settings = Effects {
            balance: 100,
            ..Effects::default()
        };
        settings.gains[5] = 6;
        updates.send(settings);
        let active = dsp.begin(false);
        let mut peak = 0_f32;
        for i in 0..4800 {
            let input = (TAU * i as f64 / 48.).sin() as f32 * 0.1;
            let [left, right] = active.frame([input, input]);
            assert_eq!(left, 0.);
            if i > 2400 {
                peak = peak.max(right.abs());
            }
        }
        assert!((peak - 0.1995).abs() < 0.001);
        updates.send(Effects::default());
        assert_eq!(dsp.begin(true).frame([0., 0.]), [0., 0.]);
    }
}

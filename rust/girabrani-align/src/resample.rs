//! Windowed-sinc resampling between two fixed rates.
use std::f64::consts::PI;

const ZEROS: f64 = 24.;

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { gcd(b, a % b) }
}

pub(crate) fn resample(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to {
        return input.to_vec();
    }
    let shared = gcd(from, to);
    let (up, down) = ((to / shared) as usize, (from / shared) as usize);
    // Cut above the lower of the two Nyquist limits.
    let cutoff = (f64::from(to) / f64::from(from)).min(1.) * 0.97;
    let reach = (ZEROS / cutoff).ceil() as isize;
    let filters: Vec<Vec<f32>> = (0..up)
        .map(|phase| {
            let shift = phase as f64 / up as f64;
            let taps: Vec<f64> = (1 - reach..=reach)
                .map(|k| {
                    let x = k as f64 - shift;
                    let window = (PI * x / (2. * reach as f64)).cos().max(0.).powi(2);
                    let sinc = if x == 0. {
                        1.
                    } else {
                        (PI * cutoff * x).sin() / (PI * cutoff * x)
                    };
                    window * sinc
                })
                .collect();
            let sum: f64 = taps.iter().sum();
            taps.iter().map(|tap| (tap / sum) as f32).collect()
        })
        .collect();
    let length = (input.len() * up).div_ceil(down);
    (0..length)
        .map(|i| {
            let at = i * down;
            let first = (at / up) as isize + 1 - reach;
            filters[at % up]
                .iter()
                .enumerate()
                .filter_map(|(k, tap)| {
                    let index = usize::try_from(first + k as isize).ok()?;
                    Some(tap * input.get(index)?)
                })
                .sum()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tone_keeps_its_pitch_and_one_too_high_disappears() {
        let tone = |hz: f64, rate: f64, count: usize| -> Vec<f32> {
            (0..count)
                .map(|i| (2. * PI * hz * i as f64 / rate).sin() as f32)
                .collect()
        };
        let low = resample(&tone(440., 44_100., 44_100), 44_100, 16_000);
        let expected = tone(440., 16_000., 16_000);
        assert_eq!(low.len(), 16_000);
        assert!((1000..15_000).all(|i| (low[i] - expected[i]).abs() < 0.01));
        let high = resample(&tone(12_000., 44_100., 44_100), 44_100, 16_000);
        assert!(high[1000..15_000].iter().all(|v| v.abs() < 0.01));
    }
}

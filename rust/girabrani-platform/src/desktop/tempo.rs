//! Waveform-similarity overlap-add on the transport worker. Both channels
//! use the same splice point so that transients stay aligned in stereo.
use girabrani_audio::FileStream;
use std::error::Error;

type Frame = [f32; 2];

pub(super) struct Tempo {
    source: FileStream,
    percent: u64,
    hop: usize,
    produced: u64,
    start: u64,
    input: Vec<Frame>,
    tail: Vec<Frame>,
    output: Vec<Frame>,
    cursor: usize,
}

impl Tempo {
    pub fn new(source: FileStream, percent: u64) -> Self {
        let hop = (source.sample_rate() as usize / 80).max(1);
        Self {
            source,
            percent,
            hop,
            produced: 0,
            start: 0,
            input: Vec::new(),
            tail: Vec::new(),
            output: Vec::new(),
            cursor: 0,
        }
    }

    pub fn sample_rate(&self) -> u32 {
        self.source.sample_rate()
    }

    pub fn next_frame(&mut self) -> Result<Option<Frame>, Box<dyn Error>> {
        if self.percent == 100 {
            return Ok(self.source.next_frame()?);
        }
        if self.cursor == self.output.len() {
            self.refill()?;
            self.cursor = 0;
        }
        let next = self.output.get(self.cursor).copied();
        if next.is_some() {
            self.cursor += 1;
            self.produced += 1;
        }
        Ok(next)
    }

    fn refill(&mut self) -> Result<(), Box<dyn Error>> {
        self.output.clear();
        // Derive each window from the absolute playback clock. Local phase
        // corrections must not accumulate into a time offset for lyrics.
        let target = self.produced * self.percent / 100;
        let radius = self.hop / 2;
        let start = target.saturating_sub(radius as u64);
        let discard = (start - self.start) as usize;
        self.input.drain(..discard.min(self.input.len()));
        self.start = start;
        let center = (target - start) as usize;
        while self.input.len() < center + radius + 2 * self.hop {
            let Some(frame) = self.source.next_frame()? else {
                break;
            };
            self.input.push(frame);
        }
        if center >= self.input.len() {
            return Ok(());
        }
        let end = start + self.input.len() as u64;
        let remaining = (end * 100).div_ceil(self.percent) - self.produced;
        let count = self.hop.min(remaining as usize);
        let offset = self.best_match(center, radius);
        for i in 0..count {
            let mut frame = self.input.get(offset + i).copied().unwrap_or_default();
            if let Some(previous) = self.tail.get(i) {
                let mix = i as f32 / self.hop as f32;
                for ch in 0..2 {
                    frame[ch] = previous[ch] + (frame[ch] - previous[ch]) * mix;
                }
            }
            self.output.push(frame);
        }
        self.tail.clear();
        let next = (offset + self.hop).min(self.input.len());
        self.tail
            .extend_from_slice(&self.input[next..(next + self.hop).min(self.input.len())]);
        Ok(())
    }

    fn best_match(&self, center: usize, radius: usize) -> usize {
        if self.tail.is_empty() {
            return center;
        }
        let overlap = self.tail.len().min(self.input.len());
        let last = (center + radius).min(self.input.len() - overlap);
        let mut best = center.min(last);
        let mut error = f32::INFINITY;
        // Use a sparse comparison, then refine to the nearest sample.
        let step = (self.hop / 120).max(1);
        let stride = (overlap / 48).max(1);
        let score = |offset: usize| {
            let mut sum = 0.;
            for i in (0..overlap).step_by(stride) {
                let [l, r] = self.input[offset + i];
                let [x, y] = self.tail[i];
                sum += (l - x) * (l - x) + (r - y) * (r - y);
            }
            sum
        };
        for offset in (0..=last).step_by(step) {
            let cost = score(offset);
            if cost < error {
                error = cost;
                best = offset;
            }
        }
        for offset in best.saturating_sub(step)..=(best + step).min(last) {
            let cost = score(offset);
            if cost < error {
                error = cost;
                best = offset;
            }
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_stretch_preserves_pitch_and_scales_duration_after_seek() {
        for percent in [50, 85, 100, 135, 200] {
            let source = FileStream::from_bytes(girabrani_audio::fixture_wav(), 250).unwrap();
            let mut tempo = Tempo::new(source, percent);
            let mut frames = 0_u64;
            let mut crossings = 0;
            let mut previous = 0.;
            while let Some([l, r]) = tempo.next_frame().unwrap() {
                assert_eq!(l, r);
                frames += 1;
                crossings += i32::from(previous <= 0. && l > 0.);
                previous = l;
            }
            assert_eq!(frames, (36_000_u64 * 100).div_ceil(percent));
            let hz = f64::from(crossings) * 48_000. / frames as f64;
            assert!((hz - 440.).abs() < 5., "{percent}% produced {hz} Hz");
        }
    }
}

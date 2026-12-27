//! Desktop file playback and fixed 48 kHz studies for the native hosts and benchmarks.
#![forbid(unsafe_code)]

use std::io::{Cursor, ErrorKind};
use symphonia::core::{audio::SampleBuffer, errors::Error, io::MediaSourceStream, probe::Hint};

pub const RATE: u32 = 48_000;

mod analysis;
pub use analysis::{Analysis, analyze, analyze_while, samples_while};

mod lyrics;
pub use lyrics::embedded_lyrics;

mod stream;
pub use stream::{
    FileStream, file_waveform, inspect, inspect_file, inspect_with_cover, read_metadata,
};

// Integer cycles, identical channels and exact wrap point. Generate outside the callback.
pub fn fixture_wav() -> Vec<u8> {
    stereo_wav(RATE, |frame| {
        let phase = std::f64::consts::TAU * 440.0 * f64::from(frame) / f64::from(RATE);
        (phase.sin() * 2048.0).round() as i16
    })
}

/// Generate an original eight-bar study off the audio thread. No licensed media required.
pub fn study_wav(index: usize) -> Vec<u8> {
    let frames = (RATE / 1000) * girabrani_library::study_duration_ms(index);
    stereo_wav(frames, study(index))
}

/// Downsample the same PCM generator as the native players without allocating a WAV.
pub fn waveform(index: usize) -> [f32; 64] {
    let sample = study(index);
    let frames = (RATE / 1000) * girabrani_library::study_duration_ms(index);
    std::array::from_fn(|i| {
        let first = frames * i as u32 / 64;
        (0..64)
            .map(|j| sample(first + j * frames / 4096).unsigned_abs())
            .max()
            .unwrap_or(0) as f32
            / 6200.
    })
}

fn study(index: usize) -> impl Fn(u32) -> i16 {
    let root = [48, 53, 45, 50, 55, 43, 52, 47][index];
    let beat = (RATE / 1000) * girabrani_library::study_duration_ms(index) / 32;
    let chords = [0, 5, -3, 7, 0, -3, 5, 7];
    let melody = [12, 19, 24, 16, 19, 28, 26, 19];
    let note = |midi: i32, t: f64| {
        let frequency = 440.0 * 2.0_f64.powf(f64::from(midi - 69) / 12.0);
        (std::f64::consts::TAU * frequency * t).sin()
    };
    move |frame| {
        let bar = (frame / (4 * beat)) as usize;
        let step = (frame / (beat / 2)) as usize;
        let bass = root + chords[bar];
        let lead = bass + melody[(step + index + bar) % melody.len()];
        let t = f64::from(frame % (beat / 2)) / f64::from(RATE);
        let u = f64::from(frame % (beat * 4)) / f64::from(RATE);
        let envelope = |time: f64, length: u32| {
            let left = f64::from(length) / f64::from(RATE) - time;
            (time * 100.0).min(1.0) * (left * 15.0).min(1.0)
        };
        let pluck = note(lead, t) * (-9.0 * t).exp() * envelope(t, beat / 2);
        let pad = (note(bass, u) + 0.45 * note(bass + 7, u)) * envelope(u, beat * 4);
        (3400.0 * pluck + 1900.0 * pad) as i16
    }
}

fn stereo_wav(frames: u32, sample_at: impl Fn(u32) -> i16) -> Vec<u8> {
    let bytes = frames * 4;
    let mut wav = Vec::with_capacity(44 + bytes as usize);
    wav.extend(b"RIFF");
    wav.extend((36 + bytes).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend(1u16.to_le_bytes());
    wav.extend(2u16.to_le_bytes());
    wav.extend(RATE.to_le_bytes());
    wav.extend(bytes.to_le_bytes());
    wav.extend(4u16.to_le_bytes());
    wav.extend(16u16.to_le_bytes());
    wav.extend(b"data");
    wav.extend(bytes.to_le_bytes());
    for frame in 0..frames {
        let sample = sample_at(frame);
        wav.extend(sample.to_le_bytes());
        wav.extend(sample.to_le_bytes());
    }
    wav
}

pub struct Loop {
    samples: Vec<f32>,
    cursor: usize,
}

impl Loop {
    pub fn decode_fixture(wav: Vec<u8>) -> Result<Self, Error> {
        let stream = MediaSourceStream::new(Box::new(Cursor::new(wav)), Default::default());
        let mut reader = symphonia::default::get_probe()
            .format(
                &Hint::new(),
                stream,
                &Default::default(),
                &Default::default(),
            )?
            .format;
        let track = reader
            .default_track()
            .ok_or(Error::DecodeError("missing track"))?;
        let mut decoder =
            symphonia::default::get_codecs().make(&track.codec_params, &Default::default())?;
        let expected = track
            .codec_params
            .n_frames
            .filter(|n| (1..=u64::from(RATE) * 20).contains(n))
            .ok_or(Error::DecodeError("invalid study duration"))? as usize
            * 2;
        let mut samples = Vec::with_capacity(expected);
        let mut scratch = None;
        loop {
            let packet = match reader.next_packet() {
                Err(Error::IoError(e)) if e.kind() == ErrorKind::UnexpectedEof => break,
                packet => packet?,
            };
            let audio = decoder.decode(&packet)?;
            let spec = *audio.spec();
            if spec.rate != RATE
                || spec.channels.count() != 2
                || samples.len() + audio.frames() * 2 > expected
            {
                return Err(Error::DecodeError("unexpected fixture format"));
            }
            let buffer = scratch.get_or_insert_with(|| SampleBuffer::<f32>::new(RATE.into(), spec));
            buffer.copy_interleaved_ref(audio);
            samples.extend_from_slice(buffer.samples());
        }
        if samples.len() != expected {
            return Err(Error::DecodeError("incomplete fixture"));
        }
        Ok(Self { samples, cursor: 0 })
    }

    pub fn remaining(&self) -> usize {
        self.samples.len() - self.cursor
    }

    pub fn position_ms(&self) -> u32 {
        (self.cursor / 2) as u32 / (RATE / 1000)
    }

    pub fn seek(&mut self, position_ms: u32) {
        self.cursor = (position_ms as usize)
            .saturating_mul(2 * (RATE / 1000) as usize)
            .min(self.samples.len());
    }

    pub fn render_once(&mut self, output: &mut [f32]) {
        let count = self.remaining().min(output.len());
        output[..count].copy_from_slice(&self.samples[self.cursor..self.cursor + count]);
        output[count..].fill(0.0);
        self.cursor += count;
    }

    /// The complete looping data callback for the original microbenchmark.
    pub fn render(&mut self, mut output: &mut [f32]) {
        while !output.is_empty() {
            let remaining = &self.samples[self.cursor..];
            let n = remaining.len().min(output.len());
            output[..n].copy_from_slice(&remaining[..n]);
            self.cursor = (self.cursor + n) % self.samples.len();
            output = &mut output[n..];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeks_to_the_same_stereo_frame_and_clamps_at_end() {
        let mut source = Loop::decode_fixture(study_wav(1)).unwrap();
        let mut reference = vec![0.0; 2 * RATE as usize + 96];
        source.render_once(&mut reference);
        source.seek(u32::MAX);
        assert_eq!(source.remaining(), 0);
        assert_eq!(source.position_ms(), girabrani_library::duration_ms(1));
        source.seek(1000);
        let mut block = [0.0; 96];
        source.render_once(&mut block);
        assert_eq!(block, reference[2 * RATE as usize..]);
        assert_eq!(source.position_ms(), 1001);
    }

    #[test]
    fn bundled_tracks_finish_once_and_pad_the_final_callback() {
        for index in 0..girabrani_library::ALBUM.len() {
            let wav = study_wav(index);
            let samples = (wav.len() - 44) / 2;
            let mut source = Loop::decode_fixture(wav).unwrap();
            assert_eq!(source.remaining(), samples);
            let mut output = vec![1.0; samples + 32];
            for chunk in output.chunks_mut(514) {
                source.render_once(chunk);
            }
            assert!(output[..samples].iter().any(|&s| s.abs() > 0.05));
            assert!(output[samples..].iter().all(|&s| s == 0.0));
            assert_eq!(source.remaining(), 0);
        }
    }

    #[test]
    fn decodes_every_sample_and_wraps_across_chunks() {
        let wav = fixture_wav();
        let mut player = Loop::decode_fixture(wav.clone()).unwrap();
        let mut out = vec![0.0; RATE as usize * 4 + 256];
        for chunk in out.chunks_mut(514) {
            player.render(chunk);
        }
        let reference = wav[44..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|bytes| f32::from(i16::from_le_bytes(*bytes)) / 32768.0);
        assert!(out.iter().any(|sample| *sample > 0.05));
        assert!(out.iter().copied().eq(reference.cycle().take(out.len())));
        assert!(Loop::decode_fixture(wav[..wav.len() - 512].to_vec()).is_err());
    }
}

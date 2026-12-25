//! Finds when each word of a song's lyrics is sung, from its audio alone.
#![forbid(unsafe_code)]

mod letters;
mod path;
mod resample;
mod voice;
mod words;

use girabrani_lyrics::Line;
use rten::{Model, RunOptions, ThreadPool};
use std::{path::Path, sync::Arc};

pub use letters::readable;

/// The rate the audio is expected at.
pub const RATE: u32 = 44_100;
/// The files `Aligner::open` looks for.
pub const SEPARATOR: &str = "htdemucs.onnx";
pub const LISTENER: &str = "mms.onnx";

type Failure = Box<dyn std::error::Error + Send + Sync>;

pub struct Aligner {
    separator: Model,
    listener: Model,
    options: RunOptions,
}

impl Aligner {
    pub fn open(folder: &Path) -> Result<Self, Failure> {
        // Half the threads leaves the interface and the music room to run.
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get().div_ceil(2));
        Ok(Self {
            separator: Model::load_file(folder.join(SEPARATOR))?,
            listener: Model::load_file(folder.join(LISTENER))?,
            options: RunOptions::default()
                .with_thread_pool(Some(Arc::new(ThreadPool::with_num_threads(threads)))),
        })
    }

    /// The same lines with the time of every word. `progress` gets a percentage and
    /// stops the work by returning false, which gives `None`.
    pub fn align(
        &self,
        audio: &[[f32; 2]],
        lines: &[Line],
        mut progress: impl FnMut(u8) -> bool,
    ) -> Result<Option<Vec<Line>>, Failure> {
        let Some(voice) = self.isolate(audio, |done| progress((done * 85.) as u8))? else {
            return Ok(None);
        };
        let voice = resample::resample(&voice, RATE, voice::RATE);
        let Some(heard) = self.listen(&voice, |done| progress(85 + (done * 14.) as u8))? else {
            return Ok(None);
        };
        Ok(Some(words::place(&heard, lines)))
    }
}

/// Brings a stereo recording to the rate `Aligner::align` works at.
pub fn at_rate(audio: Vec<[f32; 2]>, rate: u32) -> Vec<[f32; 2]> {
    if rate == RATE {
        return audio;
    }
    let side = |i: usize| {
        let side: Vec<f32> = audio.iter().map(|frame| frame[i]).collect();
        resample::resample(&side, rate, RATE)
    };
    let (left, right) = (side(0), side(1));
    left.into_iter().zip(right).map(|(l, r)| [l, r]).collect()
}

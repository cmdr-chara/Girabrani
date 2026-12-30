use super::{TrackStream, dsp, resample::Resampler, tempo::Tempo};
#[cfg(target_env = "ohos")]
use crate::ohaudio as cpal;
#[cfg(not(target_env = "ohos"))]
use cpal::traits::DeviceTrait;
use cpal::{FromSample, SampleFormat, SizedSample};
use girabrani_audio::FileStream;
use rtrb::{Consumer, Producer, RingBuffer};
use std::{
    error::Error,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering},
    },
};

type Frame = [f32; 2];

// Resample each decoder independently onto the device clock. The estimate
// schedules fades only. A gapless splice waits for actual EOF.
pub(super) struct Deck {
    index: usize,
    start_ms: u32,
    source: Tempo,
    resampler: Resampler,
    remaining: u64,
}

impl Deck {
    pub(super) fn sample_rate(&self) -> u32 {
        self.source.sample_rate()
    }

    fn new(
        index: usize,
        start_ms: u32,
        file: FileStream,
        rate: u32,
        tempo: u64,
    ) -> Result<Self, Box<dyn Error>> {
        let mut source = Tempo::new(file, tempo);
        let resampler = Resampler::new(source.sample_rate(), rate, || source.next_frame())?;
        let ms = girabrani_library::duration_ms(index).saturating_sub(start_ms);
        Ok(Self {
            index,
            start_ms,
            source,
            resampler,
            remaining: u64::from(ms) * u64::from(rate) / (tempo * 10),
        })
    }

    fn sample(&mut self, factor: f32) -> Result<Option<Frame>, Box<dyn Error>> {
        let Some(frame) = self.resampler.next(|| self.source.next_frame())? else {
            return Ok(None);
        };
        self.remaining = self.remaining.saturating_sub(1);
        Ok(Some(frame.map(|v| v * factor)))
    }
}

struct Fade {
    equal_power: bool,
    outgoing: Deck,
    length: u64,
    elapsed: u64,
}

enum Packet {
    Sample(Frame),
    Start(usize, u32, Frame),
    End,
}

fn fade_gains(mix: f32, equal_power: bool) -> (f32, f32) {
    if equal_power {
        ((1. - mix).sqrt(), mix.sqrt())
    } else {
        (1. - mix, mix)
    }
}

struct Preload {
    index: usize,
    result: std::sync::mpsc::Receiver<Option<Deck>>,
}

pub(super) struct Feed {
    deck: Deck,
    rate: u32,
    tempo: u64,
    queue: Producer<Packet>,
    ended: bool,
    preload: Option<Preload>,
    ready: Option<Deck>,
    /// What the output can switch to when it follows the songs.
    follows: Option<super::Rates>,
    fade_frames: u64,
    equal_power: bool,
    fade: Option<Fade>,
    awaiting_start: bool,
    first: bool,
    pub(super) replay_gain: usize,
}

impl Feed {
    fn new(deck: Deck, rate: u32, tempo: u64, replay_gain: usize) -> (Self, Sink) {
        let (queue, consumer) = RingBuffer::new((rate as usize * 160 / 1000).max(1));
        let start_ms = deck.start_ms;
        (
            Self {
                deck,
                rate,
                tempo,
                queue,
                ended: false,
                preload: None,
                ready: None,
                follows: None,
                fade_frames: 0,
                equal_power: false,
                fade: None,
                awaiting_start: false,
                first: false,
                replay_gain,
            },
            Sink {
                consumer,
                frames: 0,
                ended: false,
                start_ms,
                changed: None,
            },
        )
    }

    pub(super) fn follow(&mut self, rates: Option<super::Rates>) {
        self.follows = rates;
    }

    pub(super) fn acknowledge(&mut self) {
        self.awaiting_start = false;
    }

    fn fade_length(&self, ms: u32, next: &Deck) -> u64 {
        // Leave at least half the incoming song outside this overlap.
        (u64::from(ms) * u64::from(self.rate) / 1000).min(next.remaining / 2)
    }

    pub(super) fn prepare(
        &mut self,
        fade: super::Crossfade,
        target: impl FnOnce() -> Option<usize>,
    ) {
        let ms = fade.automatic_ms;
        if self.ended || self.awaiting_start || self.fade.is_some() {
            return;
        }
        // Warm one decoder as soon as playback starts. Manual skips can
        // consume it long before the automatic transition is due.
        let Some(index) = target() else {
            self.preload = None;
            self.ready = None;
            return;
        };
        if self.preload.as_ref().is_none_or(|job| job.index != index) {
            let (tx, result) = std::sync::mpsc::channel();
            let rate = self.rate;
            let tempo = self.tempo;
            self.ready = None;
            self.preload = Some(Preload { index, result });
            std::thread::spawn(move || {
                let decoded =
                    super::decode(index, 0).and_then(|file| Deck::new(index, 0, file, rate, tempo));
                let _ = tx.send(decoded.ok().filter(|next| !next.resampler.is_empty()));
            });
        }
        if let Some(job) = &self.preload
            && let Ok(ready) = job.result.try_recv()
        {
            self.ready = ready;
        }
        if let Some(next) = &self.ready {
            self.equal_power = fade.equal_power;
            // Still preload the next deck when preserving the album boundary.
            self.fade_frames = if index == self.deck.index
                || (fade.between_albums
                    && girabrani_library::album_key(index)
                        == girabrani_library::album_key(self.deck.index))
            {
                0
            } else {
                self.fade_length(ms, next)
            };
            // Without an overlap the output can move to the next song's own rate, so let this
            // stream end and open another.
            if self.fade_frames == 0
                && self
                    .follows
                    .as_ref()
                    .is_some_and(|rates| rates.pick(next.source.sample_rate()) != self.rate)
            {
                self.ready = None;
            }
        }
    }

    // A resumed song needs a fresh decoder at the requested position.
    pub(super) fn take_for_restart(&mut self, index: usize, start_ms: u32) -> Option<(Deck, u32)> {
        let deck = self.prepared(index, start_ms)?;
        Some((deck, self.rate))
    }

    fn prepared(&mut self, index: usize, start_ms: u32) -> Option<Deck> {
        self.ready
            .take_if(|next| next.index == index && next.start_ms == start_ms)
    }

    pub(super) fn skip(&mut self, index: usize, start_ms: u32, fade: super::Crossfade) -> bool {
        if self.ended || self.awaiting_start {
            return false;
        }
        let next = match self.prepared(index, start_ms) {
            Some(deck) => deck,
            None => {
                let Ok(deck) = super::decode(index, start_ms)
                    .and_then(|source| Deck::new(index, start_ms, source, self.rate, self.tempo))
                else {
                    return false;
                };
                deck
            }
        };
        if next.resampler.is_empty() {
            return false;
        }
        let length = self
            .fade_length(fade.manual_ms, &next)
            .min(self.deck.remaining);
        self.equal_power = fade.equal_power;
        self.switch(next, length);
        true
    }

    fn switch(&mut self, next: Deck, length: u64) {
        self.preload = None;
        self.ready = None;
        let outgoing = std::mem::replace(&mut self.deck, next);
        self.fade = (length > 1).then_some(Fade {
            equal_power: self.equal_power,
            outgoing,
            length,
            elapsed: 0,
        });
        self.awaiting_start = true;
        self.first = true;
    }

    pub(super) fn fill(&mut self) -> Result<(), Box<dyn Error>> {
        if self.ended {
            return Ok(());
        }
        let mut gain = dsp::replay_factor(self.deck.index, self.replay_gain);
        let mut old_gain = self.fade.as_ref().map_or(1., |fade| {
            dsp::replay_factor(fade.outgoing.index, self.replay_gain)
        });
        for _ in 0..self.queue.slots() {
            let eof = self.deck.resampler.is_empty();
            if (eof || self.fade_frames > 0 && self.deck.remaining <= self.fade_frames)
                && let Some(next) = self.ready.take()
            {
                let length = if eof { 0 } else { self.deck.remaining };
                self.switch(next, length);
                old_gain = gain;
                gain = dsp::replay_factor(self.deck.index, self.replay_gain);
            }
            let Some(mut frame) = self.deck.sample(gain)? else {
                self.queue.push(Packet::End)?;
                self.ended = true;
                break;
            };
            if let Some(fade) = &mut self.fade {
                if let Some(old) = fade.outgoing.sample(old_gain)? {
                    let mix = fade.elapsed as f32 / (fade.length - 1) as f32;
                    let (outgoing, incoming) = fade_gains(mix, fade.equal_power);
                    for ch in 0..2 {
                        frame[ch] = old[ch] * outgoing + frame[ch] * incoming;
                    }
                    fade.elapsed += 1;
                } else {
                    fade.elapsed = fade.length;
                }
                if fade.elapsed >= fade.length {
                    self.fade = None;
                }
            }
            let packet = if std::mem::take(&mut self.first) {
                Packet::Start(self.deck.index, self.deck.start_ms, frame)
            } else {
                Packet::Sample(frame)
            };
            self.queue.push(packet)?;
        }
        Ok(())
    }
}

struct Sink {
    consumer: Consumer<Packet>,
    start_ms: u32,
    changed: Option<usize>,
    frames: u64,
    ended: bool,
}

impl Sink {
    // Real-time thread: no locks, allocation, decoder or disk access.
    fn render<T: SizedSample + FromSample<f32>>(
        &mut self,
        samples: &mut [T],
        channels: usize,
        processor: &mut dsp::LiveProcessor,
    ) {
        let processor = processor.begin(false);
        samples.fill(T::EQUILIBRIUM);
        for output in samples.chunks_exact_mut(channels) {
            let frame = match self.consumer.pop() {
                Ok(Packet::Sample(frame)) => frame,
                Ok(Packet::Start(index, start_ms, frame)) => {
                    self.frames = 0;
                    self.start_ms = start_ms;
                    self.changed = Some(index);
                    frame
                }
                Ok(Packet::End) => {
                    self.ended = true;
                    break;
                }
                Err(_) => break,
            };
            let [left, right] = processor.frame(frame);
            if channels == 1 {
                output[0] = T::from_sample((left + right) * 0.5);
            } else {
                output[0] = T::from_sample(left);
                output[1] = T::from_sample(right);
            }
            self.frames += 1;
        }
    }
}

pub(super) fn open(
    device: &cpal::Device,
    config: cpal::SupportedStreamConfig,
    index: usize,
    source: FileStream,
    start_ms: u32,
    settings: dsp::Effects,
) -> Result<TrackStream, Box<dyn Error>> {
    let rate = config.config().sample_rate.0;
    if !(1..=768_000).contains(&rate) {
        return Err("invalid output rate".into());
    }
    let tempo = (100 + i16::from(settings.tempo_delta)).clamp(50, 200) as u64;
    let deck = Deck::new(index, start_ms, source, rate, tempo)?;
    start(device, config, deck, settings)
}

pub(super) fn start(
    device: &cpal::Device,
    config: cpal::SupportedStreamConfig,
    deck: Deck,
    settings: dsp::Effects,
) -> Result<TrackStream, Box<dyn Error>> {
    let build = match config.sample_format() {
        SampleFormat::F32 => build::<f32>,
        SampleFormat::I16 => build::<i16>,
        SampleFormat::U16 => build::<u16>,
        SampleFormat::I32 => build::<i32>,
        _ => return Err("unsupported output sample format".into()),
    };
    build(device, config.config(), deck, settings)
}

fn build<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    deck: Deck,
    settings: dsp::Effects,
) -> Result<TrackStream, Box<dyn Error>> {
    let rate = config.sample_rate.0;
    let channels = usize::from(config.channels);
    if channels == 0 || !(1..=768_000).contains(&rate) {
        return Err("invalid output configuration".into());
    }
    let index = deck.index;
    let start_ms = deck.start_ms;
    let tempo = (100 + i16::from(settings.tempo_delta)).clamp(50, 200) as u64;
    let (mut feed, mut sink) = Feed::new(deck, rate, tempo, settings.replay_gain);
    let settings = dsp::Effects {
        replay_gain: 0,
        ..settings
    };
    let (updates, mut processor) = dsp::processor(settings, rate, index);
    let position = Arc::new(AtomicU32::new(start_ms));
    let cursor = position.clone();
    let transition = Arc::new(AtomicUsize::new(usize::MAX));
    let changed = transition.clone();
    let done = Arc::new(AtomicBool::new(false));
    let end = done.clone();
    let failed = Arc::new(AtomicBool::new(false));
    let error = failed.clone();
    let output = device.build_output_stream(
        &config,
        move |samples: &mut [T], _| {
            // Wait for the callback after the last data block before advancing.
            if sink.ended {
                end.store(true, Ordering::Release);
            }
            sink.render(samples, channels, &mut processor);
            let elapsed = (sink.frames * tempo * 10 / u64::from(rate)) as u32;
            cursor.store(sink.start_ms.saturating_add(elapsed), Ordering::Release);
            if let Some(index) = sink.changed.take() {
                changed.store(index, Ordering::Release);
            }
        },
        move |_| error.store(true, Ordering::Release),
        None,
    )?;
    feed.fill()?;
    Ok(TrackStream {
        #[cfg(all(target_os = "linux", not(target_env = "ohos")))]
        anchor: (std::time::Instant::now(), start_ms),
        route: Some(format!(
            "{} · {rate} Hz · {} · {channels} ch",
            device.name().unwrap_or_else(|_| "CPAL".into()),
            T::FORMAT
        )),
        tempo_delta: settings.tempo_delta,
        updates,
        index,
        output,
        done,
        failed,
        position,
        transition,
        file: feed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_power_preserves_energy_and_exact_endpoints() {
        assert_eq!(fade_gains(0., true), (1., 0.));
        assert_eq!(fade_gains(1., true), (0., 1.));
        assert_eq!(fade_gains(0.5, false), (0.5, 0.5));
        for i in 0..=100 {
            let (a, b) = fade_gains(i as f32 / 100., true);
            assert!((a * a + b * b - 1.).abs() < 1e-6);
        }
    }

    #[test]
    fn continuous_output_switches_clock_at_the_first_incoming_sample() {
        for rate in [44_100, 48_000, 96_000, 192_000] {
            for (automatic_ms, between_albums, overlap_ms) in
                [(0, false, 0u32), (250, false, 250), (250, true, 0)]
            {
                let fade = super::super::Crossfade {
                    automatic_ms,
                    between_albums,
                    ..Default::default()
                };
                let source = FileStream::from_bytes(girabrani_audio::fixture_wav(), 0).unwrap();
                let mut deck = Deck::new(0, 0, source, rate, 100).unwrap();
                deck.remaining = u64::from(rate);
                let (mut feed, mut sink) = Feed::new(deck, rate, 100, 0);
                feed.prepare(fade, || Some(1));
                let job = feed.preload.as_ref().unwrap();
                feed.ready = job.result.recv().unwrap();
                feed.prepare(fade, || Some(1));
                let (_, mut processor) = dsp::processor(dsp::Effects::default(), rate, 0);
                let mut played = 0;
                let splice = u64::from(rate) * (1000 - u64::from(overlap_ms)) / 1000;
                while played < splice + u64::from(rate) / 2 {
                    feed.fill().unwrap();
                    let mut block = [0.0f32; 1024];
                    sink.render(&mut block, 2, &mut processor);
                    played += 512;
                    if sink.changed.take().is_some() {
                        assert_eq!(played - sink.frames, splice);
                        feed.acknowledge();
                    }
                    assert_eq!(
                        sink.frames,
                        if played > splice {
                            played - splice
                        } else {
                            played
                        }
                    );
                    assert!(!sink.ended);
                }
                assert_eq!(feed.deck.index, 1);
                assert!(feed.fade.is_none());
            }
        }
    }

    #[test]
    fn early_skip_reuses_only_the_prepared_song_at_its_original_position() {
        let source = FileStream::from_bytes(girabrani_audio::fixture_wav(), 0).unwrap();
        let mut deck = Deck::new(0, 0, source, 48000, 100).unwrap();
        deck.remaining = 48000 * 180;
        let (mut feed, _) = Feed::new(deck, 48000, 100, 0);
        feed.prepare(Default::default(), || Some(1));
        feed.ready = feed.preload.as_ref().unwrap().result.recv().unwrap();
        assert!(feed.take_for_restart(2, 0).is_none());
        assert!(feed.take_for_restart(1, 1500).is_none());
        let (next, rate) = feed.take_for_restart(1, 0).unwrap();
        assert_eq!((next.index, next.start_ms, rate), (1, 0, 48000));
        assert!(feed.ready.is_none());
    }

    #[test]
    fn cancelled_preload_and_manual_skip_respect_the_requested_seek() {
        let source = FileStream::from_bytes(girabrani_audio::fixture_wav(), 0).unwrap();
        let mut deck = Deck::new(0, 0, source, 48000, 100).unwrap();
        deck.remaining = 48000;
        let (mut feed, mut sink) = Feed::new(deck, 48000, 100, 0);
        let fade = super::super::Crossfade {
            automatic_ms: 500,
            ..Default::default()
        };
        feed.prepare(fade, || Some(1));
        feed.prepare(fade, || None);
        assert!(feed.preload.is_none() && feed.ready.is_none());
        assert!(feed.skip(
            2,
            1500,
            super::super::Crossfade {
                manual_ms: 500,
                equal_power: true,
                ..Default::default()
            }
        ));
        assert!(feed.fade.as_ref().unwrap().equal_power);
        feed.fill().unwrap();
        let (_, mut processor) = dsp::processor(dsp::Effects::default(), 48000, 0);
        sink.render(&mut [0.0f32; 960], 2, &mut processor);
        assert_eq!(sink.changed, Some(2));
        assert_eq!(sink.start_ms, 1500);
        assert_eq!(sink.frames, 480);
    }

    #[test]
    fn tempo_and_output_rate_share_the_same_media_clock() {
        for (rate, percent) in [(44100, 50), (48000, 85), (44100, 135), (48000, 200)] {
            let source = FileStream::from_bytes(girabrani_audio::fixture_wav(), 250).unwrap();
            let deck = Deck::new(0, 250, source, rate, percent).unwrap();
            let (mut feed, mut sink) = Feed::new(deck, rate, percent, 0);
            let (_, mut processor) = dsp::processor(dsp::Effects::default(), rate, 0);
            let mut samples = [0.0f32; 1024];
            while !sink.ended {
                feed.fill().unwrap();
                let before = sink.frames;
                sink.render(&mut samples, 2, &mut processor);
                assert!(sink.ended || sink.frames > before);
                assert!(samples.iter().all(|sample| sample.is_finite()));
            }
            let elapsed = sink.frames * percent * 10 / u64::from(rate);
            assert_eq!(250 + elapsed, 1000);
            sink.render(&mut samples, 2, &mut processor);
            assert!(samples.iter().all(|&sample| sample == 0.));
        }
    }
}

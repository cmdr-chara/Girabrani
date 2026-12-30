use super::{Notify, Order, Status};
#[cfg(target_env = "ohos")]
use crate::ohaudio as cpal;
#[cfg(not(target_env = "ohos"))]
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use girabrani_audio::FileStream;
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering},
        mpsc::{self, RecvTimeoutError, Sender},
    },
    time::{Duration, Instant},
};

use crate::{Effects, dsp};
mod file;
#[cfg(target_os = "macos")]
mod nominal;
mod resample;
mod tempo;

pub struct DeviceInfo {
    pub name: String,
    pub default_rate: u32,
    pub rates: Vec<u32>,
}

// Only offer rates the existing PCM sink can open, keeping the device's
// channel layout. A range may describe either a single rate or a continuum.
fn supported_rates(
    default: &cpal::SupportedStreamConfig,
    ranges: impl Iterator<Item = cpal::SupportedStreamConfigRange>,
) -> std::collections::BTreeMap<u32, cpal::SupportedStreamConfig> {
    use cpal::SampleFormat::{F32, I16, I32, U16};
    let mut configs = std::collections::BTreeMap::new();
    for range in ranges {
        if range.channels() != default.channels()
            || !matches!(range.sample_format(), F32 | I16 | I32 | U16)
        {
            continue;
        }
        for rate in [
            44_100,
            48_000,
            88_200,
            96_000,
            176_400,
            192_000,
            352_800,
            384_000,
            range.min_sample_rate().0,
            range.max_sample_rate().0,
        ] {
            if !(8_000..=768_000).contains(&rate) {
                continue;
            }
            if let Some(config) = range.try_with_sample_rate(cpal::SampleRate(rate)) {
                if range.sample_format() == default.sample_format() {
                    configs.insert(rate, config);
                } else {
                    configs.entry(rate).or_insert(config);
                }
            }
        }
    }
    if matches!(default.sample_format(), F32 | I16 | I32 | U16) {
        configs.insert(default.sample_rate().0, default.clone());
    }
    configs
}

// CPAL 0.16 caches the first WASAPI enumerator process-wide. If the short-lived
// settings reader creates it in its own STA, Windows can unload MMDevAPI when
// that thread exits. Create it in a process-lifetime MTA before any caller uses it.
#[cfg(windows)]
fn prepare_wasapi() -> bool {
    use std::sync::OnceLock;
    use windows::Win32::System::Com::{
        COINIT_MULTITHREADED, CoIncrementMTAUsage, CoInitializeEx, CoUninitialize,
    };
    static READY: OnceLock<bool> = OnceLock::new();
    *READY.get_or_init(|| {
        // A fresh thread also works when the caller already owns a UI STA.
        std::thread::spawn(|| {
            // SAFETY: balance the thread's initialization here. Keep one MTA
            // usage reference for the same lifetime as CPAL's static enumerator.
            unsafe {
                if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
                    return false;
                }
                let pinned = CoIncrementMTAUsage().is_ok();
                if pinned {
                    let _ = cpal::default_host().default_output_device();
                }
                CoUninitialize();
                pinned
            }
        })
        .join()
        .unwrap_or(false)
    })
}

pub fn output_info() -> Vec<DeviceInfo> {
    #[cfg(windows)]
    if !prepare_wasapi() {
        return Vec::new();
    }
    let mut devices: Vec<_> = cpal::default_host()
        .output_devices()
        .into_iter()
        .flatten()
        .filter_map(|device| {
            let name = device.name().ok()?;
            let default = device.default_output_config().ok()?;
            let ranges = device.supported_output_configs().into_iter().flatten();
            let rates = supported_rates(&default, ranges).into_keys().collect();
            Some(DeviceInfo {
                name,
                default_rate: default.sample_rate().0,
                rates,
            })
        })
        .filter(|device| !device.name.trim().is_empty())
        .collect();
    devices.sort_by(|a, b| a.name.cmp(&b.name));
    devices.dedup_by(|a, b| a.name == b.name);
    devices
}

pub fn output_devices() -> Vec<String> {
    output_info()
        .into_iter()
        .map(|device| device.name)
        .collect()
}

#[derive(Default, Clone, PartialEq)]
struct OutputConfig {
    name: Option<String>,
    rate: Option<u32>,
}

#[derive(Clone, Copy, Default)]
struct Crossfade {
    equal_power: bool,
    automatic_ms: u32,
    manual_ms: u32,
    between_albums: bool,
}

pub struct Output {
    active_route: Arc<Mutex<Option<String>>>,
    device: Arc<Mutex<OutputConfig>>,
    segment: Arc<Mutex<Option<(usize, u32, u32)>>>,
    effects: Arc<Mutex<Effects>>,
    fades: Arc<Mutex<Crossfade>>,
    requests: Sender<(usize, bool, Option<u32>)>,
    order: Arc<Order>,
    sleep_until: Arc<Mutex<Option<Instant>>>,
}

impl Output {
    pub fn default_device() -> Option<String> {
        #[cfg(windows)]
        if !prepare_wasapi() {
            return None;
        }
        cpal::default_host()
            .default_output_device()?
            .name()
            .ok()
            .filter(|name| !name.trim().is_empty())
    }

    // CPAL has no portable default-route notification. Keep enumeration off
    // the UI, decoder and callback threads, and stop when this output closes.
    pub fn watch_default(
        &self,
        mut previous: Option<String>,
        changed: impl Fn(Option<String>) + Send + 'static,
    ) {
        let device = Arc::downgrade(&self.device);
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_secs(2));
                if device.strong_count() == 0 {
                    break;
                }
                let current = Self::default_device();
                if current != previous {
                    previous.clone_from(&current);
                    changed(current);
                }
            }
        });
    }

    pub fn new(notify: Notify) -> Self {
        let active_route = Arc::new(Mutex::new(None));
        let route = active_route.clone();
        let (requests, commands) = mpsc::channel();
        let device = Arc::new(Mutex::new(OutputConfig::default()));
        let selected_device = device.clone();
        let effects = Arc::new(Mutex::new(Effects::default()));
        let tuning = effects.clone();
        let fades = Arc::new(Mutex::new(Crossfade::default()));
        let transitions = fades.clone();
        let order = Arc::new(Order::default());
        let playback_order = order.clone();
        let sleep_until = Arc::new(Mutex::new(None));
        let timer = sleep_until.clone();
        let segment = Arc::new(Mutex::new(None));
        let looping = segment.clone();
        std::thread::spawn(move || {
            let mut stream: Option<TrackStream> = None;
            let mut playing = false;
            let mut paused_seek = None;
            let mut current_device = OutputConfig::default();
            let mut pending = None;
            loop {
                // Sleep indefinitely when paused. Only the worker observes end of stream.
                let request = if let Some(cmd) = pending.take() {
                    cmd
                } else if let Some(active) = stream.as_mut().filter(|_| playing) {
                    if let Some(position) = active.accept_transition() {
                        notify(active.index, Status::Playing, position);
                    }
                    active.tune(*tuning.lock().unwrap_or_else(|e| e.into_inner()));
                    let fade = *transitions.lock().unwrap_or_else(|e| e.into_inner());
                    let loop_active = looping
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .is_some_and(|(id, _, _)| id == active.index);
                    active.file.prepare(fade, || {
                        if loop_active {
                            None
                        } else {
                            playback_order.upcoming(active.index)
                        }
                    });
                    let filled = active.file.fill();
                    if filled.is_err() || active.failed.load(Ordering::Acquire) {
                        if let Err(error) = filled {
                            eprintln!("Audio: {error}");
                        }
                        let position = active.position.load(Ordering::Acquire);
                        paused_seek = Some((active.index, position));
                        *route.lock().unwrap_or_else(|e| e.into_inner()) = None;
                        notify(active.index, Status::Failed, position);
                        stream = None;
                        playing = false;
                        continue;
                    }
                    match commands.recv_timeout(Duration::from_millis(40)) {
                        Ok(cmd) => cmd,
                        Err(RecvTimeoutError::Disconnected) => break,
                        Err(RecvTimeoutError::Timeout) => {
                            if let Some(position) = active.accept_transition() {
                                notify(active.index, Status::Playing, position);
                                continue;
                            }
                            let mut deadline = timer.lock().unwrap_or_else(|e| e.into_inner());
                            if deadline.take_if(|at| Instant::now() >= *at).is_some() {
                                (active.index, false, None)
                            } else if let Some((id, a, b)) =
                                *looping.lock().unwrap_or_else(|e| e.into_inner())
                                && id == active.index
                                && (active.position.load(Ordering::Acquire) >= b
                                    || active.done.load(Ordering::Acquire))
                            {
                                (id, true, Some(a))
                            } else if active.done.load(Ordering::Acquire) {
                                let (next, play) = playback_order.after(active.index);
                                (next, play, Some(0))
                            } else {
                                #[cfg(all(target_os = "linux", not(target_env = "ohos")))]
                                if let Some(position) = active.clock_correction() {
                                    notify(active.index, Status::Playing, position);
                                }
                                continue;
                            }
                        }
                    }
                } else if let Ok(cmd) = commands.recv() {
                    cmd
                } else {
                    break;
                };
                // A burst of skips may arrive while the device or decoder opens.
                // Keep a seek followed by pause/resume on the same track.
                let (mut index, mut play, mut seek) = request;
                while let Ok((next, active, position)) = commands.try_recv() {
                    if next != index || position.is_some() {
                        seek = position;
                    }
                    index = next;
                    play = active;
                }
                if let Some(active) = stream.as_mut() {
                    active.accept_transition();
                }
                let seek = seek.or_else(|| {
                    paused_seek
                        .filter(|(track, _)| *track == index)
                        .map(|(_, ms)| ms)
                });
                paused_seek = None;
                let settings = *tuning.lock().unwrap_or_else(|e| e.into_inner());
                let requested = selected_device
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone();
                // Remember the consumed sample before replacing an output. A
                // failed open must leave both the UI and the next Play here.
                let position = seek.or_else(|| {
                    stream
                        .as_ref()
                        .filter(|s| s.index == index)
                        .map(|s| s.position.load(Ordering::Acquire))
                });
                // Flush queued samples at the old speed or on a lost route.
                let replace = current_device != requested
                    || stream.as_ref().is_some_and(|s| {
                        s.tempo_delta != settings.tempo_delta || s.failed.load(Ordering::Acquire)
                    });
                let seek = if replace { position } else { seek };
                current_device = requested;
                let fade = *transitions.lock().unwrap_or_else(|e| e.into_inner());
                if playing
                    && play
                    && !replace
                    && fade.manual_ms > 0
                    && let Some(active) = stream.as_mut()
                    && active.index != index
                    && active.file.skip(index, seek.unwrap_or_default(), fade)
                {
                    // The callback publishes the change when the first mixed frame is played.
                    continue;
                }
                // A fresh output flushes samples already submitted to the OS.
                // Reuse the prepared decoder only with the same device and tempo.
                let prepared = if play && !replace {
                    stream
                        .as_mut()
                        .filter(|s| s.index != index)
                        .and_then(|s| s.file.take_for_restart(index, seek.unwrap_or(0)))
                } else {
                    None
                };
                let result = apply(
                    &mut stream,
                    index,
                    play,
                    seek,
                    settings,
                    &current_device,
                    prepared,
                );
                // Opening an output may block. Avoid publishing the old song
                // over the user's newer selection in the mini player and queue.
                pending = commands.try_recv().ok();
                match result {
                    Ok(position) => {
                        *route.lock().unwrap_or_else(|e| e.into_inner()) =
                            stream.as_ref().and_then(|s| s.route.clone());
                        playing = play;
                        if !play {
                            paused_seek = seek.map(|ms| (index, ms));
                        }
                        if pending.is_some() {
                            continue;
                        }
                        notify(
                            index,
                            if play {
                                Status::Playing
                            } else {
                                Status::Paused
                            },
                            position,
                        );
                    }
                    Err(error) => {
                        *route.lock().unwrap_or_else(|e| e.into_inner()) = None;
                        eprintln!("Audio: {error}");
                        stream = None;
                        playing = false;
                        let position = position.unwrap_or_default();
                        paused_seek = Some((index, position));
                        if pending.is_none() {
                            notify(index, Status::Failed, position);
                        }
                    }
                }
            }
        });
        Self {
            active_route,
            device,
            segment,
            effects,
            fades,
            requests,
            order,
            sleep_until,
        }
    }

    pub fn active_route(&self) -> Option<String> {
        self.active_route
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn set_effects(&self, effects: Effects) {
        *self.effects.lock().unwrap_or_else(|e| e.into_inner()) = effects;
    }

    pub fn set_crossfade(
        &self,
        automatic_ms: u32,
        manual_ms: u32,
        between_albums: bool,
        equal_power: bool,
    ) {
        *self.fades.lock().unwrap_or_else(|e| e.into_inner()) = Crossfade {
            equal_power,
            automatic_ms,
            manual_ms,
            between_albums,
        };
    }

    pub fn set_device(&self, name: Option<String>) {
        self.configure_device(name, None);
    }

    pub fn configure_device(&self, name: Option<String>, rate: Option<u32>) {
        *self.device.lock().unwrap_or_else(|e| e.into_inner()) = OutputConfig { name, rate };
    }

    pub fn set_loop(&self, segment: Option<(usize, u32, u32)>) {
        *self.segment.lock().unwrap_or_else(|e| e.into_inner()) = segment;
    }

    pub fn set_repeat(&self, mode: girabrani_core::Repeat) {
        self.order.set_repeat(mode);
    }

    pub fn set_pause_after(&self, index: Option<usize>) {
        *self
            .order
            .pause_after
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = index;
    }

    pub fn set_sleep_timer(&self, duration: Duration) {
        *self.sleep_until.lock().unwrap_or_else(|e| e.into_inner()) =
            (!duration.is_zero()).then(|| Instant::now() + duration);
    }

    pub fn set_order(&self, ids: &[usize]) {
        self.order.replace(ids);
    }

    pub fn request(&self, index: usize, play: bool, seek: Option<u32>) -> bool {
        // A timer which elapsed while paused must not stop a later session.
        if play {
            self.sleep_until
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .take_if(|at| Instant::now() >= *at);
        }
        index < girabrani_library::track_count() && self.requests.send((index, play, seek)).is_ok()
    }
}

struct TrackStream {
    #[cfg(all(target_os = "linux", not(target_env = "ohos")))]
    anchor: (Instant, u32),
    route: Option<String>,
    tempo_delta: i8,
    updates: dsp::Updates,
    index: usize,
    output: cpal::Stream,
    done: Arc<AtomicBool>,
    failed: Arc<AtomicBool>,
    position: Arc<AtomicU32>,
    transition: Arc<AtomicUsize>,
    file: file::Feed,
}

impl TrackStream {
    fn reported_position(&mut self, seek: Option<u32>) -> u32 {
        let position = seek.unwrap_or_else(|| self.position.load(Ordering::Acquire));
        #[cfg(all(target_os = "linux", not(target_env = "ohos")))]
        {
            self.anchor = (Instant::now(), position);
        }
        position
    }

    // The UI and MPRIS extrapolate between notifications. A stalled device
    // consumes fewer samples than that clock predicts. Allow for normal
    // callback jitter and correct larger gaps before the next pause.
    #[cfg(all(target_os = "linux", not(target_env = "ohos")))]
    fn clock_correction(&mut self) -> Option<u32> {
        let position = self.position.load(Ordering::Acquire);
        if self.transition.load(Ordering::Acquire) != usize::MAX {
            return None;
        }
        let (at, start) = self.anchor;
        let playback = crate::now_playing::Playback {
            active: true,
            position_ms: start,
            speed: (100 + i16::from(self.tempo_delta)) as u32,
        };
        if !playback.drifted(at.elapsed(), position) {
            return None;
        }
        Some(self.reported_position(Some(position)))
    }

    fn accept_transition(&mut self) -> Option<u32> {
        let index = self.transition.swap(usize::MAX, Ordering::AcqRel);
        if index == usize::MAX {
            return None;
        }
        self.index = index;
        self.file.acknowledge();
        Some(self.reported_position(None))
    }

    fn tune(&mut self, mut settings: Effects) {
        // Apply track-specific ReplayGain to each decoder before the mix.
        self.file.replay_gain = settings.replay_gain;
        settings.replay_gain = 0;
        self.updates.send(settings);
    }
}

fn apply(
    stream: &mut Option<TrackStream>,
    index: usize,
    play: bool,
    seek: Option<u32>,
    settings: Effects,
    device: &OutputConfig,
    prepared: Option<(file::Deck, u32)>,
) -> Result<u32, Box<dyn std::error::Error>> {
    // Replace the consumer too, so pre-seek samples can never leak through.
    if seek.is_some() || stream.as_ref().is_some_and(|s| s.index != index) {
        *stream = None;
    }
    if play && stream.is_none() {
        *stream = Some(open(index, seek.unwrap_or(0), settings, device, prepared)?);
    }
    if let Some(active) = stream {
        active.tune(settings);
        if play {
            active.output.play()?;
        } else {
            active.output.pause()?;
        }
        return Ok(active.reported_position(seek));
    }
    Ok(seek.unwrap_or(0))
}

fn open(
    index: usize,
    start_ms: u32,
    settings: Effects,
    requested: &OutputConfig,
    prepared: Option<(file::Deck, u32)>,
) -> Result<TrackStream, Box<dyn std::error::Error>> {
    #[cfg(windows)]
    if !prepare_wasapi() {
        return Err("could not initialize WASAPI".into());
    }
    let host = cpal::default_host();
    let device = match requested.name.as_deref() {
        Some(name) => host
            .output_devices()?
            .find(|device| device.name().as_deref().ok() == Some(name))
            .ok_or("selected output disconnected")?,
        None => host.default_output_device().ok_or("no default output")?,
    };
    // CoreAudio can return a placeholder handle with no route. Starting a stream
    // on it succeeds but never delivers a sample callback.
    let config = device.default_output_config()?;
    let ranges = device.supported_output_configs();
    let mut configs = supported_rates(&config, ranges.into_iter().flatten());
    let follows = requested.rate.is_none().then(|| Rates {
        offered: configs.keys().copied().collect(),
        fallback: config.sample_rate().0,
    });
    if let Some((deck, rate)) = prepared
        && let Some(format) = configs.get(&rate)
        && follows
            .as_ref()
            .map_or(requested.rate == Some(rate), |rates| {
                rates.pick(deck.sample_rate()) == rate
            })
    {
        #[cfg(target_os = "macos")]
        if rate != config.sample_rate().0 {
            nominal::set(requested.name.as_deref(), rate);
        }
        if let Ok(mut stream) = file::start(&device, format.clone(), deck, settings) {
            stream.file.follow(follows);
            return Ok(stream);
        }
    }
    let mut source = decode(index, start_ms)?;
    let wanted = match &follows {
        Some(rates) => rates.pick(source.sample_rate()),
        None => requested.rate.unwrap_or_default(),
    };
    // Revalidate on open. Hot-plug or a mode change can invalidate a saved
    // rate between enumeration and playback, even under the same name.
    if wanted != config.sample_rate().0
        && let Some(preferred) = configs.remove(&wanted)
    {
        #[cfg(target_os = "macos")]
        nominal::set(requested.name.as_deref(), wanted);
        if let Ok(mut stream) = file::open(&device, preferred, index, source, start_ms, settings) {
            stream.file.follow(follows);
            return Ok(stream);
        }
        source = decode(index, start_ms)?;
    }
    // The device may have moved to the wanted rate and still refused the stream.
    let config = device.default_output_config().unwrap_or(config);
    let mut stream = file::open(&device, config, index, source, start_ms, settings)?;
    stream.file.follow(follows);
    Ok(stream)
}

/// The rates an output offers to the songs it follows.
struct Rates {
    offered: Vec<u32>,
    fallback: u32,
}

impl Rates {
    /// The song's own rate, or one it converts to in whole steps, or the output's current one.
    fn pick(&self, song: u32) -> u32 {
        let full = || self.offered.iter().copied().filter(|rate| *rate >= 44_100);
        full()
            .find(|rate| *rate == song)
            .or_else(|| full().find(|rate| rate.is_multiple_of(song)))
            .or_else(|| full().rev().find(|rate| song.is_multiple_of(*rate)))
            .unwrap_or(self.fallback)
    }
}

fn decode(index: usize, start_ms: u32) -> Result<FileStream, Box<dyn std::error::Error>> {
    Ok(match girabrani_library::local_track(index) {
        Some(track) => FileStream::open(&track.path, start_ms)?,
        #[cfg(test)]
        None => FileStream::from_bytes(girabrani_audio::study_wav(index), start_ms)?,
        #[cfg(not(test))]
        None => return Err("Track unavailable".into()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_follows_the_song_to_the_closest_rate_it_offers() {
        let dac = Rates {
            offered: vec![44_100, 48_000, 88_200, 96_000],
            fallback: 48_000,
        };
        for (song, rate) in [
            (44_100, 44_100),
            (96_000, 96_000),
            (192_000, 96_000),
            (176_400, 88_200),
            (22_050, 44_100),
            (50_000, 48_000),
        ] {
            assert_eq!(dac.pick(song), rate);
        }
        let headset = Rates {
            offered: vec![16_000, 48_000],
            fallback: 48_000,
        };
        assert_eq!(headset.pick(16_000), 48_000);
        assert_eq!(headset.pick(44_100), 48_000);
    }

    #[test]
    fn output_choices_keep_channel_layout_and_prefer_the_native_format() {
        use cpal::{
            SampleFormat::*, SampleRate, SupportedBufferSize::Unknown, SupportedStreamConfigRange,
        };
        let range = |channels, low, high, format| {
            SupportedStreamConfigRange::new(
                channels,
                SampleRate(low),
                SampleRate(high),
                Unknown,
                format,
            )
        };
        let default = range(2, 44_100, 44_100, F32).with_max_sample_rate();
        let ranges = [
            range(2, 48_000, 96_000, I16),
            range(2, 96_000, 96_000, F32),
            range(1, 192_000, 192_000, F32),
            range(2, 176_400, 176_400, F64),
        ];
        let configs = supported_rates(&default, ranges.into_iter());
        assert_eq!(
            configs.keys().copied().collect::<Vec<_>>(),
            [44_100, 48_000, 88_200, 96_000]
        );
        assert_eq!(configs[&96_000].sample_format(), F32);
    }

    #[test]
    fn unavailable_output_keeps_the_seek_for_retry_only_on_the_same_track() {
        let (tx, rx) = mpsc::channel();
        let output = Output::new(Arc::new(move |index, status, position| {
            tx.send((index, status, position)).unwrap();
        }));
        output.set_device(Some("Girabrani test: missing output".into()));
        for (track, seek, expected) in [(0, Some(8000), 8000), (0, None, 8000), (1, None, 0)] {
            assert!(output.request(track, true, seek));
            assert_eq!(
                rx.recv_timeout(Duration::from_secs(5)).unwrap(),
                (track, Status::Failed, expected)
            );
        }
    }
}

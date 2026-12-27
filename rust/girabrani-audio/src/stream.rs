use girabrani_library::LocalTrack;
use std::{fs::File, io::ErrorKind, path::Path, sync::LazyLock, time::Duration};
use symphonia::core::{
    audio::SampleBuffer,
    codecs::{CodecRegistry, Decoder},
    errors::{Error, Result},
    formats::{FormatOptions, FormatReader, SeekMode, SeekTo},
    io::MediaSourceStream,
    meta::{MetadataRevision, StandardTagKey},
    probe::{Hint, ProbeResult},
};

static CODECS: LazyLock<CodecRegistry> = LazyLock::new(|| {
    let mut registry = CodecRegistry::new();
    symphonia::default::register_enabled_codecs(&mut registry);
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    registry.register_all::<symphonia_adapter_libopus::OpusDecoder>();
    registry
});

fn probe(path: &Path) -> Result<ProbeResult> {
    probe_source(Box::new(File::open(path)?))
}

pub(super) fn probe_source(
    source: Box<dyn symphonia::core::io::MediaSource>,
) -> Result<ProbeResult> {
    let stream = MediaSourceStream::new(source, Default::default());
    let options = FormatOptions {
        enable_gapless: true,
        ..Default::default()
    };
    symphonia::default::get_probe().format(&Hint::new(), stream, &options, &Default::default())
}

fn tag(revision: &MetadataRevision, key: StandardTagKey) -> Option<String> {
    revision
        .tags()
        .iter()
        .find(|t| t.std_key == Some(key))
        // RIFF INFO strings keep their NUL terminator and padding.
        .map(|t| {
            t.value
                .to_string()
                .trim_matches(|c: char| c == '\0' || c.is_whitespace())
                .to_owned()
        })
        .filter(|v| !v.is_empty())
}

/// Read metadata and verify the stream can deliver its first audio frame.
pub fn inspect(path: &Path) -> Result<LocalTrack> {
    inspect_with_cover(path, |_| {})
}

pub fn inspect_with_cover(path: &Path, cover: impl FnOnce(&[u8])) -> Result<LocalTrack> {
    inspect_file(path, File::open(path)?, cover)
}

pub fn inspect_file(path: &Path, file: File, cover: impl FnOnce(&[u8])) -> Result<LocalTrack> {
    read_file(path, file, cover, true)
}

/// Read tags for a song already in the catalog. New imports use `inspect_file`
/// to verify the audio before committing a copy.
pub fn read_metadata(path: &Path, file: File, cover: impl FnOnce(&[u8])) -> Result<LocalTrack> {
    read_file(path, file, cover, false)
}

fn read_file(
    path: &Path,
    file: File,
    cover: impl FnOnce(&[u8]),
    verify: bool,
) -> Result<LocalTrack> {
    let mut media = probe_source(Box::new(file))?;
    let stream = AudioTrack::new(media.format.as_ref())?;
    let codec = CODECS
        .get_codec(stream.decoder.codec_params().codec)
        .ok_or(Error::Unsupported("unknown codec"))?;
    let container = media.format.metadata();
    let external = media.metadata.get();
    let visuals = container
        .current()
        .into_iter()
        .chain(external.as_ref().and_then(|m| m.current()))
        .flat_map(MetadataRevision::visuals);
    if let Some(image) = visuals
        .filter(|v| !v.data.is_empty() && v.data.len() <= 8 * 1024 * 1024)
        .max_by_key(|v| v.usage == Some(symphonia::core::meta::StandardVisualKey::FrontCover))
    {
        cover(&image.data);
    }
    let field = |key| {
        container
            .current()
            .and_then(|m| tag(m, key))
            .or_else(|| external.as_ref()?.current().and_then(|m| tag(m, key)))
    };
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    let (artist, title) = name.split_once(" - ").unwrap_or(("—", &name));
    let number = |key| {
        field(key)?
            .split_whitespace()
            .next()?
            .parse::<f32>()
            .ok()
            .filter(|v| v.is_finite())
    };
    let track_gain = number(StandardTagKey::ReplayGainTrackGain);
    let album_gain = number(StandardTagKey::ReplayGainAlbumGain);
    let track_peak = number(StandardTagKey::ReplayGainTrackPeak).filter(|&p| p > 0.);
    let album_peak = number(StandardTagKey::ReplayGainAlbumPeak).filter(|&p| p > 0.);
    let factor = |gain: Option<f32>, peak: Option<f32>| {
        gain.map_or(1., |db| {
            10_f32.powf(db / 20.).min(1. / peak.unwrap_or(1.)).min(1.)
        })
    };
    let ordinal = |key| {
        field(key)?
            .split('/')
            .next()?
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|n| *n > 0)
    };
    let year = [
        StandardTagKey::Date,
        StandardTagKey::ReleaseDate,
        StandardTagKey::OriginalDate,
    ]
    .into_iter()
    .find_map(|key| {
        let date = field(key)?;
        let year = date.get(..4)?;
        year.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| year.to_owned())
    });
    let mut format = codec.short_name.to_uppercase().replace('_', " ");
    if format.starts_with("PCM ")
        && let Some(ext) = path.extension().and_then(|s| s.to_str())
    {
        if ext.eq_ignore_ascii_case("wav") {
            format = "WAV".into();
        } else if ext.eq_ignore_ascii_case("aiff") || ext.eq_ignore_ascii_case("aif") {
            format = "AIFF".into();
        }
    }
    let mut track = LocalTrack {
        replay_gain: [
            factor(track_gain.or(album_gain), track_peak.or(album_peak)),
            factor(album_gain.or(track_gain), album_peak.or(track_peak)),
        ],
        path: path.to_owned(),
        document: None,
        title: field(StandardTagKey::TrackTitle).unwrap_or_else(|| title.to_owned()),
        artist: field(StandardTagKey::Artist).unwrap_or_else(|| artist.to_owned()),
        album: field(StandardTagKey::Album),
        album_artist: field(StandardTagKey::AlbumArtist),
        genre: field(StandardTagKey::Genre),
        composer: field(StandardTagKey::Composer).filter(|name| name.len() <= 256),
        year,
        disc: ordinal(StandardTagKey::DiscNumber),
        number: ordinal(StandardTagKey::TrackNumber),
        quality: format!("{format} · {} kHz", f64::from(stream.rate) / 1000.),
        mono: false,
        bit_depth: stream
            .decoder
            .codec_params()
            .bits_per_sample
            .filter(|&bits| bits > 0),
        duration_ms: stream.duration_ms,
    };
    if !verify && let Some(channels) = stream.decoder.codec_params().channels {
        track.mono = channels.count() == 1;
        return Ok(track);
    }
    let mut input = FileStream::new(media.format, stream, 0)?;
    if input.next_frame()?.is_none() {
        return Err(Error::Unsupported("empty audio stream"));
    }
    track.mono = input.channels == 1;
    Ok(track)
}

struct AudioTrack {
    id: u32,
    decoder: Box<dyn Decoder>,
    rate: u32,
    duration_ms: u32,
    base: symphonia::core::units::TimeBase,
}

/// One decoded packet at a time. All methods run on the transport worker.
pub struct FileStream {
    reader: Box<dyn FormatReader>,
    track: AudioTrack,
    buffer: SampleBuffer<f32>,
    channels: usize,
    cursor: usize,
    skip: u64,
    ended: bool,
}

/// Peak envelope for the visualization. Memory use is independent of track length.
pub fn file_waveform(track: &LocalTrack) -> Result<[f32; 64]> {
    Ok(super::analysis::analyze_file(track, || true)?.peaks)
}

impl AudioTrack {
    fn new(reader: &dyn FormatReader) -> Result<Self> {
        let track = reader
            .default_track()
            .ok_or(Error::Unsupported("missing audio track"))?;
        let params = &track.codec_params;
        if params
            .channels
            .is_some_and(|channels| !(1..=2).contains(&channels.count()))
        {
            return Err(Error::Unsupported("expected mono or stereo"));
        }
        let rate = params
            .sample_rate
            .filter(|&r| (1..=768_000).contains(&r))
            .ok_or(Error::Unsupported("invalid sample rate"))?;
        let base = params
            .time_base
            .ok_or(Error::Unsupported("missing time base"))?;
        let frames = params
            .n_frames
            .ok_or(Error::Unsupported("missing duration"))?;
        let duration = Duration::from(base.calc_time(frames)).as_millis();
        let duration_ms = u32::try_from(duration)
            .ok()
            .filter(|&ms| ms != 0)
            .ok_or(Error::Unsupported("invalid duration"))?;
        let decoder = CODECS.make(params, &Default::default())?;
        Ok(AudioTrack {
            id: track.id,
            decoder,
            rate,
            duration_ms,
            base,
        })
    }
}

impl FileStream {
    pub(super) fn from_track(track: &LocalTrack) -> Result<Self> {
        Self::from_reader(probe_source(Box::new(track.open()?))?.format, 0)
    }

    pub fn open(path: &Path, start_ms: u32) -> Result<Self> {
        Self::from_reader(probe(path)?.format, start_ms)
    }

    pub fn from_bytes(bytes: Vec<u8>, start_ms: u32) -> Result<Self> {
        let source = std::io::Cursor::new(bytes);
        Self::from_reader(probe_source(Box::new(source))?.format, start_ms)
    }

    fn from_reader(reader: Box<dyn FormatReader>, start_ms: u32) -> Result<Self> {
        let track = AudioTrack::new(reader.as_ref())?;
        Self::new(reader, track, start_ms)
    }

    fn new(mut reader: Box<dyn FormatReader>, track: AudioTrack, start_ms: u32) -> Result<Self> {
        let ended = start_ms >= track.duration_ms;
        let mut skip = 0;
        if !ended && start_ms > 0 {
            // Prime inter-packet codecs before the target. Timestamps in WebM
            // are container ticks, not necessarily samples.
            let target = Duration::from_millis(u64::from(start_ms));
            let pre_roll = target.saturating_sub(Duration::from_millis(150));
            let to = SeekTo::Time {
                time: pre_roll.into(),
                track_id: Some(track.id),
            };
            let seek = reader.seek(SeekMode::Accurate, to)?;
            let actual = Duration::from(track.base.calc_time(seek.actual_ts));
            skip = (target.saturating_sub(actual).as_secs_f64() * f64::from(track.rate)).round()
                as u64;
        }
        Ok(Self {
            reader,
            track,
            skip,
            ended,
            buffer: SampleBuffer::new(
                0,
                symphonia::core::audio::SignalSpec::new(
                    1,
                    symphonia::core::audio::Channels::FRONT_LEFT,
                ),
            ),
            cursor: 0,
            channels: 0,
        })
    }

    pub fn sample_rate(&self) -> u32 {
        self.track.rate
    }

    fn next_packet(&mut self) -> Result<bool> {
        while !self.ended {
            let packet = match self.reader.next_packet() {
                Err(Error::IoError(e)) if e.kind() == ErrorKind::UnexpectedEof => {
                    self.ended = true;
                    break;
                }
                result => result?,
            };
            if packet.track_id() != self.track.id {
                continue;
            }
            let audio = self.track.decoder.decode(&packet)?;
            let spec = *audio.spec();
            self.channels = spec.channels.count();
            if !(1..=2).contains(&self.channels) || spec.rate != self.track.rate {
                return Err(Error::Unsupported(
                    "expected mono or stereo at a constant rate",
                ));
            }
            let discard = self.skip.min(audio.frames() as u64);
            self.skip -= discard;
            if discard as usize == audio.frames() {
                continue;
            }
            if self.buffer.capacity() < audio.frames() * self.channels {
                self.buffer = SampleBuffer::new(audio.frames() as u64, spec);
            }
            self.buffer.copy_interleaved_ref(audio);
            self.cursor = discard as usize * self.channels;
            return Ok(true);
        }
        Ok(false)
    }

    pub fn next_frame(&mut self) -> Result<Option<[f32; 2]>> {
        if self.cursor == self.buffer.len() && !self.next_packet()? {
            return Ok(None);
        }
        let samples = self.buffer.samples();
        let left = samples[self.cursor];
        self.cursor += self.channels;
        Ok(Some([left, samples[self.cursor - 1]]))
    }
}

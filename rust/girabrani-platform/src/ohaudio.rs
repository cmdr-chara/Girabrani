//! HarmonyOS playback through OHAudio, in the shape of the few cpal types the desktop
//! engine uses. cpal has no backend for this system.
#![allow(non_camel_case_types)]
use std::{
    ffi::{c_int, c_void},
    fmt, ptr,
};

const RATE: u32 = 48_000;
const CHANNELS: u16 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SampleRate(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SampleFormat {
    F32,
    I16,
    I32,
    U16,
}

pub trait SizedSample: Copy + Send + 'static {
    const FORMAT: &'static str;
    const EQUILIBRIUM: Self;
}
pub trait FromSample<T> {
    fn from_sample(value: T) -> Self;
}
macro_rules! sample {
    ($($type:ty, $name:literal, $silence:literal, $value:ident => $convert:expr;)*) => {$(
        impl SizedSample for $type {
            const FORMAT: &'static str = $name;
            const EQUILIBRIUM: Self = $silence;
        }
        impl FromSample<f32> for $type {
            fn from_sample($value: f32) -> Self {
                $convert
            }
        }
    )*};
}
sample! {
    f32, "f32", 0., v => v;
    i16, "i16", 0, v => (v * 32_767.) as i16;
    i32, "i32", 0, v => (f64::from(v) * 2_147_483_647.) as i32;
    u16, "u16", 32_768, v => ((v + 1.) * 32_767.5) as u16;
}

#[derive(Clone, Debug)]
pub struct StreamConfig {
    pub sample_rate: SampleRate,
    pub channels: u16,
}

#[derive(Clone, Copy, Debug)]
pub struct SupportedStreamConfig;

impl SupportedStreamConfig {
    pub fn sample_rate(&self) -> SampleRate {
        SampleRate(RATE)
    }
    pub fn sample_format(&self) -> SampleFormat {
        SampleFormat::F32
    }
    pub fn channels(&self) -> u16 {
        CHANNELS
    }
    pub fn config(&self) -> StreamConfig {
        StreamConfig {
            sample_rate: self.sample_rate(),
            channels: CHANNELS,
        }
    }
}

/// The system mixes at one rate, so there is never a range to choose from.
#[derive(Clone, Copy)]
pub struct SupportedStreamConfigRange(SupportedStreamConfig);

impl SupportedStreamConfigRange {
    pub fn channels(&self) -> u16 {
        CHANNELS
    }
    pub fn sample_format(&self) -> SampleFormat {
        self.0.sample_format()
    }
    pub fn min_sample_rate(&self) -> SampleRate {
        self.0.sample_rate()
    }
    pub fn max_sample_rate(&self) -> SampleRate {
        self.0.sample_rate()
    }
    pub fn try_with_sample_rate(self, rate: SampleRate) -> Option<SupportedStreamConfig> {
        (rate.0 == RATE).then_some(self.0)
    }
}

#[derive(Debug)]
pub struct Failure(&'static str, c_int);

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "OHAudio could not {} ({})", self.0, self.1)
    }
}
impl std::error::Error for Failure {}

pub struct Host;
pub struct Device;

pub fn default_host() -> Host {
    Host
}

impl Host {
    pub fn output_devices(&self) -> Result<std::iter::Once<Device>, Failure> {
        Ok(std::iter::once(Device))
    }
    pub fn default_output_device(&self) -> Option<Device> {
        Some(Device)
    }
}

type Fill = Box<dyn FnMut(&mut [f32]) + Send>;
struct Callbacks {
    fill: Fill,
    failed: Box<dyn Fn() + Send>,
}

pub struct Stream {
    builder: *mut c_void,
    renderer: *mut c_void,
    callbacks: *mut Callbacks,
}
// SAFETY: OHAudio lets any thread start, pause and release a renderer, and `Callbacks` is
// only touched by its callback thread until the renderer is released.
unsafe impl Send for Stream {}

#[repr(C)]
#[derive(Clone, Copy)]
struct RendererCallbacks {
    write: Option<unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, i32) -> i32>,
    event: Option<unsafe extern "C" fn(*mut c_void, *mut c_void, c_int) -> i32>,
    interrupt: Option<unsafe extern "C" fn(*mut c_void, *mut c_void, c_int, c_int) -> i32>,
    error: Option<unsafe extern "C" fn(*mut c_void, *mut c_void, c_int) -> i32>,
}

#[link(name = "ohaudio")]
unsafe extern "C" {
    fn OH_AudioStreamBuilder_Create(builder: *mut *mut c_void, kind: c_int) -> c_int;
    fn OH_AudioStreamBuilder_Destroy(builder: *mut c_void) -> c_int;
    fn OH_AudioStreamBuilder_SetSamplingRate(builder: *mut c_void, rate: i32) -> c_int;
    fn OH_AudioStreamBuilder_SetChannelCount(builder: *mut c_void, count: i32) -> c_int;
    fn OH_AudioStreamBuilder_SetSampleFormat(builder: *mut c_void, format: c_int) -> c_int;
    fn OH_AudioStreamBuilder_SetRendererInfo(builder: *mut c_void, usage: c_int) -> c_int;
    fn OH_AudioStreamBuilder_SetRendererCallback(
        builder: *mut c_void,
        callbacks: RendererCallbacks,
        data: *mut c_void,
    ) -> c_int;
    fn OH_AudioStreamBuilder_GenerateRenderer(
        builder: *mut c_void,
        renderer: *mut *mut c_void,
    ) -> c_int;
    fn OH_AudioRenderer_Start(renderer: *mut c_void) -> c_int;
    fn OH_AudioRenderer_Pause(renderer: *mut c_void) -> c_int;
    fn OH_AudioRenderer_Release(renderer: *mut c_void) -> c_int;
}

const RENDERER: c_int = 1;
const FORMAT_F32: c_int = 4;
const USAGE_MUSIC: c_int = 1;

unsafe extern "C" fn write(
    _: *mut c_void,
    data: *mut c_void,
    buffer: *mut c_void,
    bytes: i32,
) -> i32 {
    let count = usize::try_from(bytes).unwrap_or(0) / size_of::<f32>();
    if data.is_null() || buffer.is_null() || count == 0 {
        return 0;
    }
    // SAFETY: OHAudio passes the pointer given to the builder and a buffer of `bytes` bytes,
    // aligned for the F32 format asked for, and calls from one thread at a time.
    unsafe {
        let samples = std::slice::from_raw_parts_mut(buffer.cast::<f32>(), count);
        samples.fill(0.);
        ((*data.cast::<Callbacks>()).fill)(samples);
    }
    0
}

unsafe extern "C" fn error(_: *mut c_void, data: *mut c_void, _: c_int) -> i32 {
    if !data.is_null() {
        // SAFETY: the pointer given to the builder lives until the renderer is released.
        unsafe { ((*data.cast::<Callbacks>()).failed)() };
    }
    0
}

fn check(what: &'static str, code: c_int) -> Result<(), Failure> {
    if code == 0 {
        Ok(())
    } else {
        Err(Failure(what, code))
    }
}

impl Device {
    pub fn name(&self) -> Result<String, Failure> {
        Ok("HarmonyOS".into())
    }
    pub fn default_output_config(&self) -> Result<SupportedStreamConfig, Failure> {
        Ok(SupportedStreamConfig)
    }
    pub fn supported_output_configs(
        &self,
    ) -> Result<std::iter::Once<SupportedStreamConfigRange>, Failure> {
        Ok(std::iter::once(SupportedStreamConfigRange(
            SupportedStreamConfig,
        )))
    }

    /// `T` is always `f32`, the only format `SupportedStreamConfig` offers.
    pub fn build_output_stream<T: SizedSample + FromSample<f32>>(
        &self,
        config: &StreamConfig,
        mut fill: impl FnMut(&mut [T], &()) + Send + 'static,
        failed: impl Fn(Failure) + Send + 'static,
        _: Option<std::time::Duration>,
    ) -> Result<Stream, Failure> {
        if std::any::TypeId::of::<T>() != std::any::TypeId::of::<f32>() {
            return Err(Failure("use this sample format", 0));
        }
        let fill: Fill = Box::new(move |samples| {
            // SAFETY: `T` is `f32`, checked above.
            let samples = unsafe { &mut *(ptr::from_mut(samples) as *mut [T]) };
            fill(samples, &());
        });
        let mut stream = Stream {
            builder: ptr::null_mut(),
            renderer: ptr::null_mut(),
            callbacks: Box::into_raw(Box::new(Callbacks {
                fill,
                failed: Box::new(move || failed(Failure("keep playing", 0))),
            })),
        };
        let callbacks = RendererCallbacks {
            write: Some(write),
            event: None,
            interrupt: None,
            error: Some(error),
        };
        // SAFETY: the builder is created first and every call checks its result. `Stream`
        // releases what was created, also when a later step fails.
        unsafe {
            check(
                "open",
                OH_AudioStreamBuilder_Create(&mut stream.builder, RENDERER),
            )?;
            let builder = stream.builder;
            check(
                "set the rate",
                OH_AudioStreamBuilder_SetSamplingRate(builder, config.sample_rate.0 as i32),
            )?;
            check(
                "set the channels",
                OH_AudioStreamBuilder_SetChannelCount(builder, i32::from(config.channels)),
            )?;
            check(
                "set the format",
                OH_AudioStreamBuilder_SetSampleFormat(builder, FORMAT_F32),
            )?;
            check(
                "set the usage",
                OH_AudioStreamBuilder_SetRendererInfo(builder, USAGE_MUSIC),
            )?;
            check(
                "set the callback",
                OH_AudioStreamBuilder_SetRendererCallback(
                    builder,
                    callbacks,
                    stream.callbacks.cast(),
                ),
            )?;
            check(
                "create the stream",
                OH_AudioStreamBuilder_GenerateRenderer(builder, &mut stream.renderer),
            )?;
        }
        Ok(stream)
    }
}

impl Stream {
    pub fn play(&self) -> Result<(), Failure> {
        // SAFETY: a `Stream` is only handed out with a live renderer.
        check("play", unsafe { OH_AudioRenderer_Start(self.renderer) })
    }
    pub fn pause(&self) -> Result<(), Failure> {
        // SAFETY: as in `play`. Pausing a stream that never started is refused, harmlessly.
        unsafe { OH_AudioRenderer_Pause(self.renderer) };
        Ok(())
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: releasing the renderer ends its callbacks before their data is freed.
        unsafe {
            if !self.renderer.is_null() {
                OH_AudioRenderer_Release(self.renderer);
            }
            if !self.builder.is_null() {
                OH_AudioStreamBuilder_Destroy(self.builder);
            }
            drop(Box::from_raw(self.callbacks));
        }
    }
}

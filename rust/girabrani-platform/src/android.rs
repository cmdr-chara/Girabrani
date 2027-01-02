use super::{Notify, Status};
use crate::dsp;
use jni::{
    JNIEnv, JavaVM,
    objects::{GlobalRef, JByteBuffer, JObject, JString, JValue},
    sys::{jboolean, jint, jobjectArray},
};
use std::sync::{Arc, Mutex, OnceLock, Weak};

// Media3 serializes a sink's queueInput calls on its playback thread.
// Keep filter history there and reset it on the first buffer after a flush.
thread_local! {
    static FILTERS: std::cell::RefCell<(dsp::Updates, dsp::LiveProcessor)> =
        std::cell::RefCell::new(dsp::processor(dsp::Effects::default(), 48_000, 0));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_cmdrchara_girabrani_StudyProcessor_filter(
    env: JNIEnv,
    _processor: JObject,
    buffer: JByteBuffer,
    bytes: jint,
    reset: jboolean,
    rate: jint,
    track: jint,
) {
    if !(1..=768_000).contains(&rate) || track < 0 {
        return;
    }
    let Ok(len) = usize::try_from(bytes) else {
        return;
    };
    let Ok(capacity) = env.get_direct_buffer_capacity(&buffer) else {
        return;
    };
    if len == 0 || len > capacity {
        return;
    }
    let Ok(ptr) = env.get_direct_buffer_address(&buffer) else {
        return;
    };
    // SAFETY: StudyProcessor owns this direct output buffer exclusively until
    // this synchronous call returns. Only the bytes just written are exposed.
    let samples = unsafe { std::slice::from_raw_parts_mut(ptr, len) };
    FILTERS.with_borrow_mut(|filters| {
        if let Ok(settings) = dsp::MOBILE.try_lock() {
            if reset != 0 || !filters.0.matches(rate as u32, track as usize) {
                *filters = dsp::processor(*settings, rate as u32, track as usize);
            } else {
                filters.0.send(*settings);
            }
        }
        filters.1.begin(reset != 0).pcm16(samples);
    });
}

// MediaSession resolves IDs only against the application's immutable file slots.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_cmdrchara_girabrani_AudioHost_localTrack(
    mut env: JNIEnv,
    _host: JObject,
    index: jint,
) -> jobjectArray {
    let Some(track) = girabrani_library::local_track(index as usize) else {
        return std::ptr::null_mut();
    };
    let mut build = || -> jni::errors::Result<jobjectArray> {
        let array = env.new_object_array(4, "java/lang/String", JObject::null())?;
        let fields = [
            track.document.as_ref().map_or_else(
                || track.path.to_str().unwrap_or_default(),
                |document| document.uri.as_str(),
            ),
            &track.title,
            track.playback_credit(),
            track.album.as_deref().unwrap_or_default(),
        ];
        for (i, value) in fields.into_iter().enumerate() {
            let text = env.new_string(value)?;
            env.set_object_array_element(&array, i as jint, text)?;
        }
        Ok(array.into_raw())
    };
    build().unwrap_or(std::ptr::null_mut())
}

// Hold the process singleton, never an Activity. It posts commands to Media3's looper.
static HOST: OnceLock<(JavaVM, GlobalRef)> = OnceLock::new();
/// Reads a song's thumbnail, or only the full picture chosen for it in the app.
type Artwork = Arc<dyn Fn(usize, bool) -> Option<Vec<u8>> + Send + Sync>;
static ARTWORK: Mutex<Option<Artwork>> = Mutex::new(None);

pub fn session_artwork(provider: Artwork) {
    *ARTWORK.lock().unwrap_or_else(|e| e.into_inner()) = Some(provider);
    host_action("refreshArtwork");
}

// Media3 can continue advancing the playlist after the Activity detaches.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_cmdrchara_girabrani_AudioHost_artwork(
    env: JNIEnv,
    _host: JObject,
    index: jint,
    local: jboolean,
    chosen: jboolean,
) -> jni::sys::jbyteArray {
    if index < 0 || (local != 0) != (girabrani_library::local_count() > 0) {
        return std::ptr::null_mut();
    }
    let provider = ARTWORK.lock().unwrap_or_else(|e| e.into_inner()).clone();
    provider
        .and_then(|read| read(index as usize, chosen != 0))
        .and_then(|bytes| env.byte_array_from_slice(&bytes).ok())
        .map_or(std::ptr::null_mut(), |bytes| bytes.into_raw())
}

/// Shows the player over the lock screen. With `ask`, opens the system page that
/// allows it when that permission is still missing.
pub fn lock_screen(on: bool, ask: bool) -> bool {
    call_host(
        "lockScreen",
        "(ZZ)Z",
        &[JValue::Bool(on.into()), JValue::Bool(ask.into())],
    )
}

pub fn show_output_switcher() -> bool {
    host_action("showOutputSwitcher")
}

pub fn content_ready() -> bool {
    host_action("contentReady")
}

/// Worker thread only. Android waits up to two minutes for YouTube read access.
/// Use the returned bearer token in memory for the current import.
pub fn authorize_youtube() -> Option<String> {
    youtube_access(false).ok()
}

pub(crate) fn youtube_access(manage: bool) -> Result<String, crate::services::AccountError> {
    use crate::services::AccountError::{GoogleConfiguration, Unauthorized};
    with_host(|env, host| {
        let result = env
            .call_method(
                host,
                "authorizeYouTube",
                "(Z)Ldev/cmdrchara/girabrani/YouTubeGrant;",
                &[JValue::Bool(manage.into())],
            )?
            .l()?;
        if result.is_null() {
            return Ok(None);
        }
        let result = env.auto_local(result);
        if env.get_field(&result, "configurationError", "Z")?.z()? {
            return Ok(Some(Err(GoogleConfiguration)));
        }
        let value = env.get_field(&result, "token", "Ljava/lang/String;")?.l()?;
        if value.is_null() {
            return Ok(None);
        }
        let token = env.auto_local(JString::from(value));
        Ok(Some(Ok(env.get_string(&token)?.into())))
    })
    .unwrap_or(Err(Unauthorized))
}

/// Requests a visible player for an app-generated document with one official iframe.
/// A successful dispatch does not guarantee that the provider allows playback.
pub fn open_stream(html: &str, autoplay: bool) -> bool {
    with_host(|env, host| {
        let document = env.auto_local(env.new_string(html)?);
        env.call_method(
            host,
            "openStream",
            "(Ljava/lang/String;Z)Z",
            &[JValue::Object(&document), JValue::Bool(autoplay.into())],
        )?
        .z()
    })
}

pub(super) fn host_action(method: &str) -> bool {
    call_host(method, "()Z", &[])
}

pub(super) fn choose_folder(request: i32, link: bool) -> bool {
    call_host(
        "chooseFolder",
        "(IZ)Z",
        &[JValue::Int(request), JValue::Bool(link.into())],
    )
}

pub(super) fn choose_device(request: i32) -> bool {
    call_host("chooseDevice", "(I)Z", &[JValue::Int(request)])
}

fn call_host(method: &str, signature: &str, args: &[JValue]) -> bool {
    with_host(|env, host| env.call_method(host, method, signature, args)?.z())
}

pub(crate) fn with_host<T: Default>(
    call: impl FnOnce(&mut JNIEnv, &JObject) -> jni::errors::Result<T>,
) -> T {
    let Some((vm, host)) = HOST.get() else {
        return T::default();
    };
    let Ok(mut env) = vm.attach_current_thread() else {
        return T::default();
    };
    match call(&mut env, host.as_obj()) {
        Ok(value) => value,
        Err(_) => {
            let _ = env.exception_clear();
            T::default()
        }
    }
}

pub(super) fn open_document(uri: &str) -> std::io::Result<std::fs::File> {
    use std::io::{Error, ErrorKind};
    use std::os::fd::FromRawFd;
    let (vm, host) = HOST.get().ok_or(ErrorKind::NotConnected)?;
    // Reuse the attachment across the worker's batch. JNI detaches a native
    // thread on exit, and the URI reference below is released after each open.
    let mut env = vm
        .attach_current_thread_permanently()
        .map_err(Error::other)?;
    let text = env
        .new_string(uri)
        .inspect_err(|_| {
            let _ = env.exception_clear();
        })
        .map_err(Error::other)?;
    let uri = env.auto_local(text);
    let fd = env
        .call_method(
            host.as_obj(),
            "openDocument",
            "(Ljava/lang/String;)I",
            &[JValue::Object(&uri)],
        )
        .and_then(|v| v.i())
        .unwrap_or_else(|_| {
            let _ = env.exception_clear();
            -1
        });
    if fd < 0 {
        return Err(ErrorKind::PermissionDenied.into());
    }
    // openDocument transfers the detached descriptor to this File.
    Ok(unsafe { std::fs::File::from_raw_fd(fd) })
}

type Listener = Weak<dyn Fn(usize, Status, u32) + Send + Sync>;
// Media3 may bind before the asynchronous catalog has finished loading.
static LISTENER: Mutex<(Option<Listener>, Option<(usize, Status, u32)>)> = Mutex::new((None, None));

// The names and signatures are the JNI exports for the isolated benchmark APK.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_cmdrchara_girabrani_AudioHost_connect(
    env: JNIEnv,
    host: JObject,
) -> jboolean {
    let Ok(vm) = env.get_java_vm() else { return 0 };
    let Ok(object) = env.new_global_ref(host) else {
        return 0;
    };
    HOST.get_or_init(|| (vm, object));
    1
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_cmdrchara_girabrani_AudioHost_changed(
    _env: JNIEnv,
    _host: JObject,
    index: jint,
    state: jint,
    position_ms: jint,
    local: jboolean,
) {
    if (local != 0) != (girabrani_library::local_count() > 0) {
        return;
    }
    let status = match state {
        0 => Status::Paused,
        1 => Status::Playing,
        3 => Status::Buffering,
        _ => Status::Failed,
    };
    let index = usize::try_from(index)
        .ok()
        .filter(|&i| i < girabrani_library::track_count());
    let mut slot = LISTENER.lock().unwrap_or_else(|e| e.into_inner());
    let index = index.unwrap_or_else(|| slot.1.map_or(0, |last| last.0));
    let position = position_ms.max(0) as u32;
    slot.1 = Some((index, status, position));
    let listener = slot.0.as_ref().and_then(Weak::upgrade);
    drop(slot);
    if let Some(notify) = listener {
        notify(index, status, position);
    }
}

pub struct Output {
    _notify: Notify,
}

impl Output {
    pub fn new(notify: Notify) -> Self {
        let mut slot = LISTENER.lock().unwrap_or_else(|e| e.into_inner());
        slot.0 = Some(Arc::downgrade(&notify));
        if let Some((index, status, position)) = slot.1 {
            notify(index, status, position);
        }
        Self { _notify: notify }
    }

    pub fn request(&self, index: usize, play: bool, seek: Option<u32>) -> bool {
        self.request_in_order(index, play, seek, &[])
    }

    pub fn request_in_order(
        &self,
        index: usize,
        play: bool,
        seek: Option<u32>,
        order: &[usize],
    ) -> bool {
        index < girabrani_library::track_count()
            && self.post(index as jint, play, seek, order, false)
    }

    pub fn restore(&self, index: usize, position: u32, order: &[usize]) {
        self.post(index as jint, false, Some(position), order, true);
    }

    pub fn set_order(&self, order: &[usize]) {
        // An order-only edit preserves the service's current track, position and play state.
        self.post(-1, false, None, order, false);
    }

    pub fn set_repeat(&self, mode: girabrani_core::Repeat) {
        use girabrani_core::Repeat;
        let value = match mode {
            Repeat::Off => 0,
            Repeat::All => 1,
            Repeat::One => 2,
        };
        self.option("repeat", value);
    }

    pub fn set_sleep_timer(&self, duration: std::time::Duration) {
        self.option("sleepTimer", duration.as_secs() as jint);
    }

    pub fn set_pause_after(&self, index: Option<usize>) {
        self.option("pauseAfter", index.map_or(-1, |i| i as jint));
    }

    pub fn set_tempo(&self, percent: u32) {
        self.option("tempo", percent as jint);
    }

    fn option(&self, method: &str, value: jint) {
        let Some((vm, host)) = HOST.get() else { return };
        let Ok(mut env) = vm.attach_current_thread() else {
            return;
        };
        if env
            .call_method(host.as_obj(), method, "(I)V", &[JValue::Int(value)])
            .is_err()
        {
            let _ = env.exception_clear();
            (self._notify)(
                LISTENER
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .1
                    .map_or(0, |last| last.0),
                Status::Failed,
                0,
            );
        }
    }

    fn post(
        &self,
        index: jint,
        play: bool,
        seek: Option<u32>,
        order: &[usize],
        restore: bool,
    ) -> bool {
        let Some((vm, host)) = HOST.get() else {
            return false;
        };
        let Ok(mut env) = vm.attach_current_thread() else {
            return false;
        };
        let ids: Vec<jint> = if order.is_empty() {
            (0..girabrani_library::track_count() as jint).collect()
        } else {
            order.iter().map(|&id| id as jint).collect()
        };
        let sent = env.with_local_frame(1, |env| -> jni::errors::Result<()> {
            let array = env.new_int_array(ids.len() as jint)?;
            env.set_int_array_region(&array, 0, &ids)?;
            env.call_method(
                host.as_obj(),
                "request",
                "(IZI[IZZ)V",
                &[
                    JValue::Int(index),
                    JValue::Bool(play.into()),
                    JValue::Int(seek.map_or(-1, |ms| ms as jint)),
                    JValue::Object(array.as_ref()),
                    JValue::Bool(restore.into()),
                    JValue::Bool((girabrani_library::local_count() > 0).into()),
                ],
            )?;
            Ok(())
        });
        if sent.is_err() {
            let _ = env.exception_clear();
        }
        sent.is_ok()
    }
}

use super::{Notify, Order, Status, dsp};
use std::ffi::{CString, c_char};
use std::sync::{Arc, Mutex, Weak};

struct Listener {
    notify: Notify,
    order: Order,
}
// The standalone Rune app and AVAudioSession have one active transport.
static LISTENER: Mutex<Weak<Listener>> = Mutex::new(Weak::new());

type Filter = extern "C" fn(*mut u8, usize, u32, i32, bool);

unsafe extern "C" {
    fn girabrani_filters(filter: Option<Filter>);
    fn girabrani_sleep_timer(seconds: u32);
    fn girabrani_tempo(percent: u32);
    fn girabrani_request(
        index: i32,
        path: *const c_char,
        play: bool,
        position_ms: i32,
        report: extern "C" fn(i32, i32, u32, bool),
    );
}

pub(super) fn update_filters(enabled: bool) {
    // SAFETY: Swift retains only this static C function or nil for bypass.
    unsafe { girabrani_filters(enabled.then_some(filter_pcm)) }
}

extern "C" fn filter_pcm(bytes: *mut u8, len: usize, rate: u32, index: i32, first: bool) {
    // One synchronous render job per thread. Preserve filter history across blocks.
    thread_local! {
        static FILTER: std::cell::RefCell<Option<dsp::Processor>> = const { std::cell::RefCell::new(None) };
    }
    FILTER.with_borrow_mut(|slot| {
        if first {
            let effects = *dsp::MOBILE.lock().unwrap_or_else(|e| e.into_inner());
            *slot = Some(dsp::Processor::new(effects, rate, index as usize));
        }
        if let Some(processor) = slot {
            // SAFETY: AlbumPlayer exclusively owns this interleaved stereo PCM16 buffer.
            processor.pcm16(unsafe { std::slice::from_raw_parts_mut(bytes, len) });
        }
    });
}

extern "C" fn changed(index: i32, event: i32, position: u32, local: bool) {
    let index = index as usize;
    if index >= girabrani_library::track_count()
        || local != girabrani_library::local_track(index).is_some()
    {
        return;
    }
    let listener = LISTENER.lock().unwrap_or_else(|e| e.into_inner()).upgrade();
    if let Some(listener) = listener {
        let notify = &listener.notify;
        match event {
            0 => notify(index, Status::Paused, position),
            1 => notify(index, Status::Playing, position),
            4 => notify(index, Status::Buffering, position),
            3 => {
                let (next, play) = listener.order.after(index);
                request(next, play, Some(0));
            }
            _ => notify(index, Status::Failed, position),
        }
    }
}

fn request(index: usize, play: bool, seek: Option<u32>) {
    let path = girabrani_library::local_track(index).map(|track| {
        CString::new(track.path.as_os_str().as_encoded_bytes()).expect("valid file path")
    });
    // SAFETY: Swift copies the path before dispatch and retains only a static callback.
    unsafe {
        girabrani_request(
            index as i32,
            path.as_ref().map_or(std::ptr::null(), |p| p.as_ptr()),
            play,
            seek.map_or(-1, |ms| ms as i32),
            changed,
        )
    }
}

pub struct Output {
    listener: Arc<Listener>,
}

impl Output {
    pub fn new(notify: Notify) -> Self {
        let listener = Arc::new(Listener {
            notify,
            order: Order::default(),
        });
        *LISTENER.lock().unwrap_or_else(|e| e.into_inner()) = Arc::downgrade(&listener);
        Self { listener }
    }

    pub fn set_order(&self, ids: &[usize]) {
        self.listener.order.replace(ids);
    }

    pub fn set_repeat(&self, mode: girabrani_core::Repeat) {
        self.listener.order.set_repeat(mode);
    }

    pub fn set_tempo(&self, percent: u32) {
        // The Swift bridge serializes AVAudioPlayer updates on the main queue.
        unsafe { girabrani_tempo(percent) }
    }

    pub fn set_pause_after(&self, index: Option<usize>) {
        *self
            .listener
            .order
            .pause_after
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = index;
    }

    pub fn set_sleep_timer(&self, duration: std::time::Duration) {
        // SAFETY: The Swift entry point accepts a scalar UInt32, zero cancels.
        unsafe { girabrani_sleep_timer(duration.as_secs() as u32) }
    }

    pub fn request(&self, index: usize, play: bool, seek: Option<u32>) -> bool {
        if index >= girabrani_library::track_count() {
            return false;
        }
        request(index, play, seek);
        true
    }
}

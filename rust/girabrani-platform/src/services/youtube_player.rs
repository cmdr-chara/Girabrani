//! Rune owns the native host. Only a validated YouTube ID goes into its document.
use rune::NativeView;
use rune::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::ffi::c_void;

unsafe extern "C" {
    fn girabrani_youtube_install(host: *mut c_void, html: *const u8, length: usize);
    fn girabrani_youtube_read(
        host: *mut c_void,
        elapsed: *mut f64,
        duration: *mut f64,
        tab: *mut i32,
    ) -> i32;
    fn girabrani_youtube_play(host: *mut c_void, play: bool);
    fn girabrani_youtube_seek(host: *mut c_void, seconds: f64);
    fn girabrani_youtube_remove(host: *mut c_void);
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Progress {
    pub elapsed: u32,
    pub duration: u32,
    pub playing: bool,
    pub failed: bool,
    pub tab_backward: Option<bool>,
}

pub struct Player(NativeView);

fn host(view: &NativeView) -> Option<*mut c_void> {
    match view.window_handle().ok()?.as_raw() {
        RawWindowHandle::AppKit(window) => Some(window.ns_view.as_ptr()),
        RawWindowHandle::UiKit(window) => Some(window.ui_view.as_ptr()),
        _ => None,
    }
}

impl Player {
    pub fn new(id: &str) -> Option<Self> {
        super::Stream::video(id)?;
        let html = include_str!("youtube_player.html").replace("VIDEO_ID", id);
        let view = NativeView::new();
        let parent = host(&view)?;
        // SAFETY: NativeView exposes its container only on the main thread.
        // Swift copies the document and adds its own child to this live container.
        unsafe { girabrani_youtube_install(parent, html.as_ptr(), html.len()) };
        Some(Self(view))
    }

    pub fn view(&self) -> &NativeView {
        &self.0
    }

    pub fn progress(&self) -> Option<Progress> {
        let (mut elapsed, mut duration) = (0., 0.);
        let mut tab = 0;
        // SAFETY: The host and writable outputs live throughout this call.
        let state = unsafe {
            girabrani_youtube_read(host(&self.0)?, &mut elapsed, &mut duration, &mut tab)
        };
        Some(Progress {
            elapsed: (elapsed * 1000.) as u32,
            duration: (duration * 1000.) as u32,
            playing: matches!(state, 1 | 3),
            failed: state == -2,
            tab_backward: (tab != 0).then_some(tab < 0),
        })
    }

    pub fn play(&self, play: bool) {
        if let Some(parent) = host(&self.0) {
            // SAFETY: Swift borrows the host only for this call.
            unsafe { girabrani_youtube_play(parent, play) };
        }
    }

    pub fn seek(&self, ms: u32) {
        if let Some(parent) = host(&self.0) {
            // SAFETY: Swift borrows the host only for this call.
            unsafe { girabrani_youtube_seek(parent, f64::from(ms) / 1000.) };
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        if let Some(parent) = host(&self.0) {
            // SAFETY: Stop playback before Rune releases its last frame's host.
            unsafe { girabrani_youtube_remove(parent) };
        }
    }
}

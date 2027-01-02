//! Platform playback and document access.
use std::sync::Arc;

pub mod services;
#[cfg(any(
    target_os = "macos",
    target_os = "windows",
    all(target_os = "linux", not(target_env = "ohos"))
))]
pub mod setup;
pub mod updates;

#[cfg(any(target_os = "macos", target_os = "ios"))]
pub mod glass;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Paused,
    Buffering,
    Playing,
    Failed,
}

impl Status {
    pub fn active(self) -> bool {
        matches!(self, Self::Playing | Self::Buffering)
    }
}

pub type Notify = Arc<dyn Fn(usize, Status, u32) + Send + Sync>;

/// Use the native album order when there is no active selection.
pub fn queue_step(order: &[usize], index: usize, step: girabrani_core::Step) -> usize {
    queue_target(order, index, step, girabrani_core::Repeat::All).unwrap_or(index)
}

pub fn queue_target(
    order: &[usize],
    index: usize,
    step: girabrani_core::Step,
    repeat: girabrani_core::Repeat,
) -> Option<usize> {
    queue_targets::<1>(order, index, step, repeat)[0]
}

/// Walk consecutive playback positions with just one search for the cursor.
pub fn queue_targets<const N: usize>(
    order: &[usize],
    index: usize,
    step: girabrani_core::Step,
    repeat: girabrani_core::Repeat,
) -> [Option<usize>; N] {
    let current = order.iter().position(|&id| id == index);
    queue_targets_from(order, index, current, step, repeat)
}

/// Walk from a known position in the same order. When the playing song is
/// absent, use its index in the native album, just like `queue_targets`.
pub fn queue_targets_from<const N: usize>(
    order: &[usize],
    index: usize,
    current: Option<usize>,
    step: girabrani_core::Step,
    repeat: girabrani_core::Repeat,
) -> [Option<usize>; N] {
    use girabrani_core::{Slot, navigate_queue};
    let (len, at) = match current {
        Some(at) => (order.len(), at),
        None => (girabrani_library::track_count(), index),
    };
    let mut cursor = Some(at);
    std::array::from_fn(|_| {
        let position = cursor?;
        cursor = navigate_queue(len, Some(position), repeat, step, |_| Slot {
            available: true,
            temporary: false,
        });
        cursor.map(|next| if current.is_some() { order[next] } else { next })
    })
}

pub fn album_step(index: usize, step: girabrani_core::Step) -> usize {
    queue_step(&[], index, step)
}

// Only the transport worker and completion callbacks read this snapshot.
// The audio rendering callback never locks or allocates.
#[cfg(not(target_os = "android"))]
#[derive(Default)]
struct Order {
    pause_after: std::sync::Mutex<Option<usize>>,
    tracks: std::sync::Mutex<Vec<usize>>,
    repeat: std::sync::Mutex<girabrani_core::Repeat>,
}

#[cfg(not(target_os = "android"))]
impl Order {
    fn replace(&self, ids: &[usize]) {
        let mut order = self.tracks.lock().unwrap_or_else(|e| e.into_inner());
        order.clear();
        order.extend(
            ids.iter()
                .copied()
                .filter(|&i| i < girabrani_library::track_count()),
        );
    }

    fn set_repeat(&self, mode: girabrani_core::Repeat) {
        *self.repeat.lock().unwrap_or_else(|e| e.into_inner()) = mode;
    }

    #[cfg(not(target_os = "ios"))]
    fn upcoming(&self, index: usize) -> Option<usize> {
        if *self.pause_after.lock().unwrap_or_else(|e| e.into_inner()) == Some(index) {
            return None;
        }
        let order = self.tracks.lock().unwrap_or_else(|e| e.into_inner());
        let mode = *self.repeat.lock().unwrap_or_else(|e| e.into_inner());
        queue_target(&order, index, girabrani_core::Step::Ended, mode)
    }

    fn after(&self, index: usize) -> (usize, bool) {
        let order = self.tracks.lock().unwrap_or_else(|e| e.into_inner());
        let mode = *self.repeat.lock().unwrap_or_else(|e| e.into_inner());
        let next = queue_target(&order, index, girabrani_core::Step::Ended, mode);
        let stop = self
            .pause_after
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take_if(|id| *id == index)
            .is_some();
        (next.unwrap_or(index), next.is_some() && !stop)
    }
}

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
pub use android::{
    Output, authorize_youtube, content_ready, lock_screen, session_artwork, show_output_switcher,
};

#[cfg(any(target_os = "android", target_os = "ios", target_env = "ohos"))]
pub mod folder;

#[cfg(target_os = "ios")]
mod ios;
#[cfg(target_os = "ios")]
pub use ios::Output;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod desktop;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub use desktop::{DeviceInfo, Output, output_devices, output_info};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub mod music;

#[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
pub mod now_playing;

mod artwork;
mod dictionary;
mod dsp;
#[cfg(target_env = "ohos")]
mod ohaudio;
mod online_lyrics;
mod word_models;
pub use dictionary::download_dictionary;
mod profiles;
pub use artwork::{artwork_image, artwork_search};
pub use dsp::{Effects, replay_factor};
pub use online_lyrics::{LyricsAnswer, LyricsQuery, online_lyrics};
pub use profiles::{BANDS, autoeq};
pub use word_models::{download_word_models, has_word_models};

#[cfg(not(target_os = "android"))]
impl Output {
    pub fn request_in_order(
        &self,
        index: usize,
        play: bool,
        seek: Option<u32>,
        order: &[usize],
    ) -> bool {
        if index >= girabrani_library::track_count() {
            return false;
        }
        // Publish the queue before the worker can observe the new track ending.
        self.set_order(order);
        self.request(index, play, seek)
    }
}

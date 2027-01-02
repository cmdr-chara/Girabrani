#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
pub use android::Player;
#[cfg(target_vendor = "apple")]
mod apple;
#[cfg(target_vendor = "apple")]
pub use apple::Player;
#[cfg(any(windows, target_os = "linux"))]
mod desktop;
#[cfg(any(windows, target_os = "linux"))]
pub use desktop::Player;
#[cfg(target_os = "linux")]
pub use desktop::run_webkit;

fn document(id: &str) -> Option<String> {
    super::Stream::video(id)?;
    Some(include_str!("youtube_player.html").replace("VIDEO_ID", id))
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Progress {
    pub elapsed: u32,
    pub duration: u32,
    pub playing: bool,
    pub failed: bool,
    pub tab_backward: Option<bool>,
}

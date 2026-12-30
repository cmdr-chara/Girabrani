//! Media keys and the system's own player: Now Playing, SMTC and MPRIS.
#[cfg(target_os = "linux")]
use async_channel::{Sender, unbounded as channel};
use girabrani_core::Step;
#[cfg(not(target_os = "linux"))]
use std::sync::mpsc::{self, Sender, channel};
use std::time::{Duration, Instant};

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "linux")]
#[path = "now_playing/mpris.rs"]
mod transport;
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
mod transport;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Play,
    Pause,
    Toggle,
    Skip(Step),
    SeekBy(i64),
    SeekTo(u32),
    #[cfg(target_os = "linux")]
    Speed(u32),
}

pub struct Song {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub duration_ms: u32,
    /// Encodes the cover as PNG, away from the caller's thread.
    pub cover: Box<dyn FnOnce() -> Option<Vec<u8>> + Send>,
}

#[derive(Clone, Copy)]
pub struct Playback {
    pub active: bool,
    pub position_ms: u32,
    /// Percentage of the normal speed.
    pub speed: u32,
}

enum Message {
    Song(Song),
    Playback(Playback, Instant),
}

pub struct NowPlaying(Sender<Message>);

impl NowPlaying {
    /// `press` runs on a system thread.
    pub fn new(press: impl Fn(Press) + Send + 'static) -> Self {
        let (sender, messages) = channel();
        std::thread::spawn(move || {
            #[cfg(target_os = "macos")]
            macos::run(press, &messages);
            #[cfg(not(target_os = "macos"))]
            if let Err(error) = transport::run(press, &messages) {
                eprintln!("Girabrani: system media controls are unavailable: {error}");
            }
        });
        Self(sender)
    }

    fn send(&self, message: Message) {
        #[cfg(target_os = "linux")]
        let _ = self.0.try_send(message);
        #[cfg(not(target_os = "linux"))]
        let _ = self.0.send(message);
    }

    pub fn show(&self, song: Song) {
        self.send(Message::Song(song));
    }

    pub fn update(&self, playback: Playback) {
        self.send(Message::Playback(playback, Instant::now()));
    }
}

// Keep the current thumbnail alive for clients that read the URL asynchronously.
#[cfg(not(target_os = "macos"))]
fn artwork(png: &[u8]) -> Option<(tempfile::NamedTempFile, String)> {
    use std::io::Write;
    let mut file = tempfile::Builder::new().suffix(".png").tempfile().ok()?;
    file.write_all(png).ok()?;
    // Souvlaki strips this prefix and passes the native path to StorageFile.
    #[cfg(windows)]
    let url = format!("file://{}", file.path().to_str()?);
    #[cfg(not(windows))]
    let url = url::Url::from_file_path(file.path()).ok()?.to_string();
    Some((file, url))
}

impl Playback {
    #[cfg(target_os = "linux")]
    pub(crate) fn drifted(self, elapsed: Duration, consumed_ms: u32) -> bool {
        self.position(elapsed)
            .as_millis()
            .abs_diff(consumed_ms.into())
            > 250
    }

    fn position(self, elapsed: Duration) -> Duration {
        let start = Duration::from_millis(self.position_ms.into());
        if self.active {
            start + elapsed * self.speed / 100
        } else {
            start
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn position_follows_the_playback_speed() {
        let mut playback = Playback {
            active: true,
            position_ms: 1000,
            speed: 150,
        };
        let elapsed = Duration::from_secs(10);
        assert_eq!(playback.position(elapsed), Duration::from_secs(16));
        #[cfg(target_os = "linux")]
        {
            assert!(!playback.drifted(elapsed, 15_950));
            assert!(playback.drifted(elapsed, 13_736));
        }
        playback.active = false;
        assert_eq!(playback.position(elapsed), Duration::from_secs(1));
    }
}

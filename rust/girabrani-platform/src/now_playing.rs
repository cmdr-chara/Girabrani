//! Media keys and the system's own player: Now Playing, SMTC and MPRIS.
use girabrani_core::Step;
use std::{
    sync::mpsc::{self, Sender},
    time::{Duration, Instant},
};

#[cfg(target_os = "macos")]
mod macos;
#[cfg(not(target_os = "macos"))]
mod transport;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Play,
    Pause,
    Toggle,
    Skip(Step),
    SeekBy(i64),
    SeekTo(u32),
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
        let (sender, messages) = mpsc::channel();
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

    pub fn show(&self, song: Song) {
        let _ = self.0.send(Message::Song(song));
    }

    pub fn update(&self, playback: Playback) {
        let _ = self.0.send(Message::Playback(playback, Instant::now()));
    }
}

impl Playback {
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
        playback.active = false;
        assert_eq!(playback.position(elapsed), Duration::from_secs(1));
    }
}

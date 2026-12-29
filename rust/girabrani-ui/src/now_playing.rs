//! Media keys and the player the system shows outside the window.
use crate::{State, art};
use girabrani_platform::{
    Status,
    now_playing::{NowPlaying, Playback, Press, Song},
};

#[derive(PartialEq)]
struct Shown {
    index: usize,
    cover: usize,
    title: String,
    artist: String,
    album: Option<String>,
    duration_ms: u32,
}

#[derive(Default)]
pub(super) struct Link {
    system: Option<NowPlaying>,
    shown: Option<Shown>,
}

impl State {
    /// Waits for the first song, so opening the app never takes the keys from another player.
    pub(super) fn publish_playback(&mut self) {
        // A seek or a skip passes through Buffering without actually pausing.
        if self.status == Status::Buffering || self.selected >= self.catalog.tracks().len() {
            return;
        }
        if self.now_playing.system.is_none() {
            let Some(handle) = &self.handle else { return };
            if self.status != Status::Playing || cfg!(feature = "capture") {
                return;
            }
            let handle = handle.clone();
            self.now_playing.system = Some(NowPlaying::new(move |press| {
                handle.update(move |s, _| s.pressed(press));
            }));
        }
        let index = self.selected;
        let shown = Shown {
            index,
            cover: self.cover_id(index),
            title: self.catalog.tracks()[index].title.clone(),
            artist: self.playback_credit(index).to_string(),
            album: girabrani_library::local_track(index).and_then(|track| track.album.clone()),
            duration_ms: girabrani_library::duration_ms(index),
        };
        let playback = Playback {
            active: self.status == Status::Playing,
            position_ms: self.player.elapsed(),
            speed: (100 + i32::from(self.settings.tempo_delta)) as u32,
        };
        let link = &mut self.now_playing;
        let Some(system) = &link.system else { return };
        if link.shown.as_ref() != Some(&shown) {
            let sleeve = art::sleeve(shown.cover);
            system.show(Song {
                title: shown.title.clone(),
                artist: shown.artist.clone(),
                album: shown.album.clone(),
                duration_ms: shown.duration_ms,
                cover: Box::new(move || {
                    sleeve.with_rgba(|w, h, rgba| rune::image::encode_png_rgba8(w, h, rgba).ok())?
                }),
            });
            link.shown = Some(shown);
        }
        system.update(playback);
    }

    fn pressed(&mut self, press: Press) {
        if !self.youtube_active() && self.catalog.tracks().is_empty() {
            return;
        }
        let active = self.transport_playing();
        match press {
            Press::Play if active => {}
            Press::Pause if !active => {}
            Press::Play | Press::Pause | Press::Toggle => self.transport_press(None),
            Press::Skip(step) => self.transport_press(Some(step)),
            Press::SeekTo(ms) => self.seek(ms),
            #[cfg(target_os = "linux")]
            Press::Speed(percent) => {
                let delta = (percent.clamp(50, 200) as i16 - 100) as i8;
                if self.settings.tempo_delta != delta {
                    self.settings.tempo_delta = delta;
                    self.save_settings();
                }
            }
            Press::SeekBy(ms) => {
                let target = i64::from(self.transport_elapsed()).saturating_add(ms);
                self.seek(target.clamp(0, u32::MAX.into()) as u32);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use girabrani_core::Step;

    #[test]
    fn system_presses_drive_the_player() {
        let mut s = State {
            catalog: girabrani_library::Catalog::album(),
            output: Some(crate::Output::new(std::sync::Arc::new(|_, _, _| {}))),
            ..State::default()
        };
        s.pressed(Press::Pause);
        assert!(!s.status.active());
        s.pressed(Press::Play);
        assert!(s.status.active());
        s.pressed(Press::Play);
        assert!(s.status.active());
        s.pressed(Press::Skip(Step::Next));
        assert_eq!(s.selected, 1);
        s.pressed(Press::SeekTo(20_000));
        s.pressed(Press::Toggle);
        assert!(!s.status.active());
        let before = s.player.elapsed();
        #[cfg(target_os = "linux")]
        {
            s.pressed(Press::Speed(150));
            assert_eq!(s.settings.tempo_delta, 50);
            assert_eq!(s.status, Status::Paused);
            assert_eq!(s.player.elapsed(), before);
        }
        s.pressed(Press::SeekBy(-10_000));
        assert_eq!(s.player.elapsed(), before - 10_000);
        s.pressed(Press::Skip(Step::Previous));
        assert_eq!(s.selected, 1);
        assert_eq!(s.player.elapsed(), 0);
        s.pressed(Press::Skip(Step::Previous));
        assert_eq!(s.selected, 0);
        assert_eq!(s.status, Status::Paused);
        s.pressed(Press::SeekBy(i64::MIN));
        assert_eq!(s.player.elapsed(), 0);
    }
}

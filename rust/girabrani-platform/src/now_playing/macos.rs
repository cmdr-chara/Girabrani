use super::*;
use std::ffi::{CString, c_char};
use std::sync::Mutex;

unsafe extern "C" {
    fn girabrani_media_commands(press: Option<extern "C" fn(i32, u32)>);
    fn girabrani_media_song(
        title: *const c_char,
        artist: *const c_char,
        album: *const c_char,
        duration_ms: u32,
        png: *const u8,
        count: usize,
    );
    fn girabrani_media_progress(seconds: f64, rate: f64);
}

// MPRemoteCommandCenter is process-wide. Each playback window has its own process.
type Handler = Box<dyn Fn(Press) + Send>;
static HANDLER: Mutex<Option<Handler>> = Mutex::new(None);

fn button(code: i32, position: u32) -> Option<Press> {
    Some(match code {
        0 => Press::Play,
        1 => Press::Pause,
        2 => Press::Toggle,
        3 => Press::Skip(Step::Next),
        4 => Press::Skip(Step::Previous),
        5 => Press::SeekTo(position),
        _ => return None,
    })
}

extern "C" fn pressed(code: i32, position: u32) {
    if let Some(event) = button(code, position)
        && let Some(handler) = HANDLER.lock().unwrap_or_else(|e| e.into_inner()).as_ref()
    {
        handler(event);
    }
}

pub(super) fn run(press: impl Fn(Press) + Send + 'static, messages: &mpsc::Receiver<Message>) {
    *HANDLER.lock().unwrap_or_else(|e| e.into_inner()) = Some(Box::new(press));
    // SAFETY: the callback has static lifetime and never borrows the player.
    unsafe { girabrani_media_commands(Some(pressed)) };
    for message in messages {
        match message {
            Message::Song(song) => {
                let string =
                    |value: String| CString::new(value.replace('\0', "")).unwrap_or_default();
                let title = string(song.title);
                let artist = string(song.artist);
                let album = string(song.album.unwrap_or_default());
                let png = (song.cover)().unwrap_or_default();
                // SAFETY: Swift copies the strings and PNG bytes before returning.
                unsafe {
                    girabrani_media_song(
                        title.as_ptr(),
                        artist.as_ptr(),
                        album.as_ptr(),
                        song.duration_ms,
                        png.as_ptr(),
                        png.len(),
                    );
                }
            }
            Message::Playback(p, at) => {
                let rate = if p.active {
                    f64::from(p.speed) / 100.
                } else {
                    0.
                };
                // SAFETY: only scalars cross the bridge.
                unsafe { girabrani_media_progress(p.position(at.elapsed()).as_secs_f64(), rate) };
            }
        }
    }
    HANDLER.lock().unwrap_or_else(|e| e.into_inner()).take();
    // SAFETY: nil unregisters the callback.
    unsafe { girabrani_media_commands(None) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_player_commands_use_milliseconds() {
        assert_eq!(button(3, 0), Some(Press::Skip(Step::Next)));
        assert_eq!(button(4, 0), Some(Press::Skip(Step::Previous)));
        assert_eq!(button(5, 1234), Some(Press::SeekTo(1234)));
        assert_eq!(button(-1, 0), None);
    }
}

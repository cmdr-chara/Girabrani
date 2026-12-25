use super::*;
use souvlaki::{
    MediaControlEvent as Event, MediaControls, MediaMetadata, MediaPlayback, MediaPosition,
    PlatformConfig, SeekDirection,
};
use std::sync::mpsc::RecvTimeoutError;

const JUMP_MS: i64 = 10_000;

pub(super) fn run(
    press: impl Fn(Press) + Send + 'static,
    messages: &mpsc::Receiver<Message>,
) -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(windows)]
    let _apartment = Apartment::new()?;
    #[cfg(windows)]
    let hwnd = Some(window().ok_or("no window")?);
    #[cfg(not(windows))]
    let hwnd = None;
    // Each window is its own process, and two players cannot share a bus name.
    let dbus_name = format!("girabrani.instance{}", std::process::id());
    let mut controls = MediaControls::new(PlatformConfig {
        display_name: "Girabrani",
        dbus_name: &dbus_name,
        hwnd,
    })?;
    controls.attach(move |event| {
        if let Some(event) = translate(event) {
            press(event);
        }
    })?;

    let mut _current_cover = None;
    let mut playback: Option<(Playback, Instant)> = None;
    loop {
        let message = if playback.is_some_and(|(p, _)| p.active) {
            messages.recv_timeout(Duration::from_secs(1))
        } else {
            messages.recv().map_err(RecvTimeoutError::from)
        };
        match message {
            Ok(Message::Song(song)) => {
                let next = (song.cover)().and_then(|png| artwork(&png));
                let metadata = MediaMetadata {
                    title: Some(&song.title),
                    artist: Some(&song.artist),
                    // Windows keeps the previous album unless it is replaced.
                    album: Some(song.album.as_deref().unwrap_or_default()),
                    duration: Some(Duration::from_millis(song.duration_ms.into())),
                    ..MediaMetadata::default()
                };
                if let Some((_, url)) = &next
                    && controls
                        .set_metadata(MediaMetadata {
                            cover_url: Some(url),
                            ..metadata.clone()
                        })
                        .is_ok()
                {
                    _current_cover = next;
                    continue;
                }
                // A failed thumbnail must not take the transport buttons down with it.
                controls.set_metadata(metadata)?;
                _current_cover = None;
            }
            Ok(Message::Playback(next, at)) => {
                playback = Some((next, at));
                controls.set_playback(state(next, at))?;
            }
            Err(RecvTimeoutError::Timeout) => {
                let (p, at) = playback.expect("only a known state ticks");
                controls.set_playback(state(p, at))?;
            }
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        }
    }
}

// Keep the current thumbnail alive for clients that read the URL asynchronously.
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

fn state(playback: Playback, at: Instant) -> MediaPlayback {
    let position = playback.position(at.elapsed());
    if playback.active {
        MediaPlayback::Playing {
            progress: Some(MediaPosition(position)),
        }
    } else {
        MediaPlayback::Paused {
            progress: Some(MediaPosition(position)),
        }
    }
}

fn translate(event: Event) -> Option<Press> {
    let signed = |direction, ms: i64| match direction {
        SeekDirection::Forward => ms,
        SeekDirection::Backward => -ms,
    };
    Some(match event {
        Event::Play => Press::Play,
        Event::Pause | Event::Stop => Press::Pause,
        Event::Toggle => Press::Toggle,
        Event::Next => Press::Skip(Step::Next),
        Event::Previous => Press::Skip(Step::Previous),
        Event::Seek(direction) => Press::SeekBy(signed(direction, JUMP_MS)),
        Event::SeekBy(direction, by) => {
            Press::SeekBy(signed(direction, by.as_millis().try_into().ok()?))
        }
        Event::SetPosition(MediaPosition(at)) => Press::SeekTo(at.as_millis().try_into().ok()?),
        _ => return None,
    })
}

#[cfg(windows)]
struct Apartment;

#[cfg(windows)]
impl Apartment {
    fn new() -> windows::core::Result<Self> {
        use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
        // SAFETY: this dedicated worker owns the apartment until the controls drop.
        unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
        Ok(Self)
    }
}

#[cfg(windows)]
impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: matches the successful RoInitialize on this thread.
        unsafe { windows::Win32::System::WinRT::RoUninitialize() };
    }
}

/// This process's main window, which Windows ties the media controls to.
#[cfg(windows)]
fn window() -> Option<*mut std::ffi::c_void> {
    use windows_sys::Win32::{
        Foundation::{HWND, LPARAM},
        UI::WindowsAndMessaging::{
            EnumWindows, GW_OWNER, GetWindow, GetWindowThreadProcessId, IsWindowVisible,
        },
    };
    unsafe extern "system" fn visit(hwnd: HWND, found: LPARAM) -> i32 {
        // SAFETY: `found` points to `window`'s local for the whole enumeration.
        unsafe {
            let mut process = 0;
            GetWindowThreadProcessId(hwnd, &mut process);
            let main = process == std::process::id()
                && IsWindowVisible(hwnd) != 0
                && GetWindow(hwnd, GW_OWNER).is_null();
            if main {
                *(found as *mut HWND) = hwnd;
            }
            i32::from(!main)
        }
    }
    let mut found: HWND = std::ptr::null_mut();
    // SAFETY: `visit` only runs during this call, while `found` is alive.
    unsafe { EnumWindows(Some(visit), (&raw mut found) as LPARAM) };
    (!found.is_null()).then_some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_buttons_become_player_commands() {
        assert_eq!(translate(Event::Stop), Some(Press::Pause));
        assert_eq!(
            translate(Event::Seek(SeekDirection::Backward)),
            Some(Press::SeekBy(-JUMP_MS))
        );
        assert_eq!(
            translate(Event::SetPosition(MediaPosition(Duration::from_secs(3)))),
            Some(Press::SeekTo(3000))
        );
        assert_eq!(translate(Event::Quit), None);
    }
}

//! Native Apple Music authorization. Tokens live only in memory.

#[cfg(any(target_os = "macos", target_os = "ios"))]
use std::ffi::{CStr, c_char, c_void};

#[cfg(any(target_os = "macos", target_os = "ios"))]
unsafe extern "C" {
    fn girabrani_apple_music_available() -> bool;
    fn girabrani_apple_music_authorize(
        context: *mut c_void,
        receive: unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char),
    );
}

/// Check platform support and the host's privacy declaration without prompting.
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub fn available() -> bool {
    unsafe { girabrani_apple_music_available() }
}

#[cfg(not(any(target_os = "macos", target_os = "ios")))]
pub fn available() -> bool {
    false
}

/// Request (developer token, music user token) on a worker thread.
/// Returns None on the main thread, denial, timeout or provider failure.
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub fn authorize() -> Option<(String, String)> {
    type Reply = Option<(String, String)>;

    unsafe extern "C" fn receive(
        context: *mut c_void,
        developer: *const c_char,
        user: *const c_char,
    ) {
        // Swift borrows both UTF-8 C strings for this callback only.
        unsafe {
            let developer = CStr::from_ptr(developer).to_str();
            let user = CStr::from_ptr(user).to_str();
            if let (Ok(developer), Ok(user)) = (developer, user) {
                *context.cast::<Reply>() = Some((developer.to_owned(), user.to_owned()));
            }
        }
    }

    let mut reply: Reply = None;
    // Swift calls receive synchronously at most once, never after timeout or return.
    unsafe { girabrani_apple_music_authorize((&raw mut reply).cast(), receive) }
    reply
}

#[cfg(not(any(target_os = "macos", target_os = "ios")))]
pub fn authorize() -> Option<(String, String)> {
    None
}

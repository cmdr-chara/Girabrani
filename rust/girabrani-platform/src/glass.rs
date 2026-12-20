//! Native Apple controls hosted in Rune's player.
use rune::NativeView;
use rune::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::ffi::c_void;

unsafe extern "C" {
    fn girabrani_install_seek_glass(host: *mut c_void) -> bool;
    #[cfg(target_os = "ios")]
    fn girabrani_install_route_picker(host: *mut c_void);
}

#[cfg(target_os = "ios")]
pub fn route_picker() -> Option<NativeView> {
    let view = NativeView::new();
    let RawWindowHandle::UiKit(window) = view.window_handle().ok()?.as_raw() else {
        return None;
    };
    // SAFETY: The UIKit host lives for the duration of this synchronous main-thread call.
    unsafe { girabrani_install_route_picker(window.ui_view.as_ptr()) };
    Some(view)
}

pub fn seek_thumb() -> Option<NativeView> {
    let view = NativeView::new();
    let host = match view.window_handle().ok()?.as_raw() {
        RawWindowHandle::AppKit(window) => window.ns_view,
        RawWindowHandle::UiKit(window) => window.ui_view,
        _ => return None,
    };
    // SAFETY: Rune only backs Apple containers on the main thread. Swift
    // borrows this live container synchronously and adds one owned subview.
    unsafe { girabrani_install_seek_glass(host.as_ptr()) }.then_some(view)
}

//! Optional GTK 3 / WebKitGTK ABI, loaded only in the video helper.
//! The helper owns exactly one window and runs on its process's main thread.
use libloading::Library;
use std::ffi::{CStr, CString, c_char, c_int, c_ulong, c_void};
use std::ptr::null_mut;

type Object = *mut c_void;
type Text = *const c_char;
type Watch = extern "C" fn(c_int, c_int, Object) -> c_int;

// GTK and WebKit register process-wide callbacks. Keep the module resident
// until the helper exits, including during GObject's exit handlers.
macro_rules! api {
    ($($name:ident ($($arg:ty),*) $(-> $ret:ty)?;)+) => {
        #[allow(non_snake_case)]
        struct Api {
            $($name: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)+
        }
        impl Api {
            fn load() -> Option<Self> {
                // SAFETY: fixed system sonames and their GTK3 / WebKit2 C
                // signatures. Fail before making any calls if a symbol is absent.
                unsafe {
                    let library = Library::new("libwebkit2gtk-4.1.so.0")
                        .or_else(|_| Library::new("libwebkit2gtk-4.0.so.37")).ok()?;
                    let library = std::mem::ManuallyDrop::new(library);
                    Some(Self { $($name: *library.get(stringify!($name).as_bytes()).ok()?,)+ })
                }
            }
        }
    };
}

api! {
    gtk_init_check(*mut c_int, *mut *mut *mut c_char) -> c_int;
    gtk_window_new(c_int) -> Object;
    gtk_plug_new(c_ulong) -> Object;
    gtk_plug_get_id(Object) -> c_ulong;
    gdk_x11_get_default_xdisplay() -> Object;
    XMapWindow(Object, c_ulong) -> c_int;
    gtk_window_set_title(Object, Text);
    gtk_window_resize(Object, c_int, c_int);
    gtk_window_present(Object);
    gtk_container_add(Object, Object);
    gtk_widget_show_all(Object);
    gtk_widget_get_visible(Object) -> c_int;
    gtk_widget_get_window(Object) -> Object;
    gdk_window_resize(Object, c_int, c_int);
    g_object_ref_sink(Object) -> Object;
    g_object_unref(Object);
    g_unix_fd_add(c_int, c_int, Watch, Object) -> u32;
    g_main_context_iteration(Object, c_int) -> c_int;
    webkit_web_context_new_ephemeral() -> Object;
    webkit_web_view_new_with_context(Object) -> Object;
    webkit_web_view_get_settings(Object) -> Object;
    webkit_settings_set_media_playback_requires_user_gesture(Object, c_int);
    webkit_web_view_load_html(Object, Text, Text);
    webkit_web_view_get_title(Object) -> Text;
    webkit_web_view_run_javascript(Object, Text, Object, Object, Object);
}

pub(super) struct Window {
    api: Api,
    window: Object,
    web: Object,
}

impl Window {
    pub fn new(xid: u32, [w, h]: [i32; 2], html: &str) -> Option<Self> {
        let api = Api::load()?;
        let html = CString::new(html).ok()?;
        // stdin is our private UnixStream. Wake the main loop when a command
        // arrives, including EOF if the application exited unexpectedly.
        extern "C" fn wake(_: c_int, _: c_int, _: Object) -> c_int {
            1
        }
        // SAFETY: all calls are synchronous on this process's GTK thread.
        // The extra reference keeps the toplevel valid after a user close.
        // The widget tree keeps the web view alive until that close.
        unsafe {
            if (api.gtk_init_check)(null_mut(), null_mut()) == 0 {
                return None;
            }
            let window = if xid == 0 {
                (api.gtk_window_new)(0)
            } else {
                (api.gtk_plug_new)(xid.into())
            };
            let context = (api.webkit_web_context_new_ephemeral)();
            if window.is_null() || context.is_null() {
                return None;
            }
            (api.g_object_ref_sink)(window);
            let web = (api.webkit_web_view_new_with_context)(context);
            (api.g_object_unref)(context);
            if web.is_null() {
                return None;
            }
            let settings = (api.webkit_web_view_get_settings)(web);
            (api.webkit_settings_set_media_playback_requires_user_gesture)(settings, 0);
            (api.gtk_window_set_title)(window, c"Girabrani · YouTube Music".as_ptr());
            (api.gtk_container_add)(window, web);
            (api.gtk_window_resize)(window, w, h);
            (api.gtk_widget_show_all)(window);
            if xid != 0 {
                // GtkPlug expects an XEmbed socket to map its X11 window.
                // Rune supplies a plain parent, so map the plug explicitly.
                let display = (api.gdk_x11_get_default_xdisplay)();
                if display.is_null() {
                    return None;
                }
                (api.XMapWindow)(display, (api.gtk_plug_get_id)(window));
            }
            (api.webkit_web_view_load_html)(
                web,
                html.as_ptr(),
                c"https://dev.cmdrchara.girabrani/".as_ptr(),
            );
            (api.g_unix_fd_add)(0, 1 | 8 | 16, wake, null_mut());
            Some(Self { api, window, web })
        }
    }

    pub fn wait(&mut self) -> bool {
        // SAFETY: dispatch only here. No widget is used again after close.
        unsafe {
            (self.api.g_main_context_iteration)(null_mut(), 1);
            (self.api.gtk_widget_get_visible)(self.window) != 0
        }
    }

    pub fn present(&self) {
        // SAFETY: the live toplevel is a GtkWindow.
        unsafe { (self.api.gtk_window_present)(self.window) }
    }

    pub fn resize(&self, [w, h]: [i32; 2]) {
        // A GtkPlug normally asks a GtkSocket to resize it. Rune owns the
        // X11 parent directly, so resize the realized child ourselves.
        // SAFETY: the widget is live and both dimensions are positive.
        unsafe {
            let child = (self.api.gtk_widget_get_window)(self.window);
            if !child.is_null() {
                (self.api.gdk_window_resize)(child, w, h);
            }
        }
    }

    pub fn title(&self) -> Option<&str> {
        // SAFETY: WebKit owns this UTF-8 string until the next event dispatch.
        let title = unsafe { (self.api.webkit_web_view_get_title)(self.web) };
        if title.is_null() {
            return None;
        }
        unsafe { CStr::from_ptr(title) }.to_str().ok()
    }

    pub fn evaluate(&self, script: &str) {
        let Ok(script) = CString::new(script) else {
            return;
        };
        // SAFETY: WebKit copies the script. There is no completion callback.
        unsafe {
            (self.api.webkit_web_view_run_javascript)(
                self.web,
                script.as_ptr(),
                null_mut(),
                null_mut(),
                null_mut(),
            )
        }
    }
}

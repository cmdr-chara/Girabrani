use super::{NativeView, Snapshot, document, script};
use std::borrow::Cow;
use std::cell::Cell;
use std::rc::Rc;
use wry::{NewWindowResponse, Rect, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows};

pub(super) struct Host {
    web: WebView,
    _context: WebContext,
    pending: Rc<Cell<Option<Snapshot>>>,
    size: [u32; 2],
}

fn bounds([width, height]: [u32; 2]) -> Rect {
    Rect {
        size: wry::dpi::PhysicalSize::new(width, height).into(),
        ..Rect::default()
    }
}

impl Host {
    pub fn new(parent: &NativeView, id: &str, size: [u32; 2]) -> Option<Self> {
        let html = document(id)?.into_bytes();
        let pending = Rc::new(Cell::new(None));
        let sample = pending.clone();
        let directory = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
            .join("Girabrani")
            .join("WebView2");
        let mut context = WebContext::new(Some(directory));
        // Wry maps dev://cmdrchara.girabrani/ to our HTTPS app identity.
        // Serve this one page from memory, including in an offline installation.
        let web = WebViewBuilder::new_with_web_context(&mut context)
            .with_bounds(bounds(size))
            .with_incognito(true)
            .with_autoplay(true)
            .with_https_scheme(true)
            .with_custom_protocol("dev".into(), move |_, request| {
                let allowed = request.uri().host() == Some("cmdrchara.girabrani")
                    && request.uri().path() == "/";
                wry::http::Response::builder()
                    .status(if allowed { 200 } else { 404 })
                    .header("Content-Type", "text/html; charset=utf-8")
                    .header("Cache-Control", "no-store")
                    .body(Cow::Owned(if allowed { html.clone() } else { Vec::new() }))
                    .expect("static response")
            })
            .with_navigation_handler(|uri| uri == "https://dev.cmdrchara.girabrani/")
            .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
            .with_document_title_changed_handler(move |title| sample.set(Snapshot::parse(&title)))
            .with_url("dev://cmdrchara.girabrani/")
            .build_as_child(parent)
            .ok()?;
        Some(Self {
            web,
            _context: context,
            pending,
            size,
        })
    }

    pub fn read(&mut self, size: [u32; 2], last: &mut Snapshot) -> Option<()> {
        if let Some(sample) = self.pending.take() {
            *last = sample;
        }
        if size != self.size && !size.contains(&0) {
            self.size = size;
            if self.web.set_bounds(bounds(size)).is_err() {
                last.progress.failed = true;
            }
        }
        Some(())
    }

    pub fn command(&self, command: &str) {
        if let Some(script) = script(command) {
            let _ = self.web.evaluate_script(&script);
        }
    }
}

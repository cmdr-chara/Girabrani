//! Both hosts navigate only to the same local document. Never pass account
//! tokens, search text or a user-supplied URL to a web view.
use super::Progress;
use rune::NativeView;
use std::cell::Cell;
use std::time::{Duration, Instant};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux::Host;
#[cfg(target_os = "linux")]
pub use linux::run_webkit;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows::Host;

// No script message handler is exposed to the embedded site. The host reads
// the top-level document's snapshot, never the contents of the iframe.
fn document(id: &str) -> Option<String> {
    let html = super::document(id)?;
    Some(html.replace(
        "</body>",
        r#"<script>
setInterval(() => {
    const data = ready && player.getVideoData ? player.getVideoData() : {};
    document.title = JSON.stringify([...progress(), data.title || "", data.author || "", ready]);
}, 250);
</script></body>"#,
    ))
}

#[derive(Default)]
struct Snapshot {
    progress: Progress,
    metadata: Option<(String, String)>,
    ready: bool,
}

impl Snapshot {
    fn parse(value: &str) -> Option<Self> {
        let (state, elapsed, duration, title, author, ready): (
            i32,
            f64,
            f64,
            String,
            String,
            bool,
        ) = serde_json::from_str(value).ok()?;
        Some(Self {
            progress: Progress {
                elapsed: (elapsed * 1000.) as u32,
                duration: (duration * 1000.) as u32,
                playing: matches!(state, 1 | 3),
                failed: state == -2,
                tab_backward: None,
            },
            metadata: (!title.is_empty()).then_some((title, author)),
            ready,
        })
    }
}

pub struct Player {
    // Drop the child before releasing the underlying Rune native slot.
    host: Option<Host>,
    view: NativeView,
    id: String,
    size: Cell<[u32; 2]>,
    created: Instant,
    last: Snapshot,
}

impl Player {
    pub fn new(id: &str) -> Option<Self> {
        super::super::Stream::video(id)?;
        Some(Self {
            host: None,
            view: NativeView::new(),
            id: id.into(),
            size: Cell::new([0, 0]),
            created: Instant::now(),
            last: Snapshot::default(),
        })
    }

    pub fn view(&self) -> &NativeView {
        &self.view
    }

    pub fn place(&self, rect: [f32; 4], scale: f32) {
        self.size
            .set([rect[2], rect[3]].map(|side| (side * scale).round() as u32));
    }

    pub fn progress(&mut self) -> Option<Progress> {
        // The native parent only exists after the first mounted frame.
        let size = self.size.get();
        if self.host.is_none()
            && !self.last.progress.failed
            && !size.contains(&0)
            && self.view.is_backed()
        {
            self.host = Host::new(&self.view, &self.id, size);
            self.last.progress.failed = self.host.is_none();
        }
        if let Some(host) = &mut self.host {
            host.read(size, &mut self.last)?;
        }
        if !self.last.ready && self.created.elapsed() > Duration::from_secs(25) {
            self.last.progress.failed = true;
        }
        if self.last.progress.failed {
            self.host = None;
        }
        Some(self.last.progress)
    }

    pub fn metadata(&self) -> Option<(String, String)> {
        self.last.metadata.clone()
    }

    pub fn play(&self, play: bool) {
        if let Some(host) = &self.host {
            host.command(if play { "play" } else { "pause" });
        }
    }

    pub fn seek(&self, ms: u32) {
        if let Some(host) = &self.host {
            host.command(&format!("seek {ms}"));
        }
    }

    #[cfg(target_os = "linux")]
    pub fn detached(&self) -> bool {
        self.host.as_ref().is_some_and(|host| host.detached)
    }

    #[cfg(target_os = "linux")]
    pub fn present(&self) {
        if let Some(host) = &self.host {
            host.command("present");
        }
    }
}

fn script(command: &str) -> Option<String> {
    Some(match command {
        "play" => "if(ready) player.playVideo()".into(),
        "pause" => "if(ready) player.pauseVideo()".into(),
        command => {
            let ms = command.strip_prefix("seek ")?.parse::<u32>().ok()?;
            format!("if(ready) player.seekTo({},true)", f64::from(ms) / 1000.)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_video_id_and_numeric_seeks_enter_the_document() {
        assert!(document("bad<video>!").is_none());
        assert!(
            document("fixture0000")
                .unwrap()
                .contains("/embed/fixture0000?")
        );
        assert!(script("seek 6000;alert(1)").is_none());
        assert_eq!(
            script("seek 6234").unwrap(),
            "if(ready) player.seekTo(6.234,true)"
        );
    }

    #[test]
    fn exposes_official_transport_and_metadata_only_for_valid_snapshots() {
        assert!(Snapshot::parse("YouTube").is_none());
        let sample = Snapshot::parse(r#"[1,10.5,124,"Title","Artist",true]"#).unwrap();
        assert_eq!(sample.progress.elapsed, 10_500);
        assert_eq!(sample.progress.duration, 124_000);
        assert!(sample.progress.playing);
        assert_eq!(sample.metadata.unwrap().0, "Title");
        assert!(
            Snapshot::parse(r#"[-2,0,0,"","",false]"#)
                .unwrap()
                .progress
                .failed
        );
    }
}

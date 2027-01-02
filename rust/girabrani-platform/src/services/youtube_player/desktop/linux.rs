//! Run GTK's event loop in a child so it cannot block Rune or require
//! WebKitGTK at app startup. A private socket carries only typed transport
//! commands and progress. Neither the video ID nor a URL enters argv.
use super::{NativeView, Snapshot, script};
use rune::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::io::{self, BufRead, BufReader, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::process::{Child, Command, Stdio};

mod webkit;

struct Channel {
    socket: BufReader<UnixStream>,
    partial: Vec<u8>,
}

impl Channel {
    fn new(socket: UnixStream) -> io::Result<Self> {
        socket.set_nonblocking(true)?;
        Ok(Self {
            socket: BufReader::new(socket),
            partial: Vec::new(),
        })
    }

    fn send(&self, line: &str) -> io::Result<()> {
        self.socket
            .get_ref()
            .write_all(format!("{line}\n").as_bytes())
    }

    fn receive(&mut self) -> io::Result<Option<String>> {
        let read = self.socket.read_until(b'\n', &mut self.partial);
        if self.partial.len() > 16384 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        match read {
            Ok(0) => Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(_) => {
                self.partial.pop();
                String::from_utf8(std::mem::take(&mut self.partial))
                    .map(Some)
                    .map_err(|_| io::ErrorKind::InvalidData.into())
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => Ok(None),
            Err(e) => Err(e),
        }
    }
}

pub(super) struct Host {
    child: Child,
    channel: Channel,
    pub detached: bool,
    size: [u32; 2],
}

impl Host {
    pub fn new(view: &NativeView, id: &str, size: [u32; 2]) -> Option<Self> {
        let xid = match view.window_handle().ok()?.as_raw() {
            RawWindowHandle::Xlib(w) => u32::try_from(w.window).ok()?,
            RawWindowHandle::Xcb(w) => w.window.get(),
            // GTK and Rune own distinct Wayland connections. A GtkPlug
            // cannot be parented into a surface on another wl_display.
            RawWindowHandle::Wayland(_) => 0,
            _ => return None,
        };
        let mut command = Command::new(std::env::current_exe().ok()?);
        command.arg("--youtube-webkit");
        if xid != 0 {
            command.env("GDK_BACKEND", "x11").env("GDK_SCALE", "1");
        }
        Self::spawn(command, id, xid, size).ok()
    }

    fn spawn(mut command: Command, id: &str, xid: u32, size: [u32; 2]) -> io::Result<Self> {
        let (parent, child) = UnixStream::pair()?;
        let channel = Channel::new(parent)?;
        channel.send(&format!("{id} {xid} {} {}", size[0], size[1]))?;
        let child = command.stdin(Stdio::from(OwnedFd::from(child))).spawn()?;
        Ok(Self {
            child,
            channel,
            detached: xid == 0,
            size,
        })
    }

    pub fn read(&mut self, size: [u32; 2], last: &mut Snapshot) -> Option<()> {
        loop {
            match self.channel.receive() {
                Ok(Some(line)) if line == "closed" => return None,
                Ok(Some(line)) => {
                    if let Some(sample) = Snapshot::parse(&line) {
                        *last = sample;
                    }
                }
                Ok(None) => break,
                Err(_) => {
                    last.progress.failed = true;
                    return Some(());
                }
            }
        }
        if !self.detached && size != self.size && !size.contains(&0) {
            self.size = size;
            self.command(&format!("resize {} {}", size[0], size[1]));
        }
        self.command("read");
        Some(())
    }

    pub fn command(&self, command: &str) {
        let _ = self.channel.send(command);
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        // Also covers switching songs while WebKit is still initializing.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn dimensions(size: &str) -> Option<[i32; 2]> {
    let (w, h) = size.split_once(' ')?;
    let size = [w.parse().ok()?, h.parse().ok()?];
    size.iter().all(|n| (1..=32768).contains(n)).then_some(size)
}

#[doc(hidden)]
pub fn run_webkit() {
    let _ = run();
}

fn run() -> Option<()> {
    let socket = UnixStream::from(io::stdin().as_fd().try_clone_to_owned().ok()?);
    socket.peer_addr().ok()?;
    let mut channel = Channel::new(socket).ok()?;
    let init = channel.receive().ok()??;
    let (id, rest) = init.split_once(' ')?;
    let (xid, size) = rest.split_once(' ')?;
    #[cfg(not(test))]
    let html = super::document(id)?;
    #[cfg(test)]
    let html = if id == "fixture0000" {
        TEST_DOCUMENT.to_string()
    } else {
        return None;
    };
    let mut window = webkit::Window::new(xid.parse().ok()?, dimensions(size)?, &html)?;
    while window.wait() {
        while let Some(line) = channel.receive().ok()? {
            match line.as_str() {
                "read" => {
                    if let Some(title) = window.title() {
                        channel.send(title).ok()?;
                    }
                }
                "present" => window.present(),
                s if s.starts_with("resize ") => window.resize(dimensions(&s[7..])?),
                s => window.evaluate(&script(s)?),
            }
        }
    }
    channel.send("closed").ok()
}

#[cfg(test)]
const TEST_DOCUMENT: &str = r#"<script>
const ready = true;
const player = {
    pauseVideo(){document.title='[2,1,100,"Test","Fixture",true]'},
    seekTo(t){document.title=JSON.stringify([2,t,100,"Test","Fixture",true])},
    playVideo(){document.title='[1,1,100,"Test","Fixture",true]'},
};
player.playVideo();
</script>"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_handles_partial_commands_and_disconnects() {
        let (mut client, server) = UnixStream::pair().unwrap();
        let mut channel = Channel::new(server).unwrap();
        client.write_all(b"se").unwrap();
        assert!(channel.receive().unwrap().is_none());
        client.write_all(b"ek 10\npause\n").unwrap();
        assert_eq!(channel.receive().unwrap().as_deref(), Some("seek 10"));
        assert_eq!(channel.receive().unwrap().as_deref(), Some("pause"));
        drop(client);
        assert!(channel.receive().is_err());
    }

    #[test]
    #[ignore = "requires WebKitGTK and a display, uses a local fixture without a network"]
    fn webkit_transport() {
        if std::env::var_os("GIRABRANI_TEST_WEBKIT_CHILD").is_some() {
            run_webkit();
            return;
        }
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args(["--ignored", "linux::tests::webkit_transport"])
            .env("GIRABRANI_TEST_WEBKIT_CHILD", "1");
        let xid = std::env::var("GIRABRANI_TEST_XID")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or_default();
        let mut host = Host::spawn(command, "fixture0000", xid, [480, 320]).unwrap();
        let mut sample = Snapshot::default();
        for (command, playing, elapsed) in [
            ("", true, 1000),
            ("pause", false, 1000),
            ("seek 42000", false, 42000),
            ("play", true, 1000),
        ] {
            if !command.is_empty() {
                host.command(command);
            }
            let start = std::time::Instant::now();
            loop {
                host.read([640, 360], &mut sample).unwrap();
                assert!(!sample.progress.failed);
                if sample.progress.playing == playing && sample.progress.elapsed == elapsed {
                    break;
                }
                assert!(
                    start.elapsed().as_secs() < 12,
                    "timed out waiting for {command}"
                );
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        }
        assert_eq!(sample.metadata.unwrap().0, "Test");
    }
}

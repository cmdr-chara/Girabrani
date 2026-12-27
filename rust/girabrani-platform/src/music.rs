//! Desktop sessions have independent media IDs, artwork caches and audio outputs.
use std::{
    io::{self, BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicUsize, Ordering},
};

pub const AUDIO_EXTENSIONS: &[&str] = &[
    "flac", "mp3", "m4a", "mp4", "ogg", "oga", "opus", "wav", "aif", "aiff", "aac", "webm", "mka",
    "mkv",
];

fn supported(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| AUDIO_EXTENSIONS.iter().any(|s| ext.eq_ignore_ascii_case(s)))
}

fn playlist(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("m3u8") || ext.eq_ignore_ascii_case("m3u"))
}

/// Whether [`expand`] can find music in `path`.
pub fn openable(path: &Path) -> bool {
    supported(path) || playlist(path) || path.is_dir()
}

/// The tracks in any mix of files, folders and playlists, and how many entries were left out.
pub fn expand(sources: &[PathBuf]) -> io::Result<(Vec<PathBuf>, usize)> {
    let mut paths = Vec::new();
    let mut skipped = 0;
    for source in sources {
        if source.is_dir() {
            paths.extend(folder_tracks(source)?);
        } else if playlist(source) {
            let (tracks, missing) = read_playlist(source)?;
            paths.extend(tracks);
            skipped += missing;
        } else if supported(source) {
            paths.push(source.clone());
        } else {
            skipped += 1;
        }
    }
    let mut seen = std::collections::HashSet::new();
    paths.retain(|path| seen.insert(path.clone()));
    Ok((paths, skipped))
}

pub fn folder_tracks(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    let mut pending = vec![folder.to_owned()];
    while let Some(dir) = pending.pop() {
        for result in dir.read_dir()? {
            let entry = result?;
            let kind = entry.file_type()?;
            if kind.is_dir() {
                pending.push(entry.path());
            } else if kind.is_file() && supported(&entry.path()) {
                paths.push(entry.path());
            }
        }
    }
    paths.sort();
    Ok(paths)
}

/// Local UTF-8 playlists, in file order. The queue uses unique track IDs.
pub fn playlist_tracks(file: &Path) -> io::Result<Vec<PathBuf>> {
    Ok(read_playlist(file)?.0)
}

pub fn read_playlist(file: &Path) -> io::Result<(Vec<PathBuf>, usize)> {
    let mut paths = Vec::new();
    let mut skipped = 0;
    let mut seen = std::collections::HashSet::new();
    let folder = file.parent().unwrap_or(Path::new("."));
    let text = std::fs::read_to_string(file)?;
    for line in girabrani_library::m3u::entries(&text) {
        let Some(line) = line else {
            skipped += 1;
            continue;
        };
        let path = folder.join(line);
        // A Windows playlist can accompany a folder copied to macOS or Linux.
        #[cfg(unix)]
        let path = if line.contains('\\') && !path.is_file() {
            folder.join(line.replace('\\', "/"))
        } else {
            path
        };
        if !supported(&path) || !path.is_file() {
            skipped += 1;
        } else if let Ok(canonical) = path.canonicalize() {
            if seen.insert(canonical) {
                paths.push(path);
            }
        } else {
            skipped += 1;
        }
    }
    Ok((paths, skipped))
}

/// Resolve relative entries against the playlist, then match full paths.
/// Identical titles in separate folders must never select the wrong file.
pub fn import_playlist(file: &Path) -> io::Result<(Vec<usize>, usize)> {
    let (paths, mut skipped) = read_playlist(file)?;
    let mut catalog = std::collections::HashMap::new();
    for i in 0..girabrani_library::local_count() {
        if let Some(track) = girabrani_library::local_track(i)
            && let Ok(path) = track.path.canonicalize()
        {
            catalog.entry(path).or_insert(i);
        }
    }
    let mut ids = Vec::new();
    for path in paths {
        if let Ok(canonical) = path.canonicalize()
            && let Some(&id) = catalog.get(&canonical)
        {
            ids.push(id);
        } else {
            skipped += 1;
        }
    }
    Ok((ids, skipped))
}

fn playlist_path(folder: &Path, file: &Path) -> PathBuf {
    for (up, base) in folder.ancestors().enumerate() {
        if let Ok(rest) = file.strip_prefix(base) {
            let mut relative = PathBuf::new();
            for _ in 0..up {
                relative.push("..");
            }
            return relative.join(rest);
        }
    }
    // Different drive letters on Windows have no common root.
    file.to_owned()
}

pub fn export_playlist(file: &Path, ids: &[usize]) -> io::Result<()> {
    use std::fs::{self, File};
    use std::io::ErrorKind::InvalidInput;
    let file = std::path::absolute(file)?;
    let folder = file.parent().ok_or(InvalidInput)?.canonicalize()?;
    if !playlist(&file) {
        return Err(InvalidInput.into());
    }
    let mut text = String::from("#EXTM3U\n");
    for &id in ids {
        let track = girabrani_library::local_track(id).ok_or(InvalidInput)?;
        let absolute = track.path.canonicalize()?;
        let path = playlist_path(&folder, &absolute);
        let line = path.to_str().ok_or(InvalidInput)?;
        girabrani_library::m3u::push_entry(&mut text, line)?;
    }
    // Stage beside the destination so a failed write preserves an older list.
    static SERIAL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let serial = SERIAL.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let staging = folder.join(format!(".girabrani-{}-{serial}.tmp", std::process::id()));
    let mut output = File::create_new(&staging)?;
    let result = output
        .write_all(text.as_bytes())
        .and_then(|_| output.sync_all());
    drop(output);
    let result = result.and_then(|_| fs::rename(&staging, file));
    if result.is_err() {
        let _ = fs::remove_file(staging);
    }
    result
}

// Pass paths through a pipe so opening a collection is independent of
// command-line size limits. Preserve native file names, including newlines.
fn write_selection(mut writer: impl Write, files: &[PathBuf]) -> io::Result<()> {
    for file in files {
        #[cfg(unix)]
        let bytes = {
            use std::os::unix::ffi::OsStrExt;
            file.as_os_str().as_bytes()
        };
        #[cfg(windows)]
        let bytes = {
            use std::os::windows::ffi::OsStrExt;
            file.as_os_str()
                .encode_wide()
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>()
        };
        writer.write_all(&(bytes.len() as u32).to_le_bytes())?;
        writer.write_all(bytes.as_ref())?;
    }
    writer.write_all(&0u32.to_le_bytes())
}

pub fn read_selection(mut reader: impl io::Read) -> io::Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    loop {
        let mut size = [0; 4];
        reader.read_exact(&mut size)?;
        let len = u32::from_le_bytes(size) as usize;
        if len == 0 {
            return Ok(paths);
        }
        if len > 131072 || cfg!(windows) && !len.is_multiple_of(2) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut bytes = vec![0; len];
        reader.read_exact(&mut bytes)?;
        #[cfg(unix)]
        let path = {
            use std::os::unix::ffi::OsStringExt;
            std::ffi::OsString::from_vec(bytes)
        };
        #[cfg(windows)]
        let path = {
            use std::os::windows::ffi::OsStringExt;
            let (pairs, _) = bytes.as_chunks::<2>();
            let wide: Vec<_> = pairs.iter().copied().map(u16::from_le_bytes).collect();
            std::ffi::OsString::from_wide(&wide)
        };
        paths.push(PathBuf::from(path));
    }
}

const READY: &str = "girabrani-catalog-ready";
const INVALID: &str = "girabrani-invalid-track ";
const PREPARED: &str = "girabrani-prepared ";
const WINDOW: &str = "GIRABRANI_LOCAL_WINDOW";
const WITH_PROGRESS: &str = "progress";

pub fn launched_window() -> bool {
    std::env::var_os(WINDOW).is_some()
}

/// Shared by the file readers of a newly launched window, only on the first import.
pub struct OpenProgress {
    done: AtomicUsize,
    total: usize,
    step: usize,
}

impl OpenProgress {
    pub fn requested(total: usize) -> Option<Self> {
        (total > 0 && std::env::var_os(WINDOW).is_some_and(|mode| mode == WITH_PROGRESS))
            .then(|| Self::new(total))
    }

    fn new(total: usize) -> Self {
        Self {
            done: AtomicUsize::new(0),
            total,
            step: total.div_ceil(100).max(1),
        }
    }

    fn advance(&self) -> Option<usize> {
        let done = self.done.fetch_add(1, Ordering::Relaxed) + 1;
        // Show the first result promptly, then send at most 100 more updates.
        (done == 1 || done == self.total || done.is_multiple_of(self.step)).then_some(done)
    }

    pub fn prepared(&self) {
        if let Some(done) = self.advance() {
            let mut out = io::stdout().lock();
            let _ = writeln!(out, "{PREPARED}{done}").and_then(|_| out.flush());
        }
    }
}

pub fn ready() {
    // The opener may already have closed its window.
    let _ = writeln!(io::stdout().lock(), "{READY}");
}

pub fn invalid_track(index: usize) {
    if launched_window() {
        let _ = writeln!(io::stdout().lock(), "{INVALID}{index}");
    }
}

#[derive(Debug)]
pub enum OpenError {
    Failed,
    InvalidTrack(usize),
}

impl From<io::Error> for OpenError {
    fn from(_: io::Error) -> Self {
        Self::Failed
    }
}

/// Run on a worker. A successful spawn alone does not mean all files decoded.
pub fn open_window(files: &[PathBuf]) -> Result<(), OpenError> {
    launch(files, None)
}

pub fn open_window_with_progress(
    files: &[PathBuf],
    mut progress: impl FnMut(usize),
) -> Result<(), OpenError> {
    launch(files, Some(&mut progress))
}

fn launch(files: &[PathBuf], progress: Option<&mut dyn FnMut(usize)>) -> Result<(), OpenError> {
    let mut child = Command::new(std::env::current_exe()?)
        .arg("--open")
        .env(
            WINDOW,
            if progress.is_some() {
                WITH_PROGRESS
            } else {
                "1"
            },
        )
        .env_remove("GIRABRANI_PAGE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    if let Err(error) = write_selection(child.stdin.take().expect("piped stdin"), files) {
        let _ = child.wait();
        return Err(error.into());
    }
    let mut reader = BufReader::new(child.stdout.take().expect("piped stdout"));
    let result = read_catalog(&mut reader, files.len(), progress);
    if result.is_ok() {
        std::thread::spawn(move || {
            let _ = io::copy(&mut reader, &mut io::sink());
            let _ = child.wait();
        });
    } else {
        drop(reader);
        child.wait()?;
    }
    result
}

fn read_catalog(
    reader: &mut impl BufRead,
    total: usize,
    mut progress: Option<&mut dyn FnMut(usize)>,
) -> Result<(), OpenError> {
    let mut last = 0;
    let mut line = String::new();
    while reader.read_line(&mut line)? != 0 {
        let message = line.trim_end();
        if message == READY {
            return Ok(());
        }
        if let Some(index) = message
            .strip_prefix(INVALID)
            .and_then(|value| value.parse::<usize>().ok())
            .filter(|&i| i < total)
        {
            return Err(OpenError::InvalidTrack(index));
        }
        // Concurrent readers may take the stdout lock in a different order.
        if let Some(report) = &mut progress
            && let Some(done) = message
                .strip_prefix(PREPARED)
                .and_then(|value| value.parse::<usize>().ok())
                .filter(|&n| n > last && n <= total)
        {
            last = done;
            report(done);
        }
        line.clear();
    }
    Err(OpenError::Failed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn preparation_reports_the_first_and_last_file_in_bounded_batches() {
        for total in [1, 2, 100, 101, 50_000, 50_001] {
            let counter = OpenProgress::new(total);
            let updates: Vec<_> = (0..total).filter_map(|_| counter.advance()).collect();
            assert_eq!(updates.first(), Some(&1));
            assert_eq!(updates.last(), Some(&total));
            assert!(updates.len() <= 101);
            assert!(updates.windows(2).all(|pair| pair[0] < pair[1]));
        }
    }

    #[test]
    fn child_progress_never_regresses_or_replaces_ready() {
        let messages = format!(
            "log\n{PREPARED}0\n{PREPARED}2\r\n{PREPARED}1\n{PREPARED}2\n{PREPARED}5\n{PREPARED}4\n"
        );
        let mut counts = Vec::new();
        let result = read_catalog(&mut messages.as_bytes(), 4, Some(&mut |n| counts.push(n)));
        assert!(matches!(result, Err(OpenError::Failed)));
        assert_eq!(counts, [2, 4]);
        let ready = format!("{messages}{READY}\n");
        assert!(read_catalog(&mut ready.as_bytes(), 4, None).is_ok());
        let invalid = format!("{PREPARED}2\n{INVALID}1\n");
        assert!(matches!(
            read_catalog(&mut invalid.as_bytes(), 4, None),
            Err(OpenError::InvalidTrack(1))
        ));
    }

    #[test]
    fn expand_mixes_files_folders_and_playlists_without_repeats() {
        let root = std::env::temp_dir().join(format!("girabrani-expand-{}", std::process::id()));
        let album = root.join("Album");
        fs::create_dir_all(album.join("Disc 2")).unwrap();
        let [first, second, single, cover, list] = [
            album.join("1.flac"),
            album.join("Disc 2/2.MP3"),
            root.join("Single.opus"),
            root.join("Cover.jpg"),
            root.join("List.M3U8"),
        ];
        for file in [&first, &second, &single, &cover] {
            fs::write(file, "").unwrap();
        }
        fs::write(&list, "Album/1.flac\nMissing.flac\n").unwrap();
        assert!(openable(&album) && openable(&list) && openable(&single) && !openable(&cover));
        let result = expand(&[single.clone(), album, list, cover]).unwrap();
        assert_eq!(result, (vec![single, first, second], 2));
        fs::remove_dir_all(root).unwrap();
    }
}

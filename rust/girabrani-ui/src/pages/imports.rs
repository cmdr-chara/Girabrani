//! Document providers may revoke a handle after the picker closes. Stream
//! each selection into private storage and publish only validated tracks.
use super::*;
use girabrani_library::{Catalog, LocalTrack, local_count};
use rune::{FileDialogOptions, FileHandle, prefs::Prefs};
use std::{fs, io, path::Path};

const MANIFEST: &str = "music-files-v1";
const EXTENSIONS: &[&str] = &["mp3", "m4a", "flac", "wav", "aac"];
type Batch = Vec<(LocalTrack, art::PreparedCover)>;

#[derive(Default)]
pub(crate) enum Progress {
    #[default]
    Idle,
    Copying,
    Done(usize, usize),
    Failed,
}

fn valid_name(name: &str) -> bool {
    let path = Path::new(name);
    path.file_name().is_some_and(|n| n == name)
        && path
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|ext| {
                EXTENSIONS
                    .iter()
                    .any(|known| known.eq_ignore_ascii_case(ext))
            })
}

fn directory(prefs: &Prefs) -> io::Result<std::path::PathBuf> {
    let root = prefs
        .path()
        .and_then(Path::parent)
        .ok_or(io::ErrorKind::NotFound)?;
    Ok(root.join("Music"))
}

fn manifest(prefs: &Prefs) -> io::Result<Vec<String>> {
    if !prefs.contains(MANIFEST) {
        return Ok(Vec::new());
    }
    let names = prefs
        .get::<Vec<String>>(MANIFEST)
        .ok_or(io::ErrorKind::InvalidData)?;
    if !names.iter().all(|name| valid_name(name)) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(names)
}

#[cfg(any(target_os = "android", target_os = "ios", test))]
fn read_library(prefs: &Prefs) -> io::Result<Batch> {
    let dir = directory(prefs)?;
    manifest(prefs)?
        .into_iter()
        .enumerate()
        .map(|(i, name)| art::prepare_track(i, &dir.join(name)).map_err(io::Error::other))
        .collect()
}

fn same_file(a: &Path, b: &Path) -> io::Result<bool> {
    use io::Read;
    let mut a = fs::File::open(a)?;
    let mut b = fs::File::open(b)?;
    let mut left = a.metadata()?.len();
    if b.metadata()?.len() != left {
        return Ok(false);
    }
    let (mut x, mut y) = ([0; 16384], [0; 16384]);
    while left > 0 {
        let n = left.min(x.len() as u64) as usize;
        a.read_exact(&mut x[..n])?;
        b.read_exact(&mut y[..n])?;
        if x[..n] != y[..n] {
            return Ok(false);
        }
        left -= n as u64;
    }
    Ok(true)
}

fn copy_track(
    dir: &Path,
    file: &FileHandle,
    index: usize,
) -> io::Result<(LocalTrack, art::PreparedCover)> {
    let name = file.name();
    if !valid_name(name) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let temp = dir.join(".incoming");
    let mut out = fs::File::create(&temp)?;
    io::copy(&mut file.reader()?, &mut out)?;
    out.sync_all()?;
    drop(out);
    let mut target = dir.join(name);
    let mut suffix = 2;
    while target.try_exists()? {
        if same_file(&temp, &target)? {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        let stem = Path::new(name).file_stem().unwrap().to_string_lossy();
        target = dir.join(format!("{stem} ({suffix}).{}", file.extension().unwrap()));
        suffix += 1;
    }
    fs::rename(temp, &target)?;
    art::prepare_track(index, &target).map_err(|error| {
        let _ = fs::remove_file(target);
        io::Error::other(error)
    })
}

fn import(prefs: &mut Prefs, start: usize, files: &[FileHandle]) -> io::Result<Batch> {
    let dir = directory(prefs)?;
    fs::create_dir_all(&dir)?;
    let mut names = manifest(prefs)?;
    if names.len() != start {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut batch = Vec::new();
    for file in files {
        match copy_track(&dir, file, names.len()) {
            Ok((track, cover)) => {
                names.push(
                    track
                        .path
                        .file_name()
                        .unwrap()
                        .to_string_lossy()
                        .into_owned(),
                );
                batch.push((track, cover));
            }
            Err(_) => {
                let _ = fs::remove_file(dir.join(".incoming"));
            }
        }
    }
    if !batch.is_empty() && prefs.set(MANIFEST, &names).is_err() {
        for (track, _) in batch {
            let _ = fs::remove_file(track.path);
        }
        return Err(io::Error::other("could not save music library"));
    }
    Ok(batch)
}

fn publish(start: usize, batch: Batch) -> Result<Catalog, &'static str> {
    let (files, covers): (Vec<_>, Vec<_>) = batch.into_iter().unzip();
    girabrani_library::append_tracks(start, files)?;
    for (i, cover) in covers.into_iter().enumerate() {
        art::install_original(start + i, cover);
    }
    let catalog = Catalog::album();
    art::index_covers(&catalog);
    Ok(catalog)
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub(crate) fn restore() -> bool {
    if local_count() > 0 {
        return true;
    }
    let prefs = Prefs::open("dev.cmdrchara.girabrani");
    match read_library(&prefs) {
        Ok(batch) => batch.is_empty() || publish(0, batch).is_ok(),
        Err(_) => false,
    }
}

impl State {
    fn finish_import(&mut self, start: usize, batch: Batch, total: usize, tx: &mut Tx) {
        let added = batch.len();
        if added == 0 {
            self.pages.import = Progress::Done(0, total);
            return;
        }
        let Ok(mut catalog) = publish(start, batch) else {
            self.pages.import = Progress::Failed;
            return;
        };
        tx.instant();
        let onboarding = self.welcome == Some(crate::welcome::Step::Music);
        let first_run = onboarding && self.pages.current().is_none() && start == 0;
        if start == 0 {
            let open = self.pages.current() == Some(Route::ImportMusic);
            let directory = self.pages.artwork.directory.take();
            *self = State {
                settings: std::mem::take(&mut self.settings),
                style: self.style,
                handle: self.handle.take(),
                output: self.output.take(),
                catalog,
                ..crate::initial_state()
            };
            self.pages.artwork.directory = directory;
            if open && !onboarding {
                self.show(Route::ImportMusic, tx);
            }
            self.queue = (0..local_count()).collect();
            if let Some(output) = &self.output {
                output.set_repeat(self.repeat);
                output.set_pause_after(None);
            }
            self.update_tempo();
            self.command(0, false, Some(0));
        } else {
            for (i, track) in self.catalog.tracks().iter().enumerate().take(start) {
                catalog.rename(i, track.title.clone());
            }
            self.catalog = catalog;
            self.resume.grow();
            self.ratings.grow();
            self.favorites.grow();
            self.play_counts.grow();
            self.lyrics.grow();
            self.pages.covers.grow();
            self.pages.artwork.saved.grow();
            self.pages.envelopes.grow();
            self.pages.years.grow();
            self.pages.composers.grow();
            self.populate_tags(start);
            if !onboarding {
                self.save_settings();
            }
        }
        #[cfg(target_os = "android")]
        self.publish_artwork();
        self.pages.import = Progress::Done(added, total - added);
        if onboarding {
            crate::welcome::finish(self, tx);
            if first_run && added == total {
                crate::Tab::Home.select(self, tx);
                self.player.expand();
            } else {
                self.show(Route::ImportMusic, tx);
            }
        }
    }
}

impl Progress {
    pub(crate) fn busy(&self) -> bool {
        matches!(self, Self::Copying)
    }

    pub(crate) fn message(&self, t: &Strings) -> Option<String> {
        match *self {
            Self::Done(n, missed) => {
                let mut message = t.import_music[2].replace("%1$d", &n.to_string());
                if missed > 0 {
                    message.push_str("   ·   ");
                    message.push_str(&t.import_music[3].replace("%1$d", &missed.to_string()));
                }
                Some(message)
            }
            Self::Failed => Some(t.file_failed.to_owned()),
            _ => None,
        }
    }
}

pub(crate) fn choose_audio(tx: &mut Tx, choose: &str) {
    let options = FileDialogOptions {
        title: choose.into(),
        ..Default::default()
    }
    .filter("Audio", EXTENSIONS);
    tx.pick_files(options, |s: &mut State, result, _| {
        let files = match result {
            Ok(None) => return,
            Ok(Some(files)) => files,
            Err(_) => {
                s.pages.import = Progress::Failed;
                return;
            }
        };
        let Some(handle) = s.handle.clone() else {
            s.pages.import = Progress::Failed;
            return;
        };
        s.pages.import = Progress::Copying;
        let start = local_count();
        std::thread::spawn(move || {
            let mut prefs = Prefs::open("dev.cmdrchara.girabrani");
            let batch = import(&mut prefs, start, &files);
            let total = files.len();
            handle.update(move |s, tx| match batch {
                Ok(batch) => s.finish_import(start, batch, total, tx),
                Err(_) => s.pages.import = Progress::Failed,
            });
        });
    });
}

pub(super) fn page(s: &State, l: Layout, t: &Strings, width: f32) -> El {
    let [choose, explanation, ..] = t.import_music;
    let busy = s.pages.import.busy();
    let pick = action("pick-music", if busy { t.loading } else { choose }, l)
        .disabled(busy)
        .on_press(move |_: &mut State, tx: &mut Tx| choose_audio(tx, choose));
    let mut body = col()
        .w_full()
        .gap(12.)
        .child(pick)
        .child(note(explanation, l));
    if let Some(message) = s.pages.import.message(t) {
        body = body.child(note(&message, l).key("result"));
    }
    if local_count() > 0 {
        body = body
            .child(section(t.local_tracks, l).key("local-heading"))
            .child(collections::browser(s, Route::LocalTracks, l, t, width).key("local-files"));
    }
    body
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mobile_import_roundtrips_document_copies_and_skips_invalid_or_duplicate_tracks() {
        let root = std::env::temp_dir().join(format!("girabrani-import-{}", std::process::id()));
        let path = root.join("prefs.json");
        let mut prefs = Prefs::at(&path);
        let wav =
            |name: &str, index| FileHandle::from_bytes(name, girabrani_audio::study_wav(index));
        let files = [
            wav("Notte.wav", 0),
            wav("Notte.wav", 0),
            FileHandle::from_bytes("bad.wav", vec![1, 2]),
            wav("Notte.wav", 1),
        ];
        let batch = import(&mut prefs, 0, &files).unwrap();
        assert_eq!(batch.len(), 2);
        assert_eq!(batch[0].0.title, "Notte");
        assert!(!valid_name("../outside.wav"));
        assert!(!root.join("Music/bad.wav").exists());
        assert!(import(&mut prefs, 0, &files).is_err());
        let more: Vec<_> = (0..8).map(|i| wav(&format!("Track {i}.wav"), i)).collect();
        assert_eq!(import(&mut prefs, 2, &more).unwrap().len(), 8);
        let restored = read_library(&Prefs::at(&path)).unwrap();
        assert_eq!(restored.len(), 10);
        assert_eq!(restored[1].0.title, "Notte (2)");
        assert_eq!(restored[9].0.duration_ms, 19_000);
        fs::remove_dir_all(root).unwrap();
    }
}

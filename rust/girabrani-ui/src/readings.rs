//! The optional dictionary that spells Japanese lyrics in Latin letters.
use crate::{State, strings::Strings};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) enum Status {
    #[default]
    Missing,
    /// Percentage downloaded.
    Loading(u8),
    Failed,
    Ready,
}

impl Status {
    pub(super) fn label(self, t: &Strings) -> String {
        match self {
            Self::Missing => t.get_dictionary.into(),
            Self::Loading(percent) => format!("{} · {percent}%", t.getting_dictionary),
            Self::Failed => t.dictionary_failed.into(),
            Self::Ready => String::new(),
        }
    }
}

#[derive(Default)]
pub(super) struct Dictionary {
    pub(super) status: Status,
    folder: Option<PathBuf>,
}

impl Dictionary {
    /// Opens a dictionary downloaded earlier. Call it before reading any lyrics.
    pub(super) fn open(prefs: Option<&Path>) -> Self {
        let folder = prefs.map(|prefs| prefs.with_file_name("dictionary"));
        let ready = folder
            .as_deref()
            .is_some_and(|folder| folder.is_dir() && girabrani_lyrics::load_readings(folder));
        Self {
            status: if ready {
                Status::Ready
            } else {
                Status::Missing
            },
            folder,
        }
    }
}

impl State {
    pub(super) fn download_dictionary(&mut self) {
        if matches!(self.dictionary.status, Status::Loading(_) | Status::Ready) {
            return;
        }
        let (Some(folder), Some(handle)) = (self.dictionary.folder.clone(), self.handle.clone())
        else {
            self.dictionary.status = Status::Failed;
            return;
        };
        self.dictionary.status = Status::Loading(0);
        self.settings.hide_romaji = false;
        self.save_settings();
        std::thread::spawn(move || {
            let progress = |percent| {
                handle.update(move |s, _| s.dictionary.status = Status::Loading(percent));
            };
            let ready = girabrani_platform::download_dictionary(&folder, progress).is_ok()
                && girabrani_lyrics::load_readings(&folder);
            handle.update(move |s, _| {
                s.dictionary.status = if ready { Status::Ready } else { Status::Failed };
                if ready {
                    s.add_readings();
                }
            });
        });
    }

    pub(super) fn remove_dictionary(&mut self) {
        // Close the files first: Windows keeps open ones.
        girabrani_lyrics::unload_readings();
        self.forget_readings();
        self.dictionary.status = Status::Missing;
        if let Some(folder) = self.dictionary.folder.clone() {
            std::thread::spawn(move || std::fs::remove_dir_all(folder));
        }
    }
}

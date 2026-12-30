//! Shared document picker and playlist editor handoff.
use super::*;
use rune::{FileDialogOptions, FileHandle};
use std::path::Path;

#[derive(Default)]
pub(super) enum Transfer {
    #[default]
    Idle,
    Busy(std::sync::Arc<()>),
    Saved,
    Skipped(usize),
    NoMatch,
    MissingColumns,
    Inaccessible,
    Failed,
}

impl Transfer {
    pub(super) fn active(&self, token: &std::sync::Arc<()>) -> bool {
        matches!(self, Self::Busy(job) if std::sync::Arc::ptr_eq(job, token))
    }

    pub(super) fn message(&self, t: &Strings) -> Option<String> {
        Some(match self {
            Self::Idle => return None,
            Self::Busy(_) => t.loading.into(),
            Self::Saved => t.done.into(),
            Self::Skipped(n) => t.playlist_skipped.replace("%1$d", &n.to_string()),
            Self::NoMatch => t.playlist_no_match.into(),
            Self::MissingColumns => t.playlist_missing_columns.into(),
            Self::Inaccessible => t.match_failed.into(),
            Self::Failed => t.file_failed.into(),
        })
    }
}

const EXPORT: rune::Icon = rune::Icon {
    name: "playlist-export",
    view: 24.,
    body: r#"<path d="M12 15V3m-5 5 5-5 5 5M4 13v6a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-6" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

pub(super) fn playlist_action(s: &State, l: Layout, t: &Strings, index: Option<usize>) -> El {
    if let Some(i) = index {
        return export_button(s, l, t, i, false);
    }
    transfer_button(
        s,
        entry("import-playlist", t.import_playlist, l),
        None,
        t.import_playlist_file,
    )
}

pub(super) fn export_button(s: &State, l: Layout, t: &Strings, index: usize, flat: bool) -> El {
    let button = if flat {
        desktop::toolbar_button(l, "export-playlist", t.export_playlist, &EXPORT)
    } else {
        let button = row()
            .key("export-playlist")
            .role("button")
            .focusable(true)
            .label(t.export_playlist);
        l.action(button, &EXPORT)
    };
    transfer_button(s, button, Some(index), t.export_playlist)
}

fn transfer_button(s: &State, button: El, index: Option<usize>, label: &'static str) -> El {
    button
        .disabled(matches!(s.pages.playlist_transfer, Transfer::Busy(_)))
        .on_press(move |s: &mut State, tx: &mut Tx| {
            s.transfer_playlist(index, label, tx);
        })
}

impl State {
    pub(super) fn review_playlist(
        &mut self,
        name: &str,
        (tracks, skipped): (Vec<usize>, usize),
        tx: &mut Tx,
    ) -> Transfer {
        if tracks.is_empty() {
            return Transfer::NoMatch;
        }
        self.show(Route::Editor(None), tx);
        self.pages.draft.tracks = tracks;
        self.pages.name = TextEdit::new(name);
        if skipped > 0 {
            Transfer::Skipped(skipped)
        } else {
            Transfer::Idle
        }
    }

    fn transfer_playlist(&mut self, index: Option<usize>, label: &str, tx: &mut Tx) {
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let route = self.pages.current();
        let list = index.map(|i| &self.pages.lists[i]);
        let ids = list.map(|list| self.playlist_ids(list));
        let options = FileDialogOptions {
            title: label.into(),
            file_name: list.map(|list| {
                let name = list.name.replace(['/', '\\', ':', '\n', '\r'], "_");
                format!("{name}.m3u8")
            }),
            ..Default::default()
        };
        let answer = move |s: &mut State, result: rune::FileHandleResult, _: &mut Tx| {
            if s.pages.current() != route {
                return;
            }
            let file = match result {
                Ok(Some(file)) => file,
                Ok(None) => return,
                Err(_) => {
                    s.pages.playlist_transfer = Transfer::Failed;
                    return;
                }
            };
            let token = std::sync::Arc::new(());
            s.pages.playlist_transfer = Transfer::Busy(token.clone());
            std::thread::spawn(move || {
                let result = transfer(&file, ids);
                handle.update(move |s, tx| {
                    if s.pages.current() != route || !s.pages.playlist_transfer.active(&token) {
                        return;
                    }
                    s.pages.playlist_transfer = match result {
                        Err(status) => status,
                        Ok(None) => Transfer::Saved,
                        Ok(Some(matches)) => {
                            let name = Path::new(file.name())
                                .file_stem()
                                .unwrap_or_default()
                                .to_string_lossy();
                            s.review_playlist(&name, matches, tx)
                        }
                    };
                });
            });
        };
        if index.is_some() {
            tx.pick_save_file(options.filter("M3U8", &["m3u8"]), answer);
        } else {
            tx.pick_file(
                options.filter(
                    "M3U / M3U8 / CSV / TSV / TXT",
                    &["m3u", "m3u8", "csv", "tsv", "txt"],
                ),
                answer,
            );
        }
    }
}

fn transfer(
    file: &FileHandle,
    ids: Option<Vec<usize>>,
) -> Result<Option<(Vec<usize>, usize)>, Transfer> {
    let extension = Path::new(file.name())
        .extension()
        .and_then(|ext| ext.to_str());
    if ids.is_none()
        && extension.is_some_and(|ext| {
            ["csv", "tsv", "txt"]
                .iter()
                .any(|name| ext.eq_ignore_ascii_case(name))
        })
    {
        let reader = file.reader().map_err(|_| Transfer::Failed)?;
        return girabrani_library::playlist::import(reader)
            .map(Some)
            .map_err(|err| match err.kind() {
                std::io::ErrorKind::Unsupported => Transfer::MissingColumns,
                _ => Transfer::Failed,
            });
    }
    transfer_m3u(file, ids).map_err(|_| Transfer::Failed)
}

#[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
fn transfer_m3u(
    file: &FileHandle,
    ids: Option<Vec<usize>>,
) -> std::io::Result<Option<(Vec<usize>, usize)>> {
    let path = file.path().ok_or(std::io::ErrorKind::InvalidInput)?;
    match ids {
        Some(ids) => girabrani_platform::music::export_playlist(path, &ids).map(|_| None),
        None => girabrani_platform::music::import_playlist(path).map(Some),
    }
}

#[cfg(any(target_os = "ios", target_os = "android", target_env = "ohos"))]
fn transfer_m3u(
    file: &FileHandle,
    ids: Option<Vec<usize>>,
) -> std::io::Result<Option<(Vec<usize>, usize)>> {
    use girabrani_library::m3u;
    match ids {
        Some(ids) => {
            let text = m3u::export_names(&ids)?;
            file.write_bytes(text.as_bytes())?;
            Ok(None)
        }
        None => m3u::import_names(file.reader()?).map(Some),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_exports_use_document_readers_and_explain_missing_metadata() {
        for name in ["Playlist.CSV", "Playlist.tsv", "Playlist.txt"] {
            let file = FileHandle::from_bytes(name, b"Title,Artist\n".to_vec());
            assert!(matches!(transfer(&file, None), Ok(Some((ids, 0))) if ids.is_empty()));
        }
        let file = FileHandle::from_bytes("Takeout.csv", b"Video ID,Time Added\nabc,2025".to_vec());
        assert!(matches!(
            transfer(&file, None),
            Err(Transfer::MissingColumns)
        ));
    }
}

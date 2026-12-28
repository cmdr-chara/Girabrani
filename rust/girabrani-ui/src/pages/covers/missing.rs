//! One explicit pass over local files. Manual choices supersede pending downloads.
use super::*;
use girabrani_library::local_track;

#[derive(Default)]
pub(super) struct Batch {
    total: usize,
    checked: usize,
    saved: usize,
    failed: usize,
}

fn missing(s: &State, i: usize) -> bool {
    local_track(i).is_some()
        && !art::has_local_cover(i)
        && s.pages.artwork.saved[i].is_none()
        && s.pages.covers[i].is_none()
        && !matches!(s.catalog.artist(i).trim(), "" | "—")
        && !s.catalog.tracks()[i].title.trim().is_empty()
}

fn matches_track(item: &Release, artist: &str, title: &str, album: Option<&str>) -> bool {
    let same = |a: &str, b: &str| a.trim().to_lowercase() == b.trim().to_lowercase();
    same(&item.artist, artist)
        && same(&item.title, title)
        && album.is_none_or(|name| same(&item.album, name))
}

enum Outcome {
    Saved(String, art::Cover),
    NoMatch,
    Failed,
}

fn download(dir: &Path, artist: &str, title: &str, album: Option<&str>) -> Option<Outcome> {
    let results = releases(&format!("{artist} {title}"), false)?;
    let Some(item) = results
        .iter()
        .find(|item| matches_track(item, artist, title, album))
    else {
        return Some(Outcome::NoMatch);
    };
    let bytes = girabrani_platform::artwork_image(&item.url, true)?;
    let (name, cover) = cache(dir, &bytes)?;
    Some(Outcome::Saved(name, cover))
}

impl State {
    fn fetch_missing(&mut self) {
        let tracks: Vec<_> = self.library_ids().filter(|&i| missing(self, i)).collect();
        if tracks.is_empty() {
            return;
        }
        let picker = &mut self.pages.artwork;
        picker.revision += 1;
        picker.batch = Some(Batch {
            total: tracks.len(),
            ..Batch::default()
        });
        self.fetch_next_cover(tracks.into_iter());
    }

    fn fetch_next_cover(&mut self, mut tracks: std::vec::IntoIter<usize>) {
        let Some(i) = tracks.next() else { return };
        let picker = &self.pages.artwork;
        let revision = picker.revision;
        let directory = picker.directory.clone();
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let artist = self.catalog.artist(i);
        let title = self.catalog.tracks()[i].title.clone();
        let album = local_track(i).and_then(|file| file.album.as_deref());
        std::thread::spawn(move || {
            let result = directory
                .and_then(|dir| download(&dir, artist, &title, album))
                .unwrap_or(Outcome::Failed);
            handle.update(move |s, tx| {
                if s.pages.artwork.revision != revision {
                    return;
                }
                tx.instant();
                let unchanged = missing(s, i) && s.catalog.tracks()[i].title == title;
                let Some(batch) = &mut s.pages.artwork.batch else {
                    return;
                };
                batch.checked += 1;
                match result {
                    Outcome::Saved(name, cover) if unchanged => {
                        batch.saved += 1;
                        s.install_artwork(i, &name, &cover);
                        #[cfg(target_os = "android")]
                        s.publish_artwork();
                        s.save_settings();
                    }
                    Outcome::Failed => batch.failed += 1,
                    _ => {}
                }
                s.fetch_next_cover(tracks);
            });
        });
    }
}

pub(in crate::pages) fn missing_covers(s: &State, l: Layout, t: &Strings) -> El {
    let mut body = col().w_full();
    if let Some(batch) = &s.pages.artwork.batch {
        if batch.checked < batch.total {
            return note(
                &format!("{}  {}/{}", t.loading, batch.checked, batch.total),
                l,
            );
        }
        let mut status = format!("{}  {}/{}", t.covers_saved, batch.saved, batch.total);
        if batch.failed > 0 {
            status.push_str(&format!(" · {}  {}", t.covers_error, batch.failed));
        }
        body = body.child(note(&status, l));
    }
    if s.library_ids().any(|i| missing(s, i)) {
        body = body
            .child(action("download-missing", t.missing_covers, l).on_press(State::fetch_missing))
            .child(note(t.missing_hint, l));
    }
    body
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_artwork_requires_matching_artist_title_and_known_album() {
        let item = Release {
            artist: "Luce".into(),
            title: "Apertura".into(),
            album: "Sessions".into(),
            url: String::new(),
        };
        assert!(matches_track(&item, "LUCE", " Apertura ", None));
        assert!(matches_track(&item, "Luce", "Apertura", Some("sessions")));
        assert!(!matches_track(&item, "Luce", "Apertura", Some("Live")));
        assert!(!matches_track(&item, "Luce", "Apertura (Live)", None));
        assert!(!matches_track(&item, "Echo", "Apertura", None));
    }
}

//! Optional Android MediaStore scan. Use the rows as the first catalog.
//! No file opens, filesystem probes or cover decodes before the commit.
use super::*;
use std::collections::HashSet;

#[cfg(target_os = "android")]
pub(super) fn choose(s: &mut State, tx: &mut Tx) {
    use girabrani_platform::folder;
    if s.pages.import.busy() {
        return;
    }
    let Some(handle) = s.handle.clone() else {
        return;
    };
    let job = s.pages.import.picker(tx);
    let scan = job.clone();
    if !folder::choose_device(
        move || scan.advance(0),
        move |result| match result {
            Ok(Some(scan)) if scan.unchanged => handle.update(move |s, _| {
                if s.pages.import.owns(&job) && job.close() {
                    s.pages.import = Progress::UpToDate;
                }
            }),
            Ok(Some(scan)) => {
                let start = local_count();
                let mut prefs = Prefs::open("dev.cmdrchara.girabrani");
                let tracks = scan.tracks.into_iter().map(|row| {
                    let mut track = unread(row.relative);
                    track.document = Some(folder::linked_document(row.uri));
                    if !row.title.trim().is_empty() {
                        track.title = row.title;
                    }
                    if !row.artist.trim().is_empty() {
                        track.artist = row.artist;
                    }
                    track.album = (!row.album.trim().is_empty()).then_some(row.album);
                    track.duration_ms = row.duration_ms;
                    track
                });
                let result = index(&mut prefs, start, tracks, &job);
                if result.is_ok() {
                    if start != 0 {
                        art::retry_device_previews();
                    }
                    folder::remember_device(scan.stamp);
                }
                deliver(handle, job, start, result);
            }
            other => handle.update(move |s, _| {
                if s.pages.import.owns(&job) {
                    s.pages.import = match other {
                        Ok(_) => Progress::Idle,
                        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
                            Progress::PermissionDenied
                        }
                        Err(_) => Progress::Failed,
                    };
                }
            }),
        },
    ) {
        s.pages.import = Progress::Failed;
    }
}

// Compare only exact ExternalStorageProvider document identities. This is
// never used to open a path, construct a grant or guess a cloud provider ID.
pub(super) fn storage_id(uri: &str) -> Option<String> {
    let (_, encoded) = uri
        .strip_prefix("content://com.android.externalstorage.documents/tree/")?
        .split_once("/document/")?;
    let mut bytes = encoded.bytes();
    let mut id = Vec::with_capacity(encoded.len());
    while let Some(c) = bytes.next() {
        id.push(if c == b'%' {
            let hi = char::from(bytes.next()?).to_digit(16)?;
            let lo = char::from(bytes.next()?).to_digit(16)?;
            (hi * 16 + lo) as u8
        } else {
            c
        });
    }
    let id = String::from_utf8(id).ok()?;
    let (volume, path) = id.split_once(':')?;
    Some(format!("{}:{path}", volume.to_ascii_lowercase()))
}

fn media_volume(uri: &str) -> Option<&str> {
    let (volume, id) = uri
        .strip_prefix("content://media/")?
        .split_once("/audio/media/")?;
    if volume.is_empty()
        || !volume
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
        || id.parse::<u64>().is_err()
    {
        return None;
    }
    Some(if volume == "external_primary" {
        "primary"
    } else {
        volume
    })
}

// Keep the original relative path intact across volumes. These names are
// virtual and never opened on disk. A suffix on the file itself would make
// it impossible to match a later folder selection unambiguously.
fn source_root(uri: &str) -> Option<String> {
    Some(format!(
        ".media/{}/{}/",
        media_volume(uri)?,
        uri.rsplit('/').next()?
    ))
}

pub(super) fn aliases(names: &[String], links: &Links) -> Vec<(String, usize)> {
    links
        .iter()
        .filter_map(|(id, uri, ..)| {
            let relative = names.get(*id)?.strip_prefix(&source_root(uri)?)?;
            Some((format!("{}:{relative}", media_volume(uri)?), *id))
        })
        .collect()
}

fn index(
    prefs: &mut Prefs,
    start: usize,
    tracks: impl ExactSizeIterator<Item = LocalTrack>,
    job: &Job,
) -> io::Result<Imported> {
    let root = directory(prefs)?;
    let (mut names, mut links) = manifest(prefs)?;
    if names.len() != start {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let audio_files = tracks.len();
    let mut known: HashSet<_> = names.iter().cloned().collect();
    let mut seen: HashSet<_> = links.iter().map(|(_, uri, ..)| uri.clone()).collect();
    let external: HashSet<_> = seen.iter().filter_map(|uri| storage_id(uri)).collect();
    let mut batch = Vec::new();
    for (i, mut track) in tracks.enumerate() {
        job.file(i + 1, audio_files, &track.title)?;
        let Some(doc) = &track.document else { continue };
        let Some(volume) = media_volume(&doc.uri) else {
            continue;
        };
        let Some(relative) = track.path.to_str().filter(|name| valid_name(name)) else {
            continue;
        };
        if !seen.insert(doc.uri.clone())
            || (!external.is_empty() && external.contains(&format!("{volume}:{relative}")))
        {
            continue;
        }
        let name = format!("{}{relative}", source_root(&doc.uri).unwrap());
        if !known.insert(name.clone()) {
            continue;
        }
        track.path = root.join(&name);
        links.push((
            names.len(),
            doc.uri.clone(),
            track.title.clone(),
            track.artist.clone(),
            track.duration_ms,
        ));
        names.push(name);
        batch.push((track, None));
    }
    if !job.close() {
        return Err(io::ErrorKind::Interrupted.into());
    }
    if !batch.is_empty() {
        prefs
            .set(LINKED_MANIFEST, &(names, links))
            .map_err(io::Error::other)?;
    }
    Ok(Imported {
        skipped: audio_files - batch.len(),
        audio_files,
        batch,
        lists: Vec::new(),
        prefetch: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn linked(uri: String) -> LinkedDocument {
        LinkedDocument {
            uri,
            open: |_| panic!("device scan must not open audio"),
        }
    }
    fn song(path: &str, volume: &str, id: usize) -> LocalTrack {
        let mut track = unread(path.into());
        track.document = Some(linked(format!("content://media/{volume}/audio/media/{id}")));
        track.artist = "Test".into();
        track.duration_ms = 9_000;
        track
    }

    #[test]
    fn device_scan_keeps_slots_across_volumes_and_skips_existing_folder_links() {
        let root = std::env::temp_dir().join(format!("girabrani-device-{}", std::process::id()));
        let mut prefs = Prefs::at(root.join("prefs.json"));
        let uri = "content://com.android.externalstorage.documents/tree/primary%3AMusic/document/primary%3AMusic%2FCaff%C3%A8.mp3";
        prefs
            .set(
                LINKED_MANIFEST,
                &(
                    vec!["Caffè.mp3"],
                    vec![(0usize, uri, "Caffè", "Test", 8000u32)],
                ),
            )
            .unwrap();
        for start in [1, 3] {
            let rows = [
                song("Music/Caffè.mp3", "external_primary", 1),
                song("Music/B.mp3", "external_primary", 2),
                song("Music/B.mp3", "external_primary", 2),
                song("Music/B.mp3", "abcd-1234", 2),
                song("../escape.mp3", "external_primary", 3),
            ];
            let result = index(&mut prefs, start, rows.into_iter(), &Job::new()).unwrap();
            assert_eq!(result.batch.len(), 3 - start);
            assert_eq!(result.skipped, 2 + start);
        }
        let tracks = restore_tracks(&prefs, linked).unwrap().tracks;
        assert_eq!(tracks.len(), 3);
        assert!(tracks[2].path.ends_with("Music/B.mp3"));
        assert_ne!(tracks[2].path, tracks[1].path);
        let (names, links) = manifest(&prefs).unwrap();
        let by_document = aliases(&names, &links);
        assert_eq!(
            by_document,
            [
                ("primary:Music/B.mp3".to_owned(), 1),
                ("abcd-1234:Music/B.mp3".to_owned(), 2)
            ]
        );
        assert_eq!(tracks[2].duration_ms, 9000);
        assert_eq!(tracks[1].artist, "Test");
        assert!(!root.join("Music").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn large_index_adds_only_new_rows_without_opening_any_audio() {
        let root =
            std::env::temp_dir().join(format!("girabrani-large-device-{}", std::process::id()));
        let path = root.join("prefs.json");
        let rows = |count: usize| {
            (0..count).map(|i| song(&format!("Music/Track-{i}.mp3"), "external_primary", i + 1))
        };
        let initial = index(&mut Prefs::at(&path), 0, rows(50_000), &Job::new()).unwrap();
        assert_eq!(initial.batch.len(), 50_000);
        drop(initial);
        let added = index(&mut Prefs::at(&path), 50_000, rows(50_100), &Job::new()).unwrap();
        assert_eq!(added.batch.len(), 100);
        assert_eq!(added.skipped, 50_000);
        assert_eq!(added.batch[0].0.title, "Track-50000");
        assert_eq!(manifest(&Prefs::at(&path)).unwrap().0.len(), 50_100);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn cancelled_device_scan_leaves_the_manifest_untouched() {
        let mut prefs = Prefs::at(
            std::env::temp_dir().join(format!("device-cancel-{}.json", std::process::id())),
        );
        let job = Job::new();
        job.close();
        let tracks = std::iter::once(song("Live.mp3", "external_primary", 1));
        assert!(index(&mut prefs, 0, tracks, &job).is_err());
        assert!(!prefs.contains(LINKED_MANIFEST));
    }
}

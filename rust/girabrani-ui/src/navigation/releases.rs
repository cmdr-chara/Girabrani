//! Divide the latest local albums between the two Home shelves.
use super::{HomeStamp, State};
use crate::library::{Page, album_key};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
struct Album {
    artist: &'static str,
    title: &'static str,
}

fn tagged(i: usize) -> Option<Album> {
    let track = girabrani_library::local_track(i)?;
    let artist = track
        .album_artist
        .as_deref()
        .unwrap_or(&track.artist)
        .trim();
    let title = track.album.as_deref()?.trim();
    // Keep folder-only releases in the general shelf.
    (!matches!(artist, "" | "—") && !matches!(title, "" | "—")).then_some(Album { artist, title })
}

pub(super) fn latest(
    s: &State,
    visible: &[usize],
    stamp: &HomeStamp,
    pins: &[Page],
) -> (Vec<usize>, Vec<usize>) {
    let count = girabrani_library::local_count();
    let mut latest = Vec::new();
    let mut candidates = Vec::new();
    let mut seen = HashSet::new();
    // Local IDs follow import order, independently of the sort in Library.
    for &i in visible.iter().rev() {
        if i >= count || !seen.insert(album_key(i)) {
            continue;
        }
        if stamp.personalize_albums
            && let Some(album) = tagged(i)
        {
            // Copies in separate folders can have different library keys.
            if candidates.iter().any(|&(_, other)| album == other) {
                continue;
            }
            candidates.push((i, album));
        }
        latest.push(i);
        if latest.len() == 12 {
            break;
        }
    }
    if candidates.len() < 2 {
        return (latest, Vec::new());
    }
    let history = visible.iter().copied().filter(|&i| {
        (stamp.favorites.is_some() && s.favorites[i])
            || (stamp.recent.is_some() && s.play_counts[i] > 0)
    });
    let picks = recommendations(
        &candidates,
        pins,
        history.map(|i| (s.catalog.artist(i), tagged(i))),
    );
    latest.retain(|i| !picks.contains(i));
    (latest, picks)
}

fn recommendations(
    recent: &[(usize, Album)],
    pins: &[Page],
    history: impl Iterator<Item = (&'static str, Option<Album>)>,
) -> Vec<usize> {
    // Both maps are limited to the twelve candidates even for long histories.
    let mut familiar: HashMap<_, _> = recent
        .iter()
        .map(|(_, album)| (album.artist, false))
        .collect();
    let mut unseen: HashSet<_> = recent.iter().map(|&(_, album)| album).collect();
    let mut remember = |artist: &str| {
        if let Some(known) = familiar.get_mut(artist.trim()) {
            *known = true;
        }
    };
    for &page in pins {
        if let Page::Artist(name) | Page::AlbumArtist(name) = page {
            remember(name);
        }
    }
    for (artist, album) in history {
        remember(artist);
        if let Some(album) = album {
            remember(album.artist);
            unseen.remove(&album);
        }
    }
    // Newest record by each artist first, then their second, in import order.
    let mut rounds = HashMap::new();
    let mut picks = Vec::new();
    for &(id, album) in recent {
        if familiar[album.artist] && unseen.remove(&album) {
            let round = rounds.entry(album.artist).or_insert(0);
            picks.push((*round, id));
            *round += 1;
        }
    }
    if picks.len() < 2 {
        return Vec::new();
    }
    picks.sort_by_key(|&(round, _)| round);
    picks.into_iter().map(|(_, id)| id).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_albums_rotate_artists_and_exclude_known_records_and_duplicates() {
        let album = |artist, title| Album { artist, title };
        let recent = [
            (9, album("Luce", "Sera")),
            (8, album("Luce", "Alba")),
            (7, album("Luce", "Sera")),
            (6, album("Vela", "Alba")),
            (5, album("Vela", "Mare")),
            (4, album("Altro", "Nuovo")),
        ];
        let history = [("Ospite", Some(album("Vela", "Mare")))];
        assert_eq!(
            recommendations(&recent, &[Page::Artist("Luce")], history.into_iter()),
            [9, 6, 8]
        );
        assert!(recommendations(&recent, &[], history.into_iter()).is_empty());
        assert!(recommendations(&recent, &[], std::iter::empty()).is_empty());
    }
}

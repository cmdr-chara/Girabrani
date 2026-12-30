//! A local station is a short, explicit queue. Keep its order separate from
//! later queue edits so returning to it never regenerates the recommendations.
use crate::State;
use std::cmp::Reverse;
use std::collections::BTreeSet;

pub(super) const ICON: rune::Icon = rune::Icon {
    name: "station",
    view: 24.,
    body: r#"<circle cx="12" cy="12" r="2.5" fill="currentColor"/><path fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" d="M8 7.5a6 6 0 0 0 0 9M16 7.5a6 6 0 0 1 0 9M5 5a10 10 0 0 0 0 14M19 5a10 10 0 0 1 0 14"/>"#,
};

pub(super) const LIMIT: usize = 10;

#[test]
fn radio_alternates_artists_and_respects_filters_and_play_counts() {
    let mut s = State {
        catalog: crate::Catalog::album(),
        ..Default::default()
    };
    s.play_counts[0] = 5;
    let tracks = s.radio_tracks(6);
    // 0 and 2 share an artist and album. Only 2 is unplayed.
    assert_eq!(tracks[..2], [6, 2]);
    assert!(
        tracks
            .windows(2)
            .all(|pair| s.catalog.artist(pair[0]) != s.catalog.artist(pair[1]))
    );
    assert_eq!(tracks.len(), 8);
    assert_eq!(tracks.iter().collect::<BTreeSet<_>>().len(), tracks.len());
    s.radio.less.insert("Luce".to_owned());
    assert!(
        s.radio_tracks(6)
            .iter()
            .all(|&i| s.catalog.artist(i) != "Luce")
    );
    s.settings.filter.minimum_rating = 5;
    s.ratings[6] = 5;
    assert_eq!(s.radio_tracks(6), [6]);
    s.radio.station = Some((vec![1], 1));
    s.start_radio(6);
    assert_eq!(s.radio.station, Some((vec![1], 1)));
}

#[derive(Default)]
pub(super) struct Radio {
    pub station: Option<(Vec<usize>, usize)>,
    pub less: BTreeSet<String>,
    pub revision: u64,
    pub undo: Option<(String, f64)>,
}

impl State {
    pub(super) fn toggle_suggestions(&mut self, i: usize, tx: &mut rune::Tx) {
        let artist = self.catalog.artist(i);
        self.radio.undo = None;
        if !self.radio.less.remove(artist) {
            self.radio.less.insert(artist.to_owned());
            let until = tx.clock() + 8.;
            self.radio.undo = Some((artist.to_owned(), until));
            tx.wake_at(until);
            tx.focus("undo-artist", true);
        }
        self.radio.revision = girabrani_library::next_revision();
        self.save_settings();
    }

    pub(super) fn expire_undo(&mut self, now: f64) -> bool {
        if self
            .radio
            .undo
            .as_ref()
            .is_some_and(|(_, until)| now >= *until)
        {
            self.radio.undo = None;
            return true;
        }
        false
    }

    pub(super) fn suggest(&self, i: usize) -> bool {
        !self.radio.less.contains(self.catalog.artist(i))
    }

    fn radio_tracks(&self, seed: usize) -> Vec<usize> {
        let affinity = self.affinity(seed);
        let mut candidates: Vec<_> = self
            .library_ids()
            .filter(|&i| i != seed && self.suggest(i))
            .map(|i| (i, affinity(i)))
            .collect();
        let mut tracks = vec![seed];
        let mut previous = self.catalog.artist_index(seed);
        // When only one artist matches, interleave their tracks with unplayed
        // songs from the wider library instead of playing the album straight.
        while tracks.len() < LIMIT {
            let best = candidates
                .iter()
                .enumerate()
                .min_by_key(|&(_, &(i, score))| {
                    (
                        self.catalog.artist_index(i) == previous,
                        score == 0,
                        self.play_counts[i],
                        Reverse(score),
                        i,
                    )
                });
            let Some((at, _)) = best else { break };
            let (i, _) = candidates.swap_remove(at);
            tracks.push(i);
            previous = self.catalog.artist_index(i);
        }
        tracks
    }

    pub(super) fn start_radio(&mut self, seed: usize) {
        let tracks = self.radio_tracks(seed);
        if self.start_collection(tracks, seed, true, None) {
            self.player.queue_playlist = None;
            if !self.settings.private_session {
                self.radio.station = Some((self.queue.clone(), seed));
                self.radio.revision = girabrani_library::next_revision();
            }
            self.save_settings();
        }
    }

    pub(super) fn resume_radio(&mut self) {
        let Some((tracks, current)) = &self.radio.station else {
            return;
        };
        let visible: Vec<_> = tracks
            .iter()
            .copied()
            .filter(|&i| i < self.catalog.tracks().len() && self.visible_in_library(i))
            .collect();
        let Some(&seed) = visible.first() else { return };
        let index = if visible.contains(current) {
            *current
        } else {
            seed
        };
        if self.queue == visible && self.selected == index {
            self.request(index, true);
        } else if self.start_collection(visible, index, true, None) {
            self.player.queue_playlist = None;
            self.save_settings();
        }
    }
}

pub(super) fn undo(
    s: &State,
    l: crate::Layout,
    t: &crate::strings::Strings,
    width: f32,
) -> Option<rune::El> {
    let (artist, _) = s.radio.undo.as_ref()?;
    Some(
        rune::row()
            .key("undo-artist")
            .w(width)
            .center_y()
            .px(16.)
            .gap(12.)
            .h(52. * l.scale.max(1.))
            .radius(16.)
            .fill(l.surface())
            .shadow(6., 20., rune::Color::BLACK.alpha(0.24))
            .role("button")
            .label(format!("{artist}, {}", t.undo))
            .focusable(true)
            .tab_always(true)
            .press_on_return()
            .child(
                l.home_label(artist, 15., 550., l.primary)
                    .grow(1.)
                    .min_w(0.)
                    .truncate(),
            )
            .child(l.home_label(t.undo, 15., 650., l.accent))
            .on_press(|s: &mut State| {
                if let Some((artist, _)) = s.radio.undo.take() {
                    s.radio.less.remove(&artist);
                    s.radio.revision = girabrani_library::next_revision();
                    s.save_settings();
                }
            }),
    )
}

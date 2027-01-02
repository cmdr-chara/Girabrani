//! Local songs can be copied into a manual playlist without changing playback.
use super::{El, Layout, State, art, el, icon, pages};
use rune::{DragPayload, PayloadHoverPhase};

struct Song {
    id: usize,
    catalog: u64,
}

#[derive(Default)]
pub(super) struct Feedback {
    mounted: bool,
    hover: Option<(usize, bool)>,
    added: Option<(usize, f64)>,
}

impl Feedback {
    pub(super) fn expire(&mut self, now: f64) -> bool {
        if self.added.is_some_and(|(_, due)| now >= due) {
            self.added = None;
            return true;
        }
        false
    }
}

pub(super) fn viewport(lists: El) -> El {
    lists
        .on_mount(|s: &mut State, tx| {
            s.sidebar.playlist_drop.mounted = true;
            tx.live_only();
        })
        .on_unmount(|s: &mut State, tx| {
            s.sidebar.playlist_drop = Feedback::default();
            tx.live_only();
        })
}

pub(crate) fn source(item: El, id: usize) -> El {
    item.on_drag_payload(move |s: &State| {
        if !s.sidebar.playlist_drop.mounted
            || id >= s.catalog.tracks().len()
            || !s.pages.lists.iter().any(|p| p.rule.is_none())
        {
            return None;
        }
        Some(DragPayload::new(Song {
            id,
            catalog: s.catalog.revision(),
        }))
    })
    .drag_threshold(8.)
    .drag_preview(move |s: &State| {
        el().size(48., 48.)
            .radius(8.)
            .pixels(art::sleeve(s.cover_id(id)))
    })
    .on_payload_drag_end(|s: &mut State, _, _| s.sidebar.playlist_drop.hover = None)
}

pub(super) fn target(s: &State, l: Layout, item: El, index: usize) -> El {
    if s.pages.lists[index].rule.is_some() {
        return item;
    }
    let feedback = &s.sidebar.playlist_drop;
    let hovering = feedback.hover.filter(|&(i, _)| i == index);
    let added = feedback.added.is_some_and(|(i, _)| i == index);
    let item = if hovering.is_some() || added {
        let present = hovering.map_or(added, |(_, present)| present);
        let symbol = if present {
            &crate::look::CHECK
        } else {
            &pages::ADD
        };
        item.fill(l.accent.alpha(0.20))
            .child(icon(symbol, 18.).color(l.accent).shrink_by(0.).inert())
    } else {
        item
    };
    item.accepts_payload(move |s: &State, p| {
        p.downcast_ref::<Song>().is_some_and(|song| {
            song.catalog == s.catalog.revision()
                && song.id < s.catalog.tracks().len()
                && s.pages.lists.get(index).is_some_and(|p| p.rule.is_none())
        })
    })
    .on_payload_hover(move |s: &mut State, event, tx| {
        let feedback = &mut s.sidebar.playlist_drop;
        match event.phase() {
            PayloadHoverPhase::Enter => {
                if let Some(song) = event.payload().downcast_ref::<Song>() {
                    feedback.hover = Some((index, s.pages.lists[index].tracks.contains(&song.id)));
                }
            }
            PayloadHoverPhase::Leave if feedback.hover.is_some_and(|(i, _)| i == index) => {
                feedback.hover = None;
            }
            _ => tx.live_only(),
        }
    })
    .on_payload_drop_as(move |s: &mut State, song: &Song, _, tx| {
        if song.catalog == s.catalog.revision() && s.append_to_playlist(index, &[song.id]) {
            let due = tx.clock() + 1.4;
            s.sidebar.playlist_drop.added = Some((index, due));
            tx.wake_at(due);
        }
    })
}

#[cfg(test)]
mod tests {
    use crate::{State, tests::album_runtime};
    use girabrani_library::{Playlist, Rule};

    fn drag(rt: &mut rune::Runtime<State>, target: usize) {
        let (x, y) = rt.find(&rt.state.catalog.tracks()[1].key).unwrap();
        let (end, bottom) = rt.find(&format!("desktop-list-{target}")).unwrap();
        rt.pointer_down(x, y);
        rt.pointer_move(x - 24., y);
        rt.frame(0.016);
        rt.pointer_move(end, bottom);
        rt.frame(0.016);
        rt.pointer_up(end, bottom);
        rt.frame(0.016);
        assert!(rt.panic_report().is_none());
    }

    #[test]
    fn a_cancelled_drag_and_a_drop_at_the_end_of_a_long_sidebar() {
        let mut rt = album_runtime(1360., 820., 1.);
        rt.update(|s, _| {
            s.collection = crate::library::Page::Songs;
            s.query = Default::default();
            s.pages.lists = (0..1000)
                .map(|i| Playlist {
                    name: format!("Playlist {i}"),
                    ..Default::default()
                })
                .collect();
        });
        rt.frame(0.016);
        rt.update(|_, tx| tx.scroll_to_instant("desktop-playlists", 0., 60_000.));
        rt.frame(0.016);
        let (x, y) = rt.find(&rt.state.catalog.tracks()[1].key).unwrap();
        let (end, bottom) = rt.find("desktop-list-999").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_move(x - 24., y);
        rt.frame(0.016);
        rt.pointer_move(end, bottom);
        rt.frame(0.016);
        assert_eq!(rt.state.sidebar.playlist_drop.hover, Some((999, false)));
        rt.pointer_move(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.016);
        assert!(rt.state.sidebar.playlist_drop.hover.is_none());
        assert!(
            rt.state
                .pages
                .lists
                .iter()
                .all(|list| list.tracks.is_empty())
        );
        drag(&mut rt, 999);
        assert_eq!(rt.state.pages.lists[999].tracks, [1]);
        assert!(rt.find("desktop-list-0").is_none());
        let feedback = &mut rt.state.sidebar.playlist_drop;
        let (_, due) = feedback.added.unwrap();
        assert!(!feedback.expire(due - 0.1));
        assert!(feedback.expire(due));
        assert!(feedback.added.is_none());
    }

    #[test]
    fn sidebar_drops_copy_once_without_playing_or_opening_the_list() {
        let mut rt = album_runtime(1440., 900., 1.);
        rt.update(|s, _| {
            s.collection = crate::library::Page::Songs;
            s.query = Default::default();
            s.pages.lists = vec![
                Playlist {
                    name: "Mix".into(),
                    tracks: vec![3],
                    ..Default::default()
                },
                Playlist {
                    name: "Smart".into(),
                    rule: Some(Rule::Favorites),
                    ..Default::default()
                },
            ];
            s.set_queue(vec![2, 1, 0]);
        });
        rt.frame(0.016);
        drag(&mut rt, 0);
        assert_eq!(rt.state.pages.lists[0].tracks, [3, 1]);
        assert!(rt.state.sidebar.playlist_drop.hover.is_none());
        assert!(rt.state.sidebar.playlist_drop.added.is_some());
        drag(&mut rt, 0);
        drag(&mut rt, 1);
        assert_eq!(rt.state.pages.lists[0].tracks, [3, 1]);
        assert!(rt.state.pages.lists[1].tracks.is_empty());
        assert_eq!(rt.state.pages.current(), None);
        assert_eq!(rt.state.queue, [2, 1, 0]);
        assert!(!rt.state.player.has_session);
    }
}

//! Pick a song without navigating away from the player or replacing its queue.
use crate::{Layout, State, library, navigation, settings, strings::Strings};
use rune::{El, ScrollSpec, TextEdit, Tx, col, el, row};

const FIELD: &str = "queue-library-search";
pub(crate) const RESULTS: &str = "queue-library-results";

#[derive(Default)]
pub(crate) struct Finder {
    pub(crate) query: TextEdit,
    cursor: Option<(u64, usize)>,
}

pub(crate) fn button(l: Layout, t: &Strings, key: &'static str) -> El {
    let button = l
        .queue_action(key.into(), &navigation::SEARCH)
        .role("button")
        .focusable(true)
        .press_on_return()
        .label(t.find_song)
        .help(t.find_song)
        .hover_fill(l.primary.alpha(0.08))
        .on_press(open);
    #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
    let button = {
        let shortcut = if cfg!(target_os = "macos") {
            "⌘K"
        } else {
            "Ctrl+K"
        };
        button.shortcut_hint(shortcut).help_keys([shortcut])
    };
    button
}

pub(crate) fn open(s: &mut State, tx: &mut Tx) {
    s.player.finder.get_or_insert_default();
    tx.focus(FIELD, false);
}

fn close(s: &mut State, tx: &mut Tx) {
    s.player.finder = None;
    tx.blur();
}

fn choose(s: &mut State, tx: &mut Tx, id: usize, next: bool) {
    if s.player.finder.is_none() || id >= s.catalog.tracks().len() {
        return;
    }
    if next {
        if id == s.selected {
            return;
        }
        s.insert_next(&[id]);
    } else if !s.play_from_queue_search(id) {
        return;
    }
    // Reveal the change. Cancelling instead remounts the previous scroll position.
    s.player.queue_scroll = 0.;
    s.desktop_queue_offset = 0.;
    close(s, tx);
}

#[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
pub(crate) fn key(s: &mut State, event: &rune::KeyEvent, tx: &mut Tx) -> bool {
    use rune::{Key, Mods};
    let Some(find) = &s.player.finder else {
        return false;
    };
    if find.query.is_composing() {
        return false;
    }
    let plain = event.mods == Mods::default();
    if plain && event.key == Key::Escape {
        close(s, tx);
        return true;
    }
    if tx.focused() != Some(FIELD) {
        return false;
    }
    let next = event.key == Key::Enter && event.mods.shift && !event.mods.cmd && !event.mods.alt;
    if !next && !(plain && matches!(event.key, Key::Up | Key::Down)) {
        return false;
    }
    let ids = s.matching_rows(&find.query.text);
    if ids.is_empty() {
        return true;
    }
    let cursor = find.selection(ids.len());
    if next {
        if let Some(at) = cursor {
            choose(s, tx, ids[at], true);
        }
    } else {
        let at = match (event.key == Key::Up, cursor) {
            (true, Some(i)) => i.saturating_sub(1),
            (false, Some(i)) => (i + 1).min(ids.len() - 1),
            (_, None) => 0,
        };
        let revision = find.query.content_revision();
        if let Some(find) = &mut s.player.finder {
            find.cursor = Some((revision, at));
        }
        tx.scroll_into_view_in(RESULTS, format!("item-{}", ids[at]));
    }
    true
}

impl Finder {
    fn selection(&self, count: usize) -> Option<usize> {
        self.cursor
            .filter(|&(rev, i)| rev == self.query.content_revision() && i < count)
            .map(|(_, i)| i)
            .or_else(|| (count > 0 && !self.query.text.trim().is_empty()).then_some(0))
    }

    fn search_bar(&self, l: Layout, t: &Strings, width: f32) -> El {
        let field = rune::text_input(&self.query, l.search_font())
            .key(FIELD)
            .label(t.find_song)
            .single_line()
            .color(l.primary)
            .placeholder(
                if width > 100. + 126. * l.scale {
                    t.find_song
                } else {
                    t.search_short
                },
                l.secondary,
            )
            .on_edit_opt(|s: &mut State| s.player.finder.as_mut().map(|f| &mut f.query))
            .on_submit(|s: &mut State, tx: &mut Tx| {
                let Some(find) = &s.player.finder else { return };
                let ids = s.matching_rows(&find.query.text);
                if let Some(i) = find.selection(ids.len()) {
                    choose(s, tx, ids[i], false);
                } else {
                    tx.blur();
                }
            });
        let close_button = l
            .queue_action("queue-find-close".into(), &settings::CLOSE)
            .role("button")
            .focusable(true)
            .press_on_return()
            .label(t.close)
            .help(t.close)
            .hover_fill(l.primary.alpha(0.08))
            .on_press(close);
        row()
            .w_full()
            .center_y()
            .shrink_by(0.)
            .child(l.search_field(field).grow(1.).min_w(0.))
            .child(close_button)
    }

    pub(crate) fn view(
        &self,
        s: &State,
        l: Layout,
        t: &'static Strings,
        [width, room]: [f32; 2],
    ) -> El {
        let ids = s.matching_rows(&self.query.text);
        let selected = self.selection(ids.len());
        let roomy = room >= 218. * l.scale.max(1.);
        let mut panel = col()
            .key("queue-finder")
            .w_full()
            .min_h(0.)
            .pt(if roomy && s.player.open { 10. } else { 0. })
            .gap(6.)
            .child(self.search_bar(l, t, width));
        let next = if room >= 345. * l.scale.max(1.) {
            crate::player::upcoming(s, l, t).map(|button| button.mt(0.).shrink_by(0.))
        } else {
            None
        };
        if ids.is_empty() {
            return panel
                .child(
                    l.home_label(t.empty, 15., 500., l.secondary)
                        .key("queue-find-empty")
                        .pt(14.)
                        .self_center()
                        .truncate(),
                )
                .child(el().grow(1.))
                .children(next);
        }
        if roomy {
            let count = library::song_count(ids.len(), t);
            panel = panel.child(
                row()
                    .w_full()
                    .center_y()
                    .px(7.)
                    .pt(6.)
                    .pb(2.)
                    .gap(6.)
                    .child(
                        l.home_label(&count, 14., 600., l.primary)
                            .grow(1.)
                            .min_w(0.)
                            .truncate(),
                    )
                    .children(
                        (width > 218. * l.scale)
                            .then(|| l.home_label(t.next_up, 12.5, 500., l.secondary)),
                    ),
            );
        }
        let height = (50. * l.scale).max(50.);
        // Reset only the results on text changes. The input keeps its IME and focus.
        let list = col()
            .key(RESULTS)
            .w_full()
            .grow(1.)
            .min_h(0.)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .scroll_edge_fade(9.);
        let list = library::track_rows(s, list, ids, height, move |list, s, at, ids| {
            list.child(result(s, l, t, ids[at], height, selected == Some(at)))
        });
        panel
            .child(
                col()
                    .key(format!("matches-{}", self.query.content_revision()))
                    .transition(rune::Transition::none())
                    .w_full()
                    .grow(1.)
                    .min_h(0.)
                    .child(list),
            )
            .children(next)
    }
}

fn result(s: &State, l: Layout, t: &Strings, id: usize, height: f32, selected: bool) -> El {
    let song = &s.catalog.tracks()[id].title;
    let artist = s.playback_credit(id);
    let playing = id == s.selected;
    let color = if playing { l.accent } else { l.primary };
    let words = col()
        .min_w(0.)
        .grow(1.)
        .gap(2.)
        .child(l.home_label(song, 15., 560., color).truncate())
        .child(l.home_label(artist, 13., 440., l.secondary).truncate());
    let play = row()
        .key(format!("queue-play-{id}"))
        .min_w(0.)
        .grow(1.)
        .h_full()
        .center_y()
        .gap(10.)
        .pl(6.)
        .role("button")
        .label(format!("{} · {song}, {artist}", t.play))
        .focusable(true)
        .press_on_return()
        .help(t.play)
        .on_press(move |s: &mut State, tx: &mut Tx| choose(s, tx, id, false))
        .child(l.heard_record(s.cover_id(id), (38. * l.scale).clamp(36., 60.)))
        .child(words);
    let next = (!playing).then(|| {
        super::track_action(s, l, t, id, false)
            .key(format!("queue-next-{id}"))
            .on_press(move |s: &mut State, tx: &mut Tx| choose(s, tx, id, true))
    });
    let item = row()
        .key(format!("item-{id}"))
        .w_full()
        .h(height)
        .center_y()
        .radius(12.)
        .hover_fill(l.primary.alpha(0.07))
        .child(play)
        .children(next);
    if selected {
        item.fill(l.accent.alpha(0.13))
    } else {
        item
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Style,
        tests::{album_runtime, tap},
    };
    use girabrani_platform::Status;

    #[test]
    fn listening_transitions_keep_the_song_and_controls_in_place() {
        for width in [393., 1360.] {
            let mut rt = album_runtime(width, 852., 1.);
            rt.set_system_reduced_motion(false);
            rt.update(move |s, tx| {
                tx.instant();
                s.style = Style::Liquid;
                s.sync_playback(1, Status::Paused, 8_000);
                s.lyrics[1].replace(girabrani_lyrics::read_document(
                    b"[00:00]One\n[00:04]Two\n[00:09]Three".as_slice(),
                ));
                if width < 600. {
                    s.player.queue_scene();
                }
            });
            let (fixed, actions) = if width < 600. {
                (
                    ["panel-art", "player-play"],
                    ["lyrics", "queue", "queue-find", "queue-find-close"],
                )
            } else {
                (
                    ["desktop-current", "desktop-dock"],
                    [
                        "desktop-show-lyrics",
                        "desktop-show-queue",
                        "desktop-find-song",
                        "queue-find-close",
                    ],
                )
            };
            rt.frame(0.);
            rt.frame(0.5);
            let initial = fixed.map(|key| rt.presented(key).unwrap().0);
            for action in actions {
                tap(&mut rt, action);
                // Sample the first frame, mid-transition and after settling.
                for dt in [1. / 120., 0.04, 0.04, 0.06, 0.1] {
                    rt.frame(dt);
                    for (key, rect) in fixed.into_iter().zip(initial) {
                        let (now, opacity) = rt.presented(key).unwrap();
                        assert!(
                            now.iter().zip(rect).all(|(a, b)| (a - b).abs() < 1.),
                            "{action} moved {key} {rect:?} -> {now:?}"
                        );
                        assert!(opacity > 0.97, "{action} faded {key} to {opacity}");
                    }
                }
            }
        }
    }

    #[test]
    fn queue_finder_plays_next_without_skipping_or_duplicating() {
        for width in [393., 1360.] {
            let mut rt = album_runtime(width, 852., 1.);
            rt.update(move |s, _| {
                s.sync_playback(1, Status::Paused, 8_000);
                s.replace_queue(vec![1, 5, 6, 2]);
                s.additions = vec![5];
                if width < 600. {
                    s.player.queue_scene();
                }
            });
            rt.frame(0.016);
            let button = if width < 600. {
                "queue-find"
            } else {
                "desktop-find-song"
            };
            tap(&mut rt, button);
            assert!(rt.ime_area().is_some());
            assert!(rt.find("queue-next-1").is_none());
            tap(&mut rt, "queue-next-2");
            assert_eq!(rt.state.queue, [1, 2, 5, 6]);
            assert_eq!(rt.state.additions, [5]);
            assert!(rt.state.placed.contains(&2));
            assert_eq!(rt.state.selected, 1);
            assert_eq!(rt.state.player.elapsed(), 8_000);
            assert!(rt.state.player.finder.is_none());
            tap(&mut rt, button);
            tap(&mut rt, "queue-next-0");
            assert_eq!(rt.state.queue, [1, 0, 2, 5, 6]);
        }
    }

    #[test]
    fn queue_finder_cancel_and_rejected_play_leave_the_order_untouched() {
        let mut rt = album_runtime(393., 852., 1.);
        rt.update(|s, _| {
            s.sync_playback(1, Status::Paused, 8_000);
            s.replace_queue(vec![1, 5, 4]);
            s.before_shuffle = Some(vec![1, 4, 5]);
            s.additions = vec![5];
            s.player.queue_scene();
        });
        rt.frame(0.016);
        tap(&mut rt, "queue-find");
        tap(&mut rt, "queue-play-0");
        assert!(rt.state.status == Status::Failed);
        assert_eq!(rt.state.queue, [1, 5, 4]);
        assert_eq!(rt.state.before_shuffle, Some(vec![1, 4, 5]));
        assert_eq!(rt.state.additions, [5]);
        assert!(rt.state.placed.is_empty());
        tap(&mut rt, "queue-find-close");
        assert!(rt.find("queue-list").is_some());
        assert!(rt.ime_area().is_none());
    }

    #[test]
    fn queue_finder_has_an_independent_virtual_list_and_preserves_the_queue_scroll() {
        for width in [393., 1360.] {
            let mut s = State {
                catalog: girabrani_library::Catalog::fixture(1000),
                library_ready: true,
                ..State::default()
            };
            s.ratings.items.resize(1000, 0);
            s.favorites.items.resize(1000, false);
            s.pages.covers.items.resize(1000, None);
            s.pages.artwork.saved.items.resize(1000, None);
            s.pages.years.items.resize(1000, String::new());
            s.pages.composers.items.resize(1000, String::new());
            s.replace_queue((0..1000).collect());
            s.sync_playback(1, Status::Paused, 8_000);
            let (button, list) = if width < 600. {
                s.player.queue_scene();
                ("queue-find", "queue-list")
            } else {
                ("desktop-find-song", "desktop-queue-list")
            };
            let mut rt = rune::Runtime::new(s, crate::view, (width, 852.), rune::Env::default());
            rt.set_system_reduced_motion(true);
            rt.frame(0.);
            rt.update(move |_, tx| tx.scroll_to_instant(list, 0., 1280.));
            for _ in 0..4 {
                rt.frame(0.016);
            }
            let before = rt.scroll_offset_f64(list).unwrap().1;
            assert!(before > 1000.);
            tap(&mut rt, button);
            assert!(rt.find("queue-play-999").is_none());
            assert!(rt.scroll_max_f64(RESULTS).unwrap().1 > 40_000.);
            rt.update(|_, tx| tx.scroll_to_instant(RESULTS, 0., 3600.));
            rt.frame(0.016);
            assert!(rt.scroll_offset_f64(RESULTS).unwrap().1 > 3000.);
            tap(&mut rt, "queue-find-close");
            for _ in 0..8 {
                rt.frame(0.016);
            }
            let after = rt.scroll_offset_f64(list).unwrap().1;
            assert!((before - after).abs() <= 1., "{list} {before} -> {after}");
        }
    }

    #[test]
    fn queue_finder_keeps_the_field_and_first_result_above_the_keyboard() {
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            let mut rt = album_runtime(320., 640., 1.6);
            rt.update(move |s, _| {
                s.style = style;
                s.sync_playback(1, Status::Paused, 8_000);
                s.player.queue_scene();
            });
            rt.frame(0.016);
            tap(&mut rt, "queue-find");
            rt.set_keyboard_inset(320.);
            rt.frame(0.016);
            assert!(rt.ime_area().is_some());
            for key in [FIELD, "queue-find-close", "queue-play-0", "queue-next-0"] {
                let [x, y, w, h] = rt.presented(key).unwrap().0;
                assert!(
                    x >= 0. && x + w <= 320.5 && w >= 44. && y + h <= 320.5,
                    "{style:?}, {key}: {x} {y} {w} {h}"
                );
            }
            rt.update(|s, _| s.player.back());
            rt.frame(0.016);
            assert!(rt.find("queue-list").is_some());
        }
    }
}

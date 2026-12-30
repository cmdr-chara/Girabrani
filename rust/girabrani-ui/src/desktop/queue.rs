use super::*;
use crate::knob::Press;
use girabrani_library::duration_ms;
use girabrani_themes::Style;
use std::sync::Arc;

const GAP: f32 = 4.;
const HEARD: f32 = 56. + GAP;

fn row_height(style: Style) -> f32 {
    if style == Style::Liquid {
        44. + GAP
    } else {
        64. + GAP
    }
}

/// A song on its way to another place in the pile.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Move {
    id: usize,
    to: usize,
}

/// Keep the rows and durations together. Comparing the contiguous queue also
/// catches drag reorders and session restores that leave its length unchanged.
pub(crate) struct QueueCache {
    catalog: u64,
    order: Vec<usize>,
    selected: usize,
    current_first: bool,
    pile: Pile,
}

#[derive(Clone)]
struct Pile {
    ids: Arc<[usize]>,
    current: Option<usize>,
    ahead: usize,
    remaining: u32,
    count: usize,
    seconds: u32,
}

/// The songs still to come, then the ones already heard.
fn pile(s: &State) -> Pile {
    let mut cache = s.desktop_queue.borrow_mut();
    if let Some(saved) = cache.as_ref()
        && saved.catalog == s.catalog.revision()
        && saved.selected == s.selected
        && saved.current_first == s.settings.current_first
        && saved.order == s.queue
    {
        return saved.pile.clone();
    }
    let mut ids = s.queue_order();
    let count = ids.len();
    let mut ahead = count;
    let mut current_ms = 0;
    let current = ids.iter().position(|&i| i == s.selected);
    if let Some(at) = current {
        ids.rotate_left(at + 1);
        ids.pop();
        ahead = if s.settings.current_first {
            ids.len()
        } else {
            ids.len() - at
        };
        current_ms = u64::from(duration_ms(s.selected));
    }
    let duration = |ids: &[usize]| ids.iter().map(|&i| u64::from(duration_ms(i))).sum::<u64>();
    let remaining_ms = duration(&ids[..ahead]);
    let total_ms = current_ms + remaining_ms + duration(&ids[ahead..]);
    let pile = Pile {
        ids: ids.into(),
        current,
        ahead,
        remaining: (remaining_ms / 1000) as u32,
        count,
        seconds: (total_ms / 1000) as u32,
    };
    *cache = Some(QueueCache {
        catalog: s.catalog.revision(),
        order: s.queue.clone(),
        selected: s.selected,
        current_first: s.settings.current_first,
        pile: pile.clone(),
    });
    pile
}

/// Where a song lands after its strip is dragged `dy` points past strips of these heights.
pub(crate) fn landing(heights: &[f32], from: usize, dy: f32) -> usize {
    let mut left = dy.abs();
    let mut to = from;
    loop {
        let next = if dy > 0. {
            Some(to + 1)
        } else {
            to.checked_sub(1)
        };
        match next.and_then(|n| heights.get(n).map(|h| (n, *h))) {
            Some((n, height)) if left > height * 0.5 => {
                left -= height;
                to = n;
            }
            _ => return to,
        }
    }
}

fn drag(s: &mut State, id: usize, drag: &mut rune::Drag) {
    use rune::Phase;
    let pile = pile(s);
    let ids = &pile.ids[..pile.ahead];
    let Some(from) = ids.iter().position(|&i| i == id) else {
        s.desktop_move = None;
        return;
    };
    match drag.phase {
        Phase::Down => s.desktop_move = None,
        Phase::Move => {
            if s.desktop_move.is_none() && drag.dy.abs() < 6. {
                return;
            }
            // All upcoming rows have the same height. A tie stays on the nearer side.
            let steps = ((drag.dy.abs() / row_height(s.style) - 0.5).ceil().max(0.)) as usize;
            let to = if drag.dy > 0. {
                from.saturating_add(steps).min(ids.len() - 1)
            } else {
                from.saturating_sub(steps)
            };
            s.desktop_move = Some(Move { id, to });
        }
        Phase::Up => {
            let Some(moved) = s.desktop_move.take().filter(|_| !drag.cancelled()) else {
                return;
            };
            if moved.id != id || moved.to == from {
                return;
            }
            // The pile can wrap around the playing song. Land beside a neighbor.
            let Some(&neighbor) = ids.get(moved.to) else {
                return;
            };
            s.reorder_queue(|queue| {
                if let Some(at) = queue
                    .iter()
                    .filter(|&&i| i != id)
                    .position(|&i| i == neighbor)
                {
                    crate::controls::move_track(queue, id, at + usize::from(moved.to > from));
                }
            });
        }
    }
}

pub(super) fn panel(s: &State, l: Layout, t: &'static Strings, width: f32, height: f32) -> El {
    let Pile {
        mut ids,
        current,
        ahead,
        remaining,
        count,
        seconds,
    } = pile(s);
    let liquid = l.style == Style::Liquid;
    let left = player::time(remaining);
    let moving = s.desktop_move;
    if let Some(Move { id, to }) = moving
        && let Some(from) = ids[..ahead].iter().position(|&i| i == id)
    {
        let to = to.min(ahead - 1);
        if from < to {
            Arc::make_mut(&mut ids)[from..=to].rotate_left(1);
        } else if from > to {
            Arc::make_mut(&mut ids)[to..=from].rotate_right(1);
        }
    }
    let summary = row()
        .w_full()
        .center_y()
        .pl(8.)
        .child(
            l.home_label(
                &format!(
                    "{} · {}",
                    library::song_count(count, t),
                    player::time(seconds)
                ),
                13.,
                530.,
                l.secondary,
            )
            .grow(1.)
            .min_w(0.),
        )
        .child(
            el().min_h(48.)
                .px(8.)
                .center()
                .radius(14.)
                .key("desktop-manage")
                .role("button")
                .focusable(true)
                .label(t.manage)
                .hover_fill(l.primary.alpha(0.07))
                .press_fill(l.accent.alpha(0.14))
                .on_press(|s: &mut State, tx: &mut Tx| s.show(Route::Queue, tx))
                .child(l.home_label(t.manage, 14., 580., l.accent)),
        );
    let offset = s.desktop_queue_offset;
    let list = scroll_area()
        .key("desktop-queue-list")
        .on_mount_any(move |tx| tx.scroll_to_y_f64("desktop-queue-list", offset))
        .on_scroll_offset_state(|s: &mut State, pos, tx| {
            s.desktop_queue_offset = pos.offset[1].into();
            tx.live_only();
        });
    let total = ids.len();
    let list = if total == 0 {
        list.child(
            l.preference_label(t.queue_empty, 16., 500., l.secondary)
                .key("desktop-queue-empty")
                .px(8.)
                .pt(16.),
        )
    } else {
        list
    };
    let list = library::track_rows(
        s,
        list,
        ids,
        row_height(l.style),
        move |group, s, at, ids: &Arc<[usize]>| {
            let heading = if at == 0 && ahead > 0 {
                Some(("desktop-upcoming", t.upcoming, format!("{ahead} · {left}")))
            } else if at == ahead {
                Some(("desktop-earlier", t.earlier, (total - ahead).to_string()))
            } else {
                None
            };
            let heading = heading.map(|(key, title, size)| {
                row()
                    .w_full()
                    .center_y()
                    .gap(8.)
                    .key(key)
                    .px(8.)
                    .pt(if at == 0 {
                        4.
                    } else if liquid {
                        12.
                    } else {
                        20.
                    })
                    .pb(if liquid { 4. } else { 8. })
                    .child(
                        l.home_label(
                            title,
                            if l.style == Style::Liquid { 16. } else { 18. },
                            700.,
                            l.primary,
                        )
                        .grow(1.)
                        .min_w(0.),
                    )
                    .child(l.home_label(&size, 13., 560., l.secondary))
            });
            let i = ids[at];
            // Drag previews and current-first mode rotate the visible rows only.
            let number = if liquid && count < 1000 && width >= 240. * l.scale {
                let start = current.map_or(0, |index| index + 1);
                Some((start + at) % count + 1)
            } else {
                None
            };
            group.child(
                col()
                    .w_full()
                    .pb(GAP)
                    .key(format!("desktop-entry-{i}"))
                    .children(heading)
                    .child(strip(s, l, t, i, at < ahead, number)),
            )
        },
    );
    let origin = player::queue_origin(s, l, t, "desktop-queue-origin");
    let now = liquid.then(|| {
        let position = current.filter(|_| origin.is_none()).map(|at| {
            l.home_label(
                &format!("{} {} {count}", at + 1, t.queue_of),
                13.,
                530.,
                l.secondary,
            )
        });
        row()
            .key("desktop-now-playing")
            .w_full()
            .px(8.)
            .pb(6.)
            .center_y()
            .child(
                l.home_label(t.now_playing, 16., 700., l.primary)
                    .grow(1.)
                    .min_w(0.),
            )
            .children(position)
    });
    col()
        .key("desktop-queue")
        .min_h(0.)
        .grow(1.)
        .w_full()
        .children(now)
        .child(stage(s, l, t, width, height))
        .children(origin)
        .child(list)
        .child(l.divider(8.))
        .child(summary)
}

/// Keep more of the queue visible beside the Liquid player.
fn stage(s: &State, l: Layout, t: &Strings, width: f32, height: f32) -> El {
    let i = s.selected;
    let cover = s.cover_id(i);
    let (name, artist) = controls::current_credit(s, t);
    let compact = l.style == Style::Liquid;
    let side = if compact {
        44.
    } else {
        ((width - 16.) / l.playing_reach())
            .min(height * 0.36)
            .max(96.)
    };
    let artwork = l.playing_record(cover, side, |size| {
        el().key("desktop-record")
            .child(player::stage_record(s, size, false, true))
    });
    let words = row()
        .center_y()
        .gap(4.)
        .child(
            col()
                .grow(1.)
                .min_w(0.)
                .gap(3.)
                .child(
                    l.home_label(
                        name,
                        if compact { 16. } else { 20. },
                        if compact { 680. } else { 720. },
                        if compact { l.accent } else { l.primary },
                    )
                    .truncate(),
                )
                .child(l.home_label(&artist, 14., 470., l.secondary).truncate()),
        )
        .child({
            let more = pages::more(i, l, t).key(format!("desktop-more-{i}"));
            if compact { more.size(40., 40.) } else { more }
        });
    let (stage, words) = if compact {
        (
            row()
                .center_y()
                .py(8.)
                .pl(8.)
                .mb(8.)
                .radius(10.)
                .fill(l.accent.alpha(0.10)),
            words.w(0.).grow(1.).min_w(0.),
        )
    } else {
        (col().px(8.).pt(6.).pb(12.), words.w_full())
    };
    stage
        .w_full()
        .key("desktop-current")
        .gap(10.)
        .child(
            el().key(format!("desktop-track-{i}"))
                .size(side * l.playing_reach(), side)
                .role("button")
                .focusable(true)
                .press_on_return()
                .label(format!(
                    "{}: {}, {}",
                    t.now_playing,
                    s.catalog.tracks()[i].title,
                    s.playback_credit(i)
                ))
                .pressed(l, 0.98)
                .press_scale_snap_reduced_motion(true)
                .on_press(|s: &mut State| s.player.expand())
                .child(artwork),
        )
        .child(words)
}

fn strip(s: &State, l: Layout, t: &Strings, i: usize, moves: bool, number: Option<usize>) -> El {
    let title = &s.catalog.tracks()[i].title;
    let credit = s.playback_credit(i);
    let length = player::time(duration_ms(i) / 1000);
    let held = s.desktop_move.is_some_and(|m| m.id == i);
    let words = col()
        .grow(1.)
        .min_w(0.)
        .gap(2.)
        .child(
            l.home_label(
                title,
                if moves && l.style != Style::Liquid {
                    16.
                } else {
                    15.
                },
                if l.style == Style::Liquid { 610. } else { 640. },
                l.primary,
            )
            .truncate(),
        )
        .child(l.home_label(credit, 13., 440., l.secondary).truncate());
    let cover = s.cover_id(i);
    let button = row()
        .grow(1.)
        .min_w(0.)
        .h_full()
        .center_y()
        .gap(if l.style == Style::Liquid { 8. } else { 12. })
        .key(format!("desktop-track-{i}"))
        .role("button")
        .focusable(true)
        .press_on_return()
        .label(format!("{title}, {credit}"))
        .on_press(move |s: &mut State| s.request(i, !s.settings.pause_on_select))
        .children(number.map(|n| l.queue_number(n)))
        .child(if l.style == Style::Liquid {
            l.heard_record(cover, 36.)
        } else if moves {
            l.waiting_record(cover, 52.)
        } else {
            l.heard_record(cover, 44.)
        })
        .child(words);
    let mut item = row()
        .w_full()
        .h(if moves || l.style == Style::Liquid {
            row_height(l.style)
        } else {
            HEARD
        } - GAP)
        .center_y()
        .pl(8.)
        .radius(match l.style {
            Style::Liquid => 12.,
            Style::Material => 20.,
            Style::Miuix => 16.,
        })
        .hover_fill(l.primary.alpha(0.06))
        .key(format!("desktop-item-{i}"))
        .child(button)
        .child(
            l.home_label(&length, 13., 500., l.secondary)
                .shrink_by(0.)
                .pl(8.)
                .key(format!("desktop-duration-{i}")),
        )
        .child(
            pages::more(i, l, t)
                .size(40., 40.)
                .key(format!("desktop-more-{i}")),
        );
    if l.style == Style::Material {
        item = item.fill(l.primary.alpha(0.05));
    }
    if held {
        item = item
            .fill(l.background)
            .shadow(6., 18., Color::BLACK.alpha(0.30));
    }
    if moves {
        item = item
            .claims_drag_axis(false)
            .on_drag(move |s: &mut State, d, _| drag(s, i, d));
    }
    item
}

/// Shows or hides the pile from the playback bar.
pub(crate) fn toggle(s: &State, l: Layout, t: &Strings) -> El {
    let shown = !s.settings.hide_queue;
    el().key("desktop-queue-toggle")
        .size(48., 48.)
        .radius(24.)
        .center()
        .role("button")
        .focusable(true)
        .press_on_return()
        .label(t.queue)
        .a11y_selected(shown)
        .hover_fill(l.primary.alpha(0.09))
        .press_fill(l.accent.alpha(0.17))
        .on_press(|s: &mut State| {
            s.settings.hide_queue ^= true;
            s.save_settings();
        })
        .child(icon(&player::QUEUE, 23.).color(if shown { l.accent } else { l.primary }))
}

#[cfg(test)]
mod tests {
    use super::{Route, landing, pile};
    use crate::{
        Output, Tab,
        tests::{album_runtime, tap},
    };

    #[test]
    fn cached_pile_tracks_order_selection_and_wrap_without_rounding_each_song() {
        let mut s = crate::State {
            catalog: crate::Catalog::album(),
            selected: 2,
            ..Default::default()
        };
        s.settings.current_first = false;
        let initial = pile(&s);
        assert!(std::sync::Arc::ptr_eq(&initial.ids, &pile(&s).ids));
        assert_eq!(&*initial.ids, &[3, 4, 5, 6, 7, 0, 1]);
        assert_eq!(initial.ahead, 5);
        s.queue = vec![6, 2, 1, 4];
        let sum = |ids: &[usize]| ids.iter().map(|&i| super::duration_ms(i)).sum::<u32>() / 1000;
        let before = pile(&s);
        assert_eq!(before.seconds, sum(&s.queue));
        assert_eq!(before.remaining, sum(&[1, 4]));
        assert_eq!(&*before.ids, &[1, 4, 6]);
        s.queue.swap(0, 3);
        assert_eq!(&*pile(&s).ids, &[1, 6, 4]);
        s.settings.current_first = true;
        assert_eq!(pile(&s).ahead, 3);
        assert_eq!(pile(&s).remaining, sum(&[1, 6, 4]));
        s.selected = 6;
        assert_eq!(&*pile(&s).ids, &[4, 2, 1]);
        s.selected = 0;
        let absent = pile(&s);
        assert_eq!(&*absent.ids, &s.queue);
        assert_eq!(absent.ahead, s.queue.len());
        assert_eq!(absent.remaining, absent.seconds);
        s.catalog.rename(0, "Renamed".to_owned());
        assert!(!std::sync::Arc::ptr_eq(&absent.ids, &pile(&s).ids));
    }

    #[test]
    fn current_song_shares_player_credits_and_empty_queue_message() {
        let mut rt = album_runtime(1360., 820., 1.);
        rt.update(|s, _| {
            s.catalog.rename(1, "Harbor (feat. River)".into());
            s.settings.language = 1;
            s.set_queue(vec![1]);
        });
        rt.frame(0.016);
        let elements = rt.elements();
        let current = |text| {
            elements
                .iter()
                .any(|e| e.path.contains("desktop-current") && e.text.as_deref() == Some(text))
        };
        assert!(current("Harbor"));
        assert!(current("Echo Park feat. River"));
        assert!(elements.iter().any(|e| {
            e.key.as_deref() == Some("desktop-queue-empty")
                && e.text.as_deref() == Some(crate::strings::IT.queue_empty)
        }));
        rt.update(|s, _| s.set_queue(vec![1, 4]));
        rt.frame(0.016);
        assert!(rt.find("desktop-queue-empty").is_none());
        assert!(rt.find("desktop-track-4").is_some());
    }

    #[test]
    fn the_pile_slides_moves_and_folds_away() {
        use girabrani_themes::Style;
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            let mut rt = album_runtime(1280., 820., 1.);
            rt.update(move |s, _| {
                s.style = style;
                s.tab = Tab::Home;
                s.query = Default::default();
                s.output = Some(Output::new(std::sync::Arc::new(|_, _, _| {})));
                s.queue = (0..8).collect();
                s.sync_playback(2, girabrani_platform::Status::Paused, 0);
            });
            rt.frame(0.016);
            let (x, y) = rt.find("desktop-track-4").unwrap();
            rt.pointer_move(x, y);
            rt.frame(0.016);

            // Song 4 trades places with song 3 and the one on now stays put.
            let above = rt.find("desktop-track-3").unwrap().1;
            rt.pointer_down(x, y);
            for step in 1..=8 {
                rt.pointer_move(x, y + (above - y) * step as f32 / 8.);
                rt.frame(0.016);
            }
            assert_eq!(rt.state.queue, (0..8).collect::<Vec<_>>());
            rt.pointer_up(x, above);
            rt.frame(0.016);
            assert_eq!(rt.state.queue, [0, 1, 2, 4, 3, 5, 6, 7], "{style:?}");
            assert_eq!(rt.state.selected, 2);
            assert!(rt.state.desktop_move.is_none());

            tap(&mut rt, "desktop-track-5");
            assert_eq!(rt.state.selected, 5);
            tap(&mut rt, "desktop-more-6");
            assert_eq!(rt.state.pages.current(), Some(Route::Track(6)));
            rt.update(|s, _| s.pages.clear());
            rt.frame(0.016);

            tap(&mut rt, "desktop-queue-toggle");
            assert!(rt.find("desktop-queue").is_none());
            tap(&mut rt, "desktop-queue-toggle");
            assert!(rt.find("desktop-queue").is_some());
        }
    }

    #[test]
    fn a_strip_lands_past_the_middle_of_its_neighbors() {
        let heights = [40., 60., 40., 40.];
        assert_eq!(landing(&heights, 0, 29.), 0);
        assert_eq!(landing(&heights, 0, 31.), 1);
        assert_eq!(landing(&heights, 0, 81.), 2);
        assert_eq!(landing(&heights, 3, -900.), 0);
        assert_eq!(landing(&heights, 1, 900.), 3);
    }
}

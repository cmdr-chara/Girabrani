use super::*;
use crate::knob::Press;
use crate::queue::{Move, PlayerRows};
use girabrani_library::duration_ms;
use girabrani_themes::Style;

const GAP: f32 = 4.;

// Keep drag distances, the virtual list estimate and the two lines of text
// on the same pitch, with a 44-point target even at reduced text sizes.
fn row_height(l: Layout) -> f32 {
    44. * l.scale.max(1.) + GAP
}

struct Pile {
    ids: PlayerRows,
    current: Option<usize>,
    ahead: usize,
    remaining: u32,
    count: usize,
    seconds: u32,
}

/// The songs still to come, then the ones already heard.
fn pile(s: &State) -> Pile {
    let queue = s.queue_snapshot();
    let ids = queue.player_rows(true);
    let count = queue.ids.len();
    let total = queue.total_ms();
    let (ahead, remaining) = match queue.current {
        Some(at) if !s.settings.current_first => (count - at - 1, queue.after_ms(at)),
        Some(at) => (ids.len(), total - queue.duration_at(at)),
        None => (count, total),
    };
    Pile {
        ids,
        current: queue.current,
        ahead,
        remaining: (remaining / 1000) as u32,
        count,
        seconds: (total / 1000) as u32,
    }
}

fn drag(s: &mut State, id: usize, at: usize, height: f32, drag: &mut rune::Drag) {
    use rune::Phase;
    let pile = pile(s);
    if drag.phase == Phase::Down {
        drag.data = at as f32;
    }
    let from = drag.data as usize;
    if from >= pile.ahead || pile.ids.id(from) != id {
        s.desktop_move = None;
        return;
    }
    match drag.phase {
        Phase::Down => s.desktop_move = None,
        Phase::Move => {
            if s.desktop_move.is_none() && drag.dy.abs() < 6. {
                return;
            }
            // All upcoming rows have the same height. A tie stays on the nearer side.
            let steps = ((drag.dy.abs() / height - 0.5).ceil().max(0.)) as usize;
            let to = if drag.dy > 0. {
                from.saturating_add(steps).min(pile.ahead - 1)
            } else {
                from.saturating_sub(steps)
            };
            s.desktop_move = Some(Move { id, from, to });
        }
        Phase::Up => {
            let Some(moved) = s.desktop_move.take().filter(|_| !drag.cancelled()) else {
                return;
            };
            if moved.id != id || moved.to == from {
                return;
            }
            // The pile can wrap around the playing song. Land beside a neighbor.
            if moved.to >= pile.ahead {
                return;
            }
            let neighbor = pile.ids.id(moved.to);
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

pub(super) fn panel(s: &State, l: Layout, t: &'static Strings, width: f32) -> El {
    let Pile {
        ids,
        current,
        ahead,
        remaining,
        count,
        seconds,
    } = pile(s);
    let left = player::total_time(remaining);
    let moving = s
        .desktop_move
        .filter(|m| m.from < ahead && m.to < ahead && ids.id(m.from) == m.id);
    let origin = player::queue_origin(s, l, t, "desktop-queue-origin");
    let mut songs = library::song_count(count, t);
    if let Some(at) = current.filter(|_| origin.is_none()) {
        songs = format!("{} {} {songs}", at + 1, t.queue_of);
    }
    let summary = row()
        .w_full()
        .center_y()
        .pl(8.)
        .child(
            l.home_label(
                &format!("{songs} · {}", player::total_time(seconds)),
                13.,
                470.,
                l.secondary,
            )
            .grow(1.)
            .min_w(0.)
            .truncate(),
        )
        .child(crate::queue::picker::button(l, t, "desktop-find-song"))
        .child(
            el().min_h(48.)
                .px(8.)
                .center()
                .radius(14.)
                .key("desktop-manage")
                .role("button")
                .press_on_return()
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
    // Short queues already show the current position above the list. Keep
    // individual row numbers for navigating longer, virtualized queues.
    let numbered = crate::queue::numbered(l, width, count, current);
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
    let order = ids.clone();
    let list = library::track_rows_versioned(
        s,
        list,
        total,
        row_height(l),
        (s.queue_revision, current, moving),
        move |at| order.id(moving.map_or(at, |m| m.source(at))),
        move |group, s, at, i| {
            let section = ids.section(s, l, t, at, moving);
            let heading = if at == 0 && ahead > 0 && section.is_none() {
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
                    .pt(if at == 0 { 6. } else { 14. })
                    .pb(8.)
                    .child(l.home_label(title, 16., 650., l.primary).grow(1.).min_w(0.))
                    .child(l.home_label(&size, 13., 470., l.secondary))
            });
            // Drag previews and current-first mode rotate the visible rows only.
            let start = current.map_or(0, |index| index + 1);
            let position = (start + at) % count + 1;
            let source = moving.map_or(at, |m| m.source(at));
            let quick = width >= 274. * l.scale.max(1.) && ids.quick(s, source);
            let number = numbered.then(|| {
                l.queue_number(position, count)
                    .key(format!("desktop-number-{i}"))
            });
            group.child(
                col()
                    .w_full()
                    .pb(GAP)
                    .key(format!("desktop-entry-{i}"))
                    .children(heading)
                    .children(section)
                    .child(
                        strip(s, l, t, i, (at < ahead).then_some(at), number, quick)
                            .position_in_set(position, count),
                    ),
            )
        },
    );
    #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
    let list = {
        use rune_kit_core::{ScrollBar, ScrollBarStyle};
        let style = ScrollBarStyle::neutral(l.dark)
            .always_visible()
            .width(4.)
            .hover_width(7.)
            .thumb(l.primary.alpha(0.34))
            .thumb_hover(l.primary.alpha(0.58))
            .thumb_press(l.accent)
            .min_thumb(32.)
            .device_pixels(l.pixel_scale);
        list.pr(style.strip()).scroll_bar_styled(style)
    };
    col()
        .key("desktop-queue")
        .min_h(0.)
        .grow(1.)
        .w_full()
        .children(origin)
        .child(list)
        .child(l.divider(8.))
        .child(summary)
}

pub(super) fn stage_height(l: Layout) -> f32 {
    (48. * l.scale).max(52.) + 16.
}

pub(super) fn stage(s: &State, l: Layout, t: &Strings) -> El {
    let i = s.selected;
    let cover = s.cover_id(i);
    let (name, artist) = controls::current_credit(s, t);
    let height = stage_height(l);
    let side = (height - 16.).min(76.);
    let artwork = l.playing_record(cover, side, |size| {
        el().key("desktop-record")
            .child(player::stage_record(s, size, false, true))
    });
    let words = col()
        .grow(1.)
        .min_w(0.)
        .gap(3.)
        .child(l.home_label(name, 16., 620., l.primary).truncate())
        .child(l.home_label(&artist, 13., 450., l.secondary).truncate());
    let track = row()
        .key(format!("desktop-track-{i}"))
        .grow(1.)
        .min_w(0.)
        .h_full()
        .pl(8.)
        .gap(12.)
        .center_y()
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
        .child(artwork)
        .child(words);
    row()
        .key("desktop-current")
        .w_full()
        .h(height)
        .shrink_by(0.)
        .center_y()
        .radius(l.sidebar_radius() + 2.)
        .fill(l.accent.alpha(if l.dark { 0.105 } else { 0.075 }))
        .child(track)
        .child(more(l, t, i))
}

fn more(l: Layout, t: &Strings, i: usize) -> El {
    pages::more(i, l, t)
        .key(format!("desktop-more-{i}"))
        .size(40., 40.)
        .press_on_return()
        .hover_fill(l.primary.alpha(0.08))
        .help(t.more)
}

fn row_actions(l: Layout, t: &Strings, i: usize) -> El {
    let length = player::time(duration_ms(i) / 1000);
    let time = l
        .home_label(&length, 13., 450., l.secondary)
        .key(format!("desktop-duration-{i}"))
        .shrink_by(0.);
    let menu = more(l, t, i);
    if cfg!(any(
        target_os = "android",
        target_os = "ios",
        target_env = "ohos"
    )) {
        return row().center_y().child(time.pl(8.)).child(menu);
    }
    // Reserve the wider of the duration and the menu. Hover and keyboard
    // focus swap them without changing the title width or the hit target.
    el().min_w(40.)
        .h(40.)
        .center()
        .shrink_by(0.)
        .child(time.px(8.).group_opacity(1., 0.).inert())
        .child(menu.w_full().absolute(0., 0.).group_opacity(0., 1.))
}

fn strip(
    s: &State,
    l: Layout,
    t: &Strings,
    i: usize,
    movable: Option<usize>,
    number: Option<El>,
    quick: bool,
) -> El {
    let title = &s.catalog.tracks()[i].title;
    let credit = s.playback_credit(i);
    let held = s.desktop_move.is_some_and(|m| m.id == i);
    let words = col()
        .grow(1.)
        .min_w(0.)
        .gap(2.)
        .child(l.home_label(title, 14., 550., l.primary).truncate())
        .child(l.home_label(credit, 12.5, 440., l.secondary).truncate());
    let cover = s.cover_id(i);
    let button = row()
        .grow(1.)
        .min_w(0.)
        .h_full()
        .center_y()
        .gap(10.)
        .key(format!("desktop-track-{i}"))
        .role("button")
        .focusable(true)
        .press_on_return()
        .label(format!("{title}, {credit}"))
        .on_press(move |s: &mut State| s.request(i, !s.settings.pause_on_select))
        .children(number)
        .child(l.heard_record(cover, (36. * l.scale).clamp(36., 60.)))
        .child(words);
    let height = row_height(l);
    let mut item = row()
        .w_full()
        .h(height - GAP)
        .center_y()
        .pl(8.)
        .radius(match l.style {
            Style::Liquid => 12.,
            Style::Material => 20.,
            Style::Miuix => 16.,
        })
        .hover_fill(l.primary.alpha(0.06))
        .hover_group()
        .role("listitem")
        .key(format!("desktop-item-{i}"))
        .child(button)
        .children(quick.then(|| crate::queue::quick_action(s, l, t, i).group_opacity(0., 1.)))
        .child(row_actions(l, t, i));
    if held {
        item = item
            .fill(l.background)
            .shadow(6., 18., Color::BLACK.alpha(0.30));
    }
    if let Some(at) = movable {
        item = item
            .claims_drag_axis(false)
            .on_drag(move |s: &mut State, d, _| drag(s, i, at, height, d));
    }
    item
}

pub(crate) fn toggle_queue(s: &mut State) {
    s.player.finder = None;
    s.settings.hide_queue ^= true;
    s.save_panels();
}

fn button(s: &State, l: Layout, t: &Strings) -> El {
    let shown = !s.settings.hide_queue;
    let action = if shown { t.hide_queue } else { t.show_queue };
    let button = el()
        .center()
        .role("button")
        .focusable(true)
        .press_on_return()
        .cursor(rune::Cursor::Pointer)
        .label_static(action)
        .help(action)
        .expanded(shown)
        .controls("desktop-panel")
        .hover_fill(l.primary.alpha(0.09))
        .press_fill(l.accent.alpha(0.17))
        .on_press(toggle_queue);
    #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
    let button = {
        let shortcut = if cfg!(target_os = "macos") {
            "⇧⌘L"
        } else {
            "Ctrl+Shift+L"
        };
        button.shortcut_hint(shortcut).help_keys([shortcut])
    };
    button
}

/// The same tab stays reachable when the panel folds away, even without a dock.
pub(super) fn handle(s: &State, l: Layout, t: &Strings) -> El {
    let angle = if s.settings.hide_queue {
        std::f32::consts::PI
    } else {
        0.
    };
    button(s, l, t)
        .key("desktop-queue-handle")
        .tab_always(true)
        // A disappearing handle can still have a layout during its exit.
        // Only a mounted handle enables the keyboard shortcut.
        .on_mount(|s: &mut State, tx| {
            s.sidebar.queue_handle = true;
            tx.live_only();
        })
        .on_unmount(|s: &mut State, tx| {
            s.sidebar.queue_handle = false;
            if !s.player.open {
                s.player.finder = None;
            }
            tx.live_only();
        })
        .size(24., 56.)
        .radius(12.)
        .fill(l.desktop_frame().mix(l.primary, 0.025))
        .hover_fill(l.desktop_frame().mix(l.primary, 0.10))
        .press_fill(l.desktop_frame().mix(l.accent, 0.18))
        .child(
            icon(&library::CHEVRON, 16.)
                .color(l.secondary)
                .rotate(angle),
        )
}

pub(crate) fn toggle(s: &State, l: Layout, t: &Strings) -> El {
    let ink = if s.settings.hide_queue {
        l.primary
    } else {
        l.accent
    };
    button(s, l, t)
        .key("desktop-queue-toggle")
        .size(crate::look::ACTION_TARGET, crate::look::ACTION_TARGET)
        .radius(crate::look::ACTION_TARGET / 2.)
        .child(icon(&player::QUEUE, 23.).color(ink))
}

#[cfg(test)]
mod tests {
    use super::{Route, pile};
    use crate::{
        Output, Tab,
        queue::landing,
        tests::{album_runtime, tap},
    };

    fn ids(s: &crate::State) -> Vec<usize> {
        let ids = pile(s).ids;
        (0..ids.len()).map(|at| ids.id(at)).collect()
    }

    #[test]
    fn cached_pile_tracks_order_selection_and_wrap_without_rounding_each_song() {
        let mut s = crate::State {
            catalog: crate::Catalog::album(),
            selected: 2,
            ..Default::default()
        };
        s.settings.current_first = false;
        let initial = pile(&s);
        let original = s.queue_snapshot();
        assert!(std::sync::Arc::ptr_eq(
            &original.ids,
            &s.queue_snapshot().ids
        ));
        assert_eq!(ids(&s), [3, 4, 5, 6, 7, 0, 1]);
        assert_eq!(initial.ahead, 5);
        s.replace_queue(vec![6, 2, 1, 4]);
        let sum = |ids: &[usize]| ids.iter().map(|&i| super::duration_ms(i)).sum::<u32>() / 1000;
        let before = pile(&s);
        assert_eq!(before.seconds, sum(&s.queue));
        assert_eq!(before.remaining, sum(&[1, 4]));
        assert_eq!(ids(&s), [1, 4, 6]);
        s.reorder_queue(|order| order.swap(0, 3));
        assert_eq!(ids(&s), [1, 6, 4]);
        s.settings.current_first = true;
        assert_eq!(pile(&s).ahead, 3);
        assert_eq!(pile(&s).remaining, sum(&[1, 6, 4]));
        s.selected = 6;
        assert_eq!(ids(&s), [4, 2, 1]);
        s.selected = 0;
        let absent = pile(&s);
        assert_eq!(ids(&s), s.queue);
        assert_eq!(absent.ahead, s.queue.len());
        assert_eq!(absent.remaining, absent.seconds);
        let original = s.queue_snapshot();
        s.catalog.rename(0, "Renamed".to_owned());
        assert!(!std::sync::Arc::ptr_eq(
            &original.ids,
            &s.queue_snapshot().ids
        ));
    }

    #[test]
    fn mixed_queue_keeps_the_manual_order_and_resumes_on_both_layouts() {
        use girabrani_platform::Status;
        for width in [412., 1360.] {
            let mut rt = album_runtime(width, 892., 1.);
            rt.update(move |s, _| {
                s.style = crate::Style::Liquid;
                s.sync_playback(1, Status::Paused, 8_000);
                s.replace_queue(vec![1, 4, 2]);
                s.enqueue(&[5, 3]);
                if width < 600. {
                    s.player.queue_scene();
                }
            });
            for _ in 0..10 {
                rt.frame(0.016);
            }
            assert_eq!(rt.state.queue, [1, 5, 3, 4, 2]);
            assert!(rt.find("queue-section-1").is_some());
            assert!(rt.find("queue-section-2").is_none());
            assert!(rt.find("queue-section-3").is_some());
            let (x, y) = rt.find("queue-quick-5").expect("remove");
            rt.pointer_move(x, y);
            rt.frame(0.016);
            tap(&mut rt, "queue-quick-5");
            assert_eq!(rt.state.queue, [1, 3, 4, 2]);
            for _ in 0..16 {
                rt.frame(0.016);
            }
            let (x, y) = rt.find("queue-quick-4").expect("insert next");
            rt.pointer_move(x, y);
            rt.frame(0.016);
            tap(&mut rt, "queue-quick-4");
            assert_eq!(rt.state.queue, [1, 4, 3, 2]);
            assert_eq!(rt.state.additions, [3]);
            assert!(rt.state.placed.contains(&4));
            rt.update(|s, _| s.sync_playback(4, Status::Paused, 0));
            assert!(rt.state.placed.is_empty());
        }
    }

    #[test]
    fn large_text_stays_inside_the_desktop_queue_rows() {
        let rt = album_runtime(2200., 1200., 2.);
        let [_, y, _, h] = rt.presented("desktop-item-2").unwrap().0;
        let elements = rt.elements();
        let labels = elements
            .iter()
            .filter(|e| e.path.contains("desktop-track-2") && e.text.is_some());
        assert!(labels.clone().count() >= 2);
        for label in labels {
            let [_, top, _, height] = label.rect;
            assert!(
                top >= y - 0.5 && top + height <= y + h + 0.5,
                "row {y} + {h}, text {top} + {height}"
            );
        }
    }

    #[test]
    #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
    fn menu_replaces_duration_on_hover_and_focus_without_moving_the_row() {
        use rune::{Key, KeyEvent, Mods};
        let mut rt = album_runtime(1360., 820., 1.);
        rt.update(|s, _| s.set_queue(vec![1, 2, 3]));
        rt.frame(0.016);
        let row = rt.presented("desktop-track-2").unwrap().0;
        let menu = rt.presented("desktop-more-2").unwrap().0;
        assert!(menu[2] >= 40. && menu[3] >= 40.);
        assert!(rt.find("desktop-number-2").is_none());
        let shown = |rt: &rune::Runtime<crate::State>, key| rt.presented(key).unwrap().1 > 0.9;
        assert!(shown(&rt, "desktop-duration-2"));
        assert!(!shown(&rt, "desktop-more-2"));

        let (x, y) = rt.find("desktop-track-2").unwrap();
        rt.pointer_move(x, y);
        rt.frame(0.5);
        assert!(shown(&rt, "desktop-more-2"));
        assert!(!shown(&rt, "desktop-duration-2"));
        assert!(shown(&rt, "desktop-duration-3"));
        assert_eq!(rt.presented("desktop-track-2").unwrap().0, row);
        rt.pointer_move(0., 0.);
        rt.frame(0.5);
        assert!(shown(&rt, "desktop-duration-2"));

        rt.update(|_, tx| tx.focus("desktop-more-2", true));
        rt.frame(0.5);
        assert!(shown(&rt, "desktop-more-2"));
        assert!(!shown(&rt, "desktop-duration-2"));
        assert_eq!(rt.presented("desktop-more-2").unwrap().0, menu);
        rt.key(KeyEvent {
            key: Key::Enter,
            mods: Mods::default(),
        });
        rt.frame(0.016);
        assert_eq!(rt.state.pages.current(), Some(Route::Track(2)));
    }

    #[test]
    fn touch_opens_row_actions_without_a_prior_hover() {
        let mut rt = album_runtime(1360., 820., 1.);
        rt.update(|s, _| s.set_queue(vec![1, 2, 3]));
        rt.frame(0.016);
        crate::tests::touch_edge(&mut rt, "desktop-more-2", 0.);
        assert_eq!(rt.state.pages.current(), Some(Route::Track(2)));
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
                s.replace_queue((0..8).collect());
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
        let land = |from, dy| landing(heights.len(), from, dy, |i| heights[i]);
        assert_eq!(land(0, 29.), 0);
        assert_eq!(land(0, 31.), 1);
        assert_eq!(land(0, 81.), 2);
        assert_eq!(land(3, -900.), 0);
        assert_eq!(land(1, 900.), 3);
    }
}

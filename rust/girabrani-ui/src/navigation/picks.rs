use super::{
    HomeRows, Layout, RECENT_ROWS, Section, State, Strings, arrows, featured, listening_seconds,
    memo_shelf, upcoming_shelf,
};
use crate::held::{Holds, Target};
use crate::look::{PAGE_INSET, TILE_GAP};
#[cfg(test)]
use girabrani_themes::Style;
use rune::{El, col, row};

fn recents(s: &State, l: Layout, t: &Strings, width: f32, tracks: &[usize], beside: bool) -> El {
    let state = (
        tracks,
        s.selected,
        s.player.has_session,
        s.status as u8,
        beside,
    );
    let key = if beside {
        "listening-shelf"
    } else {
        "recent-columns"
    };
    memo_shelf(s, l, t, width, key, state, || {
        let room = if beside {
            width - 2. * l.shelf_card_inset()
        } else {
            width
        };
        let overflow = tracks.len() > RECENT_ROWS;
        // A sliver of the next cover invites a swipe. Revert to full-width
        // rows for large type, where narrow titles become hard to distinguish.
        let covers = !beside && tracks.len() > 1 && room >= 270. * l.scale;
        let side = ((room + TILE_GAP) / 3.2 - TILE_GAP).clamp(92. * l.scale, 152. * l.scale);
        let cell = if overflow && !beside {
            (room - 46.).max((230. * l.scale).min(room))
        } else {
            room
        };
        let quick = |&i: &usize| {
            let current = (s.player.has_session
                && s.selected == i
                && s.status != girabrani_platform::Status::Failed)
                .then_some(s.status);
            let cover = s.cover_id(i);
            let title = &s.catalog.tracks()[i].title;
            let artist = s.playback_credit(i);
            let item = if covers {
                l.home_cover(cover, side, title, artist, None)
                    .a11y_selected(current.is_some())
                    .children(current.map(|status| l.playing_badge(side, status)))
            } else {
                l.quick_pick(cover, title, artist, current, None).children(
                    (cell >= 250. * l.scale).then(|| {
                        let seconds = girabrani_library::duration_ms(i) / 1000;
                        l.home_label(&crate::player::time(seconds), 13., 500., l.secondary)
                            .pr(4.)
                    }),
                )
            };
            item.key(format!("recent-{i}"))
                .tab_always(true)
                .press_on_return()
                .on_press(move |s: &mut State| {
                    if s.selected == i && s.status.active() && s.settings.track_action == 0 {
                        s.request(i, false);
                    } else {
                        s.select_track(i, None);
                    }
                })
                .holds(Some(Target::Track(i)))
        };
        let items = row().key("home-listening");
        let items = if covers {
            items.children(tracks.iter().map(quick))
        } else {
            items.children(tracks.chunks(RECENT_ROWS).map(|ids| {
                let rows = ids.iter().map(quick);
                col().w(cell).gap(4.).children(rows)
            }))
        };
        let title = row()
            .w_full()
            .center_y()
            .gap(8.)
            .child(l.home_title(t.recent_short).grow(1.).min_w(0.))
            .children(
                (beside && overflow).then(|| arrows(l, t, "home-listening", cell + TILE_GAP)),
            );
        let shelf = col().gap(10.).child(title).child(l.shelf(items));
        let shelf = if beside { l.shelf_card(shelf) } else { shelf };
        shelf.key(key).w(width)
    })
}

fn suggestion(s: &State, l: Layout, t: &Strings, i: usize, context: &str, inline: bool) -> El {
    let (action, symbol) = super::track_action(s, t, false);
    let title = &s.catalog.tracks()[i].title;
    let artist = s.playback_credit(i);
    l.quick_pick(
        s.cover_id(i),
        title,
        artist,
        None,
        (!inline).then_some(context),
    )
    .label(format!("{context}, {title}, {artist}, {action}"))
    .children(inline.then(|| l.home_label(context, 13., 500., l.secondary)))
    .child(rune::icon(symbol, 20.).color(l.secondary).inert())
    .tab_always(true)
    .press_on_return()
    .on_press(move |s: &mut State| s.select_track(i, None))
    .draggable_track(i)
}

fn suggestion_row(l: Layout, width: f32, card: El) -> El {
    col()
        .w(width)
        .gap(10.)
        .child(rune::el().w_full().h(1.).fill(l.primary.alpha(0.10)))
        .child(card)
}

/// Keep the same tracks and reading order across breakpoints. The recent
/// column moves alongside the current track when both have room.
pub(super) fn shelves(
    s: &State,
    l: Layout,
    t: &Strings,
    space: super::HomeSpace,
    rows: &HomeRows,
) -> (Vec<El>, Vec<usize>) {
    let [width, height] = space.size;
    let history = !rows.recent.is_empty();
    let discover = !s.settings.hide_discover;
    let Some(first) = rows
        .recent
        .first()
        .copied()
        .or_else(|| rows.suggested.first().copied().filter(|_| discover))
    else {
        return (Vec::new(), Vec::new());
    };
    let room = width - 2. * PAGE_INSET;
    let context = if !history {
        t.from_library
    } else if s.selected == first && s.status.active() {
        t.now_playing
    } else if room < 320. * l.scale {
        t.resume_pick
    } else {
        t.keep_listening
    };
    let oldest = rows.oldest.filter(|_| discover);
    let mut shown = vec![first];
    shown.extend(
        rows.recent
            .iter()
            .copied()
            .skip(1)
            .filter(|i| Some(*i) != oldest),
    );
    let rest = &shown[1..];
    let beside = room >= 700. * l.scale.max(1.) && rest.len() >= 2;
    let column = if beside {
        (room * 0.36).clamp(240., 360.)
    } else {
        room
    };
    let size = [
        if beside {
            room - column - PAGE_INSET
        } else {
            room
        },
        height,
    ];
    let prefix = if history { "recent" } else { "tile" };
    let key = format!("{prefix}-{first}");
    let elapsed = if history {
        listening_seconds(s, first)
    } else {
        None
    };
    let state = (
        context,
        elapsed,
        size.map(f32::to_bits),
        s.selected == first,
        s.player.has_session,
        s.status.active(),
        s.settings.track_action,
        s.settings.pause_on_select,
    );
    let main = memo_shelf(s, l, t, width, &key, state, || {
        featured(s, l, t, size, first, context, elapsed).key(&key)
    });
    let related = discover && !s.hides_home(Section::ForYou) && !rows.related.is_empty();
    // A single related song doesn't need a full-width scrolling shelf. On a
    // wide Home, pair it with the other suggestion just below the lead.
    let pair =
        beside && space.queue_visible && oldest.is_some() && related && rows.related.len() == 1;
    let mut rediscover = oldest.map(|i| {
        suggestion(s, l, t, i, t.rediscover, !pair && size[0] >= 340. * l.scale)
            .key(format!("rediscover-{i}"))
    });
    let mut opening = Vec::new();
    if beside {
        let list = recents(s, l, t, column, rest, true);
        let mut lead = col().w(size[0]).gap(TILE_GAP).child(main);
        if !pair && let Some(card) = rediscover.take() {
            lead = lead.child(suggestion_row(l, size[0], card));
        }
        opening.push(
            row()
                .w_full()
                .gap(PAGE_INSET)
                .center_y()
                .child(lead)
                .child(list),
        );
    } else {
        opening.push(main);
        if !rest.is_empty() {
            opening.push(recents(s, l, t, column, rest, false));
        }
        if let Some(card) = rediscover.take() {
            opening.push(suggestion_row(l, room, card));
        }
    }
    shown.extend(oldest);
    if !space.queue_visible {
        opening.extend(upcoming_shelf(s, l, t, space.size));
    }
    if related && let [i] = rows.related[..] {
        let title = format!("{} {}", t.more_tracks_by, s.catalog.artist(first));
        let item = suggestion(s, l, t, i, &title, false).key(format!("related-{i}"));
        let cards = if let Some(other) = rediscover {
            let cell = |item: El| item.w(0.).min_w(0.).grow(1.);
            row()
                .w_full()
                .gap(PAGE_INSET)
                .child(cell(other))
                .child(cell(item))
        } else {
            item
        };
        opening.push(suggestion_row(l, room, cards).key("home-related"));
        shown.push(i);
    } else if related {
        opening.push(memo_shelf(
            s,
            l,
            t,
            width,
            "related-shelf",
            (first, &rows.related),
            || {
                let title = format!("{} {}", t.more_tracks_by, s.catalog.artist(first));
                let square = l.shelf_side(width);
                let items = rows.related.iter().map(|&i| {
                    l.home_cover(
                        s.cover_id(i),
                        square,
                        &s.catalog.tracks()[i].title,
                        s.playback_credit(i),
                        None,
                    )
                    .key(format!("related-{i}"))
                    .press_on_return()
                    .on_press(move |s: &mut State| s.select_track(i, None))
                    .holds(Some(Target::Track(i)))
                });
                l.home_shelf(&title, row().key("home-related").children(items))
            },
        ));
        shown.extend_from_slice(&rows.related);
    }
    (opening, shown)
}

#[test]
fn listening_card_and_recents_follow_visible_history() {
    use crate::navigation::Tab;
    use crate::tests::{album_runtime, tap};
    use girabrani_platform::Status;

    let mut rt = album_runtime(390., 1060., 1.);
    rt.update(|s, _| {
        s.style = girabrani_themes::Style::Liquid;
        s.tab = Tab::Home;
        s.query = Default::default();
        s.sync_playback(0, Status::Paused, 8500);
        s.recently_played = vec![0, 1, 3, 4, 5, 6];
        s.settings.track_action = 2;
    });
    rt.frame(0.016);
    let rect = |key: &str| rt.presented(key).unwrap().0;
    let [x, y, w, h] = rect("recent-0");
    let [left, _, side, ..] = rect("listening-art");
    assert!(w > h && left >= x && left + side <= rect("listening-title")[0]);
    assert!(rect("recent-1")[1] >= y + h);
    assert!(rect("recent-5")[0] > rect("recent-1")[0]);
    assert_eq!(rect("recent-5")[1], rect("recent-1")[1]);
    assert!(rt.find("related-2").unwrap().1 > rect("recent-1")[1]);
    assert!(rt.find("tile-2").is_none());
    tap(&mut rt, "rediscover-6");
    assert_eq!(rt.state.additions, [6]);
    assert_eq!(rt.state.player.elapsed(), 8500);
    rt.update(|s, _| {
        s.settings.filter.minimum_rating = 5;
        for i in [0, 1, 3] {
            s.ratings[i] = 5;
        }
    });
    rt.frame(0.016);
    assert!(rt.find("rediscover-6").is_none() && rt.find("related-2").is_none());
    assert!(rt.find("rediscover-3").unwrap().1 > rt.find("recent-0").unwrap().1);
    rt.update(|s, _| s.settings.hide_recent = true);
    rt.frame(0.016);
    assert!(rt.find("home-listening").is_none() && rt.find("recent-0").is_none());
    assert!(rt.find("tile-0").is_some());
}

#[test]
fn wide_home_pairs_the_single_related_track_without_changing_its_action() {
    use crate::navigation::Tab;
    use crate::tests::{album_runtime, tap};
    use girabrani_platform::Status;

    let mut rt = album_runtime(1360., 820., 1.);
    rt.update(|s, _| {
        s.style = Style::Liquid;
        s.tab = Tab::Home;
        s.query = Default::default();
        s.sync_playback(1, Status::Paused, 8500);
        s.recently_played = vec![1, 5, 0, 4, 3, 7];
        s.settings.track_action = 2;
    });
    rt.frame(0.016);
    let [x, y, w, ..] = rt.presented("rediscover-7").unwrap().0;
    let [left, top, ..] = rt.presented("related-6").unwrap().0;
    assert!(x + w <= left && y == top);
    tap(&mut rt, "related-6");
    assert_eq!(rt.state.additions, [6]);
    assert_eq!(rt.state.player.elapsed(), 8500);
}

#[test]
fn the_clock_and_the_button_activate_the_same_featured_track() {
    use crate::navigation::Tab;
    use crate::tests::{album_runtime, touch_edge};
    use girabrani_platform::Status;

    for style in [Style::Liquid, Style::Material, Style::Miuix] {
        for (width, control) in [(440., "listening-time"), (1360., "listening-action")] {
            let mut rt = album_runtime(width, 844., 1.);
            rt.update(move |s, _| {
                s.style = style;
                s.tab = Tab::Home;
                s.query = Default::default();
                s.output = Some(crate::Output::new(std::sync::Arc::new(|_, _, _| {})));
                s.sync_playback(1, Status::Paused, 8500);
                s.recently_played = vec![1, 2, 3];
                s.settings.track_action = 1;
            });
            rt.frame(0.016);
            let [x, y, w, h] = rt.presented("recent-1").unwrap().0;
            let [left, top, width, height] = rt.presented("listening-time").unwrap().0;
            assert!(left >= x && left + width <= x + w && top >= y && top + height <= y + h);
            touch_edge(&mut rt, control, 0.);
            assert!(rt.state.player.open, "{style:?}: {control}");
            assert_eq!(rt.state.selected, 1);
            assert_eq!(rt.state.player.elapsed(), 8500);
        }
    }
}

#[test]
fn reading_order_and_controls_survive_resizing_and_large_type() {
    use crate::navigation::Tab;
    use crate::tests::album_runtime;
    use girabrani_platform::Status;

    for style in [Style::Liquid, Style::Material, Style::Miuix] {
        for (width, height, scale) in [
            (320., 640., 1.),
            (390., 844., 2.),
            (430., 840., 1.),
            (960., 800., 1.),
            (1360., 820., 1.),
        ] {
            let mut rt = album_runtime(width, height, scale);
            rt.update(move |s, _| {
                s.style = style;
                s.tab = Tab::Home;
                s.query = Default::default();
                s.sync_playback(1, Status::Paused, 8500);
                s.recently_played = vec![1, 2, 3, 4, 5, 6];
            });
            rt.frame(0.016);
            if rt.find("desktop-queue").is_some() {
                assert!(rt.find("next-shelf").is_none());
                crate::tests::tap(&mut rt, "desktop-queue-handle");
            }
            let elements = rt.elements();
            let rect = |name| {
                elements
                    .iter()
                    .find(|e| !e.exiting && e.key.as_deref() == Some(name))
                    .unwrap_or_else(|| panic!("missing {name} for {style:?} at {width}"))
                    .rect
            };
            let [x, y, w, h] = rect("recent-1");
            assert!(x >= 0. && x + w <= width + 1.);
            for key in ["listening-title", "listening-art", "listening-action"] {
                let [left, top, cw, ch] = rect(key);
                assert!(
                    left >= x - 1.
                        && top >= y - 1.
                        && left + cw <= x + w + 1.
                        && top + ch <= y + h + 1.,
                    "{style:?} {width} {key} {:?} outside {:?}",
                    rect(key),
                    rect("recent-1")
                );
            }
            assert!(rect("listening-action")[2] >= crate::look::ACTION_TARGET);
            let [left, top, ..] = rect("recent-2");
            assert!(left >= x + w || top >= y + h);
            if scale == 2. {
                let [next_left, next_top, ..] = rect("recent-3");
                assert_eq!(next_left, left);
                assert!(next_top >= top + rect("recent-2")[3]);
            }
            assert!(rect("rediscover-6")[1] > rect("recent-5")[1]);
            assert!(rect("next-shelf")[1] > rect("rediscover-6")[1]);
            let [left, _, span, _] = rect("next-shelf");
            let [start, _, strip, _] = rect("home-next");
            assert_eq!((start, strip), (left, span), "{style:?} at {width}");
            if scale == 1. {
                assert_eq!(rect("listening-art")[0], start, "{style:?} at {width}");
            }
            assert!(rt.panic_report().is_none());
        }
    }
}

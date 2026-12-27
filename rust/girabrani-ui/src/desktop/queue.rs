use super::*;
use crate::knob::Press;
use girabrani_library::duration_ms;
use girabrani_themes::Style;
use std::sync::Arc;

const GAP: f32 = 4.;
const ROW: f32 = 60. + GAP;

/// A song on its way to another place in the pile.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Move {
    id: usize,
    to: usize,
}

/// The songs still to come, then the ones already heard.
fn pile(s: &State) -> (Vec<usize>, usize) {
    let mut ids = s.displayed_queue();
    let Some(at) = ids.iter().position(|&i| i == s.selected) else {
        let ahead = ids.len();
        return (ids, ahead);
    };
    ids.rotate_left(at);
    ids.remove(0);
    let ahead = ids.len() - at;
    (ids, ahead)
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
    let (mut ids, ahead) = pile(s);
    ids.truncate(ahead);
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
            let heights: Vec<_> = ids.iter().map(|_| ROW).collect();
            let to = landing(&heights, from, drag.dy);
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
            let neighbor = ids[moved.to];
            s.edit_queue(|queue| {
                queue.retain(|&i| i != id);
                if let Some(at) = queue.iter().position(|&i| i == neighbor) {
                    queue.insert(at + usize::from(moved.to > from), id);
                }
            });
        }
    }
}

pub(super) fn panel(
    s: &State,
    l: Layout,
    t: &'static Strings,
    width: f32,
    height: f32,
    [effects, covered]: [bool; 2],
) -> El {
    let (mut ids, ahead) = pile(s);
    let left: u64 = ids[..ahead]
        .iter()
        .map(|&i| u64::from(duration_ms(i)))
        .sum();
    let left = player::time((left / 1000) as u32);
    let moving = s.desktop_move;
    if let Some(Move { id, to }) = moving
        && let Some(from) = ids[..ahead].iter().position(|&i| i == id)
    {
        ids.remove(from);
        ids.insert(to.min(ahead - 1), id);
    }
    let summary = row()
        .w_full()
        .center_y()
        .pl(8.)
        .child(
            l.home_label(
                &library::track_summary(&s.displayed_queue(), t),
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
    let list = library::track_rows(
        s,
        list,
        ids.into(),
        ROW,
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
                    .pt(if at == 0 { 4. } else { 20. })
                    .pb(8.)
                    .child(l.home_label(title, 18., 700., l.primary).grow(1.).min_w(0.))
                    .child(l.home_label(&size, 13., 560., l.secondary))
            });
            let i = ids[at];
            group.child(
                col()
                    .w_full()
                    .pb(GAP)
                    .key(format!("desktop-entry-{i}"))
                    .children(heading)
                    .child(strip(s, l, t, i, at < ahead)),
            )
        },
    );
    col()
        .key("desktop-queue")
        .min_h(0.)
        .grow(1.)
        .w_full()
        .child(stage(s, l, t, width, height, [effects, covered]))
        .child(list)
        .child(l.divider(8.))
        .child(summary)
}

/// The song on now: its sleeve, with the record turning halfway out of it.
fn stage(
    s: &State,
    l: Layout,
    t: &Strings,
    width: f32,
    height: f32,
    [effects, covered]: [bool; 2],
) -> El {
    let i = s.selected;
    let cover = s.cover_id(i);
    let name = &s.catalog.tracks()[i].title;
    let artist = s.playback_credit(i);
    let side = ((width - 16.) / 1.46).min(height * 0.27).max(96.);
    let disc = side * 0.96;
    let radius = match l.style {
        Style::Liquid => 8.,
        Style::Material => 22.,
        Style::Miuix => 14.,
    };
    let sleeve = el()
        .absolute(0., 0.)
        .size(side, side)
        .clip_rounded(radius)
        .continuous_corners()
        .shadow(5., 16., Color::BLACK.alpha(0.30))
        .pixels(art::large(cover));
    let record = el()
        .key("desktop-record")
        .absolute(side * 0.5, (side - disc) * 0.5)
        .size(disc, disc)
        .child(player::stage_record(s, disc, effects, covered));
    let words = row()
        .w_full()
        .center_y()
        .gap(4.)
        .child(
            col()
                .grow(1.)
                .min_w(0.)
                .gap(3.)
                .child(l.home_label(name, 20., 720., l.primary).truncate())
                .child(l.home_label(artist, 14., 470., l.secondary).truncate()),
        )
        .child(pages::more(i, l, t).key(format!("desktop-more-{i}")));
    col()
        .w_full()
        .key("desktop-current")
        .px(8.)
        .pt(6.)
        .pb(12.)
        .gap(10.)
        .child(
            el().key(format!("desktop-track-{i}"))
                .size(side * 0.5 + disc, side)
                .role("button")
                .focusable(true)
                .press_on_return()
                .label(format!("{}: {name}, {artist}", t.now_playing))
                .pressed(l, 0.98)
                .press_scale_snap_reduced_motion(true)
                .on_press(|s: &mut State| s.player.expand())
                .child(record)
                .child(sleeve),
        )
        .child(words)
}

fn strip(s: &State, l: Layout, t: &Strings, i: usize, moves: bool) -> El {
    let title = &s.catalog.tracks()[i].title;
    let credit = s.playback_credit(i);
    let length = player::time(duration_ms(i) / 1000);
    let held = s.desktop_move.is_some_and(|m| m.id == i);
    let words = col()
        .grow(1.)
        .min_w(0.)
        .gap(2.)
        .child(l.home_label(title, 15., 620., l.primary).truncate())
        .child(l.home_label(credit, 13., 440., l.secondary).truncate());
    let button = row()
        .grow(1.)
        .min_w(0.)
        .h_full()
        .center_y()
        .gap(12.)
        .key(format!("desktop-track-{i}"))
        .role("button")
        .focusable(true)
        .press_on_return()
        .label(format!("{title}, {credit}"))
        .on_press(move |s: &mut State| s.request(i, !s.settings.pause_on_select))
        .child(l.record_art(s.cover_id(i), 46.))
        .child(words)
        .child(
            l.home_label(&length, 12., 500., l.secondary)
                .key(format!("desktop-duration-{i}")),
        );
    let mut item = row()
        .w_full()
        .h(ROW - GAP)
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
    use super::{Route, landing};
    use crate::{
        Output, Tab,
        tests::{album_runtime, tap},
    };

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

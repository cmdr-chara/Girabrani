use super::{Feature, HomeRows, Layout, Section, State, Strings, featured};
use crate::held::{Holds, Target};
use rune::{El, row};

pub(super) fn shelves(
    s: &State,
    l: Layout,
    t: &Strings,
    width: f32,
    rows: &HomeRows,
    displayed: &mut Vec<usize>,
) -> Vec<El> {
    let first = displayed[0];
    let history = !rows.recent.is_empty();
    let context = if !history {
        t.from_library
    } else if s.selected == first && s.status.active() {
        t.now_playing
    } else {
        t.resume_pick
    };
    let discover = !s.settings.hide_discover;
    let second = if !discover {
        None
    } else if let Some(i) = rows.oldest.filter(|&i| i != first) {
        Some((i, t.rediscover))
    } else {
        rows.suggested
            .iter()
            .copied()
            .find(|&i| i != first && s.cover_id(i) != s.cover_id(first))
            .or_else(|| rows.suggested.iter().copied().find(|&i| i != first))
            .map(|i| (i, t.explore))
    };
    let room = width - 32.;
    // Show both listening choices in full when the labels have room.
    let side = if second.is_some() {
        ((room - 12.) / 2.)
            .clamp(138. * l.scale, 232. * l.scale)
            .min(room)
    } else {
        (room * 0.55)
            .clamp(156. * l.scale, 232. * l.scale)
            .min(room)
    };
    let mut cards = row().key("home-picks");
    displayed.clear();
    for (i, caption) in [(first, context)].into_iter().chain(second) {
        let prefix = if rows.recent.contains(&i) {
            "recent"
        } else {
            "tile"
        };
        let card = featured(s, l, t, [side, side], i, caption, Feature::Pick);
        cards = cards.child(card.key(format!("{prefix}-{i}")));
        displayed.push(i);
    }
    let mut opening = vec![l.shelf(cards)];
    let square = ((room - 24.) / 2.5).clamp(112., 172.);
    let mut add_strip = |title: &str, key: &str, prefix: &str, ids: &[usize]| {
        let mut items = Vec::new();
        for &i in ids {
            if displayed.contains(&i) {
                continue;
            }
            let cover = l.home_cover(
                s.cover_id(i),
                square,
                &s.catalog.tracks()[i].title,
                s.playback_credit(i),
                None,
            );
            items.push(
                cover
                    .key(format!("{prefix}-{i}"))
                    .press_on_return()
                    .on_press(move |s: &mut State| s.select_track(i, None))
                    .holds(Some(Target::Track(i))),
            );
            displayed.push(i);
        }
        if !items.is_empty() {
            opening.push(l.home_shelf(title, row().key(key).children(items)));
        }
    };
    add_strip(t.recent_short, "home-listening", "recent", &rows.recent);
    if discover && !s.hides_home(Section::ForYou) && !rows.related.is_empty() {
        let title = format!("{} {}", t.more_tracks_by, s.catalog.artist(first));
        add_strip(&title, "home-related", "related", &rows.related);
    }
    opening
}

#[test]
fn liquid_picks_follow_visible_history_and_leave_recents_in_one_row() {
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
    assert!(h > w && rect("recent-6")[0] >= x + w && rect("recent-6")[1] == y);
    assert!(rect("recent-1")[1] >= y + h);
    assert_eq!(rect("recent-1")[1], rect("recent-5")[1]);
    assert!(rect("related-2")[1] > rect("recent-1")[1]);
    assert!(rt.find("tile-2").is_none());
    tap(&mut rt, "recent-6");
    assert_eq!(rt.state.additions, [6]);
    assert_eq!(rt.state.player.elapsed(), 8500);
    rt.update(|s, _| {
        s.settings.filter.minimum_rating = 5;
        for i in [0, 1, 3] {
            s.ratings[i] = 5;
        }
    });
    rt.frame(0.016);
    assert!(rt.find("recent-6").is_none() && rt.find("related-2").is_none());
    assert_eq!(
        rt.find("recent-3").unwrap().1,
        rt.find("recent-0").unwrap().1
    );
    rt.update(|s, _| s.settings.hide_recent = true);
    rt.frame(0.016);
    assert!(rt.find("home-listening").is_none() && rt.find("recent-0").is_none());
    assert!(rt.find("tile-0").is_some());
}

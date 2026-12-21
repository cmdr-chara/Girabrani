use super::{
    Layout, State, Tab, art,
    library::{self, Page},
    navigation,
    pages::{self, Route},
    player, settings,
    strings::Strings,
};
use crate::held::{Holds, Target};
use rune::{El, ScrollSpec, Tx, col, el, icon, row};

fn scroll_area() -> El {
    col()
        .w_full()
        .grow(1.)
        .min_h(0.)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .scroll_edge_fade(12.)
}

pub(super) fn show(s: &mut State, route: Route, tx: &mut Tx) {
    if s.settings.open {
        s.settings.close();
    }
    s.show(route, tx);
}

pub(super) fn sidebar(s: &State, l: Layout, t: &Strings) -> El {
    let mut links = scroll_area().key("desktop-navigation");
    for (tab, key, title, symbol) in [
        (Tab::Home, "tab-home", t.home, &navigation::HOME),
        (
            Tab::Search,
            "tab-search",
            t.search_short,
            &navigation::SEARCH,
        ),
        (Tab::Library, "tab-library", t.library, &navigation::LIBRARY),
    ] {
        let active = !s.settings.open
            && s.tab == tab
            && (tab != Tab::Library || s.collection == Page::Overview);
        links = links.child(l.desktop_link(title, symbol, active).key(key).on_press(
            move |s: &mut State, tx: &mut Tx| {
                if tab == Tab::Library
                    && s.tab == tab
                    && s.collection != Page::Overview
                    && !s.settings.open
                {
                    s.history.clear();
                    s.collection = Page::Overview;
                    s.query = Default::default();
                    s.favorites_only = false;
                    s.scroll_positions[Tab::Library as usize] = 0.;
                }
                tab.select(s, tx);
            },
        ));
    }
    links = links.child(l.divider(0.).my(12.));
    for (page, key, symbol) in [
        (Page::Artists, "desktop-artists", &library::ARTIST),
        (Page::Albums, "desktop-albums", &library::ALBUM),
        (Page::Songs, "desktop-songs", &library::NOTE),
        (Page::Favorites, "desktop-favorites", &player::HEART),
    ] {
        let active = !s.settings.open
            && s.tab == Tab::Library
            && (s.collection == page
                || matches!(
                    (s.collection, page),
                    (Page::Artist(_), Page::Artists) | (Page::Album, Page::Albums)
                ));
        links = links.child(
            l.desktop_link(page.title(t), symbol, active)
                .key(key)
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    if s.settings.open {
                        s.settings.close();
                    }
                    if s.tab == Tab::Library && s.collection == page {
                        tx.scroll_to_instant("viewport", 0., 0.);
                    } else {
                        page.open(s, tx);
                    }
                }),
        );
    }
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    {
        links = links.child(pages::music::link(l, t, true));
    }
    if !s.settings.hide_lists {
        links = links.child(l.divider(0.).my(12.)).child(
            l.desktop_link(t.playlists, &player::LIST, false)
                .key("desktop-lists")
                .on_press(|s: &mut State, tx: &mut Tx| show(s, Route::Lists, tx)),
        );
        for (i, list) in s.pages.lists.iter().enumerate() {
            let covers: Vec<_> = s
                .playlist_ids(list)
                .into_iter()
                .take(4)
                .map(|id| s.cover_id(id))
                .collect();
            links = links.child(
                row()
                    .w_full()
                    .min_h(48.)
                    .px(10.)
                    .gap(12.)
                    .center_y()
                    .radius(12.)
                    .key(format!("desktop-list-{i}"))
                    .role("button")
                    .focusable(true)
                    .label(list.name.clone())
                    .hover_fill(l.primary.alpha(0.07))
                    .press_fill(l.accent.alpha(0.14))
                    .on_press(move |s: &mut State, tx: &mut Tx| show(s, Route::List(i), tx))
                    .holds(Some(Target::List(i)))
                    .child(l.playlist_art(&covers, 32., 6.))
                    .child(
                        l.home_label(&list.name, 14., 480., l.primary)
                            .grow(1.)
                            .min_w(0.),
                    ),
            );
        }
    }
    let brand = row()
        .center_y()
        .px(12.)
        .gap(10.)
        .min_h(48.)
        .child(icon(&library::NOTE, 25.).color(l.accent))
        .child(l.home_label("Girabrani", 21., 720., l.primary));
    l.desktop_panel(
        col()
            .key("desktop-sidebar")
            .gap(12.)
            .child(brand)
            .child(links)
            .child(
                l.desktop_link(t.settings, &navigation::SETTINGS, s.settings.open)
                    .key("settings")
                    .on_press(settings::show_overview),
            ),
    )
}

pub(super) fn panel(
    s: &State,
    l: Layout,
    t: &Strings,
    width: f32,
    height: f32,
    effects: bool,
    covered: bool,
) -> El {
    let tab = |key: &str, title: &str, lyrics: bool| {
        let selected = s.desktop_lyrics == lyrics;
        row()
            .key(key)
            .role("button")
            .label(title)
            .focusable(true)
            .a11y_selected(selected)
            .grow(1.)
            .min_w(0.)
            .h(44.)
            .center()
            .radius(18.)
            .fill(l.accent.alpha(if selected { 0.18 } else { 0. }))
            .hover_fill(l.accent.alpha(0.12))
            .on_press(move |s: &mut State| s.desktop_lyrics = lyrics)
            .child(l.home_label(
                title,
                15.,
                630.,
                if selected { l.accent } else { l.secondary },
            ))
    };
    let tabs = row()
        .w_full()
        .gap(4.)
        .padding(4.)
        .radius(22.)
        .fill(l.primary.alpha(0.055))
        .child(tab("desktop-show-queue", t.queue, false))
        .child(tab("desktop-show-lyrics", t.lyrics, true));
    let panel = col().key("desktop-panel").gap(10.).child(tabs);
    let body = if s.desktop_lyrics {
        if covered {
            el()
        } else {
            let mut lyrics_layout = l;
            lyrics_layout.scale *= 0.72;
            super::lyrics::panel(
                s,
                lyrics_layout,
                t,
                width - 24.,
                (height - 94.).max(1.),
                s.player.elapsed(),
                effects,
            )
            .key("desktop-lyrics")
        }
    } else {
        queue(s, l, t)
    };
    l.desktop_panel(panel.child(body))
}

fn queue(s: &State, l: Layout, t: &Strings) -> El {
    let queue = s.displayed_queue();
    let heading = row()
        .w_full()
        .center_y()
        .pl(8.)
        .child(
            l.home_label(&library::song_count(queue.len(), t), 15., 550., l.secondary)
                .grow(1.),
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
    let mut list = scroll_area()
        .key("desktop-queue-list")
        .gap(4.)
        .on_mount_any(move |tx| tx.scroll_to_y_f64("desktop-queue-list", offset))
        .on_scroll_offset_state(|s: &mut State, pos, tx| {
            s.desktop_queue_offset = pos.offset[1].into();
            tx.live_only();
        });
    let mut upcoming = false;
    for i in queue {
        let selected = s.selected == i;
        if selected || upcoming {
            let title = if selected { t.now_playing } else { t.upcoming };
            list = list.child(
                l.home_label(title, 13., 570., l.secondary)
                    .key(if selected {
                        "desktop-current"
                    } else {
                        "desktop-upcoming"
                    })
                    .px(8.)
                    .pt(12.)
                    .pb(4.),
            );
        }
        upcoming = selected;
        let name = &s.catalog.tracks()[i].title;
        let artist = s.playback_credit(i);
        let side = if selected { 48. } else { 38. };
        let info = col()
            .grow(1.)
            .min_w(0.)
            .gap(3.)
            .child(l.home_label(name, 14., 600., if selected { l.accent } else { l.primary }))
            .child(l.home_label(artist, 12.5, 440., l.secondary));
        let button = row()
            .grow(1.)
            .min_w(0.)
            .min_h(52.)
            .center_y()
            .pl(8.)
            .py(7.)
            .gap(10.)
            .role("button")
            .focusable(true)
            .label(format!("{name}, {artist}"))
            .key(format!("desktop-track-{i}"))
            .on_press(move |s: &mut State| {
                if selected {
                    s.player.expand()
                } else {
                    s.request(i, !s.settings.pause_on_select)
                }
            })
            .child(
                el().size(side, side)
                    .radius(7.)
                    .pixels(art::sleeve(s.cover_id(i))),
            )
            .child(info);
        let item = row()
            .w_full()
            .key(format!("desktop-item-{i}"))
            .center_y()
            .hover_fill(l.accent.alpha(0.11))
            .press_fill(l.accent.alpha(0.17))
            .child(button)
            .child(pages::more(i, l, t).key(format!("desktop-more-{i}")));
        list = list.child(l.queue_row(item, selected));
    }
    col()
        .key("desktop-queue")
        .min_h(0.)
        .grow(1.)
        .w_full()
        .child(heading)
        .child(list)
}

#[cfg(all(test, not(any(target_os = "android", target_os = "ios"))))]
mod tests {
    use super::*;
    use crate::tests::{album_runtime, tap};
    use std::sync::Arc;

    #[test]
    fn desktop_queue_follows_collection_and_survives_resize() {
        let mut rt = album_runtime(1180., 730., 1.);
        rt.update(|s, _| {
            s.output = Some(crate::Output::new(Arc::new(|_, _, _| {})));
        });
        rt.frame(0.016);
        tap(&mut rt, "desktop-artists");
        tap(&mut rt, "credit-Echo Park");
        tap(&mut rt, "play-artist");
        assert!(!rt.state.player.open);
        assert_eq!(rt.state.queue, [1, 6]);
        assert!(rt.find("desktop-track-0").is_none());
        tap(&mut rt, "desktop-track-6");
        assert_eq!(rt.state.selected, 6);
        tap(&mut rt, "previous");
        assert_eq!(rt.state.selected, 1);
        tap(&mut rt, "artist-album");
        tap(&mut rt, "play-album");
        assert_eq!(rt.state.queue, (0..8).collect::<Vec<_>>());
        tap(&mut rt, "desktop-manage");
        assert_eq!(rt.state.pages.current(), Some(Route::Queue));
        tap(&mut rt, "page-back");
        tap(&mut rt, "shuffle-album");
        let order = rt.state.queue.clone();
        tap(&mut rt, "desktop-show-lyrics");
        assert!(rt.find("lyrics-list").is_some());
        assert!(rt.find("play").is_some());
        tap(&mut rt, "desktop-show-queue");
        assert!(rt.find("desktop-queue-list").is_some());
        assert_eq!(rt.state.queue, order);
        assert_eq!(
            rt.state.before_shuffle.as_deref(),
            Some(&[0, 1, 2, 3, 4, 5, 6, 7][..])
        );
        assert!(rt.find("search").is_some());
        rt.update(|s, _| s.query = rune::TextEdit::new("echo park"));
        rt.frame(0.016);
        rt.set_viewport((430., 840.), 1.);
        rt.frame(0.016);
        assert!(rt.find("search").is_some());
        assert!(rt.find("track-1").is_some() && rt.find("track-0").is_none());
        rt.update(|s, _| s.query = rune::TextEdit::default());
        rt.frame(0.016);
        assert!(rt.find("search").is_none());
        assert!(rt.find("desktop-queue").is_none());
        assert!(rt.find("play-album").is_some());
        tap(&mut rt, "tab-home");
        assert!(rt.state.tab == Tab::Home);
        rt.set_viewport((1180., 730.), 1.);
        rt.frame(0.016);
        tap(&mut rt, "tab-library");
        assert_eq!(rt.state.collection, Page::Album);
        assert_eq!(rt.state.queue, order);
        assert!(rt.find("desktop-queue").is_some());
        tap(&mut rt, "settings");
        assert!(rt.state.settings.open);
        assert!(rt.back_gesture(rune::BackGestureEvent::Committed));
        rt.set_system_text_scale(2.);
        rt.frame(0.016);
        tap(&mut rt, "play-album");
        assert!(rt.state.player.open);
        assert_eq!(rt.state.queue, (0..8).collect::<Vec<_>>());
    }
}

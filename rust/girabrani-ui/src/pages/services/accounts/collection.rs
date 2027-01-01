//! Connected services share the same playlist layout and account controls.
use super::*;
use rune::{Color, Icon, icon};

pub(super) fn view(s: &State, account: &Account, l: Layout, t: &Strings, width: f32) -> El {
    let service = account.service();
    let form = &s.pages.accounts.form;
    let mut body = col().key("account-collection").w_full().gap(14.);
    if let Some(i) = form.selected
        && let Some(title) = account.playlists().nth(i)
        && let Some(link) = account.link(i)
    {
        body = body.child(detail(s, service, (i, title, link), l, t).key("account-detail"));
    } else {
        body = body
            .child(shortcuts(service, l, t, width))
            .child(playlists(s, account, l, t, width).key("account-playlists"));
        if service == Service::YouTube {
            body = body.child(saved::account_links(&form.saved, l, t).key("account-links"));
        }
    }
    if s.pages.services.failed {
        body = body.child(notice(t.service_failed, l, true).key("account-error"));
    }
    body.child(footer(service, l, t, width).key("account-footer"))
}

fn shortcuts(service: Service, l: Layout, t: &Strings, width: f32) -> El {
    let button = |symbol: &'static Icon, label: &str, tint: Color| {
        row()
            .role("button")
            .focusable(true)
            .press_on_return()
            .label(label)
            .min_h(58.)
            .min_w(0.)
            .center()
            .gap(9.)
            .padding(8.)
            .radius(l.tokens().group_radius.min(22.))
            .continuous_corners()
            .fill(tint.alpha(0.13))
            .hover_fill(tint.alpha(0.19))
            .press_fill(tint.alpha(0.24))
            .child(icon(symbol, 22.).color(tint))
            .child(
                l.preference_label(label, 16., 590., l.primary)
                    .min_w(0.)
                    .shrink(),
            )
    };
    let search = button(&crate::navigation::SEARCH, t.search_short, l.accent);
    if service != Service::YouTube {
        return search
            .key("account-search")
            .label(t.search_web.replace("%s", service.name()))
            .w_full()
            .on_press(move |s: &mut State, tx: &mut Tx| sources::search_service(s, tx, service));
    }
    let search = search
        .key("youtube-search")
        .label(t.youtube_search)
        .on_press(|s: &mut State, tx: &mut Tx| s.show(Route::YouTube, tx));
    let heart = Color::srgb(if l.dark { 0xff7392 } else { 0xc52c54 });
    let liked = button(&player::HEART_FILLED, t.youtube_likes, heart)
        .key("youtube-liked")
        .on_press(videos::liked);
    if width < 290. * l.scale {
        col()
            .w_full()
            .gap(10.)
            .child(search.w_full())
            .child(liked.w_full())
    } else {
        row()
            .w_full()
            .gap(10.)
            .child(search.w(0.).grow(1.))
            .child(liked.w(0.).grow(1.))
    }
    .key("account-shortcuts")
}

fn playlist_commands(panel: &saved::Panel, l: Layout, t: &Strings) -> El {
    let command = |key: &str, symbol: &'static Icon, text: &str, hint: &str| {
        row()
            .key(key)
            .role("button")
            .focusable(true)
            .tab_always(true)
            .press_on_return()
            .label(hint)
            .help(hint)
            .center()
            .min_h(46.)
            .px(8.)
            .gap(5.)
            .radius(16.)
            .hover_fill(l.accent.alpha(0.08))
            .press_fill(l.accent.alpha(0.15))
            .child(icon(symbol, 17.).color(l.accent))
            .child(l.preference_label(text, 14., 590., l.accent))
    };
    row()
        .gap(2.)
        .flex_wrap()
        .child(
            command("youtube-import", &COPY, t.import_short, t.youtube_import)
                .expanded(panel.is_open())
                .on_press(saved::toggle_import),
        )
        .child(
            command("youtube-create", &ADD, t.create_short, t.youtube_private)
                .on_press(edits::create),
        )
}

fn artwork(s: &State, service: Service, i: usize, side: f32, l: Layout) -> El {
    // Reuse the artwork already loaded for Home, including its offline fallback.
    let cover = s
        .pages
        .accounts
        .shelves
        .iter()
        .find(|shelf| shelf.service == service)
        .and_then(|shelf| shelf.items.get(i))
        .and_then(|(_, cover)| cover.as_ref());
    service_cover(l, cover, side, &player::LIST)
}

fn playlists(s: &State, account: &Account, l: Layout, t: &Strings, width: f32) -> El {
    let service = account.service();
    let form = &s.pages.accounts.form;
    let start = form.start;
    let count = account.playlists().len();
    let saved_count = account.saved_playlist_count();
    let end = (start + PAGE).min(count);
    let heading = |name: &str, total: usize| {
        l.home_label(&format!("{name} · {total}"), 19., 640., l.primary)
            .pl(4.)
    };
    let title = heading(t.playlists, count);
    let mut body = col().w_full().gap(6.);
    if service == Service::YouTube {
        let actions = playlist_commands(&form.saved, l, t);
        body = if width < 310. * l.scale {
            body.child(title.w_full()).child(actions.w_full())
        } else {
            body.child(
                row()
                    .w_full()
                    .center_y()
                    .child(title.grow(1.))
                    .child(actions),
            )
        };
        if let Some(panel) = saved::panel(&form.saved, l, t) {
            body = body.child(panel.key("account-import-panel"));
        }
    } else {
        body = body.child(title);
    }
    if count == 0 {
        return body.child(note(t.account_empty, l));
    }
    let grid = width >= 500. * l.scale;
    let gap = 14.;
    let side = if grid { (width - 2. * gap) / 3. } else { 52. };
    for (range, name, total) in [
        (start..end.min(saved_count), t.youtube_saved, saved_count),
        (
            start.max(saved_count)..end,
            t.youtube_owned,
            count - saved_count,
        ),
    ] {
        if range.is_empty() {
            continue;
        }
        if saved_count > 0 {
            body = body.child(
                section(&format!("{name} · {total}"), l)
                    .key(format!("account-heading-{}", range.start)),
            );
        }
        let items = account
            .playlists()
            .enumerate()
            .skip(range.start)
            .take(range.len())
            .map(|(i, name)| {
                let cover = artwork(s, service, i, side, l);
                let item = if grid {
                    l.shelf_tile(name, None, cover, side).gap(8.)
                } else {
                    l.media_row(name, None, cover)
                        .px(4.)
                        .py(5.)
                        .radius(12.)
                        .hover_fill(l.primary.alpha(0.06))
                        .child(icon(&library::CHEVRON, 15.).color(l.secondary))
                };
                item.key(format!("account-list-{i}"))
                    .press_on_return()
                    .on_press(move |s: &mut State, tx: &mut Tx| {
                        if service == Service::YouTube {
                            videos::playlist(s, tx, i);
                        } else {
                            select(s, tx, Some(i), start);
                        }
                    })
            });
        let list = if grid {
            row().gap(gap).flex_wrap()
        } else {
            col().gap(2.)
        };
        body = body.child(
            list.key(format!("account-items-{}", range.start))
                .w_full()
                .children(items),
        );
    }
    if start > 0 {
        body = body.child(text_action("account-previous", t.back, l).on_press(
            move |s: &mut State, tx: &mut Tx| select(s, tx, None, start.saturating_sub(PAGE)),
        ));
    }
    if end < count {
        body = body.child(
            text_action("account-more", t.account_more, l)
                .on_press(move |s: &mut State, tx: &mut Tx| select(s, tx, None, end)),
        );
    }
    body
}

fn detail(
    s: &State,
    service: Service,
    (index, name, link): (usize, &str, &str),
    l: Layout,
    t: &Strings,
) -> El {
    let start = s.pages.accounts.form.start;
    let mut body = col()
        .w_full()
        .gap(12.)
        .child(
            command(
                row().key("account-lists"),
                &crate::look::BACK,
                t.playlists,
                l,
            )
            .on_press(move |s: &mut State, tx: &mut Tx| select(s, tx, None, start)),
        )
        .child(media_context(
            artwork(s, service, index, 64., l),
            name,
            service.name(),
            l,
        ));
    let play_list = move |embedded| {
        move |s: &mut State, tx: &mut Tx| {
            if let Some(link) = s.pages.accounts.selected_link(service).map(str::to_owned) {
                play(s, tx, &link, embedded);
            }
        }
    };
    let mut actions = Vec::new();
    if cfg!(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "android"
    )) && Stream::parse(link).is_some()
    {
        actions.push(
            command(
                row().key("account-play"),
                &crate::controls::PLAYER_PLAY,
                t.embed_player,
                l,
            )
            .on_press(play_list(true)),
        );
    }
    actions.push(
        command(
            row().key("account-external"),
            &videos::EXTERNAL,
            &t.external_player.replace("%s", service.name()),
            l,
        )
        .on_press(play_list(false)),
    );
    let local = girabrani_library::local_count() > 0;
    if service != Service::Tidal && local {
        actions.push(
            command(
                row().key("account-match"),
                &library::NOTE,
                t.account_match,
                l,
            )
            .on_press(move |s: &mut State, tx: &mut Tx| match_local(s, tx, service, index)),
        );
    }
    body = body.child(commands(actions, l));
    if service != Service::Tidal && !local {
        body = body.child(note(t.playlist_needs_music, l));
    }
    body
}

fn footer(service: Service, l: Layout, t: &Strings, width: f32) -> El {
    let status = row()
        .min_w(0.)
        .center_y()
        .gap(8.)
        .child(mark(service, 24.))
        .child(
            l.preference_label(t.account_connected, 14., 480., l.secondary)
                .min_w(0.)
                .shrink(),
        );
    let disconnect = row()
        .key("account-disconnect")
        .role("button")
        .label(t.disconnect)
        .help(t.disconnect)
        .focusable(true)
        .press_on_return()
        .min_h(48.)
        .px(8.)
        .radius(16.)
        .center()
        .hover_fill(l.primary.alpha(0.06))
        .press_fill(l.primary.alpha(0.12))
        .child(l.preference_label(
            t.disconnect_short,
            14.,
            540.,
            Color::srgb(l.tokens().destructive),
        ))
        .on_press(move |s: &mut State, tx: &mut Tx| {
            s.pages.accounts.disconnect(service);
            if service == Service::YouTube {
                s.pages.youtube_home = Default::default();
            }
            s.pages.sources.reset_results();
            s.pages.artist_sources.reset_results();
            sources::load_artist(s);
            select(s, tx, None, 0);
        });
    if width < 245. * l.scale {
        col()
            .w_full()
            .gap(4.)
            .child(status.self_center())
            .child(disconnect.self_center())
    } else {
        row()
            .w_full()
            .center_y()
            .pl(5.)
            .child(status.grow(1.))
            .child(disconnect)
    }
}

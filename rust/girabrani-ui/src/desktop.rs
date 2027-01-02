use super::{
    Layout, State, Tab, art, controls,
    library::{self, Page},
    navigation,
    pages::{self, Route},
    player, settings,
    strings::Strings,
};
use crate::held::Target;
use rune::{Color, Cx, El, ScrollSpec, Tx, col, el, icon, row};

#[cfg(target_os = "windows")]
mod caption;
mod columns;
pub(crate) use columns::Columns;
pub(super) mod history;
#[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
pub(super) mod mini;
#[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
pub(super) mod playlist_drop;
pub(super) mod profile;
mod queue;
pub(super) use queue::toggle;
#[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
pub(super) use queue::toggle_queue;

#[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
pub(super) const TITLEBAR: rune::Titlebar = rune::Titlebar::new(40.)
    .own_frame(true)
    .controls(!cfg!(target_os = "windows"));

/// The strip left for the window's own buttons once the title bar goes away.
pub(super) const COMPACT_BAR: f32 = 32.;

#[cfg(test)]
pub(crate) fn simulate_titlebar(rt: &mut rune::Runtime<State>) {
    // Rune's headless Linux backend reports zero native titlebar height.
    // Supply the same inset that a host with a custom frame would provide.
    #[cfg(target_os = "linux")]
    {
        let bar = rt.titlebar_set().over(TITLEBAR);
        rt.set_chrome_insets(rune::ChromeInsets::new(0., 0., bar.height()));
    }
    #[cfg(not(target_os = "linux"))]
    rt.headless_chrome(rune::Chrome::DEFAULT, Some(TITLEBAR), false);
}

/// Phone-sized windows drop the title bar and keep only the window's buttons.
pub(super) fn compact(cx: &Cx<State>) -> bool {
    cx.window_width() < 500.
}

pub(super) fn wide(s: &State, cx: &Cx<State>) -> bool {
    Columns::for_window(s, cx) != Columns::Single
}

pub(super) fn tool(s: &State, cx: &Cx<State>) -> Option<Route> {
    let tool = s
        .pages
        .current()
        .filter(|route| {
            if wide(s, cx) {
                route.desktop_tool()
            } else {
                !s.pages.all_in_settings() && route.compact_panel(s)
            }
        })
        .filter(|_| !in_settings(s, cx));
    // The full-screen turntable belongs to first run, even after cancelling a dialog.
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    let tool = tool.filter(|route| {
        *route != Route::OpenMusic || s.music_deferred || !s.catalog.tracks().is_empty()
    });
    tool
}

/// The page on top belongs to the Settings column, so it covers nothing else.
pub(super) fn in_settings(s: &State, cx: &Cx<State>) -> bool {
    settings_page(s, cx).is_some() && s.pages.in_settings == s.pages.stack.len()
}

/// The page on top was opened in Settings before the player, so the player lies over it.
pub(super) fn behind_player(s: &State) -> bool {
    s.player.open && s.pages.all_in_settings()
}

pub(super) fn settings_page(s: &State, cx: &Cx<State>) -> Option<Route> {
    let at = s.pages.in_settings.checked_sub(1)?;
    (s.settings.open && wide(s, cx)).then(|| s.pages.stack[at].0)
}

/// A page hides the player. A floating tool leaves it visible around its edges.
pub(super) fn hides_player(s: &State, cx: &Cx<State>) -> bool {
    s.pages.covers_player() && !behind_player(s) && tool(s, cx).is_none() && !in_settings(s, cx)
}

pub(super) fn bar_height(cx: &Cx<State>) -> f32 {
    if cx.is_full_screen() {
        0.
    } else {
        cx.chrome_insets().height
    }
}

fn brand(side: f32, size: f32, ink: Color, accent: Color) -> El {
    row()
        .center_y()
        .gap(9.)
        .child(icon(&crate::look::welcome::MARK, side).color(accent))
        .child(crate::label("Girabrani", size, 710., ink))
}

/// Only the corners need masking. Keep the scrolling page and its glass
/// overlays out of a full-window clipping layer.
pub(super) fn content_edge(
    l: Layout,
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
    queue_width: Option<f32>,
) -> El {
    let radius = 12.;
    let frame = l.desktop_frame();
    // Opaque ink keeps the glass rim from darkening the vertical stroke.
    let line = frame.mix(l.primary, if l.dark { 0.025 } else { 0.15 });
    let corner = |center| {
        el().size(radius, radius).radial_gradient(
            [center, 1.],
            [radius, radius],
            [
                (1. - 1.5 / radius, line.alpha(0.)),
                (1. - 0.75 / radius, line),
                (1. - 0.25 / radius, line),
                (1., frame),
            ],
        )
    };
    let right = right + queue_width.unwrap_or_default();
    let end = if queue_width.is_some() { radius } else { 0. };
    let edge = el()
        .key("desktop-content-edge")
        .pin(Some(left), Some(top), Some(right), Some(bottom))
        .inert()
        .child(corner(1.).absolute(0., 0.))
        .child(
            el().pin(Some(radius), Some(0.), Some(end), None)
                .h(1.)
                .fill(line),
        )
        .child(
            el().pin(Some(0.), Some(radius), None, Some(0.))
                .w(1.)
                .fill(line),
        );
    if queue_width.is_none() {
        return edge;
    }
    edge.child(corner(0.).pin(None, Some(0.), Some(0.), None))
        .child(
            el().key("column-divider")
                .pin(None, Some(radius), Some(0.), Some(0.))
                .w(1.)
                .fill(line),
        )
}

#[derive(Default)]
pub(super) struct WindowBar {
    pub player: Option<player::SheetHeader>,
    pub shortcuts: Option<El>,
}

/// Playback stays available over the player. Navigation belongs to the page.
pub(super) fn window(
    s: &State,
    cx: &Cx<State>,
    l: Layout,
    t: &Strings,
    body: El,
    WindowBar { player, shortcuts }: WindowBar,
) -> El {
    let height = bar_height(cx);
    // Keep the player under the same parent while the OS changes window
    // chrome. Reparenting unmounts the video and cancels its fullscreen request.
    let frame = el().w_full().h_full().child(body);
    if height <= 0.
        || s.player.video.watching(s.selected)
        || (player.is_some()
            && s.player.open
            && s.player.visualizer.is_some()
            && !s.player.visualizer_controls)
    {
        return frame;
    }
    let inset = cx.chrome_insets();
    let intro = s.welcome == Some(crate::welcome::Step::Intro);
    // The sheet stays mounted below the title bar until its spring settles.
    let uncovered = player.as_ref().is_none_or(|sheet| sheet.top >= height);
    let overlay = player.as_ref().filter(|sheet| {
        sheet.top < height
            && !s.settings.solid_player_titlebar
            && !s.settings.opaque
            && !cx.system_reduced_transparency()
            && !cx.system_increased_contrast()
    });
    // Fade as the sheet crosses the actual title bar. The last few pixels of
    // the spring can take hundreds of milliseconds to settle.
    let visibility = overlay
        .as_ref()
        .map_or(1., |sheet| player::motion::reveal(sheet.top, 0., height));
    let ink = if intro { Color::WHITE } else { l.primary };
    let surface = if intro {
        Color::srgb(0x08080d)
    } else {
        l.background
    };
    // Keep the title centered in the window, clear of the OS caption buttons.
    #[cfg(target_os = "windows")]
    let trailing = caption::WIDTH;
    #[cfg(not(target_os = "windows"))]
    let trailing = inset.trailing;
    let show_brand = shortcuts.is_none()
        && l.style != crate::Style::Liquid
        && !compact(cx)
        && (!s.player.has_session || cx.window_width() >= 760.);
    let leading = if shortcuts.is_some() {
        (inset.leading + 120.).max(144.)
    } else if show_brand {
        inset.leading + 144.
    } else {
        (inset.leading + 12.).max(144.)
    };
    let margin = leading.max(trailing + 48.);
    let room = cx.window_width() - 2. * margin;
    let track = s.catalog.tracks().get(s.selected).filter(|_| {
        s.player.has_session
            && !s.youtube_active()
            && room >= 160.
            && (!matches!(s.tab, crate::Tab::Home | crate::Tab::Search)
                || !s.pages.sources.youtube_only()
                || s.status.active()
                || s.player.open)
    });
    let accent = if visibility > 0. && track.is_some() && !l.own_color() {
        l.album_palette(s.cover_id(s.selected)).accent
    } else {
        l.accent
    };
    let (ink, accent) = match overlay {
        Some(sheet) => (
            sheet.primary.mix(ink, visibility),
            sheet.accent.mix(accent, visibility),
        ),
        None => (ink, accent),
    };
    let compact = compact(cx);
    let mut bar = row()
        .key("window-titlebar")
        .mount_whole()
        .transition(rune::Transition::none())
        .absolute(0., 0.)
        .w_full()
        .h(height)
        .window_drag()
        .modal_exempt(shortcuts.is_none() || player.is_some())
        .center_y()
        .children(show_brand.then(|| {
            row()
                .pl(inset.leading + 16.)
                .child(brand(23., 14., ink, accent))
                .inert()
        }));
    if wide(s, cx) && !intro && (uncovered || overlay.is_some()) {
        bar = bar
            .motion(rune::Spring::NONE)
            .fill(l.desktop_frame().alpha(visibility));
    } else if visibility > 0. && !compact {
        let opacity = if l.glass {
            bar = bar.backdrop_blur(rune::BackdropBlur::new(18. * visibility));
            if l.dark || intro { 0.72 } else { 0.88 }
        } else {
            1.
        } * visibility;
        let base = surface.alpha(opacity);
        bar = if track.is_some() {
            let tint = surface
                .mix(accent, if l.dark { 0.14 } else { 0.10 })
                .alpha(opacity);
            bar.linear_gradient(
                std::f32::consts::FRAC_PI_2,
                [(0.05, base), (0.50, tint), (0.95, base)],
            )
        } else {
            bar.fill(base)
        };
        bar = bar.child(
            el().key("titlebar-divider")
                .absolute(0., height - 1.)
                .w_full()
                .h(1.)
                .transition(rune::Transition::none())
                .opacity(visibility)
                .opacity_motion(rune::Spring::NONE)
                .fill(ink.alpha(0.07))
                .inert(),
        );
    }
    if track.is_some() {
        let (title, credit) = controls::current_credit(s, t);
        let duration = girabrani_library::duration_ms(s.selected);
        let clock = room >= 460. && duration > 0;
        let show_credit = room >= 300. && !credit.is_empty();
        let seek_width = (room * 0.16).clamp(72., 128.);
        let text_room = room.min(780.) - if clock { seek_width + 164. } else { 94. };
        // Keep the drag region around the title. Only the two playback controls
        // opt out of native window dragging.
        let (symbol, action) = if s.transport_playing() {
            (&crate::controls::PLAYER_PAUSE, t.pause)
        } else {
            (&crate::controls::PLAYER_PLAY, t.play)
        };
        let play = el()
            .key("window-play")
            .size(30., 30.)
            .center()
            .radius(15.)
            .role("button")
            .label(action)
            .help(action)
            .focusable(true)
            .press_on_return()
            .no_window_drag()
            .hover_fill(ink.alpha(0.10))
            .press_fill(ink.alpha(0.20))
            .child(icon(symbol, 17.).color(ink))
            .on_press(|s: &mut State| s.transport_press(None));
        let mut now = row()
            .h(34.)
            .center_y()
            .gap(8.)
            .pl(4.)
            .pr(6.)
            .child(
                el().key("window-cover")
                    .size(26., 26.)
                    .clip_rounded(8.)
                    .pixels(art::sleeve(s.cover_id(s.selected)))
                    .inert(),
            )
            .child(
                crate::label(title, 14., 680., ink)
                    .key("window-title")
                    .max_w(if show_credit {
                        text_room * 0.54
                    } else {
                        text_room
                    })
                    .inert(),
            );
        if show_credit {
            now = now
                .child(el().size(3., 3.).radius(1.5).fill(ink.alpha(0.48)).inert())
                .child(
                    crate::label(&credit, 13., 490., ink.alpha(0.84))
                        .key("window-credit")
                        .max_w(text_room * 0.46)
                        .inert(),
                );
        }
        now = now.child(l.press_lens(play));
        if clock {
            let (elapsed, fraction) = controls::mini_position(s, duration);
            let fill = accent.mix(ink, 0.22);
            let rail = el()
                .size(seek_width, 4.)
                .radius(2.)
                .fill(ink.alpha(0.20))
                .inert()
                .child(el().w(seek_width * fraction).h(4.).radius(2.).fill(fill))
                .child(
                    el().size(8., 8.)
                        .absolute((seek_width - 8.) * fraction, -2.)
                        .radius(4.)
                        .fill(fill),
                );
            now = now
                .child(
                    player::seek_slider("window-progress", t, elapsed, duration)
                        .no_window_drag()
                        .size(seek_width, 32.)
                        .center()
                        .child(rail),
                )
                .child(
                    crate::label(&player::time(elapsed / 1000), 12., 580., ink)
                        .w(if duration >= 3600000 { 54. } else { 34. })
                        .inert(),
                );
        }
        bar = bar.child(
            row()
                .key(format!("window-track-{}", s.selected))
                .modal_exempt(true)
                .mount_whole()
                .transition(rune::Transition::none())
                .absolute(margin, 0.)
                .size(room, height)
                .center()
                .child(now),
        );
    }
    #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
    if !compact && !intro && track.is_some() {
        bar = bar.child(
            l.press_lens(mini::button(t.mini_player, ink, trailing, height))
                .modal_exempt(true),
        );
    }
    #[cfg(target_os = "windows")]
    let bar = bar.child(caption::controls(t, ink, height, cx.is_maximized()).modal_exempt(true));
    frame.child(bar).children(
        shortcuts
            .filter(|_| uncovered)
            .map(|buttons| buttons.absolute(inset.leading + 12., 0.).h(height)),
    )
}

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
    if s.pages.current() == Some(route) {
        if route == Route::Lists {
            s.pages.open_folder = None;
        }
        tx.scroll_to_instant("page-body", 0., 0.);
        return;
    }
    s.close_settings();
    s.show(route, tx);
}

const NOTES: rune::Icon = rune::Icon {
    name: "sidebar-songs",
    view: 24.,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"><path d="M9 17V5l11-2v12M9 9l11-2"/><ellipse cx="6" cy="17.5" rx="3" ry="2.5"/><ellipse cx="17" cy="15.5" rx="3" ry="2.5"/></g>"#,
};
const DISCS: rune::Icon = rune::Icon {
    name: "sidebar-albums",
    view: 24.,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.8"><rect x="3" y="3" width="18" height="18" rx="3"/><circle cx="12" cy="12" r="5.2"/><circle cx="12" cy="12" r=".65"/></g>"#,
};
const ARTISTS: rune::Icon = rune::Icon {
    name: "sidebar-artists",
    view: 24.,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><circle cx="9" cy="8" r="3.6"/><path d="M2 20c0-7.4 14-7.4 14 0M16 5a3.3 3.3 0 0 1 0 6.4M18 15q4 1 4 5"/></g>"#,
};

fn library_toggle(l: Layout, t: &Strings, open: bool) -> El {
    let action = if open { t.show_less } else { t.show_all };
    el().key("desktop-toggle-library")
        .size(34., 36.)
        .center()
        .radius(l.sidebar_radius())
        .role("button")
        .focusable(true)
        .press_on_return()
        .expanded(open)
        .controls("desktop-categories")
        .label(format!("{} · {action}", t.library))
        .help(action)
        .hover_fill(l.primary.alpha(0.07))
        .press_fill(l.primary.alpha(0.12))
        .child(
            icon(&library::CHEVRON, 14.)
                .color(l.secondary)
                .rotate(if open {
                    std::f32::consts::FRAC_PI_2
                } else {
                    0.
                }),
        )
        .on_press(|s: &mut State| s.sidebar.library_folded = !s.sidebar.library_folded)
}

fn open_collection(s: &mut State, tx: &mut Tx, page: Page) {
    if s.settings.open {
        s.close_settings();
    }
    if s.tab == Tab::Library && s.collection == page {
        s.pages.clear();
        tx.scroll_to_instant("viewport", 0., 0.);
    } else {
        page.open(s, tx);
    }
}

pub(super) fn sidebar(
    s: &State,
    l: Layout,
    t: &Strings,
    columns: Columns,
    height: f32,
    bar: Option<&mut WindowBar>,
) -> El {
    let active_route = s.pages.current();
    let active_tab = !s.settings.open
        && matches!(
            active_route,
            None | Some(Route::Group(..) | Route::Facets(_) | Route::Folders)
        );
    let mode = columns.sidebar(s);
    let searching = active_tab && s.tab == Tab::Search;
    let remember_tabs = bar.is_some();
    let (key, title, _) = Tab::Search.destination(t);
    let mut shortcut = l
        .sidebar_button(
            title,
            Some(&navigation::SEARCH_OUTLINE),
            searching,
            false,
            mode,
        )
        .key(key)
        .on_press(move |s: &mut State, tx: &mut Tx| {
            history::select(s, tx, Tab::Search, remember_tabs);
        });
    if mode == Columns::Expanded {
        shortcut = shortcut.radius(10.).min_h(34.);
        if !searching {
            shortcut = shortcut
                .fill(l.primary.alpha(0.075))
                .hover_fill(l.primary.alpha(0.09));
        }
    }
    let mut links = if mode == Columns::Expanded {
        col().w_full()
    } else {
        scroll_area()
    }
    .key("desktop-navigation")
    .gap(2.);
    let expanded = mode == Columns::Expanded;
    let show_categories = expanded && !s.sidebar.library_folded;
    let release = matches!(active_route, Some(Route::Release(_)));
    let selected = match s.collection {
        _ if release => Page::Albums,
        Page::Album | Page::Release(_) => Page::Albums,
        Page::Artist(_) | Page::AlbumArtist(_) => Page::Artists,
        other => other,
    };
    let library = (active_tab && s.tab == Tab::Library) || (!s.settings.open && release);
    for (tab, symbol) in [
        (Tab::Home, &navigation::HOME_OUTLINE),
        (Tab::Library, &navigation::RECORDS_OUTLINE),
    ] {
        let (key, title, _) = tab.destination(t);
        let active = match tab {
            Tab::Library => {
                library
                    && (selected == Page::Overview
                        || (!show_categories && selected != Page::Favorites))
            }
            _ => active_tab && s.tab == tab,
        };
        let link = l
            .desktop_link(key, title, symbol, active, mode)
            .on_press(move |s: &mut State, tx: &mut Tx| history::select(s, tx, tab, remember_tabs));
        links = if tab == Tab::Library && expanded {
            links.child(
                row()
                    .w_full()
                    .center_y()
                    .gap(2.)
                    .child(link.w(0.).grow(1.).min_w(0.))
                    .child(library_toggle(l, t, show_categories)),
            )
        } else {
            links.child(link)
        };
    }
    if show_categories {
        let mut categories = col().key("desktop-categories").w_full().pl(12.).gap(2.);
        for (page, key, icon) in [
            (Page::Songs, "desktop-songs", &NOTES),
            (Page::Albums, "desktop-albums", &DISCS),
            (Page::Artists, "desktop-artists", &ARTISTS),
        ] {
            categories = categories.child(
                l.desktop_link(key, page.title(t), icon, library && selected == page, mode)
                    .on_press(move |s: &mut State, tx: &mut Tx| open_collection(s, tx, page)),
            );
        }
        links = links.child(categories);
    }
    links = links.child(
        l.desktop_link(
            "desktop-favorites",
            t.favorites,
            &player::HEART,
            library && selected == Page::Favorites,
            mode,
        )
        .on_press(|s: &mut State, tx: &mut Tx| open_collection(s, tx, Page::Favorites)),
    );
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    {
        links = links.child(pages::music::link(l, t, mode, active_route));
    }
    if columns == Columns::Rail && !s.settings.hide_lists {
        links = links.child(
            l.desktop_link(
                "desktop-lists",
                t.playlists,
                &player::LIST,
                matches!(active_route, Some(Route::Lists | Route::List(_))),
                mode,
            )
            .on_press(|s: &mut State, tx: &mut Tx| show(s, Route::Lists, tx)),
        );
    }
    if mode == Columns::Expanded {
        // A shorter window scrolls the whole list, leaving Search and Profile pinned.
        let lists = scroll_area().key("desktop-playlists").gap(PLAYLIST_GAP);
        #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
        let lists = playlist_drop::viewport(lists);
        let header = playlist_header(s, l, t).mt(10.);
        let pinned = height >= 510. * l.scale.max(1.);
        links = if pinned {
            col()
                .key("desktop-links")
                .w_full()
                .grow(1.)
                .min_h(0.)
                .child(links)
                .child(header)
                .child(playlists(s, l, lists))
        } else {
            playlists(s, l, lists.child(links).child(header))
        };
    }
    let rail = profile::rail(s, l, t, shortcut, links, columns, bar);
    l.desktop_panel(
        col()
            .key("desktop-sidebar")
            .child(l.sidebar_wash(profile::wash(s, l.dark)))
            .child(rail),
        &s.settings,
        l.desktop_frame(),
    )
    .px(0.)
}

fn playlist_header(s: &State, l: Layout, t: &Strings) -> El {
    let active_route = s.pages.current();
    let lists = l
        .sidebar_button(
            t.playlists,
            None,
            active_route == Some(Route::Lists),
            true,
            Columns::Expanded,
        )
        .key("desktop-lists")
        .grow(1.)
        .min_w(0.)
        .on_press(|s: &mut State, tx: &mut Tx| show(s, Route::Lists, tx));
    let add = el()
        .size(36., 36.)
        .key("desktop-new-list")
        .press_on_return()
        .radius(19.)
        .center()
        .role("button")
        .focusable(true)
        .label_static(t.new_list)
        .help(t.new_list)
        .hover_fill(l.primary.alpha(0.08))
        .press_fill(l.accent.alpha(0.16))
        .child(icon(&pages::ADD, 19.).color(l.secondary))
        .on_press(|s: &mut State, tx: &mut Tx| show(s, Route::Editor(None), tx));
    row()
        .w_full()
        .center_y()
        .child(lists)
        .child(l.press_lens(add))
}

const PLAYLIST_HEIGHT: f32 = 38.;
const PLAYLIST_GAP: f32 = 2.;

fn playlists(s: &State, l: Layout, playlists: El) -> El {
    let groups = s.pages.playlist_groups();
    let active = s.pages.open_folder.clone();
    let revision = groups.as_ref().map(|g| g.revision);
    let count = groups.as_ref().map_or(s.pages.lists.len(), |index| {
        index.root.len()
            + index.folders.len()
            + index.folder(active.as_deref()).map_or(0, <[_]>::len)
    });
    let version = (count, revision, active.clone());
    let item = move |s: &State, mut at: usize| {
        if let Some(index) = &groups {
            for (name, members) in &index.folders {
                let open = active.as_ref() == Some(name);
                if at == 0 {
                    return sidebar_folder(l, name, members, open);
                }
                at -= 1;
                if open {
                    if let Some(&slot) = members.get(at) {
                        return playlist_item(s, l, slot).pl(20.);
                    }
                    at -= members.len();
                }
            }
            at = index.root[at];
        }
        playlist_item(s, l, at)
    };
    if count <= 24 {
        return playlists.children((0..count).map(|i| item(s, i)));
    }
    // Rebuild visible keys only when the membership or expanded folder changes.
    playlists.child(
        col()
            .key("playlist-rows")
            .w_full()
            .growth(rune::GrowthSpec::default())
            .virtual_rows_version(version)
            .virtual_rows_key_with(
                count,
                PLAYLIST_HEIGHT + PLAYLIST_GAP,
                |_: &State, i, emit| crate::row_key(format_args!("playlist-{i}"), emit),
                move |s: &State, i| col().w_full().pb(PLAYLIST_GAP).child(item(s, i)),
            )
            .virtual_overscan(0.5, 0.25),
    )
}

fn sidebar_folder(l: Layout, name: &str, members: &[usize], open: bool) -> El {
    let name = name.to_owned();
    row()
        .key(format!("desktop-folder-{}", members[0]))
        .w_full()
        .h(PLAYLIST_HEIGHT)
        .px(8.)
        .gap(9.)
        .center_y()
        .role("button")
        .focusable(true)
        .press_on_return()
        .expanded(open)
        .label(&name)
        .radius(l.sidebar_radius())
        .hover_fill(l.primary.alpha(0.07))
        .press_fill(l.accent.alpha(0.14))
        .child(icon(&pages::FOLDER, 21.).color(l.accent))
        .child(
            l.home_label(&name, 14., 520., l.primary)
                .truncate()
                .grow(1.)
                .min_w(0.),
        )
        .child(l.home_label(&members.len().to_string(), 12., 475., l.secondary))
        .child(
            icon(&library::CHEVRON, 14.)
                .color(l.secondary)
                .rotate(if open {
                    std::f32::consts::FRAC_PI_2
                } else {
                    0.
                }),
        )
        .on_press(move |s: &mut State, tx: &mut Tx| {
            show(s, Route::Lists, tx);
            s.forward.clear();
            s.pages.open_folder = (!open).then(|| name.clone());
        })
}

fn playlist_item(s: &State, l: Layout, i: usize) -> El {
    let list = &s.pages.lists[i];
    let (_, covers) = s.shortcut_covers(i, list);
    // The row marks selection. The title marks the playing list.
    let selected = s.pages.current() == Some(Route::List(i));
    let playing =
        s.status.active() && s.player.queue_playlist.as_deref() == Some(list.name.as_str());
    let art = l.playlist_art(&covers, 26., 5.);
    let item = row()
        .w_full()
        .h(PLAYLIST_HEIGHT)
        .px(6.)
        .gap(6.)
        .center_y()
        .radius(l.sidebar_radius())
        .key(format!("desktop-list-{i}"))
        .role("button")
        .focusable(true)
        .press_on_return()
        .label(list.name.clone())
        .a11y_selected(selected)
        .fill(l.accent.alpha(if selected { 0.15 } else { 0. }))
        .hover_fill(l.primary.alpha(0.07))
        .press_fill(l.accent.alpha(0.14))
        .on_press(move |s: &mut State, tx: &mut Tx| show(s, Route::List(i), tx));
    let item = crate::held::holds(item, Target::List(i))
        .child(art.min_w(26.))
        .child(
            l.home_label(
                &list.name,
                14.,
                if playing { 620. } else { 460. },
                if playing { l.accent } else { l.primary },
            )
            .help_when_truncated(&list.name)
            .truncate()
            .grow(1.)
            .min_w(0.),
        );
    #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
    let item = playlist_drop::target(s, l, item, i);
    item
}

fn lyric_size(s: &State, l: Layout, t: &Strings) -> El {
    let amount = format!("{:.0}%", s.settings.lyric_scale() * 100.);
    let label = match super::lyrics::notes_toggle(s, l, t) {
        Some(toggle) => row().child(toggle),
        None => l
            .home_label("Aa", 18., 580., l.secondary)
            .help(t.lyric_size),
    };
    let number = l
        .home_label(&amount, 14., 580., l.primary)
        .min_w(52. * l.scale)
        .align(rune::Align::Center);
    pages::tools::adjustment_row(
        l,
        t,
        "desktop-lyric-size",
        &format!("{} · {amount}", t.lyric_size),
        label,
        number,
        settings::Settings::adjust_lyric_size,
    )
    .pl(8.)
    .pr(0.)
}

pub(super) fn panel(
    s: &State,
    dock: navigation::DockLayout,
    t: &'static Strings,
    width: f32,
    height: f32,
    effects: bool,
    covered: bool,
) -> El {
    let playback = dock.layout.playback(s);
    let frame = dock.layout.desktop_frame();
    let frame = playback.map_or(frame, |l| frame.mix(l.background, 0.18));
    let l = playback.unwrap_or(dock.layout);
    let dock = navigation::DockLayout { layout: l, ..dock };
    let content_width = width - 24.;
    let gap = 10.;
    let stage_height = queue::stage_height(l);
    // Both the lyric follow and the library picker use the actual free height.
    let room = height - 32. - 52. - stage_height - 2. * gap;
    // Keep the record mounted as the two views slide under it.
    let panel = col()
        .key("desktop-panel")
        .gap(gap)
        .child(dock.listening_tabs(s, content_width, t))
        .child(queue::stage(s, l, t));
    let find = s
        .player
        .finder
        .as_ref()
        .filter(|_| !covered && !s.desktop_lyrics);
    let body = if let Some(find) = find {
        find.view(s, l, t, [content_width, room]).grow(1.)
    } else if s.desktop_lyrics {
        if covered {
            el()
        } else {
            let l = Layout { dense: true, ..l };
            let resize = room >= 240. && super::lyrics::has_verses(s);
            // The adjustment row is 48 pt tall, plus the same divider as Queue.
            let viewport = if resize { room - 49. } else { room };
            let lyrics = super::lyrics::panel(
                s,
                l,
                t,
                content_width,
                viewport.max(1.),
                s.player.preview.unwrap_or_else(|| s.player.elapsed()),
                effects,
            )
            .key("desktop-lyrics");
            let view = col().w_full().grow(1.).min_h(0.).child(lyrics);
            if resize {
                view.child(l.divider(8.)).child(lyric_size(s, l, t))
            } else {
                view
            }
        }
    } else {
        queue::panel(s, l, t, content_width)
    };
    let part = if find.is_some() {
        "desktop-find"
    } else if s.desktop_lyrics {
        "desktop-words"
    } else {
        "desktop-songs-ahead"
    };
    let body = col().key(part).w_full().grow(1.).min_h(0.).child(body);
    let body = l.player_panel(body, s.desktop_lyrics || find.is_some());
    l.desktop_panel(panel.child(body), &s.settings, frame)
}

#[cfg(all(
    test,
    not(any(target_os = "android", target_os = "ios", target_env = "ohos"))
))]
mod tests {
    use super::*;
    use crate::tests::{album_runtime, tap};
    use std::sync::Arc;

    #[test]
    #[cfg(target_os = "windows")]
    fn caption_controls_work_over_the_player_and_follow_the_window() {
        let mut rt = album_runtime(1230., 800., 1.);
        rt.headless_chrome(rune::Chrome::DEFAULT, Some(TITLEBAR), false);
        rt.update(|s, _| {
            s.sync_playback(1, girabrani_platform::Status::Paused, 8_500);
            s.player.open = true;
        });
        rt.frame(0.016);
        assert!(!TITLEBAR.has_controls());
        assert!(rt.find("titlebar-divider").is_none());
        assert!(rt.find("window-controls").is_some());
        tap(&mut rt, "window-maximize");
        assert!(rt.take_toggle_maximized());
        rt.set_maximized(true);
        rt.set_viewport((1920., 1040.), 1.);
        rt.frame(0.016);
        assert!(rt.find("window-close").unwrap().0 > 1890.);
        tap(&mut rt, "window-maximize");
        assert!(rt.take_toggle_maximized());
        rt.set_system_increased_contrast(true);
        rt.frame(0.016);
        assert!(rt.find("titlebar-divider").is_some());
        rt.set_system_increased_contrast(false);
        rt.update(|s, _| s.settings.opaque = true);
        rt.frame(0.016);
        assert!(rt.find("titlebar-divider").is_some());
        rt.update(|s, _| {
            s.settings.opaque = false;
            s.settings.solid_player_titlebar = true;
        });
        rt.frame(0.016);
        assert!(rt.find("titlebar-divider").is_some());
        tap(&mut rt, "window-close");
        assert!(rt.take_user_close_request());
        assert!(rt.state.player.open);
        assert_eq!(rt.state.player.elapsed(), 8500);
    }

    #[test]
    fn titlebar_fades_with_the_sheet_in_both_directions() {
        use rune::TouchPhase;

        for (width, height, scale, sidebar) in [
            (1360., 820., 1., true),
            (1360., 1080., 1.5, true),
            (1180., 1080., 1.5, false),
        ] {
            let mut rt = album_runtime(width, height, scale);
            simulate_titlebar(&mut rt);
            rt.set_system_reduced_motion(false);
            rt.update(|s, tx| {
                tx.instant();
                s.style = crate::Style::Liquid;
                s.sync_playback(1, girabrani_platform::Status::Paused, 8_500);
                s.player.open = true;
            });
            rt.frame(0.016);
            rt.frame(0.5);
            let (x, y) = rt.find("collapse").unwrap();
            let title = rt.presented("window-title").unwrap();
            assert!(rt.presented("titlebar-divider").is_none());
            rt.touch(1, TouchPhase::Started, x, y, 0.);
            for (step, (distance, expected)) in [
                (52., 1.),
                (30., 0.84375),
                (20., 0.5),
                (10., 0.15625),
                (2., 0.00725),
                (20., 0.5),
                (42., 1.),
                (0., 0.),
            ]
            .into_iter()
            .enumerate()
            {
                rt.touch(
                    1,
                    TouchPhase::Moved,
                    x,
                    y + distance,
                    (step + 1) as f64 * 0.1,
                );
                rt.frame(0.005);
                let top = rt.presented("now-playing").unwrap().0[1];
                assert!(
                    (top - distance).abs() < 1.,
                    "sheet at {top}, drag {distance}"
                );
                let alpha = if sidebar {
                    let bar = rt
                        .elements()
                        .into_iter()
                        .find(|el| el.key.as_deref() == Some("window-titlebar"))
                        .unwrap();
                    assert_eq!(rt.find("window-navigation").is_some(), distance >= 40.);
                    bar.fill.a
                } else {
                    rt.presented("titlebar-divider").map_or(0., |(_, a)| a)
                };
                assert!(
                    (alpha - expected).abs() < 0.002,
                    "titlebar {alpha} at {distance}"
                );
                assert_eq!(rt.presented("window-title").unwrap(), title);
            }
            rt.touch(1, TouchPhase::Ended, x, y, 0.9);
            rt.frame(0.016);
            assert!(rt.state.player.open);
            assert!(rt.presented("titlebar-divider").is_none());
        }
    }

    #[test]
    fn desktop_equalizer_supports_drag_keyboard_lock_and_escape() {
        use rune::{Key, KeyEvent, Mods, TouchPhase};
        let mut rt = album_runtime(1360., 810., 1.);
        rt.headless_chrome(rune::Chrome::DEFAULT, Some(TITLEBAR), false);
        rt.update(|s, _| {
            s.sync_playback(1, girabrani_platform::Status::Paused, 8_500);
            s.player.open = true;
        });
        rt.frame(0.016);
        tap(&mut rt, "player-eq");
        let [_, y, w, h] = rt.presented("desktop-tool").unwrap().0;
        assert!(w > 960. && y >= 40. && y + h <= 810.);
        assert!(rt.find("titlebar-divider").is_none());
        tap(&mut rt, "bass");
        assert_eq!(rt.state.settings.gains[0], 6);
        let (x, y) = rt.find("eq-band-0").unwrap();
        let (last, end_y) = rt.find("eq-band-9").unwrap();
        assert!(last - x > 560. && end_y == y);
        rt.touch(1, TouchPhase::Started, x, y, 0.);
        rt.touch(1, TouchPhase::Moved, x, y + 75., 0.1);
        rt.frame(0.016);
        let changed = rt.state.settings.gains[0];
        assert!(changed < 0);
        rt.touch(1, TouchPhase::Ended, x, y + 75., 0.2);
        rt.frame(0.016);
        rt.update(|_, tx| tx.focus("eq-band-0", true));
        rt.frame(0.016);
        let key = |key| KeyEvent {
            key,
            mods: Mods::default(),
        };
        rt.key(key(Key::Up));
        rt.frame(0.016);
        assert_eq!(rt.state.settings.gains[0], changed + 1);
        tap(&mut rt, "lock-bands");
        rt.pointer_down(x, y);
        rt.pointer_move(x, y - 70.);
        rt.pointer_up(x, y - 70.);
        rt.frame(0.016);
        assert_eq!(rt.state.settings.gains[0], changed + 1);
        assert_eq!(rt.state.pages.current(), Some(Route::Eq));
        rt.key(key(Key::Escape));
        rt.frame(0.016);
        assert!(rt.state.pages.current().is_none() && rt.state.player.open);
        assert_eq!(rt.state.player.elapsed(), 8500);
    }

    #[test]
    fn desktop_track_tools_keep_the_song_when_opening_the_equalizer_and_resizing() {
        let mut rt = album_runtime(1920., 1080., 1.);
        rt.update(|s, _| {
            s.sync_playback(1, girabrani_platform::Status::Paused, 8_500);
            s.player.open = true;
        });
        rt.frame(0.016);
        tap(&mut rt, "player-actions");
        let art = rt.find("action-summary").unwrap();
        let library = rt.find("add-to-list").unwrap();
        let player = rt.find("player-style").unwrap();
        let song = rt.find("online").unwrap();
        // Shortcuts span both columns, with playback first as on phones.
        assert!(art.0 < player.0 && player.0 < song.0);
        assert!(art.0 < library.0 && library.1 < player.1 && library.1 < song.1);
        tap(&mut rt, "track-score-3");
        tap(&mut rt, "page-Eq");
        tap(&mut rt, "voice");
        rt.set_viewport((700., 820.), 1.);
        rt.frame(0.016);
        assert!(rt.find("desktop-tool").is_none());
        // A narrow window keeps the same graph, with every band inside it.
        for i in 0..10 {
            let [x, _, w, _] = rt.presented(&format!("eq-band-{i}")).unwrap().0;
            assert!(x >= 0. && x + w <= 700., "band {i}: {x} {w}");
        }
        rt.set_viewport((1200., 820.), 1.);
        rt.frame(0.016);
        tap(&mut rt, "page-back");
        assert!(rt.find("action-summary").is_some());
        tap(&mut rt, "page-back");
        assert!(rt.state.player.open && rt.state.pages.current().is_none());
        assert_eq!(rt.state.ratings[1], 3);
        assert_eq!(rt.state.settings.gains[0], -3);
        assert_eq!(rt.state.player.elapsed(), 8500);
    }

    #[test]
    fn narrowing_the_window_keeps_settings_pages_behind_the_player() {
        use crate::Style;
        use rune::{Key, KeyEvent, Mods};
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            let mut rt = album_runtime(1360., 820., 1.);
            rt.update(move |s, tx| {
                s.style = style;
                s.sync_playback(1, girabrani_platform::Status::Paused, 8_500);
                crate::settings::show_overview(s, tx);
                s.show(Route::Processing, tx);
                s.show(Route::Eq, tx);
                s.player.open = true;
            });
            rt.frame(0.016);
            rt.update(|s, tx| s.show(Route::Format(1), tx));
            rt.frame(0.016);
            rt.set_viewport((430., 820.), 1.);
            rt.frame(0.016);
            let escape = |rt: &mut rune::Runtime<State>| {
                rt.key(KeyEvent {
                    key: Key::Escape,
                    mods: Mods::default(),
                });
                rt.frame(0.016);
            };
            let order = |rt: &rune::Runtime<State>, key: &str| {
                rt.elements()
                    .iter()
                    .position(|e| e.key.as_deref() == Some(key))
            };
            escape(&mut rt);
            assert!(rt.state.player.open);
            assert_eq!(rt.state.pages.current(), Some(Route::Eq));
            // The player is drawn after the page, so it covers it.
            assert!(order(&rt, "player-play") > order(&rt, "secondary-page"));
            tap(&mut rt, "player-play");
            assert_eq!(rt.state.pages.current(), Some(Route::Eq));
            escape(&mut rt);
            assert!(!rt.state.player.open);
            rt.frame(1.);
            assert_eq!(rt.state.pages.current(), Some(Route::Eq));
            assert!(rt.find("eq-band-0").is_some());
            escape(&mut rt);
            assert_eq!(rt.state.pages.current(), Some(Route::Processing));
        }
    }

    #[test]
    fn opening_audio_format_keeps_the_album_cover_behind_the_player() {
        let mut rt = album_runtime(1920., 1080., 1.);
        simulate_titlebar(&mut rt);
        rt.set_system_reduced_motion(false);
        rt.update(|s, tx| {
            tx.instant();
            s.lyrics_scene(crate::Style::Liquid);
            s.settings.lyric_view = crate::settings::LyricView::Grooves;
            s.settings.hide_lists = true;
            s.prepare_page(Route::Release(0));
        });
        rt.frame(0.016);
        rt.frame(0.5);
        let album = rt.presented("release-art").unwrap().0;
        let disc = rt.presented("lyrics-disc").unwrap().0;
        for _ in 0..2 {
            for key in ["audio-format", "page-back"] {
                tap(&mut rt, key);
                for _ in 0..20 {
                    assert_eq!(rt.presented("lyrics-disc").unwrap().0, disc);
                    // Matched transitions can reorder the painted images after layout.
                    let paint = rt.instances();
                    let record = paint
                        .iter()
                        .position(|item| {
                            item.rect
                                .into_iter()
                                .zip(disc)
                                .all(|(a, b)| (a - b).abs() <= 1.)
                        })
                        .unwrap();
                    let cover = paint.iter().rposition(|item| item.rect == album).unwrap();
                    assert!(cover < record, "album lifted above the record during {key}");
                    rt.frame(1. / 60.);
                }
            }
            assert_eq!(rt.state.pages.current(), Some(Route::Release(0)));
        }
    }

    #[test]
    fn switching_listening_panels_never_flashes_an_opaque_cover() {
        let mut rt = album_runtime(1360., 820., 1.);
        rt.set_system_reduced_motion(false);
        rt.update(|s, tx| {
            tx.instant();
            s.settings.player_view = crate::settings::PlayerView::Classic;
            s.style = crate::Style::Liquid;
            s.sync_playback(1, girabrani_platform::Status::Paused, 8_500);
            s.player.open = true;
        });
        rt.frame(0.016);
        rt.frame(0.5);
        let settled = rt.presented("player-wallpaper").unwrap().1;
        for key in ["lyrics", "queue"] {
            tap(&mut rt, key);
            rt.frame(0.35);
            assert!(rt.presented("listening-wash").is_some());
            // The blurred cover stays put while the panel changes above it.
            assert!((rt.presented("player-wallpaper").unwrap().1 - settled).abs() < 0.001);
            tap(&mut rt, key);
            for _ in 0..15 {
                rt.frame(0.016);
                let opacity = rt.presented("player-wallpaper").unwrap().1;
                assert!(opacity <= settled + 0.001, "wallpaper flashed at {opacity}");
                assert_eq!(
                    rt.elements()
                        .iter()
                        .filter(|e| e.key.as_deref() == Some("player-play"))
                        .count(),
                    1
                );
            }
            assert!(rt.presented("listening-wash").is_none());
        }
    }

    #[test]
    fn only_phone_tabs_refract_on_press_at_supported_blur_levels() {
        for metal in [false, true] {
            for blur in 0..=3 {
                for width in [390., 1360.] {
                    let mut rt = album_runtime(width, 820., 1.);
                    rt.poll = Some(crate::poll);
                    rt.set_system_reduced_motion(false);
                    rt.update(move |s, _| {
                        s.restore(&[("blur".into(), rune::rune_json::Value::Int(blur))].into());
                        s.settings.metal = metal;
                    });
                    rt.frame(0.016);
                    let (x, y) = rt.find("tab-home").unwrap();
                    rt.pointer_down(x, y);
                    for _ in 0..6 {
                        rt.frame(0.016);
                    }
                    let lens = rt
                        .effect_slots()
                        .any(|s| s.mark == crate::lens::TAB_LENS && s.backdrop);
                    assert_eq!(
                        lens,
                        width == 390. && blur >= 2,
                        "width {width}, metal {metal}, blur {blur}"
                    );
                    rt.pointer_up(x, y);
                }
            }
        }
    }

    #[test]
    fn liquid_desktop_buttons_refract_inside_fixed_mouse_targets() {
        use crate::lens::{BUBBLE, FROST, SURFACE, TABS};
        let mut rt = album_runtime(1360., 820., 1.);
        rt.poll = Some(crate::poll);
        rt.set_system_reduced_motion(false);
        rt.frame(0.016);
        for key in ["desktop-sidebar", "desktop-panel"] {
            let bounds = rt.presented(key).unwrap().0;
            assert!(
                rt.effect_slots().any(|s| s.mark == SURFACE
                    && s.rect
                        .into_iter()
                        .zip(bounds)
                        .all(|(a, b)| (a - b).abs() < 1.)),
                "{key} {bounds:?} {:?}",
                rt.effect_slots().map(|s| s.rect).collect::<Vec<_>>()
            );
        }
        assert!(rt.effect_slots().any(|s| s.mark == FROST && s.backdrop));
        assert!(
            rt.effect_slots()
                .any(|s| s.mark == TABS && s.data[1] == 0. && !s.backdrop)
        );
        for (key, height) in [
            ("play", 48.),
            ("mini-favorite", 48.),
            ("desktop-queue-toggle", 48.),
        ] {
            let (x, y) = rt.find(key).unwrap();
            let bounds = rt.presented(key).unwrap().0;
            assert_eq!(bounds[3], height);
            rt.pointer_down(x, y);
            for _ in 0..3 {
                rt.frame(0.016);
            }
            let bubble = rt.effect_slots().find(|s| s.mark == BUBBLE).unwrap();
            assert!(bubble.data[2] > 0. && bubble.data[3] > 0.);
            assert_eq!(rt.presented(key).unwrap().0, bounds);
            rt.pointer_up(x, y);
            rt.frame(0.5);
            assert!(!rt.effect_slots().any(|s| s.mark == BUBBLE));
        }
        let (x, y) = rt.find("tab-home").unwrap();
        rt.pointer_down(x, y);
        rt.frame(0.05);
        assert!(!rt.effect_slots().any(|s| s.mark == BUBBLE));
        rt.pointer_up(x, y);
        rt.frame(0.5);
        assert!(rt.state.tab == Tab::Home);
        simulate_titlebar(&mut rt);
        rt.update(|s, _| s.sync_playback(1, girabrani_platform::Status::Paused, 8_500));
        rt.frame(0.5);
        for key in ["window-play", "open-mini"] {
            let (x, y) = rt.find(key).unwrap();
            rt.pointer_down(x, y);
            for _ in 0..3 {
                rt.frame(0.016);
            }
            assert!(rt.effect_slots().any(|s| s.mark == BUBBLE), "{key}");
            rt.pointer_up(x, y + 80.);
            rt.frame(0.5);
            assert!(!rt.effect_slots().any(|s| s.mark == BUBBLE));
        }
        rt.set_system_reduced_motion(true);
        rt.frame(0.016);
        let (x, y) = rt.find("play").unwrap();
        rt.pointer_down(x, y);
        rt.frame(0.1);
        assert!(rt.state.button_lens.is_none());
        rt.pointer_up(x, y);
        rt.set_system_reduced_transparency(true);
        rt.frame(0.016);
        assert_eq!(rt.effect_slots().count(), 0);
        rt.set_system_reduced_transparency(false);
        rt.update(|s, _| s.settings.opaque = true);
        rt.frame(0.016);
        assert_eq!(rt.effect_slots().count(), 0);
    }

    #[test]
    fn listening_tabs_follow_the_mouse_and_accept_return() {
        for style in [
            crate::Style::Liquid,
            crate::Style::Material,
            crate::Style::Miuix,
        ] {
            check_listening_tabs(style);
        }
    }

    fn check_listening_tabs(style: crate::Style) {
        use rune::{Key, KeyEvent, Mods};
        let mut rt = album_runtime(1360., 820., 1.);
        rt.poll = Some(crate::poll);
        rt.update(move |s, _| s.style = style);
        rt.set_system_reduced_motion(false);
        rt.frame(0.016);
        let current = rt.presented("desktop-current").unwrap().0;
        let (queue, y) = rt.find("desktop-show-queue").unwrap();
        let (lyrics, _) = rt.find("desktop-show-lyrics").unwrap();
        rt.pointer_down(queue, y);
        let middle = (queue + lyrics) / 2.;
        rt.pointer_move(middle, y);
        for _ in 0..4 {
            rt.frame(0.016);
        }
        let center = rt.find("listening-selection").unwrap().0;
        assert!((center - middle).abs() < 1.);
        assert!(!rt.state.desktop_lyrics);
        rt.pointer_move(lyrics, y);
        rt.frame(0.016);
        assert!((rt.find("listening-selection").unwrap().0 - lyrics).abs() < 1.);
        assert_eq!(rt.find("desktop-show-queue"), Some((queue, y)));
        assert_eq!(rt.find("desktop-show-lyrics"), Some((lyrics, y)));
        assert!(!rt.effect_slots().any(|s| s.mark == crate::lens::TAB_LENS));
        rt.pointer_up(lyrics, y);
        rt.frame(0.016);
        assert!(rt.state.desktop_lyrics);
        assert_eq!(rt.presented("desktop-current").unwrap().0, current);
        assert!(rt.state.tab == Tab::Library);
        rt.set_system_reduced_motion(true);
        rt.update(|_, tx| tx.focus("desktop-show-queue", true));
        rt.frame(0.016);
        rt.key(KeyEvent {
            key: Key::Enter,
            mods: Mods::default(),
        });
        rt.frame(0.016);
        assert!(!rt.state.desktop_lyrics);
        assert!(!rt.effect_slots().any(|s| s.mark == crate::lens::TAB_LENS));
    }

    #[test]
    fn sidebar_labels_follow_the_locale_and_collapse_to_keyboard_accessible_icons() {
        use rune::{Key, KeyEvent};
        for (language, t) in [(1, &crate::strings::IT), (2, &crate::strings::EN)] {
            let mut rt = album_runtime(1080., 540., 1.);
            rt.update(move |s, _| s.settings.language = language);
            rt.frame(0.016);
            let elements = rt.elements();
            let [left, _, width, _] = rt.presented("desktop-sidebar").unwrap().0;
            let mut previous = 0.;
            for (key, title) in [
                ("tab-search", t.search_short),
                ("tab-home", t.home),
                ("tab-library", t.library),
                ("desktop-songs", t.tracks),
                ("desktop-albums", t.albums),
                ("desktop-artists", t.artists),
                ("desktop-favorites", t.favorites),
                ("open-music", t.open_music),
                ("desktop-lists", t.playlists),
                ("desktop-profile", t.profile),
            ] {
                let [x, y, w, h] = rt.presented(key).unwrap().0;
                assert!(x >= left && x + w <= left + width && y >= previous, "{key}");
                previous = y + h;
                assert!(
                    elements
                        .iter()
                        .any(|e| { e.path.contains(key) && e.text.as_deref() == Some(title) }),
                    "{title}"
                );
            }
            crate::tests::touch_edge(&mut rt, "toggle-playlists", 0.);
            assert_eq!(rt.presented("desktop-sidebar").unwrap().0[2], profile::RAIL);
            assert!(rt.find("desktop-playlists").is_none());
            assert!(
                !rt.elements()
                    .iter()
                    .any(|e| { !e.exiting && e.path.contains("tab-home") && e.text.is_some() })
            );
            rt.update(|_, tx| tx.focus("tab-home", true));
            rt.frame(0.016);
            rt.key(KeyEvent {
                key: Key::Enter,
                mods: Default::default(),
            });
            rt.frame(0.016);
            assert!(rt.state.tab == Tab::Home);
        }
    }

    #[test]
    fn sidebar_categories_share_library_navigation_and_fold_without_leaving_the_page() {
        let mut rt = album_runtime(1360., 820., 1.);
        simulate_titlebar(&mut rt);
        rt.set_system_reduced_motion(true);
        tap(&mut rt, "tab-home");
        for (page, key) in [
            (Page::Songs, "desktop-songs"),
            (Page::Albums, "desktop-albums"),
            (Page::Artists, "desktop-artists"),
        ] {
            tap(&mut rt, key);
            assert_eq!(rt.state.collection, page);
            assert_eq!(rt.find("sidebar-selection"), rt.find(key));
            let history = rt.state.history.len();
            tap(&mut rt, key);
            assert_eq!(rt.state.history.len(), history);
        }
        tap(&mut rt, "desktop-toggle-library");
        assert_eq!(rt.state.collection, Page::Artists);
        assert!(rt.find("desktop-artists").is_none());
        assert_eq!(rt.find("sidebar-selection"), rt.find("tab-library"));
        tap(&mut rt, "window-back");
        assert_eq!(rt.state.collection, Page::Albums);
        tap(&mut rt, "desktop-toggle-library");
        assert_eq!(rt.find("sidebar-selection"), rt.find("desktop-albums"));
        tap(&mut rt, "window-forward");
        assert_eq!(rt.state.collection, Page::Artists);
        tap(&mut rt, "rail-settings");
        tap(&mut rt, "desktop-songs");
        assert!(!rt.state.settings.open);
        assert_eq!(rt.state.collection, Page::Songs);
    }

    #[test]
    fn sidebar_icons_stay_in_place_during_selection() {
        for style in [
            crate::Style::Liquid,
            crate::Style::Material,
            crate::Style::Miuix,
        ] {
            let mut rt = album_runtime(1360., 820., 1.);
            rt.update(|s, _| s.style = style);
            rt.frame(0.5);
            rt.set_system_reduced_motion(false);
            rt.core_mut().enable_motion_needs_cause();
            let positions = |rt: &rune::Runtime<State>| {
                let entries = rt.elements();
                entries
                    .iter()
                    .filter_map(|e| {
                        let parent = &entries[e.parent?];
                        if !matches!(parent.key.as_deref(), Some("tab-home" | "tab-library"))
                            || e.key.as_deref() == Some("sidebar-selection")
                            || e.text.is_some()
                        {
                            return None;
                        }
                        Some(e.rect[0])
                    })
                    .collect::<Vec<_>>()
            };
            let initial = positions(&rt);
            assert_eq!(initial.len(), 2);
            for key in ["tab-library", "tab-home"] {
                tap(&mut rt, key);
                for dt in [0., 0.04, 0.5] {
                    rt.frame(dt);
                    assert_eq!(positions(&rt), initial, "{style:?} {key}");
                }
            }
        }
    }

    #[test]
    fn library_shortcut_opens_the_overview_after_leaving_favorites() {
        let mut rt = album_runtime(1360., 820., 1.);
        simulate_titlebar(&mut rt);
        for via in ["tab-home", "tab-search"] {
            tap(&mut rt, "desktop-favorites");
            assert_eq!(rt.state.collection, Page::Favorites);
            tap(&mut rt, via);
            tap(&mut rt, "tab-library");
            assert!(rt.state.tab == Tab::Library);
            assert_eq!(rt.state.collection, Page::Overview);
            tap(&mut rt, "window-back");
            assert!(rt.state.tab != Tab::Library);
            tap(&mut rt, "window-back");
            assert_eq!(rt.state.collection, Page::Favorites);
            tap(&mut rt, "window-forward");
            tap(&mut rt, "window-forward");
            assert_eq!(rt.state.collection, Page::Overview);
        }
    }

    #[test]
    fn sidebar_selection_tracks_navigation_and_respects_reduced_motion() {
        for reduced in [false, true] {
            let mut rt = album_runtime(1360., 820., 1.);
            rt.set_system_reduced_motion(reduced);
            rt.core_mut().enable_motion_needs_cause();
            tap(&mut rt, "tab-library");
            rt.frame(0.5);
            let start = rt.presented("sidebar-selection").unwrap().0[1];
            tap(&mut rt, "desktop-favorites");
            rt.frame(0.04);
            let moving = rt.presented("sidebar-selection").unwrap().0[1];
            rt.frame(0.5);
            let end = rt.presented("sidebar-selection").unwrap().0[1];
            assert!(end > start);
            if reduced {
                assert_eq!(moving, end);
            } else {
                assert!(moving > start && moving < end, "{start} {moving} {end}");
            }
        }
    }

    #[test]
    fn sidebar_hover_stays_secondary_and_local_tracks_replaces_favorites() {
        let mut rt = album_runtime(1360., 820., 1.);
        rt.update(|s, _| {
            s.tab = Tab::Library;
            s.collection = Page::Favorites;
        });
        rt.frame(0.016);
        let (x, y) = rt.find("open-music").unwrap();
        rt.pointer_move(x, y);
        rt.frame(0.016);
        rt.frame(0.5);
        let entries = rt.elements();
        let entry = |key| {
            entries
                .iter()
                .find(|e| e.key.as_deref() == Some(key))
                .unwrap()
        };
        let active = entry("sidebar-selection");
        assert_eq!(active.rect, entry("desktop-favorites").rect);
        let hovered = entry("open-music");
        assert!(active.fill.a > 0.);
        assert!(hovered.hover > 0.);
        assert!(hovered.effective_fill.unwrap().a < active.fill.a);
        assert!(hovered.rect[1] > active.rect[1] + active.rect[3]);

        rt.update(|s, tx| show(s, Route::LocalTracks, tx));
        rt.frame(0.016);
        rt.frame(0.5);
        let favorites = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("desktop-favorites"))
            .unwrap();
        assert_eq!(favorites.fill.a, 0.);
        assert!(rt.find("desktop-collection").is_some());
    }

    #[test]
    fn desktop_collections_keep_the_queue_and_transport_and_restore_the_previous_page() {
        for route in [Route::Release(1), Route::LocalTracks, Route::Group(4, 1)] {
            let mut rt = album_runtime(1440., 820., 1.);
            simulate_titlebar(&mut rt);
            rt.update(move |s, tx| {
                s.tab = Tab::Library;
                s.collection = Page::Favorites;
                s.sync_playback(1, girabrani_platform::Status::Paused, 8500);
                s.show(route, tx);
            });
            rt.frame(0.016);
            for width in [1920., 1080., 1390.] {
                rt.set_viewport((width, 820.), 1.);
                rt.frame(0.016);
                let [x, y, w, _] = rt.presented("desktop-collection").unwrap().0;
                assert!(x > 190. && y == 40. && x + w <= width - 260.);
                assert!(rt.find("desktop-queue").is_some());
                assert!(rt.find("play").unwrap().1 > rt.find("detail-1").unwrap().1);
                assert!(rt.find("secondary-page").is_none());
            }
            let saved = rt.state.favorites[1];
            tap(&mut rt, "detail-save-1");
            assert_ne!(saved, rt.state.favorites[1]);
            tap(&mut rt, "expand");
            assert!(rt.state.player.open);
            tap(&mut rt, "collapse");
            assert_eq!(rt.state.pages.current(), Some(route));
            tap(&mut rt, "page-back");
            assert!(rt.state.pages.current().is_none());
            assert_eq!(rt.state.collection, Page::Favorites);
            assert_eq!(rt.state.player.elapsed(), 8500);
        }
    }

    #[test]
    fn desktop_genres_keep_filtered_tracks_and_return_to_search() {
        use rune::{Key, KeyEvent, Mods, TouchPhase};
        let mut rt = album_runtime(1440., 870., 1.);
        rt.update(|s, tx| {
            s.tab = Tab::Search;
            s.output = Some(crate::Output::new(Arc::new(|_, _, _| {})));
            s.sync_playback(1, girabrani_platform::Status::Paused, 8_500);
            s.settings.filter.minimum_rating = 5;
            s.ratings[1] = 5;
            s.ratings[6] = 5;
            s.show(Route::Facets(4), tx);
        });
        rt.frame(0.016);
        let press = |key| KeyEvent {
            key,
            mods: Mods::default(),
        };
        assert!(rt.find("desktop-genres").is_some());
        assert!(rt.find("desktop-queue").is_some());
        rt.update(|_, tx| tx.focus("group-1", true));
        rt.frame(0.016);
        rt.key(press(Key::Enter));
        rt.frame(0.016);
        assert_eq!(rt.state.pages.current(), Some(Route::Group(4, 1)));
        assert!(rt.find("collection-columns").is_some());
        assert!(rt.find("collection-pin").is_none());
        assert!(rt.find("detail-0").is_none());
        assert!(rt.find("detail-6").is_some());
        assert_eq!(rt.state.player.elapsed(), 8500);
        tap(&mut rt, "collection-tags");
        assert_eq!(rt.state.pages.current(), Some(Route::Tags(None)));
        assert!(rt.find("tag-0").is_none());
        tap(&mut rt, "page-back");
        tap(&mut rt, "play-album");
        assert_eq!(rt.state.queue, [1, 6]);
        assert!(!rt.state.player.open);
        rt.key(press(Key::Escape));
        rt.frame(0.016);
        assert!(rt.find("desktop-genres").is_some());
        let (x, y) = rt.find("group-1").unwrap();
        rt.touch(1, TouchPhase::Started, x, y, 0.);
        rt.touch(1, TouchPhase::Ended, x, y, 0.1);
        rt.frame(0.016);
        assert_eq!(rt.state.pages.current(), Some(Route::Group(4, 1)));
        rt.set_viewport((430., 870.), 1.);
        rt.frame(0.016);
        assert!(rt.find("desktop-collection").is_none());
        assert!(rt.find("secondary-page").is_some());
        rt.set_viewport((1440., 870.), 1.);
        rt.frame(0.016);
        assert!(rt.find("desktop-collection").is_some());
        tap(&mut rt, "page-back");
        tap(&mut rt, "page-back");
        assert!(rt.state.pages.current().is_none());
        assert!(rt.state.tab == Tab::Search);
        assert_eq!(rt.state.query.text, "echo park");
    }

    #[test]
    fn content_edge_joins_the_titlebar_to_both_sidebar_widths() {
        let mut rt = album_runtime(1360., 820., 1.);
        simulate_titlebar(&mut rt);
        rt.frame(0.016);
        for compact in [false, true] {
            let [x, y, page_width, _] = rt.presented("desktop-content-edge").unwrap().0;
            let [_, _, width, _] = rt.presented("desktop-sidebar").unwrap().0;
            let [panel_x, _, _, _] = rt.presented("desktop-panel").unwrap().0;
            let [line_x, line_y, stroke, _] = rt.presented("column-divider").unwrap().0;
            assert_eq!(x, width);
            assert_eq!(y, 40.);
            assert!((x + page_width - panel_x).abs() < 0.1);
            assert_eq!((line_x + stroke, line_y, stroke), (panel_x, y + 12., 1.));
            assert_eq!(compact, width == profile::RAIL);
            tap(&mut rt, "toggle-playlists");
        }
        tap(&mut rt, "desktop-show-lyrics");
        assert!(rt.find("column-divider").is_some());
        tap(&mut rt, "desktop-queue-toggle");
        let [x, _, width, _] = rt.presented("desktop-content-edge").unwrap().0;
        assert!((x + width - 1360.).abs() < 0.1);
        assert!(rt.find("column-divider").is_none());
        rt.set_viewport((390., 844.), 1.);
        rt.frame(0.016);
        assert!(rt.find("desktop-content-edge").is_none());
    }

    #[test]
    fn liquid_shortcuts_follow_the_titlebar_and_respect_the_profile_dialog() {
        let mut rt = album_runtime(1360., 820., 1.);
        rt.set_chrome_insets(rune::ChromeInsets::new(80., 0., 40.));
        rt.frame(0.016);
        let first = 80. + profile::RAIL / 2.;
        let search = rt.find("tab-search").unwrap();
        assert_eq!(rt.find("toggle-playlists"), Some((first, 20.)));
        assert_eq!(rt.find("window-back"), Some((first + 34., 20.)));
        assert_eq!(rt.find("window-forward"), Some((first + 68., 20.)));
        assert!(search.0 > profile::RAIL && search.1 > 40.);
        tap(&mut rt, "toggle-playlists");
        assert!(rt.find("desktop-lists").is_none());
        let search = rt.find("tab-search").unwrap();
        assert_eq!(search.0, profile::RAIL / 2.);
        assert!(search.1 > 40.);
        tap(&mut rt, "desktop-profile");
        assert!(rt.find("profile-panel").is_some());
        tap(&mut rt, "tab-search");
        assert!(rt.find("profile-panel").is_none());
        assert!(rt.state.tab != Tab::Search);
        tap(&mut rt, "tab-search");
        assert!(rt.state.tab == Tab::Search);
        tap(&mut rt, "window-back");
        assert!(rt.state.tab == Tab::Library);
        tap(&mut rt, "window-forward");
        assert!(rt.state.tab == Tab::Search);
        rt.update(|s, _| s.settings.hide_lists = true);
        rt.frame(0.016);
        assert!(rt.find("toggle-playlists").is_none());
        assert_eq!(rt.find("tab-search"), Some(search));
        rt.set_chrome_insets(rune::ChromeInsets::new(0., 0., 0.));
        rt.frame(0.016);
        assert!(rt.find("window-navigation").is_none());
        assert!(rt.find("tab-search").unwrap().1 < rt.find("tab-home").unwrap().1);
    }

    #[test]
    fn window_history_restores_nested_lists_and_drops_the_old_branch() {
        let mut rt = album_runtime(1360., 820., 1.);
        simulate_titlebar(&mut rt);
        rt.update(|s, _| {
            s.pages.lists.push(girabrani_library::Playlist {
                name: "Sera".into(),
                tracks: vec![1, 6],
                ..Default::default()
            });
            s.sync_playback(1, girabrani_platform::Status::Paused, 8_500);
        });
        rt.frame(0.016);
        tap(&mut rt, "desktop-lists");
        tap(&mut rt, "desktop-list-0");
        tap(&mut rt, "desktop-profile");
        tap(&mut rt, "window-back");
        assert!(rt.find("profile-panel").is_none());
        assert_eq!(rt.state.pages.current(), Some(Route::List(0)));
        tap(&mut rt, "tab-home");
        tap(&mut rt, "window-back");
        assert_eq!(rt.state.pages.current(), Some(Route::List(0)));
        tap(&mut rt, "window-back");
        assert_eq!(rt.state.pages.current(), Some(Route::Lists));
        tap(&mut rt, "window-forward");
        assert_eq!(rt.state.pages.current(), Some(Route::List(0)));
        tap(&mut rt, "window-forward");
        assert!(rt.state.tab == Tab::Home);
        assert_eq!(rt.state.pages.current(), None);
        tap(&mut rt, "window-back");
        tap(&mut rt, "tab-search");
        assert!(rt.state.forward.is_empty());
        assert_eq!(rt.state.query.text, "echo park");
        assert_eq!(rt.state.player.elapsed(), 8_500);
        assert_eq!(rt.state.selected, 1);
    }

    #[test]
    fn titlebar_keeps_the_track_centered_and_makes_room_for_caption_buttons() {
        let mut rt = album_runtime(1380., 800., 1.);
        simulate_titlebar(&mut rt);
        rt.update(|s, _| s.sync_playback(1, girabrani_platform::Status::Paused, 8_500));
        for width in [1380., 1080., 660., 540.] {
            rt.set_viewport((width, 800.), 1.);
            rt.frame(0.016);
            assert_eq!(rt.find("window-titlebar"), Some((width / 2., 20.)));
            assert_eq!(rt.find("window-progress").is_some(), width >= 1000.);
            assert_eq!(rt.find("window-credit").is_some(), width >= 660.);
            assert_eq!(rt.find("window-track-1"), Some((width / 2., 20.)));
            assert!(rt.find("window-play").is_some());
            assert!(rt.find("open-mini").is_some());
            assert!(rt.find("play").is_some());
            assert!(rt.find("window-cover").unwrap().0 > 140.);
            assert!(rt.find("window-title").unwrap().0 < width - 140.);
        }
    }

    #[test]
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    fn phone_sized_windows_keep_only_the_window_buttons() {
        let mut rt = album_runtime(430., 840., 1.);
        rt.headless_chrome(rune::Chrome::DEFAULT, Some(TITLEBAR), false);
        rt.update(|s, _| s.sync_playback(1, girabrani_platform::Status::Paused, 8_500));
        for (width, height) in [(430., COMPACT_BAR), (900., 40.), (430., COMPACT_BAR)] {
            rt.set_viewport((width, 840.), 1.);
            for _ in 0..3 {
                rt.frame(0.016);
            }
            let [_, top, _, bar] = rt.presented("window-titlebar").unwrap().0;
            assert_eq!((top, bar), (0., height), "{width}");
            assert_eq!(rt.find("titlebar-divider").is_some(), width >= 500.);
        }
        assert!(rt.find("window-track-1").is_none());
        #[cfg(target_os = "windows")]
        tap(&mut rt, "window-close");
    }

    #[test]
    fn long_desktop_queue_scrolls_independently_of_the_library() {
        let mut rt = album_runtime(1280., 820., 1.);
        rt.update(|s, _| {
            s.catalog = girabrani_library::Catalog::fixture(1000);
            s.replace_queue((0..1000).collect());
            s.ratings.items.resize(1000, 0);
            s.favorites.items.resize(1000, false);
            s.pages.covers.items.resize(1000, None);
            s.pages.artwork.saved.items.resize(1000, None);
            s.query = Default::default();
            s.tab = Tab::Library;
            s.collection = Page::Songs;
            s.settings.current_first = false;
        });
        rt.frame(0.016);
        assert!(rt.find("desktop-track-1").is_some());
        assert!(rt.find("desktop-track-999").is_none());
        let first = rt.find("result-0").unwrap();
        for _ in 0..15 {
            rt.wheel(1140., 400., -120.);
            rt.frame(0.016);
        }
        assert!(rt.panic_report().is_none());
        assert!(rt.scroll_offset_f64("desktop-queue-list").unwrap().1 > 500.);
        assert_eq!(rt.scroll_offset_f64("viewport").unwrap().1, 0.);
        assert!(rt.find("desktop-track-2").is_none());
        assert_eq!(rt.find("result-0"), Some(first));
        let (x, y) = rt.find("thumb").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_move(x, y + 820.);
        rt.frame(0.016);
        rt.pointer_up(x, y + 820.);
        rt.frame(0.016);
        assert!(rt.find("desktop-track-999").is_some());
        assert!(rt.find("desktop-duration-999").is_some());
        assert!(rt.find("desktop-more-999").is_some());
        assert!(rt.find("desktop-track-2").is_none());
        assert!(rt.find("desktop-track-1").is_some()); // Pinned current track.
        assert!(rt.elements().len() < 2000);
        assert_eq!(rt.state.queue, (0..1000).collect::<Vec<_>>());
        assert_eq!(rt.find("result-0"), Some(first));
        rt.set_viewport((1080., 540.), 1.);
        rt.frame(0.016);
        assert!(rt.find("desktop-number-999").is_some());
    }

    #[test]
    fn sidebar_folder_follows_the_grid_and_window_history() {
        let mut rt = album_runtime(1360., 820., 1.);
        simulate_titlebar(&mut rt);
        rt.update(|s, _| {
            for i in 0..80 {
                let name = format!("Mix {i}");
                if i < 2 {
                    s.pages.list_folders.insert(name.clone(), "Sera".into());
                }
                s.pages.lists.push(girabrani_library::Playlist {
                    name,
                    tracks: vec![i % 8],
                    ..Default::default()
                });
            }
        });
        rt.frame(0.016);
        assert!(rt.find("desktop-list-0").is_none());
        tap(&mut rt, "desktop-folder-0");
        rt.frame(0.016);
        assert!(rt.find("playlist-0").is_some() && rt.find("desktop-list-0").is_some());
        tap(&mut rt, "window-back");
        rt.frame(0.016);
        assert!(rt.find("playlist-folder-0").is_some());
        assert!(rt.find("playlist-79").is_none());
        tap(&mut rt, "window-forward");
        rt.frame(0.016);
        assert_eq!(rt.state.pages.open_folder.as_deref(), Some("Sera"));
        tap(&mut rt, "desktop-lists");
        rt.frame(0.016);
        assert!(rt.state.pages.open_folder.is_none());
        rt.update(|_, tx| tx.scroll_to_instant("page-body", 0., 60_000.));
        for _ in 0..5 {
            rt.frame(0.016);
        }
        tap(&mut rt, "playlist-79");
        assert_eq!(rt.state.pages.current(), Some(Route::List(79)));
    }

    #[test]
    fn large_sidebar_only_mounts_visible_playlists_and_follows_edits() {
        let mut rt = album_runtime(1360., 820., 1.);
        rt.update(|s, _| {
            s.pages.lists = (0..1000)
                .map(|i| girabrani_library::Playlist {
                    name: format!("Playlist {i}"),
                    tracks: vec![i % 8],
                    ..Default::default()
                })
                .collect();
        });
        rt.frame(0.016);
        assert!(rt.find("desktop-list-0").is_some());
        assert!(rt.find("desktop-list-999").is_none());
        let home = rt.find("tab-home").unwrap();
        let profile = rt.find("desktop-profile").unwrap();
        rt.update(|s, tx| {
            s.pages.lists[999].name = "Sunset".into();
            tx.scroll_to_instant("desktop-playlists", 0., 60_000.);
        });
        rt.frame(0.016);
        assert!(rt.find("desktop-list-0").is_none());
        assert_eq!(rt.find("tab-home"), Some(home));
        assert_eq!(rt.find("desktop-profile"), Some(profile));
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.text.as_deref() == Some("Sunset"))
        );
        tap(&mut rt, "desktop-list-999");
        assert_eq!(rt.state.pages.current(), Some(Route::List(999)));
    }

    #[test]
    fn sidebar_highlights_the_open_playlist_and_its_index() {
        let mut rt = album_runtime(1360., 820., 1.);
        rt.update(|s, _| {
            s.pages.lists.push(girabrani_library::Playlist {
                name: "Sera".into(),
                tracks: vec![1, 6],
                ..Default::default()
            });
        });
        rt.frame(0.016);
        tap(&mut rt, "desktop-lists");
        assert_eq!(rt.find("sidebar-selection"), rt.find("desktop-lists"));
        rt.poll = Some(crate::poll);
        rt.set_system_reduced_motion(false);
        rt.frame(0.016);
        let (x, y) = rt.find("desktop-list-0").unwrap();
        rt.pointer_down(x, y);
        for _ in 0..3 {
            rt.frame(0.016);
        }
        let [left, _, width, _] = rt.presented("desktop-sidebar").unwrap().0;
        assert!(!rt.effect_slots().any(|slot| {
            matches!(slot.mark, crate::lens::BUBBLE | crate::lens::TAB_LENS)
                && slot.rect[0] < left + width
        }));
        rt.pointer_up(x, y);
        rt.frame(0.5);
        assert_eq!(rt.state.pages.current(), Some(Route::List(0)));
        let playlist_alpha = |rt: &rune::Runtime<State>| {
            rt.elements()
                .iter()
                .find(|e| !e.exiting && e.key.as_deref() == Some("desktop-list-0"))
                .unwrap()
                .fill
                .a
        };
        assert!(playlist_alpha(&rt) > 0.);
        tap(&mut rt, "tab-home");
        rt.frame(0.5);
        assert_eq!(rt.state.pages.current(), None);
        assert_eq!(rt.find("sidebar-selection"), rt.find("tab-home"));
        assert_eq!(playlist_alpha(&rt), 0.);
        let (x, y) = rt.find("desktop-list-0").unwrap();
        rt.touch(1, rune::TouchPhase::Started, x, y, 0.);
        for _ in 0..36 {
            rt.frame(0.016);
        }
        assert!(rt.state.held.is_open());
        rt.touch(1, rune::TouchPhase::Ended, x, y, 0.6);
    }

    #[test]
    fn listening_sidebar_keeps_the_cue_centered_when_resizing_lyrics() {
        for (width, height, scale) in [(1080., 600., 1.), (1360., 820., 1.), (2200., 1040., 2.)] {
            let mut rt = album_runtime(width, height, scale);
            rt.set_system_reduced_motion(true);
            rt.update(|s, _| {
                s.style = crate::Style::Material;
                s.sync_playback(1, girabrani_platform::Status::Paused, 8_500);
                s.desktop_lyrics = true;
            });
            rt.frame(0.016);
            let current = rt.presented("desktop-current").unwrap().0;
            for step in [1, 2, 3, 4] {
                tap(&mut rt, "desktop-lyric-size-1");
                rt.frame(0.016);
                assert_eq!(rt.state.settings.lyric_scale(), 1. + 0.25 * step as f32);
                let center = |key| rt.find(key).unwrap().1;
                assert!(
                    (center("lyric-4") - center("lyrics-list")).abs() <= 2.,
                    "{width} step {step}: {} vs {}",
                    center("lyric-4"),
                    center("lyrics-list")
                );
                let [_, y, _, h] = rt.presented("desktop-lyric-size-1").unwrap().0;
                assert!(y + h <= height);
                assert_eq!(rt.presented("desktop-current").unwrap().0, current);
                assert_eq!(rt.state.player.elapsed(), 8_500);
            }
            tap(&mut rt, "desktop-lyric-size--1");
            assert_eq!(rt.state.settings.lyric_scale(), 1.75);
        }
    }

    #[test]
    fn listening_sidebar_seeks_on_return_and_hides_size_without_lyrics() {
        use rune::{Key, KeyEvent, Mods};
        let mut rt = album_runtime(1360., 820., 1.);
        rt.update(|s, _| {
            s.output = Some(crate::Output::new(Arc::new(|_, _, _| {})));
            s.sync_playback(1, girabrani_platform::Status::Paused, 0);
            s.desktop_lyrics = true;
        });
        rt.frame(0.016);
        rt.update(|_, tx| tx.focus("lyric-2", true));
        rt.frame(0.016);
        rt.key(KeyEvent {
            key: Key::Enter,
            mods: Mods::default(),
        });
        rt.frame(0.016);
        assert_eq!(rt.state.player.elapsed(), 4250);
        rt.update(|s, _| s.lyrics[1].replace(Some((String::new(), Vec::new()))));
        rt.frame(0.016);
        assert!(rt.find("open-lyrics").is_some());
        assert!(rt.find("desktop-lyric-size-1").is_none());
        assert!(rt.find("desktop-current").is_some());
    }

    #[test]
    fn desktop_lyrics_preview_seeks_without_moving_playback() {
        let mut rt = album_runtime(1360., 820., 1.);
        rt.update(|s, _| {
            s.sync_playback(1, girabrani_platform::Status::Paused, 0);
            s.desktop_lyrics = true;
        });
        rt.frame(0.016);
        rt.update(|s, _| s.player.preview = Some(4250));
        rt.frame(0.016);
        assert!(rt.find("active-1-2-0").is_some());
        assert_eq!(rt.state.player.elapsed(), 0);
    }

    #[test]
    fn metal_album_buttons_sample_artwork_unless_transparency_is_reduced() {
        for width in [390., 1360.] {
            let mut rt = album_runtime(width, 844., 1.);
            rt.update(|s, _| {
                s.settings.metal = true;
                s.prepare_page(Route::Release(0));
            });
            for opaque in [false, true] {
                rt.set_system_reduced_transparency(opaque);
                rt.frame(0.016);
                let (x, y) = rt.find("customize-page").unwrap();
                let samples = rt.effect_slots().any(|slot| {
                    let [left, top, w, h] = slot.rect;
                    slot.mark == crate::lens::BUBBLE
                        && slot.backdrop
                        && (left..=left + w).contains(&x)
                        && (top..=top + h).contains(&y)
                });
                assert_eq!(samples, !opaque, "width {width}");
            }
        }
    }

    #[test]
    fn metal_mini_player_samples_the_page_only_when_transparency_is_allowed() {
        let mut rt = album_runtime(1360., 820., 1.);
        rt.update(|s, _| {
            s.settings.metal = true;
            s.sync_playback(1, girabrani_platform::Status::Paused, 8500);
        });
        let samples = |rt: &mut rune::Runtime<State>| {
            rt.frame(0.016);
            rt.effect_slots()
                .any(|slot| slot.mark == crate::lens::TABS && slot.data[1] == 0.)
        };
        assert!(samples(&mut rt));
        let saved = rt.state.favorites[1];
        tap(&mut rt, "mini-favorite");
        assert_ne!(saved, rt.state.favorites[1]);
        rt.set_system_reduced_transparency(true);
        assert!(!samples(&mut rt));
        rt.set_system_reduced_transparency(false);
        rt.set_system_increased_contrast(true);
        assert!(!samples(&mut rt));
        rt.set_system_increased_contrast(false);
        rt.update(|s, _| s.settings.opaque = true);
        assert!(!samples(&mut rt));
        rt.update(|s, _| {
            s.settings.opaque = false;
            s.settings.glass = Some(100);
        });
        assert!(!samples(&mut rt));
        rt.update(|s, _| s.settings.glass = None);
        assert!(samples(&mut rt));
        use rune::gpu::{AdapterInfo, Backend, DeviceType};
        let mut gpu = AdapterInfo::new(DeviceType::VirtualGpu, Backend::Vulkan);
        gpu.name = "SwiftShader Device".into();
        rt.core_mut().set_gpu_adapter_info(Some(gpu.into()));
        assert!(!samples(&mut rt));
    }

    #[test]
    fn rapid_skips_keep_the_dock_and_queue_on_the_same_song() {
        let mut rt = album_runtime(1360., 820., 1.);
        rt.update(|s, _| {
            s.output = Some(crate::Output::new(Arc::new(|_, _, _| {})));
            s.sync_playback(0, girabrani_platform::Status::Paused, 0);
            s.replace_queue(vec![0, 2, 5, 3]);
        });
        rt.frame(0.016);
        for target in [2, 5, 3] {
            tap(&mut rt, "next");
            assert_eq!(rt.state.selected, target);
            assert!(rt.presented(&format!("mini-song-{target}")).is_some());
            assert!(rt.presented(&format!("desktop-track-{target}")).is_some());
        }
    }

    #[test]
    fn queue_links_back_to_the_playlist_at_the_unrotated_position() {
        for (width, key) in [(1360., "desktop-queue-origin"), (390., "queue-origin")] {
            let mut rt = album_runtime(width, 844., 1.);
            rt.update(move |s, _| {
                s.settings.language = 1;
                s.pages.lists.push(girabrani_library::Playlist {
                    name: "Sera".into(),
                    tracks: vec![3, 1, 6],
                    ..Default::default()
                });
                s.player.queue_playlist = Some("Sera".into());
                s.replace_queue(vec![3, 1, 6]);
                s.sync_playback(1, girabrani_platform::Status::Paused, 8500);
                if width < 600. {
                    s.player.queue_scene();
                }
            });
            rt.frame(0.016);
            assert!(rt.elements().iter().any(|el| el.key.as_deref() == Some(key)
                && el.label.as_deref() == Some("Da Sera · 2 di 3")));
            tap(&mut rt, key);
            assert_eq!(rt.state.pages.current(), Some(Route::List(0)));
            assert!(!rt.state.player.open);
            assert_eq!(rt.state.selected, 1);
            assert_eq!(rt.state.queue, [3, 1, 6]);
        }
    }

    #[test]
    fn desktop_dock_seeks_without_expanding_or_changing_song() {
        let mut rt = album_runtime(1080., 720., 1.);
        rt.update(|s, _| {
            s.output = Some(crate::Output::new(Arc::new(|_, _, _| {})));
            s.sync_playback(1, girabrani_platform::Status::Paused, 0);
            s.replace_queue((0..8).collect());
        });
        rt.frame(0.016);
        let (x, y) = rt.find("mini-seek").unwrap();
        rt.pointer_move(x, y);
        rt.frame(0.016);
        let [left, top, w, h] = rt.presented("seek-hint").unwrap().0;
        assert!((left + w / 2. - x).abs() < 2. && top + h < y);
        assert_eq!(rt.state.player.elapsed(), 0);
        assert!(rt.state.player.preview.is_none());
        rt.pointer_move(x, y - 80.);
        rt.frame(0.016);
        assert!(rt.find("seek-hint").is_none());
        tap(&mut rt, "mini-seek");
        let half = girabrani_library::duration_ms(1) / 2;
        assert!(rt.state.player.elapsed().abs_diff(half) < 10);
        let (x, y) = rt.find("mini-seek").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_move(x + 62., y);
        rt.pointer_up(x + 62., y);
        rt.frame(0.016);
        assert_eq!(rt.state.selected, 1);
        assert!(rt.state.player.elapsed() > half);
        assert!(!rt.state.player.open);
        assert!(rt.state.player.preview.is_none());
        let saved = rt.state.favorites[1];
        tap(&mut rt, "mini-favorite");
        assert_ne!(saved, rt.state.favorites[1]);
        let repeat = rt.state.repeat;
        tap(&mut rt, "mini-repeat");
        assert!(rt.state.repeat != repeat);
        tap(&mut rt, "mini-shuffle");
        assert!(rt.state.before_shuffle.is_some());
        tap(&mut rt, "mini-shuffle");
        assert_eq!(rt.state.queue, (0..8).collect::<Vec<_>>());
        tap(&mut rt, "expand");
        assert!(rt.state.player.open);
    }

    #[test]
    fn desktop_listening_arrows_and_playlist_shortcut() {
        let mut rt = album_runtime(1180., 730., 1.);
        rt.update(|s, _| {
            s.tab = Tab::Home;
            s.query = Default::default();
            s.settings.current_first = false;
            // One recent song leaves enough covers to run past the edge.
            s.recently_played = vec![1];
        });
        rt.frame(0.016);
        assert!(rt.find("desktop-earlier").is_some());
        assert!(rt.find("desktop-duration-2").is_some());
        rt.update(|_, tx| tx.scroll_center_in("viewport", "explore-strip-forward"));
        rt.frame(0.016);
        tap(&mut rt, "explore-strip-forward");
        for _ in 0..30 {
            rt.frame(0.016);
        }
        assert!(rt.scroll_offset_f64("explore-strip").unwrap().0 > 100.);
        tap(&mut rt, "explore-strip-back");
        for _ in 0..30 {
            rt.frame(0.016);
        }
        assert!(rt.scroll_offset_f64("explore-strip").unwrap().0 < 1.);
        rt.update(|s, _| {
            s.settings.current_first = true;
            s.settings.hide_discover = true;
            s.recently_played = vec![1];
        });
        rt.frame(0.016);
        assert!(rt.find("desktop-earlier").is_none());
        assert!(rt.find("explore-strip-forward").is_none());
        assert!(rt.find("recent-1").is_some());
        assert!(rt.find("explore-shelf").is_none());
        tap(&mut rt, "desktop-new-list");
        assert_eq!(rt.state.pages.current(), Some(Route::Editor(None)));
    }

    #[test]
    fn desktop_queue_follows_collection_and_survives_resize() {
        let mut rt = album_runtime(1180., 730., 1.);
        rt.update(|s, _| {
            s.output = Some(crate::Output::new(Arc::new(|_, _, _| {})));
        });
        rt.frame(0.016);
        rt.update(|s, tx| Page::Artists.open(s, tx));
        rt.frame(0.016);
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
        crate::tests::open_settings(&mut rt);
        assert!(rt.state.settings.open);
        assert!(rt.back_gesture(rune::BackGestureEvent::Committed));
        rt.set_system_text_scale(2.);
        rt.frame(0.016);
        tap(&mut rt, "play-album");
        assert!(rt.state.player.open);
        assert_eq!(rt.state.queue, (0..8).collect::<Vec<_>>());
    }
}

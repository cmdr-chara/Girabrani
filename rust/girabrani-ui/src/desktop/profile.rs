use super::*;
use crate::Style;

pub(crate) const RAIL: f32 = 56.;
const GAP: f32 = 8.;
const PANEL: rune::Icon = rune::Icon {
    name: "playlist-sidebar",
    view: 24.,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.6"><rect x="2" y="4" width="20" height="16" rx="3"/><path d="M9 4v16"/></g>"#,
};

#[derive(Default)]
pub(crate) struct Sidebar {
    pub(super) collapsed: bool,
    pub(super) library_folded: bool,
    pub(super) width_preview: Option<usize>,
    pub(crate) queue_handle: bool,
    #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
    pub(super) playlist_drop: super::playlist_drop::Feedback,
    open: bool,
    phase: f32,
    last_tick: Option<f64>,
    plays: u64,
    reduced: bool,
}

impl Sidebar {
    pub(crate) fn compact(s: &State) -> bool {
        s.sidebar.collapsed || s.settings.hide_lists
    }

    fn toggle(s: &mut State, tx: &mut Tx) {
        let sidebar = &mut s.sidebar;
        sidebar.open = !sidebar.open;
        if sidebar.open {
            sidebar.plays = s.play_counts.items.iter().map(|&n| u64::from(n)).sum();
        }
        if sidebar.reduced {
            sidebar.phase = if sidebar.open { 1. } else { 0. };
            return;
        }
        sidebar.last_tick = Some(tx.clock());
        tx.wake_at(tx.clock());
    }

    fn close(s: &mut State, tx: &mut Tx) {
        if s.sidebar.open {
            Self::toggle(s, tx);
        }
    }

    pub(crate) fn poll(&mut self, tx: &mut Tx) -> bool {
        #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
        let expired = self.playlist_drop.expire(tx.clock());
        #[cfg(any(target_os = "android", target_os = "ios", target_env = "ohos"))]
        let expired = false;
        let target = if self.open { 1. } else { 0. };
        if self.phase == target {
            return expired;
        }
        let now = tx.clock();
        let elapsed = (now - self.last_tick.replace(now).unwrap_or(now)).max(0.) as f32;
        self.phase = if self.open {
            (self.phase + elapsed / 0.25).min(1.)
        } else {
            (self.phase - elapsed / 0.20).max(0.)
        };
        if self.phase != target {
            tx.wake_at(tx.clock());
        }
        true
    }
}

pub(crate) fn palette(s: &State, l: Layout) -> Layout {
    if l.style != Style::Liquid || l.own_color() || s.catalog.tracks().is_empty() {
        l
    } else {
        l.song_sheet(s.cover_id(s.selected))
    }
}

/// Only playback colors the rail. Browsing another album must not change it.
pub(super) fn wash(s: &State, dark: bool) -> [Color; 2] {
    if s.settings.theme.is_some()
        || !s.player.has_session
        || s.catalog.tracks().get(s.selected).is_none()
    {
        return [Color::TRANSPARENT; 2];
    }
    let colors = crate::art::palette(s.cover_id(s.selected)).surface_colors(dark);
    let tint = Color::srgb(colors.top).mix(Color::srgb(colors.accent), 0.38);
    let strength = if dark { 0.34 } else { 0.24 } * if s.style == Style::Miuix { 0.65 } else { 1. };
    [tint.alpha(strength), tint.alpha(strength * 0.18)]
}

fn open_preferences(s: &mut State, tx: &mut Tx) {
    Sidebar::close(s, tx);
    s.pages.clear();
    settings::show_overview(s, tx);
}

pub(super) fn rail(
    s: &State,
    l: Layout,
    t: &Strings,
    search: El,
    links: El,
    columns: Columns,
    bar: Option<&mut WindowBar>,
) -> El {
    let toggle = if s.sidebar.collapsed {
        t.show_playlists
    } else {
        t.hide_playlists
    };
    let toggle = (columns == Columns::Expanded && !s.settings.hide_lists).then(|| {
        l.desktop_shortcut("toggle-playlists", toggle, &PANEL, false)
            .expanded(!s.sidebar.collapsed)
            .controls("desktop-playlists")
            .tab_always(true)
            .on_press(|s: &mut State| s.sidebar.collapsed = !s.sidebar.collapsed)
    });
    let expanded = columns.sidebar(s) == Columns::Expanded;
    let reduced = l.reduced_motion || s.settings.reduce_dock_motion;
    let rail = col()
        .key("desktop-rail")
        .w_full()
        .grow(1.)
        .min_h(0.)
        .px(if expanded { 9. } else { 7. })
        .gap(4.)
        .on_unmount(|s: &mut State, _| {
            s.sidebar.open = false;
            s.sidebar.phase = 0.;
        });
    let rail = if let Some(bar) = bar {
        bar.shortcuts = Some(
            row()
                .key("window-navigation")
                .center_y()
                .gap(2.)
                .children(
                    toggle.map(|item| item.size(32., 32.).min_h(32.).radius(8.).no_window_drag()),
                )
                .child(history::arrow(s, l, t, false))
                .child(history::arrow(s, l, t, true)),
        );
        rail.child(search)
    } else if expanded {
        rail.child(
            row()
                .key("desktop-search-row")
                .w_full()
                .gap(4.)
                .center_y()
                .child(search.w(0.).grow(1.).min_w(0.))
                .children(toggle.map(|item| item.size(34., 34.).min_h(34.).radius(8.))),
        )
    } else {
        rail.children(toggle).child(search)
    };
    let preferences = l
        .desktop_shortcut(
            "rail-settings",
            t.settings,
            &navigation::SETTINGS,
            s.settings.open,
        )
        .on_press(open_preferences);
    let listener = &s.pages.listener;
    let profile = row()
        .key("desktop-profile")
        .h(42.)
        .center_y()
        .role("button")
        .label_static(t.profile)
        .help(t.profile)
        .focusable(true)
        .press_on_return()
        .hover_fill(l.primary.alpha(0.08))
        .on_press(move |s: &mut State, tx: &mut Tx| {
            s.sidebar.reduced = reduced;
            Sidebar::toggle(s, tx);
        });
    let rail = rail.child(links);
    if !expanded {
        return rail.child(preferences).child(
            profile
                .w(42.)
                .center()
                .radius(21.)
                .child(listener.avatar(34., l.accent)),
        );
    }
    let profile = profile
        .w(0.)
        .min_w(0.)
        .grow(1.)
        .px(6.)
        .gap(9.)
        .radius(12.)
        .child(listener.avatar(26., l.accent))
        .child(
            l.home_label(t.profile, 14., 520., l.primary)
                .truncate()
                .grow(1.)
                .min_w(0.),
        );
    rail.child(
        row()
            .key("desktop-footer")
            .w_full()
            .radius(10.)
            .fill(l.primary.alpha(if l.dark { 0.055 } else { 0.045 }))
            .center_y()
            .gap(4.)
            .child(profile)
            .child(preferences.size(42., 42.)),
    )
}

/// Both edges follow the same reversible clock. The queue and transport
/// buttons keep their positions, only the seek track gives up width.
pub(crate) struct Reveal {
    pub shift: f32,
    width: f32,
    progress: f32,
    remaining: f32,
}

impl Reveal {
    pub(crate) fn new(s: &State, dock: navigation::DockLayout, margin: f32) -> Self {
        let l = dock.layout;
        // Reserve enough space for the title and seek track on narrow desktops.
        let unit = l.scale.max(1.);
        let origin = margin + dock.inset();
        let room = origin + dock.wave_width() - 100. * unit - RAIL - GAP - 12.;
        let width = room.clamp(208. * unit, 242. * unit);
        let travel = (RAIL + GAP + width + 12. - origin).max(0.);
        let phase = s.sidebar.phase;
        let progress = if l.reduced_motion || s.settings.reduce_dock_motion {
            if s.sidebar.open { 1. } else { 0. }
        } else {
            1. - (1. - phase).powi(3) * (1. + 2. * phase)
        };
        Self {
            width,
            progress,
            shift: travel * progress,
            remaining: travel * (1. - progress),
        }
    }

    pub(crate) fn menu(
        &self,
        s: &State,
        l: Layout,
        t: &Strings,
        cx: &Cx<State>,
        clearance: f32,
    ) -> Option<El> {
        if !s.sidebar.open && self.progress == 0. {
            return None;
        }
        let [top, _, bottom, left] = crate::safe_area(cx);
        // Keep the entire profile trigger clear of its menu in the wide sidebar.
        let clearance = if Columns::for_window(s, cx).sidebar(s) == Columns::Expanded {
            clearance.max(16. + 42. + GAP)
        } else {
            clearance
        };
        let height = (cx.window_height() - top - bottom - clearance - GAP).max(1.);
        let plays = s.sidebar.plays;
        let summary = format!("{plays} {}", t.plays_count[usize::from(plays != 1)]);
        let listener = &s.pages.listener;
        let header = row()
            .w_full()
            .center_y()
            .gap(10.)
            .px(8.)
            .py(6.)
            .child(listener.avatar(26., l.accent))
            .child(
                col()
                    .w(0.)
                    .grow(1.)
                    .gap(2.)
                    .child(
                        l.home_label(listener.name(t), 14., 580., l.primary)
                            .truncate(),
                    )
                    .child(l.home_label(&summary, 12.5, 450., l.secondary).truncate()),
            );
        let entry = |key: &str, label: &str, symbol: &'static rune::Icon| {
            row()
                .key(key)
                .w_full()
                .min_h(34.)
                .px(8.)
                .py(5.)
                .center_y()
                .gap(10.)
                .role("button")
                .label(label)
                .focusable(true)
                .press_on_return()
                .radius(8.)
                .hover_fill(l.primary.alpha(0.08))
                .press_fill(l.accent.alpha(0.16))
                .child(icon(symbol, 18.).color(l.primary.alpha(0.86)))
                .child(
                    l.home_label(label, 14., 460., l.primary)
                        .w(0.)
                        .grow(1.)
                        .min_w(0.),
                )
        };
        let page = |key: &str, route: Route, symbol: &'static rune::Icon| {
            let label = match route {
                Route::Stats => t.my_listening,
                Route::About => t.about_short,
                _ => route.title(t),
            };
            entry(key, label, symbol).on_press(move |s: &mut State, tx: &mut Tx| {
                Sidebar::close(s, tx);
                show(s, route, tx);
            })
        };
        let divider = || l.divider(8.).mt(5.).mb(5.);
        let base = Color::srgb(if l.dark { 0x212124 } else { 0xfafafb });
        let surface = match l.style {
            Style::Liquid => base.mix(l.background, 0.3).mix(l.accent, 0.018),
            Style::Material => l.surface().mix(l.accent, 0.06),
            Style::Miuix => l.home_surface(),
        };
        let panel = col()
            .key("profile-panel")
            .w(self.width)
            .max_h(height)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .padding(6.)
            .radius(17.)
            .continuous_corners()
            .fill(surface)
            .border(1., l.primary.alpha(0.10))
            .child(header)
            .child(divider())
            .child(page("profile-listening", Route::Stats, &pages::STATS))
            .child(page("profile-edit", Route::Listener, &library::ARTIST))
            .child(
                page("profile-share", Route::Card, &pages::listener::SHARE)
                    .disabled(plays == 0)
                    .opacity(if plays == 0 { 0.45 } else { 1. }),
            )
            .child(divider())
            .child(entry("settings", t.settings, &navigation::SETTINGS).on_press(open_preferences))
            .child(page("profile-about", Route::About, &pages::INFO))
            .offset(-self.remaining, 0.)
            .offset_motion(rune::Spring::NONE);
        let panel = if l.reduced_motion {
            panel.motion(rune::Spring::NONE)
        } else {
            panel
        };
        let frame = el()
            .w(self.width)
            .clip_rounded(0.)
            .pin(
                Some(left + RAIL + GAP),
                None,
                None,
                Some(bottom + clearance),
            )
            .opacity(self.progress)
            .opacity_motion(rune::Spring::NONE)
            .child(panel);
        let layer = el()
            .key("profile-menu")
            .absolute(0., 0.)
            .w_full()
            .h_full()
            .transition(rune::Transition::none())
            .child(frame);
        Some(if s.sidebar.open {
            layer
                .role("dialog")
                .label(t.profile)
                .modal_tx(false, Sidebar::close)
                .focus_return("desktop-profile")
                .on_background_press(Sidebar::close)
                .on_back_gesture(|s: &mut State, event, tx| {
                    if event == rune::BackGestureEvent::Committed {
                        Sidebar::close(s, tx);
                    }
                    true
                })
        } else {
            layer.inert()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{album_runtime, tap};
    use rune::{Key, KeyEvent};

    #[test]
    fn sidebar_wash_follows_playback_unless_a_fixed_color_is_selected() {
        let mut rt = album_runtime(1360., 820., 1.);
        assert_eq!(wash(&rt.state, true), [Color::TRANSPARENT; 2]);
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            rt.update(move |s, _| {
                s.style = style;
                s.settings.theme = None;
                s.sync_playback(0, girabrani_platform::Status::Paused, 0);
            });
            rt.frame(0.016);
            assert!(
                rt.elements()
                    .iter()
                    .any(|e| e.key.as_deref() == Some("sidebar-wash"))
            );
            let first = [false, true].map(|dark| wash(&rt.state, dark));
            rt.update(|s, _| s.sync_playback(1, girabrani_platform::Status::Paused, 0));
            for (dark, before) in [false, true].into_iter().zip(first) {
                let after = wash(&rt.state, dark);
                assert_ne!(before[0], after[0]);
                assert_ne!(before[1], after[1]);
            }
            rt.update(|s, _| s.settings.theme = Some([142, 52]));
            assert_eq!(wash(&rt.state, true), [Color::TRANSPARENT; 2]);
        }
    }

    #[test]
    fn profile_slide_reverses_without_covering_the_player() {
        for compact in [false, true] {
            let mut rt = album_runtime(1360., 820., 1.);
            rt.poll = Some(crate::poll);
            if compact {
                tap(&mut rt, "toggle-playlists");
                assert!(rt.find("desktop-lists").is_none());
            }
            rt.set_system_reduced_motion(false);
            rt.frame(0.5);
            let start = rt.presented("mini-drag").unwrap().0;
            let play = rt.find("play").unwrap();
            let check = |rt: &rune::Runtime<State>| {
                let [x, _, w, _] = rt.presented("mini-drag").unwrap().0;
                let [menu, _, width, _] = rt.presented("profile-panel").unwrap().0;
                assert!(x >= start[0] && x <= 319., "{x} {start:?}");
                assert!((x + w - start[0] - start[2]).abs() < 1.);
                assert!((x - menu - width - 12.).abs() < 1.1, "{x} {menu} {width}");
                assert_eq!(rt.find("play"), Some(play));
                x
            };
            tap(&mut rt, "desktop-profile");
            rt.frame(0.08);
            let moving = check(&rt);
            assert!(moving > start[0] && moving < 318.);
            tap(&mut rt, "desktop-profile");
            rt.frame(0.03);
            assert!(check(&rt) < moving);
            tap(&mut rt, "desktop-profile");
            for _ in 0..17 {
                rt.frame(1. / 60.);
                check(&rt);
            }
            assert!((check(&rt) - 318.).abs() < 1.);
            let (x, y) = rt.find("tab-home").unwrap();
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            for _ in 0..16 {
                rt.frame(0.016);
            }
            assert!(rt.find("profile-panel").is_none());
            assert_eq!(rt.presented("mini-drag").unwrap().0, start);
        }
    }

    #[test]
    fn profile_keyboard_return_escape_and_tint() {
        let mut rt = album_runtime(1080., 540., 1.);
        let top = rt.find("toggle-playlists").unwrap().1;
        let lists = rt.find("desktop-lists").unwrap().1;
        assert_eq!(rt.find("tab-search").unwrap().1, top);
        assert!(lists > rt.find("desktop-favorites").unwrap().1);
        assert_eq!(rt.find("desktop-new-list").unwrap().1, lists);
        rt.update(|s, _| s.play_counts.fill(0));
        let press = |rt: &mut rune::Runtime<State>, key| {
            rt.key(KeyEvent {
                key,
                mods: Default::default(),
            });
            rt.frame(0.016);
        };
        rt.update(|_, tx| tx.focus("desktop-profile", true));
        rt.frame(0.016);
        press(&mut rt, Key::Enter);
        let [x, _, width, _] = rt.presented("profile-panel").unwrap().0;
        assert_eq!(x, 64.);
        assert_eq!(rt.presented("mini-drag").unwrap().0[0], x + width + 12.);
        tap(&mut rt, "profile-share");
        assert!(rt.state.pages.current().is_none());
        assert!(rt.find("profile-panel").is_some());
        let tint = |rt: &rune::Runtime<State>| {
            rt.elements()
                .into_iter()
                .find(|e| e.key.as_deref() == Some("profile-panel"))
                .unwrap()
                .fill
        };
        let automatic = tint(&rt);
        rt.update(|s, _| s.settings.theme = Some([142, 52]));
        rt.frame(0.016);
        let custom = tint(&rt);
        assert_ne!(automatic, custom);
        rt.update(|s, _| s.selected = 0);
        rt.frame(0.016);
        assert_eq!(custom, tint(&rt));
        press(&mut rt, Key::Escape);
        assert!(rt.find("profile-panel").is_none());
        assert!(
            rt.elements()
                .iter()
                .any(|e| e.focused && e.key.as_deref() == Some("desktop-profile"))
        );
        press(&mut rt, Key::Enter);
        rt.update(|_, tx| tx.focus("profile-edit", true));
        rt.frame(0.016);
        press(&mut rt, Key::Enter);
        assert_eq!(rt.state.pages.current(), Some(Route::Listener));
    }
}

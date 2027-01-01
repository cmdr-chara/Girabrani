//! Breakpoints use the safe viewport in text-scaled points. A tablet keeps the
//! same navigation as a wide window without giving up space to two side panels.
use super::{Cx, El, Layout, State, Strings, el, profile, queue};
use rune::{Cursor, Key, Mods, Phase};

const MIN_WIDTH: f32 = 176.;
const STEP: f32 = 8.;

pub(crate) struct Insets {
    pub leading: f32,
    pub trailing: f32,
    pub queue_width: Option<f32>,
    pub can_toggle_queue: bool,
    resize: Option<Resize>,
}

#[derive(Clone, Copy)]
struct Resize {
    unit: f32,
    width: f32,
    limit: f32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Columns {
    Single,
    Rail,
    Expanded,
}

impl Columns {
    fn fit(width: f32, height: f32, scale: f32) -> Self {
        let unit = scale.max(1.);
        // The fixed links, footer and playlist header need room for at least one row.
        if width >= 1080. * unit && height >= 448. {
            Self::Expanded
        } else if width >= 1080. * unit || (width >= 840. * unit && height >= 500.) {
            // Keep the bottom dock in landscape on a phone.
            Self::Rail
        } else {
            Self::Single
        }
    }

    pub(crate) fn for_window(s: &State, cx: &Cx<State>) -> Self {
        if s.benchmark {
            return Self::Single;
        }
        let [top, right, bottom, left] = crate::safe_area(cx);
        Self::fit(
            cx.window_width() - left - right,
            cx.window_height() - top - bottom,
            s.settings.scale(cx.system_text_scale()),
        )
    }

    pub(super) fn sidebar(self, s: &State) -> Self {
        if self == Self::Expanded && profile::Sidebar::compact(s) {
            Self::Rail
        } else {
            self
        }
    }

    pub(crate) fn single_width(available: f32, scale: f32) -> f32 {
        available.min(760. * scale.max(1.))
    }

    pub(crate) fn insets(
        self,
        s: &State,
        available: f32,
        scale: f32,
        with_queue: bool,
        settings: bool,
    ) -> Insets {
        if self == Self::Single {
            let gutter = (available - Self::single_width(available, scale)) / 2.;
            return Insets {
                leading: gutter,
                trailing: gutter,
                queue_width: None,
                can_toggle_queue: false,
                resize: None,
            };
        }
        let unit = scale.max(1.);
        let width = (available * 0.225).clamp(264. * unit, 338. * unit);
        let expanded = self == Self::Expanded;
        let resize = (self.sidebar(s) == Self::Expanded).then(|| {
            // Reserve enough room for both Settings panes or the desktop player.
            // A smaller window must never overwrite the user's requested width.
            let minimum = if settings {
                760. * unit + 24.
            } else if with_queue && !s.settings.hide_queue {
                620. * unit + width
            } else {
                620. * unit + 24.
            };
            let limit = ((available - minimum) / unit)
                .floor()
                .clamp(MIN_WIDTH, 360.);
            let requested = s.sidebar.width_preview.unwrap_or(s.settings.sidebar_width);
            let width = if requested == 0 {
                (available * 0.15 / unit).clamp(196., 226.)
            } else {
                requested as f32
            };
            Resize {
                unit,
                width: width.clamp(MIN_WIDTH, limit),
                limit,
            }
        });
        let leading = resize.map_or(profile::RAIL, |r| r.width * unit);
        let can_toggle_queue =
            expanded && with_queue && (!settings || available - leading - width >= 760. * unit);
        let queue_width = (can_toggle_queue && !s.settings.hide_queue).then_some(width);
        Insets {
            leading,
            trailing: queue_width.unwrap_or(24.),
            queue_width,
            can_toggle_queue,
            resize,
        }
    }
}

impl Insets {
    pub(crate) fn handles(
        &self,
        root: El,
        s: &State,
        l: Layout,
        t: &Strings,
        [left, center, right]: [f32; 3],
    ) -> El {
        let root = root.children(self.resize.map(|r| {
            r.handle(l, t)
                .absolute(left + self.leading - 8., center - 40.)
        }));
        root.children(self.can_toggle_queue.then(|| {
            let offset = self.queue_width.map_or(0., |w| w - 12.);
            queue::handle(s, l, t).pin(None, Some(center - 28.), Some(right + offset), None)
        }))
    }
}

fn save_width(s: &mut State, width: usize) {
    if s.settings.sidebar_width != width {
        s.settings.sidebar_width = width;
        s.save_panels();
    }
}

impl Resize {
    fn clamp(self, width: f32) -> usize {
        width.round().clamp(MIN_WIDTH, self.limit) as usize
    }

    fn handle(self, l: Layout, t: &Strings) -> El {
        let width = self.width.round();
        el().key("desktop-sidebar-resize")
            .size(16., 80.)
            .radius(8.)
            .center()
            .cursor(Cursor::ResizeColumn)
            .hover_fill(l.accent.alpha(0.13))
            .press_fill(l.accent.alpha(0.24))
            .help(t.resize_sidebar)
            .role("slider")
            .focusable(true)
            .label_static(t.sidebar_width)
            .controls("desktop-sidebar")
            .range_value(width as f64, MIN_WIDTH as f64, self.limit as f64)
            .range_step(STEP as f64)
            .on_step(move |s: &mut State, n, _| save_width(s, self.clamp(width + STEP * n as f32)))
            .on_step_limit(move |s: &mut State, end, _| {
                save_width(s, if end { self.limit } else { MIN_WIDTH } as usize)
            })
            .on_set_value(move |s: &mut State, value, _| save_width(s, self.clamp(value as f32)))
            .on_key(|s: &mut State, event, _| {
                if event.mods != Mods::default() || event.key != Key::Enter {
                    return false;
                }
                save_width(s, 0);
                true
            })
            .on_double_press(|s: &mut State| save_width(s, 0))
            .claims_drag_axis(true)
            .touch_drag_axis(true)
            .on_drag(move |s: &mut State, drag, tx| {
                tx.instant();
                match drag.phase {
                    Phase::Down => drag.data = self.width,
                    Phase::Move => {
                        let width = self.clamp(drag.data + drag.dx / self.unit);
                        let preview = &mut s.sidebar.width_preview;
                        if *preview == Some(width) || (preview.is_none() && drag.dx.abs() <= 4.) {
                            tx.live_only();
                        } else {
                            *preview = Some(width);
                        }
                    }
                    Phase::Up => {
                        let moved = s.sidebar.width_preview.take().is_some();
                        let width = self.clamp(drag.data + drag.dx / self.unit);
                        if !drag.cancelled() && moved && width != drag.data.round() as usize {
                            save_width(s, width);
                        }
                    }
                }
            })
            .on_unmount(|s: &mut State, _| s.sidebar.width_preview = None)
            .child(
                el().size(3., 40.)
                    .radius(1.5)
                    .fill(l.primary.alpha(0.34))
                    .inert(),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::{
        Style, Tab,
        pages::Route,
        tests::{album_runtime, tap},
    };
    use girabrani_platform::Status;

    #[test]
    fn drag_previews_the_width_and_only_saves_on_release() {
        let mut rt = album_runtime(1360., 820., 1.);
        rt.set_safe_area([24., 20., 12., 40.]);
        rt.frame(0.016);
        let width = |rt: &rune::Runtime<State>| rt.presented("desktop-sidebar").unwrap().0[2];
        let auto = width(&rt);
        let (x, y) = rt.find("desktop-sidebar-resize").unwrap();
        assert!((x - auto - 40.).abs() < 1.);
        rt.pointer_down(x, y);
        rt.pointer_move(x + 33., y);
        rt.frame(0.016);
        assert!((width(&rt) - auto - 33.).abs() < 1.);
        assert_eq!(rt.state.settings.sidebar_width, 0);
        rt.cancel_pointer();
        rt.frame(0.016);
        assert_eq!(width(&rt), auto);

        rt.pointer_down(x, y);
        rt.pointer_move(x + 35., y);
        rt.frame(0.016);
        rt.pointer_move(x + 65., y);
        rt.frame(0.016);
        rt.pointer_up(x + 65., y);
        rt.frame(0.016);
        let chosen = (auto + 65.).round();
        assert_eq!(width(&rt), chosen);
        let mut restored = State::default();
        restored.restore(&rt.state.snapshot());
        assert_eq!(restored.settings.sidebar_width, chosen as usize);

        rt.set_viewport((1140., 820.), 1.);
        rt.frame(0.016);
        assert_eq!(width(&rt), 196.);
        assert_eq!(rt.state.settings.sidebar_width, chosen as usize);
        rt.set_viewport((960., 820.), 1.);
        rt.frame(0.016);
        assert!(rt.find("desktop-sidebar-resize").is_none());
        rt.set_viewport((1360., 820.), 1.);
        rt.frame(0.016);
        assert_eq!(width(&rt), chosen);
        tap(&mut rt, "toggle-playlists");
        assert!(rt.find("desktop-sidebar-resize").is_none());
        tap(&mut rt, "toggle-playlists");
        assert_eq!(width(&rt), chosen);
        tap(&mut rt, "desktop-sidebar-resize");
        tap(&mut rt, "desktop-sidebar-resize");
        assert_eq!(rt.state.settings.sidebar_width, 0);
        assert_eq!(width(&rt), auto);
    }

    #[test]
    fn the_queue_handle_keeps_the_active_tab_and_follows_the_safe_edge() {
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            let mut rt = album_runtime(1360., 820., 1.);
            rt.set_safe_area([24., 20., 12., 40.]);
            rt.update(move |s, _| s.style = style);
            rt.frame(0.016);
            tap(&mut rt, "desktop-show-lyrics");
            let divider = rt.presented("desktop-panel").unwrap().0[0];
            assert!((rt.find("desktop-queue-handle").unwrap().0 - divider).abs() < 1.);
            tap(&mut rt, "desktop-queue-handle");
            assert!(rt.state.settings.hide_queue);
            assert!(rt.find("desktop-panel").is_none());
            let mut restored = State::default();
            restored.restore(&rt.state.snapshot());
            assert!(restored.settings.hide_queue);
            let [x, _, w, _] = rt.presented("desktop-queue-handle").unwrap().0;
            assert_eq!(x + w, 1340.);
            tap(&mut rt, "desktop-queue-handle");
            assert!(rt.find("desktop-lyrics").is_some());
            rt.set_viewport((940., 820.), 1.);
            rt.frame(0.016);
            assert!(rt.find("desktop-queue-handle").is_none());
            assert!(rt.find("desktop-queue-toggle").is_none());
            assert!(!rt.state.settings.hide_queue);
        }
    }

    #[test]
    fn explicit_width_follows_text_scale_and_reserves_room_for_content() {
        let mut s = State::default();
        s.settings.sidebar_width = 330;
        for scale in [1., 1.5, 2.] {
            for width in [1080., 1110., 1280., 1420., 1900.] {
                for settings in [false, true] {
                    let w = width * scale;
                    let insets = Columns::Expanded.insets(&s, w, scale, true, settings);
                    let center = w - insets.leading - insets.trailing;
                    let min = if settings { 760. } else { 620. };
                    assert!(center >= min * scale);
                    if width >= 1420. {
                        assert_eq!(insets.leading, 330. * scale);
                        assert!(insets.queue_width.is_some());
                    }
                }
            }
        }
    }

    #[test]
    fn resizing_preserves_the_active_tab_queue_and_playhead() {
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            let mut rt = album_runtime(430., 840., 1.);
            rt.update(move |s, _| {
                s.style = style;
                s.tab = Tab::Home;
                s.set_queue(vec![2, 1, 4]);
                s.sync_playback(1, Status::Paused, 8500);
                s.recently_played = vec![1, 2, 3];
            });
            rt.frame(0.016);
            for (width, mode) in [
                (430., Columns::Single),
                (920., Columns::Rail),
                (1360., Columns::Expanded),
                (1024., Columns::Rail),
                (430., Columns::Single),
            ] {
                rt.set_viewport((width, 800.), 1.);
                rt.frame(0.016);
                assert_eq!(
                    rt.find("desktop-sidebar").is_some(),
                    mode != Columns::Single
                );
                assert_eq!(
                    rt.find("desktop-panel").is_some(),
                    mode == Columns::Expanded
                );
                assert_eq!(
                    rt.find("desktop-playlists").is_some(),
                    mode == Columns::Expanded
                );
                for key in ["tab-library", "tab-home", "tab-search", "play"] {
                    let [x, y, w, h] = rt.presented(key).expect(key).0;
                    assert!(
                        x >= 0. && x + w <= width + 0.5 && y >= 0. && y + h <= 800.5,
                        "{style:?} {width} {key}"
                    );
                }
                assert!(rt.state.tab == Tab::Home);
                assert_eq!(rt.state.queue, [2, 1, 4]);
                assert_eq!((rt.state.selected, rt.state.player.elapsed()), (1, 8500));
            }
        }
    }

    #[test]
    fn rail_leaves_playlists_accessible_and_respects_the_safe_area() {
        let mut rt = album_runtime(900., 800., 1.);
        rt.set_safe_area([24., 20., 12., 40.]);
        rt.frame(0.016);
        let [x, _, w, _] = rt.presented("desktop-sidebar").unwrap().0;
        assert_eq!((x, w), (40., profile::RAIL));
        tap(&mut rt, "desktop-lists");
        assert_eq!(rt.state.pages.current(), Some(Route::Lists));
        tap(&mut rt, "rail-settings");
        assert!(rt.state.settings.open && rt.state.pages.current().is_none());
        tap(&mut rt, "tab-search");
        assert!(rt.state.tab == Tab::Search && !rt.state.settings.open);
        rt.update(|s, _| s.search_query = rune::TextEdit::new("Echo"));
        rt.set_system_text_scale(1.5);
        rt.frame(0.016);
        assert!(rt.find("desktop-sidebar").is_none());
        assert_eq!(rt.state.search_query.text, "Echo");
        let [x, _, w, _] = rt.presented("viewport").unwrap().0;
        assert_eq!((x, w), (40., 840.));
    }

    #[test]
    fn text_scale_and_height_decide_how_many_columns_fit() {
        for scale in [1., 1.5, 2.] {
            assert_eq!(Columns::fit(839. * scale, 720., scale), Columns::Single);
            assert_eq!(Columns::fit(915. * scale, 412., scale), Columns::Single);
            assert_eq!(Columns::fit(1360. * scale, 412., scale), Columns::Rail);
            assert_eq!(Columns::fit(840. * scale, 720., scale), Columns::Rail);
            assert_eq!(Columns::fit(1079. * scale, 720., scale), Columns::Rail);
            assert_eq!(Columns::fit(1080. * scale, 720., scale), Columns::Expanded);
            for width in [390., 810., 840., 1024., 1080., 1280., 2000.] {
                let w = width * scale;
                let layout = Columns::fit(w, 720., scale);
                let insets = layout.insets(&State::default(), w, scale, true, true);
                let center = w - insets.leading - insets.trailing;
                assert!(center >= w.min(760. * scale));
                assert_eq!(insets.queue_width.is_some(), width >= 1280.);
            }
        }
    }
}

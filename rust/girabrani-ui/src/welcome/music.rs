//! Desktop source chooser. The deck is a silent preview with no audio session.
use super::{Deck, Frame, HEADER, NEEDLE_REST};
use crate::{Layout, State, pages, player, strings::Strings};
use rune::{Color, Cx, El, ScrollSpec, Tx, col, el, row};

const TURN: f64 = 3.6;
const LOWERING: f64 = 0.30;

#[derive(Default)]
enum Needle {
    #[default]
    Parked,
    Lowering(f64),
    Down(f64),
}

#[derive(Default)]
pub(crate) struct Preview {
    needle: Needle,
    drag: Option<f32>,
    disc_drag: Option<f32>,
    phase: f32,
}

impl Preview {
    fn engaged(&self) -> bool {
        !matches!(self.needle, Needle::Parked)
    }

    fn spinning(&self, reduced: bool) -> bool {
        matches!(self.needle, Needle::Down(_)) && self.disc_drag.is_none() && !reduced
    }

    fn phase_at(&self, now: f64, reduced: bool) -> f32 {
        if let Needle::Down(since) = self.needle
            && !reduced
        {
            let turns = (now - since).max(0.) / TURN;
            (self.phase + turns.fract() as f32 * std::f32::consts::TAU)
                .rem_euclid(std::f32::consts::TAU)
        } else {
            self.phase
        }
    }

    pub(crate) fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        let Needle::Lowering(contact) = self.needle else {
            return false;
        };
        if now < contact {
            tx.wake_at(contact);
            return false;
        }
        self.needle = Needle::Down(now);
        true
    }

    fn set(&mut self, engaged: bool, reduced: bool, tx: &mut Tx) {
        let position = self.drag.take().unwrap_or(0.);
        if !reduced {
            tx.animated();
        }
        if engaged == self.engaged() {
            return;
        }
        let now = tx.clock();
        self.needle = if engaged && reduced {
            Needle::Down(now)
        } else if engaged {
            // A dragged arm already part-way there has less distance to travel.
            let contact = now + LOWERING * f64::from(1. - position);
            tx.wake_at(contact);
            Needle::Lowering(contact)
        } else {
            // Stop on the current revolution instead of jumping to the logo's upright pose.
            self.phase = self.phase_at(now, reduced);
            Needle::Parked
        };
    }

    pub(super) fn album(
        &self,
        deck: &Deck,
        l: Layout,
        t: &Strings,
        id: usize,
        sleeve: El,
        reduced: bool,
    ) -> El {
        let record = player::preview_record(
            id,
            deck.side,
            self.disc_drag.unwrap_or(self.phase),
            self.spinning(reduced).then_some(TURN),
        );
        let travel = 0.31 - NEEDLE_REST;
        let angle = NEEDLE_REST + travel * self.position(reduced);
        deck.draw(
            l,
            Some(sleeve),
            record,
            angle,
            self.drag.is_some() || reduced,
            false,
        )
        .child(
            self.controls(l, t, deck.side, deck.arm() * travel, reduced)
                .absolute(deck.left, deck.side * 0.03),
        )
    }

    fn position(&self, reduced: bool) -> f32 {
        let resting = if self.engaged() { 1. } else { 0. };
        if reduced {
            resting
        } else {
            self.drag.unwrap_or(resting)
        }
    }

    fn deck(&self, l: Layout, t: &Strings, side: f32, reduced: bool) -> El {
        let parked = NEEDLE_REST * 0.5;
        let landed = 0.30;
        let length = side * 0.66;
        let travel = length * (landed - parked);
        let held = self.drag.is_some();
        let angle = parked + (landed - parked) * self.position(reduced);
        let (x, y) = (side * 1.052, side * 0.10);
        let mount = side * 0.205;
        let sticker = side * 0.346;
        let label = l
            .blank_label(sticker, None)
            .radius(sticker * 0.5)
            .mount_whole()
            .transition(rune::Transition::none())
            .rotate(self.disc_drag.unwrap_or(self.phase))
            .rotate_motion(rune::Spring::NONE);
        let label = if self.spinning(reduced) {
            el().size(sticker, sticker)
                .key("preview-spin")
                .mount_whole()
                .transition(rune::Transition::none())
                .looping(rune::LoopSpec::rotation(TURN))
                .child(label)
        } else {
            label
        };
        let platter = player::blank_record(side)
            .key("welcome-platter")
            .center()
            .child(label)
            .inert();
        let arm = l
            .tonearm(length, angle, held || reduced, false)
            .key("needle-arm")
            .absolute(x - length * 0.1, y - length * 0.17)
            .inert();
        self.controls(l, t, side, travel, reduced)
            .child(platter)
            .child(
                l.tonearm_base(mount)
                    .key("needle-pivot")
                    .absolute(x - mount * 0.5, y - mount * 0.5)
                    .inert(),
            )
            .child(arm)
    }

    fn controls(&self, l: Layout, t: &Strings, side: f32, travel: f32, reduced: bool) -> El {
        let start = if self.engaged() { 1. } else { 0. };
        el().key("turntable-preview")
            .size(side * 1.16, side)
            .role("button")
            .label(t.preview_record[usize::from(self.engaged())])
            .focusable(true)
            .press_on_return()
            .cursor(rune::Cursor::Pointer)
            .focus_ring(2., 6., l.accent)
            .focus_ring_radius(24.)
            .touch_drag_axis(true)
            .drag_threshold(6.)
            .on_press(move |s: &mut State, tx: &mut Tx| {
                s.turntable.set(!s.turntable.engaged(), reduced, tx);
            })
            .on_drag(move |s: &mut State, drag, tx| {
                let preview = &mut s.turntable;
                // Keep the grab on its original part even when the pointer
                // crosses the grooves under the tonearm.
                let arm_edge = if preview.engaged() { 0.79 } else { 0.98 };
                if drag.start_x < side * arm_edge {
                    let center = side * 0.5;
                    let angle = |x: f32, y: f32| (y - center).atan2(x - center);
                    if drag.phase == rune::Phase::Down {
                        drag.data = preview.phase_at(tx.clock(), reduced)
                            - angle(drag.start_x, drag.start_y);
                    }
                    let phase =
                        (drag.data + angle(drag.x, drag.y)).rem_euclid(std::f32::consts::TAU);
                    if drag.phase == rune::Phase::Up {
                        preview.disc_drag = None;
                        if !drag.cancelled() {
                            preview.phase = phase;
                            if let Needle::Down(since) = &mut preview.needle {
                                *since = tx.clock();
                            }
                        }
                    } else {
                        preview.disc_drag = Some(phase);
                    }
                    return;
                }
                let next = (start - drag.dx / travel).clamp(0., 1.);
                if drag.phase == rune::Phase::Up {
                    let commit = !drag.cancelled() && drag.dx.abs() > drag.dy.abs();
                    preview.set(
                        if commit {
                            next >= 0.5
                        } else {
                            preview.engaged()
                        },
                        reduced,
                        tx,
                    );
                } else {
                    preview.drag = Some(next);
                }
            })
    }
}

pub(crate) fn screen(s: &State, cx: &Cx<State>, l: Layout, t: &Strings, bar: Option<El>) -> El {
    let f = Frame::new(cx, l);
    let [top, right, bottom, left] = crate::safe_area(cx);
    let height = (f.height - HEADER).max(0.);
    let span = (f.width * 0.755)
        .max(780. * l.scale.max(1.))
        .min(f.width - 48.)
        .min(1460.);
    let column = if f.wide {
        span * 0.38
    } else {
        f.column() - 2. * Frame::MARGIN
    };
    let side = if f.wide {
        (span * 0.408).min(height * 0.76)
    } else {
        (column * 0.84).min((height * 0.43).max(142.))
    };
    let unit = (column / 492.).clamp(0.73, 1.1) * l.scale;
    let size = (56. * unit).min(column * 0.118 * l.scale.max(1.));
    let caption = Layout { scale: unit, ..l };
    let actions = pages::music::actions(s, l, t, column, true);
    let title_font = l.home_font(
        rune::TextStyle::new(size, 760.)
            .tracking(-size * 0.024)
            .lh(size * 1.04),
    );
    let words = col()
        .w(column)
        .gap(9. * unit)
        .child(
            rune::text(t.music_source)
                .font(title_font)
                .color(l.primary)
                .w_full()
                .wrap_anywhere(),
        )
        .child(caption.home_label(t.music_source_hint, 24., 460., l.secondary))
        .child(el().h(20. * unit))
        .child(actions);
    let deck = s.turntable.deck(l, t, side, cx.is_reduced_motion());
    let body = if f.wide {
        row()
            .w(span)
            .min_h(height)
            .self_center()
            .center_y()
            .pt(18.)
            .pb(52.)
            .gap(span * 0.05)
            .child(words)
            .child(deck)
    } else {
        col()
            .w_full()
            .min_h(height)
            .center()
            .pt(if bar.is_some() { 36. } else { 12. })
            .pb(32.)
            .gap(38.)
            .child(deck)
            .child(words)
    };
    let (base, glow) = if l.style == crate::Style::Liquid && l.theme.is_none() {
        if l.dark {
            (0x010414, 0x103674)
        } else {
            (0xf9faff, 0xc3d8fb)
        }
    } else {
        let tokens = l.tokens();
        (
            tokens.background,
            girabrani_themes::mix(tokens.background, tokens.accent, 0.2),
        )
    };
    let center = if f.wide { [0.60, 0.45] } else { [0.50, 0.24] };
    let base = Color::srgb(base);
    let glow = Color::srgb(glow);
    let radius = side * 1.12;
    col()
        .key("welcome")
        .w_full()
        .h_full()
        .pt(if bar.is_some() { 0. } else { top + HEADER })
        .pl(left)
        .pr(right)
        .pb(bottom)
        .radial_gradient(
            center,
            [radius, radius * 1.05],
            [
                (0., glow),
                (0.32, glow.mix(base, 0.2)),
                (0.60, glow.mix(base, 0.72)),
                (0.85, glow.mix(base, 0.92)),
                (1., base),
            ],
        )
        .children(bar)
        .child(
            col()
                .key("welcome-scroll")
                .w_full()
                .grow(1.)
                .min_h(0.)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(body),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Catalog,
        tests::{album_runtime, tap},
    };
    use rune::{Key, KeyEvent, Runtime, TouchPhase};

    fn empty(width: f32, height: f32, reduced: bool) -> Runtime<State> {
        let mut rt = album_runtime(width, height, 1.);
        #[cfg(not(target_os = "linux"))]
        rt.headless_chrome(rune::Chrome::DEFAULT, Some(crate::desktop::TITLEBAR), false);
        rt.set_system_reduced_motion(reduced);
        rt.update(|s, _| {
            s.catalog = Catalog::default();
            s.query = Default::default();
            s.selected = 0;
            s.library_ready = true;
        });
        rt.frame(0.016);
        rt
    }

    fn focus(rt: &Runtime<State>) -> Option<String> {
        rt.elements()
            .into_iter()
            .find(|e| e.focused)
            .and_then(|e| e.key)
    }

    fn key(rt: &mut Runtime<State>, key: Key) {
        rt.key(KeyEvent {
            key,
            mods: Default::default(),
        });
        rt.frame(0.016);
        assert!(rt.panic_report().is_none());
    }

    #[test]
    fn skip_by_touch_opens_home_and_remembers_the_choice_without_music() {
        for (w, h) in [(1280., 820.), (390., 844.)] {
            let mut rt = empty(w, h, true);
            rt.update(|s, _| s.welcome = Some(crate::welcome::Step::Music));
            rt.frame(0.016);
            tap(&mut rt, "turntable-preview");
            let (x, y) = rt.find("welcome-skip").unwrap();
            rt.touch(1, TouchPhase::Started, x, y, 0.);
            rt.touch(1, TouchPhase::Ended, x, y, 0.1);
            rt.frame(0.016);
            assert!(rt.panic_report().is_none());
            assert!(rt.state.welcome.is_none() && rt.state.music_deferred);
            assert!(!rt.state.turntable.engaged());
            assert!(rt.state.tab == crate::Tab::Home);
            assert!(rt.state.catalog.tracks().is_empty() && rt.state.queue.is_empty());
            assert!(!rt.state.player.has_session);
            assert!(rt.find("empty-add-music").is_some());
            assert!(rt.find("mini-drag").is_none() && rt.find("desktop-queue").is_none());
            let mut saved = rt.state.snapshot();
            // Fixture builds put the demo album into library-v1 even on an empty
            // catalog. Restore just the preferences into another empty library.
            saved.remove("library-v1");
            let mut next = empty(w, h, true);
            next.update(move |s, _| s.restore(&saved));
            next.frame(0.016);
            assert!(next.state.tab == crate::Tab::Home);
            assert!(next.state.music_deferred && next.state.catalog.tracks().is_empty());
            assert!(next.find("welcome-skip").is_none());
            tap(&mut next, "empty-add-music");
            assert!(next.find("welcome-skip").is_none());
            tap(&mut next, "pick-folder");
            next.resolve_file_dialog(None).unwrap();
            next.frame(0.016);
            tap(&mut next, "page-back");
            assert!(next.find("empty-add-music").is_some());
        }
    }

    #[test]
    #[cfg(feature = "capture")]
    fn music_cannot_be_skipped_while_files_are_being_copied() {
        let mut rt = empty(390., 844., true);
        rt.update(|s, _| {
            s.welcome = Some(crate::welcome::Step::Music);
            s.prepare_page(pages::Route::ImportMusic);
            pages::imports::preview(&mut s.pages.import);
        });
        rt.frame(0.016);
        assert!(rt.panic_report().is_none());
        assert!(rt.find("welcome-back").is_some());
        assert!(rt.find("welcome-skip").is_none());
    }

    #[test]
    fn keyboard_can_skip_the_standalone_chooser_even_after_cancelling_a_dialog() {
        for cancelled in [false, true] {
            let mut rt = empty(1280., 820., true);
            if cancelled {
                tap(&mut rt, "pick-folder");
                rt.resolve_file_dialog(None).unwrap();
                rt.frame(0.016);
            }
            for _ in 0..7 {
                key(&mut rt, Key::Tab);
                if focus(&rt).as_deref() == Some("welcome-skip") {
                    break;
                }
            }
            assert_eq!(focus(&rt).as_deref(), Some("welcome-skip"));
            key(&mut rt, Key::Enter);
            assert!(rt.state.pages.current().is_none());
            assert_eq!(focus(&rt).as_deref(), Some("empty-add-music"));
            key(&mut rt, Key::Enter);
            assert_eq!(rt.state.pages.current(), Some(pages::Route::OpenMusic));
        }
    }

    #[test]
    fn library_and_settings_are_available_without_a_selected_track() {
        for (w, h) in [(1280., 820.), (390., 844.)] {
            let mut rt = empty(w, h, true);
            rt.update(|s, _| {
                // Production has no per-track slots until the first import.
                s.pages.covers.items.clear();
                s.pages.artwork.saved.items.clear();
            });
            tap(&mut rt, "welcome-skip");
            tap(&mut rt, "tab-library");
            assert!(rt.find("library-categories").is_some());
            assert!(rt.find("open-music").is_some());
            assert!(rt.find("review-filters").is_none());
            tap(&mut rt, "tab-search");
            assert!(rt.find("search").is_some());
            tap(&mut rt, "tab-home");
            crate::tests::open_settings(&mut rt);
            assert!(rt.find("preferences").is_some());
            for route in [
                pages::Route::Theme,
                pages::Route::Visual,
                pages::Route::Queue,
                pages::Route::Lists,
                pages::Route::Library,
            ] {
                rt.update(move |s, tx| s.show(route, tx));
                rt.frame(0.016);
                assert!(rt.panic_report().is_none(), "{route:?}");
                assert!(rt.find("theme-from-song").is_none());
                rt.update(State::leave);
                rt.frame(0.016);
            }
        }
    }

    #[test]
    fn keyboard_keeps_focus_and_waits_for_contact_before_spinning() {
        let mut rt = empty(1280., 820., false);
        let anchors = |rt: &Runtime<State>| {
            [
                "welcome-platter",
                "needle-pivot",
                "pick-folder",
                "pick-music",
                "pick-playlist",
            ]
            .map(|k| rt.find(k).unwrap_or_else(|| panic!("missing {k}")))
        };
        let before = anchors(&rt);
        for expected in [
            "pick-folder",
            "pick-music",
            "pick-playlist",
            "turntable-preview",
        ] {
            key(&mut rt, Key::Tab);
            assert_eq!(focus(&rt).as_deref(), Some(expected));
        }
        key(&mut rt, Key::Enter);
        assert!(rt.state.turntable.engaged());
        assert!(rt.find("preview-spin").is_none());
        rt.update(|s, tx| {
            let Needle::Lowering(at) = s.turntable.needle else {
                panic!("arm did not start")
            };
            assert!(!s.turntable.poll(at - 0.05, tx));
            assert!(s.turntable.poll(at, tx));
        });
        rt.frame(0.016);
        assert!(rt.find("preview-spin").is_some());
        assert_eq!(before, anchors(&rt));
        assert_eq!(focus(&rt).as_deref(), Some("turntable-preview"));
        rt.set_system_reduced_motion(true);
        rt.frame(0.016);
        assert!(rt.find("preview-spin").is_none());
        assert!(rt.state.turntable.engaged());
        assert_eq!(before, anchors(&rt));
        rt.set_system_reduced_motion(false);
        rt.frame(0.016);
        assert!(rt.find("preview-spin").is_some());
        key(&mut rt, Key::Text(" ".into()));
        assert!(!rt.state.turntable.engaged());
        assert!(rt.find("preview-spin").is_none());
        assert!(!rt.state.player.has_session);
    }

    #[test]
    fn keyboard_opens_each_source_and_can_go_back_after_cancel() {
        for (i, source) in ["pick-folder", "pick-music", "pick-playlist"]
            .into_iter()
            .enumerate()
        {
            let mut rt = empty(1280., 820., true);
            for _ in 0..=i {
                key(&mut rt, Key::Tab);
            }
            assert_eq!(focus(&rt).as_deref(), Some(source));
            key(&mut rt, Key::Enter);
            assert_eq!(rt.file_dialog_multiple(), source == "pick-music");
            rt.resolve_file_dialog(None).unwrap();
            rt.frame(0.016);
            assert!(rt.find(source).is_some());
            assert_eq!(focus(&rt).as_deref(), Some(source));
            tap(&mut rt, "page-back");
            assert!(rt.state.pages.current().is_none());
            assert!(rt.find("turntable-preview").is_some());
        }
    }

    #[test]
    fn touch_drag_commits_past_halfway_and_cancel_restores_the_previous_position() {
        for reduced in [false, true] {
            let mut rt = empty(430., 840., reduced);
            let (x, y) = rt.find("needle-arm").unwrap();
            for (i, (dx, phase, expected)) in [
                (-18., TouchPhase::Ended, false),
                (-66., TouchPhase::Cancelled, false),
                (-66., TouchPhase::Ended, true),
                (66., TouchPhase::Cancelled, true),
                (66., TouchPhase::Ended, false),
            ]
            .into_iter()
            .enumerate()
            {
                let t = i as f64;
                let x = if rt.state.turntable.engaged() {
                    x - 66.
                } else {
                    x
                };
                rt.touch(1, TouchPhase::Started, x, y, t);
                rt.touch(1, TouchPhase::Moved, x + dx, y, t + 0.1);
                rt.frame(0.016);
                assert!(rt.state.turntable.drag.is_some());
                rt.touch(1, phase, x + dx, y, t + 0.2);
                rt.frame(0.016);
                assert!(rt.state.turntable.drag.is_none());
                assert_eq!(rt.state.turntable.engaged(), expected);
                assert_eq!(
                    matches!(rt.state.turntable.needle, Needle::Lowering(_)),
                    expected && !reduced
                );
                assert!(rt.find("preview-spin").is_none());
            }
        }
    }

    #[test]
    fn replay_lets_you_turn_the_album_and_drop_the_arm_without_seeking() {
        let mut rt = album_runtime(1440., 900., 1.);
        rt.set_system_reduced_motion(false);
        rt.update(|s, tx| {
            tx.instant();
            s.sync_playback(1, girabrani_platform::Status::Paused, 8_500);
            s.prepare_page(pages::Route::About);
            s.welcome = Some(super::super::Step::Music);
        });
        rt.frame(0.016);
        rt.frame(0.5);
        let (cx, cy) = rt.find("welcome-platter").unwrap();
        let (ax, ay) = rt.find("needle-arm").unwrap();
        let radius = (ax - cx) * 0.6;
        // A quarter turn under the finger leaves the parked arm where it was.
        rt.pointer_down(cx, cy - radius);
        rt.pointer_move(cx + radius, cy);
        rt.frame(0.016);
        assert!(rt.state.turntable.disc_drag.is_some());
        rt.pointer_up(cx + radius, cy);
        rt.frame(0.016);
        assert!((rt.state.turntable.phase - std::f32::consts::FRAC_PI_2).abs() < 0.02);
        assert!(!rt.state.turntable.engaged());
        let to = ax - radius * 0.65;
        rt.touch(1, TouchPhase::Started, ax, ay, 0.);
        rt.touch(1, TouchPhase::Moved, to, ay, 0.1);
        rt.frame(0.016);
        assert!(rt.state.turntable.drag.is_some());
        rt.touch(1, TouchPhase::Ended, to, ay, 0.2);
        rt.frame(0.016);
        rt.update(|s, tx| {
            let Needle::Lowering(when) = s.turntable.needle else {
                panic!("arm did not lower")
            };
            assert!(s.turntable.poll(when, tx));
        });
        rt.frame(0.016);
        assert!(rt.find("preview-spin").is_some());
        tap(&mut rt, "welcome-platter");
        assert!(!rt.state.turntable.engaged());
        rt.set_system_reduced_motion(true);
        rt.frame(0.016);
        tap(&mut rt, "needle-arm");
        assert!(rt.state.turntable.engaged());
        assert!(rt.find("preview-spin").is_none());
        tap(&mut rt, "welcome-continue");
        assert!(!rt.state.turntable.engaged());
        assert_eq!((rt.state.selected, rt.state.player.elapsed()), (1, 8500));
    }

    #[test]
    fn narrow_chooser_scrolls_vertically_without_starting_the_preview() {
        let mut rt = empty(320., 440., true);
        let (x, y) = rt.find("turntable-preview").unwrap();
        let before = rt.find("pick-playlist").unwrap().1;
        rt.touch(1, TouchPhase::Started, x, y, 0.);
        rt.touch(1, TouchPhase::Moved, x - 5., y - 100., 0.1);
        rt.touch(1, TouchPhase::Ended, x - 5., y - 120., 0.15);
        rt.frame(0.016);
        assert!(rt.find("pick-playlist").unwrap().1 < before);
        assert!(!rt.state.turntable.engaged());
        assert!(rt.state.turntable.drag.is_none());
    }

    #[test]
    fn window_keeps_the_titlebar_clear_when_resized() {
        let mut rt = empty(1280., 820., true);
        for size in [(1280., 820.), (430., 840.), (1722., 913.)] {
            rt.set_viewport(size, 1.);
            rt.frame(0.016);
            #[cfg(target_os = "linux")]
            crate::desktop::simulate_titlebar(&mut rt);
            rt.frame(0.016);
            let bar = if size.0 < 500. {
                crate::desktop::COMPACT_BAR
            } else {
                40.
            };
            let (_, bar_y) = rt.find("window-titlebar").unwrap();
            assert_eq!(bar_y, bar / 2.);
            for name in [
                "turntable-preview",
                "pick-folder",
                "pick-playlist",
                "pick-music",
            ] {
                let [x, y, w, h] = rt
                    .elements()
                    .into_iter()
                    .find(|e| e.key.as_deref() == Some(name))
                    .unwrap()
                    .rect;
                assert!(
                    x >= 0. && y >= bar && x + w <= size.0 && y + h <= size.1,
                    "{name} in {size:?}"
                );
            }
        }
    }

    #[test]
    fn reduced_motion_and_quick_reversal_leave_no_scheduled_spin() {
        let mut rt = empty(1120., 680., false);
        let (x, y) = rt.find("turntable-preview").unwrap();
        rt.touch(1, TouchPhase::Started, x, y, 0.);
        rt.touch(1, TouchPhase::Ended, x, y, 0.08);
        rt.frame(0.016);
        assert!(matches!(rt.state.turntable.needle, Needle::Lowering(_)));
        tap(&mut rt, "turntable-preview");
        assert!(!matches!(rt.state.turntable.needle, Needle::Lowering(_)));
        rt.set_system_reduced_motion(true);
        rt.frame(0.016);
        tap(&mut rt, "turntable-preview");
        assert!(rt.state.turntable.engaged());
        assert!(!matches!(rt.state.turntable.needle, Needle::Lowering(_)));
        assert!(rt.find("preview-spin").is_none());
        tap(&mut rt, "pick-folder");
        rt.resolve_file_dialog(None).unwrap();
        rt.frame(0.016);
        assert!(!rt.state.turntable.engaged());
        assert!(rt.find("turntable-preview").is_some());
        assert!(rt.state.catalog.tracks().is_empty());
    }
}

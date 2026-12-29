//! Keep the album header on the line between its displayed and original centres.
use super::{Pages, State};
use rune::{BackGestureEvent, BackSwipeEdge, El, Live, Spring, Tx};

const DURATION: f32 = 0.28;

pub(super) struct Origin {
    bounds: [f32; 4],
    opening_until: Option<f64>,
}

impl Origin {
    fn pose(&self, [bx, by, w, h]: [f32; 4]) -> ([f32; 2], f32) {
        let [x, y, side, _] = self.bounds;
        let scale = (side / w.max(1.)).min(1.);
        (
            [x - bx * scale, y + side * 0.5 - (by + h * 0.5) * scale],
            scale,
        )
    }

    pub(super) fn transition(&self, page: El, banner: [f32; 4], interactive: bool) -> El {
        let ([x, y], scale) = self.pose(banner);
        let mut effect = rune::Transition::offset(x, y).combined(rune::Transition::scale_anchor(
            scale,
            rune::Vec2::new(0., 0.),
        ));
        effect.insertion.opacity = 0.84;
        let enter = rune::Curve::tween(DURATION, crate::look::SETTLE);
        // A gesture already moved the album. Don't apply the exit transform twice.
        if interactive {
            effect.removal = rune::Transition::opacity().removal;
            page.transition(effect)
                .transition_motion(enter, rune::Curve::tween(0.12, rune::Easing::EASE_OUT))
        } else {
            page.transition(effect).transition_motion(enter, enter)
        }
    }
}

pub(super) struct Gesture {
    target: Option<([f32; 2], f32)>,
    offset: Live<[f32; 2]>,
    scale: Live<f32>,
    opacity: Live<f32>,
    returning_until: Option<f64>,
}

impl Gesture {
    pub(super) fn bind(&self, page: El) -> El {
        let motion = Spring::new(0.26, 0.);
        page.origin(0., 0.)
            .live_opacity(self.opacity.smooth(motion))
            .live_scale(self.scale.smooth(motion))
            .live_offset(self.offset.smooth(motion))
    }
}

impl Pages {
    pub(crate) fn start_album(&mut self, bounds: Option<[f32; 4]>, tx: &mut Tx) {
        if let Some(bounds) = bounds.filter(|rect| rect[2] > 0.) {
            let end = tx.clock() + f64::from(DURATION);
            self.album_origin = Some(Origin {
                bounds,
                opening_until: Some(end),
            });
            tx.wake_at(end);
        }
    }

    pub(crate) fn revealing_album(&self) -> bool {
        self.album_back.is_some()
            || self
                .album_origin
                .as_ref()
                .is_some_and(|o| o.opening_until.is_some())
    }

    pub(crate) fn finish_album_back(&mut self, now: f64) -> bool {
        let mut changed = false;
        if let Some(origin) = &mut self.album_origin
            && origin.opening_until.is_some_and(|end| now >= end)
        {
            origin.opening_until = None;
            changed = true;
        }
        if self
            .album_back
            .as_ref()
            .and_then(|g| g.returning_until)
            .is_some_and(|end| now >= end)
        {
            self.album_back = None;
            return true;
        }
        changed
    }
}

pub(super) fn handle(s: &mut State, event: BackGestureEvent, width: f32, tx: &mut Tx) {
    use BackGestureEvent::*;
    if matches!(event, Started { .. }) {
        tx.read_layout("banner-art", |s: &mut State, banner, _| {
            // A scrolled-away header has no visible starting point.
            let target = s
                .pages
                .album_origin
                .as_ref()
                .zip(banner)
                .filter(|(_, rect)| rect[1] + rect[3] > 0.)
                .map(|(origin, rect)| origin.pose(rect));
            s.pages.album_back = Some(Gesture {
                target,
                offset: Live::new([0.; 2]),
                scale: Live::new(1.),
                opacity: Live::new(1.),
                returning_until: None,
            });
        });
        return;
    }
    let Some(gesture) = &mut s.pages.album_back else {
        return;
    };
    match event {
        Progressed { progress, edge, .. } => {
            let direction = if edge == BackSwipeEdge::Left { 1. } else { -1. };
            let ([x, y], scale) = gesture
                .target
                .unwrap_or(([direction * width * 0.72, 0.], 1.));
            gesture.offset.snap([x * progress, y * progress]);
            gesture.scale.snap(1. + (scale - 1.) * progress);
            gesture.opacity.snap(((1. - progress) / 0.28).min(1.));
        }
        Cancelled => {
            gesture.offset.set([0.; 2]);
            gesture.scale.set(1.);
            gesture.opacity.set(1.);
            let end = tx.clock() + 0.4;
            gesture.returning_until = Some(end);
            tx.wake_at(end);
        }
        _ => return,
    }
    tx.live_only();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pages::Route;
    use BackGestureEvent::*;

    #[test]
    fn returning_from_an_album_restores_the_folded_dock() {
        let mut rt = crate::tests::album_runtime(390., 840., 1.);
        rt.update(|s, tx| {
            let mut pos = rune::ScrollPos::default();
            pos.source = rune::ScrollSource::Direct;
            pos.max[1] = 400.;
            pos.offset[1] = 120.;
            crate::navigation::DockScroll::track(s, pos, tx);
            s.dock_scroll.poll(tx, true);
            assert!(s.dock_scroll.small);
            s.show(Route::Release(1), tx);
        });
        rt.frame(0.016);
        assert!(!rt.state.dock_scroll.small);
        rt.update(|s, tx| s.leave(tx));
        rt.frame(0.016);
        rt.update(|s, tx| {
            s.dock_scroll.poll(tx, true);
            assert!(s.dock_scroll.small);
        });
    }

    #[test]
    fn the_mini_player_is_interactive_over_an_album() {
        let mut rt = crate::tests::album_runtime(390., 840., 1.);
        rt.set_system_reduced_motion(false);
        rt.update(|s, tx| s.show(Route::Release(1), tx));
        for _ in 0..20 {
            rt.frame(0.016);
        }
        crate::tests::tap(&mut rt, "expand");
        assert!(rt.state.player.open);
    }

    #[test]
    fn reversing_album_back_keeps_the_route_and_commit_restores_the_tab() {
        let mut rt = crate::tests::album_runtime(390., 840., 1.);
        rt.set_system_reduced_motion(false);
        let tab = rt.state.tab;
        rt.update(|s, tx| {
            s.show(Route::Release(1), tx);
            s.pages.start_album(Some([24., 320., 96., 96.]), tx);
        });
        rt.frame(0.016);
        let start = rt.presented("banner-art").unwrap().0;
        for _ in 0..22 {
            rt.frame(0.016);
        }
        let end = rt.presented("banner-art").unwrap().0;
        assert!(
            start[2] < end[2] && start[1] > end[1],
            "{start:?} -> {end:?}"
        );
        rt.update(|s, tx| assert!(s.pages.finish_album_back(tx.clock())));
        rt.frame(0.016);
        for edge in [BackSwipeEdge::Left, BackSwipeEdge::Right] {
            let touch_y = 380.;
            assert!(rt.back_gesture(Started { edge, touch_y }));
            rt.frame(0.016);
            let commits = rt.stats.commits;
            for progress in [0.6, 0.2] {
                assert!(rt.back_gesture(Progressed {
                    edge,
                    progress,
                    touch_y
                }));
                rt.frame(0.016);
                let gesture = rt.state.pages.album_back.as_ref().unwrap();
                let ([_, y], scale) = gesture.target.unwrap();
                assert!(scale < 1.);
                assert_eq!(gesture.offset.get()[1], y * progress);
                assert_eq!(rt.stats.commits, commits);
            }
            assert!(rt.back_gesture(Cancelled));
            rt.update(|s, tx| {
                let gesture = s.pages.album_back.as_ref().unwrap();
                assert_eq!(gesture.scale.get(), 1.);
                assert_eq!(gesture.offset.get(), [0.; 2]);
                assert!(!s.pages.finish_album_back(tx.clock()));
                assert!(s.pages.finish_album_back(tx.clock() + 0.41));
            });
            rt.frame(0.016);
            assert_eq!(rt.state.pages.current(), Some(Route::Release(1)));
            assert!(!rt.state.pages.revealing_album());
        }
        assert!(rt.back_gesture(Committed));
        rt.frame(0.016);
        assert!(rt.state.pages.current().is_none());
        assert!(rt.state.tab == tab);
    }
}

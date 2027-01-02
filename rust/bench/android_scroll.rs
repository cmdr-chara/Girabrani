// Compiled against the exact policy staged by android_rune.py, on the build host.
use perf_hint::{PerfHintAction, PerfHintTracker};
use std::time;

fn main() {
    for (hz, period, moving) in [
        (60., 16_666_667, 16_666_667),
        (90., 11_111_111, 11_111_111),
        (120., 8_333_333, 4_166_667),
        (144., 6_944_444, 4_166_667),
    ] {
        let mut hints = PerfHintTracker::new();
        let now = time::Instant::now();
        hints.set_target_hz(hz);
        hints.on_frame_start(now, 1, None);
        for (interactive, expected) in [(true, moving), (false, period)] {
            let change = hints.set_interactive(interactive);
            if period == moving {
                assert!(change.is_empty());
            } else {
                assert_eq!(
                    change,
                    machine::Effects::one(PerfHintAction::UpdateTarget(expected))
                );
            }
            assert!(hints.set_interactive(interactive).is_empty());
        }
        hints.set_interactive(true);
        hints.on_suspend();
        let resume = hints.on_frame_start(now, 1, None);
        assert!(resume.into_iter().any(|action| matches!(action,
            PerfHintAction::OpenSession { target_nanos, .. } if target_nanos == period
        )));
    }
}

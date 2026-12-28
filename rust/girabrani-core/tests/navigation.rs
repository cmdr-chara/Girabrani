use girabrani_core::{Repeat, Slot, Step, navigate_queue};

#[test]
fn automatic_repeat_and_manual_wrap_use_distinct_rules() {
    let slot = |index| Slot {
        available: index != 1,
        temporary: index == 0,
    };
    let choose = |index, mode, step| navigate_queue(4, index, mode, step, slot);
    assert_eq!(choose(None, Repeat::Off, Step::Next), Some(0));
    assert_eq!(choose(Some(0), Repeat::One, Step::Ended), Some(0));
    assert_eq!(choose(Some(1), Repeat::One, Step::Ended), Some(2));
    assert_eq!(choose(Some(2), Repeat::All, Step::Previous), Some(0));
    assert_eq!(choose(Some(3), Repeat::One, Step::Next), Some(2));
    assert_eq!(choose(Some(0), Repeat::All, Step::Previous), Some(3));
    assert_eq!(choose(Some(3), Repeat::Off, Step::Next), None);
}

#[test]
fn every_short_queue_selects_the_nearest_playable_position() {
    // Two bits per slot for availability and temporary membership. Compare
    // the lazy scans against binary searches on sorted lists of positions.
    for len in 0..=6 {
        for mask in 0..1usize << (2 * len) {
            let slots: Vec<_> = (0..len)
                .map(|i| Slot {
                    available: mask & (1 << (2 * i)) != 0,
                    temporary: mask & (2 << (2 * i)) != 0,
                })
                .collect();
            let ready: Vec<_> = (0..len).filter(|&i| slots[i].available).collect();
            let fixed: Vec<_> = ready
                .iter()
                .copied()
                .filter(|&i| !slots[i].temporary)
                .collect();
            for current in (0..=len).map(Some).chain([None, Some(usize::MAX)]) {
                let at = current.unwrap_or(0);
                let before = ready.partition_point(|&i| i < at);
                let after = ready.partition_point(|&i| i <= at);
                for repeat in [Repeat::Off, Repeat::All, Repeat::One] {
                    for step in [Step::Next, Step::Previous, Step::Ended] {
                        let expected = match step {
                            Step::Previous => ready[..before].last(),
                            _ if current.is_none() || at >= len => ready.first(),
                            Step::Ended if repeat == Repeat::One && slots[at].available => {
                                ready.get(before)
                            }
                            _ => ready.get(after),
                        }
                        .or_else(|| match repeat {
                            Repeat::Off => None,
                            _ if step == Step::Previous => fixed.last(),
                            _ => fixed.first(),
                        });
                        let actual = navigate_queue(len, current, repeat, step, |i| slots[i]);
                        assert_eq!(
                            actual,
                            expected.copied(),
                            "{len} {mask:b} {current:?} {step:?} repeat={}",
                            repeat as u8
                        );
                    }
                }
            }
        }
    }
}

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

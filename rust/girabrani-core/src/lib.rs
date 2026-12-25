//! Navigation operates on queue positions, including duplicate tracks.
#![forbid(unsafe_code)]

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    Previous,
    Next,
    Ended,
}

/// A Previous press restarts the song after three seconds. Swipes always
/// navigate the queue, even when the current song has played longer.
pub const RESTART_THRESHOLD_MS: u32 = 3_000;

#[derive(Clone, Copy)]
pub struct Slot {
    pub available: bool,
    pub temporary: bool,
}

/// Read only the slots needed for this step. The queue owner consumes temporary
/// entries after advancing. They may play once but never participate in wraparound.
pub fn navigate_queue(
    len: usize,
    current: Option<usize>,
    repeat: Repeat,
    step: Step,
    slot: impl Fn(usize) -> Slot,
) -> Option<usize> {
    let available = |&i: &usize| slot(i).available;
    let permanent = |&i: &usize| {
        let item = slot(i);
        item.available && !item.temporary
    };
    if step == Step::Previous {
        let end = current.unwrap_or(0).min(len);
        return (0..end).rfind(available).or_else(|| {
            if repeat == Repeat::Off {
                None
            } else {
                (0..len).rfind(permanent)
            }
        });
    }
    let Some(index) = current.filter(|&i| i < len) else {
        return (0..len).find(available);
    };
    if step == Step::Ended && repeat == Repeat::One && slot(index).available {
        return Some(index);
    }
    (index + 1..len).find(available).or_else(|| {
        if repeat == Repeat::Off {
            None
        } else {
            (0..len).find(permanent)
        }
    })
}

//! What was heard on each day: the plays and the time behind the listening profile.
use std::time::{Instant, SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Day {
    /// Days since 1970 on the listener's own calendar.
    pub date: i32,
    pub plays: u32,
    pub millis: u32,
}

#[derive(Default)]
pub(crate) struct Listening {
    /// Oldest first, only days with something heard.
    days: Vec<Day>,
    /// Daily track counts; earlier versions only recorded the daily total.
    by_song: std::collections::BTreeMap<(i32, usize), u32>,
    since: Option<Instant>,
}

const DAY: u32 = 86_400_000;

/// Milliseconds since 1970 as the listener's clock shows them.
fn clock() -> i64 {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_millis() as i64);
    now + i64::from(rune::LocalTime::at(now).offset) * 1000
}

pub(crate) fn today() -> i32 {
    clock().div_euclid(i64::from(DAY)) as i32
}

fn since_midnight() -> u32 {
    clock().rem_euclid(i64::from(DAY)) as u32
}

impl Listening {
    pub fn days(&self) -> &[Day] {
        &self.days
    }

    pub fn on(&self, date: i32) -> Option<Day> {
        let at = self.days.binary_search_by_key(&date, |day| day.date).ok()?;
        Some(self.days[at])
    }

    pub fn songs_on(&self, date: i32) -> impl Iterator<Item = (usize, u32)> + '_ {
        self.by_song
            .range((date, 0)..=(date, usize::MAX))
            .map(|(&(_, i), &plays)| (i, plays))
    }

    fn day(&mut self, date: i32) -> &mut Day {
        let at = match self.days.binary_search_by_key(&date, |day| day.date) {
            Ok(at) => at,
            Err(at) => {
                self.days.insert(
                    at,
                    Day {
                        date,
                        ..Day::default()
                    },
                );
                at
            }
        };
        &mut self.days[at]
    }

    pub fn played(&mut self, index: usize) {
        let date = today();
        let day = self.day(date);
        day.plays = day.plays.saturating_add(1);
        let plays = self.by_song.entry((date, index)).or_default();
        *plays = plays.saturating_add(1);
        if self.by_song.len() > 100_000 {
            self.by_song.pop_first();
        }
    }

    pub fn recordings(&self) -> impl DoubleEndedIterator<Item = (i32, usize, u32)> + '_ {
        self.by_song.iter().map(|(&(date, i), &n)| (date, i, n))
    }

    pub fn restore_recordings(&mut self, rows: Vec<(i32, usize, u32)>, count: usize) {
        self.by_song = rows
            .into_iter()
            .rev()
            .take(100_000)
            .filter(|&(date, i, n)| {
                i < count && n > 0 && self.days.binary_search_by_key(&date, |d| d.date).is_ok()
            })
            .map(|(date, i, n)| ((date, i), n))
            .collect();
    }

    /// Adds the time heard since the last call, then keeps counting only while a song plays.
    pub fn tick(&mut self, playing: bool) {
        self.settle();
        self.since = playing.then(Instant::now);
    }

    /// The days with the song that is playing now counted up to this moment.
    pub fn settled(&self) -> Vec<Day> {
        let mut settled = Self {
            days: self.days.clone(),
            since: self.since,
            ..Self::default()
        };
        settled.settle();
        settled.days
    }

    fn settle(&mut self) {
        let heard = self.since.map_or(0, |since| since.elapsed().as_millis());
        let (mut date, mut room) = (today(), since_midnight());
        let mut left = heard.min(u128::from(u32::MAX)) as u32;
        // A song can start before midnight.
        while left > 0 {
            let part = left.min(room);
            if part > 0 {
                let day = self.day(date);
                day.millis = day.millis.saturating_add(part).min(DAY);
            }
            left -= part;
            (date, room) = (date - 1, DAY);
        }
    }

    pub fn clear(&mut self) {
        self.days.clear();
        self.by_song.clear();
        self.since = self.since.map(|_| Instant::now());
    }

    pub fn save(&self) -> Vec<(i32, u32, u32)> {
        self.settled()
            .iter()
            .map(|day| (day.date, day.plays, day.millis))
            .collect()
    }

    pub fn restore(&mut self, saved: Vec<(i32, u32, u32)>) {
        self.by_song.clear();
        self.days = saved
            .into_iter()
            .map(|(date, plays, millis)| Day {
                date,
                plays,
                millis,
            })
            .collect();
        self.days.sort_by_key(|day| day.date);
        self.days.dedup_by_key(|day| day.date);
    }

    pub fn best(&self) -> Option<Day> {
        self.days.iter().copied().max_by_key(|day| day.plays)
    }

    pub fn millis(&self) -> u64 {
        let playing = self.since.map_or(0, |since| since.elapsed().as_millis());
        let settled: u64 = self.days.iter().map(|day| u64::from(day.millis)).sum();
        settled + playing as u64
    }

    /// The current and the longest run of days with music. Today may still be silent.
    pub fn streaks(&self, today: i32) -> (u32, u32) {
        let (mut run, mut longest, mut last) = (0, 0, None);
        for day in &self.days {
            run = if last == Some(day.date - 1) {
                run + 1
            } else {
                1
            };
            longest = longest.max(run);
            last = Some(day.date);
        }
        let current = if last.is_some_and(|date| date >= today - 1) {
            run
        } else {
            0
        };
        (current, longest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streaks_survive_until_a_whole_day_is_silent() {
        let mut heard = Listening::default();
        heard.restore([1, 2, 3, 7, 8].map(|date| (date, 1, 0)).to_vec());
        assert_eq!(heard.streaks(8), (2, 3));
        assert_eq!(heard.streaks(9), (2, 3));
        assert_eq!(heard.streaks(10), (0, 3));
        assert_eq!(Listening::default().streaks(10), (0, 0));
    }

    #[test]
    fn plays_and_time_land_on_today() {
        let mut heard = Listening::default();
        heard.played(0);
        heard.played(1);
        assert_eq!(heard.recordings().count(), 2);
        heard.tick(true);
        std::thread::sleep(std::time::Duration::from_millis(5));
        // The song still playing already counts, on screen and when saved.
        assert!(heard.millis() >= 5);
        assert!(heard.save().iter().map(|day| day.2).sum::<u32>() >= 5);
        heard.tick(false);
        heard.tick(false);
        let day = heard.best().unwrap();
        assert_eq!(day.plays, 2);
        assert!((5..5000).contains(&heard.millis()));
    }

    #[test]
    fn a_song_across_midnight_counts_on_both_days() {
        let elapsed = u64::from(since_midnight()) + 60_000;
        let Some(since) = Instant::now().checked_sub(std::time::Duration::from_millis(elapsed))
        else {
            return;
        };
        let mut heard = Listening {
            since: Some(since),
            ..Listening::default()
        };
        heard.tick(false);
        assert_eq!(heard.days().len(), 2);
        assert!((59_000..61_000).contains(&heard.days()[0].millis));
    }
}

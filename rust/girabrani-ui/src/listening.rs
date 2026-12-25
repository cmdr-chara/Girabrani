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
    since: Option<Instant>,
}

pub(crate) fn today() -> i32 {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_millis() as i64);
    let offset = i64::from(rune::LocalTime::at(now).offset);
    (now.div_euclid(1000) + offset).div_euclid(86_400) as i32
}

impl Listening {
    pub fn days(&self) -> &[Day] {
        &self.days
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

    pub fn played(&mut self) {
        let day = self.day(today());
        day.plays = day.plays.saturating_add(1);
    }

    /// Adds the time heard since the last call, then keeps counting only while a song plays.
    pub fn tick(&mut self, playing: bool) {
        if let Some(since) = self.since.take() {
            let heard = since.elapsed().as_millis() as u32;
            if heard > 0 {
                let day = self.day(today());
                day.millis = day.millis.saturating_add(heard).min(86_400_000);
            }
        }
        self.since = playing.then(Instant::now);
    }

    pub fn clear(&mut self) {
        self.days.clear();
        self.since = self.since.map(|_| Instant::now());
    }

    pub fn save(&self) -> Vec<(i32, u32, u32)> {
        self.days
            .iter()
            .map(|day| (day.date, day.plays, day.millis))
            .collect()
    }

    pub fn restore(&mut self, saved: Vec<(i32, u32, u32)>) {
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
        self.days.iter().map(|day| u64::from(day.millis)).sum()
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
        heard.played();
        heard.played();
        heard.tick(true);
        std::thread::sleep(std::time::Duration::from_millis(5));
        heard.tick(false);
        heard.tick(false);
        let day = heard.best().unwrap();
        assert_eq!((day.date, day.plays), (today(), 2));
        assert!((5..5000).contains(&heard.millis()));
    }
}

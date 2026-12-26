use super::*;

fn leap(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

pub(super) fn year_fraction(day: i32) -> f32 {
    let d = calendar(day);
    let before = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    let elapsed = before[d.month as usize - 1] + d.day + u32::from(d.month > 2 && leap(d.year));
    elapsed as f32 / if leap(d.year) { 366. } else { 365. }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Period {
    year: i32,
    month: Option<usize>,
}

impl Period {
    pub(super) fn at(date: i32, monthly: bool) -> Self {
        let d = calendar(date);
        Self {
            year: d.year,
            month: monthly.then_some(d.month as usize),
        }
    }

    fn includes(self, date: i32) -> bool {
        self == Self::at(date, self.month.is_some())
    }

    fn title(self, t: &Strings) -> String {
        match self.month {
            Some(month) => format!("{} {}", t.months[month - 1], self.year),
            None => self.year.to_string(),
        }
    }

    fn key(self) -> i32 {
        self.year * 12 + self.month.unwrap_or(1) as i32 - 1
    }

    fn columns(self) -> usize {
        match self.month {
            None => 12,
            Some(2) => 28 + usize::from(leap(self.year)),
            Some(4 | 6 | 9 | 11) => 30,
            _ => 31,
        }
    }

    fn previous(self) -> Self {
        match self.month {
            Some(1) => Self {
                year: self.year - 1,
                month: Some(12),
            },
            Some(m) => Self {
                month: Some(m - 1),
                ..self
            },
            None => Self {
                year: self.year - 1,
                ..self
            },
        }
    }

    // Jump over gaps in the library rather than paging through empty years.
    fn adjacent(self, heard: &[Day], now: i32, next: bool) -> Option<Self> {
        let monthly = self.month.is_some();
        let periods = heard
            .iter()
            .filter(|d| d.date <= now)
            .map(|d| Self::at(d.date, monthly));
        if next {
            periods
                .chain([Self::at(now, monthly)])
                .find(|p| p.key() > self.key())
        } else {
            periods.rev().find(|p| p.key() < self.key())
        }
    }
}

pub(super) fn picker(s: &State, l: Layout, t: &Strings) -> El {
    let period = s.pages.listener.period;
    let now = today();
    let selected = period.map_or(2, |p| usize::from(p.month.is_none()));
    let choices = t
        .replay_ranges
        .iter()
        .enumerate()
        .map(|(i, name)| {
            l.segment("replay", name, [i, 3], selected == i)
                .key(format!("replay-{i}"))
                .h(44.)
                .min_w(44.)
                .px(12.)
                .on_press(move |s: &mut State| {
                    if i != selected {
                        s.pages.listener.period = (i < 2).then(|| Period::at(now, i == 0));
                        s.pages.listener.all = false;
                        s.pages.clear_history = false;
                    }
                })
        })
        .collect();
    let mut body = col().w_full().center().gap(12.).child(l.segments(choices));
    if let Some(p) = period {
        let arrow = |next: bool| {
            let target = p.adjacent(s.listening.days(), now, next);
            let key = if next { "replay-next" } else { "replay-prev" };
            let label = t.replay_navigation[usize::from(next)];
            el().size(48., 48.)
                .center()
                .key(key)
                .role("button")
                .focusable(true)
                .press_on_return()
                .label(label)
                .radius(24.)
                .fill(l.primary.alpha(0.07))
                .disabled(target.is_none())
                .press_fill(l.accent.alpha(0.2))
                .child(
                    rune::icon(&library::CHEVRON, 16.)
                        .rotate(if next { 0. } else { std::f32::consts::PI })
                        .color(if target.is_some() {
                            l.accent
                        } else {
                            l.secondary.alpha(0.5)
                        }),
                )
                .on_press(move |s: &mut State| {
                    if target.is_some() {
                        s.pages.listener.period = target;
                        s.pages.listener.all = false;
                    }
                })
        };
        body = body.child(
            row()
                .w_full()
                .center_y()
                .gap(8.)
                .child(arrow(false))
                .child(
                    l.home_label(&format!("Replay · {}", p.title(t)), 18., 650., l.primary)
                        .grow(1.)
                        .min_w(0.)
                        .align(rune::Align::Center),
                )
                .child(arrow(true)),
        );
    }
    body
}

pub(super) struct Summary {
    period: Period,
    pub(super) counts: Vec<u32>,
    plays: u64,
    millis: u64,
    days: usize,
    buckets: Vec<u64>,
}

impl Summary {
    pub(super) fn new(s: &State, period: Period) -> Self {
        let now = today();
        let mut summary = Self {
            period,
            counts: vec![0; s.play_counts.items.len()],
            plays: 0,
            millis: 0,
            days: 0,
            buckets: vec![0; period.columns()],
        };
        for day in s
            .listening
            .settled()
            .iter()
            .filter(|d| d.date <= now && period.includes(d.date))
        {
            let date = calendar(day.date);
            let slot = if period.month.is_some() {
                date.day
            } else {
                date.month
            };
            summary.buckets[slot as usize - 1] += u64::from(day.plays);
            summary.plays += u64::from(day.plays);
            summary.millis += u64::from(day.millis);
            summary.days += 1;
        }
        for (day, track, n) in s.listening.recordings().rev() {
            if day > now {
                continue;
            }
            if Period::at(day, period.month.is_some()).key() < period.key() {
                break;
            }
            if period.includes(day)
                && let Some(count) = summary.counts.get_mut(track)
            {
                *count = count.saturating_add(n);
            }
        }
        summary
    }

    pub(super) fn order(&self) -> Vec<usize> {
        let mut ids: Vec<_> = (0..self.counts.len())
            .filter(|&i| self.counts[i] > 0)
            .collect();
        ids.sort_by_key(|&i| std::cmp::Reverse(self.counts[i]));
        ids
    }

    pub(super) fn figures(&self, t: &Strings) -> Vec<(String, &'static str)> {
        vec![
            (self.plays.to_string(), t.total_plays),
            (time(self.millis), t.time_heard),
            (self.days.to_string(), t.active_days),
        ]
    }

    fn bars(&self, k: f32, height: f32, tint: Color, quiet: Color) -> El {
        let peak = self.buckets.iter().max().copied().unwrap_or(0).max(1) as f32;
        row()
            .w_full()
            .h(height * k)
            .gap(4. * k)
            .children(self.buckets.iter().map(|&count| {
                let h = (count as f32 / peak * height).max(4.);
                el().w(0.)
                    .grow(1.)
                    .h(h * k)
                    .self_end()
                    .radius(4. * k)
                    .fill(if count == 0 { quiet.alpha(0.22) } else { tint })
            }))
            .inert()
    }

    pub(super) fn banner(&self, l: Layout, t: &Strings, k: f32, tint: Color, quiet: Color) -> El {
        col()
            .w_full()
            .gap(12. * k)
            .child(l.home_label(
                &format!("Replay · {}", self.period.title(t)),
                20. * k,
                680.,
                tint,
            ))
            .child(self.bars(k, 72., tint, quiet))
    }

    pub(super) fn panel(
        &self,
        s: &State,
        l: Layout,
        t: &Strings,
        width: f32,
        songs: &[usize],
        artists: &[(usize, &'static str, u64)],
    ) -> El {
        if self.days == 0 {
            return note(t.no_history, l);
        }
        let total = format!(
            "{} {}",
            self.plays,
            t.plays_count[usize::from(self.plays != 1)]
        );
        let mut albums = std::collections::HashMap::new();
        for &i in songs {
            let group = albums
                .entry(girabrani_library::album_key(i))
                .or_insert((i, 0u64));
            group.1 += u64::from(self.counts[i]);
        }
        let mut albums: Vec<_> = albums.into_iter().collect();
        albums.sort_by_key(|(_, (i, n))| (std::cmp::Reverse(*n), *i));
        let detail = format!(
            "{} {} · {} {} · {} {}",
            songs.len(),
            if songs.len() == 1 { t.song } else { t.tracks },
            artists.len(),
            if artists.len() == 1 {
                t.artist
            } else {
                t.artists
            },
            albums.len(),
            if albums.len() == 1 { t.album } else { t.albums }
        );
        let mut heading = col()
            .min_w(0.)
            .grow(1.)
            .gap(4.)
            .child(l.home_label(&total, 21., 680., l.primary).w_full())
            .child(
                l.home_label(
                    &format!("{} · {}", time(self.millis), days(self.days as u32, t)),
                    14.,
                    540.,
                    l.secondary,
                )
                .w_full(),
            );
        if !songs.is_empty() {
            heading = heading.child(l.home_label(&detail, 13., 520., l.secondary).w_full());
        }
        let cover = songs.first().map(|&i| {
            el().size(64., 64.)
                .clip_rounded(if l.style == Style::Material { 22. } else { 12. })
                .pixels(art::sleeve(s.cover_id(i)))
        });
        let narrow = width < 320. * l.scale;
        let mut hero = col()
            .w_full()
            .padding(if narrow { 12. } else { 16. })
            .gap(if narrow { 8. } else { 12. })
            .radius(l.tokens().group_radius)
            .fill(if l.style == Style::Miuix {
                l.surface()
            } else {
                l.accent.alpha(0.1)
            })
            .child(
                row()
                    .w_full()
                    .gap(12.)
                    .center_y()
                    .children(cover)
                    .child(heading),
            )
            .child(self.bars(1., if narrow { 48. } else { 72. }, l.accent, l.secondary));
        if !songs.is_empty() {
            let ids = songs.to_vec();
            let playlist = ids.clone();
            let name = format!("Replay · {}", self.period.title(t));
            let button = |key, label| {
                action(key, label, l)
                    .w(0.)
                    .grow(1.)
                    .min_w(0.)
                    .px(6.)
                    .min_h(48.)
            };
            hero = hero.child(
                row()
                    .w_full()
                    .gap(8.)
                    .child(
                        button("play-replay", t.play).on_press(move |s: &mut State| {
                            s.play_collection(ids.clone(), false);
                        }),
                    )
                    .child(button("save-replay", t.save_replay).on_press(
                        move |s: &mut State, tx: &mut Tx| {
                            s.show(Route::Editor(None), tx);
                            s.pages.name = TextEdit::new(&name);
                            s.pages.draft.tracks.clone_from(&playlist);
                        },
                    )),
            );
        }
        let mut body = col().w_full().gap(16.).child(hero.key("replay-summary"));
        let complete = self.plays == self.counts.iter().map(|&n| u64::from(n)).sum::<u64>();
        if !complete {
            body = body.child(note(t.dated_only, l).key("replay-incomplete"));
        }
        if !songs.is_empty() {
            body = body.child(top_songs(s, l, t, songs, &self.counts).key("replay-songs"));
        }
        if !artists.is_empty() {
            let prior = Summary::new(s, self.period.previous());
            let previous = if complete
                && prior.plays > 0
                && prior.plays == prior.counts.iter().map(|&n| u64::from(n)).sum::<u64>()
            {
                super::artists(s, &prior.order(), &prior.counts)
            } else {
                Vec::new()
            };
            body = body.child(top_artists(l, t, artists, &previous).key("replay-artists"));
        }
        if !albums.is_empty() {
            let rows = albums
                .into_iter()
                .take(TOP)
                .enumerate()
                .map(|(pos, (album, (i, n)))| {
                    let cover = el()
                        .size(42., 42.)
                        .clip_rounded(8.)
                        .pixels(art::sleeve(s.cover_id(i)));
                    ranked(l, pos, cover, [album.title, album.artist.unwrap_or("")], n)
                        .key(format!("stat-album-{i}"))
                        .label(format!("{}, {}, {} {n}", pos + 1, album.title, t.played))
                        .on_press(move |s: &mut State, tx: &mut Tx| {
                            library::Page::Release(i).open(s, tx)
                        })
                })
                .collect();
            body = body.child(
                col()
                    .key("replay-albums")
                    .w_full()
                    .gap(8.)
                    .child(l.home_label(t.most_albums, 17., 620., l.primary))
                    .child(l.preference_group(rows, 0.)),
            );
        }
        body
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{album_runtime, tap};

    #[test]
    fn pace_and_artist_comparisons_follow_calendar_boundaries() {
        let jan = 19_723;
        assert_eq!(year_fraction(jan + 59), 60. / 366.);
        assert_eq!(year_fraction(jan + 365), 1.);
        assert_eq!(year_fraction(jan + 366), 1. / 365.);
        for monthly in [true, false] {
            assert_eq!(
                Period::at(jan, monthly).previous(),
                Period::at(jan - 1, monthly)
            );
        }
        assert_eq!(
            Period::at(jan + 60, true).previous(),
            Period::at(jan + 59, true)
        );
    }

    #[test]
    fn replay_skips_empty_periods_and_keeps_undated_totals_out_of_rankings() {
        let mut rt = album_runtime(390., 844., 1.);
        let jan = 19_723;
        rt.update(move |s, _| {
            s.listening.restore(vec![
                (jan - 1, 4, 0),
                (jan + 59, 8, 100),
                (jan + 365, 1, 200),
            ]);
            s.listening.restore_recordings(
                vec![(jan + 59, 2, 3), (jan + 365, 1, 1), (jan + 59, 9000, 1)],
                8,
            );
        });
        let feb = Period::at(jan + 59, true);
        let days = rt.state.listening.days();
        assert_eq!(
            feb.adjacent(days, jan + 365, true),
            Some(Period::at(jan + 365, true))
        );
        assert_eq!(
            feb.adjacent(days, jan + 365, false),
            Some(Period::at(jan - 1, true))
        );
        let month = Summary::new(&rt.state, feb);
        assert_eq!(month.buckets.len(), 29);
        assert_eq!(month.buckets[28], 8);
        assert_eq!(Period { year: 2100, ..feb }.columns(), 28);
        assert_eq!(
            (month.plays, month.millis, month.order()),
            (8, 100, vec![2])
        );
        assert_eq!(
            Summary::new(&rt.state, Period::at(jan, false)).order(),
            [2, 1]
        );
    }

    #[test]
    fn saving_ranked_songs_opens_a_draft_without_replacing_the_queue() {
        let mut rt = album_runtime(390., 1200., 1.);
        rt.update(|s, tx| {
            s.listening.played(3);
            s.listening.played(2);
            s.listening.played(2);
            s.show(Route::Stats, tx);
        });
        rt.frame(0.016);
        let queue = rt.state.queue.clone();
        tap(&mut rt, "replay-1");
        assert!(rt.find("stat-album-2").is_some());
        tap(&mut rt, "save-replay");
        assert_eq!(rt.state.pages.draft.tracks, [2, 3]);
        assert!(rt.state.pages.name.text.starts_with("Replay"));
        assert_eq!(rt.state.queue, queue);
    }

    #[test]
    fn preview_uses_the_period_ranking_and_leaves_the_queue_untouched() {
        let mut rt = album_runtime(320., 700., 1.);
        rt.poll = Some(crate::poll);
        rt.update(|s, tx| {
            s.start_collection(vec![0, 1, 4], 1, false, None);
            for i in [2, 3, 3] {
                s.listening.played(i);
            }
            s.show(Route::Stats, tx);
        });
        rt.frame(0.016);
        let queue = rt.state.queue.clone();
        tap(&mut rt, "replay-0");
        tap(&mut rt, "preview-replay");
        for _ in 0..60 {
            rt.frame(1. / 60.);
        }
        assert!(rt.find("held-story").is_some());
        assert!(
            rt.find(&format!("held-cover-{}", rt.state.cover_id(3)))
                .is_some()
        );
        rt.pointer_down(8., 320.);
        rt.pointer_up(8., 320.);
        rt.frame(0.016);
        assert!(rt.find("held-story").is_none());
        assert!(rt.state.previewed(3));
        assert_eq!(rt.state.queue, queue);
    }

    #[test]
    fn selecting_a_period_and_sharing_does_not_change_the_queue() {
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            let mut rt = album_runtime(320., 700., 1.);
            rt.update(move |s, tx| {
                s.style = style;
                s.play_counts[2] = 1;
                s.listening.played(2);
                s.show(Route::Stats, tx);
            });
            rt.frame(0.016);
            let queue = rt.state.queue.clone();
            tap(&mut rt, "replay-0");
            assert!(rt.find("play-replay").is_some());
            tap(&mut rt, "share-listening");
            assert!(rt.find("share-card").is_some());
            assert_eq!(rt.state.queue, queue);
        }
    }
}

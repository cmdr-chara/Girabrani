//! The listener's profile: what was heard, day by day, and a card of it to share.
use super::*;
use crate::{
    Style,
    listening::{Day, today},
    look::EDIT,
    settings::Snapshot,
};
use rune::{
    Color, Pixels,
    prefs::{FromPrefsValue, ToPrefsValue},
};
use std::{fs, path::Path};

pub(crate) const STORE: &str = "listener-v1";
pub(crate) const GOAL: &str = "annual-plays-goal";
pub(crate) const HOURS: &str = "annual-hours-goal";
pub(crate) const DISTINCT: &str = "annual-discovery-goals";
mod replay;
const TOP: usize = 5;
const PHOTO: u32 = 256;
/// The card is drawn on this width and exported at 1080 pixels.
const CARD: [f32; 2] = [480., 600.];
const EXPORT_WIDTH: f32 = 1080.;
const ACTION_COLUMN: f32 = 260.;
const COLUMN_GAP: f32 = 32.;

pub(crate) const SHARE: rune::Icon = rune::Icon {
    name: "share-card",
    view: 24.,
    body: r#"<path d="M12 15V3m-4.500 4.500L12 3l4.500 4.500M7 11H6a2 2 0 0 0-2 2v6a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-6a2 2 0 0 0-2-2h-1" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
const SAVE: rune::Icon = rune::Icon {
    name: "save-card",
    view: 24.,
    body: r#"<path d="M12 3v12m-4.500-4.500L12 15l4.500-4.500M4 17v2a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-2" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

#[derive(Clone, Copy, Default, PartialEq)]
enum Chart {
    #[default]
    Days,
    Weeks,
    Total,
}

#[derive(Clone, Copy, PartialEq)]
enum Export {
    Save,
    Copy,
    #[cfg(any(target_os = "ios", target_os = "macos", target_os = "windows"))]
    Share,
}

#[derive(Clone, Copy, PartialEq)]
enum Outcome {
    Saved,
    Copied,
    Failed,
}

#[derive(Default)]
pub(crate) struct Listener {
    name: String,
    photo: Option<(String, Pixels)>,
    draft: TextEdit,
    /// A recurring target. Zero means the listener has opted out.
    goal: u32,
    goal_draft: TextEdit,
    hours: u32,
    hours_draft: TextEdit,
    distinct: [u32; 3],
    distinct_draft: [TextEdit; 3],
    period: Option<replay::Period>,
    chart: Chart,
    /// The square that was touched. Without one, the last day with music.
    day: Option<i32>,
    all: bool,
    busy: bool,
    photo_failed: bool,
    outcome: Option<Outcome>,
    revision: u64,
}

impl Listener {
    pub(crate) fn save(&self, data: &mut Snapshot) {
        let photo = self.photo.as_ref().map(|(name, _)| name);
        data.insert(STORE.into(), (&self.name, photo).to_prefs_value().unwrap());
        data.insert(GOAL.into(), self.goal.to_prefs_value().unwrap());
        data.insert(HOURS.into(), self.hours.to_prefs_value().unwrap());
        data.insert(
            DISTINCT.into(),
            self.distinct.to_vec().to_prefs_value().unwrap(),
        );
    }

    /// Decodes the saved photo, so call it off the UI thread.
    pub(crate) fn load(directory: Option<&Path>, data: &Snapshot) -> Self {
        let (name, photo) = data
            .get(STORE)
            .and_then(<(String, Option<String>)>::from_prefs_value)
            .unwrap_or_default();
        let photo = photo.and_then(|name| {
            if name.len() != 16 || !name.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            let bytes = covers::read(fs::File::open(directory?.join(&name)).ok()?)?;
            Some((name, decode(&bytes)?))
        });
        Self {
            name,
            photo,
            goal: data.get(GOAL).and_then(u32::from_prefs_value).unwrap_or(0),
            hours: data.get(HOURS).and_then(u32::from_prefs_value).unwrap_or(0),
            distinct: data
                .get(DISTINCT)
                .and_then(Vec::<u32>::from_prefs_value)
                .and_then(|v| v.try_into().ok())
                .unwrap_or_default(),
            ..Self::default()
        }
    }

    pub(super) fn open(&mut self, route: Route) {
        self.cancel();
        self.all = false;
        self.day = None;
        if route == Route::Listener {
            self.distinct_draft = self.distinct.map(|value| {
                if value == 0 {
                    TextEdit::default()
                } else {
                    TextEdit::new(value.to_string())
                }
            });
            self.draft = TextEdit::new(&self.name);
            self.hours_draft = if self.hours > 0 {
                TextEdit::new(self.hours.to_string())
            } else {
                TextEdit::default()
            };
            self.goal_draft = if self.goal == 0 {
                TextEdit::default()
            } else {
                TextEdit::new(self.goal.to_string())
            };
        }
    }

    pub(super) fn cancel(&mut self) {
        self.revision += 1;
        self.busy = false;
        self.photo_failed = false;
        self.outcome = None;
    }

    pub(crate) fn name<'a>(&'a self, t: &'a Strings) -> &'a str {
        if self.name.is_empty() {
            t.listening
        } else {
            &self.name
        }
    }

    pub(crate) fn avatar(&self, side: f32, tint: Color) -> El {
        let circle = el().size(side, side).clip_rounded(side / 2.);
        match &self.photo {
            Some((_, photo)) => circle.pixels(photo),
            None => circle
                .center()
                .fill(tint.alpha(0.16))
                .child(rune::icon(&library::ARTIST, side * 0.5).color(tint)),
        }
    }
}

fn decode(bytes: &[u8]) -> Option<Pixels> {
    let limits = rune::image::ImageLimits::new()
        .with_max_encoded_bytes(8 * 1024 * 1024)
        .with_max_source_side(12_288)
        .with_max_source_pixels(50_331_648)
        .with_max_source_alloc(256 * 1024 * 1024);
    let rgba = rune::image::raster_rgba_cover(bytes, PHOTO, limits).ok()?;
    Some(Pixels::from_rgba(PHOTO, PHOTO, rgba))
}

/// Songs heard at least once, the most played first.
fn songs(s: &State) -> Vec<usize> {
    let mut ids: Vec<_> = (0..girabrani_library::track_count())
        .filter(|&i| s.play_counts[i] > 0)
        .collect();
    ids.sort_by_key(|&i| std::cmp::Reverse(s.play_counts[i]));
    ids
}

/// Known artists with their plays, the most played first.
fn artists(s: &State, songs: &[usize], counts: &[u32]) -> Vec<(usize, &'static str, u64)> {
    let mut positions = std::collections::HashMap::new();
    let mut artists: Vec<(usize, &str, u64)> = Vec::new();
    for &i in songs {
        let (credit, plays) = (s.catalog.artist_index(i), u64::from(counts[i]));
        if s.catalog.artist(i) != "—" {
            let pos = *positions.entry(credit).or_insert_with(|| {
                artists.push((credit, s.catalog.artist(i), 0));
                artists.len() - 1
            });
            artists[pos].2 += plays;
        }
    }
    artists.sort_by_key(|artist| std::cmp::Reverse(artist.2));
    artists
}

fn total(s: &State) -> u64 {
    s.play_counts.iter().copied().map(u64::from).sum()
}

fn time(millis: u64) -> String {
    let minutes = millis / 60_000;
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes} min"),
        (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    }
}

fn days(count: u32, t: &Strings) -> String {
    format!("{count} {}", t.day_count[usize::from(count != 1)])
}

/// Monday starts the week. 1 January 1970 was a Thursday.
fn weekday(date: i32) -> usize {
    (date + 3).rem_euclid(7) as usize
}

fn calendar(date: i32) -> rune::LocalTime {
    rune::LocalTime::at_offset(i64::from(date) * 86_400_000, 0)
}

/// Only dated plays can be attributed to this calendar year.
fn year_to_date(days: &[Day], today: i32) -> (i32, u64) {
    let year = calendar(today).year;
    let first = days.partition_point(|day| calendar(day.date).year < year);
    let plays = days[first..]
        .iter()
        .take_while(|day| day.date <= today)
        .map(|day| u64::from(day.plays))
        .sum();
    (year, plays)
}

fn figures(s: &State, t: &Strings) -> [(String, &'static str); 5] {
    let (current, longest) = s.listening.streaks(today());
    [
        (total(s).to_string(), t.total_plays),
        (
            s.listening.best().map_or(0, |day| day.plays).to_string(),
            t.peak_day,
        ),
        (time(s.listening.millis()), t.time_heard),
        (days(current, t), t.current_streak),
        (days(longest, t), t.longest_streak),
    ]
}

/// The run of days with music, over the week it is part of.
fn streak(s: &State, l: Layout, t: &Strings, width: f32) -> El {
    let now = today();
    let (current, longest) = s.listening.streaks(now);
    let monday = now - weekday(now) as i32;
    let side = ((width - 32.) / 7. - 6.).min(36.);
    let week = row().w_full().children((0..7).map(|at| {
        let date = monday + at;
        let heard = s.listening.on(date).is_some_and(|day| day.plays > 0);
        let name = t.weekdays[at as usize];
        let initial = name.chars().next().map(String::from).unwrap_or_default();
        let (fill, ink) = if heard {
            (l.accent, l.background)
        } else {
            (l.primary.alpha(0.07), l.secondary)
        };
        let mark = el()
            .size(side, side)
            .radius(side / 2.)
            .center()
            .fill(fill)
            .child(l.home_label(&initial, 13., 620., ink));
        row().w(0.).grow(1.).center().child(if date == now {
            mark.border(
                2.,
                if heard {
                    l.primary.alpha(0.35)
                } else {
                    l.accent
                },
            )
        } else {
            mark
        })
    }));
    let record = format!("{} · {}", t.longest_streak, days(longest, t));
    panel(l)
        .px(16.)
        .py(16.)
        .gap(14.)
        .label(format!(
            "{}, {}. {record}",
            t.current_streak,
            days(current, t)
        ))
        .child(
            row()
                .w_full()
                .gap(12.)
                .center_y()
                .child(l.home_label(&current.to_string(), 52., 720., l.accent))
                .child(
                    col()
                        .w(0.)
                        .grow(1.)
                        .min_w(0.)
                        .gap(1.)
                        .child(l.home_label(
                            t.in_a_row[usize::from(current != 1)],
                            18.,
                            640.,
                            l.primary,
                        ))
                        .child(l.home_label(&record, 14., 440., l.secondary)),
                ),
        )
        .child(week.inert())
}

/// The surface each style gives a group of settings.
fn panel(l: Layout) -> El {
    let radius = if l.style == Style::Material {
        26.
    } else {
        l.tokens().group_radius
    };
    col()
        .w_full()
        .radius(radius)
        .continuous_corners()
        .fill(l.group_surface())
}

/// The totals side by side.
fn metrics(s: &State, l: Layout, t: &Strings) -> El {
    let [plays, peak, heard, ..] = figures(s, t);
    let mut cells = row().w_full().center_y();
    for (at, (value, name)) in [plays, heard, peak].into_iter().enumerate() {
        if at > 0 {
            cells = cells.child(el().size(1., 30.).fill(l.primary.alpha(0.10)));
        }
        cells = cells.child(
            col()
                .w(0.)
                .grow(1.)
                .min_w(0.)
                .center()
                .gap(2.)
                .px(6.)
                .py(14.)
                .label(format!("{name}, {value}"))
                .child(
                    l.home_label(&value, 17., 640., l.primary)
                        .align(rune::Align::Center),
                )
                .child(
                    l.home_label(name, 13., 440., l.secondary)
                        .align(rune::Align::Center),
                ),
        );
    }
    panel(l).child(cells)
}

/// The last weeks as squares, one per day, on a grid of `columns` weeks.
fn squares(
    heard: &[Day],
    today: i32,
    columns: usize,
    [side, gap]: [f32; 2],
    [quiet, tint]: [Color; 2],
    selected: Option<(i32, Color)>,
) -> El {
    let start = today - weekday(today) as i32 - 7 * (columns as i32 - 1);
    let most = heard
        .iter()
        .filter(|day| day.date >= start)
        .map(|day| day.plays)
        .max()
        .unwrap_or(0);
    let mut grid = row().gap(gap);
    for week in 0..columns as i32 {
        let mut line = col().gap(gap);
        for day in 0..7 {
            let date = start + week * 7 + day;
            let plays = heard
                .binary_search_by_key(&date, |day| day.date)
                .map_or(0, |at| heard[at].plays);
            let fill = if date > today {
                Color::TRANSPARENT
            } else if plays == 0 {
                quiet
            } else {
                // Four steps read apart better than a continuous shade.
                let step = (plays * 4).div_ceil(most).clamp(1, 4);
                tint.alpha([0.32, 0.54, 0.77, 1.][step as usize - 1])
            };
            let square = el().size(side, side).radius(side * 0.28).fill(fill);
            line = line.child(match selected {
                Some((day, ink)) if day == date => square.border(2., ink),
                _ => square,
            });
        }
        grid = grid.child(line);
    }
    grid
}

fn discoveries(s: &State, now: i32) -> [usize; 3] {
    use std::collections::HashSet;
    let year = calendar(now).year;
    let mut songs = HashSet::new();
    let mut artists = HashSet::new();
    let mut albums = HashSet::new();
    for (date, i, _) in s.listening.recordings().rev().skip_while(|r| r.0 > now) {
        if calendar(date).year != year {
            break;
        }
        if songs.insert(i) {
            if s.catalog.artist(i) != "—" {
                artists.insert(s.catalog.artist_index(i));
            }
            let album = girabrani_library::album_key(i);
            if album.title != "—" {
                albums.insert(album);
            }
        }
    }
    [songs.len(), artists.len(), albums.len()]
}

fn annual_goal(s: &State, l: Layout, t: &Strings, width: f32) -> El {
    let goal = s.pages.listener.goal;
    let hours = s.pages.listener.hours;
    let distinct = s.pages.listener.distinct;
    if goal == 0 && hours == 0 && distinct == [0; 3] {
        return action("set-goal", t.set_goal, l)
            .on_press(|s: &mut State, tx: &mut Tx| s.show(Route::Listener, tx));
    }
    let heard = s.listening.settled();
    let now = today();
    let (year, plays) = year_to_date(&heard, now);
    let pace = replay::year_fraction(now);
    let inner = width - 32.;
    let mut rows = Vec::new();
    let mut meter = |name: &str, value: String, fraction: f32| {
        let status = if fraction >= 1. {
            t.goal_pace[2]
        } else if fraction >= pace {
            t.goal_pace[1]
        } else {
            t.goal_pace[0]
        };
        rows.push(
            col()
                .w_full()
                .px(16.)
                .py(12.)
                .gap(8.)
                .label(format!("{name}, {value}, {status}"))
                .child(
                    row()
                        .w_full()
                        .gap(12.)
                        .child(
                            l.home_label(name, 15., 560., l.primary)
                                .w(0.)
                                .grow(1.)
                                .min_w(0.),
                        )
                        .child(l.home_label(&value, 15., 520., l.secondary)),
                )
                .child(
                    // The notch is where the year is today.
                    el().size(inner, 14.)
                        .child(
                            el().absolute(0., 4.)
                                .size(inner, 6.)
                                .radius(3.)
                                .fill(l.primary.alpha(0.10)),
                        )
                        .child(
                            el().absolute(0., 4.)
                                .size((inner * fraction).max(6.), 6.)
                                .radius(3.)
                                .fill(l.accent),
                        )
                        .child(
                            el().absolute(inner * pace - 1., 0.)
                                .size(2., 14.)
                                .radius(1.)
                                .fill(l.primary),
                        )
                        .inert(),
                ),
        );
    };
    if goal > 0 {
        let fraction = plays.min(u64::from(goal)) as f32 / goal as f32;
        meter(t.total_plays, format!("{plays} / {goal}"), fraction);
    }
    if hours > 0 {
        let ms = heard
            .iter()
            .rev()
            .skip_while(|d| d.date > now)
            .take_while(|d| calendar(d.date).year == year)
            .map(|d| u64::from(d.millis))
            .sum::<u64>();
        meter(
            t.time_heard,
            format!("{} / {hours} h", time(ms)),
            (ms as f32 / 3_600_000. / hours as f32).min(1.),
        );
    }
    if distinct != [0; 3] {
        let counts = discoveries(s, now);
        for (i, unit) in [t.tracks, t.artists, t.albums].into_iter().enumerate() {
            let target = distinct[i];
            if target > 0 {
                meter(
                    unit,
                    format!("{} / {target}", counts[i]),
                    (counts[i] as f32 / target as f32).min(1.),
                );
            }
        }
    }
    col()
        .w_full()
        .gap(8.)
        .key("annual-progress")
        .child(l.settings_heading(&format!("{} {year}", t.goal)))
        .child(l.settings_group(rows, 16.))
}

fn activity(s: &State, l: Layout, t: &Strings, width: f32) -> El {
    let chart = s.pages.listener.chart;
    let today = today();
    let heard = s.listening.days();
    let outer = width;
    let width = width - 32.;
    // Squares a finger can tell apart on a phone, a whole year in a window.
    let (gap, least) = if width < 480. { (4., 15.) } else { (3., 11.) };
    let columns = (((width + gap) / (least + gap)) as usize).clamp(12, 53);
    let side = ((width + gap) / columns as f32 - gap).min(20.);
    let shown = s
        .pages
        .listener
        .day
        .or_else(|| heard.iter().rev().find(|d| d.date <= today).map(|d| d.date));
    let start = today - weekday(today) as i32 - 7 * (columns as i32 - 1);
    let week = |date: i32| (date - start).div_euclid(7);
    let quiet = l.primary.alpha(0.07);
    let picture = if chart == Chart::Days {
        squares(
            heard,
            today,
            columns,
            [side, gap],
            [quiet, l.accent],
            shown.map(|day| (day, l.primary)),
        )
    } else {
        let mut bars = vec![0_u64; columns];
        for day in heard
            .iter()
            .filter(|day| (start..=today).contains(&day.date))
        {
            bars[week(day.date) as usize] += u64::from(day.plays);
        }
        if chart == Chart::Total {
            let mut sum = heard
                .iter()
                .filter(|day| day.date < start)
                .map(|day| u64::from(day.plays))
                .sum();
            for bar in &mut bars {
                sum += *bar;
                *bar = sum;
            }
        }
        let most = bars.iter().copied().max().unwrap_or(0).max(1);
        let height = 7. * side + 6. * gap;
        row()
            .gap(gap)
            .h(height)
            .children(bars.into_iter().map(|plays| {
                let (tall, fill) = if plays == 0 {
                    (3., quiet)
                } else {
                    ((plays as f32 / most as f32 * height).max(5.), l.accent)
                };
                el().size(side, tall)
                    .self_end()
                    .radius((side * 0.28).min(tall / 2.))
                    .fill(fill)
            }))
    };
    let mut months = el().w_full().h(18. * l.scale);
    let mut free = 0.;
    for column in 0..columns as i32 {
        let first = calendar(start + column * 7);
        let x = column as f32 * (side + gap);
        // A month is named over the week of its first days, if its name fits.
        if first.day <= 7 && x >= free && x + 28. * l.scale <= width {
            let name = t.months[first.month as usize - 1];
            months = months.child(l.home_label(name, 12., 440., l.secondary).absolute(x, 0.));
            free = x + 34. * l.scale;
        }
    }
    let choices = [Chart::Days, Chart::Weeks, Chart::Total]
        .into_iter()
        .enumerate()
        .map(|(i, value)| {
            l.segment("activity", t.activity_views[i], [i, 3], chart == value)
                .h(44.)
                .min_w(44.)
                .px(12.)
                .key(format!("activity-{i}"))
                .on_press(move |s: &mut State| s.pages.listener.chart = value)
        });
    let choices = l.segments(choices.collect());
    let mut picture = col()
        .key("activity-chart")
        .w_full()
        .gap(8.)
        .role("img")
        .label(format!("{}, {} {}", t.activity, t.active_days, heard.len()))
        .child(picture.inert())
        .child(months.inert());
    if chart == Chart::Days {
        // A finger moving sideways reads the days. Moving up and down still scrolls.
        picture = picture
            .touch_drag_axis(true)
            .on_drag(move |s: &mut State, drag, _: &mut Tx| {
                if drag.cancelled() || drag.phase == rune::Phase::Down {
                    return;
                }
                let at = |v: f32, last: i32| ((v / (side + gap)) as i32).clamp(0, last);
                let date = start + at(drag.x, columns as i32 - 1) * 7 + at(drag.y, 6);
                s.pages.listener.day = Some(date.min(today));
            });
    }
    let day = shown
        .filter(|_| chart == Chart::Days)
        .map(|date| day_card(s, l, t, date, today));
    let body = panel(l)
        .w(outer)
        .px(16.)
        .py(16.)
        .gap(14.)
        .child(row().child(choices))
        .child(picture)
        .children(day);
    col()
        .w_full()
        .gap(8.)
        .child(l.settings_heading(t.activity))
        .child(body)
        .children(heard.is_empty().then(|| {
            l.preference_label(t.activity_starts, 14., 440., l.secondary)
                .w_full()
        }))
}

/// What was heard on the chosen square, with a way to its neighbors.
fn day_card(s: &State, l: Layout, t: &Strings, date: i32, today: i32) -> El {
    let day = s.listening.on(date);
    let at = calendar(date);
    let title = format!(
        "{} {} {}",
        t.weekdays[weekday(date)],
        at.day,
        t.months[at.month as usize - 1]
    );
    let detail = day.map_or_else(
        || t.quiet_day.to_owned(),
        |day| {
            let unit = t.plays_count[usize::from(day.plays != 1)];
            format!("{} {unit} · {}", day.plays, time(u64::from(day.millis)))
        },
    );
    let step = |key: &str, name: &str, to: i32, angle: f32, off: bool| {
        el().key(key)
            .size(44., 44.)
            .center()
            .role("button")
            .label(name)
            .focusable(true)
            .press_on_return()
            .disabled(off)
            .on_press(move |s: &mut State| s.pages.listener.day = Some(to))
            .child(
                rune::icon(&library::CHEVRON, 15.)
                    .rotate(angle)
                    .color(l.primary.alpha(if off { 0.25 } else { 0.8 })),
            )
    };
    let mut heard: Vec<_> = s.listening.songs_on(date).collect();
    heard.sort_by_key(|&(_, plays)| std::cmp::Reverse(plays));
    let songs = heard.into_iter().take(3).map(|(i, plays)| {
        let title = &s.catalog.tracks()[i].title;
        let artist = s.playback_credit(i);
        row()
            .key(format!("day-song-{i}"))
            .w_full()
            .min_h(52.)
            .gap(12.)
            .center_y()
            .radius(10.)
            .role("button")
            .focusable(true)
            .press_on_return()
            .label(format!("{title}, {artist}, {} {plays}", t.played))
            .press_fill(l.accent.alpha(0.12))
            .on_press(move |s: &mut State, tx: &mut Tx| s.show(Route::Track(i), tx))
            .holds(Some(Target::Track(i)))
            .child(
                el().size(40., 40.)
                    .radius(8.)
                    .pixels(art::sleeve(s.cover_id(i))),
            )
            .child(
                col()
                    .w(0.)
                    .grow(1.)
                    .min_w(0.)
                    .child(l.home_label(title, 15., 560., l.primary).truncate())
                    .child(l.home_label(artist, 13.5, 420., l.secondary).truncate()),
            )
            .child(l.home_label(&format!("{plays}×"), 14., 580., l.secondary))
    });
    col()
        .key("activity-day")
        .w_full()
        .gap(4.)
        .child(
            row()
                .w_full()
                .center_y()
                .child(
                    col()
                        .w(0.)
                        .grow(1.)
                        .min_w(0.)
                        .gap(1.)
                        .child(l.home_label(&title, 16., 620., l.primary))
                        .child(l.home_label(&detail, 14., 440., l.secondary)),
                )
                .child(step(
                    "day-before",
                    t.previous_day,
                    date - 1,
                    std::f32::consts::PI,
                    false,
                ))
                .child(step("day-after", t.next_day, date + 1, 0., date >= today)),
        )
        .children(songs)
}

/// The genre behind most plays, when the files name one.
fn top_genre(counts: &[u32]) -> Option<String> {
    let mut genres = std::collections::BTreeMap::<String, u64>::new();
    for (i, &plays) in counts.iter().enumerate().filter(|(_, plays)| **plays > 0) {
        if let Some(genre) =
            girabrani_library::local_track(i).and_then(|track| track.genre.as_ref())
            && !genre.trim().is_empty()
        {
            *genres.entry(genre.trim().to_owned()).or_default() += u64::from(plays);
        }
    }
    genres
        .into_iter()
        .max_by_key(|&(_, plays)| plays)
        .map(|(genre, _)| genre)
}

fn insights(s: &State, l: Layout, t: &Strings, songs: usize, artists: usize) -> El {
    let heard = s.listening.days();
    let mut facts = vec![
        (
            t.songs_heard,
            format!("{songs} / {}", girabrani_library::track_count()),
        ),
        (t.artists_heard, artists.to_string()),
    ];
    facts.extend(top_genre(&s.play_counts.items).map(|genre| (t.genre, genre)));
    if let Some(best) = s.listening.best() {
        let plays: u64 = heard.iter().map(|day| u64::from(day.plays)).sum();
        let mut week = [0_u64; 7];
        for day in heard {
            week[weekday(day.date)] += u64::from(day.plays);
        }
        let most = week.iter().copied().max().unwrap_or(0);
        let favorite = week.iter().position(|&plays| plays == most).unwrap_or(0);
        let date = calendar(best.date);
        facts.extend([
            (t.active_days, heard.len().to_string()),
            (
                t.daily_average,
                plays.div_ceil(heard.len() as u64).to_string(),
            ),
            (t.favorite_weekday, t.weekdays[favorite].to_owned()),
            (
                t.best_date,
                format!("{} {}", date.day, t.months[date.month as usize - 1]),
            ),
        ]);
    }
    let inset = 16.;
    let rows = facts
        .into_iter()
        .map(|(name, value)| {
            row()
                .w_full()
                .min_h(48.)
                .px(inset)
                .py(8.)
                .gap(12.)
                .center_y()
                .label(format!("{name}, {value}"))
                .child(
                    l.home_label(name, 15., 440., l.secondary)
                        .grow(1.)
                        .min_w(0.),
                )
                .child(l.home_label(&value, 15., 580., l.primary))
        })
        .collect();
    col()
        .w_full()
        .gap(8.)
        .child(l.settings_heading(t.insights))
        .child(l.settings_group(rows, inset))
}

/// One ranked line: position, picture, names and plays.
fn ranked(l: Layout, position: usize, picture: El, [title, detail]: [&str; 2], plays: u64) -> El {
    let inset = 14.;
    let mut names = col()
        .grow(1.)
        .min_w(0.)
        .child(l.home_label(title, 15.5, 540., l.primary).truncate());
    if !detail.is_empty() {
        names = names.child(l.home_label(detail, 13.5, 420., l.secondary).truncate());
    }
    row()
        .w_full()
        .min_h(58.)
        .px(inset)
        .py(7.)
        .gap(12.)
        .center_y()
        .role("button")
        .focusable(true)
        .press_on_return()
        .hover_fill(l.primary.alpha(0.05))
        .press_fill(l.accent.alpha(0.12))
        .child(
            l.home_label(&(position + 1).to_string(), 14., 560., l.secondary)
                .w(20. * l.scale)
                .align(rune::Align::Center),
        )
        .child(picture)
        .child(names)
        .child(l.home_label(&plays.to_string(), 15., 580., l.accent))
}

fn top_songs(s: &State, l: Layout, t: &Strings, songs: &[usize], counts: &[u32]) -> El {
    let all = s.pages.listener.all;
    let shown = if all { songs.len() } else { TOP };
    let rows = songs
        .iter()
        .take(shown)
        .enumerate()
        .map(|(position, &i)| {
            let title = &s.catalog.tracks()[i].title;
            let artist = s.playback_credit(i);
            let plays = u64::from(counts[i]);
            let cover = el()
                .size(42., 42.)
                .radius(8.)
                .pixels(art::sleeve(s.cover_id(i)));
            ranked(l, position, cover, [title, artist], plays)
                .key(format!("stat-{i}"))
                .label(format!(
                    "{}, {title}, {artist}, {} {plays}",
                    position + 1,
                    t.played
                ))
                .on_press(move |s: &mut State, tx: &mut Tx| s.show(Route::Track(i), tx))
                .holds(Some(Target::Track(i)))
        })
        .collect();
    let more = (songs.len() > TOP).then(|| {
        let name = if all { t.show_less } else { t.show_all };
        row().w_full().center().child(
            action("stats-all", name, l)
                .on_press(|s: &mut State| s.pages.listener.all = !s.pages.listener.all),
        )
    });
    col()
        .w_full()
        .gap(8.)
        .child(l.settings_heading(t.most_songs))
        .child(l.settings_group(rows, 0.))
        .children(more)
}

fn top_artists(
    l: Layout,
    t: &Strings,
    artists: &[(usize, &'static str, u64)],
    previous: &[(usize, &'static str, u64)],
) -> El {
    let rows = artists
        .iter()
        .take(TOP)
        .enumerate()
        .map(|(position, &(credit, name, plays))| {
            let portrait = el()
                .size(42., 42.)
                .clip_rounded(21.)
                .pixels(art::portrait(credit));
            let change = if previous.is_empty() {
                String::new()
            } else if let Some(old) = previous.iter().position(|a| a.0 == credit) {
                format!("{} {}", t.previous_rank, old + 1)
            } else {
                t.new_entry.to_owned()
            };
            ranked(l, position, portrait, [name, &change], plays)
                .key(format!("stat-artist-{position}"))
                .label(format!(
                    "{}, {name}, {} {plays} {change}",
                    position + 1,
                    t.played
                ))
                .on_press(move |s: &mut State, tx: &mut Tx| library::Page::Artist(name).open(s, tx))
                .holds(Some(Target::Artist(name)))
        })
        .collect();
    col()
        .w_full()
        .gap(8.)
        .child(l.settings_heading(t.most_artists))
        .child(l.settings_group(rows, 0.))
}

/// A command with its icon, for the few that belong together under a heading.
fn chip(key: &str, symbol: &'static rune::Icon, name: &str, l: Layout) -> El {
    let radius = if l.style == Style::Miuix { 14. } else { 21. };
    row()
        .key(key)
        .role("button")
        .focusable(true)
        .press_on_return()
        .label(name)
        .min_h(44.)
        .px(18.)
        .py(8.)
        .gap(8.)
        .center()
        .radius(radius)
        .fill(l.accent.alpha(0.14))
        .hover_fill(l.accent.alpha(0.22))
        .press_fill(l.accent.alpha(0.28))
        .child(rune::icon(symbol, 18.).color(l.accent))
        .child(l.home_label(name, 15., 600., l.accent))
}

pub(super) fn page(s: &State, l: Layout, t: &Strings, width: f32) -> El {
    let listener = &s.pages.listener;
    let width = width.min(860. * l.scale.max(1.));
    let replay = listener
        .period
        .map(|period| replay::Summary::new(s, period));
    let songs = replay.as_ref().map_or_else(|| songs(s), |r| r.order());
    let counts = replay
        .as_ref()
        .map_or(s.play_counts.items.as_slice(), |r| r.counts.as_slice());
    let artists = artists(s, &songs, counts);
    let compact = replay.is_some() && width < 620. * l.scale;
    let profile = if replay.is_some() {
        row()
            .center_y()
            .gap(8.)
            .children((!compact).then(|| listener.avatar(44., l.accent)))
            .child(
                l.home_label(
                    listener.name(t),
                    if compact { 17. } else { 20. },
                    660.,
                    l.primary,
                )
                .min_w(0.)
                .truncate(),
            )
    } else {
        let since = s.listening.days().first().map(|day| {
            let first = calendar(day.date);
            let month = t.months[first.month as usize - 1];
            l.home_label(
                &format!("{} {month} {}", t.listening_since, first.year),
                14.,
                440.,
                l.secondary,
            )
        });
        row()
            .center_y()
            .gap(14.)
            .child(listener.avatar(64., l.accent))
            .child(
                col()
                    .w(0.)
                    .grow(1.)
                    .min_w(0.)
                    .gap(2.)
                    .child(l.home_label(listener.name(t), 23., 680., l.primary))
                    .children(since),
            )
    };
    let stacked = replay.is_none() && width < 620. * l.scale;
    let command = |key, symbol, name| {
        if compact {
            l.queue_command(key, name, symbol)
        } else if stacked {
            chip(key, symbol, name, l).w(0.).grow(1.)
        } else {
            chip(key, symbol, name, l)
        }
    };
    let actions = row()
        .gap(if compact { 6. } else { 10. })
        .center()
        .children((replay.is_some() && !songs.is_empty()).then(|| {
            let target = Target::Replay(std::array::from_fn(|i| songs.get(i).copied()));
            command("preview-replay", &WAVE, t.playlist_preview)
                .on_press(move |s: &mut State, tx: &mut Tx| s.preview_replay(target, tx))
        }))
        .child(
            command("share-listening", &SHARE, t.share)
                .disabled(songs.is_empty())
                .on_press(|s: &mut State, tx: &mut Tx| s.show(Route::Card, tx)),
        )
        .child(
            command("edit-listener", &EDIT, t.edit)
                .on_press(|s: &mut State, tx: &mut Tx| s.show(Route::Listener, tx)),
        );
    let identity = if replay.is_some() || width >= 620. * l.scale {
        row()
            .w_full()
            .center_y()
            .gap(if compact { 8. } else { 16. })
            .child(profile.min_w(0.).grow(1.))
            .child(actions)
    } else {
        col()
            .w_full()
            .gap(14.)
            .pt(8.)
            .child(profile.w_full())
            .child(actions.w_full())
    };
    let mut body = col()
        .w(width)
        .gap(if compact {
            8.
        } else if replay.is_some() {
            16.
        } else {
            24.
        })
        .child(identity.key("listener-identity"))
        .child(replay::picker(s, l, t).key("listener-period"));
    if let Some(summary) = replay {
        let panel = summary.panel(s, l, t, width, &songs, &artists);
        return row()
            .w_full()
            .center()
            .child(body.child(panel.key("listener-replay")));
    }
    body = body
        .child(streak(s, l, t, width).key("listener-streak"))
        .child(activity(s, l, t, width).key("listener-activity"))
        .child(metrics(s, l, t).key("listener-metrics"))
        .child(annual_goal(s, l, t, width));
    if songs.is_empty() {
        body = body.child(note(t.no_history, l).key("listener-empty"));
    } else {
        let left = col()
            .gap(24.)
            .child(insights(s, l, t, songs.len(), artists.len()));
        let left_artists = (!artists.is_empty()).then(|| top_artists(l, t, &artists, &[]));
        let right = top_songs(s, l, t, &songs, &s.play_counts.items);
        let rankings = if width < 620. * l.scale {
            left.w_full().child(right).children(left_artists)
        } else {
            row()
                .w_full()
                .gap(36.)
                .child(left.w(0.).grow(1.).min_w(0.).children(left_artists))
                .child(col().w(0.).grow(1.).min_w(0.).child(right))
        };
        body = body
            .child(rankings.key("listener-rankings"))
            .child(clear(s, l, t).key("listener-history"));
    }
    row().w_full().center().child(body)
}

fn clear(s: &State, l: Layout, t: &Strings) -> El {
    let body = col().w_full().pt(6.);
    if !s.pages.clear_history {
        return body.child(
            entry("clear-plays", t.clear_plays, l)
                .on_press(|s: &mut State| s.pages.clear_history = true),
        );
    }
    body.child(
        entry("confirm-clear-plays", t.clear_plays, l).on_press(|s: &mut State| {
            s.recently_played.clear();
            s.radio.station = None;
            s.radio.revision = girabrani_library::next_revision();
            s.play_counts.fill(0);
            s.listening.clear();
            s.pages.clear_history = false;
            s.save_settings();
        }),
    )
    .child(
        entry("cancel-clear-plays", t.close, l)
            .on_press(|s: &mut State| s.pages.clear_history = false),
    )
}

fn choose_photo(s: &mut State, tx: &mut Tx) {
    let Some((handle, directory)) = s.handle.clone().zip(s.pages.artwork.directory.clone()) else {
        s.pages.listener.photo_failed = true;
        return;
    };
    s.pages.listener.cancel();
    s.pages.listener.busy = true;
    let revision = s.pages.listener.revision;
    let options = rune::FileDialogOptions::default().filter("PNG / JPEG", &["png", "jpg", "jpeg"]);
    tx.pick_file(options, move |s: &mut State, result, _| {
        if s.pages.listener.revision != revision {
            return;
        }
        let Ok(Some(file)) = result else {
            s.pages.listener.busy = false;
            s.pages.listener.photo_failed = result.is_err();
            return;
        };
        std::thread::spawn(move || {
            let photo = file.reader().ok().and_then(covers::read).and_then(|bytes| {
                let pixels = decode(&bytes)?;
                Some((covers::store(&directory, &bytes)?, pixels))
            });
            handle.update(move |s, _| {
                let listener = &mut s.pages.listener;
                if listener.revision != revision {
                    return;
                }
                listener.busy = false;
                listener.photo_failed = photo.is_none();
                if photo.is_some() {
                    listener.photo = photo;
                    s.save_settings();
                }
            });
        });
    });
}

fn editor_buttons(l: Layout, width: f32, buttons: impl IntoIterator<Item = El>) -> El {
    let line = row().center().gap(10.).flex_wrap();
    if l.style != Style::Liquid {
        return line.w_full().children(buttons);
    }
    let min_width = (180. * l.scale).min(width);
    line.w(width).children(
        buttons
            .into_iter()
            .map(|button| button.grow(1.).min_w(min_width).min_h(48.).radius(24.)),
    )
}

fn parse_goal(text: &str) -> Option<u32> {
    let text = text.trim();
    if text.is_empty() {
        return Some(0);
    }
    text.parse::<u32>().ok().filter(|&value| value > 0)
}

pub(super) fn editor(s: &State, l: Layout, t: &Strings, width: f32) -> El {
    let listener = &s.pages.listener;
    let invalid = parse_goal(&listener.goal_draft.text).is_none()
        || parse_goal(&listener.hours_draft.text).is_none()
        || listener
            .distinct_draft
            .iter()
            .any(|d| parse_goal(&d.text).is_none());
    let remove = listener.photo.is_some().then(|| {
        chip("remove-photo", &crate::held::TRASH, t.remove, l).on_press(|s: &mut State| {
            s.pages.listener.photo = None;
            s.pages.listener.photo_failed = false;
            s.save_settings();
        })
    });
    let save = |s: &mut State, tx: &mut Tx| {
        let Some(goal) = parse_goal(&s.pages.listener.goal_draft.text) else {
            return;
        };
        let Some(hours) = parse_goal(&s.pages.listener.hours_draft.text) else {
            return;
        };
        let [Some(songs), Some(artists), Some(albums)] = s
            .pages
            .listener
            .distinct_draft
            .each_ref()
            .map(|d| parse_goal(&d.text))
        else {
            return;
        };
        s.pages.listener.distinct = [songs, artists, albums];
        s.pages.listener.hours = hours;
        s.pages.listener.goal = goal;
        let name = s.pages.listener.draft.text.trim();
        s.pages.listener.name = name.chars().take(40).collect();
        s.save_settings();
        s.leave(tx);
    };
    let group = |fields: Vec<El>| {
        if width < fields.len() as f32 * 92. * l.scale {
            col().w_full().gap(12.).children(fields)
        } else {
            row()
                .w_full()
                .gap(8.)
                .children(fields.into_iter().map(|f| f.w(0.).grow(1.).min_w(0.)))
        }
    };
    col()
        .w_full()
        .max_w(620.)
        .self_center()
        .gap(16.)
        .child(
            col()
                .w_full()
                .center()
                .gap(14.)
                .child(listener.avatar(104., l.accent))
                .child(editor_buttons(
                    l,
                    width.min(620.),
                    std::iter::once(
                        chip("choose-photo", &PICTURE, t.choose_photo, l)
                            .disabled(listener.busy)
                            .on_press(choose_photo),
                    )
                    .chain(remove),
                )),
        )
        .children(
            listener
                .photo_failed
                .then(|| note(t.logo_error, l).align(rune::Align::Center)),
        )
        .child(field("listener-name", t.name, &listener.draft, l, |s| {
            &mut s.pages.listener.draft
        }))
        .child(l.home_label(t.set_goal, 18., 620., l.primary))
        .child(group(vec![
            field(
                "annual-goal",
                t.annual_plays,
                &listener.goal_draft,
                l,
                |s| &mut s.pages.listener.goal_draft,
            ),
            field(
                "annual-hours",
                t.annual_hours,
                &listener.hours_draft,
                l,
                |s| &mut s.pages.listener.hours_draft,
            ),
        ]))
        .child(
            l.preference_label(t.annual_distinct, 15., 550., l.primary)
                .w_full(),
        )
        .child(group(vec![
            field(
                "annual-tracks",
                t.tracks,
                &listener.distinct_draft[0],
                l,
                |s| &mut s.pages.listener.distinct_draft[0],
            ),
            field(
                "annual-artists",
                t.artists,
                &listener.distinct_draft[1],
                l,
                |s| &mut s.pages.listener.distinct_draft[1],
            ),
            field(
                "annual-albums",
                t.albums,
                &listener.distinct_draft[2],
                l,
                |s| &mut s.pages.listener.distinct_draft[2],
            ),
        ]))
        .child(note(if invalid { t.invalid_goal } else { t.goal_hint }, l))
        .child(
            action("save-listener", t.save, l)
                .disabled(invalid)
                .on_press(save),
        )
}

fn export(s: &mut State, tx: &mut Tx, width: f32, export: Export) {
    let Some(handle) = s.handle.clone() else {
        return;
    };
    s.pages.listener.cancel();
    s.pages.listener.busy = true;
    let revision = s.pages.listener.revision;
    let options = rune::SubtreeCaptureOptions::new().scale(EXPORT_WIDTH / width);
    tx.capture_subtree_with("share-card", options, move |s: &mut State, card, tx| {
        if s.pages.listener.revision != revision {
            return;
        }
        let finish = move |s: &mut State, outcome: Option<Outcome>| {
            if s.pages.listener.revision == revision {
                s.pages.listener.busy = false;
                s.pages.listener.outcome = outcome;
            }
        };
        let Ok(card) = card else {
            return finish(s, Some(Outcome::Failed));
        };
        match export {
            Export::Save => {
                let mut options = rune::FileDialogOptions::default().filter("PNG", &["png"]);
                options.file_name = Some("Girabrani.png".into());
                tx.pick_save_file(options, move |s: &mut State, result, _| {
                    let Ok(Some(file)) = result else {
                        return finish(s, result.is_err().then_some(Outcome::Failed));
                    };
                    std::thread::spawn(move || {
                        use std::io::Write;
                        let saved = card.to_png().ok().and_then(|png| {
                            let mut writer = file.writer().ok()?;
                            writer.write_all(&png).ok()?;
                            writer.flush().ok()
                        });
                        let outcome = saved.map_or(Outcome::Failed, |_| Outcome::Saved);
                        handle.update(move |s, _| finish(s, Some(outcome)));
                    });
                });
            }
            Export::Copy => {
                std::thread::spawn(move || {
                    let image = card.to_png().ok().and_then(rune::ClipboardImage::from_png);
                    handle.update(move |s, tx| {
                        let Some(image) = image else {
                            return finish(s, Some(Outcome::Failed));
                        };
                        let content = rune::ClipboardContent::default().with_image(image);
                        tx.copy_rich_then(content, move |s: &mut State, result, _| {
                            let outcome = result.map_or(Outcome::Failed, |_| Outcome::Copied);
                            finish(s, Some(outcome));
                        });
                    });
                });
            }
            #[cfg(any(target_os = "ios", target_os = "macos", target_os = "windows"))]
            Export::Share => {
                std::thread::spawn(move || {
                    let path = std::env::temp_dir().join("Girabrani.png");
                    let written = card.to_png().is_ok_and(|png| fs::write(&path, png).is_ok());
                    handle.update(move |s, tx| {
                        if !written {
                            return finish(s, Some(Outcome::Failed));
                        }
                        let share = rune::Share::new().file(path);
                        tx.share(share, "card-share", move |s: &mut State, result, _| {
                            finish(s, result.is_err().then_some(Outcome::Failed));
                        });
                    });
                });
            }
        }
    });
}

pub(super) enum CardHost {
    Inline,
    Page { height: f32 },
    Panel,
}

pub(super) fn card_panel_width(height: f32) -> f32 {
    // Fit the 4:5 preview inside the panel's 28-point margins.
    let side = ((height - 56.) * CARD[0] / CARD[1])
        .clamp(320., CARD[0])
        .floor();
    side + COLUMN_GAP + ACTION_COLUMN + 56.
}

pub(super) fn card_background(page: El, l: Layout) -> El {
    let top = l.background.mix(l.accent, if l.dark { 0.06 } else { 0.10 });
    let bottom = l
        .background
        .mix(if l.dark { Color::BLACK } else { Color::WHITE }, 0.72);
    page.linear_gradient(2.7, [(0., top), (0.55, l.background), (1., bottom)])
}

fn card_title(l: Layout, t: &Strings, size: f32) -> El {
    let height = EXPORT_WIDTH * CARD[1] / CARD[0];
    let format = format!("PNG · {EXPORT_WIDTH} × {height} px");
    col()
        .gap(4.)
        .child(l.home_label(t.card, size, 680., l.primary))
        .child(l.home_label(&format, 13., 500., l.secondary))
}

pub(super) fn card_header(l: Layout, t: &Strings) -> El {
    row()
        .w_full()
        .min_h(64.)
        .center_y()
        .px(18.)
        .gap(14.)
        .child(
            l.back_button(t)
                .key("page-back")
                .press_on_return()
                .on_press(State::leave),
        )
        .child(card_title(l, t, 19.).grow(1.).min_w(0.))
}

/// Derive the preview and its surrounding palette from a single ranking pass.
pub(super) fn card_page(
    s: &State,
    l: Layout,
    t: &Strings,
    width: f32,
    host: CardHost,
) -> (Layout, El) {
    let liquid = l.style == Style::Liquid;
    let panel = matches!(host, CardHost::Panel);
    let height = match host {
        CardHost::Page { height } => height,
        _ => 0.,
    };
    let column = ACTION_COLUMN * l.scale.max(1.);
    let landscape = height > 0. && height < width;
    let min_side = if landscape { 192. } else { 320. };
    let split = liquid && width >= min_side + COLUMN_GAP + column;
    let side = if split {
        let room = width - COLUMN_GAP - column;
        if landscape {
            room.min((height * CARD[0] / CARD[1]).floor().max(min_side))
        } else {
            room
        }
    } else {
        width
    }
    .min(CARD[0]);
    let replay = s.pages.listener.period.map(|p| replay::Summary::new(s, p));
    let songs = replay.as_ref().map_or_else(|| songs(s), |r| r.order());
    let l = match songs.first() {
        Some(&id) if liquid => l.song_sheet(s.cover_id(id)),
        _ => l,
    };
    let button = |key, symbol, name, kind| {
        let action = if !liquid {
            chip(key, symbol, name, l)
        } else if kind == Export::Save {
            l.primary_action(key, symbol, name).radius(26.)
        } else {
            let button = chip(
                key,
                symbol,
                name,
                Layout {
                    accent: l.primary,
                    ..l
                },
            )
            .w_full()
            .min_h(52.)
            .radius(26.)
            .fill(Color::TRANSPARENT);
            if l.glass {
                crate::lens::tinted(button, 26., l.accent.alpha(0.14))
            } else {
                button.fill(l.surface()).border(1., l.primary.alpha(0.14))
            }
        };
        action
            .disabled(s.pages.listener.busy)
            .on_press(move |s: &mut State, tx: &mut Tx| export(s, tx, side, kind))
    };
    let buttons = [
        #[cfg(any(target_os = "ios", target_os = "macos", target_os = "windows"))]
        button("card-share", &SHARE, t.share, Export::Share),
        button("card-save", &SAVE, t.save_image, Export::Save),
        button("card-copy", &COPY, t.copy_image, Export::Copy),
    ];
    let compact = !split && buttons.len() == 3 && height < 600.;
    let result = s.pages.listener.outcome.map(|outcome| match outcome {
        Outcome::Saved => t.image_saved,
        Outcome::Copied => t.copied,
        Outcome::Failed => t.image_failed,
    });
    let preview = card(s, l, t, side, &songs, replay.as_ref());
    let feedback = result.map(|text| note(text, l).align(rune::Align::Center));
    if !liquid {
        return (
            l,
            col()
                .w_full()
                .center()
                .gap(18.)
                .child(preview)
                .child(editor_buttons(l, side, buttons))
                .children(feedback),
        );
    }
    // Frame the preview outside the captured subtree.
    let preview = el()
        .w(side)
        .radius(24. * side / CARD[0])
        .shadow(
            10.,
            24.,
            Color::BLACK.alpha(if l.dark { 0.38 } else { 0.16 }),
        )
        .child(preview);
    let action_width = if split {
        (width - side - COLUMN_GAP).min(1.25 * column)
    } else {
        side
    };
    let actions = col()
        .w(action_width)
        .gap(12.)
        .children(panel.then(|| card_title(l, t, 22.).pb(16.)))
        .children(buttons)
        .children(feedback);
    let actions = if panel {
        col()
            .w(action_width)
            .min_h(side * CARD[1] / CARD[0])
            .center()
            .py(60.)
            .child(
                l.action(el().key("page-back"), &crate::settings::CLOSE)
                    .role("button")
                    .label(t.close)
                    .focusable(true)
                    .press_on_return()
                    .on_press(State::leave)
                    .pin(None, Some(0.), Some(0.), None),
            )
            .child(actions)
    } else {
        actions
    };
    let layout = if split {
        row().gap(COLUMN_GAP)
    } else {
        let gap = if compact { 16. } else { 32. };
        col().gap(gap).py(gap / 2.)
    };
    (
        l,
        layout
            .w_full()
            .min_h(height)
            .center()
            .child(preview)
            .child(actions),
    )
}

/// Lay out the entire 4:5 print at one scale, including its type.
fn card(
    s: &State,
    l: Layout,
    t: &Strings,
    width: f32,
    songs: &[usize],
    replay: Option<&replay::Summary>,
) -> El {
    let k = width / CARD[0];
    let l = Layout { scale: 1., ..l };
    let counts = replay.map_or(s.play_counts.items.as_slice(), |r| r.counts.as_slice());
    let artists = artists(s, songs, counts);
    let cover = songs.first().map(|&i| s.cover_id(i));
    // Use the same print colors in light and dark mode.
    let [hue, saturation] = s
        .settings
        .theme
        .or_else(|| cover.map(|id| art::palette(id).dominant_seed()))
        .unwrap_or([0, 0]);
    let tone = |lightness| Color::srgb(girabrani_themes::hsl(hue, saturation.min(82), lightness));
    let ink = Color::WHITE;
    let quiet = ink.alpha(0.78);
    let tint = tone(82);
    let label = |value: &str, size: f32, weight: f32, tint: Color| {
        l.home_label(value, size * k, weight, tint).truncate()
    };
    let line = |picture: El, title: &str, detail: &str| {
        let mut names = col()
            .w(0.)
            .grow(1.)
            .min_w(0.)
            .gap(1. * k)
            .child(label(title, 16., 660., ink));
        if !detail.is_empty() {
            names = names.child(label(detail, 13., 460., quiet));
        }
        row()
            .w_full()
            .h(40. * k)
            .gap(10. * k)
            .center_y()
            .child(picture)
            .child(names)
    };
    let picture = |round: bool| {
        el().size(38. * k, 38. * k)
            .clip_rounded(if round { 19. * k } else { 7. * k })
    };
    let column = |title: &str, lines: Vec<El>| {
        col()
            .w(0.)
            .grow(1.)
            .min_w(0.)
            .gap(6. * k)
            .child(label(title, 16., 700., tint))
            .children(lines)
    };
    let top = row()
        .w_full()
        .gap(20. * k)
        .children((!songs.is_empty()).then(|| {
            column(
                t.top_songs_card,
                songs
                    .iter()
                    .take(TOP)
                    .map(|&i| {
                        line(
                            picture(false).pixels(art::sleeve(s.cover_id(i))),
                            &s.catalog.tracks()[i].title,
                            s.playback_credit(i),
                        )
                    })
                    .collect(),
            )
        }))
        .children((!artists.is_empty()).then(|| {
            column(
                t.top_artists_card,
                artists
                    .iter()
                    .take(TOP)
                    .map(|&(credit, name, plays)| {
                        line(
                            picture(true).pixels(art::portrait(credit)),
                            name,
                            &format!("{plays} {}", t.plays_count[usize::from(plays != 1)]),
                        )
                    })
                    .collect(),
            )
        }));
    let heard = s.listening.days();
    let activity = if let Some(summary) = replay {
        Some(summary.banner(l, t, k, tint, quiet))
    } else if heard.is_empty() {
        // Imported play counts can have rankings without any dated plays.
        let rows = songs.len().min(TOP);
        let side = (320. - 46. * rows.saturating_sub(1) as f32) * k;
        cover.map(|id| l.waiting_record(id, side))
    } else {
        let (columns, gap) = (26, 3. * k);
        let side = (432. * k + gap) / columns as f32 - gap;
        Some(squares(
            heard,
            today(),
            columns,
            [side, gap],
            [ink.alpha(0.10), tint],
            None,
        ))
    };
    let values = if let Some(summary) = replay {
        summary.figures(t)
    } else {
        let [plays, _, time, current, longest] = figures(s, t);
        if heard.is_empty() {
            vec![plays]
        } else {
            vec![plays, time, current, longest]
        }
    };
    let metric = |(value, name): &(String, &str), size: f32| {
        col()
            .min_w(0.)
            .child(label(value, size, 740., ink))
            .child(label(name, 13., 500., quiet))
    };
    let totals = row()
        .w(286. * k)
        .gap(18. * k)
        .child(
            metric(&values[0], if values[0].0.len() > 5 { 22. } else { 32. })
                .shrink()
                .self_end(),
        )
        .children(values.get(1).map(|time| {
            let size = if time.0.len() > 11 { 20. } else { 25. };
            metric(time, size).shrink().self_end()
        }));
    let identity = row()
        .w(280. * k)
        .gap(12. * k)
        .center_y()
        .child(s.pages.listener.avatar(42. * k, tint))
        .child(
            label(s.pages.listener.name(t), 22., 700., ink)
                .shrink()
                .min_w(0.),
        );
    let brand = row()
        .gap(6. * k)
        .center_y()
        .child(rune::icon(&crate::look::welcome::MARK, 22. * k).color(tint))
        .child(label("Girabrani", 16., 720., ink));
    let footer = row()
        .w_full()
        .center_y()
        .gap(16. * k)
        .children(
            values
                .iter()
                .skip(2)
                .map(|value| metric(value, 17.).grow(1.)),
        )
        .child(brand);
    let header = col().w_full().gap(12. * k).child(identity).child(totals);
    col()
        .key("share-card")
        .role("img")
        .label(t.card)
        .size(width, CARD[1] * k)
        .clip_rounded(24. * k)
        .gradient(tone(22), tone(7))
        .px(24. * k)
        .py(20. * k)
        .children(
            cover
                .filter(|_| l.show_vinyl && (replay.is_some() || !heard.is_empty()))
                .map(|id| {
                    l.small_disc(id, 172. * k)
                        .absolute(328. * k, -45. * k)
                        .inert()
                }),
        )
        .child(header)
        .child(col().grow(1.).w_full().center().children(activity))
        .child(top)
        .child(el().w_full().h(k).my(12. * k).fill(ink.alpha(0.16)))
        .child(footer)
}

#[cfg(feature = "capture")]
pub(crate) fn preview(s: &mut State, route: &str) {
    s.pages.listener.name = "Commander Chara".into();
    s.pages.listener.hours = 60;
    s.pages.listener.distinct = [20, 10, 8];
    s.pages.listener.goal = 1000;
    if matches!(route, "replay" | "replay-year" | "held-replay") {
        s.pages.listener.period = Some(replay::Period::at(today(), route == "replay"));
    }
    for (i, plays) in [41, 96, 28, 73, 12, 60, 35, 9].into_iter().enumerate() {
        s.play_counts[i] = plays;
    }
    let today = today();
    let days = (0..360).rev().filter_map(|ago: i32| {
        let noise = (ago as u32 + 7).wrapping_mul(2_654_435_761) >> 27;
        let heavy = weekday(today - ago) > 3;
        (ago < 12 || noise > if heavy { 9 } else { 17 })
            .then_some(1 + noise / 12 + u32::from(heavy))
            .map(|plays| (today - ago, plays, plays * 214_000))
    });
    s.listening.restore(days.collect());
    let rows = s
        .listening
        .days()
        .iter()
        .map(|d| (d.date, d.date.rem_euclid(8) as usize, d.plays))
        .collect();
    s.listening.restore_recordings(rows, 8);
    // Every dated play is also one of the total.
    let dated: u32 = s.listening.days().iter().map(|day| day.plays).sum();
    s.play_counts[1] += dated.saturating_sub(354);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{album_runtime, tap};

    #[test]
    fn annual_plays_include_leap_day_and_stop_at_today() {
        let jan_1 = 19_723; // 2024
        let mut heard = crate::listening::Listening::default();
        assert_eq!(year_to_date(heard.days(), jan_1), (2024, 0));
        heard.restore(vec![
            (jan_1 - 1, 99, 0),
            (jan_1, 3, 0),
            (jan_1 + 59, 7, 0),
            (jan_1 + 365, 2, 0),
            (jan_1 + 366, 1, 0),
        ]);
        assert_eq!(year_to_date(heard.days(), jan_1 + 59), (2024, 10));
        assert_eq!(year_to_date(heard.days(), jan_1 + 365), (2024, 12));
        assert_eq!(year_to_date(heard.days(), jan_1 + 366), (2025, 1));
    }

    #[test]
    fn annual_goal_is_optional_and_requires_whole_plays() {
        assert_eq!(parse_goal("  "), Some(0));
        assert_eq!(parse_goal(" 125 "), Some(125));
        for invalid in ["0", "-1", "1.5", "ten", "4294967296"] {
            assert_eq!(parse_goal(invalid), None);
        }
    }

    #[test]
    fn a_goal_can_be_set_before_the_first_play_and_removed() {
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            let mut rt = album_runtime(390., 900., 1.);
            rt.update(move |s, tx| {
                s.style = style;
                s.show(Route::Stats, tx);
            });
            rt.frame(0.016);
            rt.update(|_, tx| tx.scroll_center_in("page-body", "set-goal"));
            rt.frame(0.016);
            tap(&mut rt, "set-goal");
            rt.update(|s, _| {
                s.pages.listener.goal_draft = TextEdit::new("500");
                s.pages.listener.hours_draft = TextEdit::new("70");
                s.pages.listener.distinct_draft = [10, 7, 5].map(|n| TextEdit::new(n.to_string()));
                s.listening.played(2);
                s.listening.played(2);
                assert_eq!(discoveries(s, today()), [1, 1, 1]);
            });
            rt.frame(0.016);
            tap(&mut rt, "save-listener");
            assert!(rt.find("annual-progress").is_some());
            let mut data = Snapshot::default();
            rt.state.pages.listener.save(&mut data);
            assert_eq!(Listener::load(None, &data).goal, 500);
            assert_eq!(Listener::load(None, &data).hours, 70);
            assert_eq!(Listener::load(None, &data).distinct, [10, 7, 5]);
            rt.update(|_, tx| tx.scroll_center_in("page-body", "edit-listener"));
            rt.frame(0.016);
            tap(&mut rt, "edit-listener");
            assert_eq!(rt.state.pages.listener.goal_draft.text, "500");
            assert_eq!(rt.state.pages.listener.hours_draft.text, "70");
            rt.update(|s, _| {
                s.pages.listener.goal_draft = TextEdit::default();
                s.pages.listener.hours_draft = TextEdit::default();
                s.pages.listener.distinct_draft = Default::default();
            });
            rt.frame(0.016);
            tap(&mut rt, "save-listener");
            assert!(rt.find("set-goal").is_some());
            assert_eq!(rt.state.pages.listener.goal, 0);
        }
    }

    #[test]
    fn the_profile_ranks_songs_and_artists_and_opens_the_card_and_the_editor() {
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            for width in [390., 1280.] {
                let mut rt = album_runtime(width, 900., 1.);
                rt.update(move |s, tx| {
                    s.style = style;
                    s.play_counts[2] = 9;
                    s.play_counts[4] = 3;
                    s.listening.played(2);
                    s.show(Route::Stats, tx);
                });
                rt.frame(0.016);
                assert_eq!(songs(&rt.state), [2, 4]);
                let ranked = artists(&rt.state, &[2, 4], &rt.state.play_counts.items);
                assert_eq!(ranked[0].1, rt.state.catalog.artist(2));
                assert_eq!(ranked.iter().map(|artist| artist.2).sum::<u64>(), 12);
                tap(&mut rt, "share-listening");
                assert!(rt.find("share-card").is_some());
                tap(&mut rt, "page-back");
                tap(&mut rt, "edit-listener");
                rt.update(|s, _| s.pages.listener.draft = TextEdit::new("  Chara "));
                rt.frame(0.016);
                tap(&mut rt, "save-listener");
                assert_eq!(rt.state.pages.current(), Some(Route::Stats));
                let mut data = Snapshot::default();
                rt.state.pages.listener.save(&mut data);
                assert_eq!(Listener::load(None, &data).name, "Chara");
                rt.update(|_, tx| tx.scroll_center_in("page-body", "activity-2"));
                rt.frame(0.016);
                tap(&mut rt, "activity-2");
                assert!(rt.state.pages.listener.chart == Chart::Total);
            }
        }
    }

    #[test]
    fn a_square_shows_what_was_heard_that_day() {
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            let mut rt = album_runtime(390., 900., 1.);
            rt.update(move |s, tx| {
                s.style = style;
                s.play_counts[2] = 90;
                let now = today();
                s.listening
                    .restore((0..90).rev().map(|ago| (now - ago, 1, 0)).collect());
                let songs = (0..90).map(|ago| (now - ago, 2, 1)).collect();
                s.listening.restore_recordings(songs, 8);
                s.show(Route::Stats, tx);
            });
            rt.frame(0.016);
            assert!(rt.find("activity-day").is_some());
            rt.update(|_, tx| tx.scroll_center_in("page-body", "activity-chart"));
            rt.frame(0.016);
            tap(&mut rt, "activity-chart");
            let day = rt.state.pages.listener.day.expect("a square was tapped");
            assert!(day < today());
            assert!(rt.find("day-song-2").is_some());
            tap(&mut rt, "day-after");
            assert_eq!(rt.state.pages.listener.day, Some(day + 1));
            tap(&mut rt, "day-before");
            assert_eq!(rt.state.pages.listener.day, Some(day));
        }
    }

    #[test]
    fn clearing_the_history_empties_the_profile() {
        let mut rt = album_runtime(1280., 900., 1.);
        rt.update(|s, tx| {
            s.play_counts[2] = 9;
            s.listening.played(2);
            s.show(Route::Stats, tx);
        });
        rt.frame(0.016);
        for key in ["clear-plays", "confirm-clear-plays"] {
            rt.update(move |_, tx| tx.scroll_center_in("page-body", key));
            rt.frame(0.016);
            tap(&mut rt, key);
        }
        assert_eq!(total(&rt.state), 0);
        assert!(rt.state.listening.days().is_empty());
        assert!(rt.find("clear-plays").is_none());
    }

    #[test]
    fn weeks_start_on_monday() {
        // 25 December 2026 is a Friday.
        let date = 20_812;
        let day = calendar(date);
        assert_eq!((day.year, day.month, day.day), (2026, 12, 25));
        assert_eq!(weekday(date), 4);
    }
}

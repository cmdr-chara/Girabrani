//! Which sections Home shows, and in what order.
use super::{Layout, State, strings::Strings};
use rune::{El, Icon, Phase, Tx, el, icon, row};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Section {
    Recent,
    Albums,
    Playlists,
    Artists,
    ForYou,
    Listening,
    Explore,
    Pinned,
    Favorites,
    Frequent,
}

const COUNT: usize = 10;
const DEFAULT: [Section; COUNT] = [
    Section::Recent,
    Section::Albums,
    Section::Playlists,
    Section::Artists,
    Section::ForYou,
    Section::Listening,
    Section::Explore,
    Section::Pinned,
    Section::Favorites,
    Section::Frequent,
];

pub(super) const GRIP: Icon = Icon {
    name: "home-grip",
    view: 24.,
    body: r#"<path stroke="currentColor" stroke-width="2" stroke-linecap="round" d="M5 9.5h14M5 14.5h14"/>"#,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct HomeOrder {
    order: [Section; COUNT],
    /// Sections without a preference of their own in `Settings`.
    hidden: [bool; COUNT],
}

impl Default for HomeOrder {
    fn default() -> Self {
        Self {
            order: DEFAULT,
            hidden: [false; COUNT],
        }
    }
}

impl HomeOrder {
    pub fn sections(&self) -> [Section; COUNT] {
        self.order
    }

    pub fn is_default(&self) -> bool {
        self.order == DEFAULT
    }

    fn shift(&mut self, section: Section, to: usize) {
        let from = self.order.iter().position(|&s| s == section).unwrap();
        let to = to.min(COUNT - 1);
        if from < to {
            self.order[from..=to].rotate_left(1);
        } else {
            self.order[to..=from].rotate_right(1);
        }
    }

    /// Places start at one, so that zero can mean a save from before Home had an order.
    pub fn save(&self) -> Vec<(String, usize)> {
        let places = self
            .order
            .iter()
            .enumerate()
            .map(|(place, &s)| (format!("home_place_{}", s as usize), place + 1));
        let hidden = DEFAULT.iter().map(|&s| {
            (
                format!("home_hidden_{}", s as usize),
                self.hidden[s as usize] as usize,
            )
        });
        places.chain(hidden).collect()
    }

    pub fn keys() -> impl Iterator<Item = String> {
        Self::default().save().into_iter().map(|(key, _)| key)
    }

    pub fn restore(get: impl Fn(&str) -> usize, hide_discover: bool) -> Self {
        let place = |s: Section| get(&format!("home_place_{}", s as usize));
        let mut home = Self::default();
        if DEFAULT.iter().all(|&s| place(s) == 0) {
            // Explore used to cover these two as well.
            home.hidden[Section::Albums as usize] = hide_discover;
            home.hidden[Section::Artists as usize] = hide_discover;
            return home;
        }
        home.order.sort_by_key(|&s| place(s));
        for s in DEFAULT {
            home.hidden[s as usize] = get(&format!("home_hidden_{}", s as usize)) == 1;
        }
        home
    }
}

impl State {
    pub(super) fn hides_home(&self, section: Section) -> bool {
        let p = &self.settings;
        match section {
            Section::Recent => p.hide_recent,
            Section::Playlists => p.hide_lists,
            Section::Explore => p.hide_discover,
            Section::Favorites => p.hide_saved,
            Section::Frequent => p.hide_frequent,
            _ => p.home.hidden[section as usize],
        }
    }

    #[cfg(feature = "capture")]
    pub(super) fn arrange_home_scene(&mut self, moving: bool) {
        self.tab = crate::Tab::Home;
        self.favorites[1] = true;
        self.favorites[3] = true;
        self.settings.home.shift(Section::Favorites, 0);
        self.settings.home.shift(Section::Artists, 1);
        self.settings.home.hidden[Section::Listening as usize] = true;
        self.home_drag = moving.then_some(Section::Artists);
    }

    fn toggle_home(&mut self, section: Section) {
        let p = &mut self.settings;
        *match section {
            Section::Recent => &mut p.hide_recent,
            Section::Playlists => &mut p.hide_lists,
            Section::Explore => &mut p.hide_discover,
            Section::Favorites => &mut p.hide_saved,
            Section::Frequent => &mut p.hide_frequent,
            _ => &mut p.home.hidden[section as usize],
        } ^= true;
        self.save_settings();
    }
}

fn describe(section: Section, t: &Strings) -> (&'static str, &'static str) {
    match section {
        Section::Recent => ("recent", t.recent),
        Section::Albums => ("albums", t.new_albums),
        Section::Playlists => ("lists", t.playlists),
        Section::Artists => ("artists", t.artists),
        Section::ForYou => ("for-you", t.for_you),
        Section::Listening => ("listening", t.listening),
        Section::Explore => ("explore", t.explore),
        Section::Pinned => ("pinned", t.pinned),
        Section::Favorites => ("favorites", t.favorites),
        Section::Frequent => ("frequent", t.frequent),
    }
}

pub(super) fn editor(s: &State, l: Layout, t: &Strings) -> El {
    // One row and its divider.
    let height = (20. + 24. * l.scale).max(56.) + 1.;
    let rows = s
        .settings
        .home
        .order
        .iter()
        .enumerate()
        .map(|(at, &section)| {
            let (name, title) = describe(section, t);
            let shown = !s.hides_home(section);
            let key = format!("show-{name}");
            let switch = l
                .holds_knob(super::settings::entry(&key, title, l), &key)
                .role("switch")
                .checked(shown)
                .on_press(move |s: &mut State| s.toggle_home(section))
                .child(l.switch(&key, shown));
            let grip = el()
                .key(format!("move-{name}"))
                .size(48., 48.)
                .center()
                .radius(14.)
                .role("slider")
                .label(format!("{} · {title}", t.reorder))
                .a11y_value(format!("{}/{COUNT}", at + 1))
                // The first place is the highest value, so the up arrow moves a section up.
                .range_value((COUNT - at) as f64, 1., COUNT as f64)
                .range_step(1.)
                .focusable(true)
                .focus_ring(2., -2., l.accent)
                .focus_ring_radius(14.)
                .hover_fill(l.primary.alpha(0.06))
                .on_step(move |s: &mut State, step: i32, tx: &mut Tx| {
                    tx.animated();
                    s.settings
                        .home
                        .shift(section, at.saturating_add_signed(-step as isize));
                    s.save_settings();
                })
                .on_set_value(move |s: &mut State, value, _| {
                    let value = value.round().clamp(1., COUNT as f64) as usize;
                    s.settings.home.shift(section, COUNT - value);
                    s.save_settings();
                })
                .touch_drags_at_once()
                .on_drag(move |s: &mut State, drag, tx| {
                    if drag.phase == Phase::Down {
                        drag.data = at as f32;
                        s.home_drag = Some(section);
                    }
                    let place = if drag.cancelled() {
                        drag.data
                    } else {
                        (drag.data + drag.dy / height).round().max(0.)
                    } as usize;
                    if s.settings.home.order.get(place) != Some(&section) {
                        tx.animated();
                        s.settings.home.shift(section, place);
                    }
                    if drag.phase == Phase::Up {
                        s.home_drag = None;
                        s.save_settings();
                    }
                })
                .child(icon(&GRIP, 22.).color(l.secondary));
            let held = s.home_drag == Some(section);
            row()
                .key(format!("home-row-{name}"))
                .w_full()
                .center_y()
                .pl(4.)
                .motion(rune::Spring::new(0.28, 0.))
                .fill(l.accent.alpha(if held { 0.12 } else { 0. }))
                .child(grip)
                .child(el().grow(1.).min_w(0.).child(switch))
        });
    l.preference_group(rows.collect(), 52.)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{pages::Route, view};
    use rune::TouchPhase;

    #[test]
    fn sections_move_by_drag_and_keep_their_place_after_a_restart() {
        let mut state = State {
            library_ready: true,
            ..State::default()
        };
        state.catalog = girabrani_library::Catalog::album();
        let mut rt = rune::Runtime::new(state, view, (430., 900.), rune::Env::default());
        rt.update(|s, tx| s.show(Route::Home, tx));
        let settle = |rt: &mut rune::Runtime<State>| {
            for _ in 0..60 {
                rt.frame(0.016);
            }
        };
        settle(&mut rt);
        let (x, y) = rt.find("move-explore").unwrap();
        let above = rt.find("move-artists").unwrap().1;
        rt.touch(1, TouchPhase::Started, x, y, 0.);
        for step in 1..=10 {
            let at = y + (above - y) * step as f32 / 10.;
            rt.touch(1, TouchPhase::Moved, x, at, 0.02 * f64::from(step));
            rt.frame(0.016);
        }
        rt.touch(1, TouchPhase::Ended, x, above, 0.3);
        settle(&mut rt);
        assert_eq!(rt.state.settings.home.sections()[3], Section::Explore);
        assert_eq!(rt.state.settings.home.sections()[4], Section::Artists);
        assert!(rt.state.home_drag.is_none());
        rt.update(|_, tx| tx.focus("move-explore", true));
        rt.frame(0.016);
        for (key, place) in [(rune::Key::Up, 2), (rune::Key::Down, 3)] {
            rt.key(rune::KeyEvent {
                key,
                mods: Default::default(),
            });
            settle(&mut rt);
            assert_eq!(rt.state.settings.home.sections()[place], Section::Explore);
        }
        let (x, y) = rt.find("show-albums").unwrap();
        rt.touch(2, TouchPhase::Started, x, y, 2.);
        rt.touch(2, TouchPhase::Ended, x, y, 2.05);
        settle(&mut rt);
        assert!(rt.state.hides_home(Section::Albums));
        let mut restored = State::default();
        restored.restore(&rt.state.snapshot());
        assert_eq!(restored.settings.home, rt.state.settings.home);
    }

    #[test]
    fn older_saves_keep_what_explore_used_to_hide() {
        let home = HomeOrder::restore(|_| 0, true);
        assert!(home.is_default());
        assert!(home.hidden[Section::Albums as usize] && home.hidden[Section::Artists as usize]);
        assert_eq!(HomeOrder::restore(|_| 0, false), HomeOrder::default());
    }
}

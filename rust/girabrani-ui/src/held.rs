//! Long press or secondary click on a song, artist or collection: the item lifts, a menu opens
//! beside it, and albums and playlists play a short preview.
mod preview;

use super::{
    Layout, State, Style, art,
    controls::PLAY,
    library::{self, ALBUM, ARTIST, Page},
    look::{EDIT, PIN, SHUFFLE},
    navigation::DockLayout,
    pages::{ADD, MORE, Route},
    player::{HEART, LIST},
    strings::Strings,
};
use rune::{
    Color, Curve, Drag, Easing, El, Haptic, Icon, ImpactStrength, Phase, Picked, Spring,
    Transition, Tx, WakeKey, col, el, icon, row,
};
use std::time::Duration;

pub(super) const NEXT_UP: Icon = Icon {
    name: "held-next",
    view: 24.,
    body: r#"<path d="M4 7h9M4 12h9M4 17h5" fill="none" stroke="currentColor" stroke-linecap="round" stroke-width="2"/><path d="m15 12 6 3.5-6 3.5Z" fill="currentColor"/>"#,
};
pub(super) const TRASH: Icon = Icon {
    name: "held-delete",
    view: 24.,
    body: r#"<path d="M4 6.5h16M9.5 6V4h5v2M6.5 7l.8 13h9.4l.8-13M10.2 10.5v6M13.8 10.5v6" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.8"/>"#,
};
const LESS: Icon = Icon {
    name: "suggest-less",
    view: 24.,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><circle cx="12" cy="12" r="9"/><path d="M8 12h8"/></g>"#,
};
/// Travel before a held finger starts choosing, so a small tremor picks nothing.
const SLOP: f32 = 12.;
const PAD: f32 = 6.;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Target {
    Track(usize),
    Album(usize),
    Artist(&'static str),
    List(usize),
    Replay([Option<usize>; 5]),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Action {
    Play,
    Radio,
    SuggestLess,
    Shuffle,
    Next,
    Enqueue,
    Favorite,
    AddTo,
    Album,
    Artist,
    Pin,
    Customize,
    Edit,
    Delete,
    Details,
}

/// The menu on screen and the preview playing in it.
struct Open {
    target: Target,
    /// Where the item is, in window points.
    rect: [f32; 4],
    /// The pointer that asked for the menu, when it was a secondary click.
    at: Option<[f32; 2]>,
    /// The finger that opened the menu is still down.
    held: bool,
    choice: Option<Choice>,
    dragging: Option<rune::Live<[f32; 2]>>,
    preview: Option<preview::Preview>,
}

#[derive(Default)]
pub(super) struct Held {
    open: Option<Open>,
    muted: bool,
    /// Previewed songs whose late playback reports must not reach the player.
    echo: Vec<usize>,
    /// When the press now down becomes a hold.
    pressed: Option<f64>,
}

impl Held {
    pub(super) fn is_open(&self) -> bool {
        self.open.is_some()
    }
}

const WAKE: WakeKey = WakeKey::new(3);
const HOLD: Duration = Duration::from_millis(500);

fn pressing(s: &mut State, pressing: bool, tx: &mut Tx) {
    s.held.pressed = pressing.then(|| tx.clock() + HOLD.as_secs_f64());
    if let Some(due) = s.held.pressed {
        tx.wake_at_key(WAKE, due);
    }
}

/// Lets `item` open its menu. The item keeps its own tap.
pub(super) fn holds(item: El, target: Target) -> El {
    item.data(target)
        .long_press_delay(HOLD)
        .on_pressing_change(pressing)
        .on_long_press_drag(move |s: &mut State, drag: &mut Drag, tx| {
            let [x, y] = drag.window;
            match drag.phase {
                Phase::Down => {
                    let rect = [x - drag.x, y - drag.y, drag.w, drag.h];
                    s.hold(target, rect, None, tx);
                }
                Phase::Move if drag.dx.hypot(drag.dy) > SLOP => {
                    let moving = s
                        .held
                        .open
                        .as_ref()
                        .is_some_and(|open| open.dragging.is_some());
                    if let Some(open) = &mut s.held.open {
                        open.dragging
                            .get_or_insert_with(|| rune::Live::new([x, y]))
                            .snap([x, y]);
                    }
                    tx.element_at_in("held", x, y, move |s: &mut State, picked, tx| {
                        let choice = picked.and_then(|p| p.data::<Choice>().copied());
                        if moving
                            && s.held
                                .open
                                .as_ref()
                                .is_some_and(|open| open.choice == choice)
                        {
                            tx.live_only();
                        } else {
                            s.choose(choice, tx);
                        }
                    });
                }
                Phase::Move => {
                    s.choose(None, tx);
                    if let Some(open) = &mut s.held.open {
                        open.dragging = None;
                    }
                }
                Phase::Up => {
                    if drag.cancelled() {
                        s.release(true);
                    } else if drag.dx.hypot(drag.dy) > SLOP {
                        // Recheck the lift position, even if the last move was over a target.
                        tx.element_at_in("held", x, y, |s: &mut State, picked, tx| {
                            match picked.and_then(|p| p.data::<Choice>().copied()) {
                                Some(Choice::Row(at)) => s.pick(at, tx),
                                Some(position) => s.drop_track(position, tx),
                                None => s.release(true),
                            }
                        });
                    } else if let Some(open) = &mut s.held.open {
                        open.held = false;
                        open.dragging = None;
                        open.choice = None;
                    }
                }
            }
        })
        .on_secondary_press(move |_: &mut State, press, tx| {
            let at = [press.x, press.y];
            tx.elements_at(
                at[0],
                at[1],
                move |s: &mut State, picks: Vec<Picked>, tx| {
                    let item = picks
                        .iter()
                        .rfind(|p| p.data::<Target>() == Some(&target))
                        .map_or([at[0], at[1], 0., 0.], Picked::rect);
                    s.hold(target, item, Some(at), tx);
                    if let Some(open) = &mut s.held.open {
                        open.held = false;
                    }
                },
            );
        })
}

/// Chains [`holds`] onto an element.
pub(super) trait Holds {
    fn holds(self, target: Option<Target>) -> Self;
    /// For song rows and standalone tiles. Carousels keep horizontal
    /// pointer drags for scrolling, even if the sidebar is collapsed.
    fn draggable_track(self, id: usize) -> Self;
}

impl Holds for El {
    fn draggable_track(self, id: usize) -> Self {
        let item = holds(self, Target::Track(id));
        #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
        let item = crate::desktop::playlist_drop::source(item, id);
        item
    }

    fn holds(self, target: Option<Target>) -> Self {
        match target {
            Some(target) => holds(self, target),
            None => self,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Choice {
    Row(usize),
    Next,
    Last,
}

impl Target {
    pub fn of(page: Page) -> Option<Self> {
        match page {
            Page::Album => Some(Self::Album(0)),
            Page::Release(i) => Some(Self::Album(i)),
            Page::Artist(name) => Some(Self::Artist(name)),
            _ => None,
        }
    }

    fn tracks(self, s: &State) -> Vec<usize> {
        match self {
            Self::Track(i) => vec![i],
            Self::Replay(ids) => ids.into_iter().flatten().collect(),
            Self::Album(i) => {
                let mut ids = if girabrani_library::local_count() > 0 {
                    art::release_tracks(i).to_vec()
                } else {
                    s.library_ids().collect()
                };
                ids.retain(|&i| s.visible_in_library(i));
                library::sort_album(&mut ids);
                ids
            }
            Self::Artist(name) => {
                let mut ids = s.matching_tracks("");
                ids.retain(|&i| s.catalog.artist(i) == name);
                ids
            }
            Self::List(i) => s
                .pages
                .lists
                .get(i)
                .map(|list| s.playlist_ids(list))
                .unwrap_or_default(),
        }
    }

    fn page(self) -> Option<Page> {
        match self {
            Self::Album(_) if girabrani_library::local_count() == 0 => Some(Page::Album),
            Self::Album(i) => Some(Page::Release(
                art::release_tracks(i).first().copied().unwrap_or(i),
            )),
            Self::Artist(name) => Some(Page::Artist(name)),
            _ => None,
        }
    }

    fn open(self, s: &mut State, tx: &mut Tx) {
        match self {
            Self::Track(i) => s.show(Route::Track(i), tx),
            Self::Album(i) => s.open_album(i, tx),
            Self::Artist(name) => Page::Artist(name).open(s, tx),
            Self::List(i) => s.show(Route::List(i), tx),
            Self::Replay(_) => s.show(Route::Stats, tx),
        }
    }

    fn cover<'a>(self, s: &State) -> Option<&'a rune::Pixels> {
        match self {
            Self::Track(i) => Some(art::large(s.cover_id(i))),
            Self::Album(i) => Some(art::large(s.release_cover(i))),
            Self::Artist(name) => {
                let credit = s.catalog.artists().position(|artist| artist == name)?;
                Some(art::portrait(credit))
            }
            Self::List(_) | Self::Replay(_) => {
                let first = *self.tracks(s).first()?;
                Some(art::large(s.cover_id(first)))
            }
        }
    }

    /// The title and the line under it.
    fn names(self, s: &State, t: &Strings) -> (String, String) {
        match self {
            Self::Track(i) => (
                s.catalog.tracks()[i].title.clone(),
                s.track_credit(i).to_string(),
            ),
            Self::Album(i) => {
                let key = library::album_key(i);
                let credit = library::album_credit(key, s, &self.tracks(s), t);
                (key.title.to_string(), credit.to_string())
            }
            Self::Artist(name) => (t.artist_name(name).to_string(), t.artist.to_string()),
            Self::Replay(_) => ("Replay".into(), t.most_songs.into()),
            Self::List(i) => (
                s.pages.lists[i].name.clone(),
                library::song_count(self.tracks(s).len(), t).to_string(),
            ),
        }
    }

    /// The menu's groups, a divider between each.
    fn groups(self, s: &State) -> Vec<Vec<Action>> {
        use Action::*;
        let current = matches!(self, Self::Track(i) if s.player.has_session && i == s.selected);
        match self {
            Self::Track(i) => {
                let mut groups = Vec::new();
                if !current {
                    groups.push(vec![Play, Next, Enqueue]);
                }
                let mut actions = vec![Favorite, AddTo, Radio];
                if !matches!(s.catalog.artist(i).trim(), "" | "—") {
                    actions.push(SuggestLess);
                }
                groups.push(actions);
                groups.push(vec![Album, Artist, Details]);
                groups
            }
            Self::Album(_) => vec![
                vec![Play, Shuffle, Next, Enqueue],
                vec![AddTo, Pin, Customize],
            ],
            Self::Artist(_) => vec![vec![Play, Shuffle, Enqueue], vec![AddTo, Pin, Customize]],
            Self::Replay(_) => vec![vec![Play, Shuffle, Next, Enqueue], vec![AddTo]],
            Self::List(_) => vec![
                vec![Play, Shuffle, Next, Enqueue],
                vec![AddTo, Customize, Edit],
                vec![Delete],
            ],
        }
    }
}

impl Action {
    fn key(self) -> String {
        format!("held-{self:?}").to_lowercase()
    }

    fn label(
        self,
        s: &State,
        target: Target,
        t: &'static Strings,
    ) -> (&'static str, &'static Icon) {
        let pinned = || {
            target
                .page()
                .is_some_and(|page| s.pages.pinned_collections.contains(&page))
        };
        match self {
            Self::Play => (t.play, &PLAY),
            Self::Radio => (t.start_radio, &crate::radio::ICON),
            Self::SuggestLess if matches!(target, Target::Track(i) if !s.suggest(i)) => {
                (t.suggest_again, &ADD)
            }
            Self::SuggestLess => (t.suggest_less, &LESS),
            Self::Shuffle => (t.shuffle, &SHUFFLE),
            Self::Next => (t.next_up, &NEXT_UP),
            Self::Enqueue => (t.enqueue, &LIST),
            Self::Favorite if matches!(target, Target::Track(i) if s.favorites[i]) => {
                (t.unfavorite, &super::player::HEART_FILLED)
            }
            Self::Favorite => (t.favorite, &HEART),
            Self::AddTo => (t.add_to, &ADD),
            Self::Album => (t.go_album, &ALBUM),
            Self::Artist => (t.go_artist, &ARTIST),
            Self::Pin if pinned() => (t.unpin, &PIN),
            Self::Pin => (t.pin, &PIN),
            Self::Customize => (t.customize, &super::look::PALETTE),
            Self::Edit => (t.edit, &EDIT),
            Self::Delete => (t.delete, &TRASH),
            Self::Details => (t.more, &MORE),
        }
    }
}

impl State {
    pub(super) fn preview_replay(&mut self, target: Target, tx: &mut Tx) {
        self.hold(target, [0.; 4], None, tx);
        if let Some(open) = &mut self.held.open {
            open.held = false;
        }
    }

    fn hold(&mut self, target: Target, rect: [f32; 4], at: Option<[f32; 2]>, tx: &mut Tx) {
        self.release(true);
        tx.blur();
        tx.haptic(Haptic::Impact(ImpactStrength::Medium));
        let preview = preview::Preview::new(self, target, tx);
        self.held.open = Some(Open {
            target,
            rect,
            at,
            held: true,
            choice: None,
            dragging: None,
            preview,
        });
    }

    fn choose(&mut self, choice: Option<Choice>, tx: &mut Tx) {
        if let Some(open) = &mut self.held.open
            && open.choice != choice
        {
            open.choice = choice;
            if choice.is_some() {
                tx.haptic(Haptic::Selection);
            }
        }
    }

    fn drop_track(&mut self, position: Choice, tx: &mut Tx) {
        let target = self.held.open.as_ref().map(|open| open.target);
        self.release(true);
        if let Some(Target::Track(i)) = target
            && self.player.has_session
            && i != self.selected
            && i < self.catalog.tracks().len()
        {
            self.place_in_queue(&[i], position == Choice::Last);
            tx.haptic(Haptic::Impact(ImpactStrength::Light));
        }
    }

    /// Closes the menu. `resume` gives the player back what the preview interrupted.
    fn release(&mut self, resume: bool) {
        if let Some(open) = self.held.open.take()
            && let Some(preview) = open.preview
        {
            preview.finish(self, resume);
        }
    }

    fn pick(&mut self, choice: usize, tx: &mut Tx) {
        let Some(target) = self.held.open.as_ref().map(|open| open.target) else {
            return;
        };
        let Some(&action) = target.groups(self).concat().get(choice) else {
            return;
        };
        let ids = target.tracks(self);
        self.release(
            !matches!(action, Action::Play | Action::Shuffle | Action::Radio) || ids.is_empty(),
        );
        if self.settings.open
            && !matches!(
                action,
                Action::Favorite
                    | Action::Pin
                    | Action::Next
                    | Action::Enqueue
                    | Action::SuggestLess
            )
        {
            self.close_settings();
        }
        match action {
            Action::Radio => self.start_radio(ids[0]),
            Action::SuggestLess => self.toggle_suggestions(ids[0], tx),
            Action::Play | Action::Shuffle => {
                if action == Action::Play
                    && let Target::Track(i) = target
                {
                    self.request(i, true);
                } else if self.play_collection(ids, action == Action::Shuffle) {
                    // A context menu can start a different playlist from the one on screen.
                    self.player.queue_playlist = match target {
                        Target::List(i) => Some(self.pages.lists[i].name.clone()),
                        _ => None,
                    };
                }
            }
            Action::Next if self.player.has_session => self.insert_next(&ids),
            Action::Next | Action::Enqueue => self.enqueue(&ids),
            Action::Favorite => {
                if let Target::Track(i) = target {
                    self.toggle_favorite(i);
                }
            }
            Action::AddTo => {
                if let Target::Track(i) = target {
                    self.show(Route::Add(i), tx);
                } else {
                    self.pages.select_tracks(&ids);
                    self.show(Route::AddSelection, tx);
                }
            }
            Action::Album => {
                if let Target::Track(i) = target {
                    self.open_album(i, tx);
                }
            }
            Action::Artist => {
                if let Target::Track(i) = target {
                    Page::Artist(self.catalog.artist(i)).open(self, tx);
                }
            }
            Action::Pin => {
                if let Some(page) = target.page() {
                    library::toggle_pin(self, page);
                }
            }
            Action::Customize => {
                target.open(self, tx);
                self.show(Route::Design, tx);
            }
            Action::Edit | Action::Delete => {
                if let Target::List(i) = target {
                    self.show(
                        if action == Action::Edit {
                            Route::Editor(Some(i))
                        } else {
                            Route::Delete(i)
                        },
                        tx,
                    );
                }
            }
            Action::Details => target.open(self, tx),
        }
    }

    /// Whether this playback report comes from a preview rather than the listener's queue.
    pub(super) fn previewed(&mut self, index: usize) -> bool {
        if self
            .held
            .open
            .as_ref()
            .and_then(|open| open.preview.as_ref())
            .is_some_and(preview::Preview::sounded)
        {
            return true;
        }
        let ours = self.player.has_session && index == self.selected;
        if ours || !self.held.echo.contains(&index) {
            self.held.echo.clear();
            return false;
        }
        true
    }
}

pub(super) fn poll(s: &mut State, now: f64, tx: &mut Tx) -> bool {
    // A window at rest polls when a hold is due, but only a frame can fire the long press.
    let held = s.held.pressed.is_some_and(|due| now + 0.001 >= due);
    if held {
        s.held.pressed = None;
    }
    preview::poll(s, now, tx) | held
}

fn enters(layer: El, reduced: bool, effect: Transition) -> El {
    if reduced {
        return layer.mount_whole().transition(Transition::none());
    }
    layer.transition(effect).transition_motion(
        crate::look::PANEL_SWITCH,
        Curve::tween(0.14, Easing::EASE_OUT),
    )
}

/// Draws the menu over the whole app.
pub(super) fn layer(
    root: El,
    s: &State,
    cx: &rune::Cx<State>,
    l: Layout,
    t: &'static Strings,
) -> El {
    let Some(open) = &s.held.open else {
        return root;
    };
    let window = [cx.window_width(), cx.window_height()];
    let [top, right, bottom, left] = crate::safe_area(cx);
    let reduced = cx.is_reduced_motion();
    let dock = DockLayout::new(cx, l, window[0], &s.settings);
    let track = matches!(open.target, Target::Track(_));
    let available = (window[0] - left - right - 24.).max(1.);
    let room = (window[1] - top - bottom).max(1.);
    let width = (if track { 322. } else { 340. } * l.scale.clamp(1., 1.4)).min(available);
    let menu = menu(s, open, dock, t, width, reduced);
    let dismiss = |s: &mut State| s.release(true);
    let scrim = enters(el(), reduced, Transition::opacity())
        .key("held-scrim")
        .label(t.close)
        .absolute(0., 0.)
        .w_full()
        .h_full()
        .fill(Color::BLACK.alpha(if l.dark { 0.46 } else { 0.24 }))
        .on_press(dismiss);
    let mut layer = el()
        .key("held")
        .absolute(0., 0.)
        .w_full()
        .h_full()
        .mount_whole()
        .role("dialog")
        .label(open.target.names(s, t).0)
        .child(scrim);
    if !open.held {
        // Taking focus ends a press in progress, so wait for the finger to lift.
        layer = layer.modal(false, dismiss);
    }
    let can_drop = open.held
        && s.player.has_session
        && matches!(open.target, Target::Track(i) if i != s.selected);
    let drop_height = 64. * l.scale.max(1.);
    let reserve = if can_drop { drop_height + 24. } else { 0. };
    layer = if let Some(preview) = &open.preview {
        let gap = 12.;
        let space = (room - 24.).max(1.);
        // Keep the artwork and the menu aligned. If a square would crowd
        // the actions, use a thumbnail with the caption to its right.
        let square = width.min(340.);
        let tight = square + gap + menu.height > space;
        let beside = tight && available >= width + gap + 190.;
        let side = if beside {
            square.min(available - width - gap).min(space)
        } else if tight || width > square {
            (width * 0.34)
                .max(64. * l.scale)
                .min(width * 0.46)
                .min(space * 0.44)
        } else {
            square
        };
        let aside = if beside { 0. } else { width - side };
        let budget = if beside { space } else { space - side - gap };
        let height = menu.height.min(budget.max(1.));
        let center = left + (window[0] - left - right) / 2.;
        let (card, spot) = if beside {
            let x = center - (side + gap + width) / 2.;
            (
                [x, top + (room - side) / 2.],
                [x + side + gap, top + (room - height).max(0.) / 2.],
            )
        } else {
            let y = top + (room - side - gap - height).max(0.) / 2.;
            let x = center - width / 2.;
            ([x, y], [x, y + side + gap])
        };
        let caption = (aside == 0.).then(|| {
            preview
                .caption(s, open, l, t, Color::WHITE, false)
                .w(side - 74.)
                .paint_order(2)
                .pin(Some(14.), None, None, Some(13.))
        });
        if aside > 0. {
            let panel = preview
                .caption(s, open, l, t, l.primary, true)
                .w(aside - 28.)
                .absolute(side + 14., 0.)
                .h(side)
                .justify_center();
            let panel = el().size(side + aside, side).child(panel);
            layer = layer.child(
                enters(el(), reduced, Transition::opacity())
                    .key("held-caption")
                    .absolute(card[0], card[1])
                    .child(dock.menu_surface(panel, 24.))
                    .inert(),
            );
        }
        layer
            .child(preview.card(s, open, t, [card[0], card[1], side], caption, reduced))
            .child(menu.place(spot, height, [0., 0.], reduced))
    } else {
        let [x, y, w, h] = open.rect;
        let height = menu.height.min((room - reserve - 16.).max(1.));
        let below = y + h + 10. + height <= window[1] - bottom - reserve - 8.;
        let above = y - 10. - height >= top + 8.;
        let highest = top + 8.;
        let lowest = (window[1] - bottom - reserve - 8. - height).max(highest);
        let edge = (window[0] - right - 8. - width).max(left + 8.);
        let (spot, origin) = match open.at {
            Some([px, py]) => {
                let start = px.clamp(left + 8., edge);
                (
                    [start, py.clamp(highest, lowest)],
                    [((px - start) / width).clamp(0., 1.), 0.],
                )
            }
            None => {
                let start = if x + w / 2. > window[0] / 2. && w < window[0] * 0.6 {
                    x + w - width
                } else {
                    x
                };
                let start = start.clamp(left + 8., edge);
                let from = ((x + w / 2. - start) / width).clamp(0., 1.);
                if below || !above {
                    ([start, (y + h + 10.).clamp(highest, lowest)], [from, 0.])
                } else {
                    (
                        [start, (y - 10. - height).clamp(highest, lowest)],
                        [from, 1.],
                    )
                }
            }
        };
        // Avoid drawing a duplicate of the source row through a short menu.
        if (below || above || open.at.is_some()) && y + h > top && y < window[1] - bottom {
            let width = w.min(available);
            let start = x.clamp(left + 12., left + 12. + (available - width));
            layer = layer.child(lifted(s, open, [start, y, width, h], l, t, reduced));
        }
        layer.child(menu.place(spot, height, origin, reduced))
    };
    if can_drop {
        let width = (window[0] - left - right - 24.).min(480.);
        let x = left + (window[0] - left - right - width) * 0.5;
        let y = window[1] - bottom - drop_height - 12.;
        let targets = row().size(width, drop_height).padding(5.).gap(6.).children(
            [
                (Choice::Next, "drop-next", t.next_up, &NEXT_UP),
                (Choice::Last, "drop-last", t.queue_last, &LIST),
            ]
            .map(|(choice, key, label, symbol)| {
                let active = open.choice == Some(choice);
                let ink = if active { l.accent } else { l.primary };
                col()
                    .key(key)
                    .data(choice)
                    .label(label)
                    .center()
                    .gap(3.)
                    .w((width - 16.) * 0.5)
                    .min_w(0.)
                    .h_full()
                    .radius(18.)
                    .fill(if active {
                        l.accent.alpha(0.18)
                    } else {
                        Color::TRANSPARENT
                    })
                    .child(icon(symbol, 19.).color(ink))
                    .child(
                        l.home_label(label, 14., 620., ink)
                            .w_full()
                            .align(rune::Align::Center)
                            .max_lines(2),
                    )
            }),
        );
        layer = layer.child(dock.menu_surface(targets, 23.).absolute(x, y));
        if !reduced
            && let Some(offset) = &open.dragging
            && let Some(cover) = open.target.cover(s)
        {
            layer = layer.child(
                el().key("drag-cover")
                    .absolute(-22., -66.)
                    .size(44., 44.)
                    .radius(8.)
                    .pixels(cover)
                    .shadow(5., 12., Color::BLACK.alpha(0.32))
                    .live_offset(offset)
                    .inert(),
            );
        }
    }
    root.child(layer)
}

struct Menu {
    dock: DockLayout,
    panel: El,
    width: f32,
    height: f32,
    radius: f32,
}

impl Menu {
    fn place(self, [x, y]: [f32; 2], height: f32, origin: [f32; 2], reduced: bool) -> El {
        // Keep the focus pill and the rows in the same scroll coordinates.
        // A menu that already fits needs no extra scroll recognizer.
        let panel = if height < self.height {
            col()
                .key("held-scroll")
                .size(self.width, height)
                .clip_rounded(self.radius)
                .scroll(rune::ScrollSpec {
                    stick_bottom: false,
                })
                .scroll_edge_fade(9.)
                .child(self.panel)
        } else {
            self.panel
        };
        let menu =
            self.dock
                .menu_surface(panel, self.radius)
                .shadow(12., 36., Color::BLACK.alpha(0.28));
        let grow = Transition::scale_anchor(0.88, rune::Vec2::new(origin[0], origin[1]))
            .combined(Transition::opacity());
        enters(el(), reduced, grow)
            .key("held-menu")
            .absolute(x, y)
            .child(menu)
    }
}

/// The pressed item, drawn again above the dimmed page.
fn lifted(
    s: &State,
    open: &Open,
    [x, y, w, h]: [f32; 4],
    l: Layout,
    t: &Strings,
    reduced: bool,
) -> El {
    if w <= 0. || h <= 0. {
        return el().inert();
    }
    let item = enters(el(), reduced, Transition::scale(0.96))
        .key("held-item")
        .absolute(x, y)
        .size(w, h)
        .scale(if reduced { 1. } else { 1.03 })
        .inert();
    let artist = matches!(open.target, Target::Artist(_));
    let image = |side: f32| {
        let radius = if artist && l.style != Style::Material {
            side / 2.
        } else {
            l.tokens().cover_radius.min(side * 0.16)
        };
        let image = el().size(side, side).radius(radius);
        match open.target.cover(s) {
            Some(cover) => image.pixels(cover),
            None => image.fill(l.surface()),
        }
    };
    if h > w {
        return item.child(image(w).shadow(12., 32., Color::BLACK.alpha(0.36)));
    }
    let (name, detail) = open.target.names(s, t);
    let side = (h - 16.).clamp(24., 64.);
    // Pinned tiles show the whole title and no detail.
    let short = w < 260.;
    item.child(
        row()
            .w_full()
            .h_full()
            .center_y()
            .gap(12.)
            .px(10.)
            .radius(18.)
            .fill(l.surface())
            .shadow(10., 28., Color::BLACK.alpha(0.3))
            .child(image(side))
            .child(col().grow(1.).min_w(0.).gap(2.).children(if short {
                vec![l.home_label(&name, 15., 600., l.primary).max_lines(2)]
            } else {
                vec![
                    l.home_label(&name, 16., 600., l.primary).truncate(),
                    l.home_label(&detail, 13., 450., l.secondary).truncate(),
                ]
            })),
    )
}

fn menu(
    s: &State,
    open: &Open,
    dock: DockLayout,
    t: &'static Strings,
    width: f32,
    reduced: bool,
) -> Menu {
    const DIVIDER: f32 = 9.;
    let l = dock.layout;
    let line = (42. * l.scale.max(1.)).max(if l.dense { 42. } else { 44. });
    let label_width = (width - 2. * PAD - 2. * 14. - 20. - 14.).max(1.);
    let mut rows = col()
        .w_full()
        .role("menu")
        .label(open.target.names(s, t).0)
        .focus_group()
        // The menu takes focus itself, so opening it highlights nothing yet.
        .key("held-actions")
        .focusable(true)
        .autofocus()
        .no_focus_ring()
        .on_key(|s: &mut State, key, tx| {
            let Some(open) = s.held.open.as_ref().filter(|open| open.choice.is_none()) else {
                return false;
            };
            let actions = open.target.groups(s).concat();
            let action = match key.key {
                rune::Key::Down => actions.first(),
                rune::Key::Up => actions.last(),
                _ => return false,
            };
            if let Some(action) = action {
                tx.focus(action.key(), true);
            }
            true
        });
    let mut y = PAD;
    let mut at = 0;
    let mut chosen = None;
    for (n, group) in open.target.groups(s).into_iter().enumerate() {
        if n > 0 {
            rows = rows.child(
                el().w_full()
                    .h(DIVIDER)
                    .center()
                    .child(el().w_full().h(1.).mx(12.).fill(l.primary.alpha(0.12)))
                    .inert(),
            );
            y += DIVIDER;
        }
        for action in group {
            let (name, symbol) = action.label(s, open.target, t);
            let size = if action == Action::SuggestLess {
                15.
            } else {
                16.
            };
            // Only measure when the available width might need multiple lines.
            let line = if label_width < 238. * l.scale {
                let font = l.home_font(rune::TextStyle::new(size * l.scale, 500.));
                let (_, height) = rune::text::measure(name, &[], font, Some(label_width));
                line.max(height.ceil() + 10.)
            } else {
                line
            };
            if open.choice == Some(Choice::Row(at)) {
                chosen = Some((y, line));
            }
            let ink = if action == Action::Delete {
                Color::srgb(l.tokens().destructive)
            } else {
                l.primary
            };
            rows = rows.child(
                row()
                    .key(action.key())
                    .data(Choice::Row(at))
                    .w_full()
                    .h(line)
                    .px(14.)
                    .gap(14.)
                    .center_y()
                    .role("menuitem")
                    .press_on_return()
                    .focusable(true)
                    .label(name)
                    .radius(12.)
                    .hover_fill(l.primary.alpha(0.07))
                    .press_fill(ink.alpha(0.12))
                    .focus_highlight(Color::TRANSPARENT)
                    .no_focus_ring()
                    .on_focus_change(move |s: &mut State, focused, tx| {
                        if focused {
                            s.choose(Some(Choice::Row(at)), tx);
                            tx.scroll_into_view_in("held-scroll", action.key());
                        }
                    })
                    .on_press(move |s: &mut State, tx: &mut Tx| s.pick(at, tx))
                    .child(icon(symbol, 20.).color(ink))
                    .child(l.home_label(name, size, 500., ink).min_w(0.).grow(1.)),
            );
            y += line;
            at += 1;
        }
    }
    let height = y + PAD;
    let radius = match l.style {
        Style::Liquid => 24.,
        Style::Material => 18.,
        Style::Miuix => 22.,
    };
    let mut panel = el().w(width).h(height);
    if let Some((y, line)) = chosen {
        // One pill slides between the rows, whether a finger, pointer or key moves it.
        let motion = if reduced {
            Spring::NONE
        } else {
            Spring::new(0.2, 0.1)
        };
        panel = panel.child(
            el().key("held-choice")
                .absolute(PAD, y)
                .size(width - 2. * PAD, line)
                .radius(radius - PAD)
                .fill(match l.style {
                    Style::Liquid => l.primary.alpha(if l.dark { 0.16 } else { 0.09 }),
                    _ => l.accent.alpha(0.18),
                })
                .frame_motion(motion)
                .transition(Transition::none())
                .inert(),
        );
    }
    let panel = panel.child(rows.absolute(0., 0.).py(PAD).px(PAD));
    Menu {
        dock,
        panel,
        width,
        height,
        radius,
    }
}

/// Opens a menu for a screenshot, as if an item halfway down the page were pressed.
#[cfg(feature = "capture")]
pub(super) fn preview(s: &mut State, target: &str) {
    let (target, rect) = match target {
        "album" => (Target::Album(1), [24., 420., 150., 150.]),
        "replay" => (Target::Replay([1, 3, 5, 0, 6].map(Some)), [0.; 4]),
        "list" => (Target::List(0), [24., 420., 150., 150.]),
        "artist" => (Target::Artist(s.catalog.artist(1)), [20., 500., 390., 64.]),
        _ => (Target::Track(4), [20., 500., 390., 64.]),
    };
    let preview = preview::Preview::still(s, target);
    s.held.open = Some(Open {
        target,
        rect,
        at: None,
        held: false,
        choice: Some(Choice::Row(1)),
        dragging: None,
        preview,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{album_runtime, tap};

    fn hold(rt: &mut rune::Runtime<State>, key: &str) -> (f32, f32) {
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
        rt.pointer_down(x, y);
        for _ in 0..60 {
            rt.frame(1. / 60.);
        }
        assert!(rt.state.held.open.is_some(), "{key} opened no menu");
        (x, y)
    }

    fn songs() -> rune::Runtime<State> {
        let mut rt = album_runtime(430., 920., 1.);
        rt.update(|s, _| {
            s.tab = crate::Tab::Library;
            s.collection = Page::Songs;
            s.query = Default::default();
            s.player.has_session = true;
        });
        rt.frame(0.016);
        rt
    }

    #[test]
    fn desktop_radio_and_artist_feedback_work_by_mouse_and_keyboard() {
        use rune::{Key, KeyEvent, Mods};
        let press = |rt: &mut rune::Runtime<State>, key: Key| {
            let mods = Mods {
                shift: key == Key::Function(10),
                ..Default::default()
            };
            rt.key(KeyEvent { key, mods });
            rt.frame(0.016);
            rt.frame(0.016);
        };
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            let mut rt = crate::tests::album_runtime(1440., 1000., 1.);
            rt.update(move |s, _| {
                s.style = style;
                s.tab = crate::Tab::Home;
                s.query = Default::default();
                s.recently_played = vec![0, 1, 3, 6];
                s.output = Some(crate::Output::new(std::sync::Arc::new(|_, _, _| {})));
            });
            rt.frame(0.016);
            assert!(rt.find("desktop-duration-2").is_some());
            let (x, y) = rt.find("rediscover-6").unwrap();
            rt.secondary_down(x, y);
            rt.secondary_up(x, y);
            rt.frame(0.016);
            rt.frame(0.016);
            tap(&mut rt, "held-suggestless");
            assert!(rt.find("rediscover-3").is_some(), "{style:?}");
            assert!(rt.find("rediscover-6").is_none());
            assert_eq!(rt.state.recently_played, [0, 1, 3, 6]);
            assert_eq!(rt.state.library_ids().count(), 8);
            press(&mut rt, Key::Enter);
            assert!(rt.find("rediscover-6").is_some(), "undo {style:?}");
            rt.update(|_, tx| tx.focus("rediscover-6", true));
            rt.frame(0.016);
            press(&mut rt, Key::Function(10));
            assert!(rt.find("held-radio").is_some());
            for _ in 0..6 {
                press(&mut rt, Key::Down);
            }
            press(&mut rt, Key::Enter);
            assert_eq!(rt.state.selected, 6);
            assert_eq!(rt.state.queue[0], 6);
            assert_eq!(rt.state.queue.len(), 8);
            let order = rt.state.queue.clone();
            rt.update(|s, _| {
                s.sync_playback(s.queue[2], crate::Status::Paused, 0);
                s.set_queue(vec![0, 1]);
                s.sync_playback(0, crate::Status::Paused, 0);
            });
            rt.frame(0.016);
            tap(&mut rt, "resume-radio");
            assert_eq!(rt.state.queue, order);
            assert_eq!(rt.state.selected, order[2]);
        }
    }

    #[test]
    fn phone_radio_and_artist_feedback_refresh_the_memoized_picks() {
        let mut rt = album_runtime(390., 844., 1.);
        rt.update(|s, _| {
            s.style = Style::Liquid;
            s.tab = crate::Tab::Home;
            s.query = Default::default();
            s.recently_played = vec![0, 1, 3, 6];
            s.output = Some(crate::Output::new(std::sync::Arc::new(|_, _, _| {})));
        });
        rt.frame(0.016);
        let (x, y) = hold(&mut rt, "rediscover-6");
        rt.pointer_up(x, y);
        rt.frame(0.016);
        tap(&mut rt, "held-suggestless");
        assert!(rt.find("rediscover-3").unwrap().1 > rt.find("recent-0").unwrap().1);
        tap(&mut rt, "undo-artist");
        assert!(rt.find("rediscover-6").unwrap().1 > rt.find("recent-0").unwrap().1);
        let (x, y) = hold(&mut rt, "rediscover-6");
        rt.pointer_up(x, y);
        rt.frame(0.016);
        tap(&mut rt, "held-radio");
        assert_eq!(rt.state.selected, 6);
        assert!(rt.find("resume-radio").is_some());
    }

    #[test]
    fn dragging_a_track_chooses_an_explicit_queue_position_or_cancels() {
        for (destination, expected) in [
            ("drop-next", vec![1, 2, 4, 3]),
            ("drop-last", vec![1, 4, 3, 2]),
            ("outside", vec![1, 4, 2, 3]),
        ] {
            let mut rt = songs();
            rt.set_system_reduced_motion(false);
            rt.update(|s, _| {
                s.set_queue(vec![1, 4, 2, 3]);
                s.settings.queue_start = 2;
            });
            rt.frame(0.016);
            let key = rt.state.catalog.tracks()[2].key.clone();
            hold(&mut rt, &key);
            let (x, y) = rt.find("drop-next").unwrap();
            rt.pointer_move(x, y);
            rt.frame(0.016);
            assert_eq!(
                rt.state.held.open.as_ref().unwrap().choice,
                Some(Choice::Next)
            );
            assert_eq!(rt.state.queue, [1, 4, 2, 3]);
            let (x, y) = rt.find(destination).unwrap_or((4., 4.));
            rt.pointer_move(x, y);
            rt.frame(0.016);
            rt.pointer_up(x, y);
            rt.frame(0.016);
            assert_eq!(rt.state.queue, expected);
            assert_eq!(rt.state.selected, 1);
            assert!(rt.state.held.open.is_none());
            assert!(rt.find("drop-next").is_none());
        }
    }

    #[test]
    fn a_held_finger_slides_onto_an_action_and_lifting_runs_it() {
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            let mut rt = songs();
            rt.update(move |s, _| s.style = style);
            rt.frame(0.016);
            let key = rt.state.catalog.tracks()[2].key.clone();
            let selected = rt.state.selected;
            hold(&mut rt, &key);
            let (x, y) = rt.find("held-favorite").unwrap();
            rt.pointer_move(x, y);
            rt.frame(0.016);
            rt.frame(0.016);
            let open = rt.state.held.open.as_ref().unwrap();
            assert_eq!(open.choice, Some(Choice::Row(3)));
            rt.pointer_up(x, y);
            rt.frame(0.016);
            assert!(rt.state.favorites[2]);
            assert!(rt.state.held.open.is_none());
            assert_eq!(rt.state.selected, selected);
            assert!(rt.panic_report().is_none());
        }
    }

    #[test]
    fn a_due_hold_asks_a_resting_window_for_a_frame() {
        let mut rt = songs();
        let key = rt.state.catalog.tracks()[2].key.clone();
        let (x, y) = rt.find(&key).unwrap();
        rt.pointer_down(x, y);
        rt.frame(0.016);
        rt.update(|s, tx| {
            let now = tx.clock();
            assert!(!poll(s, now + 0.3, tx));
            assert!(poll(s, now + 0.6, tx));
            assert!(!poll(s, now + 0.7, tx), "one frame is enough");
        });
        rt.pointer_up(x, y);
        rt.frame(0.016);
        assert!(rt.state.held.pressed.is_none());
    }

    #[test]
    fn lifting_in_place_keeps_the_menu_for_a_tap() {
        let mut rt = songs();
        let key = rt.state.catalog.tracks()[2].key.clone();
        let (x, y) = hold(&mut rt, &key);
        rt.pointer_up(x, y);
        rt.frame(0.016);
        assert!(rt.state.held.open.is_some());
        tap(&mut rt, "held-enqueue");
        assert!(rt.state.held.open.is_none());
        assert!(rt.state.additions.contains(&2) || rt.state.queue.contains(&2));

        let (x, y) = hold(&mut rt, &key);
        rt.pointer_up(x, y);
        rt.frame(0.016);
        rt.pointer_down(4., 4.);
        rt.pointer_up(4., 4.);
        rt.frame(0.016);
        assert!(rt.state.held.open.is_none());
    }

    #[test]
    fn short_menus_keep_drop_targets_clear_and_scroll_to_keyboard_focus() {
        for (width, height, scale, source_y) in [
            (320., 700., 2., 100.),
            (844., 390., 1., 100.),
            (844., 390., 1.6, 500.),
        ] {
            let mut rt = album_runtime(width, height, scale);
            rt.update(move |s, tx| {
                s.player.has_session = true;
                s.hold(Target::Track(4), [16., source_y, 280., 60.], None, tx);
            });
            rt.frame(0.016);
            let [_, y, _, h] = rt.presented("held-scroll").unwrap().0;
            let [_, drop_y, _, _] = rt.presented("drop-next").unwrap().0;
            assert!(y >= 0. && y + h <= drop_y);
            rt.update(|s, _| s.held.open.as_mut().unwrap().held = false);
            rt.frame(0.016);
            rt.frame(0.016);
            rt.key(rune::KeyEvent {
                key: rune::Key::Up,
                mods: Default::default(),
            });
            for _ in 0..4 {
                rt.frame(0.016);
            }
            let [_, top, _, h] = rt.presented("held-scroll").unwrap().0;
            assert!(top >= 0. && top + h <= height);
            let [_, y, _, line] = rt.presented("held-details").unwrap().0;
            assert!(
                y >= top - 1. && y + line <= top + h + 1.,
                "{width}: {y} + {line} outside {top} + {h}"
            );
        }
    }

    #[test]
    fn a_short_window_puts_the_preview_names_beside_its_cover() {
        for (height, beside) in [(440., true), (920., false)] {
            let mut rt = album_runtime(430., height, 1.);
            rt.update(|s, _| {
                let preview = preview::Preview::still(s, Target::Album(1));
                s.held.open = Some(Open {
                    target: Target::Album(1),
                    rect: [24., 200., 150., 150.],
                    at: None,
                    held: false,
                    choice: None,
                    dragging: None,
                    preview,
                });
            });
            rt.frame(0.016);
            assert!(rt.find("held-story").is_some());
            assert_eq!(rt.find("held-caption").is_some(), beside, "{height}");
        }
    }

    #[test]
    fn a_preview_leaves_the_queue_and_history_alone() {
        let mut rt = album_runtime(430., 920., 1.);
        rt.update(|s, tx| {
            s.pages.lists.push(girabrani_library::Playlist {
                name: "Sera".into(),
                tracks: vec![4, 2],
                rule: None,
            });
            s.start_collection(vec![0, 1, 3], 1, false, None);
            s.show(Route::Lists, tx);
        });
        rt.poll = Some(crate::poll);
        rt.frame(0.016);
        let before = (
            rt.state.queue.clone(),
            rt.state.selected,
            rt.state.recently_played.clone(),
        );
        let (x, y) = hold(&mut rt, "playlist-0");
        rt.pointer_up(x, y);
        for _ in 0..60 {
            rt.frame(1. / 60.);
        }
        assert!(rt.find("held-story").is_some());
        assert!(rt.state.previewed(4));
        rt.update(|s, _| s.release(true));
        rt.frame(0.016);
        assert!(rt.state.previewed(4), "a late report must stay out");
        assert!(!rt.state.previewed(rt.state.selected));
        let after = (
            rt.state.queue.clone(),
            rt.state.selected,
            rt.state.recently_played.clone(),
        );
        assert_eq!(before, after);
    }

    #[test]
    fn a_secondary_click_opens_a_menu_the_keyboard_can_drive() {
        let mut rt = songs();
        let key = rt.state.catalog.tracks()[2].key.clone();
        let (x, y) = rt.find(&key).unwrap();
        let press = |rt: &mut rune::Runtime<State>, key| {
            rt.key(rune::KeyEvent {
                key,
                mods: rune::Mods::default(),
            });
            rt.frame(0.016);
            rt.frame(0.016);
        };
        let choice = |rt: &rune::Runtime<State>| rt.state.held.open.as_ref().unwrap().choice;
        for _ in 0..2 {
            rt.secondary_down(x, y);
            rt.secondary_up(x, y);
            rt.frame(0.016);
            rt.frame(0.016);
            assert_eq!(choice(&rt), None);
            press(&mut rt, rune::Key::Down);
            assert_eq!(choice(&rt), Some(Choice::Row(0)));
            press(&mut rt, rune::Key::Down);
            assert_eq!(choice(&rt), Some(Choice::Row(1)));
            press(&mut rt, rune::Key::Escape);
            assert!(rt.state.held.open.is_none());
        }
    }

    #[test]
    fn songs_on_artist_pages_pins_and_playlist_tiles_open_a_menu() {
        for style in [Style::Liquid, Style::Material, Style::Miuix] {
            for (place, target) in [Target::Track(1), Target::Track(2), Target::List(0)]
                .into_iter()
                .enumerate()
            {
                let mut rt = album_runtime(430., 2400., 1.);
                rt.update(move |s, _| {
                    s.style = style;
                    s.query = Default::default();
                    s.pages.pins = vec![2];
                    s.pages.lists = vec![girabrani_library::Playlist {
                        name: "Sera".into(),
                        tracks: vec![1, 2],
                        rule: None,
                    }];
                    s.tab = if place == 1 {
                        crate::Tab::Home
                    } else {
                        crate::Tab::Library
                    };
                    if place == 0 {
                        s.collection = Page::Artist(s.catalog.artist(1));
                    }
                });
                rt.frame(0.016);
                let key = match place {
                    0 => rt.state.catalog.tracks()[1].key.clone(),
                    1 => "pinned-2".into(),
                    _ => "library-list-0".into(),
                };
                let (x, y) = rt.find(&key).unwrap();
                rt.secondary_down(x, y);
                rt.secondary_up(x, y);
                rt.frame(0.016);
                assert_eq!(rt.state.held.open.as_ref().unwrap().target, target);
            }
        }
    }
}

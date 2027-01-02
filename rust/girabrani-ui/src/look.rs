//! Rune counterparts of the three Compose component families.
use super::{Layout, navigation::SEARCH, strings::Strings};
use crate::knob::Press;
use girabrani_themes::Style;
use rune::{Color, El, Icon, TextStyle, col, el, icon, row};

pub(crate) use search::{RECENT, pairs};

// Logical points shared by page headers, the dock and the listening card.
// Hit targets stay at least finger-sized even at a small text scale.
pub(crate) const ACTION_TARGET: f32 = 48.;
pub(crate) const ACTION_ICON: f32 = 24.;
pub(crate) const PAGE_INSET: f32 = 16.;
pub(crate) const TILE_GAP: f32 = 12.;

// Pick the higher-contrast glyph on both artwork and user-selected colors.
pub(crate) fn playback_ink(fill: Color) -> Color {
    if fill.luminance() > 0.18 {
        Color::BLACK
    } else {
        Color::WHITE
    }
}

/// An icon that trades places with another in the same button. Only the new one moves:
/// two glyphs crossing in one spot read as a smudge.
pub(crate) fn swapped(symbol: &'static Icon, size: f32) -> El {
    let mut enter = rune::Transition::scale(0.72);
    enter.insertion.opacity = 0.3;
    icon(symbol, size)
        .key(format!("glyph-{}", symbol.name))
        .transition(enter)
        .transition_motion(rune::Spring::new(0.24, 0.2), rune::Anim::INSTANT)
}

/// A skip replaces the whole track at once. Fading the old subtree would
/// draw two sets of credits, even if the labels have their own transitions.
pub(crate) fn mini_incoming(
    part: El,
    mut effect: rune::Transition,
    opacity: f32,
    reduced: bool,
) -> El {
    if reduced {
        return part.mount_whole().transition(rune::Transition::none());
    }
    effect.insertion.opacity = opacity;
    part.transition(effect)
        .transition_motion(PANEL_SWITCH, rune::Anim::INSTANT)
}

/// Text about the current song, which rises softly into place when the song changes.
pub(crate) fn arriving(words: El, part: &str, song: usize) -> El {
    let enter = rune::Transition::offset(0., 5.).combined(rune::Transition::opacity());
    words
        .key(format!("{part}-{song}"))
        .transition(enter)
        .transition_motion(PANEL_SWITCH, rune::Anim::INSTANT)
}

/// A strong ease-out: most of the distance is covered at once, then it settles.
pub(crate) const SETTLE: rune::Easing = rune::Easing::cubic(0.23, 1., 0.32, 1.);
pub(crate) const PANEL_SWITCH: rune::Curve = rune::Curve::tween(0.18, SETTLE);

/// Content that replaces what was in the same place. The old content leaves at once, so
/// two texts never cross, and the new one settles in from `from`.
pub(crate) fn entering(content: El, from: [f32; 2]) -> El {
    content
        .transition(
            rune::Transition::offset(from[0], from[1]).combined(rune::Transition::opacity()),
        )
        .transition_motion(PANEL_SWITCH, rune::Anim::INSTANT)
}

/// A page's content. It enters only in place of another page's, and always leaves at once.
pub(crate) fn swapping(content: El, swapped: bool) -> El {
    if swapped {
        entering(content, [0., 14.])
    } else {
        content
            .transition(rune::Transition::none())
            .transition_motion(rune::Anim::INSTANT, rune::Anim::INSTANT)
    }
}

mod actions;
mod collection;
pub(crate) mod title;
pub(super) use collection::{EDIT, Heading, PIN, PlaylistTile};
mod desktop;
mod home;
pub(super) use home::SHUFFLE;
pub(super) mod metal;
mod playback;
mod records;
mod search;
pub(crate) use records::{Crate, Sleeve};
pub(super) mod welcome;

pub(crate) const BACK: Icon = Icon {
    name: "song-back",
    view: 24.0,
    body: r#"<path d="m15 5-7 7 7 7" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
pub(crate) const ARROW: Icon = Icon {
    name: "song-arrow",
    view: 24.0,
    body: r#"<path d="M20 12H4m8-8-8 8 8 8" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

/// Where a tile sits in its block, so only the outer corners are fully rounded.
#[derive(Clone, Copy)]
pub(super) struct Place {
    pub index: usize,
    pub count: usize,
    pub line: usize,
}

impl Place {
    fn corners(self, outer: f32, inner: f32) -> [f32; 4] {
        let Self { index, count, line } = self;
        let first = index < line;
        let last = index / line == (count - 1) / line;
        let start = index % line == 0;
        let end = index % line == line - 1 || index + 1 == count;
        [first && start, first && end, last && end, last && start]
            .map(|outside| if outside { outer } else { inner })
    }
}

impl Layout {
    // On iOS, the mask atlas can lose labels when a player or nested page
    // replaces its artwork. Use the RGBA glyph path with a uniform tint.
    fn panel_text(value: &str, font: TextStyle, color: Color) -> El {
        let text = rune::text(value).font(font).color(color);
        #[cfg(target_os = "ios")]
        let text = text.text_gradient(rune::Gradient::horizontal(color, color));
        text
    }

    /// The content column can be narrow even in a three-pane window.
    pub fn wide_content(self, width: f32) -> bool {
        width >= 600. * self.scale.max(1.)
    }

    pub fn tokens(self) -> girabrani_themes::Tokens {
        self.style.palette(self.dark, self.theme, self.dynamic)
    }

    pub fn surface(self) -> Color {
        self.tone(match self.style {
            Style::Material if self.theme.is_none() => {
                Color::srgb(if self.dark { 0x24212c } else { 0xffffff })
            }
            _ => Color::srgb(self.tokens().dock.surface),
        })
    }

    pub fn container(self) -> Color {
        self.tone(if self.theme.is_some() {
            let tokens = self.tokens();
            Color::srgb(tokens.dock.surface).mix(Color::srgb(tokens.accent), 0.2)
        } else if self.style == Style::Material {
            Color::srgb(if self.dark { 0x493869 } else { 0xe8dcff })
        } else {
            Color::srgb(if self.dark { 0x30456e } else { 0xdbe3ff })
        })
    }

    /// A second tonal pair for prominent actions. A saved theme takes precedence.
    pub fn expressive_secondary(self) -> Color {
        if self.theme.is_some() {
            self.container()
        } else {
            self.tone(Color::srgb(if self.dark { 0x24544c } else { 0xbff4e2 }))
        }
    }

    pub fn expressive_on_secondary(self) -> Color {
        if self.theme.is_some() || self.tint.is_some() {
            self.primary
        } else {
            Color::srgb(if self.dark { 0xc3fae8 } else { 0x083f36 })
        }
    }

    /// On a page with its own color, surfaces are a shade of it.
    fn tone(self, surface: Color) -> Color {
        self.tint.map_or(surface, |tint| tint.mix(surface, 0.3))
    }

    pub fn page_font(self, nested: bool) -> TextStyle {
        let (size, weight) = match (self.style, nested) {
            (Style::Liquid, true) => (18., 650.),
            (Style::Liquid, false) => (30., 680.),
            (Style::Material, true) => (26., 600.),
            (Style::Material, false) => (34., 710.),
            (Style::Miuix, true) => (26., 480.),
            (Style::Miuix, false) => (33., 420.),
        };
        TextStyle::new(size * self.scale, weight)
    }

    pub fn section_font(self) -> TextStyle {
        let (size, weight) = match self.style {
            Style::Liquid => (20., 630.),
            Style::Material => (22., 650.),
            Style::Miuix => (19., 530.),
        };
        TextStyle::new(size * self.scale, weight)
    }

    pub fn action(self, button: El, symbol: &'static Icon) -> El {
        let button = button
            .size(ACTION_TARGET, ACTION_TARGET)
            .center()
            .press_scale_snap_reduced_motion(true);
        let button = match self.style {
            Style::Liquid if self.inline_lenses() => self
                .button_face(button, 24.)
                .press_scale(0.92)
                .press_fill(self.primary.alpha(0.08)),
            Style::Liquid if !self.metal => button
                .radius(24.)
                .fill(self.primary.alpha(if self.dark { 0.075 } else { 0.055 }))
                .hover_fill(self.primary.alpha(0.12))
                .press_fill(self.primary.alpha(0.16))
                .press_scale(self.glass_press(ACTION_TARGET)),
            Style::Liquid => button
                .radius(24.)
                .fill(self.surface())
                .border(0.8, self.primary.alpha(0.13))
                .shadow(1., 5., Color::BLACK.alpha(0.06))
                .press_scale(self.glass_press(ACTION_TARGET)),
            Style::Material => button
                .radius(24.)
                .fill(self.primary.alpha(0.))
                .press_fill(self.accent.alpha(0.15)),
            Style::Miuix => button
                .radius(16.)
                .continuous_corners()
                .fill(self.secondary.alpha(0.09))
                .pressed(self, 0.91),
        };
        let button = if self.metal {
            metal::rim(button, 24.)
        } else {
            button
        };
        button.child(icon(symbol, ACTION_ICON).color(self.primary))
    }

    pub fn back_button(self, t: &Strings) -> El {
        let symbol = if self.style == Style::Liquid {
            &BACK
        } else {
            &ARROW
        };
        self.action(el().key("back"), symbol)
            .role("button")
            .focusable(true)
            .label(t.back)
    }

    pub fn search_font(self) -> TextStyle {
        let size = if self.style == Style::Material {
            17.
        } else {
            16.
        };
        self.home_font(TextStyle::new(size * self.scale, 450.))
    }

    pub fn search_field(self, field: El) -> El {
        self.input_field(field, true)
    }

    pub fn input_field(self, field: El, search: bool) -> El {
        let base = row().gap(9.).center_y();
        let shell = match self.style {
            Style::Liquid if search => base
                .px(14.)
                .radius(14.)
                .continuous_corners()
                .fill(self.primary.alpha(0.065)),
            Style::Liquid => base
                .px(14.)
                .radius(12.)
                .continuous_corners()
                .fill(self.primary.alpha(0.035))
                .border(1., self.primary.alpha(0.16))
                .hover_fill(self.primary.alpha(0.065)),
            Style::Material if search => base.px(18.).gap(12.).radius(56.).fill(
                self.surface()
                    .mix(self.accent, if self.dark { 0.035 } else { 0.15 }),
            ),
            Style::Material => base
                .px(16.)
                .radius(16.)
                .fill(self.surface())
                .border(1., self.primary.alpha(0.16)),
            Style::Miuix => base
                .px(16.)
                .radius(if search { 28. } else { 14. })
                .continuous_corners()
                .fill(self.secondary.alpha(0.08)),
        };
        let shell = if search {
            shell.child(icon(&SEARCH, 20.).color(self.secondary))
        } else {
            shell
        };
        let min_height = match (self.style, search) {
            (Style::Material, false) => 60.,
            (Style::Material, true) if !self.dense => 54.,
            _ => ACTION_TARGET,
        };
        let height = (22. + 26. * self.scale).max(min_height);
        shell.child(
            field
                .grow(1.)
                .min_w(0.)
                .h(height)
                .align_y(rune::Align::Center),
        )
    }
}

impl Layout {
    pub fn divider(self, inset: f32) -> El {
        el().w_full()
            .pl(inset)
            .pr(14.)
            .child(el().w_full().h(1.).fill(self.primary.alpha(0.08)))
    }

    fn library_row(self, base: El, symbol: &'static Icon, name: &str, count: Option<&str>) -> El {
        let mut line = base
            .w_full()
            .center_y()
            .min_h(54.)
            .px(4.)
            .gap(14.)
            .radius(12.)
            .press_fill(self.primary.alpha(0.07))
            .child(
                el().size(30., 30.)
                    .center()
                    .child(icon(symbol, 25.).color(self.accent)),
            )
            .child(
                self.home_label(name, 20., 450., self.primary)
                    .min_w(0.)
                    .grow(1.),
            );
        if let Some(count) = count {
            line = line.child(self.home_label(count, 16., 430., self.secondary));
        }
        line.child(icon(&super::library::CHEVRON, 14.).color(self.secondary.alpha(0.7)))
    }

    /// Material uses a different silhouette for each collection, even when the
    /// listener has chosen a single accent for the whole library.
    fn material_category(
        self,
        page: crate::library::Page,
        symbol: &'static Icon,
        name: &str,
        count: &str,
        place: Place,
    ) -> El {
        use crate::library::Page;

        let (tone, ink) = if matches!(page, Page::Albums | Page::Songs) {
            (self.expressive_secondary(), self.expressive_on_secondary())
        } else {
            (self.container(), self.accent)
        };
        let face = self
            .home_surface()
            .mix(tone, if self.dark { 0.38 } else { 0.72 });
        let side = 48.;
        let badge = el()
            .size(side, side)
            .center()
            .fill(ink)
            .child(icon(symbol, 27.).color(playback_ink(ink)));
        let badge = match page {
            Page::Artists => self.cookie(badge, side, face),
            Page::Albums => badge.radius(side / 2.),
            Page::Songs => badge.corners([24., 9., 24., 9.]),
            _ => badge.radius(15.),
        };
        row()
            .center_y()
            .min_h(82.)
            .gap(10.)
            .padding(14.)
            .corners(place.corners(28., 8.))
            .fill(face)
            .hover_group()
            .pressed(self, 0.97)
            .press_scale_snap_reduced_motion(true)
            .child(
                col()
                    .min_w(0.)
                    .grow(1.)
                    .gap(1.)
                    .child(self.home_label(
                        count,
                        if count.len() > 4 { 19. } else { 26. },
                        650.,
                        self.primary,
                    ))
                    .child(self.home_label(name, 14., 530., self.primary)),
            )
            .child(badge.group_scale(1.08))
    }

    /// The graphic and its caption are one target, as on a HyperOS home screen.
    fn miuix_category(
        self,
        page: crate::library::Page,
        symbol: &'static Icon,
        name: &str,
        count: &str,
    ) -> El {
        use crate::library::Page;
        let tint = if self.own_color() {
            self.accent
        } else {
            Color::srgb(match page {
                Page::Artists => 0x5279f5,
                Page::Albums => 0xf47819,
                Page::Favorites => 0xf34468,
                _ => 0x0aa58f,
            })
        };
        let ink = if self.own_color() {
            playback_ink(tint)
        } else {
            Color::WHITE
        };
        let badge = el()
            .size(44., 44.)
            .radius(15.)
            .continuous_corners()
            .center()
            .gradient(tint.mix(Color::WHITE, 0.19), tint.mix(Color::BLACK, 0.08))
            .border_gradient(0.7, Color::WHITE.alpha(0.33), Color::WHITE.alpha(0.04))
            .child(icon(symbol, 26.).color(ink));
        col()
            .center()
            .gap(6.)
            .py(4.)
            .radius(16.)
            .continuous_corners()
            .hover_fill(self.primary.alpha(0.05))
            .pressed(self, 0.95)
            .press_scale_snap_reduced_motion(true)
            .child(badge)
            .child(
                col()
                    .center()
                    .child(
                        self.home_label(name, 14., 500., self.primary)
                            .align(rune::Align::Center),
                    )
                    .child(self.home_label(count, 13., 400., self.secondary)),
            )
    }

    pub fn category(
        self,
        page: crate::library::Page,
        name: &str,
        total: usize,
        place: Place,
    ) -> El {
        use crate::{
            library::{ALBUM, ARTIST, NOTE, Page},
            player,
        };
        let count = total.to_string();
        let symbol = match page {
            Page::Artists => &ARTIST,
            Page::Albums => &ALBUM,
            Page::Favorites if self.style == Style::Liquid => &player::HEART,
            Page::Favorites => &player::HEART_FILLED,
            _ => &NOTE,
        };
        match self.style {
            Style::Material => self.material_category(page, symbol, name, &count, place),
            Style::Miuix if place.line == 1 => self.library_row(row(), symbol, name, Some(&count)),
            Style::Miuix => self.miuix_category(page, symbol, name, &count),
            Style::Liquid => col()
                .center()
                .min_h(68.)
                .gap(4.)
                .py(8.)
                .radius(14.)
                .hover_fill(self.primary.alpha(0.06))
                .press_fill(self.primary.alpha(0.08))
                .pressed(self, 0.97)
                .press_scale_snap_reduced_motion(true)
                .child(
                    row()
                        .center_y()
                        .gap(6.)
                        .child(icon(symbol, 21.).color(self.accent))
                        .child(self.home_label(&count, 16., 650., self.primary).min_w(0.)),
                )
                .child(
                    self.home_label(name, 14., 510., self.secondary)
                        .align(rune::Align::Center),
                )
                .children((!(place.index + 1).is_multiple_of(place.line)).then(|| {
                    el().pin(None, Some(15.), Some(-2.), Some(15.))
                        .w(1.)
                        .fill(self.primary.alpha(0.10))
                        .inert()
                })),
        }
    }

    /// Keep the final row aligned with the rest of the covers, including
    /// when a single item is left on a wide screen.
    fn tile_grid(items: Vec<El>, columns: usize, row_gap: f32) -> El {
        let mut tiles = items.into_iter();
        let mut grid = col().w_full().gap(row_gap);
        while tiles.len() > 0 {
            let mut line = row().w_full().gap(TILE_GAP);
            for _ in 0..columns {
                // Size the slot, so a tile's internal padding doesn't take
                // extra width from the empty slots in the last row.
                let slot = col().flex_basis(0.).grow(1.).min_w(0.);
                line = line.child(match tiles.next() {
                    Some(tile) => slot.child(tile.w_full().grow(1.)),
                    None => slot.inert(),
                });
            }
            grid = grid.child(line);
        }
        grid
    }

    pub fn categories(self, items: Vec<El>, line: usize) -> El {
        if self.style == Style::Miuix && line == 1 {
            let mut list = col().w_full();
            for (i, item) in items.into_iter().enumerate() {
                if i > 0 {
                    list = list.child(self.divider(48.));
                }
                list = list.child(item);
            }
            return list
                .px(10.)
                .py(6.)
                .radius(self.tokens().group_radius)
                .fill(self.home_surface());
        }
        let gap = match self.style {
            Style::Material => 3.,
            Style::Liquid => 4.,
            Style::Miuix => TILE_GAP,
        };
        let mut grid = col().w_full().gap(gap);
        let mut items = items.into_iter().peekable();
        while items.peek().is_some() {
            grid = grid.child(
                row().w_full().gap(gap).children(
                    items
                        .by_ref()
                        .take(line)
                        .map(|item| item.flex_basis(0.).grow(1.).min_w(0.)),
                ),
            );
        }
        if self.style == Style::Miuix {
            return grid
                .px(10.)
                .py(12.)
                .radius(22.)
                .continuous_corners()
                .fill(self.home_surface());
        }
        grid
    }

    /// How many categories share a line. Large type always gets more room.
    pub fn category_line(self, width: f32, tracks: usize) -> usize {
        match self.style {
            Style::Liquid => {
                // All totals fit within the song count. Leave room for its icon and digits.
                let digits = tracks.max(1).ilog10() + 1;
                let cell = (27. + 11. * digits as f32 * self.scale).max(76. * self.scale);
                if width >= 4. * cell + 24. { 4 } else { 2 }
            }
            Style::Material if width >= 660. * self.scale.max(1.) => 4,
            Style::Material if width < 316. * self.scale.max(1.) => 1,
            Style::Miuix if width >= 340. * self.scale => 4,
            Style::Miuix if width < 168. * self.scale => 1,
            _ => 2,
        }
    }

    pub fn library_link(self, symbol: &'static Icon, name: &str, count: Option<usize>) -> El {
        let (inset, weight, tint) = match self.style {
            Style::Liquid => (14., 480., self.primary),
            Style::Material => (18., 490., self.accent),
            Style::Miuix => (6., 400., self.accent),
        };
        let mut link = row()
            .w_full()
            .min_h(48.)
            .px(inset)
            .py(8.)
            .center_y()
            .gap(12.)
            .press_fill(self.accent.alpha(0.12))
            .child(icon(symbol, 21.).color(tint))
            .child(
                self.home_label(name, 16., weight, self.primary)
                    .min_w(0.)
                    .grow(1.),
            );
        if let Some(n) = count {
            link = link.child(self.home_label(&n.to_string(), 15., 430., self.secondary));
        }
        link.child(icon(&super::library::CHEVRON, 14.).color(self.secondary.alpha(0.76)))
    }

    /// Music import stays visible below the shortcuts in single-column windows.
    pub fn music_actions(self, items: Vec<(&'static Icon, &str, El)>) -> El {
        let (fill, tint, text, radius) = match self.style {
            Style::Liquid => (
                self.accent.alpha(0.12),
                self.accent,
                self.primary,
                self.tokens().group_radius,
            ),
            Style::Material => {
                let ink = self.expressive_on_secondary();
                (self.expressive_secondary(), ink, ink, 28.)
            }
            Style::Miuix => (
                self.accent.alpha(0.13),
                self.accent,
                self.accent.mix(self.primary, 0.14),
                18.,
            ),
        };
        let mut actions = col().w_full().px(6.).gap(8.).pb(12.);
        for (symbol, name, button) in items {
            let button = button
                .w_full()
                .min_h(ACTION_TARGET)
                .py(8.)
                .px(12.)
                .gap(9.)
                .center()
                .radius(radius)
                .fill(fill)
                .press_on_return()
                .child(icon(symbol, 20.).color(tint))
                .child(self.home_label(name, 15., 580., text).min_w(0.));
            let button = match self.style {
                Style::Liquid => button
                    .hover_fill(self.accent.alpha(0.18))
                    .press_fill(self.accent.alpha(0.25)),
                Style::Miuix => button
                    .continuous_corners()
                    .hover_fill(self.accent.alpha(0.18))
                    .press_fill(self.accent.alpha(0.25))
                    .pressed(self, 0.95)
                    .press_scale_snap_reduced_motion(true),
                Style::Material => button
                    .hover_fill(fill.mix(tint, 0.08))
                    .press_fill(fill.mix(tint, 0.15))
                    .pressed(self, 0.97)
                    .press_scale_snap_reduced_motion(true),
            };
            actions = actions.child(button);
        }
        actions
    }

    /// Secondary destinations use the platform's list style.
    pub fn library_links(self, items: Vec<El>) -> El {
        match self.style {
            Style::Liquid => self.preference_group(items, 47.),
            Style::Material => self.destination_group(items),
            Style::Miuix => items
                .into_iter()
                .fold(col().w_full().px(8.), El::child)
                .radius(20.)
                .continuous_corners()
                .fill(self.home_surface()),
        }
    }

    pub fn song_group(self) -> El {
        let group = col().w_full();
        match self.style {
            Style::Liquid | Style::Material => group,
            Style::Miuix => group.radius(22.).continuous_corners().fill(self.surface()),
        }
    }

    /// The playing song is the only persistent highlight, including on touch.
    pub fn song_line(self, line: El, selected: bool) -> El {
        let line = line.radius(14.);
        if selected {
            line.fill(self.accent.alpha(0.14))
                .hover_fill(self.accent.alpha(0.20))
                .a11y_selected(true)
        } else {
            line.hover_fill(self.primary.alpha(0.06))
        }
    }

    pub fn append_song(self, mut group: El, position: usize, line: El) -> El {
        if self.style == Style::Liquid && position > 0 {
            group = group.child(self.divider(74.));
        }
        group.child(line)
    }
}

mod preferences;
pub(super) use preferences::{CHECK, Field, IconTone, PALETTE, SettingsIcon};

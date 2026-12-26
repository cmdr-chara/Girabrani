//! Rune counterparts of the three Compose component families.
use super::{Layout, navigation::SEARCH, strings::Strings};
use crate::knob::Press;
use girabrani_themes::Style;
use rune::{Color, El, Icon, TextStyle, col, el, icon, row};

pub(crate) use search::pairs;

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

/// Text about the current song, which rises softly into place when the song changes.
pub(crate) fn arriving(words: El, part: &str, song: usize) -> El {
    let enter = rune::Transition::offset(0., 5.).combined(rune::Transition::opacity());
    words
        .key(format!("{part}-{song}"))
        .transition(enter)
        .transition_motion(
            rune::Curve::tween(0.22, rune::Easing::EASE_OUT),
            rune::Anim::INSTANT,
        )
}

/// A strong ease-out: most of the distance is covered at once, then it settles.
pub(crate) const SETTLE: rune::Easing = rune::Easing::cubic(0.23, 1., 0.32, 1.);
pub(crate) const PANEL_SWITCH: rune::Curve = rune::Curve::tween(0.24, SETTLE);

/// Content that replaces what was in the same place. The old content leaves at once, so
/// two texts never cross, and the new one settles in from `from`.
pub(crate) fn entering(content: El, from: [f32; 2]) -> El {
    content
        .transition(
            rune::Transition::offset(from[0], from[1]).combined(rune::Transition::opacity()),
        )
        .transition_motion(rune::Curve::tween(0.26, SETTLE), rune::Anim::INSTANT)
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

mod collection;
pub(super) use collection::{EDIT, Heading, PIN};
mod desktop;
mod home;
pub(super) use home::SHUFFLE;
pub(super) mod metal;
mod playback;
mod search;
pub(super) mod welcome;

const BACK: Icon = Icon {
    name: "song-back",
    view: 24.0,
    body: r#"<path d="m15 5-7 7 7 7" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
const ARROW: Icon = Icon {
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
    pub(super) fn panel_text(value: &str, font: TextStyle, color: Color) -> El {
        Self::tinted_text(rune::text(value).font(font), color)
    }

    pub(super) fn tinted_text(text: El, color: Color) -> El {
        #[cfg(target_os = "ios")]
        let text = text.text_gradient(rune::Gradient::horizontal(color, color));
        text.color(color)
    }

    pub fn tokens(self) -> girabrani_themes::Tokens {
        self.style.themed(self.dark, self.theme)
    }

    pub fn surface(self) -> Color {
        self.tone(match self.style {
            Style::Material if self.theme.is_none() => {
                Color::srgb(if self.dark { 0x192940 } else { 0xffffff })
            }
            _ => Color::srgb(self.tokens().dock.surface),
        })
    }

    pub fn container(self) -> Color {
        self.tone(if self.theme.is_some() {
            let tokens = self.tokens();
            Color::srgb(tokens.dock.surface).mix(Color::srgb(tokens.accent), 0.2)
        } else {
            Color::srgb(if self.dark { 0x30456e } else { 0xdbe3ff })
        })
    }

    /// On a page with its own color, surfaces are a shade of it.
    fn tone(self, surface: Color) -> Color {
        self.tint.map_or(surface, |tint| tint.mix(surface, 0.3))
    }

    pub fn page_font(self, nested: bool) -> TextStyle {
        let (size, weight) = match (self.style, nested) {
            (Style::Liquid, true) => (18., 650.),
            (Style::Liquid, false) => (34., 740.),
            (Style::Material, true) => (26., 600.),
            (Style::Material, false) => (32., 580.),
            (Style::Miuix, true) => (26., 480.),
            (Style::Miuix, false) => (32., 460.),
        };
        TextStyle::new(size * self.scale, weight)
    }

    pub fn section_font(self) -> TextStyle {
        let (size, weight) = match self.style {
            Style::Liquid => (22., 700.),
            Style::Material => (21., 590.),
            Style::Miuix => (18., 540.),
        };
        TextStyle::new(size * self.scale, weight)
    }

    pub fn action(self, button: El, symbol: &'static Icon) -> El {
        let button = button
            .size(48., 48.)
            .center()
            .press_scale_snap_reduced_motion(true);
        let button = match self.style {
            Style::Liquid => button
                .radius(24.)
                .fill(self.surface())
                .border(0.8, self.primary.alpha(0.13))
                .shadow(1., 5., Color::BLACK.alpha(0.06))
                .press_scale(self.glass_press(48.)),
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
        button.child(icon(symbol, 22.).color(self.primary))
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
            20.
        } else {
            16.
        };
        TextStyle::new(size * self.scale, 450.)
    }

    pub fn search_field(self, field: El) -> El {
        self.input_field(field, true)
    }

    pub fn input_field(self, field: El, search: bool) -> El {
        let base = row().gap(9.).center_y();
        let shell = match self.style {
            Style::Liquid => base.px(12.).radius(24.).fill(self.secondary.alpha(0.10)),
            Style::Material => base
                .px(22.)
                .radius(48.)
                .fill(self.surface())
                .border(1., self.primary.alpha(0.10)),
            Style::Miuix => base
                .px(16.)
                .radius(28.)
                .continuous_corners()
                .fill(self.secondary.alpha(0.08)),
        };
        let shell = if search {
            shell.child(icon(&SEARCH, 20.).color(self.secondary))
        } else {
            shell
        };
        let min_height = if self.style == Style::Material {
            60.
        } else {
            48.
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

    /// Ways into the library. iOS lists them, Pixel builds a connected block with big
    /// numbers, and HyperOS lines up colored icons in one card.
    pub fn category(
        self,
        symbol: &'static Icon,
        name: &str,
        total: usize,
        color: u32,
        place: Place,
    ) -> El {
        let count = total.to_string();
        let ink = if self.dark {
            Color::srgb(color)
        } else {
            Color::srgb(girabrani_themes::mix(color, 0, 0.46))
        };
        match self.style {
            _ if place.line == 1 => row()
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
                )
                .child(self.home_label(&count, 16., 430., self.secondary))
                .child(icon(&super::library::CHEVRON, 14.).color(self.secondary.alpha(0.7))),
            Style::Material => {
                let fill = Color::srgb(girabrani_themes::mix(
                    self.tokens().background,
                    color,
                    if self.dark { 0.24 } else { 0.27 },
                ));
                let labels = col()
                    .min_w(0.)
                    .child(self.home_label(&count, 32., 620., ink))
                    .child(self.home_label(name, 16., 560., self.primary));
                col()
                    .min_h(118. * self.scale.min(1.4))
                    .padding(16.)
                    .corners(place.corners(34., 10.))
                    .fill(fill)
                    .pressed(self, 0.97)
                    .press_scale_snap_reduced_motion(true)
                    .child(
                        row()
                            .w_full()
                            .child(el().grow(1.))
                            .child(icon(symbol, 26.).color(ink)),
                    )
                    .child(el().grow(1.))
                    .child(labels)
            }
            Style::Miuix => col()
                .center()
                .gap(7.)
                .py(4.)
                .pressed(self, 0.95)
                .press_scale_snap_reduced_motion(true)
                .child(
                    el().size(48., 48.)
                        .radius(17.)
                        .continuous_corners()
                        .center()
                        .fill(Color::srgb(color).mix(Color::BLACK, 0.08))
                        .child(icon(symbol, 25.).color(Color::WHITE)),
                )
                .child(
                    col()
                        .center()
                        .child(
                            self.home_label(name, 13.5, 500., self.primary)
                                .align(rune::Align::Center),
                        )
                        .child(self.home_label(&count, 13., 400., self.secondary)),
                ),
            Style::Liquid => row()
                .center_y()
                .min_h(64.)
                .px(14.)
                .gap(10.)
                .radius(18.)
                .fill(self.home_surface())
                .hover_fill(self.primary.alpha(0.06))
                .pressed(self, 0.97)
                .press_scale_snap_reduced_motion(true)
                .child(icon(symbol, 23.).color(self.accent))
                .child(
                    self.home_label(name, 16., 570., self.primary)
                        .min_w(0.)
                        .grow(1.),
                )
                .child(self.home_label(&count, 14., 430., self.secondary)),
        }
    }

    pub fn categories(self, items: Vec<El>, line: usize) -> El {
        if line == 1 {
            let mut list = col().w_full();
            for (i, item) in items.into_iter().enumerate() {
                if i > 0 {
                    list = list.child(self.divider(48.));
                }
                list = list.child(item);
            }
            return if self.style == Style::Liquid {
                list
            } else {
                list.px(10.)
                    .py(6.)
                    .radius(self.tokens().group_radius)
                    .fill(self.home_surface())
            };
        }
        let gap = if self.style == Style::Material {
            4.
        } else {
            12.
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
                .px(8.)
                .py(14.)
                .radius(20.)
                .continuous_corners()
                .fill(self.home_surface());
        }
        grid
    }

    /// How many categories share a line. Large type always gets more room.
    pub fn category_line(self, width: f32) -> usize {
        let roomy = width >= 600. * self.scale.max(1.);
        match self.style {
            Style::Liquid if roomy && width < 720. * self.scale.max(1.) => 2,
            _ if roomy => 4,
            Style::Liquid => 1,
            Style::Miuix if width >= 330. * self.scale => 4,
            _ if width < 270. * self.scale => 1,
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

    /// Adding music follows the categories. It is needed often, but never comes first.
    pub fn add_music(self, link: El) -> El {
        el().w_full().px(6.).pb(20.).child(link)
    }

    /// Actions below the categories share their row on iOS, and sit in a card elsewhere.
    pub fn library_actions(self, items: Vec<(&'static Icon, &str, El)>) -> El {
        if self.style != Style::Liquid {
            let links = items
                .into_iter()
                .map(|(symbol, name, item)| {
                    item.child(self.library_link(symbol, name, None).grow(1.))
                })
                .collect();
            return self.library_links(links);
        }
        items
            .into_iter()
            .fold(col().w_full(), |list, (symbol, name, item)| {
                let line = item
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
                    )
                    .child(icon(&super::library::CHEVRON, 14.).color(self.secondary.alpha(0.7)));
                list.child(self.divider(48.)).child(line)
            })
    }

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

    pub fn library_strip(self, width: f32) -> Option<(El, f32)> {
        if self.style != Style::Liquid {
            return None;
        }
        let side = ((width - 56.) / 2.65).clamp(104., 168.) * self.scale.min(1.5);
        let strip = row()
            .key("library-covers")
            .w_full()
            .gap(14.)
            .px(8.)
            .pb(14.)
            .scroll_x()
            .scroll_edge_fade(20.)
            .scroll_mouse_drag(true);
        Some((strip, side))
    }

    pub fn song_group(self) -> El {
        let group = col().w_full();
        match self.style {
            Style::Liquid => group,
            Style::Material => group.gap(3.),
            Style::Miuix => group.radius(22.).continuous_corners().fill(self.surface()),
        }
    }

    pub fn append_song(self, mut group: El, position: usize, line: El) -> El {
        if self.style == Style::Liquid && position > 0 {
            group = group.child(self.divider(74.));
        }
        let line = if self.style == Style::Material {
            line.radius(18.).fill(self.surface())
        } else {
            line
        };
        group.child(line)
    }
}

mod preferences;
pub(super) use preferences::{CHECK, Field, PALETTE};

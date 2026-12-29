use super::*;
use crate::knob::Press;
use crate::{
    State, art,
    library::CHEVRON,
    settings::{ArtistPage, ArtworkStyle, PlayerView},
};
use rune::{Align, text};

pub(crate) const PALETTE: Icon = Icon {
    name: "song-palette",
    view: 24.,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.8"><path d="M12 3a9 9 0 1 0 0 18q2 0 1-3t3-3q5 1 5-3a9 9 0 0 0-9-9Z"/><circle cx="7" cy="12" r=".6"/><circle cx="10" cy="8" r=".6"/><circle cx="15" cy="8" r=".6"/><circle cx="17" cy="11" r=".6"/></g>"#,
};
const DOWN: Icon = Icon {
    name: "song-down",
    view: 24.,
    body: r#"<path d="m5 9 7 7 7-7" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="2"/>"#,
};
pub(crate) const CHECK: Icon = Icon {
    name: "song-check",
    view: 24.,
    body: r#"<path d="m4 12 5 5 11-11" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="2.5"/>"#,
};

pub(crate) enum Field {
    Style,
    Value,
    Destination(&'static Icon, u32),
}

impl Layout {
    fn settings_icon(self, color: u32) -> (Color, Color) {
        if self.style == Style::Liquid && self.dynamic {
            (self.accent, self.on_accent())
        } else {
            (Color::srgb(color), Color::WHITE)
        }
    }

    pub fn style_sample(self, style: Style, selected: bool) -> El {
        let ink = Color::srgb(style.tokens(self.dark).accent);
        let sample = el().size(36., 36.).center().fill(ink);
        let sample = match style {
            Style::Liquid => sample
                .radius(18.)
                .gradient(ink.mix(Color::WHITE, 0.28), ink)
                .border_gradient(1., Color::WHITE.alpha(0.65), Color::WHITE.alpha(0.12)),
            Style::Material => sample.corners([15., 5., 15., 5.]),
            Style::Miuix => sample.radius(10.).continuous_corners(),
        };
        sample.child(
            rune::icon(&CHECK, 22.)
                .color(self.background)
                .opacity(if selected { 1. } else { 0. }),
        )
    }

    pub fn page_content(self, content: El, nested: bool, reduced: bool) -> El {
        if reduced {
            return content.mount_whole().transition(rune::Transition::none());
        }
        let direction = if nested { 1. } else { -1. };
        let mut enter = match self.style {
            Style::Liquid => rune::Transition::offset(28. * direction, 0.),
            Style::Material => rune::Transition::offset(0., 14. * direction),
            Style::Miuix => rune::Transition::offset(16. * direction, 0.),
        };
        // One incoming layer, with no old labels fading over the new rows.
        enter.insertion.opacity = 0.55;
        content
            .transition(enter)
            .transition_motion(super::PANEL_SWITCH, rune::Anim::INSTANT)
    }

    pub fn preferences_header(self, title: &str, back: El, nested: bool) -> El {
        let bar = row()
            .w_full()
            .center_y()
            .px(16.)
            .min_h(64.)
            .gap(10.)
            .child(back);
        let font = match (self.style, nested) {
            (Style::Miuix, false) => TextStyle::new(32. * self.scale, 400.),
            (Style::Material, false) => TextStyle::new(34. * self.scale, 450.),
            // Keep long section names such as Appearance on one line in
            // the fixed toolbar, independently of the scrollable rows.
            _ if nested => Self {
                scale: self.scale.min(1.65),
                ..self
            }
            .page_font(true),
            _ => self.page_font(false),
        };
        let title = Self::panel_text(title, font, self.primary)
            .wrap_anywhere()
            .grow(1.)
            .min_w(0.);
        match (self.style, nested) {
            (Style::Liquid, true) => bar.child(title.align(Align::Center)).child(el().w(48.)),
            _ => bar.child(title),
        }
    }

    pub fn preference_section(self, title: &str) -> El {
        let material = self.style == Style::Material;
        text(title)
            .font(TextStyle::new(
                14. * self.scale,
                if material { 610. } else { 440. },
            ))
            .color(if material {
                self.accent
            } else {
                self.secondary
            })
            .pt(14.)
            .px(if material { 0. } else { 15. })
            .wrap_anywhere()
    }

    /// Settings rows are lower with a pointer, as in macOS.
    pub fn row_height(self) -> f32 {
        if self.dense { 44. } else { 56. }
    }

    pub fn row_font(self, size: f32) -> f32 {
        if self.dense { size - 2. } else { size }
    }

    /// The name above a card, and the explanation below it.
    pub fn settings_heading(self, title: &str) -> El {
        if self.style != Style::Liquid {
            return self.preference_section(title);
        }
        let (size, tint) = if self.dense {
            (14., self.primary)
        } else {
            (15., self.secondary)
        };
        self.preference_label(title, size, 620., tint)
            .pt(12.)
            .px(16.)
    }

    pub fn footnote(self, note: &str) -> El {
        self.preference_label(note, 13., 420., self.secondary)
            .w_full()
            .px(16.)
            .pb(4.)
    }

    /// The card that opens a section on the phone, as in iOS.
    pub fn section_intro(self, symbol: &'static Icon, color: u32, title: &str, about: &str) -> El {
        let (solid, ink) = self.settings_icon(color);
        col()
            .w_full()
            .px(16.)
            .py(16.)
            .gap(4.)
            .radius(self.tokens().group_radius)
            .continuous_corners()
            .fill(self.group_surface())
            .child(
                el().size(56., 56.)
                    .radius(14.)
                    .continuous_corners()
                    .gradient(solid.mix(Color::WHITE, 0.16), solid)
                    .center()
                    .child(icon(symbol, 34.).color(ink)),
            )
            .child(self.preference_label(title, 22., 680., self.primary).pt(6.))
            .child(self.preference_label(about, 15., 420., self.secondary))
    }

    /// What rows lie on. Liquid lets the page's light through.
    pub(crate) fn group_surface(self) -> Color {
        match self.style {
            Style::Liquid if self.theme.is_none() && self.tint.is_none() => {
                if self.dark {
                    Color::WHITE.alpha(0.075)
                } else {
                    Color::WHITE.alpha(0.78)
                }
            }
            _ => self.surface(),
        }
    }

    /// Liquid lists rows on the page itself. HyperOS keeps them on one card. Material
    /// gives each its own, joined by tight corners.
    pub fn preference_group(self, items: Vec<El>, inset: f32) -> El {
        let radius = self.tokens().group_radius;
        let count = items.len();
        let mut group = col().w_full();
        group = match self.style {
            Style::Material => group.gap(3.),
            Style::Liquid => group,
            Style::Miuix => group
                .radius(radius)
                .continuous_corners()
                .fill(self.surface()),
        };
        for (index, item) in items.into_iter().enumerate() {
            if self.style == Style::Liquid && index > 0 {
                group = group.child(self.divider(inset));
            }
            group = group.child(if self.style == Style::Material {
                let place = Place {
                    index,
                    count,
                    line: 1,
                };
                item.corners(place.corners(radius, 7.)).fill(self.surface())
            } else {
                item
            });
        }
        group
    }

    /// Rows of Settings. Liquid keeps them on one card here, as iOS and macOS do.
    pub fn settings_group(self, items: Vec<El>, inset: f32) -> El {
        let group = self.preference_group(items, inset);
        if self.style != Style::Liquid {
            return group;
        }
        group
            .radius(self.tokens().group_radius)
            .continuous_corners()
            .fill(self.group_surface())
    }

    pub fn settings_destinations(self, links: Vec<El>) -> El {
        let inset = if self.style == Style::Material {
            70.
        } else {
            58.
        };
        self.settings_group(links, inset)
    }

    pub fn destination_group(self, items: Vec<El>) -> El {
        if self.style != Style::Material {
            return self.preference_group(items, 58.);
        }
        let mut group = col().w_full().gap(3.);
        let count = items.len();
        for (index, item) in items.into_iter().enumerate() {
            let top = if index == 0 { 26. } else { 6. };
            let bottom = if index + 1 == count { 26. } else { 6. };
            group = group.child(
                item.corners([top, top, bottom, bottom])
                    .fill(self.surface()),
            );
        }
        group
    }

    pub fn settings_links(self, mut links: Vec<El>) -> El {
        let split = if self.style == Style::Liquid { 2 } else { 1 };
        if links.len() > split {
            let playback = links.split_off(split);
            return col()
                .w_full()
                .gap(16.)
                .child(self.settings_destinations(links))
                .child(self.settings_destinations(playback));
        }
        self.settings_destinations(links)
    }

    pub fn preference_label(self, value: &str, size: f32, weight: f32, tint: Color) -> El {
        Self::panel_text(value, TextStyle::new(size * self.scale, weight), tint).wrap_anywhere()
    }

    pub fn speed_button(self, speed: &str) -> El {
        row()
            .min_w(68. * self.scale)
            .min_h(44.)
            .center()
            .gap(4.)
            .radius(12.)
            .hover_fill(self.primary.alpha(0.07))
            .press_fill(self.accent.alpha(0.16))
            .role("button")
            .focusable(true)
            .press_on_return()
            .child(self.preference_label(speed, 15., 600., self.primary))
            .child(icon(&DOWN, 14.).color(self.secondary))
    }

    pub fn preference(self, title: &str, value: &str, field: Field, width: f32) -> El {
        let main = matches!(field, Field::Style);
        let destination = matches!(field, Field::Destination(..));
        let pick = match field {
            Field::Style => Some((&PALETTE, 0x6945dc)),
            Field::Destination(icon, tint) => Some((icon, tint)),
            Field::Value => None,
        };
        let mut line = row()
            .w_full()
            .min_h(self.row_height())
            .center_y()
            .gap(14.)
            .px(16.)
            .py(if self.dense { 6. } else { 9. })
            .focusable(true)
            .role("button")
            .label(if value.is_empty() {
                title.to_owned()
            } else {
                format!("{title}, {value}")
            })
            .radius(18.)
            .press_fill(self.accent.alpha(0.14));
        if let Some((symbol, color)) = pick {
            let (side, radius, bg, tint) = match self.style {
                Style::Liquid => {
                    let (bg, tint) = self.settings_icon(color);
                    (28., 7., bg, tint)
                }
                Style::Material if main => (46., 22., self.accent, self.surface()),
                Style::Material if destination => (40., 20., self.container(), self.accent),
                Style::Material => (40., 12., self.container(), self.accent),
                Style::Miuix if destination => (30., 9., Color::srgb(color), Color::WHITE),
                Style::Miuix => (
                    30.,
                    9.,
                    self.secondary.alpha(0.10),
                    if main { self.accent } else { self.secondary },
                ),
            };
            line = line.child(
                el().size(side, side)
                    .radius(radius)
                    .center()
                    .fill(bg)
                    .child(icon(symbol, if side > 32. { 23. } else { 19. }).color(tint)),
            );
        }
        let label = self.preference_label(
            title,
            self.row_font(if destination { 17. } else { 16. }),
            470.,
            self.primary,
        );
        if value.is_empty() {
            let line = line.child(label.grow(1.).min_w(0.));
            return if self.style == Style::Material {
                line
            } else {
                line.child(icon(&CHEVRON, 14.).color(self.secondary.alpha(0.68)))
            };
        }
        let mut labels = col().grow(1.).min_w(0.).gap(3.);
        let arrow = match self.style {
            Style::Material => {
                if main {
                    line = line.radius(28.).min_h(80.).fill(self.container());
                    labels = labels
                        .child(self.preference_label(title, 13., 550., self.primary))
                        .child(self.preference_label(value, 22., 650., self.primary));
                } else {
                    line = line.min_h(68.);
                    labels = labels.child(label).child(self.preference_label(
                        value,
                        14.,
                        460.,
                        self.secondary,
                    ));
                }
                if destination {
                    return line.child(labels);
                }
                icon(&DOWN, 20.).color(self.primary)
            }
            _ => {
                let tint = if main { self.accent } else { self.secondary };
                let stack = width < 350. * self.scale
                    || (destination && title.chars().count() + value.chars().count() > 24);
                let value = self.preference_label(
                    value,
                    self.row_font(15.),
                    if main { 550. } else { 430. },
                    tint,
                );
                if stack {
                    labels = labels.child(label).child(value);
                } else {
                    labels = row()
                        .grow(1.)
                        .min_w(0.)
                        .gap(8.)
                        .center_y()
                        .child(label.grow(1.).min_w(0.))
                        .child(
                            value
                                .max_w((width - 146.) * 0.58)
                                .align(Align::End)
                                .max_lines(if destination { 1 } else { 2 }),
                        );
                }
                icon(&CHEVRON, 14.).color(self.secondary.alpha(0.68))
            }
        };
        line.child(labels).child(arrow)
    }

    pub fn appearance_group(
        self,
        style: Option<El>,
        mode: El,
        finish: Option<El>,
        artwork: El,
        artist: El,
        vinyl: El,
    ) -> El {
        match self.style {
            Style::Material => col()
                .w_full()
                .gap(6.)
                .children(style)
                .child(self.settings_destinations(vec![mode, artwork, artist, vinyl])),
            Style::Liquid => {
                let mut rows: Vec<_> = style.into_iter().chain([mode]).collect();
                rows.extend(finish);
                rows.extend([artwork, artist, vinyl]);
                self.preference_group(rows, 56.)
            }
            Style::Miuix => col()
                .w_full()
                .gap(12.)
                .child(self.preference_group(style.into_iter().chain([mode]).collect(), 0.))
                .child(self.preference_group(vec![artwork, artist, vinyl], 0.)),
        }
    }

    pub fn finish_preview(self, metal: bool) -> El {
        let pill = el()
            .size(70., 42.)
            .radius(21.)
            .gradient(self.surface(), self.secondary.alpha(0.14))
            .shadow(2., 6., Color::BLACK.alpha(0.12));
        if metal {
            super::metal::rim(pill, 21.)
        } else {
            pill.border(1., self.primary.alpha(0.12))
        }
    }

    /// The three looks, each drawn in its own shapes and colors. Tapping one applies it.
    pub fn look_choice(self, style: Style, cover: art::PreviewCover, side: f32) -> El {
        let selected = self.style == style;
        let tokens = if selected && self.dynamic && style == Style::Liquid {
            self.tokens()
        } else {
            style.tokens(self.dark)
        };
        let accent = Color::srgb(tokens.accent);
        let page = Color::srgb(tokens.background);
        let ink = Color::srgb(if self.dark { 0xf4f2f7 } else { 0x211f29 });
        let k = side / 100.;
        let art = |w: f32, h: f32| {
            el().size(w * k, h * k)
                .pixels_fit(cover.sleeve(), rune::SurfaceFit::Fill)
        };
        let bar =
            |w: f32, h: f32, tint: Color| el().size(w * k, h * k).radius(h * k * 0.5).fill(tint);
        let panel = page.mix(ink, if self.dark { 0.12 } else { 0.07 });
        let content = match style {
            Style::Liquid => col()
                .gap(6. * k)
                .child(art(84., 56.).radius(12. * k))
                .child(bar(46., 5., ink))
                .child(bar(30., 4., ink.alpha(0.4))),
            Style::Material => col()
                .gap(4. * k)
                .child(
                    row()
                        .size(84. * k, 46. * k)
                        .radius(16. * k)
                        .fill(Color::srgb(girabrani_themes::mix(
                            tokens.background,
                            tokens.accent,
                            0.3,
                        )))
                        .padding(6. * k)
                        .center_y()
                        .justify_between()
                        .child(bar(26., 12., accent))
                        .child(art(34., 34.).radius(15. * k)),
                )
                .child(
                    row()
                        .gap(4. * k)
                        .child(
                            el().size(40. * k, 26. * k)
                                .corners([5. * k, 5. * k, 5. * k, 13. * k])
                                .fill(panel),
                        )
                        .child(
                            el().size(40. * k, 26. * k)
                                .corners([5. * k, 5. * k, 13. * k, 5. * k])
                                .fill(accent.alpha(0.35)),
                        ),
                ),
            Style::Miuix => col()
                .gap(5. * k)
                .child(
                    row()
                        .gap(5. * k)
                        .child(art(39.5, 44.).radius(9. * k))
                        .child(
                            col()
                                .gap(5. * k)
                                .child(el().size(39.5 * k, 19.5 * k).radius(8. * k).fill(panel))
                                .child(el().size(39.5 * k, 19.5 * k).radius(8. * k).fill(panel)),
                        ),
                )
                .child(
                    row()
                        .size(84. * k, 27. * k)
                        .radius(9. * k)
                        .fill(panel)
                        .center()
                        .gap(8. * k)
                        .children([0x6f8cff, 0x42cead, 0xff708c].map(|tint| {
                            el().size(13. * k, 13. * k)
                                .radius(5. * k)
                                .fill(Color::srgb(tint))
                        })),
                ),
        };
        let dock = el()
            .size(58. * k, 13. * k)
            .radius(6.5 * k)
            .fill(Color::srgb(tokens.dock.surface))
            .border(0.75, ink.alpha(0.1))
            .center()
            .child(bar(16., 6., accent));
        let radius = match self.style {
            Style::Liquid => 18.,
            Style::Material => 22.,
            Style::Miuix => 14.,
        };
        let screen = col()
            .size(side, side * 1.16)
            .radius(radius)
            .continuous_corners()
            .fill(page)
            .border(
                if selected { 2.5 } else { 1. },
                if selected {
                    self.accent
                } else {
                    self.primary.alpha(0.13)
                },
            )
            .py(8. * k)
            .justify_between()
            .child(content.self_center())
            .child(dock.self_center());
        col()
            .gap(8.)
            .role("radio")
            .checked(selected)
            .focusable(true)
            .label(tokens.name)
            .pressed(self, 0.96)
            .press_scale_snap_reduced_motion(true)
            .child(screen)
            .child(
                self.preference_label(
                    tokens.name,
                    13.,
                    if selected { 650. } else { 480. },
                    if selected { self.accent } else { self.primary },
                )
                .w(side)
                .align(Align::Center),
            )
    }

    pub fn look_picker(self, choices: Vec<El>) -> El {
        row()
            .w_full()
            .px(12.)
            .pt(14.)
            .pb(12.)
            .justify_around()
            .radius(self.tokens().group_radius.max(20.))
            .continuous_corners()
            .fill(self.group_surface())
            .children(choices)
    }

    pub fn settings_title(self, title: &str) -> El {
        let (size, weight) = match self.style {
            Style::Liquid => (25., 740.),
            Style::Material => (27., 560.),
            Style::Miuix => (25., 430.),
        };
        self.home_label(title, size, weight, self.primary)
    }

    /// The plain capsule that marks a choice, as in iOS, or its metal rim when that finish is on.
    fn pane(self, base: El, radius: f32) -> El {
        let base = base.radius(radius);
        let tint = if self.dynamic {
            Color::WHITE.mix(self.accent, 0.55)
        } else {
            Color::WHITE
        };
        let base = match (self.dark, self.metal) {
            (false, true) => base
                .fill(Color::WHITE)
                .shadow(1., 5., Color::BLACK.alpha(0.14)),
            (true, true) => base.gradient(tint.alpha(0.24), tint.alpha(0.11)),
            (false, false) => base.fill(Color::WHITE),
            (true, false) => base.fill(tint.alpha(0.22)),
        };
        if self.metal {
            super::metal::rim(base, radius)
        } else {
            base
        }
    }

    /// A line of the Settings index. The mark is one element that slides between lines.
    pub fn index_link(
        self,
        title: &str,
        symbol: &'static Icon,
        color: u32,
        open: bool,
        works: bool,
    ) -> El {
        let (height, radius) = match self.style {
            Style::Liquid => (44., 10.),
            Style::Material => (50., 25.),
            Style::Miuix => (48., 14.),
        };
        let mark = open.then(|| {
            let mark = el()
                .key("index-mark")
                .absolute(0., 0.)
                .w_full()
                .h_full()
                .radius(radius);
            let mark = match self.style {
                Style::Liquid => mark.continuous_corners().fill(self.accent),
                Style::Material => mark.fill(self.container()),
                Style::Miuix => mark
                    .continuous_corners()
                    .fill(self.accent.alpha(if self.dark { 0.20 } else { 0.12 })),
            };
            mark.matched("settings-index")
                .matched_in_place()
                .matched_motion(rune::Curve::tween(0.26, super::SETTLE))
                .inert()
        });
        let (solid, glyph) = self.settings_icon(color);
        let tile = match self.style {
            Style::Liquid => el()
                .size(24., 24.)
                .radius(6.5)
                .continuous_corners()
                .gradient(solid.mix(Color::WHITE, 0.16), solid)
                .center()
                .child(icon(symbol, 15.).color(glyph)),
            // Tonal circles. The open one lights up and turns into a rounded square.
            Style::Material => {
                let (fill, ink) = if open {
                    (self.accent, self.background)
                } else {
                    (self.container().alpha(0.72), self.accent)
                };
                el().size(34., 34.)
                    .radius(if open { 11. } else { 17. })
                    .motion(rune::Spring::new(0.36, 0.3))
                    .fill(fill)
                    .center()
                    .child(icon(symbol, 19.).color(ink))
            }
            Style::Miuix => el()
                .size(28., 28.)
                .radius(9.)
                .continuous_corners()
                .fill(solid)
                .center()
                .child(icon(symbol, 17.).color(Color::WHITE)),
        };
        let ink = if open && self.style == Style::Liquid {
            self.on_accent()
        } else if open {
            self.accent
        } else {
            self.primary
        };
        let weight = match (self.style, open) {
            (Style::Miuix, false) => 420.,
            (Style::Miuix, true) => 540.,
            (Style::Liquid, _) => 510.,
            (_, false) => 510.,
            (_, true) => 650.,
        };
        row()
            .w_full()
            .min_h(height)
            .px(if self.style == Style::Material {
                8.
            } else {
                9.
            })
            .gap(12.)
            .center_y()
            .radius(radius)
            .role("button")
            .focusable(true)
            .press_on_return()
            .label(title)
            .a11y_selected(open)
            .hover_fill(self.primary.alpha(0.06))
            .press_fill(self.primary.alpha(0.10))
            .children(mark)
            .child(
                tile.key("index-icon")
                    .opacity(if works { 1. } else { 0.42 }),
            )
            .child(
                self.home_label(
                    title,
                    14.5,
                    weight,
                    ink.alpha(if works { 1. } else { 0.45 }),
                )
                .key("index-name")
                .grow(1.)
                .min_w(0.),
            )
    }

    /// Exclusive choices side by side.
    pub fn segments(self, choices: Vec<El>) -> El {
        let line = row().children(choices);
        match self.style {
            Style::Material => line.gap(3.),
            Style::Liquid => line
                .padding(2.)
                .gap(2.)
                .radius(16.)
                .fill(self.primary.alpha(0.08)),
            Style::Miuix => line
                .padding(3.)
                .gap(2.)
                .radius(13.)
                .continuous_corners()
                .fill(self.primary.alpha(0.06)),
        }
    }

    pub fn segment(self, group: &str, name: &str, [index, count]: [usize; 2], chosen: bool) -> El {
        let base = el()
            .center()
            .role("radio")
            .checked(chosen)
            .focusable(true)
            .press_on_return()
            .label(name);
        let label = |weight: f32, ink: Color| {
            self.preference_label(name, 13.5, weight, ink)
                .key("segment-name")
        };
        if self.style == Style::Material {
            // Connected buttons: the chosen one rounds off and lights up.
            let place = Place {
                index,
                count,
                line: count,
            };
            let (corners, fill, ink) = if chosen {
                ([20.; 4], self.accent, self.background)
            } else {
                (place.corners(20., 8.), self.container(), self.primary)
            };
            return base
                .h(40.)
                .px(17.)
                .corners(corners)
                .motion(rune::Spring::new(0.36, 0.3))
                .fill(fill)
                .hover_fill(fill.mix(self.primary, 0.10))
                .press_fill(fill.mix(self.primary, 0.18))
                .pressed(self, 0.96)
                .press_scale_snap_reduced_motion(true)
                .child(label(if chosen { 660. } else { 540. }, ink));
        }
        // As high as in iOS.
        let (height, radius) = if self.style == Style::Liquid {
            (28., 14.)
        } else {
            (34., 10.)
        };
        let mark = chosen.then(|| {
            let mark = el()
                .key("segment-mark")
                .absolute(0., 0.)
                .w_full()
                .h_full()
                .radius(radius);
            let mark = if self.style == Style::Liquid {
                self.pane(mark, radius)
            } else {
                mark.continuous_corners().fill(self.accent)
            };
            mark.matched(format!("segment-{group}"))
                .matched_in_place()
                .matched_motion(rune::Curve::tween(0.24, super::SETTLE))
                .inert()
        });
        let ink = match (self.style, chosen) {
            (Style::Miuix, true) if self.dark => self.background,
            (Style::Miuix, true) => Color::WHITE,
            (_, true) => self.primary,
            _ => self.primary.alpha(0.70),
        };
        base.h(height)
            .px(14.)
            .radius(radius)
            .hover_fill(self.primary.alpha(if chosen { 0. } else { 0.06 }))
            .children(mark)
            .child(label(if chosen { 640. } else { 520. }, ink))
    }

    pub fn style_preview(self, style: Style, cover: art::PreviewCover) -> El {
        let tokens = style.palette(self.dark, self.theme, self.dynamic);
        let accent = Color::srgb(tokens.accent);
        let cover = el().pixels_fit(cover.sleeve(), rune::SurfaceFit::Fill);
        let hero = match style {
            Style::Liquid => cover.size(54., 36.).radius(6.),
            Style::Material => row()
                .size(54., 36.)
                .radius(10.)
                .center_y()
                .gap(4.)
                .px(4.)
                .fill(self.container())
                .child(cover.size(28., 28.).corners([12., 5., 12., 5.]))
                .child(el().size(12., 10.).radius(4.).fill(accent)),
            Style::Miuix => row()
                .size(54., 36.)
                .center_y()
                .gap(4.)
                .child(cover.size(27., 27.).radius(5.))
                .child(
                    col()
                        .gap(4.)
                        .child(el().size(22., 4.).radius(2.).fill(self.primary))
                        .child(el().size(14., 3.).radius(1.5).fill(self.secondary)),
                ),
        };
        let mut bar = row()
            .size(54., 15.)
            .radius(tokens.dock_radius / 5.)
            .fill(Color::srgb(tokens.dock.surface))
            .center()
            .gap(5.)
            .shadow(1., 4., Color::BLACK.alpha(0.12))
            .child(el().size(10., 7.).radius(4.).fill(accent));
        for _ in 0..3 {
            bar = bar.child(
                el().size(5., 5.)
                    .radius(2.5)
                    .fill(self.secondary.alpha(0.65)),
            );
        }
        col()
            .size(66., 72.)
            .radius(12.)
            .center()
            .gap(6.)
            .fill(Color::srgb(tokens.background))
            .child(hero)
            .child(bar)
    }

    pub fn visual_choice(self, key: &str, title: &str, preview: El, selected: bool) -> El {
        let radius = self.tokens().group_radius;
        let mut item = row()
            .key(key)
            .w_full()
            .center_y()
            .padding(12.)
            .gap(12.)
            .role("radio")
            .checked(selected)
            .label(title)
            .focusable(true)
            .radius(radius)
            .press_fill(self.accent.alpha(0.14));
        if selected && self.style != Style::Liquid {
            item = item.fill(self.accent.alpha(0.10));
        }
        item.child(preview)
            .child(
                self.preference_label(title, 16., 560., self.primary)
                    .min_w(0.)
                    .grow(1.),
            )
            .child(self.radio(selected))
    }

    pub fn artwork_preview(self, cover: art::PreviewCover, style: ArtworkStyle) -> El {
        let bg = Color::srgb(self.style.player_colors(cover.palette(), self.dark).base);
        let frame = el()
            .size(66., 72.)
            .center()
            .fill(bg)
            .radius(12.)
            .clip_rounded(12.);
        match style {
            ArtworkStyle::FullBleed => frame
                .pixels_fit(cover.sleeve(), rune::SurfaceFit::Fill)
                .child(
                    el().w_full()
                        .h(34.)
                        .absolute(0., 38.)
                        .gradient(bg.alpha(0.), bg),
                ),
            ArtworkStyle::Square => frame.child(
                el().size(48., 48.)
                    .radius(self.tokens().player.radius * 0.3)
                    .pixels(cover.sleeve()),
            ),
        }
    }

    /// A small window for choosing how the player arranges a song and its verses.
    pub fn lyric_view_preview(
        self,
        image: art::PreviewCover,
        view: crate::settings::LyricView,
    ) -> El {
        use crate::settings::LyricView::*;
        const W: f32 = 102.;
        const H: f32 = 70.;
        let colors = self.style.player_colors(image.palette(), true);
        let ink = Color::srgb(colors.primary);
        let cover = |side: f32| {
            el().size(side, side)
                .radius(3.)
                .pixels_fit(image.sleeve(), rune::SurfaceFit::Fill)
        };
        let bar =
            |w: f32, h: f32, light: f32| el().size(w, h).radius(h / 2.).fill(ink.alpha(light));
        let verses = |centered: bool| {
            let lines = col()
                .gap(4.5)
                .child(bar(26., 3., 0.28))
                .child(bar(33., 3.5, 1.))
                .child(bar(28., 3., 0.42))
                .child(bar(22., 3., 0.24));
            if centered { lines.center() } else { lines }
        };
        let song = || {
            col()
                .gap(4.)
                .child(cover(27.))
                .child(bar(20., 3., 0.9))
                .child(bar(27., 2., 0.4))
        };
        let frame = row()
            .size(W, H)
            .clip_rounded(22.)
            .gradient(Color::srgb(colors.top), Color::srgb(colors.base))
            .center()
            .gap(10.);
        match view {
            Cover => frame.child(song()).child(verses(false)),
            Panorama => frame.child(verses(false)).child(song()),
            Echo => frame
                .child(
                    bar(58., 9., 0.55)
                        .fill(Color::srgb(0x49dbe7))
                        .absolute(16., 26.),
                )
                .child(
                    bar(58., 9., 0.55)
                        .fill(Color::srgb(0xff527f))
                        .absolute(28., 35.),
                )
                .child(bar(58., 9., 1.)),
            Tide => frame
                .gap(4.)
                .child(bar(20., 7., 0.9).rotate(-0.22))
                .child(bar(18., 8., 1.).offset(0., -6.))
                .child(bar(24., 7., 0.82).rotate(0.22)),
            Spotlight => frame.child(
                col()
                    .center()
                    .gap(6.)
                    .child(bar(38., 13., 1.))
                    .child(bar(48., 2., 0.5))
                    .child(bar(58., 4., 0.8)),
            ),
            Eclipse => frame
                .child(
                    cover(38.).clip_rounded(19.).child(
                        el().size(38., 38.)
                            .radius(19.)
                            .absolute(11., -4.)
                            .fill(Color::BLACK.alpha(0.85)),
                    ),
                )
                .child(verses(false)),
            Film => frame.child(
                col()
                    .center()
                    .gap(6.)
                    .child(
                        row()
                            .padding(3.)
                            .gap(2.)
                            .fill(Color::BLACK)
                            .children((0..3).map(|_| cover(23.))),
                    )
                    .child(bar(52., 5., 1.)),
            ),
            Sunburst => frame
                .child(
                    el().size(48., 48.)
                        .radius(24.)
                        .absolute(27., 11.)
                        .border(6., ink.alpha(0.56))
                        .border_dash(2., 2.),
                )
                .child(bar(58., 6., 1.)),
            Grooves => frame
                .child(
                    el().size(40., 40.)
                        .radius(20.)
                        .center()
                        .border(1., ink.alpha(0.65))
                        .child(
                            el().size(35., 35.)
                                .pixels(art::record())
                                .center()
                                .child(cover(15.).clip_rounded(7.5)),
                        ),
                )
                .child(verses(false)),
            Prism => frame
                .child(row().absolute(5., 6.).gap(3.).center_y().children(
                    [22., 38., 50., 58., 36., 44., 54., 36., 26.].map(|h| {
                        el().w(7.)
                            .h(h)
                            .clip_rounded(3.5)
                            .pixels_fit(image.sleeve(), rune::SurfaceFit::Fill)
                            .opacity(0.56)
                    }),
                ))
                .child(bar(56., 7., 1.)),
            Verses => frame.child(verses(true)),
            Cinema => frame.child(
                col()
                    .center()
                    .gap(5.)
                    .child(bar(54., 6., 1.))
                    .child(bar(34., 3., 0.4)),
            ),
            Center => frame.child(
                col()
                    .center()
                    .gap(5.)
                    .child(cover(28.))
                    .child(bar(38., 3.5, 1.))
                    .child(bar(24., 2., 0.4)),
            ),
            Card => frame.child(
                row()
                    .clip_rounded(5.)
                    .fill(Color::BLACK.alpha(0.34))
                    .center_y()
                    .child(cover(38.).radius(0.))
                    .child(
                        col()
                            .px(7.)
                            .center()
                            .gap(5.)
                            .child(bar(22., 3., 0.9))
                            .child(bar(24., 2., 0.4))
                            .child(bar(20., 3., 1.)),
                    ),
            ),
            Backdrop => frame
                .child(
                    el().absolute(0., 0.)
                        .size(W, H)
                        .pixels_fit(image.sleeve(), rune::SurfaceFit::Fill),
                )
                .child(
                    el().absolute(0., 0.)
                        .size(W, H)
                        .fill(Color::BLACK.alpha(0.46)),
                )
                .child(
                    col()
                        .h(40.)
                        .justify_end()
                        .gap(4.)
                        .child(bar(20., 3., 0.9))
                        .child(bar(27., 2., 0.5)),
                )
                .child(verses(false)),
        }
    }

    /// A small player for choosing how the real one looks.
    pub fn player_preview(
        self,
        image: art::PreviewCover,
        view: PlayerView,
        artwork: ArtworkStyle,
    ) -> El {
        const W: f32 = 94.;
        const H: f32 = 172.;
        let colors = self.style.player_colors(image.palette(), self.dark);
        let (top, base) = (Color::srgb(colors.top), Color::srgb(colors.base));
        let bar = |w: f32, h: f32, tint| el().size(w, h).radius(h / 2.).fill(tint);
        let cover = |w: f32, h: f32| {
            el().size(w, h)
                .pixels_fit(image.sleeve(), rune::SurfaceFit::Fill)
        };
        let frame = el()
            .size(W, H)
            .radius(18.)
            .clip_rounded(18.)
            .gradient(top, base);
        let frame = match view {
            PlayerView::Fluid => frame.child(
                crate::player::fluid::preview(cover(W, 104.), image.sleeve())
                    .absolute(0., 0.)
                    .clip_fade(0., 0., 0., 28.),
            ),
            PlayerView::Fullscreen => frame.child(cover(W, H).absolute(0., 0.)).child(
                el().size(W, 96.)
                    .absolute(0., H - 96.)
                    .gradient(Color::TRANSPARENT, Color::BLACK.alpha(0.68)),
            ),
            PlayerView::Classic if artwork == ArtworkStyle::FullBleed => {
                frame.child(cover(W, 100.).absolute(0., 0.)).child(
                    el().size(W, 44.)
                        .absolute(0., 57.)
                        .gradient(base.alpha(0.), base),
                )
            }
            PlayerView::Classic => {
                let radius = self.tokens().player.radius * 0.4;
                frame.child(cover(74., 74.).radius(radius).absolute(10., 18.))
            }
            PlayerView::Vinyl => {
                let mut disc = el()
                    .size(80., 80.)
                    .radius(40.)
                    .fill(Color::srgb(0x0d0d0f))
                    .absolute(7., 16.);
                for inset in [5., 10., 15.] {
                    let side = 80. - inset * 2.;
                    disc = disc.child(
                        el().size(side, side)
                            .radius(side / 2.)
                            .border(1., Color::WHITE.alpha(0.09))
                            .absolute(inset, inset),
                    );
                }
                frame
                    .child(disc.child(cover(34., 34.).radius(17.).absolute(23., 23.)))
                    .child(
                        bar(2.5, 42., Color::srgb(0xd9d9de))
                            .rotate(24_f32.to_radians())
                            .absolute(75., 12.),
                    )
            }
            PlayerView::Turntable => {
                let ring = |side: f32, tint: Color| {
                    el().size(side, side)
                        .radius(side / 2.)
                        .absolute((116. - side) / 2., (116. - side) / 2.)
                        .fill(tint)
                };
                let lit = Color::srgb(image.palette().vinyl_colors()[0]);
                let disc = el()
                    .size(116., 116.)
                    .radius(58.)
                    .fill(Color::srgb(0x0d0d0f).mix(lit, 0.45))
                    .absolute(14., -10.)
                    .child(ring(84., Color::WHITE.alpha(0.55)))
                    .child(ring(82., Color::srgb(0x0d0d0f)))
                    .child(cover(48., 48.).radius(24.).absolute(34., 34.));
                frame.child(disc).child(
                    bar(2.5, 56., Color::srgb(0xd9d9de))
                        .rotate(-16_f32.to_radians())
                        .absolute(22., 14.),
                )
            }
        };
        let ink = if view == PlayerView::Fullscreen {
            Color::WHITE
        } else {
            self.primary
        };
        let dot = |side: f32| bar(side, side, ink);
        let preview = frame.child(
            col()
                .size(W, 60.)
                .absolute(0., H - 66.)
                .px(10.)
                .gap(5.)
                .child(bar(50., 6., ink))
                .child(bar(33., 4., ink.alpha(0.55)))
                .child(
                    el().size(W - 20., 3.)
                        .mt(4.)
                        .radius(2.)
                        .fill(ink.alpha(0.25))
                        .child(bar(28., 3., ink)),
                )
                .child(
                    row()
                        .w_full()
                        .center()
                        .gap(12.)
                        .child(dot(7.))
                        .child(dot(13.))
                        .child(dot(7.)),
                ),
        );
        el().padding(4.).child(preview)
    }

    pub fn player_choice(self, key: &str, title: &str, preview: El, selected: bool) -> El {
        let ring = if selected {
            self.accent
        } else {
            self.secondary.alpha(0.18)
        };
        col()
            .key(key)
            .w(106.)
            .gap(8.)
            .py(4.)
            .role("radio")
            .checked(selected)
            .label(title)
            .focusable(true)
            .pressed(self, 0.97)
            .press_scale_snap_reduced_motion(true)
            .child(preview.radius(22.).self_center().border(2., ring))
            .child(
                self.preference_label(
                    title,
                    14.,
                    560.,
                    if selected { self.accent } else { self.primary },
                )
                .w_full()
                .align(rune::Align::Center),
            )
    }

    pub fn artist_preview(self, s: &State, page: ArtistPage) -> El {
        match page {
            ArtistPage::Spotlight => {
                el().size(66., 72.)
                    .center()
                    .child(el().size(60., 60.).radius(30.).pixels(
                        if s.catalog.tracks().is_empty() {
                            art::PreviewCover::current(s).sleeve()
                        } else {
                            art::portrait(s.catalog.artist_index(s.selected))
                        },
                    ))
            }
            ArtistPage::Full => {
                self.artwork_preview(art::PreviewCover::album(s), ArtworkStyle::FullBleed)
            }
            ArtistPage::AlbumCover => {
                self.artwork_preview(art::PreviewCover::album(s), ArtworkStyle::Square)
            }
        }
    }

    /// `key` names the row that holds the switch.
    pub fn switch(self, key: &str, active: bool) -> El {
        if self.style == Style::Liquid {
            let track = if active && self.dynamic {
                self.accent
            } else if active {
                Color::srgb(0x34c759)
            } else {
                Color::srgb(if self.dark { 0xebebf5 } else { 0x3c3c43 }).alpha(0.3)
            };
            let knob = self.white_knob(key, [37., 24.], [59., 39.], false);
            let motion = if self.reduced_motion {
                rune::Spring::NONE
            } else {
                rune::Spring::new(0.21, 0.)
            };
            return row()
                .size(63., 28.)
                .radius(14.)
                .fill(track)
                .motion(motion)
                .child(
                    knob.absolute(if active { 24. } else { 2. }, 2.)
                        .frame_motion(rune::Spring::new(0.3, 0.)),
                );
        }
        let (w, h, diameter, track, thumb) = match self.style {
            Style::Material | Style::Liquid if !active => {
                (52., 32., 16., self.secondary.alpha(0.12), self.secondary)
            }
            Style::Material | Style::Liquid => (52., 32., 24., self.accent, self.surface()),
            Style::Miuix => (
                48.,
                28.,
                22.,
                if active {
                    self.accent
                } else {
                    self.secondary.alpha(0.15)
                },
                Color::WHITE,
            ),
        };
        let inset = (h - diameter) / 2.;
        let mut rail = row()
            .size(w, h)
            .radius(h / 2.)
            .fill(track)
            .motion(rune::Spring::new(0.21, 0.));
        if self.style == Style::Material && !active {
            rail = rail.border(2., self.secondary);
        }
        // A held HyperOS thumb stretches towards the middle.
        let soft = self.style == Style::Miuix;
        let long = if soft && self.held(key) {
            diameter + 6.
        } else {
            diameter
        };
        let face = el().radius(diameter / 2.).fill(thumb).center().children(
            (self.style == Style::Material && active).then(|| icon(&CHECK, 15.).color(self.accent)),
        );
        rail.child(
            if soft {
                face.size(long, diameter).inert()
            } else {
                self.knob(key, [diameter; 2], [50., 42.], false, face)
            }
            .absolute(if active { w - long - inset } else { inset }, inset)
            .frame_motion(if soft {
                rune::Anim::from(crate::knob::SOFT)
            } else {
                rune::Curve::tween(0.18, rune::Easing::EASE_OUT).into()
            }),
        )
    }

    pub fn radio(self, selected: bool) -> El {
        let tone = if selected {
            self.accent
        } else {
            self.secondary
        };
        let circle = el().size(22., 22.).radius(11.).center();
        match self.style {
            Style::Material => {
                let ring = circle.border(2., tone);
                if selected {
                    ring.child(el().size(12., 12.).radius(6.).fill(tone))
                } else {
                    ring
                }
            }
            Style::Miuix if selected => circle
                .fill(tone)
                .child(icon(&CHECK, 16.).color(self.surface())),
            _ if selected => circle.child(icon(&CHECK, 22.).color(tone)),
            _ => circle,
        }
    }

    pub fn choice_dialog(self, options: El, width: f32, max_height: f32, reduced: bool) -> El {
        let (enter, exit) = match self.style {
            Style::Liquid => (rune::Transition::scale(0.97), rune::Transition::scale(0.99)),
            Style::Material => (rune::Transition::scale(0.95), rune::Transition::scale(0.98)),
            Style::Miuix => (
                rune::Transition::offset(0., 24.),
                rune::Transition::offset(0., 12.),
            ),
        };
        // Fade the entire modal once. A second fade on the dialog itself
        // would multiply the two opacities and hide its first frames.
        let mut movement = rune::Transition::asymmetric(enter, exit);
        movement.insertion.opacity = 1.;
        let dismiss = rune::Curve::tween(0.14, rune::Easing::EASE_OUT);
        let animate = |effect| {
            if reduced {
                col().mount_whole().transition(rune::Transition::none())
            } else {
                col()
                    .transition(effect)
                    .transition_motion(super::PANEL_SWITCH, dismiss)
            }
        };
        let base = self.tint.unwrap_or_else(|| self.surface());
        let dialog = animate(movement.fade_last(0.01))
            .key("choice-panel")
            .w((width - 32.).min(560.))
            .max_h(max_height)
            .radius(self.tokens().group_radius)
            .padding(10.)
            .child(options);
        let dialog = if self.style == Style::Liquid {
            dialog
                .continuous_corners()
                .gradient(base.mix(self.accent, 0.08), base)
                .border_gradient(1., self.primary.alpha(0.18), self.primary.alpha(0.06))
                .shadow(8., 24., Color::BLACK.alpha(0.16))
        } else {
            dialog.fill(base)
        };
        let overlay = animate(rune::Transition::opacity())
            .w_full()
            .h_full()
            .absolute(0., 0.)
            .center()
            .fill(Color::BLACK.alpha(0.36));
        if self.style == Style::Miuix {
            overlay.child(el().grow(1.)).child(dialog)
        } else {
            overlay.child(dialog)
        }
    }
}

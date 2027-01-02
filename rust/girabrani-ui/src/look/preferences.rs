use super::*;
use crate::knob::Press;
use crate::{
    State, art,
    library::CHEVRON,
    settings::{ArtistPage, ArtworkStyle, PlayerView},
};
use rune::Align;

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
    Destination(SettingsIcon),
}

#[derive(Clone, Copy)]
pub(crate) enum IconTone {
    Violet,
    Rose,
    Mint,
    Blue,
    Orange,
    Neutral,
}

#[derive(Clone, Copy)]
pub(crate) struct SettingsIcon(pub &'static Icon, pub IconTone);

impl SettingsIcon {
    fn render(self, l: Layout, compact: bool, highlighted: bool) -> El {
        let Self(symbol, tone) = self;
        let base = Color::srgb(match tone {
            IconTone::Violet => 0x8555e2,
            IconTone::Rose => 0xe63261,
            IconTone::Mint => 0x079569,
            IconTone::Blue => 0x1971e3,
            IconTone::Orange => 0xe86920,
            IconTone::Neutral => 0x707687,
        });
        if l.style == Style::Liquid {
            let side = if compact { 24. } else { 28. };
            let tint = if l.theme.is_some() || (compact && highlighted) {
                if highlighted { l.accent } else { l.secondary }
            } else {
                base.mix(l.primary, if l.dark { 0.46 } else { 0.26 })
            };
            return el()
                .size(side, side)
                .shrink_by(0.)
                .radius(side * 0.30)
                .continuous_corners()
                .fill(tint.alpha(if l.dark { 0.14 } else { 0.10 }))
                .center()
                .child(icon(symbol, if compact { 16. } else { 18. }).color(tint));
        }
        if l.style == Style::Miuix {
            let size = if compact { 26. } else { 30. };
            return el()
                .size(size, size)
                .radius(size * 0.32)
                .continuous_corners()
                .gradient(base.mix(Color::WHITE, 0.19), base)
                .center()
                .child(icon(symbol, size * 0.65).color(Color::WHITE));
        }

        // Keep custom themes tonal instead of introducing unrelated hues.
        let (surface, foreground) = match tone {
            IconTone::Mint => (l.expressive_secondary(), l.expressive_on_secondary()),
            IconTone::Violet => (l.container(), l.primary),
            _ if l.theme.is_some() => (l.surface().mix(l.accent, 0.15), l.primary),
            _ => (
                l.surface().mix(base, if l.dark { 0.28 } else { 0.16 }),
                base.mix(
                    if l.dark { Color::WHITE } else { Color::BLACK },
                    if l.dark { 0.66 } else { 0.36 },
                ),
            ),
        };
        let side = if compact { 32. } else { 38. };
        el().size(side, side)
            .radius(side * 0.5)
            .fill(surface)
            .center()
            .child(icon(symbol, if compact { 18. } else { 22. }).color(foreground))
    }
}

impl Layout {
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

    pub fn preferences_header(self, title: &str, back: El, nested: bool, width: f32) -> El {
        let back = match (self.style, nested) {
            (Style::Material, false) => back.fill(self.container()).radius(20.),
            (Style::Miuix, false) => back.fill(Color::TRANSPARENT),
            _ => back,
        };
        if self.style == Style::Miuix && !nested && self.scale <= 1. {
            return col()
                .w_full()
                .px(10.)
                .child(back)
                .child(self.home_page_title(title).px(8.).pb(2.));
        }
        let gap = 10.;
        let bar = row()
            .w_full()
            .center_y()
            .px(PAGE_INSET)
            .min_h(64.)
            .gap(gap)
            .child(back);
        let centered = self.style == Style::Liquid && nested;
        let mut font = Self { scale: 1., ..self }.page_font(nested);
        let mut scale = self.scale;
        if nested {
            scale = scale.min(1.65);
        } else {
            font = self.home_font(font);
        }
        // A nested heading can wrap between words. Leave enough room beside
        // Back for its widest word, even at the largest text setting.
        let sides = if centered { 2. } else { 1. };
        let room = width - 2. * PAGE_INSET - sides * (ACTION_TARGET + gap);
        let measure = |word: &str| rune::text::measure(word, &[], font, None).0.ceil();
        let measured = if nested {
            title.split_whitespace().map(measure).fold(1., f32::max)
        } else {
            measure(title).max(1.)
        };
        scale = scale.min(((room - 2.) / measured).max(0.85));
        font.size *= scale;
        let title = Self::panel_text(title, font, self.primary)
            .wrap_anywhere()
            .grow(1.)
            .min_w(0.);
        if centered {
            bar.child(title.align(Align::Center))
                .child(el().w(ACTION_TARGET))
        } else {
            bar.child(title)
        }
    }

    pub fn preference_section(self, title: &str) -> El {
        let ink = if self.style == Style::Material {
            self.accent
        } else {
            self.primary
        };
        self.preference_label(title, 15., 610., ink).pt(12.).px(4.)
    }

    /// Settings rows are lower with a pointer, as in macOS.
    pub fn row_height(self) -> f32 {
        if self.dense { 44. } else { 56. }
    }

    pub fn row_font(self, size: f32) -> f32 {
        if self.dense { size - 2. } else { size }
    }

    pub fn settings_heading(self, title: &str) -> El {
        let tint = if self.style == Style::Material {
            self.accent
        } else {
            self.primary
        };
        self.preference_label(title, if self.dense { 14. } else { 15. }, 620., tint)
            .pt(6.)
            .px(12.)
    }

    pub fn section_intro(self, about: &str) -> El {
        self.preference_label(about, 14., 430., self.secondary)
            .key("section-intro")
            .w_full()
            .px(10.)
            .py(4.)
    }

    /// What rows lie on. Liquid lets the page's light through.
    pub(crate) fn group_surface(self) -> Color {
        match self.style {
            Style::Liquid if self.theme.is_none() && self.tint.is_none() => {
                if self.dark {
                    Color::WHITE.alpha(0.05)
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
            .border_gradient(0.75, self.primary.alpha(0.08), self.primary.alpha(0.025))
    }

    pub fn settings_index_gap(self) -> f32 {
        match self.style {
            Style::Liquid if self.dense => 12.,
            Style::Liquid => 16.,
            Style::Material => 18.,
            Style::Miuix => 12.,
        }
    }

    /// Keep separators aligned with the labels inside the phone's groups.
    pub fn settings_destinations(self, links: Vec<El>) -> El {
        match self.style {
            Style::Liquid if self.dense => col()
                .w_full()
                .children(links)
                .child(self.divider(10.).mt(6.)),
            Style::Liquid => self.settings_group(links, 54.).radius(16.),
            Style::Material => self.destination_group(links),
            Style::Miuix => self.preference_group(links, 0.).py(4.),
        }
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

    pub fn preference_label(self, value: &str, size: f32, weight: f32, tint: Color) -> El {
        Self::panel_text(
            value,
            self.home_font(TextStyle::new(size * self.scale, weight)),
            tint,
        )
        .wrap_anywhere()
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
        let destination = matches!(field, Field::Destination(_));
        let style = matches!(field, Field::Style);
        let (height, inset, weight) = match (destination, self.style) {
            (true, Style::Liquid) if !self.dense => (50., 14., 485.),
            (true, Style::Liquid) => (52., 10., 520.),
            (true, Style::Material) => (60., 16., 590.),
            (true, Style::Miuix) => (56., 16., 470.),
            (false, _) => (self.row_height(), 16., 470.),
        };
        let mut line = row()
            .w_full()
            .min_h(height)
            .center_y()
            .gap(12.)
            .px(inset)
            .py(if self.dense { 6. } else { 8. })
            .focusable(true)
            .press_on_return()
            .role("button")
            .label(if value.is_empty() {
                title.to_owned()
            } else {
                format!("{title}, {value}")
            })
            .radius(12.)
            .hover_fill(self.primary.alpha(0.06))
            .press_fill(self.accent.alpha(0.14));
        if let Field::Destination(symbol) = field {
            line = line.child(symbol.render(self, self.dense, !value.is_empty()));
        }
        let name = self.preference_label(
            title,
            self.row_font(if destination { 17. } else { 16. }),
            weight,
            self.primary,
        );
        let arrow = if self.style == Style::Material && destination {
            icon(&CHEVRON, 17.).color(self.secondary)
        } else if self.style == Style::Material {
            icon(&DOWN, 20.).color(self.secondary)
        } else {
            icon(&CHEVRON, 14.).color(self.secondary.alpha(0.68))
        };
        if value.is_empty() {
            return line.child(name.grow(1.).min_w(0.)).child(arrow);
        }

        // A long value (audio quality or a secondary sort) gets a full line
        // on a narrow phone. Both labels can wrap at larger text scales.
        let stack = (self.style == Style::Material && destination)
            || width < 350. * self.scale
            || (destination
                && (title.chars().count() + value.chars().count()) as f32 * 8. * self.scale
                    > width - 146.);
        let value = self.preference_label(
            value,
            self.row_font(15.),
            if style { 550. } else { 430. },
            if style { self.accent } else { self.secondary },
        );
        let labels = if stack {
            col()
                .gap(if self.style == Style::Material {
                    2.
                } else {
                    3.
                })
                .child(name)
                .child(value)
        } else {
            let cap = if destination { 0.72 } else { 0.62 };
            row()
                .center_y()
                .gap(8.)
                .child(name.grow(1.).min_w(0.))
                .child(value.max_w((width - 146.) * cap).align(Align::End))
        };
        line.child(labels.grow(1.).min_w(0.)).child(arrow)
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
            .w(0.)
            .grow(1.)
            .gap(6.)
            .role("radio")
            .checked(selected)
            .focusable(true)
            .press_on_return()
            .label(tokens.name)
            .pressed(self, 0.96)
            .press_scale_snap_reduced_motion(true)
            .child(screen.self_center())
            .child(
                self.preference_label(
                    tokens.name,
                    13.,
                    if selected { 650. } else { 480. },
                    if selected { self.accent } else { self.primary },
                )
                .w_full()
                .align(Align::Center),
            )
    }

    pub fn look_picker(self, choices: Vec<El>) -> El {
        row().w_full().gap(8.).py(6.).children(choices)
    }

    pub fn settings_title(self, title: &str) -> El {
        self.home_label(title, 19., 640., self.primary)
    }

    /// The mark slides independently of the app sidebar selection. Section
    /// names can span multiple lines when the user has enlarged the text.
    pub fn index_link(self, title: &str, symbol: SettingsIcon, open: bool) -> El {
        let radius = match self.style {
            Style::Liquid => 10.,
            Style::Material => 22.,
            Style::Miuix => 12.,
        };
        let mark = open.then(|| {
            el().key("index-mark")
                .absolute(0., 0.)
                .paint_order(-1)
                .w_full()
                .h_full()
                .radius(radius)
                .fill(self.accent.alpha(if self.glass { 0.10 } else { 0.13 }))
                .matched("settings-index")
                .matched_in_place()
                .matched_motion(super::PANEL_SWITCH)
                .inert()
        });
        row()
            .w_full()
            .min_h(44.)
            .px(10.)
            .py(6.)
            .gap(11.)
            .center_y()
            .radius(radius)
            .role("button")
            .focusable(true)
            .press_on_return()
            .label(title)
            .a11y_selected(open)
            .hover_fill(self.primary.alpha(0.065))
            .press_fill(self.primary.alpha(0.11))
            .child(symbol.render(self, true, open).key("index-icon"))
            .child(
                self.home_label(
                    title,
                    14.5,
                    if open { 620. } else { 510. },
                    if open { self.accent } else { self.primary },
                )
                .key("index-name")
                .grow(1.)
                .min_w(0.),
            )
            .children(mark)
    }

    pub(crate) const SEGMENT_GAP: f32 = 2.;
    const MATERIAL_SEGMENT_INSET: f32 = 12.;

    fn material_segment_font(self) -> TextStyle {
        self.home_font(TextStyle::new(13.5 * self.scale, 590.))
    }

    /// Rune caches these measurements. Reserve the complete label even when
    /// the row distributes its remaining space among several unequal choices.
    pub(crate) fn material_segment_width(self, name: &str, split_pair: bool) -> f32 {
        let inset = if split_pair {
            4.
        } else {
            Self::MATERIAL_SEGMENT_INSET
        };
        let width = rune::text::measure(name, &[], self.material_segment_font(), None).0;
        (width.ceil() + 2. * inset).max(ACTION_TARGET)
    }

    /// Exclusive choices side by side.
    pub fn segments(self, choices: Vec<El>) -> El {
        row().gap(Self::SEGMENT_GAP).children(choices)
    }

    pub fn segment(self, group: &str, name: &str, [index, count]: [usize; 2], chosen: bool) -> El {
        let base = el()
            .center()
            .role("radio")
            .checked(chosen)
            .focusable(true)
            .press_on_return()
            .label(name);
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
                (
                    place.corners(20., 8.),
                    self.surface()
                        .mix(self.primary, if self.dark { 0.03 } else { 0.08 }),
                    self.primary,
                )
            };
            return base
                .h(40.)
                .px(Self::MATERIAL_SEGMENT_INSET)
                .corners(corners)
                .motion(rune::Spring::new(0.36, 0.3))
                .fill(fill)
                .hover_fill(fill.mix(ink, 0.08))
                .press_fill(fill.mix(ink, 0.14))
                .pressed(self, 0.96)
                .press_scale_snap_reduced_motion(true)
                .child(
                    Self::panel_text(name, self.material_segment_font(), ink)
                        .wrap_anywhere()
                        .key("segment-name"),
                );
        }
        let (height, radius) = if self.style == Style::Liquid {
            (32., 9.)
        } else {
            (34., 11.)
        };
        let mark = chosen.then(|| {
            let mark = el()
                .key("segment-mark")
                .absolute(0., 0.)
                .w_full()
                .h_full()
                .radius(radius)
                .continuous_corners()
                .fill(self.accent.alpha(if self.dark { 0.16 } else { 0.10 }));
            let mark = if self.style == Style::Liquid && self.metal {
                super::metal::rim(mark, radius)
            } else {
                mark
            };
            mark.matched(format!("segment-{group}"))
                .matched_in_place()
                .matched_motion(rune::Curve::tween(0.24, super::SETTLE))
                .inert()
        });
        let ink = if chosen {
            self.selection_ink()
        } else {
            self.secondary
        };
        base.h(height)
            .px(14.)
            .radius(radius)
            .hover_fill(self.primary.alpha(if chosen { 0. } else { 0.06 }))
            .children(mark)
            .child(
                self.preference_label(name, 14., if chosen { 640. } else { 500. }, ink)
                    .key("segment-name"),
            )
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

    pub fn player_view_field(
        self,
        s: &State,
        t: &crate::strings::Strings,
        [width, height]: [f32; 2],
    ) -> El {
        let view = s.settings.player_view;
        let title = t.player_views[view as usize];
        let stacked = width < 205. + 134. * self.scale;
        let zoom = if self.dense {
            1.4
        } else if stacked {
            1.1
        } else {
            1.28
        };
        let preview = el()
            .key("player-preview")
            .size(102. * zoom, 180. * zoom)
            .center()
            .child(self.player_preview(s, view).scale(zoom))
            .inert();
        let label = col()
            .min_w(0.)
            .grow(1.)
            .gap(4.)
            .child(self.preference_label(t.player_view, 14., 510., self.secondary))
            .child(self.preference_label(title, 21., 660., self.primary));
        let label = row()
            .key("player-view-label")
            .gap(8.)
            .center_y()
            .child(label)
            .child(icon(&CHEVRON, 17.).color(self.secondary));
        let field = if stacked {
            col()
                .gap(10.)
                .child(preview.self_center())
                .child(label.w_full())
        } else {
            let field = row().gap(22.).child(preview);
            let label = label.grow(1.).min_w(0.);
            // In landscape the preview can scroll under the fold. Keep the
            // current selection visible just below the settings header.
            if height < 180. * zoom + 88. {
                field.items_start().child(label.pt(12.))
            } else {
                field.center_y().child(label)
            }
        };
        field
            .w_full()
            .px(12.)
            .py(4.)
            .role("button")
            .focusable(true)
            .press_on_return()
            .label(format!("{}, {title}", t.player_view))
            .pressed(self, 0.985)
            .press_scale_snap_reduced_motion(true)
    }

    /// One passive miniature for the live settings row and all five choices.
    /// Reuse the sleeve and transport state without mounting a second player.
    pub fn player_preview(self, s: &State, view: PlayerView) -> El {
        use crate::{controls, player};
        const W: f32 = 94.;
        const H: f32 = 172.;
        let image = art::PreviewCover::current(s);
        let artwork = s.settings.artwork;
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
            PlayerView::Vinyl | PlayerView::Turntable => {
                let (side, x, y, arm, left, angle) = if view == PlayerView::Vinyl {
                    (78., 8., 14., 40., 74., 0.39)
                } else {
                    (112., 14., -14., 56., 10., -0.32)
                };
                let label = side * 0.42;
                let disc = el()
                    .size(side, side)
                    .absolute(x, y)
                    .pixels(&art::small_record(image.palette().vinyl_colors()))
                    .center()
                    .child(cover(label, label).radius(label * 0.5));
                frame.child(disc).child(
                    welcome::arm_image(arm)
                        .origin(0.5, welcome::ARM_ORIGIN)
                        .rotate(angle)
                        .absolute(left, 6.),
                )
            }
        };
        let fullscreen = view == PlayerView::Fullscreen;
        let ink = if fullscreen {
            Color::WHITE
        } else {
            Color::srgb(colors.primary)
        };
        let (title, artist, total) = if let Some(track) = s.catalog.tracks().get(s.selected) {
            let (song, artist) = player::song_credit(&track.title, s.playback_credit(s.selected));
            (song, artist, girabrani_library::duration_ms(s.selected))
        } else {
            ("Blue Hour", "Echo Park".into(), 0)
        };
        let (at, fraction) = controls::mini_position(s, total);
        let end = if s.settings.display_remaining {
            player::total_time(total / 1000)
        } else {
            format!("-{}", player::total_time((total - at) / 1000))
        };
        let rail = if s.settings.wave_seek {
            player::wave_bars(
                s,
                Layout {
                    primary: ink,
                    accent: ink,
                    ..self
                },
                [74., 11.],
                fraction,
            )
            .map(|wave| wave.key("preview-wave"))
        } else {
            None
        }
        .unwrap_or_else(|| bar(74., 2., ink.alpha(0.24)).child(bar(74. * fraction, 2., ink)));
        let play = if s.transport_playing() {
            &controls::PLAYER_PAUSE
        } else {
            &controls::PLAYER_PLAY
        };
        let panel = !fullscreen || !s.settings.hide_controls_panel;
        let mut keys = row()
            .w(74.)
            .center()
            .gap(8.)
            .child(icon(&controls::SKIP_BACK, 10.).color(ink))
            .child(icon(play, 14.).color(ink))
            .child(icon(&controls::SKIP_FORWARD, 10.).color(ink));
        if panel && view != PlayerView::Fluid && !s.settings.hide_player_rating {
            let rating = if s.ratings.get(s.selected).is_some_and(|&score| score > 0) {
                &player::SAVED
            } else {
                &player::STAR
            };
            keys = keys.child(
                icon(rating, 9.)
                    .color(ink)
                    .absolute(0., 2.5)
                    .key("preview-rating"),
            );
        }
        let mut controls = col()
            .size(86., 66.)
            .absolute(4., H - 70.)
            .px(6.)
            .center()
            .child(Self::player_text(title, 8.5, 650., ink).w_full().truncate())
            .child(
                Self::player_text(&artist, 7., 480., ink.alpha(0.8))
                    .w_full()
                    .truncate(),
            )
            .child(el().h(12.).center().child(rail))
            .child(
                row()
                    .w_full()
                    .justify_between()
                    .child(Self::player_text(
                        &player::total_time(at / 1000),
                        6.,
                        500.,
                        ink,
                    ))
                    .child(Self::player_text(&end, 6., 500., ink)),
            )
            .child(keys.mt(3.));
        if fullscreen && panel {
            controls = controls
                .key("preview-panel")
                .radius(13.)
                .fill(Color::BLACK.alpha(0.42));
        }
        el().padding(4.)
            .child(frame.child(controls).border(1., ink.alpha(0.15)).inert())
    }

    pub fn player_choice(self, key: &str, title: &str, preview: El, selected: bool) -> El {
        let ring = if selected {
            self.accent
        } else {
            self.secondary.alpha(0.18)
        };
        col()
            .key(key)
            .w((82. * self.scale).max(106.))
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

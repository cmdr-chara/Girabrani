//! Rune counterparts of the three Compose component families.
use super::{Layout, navigation::SEARCH, strings::Strings};
use girabrani_themes::Style;
use rune::{Color, El, Icon, TextStyle, col, el, icon, row};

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

impl Layout {
    // On iOS, the mask atlas can lose labels when a player or nested page
    // replaces its artwork. Use the RGBA glyph path with a uniform tint.
    fn panel_text(value: &str, font: TextStyle, color: Color) -> El {
        let text = rune::text(value).font(font).color(color);
        #[cfg(target_os = "ios")]
        let text = text.text_gradient(rune::Gradient::horizontal(color, color));
        text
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
                .press_scale(0.94),
            Style::Material => button
                .radius(24.)
                .fill(self.primary.alpha(0.))
                .press_fill(self.accent.alpha(0.15)),
            Style::Miuix => button
                .radius(16.)
                .continuous_corners()
                .fill(self.secondary.alpha(0.09))
                .press_scale(0.91),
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

    pub fn category(self, symbol: &'static Icon, name: &str, total: usize, color: u32) -> El {
        let count = self.home_label(&total.to_string(), 14., 430., self.secondary);
        let ink = if self.dark {
            Color::srgb(color)
        } else {
            Color::srgb(girabrani_themes::mix(color, 0, 0.46))
        };
        let tile = row()
            .press_scale(0.97)
            .press_scale_snap_reduced_motion(true)
            .press_fill(self.accent.alpha(0.12));
        if self.style == Style::Liquid {
            return tile
                .center_y()
                .min_h(60.)
                .py(12.)
                .px(12.)
                .gap(10.)
                .radius(16.)
                .fill(self.home_surface())
                .child(icon(symbol, 22.).color(self.accent))
                .child(
                    self.home_label(name, 16., 560., self.primary)
                        .min_w(0.)
                        .grow(1.),
                )
                .child(count);
        }
        let (tile, leading, weight) = match self.style {
            Style::Material => {
                let disc = el()
                    .size(38., 38.)
                    .center()
                    .radius(19.)
                    .fill(ink.alpha(0.16))
                    .child(icon(symbol, 23.).color(ink));
                let fill = Color::srgb(girabrani_themes::mix(
                    self.tokens().background,
                    color,
                    if self.dark { 0.18 } else { 0.22 },
                ));
                (tile.padding(12.).radius(26.).fill(fill), disc, 550.)
            }
            _ => (
                tile.padding(16.)
                    .radius(20.)
                    .continuous_corners()
                    .fill(self.home_surface()),
                icon(symbol, 24.).color(self.accent),
                400.,
            ),
        };
        let labels = col()
            .min_w(0.)
            .grow(1.)
            .gap(2.)
            .child(self.home_label(name, 17., weight, self.primary))
            .child(count);
        tile.center_y()
            .min_h(if self.style == Style::Material {
                74.
            } else {
                80.
            })
            .gap(12.)
            .child(leading)
            .child(labels)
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

    pub fn library_links(self, items: Vec<El>) -> El {
        match self.style {
            Style::Liquid => self.preference_group(items, 47.),
            Style::Material => self.destination_group(items),
            Style::Miuix => items.into_iter().fold(col().w_full(), El::child),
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
pub(super) use preferences::{Field, PALETTE};

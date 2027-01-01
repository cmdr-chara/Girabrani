//! Action rows and buttons shared across full pages, settings and panels.
use super::*;

impl Layout {
    /// Keep the label legible on a wash of the same accent.
    pub(super) fn selection_ink(self) -> Color {
        self.accent
            .mix(self.primary, if self.dark { 0.36 } else { 0.30 })
    }

    /// A large shortcut: its icon over its name, lit while it is on.
    pub fn tool_tile(self, button: El, symbol: &'static Icon, name: &str, active: bool) -> El {
        let ink = if active {
            self.selection_ink()
        } else {
            self.primary
        };
        button
            .role("button")
            .focusable(true)
            .press_on_return()
            .label(name)
            .w(0.)
            .grow(1.)
            .min_h(92.)
            .px(4.)
            .py(12.)
            .gap(9.)
            .center()
            .radius(20.)
            .continuous_corners()
            .fill(if active {
                self.accent.alpha(0.13)
            } else {
                self.primary.alpha(0.055)
            })
            .hover_fill(if active {
                self.accent.alpha(0.20)
            } else {
                self.primary.alpha(0.10)
            })
            .pressed(self, 0.97)
            .press_scale_snap_reduced_motion(true)
            .child(super::swapped(symbol, 25.).color(ink))
            .child(
                self.home_label(name, 13., 590., ink)
                    .max_lines(2)
                    .align(rune::Align::Center),
            )
    }

    /// One action on a panel: icon, name and, at the end, its current value.
    pub fn tool_row(self, button: El, symbol: &'static Icon, name: &str, value: &str) -> El {
        let leading = icon(symbol, 21.).color(self.primary.alpha(0.72));
        self.tool_row_with_leading(button, leading, name, value)
    }

    pub fn tool_row_with_leading(self, button: El, leading: El, name: &str, value: &str) -> El {
        let labels = row()
            .w(0.)
            .grow(1.)
            .min_w(0.)
            .flex_wrap()
            .center_y()
            .gap(4.)
            .py(6.)
            .child(
                self.home_label(name, 15.5, 550., self.primary)
                    .min_w(120. * self.scale.min(1.3))
                    .grow(1.),
            )
            .children((!value.is_empty()).then(|| {
                self.home_label(value, 14.5, 480., self.primary.alpha(0.72))
                    .min_w(0.)
                    .shrink()
            }));
        button
            .role("button")
            .focusable(true)
            .press_on_return()
            .label(if value.is_empty() {
                name.to_owned()
            } else {
                format!("{name}, {value}")
            })
            .w_full()
            .min_h(46.)
            .px(12.)
            .gap(14.)
            .center_y()
            .radius(13.)
            .continuous_corners()
            .hover_fill(self.primary.alpha(0.08))
            .press_fill(self.primary.alpha(0.14))
            .child(leading)
            .child(labels)
    }

    pub fn primary_action(self, key: &str, symbol: &'static Icon, label: &str) -> El {
        self.submit(key, symbol, label, true)
    }

    /// Keep a form's submit action legible before the required inputs are filled.
    pub fn submit(self, key: &str, symbol: &'static Icon, label: &str, enabled: bool) -> El {
        // Rune replaces the fill on hover and press. Keep the accent opaque
        // and move it away from the label's luminance in both states.
        let (fill, ink, hover, pressed) = if enabled {
            let fill = self.accent;
            let ink = playback_ink(fill);
            let highlight = if ink == Color::BLACK {
                Color::WHITE
            } else {
                Color::BLACK
            };
            (
                fill,
                ink,
                fill.mix(highlight, 0.09),
                fill.mix(highlight, 0.18),
            )
        } else {
            let fill = self.primary.alpha(0.09);
            (fill, self.primary.alpha(0.56), fill, fill)
        };
        row()
            .key(key)
            .role("button")
            .label(label)
            .disabled(!enabled)
            .focusable(true)
            .press_on_return()
            .w_full()
            .min_h(52.)
            .px(14.)
            .py(10.)
            .center()
            .gap(8.)
            .radius(self.tokens().group_radius.min(26.))
            .fill(fill)
            .hover_fill(hover)
            .press_fill(pressed)
            .child(icon(symbol, 22.).color(ink).key("action-icon"))
            .child(
                self.preference_label(label, 17., 650., ink)
                    .key("action-label")
                    .align(rune::Align::Center)
                    .shrink()
                    .min_w(0.),
            )
    }

    /// A command as wide as its name.
    pub fn pill(self, key: &str, name: &str) -> El {
        row()
            .key(key)
            .role("button")
            .focusable(true)
            .press_on_return()
            .label(name)
            .min_h(48.)
            .px(24.)
            .py(10.)
            .center()
            .self_center()
            .radius(24.)
            .fill(self.accent.alpha(0.16))
            .hover_fill(self.accent.alpha(0.24))
            .press_fill(self.accent.alpha(0.30))
            .child(
                self.preference_label(name, 16., 620., self.accent)
                    .align(rune::Align::Center),
            )
    }

    /// A pill for one of a few exclusive choices.
    pub fn tool_chip(self, button: El, name: &str, active: bool) -> El {
        button
            .focusable(true)
            .press_on_return()
            .label(name)
            .h(42.)
            .px(20.)
            .center()
            .radius(21.)
            .fill(if active {
                self.accent
            } else {
                self.primary.alpha(0.08)
            })
            .hover_fill(if active {
                self.accent
            } else {
                self.primary.alpha(0.14)
            })
            .pressed(self, 0.97)
            .press_scale_snap_reduced_motion(true)
            .child(self.home_label(
                name,
                15.,
                610.,
                if active {
                    self.background
                } else {
                    self.primary
                },
            ))
    }
}

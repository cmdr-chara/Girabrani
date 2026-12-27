use super::*;
use crate::art;

/// A sleeve slides out of the shelf and stops where it is stopped.
const SLIDE: rune::Spring = rune::Spring::new(0.38, 0.);

pub(crate) struct Spine<'a> {
    pub cover: usize,
    pub title: &'a str,
    pub credit: &'a str,
    /// How much music it holds, from 0 to 1.
    pub full: f32,
    pub action: &'static Icon,
    pub open: bool,
}

/// A song's share of a spine. An unknown length counts as an ordinary song.
pub(crate) fn song_full(id: usize) -> f32 {
    match girabrani_library::duration_ms(id) {
        0 => 0.25,
        length => (length as f32 / 1000. - 120.) / 360.,
    }
}

impl Layout {
    fn spine_width(self, full: f32) -> f32 {
        (28. + full.clamp(0., 1.) * 26.) * self.scale.min(1.4)
    }

    /// The card a sleeve is printed on, and the ink that reads on it.
    pub(crate) fn card(self, cover: usize) -> (Color, Color) {
        let [vivid, light, dark] = art::palette(cover).vinyl_colors().map(Color::srgb);
        let paper = match self.style {
            Style::Liquid => vivid.mix(dark, 0.42),
            Style::Material => vivid.mix(light, 0.22),
            Style::Miuix => vivid.mix(dark, 0.18),
        };
        let ink = if paper.luminance() > 0.18 {
            Color::srgb(0x111116)
        } else {
            Color::WHITE
        };
        (paper, ink)
    }

    pub(crate) fn strip_height(self, full: f32) -> f32 {
        (42. + full.clamp(0., 1.) * 26.) * self.scale.max(1.)
    }

    /// A record lying in a pile: the whole row, its words, and their ink.
    pub(crate) fn strip(self, spine: &Spine, held: bool) -> (El, El, Color) {
        let height = self.strip_height(spine.full);
        let (paper, on_paper) = self.card(spine.cover);
        // HyperOS keeps its plain cards, with the color on the edge.
        let banded = self.style == Style::Miuix;
        let ink = if banded { self.primary } else { on_paper };
        let radius = match self.style {
            Style::Liquid => 6.,
            Style::Material => 16.,
            Style::Miuix => 12.,
        };
        let mut item = row()
            .w_full()
            .h(height)
            .center_y()
            .clip_rounded(radius)
            .hover_group();
        item = if banded {
            item.fill(self.primary.alpha(if held { 0.12 } else { 0.05 }))
                .child(el().size(8., height).fill(paper).inert())
        } else {
            item.fill(paper)
        };
        if self.style == Style::Liquid {
            item = item.child(
                el().absolute(0., 0.)
                    .w_full()
                    .h(height)
                    .linear_gradient(
                        std::f32::consts::PI,
                        [
                            (0., Color::WHITE.alpha(0.28)),
                            (0.10, Color::WHITE.alpha(0.08)),
                            (0.55, Color::WHITE.alpha(0.)),
                            (1., Color::BLACK.alpha(0.20)),
                        ],
                    )
                    .inert(),
            );
        }
        if held {
            item = item.shadow(6., 18., Color::BLACK.alpha(0.35));
        }
        // The sleeve slides out from the edge under the pointer.
        let cover = el()
            .key("cover")
            .animated_width(if spine.open { height } else { 0. }, SLIDE)
            .shrink_by(0.)
            .h(height)
            .clip_rounded(0.)
            .inert()
            .children(spine.open.then(|| {
                el().absolute(0., 0.)
                    .size(height, height)
                    .pixels(art::sleeve(spine.cover))
            }));
        let words = row()
            .grow(1.)
            .min_w(0.)
            .h_full()
            .center_y()
            .pl(12.)
            .gap(8.)
            .child(
                self.home_label(spine.title, 14., 680., ink)
                    .truncate()
                    .min_w(0.),
            )
            .child(
                self.home_label(spine.credit, 12.5, 460., ink.alpha(0.86))
                    .truncate()
                    .w(0.)
                    .grow(1.),
            );
        (item.child(cover), words, ink)
    }

    /// Up to four sleeves of a playlist, standing side by side.
    pub(crate) fn thin_spines(self, covers: &[usize]) -> El {
        row().gap(2.).children(covers.iter().map(|&cover| {
            el().size(7., 34.)
                .radius(if self.style == Style::Liquid { 2. } else { 3.5 })
                .fill(self.card(cover).0)
        }))
    }

    pub(crate) fn spine_gap(self) -> f32 {
        match self.style {
            Style::Liquid => 3.,
            Style::Material => 6.,
            Style::Miuix => 5.,
        }
    }

    /// A record standing on a shelf. Pulled out, it shows its cover beside the spine.
    pub(crate) fn spine(self, spine: &Spine, height: f32) -> El {
        let thick = self.spine_width(spine.full);
        let (paper, ink) = self.card(spine.cover);
        let radius = match self.style {
            Style::Liquid => 5.,
            Style::Material => (thick * 0.5).min(18.),
            Style::Miuix => 9.,
        };
        let length = height - 24.;
        let line = 20. * self.scale;
        let words = row()
            .absolute((thick - length) * 0.5, (height - line) * 0.5)
            .size(length, line)
            .center_y()
            .gap(10.)
            .rotate(std::f32::consts::FRAC_PI_2)
            .child(
                self.home_label(spine.title, 13., 680., ink)
                    .truncate()
                    .min_w(0.),
            )
            .child(
                self.home_label(spine.credit, 12., 450., ink.alpha(0.86))
                    .truncate()
                    .w(0.)
                    .grow(1.),
            );
        let mut back = el().absolute(0., 0.).size(thick, height).fill(paper);
        // Card catches light along its folded edges. The flat styles keep it flat.
        if self.style == Style::Liquid {
            back = back.child(el().absolute(0., 0.).size(thick, height).linear_gradient(
                std::f32::consts::FRAC_PI_2,
                [
                    (0., Color::WHITE.alpha(0.30)),
                    (0.07, Color::WHITE.alpha(0.10)),
                    (0.5, Color::WHITE.alpha(0.)),
                    (0.9, Color::BLACK.alpha(0.12)),
                    (1., Color::BLACK.alpha(0.30)),
                ],
            ));
        }
        let mut record = el()
            .animated_width(if spine.open { thick + height } else { thick }, SLIDE)
            .shrink_by(0.)
            .h(height)
            .clip_rounded(radius)
            .fill(paper)
            .hover_group()
            .role("button")
            .focusable(true)
            .label(format!("{}, {}", spine.title, spine.credit))
            .pressed(self, 0.98)
            .press_scale_snap_reduced_motion(true)
            .child(back.child(words).inert());
        if spine.open {
            let side = 46.;
            record = record.child(
                el().key("front")
                    .transition(rune::Transition::opacity())
                    .transition_motion(rune::Anim::INSTANT, rune::Curve::tween(0.3, SETTLE))
                    .absolute(thick, 0.)
                    .size(height, height)
                    .inert()
                    .pixels(art::tile(spine.cover))
                    .child(
                        el().absolute(height - side - 12., height - side - 12.)
                            .size(side, side)
                            .radius(if self.style == Style::Material {
                                16.
                            } else {
                                side * 0.5
                            })
                            .fill(paper)
                            .center()
                            .child(icon(spine.action, 22.).color(ink)),
                    ),
            );
        }
        record
    }

    pub(crate) fn spines(self, records: Vec<El>) -> El {
        row()
            .w_full()
            .gap(self.spine_gap())
            .scroll_x()
            .scroll_edge_fade(20.)
            .scroll_mouse_drag(true)
            .children(records)
    }
}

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

    fn spine_gap(self) -> f32 {
        match self.style {
            Style::Liquid => 3.,
            Style::Material => 6.,
            Style::Miuix => 5.,
        }
    }

    /// A record standing on a shelf. Pulled out, it shows its cover beside the spine.
    pub(crate) fn spine(self, spine: &Spine, height: f32) -> El {
        let thick = self.spine_width(spine.full);
        let [vivid, light, dark] = art::palette(spine.cover).vinyl_colors().map(Color::srgb);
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

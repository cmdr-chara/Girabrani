use super::{Layout, State, artwork};
use rune::{Color, El, LineCap, Path, Shape, SurfaceFit, el};
use std::f32::consts::{FRAC_PI_2, TAU};

/// Move the shadow over the sleeve as the phrase opens and closes.
pub(super) fn eclipse(s: &State, l: Layout, side: f32, phase: f32) -> El {
    let size = side * 0.76;
    let mut moon = el()
        .size(size, size)
        .clip_rounded(size * 0.5)
        .fill(l.accent)
        .border(1., l.primary.alpha(0.65));
    if let Some(image) = artwork(s) {
        moon = moon.pixels_fit(image, SurfaceFit::Fill);
    }
    let shade = l.background.mix(Color::BLACK, 0.70);
    let shadow = el()
        .size(size, size)
        .radius(size * 0.5)
        .absolute(size * (0.08 + 0.94 * phase), -size * 0.06)
        .radial_gradient(
            [0.5, 0.5],
            size * 0.51,
            [
                (0., shade),
                (0.87, shade.alpha(0.97)),
                (1., shade.alpha(0.58)),
            ],
        );
    let orbit = |angle: f32| {
        el().size(side, side * 0.35)
            .absolute(0., side * 0.325)
            .radius(side * 0.175)
            .border(1., l.accent.alpha(0.54))
            .rotate(angle)
            .rotate_motion(rune::Spring::NONE)
    };
    let angle = phase * 0.56 - 0.62;
    let star = side * 0.032;
    let (sin, cos) = angle.sin_cos();
    el().size(side, side)
        .center()
        .inert()
        .radial_gradient(
            [0.5, 0.5],
            side * 0.5,
            [
                (0., l.accent),
                (0.75, l.accent.alpha(0.38)),
                (1., l.accent.alpha(0.)),
            ],
        )
        .child(orbit(angle))
        .child(moon.child(shadow))
        .child(
            el().size(star, star)
                .radius(star / 2.)
                .absolute(
                    side * (0.5 + cos * 0.5) - star / 2.,
                    side * (0.5 + sin * 0.5) - star / 2.,
                )
                .fill(l.primary)
                .shadow(0., 12., l.accent),
        )
}

/// A traveling contact sheet. A single turn of the strip advances one frame.
pub(super) fn film(s: &State, l: Layout, width: f32, height: f32, progress: f32) -> El {
    let image = artwork(s);
    let frame = height * 1.48;
    let pitch = frame + 6.;
    let count = (width / pitch).ceil() as i32 + 2;
    let mut strip = el()
        .size(width, height)
        .clip_fade_x(width * 0.11)
        .fill(Color::BLACK.alpha(0.72))
        .inert();
    for i in -1..count {
        let x = (i as f32 - progress) * pitch;
        let center = (x + frame / 2. - width / 2.) / width;
        let scale = 1. + center.abs() * 0.42;
        let mut still = el()
            .absolute(x, height * 0.1)
            .size(frame, height * 0.8)
            .clip_rounded(4.)
            .fill(l.accent)
            .opacity((1. - center.abs() * 1.55).max(0.22));
        if let Some(image) = image {
            still = still.child(
                el().size(frame * scale, height * 0.8 * scale)
                    .absolute(frame * (1. - scale) / 2., height * (1. - scale) * 0.4)
                    .pixels_fit(image, SurfaceFit::Fill),
            );
        }
        strip = strip.child(still);
    }
    let spacing = pitch / 11.;
    let mut holes = Path::new();
    for i in 0..(width / spacing).ceil() as usize + 1 {
        let x = (i as f32 - (progress * 11.).fract()) * spacing;
        for y in [height * 0.05, height * 0.95] {
            holes = holes.move_to([x, y]).line_to([x + spacing * 0.45, y]);
        }
    }
    strip.child(
        el().absolute(0., 0.)
            .size(width, height)
            .shape(Shape::new().stroke_path(
                &holes,
                height * 0.04,
                LineCap::Butt,
                l.primary.alpha(0.54),
            )),
    )
}

/// Draw one pair of paths, independent of the number of spokes. The number
/// of peaks follows the length of the line and the bright edge marks its phase.
pub(super) fn sunburst(l: Layout, [w, h]: [f32; 2], phase: f32, peaks: usize) -> El {
    let radius = (h * 0.49).min(w * 0.65);
    let mut lit = Path::new();
    let mut dim = Path::new();
    for i in 0..120 {
        let t = i as f32 / 120.;
        let angle = t * TAU - FRAC_PI_2;
        let (y, x) = angle.sin_cos();
        let point = |r: f32| [w * 0.5 + x * r * radius, h * 0.5 + y * r * radius];
        let wave = (angle * peaks as f32 + TAU * phase).sin();
        let height = 0.82 + 0.11 * wave + 0.06 * (angle * 21. - phase * TAU).cos();
        if t <= phase {
            lit = lit.move_to(point(0.54)).line_to(point(height));
        } else {
            dim = dim.move_to(point(0.54)).line_to(point(height));
        }
    }
    let stroke = (radius * 0.012).max(1.);
    el().absolute(0., 0.)
        .size(w, h)
        .inert()
        .clip_rounded(0.)
        .shape(
            Shape::new()
                .stroke_path(&dim, stroke, LineCap::Round, l.primary.alpha(0.16))
                .stroke_path(&lit, stroke, LineCap::Round, l.accent.alpha(0.78)),
        )
        .child(el().size(w, h).absolute(0., 0.).linear_gradient(
            std::f32::consts::PI,
            [
                (0., Color::TRANSPARENT),
                (0.44, l.background.alpha(0.94)),
                (0.58, l.background.alpha(0.94)),
                (1., Color::TRANSPARENT),
            ],
        ))
}

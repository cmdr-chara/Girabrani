// All three effects use the existing glyphs or logo as their alpha mask.
fn coverage(uv: vec2f, d: vec2f) -> f32 {
    let ortho = vec2f(d.x, -d.y);
    return 0.25 * (rune_sample(uv + d).a + rune_sample(uv - d).a
        + rune_sample(uv + ortho).a + rune_sample(uv - ortho).a);
}

// A stationary point on the lettering catches the moving band. Test the alpha at
// the same point for every pixel of the star so it never glitters in empty space.
fn glint(uv: vec2f, size: vec2f, sweep: f32, logo: bool) -> f32 {
    let p = uv * size;
    let cell = vec2f(31., clamp(size.y, 26., 42.));
    let tile = floor(p / cell);
    let odd = fract((tile.x + tile.y) * 0.5);
    var center = (tile + vec2f(0.5, 0.30 + odd * 0.72)) * cell;
    let t = 1. - smoothstep(0., 0.088, abs(center.x / size.x - sweep));
    if (t <= 0.) { return 0.; }
    var ink = rune_sample(center / size).a;
    if (logo) {
        // Thin cursive strokes can miss the grid. Pick the strongest nearby stroke.
        let anchor = center;
        for (var i = 0; i < 4; i++) {
            let candidate = anchor + vec2f(f32(i % 2) - 0.5, f32(i / 2) - 0.5) * 7.;
            let a = rune_sample(candidate / size).a;
            if (a > ink) {
                center = candidate;
                ink = a;
            }
        }
    }
    let mask = smoothstep(0.08, 0.6, ink);
    let d = abs(p - center) / (0.25 + 0.75 * t);
    let ray = max(0., 1. - min(d.x, d.y) * 1.35);
    let star = ray * (1. - smoothstep(0., 9., max(d.x, d.y)));
    let flare = 1. - smoothstep(0., 4.5, length(d));
    return mask * t * min(1., star + flare * flare);
}

@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4f {
    let uv = in.uv;
    let src = rune_sample(uv);
    let kind = rune_param(4u);
    let phase = rune_param(5u);
    let dark = rune_param(6u);
    let accent = rune_linear_to_srgb(u_rune.params[0].rgb);
    let light = mix(accent, vec3f(1.), 0.16 * dark);
    let size = max(u_rune.size, vec2f(1.));
    let ratio = rune_param(7u);
    let logo = ratio > 0.;
    let width = select(size.x, clamp(size.y * ratio, 1., size.x), logo);
    let inset = (size.x - width) * rune_param(8u) * 0.5;
    let local_x = (uv.x * size.x - inset) / width;
    let px = 1. / size;
    var glow = 0.;
    var tint = 0.;
    var gain = 1.;
    var reveal = 1.;
    var spark = 0.;
    var gleam = light;
    if (kind < 1.5) {
        let pulse = 0.5 - 0.5 * cos(6.2831853 * phase);
        glow = 0.06 + 0.56 * pulse;
        tint = 0.72 * (1. - pulse);
    } else if (kind < 2.5) {
        let sweep = mix(-0.20, 1.20, phase);
        let offset = local_x - sweep + (uv.y - 0.5) * 0.08;
        if (abs(offset) > 0.20) { return src; }
        let band = 1. - smoothstep(0.015, 0.14, abs(offset));
        let core = 1. - smoothstep(0., 0.025, abs(offset));
        gleam = mix(light, mix(vec3f(0.97, 0.62, 0.42), vec3f(0.35, 0.76, 1.), smoothstep(-0.06, 0.04, offset)), 0.56);
        if (logo) {
            gleam = mix(vec3f(1., 0.76, 0.35), vec3f(0.68, 0.82, 1.), smoothstep(-0.08, 0.06, offset));
        }
        glow = select(0.26, 0.92, logo) * band;
        tint = 0.96 * band;
        gain = 1. + 0.78 * core * dark;
        spark = glint(uv, size, (inset + sweep * width) / size.x, logo);
    } else {
        if (phase >= 1.) { return src; }
        let pen = 1. - pow(1. - phase, 1.6);
        let x = local_x + (uv.y - 0.5) * 0.033;
        let edge = mix(-0.03, 1.04, pen) - x;
        reveal = smoothstep(-0.014, 0.02, edge);
        tint = 1. - smoothstep(0., 0.075, abs(edge));
        glow = 0.32 * tint;
    }
    let base = rune_to_srgb(src);
    let ink = rune_from_srgb(vec4f(mix(base.rgb, gleam, tint) * gain, base.a * reveal));
    let soft = 0.55 * coverage(uv, px * 1.35)
        + 0.30 * coverage(uv, px * vec2f(3.4, 2.5))
        + 0.15 * coverage(uv, px * vec2f(3., 4.8));
    let halo = rune_from_srgb(vec4f(gleam, soft * glow * mix(0.46, 0.86, dark)));
    let color = ink + halo * (1. - ink.a);
    return mix(color, vec4f(1.), spark);
}

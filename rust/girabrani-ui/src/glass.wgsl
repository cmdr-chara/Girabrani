// Girabrani's glass, a port of Blood Glass (https://github.com/cmdr-chara/blood-glass).
// The rim bends a sharp view of the page while the frost under it stays put. Its color
// follows curves over the brightness behind it. One rounded surface per slot; Rune
// prepends CLIP_WGSL, and `optics.rs` fills the tables and measures.
struct Glass {
    rect: vec4f,     // device pixels, in window space
    clip: vec4f,
    fade: vec4u,
    viewport: vec4f, // target extent, scale, sRGB blend
    region: vec4f,   // valid backdrop pixels in the target: min, max
    shape: vec4f,    // corner radius (negative when continuous), lens corner radius, bleed, shorter side in points
    finish: vec4f,   // fade stops, tone (-1 dark, 0 clear, +1 light), opacity
    extra: vec4f,    // target origin, density, blur scale (negative if cache lost)
    lens: vec4f,     // push, reach, corner room, pill (held tabs carry accent RGB and lift)
    body: vec4f,     // share of big glass, unused, extra shade, sharp view radius (tab lens: row origin, pitch, flex)
    edge: vec4f,     // shadow softness and amount, outline softness, how much the outline deepens
};
@group(0) @binding(0) var<uniform> u: Glass;
@group(0) @binding(1) var backdrop: texture_2d<f32>;
@group(0) @binding(2) var close: texture_2d<f32>;
@group(0) @binding(3) var smp: sampler;
@group(0) @binding(4) var far: texture_2d<f32>;
@group(0) @binding(5) var<uniform> t: array<vec4f, 88>;

@vertex
fn vs(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4f {
    let corner = vec2f(f32(vi & 1u), f32(vi >> 1u));
    let p = u.rect.xy - u.shape.z + corner * (u.rect.zw + 2.0 * u.shape.z);
    let local = (p - u.extra.xy) / u.viewport.xy;
    return vec4f(local.x * 2.0 - 1.0, 1.0 - local.y * 2.0, 0.0, 1.0);
}

fn decode(c: vec3f) -> vec3f {
    return select(c / 12.92, pow(max((c + 0.055) / 1.055, vec3f(0.0)), vec3f(2.4)), c > vec3f(0.04045));
}

fn encode(c: vec3f) -> vec3f {
    return select(c * 12.92, 1.055 * pow(max(c, vec3f(0.0)), vec3f(1.0 / 2.4)) - 0.055, c > vec3f(0.0031308));
}

fn luma(c: vec3f) -> f32 {
    return dot(c, vec3f(0.2126, 0.7152, 0.0722));
}

// Every sampler returns perceptual sRGB values, over white or black where the backdrop is
// empty, such as inside an isolated layer.
fn sharp_at(p: vec2f) -> vec3f {
    let q = clamp(p, u.region.xy + 0.5, u.region.zw - 0.5);
    let c = textureSampleLevel(backdrop, smp, q / vec2f(textureDimensions(backdrop)), 0.0);
    var rgb = c.rgb;
    if (u.viewport.w < 0.5) {
        rgb = encode(rgb / max(c.a, 0.0001)) * c.a;
    }
    let ground = select(0.0, 1.0, u.finish.z > 0.0);
    return clamp(rgb + ground * (1.0 - c.a), vec3f(0.0), vec3f(1.0));
}

// The mean of four looks, `off` pixels out to each corner. Looks further apart
// than a pixel draw every edge twice, so sharp screens fill them in.
fn around(p: vec2f, off: f32) -> vec3f {
    if (u.viewport.z > 1.5) {
        let o = off * 1.41421;
        let sides = sharp_at(p + vec2f(o, 0.0)) + sharp_at(p - vec2f(o, 0.0))
            + sharp_at(p + vec2f(0.0, o)) + sharp_at(p - vec2f(0.0, o));
        let corners = sharp_at(p + vec2f(o, o)) + sharp_at(p + vec2f(-o, o))
            + sharp_at(p + vec2f(o, -o)) + sharp_at(p - vec2f(o, o));
        return 0.25 * sharp_at(p) + 0.125 * sides + 0.0625 * corners;
    }
    return 0.25 * (sharp_at(p + vec2f(off, off)) + sharp_at(p + vec2f(-off, off))
        + sharp_at(p + vec2f(off, -off)) + sharp_at(p - vec2f(off, off)));
}

fn within(p: vec2f) -> vec2f {
    return clamp((p - u.region.xy) / max(u.region.zw - u.region.xy, vec2f(1.0)), vec2f(0.0), vec2f(1.0));
}

// Color, and the mean square of the brightness.
fn close_at(p: vec2f) -> vec4f {
    return textureSampleLevel(close, smp, within(p), 0.0);
}

// Interleaved gradient noise hides banding in the wide, soft gradients.
fn grain(p: vec2f) -> f32 {
    return fract(52.9829189 * fract(dot(p, vec2f(0.06711056, 0.00583715)))) - 0.5;
}

// Apple's long pills end in half circles that ease into their straight sides like a continuous corner.
fn outline_at(p: vec2f, half_size: vec2f) -> f32 {
    let circle = sd_rounded(p, half_size, vec4f(u.shape.x));
    if (u.lens.w <= 0.0) { return circle; }
    let r = min(half_size.x, half_size.y);
    let upright = half_size.y > half_size.x;
    let along = select(half_size.x - abs(p.x), half_size.y - abs(p.y), upright) / r;
    let ease = smoothstep(0.5, 0.8, along) * u.lens.w
        * clamp((max(half_size.x, half_size.y) / r - 1.0) / 0.528665, 0.0, 1.0);
    if (ease <= 0.0) { return circle; }
    return mix(circle, sd_rounded(p, half_size, vec4f(-r)), ease);
}

// How an edge facing `ny` looks: its outline turned from side to top, and the rim light it catches.
fn turned(ny: f32) -> vec2f {
    let n = min(abs(ny), 1.0);
    var i = 0u;
    while (i < 7u && t[i + 1u].x < n) { i += 1u; }
    return mix(t[i].yz, t[i + 1u].yz, clamp((n - t[i].x) / (t[i + 1u].x - t[i].x), 0.0, 1.0));
}

// Small glass: a cubic of the frost's color, with the fine view and the far light laid over it.
fn small_glass(fine: vec3f, wide: vec3f, c: vec3f, busy: f32) -> vec3f {
    let d = fine - wide;
    let e = wide - c;
    let q = c * c;
    return t[21].rgb + t[22].rgb * d.r + t[23].rgb * d.g + t[24].rgb * d.b
        + t[25].rgb * e.r + t[26].rgb * e.g + t[27].rgb * e.b
        + t[28].rgb * c.r + t[29].rgb * c.g + t[30].rgb * c.b
        + t[31].rgb * q.r + t[32].rgb * q.g + t[33].rgb * q.b
        + t[34].rgb * c.r * c.g + t[35].rgb * c.g * c.b + t[36].rgb * c.r * c.b
        + t[37].rgb * q.r * c.r + t[38].rgb * q.g * c.g + t[39].rgb * q.b * c.b
        + t[40].rgb * q.r * c.g + t[41].rgb * q.r * c.b + t[42].rgb * q.g * c.r
        + t[43].rgb * q.g * c.b + t[44].rgb * q.b * c.r + t[45].rgb * q.b * c.g
        + t[46].rgb * c.r * c.g * c.b + t[47].rgb * busy;
}

// Big glass: a grey that follows the brightness behind it, then color, detail and far light.
fn big_glass(fine: vec3f, wide: vec3f, c: vec3f, busy: f32) -> vec3f {
    let x = clamp(luma(c), 0.0, 1.0) * 10.0;
    let i = 48u + 2u * min(u32(x), 9u);
    let part = x - floor(min(x, 9.0));
    let a = mix(t[i], t[i + 2u], part);     // color near, color far, grey, fine light
    let b = mix(t[i + 1u], t[i + 3u], part); // fine color, far light, contrast
    let near = luma(c);
    let grey = a.z + a.w * (luma(fine) - near) + b.y * (luma(wide) - near) + b.z * busy;
    return grey + (a.x - a.y - b.x) * (c - near) + a.y * (wide - luma(wide)) + b.x * (fine - luma(fine));
}

// Light along the rim of clear glass, by edge direction and depth. It spills past the outline.
fn rim_line(nx: f32, depth: f32) -> f32 {
    if (depth <= -1.0 || depth >= 7.0) { return 0.0; }
    let a = min(abs(nx), 1.0);
    var i = 0u;
    var j = 0u;
    while (i < 15u && side_knot(i + 1u) > a) { i += 1u; }
    while (j < 14u && depth_knot(j + 1u) <= depth) { j += 1u; }
    let across = (side_knot(i) - a) / (side_knot(i) - side_knot(i + 1u));
    let down = (depth - depth_knot(j)) / (depth_knot(j + 1u) - depth_knot(j));
    let at = i * 16u + j;
    return mix(mix(rim(at), rim(at + 1u), down), mix(rim(at + 16u), rim(at + 17u), down), across);
}

// The same light where a point covers several pixels: a bright band one point deep that dims
// inwards and towards the sides, then a faint tail below the edges that face up or down.
fn crisp_rim(ny: f32, depth: f32, scale: f32) -> f32 {
    let n = min(abs(ny), 1.0);
    let upright = pow(n, 16.0);
    let band = clamp((1.0 - depth) * scale + 0.5, 0.0, 1.0);
    let tail = 0.31 * exp(-max(depth - 1.17, 0.0) / 1.8);
    return mix(upright * tail, (0.75 * n * n + 0.25 * upright) * max(1.85 - 1.35 * depth, 0.0), band);
}

fn side_knot(i: u32) -> f32 { return t[9u + i / 4u][i % 4u]; }
fn depth_knot(i: u32) -> f32 { return t[14u + i / 4u][i % 4u]; }
fn rim(i: u32) -> f32 { return t[18u + i / 4u][i % 4u]; }

// Layers `color` over a target that blends in sRGB or in linear light.
fn finish(color: vec3f, alpha: f32) -> vec4f {
    if (u.viewport.w > 0.5) { return vec4f(color, alpha); }
    let c = clamp(color / max(alpha, 0.0001), vec3f(0.0), vec3f(1.0));
    return vec4f(decode(c) * alpha, alpha);
}

// The small copy is already diffused by the downsample pass.
fn tab_frost(at: vec2f, depth: f32) -> vec3f {
    let page = textureSampleLevel(close, smp, within(at), 0.0).rgb;
    let vivid = clamp(mix(vec3f(luma(page)), page, 1.5), vec3f(0.0), vec3f(1.0));
    let ground = select(0.14, 1.0, u.finish.z > 0.0);
    // Let the reflected artwork show through the bevel. Keep the full
    // requested density under the icons and at the opaque end of the dial.
    let bevel = 1.0 - smoothstep(1.0, 6.0, depth);
    let density = u.extra.z * (1.0 - 0.85 * bevel * (1.0 - u.extra.z));
    return mix(vivid, vec3f(ground), density);
}

const REFLECTION_GAIN: f32 = 2.0;

fn tab_glass(pos: vec4f, held: bool) -> vec4f {
    let at = pos.xy;
    let half_size = u.rect.zw * 0.5;
    let window = at + u.extra.xy;
    let p = window - u.rect.xy - half_size;
    let visible = clip_alpha_stops(window, u.clip, u.fade, u.finish.xy) * u.finish.w;
    let scale = u.viewport.z;
    let radius = min(half_size.x, half_size.y);
    let spine = half_size - radius;
    let radial = p - clamp(p, -spine, spine);
    let r = length(radial);
    let depth = (radius - r) / scale;
    let coverage = clamp(depth * scale + 0.5, 0.0, 1.0);
    let light = u.finish.z > 0.0;
    // As the lens settles, compress the reflection against its outline
    // and let the neutral selection underneath show through.
    let lift = u.lens.w;
    let opacity = visible * select(1.0, smoothstep(0.0, 0.32, lift), held);
    let shadow = select(select(0.16, 0.09, light), 0.04 * lift, held)
        * smoothstep(-u.shape.z, 0.0, depth * scale);
    if (coverage <= 0.0) { return vec4f(0.0, 0.0, 0.0, shadow * opacity); }

    let normal = radial / max(r, 0.001);
    let flex = u.body.z;
    var rgb: vec3f;
    var shine = 0.0;
    if (held) {
        // Return to the original sample at the outline so the moving rim
        // cannot skip a letter stroke or the stem of the music note.
        let lip = 1.0 - smoothstep(0.0, 10.0 * lift + 0.01, depth);
        let inside = smoothstep(0.0, 9.0, depth);
        // Magnify around each destination instead of pulling the adjacent
        // icons apart when the lens straddles a tab boundary.
        let pitch = max(u.body.y, 1.0);
        let column = fract((at.x + u.extra.x - u.body.x) / pitch) - 0.5;
        // Both sides of a tab boundary must sample the same background.
        let taper = 1.0 - smoothstep(0.30, 0.50, abs(column));
        let local_x = select(p.x, column * pitch * taper, u.body.y > 0.0);
        let zoom = vec2f(local_x, p.y) * (lift / (5.0 + lift));
        // Bow the ink towards the nearest curved edge. Ramp up from zero
        // on both sides of the bevel to keep strokes connected across it.
        let bevel = normal * (scale * lift * lip * 1.9);
        // Fold the frosted strip over the top and bottom of the raised
        // lens. Only the two reflections should reveal the sharp artwork.
        let fold = smoothstep(0.76, 1.0, abs(p.y) / half_size.y);
        let center = at - inside * (zoom + bevel) - vec2f(0.0, p.y * fold * lift * 0.20);
        let sample = sharp_at(center);
        // Only ink inside the moving lens takes on the accent. The rest of
        // each symbol retains the page's foreground as the rim passes it.
        let contrast = select(luma(sample), 1.0 - luma(sample), light);
        let ink = smoothstep(0.40, 0.81, contrast);
        // Shade the inner wall instead of covering the page with white.
        let glass = sample * (1.0 - lift * (0.03 + 0.12 * lip * lip));
        rgb = mix(glass, u.lens.rgb, ink * smoothstep(0.0, 0.55, lift));

        // Mirror the page visible between the strip and the lens outline.
        // Beyond the outline the artwork often ends at a plain page margin.
        // The two reflections roll towards the trailing edge as the
        // bubble stretches. Curve them around the shoulders of the lens.
        let wall = (abs(p.y) - half_size.y) / radius;
        let cap_y = wall / max(lift, 0.05) + 0.16 + 0.12 * flex * p.x / radius;
        if (abs(cap_y) < 0.13) {
            let cap_x = max(abs(p.x + flex * radius * 0.55) - spine.x, 0.0) * 0.32 / radius;
            let distance = length(vec2f(cap_x, cap_y));
            let spread = 0.035 * sign(p.x * p.y) * smoothstep(0.0, 0.10, cap_x);
            let bands = 1.0 - smoothstep(vec3f(0.070), vec3f(0.117),
                vec3f(distance) + vec3f(spread, 0.0, -spread));
            // Compress and diffuse a swath of the artwork into a single
            // highlight so that a hard cover edge can't bisect the reflection.
            let mirror = at - p + vec2f(p.x * 0.14 - flex * radius,
                sign(p.y) * half_size.y * (0.95 - cap_y * 0.16));
            let offset = vec2f(radius * 0.18, 0.0);
            let page = sharp_at(mirror) * 0.5
                + (sharp_at(mirror - offset) + sharp_at(mirror + offset)) * 0.25;
            let level = luma(page);
            let tone = level * mix(select(1.13, 0.68, light), 1.0, smoothstep(0.84, 1.0, level));
            // Increase contrast against the glass before feathering the bands.
            // Scaling the mask itself would flatten the colored ends.
            let reflected = tone + (page - level) * 1.55;
            let highlight = clamp(rgb + (reflected - rgb) * REFLECTION_GAIN,
                vec3f(0.0), vec3f(1.0));
            rgb = mix(rgb, highlight, bands);
        }
        let glint = dot(normal, normalize(vec2f(-0.78 + flex, 0.626 + flex)));
        let peak = glint * glint;
        let edge = 1.0 - smoothstep(0.25, 1.25, depth);
        let rim = 0.28 + 0.84 * peak * peak;
        let bloom = (1.0 - smoothstep(0.0, 3.2, depth)) * peak * 0.40;
        shine = REFLECTION_GAIN * lift * select(0.67, 1.0, light) * (edge * rim + bloom);
    } else {
        // A broad, curved shoulder bends the page into the resting strip.
        let shoulder = clamp(depth, 0.0, 24.0);
        let bend = 24.0 - sqrt(shoulder * (48.0 - shoulder));
        if (u.extra.w < 0.0) {
            let alpha = coverage * u.extra.z * opacity;
            let ground = vec3f(select(0.14, 1.0, light));
            return finish(ground * alpha, alpha);
        }
        rgb = tab_frost(at - normal * (scale * bend), depth);

        // Tilt the normal along the flat part of the pill so the two
        // highlights roll off towards opposite ends of the strip.
        if (depth < 2.4) {
            let facing = normalize(normal + 0.38 * p / half_size);
            let glint = dot(facing, vec2f(0.50, 0.866));
            let peak = glint * glint;
            let edge = 1.0 - smoothstep(0.15, 1.05, depth);
            let bloom = 1.0 - smoothstep(0.0, 2.4, depth);
            let source = select(0.62, 1.0, glint < 0.0);
            shine = select(0.46, 0.95, light) * (0.10 * edge
                + source * peak * peak * (0.82 * edge + 0.38 * bloom));
        }
    }
    rgb = mix(rgb, vec3f(1.0), min(1.0, shine));
    let alpha = coverage + (1.0 - coverage) * shadow;
    return finish(rgb * coverage * opacity, alpha * opacity);
}

@fragment
fn strip(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    return tab_glass(pos, false);
}

@fragment
fn lens(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    return tab_glass(pos, true);
}

@fragment
fn fs(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let half_size = u.rect.zw * 0.5;
    let window = pos.xy + u.extra.xy;
    let p = window - u.rect.xy - half_size;
    let scale = u.viewport.z;
    let tone = u.finish.z;
    let visible = clip_alpha_stops(window, u.clip, u.fade, u.finish.xy) * u.finish.w;
    let distance = outline_at(p, half_size);

    // A soft shadow, a little lower than the glass. Small glass hardly casts one.
    var shade = 0.0;
    if (distance > -1.75 * scale && u.edge.y > 0.0) {
        let drop = outline_at(p - vec2f(0.0, 7.85 * scale), half_size) / scale;
        shade = u.edge.y * (0.5 - 0.5 * tanh(clamp(0.8485 * drop / u.edge.x, -9.0, 9.0)));
        shade *= 1.0 - smoothstep(0.7, 1.0, max(distance, 0.0) / max(u.shape.z, 1.0));
    }
    if (distance > 1.75 * scale) {
        // Linear blending would lighten the shadow.
        let a = select(1.0 - pow(1.0 - shade, 2.2), shade, u.viewport.w > 0.5);
        return vec4f(0.0, 0.0, 0.0, a * visible);
    }

    let points = max(-distance, 0.0) / scale;
    var facing = vec2f(0.0);
    if (points < 8.0) {
        facing = vec2f(
            outline_at(p + vec2f(0.1, 0.0), half_size) - outline_at(p - vec2f(0.1, 0.0), half_size),
            outline_at(p + vec2f(0.0, 0.1), half_size) - outline_at(p - vec2f(0.0, 0.1), half_size)
        );
        facing /= max(length(facing), 0.00001);
    }
    // An edge that crosses pixels at a slant fades over more of them.
    let slant = max(abs(facing.x) + abs(facing.y), 1.0);
    let cover = clamp(0.5 - distance / slant, 0.0, 1.0);
    let edge = turned(facing.y);
    let fine_screen = clamp(u.viewport.z - 1.0, 0.0, 1.0);
    let glow = crisp_rim(facing.y, points, scale);

    // A dark line outside the glass, half a point wide but at least a pixel: soft on the sides,
    // a sharp copy of the page on top. The finest screens draw it a little darker.
    var under = vec3f(0.0);
    var under_alpha = shade;
    if (cover < 1.0) {
        let line = clamp(0.5 - (distance - max(0.5 * u.viewport.z, 1.0)) / slant, 0.0, 1.0);
        let finest = clamp(u.viewport.z - 2.0, 0.0, 1.0);
        let sharp = sharp_at(pos.xy) * (1.0 - shade);
        let soft = around(pos.xy, u.edge.z * scale) * (1.0 - shade);
        var dim = 1.0;
        if (tone < 0.0) {
            let x = clamp((luma(soft) - 0.415) / 0.0675, 0.0, 10.0);
            let i = 9u + u32(x);
            dim = 1.0 - u.edge.w * (1.0 - mix(t[i].x, t[i + 1u].x, fract(x)));
        }
        let cap = select(vec3f(1.0), 0.77 - 0.05 * finest + (0.14 + 0.05 * finest) * sharp, tone > 0.0);
        under = mix(soft * (0.25 - 0.12 * finest + (0.5 + 0.06 * finest) * soft) * dim, sharp * cap, edge.x) * line;
        under_alpha = 1.0 - (1.0 - shade) * (1.0 - line);
    }

    // The lens: a quarter-round edge that looks inward along wider corners than the outline.
    let radius = u.shape.y;
    let around_corner = p - clamp(p, -half_size + radius, half_size - radius);
    let normal = around_corner / max(length(around_corner), 0.0001);
    // Apple's taller regular glass also fans out from its middle.
    let fans = tone != 0.0 && u.shape.w > 64.0;
    let fan = normal + p / half_size;
    let outward = select(normal, fan / max(length(fan), 0.0001), fans);
    let corner = abs(u.shape.x) / scale;
    let turn = 2.0 * abs(normal.x * normal.y);
    let past = max(points - 0.194 * corner, 0.0);
    let slack = u.lens.z * (0.0009 * corner * (min(turn * 4.0, 1.0) + 8.0 * turn * (1.0 - turn))
        + 0.15 * past * clamp((20.0 - points) / 4.0, 0.0, 1.0) * turn * turn * turn) + u.lens.w * 0.04 * past;
    let fold = clamp(1.0 - (points - slack) / u.lens.y, 0.0, 1.0);
    let push = u.lens.x * scale * (1.0 - sqrt(max(1.0 - fold * fold, 0.0)));
    let bent = pos.xy - outward * push;

    if (tone == 0.0) {
        // Clear glass hazes over towards its middle, and along the rim of smaller panes.
        let side = u.shape.w;
        let middle = min(points * 2.0 / side, 1.0);
        let rim_haze = clamp((190.0 - side) / 70.0, 0.0, 1.0) * max(1.0 - points / 8.0, 0.0);
        let v = mix(close_at(bent).rgb, around(bent, 0.5 * scale), 0.81 - 0.155 * middle - 0.14 * rim_haze);
        let clear = clamp(1.0585 * v + 0.1255 - 0.1055 * luma(v), vec3f(0.0), vec3f(1.0));
        let alpha = 1.0 - (1.0 - under_alpha) * (1.0 - cover);
        var out = mix(under, clear, cover);
        let behind = out + sharp_at(pos.xy) * (1.0 - alpha);
        let coarse = rim_line(facing.x, 0.1 - distance / scale - 0.1 * slant) * (0.2176 + 0.385 * behind);
        out += mix(coarse, glow * cover * (0.2525 + 0.2225 * behind), fine_screen);
        return finish(clamp(out, vec3f(0.0), vec3f(1.0)), alpha) * visible;
    }

    let fine = around(bent, u.body.w * scale);
    let frost = close_at(pos.xy);
    let wide = textureSampleLevel(far, smp, within(pos.xy), 0.0).rgb;
    let busy = max(frost.a - luma(frost.rgb) * luma(frost.rgb), 0.0);
    let share = u.body.x;
    var glass = vec3f(0.0);
    if (share < 1.0) {
        glass = clamp(small_glass(fine, wide, frost.rgb, busy), vec3f(0.0), vec3f(1.0));
    }
    if (share > 0.0) {
        let big = clamp(big_glass(fine, wide, frost.rgb, busy), vec3f(0.0), vec3f(1.0));
        glass = mix(glass, big, share);
        if (u.body.z > 0.0) {
            // Growing dark glass takes on the big pane's shade before it loses its detail.
            let c = frost.rgb;
            glass += (big_glass(c, c, c, 0.0) - small_glass(c, c, c, 0.0)) * u.body.z;
        }
    }
    // The very edge also catches the color that lies as far outside as the lens looks inside.
    if (points < 1.5) {
        let beyond = close_at(pos.xy + outward * push).rgb - frost.rgb;
        glass += 0.2 * min(1.5 - points, 1.0) * (beyond - luma(beyond));
    }
    glass = clamp(glass, vec3f(0.0), vec3f(1.0));

    // Dense glass sits behind large text, so the page moves its brightness less.
    let level = luma(glass);
    let calm = select(0.13 + 0.2 * level, 0.84 + 0.15 * level, tone > 0.0);
    glass = mix(glass, calm + 0.7 * (glass - level), 0.85 * u.extra.z);

    if (points < 7.0) {
        let light = max(vec3f(50.0 / 255.0 - 0.338 * luma(glass)) + 0.24 * glass, vec3f(0.0));
        glass += mix(edge.y * t[u32(points)].w, t[8].z * glow, fine_screen) * light;
    }
    if (tone > 0.0) {
        let low = min(glass.r, min(glass.g, glass.b));
        glass -= 0.009 * low * low * clamp((22.0 - points) / 12.0, 0.0, 1.0);
    }
    glass = clamp(glass + grain(pos.xy) / 255.0, vec3f(0.0), vec3f(1.0));
    return finish(mix(under, glass, cover), 1.0 - (1.0 - under_alpha) * (1.0 - cover)) * visible;
}

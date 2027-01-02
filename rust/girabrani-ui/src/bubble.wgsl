// The lens a held switch or slider becomes, a port of Blood Glass. The switch's lens looks
// outward and splits colors along its top and bottom; the slider's looks a little inward.
// Rune prepends CLIP_WGSL. `optics.rs` fills the table.
struct Bubble {
    rect: vec4f,     // device pixels, in window space
    clip: vec4f,
    fade: vec4u,
    viewport: vec4f, // target extent, scale, sRGB blend
    region: vec4f,   // valid backdrop pixels in the target: min, max
    shape: vec4f,    // unused, unused, bleed, pressed circle
    finish: vec4f,   // fade stops, tone (-1 dark, +1 light), opacity
    extra: vec4f,    // target origin, lift or negative circle count, flex or circle lift
    touch: vec4f,    // press in window pixels, inverse squared radius, reflected light
};
@group(0) @binding(0) var<uniform> u: Bubble;
@group(0) @binding(1) var backdrop: texture_2d<f32>;
@group(0) @binding(3) var smp: sampler;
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

// Distance and outward normal of a pill whose ends follow |x|^bend + |y|^bend.
fn pill(p: vec2f, half_size: vec2f, bend: f32) -> vec3f {
    let r = min(half_size.x, half_size.y);
    let q = abs(p) - half_size + r;
    let toward = select(vec2f(1.0), vec2f(-1.0), p < vec2f(0.0));
    if (q.x > 0.01 && q.y > 0.01) {
        let l = pow(pow(q.x, bend) + pow(q.y, bend), 1.0 / bend);
        return vec3f(l - r, toward * q / l);
    }
    if (q.x > q.y) { return vec3f(q.x - r, toward.x, 0.0); }
    return vec3f(q.y - r, 0.0, toward.y);
}

fn half_box() -> vec2f { return u.rect.zw * 0.5 / u.viewport.z; }

// The soft ring of shadow around the lens. It shows through the glass too.
fn shade(p: vec2f) -> f32 {
    let edge = pill(p, half_box(), t[12].w);
    let ring = pill(p - vec2f(0.0, t[11].z), half_box() - t[11].w, 2.0).x / t[11].y;
    let brow = select(1.0, 1.0 + t[12].x * max(-edge.z, 0.0), edge.x < 0.0);
    return select(t[13].x, t[13].y, u.finish.z < 0.0) * brow * exp(-0.5 * ring * ring);
}

// The page as perceptual sRGB, `p` points from the middle of the lens.
fn backdrop_rgb(p: vec2f) -> vec3f {
    let at = u.rect.xy - u.extra.xy + u.rect.zw * 0.5 + p * u.viewport.z;
    let q = clamp(at, u.region.xy + 0.5, u.region.zw - 0.5);
    let c = textureSampleLevel(backdrop, smp, q / vec2f(textureDimensions(backdrop)), 0.0);
    var rgb = c.rgb;
    if (u.viewport.w < 0.5) {
        rgb = encode(rgb / max(c.a, 0.0001)) * c.a;
    }
    let ground = select(0.0, 1.0, u.finish.z > 0.0);
    return clamp(rgb + ground * (1.0 - c.a), vec3f(0.0), vec3f(1.0));
}

fn page(p: vec2f) -> vec3f {
    return backdrop_rgb(p) * (1.0 - shade(p));
}

fn joined(p: vec2f) -> vec4f {
    let half_size = half_box();
    let pitch = 2.0 * half_size.x / -u.extra.z;
    let offset = p - vec2f((u.shape.w + 0.5) * pitch - half_size.x, 0.0);
    let lift = u.extra.w * (1.0 - smoothstep(14.0, 30.0, length(offset)));
    // A single button's highlight sits under its metal rim. Groups need space to swell.
    let inset = select(1.5, 0.5, u.extra.z == -1.0);
    let edge = pill(p, half_size - inset + lift * 2.0, 2.0);
    let d = edge.x;
    let reflection = finger_light(u.rect.xy + u.rect.zw * 0.5 + p * u.viewport.z, u.touch, -d);
    let alpha = clamp(0.5 - d * u.viewport.z, 0.0, 1.0);
    if (alpha == 0.0) { return vec4f(0.0); }
    let normal = edge.yz;
    let bend = exp(min(d, 0.0) * 0.32);
    let sample = backdrop_rgb(p - normal * (9.0 * bend) - offset * (0.2 * lift));
    let dark = u.finish.z < 0.0;
    let tint = select(vec3f(1.0), vec3f(0.05), dark);
    // Light symbols can sit on nearly white album art even in dark mode.
    let brightness = dot(sample, vec3f(0.2126, 0.7152, 0.0722));
    let transmission = 0.78 / (1.0 + 2.7 * max(brightness - 0.20, 0.0));
    let base = mix(tint, sample, select(0.44, transmission, dark));
    let rim = 1.0 - smoothstep(0.0, 1.15, abs(d + 0.52) * u.viewport.z);
    let light = dot(normal, vec2f(-0.48, -0.87));
    let glint = rim * (0.12 + 0.55 * light * light);
    let sheen = 0.07 - 0.025 * p.y / half_size.y + 0.10 * bend + 0.14 * lift;
    let color = mix(base, vec3f(1.0), min(1.0, sheen + glint + reflection.x + reflection.y));
    return vec4f(select(decode(color), color, u.viewport.w > 0.5), 1.0) * alpha;
}

fn push(depth: f32) -> f32 {
    var i = 0u;
    while (i < 14u && depth > t[(i + 1u) / 4u][(i + 1u) % 4u]) { i += 1u; }
    let a = t[i / 4u][i % 4u];
    let b = t[(i + 1u) / 4u][(i + 1u) % 4u];
    let from_push = t[4u + i / 4u][i % 4u];
    let to_push = t[4u + (i + 1u) / 4u][(i + 1u) % 4u];
    return mix(from_push, to_push, clamp((depth - a) / (b - a), 0.0, 1.0));
}

// What the lens shows at a point, its bright edge and dark outline included.
fn lensed(p: vec2f) -> vec3f {
    let edge = pill(p, half_box(), t[12].w);
    let px = u.viewport.z;
    let under = page(p);
    if (edge.x >= 1.5) { return under; }
    let fine = t[14].x > 0.0;
    let cover = clamp(select(-0.5, 0.5, fine) - edge.x * px, 0.0, 1.0);
    var out = under;
    if (cover > 0.0) {
        let size = 2.0 * half_box().y / t[13].z;
        let depth = -edge.x / size;
        let s = page(p + edge.yz * push(depth) * size);
        let m = dot(s, vec3f(0.2126, 0.7152, 0.0722));
        let i = clamp(depth - 1.5, 0.0, 7.0);
        let j = u32(i);
        let k = min(j + 1u, 7u);
        var lit = mix(t[8u + j / 4u][j % 4u], t[8u + k / 4u][k % 4u], fract(i));
        lit *= (t[10].x + (1.0 - t[10].x) * edge.z * edge.z) * step(depth, 8.5);
        var c = (m + (s - m) * t[11].x) * t[10].z + t[10].w;
        if (fine) {
            let glint = (edge.x + t[14].w) / t[14].z;
            lit += t[14].y * exp(-glint * glint) * edge.z * edge.z;
        }
        c += lit * (1.0 - t[10].y * c);
        out = mix(under, clamp(c, vec3f(0.0), vec3f(1.0)), cover);
    }
    // On phones the outline fades into the lens; on computers it is one pixel wide.
    let outline = select(clamp(1.0 - abs(edge.x * px - 0.5), 0.0, 1.0),
        clamp(0.5 - edge.x * px, 0.0, 1.0) * exp(min(edge.x, 0.0) / max(t[14].x, 0.01)), fine);
    let line = outline * mix(t[12].y, t[12].z, edge.y * edge.y);
    return max(out - line, vec3f(0.0));
}

@fragment
fn fs(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let window = pos.xy + u.extra.xy;
    let p = (window - u.rect.xy - u.rect.zw * 0.5) / u.viewport.z;
    let visible = clip_alpha_stops(window, u.clip, u.fade, u.finish.xy) * u.finish.w;
    if (u.extra.z < 0.0) { return joined(p) * visible; }
    let edge = pill(p, half_box(), t[12].w);
    if (edge.x >= 1.5) {
        let dark = shade(p);
        let a = select(1.0 - pow(1.0 - dark, 2.2), dark, u.viewport.w > 0.5);
        return vec4f(0.0, 0.0, 0.0, a * visible);
    }
    var c = lensed(p);
    let depth = -edge.x * t[13].z / (2.0 * half_box().y);
    let amount = t[13].w * clamp((10.64 - depth) / 9.88, 0.0, 1.0) * step(1.0, depth);
    if (u.extra.z > 0.0) {
        // A moving pair of highlights remains visible even on a uniform player background.
        let light = normalize(vec2f(0.56 + u.extra.w * 0.55, 0.83));
        let peak = pow(abs(dot(edge.yz, light)), 8.0);
        let rim = 1.0 - smoothstep(0.0, 2.2, abs(edge.x + 0.8));
        c = mix(c, vec3f(1.0), min(1.0, 2.0 * (0.09 + 0.6 * peak) * rim));
    } else if (amount > 0.0) {
        // Red leads sideways and blue trails, less so in smaller lenses.
        let reach = clamp((2.0 * half_box().y - 26.0) / 22.0, 0.0, 1.0);
        let stride = vec2f(-edge.z * reach, 0.0);
        let far = array<f32, 6>(0.03, 0.05, 0.1, 0.3, 0.19, 0.33);
        let near = array<f32, 4>(0.185, 0.1, 0.125, 0.09);
        var split = vec3f(far[0] * c.r, 2.0 * near[0] * c.g, far[0] * c.b);
        for (var i = 1; i < 6; i++) {
            let ahead = lensed(p + stride * f32(i));
            let behind = lensed(p - stride * f32(i));
            split.r += far[i] * ahead.r;
            split.b += far[i] * behind.b;
            if (i < 4) { split.g += near[i] * (ahead.g + behind.g); }
        }
        c = mix(c, split, amount);
    }
    let reflection = finger_light(window, u.touch, -edge.x);
    c = mix(c, vec3f(1.0), reflection.x + reflection.y);
    return vec4f(select(decode(c), c, u.viewport.w > 0.5), 1.0) * visible;
}

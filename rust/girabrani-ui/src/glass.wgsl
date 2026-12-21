// Girabrani's glass. The rim bends a sharp backdrop inward and the middle scatters it.
// Tone is compressed around the backdrop's own luminance, so colors survive while text
// stays readable. One rounded surface per slot. Rune prepends CLIP_WGSL.
struct Glass {
    rect: vec4f,     // device pixels, in window space
    clip: vec4f,
    fade: vec4u,
    viewport: vec4f, // target extent, scale, sRGB blend
    region: vec4f,   // valid backdrop pixels in the target: min, max
    optics: vec4f,   // radius, band, bend, bleed
    finish: vec4f,   // fade stops, tone (-1 dark, 0 clear, +1 light), opacity
    extra: vec4f,    // target origin, density, unused
};
@group(0) @binding(0) var<uniform> u: Glass;
@group(0) @binding(1) var backdrop: texture_2d<f32>;
@group(0) @binding(2) var scattered: texture_2d<f32>;
@group(0) @binding(3) var smp: sampler;

@vertex
fn vs(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4f {
    let corner = vec2f(f32(vi & 1u), f32(vi >> 1u));
    let p = u.rect.xy - u.optics.w + corner * (u.rect.zw + 2.0 * u.optics.w);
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

// What shows where the backdrop is empty, such as inside an isolated layer.
fn ground() -> vec3f {
    return vec3f(select(0.0, 1.0, u.finish.z > 0.0));
}

// Both samplers return perceptual sRGB values.
fn sharp_at(p: vec2f) -> vec3f {
    let q = clamp(p, u.region.xy + 0.5, u.region.zw - 0.5);
    let c = textureSampleLevel(backdrop, smp, q / vec2f(textureDimensions(backdrop)), 0.0);
    var rgb = c.rgb;
    if (u.viewport.w < 0.5) {
        rgb = encode(rgb / max(c.a, 0.0001)) * c.a;
    }
    return clamp(rgb + ground() * (1.0 - c.a), vec3f(0.0), vec3f(1.0));
}

fn soft_at(p: vec2f) -> vec3f {
    let uv = (p - u.region.xy) / max(u.region.zw - u.region.xy, vec2f(1.0));
    let c = textureSampleLevel(scattered, smp, clamp(uv, vec2f(0.0), vec2f(1.0)), 0.0);
    return clamp(encode(c.rgb / max(c.a, 0.0001)) * c.a + ground() * (1.0 - c.a), vec3f(0.0), vec3f(1.0));
}

fn bell(x: f32, width: f32) -> f32 {
    let t = x / width;
    return exp(-0.5 * t * t);
}

// Interleaved gradient noise hides banding in the wide, soft gradients.
fn grain(p: vec2f) -> f32 {
    return fract(52.9829189 * fract(dot(p, vec2f(0.06711056, 0.00583715)))) - 0.5;
}

fn finish(color: vec3f, alpha: f32) -> vec4f {
    let c = clamp(color, vec3f(0.0), vec3f(1.0));
    return vec4f(select(decode(c), c, u.viewport.w > 0.5) * alpha, alpha);
}

@fragment
fn fs(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let half_size = u.rect.zw * 0.5;
    let window = pos.xy + u.extra.xy;
    let p = window - u.rect.xy - half_size;
    let scale = u.viewport.z;
    let radius = min(u.optics.x, min(half_size.x, half_size.y));
    let distance = sd_rounded(p, half_size, vec4f(radius));
    let tone = u.finish.z;
    let visible = clip_alpha_stops(window, u.clip, u.fade, u.finish.xy) * u.finish.w;
    let coverage = clamp(0.5 - distance, 0.0, 1.0);

    // The shadow falls around the glass, never inside it.
    // It is strongest over mid-tones and faint on a plain page.
    var shade = 0.0;
    if (coverage < 1.0) {
        let drop = max(sd_rounded(p - vec2f(0.0, 5.0 * scale), half_size, vec4f(radius)), 0.0) / scale;
        let near = max(distance, 0.0) / scale;
        let below = luma(soft_at(pos.xy));
        let ambient = select(0.035 + 0.075 * (1.0 - abs(2.0 * below - 1.0)), 0.26 - 0.17 * below, tone < 0.0);
        shade = ambient * bell(drop, 8.0) + 0.07 * exp(-near / 0.9);
        shade *= 1.0 - smoothstep(0.7, 1.0, near * scale / max(u.optics.w, 1.0));
    }
    if (coverage <= 0.0) {
        return vec4f(0.0, 0.0, 0.0, shade * visible);
    }

    let depth = max(-distance, 0.0);
    let band = max(u.optics.y, 1.0);
    let rim = 1.0 - clamp(depth / band, 0.0, 1.0);
    let around = p - clamp(p, -half_size + radius, half_size - radius);
    let outward = around / max(length(around), 0.0001);
    // A quarter-circle shoulder. Its slope is zero where it meets the flat middle, so the
    // backdrop folds at the edge without a visible seam.
    let fold = 1.0 - sqrt(max(1.0 - rim * rim, 0.0));
    let bend = u.optics.z * fold;

    if (tone == 0.0) {
        // A clear lens: it magnifies what is under it and splits light along its edge.
        let swell = p * 0.07 * (1.0 - rim * 0.6);
        let at = pos.xy - swell - outward * bend;
        let split = outward * bend * 0.06;
        var clear = vec3f(sharp_at(at + split).r, sharp_at(at).g, sharp_at(at - split).b);
        let key = dot(outward, vec2f(-0.5, -0.866));
        let edge = bell(depth / scale - 0.7, 0.6);
        let lit = edge * (0.32 + 0.68 * abs(key)) + exp(-depth / (3.2 * scale)) * 0.20 * abs(key);
        clear = 1.0 - (1.0 - clear) * (1.0 - clamp(lit, 0.0, 0.95));
        clear *= 1.0 - 0.10 * bell(depth / scale - 3.4, 1.5) * max(-key, 0.0);
        return finish(clear, coverage * visible) + vec4f(0.0, 0.0, 0.0, shade * visible * (1.0 - coverage));
    }

    let source = pos.xy - outward * bend;
    var sharp = sharp_at(source);
    if (bend > 0.75) {
        let split = outward * bend * 0.02;
        sharp = vec3f(sharp_at(source + split).r, sharp.g, sharp_at(source - split).b);
    }
    let soft = soft_at(source);
    let busy = abs(luma(sharp) - luma(soft));
    let dense = u.extra.z;
    // Detail stays legible in the bent rim and almost dissolves behind the labels. At the
    // very edge the page is squeezed so hard that a sharp read would only alias.
    let middle = 0.17 * (1.0 - dense) * (1.0 - min(busy * 1.4, 0.75));
    let color = mix(soft, sharp, mix(middle, 0.72, smoothstep(0.1, 0.8, rim) * (1.0 - 0.55 * smoothstep(0.75, 1.0, rim))));

    // Compress brightness into a range the labels can sit on, then put the hue back.
    let y = luma(color);
    let light = tone > 0.0;
    let low = select(0.10, mix(0.87, 0.91, dense), light);
    let high = select(mix(0.28, 0.20, dense), 0.985, light);
    let hue = select(1.18, 0.88, light) * (1.0 - 0.45 * dense);
    // The rim keeps more of the original brightness, like the thick edge of real glass.
    let body = mix(low, high, y);
    let level = mix(body, mix(body, y, 0.42), smoothstep(0.35, 1.0, rim));
    var glass = level + (color - y) * hue;

    // Light enters from the top left and leaves at the opposite edge. It takes on the
    // color of whatever lies just outside.
    let key = dot(outward, vec2f(-0.5, -0.866));
    let entering = pow(max(key, 0.0), 2.4);
    let leaving = pow(max(-key, 0.0), 3.2);
    let points = depth / scale;
    let line = bell(points - 0.65, 0.5);
    let glow = exp(-points / 3.4) * step(0.0001, rim);
    let outside = soft_at(pos.xy + outward * 14.0 * scale);
    let nearby = mix(vec3f(1.0), clamp(outside * 1.35 + 0.12, vec3f(0.0), vec3f(1.0)), 0.5);
    let strength = select(0.78, 1.0, light);
    let lit = line * (0.20 + 0.72 * entering + 0.46 * leaving) * strength
        + glow * (0.03 + 0.20 * entering + 0.15 * leaving) * strength;
    glass = 1.0 - (1.0 - clamp(glass, vec3f(0.0), vec3f(1.0))) * (1.0 - clamp(lit, 0.0, 0.94) * nearby);
    // A faint shade inside the unlit sides gives the slab its thickness.
    glass *= 1.0 - bell(points - 2.6, 1.6) * (1.0 - abs(key)) * select(0.10, 0.035, light) * step(0.0001, rim);
    glass += grain(pos.xy) / 255.0;

    return finish(glass, coverage * visible) + vec4f(0.0, 0.0, 0.0, shade * visible * (1.0 - coverage));
}

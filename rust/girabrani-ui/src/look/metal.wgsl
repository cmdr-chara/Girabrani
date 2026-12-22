// Portions adapted from Paper Shaders by Paper Design, Apache License 2.0.
// https://github.com/paper-design/shaders/tree/1923e9f536ea079e2a95d23291cbfacfd69d37f6
// packages/shaders/src/shaders/liquid-metal.ts and shader-utils.ts (simplexNoise).
// Modified for Girabrani in 2026: port the Kotlin NavigationMetalFunctions and
// MetalSurfaceProgram to Rune WGSL with periodic motion and a transparent face.
// https://www.apache.org/licenses/LICENSE-2.0

fn permute(x: vec3f) -> vec3f {
    let p = (x * 34.0 + 1.0) * x;
    return p - floor(p / 289.0) * 289.0;
}

fn simplex(v: vec2f) -> f32 {
    let c = vec4f(0.211324865405187, 0.366025403784439, -0.577350269189626, 0.024390243902439);
    let cell = floor(v + dot(v, c.yy));
    let x0 = v - cell + dot(cell, c.xx);
    let corner = select(vec2f(0.0, 1.0), vec2f(1.0, 0.0), x0.x > x0.y);
    let x1 = x0 + c.xx - corner;
    let x2 = x0 + c.zz;
    let i = cell - floor(cell / 289.0) * 289.0;
    let p = permute(permute(i.y + vec3f(0.0, corner.y, 1.0)) + i.x + vec3f(0.0, corner.x, 1.0));
    var m = max(0.5 - vec3f(dot(x0, x0), dot(x1, x1), dot(x2, x2)), vec3f(0.0));
    m *= m;
    m *= m;
    let x = 2.0 * fract(p * c.www) - 1.0;
    let h = abs(x) - 0.5;
    let a = x - floor(x + 0.5);
    m *= 1.79284291400159 - 0.85373472095314 * (a * a + h * h);
    let g = a * vec3f(x0.x, x1.x, x2.x) + h * vec3f(x0.y, x1.y, x2.y);
    return 130.0 * dot(m, g);
}

fn rotate(uv: vec2f, angle: f32) -> vec2f {
    let c = cos(angle);
    let s = sin(angle);
    return vec2f(c * uv.x - s * uv.y, s * uv.x + c * uv.y);
}

fn bands(light: f32, dark: f32, stripe: f32, w: vec3f, blur: f32, bump: f32) -> f32 {
    var ch = mix(dark, light, smoothstep(0.0, 2.0 * blur, stripe));
    ch = mix(ch, dark, smoothstep(w.x, w.x + 2.0 * blur, stripe));
    let raised = (1.0 - bump) * w.y;
    var border = w.x + 0.4 * raised;
    ch = mix(ch, light, smoothstep(border, border + 2.0 * blur, stripe));
    border = w.x + 0.5 * raised;
    ch = mix(ch, dark, smoothstep(border, border + 2.0 * blur, stripe));
    border = w.x + w.y;
    ch = mix(ch, light, smoothstep(border, border + 2.0 * blur, stripe));
    let gradient = mix(light, dark, smoothstep(0.0, 1.0, (stripe - border) / w.z));
    return mix(ch, gradient, smoothstep(border, border + 0.5 * blur, stripe));
}

fn reflection(point: vec2f, center: vec2f, phase: f32) -> vec3f {
    // Sample the whole reflection on both a circle and a very wide dock.
    // Using the long edge on both axes made the dock sample a thin strip.
    let radius = min(center.x, center.y);
    let local = (point - center) * vec2f(1.0, -1.0) / max(2.0 * center, vec2f(1.0));
    let uv = local + 0.5;
    let rotated = rotate(local, 0.4363323129985824) + 0.5;
    let size = 2.0 * max(center, vec2f(1.0));
    let border = point / size;
    let mask = min(border, 1.0 - border);
    let thickness = min(vec2f(250.0) / size, vec2f(0.5));
    let fade = pow(smoothstep(vec2f(0.0), thickness, mask), vec2f(0.25));
    var edge = 1.2 * clamp(1.0 - fade.x * fade.y, 0.0, 1.0);
    let diagonal = rotated.x - rotated.y;
    let darkBlue = 0.1 + 0.1 * smoothstep(0.7, 1.3, rotated.x + rotated.y);
    let dist = length(local + vec2f(0.0, 0.2 * diagonal));
    var direction = rotate(local, (0.25 - 0.2 * diagonal) * 3.141592653589793).x;
    var bump = (1.0 - pow(1.8 * dist, 1.2)) * pow(max(uv.y, 0.0), 0.3);
    let thin = vec2f(0.12, 0.07) * (1.0 + vec2f(-0.4, 0.4) * bump);
    var w = vec3f(thin, 1.0 - (thin.x + thin.y) / 8.0);

    // A circular noise path and one whole stripe per turn keep the wrap seamless.
    let path = vec2f(sin(phase), cos(phase) - 1.0) * 0.55;
    let noise = simplex(uv - 0.84 - path);
    edge += (1.0 - edge) * 0.15 * noise;
    let t = smoothstep(0.0, 1.0, edge);
    direction += diagonal - 2.0 * noise * diagonal * t * (1.0 - t);
    direction += 0.00512 * (1.0 - t);
    bump *= clamp(pow(max(uv.y, 0.0), 0.1), 0.3, 1.0);
    direction *= 0.1 + (1.1 - edge) * bump;
    direction *= 0.4 + 0.6 * (1.0 - smoothstep(0.5, 1.0, edge));
    direction += 0.18 * smoothstep(0.1, 0.2, uv.y) * (1.0 - smoothstep(0.2, 0.4, uv.y));
    direction += 0.03 * smoothstep(0.1, 0.2, 1.0 - uv.y) * (1.0 - smoothstep(0.2, 0.4, 1.0 - uv.y));
    direction *= 0.5 + 0.5 * uv.y * uv.y;
    direction = direction * 8.0 - (0.84 + phase / 6.283185307179586);

    let dispersion = clamp(1.0 - bump, 0.0, 1.0);
    var red = dispersion + 0.03 * bump * noise;
    red += 5.0 * smoothstep(-0.1, 0.2, uv.y) * (1.0 - smoothstep(0.1, 0.5, uv.y))
        * smoothstep(0.4, 0.6, bump) * (1.0 - smoothstep(0.4, 1.0, bump));
    red = (red - diagonal) * 0.015;
    var blue = 1.3 * dispersion;
    blue += smoothstep(0.0, 0.4, uv.y) * (1.0 - smoothstep(0.1, 0.8, uv.y))
        * smoothstep(0.4, 0.6, bump) * (1.0 - smoothstep(0.4, 0.8, bump));
    blue = (blue - 0.2 * edge) * -0.015;
    w.y -= 0.02 * smoothstep(0.0, 1.0, edge + bump);
    let blur = clamp(1.5 / max(radius, 1.0), 0.024, 0.065);
    return vec3f(
        bands(0.98, 0.1, fract(direction + red), w, blur, bump),
        bands(0.98, 0.1, fract(direction), w, blur, bump),
        bands(1.0, darkBlue, fract(direction - blue), w, blur, bump)
    );
}

@fragment
fn fs_main(input: RuneShaderIn) -> @location(0) vec4f {
    let point = input.uv * u_rune.pixel_size;
    let center = u_rune.pixel_size * 0.5;
    let local = point - center;
    let px = u_rune.scale;
    let radius = clamp(u_rune.params[0].x * px, 0.0, min(center.x, center.y));
    let q = abs(local) - center + radius;
    let depth = radius - length(max(q, vec2f(0.0))) - min(max(q.x, q.y), 0.0);
    let ring = 1.65 * px;
    if (depth <= -0.5 || depth >= ring + 0.5) {
        return vec4f(0.0);
    }
    let alpha = smoothstep(-0.5, 0.5, depth) * (1.0 - smoothstep(ring - 0.5, ring + 0.5, depth));
    let reflected = reflection(point, center, u_rune.params[0].y);
    // Use the rounded rectangle's actual outward normal, including on the
    // straight sections. Bound chroma and retain a silver base in shadow.
    let axis = select(vec2f(0.0, 1.0), vec2f(1.0, 0.0), q.x > q.y);
    let normal = sign(local) * normalize(max(q, vec2f(0.0)) + axis * 0.001);
    let fresnel = pow(clamp(1.0 - abs(normal.y), 0.0, 1.0), 2.0);
    let inner = (depth / px - 1.7) / 0.8;
    let caustic = exp(-inner * inner);
    let directional = pow(max(dot(normal, normalize(vec2f(-0.45, -1.0))), 0.0), 3.0);
    let luminance = dot(reflected, vec3f(0.24, 0.68, 0.08));
    let silver = mix(vec3f(0.36, 0.38, 0.42), vec3f(0.94, 0.96, 0.99), luminance);
    let color = mix(silver, reflected, 0.055) + fresnel * 0.045 + caustic * directional * 0.055;
    return rune_from_srgb(vec4f(color, alpha));
}

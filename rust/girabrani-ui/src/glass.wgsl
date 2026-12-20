// Adapted from Liquid Rune glass.wgsl and optics.rs, MIT (../LiquidRune-LICENSE.txt).
// One rounded surface per slot. Rune prepends CLIP_WGSL and supplies device pixels.
struct Glass {
    rect: vec4f,
    clip: vec4f,
    fade: vec4u,
    viewport: vec4f, // target extent, scale, sRGB blend
    optics: vec4f,   // radius, bezel, thickness, specular
    finish: vec4f,   // fade stops, panel tone (-1 dark, 0 control, +1 light), opacity
};
@group(0) @binding(0) var<uniform> u: Glass;
@group(0) @binding(1) var backdrop: texture_2d<f32>;
@group(0) @binding(2) var smp: sampler;

@vertex
fn vs(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4f {
    let corner = vec2f(f32(vi & 1u), f32(vi >> 1u));
    let p = u.rect.xy + corner * u.rect.zw;
    let local = p / u.viewport.xy;
    return vec4f(local.x * 2.0 - 1.0, 1.0 - local.y * 2.0, 0.0, 1.0);
}

fn decode(c: vec3f) -> vec3f {
    return select(c / 12.92, pow(max((c + 0.055) / 1.055, vec3f(0.0)), vec3f(2.4)), c > vec3f(0.04045));
}

fn encode(c: vec3f) -> vec3f {
    return select(c * 12.92, 1.055 * pow(max(c, vec3f(0.0)), vec3f(1.0 / 2.4)) - 0.055, c > vec3f(0.0031308));
}

fn sample_at(p: vec2f) -> vec4f {
    let size = vec2f(textureDimensions(backdrop));
    let uv = clamp(p, vec2f(0.5), size - 0.5) / size;
    var c = textureSampleLevel(backdrop, smp, uv, 0.0);
    if (u.viewport.w > 0.5) {
        c = vec4f(decode(c.rgb / max(c.a, 0.00001)) * c.a, c.a);
    }
    return c;
}

fn gaussian(x: f32, sigma: f32) -> f32 {
    let t = x / max(sigma, 0.001);
    return exp(-0.5 * t * t);
}

// Liquid Rune's squircle profile h(t) = (1 - (1-t)^4)^(1/4).
// Evaluate the derivative and Snell deflection analytically instead of binding
// a 512-entry ray table for each of the differently sized surfaces.
const IOR = 1.5;
fn ray_at(t: f32, bezel: f32, thickness: f32) -> vec2f {
    let v = 1.0 - t;
    let height = sqrt(sqrt(max(1.0 - v*v*v*v, 0.0)));
    let slope = v*v*v * thickness / max(height*height*height * bezel, 0.00001);
    let normal_z = inverseSqrt(1.0 + slope * slope);
    let sin_i = slope * normal_z;
    let sin_t = sin_i / IOR;
    let cos_t = sqrt(1.0 - sin_t * sin_t);
    let bend = (sin_i * cos_t - normal_z * sin_t) / (normal_z * cos_t + sin_i * sin_t);
    // A thick panel keeps a flat slab below the bevel. Small, moving
    // controls taper all the way to the silhouette.
    let path = select(thickness * height, thickness, u.finish.z != 0.0);
    return vec2f(path * bend, normal_z);
}

@fragment
fn fs(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let half_size = u.rect.zw * 0.5;
    let p = pos.xy - u.rect.xy - half_size;
    let radius = u.optics.x;
    let distance = sd_rounded(p, half_size, vec4f(radius));
    let coverage = clamp(0.5 - distance, 0.0, 1.0)
        * clip_alpha_stops(pos.xy, u.clip, u.fade, u.finish.xy) * u.finish.w;
    if (coverage <= 0.0) { return vec4f(0.0); }
    let scale = u.viewport.z;
    let depth = max(-distance / scale, 0.0);
    let t = clamp(-distance / max(u.optics.y, 0.001), 0.0, 1.0);
    let gradient = p - clamp(p, -half_size + radius, half_size - radius);
    let outward = gradient / max(length(gradient), 0.00001);
    let ray = ray_at(t, u.optics.y, u.optics.z);
    let source = pos.xy - outward * ray.x;
    // Rune already applies a separable blur under the panels. Keep the
    // moving selector sharp, separating channels just along its curved edge.
    let center = sample_at(source);
    var color = center.rgb;
    if (ray.x > 0.01) {
        let dispersion = select(0.025, 0.012, u.finish.z != 0.0);
        let delta = outward * ray.x * dispersion;
        color = vec3f(sample_at(source + delta).r, center.g, sample_at(source - delta).b);
    }
    color /= max(center.a, 0.00001);

    // Schlick Fresnel and the directional highlights of Liquid Rune's clear finish.
    let light = vec2f(-0.573576, -0.819152);
    let f0 = pow((IOR - 1.0) / (IOR + 1.0), 2.0);
    let fresnel = f0 + (1.0 - f0) * pow(1.0 - ray.y, 5.0);
    let facing = max(dot(outward, light), 0.0);
    let counter = max(-dot(outward, light), 0.0);
    let hairline = gaussian(depth - 0.75, 0.55);
    let bloom = gaussian(depth - 1.4, 2.0);
    let inner_line = gaussian(t - 0.29, 0.16) * pow(counter, 3.0);
    let specular = u.optics.w * (
        hairline * (0.76 * pow(facing, 2.5) + 0.22 * pow(counter, 3.0))
        + bloom * pow(facing, 4.0) * 0.1 + inner_line * 0.075
    );
    // Only the curved rim has a directional normal. Suppress its light
    // contribution before the nearest edge changes across a flat center.
    let reflection = (fresnel * (0.04 + 0.19 * facing) + specular) * (1.0 - ray.y);
    // Preserve the hue of a dark backdrop in the rim. Lift light panels
    // before the white tint is painted so the underlying colors survive.
    let highlight = select(vec3f(1.0), min(color * 2.0 + 0.06, vec3f(1.0)), u.finish.z < 0.0);
    if (u.finish.z > 0.0) {
        color = min(color * 1.18, vec3f(1.0));
    }
    color = mix(color, highlight, clamp(reflection, 0.0, 0.8));
    // A very fine unlit contact edge gives the glass thickness without a white border.
    color *= 1.0 - hairline * counter * 0.045 * u.optics.w;
    let alpha = coverage * center.a;
    return vec4f(select(color, encode(color), u.viewport.w > 0.5) * alpha, alpha);
}

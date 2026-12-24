// Shrinks the backdrop behind one glass surface, then blurs the small copy along each axis.
// The result is opaque perceptual sRGB, with the squared brightness in alpha.
struct Scatter {
    region: vec4f, // source pixels: min, extent
    step: vec4f,   // sampling step, sigma in texels, what shows where the backdrop is empty
    mode: vec4f,   // sRGB source
};
@group(0) @binding(0) var<uniform> u: Scatter;
@group(0) @binding(1) var source: texture_2d<f32>;
@group(0) @binding(2) var smp: sampler;

struct Varying {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
};

@vertex
fn vs(@builtin(vertex_index) vi: u32) -> Varying {
    let uv = vec2f(f32((vi << 1u) & 2u), f32(vi & 2u));
    var out: Varying;
    out.position = vec4f(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    out.uv = uv;
    return out;
}

fn encode(c: vec3f) -> vec3f {
    return select(c * 12.92, 1.055 * pow(max(c, vec3f(0.0)), vec3f(1.0 / 2.4)) - 0.055, c > vec3f(0.0031308));
}

fn read(p: vec2f) -> vec4f {
    let q = clamp(p, u.region.xy + 0.5, u.region.xy + u.region.zw - 0.5);
    let c = textureSampleLevel(source, smp, q / vec2f(textureDimensions(source)), 0.0);
    var rgb = c.rgb;
    if (u.mode.x < 0.5) {
        rgb = encode(rgb / max(c.a, 0.0001)) * c.a;
    }
    rgb = clamp(rgb + u.step.w * (1.0 - c.a), vec3f(0.0), vec3f(1.0));
    let y = dot(rgb, vec3f(0.2126, 0.7152, 0.0722));
    return vec4f(rgb, y * y);
}

@fragment
fn shrink(in: Varying) -> @location(0) vec4f {
    let p = u.region.xy + in.uv * u.region.zw;
    var sum = vec4f(0.0);
    for (var i = 0; i < 16; i++) {
        sum += read(p + u.step.xy * (vec2f(f32(i % 4), f32(i / 4)) - 1.5));
    }
    return sum / 16.0;
}

@fragment
fn blur(in: Varying) -> @location(0) vec4f {
    let sigma = max(u.step.z, 0.1);
    var sum = textureSampleLevel(source, smp, in.uv, 0.0);
    var total = 1.0;
    // Bilinear reads between texel pairs halve the number of taps.
    for (var i = 0; i < 7; i++) {
        let near = f32(i) * 2.0 + 1.0;
        let a = exp(-0.5 * near * near / (sigma * sigma));
        let b = exp(-0.5 * (near + 1.0) * (near + 1.0) / (sigma * sigma));
        let weight = a + b;
        let offset = u.step.xy * (near + b / max(weight, 0.00001));
        sum += weight * (textureSampleLevel(source, smp, in.uv + offset, 0.0)
            + textureSampleLevel(source, smp, in.uv - offset, 0.0));
        total += 2.0 * weight;
    }
    return sum / total;
}

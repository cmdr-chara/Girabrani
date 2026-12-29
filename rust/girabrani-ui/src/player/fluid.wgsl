// The shape of the flow comes from the sleeve itself. Low frequencies
// push whole regions outwards, high frequencies ripple their edges.
fn flow(p: vec2f, time: f32) -> vec2f {
    let turn = mat2x2f(0.8, 0.6, -0.6, 0.8);
    let phase = vec2f(time, -time * 0.73);
    let a = sin(p * 4.7 + phase);
    let b = sin(turn * (p * 10.3 + a.yx * 2.1) - phase.yx);
    let c = sin(p.yx * 21.0 + b * 2.3 + phase);
    return a.yx * 0.56 + b * 0.28 + c.yx * 0.16;
}

@fragment fn fs_main(in: RuneShaderIn) -> @location(0) vec4f {
    let sound = u_rune.params[0];
    let bounds = mix(u_rune.params[1].xy, vec2f(1.0), u_rune.params[1].z);
    let uv = in.uv / bounds;
    if (any(uv > vec2f(1.0))) {
        return vec4f(0.0);
    }
    let size = u_rune.size * bounds;
    let p = (uv - 0.5) * size / max(size.x, size.y);
    let time = sound.x;
    let bass = sound.y;
    let treble = sound.z;
    let current = flow(p, time);
    let q = p * (0.86 - 0.10 * bass) + current * (0.13 + bass * 0.045);
    let pigment = rune_tex0(clamp(q + 0.5, vec2f(0.001), vec2f(0.999)));
    let density = dot(pigment.rgb, vec3f(0.23, 0.68, 0.09));
    let eddy = flow(q * 1.9 + density * 0.095, time * 1.24);
    let ripple = sin(eddy.yx * 6.0 + p * 37.0 + density * 8.0);
    let source = q + eddy * 0.055 + ripple * (0.008 + treble * 0.018);
    // Reflect at the image boundary to avoid a stretched strip of edge pixels.
    let sleeve = rune_tex0(1.0 - abs(1.0 - abs(source + 0.5)));
    // The labels return immediately. Restore their backdrop while the texture
    // is still zooming out, using the compact extent for the fade.
    let extent = select(u_rune.params[1].xy, bounds, sound.w > 0.5);
    let fade = smoothstep(vec2f(0.70), vec2f(1.0), in.uv / extent);
    let mask = mix(fade, vec2f(0.0), smoothstep(vec2f(0.80), vec2f(1.0), extent));
    return sleeve * (1.0 - mask.x) * (1.0 - mask.y);
}

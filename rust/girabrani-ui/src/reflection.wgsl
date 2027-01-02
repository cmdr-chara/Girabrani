// A small pool of reflected light, focused just inside the polished lip.
// The uniform is zero outside the pressed control. No texture reads.
fn finger_light(window: vec2f, touch: vec4f, depth: f32) -> vec2f {
    if (touch.w == 0.0) { return vec2f(0.0); }
    let d = window - touch.xy;
    let falloff = max(0.0, 1.0 - dot(d, d) * touch.z);
    let energy = touch.w * falloff * falloff;
    let line = 1.0 - smoothstep(0.12, 1.25, abs(depth - 0.72));
    let shoulder = 1.0 - smoothstep(0.5, 6.5, depth);
    return energy * vec2f(0.075 * falloff + 0.14 * shoulder, 0.73 * line);
}

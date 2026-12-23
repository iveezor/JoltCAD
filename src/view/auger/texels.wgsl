// Textures filtered in the shader, for adapters without arrays of textures.
fn texel(m: vec4u, x: u32, y: u32) -> vec3f {
    let i = y * m.y + x;
    if m.w == 0u {
        return vec3f(f32((texels[m.x + (i >> 2u)] >> ((i & 3u) * 8u)) & 255u) / 255.0);
    }
    return unpack4x8unorm(texels[m.x + i]).xyz;
}
fn image(id: u32, uv: vec2f, srgb: bool, spread: f32) -> vec3f {
    let m = images[id];
    let size = vec2f(m.yz);
    let p = fract(uv) * size - 0.5;
    let f = floor(p);
    let d = p - f;
    let x = select(u32(f.x), m.y - 1u, f.x < 0.0);
    let y = select(u32(f.y), m.z - 1u, f.y < 0.0);
    let nx = select(x + 1u, 0u, x + 1u >= m.y);
    let ny = select(y + 1u, 0u, y + 1u >= m.z);
    var a = texel(m, x, y);
    var b = texel(m, nx, y);
    var c = texel(m, x, ny);
    var e = texel(m, nx, ny);
    if srgb {
        a = to_linear(a);
        b = to_linear(b);
        c = to_linear(c);
        e = to_linear(e);
    }
    return mix(mix(a, b, d.x), mix(c, e, d.x), d.y);
}

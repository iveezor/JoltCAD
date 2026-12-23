enable wgpu_binding_array;
// Textures on the GPU's own filtering units, with mip levels. Each image has
// two views: as stored, and decoded from sRGB.
@group(1) @binding(1) var views: binding_array<texture_2d<f32>, 2048>;
@group(1) @binding(2) var tiled: sampler;

fn image(id: u32, uv: vec2f, srgb: bool, spread: f32) -> vec3f {
    let m = images[id];
    let lod = log2(max(spread * f32(max(m.y, m.z)), 1.0));
    let v = textureSampleLevel(views[id * 2u + select(0u, 1u, srgb)], tiled, uv, lod);
    if m.w != 0u { return v.xyz; }
    if srgb { return to_linear(v.xxx); }
    return v.xxx;
}

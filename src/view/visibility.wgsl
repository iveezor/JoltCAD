// Both passes consume the same indexed corner stream. Attribute interpolation
// is perspective-correct, as in the software rasterizer.
struct Camera {
    origin_scale: vec4f,
    right_inv: vec4f,
    down_depth: vec4f,
    eye: vec4f,
    viewport: vec4f,
}
struct Object {
    world: mat4x4f,
    first: vec4u,
}
@group(0) @binding(0) var<storage, read> positions: array<f32>;
@group(0) @binding(1) var<storage, read> corners: array<vec2u>;
@group(0) @binding(2) var<storage, read> objects: array<Object>;
@group(0) @binding(3) var<uniform> camera: Camera;

struct Vertex {
    @builtin(position) clip: vec4f,
    @location(0) weights_depth: vec3f,
    @location(1) @interpolate(flat) ids: vec2u,
}
@vertex fn vertex(@builtin(vertex_index) i: u32) -> Vertex {
    let corner = corners[i];
    let obj = objects[corner.y];
    let j = corner.x * 3u;
    let world = obj.world * vec4f(positions[j], positions[j+1u], positions[j+2u], 1.);
    let d = (world.xyz-camera.origin_scale.xyz)*camera.origin_scale.w;
    let z = dot(d, camera.eye.xyz);
    let w = 1. - z*camera.right_inv.w;
    let q = vec2f(dot(d,camera.right_inv.xyz), dot(d,camera.down_depth.xyz));
    var out: Vertex;
    out.clip = vec4f((q+camera.viewport.xy*w)*camera.viewport.zw,
                     .5*w+z*camera.down_depth.w, w);
    let slot = i%3u;
    out.weights_depth = vec3f(select(0.,1.,slot==1u),select(0.,1.,slot==2u),z);
    out.ids = vec2u(corner.y,i-slot-obj.first.x);
    return out;
}
@fragment fn visibility(v: Vertex) -> @location(0) vec4u {
    return vec4u(bitcast<u32>(v.weights_depth.z),v.ids,pack2x16unorm(v.weights_depth.xy));
}
@fragment fn shadow(v: Vertex) -> @location(0) f32 {
    return v.weights_depth.z;
}

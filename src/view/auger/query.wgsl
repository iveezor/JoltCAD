enable wgpu_ray_query;
// Hardware traversal. Each instance is a run of triangles and carries the
// index of its first one.
const FAR = 1e30;
struct Hit {
    t: f32,
    tri: u32,
    uv: vec2f,
}
@group(1) @binding(0) var scene: acceleration_structure;

// Undefined rays can hang a driver. This is false for any NaN or infinity.
fn sound(o: vec3f, d: vec3f, t: f32) -> bool {
    let q = dot(d, d);
    return dot(o, o) < 1e24 && q > 0.5 && q < 2.0 && t > 0.0;
}
fn closest(o: vec3f, d: vec3f, limit_t: f32, mask: u32) -> Hit {
    if !sound(o, d, limit_t) { return Hit(FAR, 0xffffffffu, vec2f(0.0)); }
    var q: ray_query;
    rayQueryInitialize(&q, scene, RayDesc(1u, mask, 0.0, limit_t, o, d));
    while rayQueryProceed(&q) {}
    let i = rayQueryGetCommittedIntersection(&q);
    if i.kind == RAY_QUERY_INTERSECTION_NONE { return Hit(FAR, 0xffffffffu, vec2f(0.0)); }
    return Hit(i.t, i.primitive_index + i.instance_custom_data, i.barycentrics);
}
fn blocked(o: vec3f, d: vec3f, limit_t: f32) -> bool {
    if !sound(o, d, limit_t) { return true; }
    var q: ray_query;
    rayQueryInitialize(&q, scene, RayDesc(5u, 1u, 0.0, limit_t, o, d));
    while rayQueryProceed(&q) {}
    return rayQueryGetCommittedIntersection(&q).kind != RAY_QUERY_INTERSECTION_NONE;
}

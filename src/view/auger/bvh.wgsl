// Software traversal for adapters without ray query hardware. Triangles are
// stored in leaf order, so a leaf index addresses the vertex buffer directly.
const FAR = 1e30;
struct Hit {
    t: f32,
    tri: u32,
    uv: vec2f,
}
struct Node {
    lo: vec3f,
    first: u32,
    hi: vec3f,
    count: u32,
}
@group(1) @binding(0) var<storage, read> nodes: array<Node>;

fn slab(i: u32, o: vec3f, inv: vec3f, limit_t: f32) -> f32 {
    let a = (nodes[i].lo - o) * inv;
    let b = (nodes[i].hi - o) * inv;
    let lo = min(a, b);
    let hi = max(a, b);
    let near = max(max(lo.x, lo.y), max(lo.z, 0.0));
    let far = min(min(hi.x, hi.y), min(hi.z, limit_t));
    return select(FAR, near, near <= far);
}
fn traverse(o: vec3f, d: vec3f, limit_t: f32, mask: u32, any: bool) -> Hit {
    var best = Hit(limit_t, 0xffffffffu, vec2f(0.0));
    let inv = 1.0 / select(d, vec3f(1e-20), abs(d) < vec3f(1e-20));
    var stack: array<u32, 48>;
    var depth = 0u;
    var id = 0u;
    if slab(0u, o, inv, limit_t) >= FAR { return Hit(FAR, 0xffffffffu, vec2f(0.0)); }
    loop {
        let count = nodes[id].count;
        let first = nodes[id].first;
        if count == 0u {
            let l = slab(id + 1u, o, inv, best.t);
            let r = slab(first, o, inv, best.t);
            if l < FAR && r < FAR {
                stack[depth] = select(id + 1u, first, l <= r);
                depth += 1u;
                id = select(first, id + 1u, l <= r);
                continue;
            }
            if l < FAR {
                id = id + 1u;
                continue;
            }
            if r < FAR {
                id = first;
                continue;
            }
        } else {
            for (var i = first; i < first + count; i++) {
                let a = verts[i * 3u].p;
                let e1 = verts[i * 3u + 1u].p - a;
                let e2 = verts[i * 3u + 2u].p - a;
                let p = cross(d, e2);
                let det = dot(e1, p);
                if abs(det) < 1e-30 { continue; }
                let f = 1.0 / det;
                let s = o - a;
                let u = dot(s, p) * f;
                if u < -1e-7 || u > 1.0000001 { continue; }
                let q = cross(s, e1);
                let v = dot(d, q) * f;
                if v < -1e-7 || u + v > 1.0000001 { continue; }
                let t = dot(e2, q) * f;
                if t <= 0.0 || t >= best.t { continue; }
                if mask != 3u {
                    let clear = mats[objects[verts[i * 3u].object]].opacity < 1.0
                        || mats[objects[verts[i * 3u].object]].transmission > 0.0
                        || mats[objects[verts[i * 3u].object]].membrane > 0.0
                        || mats[objects[verts[i * 3u].object]].coats.z != 0xffffffffu;
                    if (mask == 1u) == clear { continue; }
                }
                best = Hit(t, i, clamp(vec2f(u, v), vec2f(0.0), vec2f(1.0)));
                if any { return best; }
            }
        }
        if depth == 0u { break; }
        depth -= 1u;
        id = stack[depth];
    }
    if best.tri == 0xffffffffu { best.t = FAR; }
    return best;
}
fn closest(o: vec3f, d: vec3f, limit_t: f32, mask: u32) -> Hit {
    return traverse(o, d, limit_t, mask, false);
}
fn blocked(o: vec3f, d: vec3f, limit_t: f32) -> bool {
    return traverse(o, d, limit_t, 1u, true).tri != 0xffffffffu;
}

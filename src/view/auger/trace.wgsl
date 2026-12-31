// The path tracer. `query.wgsl` or `bvh.wgsl` is prepended and supplies
// closest() and blocked(). The surface model matches optics.rs so that the CPU
// integrator in reference/transport.rs is an independent check on this file.

const PI = 3.14159265359;
const TAU = 6.28318530718;
const NONE = 0xffffffffu;

// Material flags.
const TANGENTS = 1u;
const BACKLIT = 2u;
const TEXTURED = 4u;
const COATED = 8u;

struct Params {
    size: vec2u,
    first: u32,
    count: u32,
    right: vec3f,
    origin_x: f32,
    up: vec3f,
    origin_y: f32,
    eye: vec3f,
    scale: f32,
    center: vec3f,
    inv_distance: f32,
    sun_dir: vec3f,
    sun_slope: f32,
    sun: vec3f,
    extent: f32,
    sky: vec3f,
    day: f32,
    horizon: vec3f,
    aperture: f32,
    below: vec3f,
    focus: f32,
    env_size: vec2u,
    env_turn: f32,
    env_gain: f32,
    opaque: u32,
    lamps: u32,
    lights: u32,
    spare: u32,
    bounces: u32,
    seed: u32,
    clamp: f32,
    filter_width: f32,
    log_samples: u32,
    walk: u32,
    first_light: u32,
    tiles: u32,
    offset: vec2u,
    // Whether the camera moves, and when the first sample looks.
    shutter: vec2f,
    // Bottom and top of the fog, then its tint and density.
    layer: vec2f,
    // Whether open sky leaves the picture clear, then one more than the ID of
    // the ground that only catches shadows.
    cutout: vec2u,
    mist: vec4f,
    // Change of right, up, eye with scale, and center with one over distance
    // while the shutter is open.
    sweep: array<vec4f, 4>,
}
struct Material {
    color: vec3f,
    metal: f32,
    emission: vec3f,
    rough: f32,
    scatter: vec3f,
    transmission: f32,
    attenuation: vec3f,
    distance: f32,
    sheen: vec3f,
    sheen_rough: f32,
    sss_tint: vec3f,
    sss_weight: f32,
    sss_radius: f32,
    ior: f32,
    thickness: f32,
    opacity: f32,
    anisotropy: f32,
    angle: f32,
    coat: f32,
    coat_rough: f32,
    membrane: f32,
    iridescence: f32,
    film_nm: f32,
    flakes: f32,
    grain: f32,
    triplanar: f32,
    brightness: f32,
    flags: u32,
    // base, roughness, metallic, normal
    maps: vec4u,
    // emitter, thickness, brush, polish
    more: vec4u,
    // coat normal, coat amount, cutout, where a hard cutout ends
    coats: vec4u,
}
struct Vertex {
    p: vec3f,
    n: u32,
    uv: vec2f,
    object: u32,
    // Place among the lights, for glowing triangles.
    light: u32,
}

// Each scene compiles only what its materials need.
// Glass, cutouts and other see-through surfaces.
override CLEAR: bool = true;
// Membranes, subsurface light and random walks.
override DEEP: bool = true;
override FOG: bool = true;
@group(0) @binding(0) var<uniform> P: Params;
@group(0) @binding(1) var<storage, read> verts: array<Vertex>;
@group(0) @binding(2) var<storage, read> objects: array<u32>;
@group(0) @binding(3) var<storage, read> mats: array<Material>;
@group(0) @binding(4) var<storage, read> images: array<vec4u>;
@group(0) @binding(5) var<storage, read> texels: array<u32>;
@group(0) @binding(6) var<storage, read> glow: array<vec4f>;
@group(0) @binding(7) var<storage, read_write> stats: array<vec4f>;
@group(0) @binding(8) var<storage, read> env: array<vec4f>;
@group(0) @binding(9) var<storage, read> env_alias: array<vec2f>;
@group(0) @binding(10) var<storage, read> tiles: array<u32>;
@group(0) @binding(11) var<storage, read_write> film: array<vec4f>;
@group(0) @binding(12) var<storage, read_write> even: array<vec4f>;
@group(0) @binding(13) var<storage, read_write> guide: array<vec4f>;

// ---------------------------------------------------------------- sampling

var<private> seq: u32;
var<private> dim: u32;

fn mix32(a: u32) -> u32 {
    var x = a;
    x = (x ^ (x >> 16u)) * 0x7feb352du;
    x = (x ^ (x >> 15u)) * 0x846ca68bu;
    return x ^ (x >> 16u);
}
fn scramble(a: u32, s: u32) -> u32 {
    var x = a;
    x ^= x * 0x3d20adeau;
    x += s;
    x *= (s >> 16u) | 1u;
    x ^= x * 0x05526c56u;
    x ^= x * 0x53a22864u;
    return x;
}
fn sobol(v: u32) -> u32 {
    var x = v;
    x ^= x << 16u;
    x ^= (x & 0x00ff00ffu) << 8u;
    x ^= (x & 0x0f0f0f0fu) << 4u;
    x ^= (x & 0x33333333u) << 2u;
    x ^= (x & 0x55555555u) << 1u;
    return x;
}
fn unit(x: u32) -> f32 {
    return (f32(x >> 9u) + 0.5) * 1.1920928955078125e-7;
}
// Owen-scrambled Sobol pairs over a Morton-ordered film. Each pair is a
// (0,2) sequence within a pixel and its error is blue noise across pixels.
fn draw2() -> vec2f {
    dim += 1u;
    let s = mix32(dim * 0x9e3779b9u ^ P.seed);
    let i = reverseBits(scramble(reverseBits(seq), s));
    return vec2f(
        unit(reverseBits(scramble(i, mix32(s ^ 0x51633e2du)))),
        unit(reverseBits(scramble(reverseBits(sobol(i)), mix32(s ^ 0x68bc21ebu)))),
    );
}
fn draw1() -> f32 {
    return draw2().x;
}
fn morton(a: vec2u) -> u32 {
    var v = a & vec2u(0xffffu);
    v = (v | (v << vec2u(8u))) & vec2u(0x00ff00ffu);
    v = (v | (v << vec2u(4u))) & vec2u(0x0f0f0f0fu);
    v = (v | (v << vec2u(2u))) & vec2u(0x33333333u);
    v = (v | (v << vec2u(1u))) & vec2u(0x55555555u);
    return v.x | (v.y << 1u);
}

fn luma(c: vec3f) -> f32 {
    return dot(c, vec3f(0.2126, 0.7152, 0.0722));
}
fn largest(c: vec3f) -> f32 {
    return max(c.x, max(c.y, c.z));
}
fn power(a: f32, b: f32) -> f32 {
    if a <= 0.0 { return 0.0; }
    let r = b / a;
    return 1.0 / (1.0 + r * r);
}
fn unit_or(v: vec3f, other: vec3f) -> vec3f {
    let l = dot(v, v);
    return select(other, v * inverseSqrt(l), l > 1e-20);
}
fn ortho(n: vec3f) -> vec3f {
    let s = select(-1.0, 1.0, n.z >= 0.0);
    let a = -1.0 / (s + n.z);
    let b = n.x * n.y * a;
    return vec3f(b, s + n.y * n.y * a, -n.y);
}
fn on_disk(u: vec2f) -> vec2f {
    let a = 2.0 * u - 1.0;
    if a.x == 0.0 && a.y == 0.0 { return vec2f(0.0); }
    if abs(a.x) > abs(a.y) {
        let t = PI * 0.25 * a.y / a.x;
        return a.x * vec2f(cos(t), sin(t));
    }
    let t = PI * 0.5 - PI * 0.25 * a.x / a.y;
    return a.y * vec2f(cos(t), sin(t));
}
fn hemisphere(n: vec3f, u: vec2f) -> vec3f {
    let d = on_disk(u);
    let t = ortho(n);
    return normalize(t * d.x + cross(n, t) * d.y + n * sqrt(max(1.0 - dot(d, d), 1e-7)));
}
// Step off a surface by a distance that follows float spacing at p.
fn lift(p: vec3f, n: vec3f) -> vec3f {
    let of_i = vec3i(256.0 * n);
    let p_i = bitcast<vec3f>(bitcast<vec3i>(p) + select(of_i, -of_i, p < vec3f(0.0)));
    return select(p_i, p + n * (1.0 / 65536.0), abs(p) < vec3f(1.0 / 32.0));
}

// ---------------------------------------------------------------- textures

fn to_linear(c: vec3f) -> vec3f {
    return select(pow((c + 0.055) / 1.055, vec3f(2.4)), c / 12.92, c <= vec3f(0.04045));
}
struct Lookup {
    uv: vec2f,
    p: vec3f,
    w: vec3f,
    planar: bool,
    // Width of the ray's footprint in texture coordinates.
    spread: f32,
}
fn look(id: u32, at: Lookup, srgb: bool) -> vec3f {
    if at.planar {
        return image(id, at.p.yz, srgb, at.spread) * at.w.x
            + image(id, at.p.xz, srgb, at.spread) * at.w.y
            + image(id, at.p.xy, srgb, at.spread) * at.w.z;
    }
    return image(id, at.uv, srgb, at.spread);
}
fn cell_hash(v: vec3f) -> f32 {
    let c = bitcast<vec3u>(vec3i(floor(v)));
    var x = (c.x * 73856093u) ^ (c.y * 19349663u) ^ (c.z * 83492791u);
    x = (x ^ (x >> 16u)) * 0x7feb352du;
    x = (x ^ (x >> 15u)) * 0x846ca68bu;
    return f32(x ^ (x >> 16u)) / 4294967295.0;
}

// ---------------------------------------------------------------- surface

fn unpack_normal(a: u32) -> vec3f {
    let e = unpack2x16snorm(a);
    var v = vec3f(e, 1.0 - abs(e.x) - abs(e.y));
    if v.z < 0.0 {
        let s = select(vec2f(-1.0), vec2f(1.0), v.xy >= vec2f(0.0));
        v = vec3f((1.0 - abs(v.yx)) * s, v.z);
    }
    return normalize(v);
}
struct Surface {
    p: vec3f,
    object: u32,
    // Smoothed position for shadow rays on low polygon curves.
    lifted: vec3f,
    mat: u32,
    // Outward face normal and interpolated normal on the viewer's side.
    g: vec3f,
    entering: bool,
    s: vec3f,
    opacity: f32,
    n: vec3f,
    rough: f32,
    t: vec3f,
    metal: f32,
    b: vec3f,
    coat: f32,
    coat_n: vec3f,
    coat_rough: f32,
    base: vec3f,
    ior: f32,
    emission: vec3f,
    thickness: f32,
    alpha: vec2f,
    thickness_scale: f32,
    through: f32,
}
fn reach(n: vec3f, v: vec3f) -> vec3f {
    // Keep a mapped or interpolated normal facing the viewer.
    let c = dot(n, v);
    if c > 1e-3 { return n; }
    return normalize(n + v * (1e-2 - c));
}
// `width` is the footprint of the ray where it lands.
fn surface(h: Hit, d: vec3f, width: f32) -> Surface {
    var r: Surface;
    let i = h.tri * 3u;
    let a = verts[i];
    let b = verts[i + 1u];
    let c = verts[i + 2u];
    let w = vec3f(1.0 - h.uv.x - h.uv.y, h.uv);
    let e1 = b.p - a.p;
    let e2 = c.p - a.p;
    r.p = a.p + e1 * w.y + e2 * w.z;
    r.object = a.object;
    r.mat = objects[a.object];
    let m = &mats[r.mat];
    let na = unpack_normal(a.n);
    let nb = unpack_normal(b.n);
    let nc = unpack_normal(c.n);
    var s = unit_or(na * w.x + nb * w.y + nc * w.z, na);
    let area = cross(e1, e2);
    var g = unit_or(area, s);
    if dot(g, s) < 0.0 { g = -g; }
    r.entering = dot(g, d) < 0.0;
    let side = select(-1.0, 1.0, r.entering);
    // Hanika, Hacking the Shadow Terminator, Ray Tracing Gems II.
    r.lifted = r.p;
    if r.entering {
        let ta = min(0.0, dot(r.p - a.p, na));
        let tb = min(0.0, dot(r.p - b.p, nb));
        let tc = min(0.0, dot(r.p - c.p, nc));
        r.lifted = r.p - (na * (ta * w.x) + nb * (tb * w.y) + nc * (tc * w.z));
    }
    r.g = g * side;
    s = reach(s * side, -d);
    r.s = s;
    var at: Lookup;
    at.uv = a.uv * w.x + b.uv * w.y + c.uv * w.z;
    at.planar = (*m).triplanar > 0.0;
    let du = b.uv - a.uv;
    let dv = c.uv - a.uv;
    let det = du.x * dv.y - du.y * dv.x;
    at.spread = width * sqrt(abs(det) * inverseSqrt(max(dot(area, area), 1e-30)));
    if at.planar {
        at.spread = width * (*m).triplanar;
        at.p = r.p * (*m).triplanar;
        var q = s * s;
        q *= q;
        at.w = q / max(q.x + q.y + q.z, 1e-12);
    }
    r.base = (*m).color;
    r.emission = (*m).emission;
    r.metal = (*m).metal;
    r.rough = (*m).rough;
    r.n = s;
    r.coat_n = s;
    r.coat = (*m).coat;
    r.coat_rough = (*m).coat_rough;
    r.thickness_scale = 1.0;
    r.opacity = (*m).opacity;
    r.ior = (*m).ior;
    let flags = (*m).flags;
    if (flags & TEXTURED) != 0u {
        let maps = (*m).maps;
        let more = (*m).more;
        if maps.x != NONE { r.base *= look(maps.x, at, true); }
        if maps.y != NONE { r.rough = look(maps.y, at, false).x; }
        if maps.z != NONE { r.metal = look(maps.z, at, false).x; }
        if more.x != NONE { r.emission *= look(more.x, at, true); }
        if more.y != NONE { r.thickness_scale = look(more.y, at, false).y; }
        if more.w != NONE { r.rough *= 1.0 - 0.9 * look(more.w, at, false).x; }
        if (*m).coats.y != NONE { r.coat *= look((*m).coats.y, at, false).x; }
        if CLEAR && (*m).coats.z != NONE {
            // Smaller copies of a cutout lose its fine parts.
            var near = at;
            near.spread = 0.0;
            r.opacity *= look((*m).coats.z, near, false).x;
            let edge = bitcast<f32>((*m).coats.w);
            if edge > 0.0 { r.opacity = select(0.0, 1.0, r.opacity >= edge); }
        }
    }
    r.thickness = (*m).thickness * r.thickness_scale;
    r.t = vec3f(0.0);
    var strength = 0.0;
    if (flags & TANGENTS) != 0u {
        var t = vec3f(0.0);
        var bt = vec3f(0.0);
        if abs(det) > 1e-12 {
            t = (e1 * dv.y - e2 * du.y) * sign(det);
            bt = (e1 * dv.x - e2 * du.x) * sign(det);
        }
        t = unit_or(t - s * dot(t, s), ortho(s));
        let x = cross(s, t);
        let y = x * select(1.0, -1.0, dot(x, bt) < 0.0);
        let frame = mat3x3f(t, y, s);
        if (*m).maps.w != NONE {
            r.n = unit_or(frame * (look((*m).maps.w, at, false) * 2.0 - 1.0), s);
        }
        if (*m).coats.x != NONE {
            r.coat_n = unit_or(frame * (look((*m).coats.x, at, false) * 2.0 - 1.0), s);
        }
        if (*m).flakes > 0.0 {
            let cell = vec3f(at.uv, 0.0) * (*m).grain;
            if cell_hash(cell) < (*m).flakes {
                r.n = unit_or(r.n + t * ((cell_hash(cell + vec3f(0.0, 0.0, 1.0)) - 0.5) * 0.8)
                    + y * ((cell_hash(cell + vec3f(0.0, 0.0, 2.0)) - 0.5) * 0.8), r.n);
                r.rough *= 0.34;
            }
        }
        var brush = vec3f(1.0, 0.0, 1.0);
        if (*m).more.z != NONE {
            let v = look((*m).more.z, at, false);
            let q = v.xy * 2.0 - 1.0;
            let l = length(q);
            brush = vec3f(select(vec2f(1.0, 0.0), q / l, l > 1e-6), v.z);
        }
        let cs = cos((*m).angle);
        let sn = sin((*m).angle);
        r.t = t * (cs * brush.x - sn * brush.y) + y * (cs * brush.y + sn * brush.x);
        strength = (*m).anisotropy * brush.z;
    }
    r.n = reach(r.n, -d);
    r.coat_n = reach(r.coat_n, -d);
    r.t = unit_or(r.t - r.n * dot(r.t, r.n), ortho(r.n));
    r.b = cross(r.n, r.t);
    let q = max(r.rough * r.rough, 0.001);
    r.alpha = vec2f(q + (1.0 - q) * strength * strength, q);
    let trans = (*m).transmission;
    r.through = (1.0 - r.metal) * (trans + (1.0 - trans) * (*m).membrane);
    return r;
}
fn schlick(f0: vec3f, c: f32) -> vec3f {
    let x = 1.0 - clamp(c, 0.0, 1.0);
    let x2 = x * x;
    return f0 + (1.0 - f0) * (x2 * x2 * x);
}
fn coating(c: f32) -> f32 {
    let x = 1.0 - clamp(c, 0.0, 1.0);
    let x2 = x * x;
    return 0.04 + 0.96 * x2 * x2 * x;
}
fn thin_film(m: u32, c: f32) -> vec3f {
    let amount = mats[m].iridescence;
    if amount <= 0.0 { return vec3f(1.0); }
    let angle = sqrt(max(1.0 - (1.0 - c * c) / 1.69, 0.0));
    let phase = 4.0 * PI * 1.3 * mats[m].film_nm * angle / vec3f(650.0, 510.0, 475.0);
    return mix(vec3f(1.0), 0.68 - 0.32 * cos(phase), amount);
}
// The hit being shaded. One per invocation, so private storage saves
// passing large structures through every light sampler.
var<private> S: Surface;
var<private> K: Lobes;
var<private> V: vec3f;
// Tight lobes find lights by reflection, so both strategies are weighted.
var<private> TIGHT: bool;

fn specular_color() -> vec3f {
    let q = (S.ior - 1.0) / (S.ior + 1.0);
    return mix(vec3f(q * q), S.base, S.metal);
}
fn ggx(h: vec3f) -> f32 {
    let q = vec2f(dot(h, S.t), dot(h, S.b)) / S.alpha;
    let c = dot(h, S.n);
    let d = dot(q, q) + c * c;
    return 1.0 / max(PI * S.alpha.x * S.alpha.y * d * d, 1e-12);
}
fn lambda(d: vec3f) -> f32 {
    let q = vec2f(dot(d, S.t), dot(d, S.b)) * S.alpha;
    let c = dot(d, S.n);
    return 0.5 * (sqrt(1.0 + dot(q, q) / max(c * c, 1e-9)) - 1.0);
}
fn coat_alpha() -> f32 {
    let r = max(S.coat_rough, 0.035);
    return r * r;
}
// Visible normal sampling with spherical caps (Dupuy and Benyoub 2023).
fn half_vector(v: vec3f, t: vec3f, b: vec3f, n: vec3f, alpha: vec2f, u: vec2f) -> vec3f {
    let w = normalize(vec3f(alpha * vec2f(dot(v, t), dot(v, b)), dot(v, n)));
    let phi = TAU * u.x;
    let z = (1.0 - u.y) * (1.0 + w.z) - w.z;
    let r = sqrt(clamp(1.0 - z * z, 0.0, 1.0));
    let c = vec3f(r * cos(phi), r * sin(phi), z) + w;
    let h = vec3f(c.xy * alpha, max(c.z, 1e-6));
    return normalize(t * h.x + b * h.y + n * h.z);
}

struct Lobes {
    // Specular, diffuse and coat, then transmitted and subsurface events.
    pick: vec3f,
    transmit: f32,
    fresnel: vec3f,
    volume: f32,
    // Light that bounces between microfacets before it leaves a rough surface.
    echo: vec3f,
}
// Share of light one bounce on GGX microfacets loses, fitted to 0.012 rms.
fn ggx_loss(c: f32, r: f32) -> f32 {
    let q = vec4f(c * r, c * c, r * r, 1.0);
    let a = 1.9585 - 2.6841 * c - 5.7762 * r + dot(q, vec4f(25.9217, -6.524, 5.1186, 0.0));
    let b = 5.1819 * c - 8.0644 * r + dot(q, vec4f(4.2834, 1.6171, 21.9596, 1.0));
    return clamp(r * r * a / (abs(b) + 1e-4), 0.0, 0.8);
}
fn lobes() -> Lobes {
    var r: Lobes;
    let c = clamp(dot(S.n, V), 0.0, 1.0);
    let f0 = specular_color();
    let lost = ggx_loss(c, sqrt(sqrt(S.alpha.x * S.alpha.y)));
    r.echo = 1.0 + f0 * (lost / (1.0 - lost));
    r.fresnel = schlick(f0, c) * thin_film(S.mat, c);
    let f = luma(r.fresnel);
    r.transmit = clamp(S.through * (1.0 - f), 0.0, 0.98);
    let base = (1.0 - S.metal) * (1.0 - S.through);
    let sss = mats[S.mat].sss_weight;
    r.volume = 0.0;
    if DEEP && P.walk != 0u && sss > 0.0 {
        r.volume = min(base * sss * (1.0 - f), 0.94 * (1.0 - r.transmit));
    }
    var keep = 1.0;
    if r.volume > 0.0 { keep = 1.0 - sss; }
    let tone = clamp(luma(S.base), 0.08, 1.0);
    let cover = S.coat * coating(dot(S.coat_n, V));
    r.pick = vec3f(
        max(f * (1.0 - cover), 0.02),
        base * keep * tone * (1.0 - f) * (1.0 - cover) + 0.1 * luma(mats[S.mat].sheen),
        select(0.0, max(cover, 0.04), S.coat > 0.0),
    );
    r.pick *= (1.0 - r.transmit - r.volume) / (r.pick.x + r.pick.y + r.pick.z);
    return r;
}
struct Response {
    value: vec3f,
    pdf: f32,
}
// The path is at a fog droplet instead of a surface.
var<private> MIST: bool;
fn lit(l: vec3f) -> bool {
    return (FOG && MIST) || dot(l, S.s) > 0.0;
}
// Cosine-weighted response and the density of sample_lobe for the same pair.
fn respond(l: vec3f) -> Response {
    var r: Response;
    if FOG && MIST {
        let f = phase(-dot(V, l));
        return Response(vec3f(f), f);
    }
    let h = unit_or(V + l, S.n);
    let nv = max(dot(S.n, V), 1e-5);
    let nl = max(dot(S.n, l), 0.0);
    let vh = clamp(dot(V, h), 0.0, 1.0);
    let f = schlick(specular_color(), vh) * thin_film(S.mat, vh);
    let base = S.base * ((1.0 - S.metal) * (1.0 - S.through));
    var diffuse = base * (1.0 - f) / PI;
    if K.volume > 0.0 { diffuse *= 1.0 - mats[S.mat].sss_weight; }
    var spec = vec3f(0.0);
    let lv = lambda(V);
    let d = ggx(h);
    if nl > 0.0 { spec = f * K.echo * d / (4.0 * nv * (1.0 + lv + lambda(l))); }
    r.value = diffuse * nl + spec;
    let sheen = mats[S.mat].sheen;
    if sheen.x + sheen.y + sheen.z > 0.0 {
        r.value += sheen * (pow(1.0 - vh, 1.0 + 4.0 * (1.0 - mats[S.mat].sheen_rough)) * nl);
    }
    r.pdf = K.pick.x * d / (4.0 * nv * (1.0 + lv)) + K.pick.y * nl / PI;
    if S.coat > 0.0 {
        let cv = max(dot(S.coat_n, V), 1e-5);
        let cl = max(dot(S.coat_n, l), 0.0);
        let ch = max(dot(S.coat_n, h), 0.0);
        let a = coat_alpha();
        let a2 = a * a;
        let q = 1.0 + (a2 - 1.0) * ch * ch;
        let dc = a2 / max(PI * q * q, 1e-12);
        let gl = 2.0 * cl / (cl + sqrt(a2 + (1.0 - a2) * cl * cl));
        let gv = 2.0 * cv / (cv + sqrt(a2 + (1.0 - a2) * cv * cv));
        let cover = S.coat * coating(vh);
        r.value = r.value * (1.0 - cover) + vec3f(cover * dc * gl * gv / (4.0 * cv));
        r.pdf += K.pick.z * dc * gv / (4.0 * cv);
    }
    return r;
}

// ---------------------------------------------------------------- media

struct Media {
    // Material and object of nested transparent solids, innermost last.
    ids: array<vec2u, 4>,
    scales: vec4f,
    depth: u32,
}
fn medium_ratio(m: ptr<function, Media>, s: Surface) -> f32 {
    let ior = s.ior;
    if !CLEAR || (*m).depth == 0u { return ior; }
    let top = (*m).ids[(*m).depth - 1u];
    if s.entering { return ior / mats[top.x].ior; }
    if top.y == s.object {
        if (*m).depth == 1u { return mats[top.x].ior; }
        return mats[top.x].ior / mats[(*m).ids[(*m).depth - 2u].x].ior;
    }
    return 1.0;
}
fn medium_cross(m: ptr<function, Media>, s: Surface) {
    if !s.entering {
        for (var i = i32((*m).depth) - 1; i >= 0; i--) {
            if (*m).ids[i].y == s.object {
                for (var j = u32(i); j + 1u < (*m).depth; j++) {
                    (*m).ids[j] = (*m).ids[j + 1u];
                    (*m).scales[j] = (*m).scales[j + 1u];
                }
                (*m).depth -= 1u;
                break;
            }
        }
    } else if s.thickness > 0.0 && s.opacity > 0.0 && s.through > 0.0 && (*m).depth < 4u {
        (*m).ids[(*m).depth] = vec2u(s.mat, s.object);
        (*m).scales[(*m).depth] = s.thickness_scale;
        (*m).depth += 1u;
    }
}
fn medium_fade(m: ptr<function, Media>, distance: f32) -> vec3f {
    if !CLEAR || (*m).depth == 0u { return vec3f(1.0); }
    let i = (*m).depth - 1u;
    let k = (*m).ids[i].x;
    let d = select(distance, mats[k].thickness, distance >= FAR);
    return pow(max(mats[k].attenuation, vec3f(1e-8)), vec3f(max(d, 0.0) * (*m).scales[i] / mats[k].distance));
}

// ---------------------------------------------------------------- fog

// Droplets send light onward more than back (Henyey and Greenstein).
const LEAN = 0.35;
fn phase(c: f32) -> f32 {
    let q = 1.0 + LEAN * LEAN - 2.0 * LEAN * c;
    return (1.0 - LEAN * LEAN) / (4.0 * PI * q * sqrt(q));
}
fn onward(d: vec3f, u: vec2f) -> vec3f {
    let q = (1.0 - LEAN * LEAN) / (1.0 - LEAN + 2.0 * LEAN * u.x);
    let c = clamp((1.0 + LEAN * LEAN - q * q) / (2.0 * LEAN), -1.0, 1.0);
    let t = ortho(d);
    let r = sqrt(1.0 - c * c);
    return normalize(d * c + t * (r * cos(TAU * u.y)) + cross(d, t) * (r * sin(TAU * u.y)));
}
// Where a ray enters and leaves the layer of fog, up to a distance.
fn foggy(o: vec3f, d: vec3f, distance: f32) -> vec2f {
    let slope = select(d.z, 1e-9, abs(d.z) < 1e-9);
    let ends = (P.layer - o.z) / slope;
    let a = clamp(min(ends.x, ends.y), 0.0, distance);
    return vec2f(a, clamp(max(ends.x, ends.y), a, distance));
}
fn veil(o: vec3f, d: vec3f, distance: f32) -> f32 {
    if !FOG { return 1.0; }
    let s = foggy(o, d, distance);
    return exp(-P.mist.w * (s.y - s.x));
}
struct Drift {
    hit: bool,
    t: f32,
    weight: f32,
}
// Meet a droplet before the next surface, or pass. Camera rays look into thin
// fog more often than chance would, and near lamps, where the glow is.
fn drift(o: vec3f, d: vec3f, distance: f32, direct: bool) -> Drift {
    var r = Drift(false, 0.0, 1.0);
    let span = foggy(o, d, distance);
    let len = span.y - span.x;
    let lost = 1.0 - exp(-P.mist.w * len);
    if lost < 1e-6 { return r; }
    let u = draw2();
    var chance = lost;
    if direct { chance = max(lost, min(sqrt(lost), 0.5)); }
    if u.x >= chance {
        r.weight = (1.0 - lost) / (1.0 - chance);
        return r;
    }
    r.hit = true;
    var t = -log(max(1.0 - u.y * lost, 1e-30)) / P.mist.w;
    r.weight = lost / chance;
    if direct && P.lights > 0u {
        let e = draw2();
        let at = choose(o + d * (span.x + min(len, 3.0 / P.mist.w) * e.x), vec3f(0.0), e.y);
        if at.light != NONE {
            let row = P.first_light + at.light * 4u;
            var c = glow[row].xyz;
            if bitcast<u32>(glow[row + 1u].w) != LEAF {
                c += (glow[row + 1u].xyz + glow[row + 2u].xyz) / 3.0;
            }
            // Even steps of the angle seen from the light.
            let to = c - o - d * span.x;
            let near = dot(to, d);
            let off = max(length(to - d * near), 1e-4 / P.mist.w);
            let from_a = atan(-near / off);
            let wide = atan((len - near) / off) - from_a;
            if u.x < 0.5 * chance { t = near + off * tan(from_a + wide * u.y); }
            t = clamp(t, 0.0, len);
            let plain = P.mist.w * exp(-P.mist.w * t) / lost;
            let gap = t - near;
            let angled = off / (wide * (off * off + gap * gap));
            r.weight *= plain / (0.5 * (plain + angled));
        }
    }
    r.t = span.x + min(t, len);
    return r;
}

// Colored shadows. Opaque blockers are answered by a single any-hit query.
fn shadow(from_p: vec3f, d: vec3f, distance: f32, width: f32) -> vec3f {
    if blocked(from_p, d, distance) { return vec3f(0.0); }
    if !CLEAR { return vec3f(1.0); }
    var light = vec3f(1.0);
    var m: Media;
    var p = from_p;
    var left = distance;
    for (var i = 0u; i < 16u; i++) {
        let h = closest(p, d, left, 2u);
        if h.tri == NONE { return light * medium_fade(&m, left); }
        light *= medium_fade(&m, h.t);
        var s = surface(h, d, width);
        // The same loss at each face that a path pays on its way through.
        let q = (s.ior - 1.0) / (s.ior + 1.0);
        let pass_f = 1.0 - schlick(vec3f(q * q), abs(dot(s.n, d))).x;
        if s.entering || s.thickness == 0.0 {
            light *= (1.0 - s.opacity) + s.base * (s.opacity * s.through * pass_f);
        } else {
            light *= (1.0 - s.opacity) + s.opacity * s.through * pass_f;
        }
        medium_cross(&m, s);
        if largest(light) < 1e-4 { return vec3f(0.0); }
        p = lift(s.p, -s.g);
        left = select(left - h.t, FAR, left >= FAR);
        if left <= 0.0 { return light; }
    }
    return vec3f(0.0);
}

// ---------------------------------------------------------------- sky

fn sky_hash(p: vec2f) -> f32 {
    let q = bitcast<vec2u>(vec2i(p));
    var v = (q.x * 0x9e3779b1u) ^ (q.y * 0x85ebca77u);
    v ^= v >> 16u;
    v *= 0x7feb352du;
    return f32(v >> 8u) / 16777216.0;
}
fn sky_noise(p: vec2f) -> f32 {
    let a = floor(p);
    let t = p - a;
    let w = t * t * (3.0 - 2.0 * t);
    return mix(mix(sky_hash(a), sky_hash(a + vec2f(1.0, 0.0)), w.x),
        mix(sky_hash(a + vec2f(0.0, 1.0)), sky_hash(a + vec2f(1.0, 1.0)), w.x), w.y);
}
fn env_uv(d: vec3f) -> vec2f {
    return vec2f(fract(atan2(d.y, d.x) / TAU + P.env_turn), acos(clamp(d.z, -1.0, 1.0)) / PI);
}
fn env_pixel(d: vec3f) -> vec4f {
    let q = min(vec2u(env_uv(d) * vec2f(P.env_size)), P.env_size - 1u);
    return env[q.y * P.env_size.x + q.x];
}
fn background(d: vec3f) -> vec3f {
    if P.env_size.x > 0u {
        let p = env_uv(d) * vec2f(P.env_size) - 0.5;
        let f = floor(p);
        let t = p - f;
        let w = i32(P.env_size.x);
        let x = u32((i32(f.x) + w) % w);
        let nx = (x + 1u) % P.env_size.x;
        let y = u32(max(f.y, 0.0)) * P.env_size.x;
        let ny = min(u32(max(f.y + 1.0, 0.0)), P.env_size.y - 1u) * P.env_size.x;
        return mix(mix(env[y + x].xyz, env[y + nx].xyz, t.x),
            mix(env[ny + x].xyz, env[ny + nx].xyz, t.x), t.y);
    }
    let z = d.z;
    var c: vec3f;
    if z < 0.0 {
        c = mix(P.horizon, P.below, sqrt(min(-z * 1.6, 1.0)));
    } else {
        c = mix(P.horizon, P.sky, sqrt(min(z * 3.2, 1.0)));
    }
    let q = d.xy / (0.45 + abs(z));
    if P.day > 0.0 && z > 0.0 {
        let k = q * 12.0;
        let density = sky_noise(k) * 0.55 + sky_noise(k * 2.3) * 0.30 + sky_noise(k * 5.1) * 0.15;
        let cover = clamp((density - 0.51) * 0.63, 0.0, 0.21);
        c = mix(c, vec3f(0.9, 0.78, 0.73), P.day * cover * min(z * 8.0, 1.0));
    } else if P.day < 1.0 {
        let grid = q * 32.0;
        let cell = floor(grid);
        let star = sky_hash(cell);
        if star > 0.962 {
            let e = grid - cell - vec2f(sky_hash(cell + 18.0), sky_hash(cell + 35.0));
            c += vec3f(0.31, 0.38, 0.55)
                * ((1.0 - P.day) * (star - 0.962) * 8.0 * max(1.0 - dot(e, e) * 280.0, 0.0));
        }
    }
    return c;
}

// ---------------------------------------------------------------- lights

fn start_ray(l: vec3f) -> vec3f {
    if lit(l) {
        return lift(S.lifted, S.g);
    }
    return lift(S.p, -S.g);
}
// One light sample. The shadow ray is traced by the caller, in one place.
struct Beam {
    l: vec3f,
    distance: f32,
    // Reflected light, or arriving light when it lands on the far side.
    gain: vec3f,
}
// Light that reaches the back of a leaf, shade or waxy solid. Returns where
// its shadow ray leaves the far surface.
fn backlight(b: ptr<function, Beam>) -> vec3f {
    let l = (*b).l;
    let m = S.mat;
    let single = mats[m].sss_weight > 0.0 && K.volume == 0.0;
    let inside = lift(S.p, -S.g);
    var glow = vec3f(mats[m].membrane * (1.0 - S.metal));
    if !single && glow.x <= 0.0 {
        (*b).gain = vec3f(0.0);
        return inside;
    }
    let h = closest(inside, l, (*b).distance, 3u);
    var depth = S.thickness;
    var from_p = inside;
    var left = (*b).distance;
    if h.tri != NONE && verts[h.tri * 3u].object == S.object {
        depth = h.t * S.thickness_scale;
        from_p = inside + l * h.t;
        let e = verts[h.tri * 3u];
        let f = cross(verts[h.tri * 3u + 1u].p - e.p, verts[h.tri * 3u + 2u].p - e.p);
        from_p = lift(from_p, unit_or(f, l) * sign(dot(f, l)));
        left = select(left - h.t, FAR, left >= FAR);
    }
    if single {
        var lengths = vec3f(max(mats[m].sss_radius, 1e-6));
        let own = mats[m].scatter;
        if own.x + own.y + own.z > 0.0 { lengths = max(own, vec3f(1e-6)); }
        glow += mats[m].sss_tint * exp(-depth / lengths) * ((1.0 - S.metal) * mats[m].sss_weight);
    }
    (*b).gain *= S.base * glow * (max(-dot(S.n, l), 0.0) / PI);
    if left <= 0.0 { (*b).gain = vec3f(0.0); }
    (*b).distance = left;
    return from_p;
}
fn receive(l: vec3f, distance: f32, energy: vec3f, other: f32) -> Beam {
    var b = Beam(l, distance, vec3f(0.0));
    if lit(l) {
        let r = respond(l);
        b.gain = energy * r.value;
        if other > 0.0 { b.gain *= power(other, r.pdf); }
    } else if DEEP && (mats[S.mat].flags & BACKLIT) != 0u {
        b.gain = energy;
    }
    return b;
}
fn disk_density(slope: f32, c: f32) -> f32 {
    return 1.0 / (PI * slope * slope * c * c * c);
}
fn sunlight(u: vec2f) -> Beam {
    let t = ortho(P.sun_dir);
    let q = on_disk(u) * P.sun_slope;
    let l = normalize(P.sun_dir + t * q.x + cross(P.sun_dir, t) * q.y);
    return receive(l, FAR, P.sun, disk_density(P.sun_slope, dot(l, P.sun_dir)));
}
fn skylight(u: vec2f, e: vec2f) -> Beam {
    let n = P.env_size.x * P.env_size.y;
    let x = u.x * f32(n);
    var i = min(u32(x), n - 1u);
    let a = env_alias[i];
    if u.y >= a.y { i = bitcast<u32>(a.x); }
    let q = (vec2f(vec2u(i % P.env_size.x, i / P.env_size.x)) + e) / vec2f(P.env_size);
    let theta = q.y * PI;
    let phi = (q.x - P.env_turn) * TAU;
    let l = vec3f(sin(theta) * cos(phi), sin(theta) * sin(phi), cos(theta));
    let pdf = env[i].w;
    if pdf <= 0.0 { return Beam(l, FAR, vec3f(0.0)); }
    return receive(l, FAR, background(l) / pdf, pdf);
}
// Lights live in a tree. A node is eight spheres, then eight rows of power,
// reach and link. A light is four rows: corner and path, two edges with the
// triangle and a flag, then glow and area. Lamps keep range, radius and LAMP
// in the second row.
const LEAF = 0x80000000u;
// How much one child could light a point that faces n. A zero normal means
// light counts from every side.
fn worth(node: u32, k: u32, p: vec3f, n: vec3f) -> f32 {
    let q = glow[node * 16u + 8u + k];
    if q.x <= 0.0 { return 0.0; }
    let c = glow[node * 16u + k];
    let to = c.xyz - p;
    let d2 = dot(to, to);
    let r2 = c.w * c.w;
    let far = q.y + c.w;
    if d2 > far * far { return 0.0; }
    var facing = 1.0;
    if d2 > r2 && (n.x != 0.0 || n.y != 0.0 || n.z != 0.0) {
        // Cosine to the nearest edge of the sphere.
        let ct = dot(n, to) * inverseSqrt(d2);
        let s2 = r2 / d2;
        let cu = sqrt(1.0 - s2);
        if ct < cu { facing = max(ct * cu + sqrt(max(1.0 - ct * ct, 0.0) * s2), 0.02); }
    }
    return q.x * facing / max(d2, r2);
}
struct Choice {
    light: u32,
    chance: f32,
}
fn choose(p: vec3f, n: vec3f, u: f32) -> Choice {
    var node = 0u;
    var chance = 1.0;
    var pick = u;
    for (var level = 0u; level < 11u; level++) {
        var total = 0.0;
        var held = 0.0;
        var slot = 0u;
        for (var k = 0u; k < 8u; k++) {
            let w = worth(node, k, p, n);
            if w <= 0.0 { continue; }
            total += w;
            let share = w / total;
            if pick < share {
                pick /= share;
                held = w;
                slot = k;
            } else {
                pick = (pick - share) / (1.0 - share);
            }
            pick = clamp(pick, 0.0, 0.99999994);
        }
        if held <= 0.0 { break; }
        chance *= held / total;
        let link = bitcast<u32>(glow[node * 16u + 8u + slot].z);
        if (link & LEAF) != 0u { return Choice(link & ~LEAF, chance); }
        node = link;
    }
    return Choice(NONE, 0.0);
}
// The chance that choose() finds a given light.
fn odds(light: u32, p: vec3f, n: vec3f) -> f32 {
    var path = bitcast<u32>(glow[P.first_light + light * 4u].w);
    var node = 0u;
    var chance = 1.0;
    for (var level = 0u; level < 11u; level++) {
        var total = 0.0;
        var held = 0.0;
        for (var k = 0u; k < 8u; k++) {
            let w = worth(node, k, p, n);
            total += w;
            if k == (path & 7u) { held = w; }
        }
        if held <= 0.0 { return 0.0; }
        chance *= held / total;
        let link = bitcast<u32>(glow[node * 16u + 8u + (path & 7u)].z);
        if (link & LEAF) != 0u { return chance; }
        node = link;
        path >>= 3u;
    }
    return 0.0;
}
// The side a surface gathers light from.
fn gather() -> vec3f {
    if FOG && MIST { return vec3f(0.0); }
    if DEEP && (mats[S.mat].flags & BACKLIT) != 0u { return vec3f(0.0); }
    return S.n;
}
struct Candidate {
    l: vec3f,
    distance: f32,
    energy: vec3f,
    density: f32,
}
fn falloff(q: f32) -> f32 {
    let a = 1.0 - q;
    return a * a / (1.0 + 4.0 * q);
}
fn candidate(p: vec3f, at: Choice, u: vec2f) -> Candidate {
    var r: Candidate;
    let i = P.first_light + at.light * 4u;
    let a = glow[i];
    let b = glow[i + 1u];
    let shine = glow[i + 3u];
    if bitcast<u32>(b.w) == LEAF {
        let to = a.xyz - p;
        let len = length(to);
        if len >= b.x || len < 1e-6 { return r; }
        let axis = to / len;
        let slope = b.y / len;
        let t = ortho(axis);
        let q = on_disk(u) * slope;
        r.l = normalize(axis + t * q.x + cross(axis, t) * q.y);
        let c = dot(r.l, axis);
        r.distance = len / c;
        let x = len / b.x;
        r.energy = shine.xyz * (falloff(x * x) / at.chance);
        r.density = select(0.0, at.chance * disk_density(slope, c), slope > 0.0);
        return r;
    }
    let e = glow[i + 2u];
    let k = sqrt(u.x);
    let v = k * (1.0 - u.y);
    let w = k * u.y;
    let to = a.xyz + b.xyz * v + e.xyz * w - p;
    let d2 = dot(to, to);
    if d2 < 1e-12 || shine.w <= 0.0 { return r; }
    r.distance = sqrt(d2);
    r.l = to / r.distance;
    let nl = abs(dot(cross(b.xyz, e.xyz), r.l)) / (2.0 * shine.w);
    if nl < 1e-6 { return r; }
    var light = shine.xyz;
    if bitcast<u32>(e.w) != 0u {
        let t = bitcast<u32>(b.w) * 3u;
        var at: Lookup;
        at.uv = verts[t].uv * (1.0 - v - w) + verts[t + 1u].uv * v + verts[t + 2u].uv * w;
        at.planar = false;
        at.spread = 0.0;
        light *= look(mats[objects[verts[t].object]].more.x, at, true);
    }
    r.density = at.chance * d2 / (shine.w * nl);
    r.energy = light / r.density;
    return r;
}
// One light from the tree, already weighed against scattered rays that could
// have found it.
fn local_light() -> Beam {
    let u = draw2();
    let e = draw2();
    // Aim from where the shadow ray starts, or it can end inside the lamp.
    let from_p = lift(S.lifted, S.g);
    var beam: Beam;
    let at = choose(from_p, gather(), u.x);
    if at.light == NONE { return beam; }
    let c = candidate(from_p, at, e);
    if largest(c.energy) <= 0.0 { return beam; }
    beam.l = c.l;
    beam.distance = c.distance * (1.0 - 1e-4);
    if lit(c.l) {
        let r = respond(c.l);
        beam.gain = c.energy * r.value;
        if c.density > 0.0 && (TIGHT || at.light >= P.lamps) {
            beam.gain *= power(c.density, r.pdf);
        }
    } else if DEEP && (mats[S.mat].flags & BACKLIT) != 0u {
        beam.gain = c.energy;
    }
    return beam;
}

// ---------------------------------------------------------------- paths

struct Escape {
    p: vec3f,
    d: vec3f,
    weight: vec3f,
    ok: bool,
}
// Bounded random walk with one color channel per path.
fn wander() -> Escape {
    var r: Escape;
    let m = S.mat;
    let u = draw2();
    let channel = min(u32(u.x * 3.0), 2u);
    var radius = mats[m].sss_radius;
    if mats[m].scatter.x > 0.0 { radius = mats[m].scatter[channel]; }
    radius = max(radius, 1e-6) / max(S.thickness_scale, 0.001);
    r.p = lift(S.p, -S.g);
    r.d = hemisphere(-S.s, draw2());
    let tint = mats[m].sss_tint[channel];
    var w = 3.0 * S.base[channel] * tint * (1.0 - K.fresnel[channel]) * mats[m].sss_weight
        * (1.0 - S.metal) * (1.0 - S.through) / K.volume;
    for (var i = 0u; i < 16u; i++) {
        let e = draw2();
        let free = -radius * log(e.x);
        let h = closest(r.p, r.d, free, 3u);
        if h.tri != NONE {
            if verts[h.tri * 3u].object != S.object { return r; }
            var out = surface(h, r.d, radius);
            r.p = lift(out.p, -out.g);
            r.weight = vec3f(0.0);
            r.weight[channel] = w;
            r.ok = true;
            return r;
        }
        r.p += r.d * free;
        let z = 1.0 - 2.0 * e.y;
        let phi = TAU * draw1();
        let q = sqrt(max(1.0 - z * z, 0.0));
        r.d = vec3f(q * cos(phi), q * sin(phi), z);
        w *= tint;
    }
    return r;
}

fn limit(c: vec3f, bounce: u32) -> vec3f {
    if P.clamp <= 0.0 || bounce == 0u { return c; }
    let peak = c.x + c.y + c.z;
    let top = P.clamp * 3.0;
    return select(c, c * (top / peak), peak > top);
}
// Density of light samples toward a glowing triangle, seen from the point that
// scattered the ray.
fn emitter_density(tri: u32, t: f32, d: vec3f, from_p: vec3f, from_n: vec3f) -> f32 {
    let light = verts[tri * 3u].light;
    if light == NONE { return 0.0; }
    let i = P.first_light + light * 4u;
    let g = cross(glow[i + 1u].xyz, glow[i + 2u].xyz);
    return odds(light, from_p, from_n) * t * t * 2.0 / max(abs(dot(g, d)), 1e-12);
}
fn filtered(u: f32) -> f32 {
    // Inverse Blackman-Harris distribution from the front of the texel buffer.
    let x = u * 255.0;
    let i = min(u32(x), 254u);
    return mix(bitcast<f32>(texels[i]), bitcast<f32>(texels[i + 1u]), x - f32(i));
}

// ---------------------------------------------------------------- budgets

// Tiles learn where shadow rays pay off. At the first surface, sun, sky and
// lamp rays each run on the opening samples of a pass and stand in for the
// rest. A run of a Sobol sequence covers the pixel evenly by itself, so a
// smoothly lit wall spends little while a penumbra keeps everything. Later
// surfaces toss coins. A tile's record is five vectors:
//   0    shares of sun, sky and lamp rays, then the outlier cap
//   1    odds of the same rays after a bounce
//   2-4  running sums behind those choices
const RECORD = 5u;
const SUMS = 13u;
// Passes that gather evidence. Later ones use it at full speed.
override LEARN: bool = true;
var<workgroup> ballot: array<array<f32, SUMS>, 64>;
var<private> odds_later: vec3f;
// Outliers beyond this brightness count no further. They would hide the rest.
var<private> cap: f32;

// Light of the current path from sun, sky and lamps at its first surface, and
// from everywhere else. Then moments over all paths.
var<private> part: vec4f;
var<private> moment1: vec4f;
var<private> moment2: vec4f;
// Squares of later light by kind, and how many surfaces were lit.
var<private> later: vec4f;

// Costs next to a visible point.
const COST_SHADOW = 0.7;
const COST_HIT = 1.2;
const LEAST = 0.0625;
const CAP = 32.0;

fn tally(lane: u32, pixel: u32, inside: bool, runs: vec4f) {
    var mean = 0.0;
    if inside {
        mean = luma(film[pixel].xyz);
        // Light on a shadow catcher stays out of the film.
        if P.cutout.y > 0u { mean += even[pixel].y; }
        mean /= film[pixel].w;
    }
    let weight = select(0.0, 1.0 / (mean * mean + 1e-6), inside);
    let spread = max(moment2 - moment1 * moment1 / runs, vec4f(0.0)) * weight;
    let free = select(vec4f(0.0), runs - 1.0, inside);
    ballot[lane] = array<f32, SUMS>(
        spread.x, spread.y, spread.z, spread.w,
        free.x, free.y, free.z, free.w,
        later.x * weight, later.y * weight, later.z * weight, later.w,
        mean,
    );
}
fn settle(record: u32) {
    var a = vec4f(0.0);
    var b = vec4f(0.0);
    var c = vec4f(0.0);
    var bright = 0.0;
    for (var lane = 0u; lane < 64u; lane++) {
        let v = &ballot[lane];
        a += vec4f((*v)[0], (*v)[1], (*v)[2], (*v)[3]);
        b += vec4f((*v)[4], (*v)[5], (*v)[6], (*v)[7]);
        c += vec4f((*v)[8], (*v)[9], (*v)[10], (*v)[11]);
        bright += (*v)[12];
    }
    // Choices settle as evidence grows.
    if P.first > 0u {
        a += stats[record + 2u];
        b += stats[record + 3u];
        c += stats[record + 4u];
    }
    stats[record + 2u] = a;
    stats[record + 3u] = b;
    stats[record + 4u] = c;
    let hits = max(c.w, 1.0);
    let worth = a / max(b, vec4f(1.0));
    // Spread the work so that no ray could lower the noise more elsewhere.
    // Kinds that already run on every sample join the fixed cost.
    var cost = 1.0 + COST_HIT * hits / max(b.w, 1.0);
    var noise = worth.w;
    var level = 0.0;
    var full = vec3<bool>(false);
    for (var round = 0u; round < 4u; round++) {
        level = cost / (max(noise, 1e-12) * COST_SHADOW);
        let more = !full & (worth.xyz * level >= vec3f(1.0));
        if !any(more) { break; }
        cost += dot(select(vec3f(0.0), vec3f(COST_SHADOW), more), vec3f(1.0));
        noise += dot(select(vec3f(0.0), worth.xyz, more), vec3f(1.0));
        full = full | more;
    }
    let now = clamp(sqrt(worth.xyz * level), vec3f(LEAST), vec3f(1.0));
    let then = clamp(sqrt(c.xyz / hits * level), vec3f(LEAST), vec3f(1.0));
    stats[record] = vec4f(now, CAP * bright / 64.0 + 1e-6);
    stats[record + 1u] = vec4f(then, 0.0);
}

@compute @workgroup_size(8, 8)
fn main(@builtin(workgroup_id) group: vec3u, @builtin(local_invocation_id) local: vec3u) {
    let slot = group.y * 16384u + group.x;
    if slot >= tiles[0] { return; }
    let tile = tiles[slot + 1u];
    let corner = vec2u(tile & 0xffffu, tile >> 16u);
    let record = (corner.y * ((P.size.x + 7u) / 8u) + corner.x) * RECORD;
    let at = corner * 8u + local.xy;
    let inside = all(at < P.size);
    let i = at.y * P.size.x + at.x;
    var share = vec3f(1.0);
    odds_later = vec3f(1.0);
    cap = 1e15;
    if P.first > 0u {
        share = stats[record].xyz;
        cap = stats[record].w;
        odds_later = stats[record + 1u].xyz;
    }
    // Changes with every step, alike for all lanes of a tile.
    var turn = mix32(tile ^ (P.first * 0x9e3779b9u) ^ (P.offset.y << 16u | P.offset.x));
    // How long each kind runs, and what one of its rays then stands for.
    let runs = min(vec3u(ceil(share * f32(P.count) * 0.5)) * 2u, vec3u(P.count));
    let stop = P.first + runs;
    let scale = f32(P.count) / vec3f(runs);
    let place = at + P.offset;
    let base = morton(place) << P.log_samples;
    var sum = vec3f(0.0);
    var half_sum = vec3f(0.0);
    var albedo = vec3f(0.0);
    var normal = vec3f(0.0);
    // Object and distance at the center of the pixel.
    var first = vec2f(bitcast<f32>(NONE), 0.0);
    // Samples that met nothing, and light on the shadow catcher without and
    // with the subject in the way.
    var open = 0.0;
    var ground = vec2f(0.0);
    // One loop over every bounce of every sample. A lane that finishes a path
    // starts the next one instead of waiting for its neighbors.
    let end = P.first + select(0u, P.count, inside);
    var k = P.first;
    var dead = true;
    var started = false;
    var light: vec3f;
    var o: vec3f;
    var d: vec3f;
    var weight: vec3f;
    var hint: vec3f;
    var facing: vec3f;
    var described: bool;
    // Density of the last scattering event, and where it happened.
    var last: f32;
    var spot: vec3f;
    var spot_n: vec3f;
    // Distance since the last scattering event, across glass.
    var gone: f32;
    // Ray cone: footprint so far and how fast it grows with distance.
    var width: f32;
    var growth: f32;
    var tight: bool;
    var bounce: u32;
    // Steps of this lane, and how many came before the current sample. Setting
    // a step counter back to zero goes wrong on Intel Macs, where neighbors
    // that carry on lose their count and repeat their random numbers.
    var ticks = 0u;
    var before = 0u;
    var m: Media;
    loop {
        if dead || bounce >= P.bounces || ticks - before >= P.bounces + 16u {
            if started {
                // A single bad path must not poison the pixel.
                if all(light >= vec3f(0.0)) && largest(light) < 1e30 {
                    sum += light;
                    if (k & 1u) == 0u { half_sum += light; }
                    if LEARN {
                        let l = min(part, vec4f(cap));
                        moment1 += l;
                        moment2 += l * l;
                    }
                }
                normal += facing;
                k += 1u;
            }
            if k >= end { break; }
            started = true;
            dead = false;
            seq = base | (k & ((1u << P.log_samples) - 1u));
            dim = (k >> P.log_samples) << 16u;
            light = vec3f(0.0);
            part = vec4f(0.0);
            weight = vec3f(1.0);
            hint = vec3f(1.0);
            facing = vec3f(0.0);
            described = false;
            last = 0.0;
            gone = 0.0;
            tight = false;
            bounce = 0u;
            before = ticks;
            m.depth = 0u;
            let u = draw2();
            var jitter = u - 0.5;
            if P.filter_width > 0.0 { jitter = vec2f(filtered(u.x), filtered(u.y)) * P.filter_width; }
            // The first sample goes through the center and describes the pixel
            // for outlines and effects.
            if k == 0u { jitter = vec2f(0.0); }
            let q = vec2f(at) - vec2f(P.origin_x, P.origin_y) + jitter;
            var right = P.right;
            var up = P.up;
            var eye = vec4f(P.eye, P.scale);
            var center = vec4f(P.center, P.inv_distance);
            if P.shutter.x > 0.0 {
                var t = draw1();
                if k == 0u { t = P.shutter.y; }
                right += P.sweep[0].xyz * t;
                up += P.sweep[1].xyz * t;
                eye += P.sweep[2] * t;
                center += P.sweep[3] * t;
            }
            let plane = right * q.x - up * q.y;
            // Many samples share a pixel, so each covers a fraction of it.
            width = 0.0;
            growth = 0.25 * center.w / eye.w;
            if P.inv_distance == 0.0 {
                width = 0.25 / eye.w;
                o = center.xyz + plane / eye.w + eye.xyz * (P.extent + 1.0);
                d = -normalize(eye.xyz);
            } else {
                d = normalize(plane * (center.w / eye.w) - eye.xyz);
                o = center.xyz + eye.xyz / center.w;
                if P.aperture > 0.0 {
                    let l = on_disk(draw2()) * P.aperture;
                    let target_p = o + d * (P.focus / max(-dot(d, eye.xyz), 1e-4));
                    o += right * l.x + up * l.y;
                    d = normalize(target_p - o);
                }
            }
        }
        ticks += 1u;
        let step = ticks - before;
        turn += 0x6d2b79f5u;
        let h = closest(o, d, FAR, 3u);
        var seen = vec3f(0.0);
        if last > 0.0 && tight && P.lamps > 0u {
            // Small lights are invisible discs. A tight lobe can still see them.
            for (var i = 0u; i < P.lamps; i++) {
                let row = P.first_light + i * 4u;
                let size = glow[row + 1u].xy;
                let to = glow[row].xyz - o;
                let len = length(to);
                if size.y <= 0.0 || len >= size.x || len < 1e-6 { continue; }
                let axis = to / len;
                let c = dot(axis, d);
                if c <= 0.0 { continue; }
                let t = len / c;
                let e = d * t - to;
                if t >= h.t || dot(e, e) > size.y * size.y { continue; }
                let x = len / size.x;
                let pdf = disk_density(size.y / len, c);
                seen += glow[row + 3u].xyz
                    * (falloff(x * x) * pdf * power(last, pdf * odds(i, spot, spot_n)) * veil(o, d, t));
            }
        }
        MIST = false;
        // Fixed random dimensions for each decision keep samples stratified
        // even when a neighbor skipped one.
        let here = (k >> P.log_samples) << 16u | (8u + step * 16u);
        var ahead = h.t;
        if FOG && m.depth == 0u {
            let got = limit(weight * seen, bounce);
            light += got;
            if LEARN { part.w += luma(got); }
            seen = vec3f(0.0);
            if k == 0u && step == 1u && h.tri != NONE {
                first = vec2f(bitcast<f32>(verts[h.tri * 3u].object), h.t);
            }
            let next = dim;
            dim = here + 13u;
            let f = drift(o, d, h.t, bounce == 0u);
            dim = next;
            weight *= f.weight;
            if f.hit {
                MIST = true;
                ahead = f.t;
            }
        }
        if h.tri == NONE && !(FOG && MIST) {
            if P.cutout.x > 0u && bounce == 0u {
                open += 1.0;
                dead = true;
                continue;
            }
            weight *= medium_fade(&m, FAR);
            var back = background(d);
            if !described {
                albedo += hint * min(back, vec3f(1.0));
                described = true;
            }
            if last > 0.0 {
                if P.env_size.x > 0u { back *= power(last, env_pixel(d).w); }
                let c = dot(d, P.sun_dir);
                if c > 0.0 && c * c * (1.0 + P.sun_slope * P.sun_slope) >= 1.0 {
                    let pdf = disk_density(P.sun_slope, c);
                    back += P.sun * (pdf * power(last, pdf));
                }
            }
            let got = limit(weight * (back + seen), bounce);
            light += got;
            if LEARN { part.w += luma(got); }
            dead = true;
            continue;
        }
        if seen.x + seen.y + seen.z > 0.0 {
            let got = limit(weight * seen, bounce);
            light += got;
            if LEARN { part.w += luma(got); }
        }
        V = -d;
        width += growth * ahead;
        var ratio = 1.0;
        var fine = 1.0;
        var catcher = false;
        if FOG && MIST {
            S.p = o + d * ahead;
            S.lifted = S.p;
            S.g = V;
            S.s = V;
            S.n = V;
            weight *= P.mist.xyz;
            TIGHT = false;
            if !described {
                albedo += hint * P.mist.xyz;
                described = true;
            }
        } else {
            S = surface(h, d, width);
            ratio = medium_ratio(&m, S);
            S.ior = ratio;
            weight *= medium_fade(&m, h.t);
            if CLEAR && S.opacity < 1.0 && draw1() >= S.opacity {
                o = lift(S.p, -S.g);
                continue;
            }
            K = lobes();
            catcher = bounce == 0u && P.cutout.y > 0u && S.object == P.cutout.y - 1u;
            if k == 0u && step == 1u && !catcher { first = vec2f(bitcast<f32>(S.object), h.t); }
            fine = min(S.alpha.x, S.alpha.y);
            if !described && !catcher {
                let mirror = fine < 0.01 && (S.metal > 0.5 || S.through > 0.5);
                if !mirror || bounce >= 3u {
                    albedo += hint * mix(S.base, vec3f(1.0), max(S.through, 0.0));
                    facing = S.n;
                    described = true;
                } else {
                    hint *= mix(S.base, vec3f(1.0), S.through);
                    facing = S.n;
                }
            }
            if largest(S.emission) > 0.0 {
                var share = 1.0;
                let bright = mats[S.mat].brightness;
                if last > 0.0 && P.lights > 0u && bright > 0.0 {
                    share = power(last, emitter_density(h.tri, gone + h.t, d, spot, spot_n));
                }
                let got = limit(weight * S.emission * share, bounce);
                light += got;
                if LEARN { part.w += luma(got); }
            }
            TIGHT = fine < 0.12 || (S.coat > 0.0 && S.coat_rough < 0.35);
        }
        tight = TIGHT;
        if LEARN && bounce > 0u { later.w += 1.0; }
        for (var kind = 0u; kind < 3u; kind++) {
            var gain = 1.0;
            if bounce == 0u {
                if k >= stop[kind] { continue; }
                gain = scale[kind];
            } else {
                // Neighbors toss the same coin, so whole groups skip together.
                let chance = odds_later[kind];
                if chance < 1.0 && unit(mix32(turn ^ (kind * 0x51633e2du))) >= chance { continue; }
                gain = 1.0 / chance;
            }
            dim = here + kind * 3u;
            var beam: Beam;
            if kind == 0u {
                if P.sun.x + P.sun.y + P.sun.z <= 0.0 { continue; }
                beam = sunlight(draw2());
            } else if kind == 1u {
                if P.env_size.x == 0u { continue; }
                beam = skylight(draw2(), draw2());
            } else {
                if P.lights == 0u { continue; }
                beam = local_light();
            }
            if largest(beam.gain) <= 1e-9 { continue; }
            var from_p: vec3f;
            if DEEP && !lit(beam.l) {
                from_p = backlight(&beam);
                if largest(beam.gain) <= 1e-9 { continue; }
            } else {
                from_p = start_ray(beam.l);
            }
            let fade = veil(from_p, beam.l, beam.distance);
            let got = limit(weight * beam.gain * fade * shadow(from_p, beam.l, beam.distance, width), bounce);
            if catcher {
                ground += vec2f(luma(weight * beam.gain * fade), luma(got)) * gain;
            } else {
                light += got * gain;
            }
            if LEARN {
                let l = luma(got);
                if bounce == 0u {
                    part[kind] += l;
                } else {
                    part.w += l;
                    let e = min(l, cap);
                    later[kind] += e * e;
                }
            }
        }
        if catcher {
            open += 1.0;
            dead = true;
            continue;
        }
        dim = here + 9u;
        let branch = draw1();
        if CLEAR && !(FOG && MIST) && branch < K.transmit && last > 0.0 && last < 50.0 {
            // Shadow rays already carry light through glass to rough surfaces.
            // Follow the same straight line so both estimates share one answer,
            // without the speckle of refracted caustics.
            weight *= (1.0 - K.fresnel) * S.through / K.transmit;
            if S.entering || S.thickness == 0.0 { weight *= S.base; }
            medium_cross(&m, S);
            o = lift(S.p, -S.g);
            gone += h.t;
            tight = false;
            continue;
        }
        bounce += 1u;
        last = 0.0;
        gone = 0.0;
        if FOG && MIST {
            d = onward(d, draw2());
            last = phase(-dot(V, d));
            growth += 0.1 * inverseSqrt(last);
            o = S.p;
            spot = o;
            spot_n = vec3f(0.0);
        } else if CLEAR && branch < K.transmit {
            weight *= (1.0 - K.fresnel) * S.through / K.transmit;
            var turned = d;
            var pass_through = true;
            if S.thickness > 0.0 && mats[S.mat].transmission > 0.0 {
                let eta = select(ratio, 1.0 / ratio, S.entering);
                // Rough glass refracts about a sampled facet.
                var facet = S.n;
                if fine > 0.0025 {
                    facet = half_vector(V, S.t, S.b, S.n, S.alpha, draw2());
                }
                let c = clamp(dot(V, facet), 0.0, 1.0);
                let q = 1.0 - eta * eta * (1.0 - c * c);
                if q >= 0.0 {
                    turned = unit_or(eta * d + (eta * c - sqrt(q)) * facet, d);
                    if dot(turned, S.g) >= 0.0 { turned = d; }
                } else {
                    pass_through = false;
                    turned = reflect(d, facet);
                    if dot(turned, S.g) <= 0.0 { turned = reflect(d, S.g); }
                }
            }
            if pass_through {
                if S.entering || S.thickness == 0.0 { weight *= S.base; }
                medium_cross(&m, S);
                o = lift(S.p, -S.g);
            } else {
                o = lift(S.p, S.g);
            }
            d = turned;
        } else if DEEP && branch < K.transmit + K.volume {
            let e = wander();
            if !e.ok { dead = true; continue; }
            o = e.p;
            d = e.d;
            weight *= e.weight;
        } else {
            let pick = branch - K.transmit - K.volume;
            let u = draw2();
            if pick < K.pick.x {
                d = reflect(d, half_vector(V, S.t, S.b, S.n, S.alpha, u));
            } else if pick < K.pick.x + K.pick.y {
                d = hemisphere(S.n, u);
            } else {
                let t = ortho(S.coat_n);
                d = reflect(d, half_vector(V, t, cross(S.coat_n, t), S.coat_n, vec2f(coat_alpha()), u));
            }
            if dot(d, S.s) <= 0.0 { dead = true; continue; }
            let r = respond(d);
            if r.pdf <= 0.0 { dead = true; continue; }
            last = r.pdf;
            weight *= r.value / r.pdf;
            growth += 0.1 * inverseSqrt(r.pdf);
            o = start_ray(d);
            spot = o;
            spot_n = gather();
        }
        let peak = largest(weight);
        if !(peak > 1e-6) || peak > 1e30 { dead = true; continue; }
        if bounce >= 3u {
            let keep = clamp(peak, 0.05, 1.0);
            if keep < 1.0 {
                if draw1() >= keep { dead = true; continue; }
                weight /= keep;
            }
        }
    }
    if inside {
        if P.first == 0u {
            film[i] = vec4f(sum, f32(P.count));
            even[i] = vec4f(half_sum, first.y);
            if P.cutout.y > 0u { even[i] = vec4f(ground, 0.0, first.y); }
            guide[i * 2u] = vec4f(albedo, first.x);
            guide[i * 2u + 1u] = vec4f(normal, open);
        } else {
            film[i] += vec4f(sum, f32(P.count));
            if P.cutout.y > 0u { half_sum = vec3f(ground, 0.0); }
            even[i] = vec4f(even[i].xyz + half_sum, even[i].w);
            guide[i * 2u] = vec4f(guide[i * 2u].xyz + albedo, guide[i * 2u].w);
            guide[i * 2u + 1u] += vec4f(normal, open);
        }
    }
    if LEARN {
        tally(local.y * 8u + local.x, i, inside, vec4f(vec3f(runs), f32(P.count)));
        workgroupBarrier();
        if all(local.xy == vec2u(0u)) { settle(record); }
    }
}

// Work on accumulated samples: choose noisy tiles, measure exposure and move
// images in and out of the denoising network.

struct Job {
    size: vec2u,
    // Top left corner of a denoising tile and its padded extent.
    corner: vec2u,
    extent: vec2u,
    // Region of the tile to keep.
    keep_from: vec2u,
    keep_size: vec2u,
    threshold: f32,
    // Pixels between rows of the network's planes.
    pitch: u32,
    // Exposure and tone curve of the display image.
    gain: f32,
    look: u32,
    // 1 leaves open sky clear, 2 also keeps the shadow on the ground.
    cutout: u32,
    spare: u32,
}
// Planes of 16 channels inside a one pixel border, or tight groups of four.
override MATRIX: bool = false;
@group(0) @binding(0) var<uniform> J: Job;
@group(0) @binding(1) var<storage, read> film: array<vec4f>;
@group(0) @binding(2) var<storage, read> even: array<vec4f>;
@group(0) @binding(3) var<storage, read> guide: array<vec4f>;
@group(0) @binding(4) var<storage, read> before: array<u32>;
@group(0) @binding(5) var<storage, read_write> after: array<u32>;
@group(0) @binding(6) var<storage, read_write> work: array<atomic<u32>, 4>;
@group(0) @binding(7) var<storage, read_write> bins: array<f32>;
@group(0) @binding(8) var<storage, read_write> tensor: array<vec2u>;
@group(0) @binding(9) var<storage, read_write> clean: array<vec4f>;
@group(0) @binding(10) var<storage, read_write> display: array<u32>;
@group(0) @binding(11) var<storage, read> dim: array<vec4f>;

fn luma(c: vec3f) -> f32 {
    return dot(c, vec3f(0.212671, 0.715160, 0.072169));
}

// Compare all samples with the even half. Display error follows the square
// root of intensity. A border keeps a tile awake beside noisy neighbors.
@compute @workgroup_size(1)
fn sift(@builtin(workgroup_id) group: vec3u) {
    let slot = group.y * 16384u + group.x;
    if slot >= before[0] { return; }
    let tile = before[slot + 1u];
    let corner = vec2i(vec2u(tile & 0xffffu, tile >> 16u) * 8u);
    var total = 0.0;
    var count = 0.0;
    var samples = 0.0;
    for (var y = -1; y < 9; y++) {
        for (var x = -1; x < 9; x++) {
            let p = corner + vec2i(x, y);
            if any(p < vec2i(0)) || any(p >= vec2i(J.size)) { continue; }
            let i = u32(p.y) * J.size.x + u32(p.x);
            let n = film[i].w;
            let a = film[i].xyz / n;
            let b = even[i].xyz * 2.0 / n;
            let d = abs(a - b);
            let e = (d.x + d.y + d.z) / sqrt(a.x + a.y + a.z + 0.03);
            total += e * e;
            count += 1.0;
            samples = n;
        }
    }
    if sqrt(total / count) > J.threshold {
        let k = atomicAdd(&work[3], 1u);
        after[k + 1u] = tile;
    }
}
@compute @workgroup_size(1)
fn schedule() {
    let n = atomicLoad(&work[3]);
    after[0] = n;
    atomicStore(&work[0], min(n, 16384u));
    atomicStore(&work[1], (n + 16383u) / 16384u);
    atomicStore(&work[2], 1u);
    atomicStore(&work[3], 0u);
}

// Log-average exposure over 16 pixel bins.
@compute @workgroup_size(8, 8)
fn meter(@builtin(global_invocation_id) id: vec3u) {
    let grid = (J.size + 15u) / 16u;
    if any(id.xy >= grid) { return; }
    let lo = id.xy * J.size / grid;
    let hi = (id.xy + 1u) * J.size / grid;
    var sum = 0.0;
    for (var y = lo.y; y < hi.y; y++) {
        for (var x = lo.x; x < hi.x; x++) {
            let c = film[y * J.size.x + x];
            sum += luma(c.xyz / c.w);
        }
    }
    let area = (hi - lo).x * (hi - lo).y;
    bins[1u + id.y * grid.x + id.x] = sum / f32(area);
}
@compute @workgroup_size(1)
fn expose() {
    let grid = (J.size + 15u) / 16u;
    var sum = 0.0;
    var count = 0.0;
    for (var i = 0u; i < grid.x * grid.y; i++) {
        let l = bins[i + 1u];
        if l > 1e-8 {
            sum += log2(l);
            count += 1.0;
        }
    }
    bins[0] = select(1.0, 0.18 / exp2(sum / max(count, 1.0)), count > 0.0);
}

// Perceptual transfer curve expected by the network.
const PU_A = 1.41283765e+03;
const PU_B = 1.64593172e+00;
const PU_C = 4.31384981e-01;
const PU_D = -2.94139609e-03;
const PU_E = 1.92653254e-01;
const PU_F = 6.26026094e-03;
const PU_G = 9.98620152e-01;
fn encode(y: f32) -> f32 {
    if y <= 1.57945760e-06 { return PU_A * y; }
    if y <= 3.22087631e-02 { return PU_B * pow(y, PU_C) + PU_D; }
    return PU_E * log(y + PU_F) + PU_G;
}
fn decode(x: f32) -> f32 {
    if x <= 2.23151711e-03 { return x / PU_A; }
    if x <= 3.70974749e-01 { return pow((x - PU_D) / PU_B, 1.0 / PU_C); }
    return exp((x - PU_G) / PU_E) - PU_F;
}
fn norm() -> f32 {
    return 1.0 / (PU_E * log(65504.0 + PU_F) + PU_G);
}
fn pack4(v: vec4f) -> vec2u {
    return vec2u(pack2x16float(v.xy), pack2x16float(v.zw));
}
@compute @workgroup_size(8, 8)
fn enter(@builtin(global_invocation_id) id: vec3u) {
    if any(id.xy >= J.extent) { return; }
    let at = select((id.y * J.pitch + id.x) * 3u, ((id.y + 1u) * J.pitch + id.x + 1u) * 4u, MATRIX);
    let p = id.xy + J.corner;
    if any(p >= J.size) {
        tensor[at] = vec2u(0u);
        tensor[at + 1u] = vec2u(0u);
        tensor[at + 2u] = vec2u(0u);
        return;
    }
    let i = p.y * J.size.x + p.x;
    let n = film[i].w;
    let c = min(film[i].xyz / n * bins[0], vec3f(65504.0));
    let k = norm();
    let h = vec3f(encode(c.x), encode(c.y), encode(c.z)) * k;
    let a = clamp(guide[i * 2u].xyz / n, vec3f(0.0), vec3f(1.0));
    let s = clamp(guide[i * 2u + 1u].xyz / n, vec3f(-1.0), vec3f(1.0)) * 0.5 + 0.5;
    tensor[at] = pack4(vec4f(h, a.x));
    tensor[at + 1u] = pack4(vec4f(a.yz, s.xy));
    tensor[at + 2u] = pack4(vec4f(s.z, 0.0, 0.0, 0.0));
}
@compute @workgroup_size(8, 8)
fn leave(@builtin(global_invocation_id) id: vec3u) {
    if any(id.xy >= J.keep_size) { return; }
    let q = id.xy + J.keep_from;
    let t = tensor[select(q.y * J.pitch + q.x, ((q.y + 1u) * J.pitch + q.x + 1u) * 4u, MATRIX)];
    let v = max(vec3f(unpack2x16float(t.x), unpack2x16float(t.y).x), vec3f(0.0)) / norm();
    let p = q + J.corner;
    let gain = 1.0 / max(bins[0], 1e-20);
    clean[p.y * J.size.x + p.x] = vec4f(decode(v.x), decode(v.y), decode(v.z), 0.0) * gain;
}
@compute @workgroup_size(8, 8)
fn average(@builtin(global_invocation_id) id: vec3u) {
    if any(id.xy >= J.size) { return; }
    let i = id.y * J.size.x + id.x;
    clean[i] = vec4f(film[i].xyz / film[i].w, film[i].w);
}

// Light left on the ground, as a picture of its own.
@compute @workgroup_size(8, 8)
fn silhouette(@builtin(global_invocation_id) id: vec3u) {
    if any(id.xy >= J.size) { return; }
    let i = id.y * J.size.x + id.x;
    var g = even[i].xy;
    if guide[i * 2u + 1u].w < 0.75 * film[i].w {
        // Pixels on the rim of the subject see little ground. Neighbors help.
        for (var y = -2; y <= 2; y++) {
            for (var x = -2; x <= 2; x++) {
                let p = vec2i(id.xy) + vec2i(x, y);
                if any(p < vec2i(0)) || any(p >= vec2i(J.size)) { continue; }
                g += even[u32(p.y) * J.size.x + u32(p.x)].xy;
            }
        }
    }
    clean[i] = vec4f(vec3f(select(1.0, g.y / g.x, g.x > 1e-9)), 1.0);
}

// The display curves of look.rs, which documents them.
fn agx(c: vec3f, grade: f32) -> vec3f {
    let inset = mat3x3f(
        0.8424791, 0.04232824, 0.042375654,
        0.0784336, 0.8784686, 0.0784336,
        0.079223745, 0.07916613, 0.879143,
    );
    let outset = mat3x3f(
        1.196879, -0.05289685, -0.052971635,
        -0.09802088, 1.1519031, -0.09804345,
        -0.09902974, -0.09896118, 1.1510737,
    );
    let v = log2(max(inset * c, vec3f(1e-10)));
    let x = clamp((v + 12.47393) / (4.026069 + 12.47393), vec3f(0.0), vec3f(1.0));
    let x2 = x * x;
    let x4 = x2 * x2;
    let curve = 15.5 * x4 * x2 - 40.14 * x4 * x + 31.96 * x4 - 6.868 * x2 * x + 0.4298 * x2
        + 0.1191 * x - 0.00232;
    let y = pow(max(curve, vec3f(0.0)), vec3f(grade));
    let gray = dot(y, vec3f(0.2126, 0.7152, 0.0722));
    let graded = outset * (gray + (y - gray) * grade);
    return min(pow(max(graded, vec3f(0.0)), vec3f(2.2)), vec3f(1.0));
}
fn neutral(color: vec3f) -> vec3f {
    let start = 0.76;
    let low = min(color.x, min(color.y, color.z));
    let c = color - select(0.04, low - 6.25 * low * low, low < 0.08);
    let peak = max(c.x, max(c.y, c.z));
    if peak < start { return c; }
    let d = 1.0 - start;
    let top = 1.0 - d * d / (peak + d - start);
    let g = 1.0 - 1.0 / (0.15 * (peak - top) + 1.0);
    return mix(c * (top / peak), vec3f(top), g);
}
@compute @workgroup_size(8, 8)
fn develop(@builtin(global_invocation_id) id: vec3u) {
    if any(id.xy >= J.size) { return; }
    let i = id.y * J.size.x + id.x;
    var cover = 0u;
    var gain = J.gain;
    if J.cutout > 0u {
        // Color belongs to the covered part of the pixel alone.
        let solid = clamp(1.0 - guide[i * 2u + 1u].w / film[i].w, 0.0, 1.0);
        gain /= max(solid, 1.0 / 256.0);
        cover = u32(solid * 255.0 + 0.5) << 24u;
    }
    if J.cutout == 2u {
        display[J.size.x * J.size.y + i] = u32(clamp(1.0 - dim[i].x, 0.0, 1.0) * 255.0 + 0.5);
    }
    var c = max(clean[i].xyz * gain, vec3f(0.0));
    switch J.look {
        case 0u: { c = agx(c, 1.22); }
        case 1u: { c = neutral(c); }
        case 2u: { c = c / (1.0 + c); }
        case 4u: { c = agx(c, 1.0); }
        default: {}
    }
    c = clamp(c, vec3f(0.0), vec3f(1.0));
    let s = select(1.055 * pow(c, vec3f(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3f(0.0031308));
    let b = vec3u(s * 255.0 + 0.5);
    display[i] = cover | b.x << 16u | b.y << 8u | b.z;
}

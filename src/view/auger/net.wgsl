// Convolution kernels for the U-Net denoiser. Channels are stored in blocks
// of four half floats. One invocation produces four output blocks.
struct Layer {
    size: vec2u,
    blocks: u32,
    kernel: u32,
    // First input, optionally upsampled by two, then a skip connection.
    a_width: u32,
    a_blocks: u32,
    a_shift: u32,
    b_blocks: u32,
    stride: u32,
    rectify: u32,
    pad: vec2u,
}
@group(0) @binding(0) var<uniform> L: Layer;
@group(0) @binding(1) var<storage, read> a: array<vec2u>;
@group(0) @binding(2) var<storage, read> b: array<vec2u>;
@group(0) @binding(3) var<storage, read> kernels: array<mat4x4f>;
@group(0) @binding(4) var<storage, read_write> dst: array<vec2u>;

fn open(v: vec2u) -> vec4f {
    return vec4f(unpack2x16float(v.x), unpack2x16float(v.y));
}
fn shut(v: vec4f) -> vec2u {
    return vec2u(pack2x16float(v.xy), pack2x16float(v.zw));
}
@compute @workgroup_size(8, 8)
fn conv(@builtin(global_invocation_id) id: vec3u) {
    if any(id.xy >= L.size) { return; }
    var w = L.kernel + id.z * L.stride;
    let bias = kernels[w];
    w += 1u;
    var r0 = bias[0];
    var r1 = bias[1];
    var r2 = bias[2];
    var r3 = bias[3];
    let blocks = L.a_blocks + L.b_blocks;
    for (var k = 0u; k < 9u; k++) {
        // Unsigned wraparound puts pixels left of the edge out of range too.
        let p = id.xy + vec2u(k % 3u, k / 3u) - 1u;
        if any(p >= L.size) {
            w += blocks * 4u;
            continue;
        }
        let q = p >> vec2u(L.a_shift);
        let at = (q.y * L.a_width + q.x) * L.a_blocks;
        for (var c = 0u; c < L.a_blocks; c++) {
            let v = open(a[at + c]);
            r0 += kernels[w] * v;
            r1 += kernels[w + 1u] * v;
            r2 += kernels[w + 2u] * v;
            r3 += kernels[w + 3u] * v;
            w += 4u;
        }
        let bt = (p.y * L.size.x + p.x) * L.b_blocks;
        for (var c = 0u; c < L.b_blocks; c++) {
            let v = open(b[bt + c]);
            r0 += kernels[w] * v;
            r1 += kernels[w + 1u] * v;
            r2 += kernels[w + 2u] * v;
            r3 += kernels[w + 3u] * v;
            w += 4u;
        }
    }
    if L.rectify != 0u {
        r0 = max(r0, vec4f(0.0));
        r1 = max(r1, vec4f(0.0));
        r2 = max(r2, vec4f(0.0));
        r3 = max(r3, vec4f(0.0));
    }
    let out = (id.y * L.size.x + id.x) * L.blocks + id.z * 4u;
    let left = L.blocks - id.z * 4u;
    dst[out] = shut(r0);
    if left > 1u { dst[out + 1u] = shut(r1); }
    if left > 2u { dst[out + 2u] = shut(r2); }
    if left > 3u { dst[out + 3u] = shut(r3); }
}
@compute @workgroup_size(8, 8)
fn pool(@builtin(global_invocation_id) id: vec3u) {
    if any(id.xy >= L.size) { return; }
    let p = id.xy * 2u;
    let i = (p.y * L.a_width + p.x) * L.blocks + id.z;
    let down = L.a_width * L.blocks;
    let v = max(max(open(a[i]), open(a[i + L.blocks])), max(open(a[i + down]), open(a[i + down + L.blocks])));
    dst[(id.y * L.size.x + id.x) * L.blocks + id.z] = shut(v);
}

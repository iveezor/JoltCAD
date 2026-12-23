enable f16;
enable wgpu_cooperative_matrix;
// The denoising network on matrix cores. Channels are stored in planes of 16,
// one row after another, with a border of zeros. A matrix holds 16 pixels of a
// row by 16 channels, so one multiply covers a whole tap.
struct Layer {
    // Output extent, and the zero-bordered layout of its planes.
    size: vec2u,
    pitch: u32,
    plane: u32,
    // First input at output size, or at half size for `rise`.
    a_pitch: u32,
    a_plane: u32,
    a_blocks: u32,
    b_blocks: u32,
    kernel: u32,
    stride: u32,
    rectify: u32,
    pad: u32,
}
@group(0) @binding(0) var<uniform> L: Layer;
@group(0) @binding(1) var<storage, read> a: array<f16>;
@group(0) @binding(2) var<storage, read> b: array<f16>;
@group(0) @binding(3) var<storage, read> kernels: array<f16>;
@group(0) @binding(4) var<storage, read_write> dst: array<f16>;
alias Pixels = coop_mat16x16<f16, A>;
alias Weights = coop_mat16x16<f16, B>;
alias Sums = coop_mat16x16<f16, C>;

// Rectify one invocation's share of a finished row and keep the border zero.
fn settle(at: u32, x: u32, y: u32, step: u32, lane: u32) {
    for (var k = lane; k < 256u; k += 32u) {
        let i = at + (k >> 4u) * 16u * step + (k & 15u);
        if x + (k >> 4u) * step >= L.size.x || y >= L.size.y {
            dst[i] = 0.0h;
        } else if L.rectify != 0u {
            dst[i] = max(dst[i], 0.0h);
        }
    }
}
@compute @workgroup_size(32)
fn conv(@builtin(workgroup_id) group: vec3u, @builtin(local_invocation_index) lane: u32) {
    let x = group.x * 16u;
    let y = group.y * 4u;
    let row = L.a_pitch * 16u;
    var w = L.kernel + group.z * L.stride;
    var r0 = coopLoadT<Sums>(&kernels[w], 16u);
    var r1 = r0;
    var r2 = r0;
    var r3 = r0;
    w += 256u;
    for (var k = 0u; k < 9u; k++) {
        var at = ((y + k / 3u) * L.a_pitch + x + k % 3u) * 16u;
        for (var c = 0u; c < L.a_blocks; c++) {
            let m = coopLoadT<Weights>(&kernels[w], 16u);
            r0 = coopMultiplyAdd(coopLoadT<Pixels>(&a[at], 16u), m, r0);
            r1 = coopMultiplyAdd(coopLoadT<Pixels>(&a[at + row], 16u), m, r1);
            r2 = coopMultiplyAdd(coopLoadT<Pixels>(&a[at + 2u * row], 16u), m, r2);
            r3 = coopMultiplyAdd(coopLoadT<Pixels>(&a[at + 3u * row], 16u), m, r3);
            w += 256u;
            at += L.a_plane;
        }
    }
    let line = L.pitch * 16u;
    let out = group.z * L.plane + ((y + 1u) * L.pitch + x + 1u) * 16u;
    coopStoreT(r0, &dst[out], 16u);
    coopStoreT(r1, &dst[out + line], 16u);
    coopStoreT(r2, &dst[out + 2u * line], 16u);
    coopStoreT(r3, &dst[out + 3u * line], 16u);
    storageBarrier();
    for (var j = 0u; j < 4u; j++) { settle(out + j * line, x, y + j, 1u, lane); }
}
// Double the first input, join the second and convolve. Doubled pixels repeat,
// so nine taps fold into four sums of weights for each of the four corners.
@compute @workgroup_size(32)
fn rise(@builtin(workgroup_id) group: vec3u, @builtin(local_invocation_index) lane: u32) {
    let x = group.x * 16u;
    let y = group.y;
    var w = L.kernel + group.z * L.stride;
    var r0 = coopLoadT<Sums>(&kernels[w], 16u);
    var r1 = r0;
    var r2 = r0;
    var r3 = r0;
    w += 256u;
    let row = L.a_pitch * 16u;
    var at = (y * L.a_pitch + x) * 16u;
    for (var c = 0u; c < L.a_blocks; c++) {
        let p0 = coopLoadT<Pixels>(&a[at], 16u);
        let p1 = coopLoadT<Pixels>(&a[at + 16u], 16u);
        let p2 = coopLoadT<Pixels>(&a[at + 32u], 16u);
        let p3 = coopLoadT<Pixels>(&a[at + row], 16u);
        let p4 = coopLoadT<Pixels>(&a[at + row + 16u], 16u);
        let p5 = coopLoadT<Pixels>(&a[at + row + 32u], 16u);
        let p6 = coopLoadT<Pixels>(&a[at + 2u * row], 16u);
        let p7 = coopLoadT<Pixels>(&a[at + 2u * row + 16u], 16u);
        let p8 = coopLoadT<Pixels>(&a[at + 2u * row + 32u], 16u);
        r0 = coopMultiplyAdd(p0, coopLoadT<Weights>(&kernels[w], 16u), r0);
        r0 = coopMultiplyAdd(p1, coopLoadT<Weights>(&kernels[w + 256u], 16u), r0);
        r0 = coopMultiplyAdd(p3, coopLoadT<Weights>(&kernels[w + 512u], 16u), r0);
        r0 = coopMultiplyAdd(p4, coopLoadT<Weights>(&kernels[w + 768u], 16u), r0);
        r1 = coopMultiplyAdd(p1, coopLoadT<Weights>(&kernels[w + 1024u], 16u), r1);
        r1 = coopMultiplyAdd(p2, coopLoadT<Weights>(&kernels[w + 1280u], 16u), r1);
        r1 = coopMultiplyAdd(p4, coopLoadT<Weights>(&kernels[w + 1536u], 16u), r1);
        r1 = coopMultiplyAdd(p5, coopLoadT<Weights>(&kernels[w + 1792u], 16u), r1);
        r2 = coopMultiplyAdd(p3, coopLoadT<Weights>(&kernels[w + 2048u], 16u), r2);
        r2 = coopMultiplyAdd(p4, coopLoadT<Weights>(&kernels[w + 2304u], 16u), r2);
        r2 = coopMultiplyAdd(p6, coopLoadT<Weights>(&kernels[w + 2560u], 16u), r2);
        r2 = coopMultiplyAdd(p7, coopLoadT<Weights>(&kernels[w + 2816u], 16u), r2);
        r3 = coopMultiplyAdd(p4, coopLoadT<Weights>(&kernels[w + 3072u], 16u), r3);
        r3 = coopMultiplyAdd(p5, coopLoadT<Weights>(&kernels[w + 3328u], 16u), r3);
        r3 = coopMultiplyAdd(p7, coopLoadT<Weights>(&kernels[w + 3584u], 16u), r3);
        r3 = coopMultiplyAdd(p8, coopLoadT<Weights>(&kernels[w + 3840u], 16u), r3);
        w += 4096u;
        at += L.a_plane;
    }
    let line = L.pitch * 16u;
    for (var k = 0u; k < 9u; k++) {
        var from_b = ((y * 2u + k / 3u) * L.pitch + x * 2u + k % 3u) * 16u;
        for (var c = 0u; c < L.b_blocks; c++) {
            let m = coopLoadT<Weights>(&kernels[w], 16u);
            r0 = coopMultiplyAdd(coopLoadT<Pixels>(&b[from_b], 32u), m, r0);
            r1 = coopMultiplyAdd(coopLoadT<Pixels>(&b[from_b + 16u], 32u), m, r1);
            r2 = coopMultiplyAdd(coopLoadT<Pixels>(&b[from_b + line], 32u), m, r2);
            r3 = coopMultiplyAdd(coopLoadT<Pixels>(&b[from_b + line + 16u], 32u), m, r3);
            w += 256u;
            from_b += L.plane;
        }
    }
    let out = group.z * L.plane + ((y * 2u + 1u) * L.pitch + x * 2u + 1u) * 16u;
    coopStoreT(r0, &dst[out], 32u);
    coopStoreT(r1, &dst[out + 16u], 32u);
    coopStoreT(r2, &dst[out + line], 32u);
    coopStoreT(r3, &dst[out + line + 16u], 32u);
    storageBarrier();
    for (var j = 0u; j < 4u; j++) {
        settle(out + (j >> 1u) * line + (j & 1u) * 16u, x * 2u + (j & 1u), y * 2u + (j >> 1u), 2u, lane);
    }
}
@compute @workgroup_size(8, 8)
fn pool(@builtin(global_invocation_id) id: vec3u) {
    if any(id.xy >= L.size) { return; }
    let i = id.z * L.a_plane + ((id.y * 2u + 1u) * L.a_pitch + id.x * 2u + 1u) * 16u;
    let j = i + L.a_pitch * 16u;
    let out = id.z * L.plane + ((id.y + 1u) * L.pitch + id.x + 1u) * 16u;
    for (var c = 0u; c < 16u; c++) {
        dst[out + c] = max(max(a[i + c], a[i + 16u + c]), max(a[j + c], a[j + 16u + c]));
    }
}

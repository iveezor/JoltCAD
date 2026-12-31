//! Solid noise: it lives in space, so it meets itself at every UV seam.
use super::*;

fn cell(p: glam::IVec3, seed: u32) -> u32 {
    let h = (p.x as u32).wrapping_mul(0x9e37_79b9)
        ^ (p.y as u32).wrapping_mul(0x85eb_ca6b).rotate_left(7)
        ^ (p.z as u32).wrapping_mul(0xc2b2_ae35).rotate_left(15)
        ^ seed.wrapping_mul(0x27d4_eb2f);
    crate::parse::mix32(h)
}
pub(in crate::scene) fn unit(h: u32) -> f32 {
    h as f32 / u32::MAX as f32
}
/// Gradient noise, about -1..1.
pub(in crate::scene) fn noise(p: Vec3, seed: u32) -> f32 {
    layers(p, 1, seed)
}
pub(in crate::scene) fn fbm(p: Vec3, octaves: u32, seed: u32) -> f32 {
    layers(p, octaves, seed) * 1.25
}
fn layers(p: Vec3, octaves: u32, seed: u32) -> f32 {
    #[cfg(target_arch = "x86_64")]
    if std::arch::is_x86_feature_detected!("avx2") {
        #[target_feature(enable = "avx2")]
        fn fast(p: Vec3, octaves: u32, seed: u32) -> f32 {
            corners(p, octaves, seed)
        }
        // SAFETY: the processor has these instructions.
        return unsafe { fast(p, octaves, seed) };
    }
    corners(p, octaves, seed)
}
/// The eight corners of a cube of noise side by side.
#[inline(always)]
fn corners(p: Vec3, octaves: u32, seed: u32) -> f32 {
    const X: [i32; 8] = [0, 1, 0, 1, 0, 1, 0, 1];
    const Y: [i32; 8] = [0, 0, 1, 1, 0, 0, 1, 1];
    const Z: [i32; 8] = [0, 0, 0, 0, 1, 1, 1, 1];
    let (mut sum, mut gain, mut total, mut q) = (0., 1., 0., p);
    for o in 0..octaves {
        let seed = seed.wrapping_add(o * 131).wrapping_mul(0x27d4_eb2f);
        let i = q.floor();
        let f = q - i;
        let w = f * f * f * (f * (f * 6. - 15.) + 10.);
        let i = i.as_ivec3();
        let mut v = [0f32; 8];
        for k in 0..8 {
            let h = ((i.x + X[k]) as u32).wrapping_mul(0x9e37_79b9)
                ^ ((i.y + Y[k]) as u32)
                    .wrapping_mul(0x85eb_ca6b)
                    .rotate_left(7)
                ^ ((i.z + Z[k]) as u32)
                    .wrapping_mul(0xc2b2_ae35)
                    .rotate_left(15)
                ^ seed;
            let h = crate::parse::mix32(h);
            let d = [f.x - X[k] as f32, f.y - Y[k] as f32, f.z - Z[k] as f32];
            // Twelve edge directions of a cube.
            let side = h >> 30;
            let a = if side == 1 { d[1] } else { d[0] };
            let b = if side == 0 { d[1] } else { d[2] };
            v[k] = f32::from_bits(a.to_bits() ^ (h << 31))
                + f32::from_bits(b.to_bits() ^ (h >> 1 << 31));
        }
        let x = |k: usize| v[k] + (v[k + 1] - v[k]) * w.x;
        let y = |k: usize| x(k) + (x(k + 2) - x(k)) * w.y;
        sum += gain * (y(0) + (y(4) - y(0)) * w.z);
        total += gain;
        gain *= 0.5;
        q *= 2.03;
    }
    sum / total
}
/// Distance to the border with the next cell, and
/// a stable value for the cell.
pub(in crate::scene) struct Cell {
    pub edge: f32,
    pub id: f32,
    /// To the middle of the own cell.
    #[cfg(test)]
    pub far: f32,
}
pub(in crate::scene) fn cells(p: Vec3, seed: u32) -> Cell {
    let i = p.floor().as_ivec3();
    let (mut a, mut b, mut id) = (f32::MAX, f32::MAX, 0);
    let (mut pa, mut pb) = (Vec3::ZERO, Vec3::ZERO);
    for z in -1..=1 {
        for y in -1..=1 {
            for x in -1..=1 {
                let c = i + glam::ivec3(x, y, z);
                let h = cell(c, seed);
                let r = |k: u32| unit(crate::parse::mix32(h ^ k));
                let q = c.as_vec3() + 0.1 + 0.8 * vec3(r(1), r(2), r(3));
                let d = q.distance_squared(p);
                if d < a {
                    (b, pb) = (a, pa);
                    (a, pa, id) = (d, q, h);
                } else if d < b {
                    (b, pb) = (d, q);
                }
            }
        }
    }
    // True distance to the plane between the two closest points.
    let dir = (pb - pa).normalize_or(Vec3::Z);
    Cell {
        edge: ((pa + pb) * 0.5 - p).dot(dir).max(0.),
        id: unit(id),
        #[cfg(test)]
        far: a.sqrt(),
    }
}
pub(in crate::scene) fn smooth(lo: f32, hi: f32, x: f32) -> f32 {
    let t = ((x - lo) / (hi - lo)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// What use took off a layer, 0..1. `q` counts in chips, `edge` is 1 on an
/// outer edge. `wear` rubs a thin broken line along the edges, `chips` breaks
/// flakes off near them and in a few places elsewhere.
pub(in crate::scene) fn worn(q: Vec3, edge: f32, wear: f32, chips: f32, seed: u32) -> f32 {
    let ragged = fbm(q * 0.8, 3, seed ^ 0x21);
    // Some stretches of an edge meet the world, others never do.
    let met = fbm(q * 0.022, 4, seed ^ 0x11);
    // Within a stretch the rubbed line swells and dies out again.
    let swell = fbm(q * 0.13, 3, seed ^ 0x13);
    let hit = smooth(-0.32, 0.5, met + 0.8 * swell + 0.5 * wear.max(chips) - 0.25);
    let line = edge + 0.3 * ragged - (1.12 - wear * (1. - 0.3 * wear) * (0.12 + 1.12 * hit));
    let line = if wear > 0. {
        smooth(0., 0.05 + 0.12 * wear, line)
    } else {
        0.
    };
    if chips <= 0. || line >= 1. {
        return line;
    }
    // Knocks come in groups, and long use leaves them on open faces too.
    let spot = smooth(0.08, 0.55, fbm(q * 0.035 + 40., 5, seed ^ 0x71));
    let share = chips * (edge * (0.3 + 0.9 * hit) + (0.12 + 0.75 * wear) * spot * spot);
    if share < 0.002 {
        return line;
    }
    let flake = |scale: f32, share: f32, seed: u32| {
        let c = cells(q * scale + 0.3 * ragged, seed);
        // The rarer the cell the more of it is gone.
        let left = c.id / share.max(1e-4);
        smooth(0., 0.07, c.edge - 0.04 - 0.3 * left) * f32::from(left < 1.)
    };
    let large = flake(0.14, 0.55 * share, seed ^ 0x35);
    let big = flake(0.4, 0.75 * share, seed ^ 0x31);
    line.max(large).max(big).max(flake(1.1, share, seed ^ 0x41))
}
/// Cracks that run through a surface and thin out, 0..1. `q` counts in chips
/// and `texel` is one pixel in chips.
pub(in crate::scene) fn cracked(q: Vec3, texel: f32, amount: f32, seed: u32) -> f32 {
    let bent = q / 60.
        + 0.28
            * vec3(
                fbm(q / 34., 4, seed ^ 0x61),
                fbm(q / 34. + 19., 4, seed ^ 0x62),
                fbm(q / 34. + 43., 4, seed ^ 0x63),
            );
    let here = smooth(
        0.42 - 0.75 * amount,
        0.75 - 0.75 * amount,
        fbm(q / 90. + 7., 3, seed ^ 0x65),
    );
    if here <= 0. {
        return 0.;
    }
    let line = |edge: f32, wide: f32, scale: f32| {
        let texel = texel / scale;
        let half = wide * (0.25 + 0.75 * here);
        ((half + 0.6 * texel - 0.5 * edge) / texel.max(0.4 * half)).clamp(0., 1.)
            * (half / texel).min(1.)
    };
    let large = line(cells(bent, seed ^ 0x67).edge, 0.011, 60.);
    let small = line(cells(bent * 2.7 + 5., seed ^ 0x69).edge, 0.014, 22.);
    large.max(small * smooth(0.45, 0.9, here)) * smooth(0., 0.25, here)
}
/// Long thin scratches, 0..1, on the side of a box the surface faces. The size
/// of a texel in chips keeps lines thinner than one faint instead of dotted.
pub(in crate::scene) fn scratched(
    q: Vec3,
    n: Vec3,
    [texel, wide]: [f32; 2],
    amount: f32,
    seed: u32,
) -> f32 {
    let axis = n.abs().max_position();
    let uv = match axis {
        0 => glam::vec2(q.y, q.z),
        1 => glam::vec2(q.x, q.z),
        _ => glam::vec2(q.x, q.y),
    } / 34.;
    let texel = texel / 34.;
    let at = uv.floor().as_ivec2();
    let mut out = 0f32;
    for y in -1..=1 {
        for x in -1..=1 {
            for k in 0..3 {
                let c = at + glam::ivec2(x, y);
                let h = cell(glam::ivec3(c.x, c.y, axis as i32 * 8 + k), seed);
                let r = |k: u32| unit(crate::parse::mix32(h ^ k));
                if r(1) > amount {
                    continue;
                }
                let turn = std::f32::consts::PI * r(2);
                let dir = glam::vec2(turn.cos(), turn.sin());
                let half = 0.08 + 0.42 * r(3) * r(3);
                let d = uv - (c.as_vec2() + glam::vec2(r(4), r(5)));
                let along = d.dot(dir) / half;
                if along.abs() >= 1. {
                    continue;
                }
                // Hands do not draw straight lines.
                let bow = 0.05 * (r(6) - 0.5) * along * along;
                let off = (d.dot(dir.perp()) - bow).abs();
                let wide = 0.005 * wide * (0.3 + r(7)) * (1. - along * along);
                let seen = ((wide + 0.5 * texel - off) / texel).clamp(0., 1.);
                out = out.max(seen * (2. * wide / texel).min(1.) * (0.45 + 0.55 * r(8)));
            }
        }
    }
    out
}

/// The same noise for many places at once. Every value equals that of the
/// plain functions above, on any machine.
pub(super) mod wide {
    use super::super::formula::{LANES, Lane};
    use crate::parse::mix32;

    #[inline(always)]
    fn cell([x, y, z]: [i32; 3], seed: u32) -> u32 {
        let h = (x as u32).wrapping_mul(0x9e37_79b9)
            ^ (y as u32).wrapping_mul(0x85eb_ca6b).rotate_left(7)
            ^ (z as u32).wrapping_mul(0xc2b2_ae35).rotate_left(15)
            ^ seed.wrapping_mul(0x27d4_eb2f);
        mix32(h)
    }
    /// The sign of `v` turned where the lowest bit of `h` is set.
    #[inline(always)]
    fn turn(v: f32, h: u32) -> f32 {
        f32::from_bits(v.to_bits() ^ (h << 31))
    }
    #[inline(always)]
    fn gradient(p: [f32; 3], seed: u32) -> f32 {
        let i = p.map(f32::floor);
        let f = [p[0] - i[0], p[1] - i[1], p[2] - i[2]];
        let w = f.map(|f| f * f * f * (f * (f * 6. - 15.) + 10.));
        let i = i.map(|v| v as i32);
        let at = |x: i32, y: i32, z: i32| {
            let h = cell([i[0] + x, i[1] + y, i[2] + z], seed);
            let d = [f[0] - x as f32, f[1] - y as f32, f[2] - z as f32];
            let side = h >> 30;
            let a = if side == 1 { d[1] } else { d[0] };
            let b = if side == 0 { d[1] } else { d[2] };
            turn(a, h) + turn(b, h >> 1)
        };
        let x = |y, z| at(0, y, z) + (at(1, y, z) - at(0, y, z)) * w[0];
        let y = |z| x(0, z) + (x(1, z) - x(0, z)) * w[1];
        y(0) + (y(1) - y(0)) * w[2]
    }
    #[inline(always)]
    fn sum(p: &[Lane; 3], octaves: u32, seed: u32, ridge: bool) -> Lane {
        let (mut gain, mut total) = (1., 0.);
        let mut q = *p;
        let mut out = [0.; LANES];
        for o in 0..octaves {
            let seed = seed.wrapping_add(o * 131);
            for i in 0..LANES {
                let n = gradient([q[0][i], q[1][i], q[2][i]], seed);
                let fold = 1. - (1.6 * n.abs()).min(1.);
                out[i] += gain * if ridge { fold * fold } else { n };
            }
            total += gain;
            gain *= 0.5;
            q.iter_mut().flatten().for_each(|v| *v *= 2.03);
        }
        out.iter_mut().for_each(|v| *v /= total);
        out
    }
    #[inline(always)]
    fn borders(p: &[Lane; 3], seed: u32) -> [Lane; 3] {
        let base = p.map(|l| l.map(|v| v.floor() as i32));
        let (mut a, mut b) = ([f32::MAX; LANES], [f32::MAX; LANES]);
        let mut id = [0u32; LANES];
        let (mut pa, mut pb) = ([[0f32; LANES]; 3], [[0f32; LANES]; 3]);
        for z in -1..=1 {
            for y in -1..=1 {
                for x in -1..=1 {
                    for i in 0..LANES {
                        let c = [base[0][i] + x, base[1][i] + y, base[2][i] + z];
                        let h = cell(c, seed);
                        let r = |k: u32| mix32(h ^ k) as f32 / u32::MAX as f32;
                        let q = [
                            c[0] as f32 + 0.1 + 0.8 * r(1),
                            c[1] as f32 + 0.1 + 0.8 * r(2),
                            c[2] as f32 + 0.1 + 0.8 * r(3),
                        ];
                        let v = [q[0] - p[0][i], q[1] - p[1][i], q[2] - p[2][i]];
                        let d = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
                        let (first, second) = (d < a[i], d < b[i]);
                        b[i] = if first {
                            a[i]
                        } else if second {
                            d
                        } else {
                            b[i]
                        };
                        a[i] = if first { d } else { a[i] };
                        id[i] = if first { h } else { id[i] };
                        for k in 0..3 {
                            pb[k][i] = if first {
                                pa[k][i]
                            } else if second {
                                q[k]
                            } else {
                                pb[k][i]
                            };
                            pa[k][i] = if first { q[k] } else { pa[k][i] };
                        }
                    }
                }
            }
        }
        let mut out = [[0f32; LANES]; 3];
        for i in 0..LANES {
            let mut dir = [0f32; 3];
            let mut mid = [0f32; 3];
            for k in 0..3 {
                dir[k] = pb[k][i] - pa[k][i];
                mid[k] = (pa[k][i] + pb[k][i]) * 0.5 - p[k][i];
            }
            let long = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
            let k = 1. / long;
            let edge = mid[0] * (dir[0] * k) + mid[1] * (dir[1] * k) + mid[2] * (dir[2] * k);
            out[0][i] = edge.max(0.);
            out[1][i] = id[i] as f32 / u32::MAX as f32;
            out[2][i] = a[i].sqrt();
        }
        out
    }
    #[cfg(target_arch = "x86_64")]
    mod fast {
        use super::{Lane, borders, sum};
        #[target_feature(enable = "avx2")]
        pub fn noise(p: &[Lane; 3], octaves: u32, seed: u32, ridge: bool) -> Lane {
            sum(p, octaves, seed, ridge)
        }
        #[target_feature(enable = "avx2")]
        pub fn cells(p: &[Lane; 3], seed: u32) -> [Lane; 3] {
            borders(p, seed)
        }
    }
    /// Layers of noise, or of its folds with `ridge`, not yet stretched.
    pub fn noise(p: &[Lane; 3], octaves: u32, seed: u32, ridge: bool) -> Lane {
        #[cfg(target_arch = "x86_64")]
        if std::arch::is_x86_feature_detected!("avx2") {
            // SAFETY: the processor has these instructions.
            return unsafe { fast::noise(p, octaves, seed, ridge) };
        }
        sum(p, octaves, seed, ridge)
    }
    /// Border, id and distance to the middle of the closest cell.
    pub fn cells(p: &[Lane; 3], seed: u32) -> [Lane; 3] {
        #[cfg(target_arch = "x86_64")]
        if std::arch::is_x86_feature_detected!("avx2") {
            // SAFETY: the processor has these instructions.
            return unsafe { fast::cells(p, seed) };
        }
        borders(p, seed)
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use glam::vec3;
        #[test]
        fn many_places_get_the_same_noise_as_one() {
            for (scale, seed) in [(0.7, 1), (13.3, 5), (-240., 0xffff_0001)] {
                let mut p = [[0f32; LANES]; 3];
                for (k, lane) in p.iter_mut().enumerate() {
                    for (i, v) in lane.iter_mut().enumerate() {
                        *v = ((i * 37 + k * 11) as f32 * 0.137).sin() * scale;
                    }
                }
                let one = noise(&p, 1, seed, false);
                let five = noise(&p, 5, seed, false);
                let cell = cells(&p, seed);
                for i in 0..LANES {
                    let q = vec3(p[0][i], p[1][i], p[2][i]);
                    assert_eq!(one[i], super::super::noise(q, seed));
                    assert_eq!(five[i] * 1.25, super::super::fbm(q, 5, seed));
                    let c = super::super::cells(q, seed);
                    assert!((cell[0][i] - c.edge).abs() < 1e-4 * (1. + scale.abs()));
                    assert_eq!([cell[1][i], cell[2][i]], [c.id, c.far]);
                }
            }
        }
    }
}

/// Things by the cell of space they are in. Such keys need no defense against
/// chosen collisions, so the hash is a few multiplications.
pub(crate) type Cells<T> =
    std::collections::HashMap<glam::IVec3, T, std::hash::BuildHasherDefault<Quick>>;
#[derive(Default)]
pub(crate) struct Quick(u64);
impl std::hash::Hasher for Quick {
    fn finish(&self) -> u64 {
        self.0 ^ (self.0 >> 29)
    }
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.write_u32(u32::from(*b));
        }
    }
    fn write_u32(&mut self, v: u32) {
        self.0 = (self.0.rotate_left(23) ^ u64::from(v)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    }
    fn write_i32(&mut self, v: i32) {
        self.write_u32(v as u32);
    }
}

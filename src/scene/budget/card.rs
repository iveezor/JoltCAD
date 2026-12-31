//! A flat picture with see-through gaps in place of thin or repeated parts:
//! spokes, chains, grilles, railings, nets.
use super::*;
use crate::rays::Tree;

/// Where a sheet lies and what stands on it.
#[derive(Clone)]
pub(super) struct Sheet {
    /// Across, up and out of the picture.
    pub axes: Mat3,
    pub middle: Vec3,
    /// Half the size of the picture.
    pub half: Vec2,
    pub deep: f32,
}
/// Directions of least and most spread, by turning pairs of axes.
fn spread(points: &[(Vec3, f32)]) -> Mat3 {
    let total: f32 = points.iter().map(|p| p.1).sum::<f32>().max(1e-20);
    let mid = points.iter().map(|p| p.0 * p.1).sum::<Vec3>() / total;
    let mut m = [[0f64; 3]; 3];
    for (p, w) in points {
        let d = (*p - mid).to_array();
        for i in 0..3 {
            for j in 0..3 {
                m[i][j] += (d[i] * d[j] * w / total) as f64;
            }
        }
    }
    let mut v = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1f64]];
    for _ in 0..12 {
        for (i, j) in [(0, 1), (0, 2), (1, 2)] {
            if m[i][j].abs() < 1e-18 {
                continue;
            }
            let t = 0.5 * (2. * m[i][j]).atan2(m[i][i] - m[j][j]);
            let (s, c) = t.sin_cos();
            for r in &mut m {
                (r[i], r[j]) = (c * r[i] + s * r[j], c * r[j] - s * r[i]);
            }
            let (a, b) = (m[i], m[j]);
            for k in 0..3 {
                m[i][k] = c * a[k] + s * b[k];
                m[j][k] = c * b[k] - s * a[k];
            }
            for r in &mut v {
                (r[i], r[j]) = (c * r[i] + s * r[j], c * r[j] - s * r[i]);
            }
        }
    }
    let mut order = [0, 1, 2];
    order.sort_by(|&a, &b| m[a][a].total_cmp(&m[b][b]));
    let axis = |k: usize| Vec3::from_array([0, 1, 2].map(|r| v[r][k] as f32));
    let snap = |a: Vec3| {
        let k = a.abs().max_position();
        if a[k].abs() > 0.998 {
            Vec3::AXES[k] * a[k].signum()
        } else {
            a.normalize_or(Vec3::Z)
        }
    };
    let out = snap(axis(order[0]));
    // Pictures stand upright where they can.
    let up = [Vec3::Z, Vec3::Y]
        .map(|u| (u - out * u.dot(out)).normalize_or_zero())
        .into_iter()
        .find(|u| u.length() > 0.5 && out.z.abs() < 0.9)
        .unwrap_or_else(|| axis(order[2]).normalize_or(Vec3::Y));
    let up = (up - out * up.dot(out)).normalize_or(out.any_orthonormal_vector());
    Mat3::from_cols(up.cross(out), up, out)
}
impl Sheet {
    pub fn fit(points: &[(Vec3, f32)], all: &[Vec3], axis: Option<Vec3>) -> Self {
        let axes = match axis {
            Some(out) => {
                let up = if out.z.abs() > 0.9 { Vec3::Y } else { Vec3::Z };
                Mat3::from_cols(up.cross(out), up, out)
            }
            None => spread(points),
        };
        let turn = axes.transpose();
        let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
        for p in all {
            let q = turn * *p;
            (lo, hi) = (lo.min(q), hi.max(q));
        }
        Self {
            axes,
            middle: axes * ((lo + hi) / 2.),
            half: ((hi - lo) / 2.).truncate().max(Vec2::splat(1e-5)),
            deep: hi.z - lo.z,
        }
    }
    /// Shows the side that is seen more, such as the outside of a wheel.
    pub fn facing(mut self, samples: &[Sample]) -> Self {
        let out = self.axes.z_axis;
        let side: f32 = samples.iter().map(|s| s.w * s.n.dot(out)).sum();
        if side < 0. {
            self.axes = Mat3::from_cols(-self.axes.x_axis, self.axes.y_axis, -out);
        }
        self
    }
    /// The whole mesh in world space, one or two sheets of up to 8 corners.
    pub fn mesh(&self, all: &[Vec3], sheets: usize) -> Mesh {
        let turn = self.axes.transpose();
        let flat: Vec<Vec2> = all
            .iter()
            .map(|p| (turn * (*p - self.middle)).truncate() / self.half)
            .collect();
        // Cut the corners of the square as far as nothing is lost.
        let reach = |d: Vec2| flat.iter().map(|p| p.dot(d)).fold(0f32, f32::max);
        let mut ring: Vec<Vec2> = vec![];
        for (sx, sy) in [(1., -1.), (1., 1.), (-1., 1.), (-1., -1f32)] {
            let far = (reach(vec2(sx, sy)) * 1.005).min(2.);
            let (a, b) = (vec2(sx, sy * (far - 1.)), vec2(sx * (far - 1.), sy));
            if far > 1.94 {
                ring.push(vec2(sx, sy));
            } else if sx * sy < 0. {
                ring.extend([b, a]);
            } else {
                ring.extend([a, b]);
            }
        }
        let mut m = Mesh::default();
        let offsets: &[f32] = if sheets > 1 { &[0.3, -0.3] } else { &[0.] };
        for (k, z) in offsets.iter().enumerate() {
            let first = m.positions.len() as u32;
            let back = k == 1;
            for p in &ring {
                let q = self.middle + self.axes * (*p * self.half).extend(z * self.deep);
                m.positions.push(q.into());
                let n = if back {
                    -self.axes.z_axis
                } else {
                    self.axes.z_axis
                };
                m.normals.push(n.into());
                // The back has its own half of the picture.
                let u = (p.x + 1.) / 2.;
                let u = match (sheets > 1, back) {
                    (false, _) => u,
                    (true, false) => u / 2.,
                    (true, true) => 0.5 + (1. - u) / 2.,
                };
                m.uvs.push([u, (1. - p.y) / 2.]);
            }
            for i in 1..ring.len() as u32 - 1 {
                m.indices.extend(if back {
                    [first, first + i + 1, first + i]
                } else {
                    [first, first + i, first + i + 1]
                });
            }
        }
        m
    }
    /// Look straight at the parts and keep what is there.
    pub fn picture(&self, parts: &[Draw], sheets: usize, side: usize) -> Res<paint::Cutout> {
        let tree = Tree::swift(parts)?;
        let own = self.mesh(&[self.middle + self.axes * self.half.extend(0.)], sheets);
        let faces = own.indices.len() / 3 / sheets;
        let frames = [
            (0, self.axes.z_axis),
            (faces * (sheets - 1), -self.axes.z_axis),
        ]
        .map(|(f, n)| crate::view::tangent_frame(&own, f, n, Mat3::IDENTITY).transpose());
        let w = if sheets > 1 { side * 2 } else { side };
        let reach = self.deep + 2. * self.half.max_element();
        let eye = |x: f32, y: f32| {
            // Position in the picture, 0..1 each, y down.
            let (u, back) = match sheets > 1 {
                false => (x, false),
                true if x < 0.5 => (x * 2., false),
                true => (2. - x * 2., true),
            };
            let out = if back {
                -self.axes.z_axis
            } else {
                self.axes.z_axis
            };
            let at = vec2(u * 2. - 1., 1. - y * 2.) * self.half;
            (self.middle + self.axes * at.extend(0.), out)
        };
        const N: usize = 4;
        // A little wider than one texel, or thin wires break into dashes where
        // they run between two.
        const WIDE: f32 = 1.7;
        let row = |i: usize| -> paint::Texel {
            let (x, y) = (i % w, i / w);
            let mut sum: paint::Texel = (Vec3::ZERO, 0., 0., Vec3::ZERO, 0.);
            let mut shade = None;
            for k in 0..N * N {
                let spot = |i: usize| 0.5 + ((i as f32 + 0.5) / N as f32 - 0.5) * WIDE;
                let (sx, sy) = (spot(k % N), spot(k / N));
                let (p, out) = eye((x as f32 + sx) / w as f32, (y as f32 + sy) / side as f32);
                let o = p + out * reach;
                let Some(hit) = tree.cast(parts, o, -out, 2. * reach) else {
                    continue;
                };
                let d = &parts[hit.object];
                let look = paint::look(d, hit.face, hit.weights);
                let n = if hit.normal.dot(out) < 0. {
                    -hit.normal
                } else {
                    hit.normal
                };
                let q = o - out * hit.distance;
                let shade = *shade.get_or_insert_with(|| {
                    0.4 + 0.6 * paint::open(&tree, parts, q + n * 1e-4, n, reach, 8)
                });
                let local = frames[usize::from(out.dot(self.axes.z_axis) < 0.)] * n;
                sum.0 += look.0 * shade;
                sum.1 += look.1;
                sum.2 += look.2;
                sum.3 += local;
                sum.4 += 1.;
            }
            if sum.4 > 0. {
                let k = 1. / sum.4;
                sum = (sum.0 * k, sum.1 * k, sum.2 * k, sum.3 * k, sum.4);
                // Round wires in one texel shine to all sides at once. A flat
                // mirror in their place would vanish against its surroundings.
                let mixed = 1. - sum.3.length().min(1.);
                sum.1 = (sum.1 * sum.1 + mixed).sqrt().clamp(0.45, 1.);
                sum.2 *= 0.4;
            }
            sum.4 /= (N * N) as f32;
            sum
        };
        let texels = (0..w * side).into_par_iter().map(row).collect();
        Ok(paint::Cutout::new(texels, (w, side)))
    }
}

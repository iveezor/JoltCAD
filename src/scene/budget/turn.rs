//! Round parts as clean turned shapes: one outline, spun in even steps, for
//! wheels, barrels, lamps and bottles.
use super::*;
use glam::{DMat3, DVec3};

const GRID: usize = 144;

/// The line a shape is round about, as a frame with the axis last, and a
/// point on it.
pub(super) fn axis(all: &[Surface], samples: &[Sample]) -> Option<(Mat3, Vec3)> {
    let (mut sum, mut mid) = (0f64, DVec3::ZERO);
    let mut spread = DMat3::ZERO;
    for (p, f) in all {
        for t in f {
            let [a, b, c] = t.map(|i| p[i as usize].as_dvec3());
            let w = (b - a).cross(c - a).length();
            let m = (a + b + c) / 3.;
            sum += w;
            mid += m * w;
            for q in [a + b, b + c, c + a].map(|q| q / 2.) {
                spread += DMat3::from_cols(q * q.x, q * q.y, q * q.z) * (w / 3.);
            }
        }
    }
    if sum <= 0. {
        return None;
    }
    mid /= sum;
    let spread = spread * (1. / sum) - DMat3::from_cols(mid * mid.x, mid * mid.y, mid * mid.z);
    // The direction whose spread differs most from the other two.
    let own = |s: DMat3| {
        let mut v = DVec3::new(0.61, 0.53, 0.59);
        for _ in 0..200 {
            v = (s * v).normalize_or(DVec3::Z);
        }
        v
    };
    let most = own(spread);
    let trace = spread.x_axis.x + spread.y_axis.y + spread.z_axis.z;
    let least = own(DMat3::from_diagonal(DVec3::splat(trace)) - spread);
    let mut best: (f32, Option<(Mat3, Vec3)>) = (0.3, None);
    for a in [Vec3::X, Vec3::Y, Vec3::Z, most.as_vec3(), least.as_vec3()] {
        // Flat side down, like a wheel on the ground.
        let down = (Vec3::NEG_Z - a * a.dot(Vec3::NEG_Z)).normalize_or(a.any_orthonormal_vector());
        let frame = Mat3::from_cols(down, a.cross(down), a);
        let turn = frame.transpose();
        let points = all.iter().flat_map(|(p, _)| p);
        let (lo, hi) = points.fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |b, &p| {
            let q = turn * p;
            (b.0.min(q), b.1.max(q))
        });
        let wide = hi - lo;
        if (wide.x - wide.y).abs() > 0.06 * wide.x.max(wide.y) {
            continue;
        }
        let c = frame * ((lo + hi) / 2.);
        let (mut off, mut all) = (0., 0.);
        for s in samples {
            let r = s.p - c;
            let around = a.cross(r).normalize_or_zero();
            off += s.w * s.n.dot(around).abs();
            all += s.w;
        }
        let off = off / all.max(1e-20);
        if off < best.0 {
            best = (off, Some((frame, c)));
        }
    }
    best.1
}
/// Outline of the space the shape sweeps when it spins: distance from the
/// axis and height. Closed for rings, else from axis to axis.
fn outline(all: &[Surface], frame: Mat3, c: Vec3) -> Option<(Vec<Vec2>, bool)> {
    let turn = frame.transpose();
    let flat = |p: Vec3| turn * (p - c);
    let (mut wide, mut low, mut high) = (0f32, f32::MAX, f32::MIN);
    for q in all.iter().flat_map(|(p, _)| p).map(|&p| flat(p)) {
        wide = wide.max(q.truncate().length());
        low = low.min(q.z);
        high = high.max(q.z);
    }
    let cell = wide.max(high - low) / GRID as f32;
    if cell.is_nan() || cell <= 0. {
        return None;
    }
    // One empty cell above, below and outside.
    let w = (wide / cell).ceil() as usize + 2;
    let h = ((high - low) / cell).ceil() as usize + 3;
    // Which parts of the circle reach a cell.
    let mut seen = vec![[0u64; 4]; w * h];
    for (p, f) in all {
        for t in f {
            let [a, b, c] = t.map(|i| flat(p[i as usize]));
            let long = a.distance(b).max(b.distance(c)).max(c.distance(a));
            let n = ((long / cell * 1.3).ceil() as usize).clamp(1, 3 * GRID);
            for i in 0..=n {
                for j in 0..=n - i {
                    let q = a + (b - a) * (i as f32 / n as f32) + (c - a) * (j as f32 / n as f32);
                    let x = (q.truncate().length() / cell) as usize;
                    let y = ((q.z - low) / cell) as usize + 1;
                    let side = q.y.atan2(q.x) * (256. / std::f32::consts::TAU) + 256.;
                    let side = side as usize % 256;
                    let spot = &mut seen[y.min(h - 2) * w + x.min(w - 2)];
                    // Near the axis one step passes many directions.
                    if x < 40 {
                        *spot = [u64::MAX; 4];
                    }
                    spot[side / 64] |= 1 << (side % 64);
                }
            }
        }
    }
    // A few bolts or spokes do not make a disc.
    let full: Vec<bool> = (seen.iter())
        .map(|s| s.iter().map(|b| b.count_ones()).sum::<u32>() > 80)
        .collect();
    // What cannot be reached from outside belongs to the shape.
    let mut out = vec![false; w * h];
    let mut stack = vec![w - 1];
    out[w - 1] = true;
    while let Some(i) = stack.pop() {
        let (x, y) = (i % w, i / w);
        let near = [
            (x > 0).then(|| i - 1),
            (x + 1 < w).then(|| i + 1),
            (y > 0).then(|| i - w),
            (y + 1 < h).then(|| i + w),
        ];
        for j in near.into_iter().flatten() {
            if !out[j] && !full[j] {
                out[j] = true;
                stack.push(j);
            }
        }
    }
    let solid = |x: isize, y: isize| {
        let x = if x < 0 { -1 - x } else { x };
        y >= 0 && (y as usize) < h && (x as usize) < w && !out[y as usize * w + x as usize]
    };
    // Walk around it with the shape on the left, from its outermost cell.
    let start = (0..w * h)
        .filter(|&i| !out[i])
        .max_by_key(|&i| (i % w, i))?;
    let (mut x, mut y) = ((start % w) as isize + 1, (start / w) as isize);
    let from = (x, y);
    let mut dir = (0isize, 1isize);
    let mut line = vec![];
    for _ in 0..4 * w * h {
        line.push(Vec2::new(x as f32 * cell, low + (y as f32 - 1.) * cell));
        (x, y) = (x + dir.0, y + dir.1);
        if (x, y) == from {
            break;
        }
        // The cells ahead, left and right of the way.
        let ahead = |side: isize| {
            let (l, r) = ((-dir.1, dir.0), (dir.1, -dir.0));
            let s = if side > 0 { l } else { r };
            let at = |d: isize, s: isize| if d + s > 0 { 0 } else { -1 };
            solid(x + at(dir.0, s.0), y + at(dir.1, s.1))
        };
        if ahead(-1) {
            dir = (dir.1, -dir.0);
        } else if !ahead(1) {
            dir = (-dir.1, dir.0);
        }
    }
    if (x, y) != from || line.len() < 8 {
        return None;
    }
    // The mirror half beyond the axis is the same outline again.
    let Some(first) = line.iter().position(|p| p.x <= 0.) else {
        return Some((line, true));
    };
    let last = line.iter().rposition(|p| p.x <= 0.)?;
    let mut open: Vec<Vec2> = line[last..].to_vec();
    open.extend(&line[..=first]);
    Some((open, false))
}
/// Keep the corners that matter.
fn simple(p: &[Vec2], tol: f32, out: &mut Vec<Vec2>) {
    let (a, b) = (p[0], p[p.len() - 1]);
    let far = (1..p.len().max(2) - 1)
        .map(|i| {
            let d = b - a;
            let t = ((p[i] - a).dot(d) / d.length_squared().max(1e-20)).clamp(0., 1.);
            (i, p[i].distance(a + d * t))
        })
        .max_by(|x, y| x.1.total_cmp(&y.1));
    match far {
        Some((i, d)) if d > tol => {
            simple(&p[..=i], tol, out);
            simple(&p[i..], tol, out);
        }
        _ => out.push(a),
    }
}
fn spin(line: &[Vec2], closed: bool, n: usize, frame: Mat3, c: Vec3) -> Surface {
    let step = std::f32::consts::TAU / n as f32;
    // As wide as the circle on average.
    let grow = 1. / (step / 2.).cos().sqrt();
    let (mut p, mut f) = (vec![], vec![]);
    let mut rings: Vec<Vec<u32>> = vec![];
    for (i, q) in line.iter().enumerate() {
        let end = !closed && (i == 0 || i + 1 == line.len());
        let at = p.len() as u32;
        if end {
            // A flat end needs no point in the middle.
            let next = if i == 0 { line[1] } else { line[i - 1] };
            if (next.y - q.y).abs() < 0.12 * next.x {
                rings.push(vec![]);
            } else {
                p.push(c + frame * Vec3::new(0., 0., q.y));
                rings.push(vec![at; n]);
            }
            continue;
        }
        for k in 0..n {
            let (s, o) = ((k as f32 + 0.5) * step).sin_cos();
            p.push(c + frame * Vec3::new(o * q.x * grow, s * q.x * grow, q.y));
        }
        rings.push((at..at + n as u32).collect());
    }
    let count = rings.len();
    for i in 0..if closed { count } else { count - 1 } {
        let (a, b) = (&rings[i], &rings[(i + 1) % count]);
        if a.is_empty() || b.is_empty() {
            let ring = if a.is_empty() { b } else { a };
            // A strip across, with no thin triangles meeting in one corner.
            let (mut l, mut r) = (0, n - 1);
            while l + 1 < r {
                let t = if (l + n - 1 - r).is_multiple_of(2) {
                    l += 1;
                    [l - 1, l, r]
                } else {
                    r -= 1;
                    [l, r, r + 1]
                };
                let t = t.map(|k| ring[k]);
                f.push(if b.is_empty() { t } else { [t[0], t[2], t[1]] });
            }
            continue;
        }
        for k in 0..n {
            let m = (k + 1) % n;
            for t in [[a[k], a[m], b[m]], [a[k], b[m], b[k]]] {
                if t[0] != t[1] && t[1] != t[2] && t[2] != t[0] {
                    f.push(t);
                }
            }
        }
    }
    let size: f32 = (f.iter())
        .map(|t| {
            let [a, b, d] = t.map(|i: u32| p[i as usize] - c);
            a.dot(b.cross(d))
        })
        .sum();
    if size < 0. {
        f.iter_mut().for_each(|t| t.swap(1, 2));
    }
    (p, f)
}
/// Turned shapes from fine to coarse, if this is a round part at all, and how
/// much their corners show in the outline.
pub(super) fn turned(all: &[Surface], samples: &[Sample], most: usize) -> Vec<(Surface, f32)> {
    let Some((frame, c)) = axis(all, samples) else {
        return vec![];
    };
    let Some((line, closed)) = outline(all, frame, c) else {
        return vec![];
    };
    let wide = line.iter().map(|p| p.x).fold(0., f32::max);
    let tall = line.iter().map(|p| p.y).fold(f32::MIN, f32::max)
        - line.iter().map(|p| p.y).fold(f32::MAX, f32::min);
    let least = 1.2 * wide.max(tall) / GRID as f32;
    let mut found: Vec<(Surface, f32)> = vec![];
    for n in [32, 24, 20, 16, 14, 12, 10, 8, 6, 5] {
        let sag = wide * (1. - (std::f32::consts::PI / n as f32).cos());
        for k in [0.6, 1.4, 3., 6.] {
            // A rod may not turn into a cone.
            let tol = (sag * k).max(least).min(0.4 * wide.min(tall));
            let mut short = vec![];
            if closed {
                let far = (0..line.len())
                    .max_by(|&a, &b| {
                        let d = |i: usize| line[i].distance_squared(line[0]);
                        d(a).total_cmp(&d(b))
                    })
                    .unwrap_or(0);
                let round: Vec<Vec2> = line[far..].iter().chain(&line[..1]).copied().collect();
                simple(&line[..=far], tol, &mut short);
                simple(&round, tol, &mut short);
            } else {
                simple(&line, tol, &mut short);
                short.push(line[line.len() - 1]);
            }
            if short.len() < 3 {
                continue;
            }
            let shape = spin(&short, closed, n, frame, c);
            // Two flat ends on one ring have no thickness.
            if !closed && short.len() == 3 && shape.0.len() == n {
                continue;
            }
            let tris = shape.1.len();
            if tris >= 6 && tris <= most && found.iter().all(|f| f.0.1.len() != tris) {
                found.push((shape, 2.5 * sag / wide));
            }
        }
    }
    found
}

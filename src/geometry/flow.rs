//! Smooth forms through a few points: a limb that swells and narrows along a
//! path, and a sheet that follows rows of points.
use super::*;

/// A curve through all points that does not overshoot between uneven ones
/// (centripetal Catmull-Rom). A point given twice is a hard corner.
struct Curve<const N: usize> {
    points: Vec<[f32; N]>,
}
impl<const N: usize> Curve<N> {
    fn at(&self, span: usize, t: f32) -> [f32; N] {
        let p = |i: usize| self.points[i];
        let (b, c) = (p(span), p(span + 1));
        let gap = |a: [f32; N], b: [f32; N]| {
            let d: f32 = (0..3).map(|k| (a[k] - b[k]).powi(2)).sum();
            d.powf(0.25)
        };
        let mid = gap(b, c);
        // The neighbor beyond a corner or an end is a straight continuation.
        let beyond = |near: usize, far: Option<usize>, other: [f32; N]| {
            let q = p(near);
            match far.map(p).filter(|f| gap(*f, q) > 0.) {
                Some(f) => (f, gap(f, q)),
                None => (std::array::from_fn(|k| 2. * q[k] - other[k]), mid),
            }
        };
        let (a, before) = beyond(span, span.checked_sub(1), c);
        let next = (span + 2 < self.points.len()).then_some(span + 2);
        let (d, after) = beyond(span + 1, next, b);
        std::array::from_fn(|k| {
            let (a, b, c, d) = (a[k], b[k], c[k], d[k]);
            let m = |x: f32, y: f32, z: f32, g: f32, h: f32| {
                h * ((y - x) / g - (z - x) / (g + h) + (z - y) / h)
            };
            let (m0, m1) = (
                m(a, b, c, before, mid),
                mid * { (c - b) / mid - (d - b) / (mid + after) + (d - c) / after },
            );
            let (t2, t3) = (t * t, t * t * t);
            b * (2. * t3 - 3. * t2 + 1.)
                + m0 * (t3 - 2. * t2 + t)
                + c * (3. * t2 - 2. * t3)
                + m1 * (t3 - t2)
        })
    }
    /// Spans that are not just a repeated point.
    fn spans(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.points.len() - 1)
            .filter(|&i| (0..3).any(|k| self.points[i][k] != self.points[i + 1][k]))
    }
    /// The fewest equal steps that stay within `slack` of the curve.
    fn steps(&self, span: usize, slack: f32, most: usize) -> usize {
        (1..most)
            .find(|&n| {
                (0..n).all(|i| {
                    let t = |f: f32| (i as f32 + f) / n as f32;
                    let (a, b) = (self.at(span, t(0.)), self.at(span, t(1.)));
                    [0.25, 0.5, 0.75].iter().all(|&f| {
                        let c = self.at(span, t(f));
                        let off: f32 = (0..N)
                            .map(|k| (a[k] + (b[k] - a[k]) * f - c[k]).powi(2))
                            .sum();
                        off.sqrt() <= slack
                    })
                })
            })
            .unwrap_or(most)
    }
}

/// `x,y,z,radius` or `x,y,z,wide,high`.
fn joint(s: &str) -> Result<[f32; 5], String> {
    let p = match s.split(',').count() {
        4 => {
            let [x, y, z, r] = tuple(s)?;
            [x, y, z, r, r]
        }
        5 => tuple(s)?,
        _ => {
            return Err(format!(
                "limb points are x,y,z,radius or x,y,z,wide,high, got {s:.60}"
            ));
        }
    };
    if p[3] < 0. || p[4] < 0. || (p[3] == 0.) != (p[4] == 0.) {
        return Err("limb radii are positive, or 0 for a tip at either end".into());
    }
    Ok(p)
}
/// One row around a limb: center, half extents, frame, and how the skin leans
/// along the path.
struct Row {
    center: Vec3,
    radii: Vec2,
    frame: (Vec3, Vec3, Vec3),
    lean: f32,
}
/// Faces that point against their corners' normals.
fn folded(m: &Mesh) -> Vec<usize> {
    let faces = m.indices.as_chunks::<3>().0.iter().enumerate();
    faces
        .filter(|(_, t)| {
            let [a, b, c] = t.map(|i| Vec3::from(m.positions[i as usize]));
            let n: Vec3 = t.iter().map(|&i| Vec3::from(m.normals[i as usize])).sum();
            (b - a).cross(c - a).dot(n) <= 0.
        })
        .map(|(i, _)| i)
        .collect()
}

pub(super) fn limb(n: usize, points: &[&str]) -> Result<Mesh, String> {
    let (facing, points): (Vec<&str>, Vec<&str>) = points
        .iter()
        .partition(|s| s.starts_with("up=") || s.starts_with("from="));
    let facing = match facing[..] {
        [] => None,
        [one] => {
            let (from, v) = match one.strip_prefix("from=") {
                Some(v) => (true, v),
                None => (false, &one[3..]),
            };
            let v: Vec<f32> = v.split(',').filter_map(|n| n.parse().ok()).collect();
            let [x, y, z] = v[..] else {
                return Err("limb up=x,y,z is a direction, from=x,y,z a place".into());
            };
            Some((from, Vec3::new(x, y, z)))
        }
        _ => return Err("limb takes up= or from= once".into()),
    };
    let points = (points.iter().map(|s| joint(s))).collect::<Result<Vec<_>, _>>()?;
    if points.len() < 2 {
        return Err("limb needs two or more points".into());
    }
    let last = points.len() - 1;
    if points[1..last].iter().any(|p| p[3] == 0.) {
        return Err("only the first and last point of a limb can be a tip with radius 0".into());
    }
    let curve = Curve { points };
    let widest = (curve.points.iter()).fold(0f32, |w, p| w.max(p[3]).max(p[4]));
    if widest == 0. {
        return Err("limb needs a radius above 0 between its two tips".into());
    }
    let slack = widest * (1. - (PI / n as f32).cos()).max(0.004);
    let mut rows: Vec<[f32; 5]> = Vec::new();
    for span in curve.spans() {
        let steps = curve.steps(span, slack, 24);
        rows.extend((0..steps).map(|i| curve.at(span, i as f32 / steps as f32)));
    }
    if rows.is_empty() {
        return Err("limb needs points at different places".into());
    }
    rows.push(curve.points[last]);
    let smallest = widest * 1e-3;
    let count = rows.len();
    for p in &mut rows[1..count - 1] {
        p[3] = p[3].max(smallest);
        p[4] = p[4].max(smallest);
    }
    let at = |i: usize| Vec3::from_slice(&rows[i][..3]);
    let ahead = (0..count - 1)
        .map(|i| (at(i + 1) - at(i)).try_normalize())
        .collect::<Option<Vec<_>>>()
        .ok_or("limb has points too close together")?;
    // The wide radius lies level and across the path, the high one along
    // its upper side. Sideways means x unless the path itself runs along x.
    let mut across = if ahead[0].x.abs() < 0.9 {
        Vec3::X
    } else {
        Vec3::Y
    };
    let mut along = ahead[0];
    let mut frames = Vec::with_capacity(count);
    for i in 0..count {
        let next = if i == 0 {
            ahead[0]
        } else if i == count - 1 {
            ahead[i - 1]
        } else {
            (ahead[i - 1] + ahead[i])
                .try_normalize()
                .ok_or("limb turns back on itself")?
        };
        across = glam::Quat::from_rotation_arc(along, next) * across;
        across = (across - next * across.dot(next)).normalize();
        // The high side turns to where it should face, all along.
        if let Some((from, v)) = facing {
            let to = if from { at(i) - v } else { v };
            let to = to.normalize_or_zero();
            let high = to - next * to.dot(next);
            if high.length() > 0.02 {
                across = high.normalize().cross(next);
            }
        }
        along = next;
        frames.push((across, next.cross(across), next));
    }
    let mut skin: Vec<Row> = Vec::new();
    let round = (n / 4).max(2);
    let slope = |i: usize, j: usize| {
        let run = at(i).distance(at(j)).max(1e-9);
        (rows[i][3].max(rows[i][4]) - rows[j][3].max(rows[j][4])) / run
    };
    // A ball closes an end that has a radius.
    let ball = |skin: &mut Vec<Row>, end: usize, sign: f32| {
        let r = vec2(rows[end][3], rows[end][4]);
        let depth = r.min_element();
        for k in 0..round {
            let turn = |k: usize| (FRAC_PI_2 * k as f32 / round as f32).sin_cos();
            // From the pole to the rim at the start, back again at the end.
            let (radii, out) = if sign < 0. {
                turn(k)
            } else {
                let (s, c) = turn(k + 1);
                (c, s)
            };
            let tip = radii < 1e-6;
            skin.push(Row {
                center: at(end) + frames[end].2 * (sign * out * depth),
                radii: if tip { Vec2::ZERO } else { r * radii },
                frame: frames[end],
                lean: sign * out / radii.max(1e-6),
            });
        }
    };
    if rows[0][3] > 0. {
        ball(&mut skin, 0, -1.);
    }
    for i in 0..count {
        skin.push(Row {
            center: at(i),
            radii: vec2(rows[i][3], rows[i][4]),
            frame: frames[i],
            lean: slope(i.saturating_sub(1), (i + 1).min(count - 1)),
        });
    }
    if rows[count - 1][3] > 0. {
        ball(&mut skin, count - 1, 1.);
    }
    budget(skin.len(), n)?;
    // Too thick for a bend: narrow it there until it fits.
    for _ in 0..40 {
        let (m, starts) = wrap(&skin, n);
        let bad = folded(&m);
        if bad.is_empty() {
            return Ok(m);
        }
        let mut rows = std::collections::BTreeSet::new();
        for f in bad {
            let row = starts.partition_point(|&s| s <= m.indices[3 * f] as usize);
            rows.extend([row.saturating_sub(2), row - 1, row.min(skin.len() - 1)]);
        }
        for row in rows {
            skin[row].radii *= 0.88;
        }
    }
    Err("limb bends too tightly for its thickness, move the points apart".into())
}
/// Close rows into one skin. Also returns where each row starts.
fn wrap(skin: &[Row], n: usize) -> (Mesh, Vec<usize>) {
    let dirs = directions(n);
    let mut spots: Vec<Vec<Vec3>> = skin
        .iter()
        .map(|r| {
            let (x, y, _) = r.frame;
            (dirs.iter().take(n))
                .map(|d| r.center + x * (d.x * r.radii.x) + y * (d.y * r.radii.y))
                .collect()
        })
        .collect();
    // On the inside of a tight bend the rows would cross. Gather them there.
    let mut gathered = vec![false; skin.len() + 2];
    for i in 1..skin.len() {
        let step = skin[i].center.distance(skin[i - 1].center);
        let way = (skin[i].frame.2 + skin[i - 1].frame.2).normalize_or(skin[i].frame.2);
        for j in 0..n {
            let run = (spots[i][j] - spots[i - 1][j]).dot(way);
            let least = step * 0.04;
            if run < least && skin[i].radii != Vec2::ZERO && skin[i - 1].radii != Vec2::ZERO {
                spots[i][j] += way * (least - run);
                for k in [i - 1, i, i + 1] {
                    gathered[k] |= skin.get(k).is_some_and(|r| r.radii != Vec2::ZERO);
                }
            }
        }
    }
    let total: f32 = (1..skin.len())
        .map(|i| spots[i][0].distance(spots[i - 1][0]))
        .sum();
    let mut m = buffers(skin.len() * (n + 1), 2 * skin.len() * n);
    let (mut before, mut done) = (0, 0.);
    let mut starts = Vec::with_capacity(skin.len());
    let end = skin.len() - 1;
    for (i, r) in skin.iter().enumerate() {
        if i > 0 {
            done += spots[i][0].distance(spots[i - 1][0]);
        }
        let start = m.positions.len() as u32;
        starts.push(start as usize);
        let tip = r.radii == Vec2::ZERO;
        let (x, y, z) = r.frame;
        for (j, d) in dirs.iter().take(n + 1 - usize::from(tip)).enumerate() {
            let normal = if tip {
                if i == 0 { -z } else { z }
            } else {
                let flat = vec2(d.x / r.radii.x, d.y / r.radii.y).normalize();
                (x * flat.x + y * flat.y + z * r.lean).normalize()
            };
            let u = (j as f32 + if tip { 0.5 } else { 0. }) / n as f32;
            vertex(&mut m, spots[i][j % n], normal, vec2(u, done / total));
        }
        if i > 0 {
            connect(
                &mut m,
                before,
                start,
                n,
                i == 1 && skin[0].radii == Vec2::ZERO,
                i == end,
            );
        }
        before = start;
    }
    // Where rows were gathered the skin itself says which way is out.
    if gathered.contains(&true) {
        let key = |p: [f32; 3]| p.map(f32::to_bits);
        let mut out: std::collections::HashMap<[u32; 3], Vec3> = Default::default();
        for t in m.indices.as_chunks::<3>().0 {
            let [a, b, c] = t.map(|i| m.positions[i as usize]);
            let (p, q, r) = (Vec3::from(a), Vec3::from(b), Vec3::from(c));
            let n = (q - p).cross(r - p).normalize_or_zero();
            for v in [a, b, c] {
                *out.entry(key(v)).or_default() += n;
            }
        }
        for (row, _) in (starts.iter().zip(&gathered)).filter(|(_, g)| **g) {
            for i in *row..*row + n + 1 {
                let old = Vec3::from(m.normals[i]);
                m.normals[i] = out[&key(m.positions[i])].normalize_or(old).into();
            }
        }
    }
    (m, starts)
}

/// A curved solid skin through rows of points, like cloth, a wing or a panel.
pub(super) fn sheet(thickness: f32, rows: &[&str]) -> Result<Mesh, String> {
    let mut rows = rows
        .iter()
        .map(|row| {
            let points = (row.split('/').map(tuple::<3>)).collect::<Result<Vec<_>, _>>()?;
            if points.len() < 2 {
                return Err("sheet rows are x,y,z/x,y,z/... with 2 or more points".to_owned());
            }
            Ok(points)
        })
        .collect::<Result<Vec<_>, _>>()?;
    // Shorter rows get more points along the way they already take.
    let most = rows.iter().map(Vec::len).max().unwrap_or(2);
    for row in rows.iter_mut().filter(|r| r.len() < most) {
        let last = (row.len() - 1) as f32;
        *row = (0..most)
            .map(|i| {
                let t = i as f32 / (most - 1) as f32 * last;
                let k = (t as usize).min(row.len() - 2);
                let [a, b] = [row[k], row[k + 1]].map(Vec3::from_array);
                a.lerp(b, t - k as f32).to_array()
            })
            .collect();
    }
    let flat = rows.iter().flatten().map(|p| Vec3::from_array(*p));
    let (lo, hi) = flat.fold((Vec3::MAX, Vec3::MIN), |(l, h), p| (l.min(p), h.max(p)));
    let extent = (hi - lo).length();
    let slack = extent * 0.0025;
    // One shared set of steps per span keeps the rows matched.
    let spread = |lines: &[Curve<3>]| -> Vec<(usize, f32)> {
        let mut out = Vec::new();
        for span in 0..lines[0].points.len() - 1 {
            let moving = |c: &&Curve<3>| c.spans().any(|s| s == span);
            let steps = (lines.iter().filter(moving))
                .map(|c| c.steps(span, slack, 16))
                .max();
            for i in 0..steps.unwrap_or(0) {
                out.push((span, i as f32 / steps.unwrap() as f32));
            }
        }
        out.push((lines[0].points.len() - 2, 1.));
        out
    };
    let place = |c: &Curve<3>, (span, t): (usize, f32)| {
        // A fan starts all rows in one point, which has no curve of its own.
        if c.points[span] == c.points[span + 1] {
            c.points[span]
        } else if t == 1. {
            c.points[span + 1]
        } else {
            c.at(span, t)
        }
    };
    let long: Vec<Curve<3>> = rows.into_iter().map(|points| Curve { points }).collect();
    let us = spread(&long);
    let wide: Vec<Curve<3>> = us
        .iter()
        .map(|&u| Curve {
            points: long.iter().map(|c| place(c, u)).collect(),
        })
        .collect();
    let vs = spread(&wide);
    let (w, h) = (us.len(), vs.len());
    budget(w, 2 * h)?;
    if w < 2 || h < 2 {
        return Err("sheet needs rows at different places".into());
    }
    let grid: Vec<Vec3> = (vs.iter())
        .flat_map(|&v| wide.iter().map(move |c| Vec3::from_array(place(c, v))))
        .collect();
    // Points that meet move together, or a fan would tear at its center.
    let near = extent * 1e-5;
    let mut home: Vec<usize> = (0..grid.len()).collect();
    for j in 0..h {
        for i in 0..w {
            let k = j * w + i;
            for q in [(i > 0).then(|| k - 1), (j > 0).then(|| k - w)]
                .into_iter()
                .flatten()
            {
                if grid[k].distance(grid[q]) <= near {
                    home[k] = home[q];
                }
            }
        }
    }
    let mut up = vec![Vec3::ZERO; grid.len()];
    let mut faces = Vec::with_capacity(2 * w * h);
    for j in 0..h - 1 {
        for i in 0..w - 1 {
            let k = j * w + i;
            for t in [[k, k + 1, k + w + 1], [k, k + w + 1, k + w]] {
                let [a, b, c] = t.map(|i| home[i]);
                if a == b || b == c || c == a {
                    continue;
                }
                let n = (grid[b] - grid[a]).cross(grid[c] - grid[a]);
                for q in [a, b, c] {
                    up[q] += n;
                }
                faces.push(t);
            }
        }
    }
    let up: Vec<Vec3> = (home.iter())
        .map(|&q| up[q].normalize_or(Vec3::Z))
        .collect();
    let point = |k: usize, side: f32| grid[home[k]] + up[k] * (thickness * 0.5 * side);
    let mut m = buffers(2 * w * h + 8 * (w + h), 2 * faces.len() + 4 * (w + h));
    let frac = |k: usize| {
        vec2(
            (k % w) as f32 / (w - 1) as f32,
            (k / w) as f32 / (h - 1) as f32,
        )
    };
    for side in [1f32, -1.] {
        let base = m.positions.len() as u32;
        for (k, up) in up.iter().enumerate() {
            let f = frac(k);
            let f = if side > 0. { f } else { vec2(1. - f.x, f.y) };
            let uv = vec2(
                (f.x + if side > 0. { 0. } else { 1.02 }) * 0.495,
                f.y * 0.94,
            );
            vertex(&mut m, point(k, side), *up * side, uv);
        }
        for t in &faces {
            let [a, b, c] = t.map(|i| base + i as u32);
            m.indices
                .extend(if side > 0. { [a, b, c] } else { [a, c, b] });
        }
    }
    let edges: [Vec<usize>; 4] = [
        (0..w).collect(),
        (0..h).map(|j| j * w + w - 1).collect(),
        (0..w).rev().map(|i| (h - 1) * w + i).collect(),
        (0..h).rev().map(|j| j * w).collect(),
    ];
    for (band, edge) in edges.iter().enumerate() {
        let steps = (edge.len() - 1) as f32;
        for (i, e) in edge.windows(2).enumerate() {
            let (a, b) = (e[0], e[1]);
            if home[a] == home[b] {
                continue;
            }
            let corners = [point(a, -1.), point(b, -1.), point(b, 1.), point(a, 1.)];
            let out = (corners[1] - corners[0]).cross(corners[3] - corners[0]);
            let out = (out + (corners[2] - corners[1]).cross(corners[3] - corners[2]))
                .normalize_or(Vec3::Z);
            let low = 0.945 + band as f32 * 0.0135;
            let uv = |x: f32, y: f32| vec2((i as f32 + x) / steps, low + y * 0.012);
            let ids = [
                vertex(&mut m, corners[0], out, uv(0., 0.)),
                vertex(&mut m, corners[1], out, uv(1., 0.)),
                vertex(&mut m, corners[2], out, uv(1., 1.)),
                vertex(&mut m, corners[3], out, uv(0., 1.)),
            ];
            quad(&mut m, ids[0], ids[1], ids[2], ids[3]);
        }
    }
    // A crease sharper than smooth shading can show gets hard edges.
    for f in folded(&m) {
        let t: [u32; 3] = m.indices[3 * f..3 * f + 3].try_into().unwrap();
        let [a, b, c] = t.map(|i| Vec3::from(m.positions[i as usize]));
        let flat = (b - a).cross(c - a).normalize_or(Vec3::Z);
        for (k, i) in t.into_iter().enumerate() {
            let i = i as usize;
            m.indices[3 * f + k] = m.positions.len() as u32;
            m.positions.push(m.positions[i]);
            m.uvs.push(m.uvs[i]);
            m.normals.push(flat.into());
        }
    }
    // Drop corners that no face of a fan uses.
    let mut place = vec![u32::MAX; m.positions.len()];
    let mut out = buffers(m.positions.len(), m.indices.len() / 3);
    for i in &m.indices {
        let i = *i as usize;
        if place[i] == u32::MAX {
            place[i] = out.positions.len() as u32;
            out.positions.push(m.positions[i]);
            out.normals.push(m.normals[i]);
            out.uvs.push(m.uvs[i]);
        }
        out.indices.push(place[i]);
    }
    Ok(out)
}

/// More points on a curve through these. A closed one ends before its start.
fn dense(points: &[Vec3], closed: bool, slack: f32) -> Vec<Vec3> {
    let n = points.len();
    let mut p: Vec<[f32; 3]> = points.iter().map(|p| p.to_array()).collect();
    let spans = if closed {
        let (a, b, z) = (p[0], p[1], p[n - 1]);
        p.insert(0, z);
        p.extend([a, b]);
        1..n + 1
    } else {
        0..n - 1
    };
    let last = points[n - 1];
    let curve = Curve { points: p };
    let mut out = vec![];
    for span in spans.filter(|&i| curve.points[i] != curve.points[i + 1]) {
        let steps = curve.steps(span, slack, 16);
        out.extend((0..steps).map(|i| Vec3::from(curve.at(span, i as f32 / steps as f32))));
    }
    if !closed {
        out.push(last);
    }
    out
}
fn reach(points: impl Iterator<Item = Vec3>) -> f32 {
    let (lo, hi) = points.fold((Vec3::MAX, Vec3::MIN), |(l, h), p| (l.min(p), h.max(p)));
    (hi - lo).length()
}
/// How far straight edges may cut a corner, as a share of the whole shape.
const SLACK: f32 = 0.0012;

/// An outline or a path as a curve through its points, closed when it ends
/// where it starts or `closed` says so.
pub(super) fn path(points: &[Vec3], closed: bool) -> Result<Vec<Vec3>, String> {
    let ring = points.len() > 3 && points[0] == points[points.len() - 1];
    let points = &points[..points.len() - usize::from(ring)];
    if points.len() < 2 || (closed && points.len() < 3) {
        return Err("a smooth curve needs more points".into());
    }
    let mut out = dense(
        points,
        ring || closed,
        SLACK * reach(points.iter().copied()),
    );
    if out.len() < 2 {
        return Err("a smooth curve needs points at different places".into());
    }
    if ring && !closed {
        out.push(out[0]);
    }
    Ok(out)
}
/// The outline of a lathe: radius, z. It meets the axis level, as a dome does.
pub(super) fn turned(points: &[Vec2]) -> Result<Vec<Vec2>, String> {
    let mut p: Vec<Vec3> = points.iter().map(|p| p.extend(0.)).collect();
    if p.len() < 3 {
        return Err("a smooth outline needs 3 or more points".into());
    }
    let ring = p[0] == p[p.len() - 1];
    let mirror = |p: Vec3| vec3(-p.x, p.y, 0.);
    let end = p.len() - 1;
    let tips = (
        !ring && p[0].x == 0. && p[0] != p[1],
        !ring && p[end].x == 0. && p[end] != p[end - 1],
    );
    if tips.1 {
        p.push(mirror(p[end - 1]));
    }
    if tips.0 {
        p.insert(0, mirror(p[1]));
    }
    let size = reach(points.iter().map(|p| p.extend(0.)));
    let (first, last) = (points[0], points[end]);
    let mut out: Vec<Vec2> = if ring {
        path(&p, false)?
    } else {
        dense(&p, false, SLACK * size)
    }
    .into_iter()
    .map(|p| p.truncate())
    .collect();
    // Only what lies between the given ends counts.
    if tips.0 {
        let at = out.iter().position(|p| *p == first).unwrap_or(0);
        out.drain(..at);
    }
    if tips.1 {
        let at = out.iter().rposition(|p| *p == last);
        out.truncate(at.map_or(out.len(), |i| i + 1));
    }
    let thin = 1e-3 * size;
    let count = out.len();
    for (i, p) in out.iter_mut().enumerate() {
        if i > 0 && i + 1 < count {
            p.x = p.x.max(thin);
        }
    }
    Ok(out)
}

/// A body through matched rings, curved around them and from one to the next.
pub(super) fn body(rings: Vec<(f32, Vec<Vec2>)>) -> Result<Mesh, String> {
    let n = rings[0].1.len();
    if rings.len() < 2 || !(3..=128).contains(&n) {
        return Err("loft requires 2 or more rings of 3..128 points, z:x,y:x,y:x,y".into());
    }
    if rings.windows(2).any(|r| r[0].0 >= r[1].0) || rings.iter().any(|r| r.1.len() != n) {
        return Err("loft needs ascending z and equal vertex counts".into());
    }
    let mut lines: Vec<Vec<Vec3>> = (rings.iter())
        .map(|(z, ring)| ring.iter().map(|p| p.extend(*z)).collect())
        .collect();
    let slack = 1.6 * SLACK * reach(lines.iter().flatten().copied());
    let mut turns = None;
    for (i, line) in lines.iter().enumerate() {
        let flat: Vec<Vec2> = (dense(line, true, slack).iter())
            .map(|p| p.truncate())
            .collect();
        let area = match simple(&flat) {
            Some(area) => area,
            None => validate_polygon(&flat, &format!("loft ring {}", i + 1))?,
        };
        if *turns.get_or_insert(area > 0.) != (area > 0.) {
            return Err("loft rings must share a winding".into());
        }
    }
    if turns == Some(false) {
        lines.iter_mut().for_each(|l| l[1..].reverse());
    }
    let wrap = |l: &[Vec3]| Curve {
        points: (0..n + 3).map(|i| l[(i + n - 1) % n].to_array()).collect(),
    };
    let around: Vec<Curve<3>> = lines.iter().map(|l| wrap(l)).collect();
    // One shared set of steps per span keeps the rings matched.
    let spread = |curves: &[Curve<3>], spans: std::ops::Range<usize>| {
        let mut out: Vec<(usize, f32)> = vec![];
        for span in spans {
            let moving = |c: &&Curve<3>| c.points[span] != c.points[span + 1];
            let steps = curves.iter().filter(moving);
            let steps = steps.map(|c| c.steps(span, slack, 16)).max().unwrap_or(0);
            out.extend((0..steps).map(|i| (span, i as f32 / steps as f32)));
        }
        out
    };
    let place = |c: &Curve<3>, (span, t): (usize, f32)| {
        if t == 0. || c.points[span] == c.points[span + 1] {
            c.points[span]
        } else if t == 1. {
            c.points[span + 1]
        } else {
            c.at(span, t)
        }
    };
    let us = spread(&around, 1..n + 1);
    let up: Vec<Curve<3>> = (us.iter())
        .map(|&u| Curve {
            points: around.iter().map(|c| place(c, u)).collect(),
        })
        .collect();
    let mut vs = spread(&up, 0..lines.len() - 1);
    vs.push((lines.len() - 2, 1.));
    let (w, h) = (us.len(), vs.len());
    budget(w, h)?;
    let grid: Vec<Vec3> = (vs.iter())
        .flat_map(|&v| up.iter().map(move |c| Vec3::from(place(c, v))))
        .collect();
    let mut m = buffers((w + 1) * h + 2 * w, 2 * w * h);
    for j in 0..h {
        for i in 0..=w {
            let p = grid[j * w + i % w];
            let side = grid[j * w + (i + 1) % w] - grid[j * w + (i + w - 1) % w];
            let rise = grid[(j + 1).min(h - 1) * w + i % w] - grid[j.saturating_sub(1) * w + i % w];
            let out = side.cross(rise).normalize_or(Vec3::Z);
            let v = 0.75 * j as f32 / (h - 1) as f32;
            vertex(&mut m, p, out, vec2(i as f32 / w as f32, v));
        }
    }
    let row = w as u32 + 1;
    for j in 0..h as u32 - 1 {
        for i in 0..w as u32 {
            let k = j * row + i;
            for t in [[k, k + 1, k + row + 1], [k, k + row + 1, k + row]] {
                let [a, b, c] = t.map(|i| m.positions[i as usize]);
                if a != b && b != c && c != a {
                    m.indices.extend(t);
                }
            }
        }
    }
    for (j, sign) in [(0, -1.), (h - 1, 1.)] {
        let ring: Vec<Vec2> = grid[j * w..(j + 1) * w]
            .iter()
            .map(|p| p.truncate())
            .collect();
        let lo = ring.iter().copied().reduce(Vec2::min).unwrap();
        let hi = ring.iter().copied().reduce(Vec2::max).unwrap();
        let base = m.positions.len() as u32;
        for (i, p) in ring.iter().enumerate() {
            let f = (*p - lo) / (hi - lo);
            let uv = vec2((1. + sign * f.x) * 0.5, 0.75 + 0.25 * f.y);
            vertex(&mut m, grid[j * w + i], Vec3::Z * sign, uv);
        }
        for t in triangulate(&ring)?.as_chunks::<3>().0 {
            let [a, b, c] = t.map(|i| base + i as u32);
            m.indices
                .extend(if sign > 0. { [a, b, c] } else { [a, c, b] });
        }
    }
    Ok(m)
}

//! Collision made of plain blocks, the shape every game engine is fastest and
//! most exact with. Walls keep their doorways: a mesh is cut along its own
//! faces into cells, and full cells grow together again.
use super::collide::{self, Hull};
use super::*;
use glam::{Mat3, Quat, vec3};

pub(super) type Tri = [Vec3; 3];
#[derive(Clone, Debug)]
pub(super) struct Block {
    pub center: Vec3,
    pub turn: Quat,
    pub size: Vec3,
    /// It lies inside of what is seen, so it may be there for cameras too.
    pub inside: bool,
}
const SKIN: f32 = 0.008;
/// Steps of the grid along one side at most.
const STEPS: usize = 56;

fn area(t: &Tri) -> f32 {
    0.5 * (t[1] - t[0]).cross(t[2] - t[0]).length()
}
pub(super) fn bounds(tris: &[Tri]) -> (Vec3, Vec3) {
    tris.iter()
        .flatten()
        .fold((Vec3::MAX, Vec3::MIN), |a, p| (a.0.min(*p), a.1.max(*p)))
}
fn volume(tris: &[Tri]) -> f32 {
    let o = bounds(tris).0;
    let one = |t: &Tri| (t[0] - o).dot((t[1] - o).cross(t[2] - o)) / 6.;
    tris.iter().map(one).sum()
}
/// Where the faces of a mesh lie along one axis, with more steps where it is
/// round or sloped.
fn cuts(tris: &[Tri], axis: usize, lo: f32, hi: f32) -> Vec<f32> {
    let mut flat: Vec<(f32, f32)> = vec![];
    let mut slope: Option<(f32, f32)> = None;
    for t in tris {
        let n = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero().abs();
        let at = t.map(|p| p[axis]);
        let (a, b) = (at[0].min(at[1]).min(at[2]), at[0].max(at[1]).max(at[2]));
        if n[axis] > 0.999 {
            flat.push((0.5 * (a + b), area(t)));
        } else if n.max_element() < 0.999 && n[axis] > 0.02 && b - a > 0.06 {
            slope = Some(slope.map_or((a, b), |s| (s.0.min(a), s.1.max(b))));
        }
    }
    flat.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut list = vec![lo, hi];
    // Faces next to each other are one, the widest stands for them.
    let mut i = 0;
    while i < flat.len() {
        let mut j = i;
        while j + 1 < flat.len() && flat[j + 1].0 - flat[i].0 < 0.035 {
            j += 1;
        }
        let sum: f32 = flat[i..=j].iter().map(|f| f.1).sum();
        if sum > 0.004 {
            let best = flat[i..=j].iter().max_by(|a, b| a.1.total_cmp(&b.1));
            list.push(best.unwrap().0);
        }
        i = j + 1;
    }
    if let Some((a, b)) = slope {
        let n = ((b - a) / 0.25).ceil().clamp(1., 24.) as usize;
        list.extend((0..=n).map(|k| a + (b - a) * k as f32 / n as f32));
    }
    list.sort_by(f32::total_cmp);
    list.dedup_by(|a, b| *a - *b < 0.02);
    while list.len() > STEPS {
        let k = (1..list.len() - 1)
            .min_by(|&a, &b| (list[a + 1] - list[a - 1]).total_cmp(&(list[b + 1] - list[b - 1])));
        list.remove(k.unwrap());
    }
    list
}
/// Spans of solid matter on a line straight up, empty where the mesh is open.
fn column(tris: &[Tri], x: f32, y: f32) -> Option<Vec<(f32, f32)>> {
    let mut hits: Vec<(f32, i32)> = vec![];
    for [a, b, c] in tris {
        let (ax, ay, bx, by, cx, cy) = (a.x - x, a.y - y, b.x - x, b.y - y, c.x - x, c.y - y);
        let (u, v, w) = (bx * cy - by * cx, cx * ay - cy * ax, ax * by - ay * bx);
        let all = u + v + w;
        if all.abs() < 1e-12 || !(u >= 0. && v >= 0. && w >= 0. || u <= 0. && v <= 0. && w <= 0.) {
            continue;
        }
        hits.push((
            (u * a.z + v * b.z + w * c.z) / all,
            if all < 0. { 1 } else { -1 },
        ));
    }
    hits.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut depth, mut from, mut out) = (0, 0., vec![]);
    for (z, step) in hits {
        if depth <= 0 && depth + step > 0 {
            from = z;
        }
        if depth > 0 && depth + step <= 0 {
            out.push((from, z));
        }
        depth += step;
    }
    (depth == 0).then_some(out)
}
/// Upright blocks that fill a closed mesh from the inside.
fn cells(tris: &[Tri]) -> Option<Vec<(Vec3, Vec3)>> {
    if tris.len() > 6000 {
        return None;
    }
    let (lo, hi) = bounds(tris);
    let g: [Vec<f32>; 3] = std::array::from_fn(|k| cuts(tris, k, lo[k], hi[k]));
    let n = [0, 1, 2].map(|k| g[k].len() - 1);
    if n.contains(&0) {
        return None;
    }
    let mut open = 0;
    let mut full = vec![false; n[0] * n[1] * n[2]];
    for j in 0..n[1] {
        for i in 0..n[0] {
            let (x, y) = ([g[0][i], g[0][i + 1]], [g[1][j], g[1][j + 1]]);
            let e = |s: [f32; 2]| (0.2 * (s[1] - s[0])).min(0.013);
            let (ex, ey) = (e(x), e(y));
            // A shade off the middle, where faces like to meet.
            let mid = |s: [f32; 2]| s[0] + 0.4871 * (s[1] - s[0]);
            let spots = [
                (x[0] + ex, y[0] + ey * 1.07),
                (x[1] - ex * 1.03, y[0] + ey),
                (x[0] + ex * 1.05, y[1] - ey),
                (x[1] - ex, y[1] - ey * 1.09),
                (mid(x), mid(y)),
            ];
            let spans: Vec<_> = spots.iter().map(|p| column(tris, p.0, p.1)).collect();
            open += spans.iter().filter(|s| s.is_none()).count();
            for k in 0..n[2] {
                let (a, b) = (g[2][k], g[2][k + 1]);
                let e = (0.2 * (b - a)).min(0.013);
                full[(k * n[1] + j) * n[0] + i] = spans.iter().all(|s| {
                    s.as_ref()
                        .is_some_and(|s| s.iter().any(|s| s.0 <= a + e && s.1 >= b - e))
                });
            }
        }
    }
    if open * 10 > n[0] * n[1] * 5 {
        return None;
    }
    // Grow blocks along the axes in every order, the fewest win.
    let grow = |order: [usize; 3]| {
        let mut left = full.clone();
        let at = |c: [usize; 3]| (c[2] * n[1] + c[1]) * n[0] + c[0];
        let mut out = vec![];
        for start in 0..left.len() {
            if !left[start] {
                continue;
            }
            let from = [start % n[0], start / n[0] % n[1], start / n[0] / n[1]];
            let mut to = from;
            for axis in order {
                while to[axis] + 1 < n[axis] {
                    let (mut a, mut b) = (from, to);
                    (a[axis], b[axis]) = (to[axis] + 1, to[axis] + 1);
                    let all = (a[2]..=b[2])
                        .all(|z| (a[1]..=b[1]).all(|y| (a[0]..=b[0]).all(|x| left[at([x, y, z])])));
                    if !all {
                        break;
                    }
                    to[axis] += 1;
                }
            }
            for z in from[2]..=to[2] {
                for y in from[1]..=to[1] {
                    for x in from[0]..=to[0] {
                        left[at([x, y, z])] = false;
                    }
                }
            }
            let corner =
                |c: [usize; 3], up: usize| vec3(g[0][c[0] + up], g[1][c[1] + up], g[2][c[2] + up]);
            out.push((corner(from, 0), corner(to, 1)));
        }
        out
    };
    [
        [0, 1, 2],
        [1, 0, 2],
        [2, 0, 1],
        [2, 1, 0],
        [0, 2, 1],
        [1, 2, 0],
    ]
    .map(grow)
    .into_iter()
    .min_by_key(Vec::len)
}
/// The smallest box around points, one side flush with a face of their hull.
pub(super) fn wrap(hull: &Hull) -> Block {
    let points: Vec<Vec3> = hull.points.iter().map(|p| p.as_vec3()).collect();
    let mut best: Option<(f32, Block)> = None;
    let mut attempt = |x: Vec3, z: Vec3, bonus: f32| {
        let m = Mat3::from_cols(x, z.cross(x), z);
        let (lo, hi) = points.iter().fold((Vec3::MAX, Vec3::MIN), |a, p| {
            let q = m.transpose() * *p;
            (a.0.min(q), a.1.max(q))
        });
        let size = (hi - lo).max(Vec3::splat(0.02));
        let cost = size.element_product() * bonus;
        if best.as_ref().is_none_or(|b| cost < b.0) {
            let block = Block {
                center: m * (0.5 * (lo + hi)),
                turn: Quat::from_mat3(&m),
                size,
                inside: false,
            };
            best = Some((cost, block));
        }
    };
    // Upright wins when it is about as good.
    attempt(Vec3::X, Vec3::Z, 0.97);
    for f in hull.faces.iter().take(160) {
        let [a, b, c] = f.map(|k| points[k]);
        let Some(z) = (b - a).cross(c - a).try_normalize() else {
            continue;
        };
        for e in [b - a, c - b, a - c] {
            if let Some(x) = (e - z * e.dot(z)).try_normalize() {
                attempt(x, z, 1.);
            }
        }
    }
    best.unwrap().1
}
/// Parts of a mesh that touch or nearly touch.
pub(super) fn clusters(tris: &[Tri], gap: f32) -> Vec<Vec<Tri>> {
    let (lo, hi) = bounds(tris);
    let cell = gap.max((hi - lo).max_element() / 400.);
    let key = |p: Vec3| ((p - lo) / cell).floor().as_ivec3();
    let mut spot = HashMap::<glam::IVec3, usize>::new();
    let mut root: Vec<usize> = (0..tris.len()).collect();
    fn find(root: &mut [usize], mut i: usize) -> usize {
        while root[i] != i {
            root[i] = root[root[i]];
            i = root[i];
        }
        i
    }
    for (i, t) in tris.iter().enumerate() {
        let long = (t[1] - t[0])
            .length()
            .max((t[2] - t[0]).length())
            .max((t[2] - t[1]).length());
        let n = ((long / cell).ceil() as usize).clamp(1, 64);
        for a in 0..=n {
            for b in 0..=n - a {
                let p = t[0] + ((t[1] - t[0]) * a as f32 + (t[2] - t[0]) * b as f32) / n as f32;
                let k = key(p);
                let j = *spot.entry(k).or_insert(i);
                let (x, y) = (find(&mut root, i), find(&mut root, j));
                root[x.max(y)] = x.min(y);
            }
        }
    }
    let known: Vec<(glam::IVec3, usize)> = spot.iter().map(|(k, v)| (*k, *v)).collect();
    for (k, i) in known {
        for step in [glam::IVec3::X, glam::IVec3::Y, glam::IVec3::Z] {
            if let Some(&j) = spot.get(&(k + step)) {
                let (x, y) = (find(&mut root, i), find(&mut root, j));
                root[x.max(y)] = x.min(y);
            }
        }
    }
    let mut out = BTreeMap::<usize, Vec<Tri>>::new();
    for (i, t) in tris.iter().enumerate() {
        let r = find(&mut root, i);
        out.entry(r).or_default().push(*t);
    }
    out.into_values().collect()
}
/// Blocks for one closed part, such as a wall with openings, a post or steps.
pub(super) fn blocks(tris: &[Tri]) -> Vec<Block> {
    let Some(hull) = Hull::around(tris, 0.002) else {
        return vec![];
    };
    let whole = wrap(&hull);
    let (own, tight) = (volume(tris), hull.volume() as f32);
    let bulk = whole.size.element_product();
    if own > 0.86 * tight && tight > 0.72 * bulk {
        return vec![Block {
            inside: tight > 0.96 * bulk,
            size: (whole.size - 2. * SKIN).max(Vec3::splat(0.02)),
            ..whole
        }];
    }
    match cells(tris) {
        Some(list) if !list.is_empty() => list
            .into_iter()
            .map(|(a, b)| Block {
                center: 0.5 * (a + b),
                turn: Quat::IDENTITY,
                size: b - a - 2. * SKIN,
                inside: true,
            })
            .filter(|b| b.size.min_element() > 0.02 && b.size.element_product() > 0.001)
            .collect(),
        _ => collide::hulls(&soup(tris), glam::Mat4::IDENTITY, 6, false)
            .iter()
            .map(wrap)
            .collect(),
    }
}
/// The part of a tree that stops a player.
pub(super) fn stem(tris: &[Tri]) -> Vec<Block> {
    collide::hulls(&soup(tris), glam::Mat4::IDENTITY, 3, true)
        .iter()
        .map(wrap)
        .collect()
}
fn soup(tris: &[Tri]) -> Mesh {
    let positions: Vec<[f32; 3]> = tris.iter().flatten().map(|p| (*p).into()).collect();
    let n = positions.len();
    Mesh {
        positions,
        normals: vec![[0., 0., 1.]; n],
        uvs: vec![[0.; 2]; n],
        indices: (0..n as u32).collect(),
    }
}
/// How a single lump is best described: its hull, or all of its hollows.
pub(super) fn plump(tris: &[Tri]) -> bool {
    Hull::around(tris, 0.004).is_some_and(|h| volume(tris) > 0.62 * h.volume() as f32)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn cube(lo: Vec3, hi: Vec3, out: &mut Vec<Tri>, flip: bool) {
        let c = |i: usize| {
            Vec3::from_array(std::array::from_fn(|k| {
                if i >> k & 1 == 1 { hi[k] } else { lo[k] }
            }))
        };
        for q in [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ] {
            for t in [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] {
                let t = t.map(c);
                out.push(if flip { [t[0], t[2], t[1]] } else { t });
            }
        }
    }
    fn holds(b: &Block, p: Vec3) -> bool {
        let q = b.turn.inverse() * (p - b.center);
        q.abs().cmplt(0.5 * b.size).all()
    }
    #[test]
    fn rooms_stay_hollow_and_posts_are_one_block() {
        let mut room = vec![];
        cube(Vec3::ZERO, vec3(6., 5., 3.), &mut room, false);
        cube(vec3(0.3, 0.3, 0.2), vec3(5.7, 4.7, 2.8), &mut room, true);
        let list = blocks(&room);
        assert!((5..=8).contains(&list.len()), "{}", list.len());
        let hit = |p: Vec3| list.iter().any(|b| holds(b, p));
        assert!(!hit(vec3(3., 2.5, 1.5)) && !hit(vec3(0.4, 0.4, 0.3)));
        assert!(hit(vec3(0.15, 2.5, 1.5)) && hit(vec3(3., 2.5, 2.9)) && hit(vec3(3., 2.5, 0.1)));
        assert!(list.iter().all(|b| b.inside));
        let mut post = vec![];
        cube(vec3(-0.1, -0.1, 0.), vec3(0.1, 0.1, 3.), &mut post, false);
        let turn = Quat::from_rotation_z(0.4) * Quat::from_rotation_x(0.3);
        let post: Vec<Tri> = post.iter().map(|t| t.map(|p| turn * p)).collect();
        let one = blocks(&post);
        assert_eq!(one.len(), 1);
        let mut size = one[0].size.to_array();
        size.sort_by(f32::total_cmp);
        assert!(
            (size[2] - 3.).abs() < 0.03 && (size[0] - 0.2).abs() < 0.03,
            "{size:?}"
        );
    }
}

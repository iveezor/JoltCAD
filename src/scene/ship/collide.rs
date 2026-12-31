//! Shapes for physics: a handful of convex hulls that follow the form. A mesh
//! is cut where that takes the most empty space out of its hulls.
use super::*;
use glam::{DVec3, dvec3};

type Tri = [Vec3; 3];
#[derive(Clone)]
pub(super) struct Hull {
    pub points: Vec<DVec3>,
    pub faces: Vec<[usize; 3]>,
}
/// The axes and all diagonals.
fn directions() -> impl Iterator<Item = DVec3> {
    (0..27).filter(|i| *i != 13).map(|i: i32| {
        dvec3(
            (i % 3 - 1).into(),
            (i / 3 % 3 - 1).into(),
            (i / 9 - 1).into(),
        )
    })
}
impl Hull {
    /// The convex hull, exact to a share of its size.
    pub fn around(tris: &[Tri], exact: f64) -> Option<Self> {
        let cloud: Vec<DVec3> = tris.iter().flatten().map(|p| p.as_dvec3()).collect();
        let farthest = |ways: &[DVec3]| {
            let mut best = vec![(f64::MIN, DVec3::ZERO); ways.len()];
            for p in &cloud {
                for (b, d) in best.iter_mut().zip(ways) {
                    let v = p.dot(*d);
                    if v > b.0 {
                        *b = (v, *p);
                    }
                }
            }
            best
        };
        let mut points: Vec<DVec3> = vec![];
        let ways: Vec<DVec3> = directions().collect();
        for (v, p) in farthest(&ways) {
            if v > f64::MIN && points.iter().all(|q| q.distance_squared(p) > 1e-14) {
                points.push(p);
            }
        }
        let mut hull = Self::new(points)?;
        let (lo, hi) = hull
            .points
            .iter()
            .fold((DVec3::MAX, DVec3::MIN), |a, p| (a.0.min(*p), a.1.max(*p)));
        let slack = exact * lo.distance(hi);
        // Reach for whatever still sticks out of a face.
        for _ in 0..6 {
            let planes: Vec<(DVec3, f64)> = hull
                .faces
                .iter()
                .filter_map(|f| {
                    let [a, b, c] = f.map(|k| hull.points[k]);
                    let n = (b - a).cross(c - a).try_normalize()?;
                    Some((n, n.dot(a)))
                })
                .collect();
            let ways: Vec<DVec3> = planes.iter().map(|p| p.0).collect();
            let mut more = hull.points.clone();
            for ((v, p), (_, d)) in farthest(&ways).into_iter().zip(&planes) {
                if v > d + slack && more.iter().all(|q| q.distance_squared(p) > 1e-14) {
                    more.push(p);
                }
            }
            if more.len() == hull.points.len() {
                break;
            }
            more.truncate(MOST);
            hull = Self::new(more)?;
            if hull.points.len() >= MOST * 3 / 4 {
                break;
            }
        }
        Some(hull)
    }
    fn new(mut given: Vec<DVec3>) -> Option<Self> {
        let (lo, hi) = given
            .iter()
            .fold((DVec3::MAX, DVec3::MIN), |a, p| (a.0.min(*p), a.1.max(*p)));
        let size = (hi - lo).max_element();
        let mut taken = std::collections::HashSet::new();
        given.retain(|p| taken.insert(((*p - lo) / (size * 1e-5)).round().as_i64vec3()));
        // Points in one plane have no clear order. A shift far below anything
        // visible gives them one, so that every face either sees a point or not.
        let shift = |i: usize, k: u32| {
            let h = crate::parse::mix32((i as u32).wrapping_mul(3).wrapping_add(k));
            (f64::from(h) / f64::from(u32::MAX) - 0.5) * size * 1e-6
        };
        let points: Vec<DVec3> = (0..given.len())
            .map(|i| given[i] + dvec3(shift(i, 0), shift(i, 1), shift(i, 2)))
            .collect();
        let far = |f: &dyn Fn(DVec3) -> f64| {
            (0..points.len()).max_by(|&a, &b| f(points[a]).total_cmp(&f(points[b])))
        };
        let a = 0;
        let pa = *points.first()?;
        let b = far(&|p| p.distance_squared(pa))?;
        let line = (points[b] - pa).try_normalize()?;
        let c = far(&|p| (p - pa).cross(line).length_squared())?;
        let up = (points[b] - pa).cross(points[c] - pa).try_normalize()?;
        let d = far(&|p| (p - pa).dot(up).abs())?;
        if (points[d] - pa).dot(up).abs() < size * 1e-4 {
            return None;
        }
        let mut faces = if (points[d] - pa).dot(up) > 0. {
            vec![[a, c, b], [a, b, d], [b, c, d], [c, a, d]]
        } else {
            vec![[a, b, c], [b, a, d], [c, b, d], [a, c, d]]
        };
        for i in 0..points.len() {
            if [a, b, c, d].contains(&i) {
                continue;
            }
            let sees = |f: &[usize; 3]| {
                let [x, y, z] = f.map(|k| points[k]);
                (points[i] - x).dot((y - x).cross(z - x)) > 0.
            };
            let (seen, kept): (Vec<[usize; 3]>, Vec<[usize; 3]>) =
                faces.iter().partition(|f| sees(f));
            if seen.is_empty() {
                continue;
            }
            let edges: Vec<(usize, usize)> = seen
                .iter()
                .flat_map(|f| [(f[0], f[1]), (f[1], f[2]), (f[2], f[0])])
                .collect();
            faces = kept;
            let known: std::collections::HashSet<_> = edges.iter().copied().collect();
            for &(x, y) in &edges {
                if !known.contains(&(y, x)) {
                    faces.push([x, y, i]);
                }
            }
        }
        // A point halfway along an edge makes a face without area. Leave it out.
        let idle: std::collections::HashSet<usize> = faces
            .iter()
            .filter_map(|f| {
                let far = |k: usize| given[f[(k + 1) % 3]].distance(given[f[(k + 2) % 3]]);
                let k = (0..3).max_by(|&a, &b| far(a).total_cmp(&far(b)))?;
                let [x, y, z] = f.map(|k| given[k]);
                let high = (y - x).cross(z - x).length() / far(k);
                (high < size * 1e-5).then_some(f[k])
            })
            .collect();
        if !idle.is_empty() {
            let mut k = 0..;
            given.retain(|_| !idle.contains(&k.next().unwrap()));
            return Self::new(given);
        }
        // Only the points in use.
        let mut names = HashMap::new();
        let mut used = vec![];
        for k in faces.iter_mut().flatten() {
            *k = *names.entry(*k).or_insert_with(|| {
                used.push(given[*k]);
                used.len() - 1
            });
        }
        Some(Self {
            points: used,
            faces,
        })
    }
    pub fn volume(&self) -> f64 {
        self.faces
            .iter()
            .map(|f| {
                let [a, b, c] = f.map(|k| self.points[k] - self.points[0]);
                a.dot(b.cross(c)) / 6.
            })
            .sum()
    }
    /// Flat shaded, as physics shapes are never lit.
    pub fn mesh(&self) -> Mesh {
        let mut m = Mesh::default();
        for f in &self.faces {
            let p = f.map(|k| self.points[k].as_vec3());
            let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or(Vec3::Z);
            for (p, uv) in p.iter().zip([[0., 0.], [1., 0.], [0., 1.]]) {
                m.indices.push(m.positions.len() as u32);
                m.positions.push((*p).into());
                m.normals.push(n.into());
                m.uvs.push(uv);
            }
        }
        m
    }
}
/// Both sides of a cut across an axis.
fn cut(tris: &[Tri], axis: usize, level: f32) -> [Vec<Tri>; 2] {
    let mut out = [vec![], vec![]];
    for t in tris {
        let over = t.map(|p| p[axis] >= level);
        if over == [true; 3] {
            out[1].push(*t);
        } else if over == [false; 3] {
            out[0].push(*t);
        } else {
            for (side, list) in out.iter_mut().enumerate() {
                let mut ring = vec![];
                for k in 0..3 {
                    let (a, b) = (t[k], t[(k + 1) % 3]);
                    let (ia, ib) = (over[k] == (side == 1), over[(k + 1) % 3] == (side == 1));
                    if ia {
                        ring.push(a);
                    }
                    if ia != ib {
                        ring.push(a.lerp(b, (level - a[axis]) / (b[axis] - a[axis])));
                    }
                }
                for k in 1..ring.len().saturating_sub(1) {
                    list.push([ring[0], ring[k], ring[k + 1]]);
                }
            }
        }
    }
    out
}
/// Tight enough to compare volumes.
const FINE: f64 = 0.004;
/// Points of one hull. Engines stop at 255 faces.
const MOST: usize = 96;
struct Piece {
    hull: Hull,
    /// The best cut found: space won and both halves.
    split: Option<Split>,
}
type Split = (f64, [Vec<Tri>; 2], [Option<Hull>; 2]);
impl Piece {
    fn new(tris: Vec<Tri>, hull: Hull) -> Self {
        let whole = hull.volume();
        let (lo, hi) = tris
            .iter()
            .flatten()
            .fold((Vec3::MAX, Vec3::MIN), |a, p| (a.0.min(*p), a.1.max(*p)));
        // Levels where many faces lie are the edges of legs, posts and tops.
        let tries: Vec<(usize, f32)> = (0..3)
            .flat_map(|axis| {
                let size = hi[axis] - lo[axis];
                let mut flat = [(0f32, f32::MAX, f32::MIN); 64];
                for t in &tris {
                    let n = (t[1] - t[0]).cross(t[2] - t[0]);
                    let at = (t[0][axis] + t[1][axis] + t[2][axis]) / 3.;
                    if n[axis].abs() > 0.98 * n.length() && size > 0. {
                        let k = (((at - lo[axis]) / size * 64.) as usize).min(63);
                        let e = &mut flat[k];
                        *e = (e.0 + n.length(), e.1.min(at), e.2.max(at));
                    }
                }
                let mut order: Vec<_> = flat.into_iter().filter(|e| e.0 > 0.).collect();
                order.sort_by(|a, b| b.0.total_cmp(&a.0));
                // Just past the surface, so that it stays with its own body.
                let skin = 1e-3 * size;
                let edges = order
                    .into_iter()
                    .take(8)
                    .flat_map(move |e| [e.1 - skin, e.2 + skin]);
                let even = (1..8).map(move |i| lo[axis] + size * i as f32 / 8.);
                edges
                    .chain(even)
                    .map(move |v| (axis, v))
                    .collect::<Vec<_>>()
            })
            .filter(|&(axis, v)| {
                let size = hi[axis] - lo[axis];
                v > lo[axis] + 0.01 * size && v < hi[axis] - 0.01 * size
            })
            .collect();
        let split = tries
            .par_iter()
            .filter_map(|&(axis, level)| {
                let sides = cut(&tris, axis, level);
                if sides.iter().any(Vec::is_empty) {
                    return None;
                }
                let hulls = [0, 1].map(|k| Hull::around(&sides[k], FINE));
                let left: f64 = hulls.iter().flatten().map(Hull::volume).sum();
                Some((whole - left, sides, hulls))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0));
        Self { hull, split }
    }
}
fn faces(m: &Mesh, matrix: glam::Mat4) -> Vec<Tri> {
    let p: Vec<Vec3> = m
        .positions
        .iter()
        .map(|p| matrix.transform_point3((*p).into()))
        .collect();
    let t = m.indices.as_chunks::<3>().0;
    t.iter().map(|t| t.map(|i| p[i as usize])).collect()
}
/// Ground seen from above only: one sheet, all of it facing up.
pub(super) fn is_ground(m: &Mesh, matrix: glam::Mat4) -> bool {
    let (mut up, mut all) = (0., 0.);
    for [a, b, c] in faces(m, matrix) {
        let n = (b - a).cross(c - a);
        all += n.length();
        if n.z > 0. {
            up += n.length();
        }
    }
    all > 0. && up > 0.98 * all && m.indices.len() > 60
}
/// The part of a mesh that should stop a player: all of it, but only the stem
/// of a plant.
fn firm(m: &Mesh, matrix: glam::Mat4, plant: bool) -> Vec<Tri> {
    let shells = level::Shells::new(m);
    let loose = shells.loose();
    if !loose && !plant {
        return faces(m, matrix);
    }
    let big = if loose {
        shells.part(m, false)
    } else {
        m.clone()
    };
    let list = faces(&big, matrix);
    let (lo, hi) = list
        .iter()
        .flatten()
        .fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p.z), a.1.max(p.z)));
    let shells = level::Shells::new(&big);
    let mut low = HashMap::new();
    for (f, t) in list.iter().enumerate() {
        let z = t.iter().map(|p| p.z).fold(f32::MAX, f32::min);
        let e = low.entry(shells.shell(f)).or_insert(f32::MAX);
        *e = f32::min(*e, z);
    }
    let stem = |f: usize| low[&shells.shell(f)] < lo + 0.03 * (hi - lo);
    list.iter()
        .enumerate()
        .filter(|(f, _)| stem(*f))
        .map(|(_, t)| *t)
        .collect()
}
pub(super) fn hulls(m: &Mesh, matrix: glam::Mat4, most: usize, plant: bool) -> Vec<Hull> {
    let mut tris = firm(m, matrix, plant);
    if tris.len() > 6000 {
        // Detail does not matter to a hull, its outer points do.
        let step = tris.len().div_ceil(6000);
        let outer = Hull::around(&tris, FINE);
        tris = tris.into_iter().step_by(step).collect();
        if let Some(h) = outer {
            tris.extend(
                h.points
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .map(|p| [p[0], p[1], p[2]].map(|p| p.as_vec3())),
            );
        }
    }
    let Some(whole) = Hull::around(&tris, FINE).or_else(|| Hull::around(&thick(&tris), FINE))
    else {
        return vec![];
    };
    let least = 0.006 * whole.volume();
    let mut list = vec![Piece::new(tris, whole)];
    // One cut at a time misses forms that only show after several, such as an
    // arch on posts. So cut finer than asked and join what belongs together.
    let (fine, tiny) = if most > 1 {
        (most * 3, 0.25 * least)
    } else {
        (1, least)
    };
    while list.len() < fine {
        let gain = |p: &Piece| p.split.as_ref().map_or(0., |s| s.0);
        let Some(k) = (0..list.len()).max_by(|&a, &b| gain(&list[a]).total_cmp(&gain(&list[b])))
        else {
            break;
        };
        if gain(&list[k]) < tiny {
            break;
        }
        let (_, sides, hulls) = list.swap_remove(k).split.unwrap();
        for (tris, hull) in sides.into_iter().zip(hulls) {
            if let Some(hull) = hull {
                list.push(Piece::new(tris, hull));
            }
        }
    }
    joined(list.into_iter().map(|p| p.hull).collect(), most, least)
}
/// Join hulls while there are too many, or where that adds next to nothing.
fn joined(mut list: Vec<Hull>, most: usize, least: f64) -> Vec<Hull> {
    let both = |a: &Hull, b: &Hull| {
        let points = a.points.iter().chain(&b.points).copied().collect();
        let hull = Hull::new(points)?;
        Some((hull.volume() - a.volume() - b.volume(), hull))
    };
    let mut pairs: Vec<(usize, usize, f64, Hull)> = vec![];
    let mut names: Vec<usize> = (0..list.len()).collect();
    let mut next = list.len();
    let mut fresh: Vec<(usize, usize)> = (0..list.len())
        .flat_map(|i| (0..i).map(move |j| (j, i)))
        .collect();
    loop {
        pairs.par_extend(fresh.par_iter().filter_map(|&(i, j)| {
            let (more, hull) = both(&list[i], &list[j])?;
            Some((names[i], names[j], more, hull))
        }));
        let best = (0..pairs.len()).min_by(|&a, &b| pairs[a].2.total_cmp(&pairs[b].2));
        let Some(k) = best.filter(|&k| list.len() > most || pairs[k].2 < least) else {
            return list;
        };
        let (a, b, _, hull) = pairs.swap_remove(k);
        pairs.retain(|p| ![p.0, p.1].iter().any(|n| [a, b].contains(n)));
        for gone in [a, b] {
            let at = names.iter().position(|n| *n == gone).unwrap();
            names.remove(at);
            list.remove(at);
        }
        names.push(next);
        list.push(hull);
        next += 1;
        let last = list.len() - 1;
        fresh = (0..last).map(|i| (i, last)).collect();
    }
}
/// A flat sheet with a little body.
fn thick(tris: &[Tri]) -> Vec<Tri> {
    let n = tris
        .iter()
        .map(|t| (t[1] - t[0]).cross(t[2] - t[0]))
        .fold(Vec3::ZERO, |a, n| if n.dot(a) < 0. { a - n } else { a + n })
        .normalize_or(Vec3::Z);
    let (lo, hi) = tris
        .iter()
        .flatten()
        .fold((Vec3::MAX, Vec3::MIN), |a, p| (a.0.min(*p), a.1.max(*p)));
    let shift = n * 0.01 * (hi - lo).length();
    let both = tris
        .iter()
        .flat_map(|t| [t.map(|p| p - shift), t.map(|p| p + shift)]);
    both.collect()
}
pub(super) fn boxed(m: &Mesh, matrix: glam::Mat4, plant: bool) -> Option<Hull> {
    let tris = firm(m, matrix, plant);
    let (lo, hi) = tris
        .iter()
        .flatten()
        .fold((Vec3::MAX, Vec3::MIN), |a, p| (a.0.min(*p), a.1.max(*p)));
    if tris.is_empty() {
        return None;
    }
    let pad = (0.005 * (hi - lo).length() - 0.5 * (hi - lo)).max(Vec3::ZERO);
    let (lo, hi) = (lo - pad, hi + pad);
    let corners = (0..8).map(|i| {
        let pick = |k: usize| if i >> k & 1 == 1 { hi[k] } else { lo[k] };
        dvec3(pick(0).into(), pick(1).into(), pick(2).into())
    });
    Hull::new(corners.collect())
}
#[cfg(test)]
mod tests {
    use super::*;
    use glam::vec3;
    fn block(lo: Vec3, hi: Vec3) -> Vec<Tri> {
        let corner = |i: usize| {
            Vec3::from_array(std::array::from_fn(|k| {
                if i >> k & 1 == 1 { hi[k] } else { lo[k] }
            }))
        };
        [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ]
        .iter()
        .flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]])
        .map(|t| t.map(corner))
        .collect()
    }
    fn mesh(tris: Vec<Tri>) -> Mesh {
        let positions: Vec<[f32; 3]> = tris.iter().flatten().map(|p| (*p).into()).collect();
        let n = positions.len();
        Mesh {
            positions,
            normals: vec![[0., 0., 1.]; n],
            uvs: vec![[0.; 2]; n],
            indices: (0..n as u32).collect(),
        }
    }
    /// Many points in few planes: the case that once grew faces without end.
    #[test]
    fn hulls_of_flat_and_round_forms_stay_closed() {
        let grid = |n: i32| {
            (0..n * n * n).map(move |i| {
                dvec3((i % n).into(), (i / n % n).into(), (i / n / n).into()) / f64::from(n - 1)
            })
        };
        let ring = (0..64).flat_map(|i| {
            let (s, c) = (f64::from(i) * std::f64::consts::TAU / 64.).sin_cos();
            [dvec3(c, s, 0.), dvec3(c, s, 0.5)]
        });
        let round = 0.5 * 32. * (std::f64::consts::TAU / 64.).sin();
        for (points, volume) in [(grid(6).collect::<Vec<_>>(), 1.), (ring.collect(), round)] {
            let h = Hull::new(points).unwrap();
            assert!((h.volume() - volume).abs() < 1e-4, "{}", h.volume());
            assert_eq!(h.faces.len(), 2 * h.points.len() - 4);
            assert!(h.faces.iter().all(|f| {
                let [a, b, c] = f.map(|k| h.points[k]);
                (b - a).cross(c - a).length() > 1e-6
            }));
            let edges: std::collections::HashSet<_> = h
                .faces
                .iter()
                .flat_map(|f| [(f[0], f[1]), (f[1], f[2]), (f[2], f[0])])
                .collect();
            assert_eq!(edges.len(), 3 * h.faces.len());
            assert!(edges.iter().all(|&(a, b)| edges.contains(&(b, a))));
        }
    }
    #[test]
    fn a_box_is_one_hull_and_a_doorway_stays_open() {
        let one = mesh(block(Vec3::ZERO, vec3(2., 1., 3.)));
        let list = hulls(&one, glam::Mat4::IDENTITY, 8, false);
        assert_eq!(
            (list.len(), list[0].points.len(), list[0].faces.len()),
            (1, 8, 12)
        );
        assert!((list[0].volume() - 6.).abs() < 1e-6);
        let turned = glam::Mat4::from_rotation_z(0.6) * glam::Mat4::from_rotation_x(0.4);
        let list = hulls(&one, turned, 8, false);
        assert!(list.len() == 1 && (list[0].volume() - 6.).abs() < 1e-4);

        let mut door = block(vec3(0., 0., 0.), vec3(1., 1., 3.));
        door.extend(block(vec3(3., 0., 0.), vec3(4., 1., 3.)));
        door.extend(block(vec3(0., 0., 3.), vec3(4., 1., 4.)));
        let list = hulls(&mesh(door), glam::Mat4::IDENTITY, 8, false);
        assert_eq!(list.len(), 3);
        let sum: f64 = list.iter().map(Hull::volume).sum();
        assert!((sum - 10.).abs() < 1e-4, "{sum}");
        let inside = |h: &Hull, p: DVec3| {
            h.faces.iter().all(|f| {
                let [a, b, c] = f.map(|k| h.points[k]);
                (b - a).cross(c - a).dot(p - a) < 0.
            })
        };
        assert!(!list.iter().any(|h| inside(h, dvec3(2., 0.5, 1.5))));
        assert!(list.iter().any(|h| inside(h, dvec3(0.5, 0.5, 1.5))));
    }
}

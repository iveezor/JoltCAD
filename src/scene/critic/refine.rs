//! Round what is meant to be round. A ring of twelve sides, an arch of six
//! boards or a wire of five shows its corners up close. Edges that bulge away
//! from the curve they stand for are split and moved onto it, worst first.
//! Real corners stay, and so does everything flat.
use super::*;

const NONE: u32 = u32::MAX;
/// Rounds of halving. Four turn eight sides into 128.
const ROUNDS: usize = 4;

/// An edge between two welded places, seen from all its faces.
struct Edge {
    faces: [u32; 2],
    count: u8,
    /// Ends a surface: a border, a fold or a hard corner.
    hard: bool,
    /// How far its middle lies from the curve.
    shift: Vec3,
    turn: f32,
}
struct Net {
    points: Vec<Vec3>,
    weld: Vec<u32>,
    edges: Vec<Edge>,
    /// The edge that starts at each corner of a triangle.
    of: Vec<u32>,
}
fn along(t: [u32; 3], k: usize) -> (u32, u32) {
    (t[k], t[(k + 1) % 3])
}
fn angle(a: Vec3, b: Vec3) -> f32 {
    a.cross(b).length().atan2(a.dot(b)).to_degrees()
}

impl Net {
    /// `size` stretches the mesh the way its part does, so angles are true.
    fn new(m: &Mesh, size: Vec3, limit: f32) -> Self {
        let mut names: HashMap<[u32; 3], u32> = HashMap::with_capacity(m.positions.len());
        let mut points: Vec<Vec3> = vec![];
        let weld: Vec<u32> = (m.positions.iter())
            .map(|p| {
                *names
                    .entry(p.map(crate::parse::f32_key))
                    .or_insert_with(|| {
                        points.push(Vec3::from(*p) * size);
                        points.len() as u32 - 1
                    })
            })
            .collect();
        let faces = m.indices.as_chunks::<3>().0;
        let flat: Vec<Vec3> = faces
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| points[weld[i as usize] as usize]);
                (b - a).cross(c - a)
            })
            .collect();
        let mut found: HashMap<(u32, u32), u32> = HashMap::with_capacity(faces.len() * 3 / 2);
        let mut edges: Vec<Edge> = vec![];
        let mut of = vec![NONE; m.indices.len()];
        // Shading at both ends of an edge, to tell where two faces disagree.
        let mut shade: Vec<[Vec3; 2]> = vec![];
        for (f, t) in faces.iter().enumerate() {
            for k in 0..3 {
                let (i, j) = along(*t, k);
                let (a, b) = (weld[i as usize], weld[j as usize]);
                let mut n = [i, j].map(|v| Vec3::from(m.normals[v as usize]));
                if a > b {
                    n.swap(0, 1);
                }
                let e = *found.entry((a.min(b), a.max(b))).or_insert_with(|| {
                    edges.push(Edge {
                        faces: [f as u32, NONE],
                        count: 0,
                        hard: true,
                        shift: Vec3::ZERO,
                        turn: 0.,
                    });
                    shade.push(n);
                    edges.len() as u32 - 1
                });
                of[3 * f + k] = e;
                let edge = &mut edges[e as usize];
                edge.count = edge.count.saturating_add(1);
                if edge.count == 2 {
                    edge.faces[1] = f as u32;
                    let bend = angle(flat[edge.faces[0] as usize], flat[f]);
                    let agree = (0..2).all(|i| shade[e as usize][i].dot(n[i]) > 0.995);
                    edge.turn = bend;
                    edge.hard = bend > if agree { 80. } else { limit };
                } else if edge.count > 2 {
                    edge.hard = true;
                }
            }
        }
        let mut net = Self {
            points,
            weld,
            edges,
            of,
        };
        // The makers of round shapes know their true normals. An estimate from
        // the faces wavers, which bends long edges.
        let mut normals = net.normals(faces, &flat);
        for (n, i) in normals.iter_mut().zip(&m.indices) {
            let own = (Vec3::from(m.normals[*i as usize]) / size).normalize_or(*n);
            if own.dot(*n) > 0.97 {
                *n = own;
            }
        }
        net.curve(faces, &normals, limit);
        net
    }

    /// The direction of the surface around each corner, over soft edges only.
    /// Small faces next to large ones are the rounding of a flat panel and must
    /// not tilt it.
    fn normals(&self, faces: &[[u32; 3]], flat: &[Vec3]) -> Vec<Vec3> {
        let mut up: Vec<usize> = (0..self.of.len()).collect();
        for e in self.edges.iter().filter(|e| !e.hard) {
            let [f, g] = e.faces.map(|f| f as usize);
            for k in 0..3 {
                let a = self.weld[faces[f][k] as usize];
                for j in 0..3 {
                    let ends = |f: usize, k: usize| {
                        let own = self.of[3 * f + k];
                        let before = self.of[3 * f + (k + 2) % 3];
                        std::ptr::eq(&self.edges[own as usize], e)
                            || std::ptr::eq(&self.edges[before as usize], e)
                    };
                    if self.weld[faces[g][j] as usize] == a && ends(f, k) && ends(g, j) {
                        let (x, y) = (root(&mut up, 3 * f + k), root(&mut up, 3 * g + j));
                        up[x.max(y)] = x.min(y);
                    }
                }
            }
        }
        let groups: Vec<usize> = (0..up.len()).map(|i| root(&mut up, i)).collect();
        let mut largest = vec![0f32; up.len()];
        for (c, g) in groups.iter().enumerate() {
            largest[*g] = largest[*g].max(flat[c / 3].length());
        }
        let mut sum = vec![Vec3::ZERO; up.len()];
        for (c, g) in groups.iter().enumerate() {
            let t = faces[c / 3].map(|i| self.points[self.weld[i as usize] as usize]);
            let (p, q, r) = (t[c % 3], t[(c + 1) % 3], t[(c + 2) % 3]);
            let area = flat[c / 3].length();
            let small = (6. * area / largest[*g].max(1e-30)).min(1.).powi(2);
            let wide = angle(q - p, r - p);
            sum[*g] += flat[c / 3].normalize_or_zero() * small * wide;
        }
        groups.iter().map(|g| sum[*g].normalize_or_zero()).collect()
    }

    fn curve(&mut self, faces: &[[u32; 3]], normals: &[Vec3], limit: f32) {
        // Hard edges run on through places where exactly two of them meet.
        let mut meets = vec![(0u32, [NONE; 2], 0f32); self.points.len()];
        let mut ends = vec![[NONE; 2]; self.edges.len()];
        for (f, t) in faces.iter().enumerate() {
            for k in 0..3 {
                let (i, j) = along(*t, k);
                ends[self.of[3 * f + k] as usize] = [i, j].map(|v| self.weld[v as usize]);
            }
        }
        for (e, edge) in self.edges.iter().enumerate() {
            for (k, p) in ends[e].iter().enumerate() {
                let m = &mut meets[*p as usize];
                if edge.hard {
                    if m.0 < 2 {
                        m.1[m.0 as usize] = ends[e][1 - k];
                    }
                    m.0 += 1;
                } else {
                    m.2 = m.2.max(edge.turn);
                }
            }
        }
        // All places one edge away.
        let mut near: Vec<Vec<u32>> = vec![vec![]; self.points.len()];
        for [a, b] in &ends {
            near[*a as usize].push(*b);
            near[*b as usize].push(*a);
        }
        let at = |i: u32| self.points[i as usize];
        // The direction of the line as it leaves `from`, when it comes from
        // `back`. A straight run that enters a bend stays straight.
        let turned = |back: u32, from: u32, to: u32, d: Vec3| -> Option<Vec3> {
            let into = at(from) - at(back);
            let (a, b) = (into.length(), at(from).distance(at(to)));
            let into = into.normalize_or_zero();
            if a > 1.8 * b {
                Some(into)
            } else if b > 1.8 * a {
                Some(d)
            } else {
                None
            }
        };
        let border = |from: u32, to: u32, d: Vec3| -> Vec3 {
            let (count, others, bend) = meets[from as usize];
            let back = if others[0] == to {
                others[1]
            } else {
                others[0]
            };
            if count != 2 || back == NONE {
                return d;
            }
            let into = (at(from) - at(back)).normalize_or_zero();
            if into == Vec3::ZERO || angle(into, d) > limit.max(bend + 5.) {
                return d;
            }
            turned(back, from, to, d).unwrap_or_else(|| {
                let (a, b) = (at(from).distance(at(back)), at(from).distance(at(to)));
                (into * b + d * a).normalize_or(d)
            })
        };
        let inside = |from: u32, to: u32, d: Vec3, n: Vec3| -> Vec3 {
            let way = |c: &u32| (at(from) - at(*c)).normalize_or_zero().dot(d);
            let back = (near[from as usize].iter().filter(|c| **c != to))
                .max_by(|a, b| way(a).total_cmp(&way(b)));
            // Nothing goes on past a miter.
            let Some(back) = back.filter(|c| way(c) > 0.46) else {
                return d;
            };
            match turned(*back, from, to, d) {
                // Only the bend out of the surface counts, not one within it.
                Some(into) => {
                    let side = n.cross(d).normalize_or_zero();
                    (into - side * side.dot(into)).normalize_or(d)
                }
                None => (d - n * n.dot(d)).normalize_or(d),
            }
        };
        let mut shifts = vec![(Vec3::ZERO, 0f32); self.edges.len()];
        for (f, t) in faces.iter().enumerate() {
            for k in 0..3 {
                let e = self.of[3 * f + k] as usize;
                if self.edges[e].faces[0] as usize != f {
                    continue;
                }
                let (i, j) = along(*t, k);
                let (a, b) = (self.weld[i as usize], self.weld[j as usize]);
                let long = at(a).distance(at(b));
                let d = (at(b) - at(a)).normalize_or_zero();
                let [u, v] = if self.edges[e].hard {
                    [border(a, b, d), border(b, a, -d)]
                } else {
                    let [n, o] = [k, (k + 1) % 3].map(|k| normals[3 * f + k]);
                    [inside(a, b, d, n), inside(b, a, -d, o)]
                };
                // Both ends bend the same way on a curve. A bend at one end
                // alone is a corner between two straight runs.
                let [u, v] = [u - d * u.dot(d), v - d * v.dot(d)];
                let (x, y) = (u.length(), v.length());
                if x.max(y) > 0.71 || u.dot(v) <= 0. {
                    continue;
                }
                let u = u * (2. * y / x).min(1.);
                let v = v * (2. * x / y).min(1.);
                let turn = u.length().asin() + v.length().asin();
                shifts[e] = ((u + v) * long / 8., turn.to_degrees());
            }
        }
        // A diagonal bends as much as the two sides it spans, never more.
        let mut most = vec![f32::INFINITY; self.edges.len()];
        for (f, t) in faces.iter().enumerate() {
            let p = t.map(|i| at(self.weld[i as usize]));
            let long = [0, 1, 2].map(|k| p[k].distance_squared(p[(k + 1) % 3]));
            let k = (0..3)
                .max_by(|a, b| long[*a].total_cmp(&long[*b]))
                .unwrap_or(0);
            let of = |k: usize| self.of[3 * f + k % 3] as usize;
            let sides = shifts[of(k + 1)].0.length() + shifts[of(k + 2)].0.length();
            most[of(k)] = most[of(k)].min(1.2 * sides);
        }
        for ((e, (shift, turn)), most) in self.edges.iter_mut().zip(shifts).zip(most) {
            (e.shift, e.turn) = (shift.clamp_length_max(most), turn);
        }
    }
}

/// Lay smooth shading over facets that stand for a curve.
fn shaded(m: &Mesh, size: Vec3, limit: f32) -> Option<Mesh> {
    let net = Net::new(m, size, limit);
    let faces = m.indices.as_chunks::<3>().0;
    let split = |e: &Edge, k: usize| {
        let f = e.faces.map(|f| f as usize);
        let ends = f.map(|f| {
            let at = (0..3).find(|j| std::ptr::eq(&net.edges[net.of[3 * f + j] as usize], e));
            let (i, j) = along(faces[f], at.unwrap_or(0));
            [i, j]
        });
        let same = net.weld[ends[0][k] as usize];
        let other = ends[1].iter().find(|v| net.weld[**v as usize] == same);
        let n = |v: u32| Vec3::from(m.normals[v as usize]);
        other.is_some_and(|v| n(ends[0][k]).dot(n(*v)) < 0.995)
    };
    let mut touched = vec![false; faces.len()];
    for e in net.edges.iter().filter(|e| !e.hard && e.turn > 1.) {
        if split(e, 0) || split(e, 1) {
            e.faces.iter().for_each(|f| touched[*f as usize] = true);
        }
    }
    if !touched.contains(&true) {
        return None;
    }
    let flat: Vec<Vec3> = faces
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|i| net.points[net.weld[i as usize] as usize]);
            (b - a).cross(c - a)
        })
        .collect();
    let normals = net.normals(faces, &flat);
    let mut out = Mesh::default();
    let mut known: HashMap<(u32, [i32; 3]), u32> = HashMap::new();
    for (f, t) in faces.iter().enumerate() {
        for (k, i) in t.iter().enumerate() {
            let own = Vec3::from(m.normals[*i as usize]);
            let n = if touched[f] {
                // Back from the stretched part to the mesh.
                (normals[3 * f + k] * size).normalize_or(own)
            } else {
                own
            };
            let key = (*i, (n * 4096.).round().as_ivec3().to_array());
            let at = *known.entry(key).or_insert_with(|| {
                out.positions.push(m.positions[*i as usize]);
                out.normals.push(n.into());
                out.uvs.push(m.uvs[*i as usize]);
                out.positions.len() as u32 - 1
            });
            out.indices.push(at);
        }
    }
    Some(out)
}

/// One halving of every edge farther than `tol` from its curve.
fn halved(m: &Mesh, size: Vec3, limit: f32, tol: f32) -> Option<Mesh> {
    let net = Net::new(m, size, limit);
    let mut cut: Vec<bool> = (net.edges.iter())
        .map(|e| e.shift.length() > tol && e.turn > 4.)
        .collect();
    if !cut.contains(&true) {
        return None;
    }
    let faces = m.indices.as_chunks::<3>().0;
    let at = |i: u32| net.points[net.weld[i as usize] as usize];
    let middle = |f: usize, k: usize| {
        let (i, j) = along(faces[f], k);
        (at(i) + at(j)) * 0.5 + net.edges[net.of[3 * f + k] as usize].shift
    };
    // A cut that would fold a face over is left out, with its neighbors.
    loop {
        let folded: Vec<usize> = (0..faces.len())
            .into_par_iter()
            .filter(|&f| {
                let on = [0, 1, 2].map(|k| cut[net.of[3 * f + k] as usize]);
                if on == [false; 3] {
                    return false;
                }
                let p = faces[f].map(at);
                let mid = [0, 1, 2].map(|k| middle(f, k));
                let whole = (p[1] - p[0]).cross(p[2] - p[0]);
                pieces(on, p, mid).into_iter().any(|t| {
                    let [a, b, c] = t.map(|v| if v < 3 { p[v] } else { mid[v - 3] });
                    (b - a).cross(c - a).dot(whole) <= 0.02 * whole.length_squared()
                })
            })
            .collect();
        if folded.is_empty() {
            break;
        }
        for f in folded {
            (0..3).for_each(|k| cut[net.of[3 * f + k] as usize] = false);
        }
    }
    if !cut.contains(&true) {
        return None;
    }
    let mut out = m.clone();
    out.indices.clear();
    let mut made: HashMap<(u32, u32), u32> = HashMap::new();
    for (f, t) in faces.iter().enumerate() {
        let on = [0, 1, 2].map(|k| cut[net.of[3 * f + k] as usize]);
        let mut ids = [t[0], t[1], t[2], NONE, NONE, NONE];
        for k in (0..3).filter(|k| on[*k]) {
            let (i, j) = along(*t, k);
            ids[3 + k] = *made.entry((i.min(j), i.max(j))).or_insert_with(|| {
                let [n, o] = [i, j].map(|v| Vec3::from(m.normals[v as usize]));
                let [u, v] = [i, j].map(|v| glam::Vec2::from(m.uvs[v as usize]));
                out.positions.push((middle(f, k) / size).into());
                out.normals.push((n + o).normalize_or(n).into());
                out.uvs.push(((u + v) * 0.5).into());
                out.positions.len() as u32 - 1
            });
        }
        for piece in pieces(on, t.map(at), [0, 1, 2].map(|k| middle(f, k))) {
            out.indices.extend(piece.map(|v| ids[v]));
        }
    }
    Some(out)
}
/// Corners 0..3 and the middles of their edges 3..6, by the edges that are cut.
fn pieces(on: [bool; 3], p: [Vec3; 3], mid: [Vec3; 3]) -> Vec<[usize; 3]> {
    match on.iter().filter(|v| **v).count() {
        0 => vec![[0, 1, 2]],
        1 => {
            let k = on.iter().position(|v| *v).unwrap();
            let (b, c) = ((k + 1) % 3, (k + 2) % 3);
            vec![[k, 3 + k, c], [3 + k, b, c]]
        }
        2 => {
            // The corner between both cuts, then the shorter way over the rest.
            let k = (0..3).find(|k| on[*k] && on[(*k + 2) % 3]).unwrap();
            let (b, c, back) = ((k + 1) % 3, (k + 2) % 3, (k + 2) % 3);
            let (x, y) = (3 + k, 3 + back);
            let mut out = vec![[k, x, y]];
            if mid[k].distance_squared(p[c]) < mid[back].distance_squared(p[b]) {
                out.extend([[x, b, c], [x, c, y]]);
            } else {
                out.extend([[x, b, y], [b, c, y]]);
            }
            out
        }
        _ => vec![[0, 3, 5], [1, 4, 3], [2, 5, 4], [3, 4, 5]],
    }
}

/// A part that takes part, its true size and the largest scale it is seen at.
struct Work {
    id: String,
    mesh: Arc<Mesh>,
    size: Vec3,
    scale: f32,
    copies: usize,
    limit: f32,
}
impl Work {
    fn run(&self, tol: f32) -> Option<Mesh> {
        let mut mesh: Option<Mesh> = None;
        for _ in 0..ROUNDS {
            let now = mesh.as_ref().unwrap_or(&self.mesh);
            match halved(now, self.size, self.limit, tol / self.scale) {
                Some(next) => mesh = Some(next),
                None => break,
            }
        }
        mesh
    }
    fn tris(&self) -> usize {
        self.copies * self.mesh.indices.len() / 3
    }
}
fn work(s: &Scene, items: &[(String, Draw)], limit: f32) -> Vec<Work> {
    let of = |id: &str| s.linked.get(id).cloned().unwrap_or_else(|| id.to_owned());
    let mut out: BTreeMap<String, Work> = BTreeMap::new();
    for (id, d) in items {
        // Leaves, fur and feathers are pictures on cards.
        let card = d.mat.finish.as_ref().is_some_and(|f| f.cutout.is_some());
        if card || intake::exempt(s, id)[1] {
            continue;
        }
        let id = of(id);
        let size = s.objects[&id].scale.abs().max(Vec3::splat(1e-9));
        let shown = Vec3::from_array([0, 1, 2].map(|k| d.matrix.col(k).truncate().length()));
        let scale = (shown / size).max_element();
        let w = out.entry(id.clone()).or_insert_with(|| Work {
            mesh: d.mesh.clone(),
            size,
            scale,
            copies: 0,
            // A baked relief belongs to the shading it was baked for.
            limit: if d.mat.maps.normal.is_some() {
                0.
            } else {
                limit
            },
            id,
        });
        w.scale = w.scale.max(scale);
        w.copies += 1;
    }
    out.into_values().collect()
}
/// Farthest distance between a part and the curve it stands for.
fn corner(w: &Work) -> f32 {
    let net = Net::new(&w.mesh, w.size, w.limit);
    let worst = (net.edges.iter())
        .filter(|e| e.turn > 9.)
        .map(|e| e.shift.length())
        .fold(0., f32::max);
    worst * w.scale
}
/// Parts whose corners show, worst first, as a hint for the style check.
pub(in crate::scene) fn cornered(s: &Scene, items: &[(String, Draw)], size: f32) -> Vec<String> {
    let mut found: Vec<(f32, String)> = (work(s, items, LIMIT).into_par_iter())
        .map(|w| (corner(&w), w.id))
        .filter(|w| w.0 > 6. * size / FINE)
        .collect();
    found.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    found.into_iter().map(|f| f.1).collect()
}
/// Hard shaded facets up to twelve sides around count as a curve.
const LIMIT: f32 = 31.;
/// Closest that a picture of the whole selection shows, as a share of its size.
const FINE: f32 = 4000.;

pub(super) fn refine(s: &mut Scene, fields: &[&str]) -> Res<()> {
    const FORM: &str = "refine S [tris=N] [tol=m] [angle=31]";
    let (selector, rest) = match fields {
        [f, rest @ ..] if !f.contains('=') => (*f, rest),
        _ => return Err(FORM.into()),
    };
    let mut o = crate::parse::Options::parse(rest, &["tris", "tol", "angle"])?;
    let limit = o.number("angle", 0., 80.)?.unwrap_or(LIMIT);
    let items = s.selected(selector)?;
    let (lo, hi) = (items.iter().filter_map(|i| i.1.world_bounds()))
        .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
        .ok_or("nothing to refine")?;
    let least = o
        .number("tol", 1e-6, 100.)?
        .unwrap_or((hi - lo).max_element() / FINE);
    crate::operation::stage("refine");
    let mut list = work(s, &items, limit);
    let before: usize = list.iter().map(Work::tris).sum();
    let room = MAX_TRIS - s.tris + before;
    let most = o
        .count("tris", 4, MAX_TRIS)?
        .unwrap_or((before * 8 / 5).max(before + 600))
        .min(room);
    if most < before {
        say(format!(
            "refine {selector}: {before} triangles already, tris= is the most it may have after"
        ));
        return Ok(());
    }
    let (worst, whose) = (list.par_iter().map(|w| (corner(w), w.id.clone())))
        .reduce(|| (0., String::new()), |a, b| if b.0 > a.0 { b } else { a });
    list.par_iter_mut().for_each(|w| {
        if let Some(m) = shaded(&w.mesh, w.size, w.limit) {
            w.mesh = Arc::new(m);
        }
    });
    let run = |tol: f32| -> Vec<Option<Mesh>> { list.par_iter().map(|w| w.run(tol)).collect() };
    let count = |made: &[Option<Mesh>]| -> usize {
        (list.iter().zip(made))
            .map(|(w, m)| {
                m.as_ref()
                    .map_or(w.tris(), |m| w.copies * m.indices.len() / 3)
            })
            .sum()
    };
    let mut tol = least;
    let mut made = run(tol);
    if count(&made) > most {
        // Spend the triangles where corners show most.
        let (mut near, mut far) = (least.ln(), (worst.max(least) * 1.01).ln());
        made = vec![None; list.len()];
        tol = far.exp();
        for _ in 0..8 {
            crate::operation::checkpoint()?;
            let mid = 0.5 * (near + far);
            let next = run(mid.exp());
            if count(&next) > most {
                near = mid;
            } else {
                (far, tol, made) = (mid, mid.exp(), next);
            }
        }
    }
    let after = count(&made);
    let mut changed = vec![];
    let mut kept = vec![];
    for (w, m) in list.into_iter().zip(made) {
        let mesh = m.map_or(w.mesh, Arc::new);
        if Arc::ptr_eq(&mesh, &s.get(&w.id)?.mesh) {
            continue;
        }
        match s.replace(&w.id, mesh) {
            Ok(()) => changed.push(w.id),
            Err(why) => kept.push(why),
        }
    }
    let mut text = if changed.is_empty() {
        format!("refine {selector}: every curve is round to {}", mm(least))
    } else {
        format!(
            "refined {} parts, {before} to {after} triangles, curves true to {} ({whose} was off by {})",
            changed.len(),
            mm(tol),
            mm(worst)
        )
    };
    if let Some(why) = kept.first() {
        text += &format!(", {} left alone: {why}", kept.len());
    }
    say(text);
    Ok(())
}

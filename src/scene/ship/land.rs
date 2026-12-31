//! Ground for a game: pieces an engine can leave out when nobody looks, and
//! a coarse floor that carries players. The ground that is seen is laid onto
//! that floor, a few centimeters up or down, so that feet meet it.
use super::*;
use crate::rays::Tree;
use glam::vec2;

pub(super) struct Floor {
    pub points: Vec<Vec3>,
    pub faces: Vec<([u32; 3], [u8; 3])>,
    /// How far a foot sinks in, in meters: usually, and at the worst places.
    pub sink: [f32; 2],
    /// The ground that is seen, laid onto the floor.
    pub ground: Draw,
}
/// Steps of the grid that the floor is cut from, a power of two.
const GRID: usize = 256;
const MOST: usize = 2600;

type Node = [usize; 2];
const W: usize = GRID + 1;
fn at(p: Node) -> usize {
    p[1] * W + p[0]
}
/// Every grid node below a triangle with the height of the triangle there.
fn below(t: [Node; 3], h: &[f32], mut f: impl FnMut(usize, f32)) {
    let z = t.map(|p| h[at(p)]);
    weights(t, |i, w| f(i, w[0] * z[0] + w[1] * z[1] + w[2] * z[2]));
}
/// Every grid node below a triangle and what share each corner has in it.
fn weights(t: [Node; 3], mut f: impl FnMut(usize, [f32; 3])) {
    let p = t.map(|p| [p[0] as i64, p[1] as i64]);
    let side = |a: [i64; 2], b: [i64; 2], q: [i64; 2]| {
        (b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0])
    };
    let all = side(p[0], p[1], p[2]);
    let span = |k: usize| {
        let v = p.map(|p| p[k]);
        v[0].min(v[1]).min(v[2])..=v[0].max(v[1]).max(v[2])
    };
    for y in span(1) {
        for x in span(0) {
            let q = [x, y];
            let w = [
                side(p[1], p[2], q),
                side(p[2], p[0], q),
                side(p[0], p[1], q),
            ];
            if w.iter().all(|w| w * all.signum() >= 0) {
                f(
                    at([x as usize, y as usize]),
                    w.map(|w| w as f32 / all as f32),
                );
            }
        }
    }
}
/// Right triangles, halved until they follow the ground. Neighbors are halved
/// along, so that no edge has a gap.
fn halve(h: &[f32], bare: &[bool], strict: &[bool], slack: f32) -> Vec<[Node; 3]> {
    let mid = |a: Node, b: Node| [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
    let whole = [
        [[0, 0], [GRID, GRID], [GRID, 0]],
        [[GRID, GRID], [0, 0], [0, GRID]],
    ];
    // Which middles of long edges are corners, from the finest steps up.
    let mut cut = vec![false; W * W];
    let mut levels: Vec<Vec<[Node; 3]>> = vec![whole.to_vec()];
    while levels.len() < 2 * GRID.ilog2() as usize {
        let next = levels.last().unwrap().iter();
        let next = next.flat_map(|&[a, b, c]| {
            let m = mid(a, b);
            [[c, a, m], [b, c, m]]
        });
        let next = next.collect();
        levels.push(next);
    }
    for list in levels.iter().rev() {
        let marks: Vec<bool> = list
            .par_iter()
            .map(|&[a, b, c]| {
                if cut[at(mid(a, b))] || cut[at(mid(a, c))] || cut[at(mid(b, c))] {
                    return true;
                }
                let mut off = 0f32;
                below([a, b, c], h, |i, z| {
                    if !bare[i] {
                        let d = (z - h[i]).abs();
                        off = off.max(if strict[i] { 5. * d } else { d });
                    }
                });
                off > slack
            })
            .collect();
        for (&[a, b, _], on) in list.iter().zip(marks) {
            cut[at(mid(a, b))] |= on;
        }
    }
    let mut out = vec![];
    let mut todo = whole.to_vec();
    while let Some([a, b, c]) = todo.pop() {
        let m = mid(a, b);
        if a[0].abs_diff(c[0]) + a[1].abs_diff(c[1]) > 1 && cut[at(m)] {
            todo.push([c, a, m]);
            todo.push([b, c, m]);
        } else {
            out.push([a, b, c]);
        }
    }
    out
}
/// `strict` tells where the ground must stay as it is: under houses.
pub(super) fn floor(ground: &Draw, strict: &(dyn Fn(Vec2) -> bool + Sync)) -> Res<Option<Floor>> {
    let Some((lo, hi)) = ground.world_bounds() else {
        return Ok(None);
    };
    let tree = Tree::new(std::slice::from_ref(ground))?;
    let items = std::slice::from_ref(ground);
    let size = (hi - lo).truncate();
    let place = |x: f32, y: f32| {
        let k = vec2(x, y) / GRID as f32;
        // The very edge belongs to no face for sure.
        lo.truncate() + size * k.clamp(Vec2::splat(1e-4), Vec2::splat(1. - 1e-4))
    };
    let hit = |x: f32, y: f32| {
        let o = place(x, y).extend(hi.z + 1.);
        tree.cast(items, o, Vec3::NEG_Z, hi.z - lo.z + 2.)
    };
    let mut h: Vec<f32> = (0..W * W)
        .into_par_iter()
        .map(|i| hit((i % W) as f32, (i / W) as f32).map_or(f32::NAN, |c| hi.z + 1. - c.distance))
        .collect();
    let bare: Vec<bool> = h.iter().map(|z| z.is_nan()).collect();
    // Beside round ground the height of the rim goes on.
    for _ in 0..2 * W {
        if !h.iter().any(|z| z.is_nan()) {
            break;
        }
        let old = h.clone();
        for (i, z) in h.iter_mut().enumerate().filter(|p| p.1.is_nan()) {
            let (x, y) = (i % W, i / W);
            let near = [
                (x > 0).then(|| i - 1),
                (x < GRID).then(|| i + 1),
                (y > 0).then(|| i - W),
                (y < GRID).then(|| i + W),
            ];
            let known: Vec<f32> = near
                .into_iter()
                .flatten()
                .map(|k| old[k])
                .filter(|z| !z.is_nan())
                .collect();
            if !known.is_empty() {
                *z = known.iter().sum::<f32>() / known.len() as f32;
            }
        }
    }
    if h.iter().any(|z| z.is_nan()) {
        return Ok(None);
    }
    let strict: Vec<bool> = (0..W * W)
        .into_par_iter()
        .map(|i| strict(place((i % W) as f32, (i / W) as f32)))
        .collect();
    let mut slack = 0.05;
    let faces = loop {
        crate::operation::checkpoint()?;
        let list: Vec<_> = halve(&h, &bare, &strict, slack)
            .into_iter()
            .filter(|t| !t.iter().all(|&p| bare[at(p)]))
            .collect();
        if list.len() <= MOST || slack > 1. {
            break list;
        }
        slack *= 1.3;
    };
    // Corners settle where the faces around them lie closest to the ground.
    let mut own = h.clone();
    for _ in 0..6 {
        let mut sum = vec![(0f32, 0f32); W * W];
        for t in &faces {
            let (mut off, mut n) = (0., 0.);
            below(*t, &own, |i, z| {
                if !bare[i] {
                    let k = if strict[i] { 12. } else { 1. };
                    off += k * (h[i] - z);
                    n += k;
                }
            });
            for p in t {
                sum[at(*p)].0 += off;
                sum[at(*p)].1 += n;
            }
        }
        for (z, (off, n)) in own.iter_mut().zip(&sum) {
            if *n > 0. {
                *z += off / n;
            }
        }
    }
    // The ground that is seen comes to lie on these faces.
    let corners: Vec<u32> = faces.iter().flat_map(|t| t.map(|p| at(p) as u32)).collect();
    let sheet = Draw {
        mesh: Arc::new(Mesh {
            positions: (0..W * W)
                .map(|i| {
                    let k = vec2((i % W) as f32, (i / W) as f32) / GRID as f32;
                    (lo.truncate() + size * k).extend(own[i]).into()
                })
                .collect(),
            normals: vec![[0., 0., 1.]; W * W],
            uvs: vec![[0.; 2]; W * W],
            indices: corners,
        }),
        matrix: glam::Mat4::IDENTITY,
        mat: Material::default(),
    };
    let laid = {
        let below = Tree::new(std::slice::from_ref(&sheet))?;
        let top = hi.z + 5.;
        let mut mesh = Mesh::clone(&ground.mesh);
        let back = ground.matrix.inverse();
        mesh.positions.par_iter_mut().for_each(|q| {
            let p = ground.matrix.transform_point3((*q).into());
            let edge = (p.truncate() - lo.truncate()).clamp(size * 1e-4, size * (1. - 1e-4));
            let o = (lo.truncate() + edge).extend(top);
            let hit = below.cast(
                std::slice::from_ref(&sheet),
                o,
                Vec3::NEG_Z,
                2. * (top - lo.z),
            );
            if let Some(c) = hit
                && (top - c.distance - p.z).abs() < 0.5
            {
                *q = back.transform_point3(p.with_z(top - c.distance)).into();
            }
        });
        Draw {
            mesh: Arc::new(mesh),
            ..ground.clone()
        }
    };
    let tree = Tree::new(std::slice::from_ref(&laid))?;
    let items = std::slice::from_ref(&laid);
    let hit = |x: f32, y: f32| {
        let o = place(x, y).extend(hi.z + 1.);
        tree.cast(items, o, Vec3::NEG_Z, hi.z - lo.z + 2.)
    };
    h.par_iter_mut().enumerate().for_each(|(i, h)| {
        if let Some(c) = hit((i % W) as f32, (i / W) as f32) {
            *h = hi.z + 1. - c.distance;
        }
    });
    // The floor goes down where it would still show, no more than needed there.
    let mut drop = vec![0f32; W * W];
    for t in &faces {
        let mut over = 0f32;
        below(*t, &own, |i, z| {
            if !bare[i] {
                over = over.max(z - h[i]);
            }
        });
        for p in t {
            let d = &mut drop[at(*p)];
            *d = d.max(over);
        }
    }
    let mut low: Vec<f32> = own.iter().zip(&drop).map(|(z, d)| z - d - 0.012).collect();
    // What was lowered for one face may be more than the others need.
    let mut around: HashMap<usize, Vec<usize>> = HashMap::new();
    for (k, t) in faces.iter().enumerate() {
        t.iter()
            .for_each(|p| around.entry(at(*p)).or_default().push(k));
    }
    for _ in 0..2 {
        for (&i, list) in &around.iter().collect::<BTreeMap<_, _>>() {
            let mut room = f32::MAX;
            for k in list.iter() {
                let t = faces[*k];
                let mine = t.iter().position(|p| at(*p) == *i).unwrap();
                let flat = {
                    let mut only = [0f32; 3];
                    only[mine] = 1.;
                    only
                };
                let mut lift = vec![];
                weights(t, |j, w| {
                    let share: f32 = (0..3).map(|k| w[k] * flat[k]).sum();
                    if share > 0.02 && !bare[j] {
                        let z: f32 = (0..3).map(|k| w[k] * low[at(t[k])]).sum();
                        lift.push((h[j] - 0.012 - z) / share);
                    }
                });
                room = lift.into_iter().fold(room, f32::min);
            }
            if room > 0. && room < 10. {
                low[*i] += room;
            }
        }
    }
    // The grid misses the sharp edges of banks, the ground's own faces do not.
    let spots: Vec<Vec3> = (0..laid.mesh.indices.len() / 3)
        .flat_map(|f| {
            let [a, b, c] = laid.tri_world(f);
            [
                a,
                0.5 * (a + b),
                0.5 * (b + c),
                0.5 * (c + a),
                (a + b + c) / 3.,
            ]
        })
        .collect();
    for _ in 0..3 {
        let mut sheet = sheet.clone();
        let mesh = Arc::make_mut(&mut sheet.mesh);
        mesh.positions
            .iter_mut()
            .zip(&low)
            .for_each(|(p, z)| p[2] = *z);
        let below = Tree::new(std::slice::from_ref(&sheet))?;
        let top = hi.z + 5.;
        let over: Vec<(usize, f32)> = spots
            .par_iter()
            .filter_map(|p| {
                let o = p.with_z(top);
                let c = below.cast(
                    std::slice::from_ref(&sheet),
                    o,
                    Vec3::NEG_Z,
                    2. * (top - lo.z),
                )?;
                let d = top - c.distance - p.z + 0.006;
                (d > 0.).then_some((c.face, d))
            })
            .collect();
        if over.is_empty() {
            break;
        }
        let mut drop = BTreeMap::<usize, f32>::new();
        for (f, d) in over {
            for p in faces[f] {
                let v = drop.entry(at(p)).or_default();
                *v = v.max(d);
            }
        }
        drop.into_iter().for_each(|(i, d)| low[i] -= d);
    }
    let mut gaps: Vec<f32> = vec![];
    for t in &faces {
        below(*t, &low, |i, z| {
            if !bare[i] {
                gaps.push(h[i] - z);
            }
        });
    }
    gaps.sort_by(f32::total_cmp);
    let usual = |share: f32| {
        gaps.get((gaps.len() as f32 * share) as usize)
            .copied()
            .unwrap_or(0.)
    };
    let sink = [usual(0.5), usual(0.98)];
    let texture = ground.mat.texture.clone();
    let tone = |x: f32, y: f32| -> [u8; 3] {
        let (Some(t), Some(c)) = (&texture, hit(x, y)) else {
            return crate::atlas::srgb(ground.mat.color.into());
        };
        let uv = ground.tri_uvs(c.face);
        let uv = uv[0] * c.weights.x + uv[1] * c.weights.y + uv[2] * c.weights.z;
        let (tw, th) = (t.width as i64, t.height as i64);
        let at = [(uv.x * tw as f32) as i64, (uv.y * th as f32) as i64];
        let step = if t.is_grayscale() { 1 } else { 3 };
        let mut sum = [0u32; 3];
        for i in 0..64 {
            let x = (at[0] + (i % 8) * 6 - 21).rem_euclid(tw);
            let y = (at[1] + (i / 8) * 6 - 21).rem_euclid(th);
            for (k, s) in sum.iter_mut().enumerate() {
                *s += u32::from(t.rgb[(y * tw + x) as usize * step + k.min(step - 1)]);
            }
        }
        sum.map(|s| (s / 64) as u8)
    };
    let mut known = HashMap::<usize, u32>::new();
    let mut points = vec![];
    let faces: Vec<([u32; 3], [u8; 3])> = faces
        .iter()
        .map(|t| {
            let ids = t.map(|p| {
                *known.entry(at(p)).or_insert_with(|| {
                    let k = vec2(p[0] as f32, p[1] as f32) / GRID as f32;
                    points.push((lo.truncate() + size * k).extend(low[at(p)]));
                    points.len() as u32 - 1
                })
            });
            let c = t
                .iter()
                .fold(Vec2::ZERO, |a, p| a + vec2(p[0] as f32, p[1] as f32) / 3.);
            (ids, tone(c.x, c.y))
        })
        .collect();
    Ok(Some(Floor {
        points,
        faces,
        sink,
        ground: laid,
    }))
}
/// One quarter of a picture as a picture of its own.
fn quarter(t: &Texture, k: usize) -> Texture {
    let (w, h) = (t.width as usize / 2, t.height as usize / 2);
    let step = t.rgb.len() / (4 * w * h);
    let (x, y) = (k % 2 * w, k / 2 * h);
    let rgb = (0..h)
        .flat_map(|j| {
            let a = ((y + j) * 2 * w + x) * step;
            t.rgb[a..a + w * step].iter().copied()
        })
        .collect();
    Texture {
        width: w as u32,
        height: h as u32,
        rgb,
    }
}
/// Ground in pieces of a fair size. A picture of four sheets is taken apart.
pub(super) fn pieces(d: &Draw, side: f32) -> Vec<Draw> {
    let faces = d.mesh.indices.len() / 3;
    let quad = |f: usize| {
        let uv = d.tri_uvs(f);
        let m = (uv[0] + uv[1] + uv[2]) / 3.;
        let q = (m * 2.).floor().clamp(Vec2::ZERO, Vec2::ONE);
        let fits = uv.iter().all(|p| {
            let r = *p * 2. - q;
            r.min_element() > -1e-3 && r.max_element() < 1.001
        });
        fits.then_some(q.y as usize * 2 + q.x as usize)
    };
    let large = d
        .mat
        .texture
        .as_ref()
        .is_some_and(|t| t.width >= 4096 && t.height >= 4096);
    let sheets = large && (0..faces).all(|f| quad(f).is_some());
    let Some((lo, hi)) = d.world_bounds() else {
        return vec![];
    };
    let n = ((hi - lo) / side).ceil().max(Vec3::ONE);
    let cell = (hi - lo) / n;
    let mut groups = BTreeMap::<(usize, usize, usize), Vec<usize>>::new();
    for f in 0..faces {
        let t = d.tri_world(f);
        let q = (((t[0] + t[1] + t[2]) / 3. - lo) / cell)
            .floor()
            .clamp(Vec3::ZERO, n - 1.);
        let sheet = if sheets { quad(f).unwrap() } else { 0 };
        groups
            .entry((sheet, q.y as usize, q.x as usize))
            .or_default()
            .push(f);
    }
    let mut mats: [Option<Material>; 4] = Default::default();
    let turn = d.normal_matrix();
    let flip = d.matrix.determinant() < 0.;
    groups
        .into_iter()
        .map(|((sheet, ..), list)| {
            let mat = mats[sheet].get_or_insert_with(|| {
                let mut m = d.mat.clone();
                if sheets {
                    let cut = |t: &mut Option<Arc<Texture>>| {
                        if let Some(old) = t {
                            // Small maps may cover all four alike.
                            if old.width >= 4 {
                                *t = Some(Arc::new(quarter(old, sheet)));
                            }
                        }
                    };
                    cut(&mut m.texture);
                    cut(&mut m.maps.normal);
                    cut(&mut m.maps.roughness);
                    cut(&mut m.maps.metallic);
                }
                m
            });
            let mut mesh = Mesh::default();
            let mut known = HashMap::new();
            for f in list {
                let mut t: [u32; 3] = d.mesh.indices[f * 3..f * 3 + 3].try_into().unwrap();
                if flip {
                    t.swap(1, 2);
                }
                for i in t {
                    let id = *known.entry(i).or_insert_with(|| {
                        let i = i as usize;
                        let p = d.matrix.transform_point3(d.mesh.positions[i].into());
                        let n = (turn * Vec3::from(d.mesh.normals[i])).normalize_or(Vec3::Z);
                        let mut uv = Vec2::from(d.mesh.uvs[i]);
                        if sheets {
                            uv = uv * 2. - vec2((sheet % 2) as f32, (sheet / 2) as f32);
                        }
                        mesh.positions.push(p.into());
                        mesh.normals.push(n.into());
                        mesh.uvs.push(uv.into());
                        mesh.positions.len() as u32 - 1
                    });
                    mesh.indices.push(id);
                }
            }
            Draw {
                mesh: Arc::new(mesh),
                matrix: glam::Mat4::IDENTITY,
                mat: mat.clone(),
            }
        })
        .collect()
}
/// Water as flat rectangles that end just under the shore.
pub(super) fn water(sheet: &Draw, step: f32) -> Option<(f32, Vec<[f32; 4]>)> {
    let (lo, hi) = sheet.world_bounds()?;
    let n = ((hi - lo).truncate() / step)
        .ceil()
        .max(Vec2::ONE)
        .as_ivec2();
    let (w, h) = (n.x as usize + 2, n.y as usize + 2);
    let mut wet = vec![false; w * h];
    let items = std::slice::from_ref(sheet);
    let tree = Tree::new(items).ok()?;
    for (i, wet) in wet.iter_mut().enumerate() {
        let p = lo.truncate() + (vec2((i % w) as f32, (i / w) as f32) - 0.5) * step;
        let near = [
            (0., 0.),
            (0.45, 0.45),
            (-0.45, 0.45),
            (0.45, -0.45),
            (-0.45, -0.45),
        ];
        *wet = near.iter().any(|(x, y)| {
            let o = (p + vec2(*x, *y) * step).extend(hi.z + 1.);
            tree.cast(items, o, Vec3::NEG_Z, hi.z - lo.z + 2.).is_some()
        });
    }
    let mut out = vec![];
    for i in 0..w * h {
        if !wet[i] {
            continue;
        }
        let (x, y) = (i % w, i / w);
        let mut a = x;
        while a + 1 < w && wet[y * w + a + 1] {
            a += 1;
        }
        let mut b = y;
        while b + 1 < h && (x..=a).all(|x| wet[(b + 1) * w + x]) {
            b += 1;
        }
        for y in y..=b {
            wet[y * w + x..=y * w + a].fill(false);
        }
        let p = lo.truncate() + vec2(x as f32 - 1., y as f32 - 1.) * step;
        let q = lo.truncate() + vec2(a as f32, b as f32) * step;
        out.push([p.x, p.y, q.x, q.y]);
    }
    Some((hi.z, out))
}
#[cfg(test)]
mod tests {
    use super::*;
    use glam::vec3;
    /// Players stand on it, nobody sees it.
    #[test]
    fn a_floor_lies_close_below_the_ground() {
        let n = 60;
        let top = |x: f32, y: f32| 2.5 * (x * 0.14).sin() * (y * 0.11).cos();
        let mut m = Mesh::default();
        for j in 0..=n {
            for i in 0..=n {
                let (x, y) = (i as f32 * 2. - 60., j as f32 * 2. - 60.);
                m.positions.push([x, y, top(x, y)]);
                m.normals.push([0., 0., 1.]);
                m.uvs.push([i as f32 / n as f32, j as f32 / n as f32]);
            }
        }
        let w = n as u32 + 1;
        for j in 0..n as u32 {
            for i in 0..n as u32 {
                let a = j * w + i;
                m.indices.extend([a, a + 1, a + w + 1, a, a + w + 1, a + w]);
            }
        }
        let d = Draw {
            mesh: Arc::new(m),
            matrix: glam::Mat4::IDENTITY,
            mat: Material::default(),
        };
        let f = floor(&d, &|_| false).unwrap().unwrap();
        assert!(
            f.faces.len() <= MOST && f.faces.len() > 100,
            "{}",
            f.faces.len()
        );
        let below = Draw {
            mesh: Arc::new(Mesh {
                positions: f.points.iter().map(|p| (*p).into()).collect(),
                normals: vec![[0., 0., 1.]; f.points.len()],
                uvs: vec![[0.; 2]; f.points.len()],
                indices: f.faces.iter().flat_map(|t| t.0).collect(),
            }),
            ..d.clone()
        };
        let d = f.ground.clone();
        let trees = [&d, &below].map(|d| Tree::new(std::slice::from_ref(d)).unwrap());
        let mut worst = 0f32;
        for i in 0..4000 {
            let p = vec3(
                (i * 37 % 1187) as f32 * 0.1 - 59.,
                (i * 53 % 1181) as f32 * 0.1 - 59.,
                9.,
            );
            let z = [(&trees[0], &d), (&trees[1], &below)].map(|(t, d)| {
                t.cast(std::slice::from_ref(d), p, Vec3::NEG_Z, 20.)
                    .unwrap()
                    .distance
            });
            let gap = z[1] - z[0];
            assert!(gap > -0.012, "shows by {gap} at {p}");
            worst = worst.max(gap);
        }
        assert!(worst < 0.25 && f.sink[0] < 0.07, "{worst} {:?}", f.sink);
        let parts = pieces(&d, 56.);
        assert_eq!(parts.len(), 9);
        let all: usize = parts.iter().map(|p| p.mesh.indices.len()).sum();
        assert_eq!(all, d.mesh.indices.len());
    }
}

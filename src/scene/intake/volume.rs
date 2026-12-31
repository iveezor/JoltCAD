//! One closed skin around any pile of parts. Inside is decided by winding
//! numbers, so holes, doubled walls and overlapping solids do no harm.
use super::*;
use crate::rays::Tree;
use rayon::prelude::*;

/// Signed solid angles of many triangles at once: far groups count as one
/// small oriented patch.
struct Wind {
    nodes: Vec<Patch>,
    tris: Vec<[Vec3; 3]>,
}
#[derive(Clone, Copy)]
struct Patch {
    center: Vec3,
    radius: f32,
    area: Vec3,
    first: u32,
    count: u32,
}
impl Wind {
    fn new(mut tris: Vec<[Vec3; 3]>) -> Self {
        fn build(nodes: &mut Vec<Patch>, tris: &mut [[Vec3; 3]], first: usize) -> usize {
            let id = nodes.len();
            let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
            let (mut area, mut center, mut total) = (Vec3::ZERO, Vec3::ZERO, 0.);
            for t in tris.iter() {
                let a = (t[1] - t[0]).cross(t[2] - t[0]) * 0.5;
                let w = a.length();
                area += a;
                center += (t[0] + t[1] + t[2]) / 3. * w;
                total += w;
                for &p in t {
                    lo = lo.min(p);
                    hi = hi.max(p);
                }
            }
            let center = if total > 0. {
                center / total
            } else {
                (lo + hi) * 0.5
            };
            let radius = tris
                .iter()
                .flatten()
                .map(|p| p.distance_squared(center))
                .fold(0f32, f32::max)
                .sqrt();
            nodes.push(Patch {
                center,
                radius,
                area,
                first: first as u32,
                count: tris.len() as u32,
            });
            if tris.len() > 8 {
                let axis = (hi - lo).max_position();
                let mid = tris.len() / 2;
                let at = |t: &[Vec3; 3]| t[0][axis] + t[1][axis] + t[2][axis];
                tris.select_nth_unstable_by(mid, |a, b| at(a).total_cmp(&at(b)));
                let (l, r) = tris.split_at_mut(mid);
                build(nodes, l, first);
                let right = build(nodes, r, first + mid);
                nodes[id].first = right as u32;
                nodes[id].count = 0;
            }
            id
        }
        let mut nodes = Vec::with_capacity(tris.len() / 2 + 1);
        if !tris.is_empty() {
            build(&mut nodes, &mut tris, 0);
        }
        Self { nodes, tris }
    }
    fn at(&self, p: Vec3) -> f32 {
        if self.nodes.is_empty() {
            return 0.;
        }
        let mut sum = 0f32;
        let mut stack = [0u32; 64];
        let mut depth = 1;
        while depth > 0 {
            depth -= 1;
            let id = stack[depth];
            let n = &self.nodes[id as usize];
            let d = n.center - p;
            let far = d.length_squared();
            if far > (2.2 * n.radius).powi(2) {
                sum += n.area.dot(d) / (far * far.sqrt());
            } else if n.count == 0 {
                stack[depth] = id + 1;
                stack[depth + 1] = n.first;
                depth += 2;
            } else {
                for t in &self.tris[n.first as usize..(n.first + n.count) as usize] {
                    let [a, b, c] = t.map(|v| v - p);
                    let (x, y, z) = (a.length(), b.length(), c.length());
                    let top = a.dot(b.cross(c));
                    let low = x * y * z + a.dot(b) * z + b.dot(c) * x + c.dot(a) * y;
                    sum += 2. * top.atan2(low);
                }
            }
        }
        sum / (4. * std::f32::consts::PI)
    }
}

fn smooth_min(a: f32, b: f32, k: f32) -> f32 {
    if k <= 0. {
        return a.min(b);
    }
    let h = (k - (a - b).abs()).max(0.) / k;
    a.min(b) - h * h * k * 0.25
}

pub(super) struct Closed {
    pub p: Vec<Vec3>,
    pub f: Vec<[u32; 3]>,
    pub cell: f32,
}

/// Fields of one source: its solid shells, and flat sheets that get a wall.
struct Source {
    solid: Option<(Tree, Wind)>,
    sheet: Option<Tree>,
    lo: Vec3,
    hi: Vec3,
}

fn draw_of(tris: &[[Vec3; 3]]) -> Draw {
    let positions: Vec<[f32; 3]> = tris.iter().flatten().map(|p| p.to_array()).collect();
    let n = positions.len();
    Draw {
        mesh: Arc::new(Mesh {
            normals: vec![[0., 0., 1.]; n],
            uvs: vec![[0.; 2]; n],
            indices: (0..n as u32).collect(),
            positions,
        }),
        matrix: Mat4::IDENTITY,
        mat: Material::default(),
    }
}

fn sources(draws: &[Draw]) -> Res<Vec<Source>> {
    draws
        .par_iter()
        .map(|d| {
            let r = shell::inspect(&d.mesh);
            let flip = d.matrix.determinant() < 0.;
            let world: Vec<Vec3> = r
                .points
                .iter()
                .map(|&p| d.matrix.transform_point3(p))
                .collect();
            let mut groups = vec![Vec::new(); r.shells];
            for (t, &k) in d.mesh.indices.as_chunks::<3>().0.iter().zip(&r.of) {
                let mut q = t.map(|i| world[r.weld[i as usize] as usize]);
                if flip {
                    q.swap(1, 2);
                }
                groups[k as usize].push(q);
            }
            let (mut solid, mut sheet) = (vec![], vec![]);
            for g in groups {
                let (mut volume, mut area) = (0f32, 0f32);
                let base = g[0][0];
                for t in &g {
                    let [a, b, c] = t.map(|p| p - base);
                    volume += a.dot(b.cross(c)) / 6.;
                    area += (b - a).cross(c - a).length() * 0.5;
                }
                if r.open > 0 && volume.abs() < 0.012 * area.powf(1.5) {
                    sheet.extend(g);
                } else if volume < 0. {
                    solid.extend(g.into_iter().map(|[a, b, c]| [a, c, b]));
                } else {
                    solid.extend(g);
                }
            }
            let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
            for p in solid.iter().chain(&sheet).flatten() {
                lo = lo.min(*p);
                hi = hi.max(*p);
            }
            let tree = |t: &[[Vec3; 3]]| Tree::swift(&[draw_of(t)]);
            Ok(Source {
                sheet: (!sheet.is_empty()).then(|| tree(&sheet)).transpose()?,
                solid: if solid.is_empty() {
                    None
                } else {
                    Some((tree(&solid)?, Wind::new(solid)))
                },
                lo,
                hi,
            })
        })
        .collect()
}

/// Signed distances on a lattice, negative inside, and exact near the skin.
pub(crate) struct Field {
    pub grid: Vec<f32>,
    pub n: [usize; 3],
    pub start: Vec3,
    pub cell: f32,
}

pub(super) fn skin(draws: &[Draw], detail: usize, blend: f32) -> Res<Closed> {
    // Anything thinner than a cell keeps this much body around it.
    let mut f = field(draws, detail, blend, 0.6)?;
    fill(&mut f.grid, f.n, -f.cell);
    let (p, t) = contour(&f.grid, f.n, f.start, f.cell)?;
    Ok(Closed {
        p,
        f: t,
        cell: f.cell,
    })
}

/// `wall` thickens every surface, in cells.
pub(crate) fn field(draws: &[Draw], detail: usize, blend: f32, wall: f32) -> Res<Field> {
    // Without blending, parts share one field and overlap for free.
    let joined;
    let draws = if blend > 0. || draws.len() == 1 {
        draws
    } else {
        joined = [one(draws)];
        &joined
    };
    let sources = sources(draws)?;
    let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for s in &sources {
        lo = lo.min(s.lo);
        hi = hi.max(s.hi);
    }
    let mut cell = (hi - lo).max_element() / detail as f32;
    if !(cell.is_finite() && cell > 1e-7) {
        return Err("parts are too small to remesh".into());
    }
    let size = |cell: f32| {
        ((hi - lo + 2. * Vec3::splat(blend * 0.25 + 3. * cell)) / cell)
            .to_array()
            .map(|v| v.ceil() as usize + 1)
    };
    while size(cell).iter().product::<usize>() > 24_000_000 {
        cell *= 1.1;
    }
    let [nx, ny, nz] = size(cell);
    // Off the lattice, so flat walls do not run through sample points.
    let start = lo - Vec3::splat(blend * 0.25 + 2.63 * cell);
    let band = blend + 2.5 * cell;
    let wall = wall * cell;
    let sheet = wall.max(0.6 * cell);
    let mut grid = vec![band; nx * ny * nz];
    crate::operation::checkpoint()?;
    let token = crate::operation::token();
    grid.par_chunks_mut(nx).enumerate().for_each(|(row, out)| {
        if token.cancelled() {
            return;
        }
        let (y, z) = (
            start.y + (row % ny) as f32 * cell,
            start.z + (row / ny) as f32 * cell,
        );
        for s in &sources {
            if y < s.lo.y - band || y > s.hi.y + band || z < s.lo.z - band || z > s.hi.z + band {
                continue;
            }
            let first = (((s.lo.x - band - start.x) / cell).floor().max(0.)) as usize;
            let last = (((s.hi.x + band - start.x) / cell).ceil().max(0.) as usize).min(nx - 1);
            let mut known = None;
            // From one point to the next the distance changes by a cell at most.
            let step = 1.001 * cell;
            let (mut most, mut wide) = (band, band);
            for (i, v) in out.iter_mut().enumerate().take(last + 1).skip(first) {
                let p = Vec3::new(start.x + i as f32 * cell, y, z);
                let mut d = band;
                if let Some((tree, wind)) = &s.solid {
                    let hit = tree.nearest(p, None, most).map(|h| h.distance);
                    // No surface between two far neighbors.
                    let inside = known.unwrap_or_else(|| wind.at(p) > 0.5);
                    known = hit.is_none_or(|d| d > step).then_some(inside);
                    most = hit.map_or(band, |d| band.min(d + step));
                    d = hit.unwrap_or(band);
                    d = if inside { -d } else { d } - wall;
                }
                if let Some(tree) = &s.sheet {
                    let hit = tree.nearest(p, None, wide).map(|h| h.distance);
                    d = hit.map_or(d, |h| d.min(h - sheet));
                    wide = hit.map_or(band, |h| band.min(h + step));
                }
                *v = smooth_min(*v, d, blend);
            }
        }
    });
    token.check()?;
    Ok(Field {
        grid,
        n: [nx, ny, nz],
        start,
        cell,
    })
}

/// Rooms that cannot be reached from outside become solid.
fn fill(grid: &mut [f32], [nx, ny, nz]: [usize; 3], solid: f32) {
    let mut seen = vec![false; grid.len()];
    let mut rows = vec![0usize];
    let step = [nx, nx * ny];
    while let Some(i) = rows.pop() {
        if seen[i] {
            continue;
        }
        let row = i / nx * nx;
        let (mut a, mut b) = (i, i);
        while a > row && grid[a - 1] >= 0. {
            a -= 1;
        }
        while b + 1 < row + nx && grid[b + 1] >= 0. {
            b += 1;
        }
        seen[a..=b].fill(true);
        let (j, k) = (row / nx % ny, row / (nx * ny));
        for (s, at, end) in [(step[0], j, ny), (step[1], k, nz)] {
            for (go, up) in [(at > 0, false), (at + 1 < end, true)] {
                if !go {
                    continue;
                }
                let mut open = false;
                for c in a..=b {
                    let n = if up { c + s } else { c - s };
                    let free = grid[n] >= 0. && !seen[n];
                    if free && !open {
                        rows.push(n);
                    }
                    open = free;
                }
            }
        }
    }
    grid.par_iter_mut().zip(&seen).for_each(|(v, &s)| {
        if *v >= 0. && !s {
            *v = solid;
        }
    });
}

fn one(draws: &[Draw]) -> Draw {
    let mut out = Mesh::default();
    for d in draws {
        let start = out.positions.len() as u32;
        out.positions.extend(
            d.mesh
                .positions
                .iter()
                .map(|&p| d.matrix.transform_point3(p.into()).to_array()),
        );
        let flip = d.matrix.determinant() < 0.;
        for t in d.mesh.indices.as_chunks::<3>().0 {
            let [a, b, c] = t.map(|i| i + start);
            out.indices.extend(if flip { [a, c, b] } else { [a, b, c] });
        }
    }
    out.normals = vec![[0., 0., 1.]; out.positions.len()];
    out.uvs = vec![[0.; 2]; out.positions.len()];
    Draw {
        mesh: Arc::new(out),
        matrix: Mat4::IDENTITY,
        mat: Material::default(),
    }
}

const TETS: [[usize; 4]; 6] = [
    [0, 1, 3, 7],
    [0, 3, 2, 7],
    [0, 2, 6, 7],
    [0, 6, 4, 7],
    [0, 4, 5, 7],
    [0, 5, 1, 7],
];

/// Tetrahedra never leave a hole or a pinched edge.
fn contour(
    grid: &[f32],
    [nx, ny, nz]: [usize; 3],
    start: Vec3,
    cell: f32,
) -> Res<(Vec<Vec3>, Vec<[u32; 3]>)> {
    let at = |i: usize| {
        start
            + Vec3::new(
                (i % nx) as f32,
                (i / nx % ny) as f32,
                (i / (nx * ny)) as f32,
            ) * cell
    };
    type Edge = (u32, u32);
    let layers: Vec<Vec<[Edge; 3]>> = (0..nz - 1)
        .into_par_iter()
        .map(|k| {
            let mut out = vec![];
            for j in 0..ny - 1 {
                for i in 0..nx - 1 {
                    let root = i + nx * (j + ny * k);
                    let ids = std::array::from_fn::<usize, 8, _>(|c| {
                        root + (c & 1) + (c >> 1 & 1) * nx + (c >> 2) * nx * ny
                    });
                    let inside = ids.iter().filter(|&&i| grid[i] < 0.).count();
                    if inside == 0 || inside == 8 {
                        continue;
                    }
                    for t in TETS {
                        let v = t.map(|c| ids[c]);
                        let (mut a, mut b) = ([0; 4], [0; 4]);
                        let (mut m, mut n) = (0, 0);
                        for x in v {
                            if grid[x] < 0. {
                                a[m] = x;
                                m += 1;
                            } else {
                                b[n] = x;
                                n += 1;
                            }
                        }
                        let edge = |x: usize, y: usize| (x.min(y) as u32, x.max(y) as u32);
                        let mut emit = |t: [Edge; 3]| {
                            // Outward is away from the inside corners.
                            let mid = |e: Edge| (at(e.0 as usize) + at(e.1 as usize)) * 0.5;
                            let q = t.map(mid);
                            let out_dir = b[..n].iter().map(|&i| at(i)).sum::<Vec3>() / n as f32
                                - a[..m].iter().map(|&i| at(i)).sum::<Vec3>() / m as f32;
                            if (q[1] - q[0]).cross(q[2] - q[0]).dot(out_dir) < 0. {
                                out.push([t[0], t[2], t[1]]);
                            } else {
                                out.push(t);
                            }
                        };
                        match (m, n) {
                            (1, 3) => emit([edge(a[0], b[0]), edge(a[0], b[1]), edge(a[0], b[2])]),
                            (3, 1) => emit([edge(b[0], a[0]), edge(b[0], a[1]), edge(b[0], a[2])]),
                            (2, 2) => {
                                let q = [
                                    edge(a[0], b[0]),
                                    edge(a[0], b[1]),
                                    edge(a[1], b[1]),
                                    edge(a[1], b[0]),
                                ];
                                emit([q[0], q[1], q[2]]);
                                emit([q[0], q[2], q[3]]);
                            }
                            _ => (),
                        }
                    }
                }
            }
            out
        })
        .collect();
    let mut slot = HashMap::<Edge, u32>::new();
    let mut p = vec![];
    let mut f = Vec::with_capacity(layers.iter().map(Vec::len).sum());
    for t in layers.into_iter().flatten() {
        f.push(t.map(|e| {
            *slot.entry(e).or_insert_with(|| {
                let (a, b) = (grid[e.0 as usize], grid[e.1 as usize]);
                let t = (a / (a - b)).clamp(0.08, 0.92);
                p.push(at(e.0 as usize).lerp(at(e.1 as usize), t));
                p.len() as u32 - 1
            })
        }));
    }
    if f.is_empty() {
        return Err("nothing solid found in the selection".into());
    }
    Ok((p, f))
}

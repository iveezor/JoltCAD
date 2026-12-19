//! Signed-distance composition and a conforming six-tetrahedron extraction.
//! Inputs are immutable. A second contour of the hard field on the *same*
//! lattice separates the blend's volume cost from the cost of discretization.
use super::*;
use glam::DVec3;

#[derive(Clone, Copy, Debug)]
enum Op {
    Union,
    Sharp,
    Cut,
    Carve,
}
#[derive(Debug)]
struct Field {
    parts: Vec<(Op, String)>,
    cell: f32,
    smooth: f32,
    crease: f32,
    zone: Option<ZoneSpec>,
    protect: Vec<String>,
    relax: usize,
    reproject: usize,
    budget: usize,
}
#[derive(Clone, Copy, Debug)]
struct ZoneSpec {
    p: Vec3,
    r: f32,
}

impl State {
    pub(super) fn blend(&mut self, s: &mut Scene, name: &str, args: &[&str]) -> Res<()> {
        let [cell, k, base, tail @ ..] = args else {
            return Err("use help fleshblend".into());
        };
        let (parts, opts) = terms(tail);
        if !(1..=11).contains(&parts.len()) {
            return Err("expected 1..11 signed operands".into());
        }
        let o = Options::new(
            opts,
            &[
                "zone",
                "protect",
                "crease",
                "relax",
                "reproject",
                "budget",
                "mat",
            ],
        )?;
        id(base)?;
        let mut operands = vec![(Op::Sharp, base.to_string())];
        for token in parts {
            let (op, obj) = match token.as_bytes().first() {
                Some(b'+') => (Op::Union, &token[1..]),
                Some(b'!') => (Op::Sharp, &token[1..]),
                Some(b'-') => (Op::Cut, &token[1..]),
                Some(b'~') => (Op::Carve, &token[1..]),
                _ => return Err("expected +mass, !sharp, -socket or ~carve".into()),
            };
            id(obj)?;
            if operands.iter().any(|(_, id)| id == obj) {
                return Err("duplicate field operand".into());
            }
            operands.push((op, obj.to_owned()));
        }
        let zone = if let Some(z) = o.get("zone") {
            let [x, y, z, r] = tuple(z)?;
            if r < 1e-6 {
                return Err("zone needs a positive radius".into());
            }
            Some(ZoneSpec {
                p: Vec3::new(x, y, z),
                r,
            })
        } else {
            None
        };
        let reproject = o.int("reproject", 0, 0, 3)?;
        if reproject > 0 && zone.is_none() {
            return Err("local reprojection needs zone=x,y,z,r".into());
        }
        let g = Field {
            parts: operands,
            cell: length(cell)?,
            smooth: range(k, 0., 1e6)?,
            zone,
            crease: o.num("crease", 60., 0., 180.)?,
            relax: o.int("relax", 1, 0, 5)?,
            reproject,
            protect: o.list("protect")?,
            budget: o.int("budget", MAX_SURFACE, 4, MAX_SURFACE)?,
        };
        self.register(s, name, g, o.get("mat"))
    }
}
fn smooth_min(a: f32, b: f32, k: f32) -> f32 {
    if k < 1e-9 {
        return a.min(b);
    }
    let h = (k - (a - b).abs()).max(0.) / k;
    a.min(b) - h * h * k * 0.25
}
fn influence(zone: Option<ZoneSpec>, masks: &[Zone], p: Vec3) -> f32 {
    let t = zone.map_or(1., |z| falloff(p.distance(z.p) / z.r));
    masks.iter().fold(t, |v, m| v * (1. - m.influence(p)))
}

impl Generator for Field {
    fn inputs(&self) -> Vec<String> {
        self.parts
            .iter()
            .map(|(_, p)| p.clone())
            .chain(self.protect.iter().map(|p| format!("~{p}")))
            .collect()
    }
    fn build(&self, s: &Scene, st: &State, _name: &str) -> Res<Product> {
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = -lo;
        let mut source_tris = 0;
        let mut meshes = vec![];
        let mut masks = vec![];
        let mut pad = self.cell * 1.6;
        for (op, name) in &self.parts {
            source_tris += source(s, name)?.tris();
            if source_tris > MAX_SURFACE {
                return Err("field input triangle limit".into());
            }
            let mesh = world_source(s, name)?;
            validate(&mesh)?;
            if signed_volume(&mesh) <= 0. {
                return Err(format!("field needs outward closed input {name}"));
            }
            if matches!(op, Op::Union | Op::Sharp) {
                let (a, b) = bounds(&mesh);
                lo = lo.min(a);
                hi = hi.max(b);
                if matches!(op, Op::Union) {
                    pad += self.smooth * 0.25;
                }
            }
            for mask in &self.protect {
                if st.masks.get(mask).is_some_and(|m| m.host == *name) {
                    masks.extend(st.zones(std::slice::from_ref(mask), name, &mesh)?);
                }
            }
            meshes.push(mesh);
        }
        if masks.len() != self.protect.len() {
            return Err("protection masks must belong to field operands".into());
        }
        let first_volume = signed_volume(&meshes[0]);
        let span = (hi - lo + 2. * Vec3::splat(pad)) / self.cell;
        if !span.is_finite() || span.max_element() > 512. {
            return Err("field grid too dense, increase cell size".into());
        }
        let dims = span.ceil().to_array().map(|n| n as usize + 1);
        let samples = dims.iter().product::<usize>();
        if samples * self.parts.len() > 1_600_000 || samples > 500_000 {
            return Err(format!(
                "field needs {samples} lattice samples, increase cell size"
            ));
        }
        // Non-integer padding avoids aligning entire box faces with grid planes.
        let start = lo - Vec3::splat(pad);
        if !valid(start) || !valid(hi + Vec3::splat(pad + self.cell)) {
            return Err("field bounds out of range".into());
        }
        let [nx, ny, nz] = dims;
        let mut grid = Vec::with_capacity(samples);
        for k in 0..nz {
            crate::operation::checkpoint()?;
            for j in 0..ny {
                for i in 0..nx {
                    let p = start + Vec3::new(i as f32, j as f32, k as f32) * self.cell;
                    grid.push(Sample {
                        p,
                        value: f32::INFINITY,
                        hard: f32::INFINITY,
                        amount: influence(self.zone, &masks, p),
                    });
                }
            }
        }
        self.evaluate(&meshes, &mut grid)?;
        let mut m = Mesh::default();
        let mut hard = 0.;
        let mut hard_tris = 0usize;
        let pivot = start.as_dvec3();
        let step = nx * ny;
        const TETS: [[usize; 4]; 6] = [
            [0, 1, 3, 7],
            [0, 3, 2, 7],
            [0, 2, 6, 7],
            [0, 6, 4, 7],
            [0, 4, 5, 7],
            [0, 5, 1, 7],
        ];
        for k in 0..nz - 1 {
            crate::operation::checkpoint()?;
            for j in 0..ny - 1 {
                for i in 0..nx - 1 {
                    let root = i + nx * j + step * k;
                    let ids = [0, 1, nx, nx + 1, step, step + 1, step + nx, step + nx + 1]
                        .map(|d| root + d);
                    if ids
                        .iter()
                        .all(|&id| grid[id].value > 0. && grid[id].hard > 0.)
                        || ids
                            .iter()
                            .all(|&id| grid[id].value <= 0. && grid[id].hard <= 0.)
                    {
                        continue;
                    }
                    for tet in TETS {
                        let ids = tet.map(|i| ids[i]);
                        march(&grid, ids, true, |p| {
                            hard_tris += 1;
                            let [a, b, c] = p.map(|p| p.as_dvec3() - pivot);
                            hard += a.dot(b.cross(c)) / 6.;
                            Ok(())
                        })?;
                        march(&grid, ids, false, |p| {
                            if m.indices.len() / 3 >= self.budget {
                                return Err(format!(
                                    "field exceeds {} triangle budget, increase cell size",
                                    self.budget
                                ));
                            }
                            for v in p {
                                let idx = vertex(&mut m, v, 0., 0.);
                                m.indices.push(idx);
                            }
                            Ok(())
                        })?;
                    }
                }
            }
        }
        if m.indices.is_empty() {
            return Err("field is empty or too thin for the selected cell size".into());
        }
        drop(grid);
        let mut moved = 0;
        for _ in 0..self.relax {
            moved += polish(&mut m, self.crease, self.zone, &masks)?;
        }
        let mut projected = 0;
        for _ in 0..self.reproject {
            projected += self.reconstruct(&mut m, &meshes, &masks)?;
        }
        for &tri in m.indices.as_chunks::<3>().0 {
            let uv = projected_uv(points(&m, tri))?;
            for (i, v) in tri.into_iter().zip(uv) {
                m.uvs[i as usize] = v;
            }
        }
        let m = surface::shade(&m, self.crease)?;
        let volume = signed_volume(&m);
        if volume <= 0. || !volume.is_finite() {
            return Err("invalid reconstructed volume".into());
        }
        let change = if hard > 1e-14 {
            format!("{:.5}", 100. * (volume - hard) / hard)
        } else {
            "undefined".into()
        };
        let report = format!(
            "field operands={} grid={nx}x{ny}x{nz} cell_m={} input_tris={source_tris} hard_tris={hard_tris} budget={} base_m3={first_volume:.7} hard_m3={hard:.7} volume_m3={volume:.7} volume_delta_pct={change} relaxed={moved} reprojected={projected} protected={} crease_deg={}",
            self.parts.len(),
            self.cell,
            self.budget,
            masks.len(),
            self.crease
        );
        Ok(Product::solid(m, None, report))
    }
}

#[derive(Clone, Copy)]
struct Sample {
    p: Vec3,
    value: f32,
    hard: f32,
    amount: f32,
}

impl Field {
    // Build one tree at a time to cap working memory on multi-solid blends.
    fn evaluate(&self, meshes: &[Mesh], grid: &mut [Sample]) -> Res<()> {
        for ((op, _), m) in self.parts.iter().zip(meshes) {
            let tree = Tree::new(m)?;
            let sign = Pseudo::new(m)?;
            for s in grid.iter_mut() {
                let hit = tree.nearest(s.p)?;
                let d = sign.signed(m, s.p, hit);
                let width = self.smooth * s.amount;
                match op {
                    Op::Union | Op::Sharp => {
                        s.hard = s.hard.min(d);
                        s.value = smooth_min(
                            s.value,
                            d,
                            if matches!(op, Op::Sharp) { 0. } else { width },
                        );
                    }
                    Op::Cut | Op::Carve => {
                        s.hard = s.hard.max(-d);
                        s.value = -smooth_min(
                            -s.value,
                            d,
                            if matches!(op, Op::Cut) { 0. } else { width },
                        );
                    }
                }
            }
        }
        Ok(())
    }
    // Marching gives a piecewise-linear approximation. Re-evaluate the
    // original signed fields at each movable point, then approach the zero
    // set along the local normal. Never move a crease or the zone boundary.
    fn reconstruct(&self, m: &mut Mesh, meshes: &[Mesh], masks: &[Zone]) -> Res<usize> {
        let mut normals = vec![];
        let mut samples = vec![];
        for (key, star) in stars(m, self.crease)? {
            if star.sharp {
                continue;
            }
            let p = Vec3::from(key.map(f32::from_bits));
            let amount = influence(self.zone, masks, p);
            if amount <= 0. {
                continue;
            }
            normals.push((key, unit(star.n, "field normal")?, star.min * 0.18));
            samples.push(Sample {
                p,
                value: f32::INFINITY,
                hard: f32::INFINITY,
                amount,
            });
        }
        if samples.is_empty() {
            return Ok(0);
        }
        if samples.len() * meshes.len() * self.reproject > 1_600_000 {
            return Err("local field projection budget, reduce zone or passes".into());
        }
        self.evaluate(meshes, &mut samples)?;
        let mut moves = HashMap::new();
        for (s, (key, n, limit)) in samples.into_iter().zip(normals) {
            let shift = -n * s.value.clamp(-limit, limit) * s.amount;
            if s.p + shift != s.p {
                moves.insert(key, shift);
            }
        }
        advance(m, moves)
    }
}

/// Shared edges always interpolate from the lower lattice index. Clamping at
/// either endpoint prevents zero-area slivers when a sample is exactly zero.
fn march(
    grid: &[Sample],
    ids: [usize; 4],
    hard: bool,
    mut emit: impl FnMut([Vec3; 3]) -> Res<()>,
) -> Res<()> {
    let value = |i: usize| if hard { grid[i].hard } else { grid[i].value };
    let mut inside = [0; 4];
    let mut outside = [0; 4];
    let (mut a, mut b) = (0, 0);
    for i in ids {
        if value(i) <= 0. {
            inside[a] = i;
            a += 1;
        } else {
            outside[b] = i;
            b += 1;
        }
    }
    if a == 0 || b == 0 {
        return Ok(());
    }
    let centroid = |group: &[usize]| {
        group.iter().map(|&i| grid[i].p.as_dvec3()).sum::<DVec3>() / group.len() as f64
    };
    let out = centroid(&outside[..b]) - centroid(&inside[..a]);
    let edge = |u: usize, v: usize| {
        let (u, v) = (u.min(v), u.max(v));
        let t = (value(u) / (value(u) - value(v))).clamp(0.001, 0.999);
        grid[u].p.lerp(grid[v].p, t)
    };
    let mut triangle = |mut p: [Vec3; 3]| {
        let n = area(p).as_dvec3().dot(out);
        if !n.is_finite() || n == 0. {
            return Err("field grid is ill-conditioned, change cell size or origin".into());
        }
        if n < 0. {
            p.swap(1, 2)
        }
        emit(p)
    };
    if a == 1 || b == 1 {
        let (one, three) = if a == 1 {
            (inside[0], outside)
        } else {
            (outside[0], inside)
        };
        triangle([0, 1, 2].map(|i| edge(one, three[i])))?;
    } else {
        let [p, q, r, t] =
            [(0, 0), (0, 1), (1, 1), (1, 0)].map(|(i, j)| edge(inside[i], outside[j]));
        triangle([p, q, r])?;
        triangle([p, r, t])?;
    }
    Ok(())
}

#[derive(Default)]
struct Star {
    sum: Vec3,
    n: Vec3,
    first: Option<Vec3>,
    sharp: bool,
    degree: usize,
    min: f32,
}

// Freeze the edge if any incident normal crosses the crease threshold.
fn stars(m: &Mesh, crease: f32) -> Res<HashMap<Point, Star>> {
    let mut points_by_key = HashMap::<Point, Star>::new();
    let cosine = crease.to_radians().cos();
    for &t in m.indices.as_chunks::<3>().0 {
        let p = points(m, t);
        let normal = unit(area(p), "field face")?;
        for i in 0..3 {
            let star = points_by_key.entry(surface::key(p[i].into())).or_default();
            let edge = p[(i + 1) % 3] - p[i];
            star.sum += edge;
            star.n += normal;
            star.sharp |= star.first.get_or_insert(normal).dot(normal) < cosine;
            star.min = if star.degree == 0 {
                edge.length()
            } else {
                star.min.min(edge.length())
            };
            star.degree += 1;
        }
    }
    Ok(points_by_key)
}

// Tangential relaxation only inside the requested reconstruction region.
fn polish(m: &mut Mesh, crease: f32, zone: Option<ZoneSpec>, masks: &[Zone]) -> Res<usize> {
    let mut moved = HashMap::<Point, Vec3>::new();
    for (key, star) in stars(m, crease)? {
        if star.sharp {
            continue;
        }
        let p = Vec3::from(key.map(f32::from_bits));
        let amount = influence(zone, masks, p);
        if amount <= 0. {
            continue;
        }
        let n = unit(star.n, "field vertex")?;
        let avg = star.sum / star.degree as f32;
        let d = (avg - n * n.dot(avg)).clamp_length_max(star.min * 0.18) * amount;
        if p + d != p {
            moved.insert(key, d);
        }
    }
    advance(m, moved)
}

fn advance(m: &mut Mesh, moved: HashMap<Point, Vec3>) -> Res<usize> {
    if moved.is_empty() {
        return Ok(0);
    }
    for round in 0..7 {
        let scale = 0.5f32.powi(round);
        let mut out = m.clone();
        for p in &mut out.positions {
            if let Some(&d) = moved.get(&surface::key(*p)) {
                *p = (Vec3::from(*p) + d * scale).into();
            }
        }
        if check_change(m, &out).is_ok() {
            *m = out;
            return Ok(moved.len());
        }
    }
    Err("local reconstruction would fold the contour, reduce relax or reproject".into())
}

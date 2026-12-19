//! Editable root guides and three baked, sealed distance representations.
//! All tiers sample the same centerlines, including clump targets and tips.
use super::*;
use glam::Vec2;
use growth::{Layout, Ramp, Root, Roots};

#[derive(Clone, Debug)]
struct Groom {
    layout: Layout,
    length: f32,
    tip: f32,
    clump: Ramp,
    twist: Ramp,
    comb: Vec3,
    combend: Vec3,
    curl: Ramp,
    density: f32,
    fade: f32,
    cut: [f32; 2],
    distance: f32,
    edits: BTreeMap<usize, (Vec3, f32)>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tier {
    Ribbons,
    Cards,
    Shell,
}
impl Tier {
    fn label(self) -> &'static str {
        match self {
            Self::Ribbons => "ribbons",
            Self::Cards => "cards",
            Self::Shell => "shell",
        }
    }
}

impl State {
    pub(super) fn groom(&mut self, s: &mut Scene, name: &str, args: &[&str], op: &str) -> Res<()> {
        if op == "groom" {
            let [host, guide, n, len, width, rest @ ..] = args else {
                return Err("use help groom".into());
            };
            let o = Options::new(
                rest,
                &[
                    "end", "rows", "spacing", "curve", "avoid", "tip", "clump", "twist", "comb",
                    "combend", "curl", "density", "fade", "seed", "cut", "distance", "mat",
                ],
            )?;
            let cut = o.get("cut").map_or(Ok([4., 15.]), tuple::<2>)?;
            if cut[0] <= 0. || cut[1] <= cut[0] {
                return Err("groom cut distances must be positive and increasing".into());
            }
            let length = length(len)?;
            let density = o.num("density", 1., 0., 1.)?;
            let comb = o.vector("comb", Vec3::ZERO)?;
            let g = Groom {
                layout: Layout::parse(host, guide, n, width, &o)?,
                length,
                tip: o.num("tip", length, 1e-6, 1e6)?,
                clump: o.ramp("clump", 0., 0., 0.85)?,
                twist: o.ramp("twist", 0., -360., 360.)?,
                comb,
                combend: o.vector("combend", comb)?,
                curl: o.ramp("curl", 0., -1., 1.)?,
                density,
                fade: o.num("fade", density, 0., 1.)?,
                cut,
                distance: o.num("distance", 0., 0., 1e6)?,
                edits: BTreeMap::new(),
            };
            return self.register(s, name, g, o.get("mat"));
        }
        self.current(s, name)?;
        let mut g = self.get::<Groom>(name)?.clone();
        match (op, args) {
            ("groomlod", [dist]) => g.distance = range(dist, 0., 1e6)?,
            ("groomcomb", [i, dir, len]) => {
                let i = count(i, 0, g.layout.count * g.layout.rows - 1)?;
                g.edits.insert(i, (xyz(dir)?, length(len)?));
            }
            ("groomcomb", [i, "reset"]) => {
                let i = count(i, 0, g.layout.count * g.layout.rows - 1)?;
                g.edits.remove(&i).ok_or("no comb override on this guide")?;
            }
            _ => return Err(format!("use help {op}")),
        }
        self.nodes.get_mut(name).unwrap().generator = Arc::new(g);
        self.rebuild(s, vec![name.into()], true)
    }
    pub(super) fn groom_fields(&self, name: &str, root: &Root) -> Res<String> {
        let g = self.get::<Groom>(name)?;
        let (comb, length) = g.control(root);
        let f = root.f;
        Ok(format!(
            "spacing={} length_m={length} comb={:?} clump={} twist_deg={} curl={} density={}",
            g.layout.spacing.at(f),
            comb.to_array(),
            g.clump.at(f),
            g.twist.at(f),
            g.curl.at(f),
            Ramp(g.density, g.fade).at(f)
        ))
    }
    pub(super) fn groom_cost(&self, s: &Scene, name: &str, args: &[&str]) -> Res<String> {
        let (az, el) = match args {
            [] => (32f32, 25f32),
            [az, el] => (scalar(az)?, range(el, -90., 90.)?),
            _ => return Err("use help groomcheck".into()),
        };
        let g = self.get::<Groom>(name)?;
        let roots = self
            .current(s, name)?
            .roots
            .as_ref()
            .ok_or("no groom roots")?;
        let mut out = format!(
            "{name} selected={} guides={} cut_m={},{} edits={}",
            g.tier().label(),
            roots.samples.iter().filter(|r| r.active).count(),
            g.cut[0],
            g.cut[1],
            g.edits.len()
        );
        let mut reference = None;
        for tier in [Tier::Ribbons, Tier::Cards, Tier::Shell] {
            let (m, w) = g.generate(roots, tier)?;
            validate(&m)?;
            let drift = reference
                .as_ref()
                .map_or(0., |high| retopo::silhouette(&m, high));
            let cost = cost(&m, w.as_deref(), az, el)?;
            out.push_str(&format!(
                "\n{} tris={} {cost} silhouette_m={drift:.7}",
                tier.label(),
                m.indices.len() / 3
            ));
            if reference.is_none() {
                reference = Some(m);
            }
        }
        Ok(out)
    }
}

impl Generator for Groom {
    fn inputs(&self) -> Vec<String> {
        self.layout.inputs()
    }
    fn build(&self, s: &Scene, st: &State, name: &str) -> Res<Product> {
        let mut roots = self.layout.roots(s, st, name, |_| 0.55, false)?;
        for r in &mut roots.samples {
            let density = self.density + (self.fade - self.density) * r.f;
            r.active &= growth::random(r.index, self.layout.seed) < density;
        }
        let tier = self.tier();
        let (m, w) = self.generate(&roots, tier)?;
        let active = roots.samples.iter().filter(|r| r.active).count();
        let report = format!(
            "groom guide={} tier={} distance_m={} roots={} active={active} excluded={} edits={} {}",
            self.layout.guide,
            tier.label(),
            self.distance,
            roots.samples.len(),
            roots.samples.len() - active,
            self.edits.len(),
            cost(&m, w.as_deref(), 32., 25.)?
        );
        Ok(Product::solid(m, w, report).with_roots(roots))
    }
}

impl Groom {
    fn tier(&self) -> Tier {
        if self.distance < self.cut[0] {
            Tier::Ribbons
        } else if self.distance < self.cut[1] {
            Tier::Cards
        } else {
            Tier::Shell
        }
    }
    fn control(&self, r: &Root) -> (Vec3, f32) {
        self.edits.get(&r.index).copied().unwrap_or((
            self.comb.lerp(self.combend, r.f),
            Ramp(self.length, self.tip).at(r.f),
        ))
    }
    fn guide(&self, r: &Root) -> Res<(Vec3, f32)> {
        let (comb, length) = self.control(r);
        let d = unit(r.n + comb, "comb direction")?;
        if d.dot(r.n) <= 0. {
            return Err(format!("guide {} points through the skin", r.index));
        }
        Ok((d, length))
    }
    fn position(&self, roots: &Roots, r: &Root, u: f32) -> Res<Vec3> {
        let (d, length) = self.guide(r)?;
        let side = (r.tangent - d * r.tangent.dot(d))
            .try_normalize()
            .unwrap_or_else(|| d.any_orthonormal_vector());
        let outward = d.cross(side);
        let angle = TAU * u;
        let helix = side * (angle.cos() - 1.) + outward * angle.sin();
        let raw = r.p + d * (u * length) + helix * (length * self.curl.at(r.f) / TAU);
        let row = r.index / self.layout.count;
        let col = r.index % self.layout.count;
        let target = row * self.layout.count + (col / 4 * 4 + 1).min(self.layout.count - 1);
        let other = &roots.samples[target];
        let clump = self.clump.at(r.f);
        if !other.active || clump == 0. {
            return Ok(raw);
        }
        let (dir, len) = self.guide(other)?;
        Ok(raw.lerp(other.p + dir * (len * u), u * u * clump))
    }
    fn strand(
        &self,
        m: &mut Mesh,
        w: &mut Option<Weights>,
        roots: &Roots,
        r: &Root,
        steps: usize,
    ) -> Res<()> {
        let mut a = vec![];
        let mut b = vec![];
        let (dir, _) = self.guide(r)?;
        let side = (r.tangent - dir * r.tangent.dot(dir))
            .try_normalize()
            .unwrap_or_else(|| dir.any_orthonormal_vector());
        for j in 0..=steps {
            let u = j as f32 / steps as f32;
            let center = self.position(roots, r, u)?;
            let tangent = unit(
                self.position(roots, r, (u + 0.005).min(1.))?
                    - self.position(roots, r, (u - 0.005).max(0.))?,
                "strand derivative",
            )?;
            let x = Quat::from_axis_angle(tangent, self.twist.at(r.f).to_radians() * u)
                * unit(side - tangent * tangent.dot(side), "groom ribbon axis")?;
            let z = unit(x.cross(tangent), "groom face")?;
            let half = r.size * 0.5 * (1. - u * 0.88);
            for q in [center - x * half, center + x * half] {
                a.push(q + z * (r.size * 0.036));
                b.push(q - z * (r.size * 0.036));
            }
        }
        let mapping = shell(m, 1, steps, &a, &b)?;
        if let Some(w) = w {
            w.extend(std::iter::repeat_n(r.weight.unwrap(), mapping.len()));
        }
        Ok(())
    }
    fn sheet(
        &self,
        m: &mut Mesh,
        w: &mut Option<Weights>,
        roots: &Roots,
        group: &[Root],
    ) -> Res<()> {
        if group.len() == 1 {
            return self.strand(m, w, roots, &group[0], 1);
        }
        let n = group.len();
        let mut a = vec![];
        let mut b = vec![];
        let mut mid = Vec::with_capacity(n * 3);
        for j in 0..=2 {
            let u = j as f32 * 0.5;
            for (i, r) in group.iter().enumerate() {
                let mut p = self.position(roots, r, u)?;
                let edge = if i == 0 {
                    -1.
                } else if i == n - 1 {
                    1.
                } else {
                    0.
                };
                p += r.tangent * (r.size * 0.5 * edge * (1. - 0.88 * u));
                mid.push(p);
            }
        }
        for j in 0usize..=2 {
            for (i, r) in group.iter().enumerate() {
                let du = mid[j * n + (i + 1).min(n - 1)] - mid[j * n + i.saturating_sub(1)];
                let dv = mid[(j + 1).min(2) * n + i] - mid[j.saturating_sub(1) * n + i];
                let normal = unit(du.cross(dv), "shell tangent frame")?;
                let p = mid[j * n + i];
                a.push(p + normal * (r.size * 0.045));
                b.push(p - normal * (r.size * 0.045));
            }
        }
        let indices = shell(m, n - 1, 2, &a, &b)?;
        if let Some(w) = w {
            w.extend(indices.iter().map(|i| group[i % n].weight.unwrap()));
        }
        Ok(())
    }
    fn generate(&self, roots: &Roots, tier: Tier) -> Res<(Mesh, Option<Weights>)> {
        let mut m = Mesh::default();
        let mut w = roots.samples[0].weight.map(|_| vec![]);
        for row in roots.samples.chunks_exact(self.layout.count) {
            for active in row.split(|r| !r.active).filter(|g| !g.is_empty()) {
                match tier {
                    Tier::Ribbons | Tier::Cards => {
                        for r in active {
                            self.strand(
                                &mut m,
                                &mut w,
                                roots,
                                r,
                                if tier == Tier::Ribbons { 8 } else { 2 },
                            )?;
                        }
                    }
                    Tier::Shell => self.sheet(&mut m, &mut w, roots, active)?,
                }
            }
        }
        if m.indices.is_empty() {
            return Err("no active groom guides, adjust density or masks".into());
        }
        set_normals(&mut m)?;
        Ok((m, w))
    }
}

// Orthographic covered-sample overdraw. Count front-facing triangles only,
// as in a backface-culled draw. Include vertex positions, normals, UVs,
// u32 indices and, when present, four byte joint IDs plus four f32 weights.
fn cost(m: &Mesh, w: Option<&[Skin]>, az: f32, el: f32) -> Res<String> {
    const RES: usize = 128;
    let (a, b) = az.to_radians().sin_cos();
    let (c, d) = el.to_radians().sin_cos();
    let u = Vec3::new(b, a, 0.);
    let v = Vec3::new(-a * c, b * c, d);
    let mut screen = m
        .positions
        .iter()
        .map(|&p| {
            let p = Vec3::from(p);
            Vec2::new(u.dot(p), v.dot(p))
        })
        .collect::<Vec<_>>();
    let inf = Vec2::splat(f32::INFINITY);
    let (lo, hi) = screen
        .iter()
        .fold((inf, -inf), |(lo, hi), &v| (lo.min(v), hi.max(v)));
    let len = (hi - lo).max_element();
    if !len.is_finite() || len <= 0. {
        return Err("empty groom projection".into());
    }
    for p in &mut screen {
        *p = (*p - lo) * (RES as f32 / len);
    }
    let mut coverage = vec![0usize; RES * RES];
    let mut remaining = 24_000_000usize;
    for &t in m.indices.as_chunks::<3>().0 {
        let [a, b, c] = t.map(|i| screen[i as usize]);
        if (b - a).perp_dot(c - a) <= 0. {
            continue;
        }
        let [x0, y0] = a
            .min(b)
            .min(c)
            .floor()
            .to_array()
            .map(|s| (s as usize).min(RES));
        let [x1, y1] = a
            .max(b)
            .max(c)
            .ceil()
            .to_array()
            .map(|s| (s as usize).min(RES));
        remaining = remaining
            .checked_sub((x1 - x0) * (y1 - y0))
            .ok_or("groom projection cost limit")?;
        for y in y0..y1 {
            for x in x0..x1 {
                let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                if (b - a).perp_dot(p - a) >= 0.
                    && (c - b).perp_dot(p - b) >= 0.
                    && (a - c).perp_dot(p - c) >= 0.
                {
                    coverage[y * RES + x] += 1;
                }
            }
        }
    }
    let covered = coverage.iter().filter(|&&n| n > 0).count();
    let overdraw = coverage.iter().sum::<usize>() as f32 / covered.max(1) as f32;
    let bytes = m.positions.len() * 32 + m.indices.len() * 4 + w.map_or(0, |w| w.len() * 20);
    let ops = w.map_or(0, |w| {
        w.iter().flat_map(|(_, v)| v).filter(|&&v| v > 0.).count()
    });
    Ok(format!(
        "overdraw={overdraw:.4} covered_px={covered} mesh_bytes={bytes} skin_influences={ops}"
    ))
}

//! Sections are counterclockwise viewed from outside the panel. A profile
//! walks up the outside and back down the bore, or ends in two flat caps.
use super::*;

pub(super) struct Part {
    pub meshes: [Mesh; 5],
    pub art: Option<print::Art>,
    pub low: bool,
    pub w: f32,
    pub light: bool,
    local: Mat4,
}
pub(super) const O: Vec3 = Vec3::ZERO;
pub(super) fn z(h: f32) -> Vec3 {
    Vec3::Z * h
}
pub(super) fn rx(a: f32) -> Quat {
    Quat::from_rotation_x(a.to_radians())
}
pub(super) fn ry(a: f32) -> Quat {
    Quat::from_rotation_y(a.to_radians())
}
pub(super) fn rz(a: f32) -> Quat {
    Quat::from_rotation_z(a.to_radians())
}
pub(super) fn circle(n: usize, r: f32) -> Vec<Vec2> {
    (0..n)
        .map(|i| Vec2::from_angle(TAU * i as f32 / n as f32) * r)
        .collect()
}
/// Chamfered corners keep even very thin stamped pieces inexpensive.
pub(super) fn rect(w: f32, h: f32, r: f32) -> Vec<Vec2> {
    let (x, y) = (w * 0.5, h * 0.5);
    if r == 0. {
        return vec![vec2(-x, -y), vec2(x, -y), vec2(x, y), vec2(-x, y)];
    }
    let r = r.min(0.9 * x.min(y));
    vec![
        vec2(-x + r, -y),
        vec2(x - r, -y),
        vec2(x, -y + r),
        vec2(x, y - r),
        vec2(x - r, y),
        vec2(-x + r, y),
        vec2(-x, y - r),
        vec2(-x, -y + r),
    ]
}
impl Part {
    pub fn new(low: bool, w: f32) -> Self {
        Self {
            meshes: Default::default(),
            art: None,
            low,
            w,
            light: false,
            local: Mat4::IDENTITY,
        }
    }
    pub fn quality<T>(&self, full: T, low: T) -> T {
        if self.low { low } else { full }
    }
    /// Meters in, widths out. A height the kind cannot have becomes the
    /// nearest one it can.
    pub fn height(&self, o: &mut Options, default: f32, min: f32, max: f32) -> Res<f32> {
        let Some(h) = o.number("h", 1e-6, 1e4)? else {
            return Ok(default);
        };
        let fits = (h / self.w).clamp(min, max);
        if (fits - h / self.w).abs() > 1e-3 * fits {
            say(format!(
                "h={h} does not suit w={}, used h={:.4}",
                self.w,
                fits * self.w
            ));
        }
        Ok(fits)
    }
    pub fn at<T>(&mut self, p: Vec3, q: Quat, draw: impl FnOnce(&mut Self) -> T) -> T {
        let old = self.local;
        self.local *= Mat4::from_rotation_translation(q, p);
        let result = draw(self);
        self.local = old;
        result
    }
    pub fn scale(&mut self, scale: Vec3, draw: impl FnOnce(&mut Self)) {
        let old = self.local;
        self.local *= Mat4::from_scale(scale);
        draw(self);
        self.local = old;
    }
    pub(super) fn tri(&mut self, s: Slot, a: Vec3, b: Vec3, c: Vec3) {
        let m = &mut self.meshes[s as usize];
        let cross = (b - a).cross(c - a);
        let n = cross.abs().max_position();
        let flip = -cross[n].signum();
        for p in [a, b, c] {
            m.indices.push(m.positions.len() as u32);
            m.positions.push(self.local.transform_point3(p).into());
            m.uvs.push([p[(n + 1) % 3], flip * p[(n + 2) % 3]]);
        }
    }
    fn wall(&mut self, s: Slot, a: &[Vec2], lo: f32, b: &[Vec2], hi: f32) {
        for i in 0..a.len() {
            let j = (i + 1) % a.len();
            self.tri(s, a[i].extend(lo), a[j].extend(lo), b[j].extend(hi));
            self.tri(s, a[i].extend(lo), b[j].extend(hi), b[i].extend(hi));
        }
    }
    fn lid(&mut self, s: Slot, outer: &[Vec2], holes: &[Vec<Vec2>], h: f32, top: bool) {
        let mut p = outer.to_vec();
        let mut cuts = vec![];
        for hole in holes {
            cuts.push(p.len());
            p.extend(hole)
        }
        let xy: Vec<_> = p.iter().flat_map(|p| [p.x as f64, p.y as f64]).collect();
        let tris = earcutr::earcut(&xy, &cuts, 2).expect("finite 2D outline");
        for &[a, b, c] in tris.as_chunks::<3>().0 {
            let [a, b, c] = [a, b, c].map(|i| p[i].extend(h));
            if top {
                self.tri(s, a, b, c)
            } else {
                self.tri(s, c, b, a)
            }
        }
    }
    pub fn rim(&mut self, s: Slot, base: &[Vec2], lip: &[Vec2], hole: &[Vec2], levels: [f32; 3]) {
        let [lo, mid, hi] = levels;
        self.wall(s, base, lo, base, mid);
        self.wall(s, base, mid, lip, hi);
        self.wall(s, hole, hi, hole, lo);
        let cuts = [hole.to_vec()];
        self.lid(s, base, &cuts, lo, false);
        self.lid(s, lip, &cuts, hi, true);
    }
    /// Across a perforated sheet prefer short, local triangles to long
    /// bridges between collinear rows of punches. Both lids share the cuts.
    pub fn perforate(
        &mut self,
        s: Slot,
        outer: &[Vec2],
        holes: &[Vec<Vec2>],
        lo: f32,
        hi: f32,
    ) -> Res<()> {
        let mut p = Vec::new();
        let mut border = Vec::new();
        for (i, ring) in std::iter::once(outer)
            .chain(holes.iter().map(Vec::as_slice))
            .enumerate()
        {
            let base = p.len();
            border.extend((0..ring.len()).map(|j| [base + j, base + (j + 1) % ring.len()]));
            p.extend_from_slice(ring);
            if i == 0 {
                self.wall(s, ring, lo, ring, hi)
            } else {
                self.wall(s, ring, hi, ring, lo)
            }
        }
        for t in surface::cdt_triangulate(&p, &border, &[], 8192)? {
            let [a, b, c] = t.map(|i| p[i]);
            self.tri(s, a.extend(hi), b.extend(hi), c.extend(hi));
            self.tri(s, c.extend(lo), b.extend(lo), a.extend(lo));
        }
        Ok(())
    }
    pub fn plate(&mut self, s: Slot, p: &[Vec2], holes: &[Vec<Vec2>], lo: f32, hi: f32) {
        self.wall(s, p, lo, p, hi);
        for hole in holes {
            self.wall(s, hole, hi, hole, lo)
        }
        self.lid(s, p, holes, lo, false);
        self.lid(s, p, holes, hi, true);
    }
    pub fn block(&mut self, s: Slot, center: Vec3, size: Vec3, r: f32) {
        let outline = rect(size.x, size.y, self.quality(r, 0.));
        self.at(center, Quat::IDENTITY, |b| {
            b.plate(s, &outline, &[], -size.z * 0.5, size.z * 0.5)
        });
    }
    pub fn frame(&mut self, s: Slot, w: f32, h: f32, rim: f32, lo: f32, hi: f32) {
        let r = self.quality(0.65 * rim, 0.);
        self.plate(
            s,
            &rect(w, h, r),
            &[rect(w - 2. * rim, h - 2. * rim, r * 0.5)],
            lo,
            hi,
        )
    }
    pub fn profile(&mut self, s: Slot, outline: &[Vec2], steps: &[(f32, f32)]) {
        let ring = |r: f32| outline.iter().map(|p| *p * r).collect::<Vec<_>>();
        for pair in steps.windows(2) {
            let [(r, a), (t, b)] = [pair[0], pair[1]];
            self.wall(s, &ring(r), a, &ring(t), b);
        }
        let (r, a) = steps[0];
        let (t, b) = steps[steps.len() - 1];
        if (r, a) != (t, b) {
            self.lid(s, &ring(r), &[], a, false);
            self.lid(s, &ring(t), &[], b, true);
        }
    }
    pub fn spin(&mut self, s: Slot, n: usize, steps: &[(f32, f32)]) {
        self.profile(s, &circle(n, 1.), steps)
    }
    pub fn disc(&mut self, s: Slot, p: Vec3, r: f32, h: f32, n: usize) {
        self.at(p, Quat::IDENTITY, |b| b.spin(s, n, &[(r, 0.), (r, h)]))
    }
    pub fn rod(&mut self, s: Slot, a: Vec3, b: Vec3, r: f32, n: usize) {
        self.at(
            a,
            Quat::from_rotation_arc(Vec3::Z, (b - a).normalize()),
            |p| p.disc(s, O, r, a.distance(b), n),
        );
    }
    pub fn screws(&mut self, x: f32, y: f32, h: f32, r: f32) {
        if self.low {
            return;
        }
        for i in [-x, x] {
            for j in [-y, y] {
                self.disc(Metal, v(i, j, h - 0.2 * r), r, 0.85 * r, 6)
            }
        }
    }
    pub fn tube(&mut self, s: Slot, r: f32, n: usize, path: &[Vec3]) -> Res<()> {
        let mut args = vec![r.to_string(), n.to_string()];
        args.extend(path.iter().map(|p| format!("{},{},{}", p.x, p.y, p.z)));
        let mesh = geometry::build("tube", &args.iter().map(String::as_str).collect::<Vec<_>>())?;
        for t in mesh.indices.as_chunks::<3>().0 {
            let [a, b, c] = t.map(|i| Vec3::from(mesh.positions[i as usize]));
            self.tri(s, a, b, c);
        }
        Ok(())
    }
}

// Pick the transverse coordinate per face. End caps need a small V span too.
pub(super) fn ramp(m: &mut Mesh, first: usize, range: [f32; 2]) {
    let p = &m.positions[first..];
    let lo = p.iter().map(|a| a[2]).fold(f32::INFINITY, f32::min);
    let hi = p.iter().map(|a| a[2]).fold(f32::NEG_INFINITY, f32::max);
    for (xyz, uv) in p
        .as_chunks::<3>()
        .0
        .iter()
        .zip(m.uvs[first..].as_chunks_mut::<3>().0)
    {
        let [a, c, d] = [0, 1, 2].map(|i| Vec3::from(xyz[i]));
        let n = (c - a).cross(d - a).abs();
        let axis = usize::from(n.x > n.y);
        for i in 0..3 {
            let t = (xyz[i][2] - lo) / (hi - lo);
            uv[i] = [0.5 + xyz[i][axis], range[0] + (range[1] - range[0]) * t];
        }
        let [u, v, w] = [0, 1, 2].map(|i| Vec2::from(uv[i]));
        if (v - u).perp_dot(w - u).abs() < 1e-9 {
            uv.copy_from_slice(&[[0., u.y], [1., u.y], [0., u.y + 0.002]]);
        }
    }
}

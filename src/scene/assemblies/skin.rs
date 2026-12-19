//! Structured surface samples. U varies fastest. The displayed shell uses the
//! same samples and one-sided derivatives as the fitting and inspection tools.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Side {
    pub u: bool,
    pub high: bool,
    pub reverse: bool,
}
pub(super) const U0: Side = Side {
    u: true,
    high: false,
    reverse: false,
};
pub(super) const U1: Side = Side { high: true, ..U0 };
pub(super) const V0: Side = Side { u: false, ..U0 };
pub(super) const V1: Side = Side {
    u: false,
    high: true,
    ..U0
};
impl Side {
    pub fn read(v: &str) -> Res<Self> {
        let (s, reverse) = v.strip_suffix('r').map_or((v, false), |s| (s, true));
        let mut side = match s {
            "u0" => U0,
            "u1" => U1,
            "v0" => V0,
            "v1" => V1,
            _ => return Err("expected u0, u1, v0 or v1, optionally reversed with r".into()),
        };
        side.reverse = reverse;
        Ok(side)
    }
    pub fn parse(token: &str) -> Res<(&str, Self)> {
        let (k, v) = token
            .split_once(':')
            .ok_or("expected patch:u0, patch:u1, patch:v0 or patch:v1")?;
        id(k)?;
        Ok((k, Self::read(v)?))
    }
    pub fn span(self, g: &Grid) -> usize {
        if self.u { g.v } else { g.u }
    }
    pub fn width(self, g: &Grid) -> usize {
        if self.u { g.u } else { g.v }
    }
    pub fn coords(self, g: &Grid, i: usize, j: usize) -> (usize, usize) {
        let a = if self.reverse { self.span(g) - i } else { i };
        let b = if self.high { self.width(g) - j } else { j };
        if self.u { (b, a) } else { (a, b) }
    }
    pub fn at(self, g: &Grid, i: usize, j: usize) -> V {
        let (u, v) = self.coords(g, i, j);
        g.get(u, v)
    }
    pub fn set(self, g: &mut Grid, i: usize, j: usize, p: V) {
        let (u, v) = self.coords(g, i, j);
        let idx = g.index(u, v);
        g.p[idx] = p;
    }
    pub fn sample(self, g: &Grid, t: f64, j: usize) -> V {
        let k = t * self.span(g) as f64;
        let i = (k as usize).min(self.span(g) - 1);
        self.at(g, i, j).lerp(self.at(g, i + 1, j), k - i as f64)
    }
    pub fn rail(self, g: &Grid) -> Res<Rail> {
        Rail::new((0..=self.span(g)).map(|i| self.at(g, i, 0)).collect())
    }
    pub fn jet(self, g: &Grid, t: f64) -> Jet {
        let p = self.sample(g, t, 0);
        let a = self.sample(g, t, 1) - p;
        let b = self.sample(g, t, 2) - p;
        Jet {
            p,
            d: 2. * a - 0.5 * b,
            dd: b - 2. * a,
        }
    }
    pub fn normal(self, g: &Grid, t: f64) -> Res<V> {
        let k = t * self.span(g) as f64;
        let i = (k as usize).min(self.span(g) - 1);
        let norm = |i| {
            let (u, v) = self.coords(g, i, 0);
            g.normal(u, v)
        };
        norm(i)?
            .lerp(norm(i + 1)?, k - i as f64)
            .try_normalize()
            .ok_or_else(|| "degenerate edge normal".into())
    }
    pub fn along(self, g: &Grid, i: usize) -> Res<V> {
        let (u, v) = self.coords(g, i, 0);
        let d = g.tangent(u, v, !self.u) * if self.reverse { -1. } else { 1. };
        d.try_normalize()
            .ok_or_else(|| "degenerate edge tangent".into())
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Jet {
    pub p: V,
    pub d: V,
    pub dd: V,
}
impl Jet {
    pub fn curvature(self, n: V) -> Res<f64> {
        if self.d.length_squared() <= 1e-24 {
            return Err("undefined curvature".into());
        }
        Ok(self.dd.dot(n) / self.d.length_squared())
    }
}

#[derive(Clone, Debug)]
pub(super) struct Grid {
    pub u: usize,
    pub v: usize,
    pub p: Vec<V>,
    pub hand: f64,
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Opening {
    pub lo: [usize; 2],
    pub hi: [usize; 2],
    pub lip: f64,
    pub depth: f64,
}
impl Opening {
    fn validate(self, g: &Grid) -> Res<()> {
        let ([x0, y0], [x1, y1]) = (self.lo, self.hi);
        if x0 == 0 || y0 == 0 || x1 >= g.u || y1 >= g.v || x0 + 2 > x1 || y0 + 2 > y1 {
            return Err("opening no longer fits this panel".into());
        }
        if self.lip > 0. {
            // Recheck on every upstream edit, including bowed edges whose
            // closest approach is not necessarily at one of the corners.
            let w = (y0..=y1).map(|j| g.get(x0, j).distance(g.get(x1, j)));
            let h = (x0..=x1).map(|i| g.get(i, y0).distance(g.get(i, y1)));
            if w.chain(h).any(|d| d <= 2. * self.lip) {
                return Err("rebate consumes the opening".into());
            }
        }
        Ok(())
    }
    pub fn contains(self, u: usize, v: usize) -> bool {
        u >= self.lo[0] && u < self.hi[0] && v >= self.lo[1] && v < self.hi[1]
    }
    pub fn rim(self, u: usize, v: usize) -> bool {
        let ([x0, y0], [x1, y1]) = (self.lo, self.hi);
        ((u == x0 || u == x1) && (y0..=y1).contains(&v))
            || ((v == y0 || v == y1) && (x0..=x1).contains(&u))
    }
}

impl Grid {
    pub fn size(u: &str, v: &str) -> Res<(usize, usize)> {
        let (a, b) = (count(u, 4, 256)?, count(v, 4, 256)?);
        if a * b > 32768 {
            return Err("patch limit of 32768 cells".into());
        }
        Ok((a, b))
    }
    pub fn build(u: usize, v: usize, mut p: impl FnMut(usize, usize) -> Res<V>) -> Res<Self> {
        if !(2..=256).contains(&u) || !(2..=256).contains(&v) || u * v > 32768 {
            return Err("patch needs 2..256 intervals, up to 32768 cells".into());
        }
        let mut points = Vec::with_capacity((u + 1) * (v + 1));
        for j in 0..=v {
            if j.is_multiple_of(16) {
                crate::operation::checkpoint()?;
            }
            for i in 0..=u {
                points.push(checked(p(i, j)?)?);
            }
        }
        Ok(Self {
            u,
            v,
            p: points,
            hand: 1.,
        })
    }
    pub fn index(&self, i: usize, j: usize) -> usize {
        j * (self.u + 1) + i
    }
    pub fn get(&self, i: usize, j: usize) -> V {
        self.p[self.index(i, j)]
    }
    pub fn mapped(&self, m: glam::DAffine3) -> Res<Self> {
        let mut g = Self::build(
            self.u,
            self.v,
            |i, j| Ok(m.transform_point3(self.get(i, j))),
        )?;
        g.hand = self.hand * m.matrix3.determinant().signum();
        Ok(g)
    }
    pub fn at(&self, u: f64, v: f64) -> V {
        let (x, y) = (u * self.u as f64, v * self.v as f64);
        let (i, j) = ((x as usize).min(self.u - 1), (y as usize).min(self.v - 1));
        let (a, b) = (x - i as f64, y - j as f64);
        // Exact diagonal of each displayed cell, including trims and offsets.
        if a > b {
            self.get(i, j) * (1. - a) + self.get(i + 1, j) * (a - b) + self.get(i + 1, j + 1) * b
        } else {
            self.get(i, j) * (1. - b) + self.get(i, j + 1) * (b - a) + self.get(i + 1, j + 1) * a
        }
    }
    pub fn tangent(&self, u: usize, v: usize, along_u: bool) -> V {
        let (k, n) = if along_u { (u, self.u) } else { (v, self.v) };
        let f = |i| {
            if along_u {
                self.get(i, v)
            } else {
                self.get(u, i)
            }
        };
        if k == 0 {
            2. * (f(1) - f(0)) - 0.5 * (f(2) - f(0))
        } else if k == n {
            2. * (f(n) - f(n - 1)) - 0.5 * (f(n) - f(n - 2))
        } else {
            (f(k + 1) - f(k - 1)) * 0.5
        }
    }
    pub fn normal(&self, u: usize, v: usize) -> Res<V> {
        (self.tangent(u, v, true).cross(self.tangent(u, v, false)) * self.hand)
            .try_normalize()
            .ok_or_else(|| format!("singular patch at u={u} v={v}"))
    }
    fn all_normals(&self) -> Res<Vec<V>> {
        let mut normals = Vec::with_capacity(self.p.len());
        for j in 0..=self.v {
            for i in 0..=self.u {
                normals.push(self.normal(i, j)?);
            }
        }
        Ok(normals)
    }
    pub fn offset(&self, d: f64) -> Res<Self> {
        let normals = self.all_normals()?;
        let (g, _) = self.offset_with_normals(d, &normals)?;
        Ok(g)
    }
    fn offset_with_normals(&self, d: f64, normals: &[V]) -> Res<(Self, Vec<V>)> {
        let mut g = Self::build(self.u, self.v, |i, j| {
            let k = self.index(i, j);
            Ok(self.p[k] + d * normals[k])
        })?;
        g.hand = self.hand;
        let rear_normals = g.all_normals()?;
        for (a, b) in rear_normals.iter().zip(normals) {
            if a.dot(*b) <= 0. {
                return Err("offset crosses the local curvature radius".into());
            }
        }
        Ok((g, rear_normals))
    }

    pub fn bezier(u: usize, v: usize, controls: &[V]) -> Res<Self> {
        let order = match controls.len() {
            4 => 2,
            9 => 3,
            16 => 4,
            _ => return Err("expected 4, 9 or 16 points in U-fast order".into()),
        };
        let basis = |t: f64| {
            let a = 1. - t;
            match order {
                2 => [a, t, 0., 0.],
                3 => [a * a, 2. * a * t, t * t, 0.],
                _ => [a * a * a, 3. * a * a * t, 3. * a * t * t, t * t * t],
            }
        };
        Self::build(u, v, |i, j| {
            let (a, b) = (basis(i as f64 / u as f64), basis(j as f64 / v as f64));
            Ok(controls
                .iter()
                .enumerate()
                .map(|(i, &p)| p * (a[i % order] * b[i / order]))
                .sum())
        })
    }

    pub fn coons(u: usize, v: usize, [l, r, b, t]: [Vec<V>; 4]) -> Res<Self> {
        for (a, b) in [(l[0], b[0]), (r[0], b[u]), (l[v], t[0]), (r[v], t[u])] {
            if a.distance(b) > 1e-6 {
                return Err(
                    "boundary corners disagree by more than 0.001 mm, check edge order".into(),
                );
            }
        }
        Self::build(u, v, |i, j| {
            let (x, y) = (i as f64 / u as f64, j as f64 / v as f64);
            let bilinear = l[0].lerp(r[0], x).lerp(l[v].lerp(r[v], x), y);
            Ok(l[j].lerp(r[j], x) + b[i].lerp(t[i], y) - bilinear)
        })
    }

    pub fn mesh(&self, thickness: f64, hole: Option<Opening>) -> Res<Mesh> {
        if let Some(h) = hole {
            h.validate(self)?;
        }
        let mut m = Mesh::default();
        let len = self.p.len();
        let front_normals = self.all_normals()?;
        let (rear, rear_normals) = self.offset_with_normals(-thickness, &front_normals)?;
        let mut front = vec![u32::MAX; len];
        let mut back = vec![u32::MAX; len];
        let mut rim = BTreeMap::new();
        for j in 0..=self.v {
            for i in 0..=self.u {
                if hole.is_some_and(|h| i > h.lo[0] && i < h.hi[0] && j > h.lo[1] && j < h.hi[1]) {
                    continue;
                }
                let k = self.index(i, j);
                let (a, b) = (i as f32 / self.u as f32, j as f32 / self.v as f32);
                let p = self.p[k];
                let n = front_normals[k];
                let mut q = rear.p[k];
                // Section of the folded rebate: front wall, inner landing, lip
                // end, underside and back wall. Mitered corners share coordinates.
                if let Some(h) = hole.filter(|h| h.depth > 0. && h.rim(i, j)) {
                    let [x0, y0] = h.lo;
                    let [x1, y1] = h.hi;
                    let e = self.tangent(i, j, true).normalize()
                        * (1. - 2. * (i - x0) as f64 / (x1 - x0) as f64)
                        + self.tangent(i, j, false).normalize()
                            * (1. - 2. * (j - y0) as f64 / (y1 - y0) as f64);
                    let landing = p - h.depth * n;
                    q -= e * thickness;
                    rim.insert(
                        k,
                        [
                            p,
                            landing,
                            landing + e * h.lip,
                            landing + e * h.lip - n * thickness,
                            q - h.depth * n,
                            q,
                        ],
                    );
                }
                front[k] = push(&mut m, p, n, [a, 1. - b])?;
                back[k] = push(&mut m, q, -rear_normals[k], [1. - a, 1. - b])?;
            }
        }
        let visible = |u: usize, v: usize| {
            u < self.u && v < self.v && !hole.is_some_and(|h| h.contains(u, v))
        };
        for j in 0..self.v {
            for i in 0..self.u {
                if !visible(i, j) {
                    continue;
                }
                let cell = [
                    self.index(i, j),
                    self.index(i + 1, j),
                    self.index(i + 1, j + 1),
                    self.index(i, j + 1),
                ];
                let [a, b, c, d] = cell.map(|k| front[k]);
                let [e, f, g, h] = cell.map(|k| back[k]);
                let mut faces = [[a, b, c], [a, c, d], [e, g, f], [e, h, g]];
                for tri in &mut faces {
                    if self.hand < 0. {
                        tri.swap(1, 2);
                    }
                    m.indices.extend(*tri);
                }
                let border = [
                    j == 0 || !visible(i, j - 1),
                    !visible(i + 1, j),
                    !visible(i, j + 1),
                    i == 0 || !visible(i - 1, j),
                ];
                for k in 0..4 {
                    if !border[k] {
                        continue;
                    }
                    let (mut x, mut y) = (cell[k], cell[(k + 1) % 4]);
                    if self.hand < 0. {
                        std::mem::swap(&mut x, &mut y);
                    }
                    if let (Some(a), Some(b)) = (rim.get(&x), rim.get(&y)) {
                        for t in 0..5 {
                            strip(&mut m, [b[t], a[t], a[t + 1], b[t + 1]])?;
                        }
                    } else {
                        strip(&mut m, [self.p[y], self.p[x], rear.p[x], rear.p[y]])?;
                    }
                }
            }
        }
        validate(&m)?;
        Ok(m)
    }
}

fn push(m: &mut Mesh, p: V, n: V, uv: [f32; 2]) -> Res<u32> {
    let k = m.positions.len() as u32;
    m.positions.push(checked(p)?.as_vec3().into());
    m.normals.push(n.as_vec3().into());
    m.uvs.push(uv);
    Ok(k)
}

fn strip(m: &mut Mesh, p: [V; 4]) -> Res<()> {
    let [a, b, c, d] = p;
    let n = (b - a).cross(c - a) + (c - a).cross(d - a);
    let n = n.try_normalize().ok_or("collapsed shell return")?;
    let base = m.positions.len() as u32;
    for (p, uv) in p.into_iter().zip([[0., 0.], [0., 1.], [1., 1.], [1., 0.]]) {
        push(m, p, n, uv)?;
    }
    m.indices
        .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    Ok(())
}

pub(super) fn validate(mesh: &Mesh) -> Res<()> {
    for (face, t) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
        let [a, b, c] = t.map(|i| Vec3::from(mesh.positions[i as usize]).as_dvec3());
        let n = (b - a).cross(c - a);
        if !n.is_finite()
            || t.iter()
                .any(|&i| n.dot(Vec3::from(mesh.normals[i as usize]).as_dvec3()) <= 0.)
        {
            return Err(format!(
                "collapsed or reversed shell face {face}, reduce offset or adjust patch controls"
            ));
        }
    }
    if surface::audit(mesh) != [0; 3] {
        return Err("invalid shell boundary, thickness or UVs".into());
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Continuity {
    G0,
    G1,
    G2,
}
impl Continuity {
    pub fn parse(s: &str) -> Res<Self> {
        match s {
            "g0" => Ok(Self::G0),
            "g1" => Ok(Self::G1),
            "g2" => Ok(Self::G2),
            _ => Err("expected g0, g1 or g2".into()),
        }
    }
}

pub(super) fn nearest_on_hint(rail: &Rail, p: V, hint: &mut usize) -> (f64, V) {
    let segs = rail.p.len() - 1;
    let mut best = (f64::INFINITY, V::ZERO);
    let check = |idx: usize, best: &mut (f64, V), winner: &mut usize| {
        let a = rail.p[idx];
        let b = rail.p[idx + 1];
        let lo = a.min(b);
        let hi = a.max(b);
        if (p - p.clamp(lo, hi)).length_squared() >= best.0 {
            return;
        }
        let v = b - a;
        let q = a + v * ((p - a).dot(v) / v.length_squared()).clamp(0., 1.);
        let d = q.distance_squared(p);
        if d < best.0 {
            *best = (d, q);
            *winner = idx;
        }
    };
    let mut winner = (*hint).min(segs - 1);
    for idx in [winner, winner.saturating_sub(1), (winner + 1).min(segs - 1)] {
        check(idx, &mut best, &mut winner);
    }
    for idx in 0..segs {
        check(idx, &mut best, &mut winner);
    }
    *hint = winner;
    (best.0.sqrt(), best.1)
}

impl Grid {
    // Discrete minimum-jerk solve. The first three rows encode the target
    // position, first and second differences. The last three rows must not
    // move. The minimizer of the squared third differences has zero sixth
    // difference in the interior, hence is a quintic in the sample index.
    // Factor out the three fixed roots, then interpolate a quadratic.
    pub fn fit(&mut self, dst: Side, source: &Self, src: Side, how: Continuity) -> Res<()> {
        let n = dst.width(self);
        if n < 6 || !dst.span(self).is_multiple_of(src.span(source)) {
            return Err("fit needs at least 6 cross intervals and matching or integer-multiple boundary spans".into());
        }
        for i in 0..=dst.span(self) {
            let t = i as f64 / dst.span(self) as f64;
            let a = src.jet(source, t);
            let b = dst.jet(self, t);
            let ratio = b.d.length() / a.d.length();
            if !ratio.is_finite() || ratio < 1e-12 {
                return Err("degenerate edge derivative".into());
            }
            let dp = a.p - b.p;
            let d = if how == Continuity::G0 {
                V::ZERO
            } else {
                -a.d * ratio - b.d
            };
            let dd = if how != Continuity::G2 {
                V::ZERO
            } else {
                a.dd * ratio.powi(2) - b.dd
            };
            let roots = |k: usize| {
                let m = (n - k) as f64;
                m * (m - 1.) * (m - 2.)
            };
            let c0 = dp / roots(0);
            let c1 = (dp + d + dd * 0.5) / roots(1);
            let c2 = (dp + d * 2. + dd * 2.) / roots(2);
            for k in 0..n - 2 {
                let j = k as f64;
                let shift =
                    (c0 + j * (c1 - c0) + 0.5 * j * (j - 1.) * (c2 - 2. * c1 + c0)) * roots(k);
                let point = dst.at(self, i, k) + shift;
                dst.set(self, i, k, checked(point)?);
            }
        }
        if how != Continuity::G0 {
            for i in 0..=dst.span(self) {
                let t = i as f64 / dst.span(self) as f64;
                if dst.normal(self, t)?.dot(src.normal(source, t)?) <= 0. {
                    return Err(format!(
                        "incompatible front faces at station {i}, check edge direction"
                    ));
                }
            }
        }
        Ok(())
    }

    // Trim in meters on each polyline cut through the tessellated surface.
    // When a master is supplied, find the first crossing of its distance
    // field instead of assuming that a parameter direction is orthogonal.
    pub fn trim(&mut self, side: Side, depths: &[f64], master: Option<&Rail>) -> Res<()> {
        let (n, span) = (side.width(self), side.span(self));
        if depths.len() != span + 1 {
            return Err("trim station count mismatch".into());
        }
        let mut first = Vec::with_capacity(span + 1);
        let mut hint = 0usize;
        for (i, &depth) in depths.iter().enumerate() {
            crate::operation::checkpoint()?;
            if depth <= 0. || !depth.is_finite() {
                return Err("expected positive trim width".into());
            }
            let rail = Rail::new((0..=n).map(|j| side.at(self, i, j)).collect())?;
            let cut = if let Some(base) = master {
                let mut result = None;
                for j in 1..=n {
                    let p = rail.p[j];
                    if nearest_on_hint(base, p, &mut hint).0 >= depth {
                        let (mut lo, mut hi) = (rail.d[j - 1], rail.d[j]);
                        for _ in 0..40 {
                            let mid = 0.5 * (lo + hi);
                            if nearest_on_hint(base, rail.at(mid), &mut hint).0 < depth {
                                lo = mid;
                            } else {
                                hi = mid;
                            }
                        }
                        result = Some(hi);
                        break;
                    }
                }
                result.ok_or_else(|| format!("clearance exceeds patch at station {i}"))?
            } else {
                depth
            };
            if cut >= rail.len() * (1. - 1e-7) {
                return Err(format!("trim consumes the panel at station {i}"));
            }
            first.push((rail, cut));
        }
        for (i, (rail, cut)) in first.iter().enumerate() {
            let k = rail.d.partition_point(|d| d < cut);
            // Preserve distant control rows, including the opposite jet
            // wherever there is room for an unchanged support band.
            let blend = (k + 3).min(n);
            let end = rail.d[blend];
            for j in 0..blend {
                let d = *cut + (end - *cut) * (rail.d[j] / end);
                side.set(self, i, j, rail.at(d));
            }
        }
        Ok(())
    }

    pub fn bridge(a: &Self, sa: Side, b: &Self, sb: Side, n: usize, how: Continuity) -> Res<Self> {
        if sa.span(a) != sb.span(b) || how == Continuity::G0 || n < 8 {
            return Err("blend needs matching stations, 8+ intervals and g1 or g2".into());
        }
        let m = sa.span(a);
        let mut out = Self::build(n, m, |i, j| {
            let t = j as f64 / m as f64;
            let (a, b) = (sa.jet(a, t), sb.jet(b, t));
            let len = a.p.distance(b.p);
            let x = i as f64 / n as f64;
            if len < 1e-8 {
                return Err("coincident edges, use panelfit instead".into());
            }
            let u = -a.d.try_normalize().ok_or("zero start derivative")?;
            let v = b.d.try_normalize().ok_or("zero end derivative")?;
            // Quintic Hermite interpolation. Reparameterize the second
            // derivatives by arc length to avoid speed-dependent curvature.
            let curvature =
                |j: Jet, w: V| (j.dd - w * w.dot(j.dd)) * (len * len / j.d.length_squared());
            let (aa, bb) = if how == Continuity::G2 {
                (curvature(a, u), curvature(b, v))
            } else {
                (V::ZERO, V::ZERO)
            };
            let h = x.powi(3) * (10. - 15. * x + 6. * x * x);
            let d0 = x * (1. - x).powi(3) * (1. + 3. * x);
            let d1 = -x.powi(3) * (1. - x) * (4. - 3. * x);
            let q = 0.5 * x * x * (1. - x).powi(2);
            Ok(a.p.lerp(b.p, h) + len * (u * d0 + v * d1) + q * (aa * (1. - x) + bb * x))
        })?;
        if out.normal(0, 0)?.dot(sa.normal(a, 0.)?) < 0. {
            out.hand = -1.;
        }
        out.fit(U0, a, sa, how)?;
        out.fit(U1, b, sb, how)?;
        Ok(out)
    }

    pub fn flange(src: &Self, edge: Side, width: f64, degrees: f64) -> Res<Self> {
        let m = edge.span(src);
        let rad = degrees.to_radians();
        let mut out = Self::build(4, m, |i, j| {
            let t = j as f64 / m as f64;
            let jet = edge.jet(src, t);
            let tangent = edge.along(src, j)?;
            let inward = (jet.d - tangent * tangent.dot(jet.d))
                .try_normalize()
                .ok_or("undefined flange direction")?;
            let outward = -inward * rad.cos() - edge.normal(src, t)? * rad.sin();
            Ok(jet.p + outward * width * (i as f64 / 4.))
        })?;
        out.hand = src.hand
            * if edge.high == edge.u { 1. } else { -1. }
            * if edge.reverse { -1. } else { 1. };
        Ok(out)
    }

    pub fn window(&self, h: Opening, gap: f64, depth: f64) -> Res<Self> {
        let mut g = Self::build(h.hi[0] - h.lo[0], h.hi[1] - h.lo[1], |i, j| {
            Ok(self.get(i + h.lo[0], j + h.lo[1]))
        })?;
        g.hand = self.hand;
        for side in [U0, U1, V0, V1] {
            let cuts = vec![gap; side.span(&g) + 1];
            g.trim(side, &cuts, None)?;
        }
        g.offset(-depth)
    }
}

impl Grid {
    /// Rolling-circle tangency on corresponding piecewise-linear sections.
    /// Intersect the two offset lines in their common plane, then reselect
    /// the active segments until both contact points lie on those segments.
    pub fn fillet_cuts(
        a: &Self,
        sa: Side,
        b: &Self,
        sb: Side,
        radii: [f64; 2],
    ) -> Res<[Vec<f64>; 2]> {
        let n = sa.span(a);
        if n != sb.span(b) {
            return Err("round needs matching station counts".into());
        }
        let mut cuts = [Vec::with_capacity(n + 1), Vec::with_capacity(n + 1)];
        for i in 0..=n {
            let r = radii[0] + (radii[1] - radii[0]) * i as f64 / n as f64;
            let x = Rail::new((0..=sa.width(a)).map(|j| sa.at(a, i, j)).collect())?;
            let y = Rail::new((0..=sb.width(b)).map(|j| sb.at(b, i, j)).collect())?;
            if x.p[0].distance(y.p[0]) > 1e-6 {
                return Err(format!("round needs coincident edges at station {i}"));
            }
            let (mut j, mut k) = (0, 0);
            let mut result = None;
            for _ in 0..20 {
                let u = (x.p[j + 1] - x.p[j]).normalize();
                let v = (y.p[k + 1] - y.p[k]).normalize();
                let n = u.cross(v);
                let sine = n.length();
                if sine < 1e-5 {
                    return Err(format!("round requires a corner at station {i}"));
                }
                let n = n / sine;
                let p = x.p[j] + n.cross(u) * r;
                let q = y.p[k] + v.cross(n) * r;
                let t = (q - p).cross(v).dot(n) / sine;
                let w = (q - p).cross(u).dot(n) / sine;
                let (d, e) = (x.d[j] + t, y.d[k] + w);
                if d <= 0. || e <= 0. || d >= x.len() || e >= y.len() {
                    return Err(format!("fillet exceeds available section at station {i}"));
                }
                let next = (
                    x.d.partition_point(|&s| s < d) - 1,
                    y.d.partition_point(|&s| s < e) - 1,
                );
                if next == (j, k) {
                    if (p + u * t).distance(q + v * w) > 1e-6 {
                        return Err(format!(
                            "noncoplanar fillet sections at station {i}, use bodyblend"
                        ));
                    }
                    result = Some([d, e]);
                    break;
                }
                (j, k) = next;
            }
            let [x, y] =
                result.ok_or_else(|| format!("ambiguous fillet contact at station {i}"))?;
            cuts[0].push(x);
            cuts[1].push(y);
        }
        Ok(cuts)
    }

    pub fn circular(
        a: &Self,
        sa: Side,
        b: &Self,
        sb: Side,
        radii: [f64; 2],
        steps: usize,
    ) -> Res<Self> {
        let m = sa.span(a);
        let mut arcs = Vec::with_capacity(m + 1);
        for j in 0..=m {
            let t = j as f64 / m as f64;
            let r = radii[0] + (radii[1] - radii[0]) * t;
            let (p, q) = (sa.jet(a, t), sb.jet(b, t));
            let chord = q.p - p.p;
            let axis = (-p.d)
                .cross(q.d)
                .try_normalize()
                .ok_or("undefined fillet plane")?;
            let h2 = r * r - 0.25 * chord.length_squared();
            if h2 <= 0. {
                return Err(format!("radius below half-chord at station {j}"));
            }
            let c = p.p.lerp(q.p, 0.5)
                + axis
                    .cross(chord)
                    .try_normalize()
                    .ok_or("zero fillet chord")?
                    * h2.sqrt();
            let (u, v) = (p.p - c, q.p - c);
            let error = axis
                .cross(u)
                .angle_between(-p.d)
                .max(axis.cross(v).angle_between(q.d))
                .to_degrees();
            if !error.is_finite() || error > 1. {
                return Err(format!(
                    "fillet tangency error {error:.5} deg at station {j}, refine host or use bodyblend"
                ));
            }
            arcs.push((p.p, q.p, c, axis, u, u.angle_between(v)));
        }
        let mut out = Self::build(steps, m, |i, j| {
            let (p, q, c, axis, r, angle) = arcs[j];
            Ok(if i == 0 {
                p
            } else if i == steps {
                q
            } else {
                c + DQuat::from_axis_angle(axis, angle * i as f64 / steps as f64) * r
            })
        })?;
        if out.normal(0, 0)?.dot(sa.normal(a, 0.)?) < 0. {
            out.hand = -1.;
        }
        for j in 0..=m {
            let t = j as f64 / m as f64;
            if out.normal(0, j)?.dot(sa.normal(a, t)?) <= 0.
                || out.normal(steps, j)?.dot(sb.normal(b, t)?) <= 0.
            {
                return Err("opposite-facing fillet hosts".into());
            }
        }
        Ok(out)
    }
}

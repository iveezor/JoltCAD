//! Authored curves and a camera-independent arc-length table. A span always
//! refers to the source controls or knot interval, never to display triangles.
use super::*;
use glam::{DVec3, DVec4};

#[derive(Clone, Debug)]
enum Kind {
    Line,
    Bezier,
    Spline {
        degree: usize,
        knots: Vec<f64>,
        rational: bool,
    },
    Arc(f64),
}

#[derive(Clone, Debug)]
pub(super) struct Curve {
    kind: Kind,
    controls: Vec<DVec4>, // Cartesian coordinates and weight
    pub(super) closed: bool,
    spans: Vec<f64>,
    // (parameter, absolute distance). The table only accelerates inversion.
    table: Vec<(f64, f64)>,
    pub(super) stops: Vec<f64>, // normalized distances at nonempty spans
    pub(super) length: f64,
}

fn control(v: &str, rational: bool) -> Res<DVec4> {
    let values = v.split(',').take(5).collect::<Vec<_>>();
    let [a, b, c, rest @ ..] = values.as_slice() else {
        return Err("expected x,y,z[,weight]".into());
    };
    let weight = match rest {
        [] => 1.,
        [w] if rational => between(w, 1e-4, 1e4)?,
        _ => return Err("only nurbs accepts a positive fourth weight".into()),
    };
    Ok(vec3(&[a, b, c])?.as_dvec3().extend(weight as f64))
}

fn knot(v: &str) -> Res<f64> {
    v.parse::<f64>()
        .ok()
        .filter(|n| n.abs() <= 1e6)
        .ok_or_else(|| "expected finite knot within ±1e6".into())
}

impl Curve {
    fn parse(args: &[&str]) -> Res<Self> {
        let [kind, rest @ ..] = args else {
            return Err("curve3d needs a kind and controls".into());
        };
        let (coords, o) = options(rest)?;
        if !(2..=512).contains(&coords.len()) {
            return Err("expected 2..512 controls".into());
        }
        let mut controls = coords
            .iter()
            .map(|p| control(p, *kind == "nurbs"))
            .collect::<Res<Vec<_>>>()?;
        let mut closed = o.flag("closed", false)?;
        let kind = match *kind {
            "line" => {
                o.check(&["closed"])?;
                if closed && controls.first() != controls.last() {
                    controls.push(controls[0]);
                }
                Kind::Line
            }
            "bezier" => {
                o.check(&["closed"])?;
                Kind::Bezier
            }
            "bspline" | "nurbs" => {
                o.check(&["degree", "knots", "closed"])?;
                let degree = o.count("degree", 3, 1, 7)?;
                let n = controls.len();
                if n <= degree {
                    return Err("more controls needed for this degree".into());
                }
                let knots = if let Some(k) = o.get("knots") {
                    k.split(',')
                        .take(n + degree + 2)
                        .map(knot)
                        .collect::<Res<Vec<_>>>()?
                } else {
                    (0..n + degree + 1)
                        .map(|i| {
                            i.saturating_sub(degree).min(n - degree) as f64 / (n - degree) as f64
                        })
                        .collect()
                };
                Kind::Spline {
                    degree,
                    knots,
                    rational: *kind == "nurbs",
                }
            }
            "arc" => {
                o.check(&["angle"])?;
                let angle = o.number("angle", 360., -360., 360.)?;
                if angle.abs() < 0.001 || controls.len() != 3 {
                    return Err("arc needs center, start, axis, nonzero angle within ±360".into());
                }
                closed = angle.abs() == 360.;
                Kind::Arc((angle as f64).to_radians())
            }
            _ => return Err("expected line, bezier, bspline, nurbs or arc".into()),
        };
        let mut result = Self {
            kind,
            controls,
            closed,
            spans: vec![],
            stops: vec![],
            table: vec![],
            length: 0.,
        };
        result.rebuild()?;
        Ok(result)
    }
    fn rebuild(&mut self) -> Res<()> {
        let n = self.controls.len();
        let fail = "invalid or repeated path controls";
        if self
            .controls
            .iter()
            .any(|p| !p.is_finite() || p.abs().max_element() > 1e6)
        {
            return Err("control out of range".into());
        }
        if !matches!(self.kind, Kind::Arc(_))
            && self.closed
            && self.controls[0].truncate() != self.controls[n - 1].truncate()
        {
            return Err("closed curve must end at its first control".into());
        }
        self.spans = match &self.kind {
            Kind::Arc(_) => {
                let a = self.controls[0].truncate();
                let r = self.controls[1].truncate() - a;
                let normal = self.controls[2]
                    .truncate()
                    .try_normalize()
                    .ok_or("zero arc axis")?;
                if r.length() < 1e-7 || r.normalize().dot(normal).abs() > 1e-6 {
                    return Err("arc start radius must be perpendicular to axis".into());
                }
                self.controls[2] = normal.extend(1.);
                vec![0., 1.]
            }
            Kind::Line | Kind::Bezier => {
                let stride = if matches!(self.kind, Kind::Bezier) {
                    3
                } else {
                    1
                };
                if !(n - 1).is_multiple_of(stride) {
                    return Err("cubic bezier requires 3n+1 controls".into());
                }
                let count = (n - 1) / stride;
                (0..=count).map(|i| i as f64 / count as f64).collect()
            }
            Kind::Spline { degree, knots, .. } => {
                let d = *degree;
                if knots.len() != n + d + 1
                    || knots.windows(2).any(|p| p[1] < p[0])
                    || knots[d] != knots[0]
                    || knots[n] != knots[n + d]
                    || knots[d] >= knots[d + 1]
                    || knots[n - 1] >= knots[n]
                    || knots[1..n + d].windows(d + 1).any(|p| p[0] == p[d])
                {
                    return Err("need n+degree+1 clamped, nondecreasing knots; interior multiplicity at most degree".into());
                }
                let len = knots[n] - knots[d];
                let mut s = knots[d..=n]
                    .iter()
                    .map(|u| (*u - knots[d]) / len)
                    .collect::<Vec<_>>();
                s.dedup();
                if s.windows(2).any(|p| p[1] - p[0] < 1e-10) {
                    return Err("knot spans too close".into());
                }
                s
            }
        };
        self.table.clear();
        self.table.push((0., 0.));
        self.stops.clear();
        self.stops.push(0.);
        self.length = 0.;
        for i in 0..self.spans.len() - 1 {
            let (a, b) = (self.spans[i], self.spans[i + 1]);
            let old = self.length;
            if matches!(self.kind, Kind::Line | Kind::Arc(_)) {
                self.length += match self.kind {
                    Kind::Arc(angle) => {
                        angle.abs()
                            * self.controls[1]
                                .truncate()
                                .distance(self.controls[0].truncate())
                    }
                    _ => self.controls[i]
                        .truncate()
                        .distance(self.controls[i + 1].truncate()),
                };
                self.table.push((b, self.length));
            } else {
                // Integrating each knot interval separately avoids evaluating
                // across a derivative jump, including C0 joins.
                self.integrate(a, b, self.integral(a, b), 0)?;
            }
            if !self.length.is_finite() || self.length - old <= 1e-8 {
                return Err(fail.into());
            }
            self.stops.push(self.length);
        }
        for s in &mut self.stops {
            *s /= self.length;
        }
        Ok(())
    }
    fn eval(&self, t: f64) -> (DVec3, DVec3) {
        self.eval_side(t, false)
    }
    fn eval_side(&self, t: f64, left: bool) -> (DVec3, DVec3) {
        let t = t.clamp(0., 1.);
        let pos = |i: usize| self.controls[i].truncate();
        match &self.kind {
            Kind::Arc(angle) => {
                let radius = pos(1) - pos(0);
                let (s, c) = (angle * t).sin_cos();
                let delta = radius * c + pos(2).cross(radius) * s;
                (
                    if self.closed && t == 1. {
                        pos(1)
                    } else {
                        pos(0) + delta
                    },
                    pos(2).cross(delta) * *angle,
                )
            }
            Kind::Line | Kind::Bezier => {
                let m = self.spans.len() - 1;
                let scaled = t * m as f64;
                let k = if left {
                    (scaled.ceil() as usize).saturating_sub(1).min(m - 1)
                } else {
                    (scaled.floor() as usize).min(m - 1)
                };
                let u = (scaled - k as f64).clamp(0., 1.);
                if matches!(self.kind, Kind::Line) {
                    return (pos(k).lerp(pos(k + 1), u), (pos(k + 1) - pos(k)) * m as f64);
                }
                let [a, b, c, d] = [0, 1, 2, 3].map(|i| pos(3 * k + i));
                let (ab, bc, cd) = (a.lerp(b, u), b.lerp(c, u), c.lerp(d, u));
                let (p, q) = (ab.lerp(bc, u), bc.lerp(cd, u));
                (p.lerp(q, u), (q - p) * (3 * m) as f64)
            }
            Kind::Spline { degree, knots, .. } => {
                let d = *degree;
                let n = self.controls.len();
                let span = knots[n] - knots[d];
                let u = (t * span + knots[d]).clamp(knots[d], knots[n]);
                let k = if left {
                    knots
                        .partition_point(|&v| v < u)
                        .saturating_sub(1)
                        .clamp(d, n - 1)
                } else {
                    knots
                        .partition_point(|&v| v <= u)
                        .saturating_sub(1)
                        .clamp(d, n - 1)
                };
                let mut p = [DVec4::ZERO; 8];
                let mut deriv = p;
                for (j, out) in p.iter_mut().enumerate().take(d + 1) {
                    let v = self.controls[k - d + j];
                    *out = (v.truncate() * v.w).extend(v.w);
                }
                // Differentiate the homogeneous de Boor recurrence and then
                // apply the quotient rule. Degree is bounded to seven.
                for r in 1..=d {
                    for j in (r..=d).rev() {
                        let i = k - d + j;
                        let h = knots[i + d + 1 - r] - knots[i];
                        let alpha = (u - knots[i]) / h;
                        deriv[j] = deriv[j - 1].lerp(deriv[j], alpha) + (p[j] - p[j - 1]) / h;
                        p[j] = p[j - 1].lerp(p[j], alpha);
                    }
                }
                let q = p[d].truncate() / p[d].w;
                (q, (deriv[d].truncate() - q * deriv[d].w) * (span / p[d].w))
            }
        }
    }
    fn integral(&self, a: f64, b: f64) -> f64 {
        // Five-point Gauss-Legendre quadrature.
        let (mid, half) = ((a + b) * 0.5, (b - a) * 0.5);
        let speed = |u| self.eval(mid + half * u).1.length();
        half * (0.5688888888888889 * speed(0.)
            + 0.47862867049936647 * (speed(-0.5384693101056831) + speed(0.5384693101056831))
            + 0.23692688505618908 * (speed(-0.906179845938664) + speed(0.906179845938664)))
    }
    fn integrate(&mut self, a: f64, b: f64, whole: f64, depth: usize) -> Res<()> {
        if self.table.len() > 16384 || !whole.is_finite() {
            return Err("curve integration exceeds limits".into());
        }
        let mid = (a + b) * 0.5;
        let (l, r) = (self.integral(a, mid), self.integral(mid, b));
        if (l + r - whole).abs() <= 1e-11 + 1e-8 * (l + r) {
            self.length += l + r;
            self.table.push((b, self.length));
            return Ok(());
        }
        if depth >= 22 {
            return Err("ill-conditioned curve weights or knots".into());
        }
        self.integrate(a, mid, l, depth + 1)?;
        self.integrate(mid, b, r, depth + 1)
    }
    fn parameter(&self, s: f64) -> f64 {
        if s <= 0. || s >= 1. || matches!(self.kind, Kind::Arc(_)) {
            return s.clamp(0., 1.);
        }
        let d = s * self.length;
        let k = self
            .table
            .partition_point(|&(_, a)| a < d)
            .clamp(1, self.table.len() - 1);
        let ((a, start), (b, end)) = (self.table[k - 1], self.table[k]);
        if d <= start {
            return a;
        }
        if d >= end {
            return b;
        }
        let mut t = a + (b - a) * (d - start) / (end - start);
        if matches!(self.kind, Kind::Line) {
            return t;
        }
        let (mut lo, mut hi) = (a, b);
        for _ in 0..18 {
            let delta = start + self.integral(a, t) - d;
            if delta.abs() < 1e-11 + self.length * 1e-10 {
                break;
            }
            if delta < 0. {
                lo = t;
            } else {
                hi = t;
            }
            let next = t - delta / self.eval(t).1.length();
            t = if next > lo && next < hi {
                next
            } else {
                (lo + hi) * 0.5
            };
        }
        t
    }
    fn side_tangent(&self, t: f64, left: bool) -> DVec3 {
        let (q, deriv) = self.eval_side(t, left);
        let d_len = deriv.length();
        // Analytic first derivative handles large coordinates and short spans
        // without cancellation; only fall back when the speed vanishes.
        let scale = self.length.max(1e-12);
        if d_len > scale * 1e-12 {
            return deriv / d_len;
        }
        if matches!(self.kind, Kind::Bezier) {
            let m = self.spans.len() - 1;
            let scaled = t * m as f64;
            let k = if left {
                (scaled.ceil() as usize).saturating_sub(1).min(m - 1)
            } else {
                (scaled.floor() as usize).min(m - 1)
            };
            let u = (scaled - k as f64).clamp(0., 1.);
            let [a, b, c, d] = [0, 1, 2, 3].map(|i| self.controls[3 * k + i].truncate());
            let candidates = if !left && u <= 1e-12 {
                [b - a, c - a, d - a]
            } else if left && u >= 1. - 1e-12 {
                [d - c, d - b, d - a]
            } else {
                // Interior zero-velocity point: C''(u) reverses sign across a
                // cusp while C'''(u) keeps the same direction across an inflection.
                let d2 = (1. - u) * (c - 2. * b + a) + u * (d - 2. * c + b);
                let d3 = d - 3. * c + 3. * b - a;
                [if left { -d2 } else { d2 }, d3, DVec3::ZERO]
            };
            for v in candidates {
                if let Some(unit) = v.try_normalize() {
                    return unit;
                }
            }
        }
        // Fallback for degenerate spline controls: stay inside the adjacent span.
        let span = if left {
            self.spans
                .partition_point(|&u| u < t)
                .saturating_sub(1)
                .min(self.spans.len() - 2)
        } else {
            self.spans
                .partition_point(|&u| u <= t)
                .saturating_sub(1)
                .min(self.spans.len() - 2)
        };
        let target = if left {
            self.spans[span]
        } else {
            self.spans[span + 1]
        };
        let reach = (target - t).abs();
        for frac in [1e-4, 1e-2, 0.25] {
            let dt = reach * frac;
            if dt <= 0. {
                break;
            }
            let delta = if left {
                q - self.eval_side(t - dt, true).0
            } else {
                self.eval_side(t + dt, false).0 - q
            };
            if let Some(unit) = delta.try_normalize() {
                return unit;
            }
        }
        deriv.normalize_or_zero()
    }
    fn tangent_at(&self, t: f64) -> Res<Vec3> {
        // Snap within tiny parameter tolerance of a span boundary so corners
        // average the left and right unit tangents consistently.
        let mut t = t.clamp(0., 1.);
        let idx = self.spans.partition_point(|&u| u < t);
        for candidate in [idx.saturating_sub(1), idx.min(self.spans.len() - 1)] {
            let s = self.spans[candidate];
            let lo = if candidate > 0 {
                s - self.spans[candidate - 1]
            } else {
                1.
            };
            let hi = if candidate + 1 < self.spans.len() {
                self.spans[candidate + 1] - s
            } else {
                1.
            };
            if (t - s).abs() <= 1e-12_f64.min(lo.min(hi) * 0.25) {
                t = s;
                break;
            }
        }
        let a = if t < 1. {
            self.side_tangent(t, false)
        } else if self.closed {
            self.side_tangent(0., false)
        } else {
            DVec3::ZERO
        };
        let b = if t > 0. {
            self.side_tangent(t, true)
        } else if self.closed {
            self.side_tangent(1., true)
        } else {
            DVec3::ZERO
        };
        if a != DVec3::ZERO && b != DVec3::ZERO && a.dot(b) < -0.9999 {
            return Err("path cusp, split the guide into separate branches".into());
        }
        (a + b)
            .as_vec3()
            .try_normalize()
            .ok_or_else(|| "undefined path tangent".into())
    }
    pub(super) fn at(&self, s: f64) -> Vec3 {
        self.eval(self.parameter(s)).0.as_vec3()
    }
    pub(super) fn at_and_tangent(&self, s: f64) -> Res<(Vec3, Vec3)> {
        let t = self.parameter(s);
        Ok((self.eval(t).0.as_vec3(), self.tangent_at(t)?))
    }
    fn endpoint(&self, end: bool) -> Res<(DVec3, DVec3)> {
        if self.closed {
            return Err("closed curves have no free endpoint".into());
        }
        Ok(self.eval(if end { 1. } else { 0. }))
    }
    fn edit_point(&mut self, i: usize, p: &str, smooth: bool) -> Res<()> {
        let n = self.controls.len();
        if i >= n {
            return Err("control index out of range".into());
        }
        let rational = matches!(self.kind, Kind::Spline { rational: true, .. });
        let mut pt = control(p, rational)?;
        if rational && p.matches(',').count() == 2 {
            pt.w = self.controls[i].w;
        }
        if smooth {
            if !matches!(self.kind, Kind::Bezier) {
                return Err("smooth applies to bezier handles".into());
            }
            let delta = pt - self.controls[i];
            if i.is_multiple_of(3) {
                if i > 0 {
                    self.controls[i - 1] += delta;
                } else if self.closed {
                    self.controls[n - 2] += delta;
                }
                if i + 1 < n {
                    self.controls[i + 1] += delta;
                } else if self.closed {
                    self.controls[1] += delta;
                }
            } else {
                let a = if i % 3 == 1 { i - 1 } else { i + 1 };
                let b = if a == 0 {
                    if !self.closed {
                        return Err("no opposite endpoint handle".into());
                    }
                    n - 2
                } else if a == n - 1 {
                    if !self.closed {
                        return Err("no opposite endpoint handle".into());
                    }
                    1
                } else {
                    2 * a - i
                };
                self.controls[b] = 2. * self.controls[a] - pt;
            }
        }
        self.controls[i] = pt;
        if self.closed && !matches!(self.kind, Kind::Arc(_)) && (i == 0 || i == n - 1) {
            self.controls[n - 1 - i] = pt;
        }
        self.rebuild()
    }
    fn join(&mut self, end: bool, other: &Self, other_end: bool, mode: &str) -> Res<()> {
        if self.closed || matches!(self.kind, Kind::Arc(_)) {
            return Err("join needs a free editable destination endpoint".into());
        }
        let (p, mut tangent) = other.endpoint(other_end)?;
        if end == other_end {
            tangent = -tangent;
        }
        let n = self.controls.len();
        let (i, j) = if end { (n - 1, n - 2) } else { (0, 1) };
        let prev = self.controls[i].truncate();
        let len = self.controls[j].truncate().distance(prev);
        let delta = p - prev;
        self.controls[i] = p.extend(self.controls[i].w);
        if mode == "c0" {
            if matches!(self.kind, Kind::Bezier) {
                self.controls[j] += delta.extend(0.);
            }
        } else {
            let unit = tangent.try_normalize().ok_or("joining tangent is zero")?;
            let a = if end { -unit } else { unit };
            self.controls[j] = (p + a).extend(self.controls[j].w);
            let target = match mode {
                "g1" => len,
                "c1" => tangent.length() / self.endpoint(end)?.1.length(),
                _ => return Err("continuity must be c0, g1 or c1".into()),
            };
            if !target.is_finite() || target <= 1e-9 {
                return Err("invalid continuity handle".into());
            }
            self.controls[j] = (p + a * target).extend(self.controls[j].w);
        }
        self.rebuild()
    }
}

pub(super) fn source<'a>(s: &'a Scene, k: &str) -> Res<&'a Curve> {
    lookup(&s.paths.curves, k, "curve")
}
pub(super) fn change(s: &mut Scene, fields: &[&str]) -> Res<()> {
    let [op, k, rest @ ..] = fields else {
        return Err("missing curve id".into());
    };
    id(k)?;
    let c = if *op == "curve3d" {
        fresh_source(s, k)?;
        Curve::parse(rest)?
    } else {
        let mut c = source(s, k)?.clone();
        let end = |v: &str| match v {
            "start" => Ok(false),
            "end" => Ok(true),
            _ => Err("expected start or end"),
        };
        match (*op, rest) {
            ("curvept", [i, p, tail @ ..]) if matches!(tail, [] | ["smooth"]) => {
                let index = integer(i, 0, c.controls.len() - 1)?;
                c.edit_point(index, p, !tail.is_empty())?;
            }
            ("curveknot", [i, v]) => {
                let Kind::Spline { knots, .. } = &mut c.kind else {
                    return Err("expected bspline or nurbs".into());
                };
                let index = integer(i, 0, knots.len() - 1)?;
                knots[index] = knot(v)?;
                c.rebuild()?;
            }
            ("curvejoin", [e, other, f, mode]) => {
                c.join(end(e)?, source(s, other)?, end(f)?, mode)?
            }
            _ => return Err("see help curvept, curveknot or curvejoin".into()),
        }
        c
    };
    let state = Arc::make_mut(&mut s.paths);
    let old = state.curves.get(*k).map_or(0, |old| old.table.len());
    state.lut_count = state.lut_count - old + c.table.len();
    if state.lut_count > 262144 {
        return Err("curve table budget exceeded".into());
    }
    state.curves.insert(k.to_string(), Arc::new(c));
    Ok(())
}
pub(super) fn info(s: &Scene, k: &str, rest: &[&str]) -> Res<String> {
    let c = source(s, k)?;
    let kind = match c.kind {
        Kind::Line => "line",
        Kind::Arc(_) => "arc",
        Kind::Bezier => "bezier",
        Kind::Spline { rational: true, .. } => "nurbs",
        _ => "bspline",
    };
    let header = format!(
        "{k} kind={kind} controls={} spans={} closed={} length_m={:.10}",
        c.controls.len(),
        c.spans.len() - 1,
        c.closed,
        c.length
    );
    match rest {
        [] => {
            let tail = match &c.kind {
                Kind::Spline { degree, knots, .. } => format!(" degree={degree} knots={knots:?}"),
                Kind::Arc(a) => format!(" angle={}", a.to_degrees()),
                _ => String::new(),
            };
            Ok(format!("{header}{tail}"))
        }
        ["point", idx] => {
            let i = integer(idx, 0, c.controls.len() - 1)?;
            let p = c.controls[i];
            Ok(format!(
                "{k} control={i} xyz={:?} weight={}",
                p.truncate().as_vec3().to_array(),
                p.w
            ))
        }
        ["span", idx] => {
            let i = integer(idx, 0, c.spans.len() - 2)?;
            Ok(format!(
                "{k}.{i} parameter={:.9}..{:.9} distance_m={:.9}..{:.9}",
                c.spans[i],
                c.spans[i + 1],
                c.stops[i] * c.length,
                c.stops[i + 1] * c.length
            ))
        }
        [how, v] if matches!(*how, "distance" | "fraction" | "parameter") => {
            let x = if *how == "distance" {
                v.parse::<f64>()
                    .ok()
                    .filter(|n| n.is_finite())
                    .ok_or("expected finite distance")?
            } else {
                knot(v)?
            };
            if !(0.0..=if *how == "distance" { c.length } else { 1. }).contains(&x) {
                return Err("position outside curve".into());
            }
            let t = match *how {
                "distance" => c.parameter(x / c.length),
                "fraction" => c.parameter(x),
                _ => x,
            };
            let (p, d) = c.eval(t);
            let span = c
                .spans
                .partition_point(|&s| s <= t)
                .saturating_sub(1)
                .min(c.spans.len() - 2);
            Ok(format!(
                "{k}.{span} parameter={t:.10} xyz={:?} tangent={:?} speed={:.9}",
                p.as_vec3().to_array(),
                d.normalize_or_zero().as_vec3().to_array(),
                d.length()
            ))
        }
        _ => Err("curveinfo id [point i|span i|distance meters|fraction s|parameter t]".into()),
    }
}

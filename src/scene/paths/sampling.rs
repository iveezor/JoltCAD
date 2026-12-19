//! Error budgets are per evaluation; a display request never mutates the
//! controls, arc-length table or quality of an existing mesh.
use super::*;

pub(super) const MAX_STATIONS: usize = 4096;
#[derive(Clone, Copy)]
pub(super) struct Quality {
    pub chord: f32,
    pub angle: f32,
    pub ppm: f32,
    pub level: u8,
}
impl Quality {
    pub fn read(o: &Opts) -> Res<Self> {
        Self::read_scaled(o, 1., None)
    }
    pub fn read_scaled(o: &Opts, scale: f32, pixel_span: Option<(usize, f32)>) -> Res<Self> {
        let (level, err, angle) = match o.value("quality", "edit") {
            "edit" => (1, 0.00025, 12.),
            "render" => (2, 0.000045, 6.),
            "delivery" => (0, 0.001, 24.),
            _ => return Err("quality expects edit, render or delivery".into()),
        };
        let importance = o.number("importance", 1., 0.1, 10.)?;
        let mut chord = o.number("chord", err, 1e-7, 1e5)?;
        let mut turn = o.number("turn", angle, 0.5, 90.)?.to_radians();
        let pixel_span = match pixel_span {
            Some(v) => Some(v),
            None if o.contains_key("pixels") => Some((
                o.count("pixels", 0, 1, 32768)?,
                o.number("span", 1., 1e-5, 1e6)?,
            )),
            None => {
                if o.contains_key("span") || o.contains_key("pixel") {
                    return Err("span and pixel need pixels".into());
                }
                None
            }
        };
        let ppm = if let Some((pixels, world_span)) = pixel_span {
            let local_span = world_span / scale;
            if !local_span.is_finite() || local_span <= 0. {
                return Err("span must be positive and finite".into());
            }
            let ppm = pixels as f32 / local_span;
            let projected = o.number("pixel", 0.5, 0.01, 8.)? / ppm;
            // Distant curves can spend less of the normal-change budget too.
            turn *= ((projected / chord).max(1.)).sqrt().min(3.);
            chord = chord.max(projected);
            ppm
        } else {
            0.
        };
        Ok(Self {
            level,
            chord: chord / importance,
            angle: (turn / importance.sqrt()).min(std::f32::consts::FRAC_PI_2),
            ppm,
        })
    }
    pub fn arc(self, radius: f32, radians: f32, min: usize, max: usize) -> Res<usize> {
        if !radius.is_finite() || radius <= 0. {
            return Err("arc radius must be positive".into());
        }
        let theta = (2.
            * (1. - self.chord as f64 / radius as f64)
                .clamp(-1., 1.)
                .acos())
        .min(self.angle as f64);
        let k = ((radians as f64 / theta - 1e-6).ceil() as usize).max(min);
        if k > max {
            return Err(format!(
                "arc exceeds {max} segments; increase chord or turn"
            ));
        }
        Ok(k)
    }
}

pub(super) fn normalize_stops(stops: &mut Vec<f64>) -> Res<()> {
    if stops.len() > MAX_STATIONS * 4 || stops.iter().any(|s| !(0.0..=1.).contains(s)) {
        return Err("invalid or excessive stations".into());
    }
    stops.sort_by(f64::total_cmp);
    stops.dedup_by(|a, b| (*a - *b).abs() < 1e-10);
    if stops.first() != Some(&0.) || stops.last() != Some(&1.) || stops.len() > MAX_STATIONS {
        return Err("stations must cover 0..1 within 4096 samples".into());
    }
    Ok(())
}

/// Test quarter stations as well as the midpoint: a cubic inflection can
/// cross the chord exactly at the midpoint. Each lane is a rail or a patch
/// column, so a straight centreline cannot hide a curling silhouette.
pub(super) fn adaptive_eval(
    mut stops: Vec<f64>,
    q: Quality,
    mut eval: impl FnMut(f64) -> Res<Vec<Vec3>>,
) -> Res<(Vec<f64>, Vec<Vec<Vec3>>)> {
    normalize_stops(&mut stops)?;
    let cos_angle = q.angle.cos();
    let mut visits = 0;
    let mut sample = |s: f64| -> Res<Vec<Vec3>> {
        crate::operation::checkpoint()?;
        let pts = eval(s)?;
        visits += pts.len();
        if visits > 1_500_000
            || pts.is_empty()
            || pts
                .iter()
                .any(|p| !p.is_finite() || p.abs().max_element() > 1e6)
        {
            return Err("path evaluation exceeds work or coordinate limits".into());
        }
        Ok(pts)
    };
    let mut out = vec![0.];
    let first_sample = sample(0.)?;
    let mut values = vec![first_sample];
    for s in stops.windows(2) {
        let mut stack = vec![(s[0], s[1], values.last().unwrap().clone(), sample(s[1])?, 0)];
        while let Some((a, b, p, r, depth)) = stack.pop() {
            let mid = (a + b) * 0.5;
            let probes = [
                sample((a + mid) * 0.5)?,
                sample(mid)?,
                sample((b + mid) * 0.5)?,
            ];
            if p.len() != r.len() || probes.iter().any(|row| row.len() != p.len()) {
                return Err("inconsistent patch columns".into());
            }
            // Compare transverse directions as well as longitudinal bend.
            // Ruled patches can twist while all individual rails stay straight.
            let twists = (1..p.len()).any(|i| {
                let e0 = p[i] - p[i - 1];
                let e1 = r[i] - r[i - 1];
                e0.length().min(e1.length()) > q.chord * 0.25
                    && e0.normalize_or_zero().dot(e1.normalize_or_zero()) < cos_angle
            });
            let split = twists
                || (0..p.len()).any(|i| {
                    let chord = r[i] - p[i];
                    let d = chord.length_squared();
                    let mut prev = None;
                    let mut first = None;
                    let mut last = p[i];
                    let mut bend = false;
                    let mut travel = 0_f32;
                    let noise =
                        (p[i].abs().max(r[i].abs()).max_element() * f32::EPSILON * 4.).max(1e-10);
                    for pt in [probes[0][i], probes[1][i], probes[2][i], r[i]] {
                        let ratio = if d > 0. {
                            ((pt - p[i]).dot(chord) / d).clamp(0., 1.)
                        } else {
                            0.
                        };
                        let error = pt.distance(p[i] + chord * ratio);
                        if error > q.chord.max(noise) {
                            return true;
                        }
                        let seg = pt - last;
                        let seg_len = seg.length();
                        travel += seg_len;
                        if seg_len > noise * 2. {
                            let tangent = seg / seg_len;
                            if let Some(v) = prev
                                && tangent.dot(v) < cos_angle
                            {
                                bend = true;
                            }
                            if let Some(v) = first
                                && tangent.dot(v) < cos_angle
                            {
                                bend = true;
                            }
                            prev = Some(tangent);
                            first.get_or_insert(tangent);
                        }
                        last = pt;
                    }
                    bend && travel > noise * 8.
                });
            if split {
                if depth >= 20 || stack.len() + out.len() >= MAX_STATIONS {
                    return Err(
                        "adaptive limit reached; loosen tolerance or split at a cusp".into(),
                    );
                }
                let [_, m, _] = probes;
                stack.push((mid, b, m.clone(), r, depth + 1));
                stack.push((a, mid, p, m, depth + 1));
            } else {
                out.push(b);
                if out.len() > MAX_STATIONS {
                    return Err("more than 4096 samples on one guide".into());
                }
                values.push(r);
            }
        }
    }
    Ok((out, values))
}
pub(super) fn adaptive(
    stops: Vec<f64>,
    q: Quality,
    eval: impl FnMut(f64) -> Res<Vec<Vec3>>,
) -> Res<Vec<f64>> {
    Ok(adaptive_eval(stops, q, eval)?.0)
}

#[derive(Clone, Debug)]
pub(super) struct Law(Vec<(f64, f32)>);
impl Law {
    pub fn read(o: &Opts, k: &str, default: f32, lo: f32, hi: f32) -> Res<Self> {
        let Some(v) = o.get(k) else {
            return Ok(Self(vec![(0., default), (1., default)]));
        };
        if !v.contains(':') {
            let x = between(v, lo, hi)?;
            return Ok(Self(vec![(0., x), (1., x)]));
        }
        let mut pairs = Vec::new();
        for token in v.split(',') {
            let (s, x) = token
                .split_once(':')
                .ok_or("expected 0:value,...,1:value")?;
            let t = between(s, 0., 1.)? as f64;
            if pairs.len() >= 64 || pairs.last().is_some_and(|&(a, _)| t <= a) {
                return Err(format!("{k} needs at most 64 increasing keys"));
            }
            pairs.push((t, between(x, lo, hi)?));
        }
        if pairs.first().map(|p| p.0) != Some(0.) || pairs.last().map(|p| p.0) != Some(1.) {
            return Err(format!("{k} must start at 0 and end at 1"));
        }
        Ok(Self(pairs))
    }
    pub fn at(&self, t: f64) -> f32 {
        let (lo, hi, u) = bracket_by(&self.0, t, |p| p.0);
        self.0[lo].1 + (self.0[hi].1 - self.0[lo].1) * u as f32
    }
    pub fn min(&self) -> f32 {
        self.0.iter().map(|p| p.1).fold(f32::INFINITY, f32::min)
    }
    pub fn max(&self) -> f32 {
        self.0.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max)
    }
    pub fn stops(&self) -> impl Iterator<Item = f64> + '_ {
        self.0.iter().map(|p| p.0)
    }
}

pub(super) fn project_axis(v: Vec3, t: Vec3) -> Res<Vec3> {
    (v - t * v.dot(t))
        .try_normalize()
        .ok_or_else(|| "frame axis parallel to guide".into())
}
pub(super) fn transport(x: Vec3, from: Vec3, to: Vec3) -> Res<Vec3> {
    if from.dot(to) < -0.9999 {
        return Err("cusp in guide, split or round the bend".into());
    }
    project_axis(Quat::from_rotation_arc(from, to) * x, to)
}
pub(super) fn frames(
    tangents: &[Vec3],
    stops: &[f64],
    up: Option<Vec3>,
    closed: bool,
) -> Res<Vec<Vec3>> {
    let t = tangents[0];
    let x = if let Some(axis) = up {
        project_axis(axis, t)?
    } else {
        project_axis(if t.x.abs() < 0.9 { Vec3::X } else { Vec3::Y }, t)?
    };
    let mut out = vec![x];
    for pair in tangents.windows(2) {
        out.push(transport(*out.last().unwrap(), pair[0], pair[1])?);
    }
    if closed {
        // Distribute holonomy around the loop in physical distance. Reuse
        // the first ring at the seam to keep welded positions bit-identical.
        let end = *out.last().unwrap();
        let angle = t.dot(end.cross(x)).atan2(end.dot(x));
        for ((axis, &tan), &s) in out.iter_mut().zip(tangents).zip(stops) {
            *axis = Quat::from_axis_angle(tan, angle * s as f32) * *axis;
        }
    }
    Ok(out)
}

use super::*;
use crate::surface::key;
use std::collections::{HashMap, HashSet};

// Streaming, bounded histogram. A hundredth of a percentage point through
// 100%, then logarithmic buckets. Peaks and threshold comparisons stay exact.
struct Peak {
    max: f64,
    at: String,
    hist: Vec<usize>,
    count: usize,
}
impl Peak {
    fn new() -> Self {
        Self {
            max: -1.,
            at: String::new(),
            hist: vec![0; 20_000],
            count: 0,
        }
    }
    fn record(&mut self, v: f64, at: impl FnOnce() -> String) -> Res<()> {
        if !v.is_finite() {
            return Err("nonfinite deformation".into());
        }
        let k = if v <= 100. {
            (v * 100.).round() as usize
        } else {
            10000 + ((v / 100.).ln() * 100.).ceil() as usize
        };
        self.hist[k.min(19999)] += 1;
        self.count += 1;
        if v > self.max {
            self.max = v;
            self.at = at();
        }
        Ok(())
    }
    fn p95(&self) -> f64 {
        let mut left = (self.count * 95).div_ceil(100);
        for (i, &n) in self.hist.iter().enumerate() {
            if n >= left {
                return if i <= 10000 {
                    i as f64 / 100.
                } else {
                    100. * ((i - 10000) as f64 / 100.).exp()
                };
            }
            left -= n;
        }
        0.
    }
}
pub(super) fn volume(points: &[Vec3], faces: &[[u32; 3]]) -> f64 {
    let origin = points[0].as_dvec3();
    faces
        .iter()
        .map(|f| {
            let [a, b, c] = f.map(|i| points[i as usize].as_dvec3() - origin);
            a.dot(b.cross(c))
        })
        .sum::<f64>()
        / 6.
}
fn edges(draw: &Draw, points: &[Vec3]) -> Vec<(usize, usize, f64)> {
    let mut points_by_key = HashMap::new();
    let canonical: Vec<_> = draw
        .mesh
        .positions
        .iter()
        .enumerate()
        .map(|(i, &p)| *points_by_key.entry(key(p)).or_insert(i))
        .collect();
    let mut result = vec![];
    let mut seen = HashSet::new();
    for tri in draw.mesh.indices.as_chunks::<3>().0 {
        for i in 0..3 {
            let (a, b) = (tri[i] as usize, tri[(i + 1) % 3] as usize);
            let (x, y) = (canonical[a], canonical[b]);
            if !seen.insert((x.min(y), x.max(y))) {
                continue;
            }
            let l = points[a].as_dvec3().distance(points[b].as_dvec3());
            if l >= 1e-7 {
                result.push((a, b, l));
            }
        }
    }
    result
}
fn matches(id: &str, pattern: &str) -> bool {
    pattern
        .strip_suffix('*')
        .map_or(id == pattern, |p| id.starts_with(p))
}
impl Rig {
    pub(crate) fn strain_sweep(&self, items: &Items, name: &str, opts: &[&str]) -> Res<String> {
        let c = self.clip(name)?;
        let mut fps = 24;
        let mut seen = BTreeSet::new();
        let (mut max_stretch, mut max_comp, mut max_vol, mut max_pen, mut max_gap) = (
            f64::INFINITY,
            f64::INFINITY,
            f64::INFINITY,
            f64::INFINITY,
            f64::INFINITY,
        );
        let mut max_flips = usize::MAX;
        let mut target = "*";
        let mut pair = None;
        let mut intentional = None;
        for arg in opts {
            let (k, v) = option(arg, &mut seen, &[])?;
            match k {
                "fps" => fps = count(v, 1, 240)?,
                "target" => target = v,
                "fold" => intentional = Some(v),
                "contact" => {
                    let (a, b) = v.split_once(',').ok_or("expected contact=object,object")?;
                    if a == b || [a, b].iter().any(|&q| !items.iter().any(|(id, _)| id == q)) {
                        return Err("expected two distinct contact objects".into());
                    }
                    pair = Some((a, b));
                }
                "stretch" => max_stretch = real(v)?,
                "compression" => max_comp = real(v)?,
                "volume" => max_vol = real(v)?,
                "penetration" => max_pen = real(v)?,
                "gap" => max_gap = real(v)?,
                "flips" => max_flips = count(v, 0, 2_000_000)?,
                _ => return Err("unknown strainsweep option".into()),
            }
        }
        if [max_stretch, max_comp, max_vol, max_pen, max_gap]
            .iter()
            .any(|x| *x < 0.)
            || (pair.is_none() && (max_pen.is_finite() || max_gap.is_finite()))
        {
            return Err(
                "use nonnegative tolerances and nominate a contact pair for penetration/gap".into(),
            );
        }
        let times = sample_times(c, fps, true)?;
        let selected = items.iter().filter(|(id, _)| {
            (matches(id, target) && self.is_bound(id))
                || pair.is_some_and(|(a, b)| id == a || id == b)
        });
        let mut parts = vec![];
        let mut budget = 250_000_000;
        let mut check_pair = 32_000_000;
        let mut used_fold = false;
        let mut triangles = 0;
        for (id, d) in selected {
            let faces = d.mesh.indices.as_chunks::<3>().0;
            let include = matches(id, target) && self.is_bound(id);
            let fold = include && intentional.is_some_and(|p| matches(id, p));
            used_fold |= fold;
            if include {
                triangles += faces.len()
            }
            spend(
                &mut budget,
                times
                    .len()
                    .saturating_mul(faces.len() + d.mesh.positions.len()),
            )?;
            let points: Vec<_> = d
                .mesh
                .positions
                .iter()
                .map(|&p| d.matrix.transform_point3(p.into()))
                .collect();
            if points.is_empty() || faces.is_empty() {
                return Err(format!("empty mesh {id}"));
            }
            let edge = if include { edges(d, &points) } else { vec![] };
            let v = volume(&points, faces);
            let w = match self.bindings.get(id) {
                Some(b @ Binding::Smooth { .. }) => Some(self.paint(d, b)),
                _ => None,
            };
            parts.push((id, d, points, faces, w, edge, v, include, fold));
        }
        if triangles == 0 || (intentional.is_some() && !used_fold) {
            return Err(
                "strainsweep target and any declared fold must match bound geometry".into(),
            );
        }
        let mut stretch = Peak::new();
        let mut compression = Peak::new();
        let mut volume_change = Peak::new();
        let mut flips = 0usize;
        let mut first_flip = String::new();
        let mut penetration = Peak::new();
        let mut gap = Peak::new();
        let mut contacts = 0;
        let mut first = None;
        let mut uncontrolled = 0f64;
        for &t in &times {
            crate::operation::checkpoint()?;
            let frame = t as f64 * fps as f64;
            let mut pair_data = vec![];
            let pose = self.transforms_at(c, t);
            let mut frame_flips = 0usize;
            let mut failed = first.is_some();
            let mut fail = |reason: String| {
                first.get_or_insert_with(|| {
                    format!("first_failure frame={frame:.5} t={t} {reason}")
                });
            };
            for (id, d, rest, faces, weights, edge, base, include, fold) in &parts {
                let b = self.bindings.get(*id);
                let eval = self.deformation_eval(id, &pose, c, t);
                let matrix = |i: usize| match b {
                    None => Mat4::IDENTITY,
                    Some(Binding::Rigid(j)) => pose[*j],
                    Some(Binding::Smooth { .. }) => {
                        let w = &weights.as_ref().unwrap()[i];
                        eval.as_ref().map_or_else(
                            || w.blend(&pose),
                            |e| e.matrix(&pose, w, d.mesh.positions[i]),
                        )
                    }
                };
                let posed: Vec<Vec3> = rest
                    .iter()
                    .enumerate()
                    .map(|(i, &p)| matrix(i).transform_point3(p))
                    .collect();
                if posed.iter().any(|p| !p.is_finite()) {
                    return Err(format!("nonfinite skin pose {id}"));
                }
                if *include {
                    for &(a, b, before) in edge {
                        let ratio = posed[a].as_dvec3().distance(posed[b].as_dvec3()) / before;
                        let up = (ratio - 1.).max(0.) * 100.;
                        let down = (1. - ratio).max(0.) * 100.;
                        let at = || {
                            format!(
                                "object={id} edge={a},{b} frame={frame:.5} t={t} ratio={ratio:.7}"
                            )
                        };
                        stretch.record(up, at)?;
                        compression.record(down, at)?;
                        if !fold {
                            uncontrolled = uncontrolled.max(down)
                        }
                        if !failed && (up > max_stretch || (!fold && down > max_comp)) {
                            failed = true;
                            fail(format!(
                                "edge {} {}",
                                if up > max_stretch {
                                    "stretch"
                                } else {
                                    "compression"
                                },
                                at()
                            ));
                        }
                    }
                    for (fi, face) in faces.iter().enumerate() {
                        let [a, b, c] = face.map(|i| i as usize);
                        let n = (rest[b] - rest[a]).cross(rest[c] - rest[a]);
                        let reference = matrix(a).transform_vector3(n)
                            + matrix(b).transform_vector3(n)
                            + matrix(c).transform_vector3(n);
                        let actual = (posed[b] - posed[a]).cross(posed[c] - posed[a]);
                        if reference.as_dvec3().dot(actual.as_dvec3()) <= 0. {
                            frame_flips += 1;
                            if first_flip.is_empty() {
                                first_flip = format!("object={id} face={fi} frame={frame:.5}")
                            }
                            if frame_flips > max_flips {
                                fail(format!("flip object={id} face={fi}"));
                            }
                        }
                    }
                    if base.abs() > 1e-15 {
                        let v = (volume(&posed, faces) / base - 1.).abs() * 100.;
                        volume_change
                            .record(v, || format!("object={id} frame={frame:.5} t={t}"))?;
                        if v > max_vol {
                            fail(format!("volume object={id} delta={v:.5}%"));
                        }
                    } else if max_vol.is_finite() {
                        return Err(format!("undefined rest volume {id}"));
                    }
                }
                if pair.is_some_and(|(a, b)| *id == a || *id == b) {
                    pair_data.push((posed, *faces));
                }
            }
            flips += frame_flips;
            if let Some((a, b)) = pair {
                let [left, right] = pair_data.as_slice() else {
                    return Err("missing contact pair".into());
                };
                let q = super::contact::contact(
                    (&left.0, left.1),
                    (&right.0, right.1),
                    &mut check_pair,
                )?;
                let at = || format!("pair={a},{b} frame={frame:.5} t={t}");
                penetration.record(q.depth * 1000., at)?;
                gap.record(q.gap * 1000., at)?;
                contacts += usize::from(q.gap < 1e-6 || q.crossing);
                if q.depth * 1000. > max_pen || q.gap * 1000. > max_gap {
                    fail(format!(
                        "pair={a},{b} gap_mm={:.6} penetration_mm={:.6}",
                        q.gap * 1000.,
                        q.depth * 1000.
                    ));
                }
            }
        }
        let mut note = format!(
            "strainsweep={name} samples={} fps={fps} triangles={triangles}\nstretch={:.5}% p95_stretch={:.3}% {}\ncompression={:.5}% p95_compression={:.3}% {} unmasked_compression={uncontrolled:.5}%\nflips={flips} {first_flip}",
            times.len(),
            stretch.max,
            stretch.p95(),
            stretch.at,
            compression.max,
            compression.p95(),
            compression.at
        );
        if volume_change.count > 0 {
            note.push_str(&format!(
                "\nvolume_delta={:.5}% {}",
                volume_change.max, volume_change.at
            ));
        }
        if pair.is_some() {
            note.push_str(&format!(
                "\ncontact_samples={contacts} penetration_mm={:.6} {} max_gap_mm={:.6} {}",
                penetration.max, penetration.at, gap.max, gap.at
            ));
        }
        if let Some(f) = first {
            Err(format!("{f} {note}"))
        } else {
            Ok(note)
        }
    }
}

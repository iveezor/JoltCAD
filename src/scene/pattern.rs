//! Compact, deterministic linked assemblies. Instance zero is the original kit.
use super::{MAX_OBJECTS, MAX_TRIS, Quat, Res, Scene, Vec3, id, prefix, scalar, vec3};
use crate::parse;

fn count(s: &str) -> Res<usize> {
    parse::count(s, 1, MAX_OBJECTS, "pattern count")
}
fn point(s: &str) -> Res<Vec3> {
    let p = parse::split::<3>(s, "point")?;
    if p.iter().any(|v| v.abs() > 1e6) {
        return Err("expected coordinates within ±1e6".into());
    }
    Ok(Vec3::from(p))
}

type Placement = (Vec3, Quat);
fn placements(args: &[&str]) -> Res<Vec<Placement>> {
    let translate = |v| (v, Quat::IDENTITY);
    let layout: Vec<Placement> = match args {
        ["line", n, fields @ ..] => {
            let step = vec3(fields)?;
            if step == Vec3::ZERO {
                return Err("line needs a nonzero step".into());
            }
            (1..count(n)?).map(|i| translate(step * i as f32)).collect()
        }
        ["grid", nx, ny, dx, dy, rise @ ..] if rise.len() <= 1 => {
            let (nx, ny, dx) = (count(nx)?, count(ny)?, scalar(dx)?);
            let dz = rise.first().map(|s| scalar(s)).transpose()?;
            let row = Vec3::new(0., scalar(dy)?, dz.unwrap_or(0.));
            if nx * ny > MAX_OBJECTS || (nx > 1 && dx == 0.) || (ny > 1 && row == Vec3::ZERO) {
                return Err(
                    "grid needs nonzero spacing on repeated axes and at most 32768 cells".into(),
                );
            }
            (1..nx * ny)
                .map(|i| translate(Vec3::X * dx * (i % nx) as f32 + row * (i / nx) as f32))
                .collect()
        }
        ["ring", n, options @ ..] if options.len() <= 2 => {
            let n = count(n)?;
            let arc = options
                .first()
                .map(|s| scalar(s))
                .transpose()?
                .unwrap_or(360.);
            if arc == 0. || arc.abs() > 360. {
                return Err("ring needs a nonzero arc within ±360 degrees".into());
            }
            let pivot = options
                .get(1)
                .map(|s| point(s))
                .transpose()?
                .unwrap_or(Vec3::ZERO);
            (1..n)
                .map(|i| {
                    let rotation = Quat::from_rotation_z(arc.to_radians() * i as f32 / n as f32);
                    (pivot - rotation * pivot, rotation)
                })
                .collect()
        }
        ["path", n, knots @ ..] if (1..=512).contains(&knots.len()) => {
            let n = count(n)?;
            let mut points = vec![(Vec3::ZERO, 0_f64)];
            let mut length = 0.;
            for s in knots {
                let p = point(s)?;
                let distance = p.as_dvec3().distance(points.last().unwrap().0.as_dvec3());
                if distance <= 1e-6 {
                    return Err("remove repeated path points".into());
                }
                length += distance;
                points.push((p, length));
            }
            let mut end = 1;
            (1..n)
                .map(|i| {
                    if i == n - 1 {
                        return translate(points.last().unwrap().0);
                    }
                    let t = length * i as f64 / (n - 1) as f64;
                    while end + 1 < points.len() && points[end].1 < t {
                        end += 1
                    }
                    let (a, t0) = points[end - 1];
                    let (b, t1) = points[end];
                    translate(a.lerp(b, ((t - t0) / (t1 - t0)) as f32))
                })
                .collect()
        }
        _ => return Err("expected line, grid, ring or path, see help pattern".into()),
    };
    if layout.is_empty() {
        return Err("pattern needs at least two placements including the source".into());
    }
    Ok(layout)
}
impl Scene {
    pub(super) fn pattern(&mut self, selector: &str, dest: &str, args: &[&str]) -> Res<()> {
        id(dest)?;
        let layout = placements(args)?;
        let sources = self.select(selector)?;
        if layout.len() * sources.len() > MAX_OBJECTS - self.objects.len() {
            return Err("pattern exceeds 32768 objects".into());
        }
        let mut kit = Vec::with_capacity(sources.len());
        let mut budget = 0usize;
        for id in &sources {
            let part = self.get(id)?;
            // A linked part shares the mesh of its own source.
            let source = self.linked.get(id).unwrap_or(id);
            budget += part.tris();
            let suffix = match prefix(selector) {
                Some(prefix) => format!(".{}", &id[prefix.len()..]),
                None if selector.contains(['*', '?', ',']) => format!(".{id}"),
                None => String::new(),
            };
            kit.push((source.clone(), part.clone(), suffix));
        }
        if layout.len() > (MAX_TRIS - self.tris) / budget.max(1) {
            return Err("pattern exceeds 2M triangles".into());
        }
        for (i, (delta, rotation)) in layout.into_iter().enumerate() {
            for (source, part, suffix) in &kit {
                let mut o = part.clone();
                o.position = rotation * o.position + delta;
                o.rotation = (rotation * o.rotation).normalize();
                let child = format!("{dest}.{}{suffix}", i + 1);
                self.insert(&child, o)?;
                std::sync::Arc::make_mut(&mut self.linked).insert(child, source.clone());
            }
        }
        Ok(())
    }
}

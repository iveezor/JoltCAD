//! Meter-based quantities. Only explicit physical commands change the
//! interpretation of unsuffixed numbers, preserving old journal semantics.
use super::*;

#[derive(Clone, Copy, Debug, Default)]
enum Unit {
    #[default]
    M,
    Mm,
    Cm,
    Inch,
}
impl Unit {
    fn parse(u: &str) -> Res<Self> {
        match u {
            "m" => Ok(Self::M),
            "mm" => Ok(Self::Mm),
            "cm" => Ok(Self::Cm),
            "in" => Ok(Self::Inch),
            _ => Err("expected m, mm, cm or in".into()),
        }
    }
    fn name(self) -> &'static str {
        match self {
            Self::M => "m",
            Self::Mm => "mm",
            Self::Cm => "cm",
            Self::Inch => "in",
        }
    }
    fn scale(self) -> f64 {
        match self {
            Self::M => 1.,
            Self::Mm => 0.001,
            Self::Cm => 0.01,
            Self::Inch => 0.0254,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Allowance {
    pub target: f64,
    pub tolerance: f64,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Dimensions {
    unit: Unit,
    pub frames: BTreeMap<String, Frame>,
    pub allowances: BTreeMap<String, Allowance>,
}

impl Dimensions {
    pub fn length(&self, s: &str) -> Res<f64> {
        if let Some(name) = s.strip_prefix('$') {
            return self
                .allowances
                .get(name)
                .map(|x| x.target)
                .ok_or_else(|| format!("unknown allowance {name:.64}"));
        }
        let (n, scale) = [Unit::Mm, Unit::Cm, Unit::Inch, Unit::M]
            .into_iter()
            .find_map(|u| s.strip_suffix(u.name()).map(|n| (n, u.scale())))
            .unwrap_or((s, self.unit.scale()));
        n.parse::<f64>()
            .ok()
            .map(|v| v * scale)
            .filter(|v| v.abs() <= 1e6)
            .ok_or_else(|| format!("expected length within ±1e6 m, got {s:.32}"))
    }
}

// Delegate shapes, transform semantics and pivot validation to the engine
// after converting only the dimension-bearing fields of the grammar.
fn sized(s: &mut Scene, f: &[&str], dir: &Path) -> Res<()> {
    let [op, name, args @ ..] = f else {
        return Err("sized operation id arguments...".into());
    };
    if args.len() > 9 {
        return Err("too many sized arguments".into());
    }
    let lengths = match *op {
        "box" => 4,
        "sphere" => 1,
        "cylinder" | "torus" => 2,
        "cone" | "at" | "origin" | "move" => 3,
        "rotate" => 0,
        _ => {
            return Err(
                "sized expects box, cylinder, cone, sphere, torus, move, at, rotate or origin"
                    .into(),
            );
        }
    };
    let mut fields = vec![op.to_string(), name.to_string()];
    for (i, &v) in args.iter().enumerate() {
        let token = if let Some(at) = v.strip_prefix('@') {
            let p = point(s, at)?;
            format!("@{},{},{}", p.x, p.y, p.z)
        } else if let Some(r) = v.strip_prefix('^') {
            let a = triple(r, angle)?;
            format!("^{},{},{}", a.x, a.y, a.z)
        } else if v.starts_with(':') {
            v.into()
        } else if i < lengths {
            length(s, v)?.to_string()
        } else if *op == "rotate" {
            angle(v)?.to_string()
        } else {
            v.into()
        };
        fields.push(token);
    }
    s.edit(&fields.iter().map(String::as_str).collect::<Vec<_>>(), dir)
}

fn feature(s: &Scene, f: &[&str]) -> Res<V> {
    let triangle_at = |name: &str, index: &str| -> Res<[V; 3]> {
        let o = s.get(name)?;
        let i = count(index, 0, o.tris().saturating_sub(1))?;
        Ok(triangle(
            o,
            *o.mesh
                .indices
                .as_chunks::<3>()
                .0
                .get(i)
                .ok_or("unknown face")?,
        ))
    };
    let result = match f {
        ["point", p] => point(s, p)?,
        ["local", name, p] => frame(s, name)?.to_world(point(s, p)?),
        ["vertex", name, v] => {
            let o = s.get(name)?;
            let i = count(v, 0, o.mesh.positions.len().saturating_sub(1))?;
            world(
                o,
                Vec3::from(*o.mesh.positions.get(i).ok_or("unknown vertex")?).as_dvec3(),
            )
        }
        ["edge", name, t, k, a] => {
            let tri = triangle_at(name, t)?;
            let i = count(k, 0, 2)?;
            tri[i].lerp(tri[(i + 1) % 3], range(a, 0., 1.)?)
        }
        ["face", name, t, u, v] => {
            let [a, b, c] = triangle_at(name, t)?;
            let (u, v) = (range(u, 0., 1.)?, range(v, 0., 1.)?);
            if u + v > 1. {
                return Err("face weights exceed 1".into());
            }
            a + (b - a) * u + (c - a) * v
        }
        ["nearest", name, p] => {
            let (o, p) = (s.get(name)?, point(s, p)?);
            let mut best = None::<(V, f64)>;
            for (i, &tri) in o.mesh.indices.as_chunks::<3>().0.iter().enumerate() {
                if i.is_multiple_of(1024) {
                    crate::operation::checkpoint()?;
                }
                let q = closest(p, triangle(o, tri));
                let d = q.distance_squared(p);
                if best.is_none_or(|(_, distance)| d < distance) {
                    best = Some((q, d));
                }
            }
            best.ok_or("empty object")?.0
        }
        ["curve", t, points @ ..] if (2..=4096).contains(&points.len()) => {
            let rail = Rail::new(points.iter().map(|v| point(s, v)).collect::<Res<_>>()?)?;
            rail.at(range(t, 0., 1.)? * rail.len())
        }
        ["boundary", key, t] => panels::edge_point(s, key, range(t, 0., 1.)?)?,
        ["path", name, t] => {
            let d = range(t, 0., 1.)? * 4094.;
            let samples = paths::sample_path(s, name, 4095)?;
            let i = (d as usize).min(samples.len() - 2);
            samples[i]
                .as_dvec3()
                .lerp(samples[i + 1].as_dvec3(), d - i as f64)
        }
        ["planes", a, b, c] => {
            let fs = [frame(s, a)?, frame(s, b)?, frame(s, c)?];
            let m = DMat3::from_cols_array_2d(&fs.map(|f| f.axis().to_array())).transpose();
            if m.determinant().abs() < 1e-10 {
                return Err("planes have no unique intersection".into());
            }
            m.inverse() * V::from_array(fs.map(|f| f.axis().dot(f.p)))
        }
        ["pierce", a, p, d] => {
            let (pl, p) = (frame(s, a)?, point(s, p)?);
            let d = triple(d, number)?.try_normalize().ok_or("zero direction")?;
            let den = d.dot(pl.axis());
            if den.abs() < 1e-10 {
                return Err("line parallel to plane".into());
            }
            p + d * ((pl.p - p).dot(pl.axis()) / den)
        }
        _ => {
            return Err(concat!(
                "expected point XYZ, local datum XYZ, vertex id i, edge id triangle k t, ",
                "face id triangle u v, nearest id XYZ, curve t XYZ..., path id t, ",
                "boundary id:side t, planes a b c or pierce datum XYZ dir"
            )
            .into());
        }
    };
    checked(result)
}

pub(super) fn query(s: &Scene, f: &[&str]) -> Res<Option<String>> {
    let dims = &s.assemblies.dims;
    Ok(Some(match f {
        ["units"] => format!(
            "units={} legacy=m angles=deg allowances={} frames={}",
            dims.unit.name(),
            dims.allowances.len(),
            dims.frames.len()
        ),
        ["unitvalue", v, u] => {
            let m = length(s, v)?;
            let unit = Unit::parse(u)?;
            let mut out = format!(
                "value={:.12} unit={} m={m:.12}",
                m / unit.scale(),
                unit.name()
            );
            if let Some(a) = v.strip_prefix('$').and_then(|k| dims.allowances.get(k)) {
                let _ = write!(out, " tolerance={:.12}", a.tolerance / unit.scale());
            }
            out
        }
        ["partsize", selector, opts @ ..] if opts.len() <= 2 => {
            let unit = opts
                .first()
                .map(|u| Unit::parse(u))
                .transpose()?
                .unwrap_or(dims.unit);
            let name = opts.get(1).copied().unwrap_or("world");
            let axes = frame(s, name)?;
            let mut lo = V::splat(f64::INFINITY);
            let mut hi = -lo;
            for id in s.select(selector)? {
                let o = s.get(&id)?;
                for (i, &p) in o.mesh.positions.iter().enumerate() {
                    if i.is_multiple_of(4096) {
                        crate::operation::checkpoint()?;
                    }
                    let q = axes.to_local(world(o, Vec3::from(p).as_dvec3()));
                    lo = lo.min(q);
                    hi = hi.max(q);
                }
            }
            let d = (hi - lo) / unit.scale();
            if !d.is_finite() {
                return Err("no measurable extent".into());
            }
            format!(
                "parts={selector} frame={name} unit={} x={:.9} y={:.9} z={:.9}",
                unit.name(),
                d.x,
                d.y,
                d.z
            )
        }
        ["pointread", args @ ..] => {
            let p = feature(s, args)?;
            format!("x_m={:.10} y_m={:.10} z_m={:.10}", p.x, p.y, p.z)
        }
        _ => return Ok(None),
    }))
}

pub(super) fn edit(s: &mut Scene, f: &[&str], dir: &Path) -> Res<bool> {
    match f {
        ["units", u] => state(s).dims.unit = Unit::parse(u)?,
        ["allowance", name, v, t] => {
            unique(&s.assemblies.dims.allowances, name, 1024)?;
            let (target, tolerance) = (positive(s, v)?, length(s, t)?);
            if tolerance < 0. || tolerance > target {
                return Err("expected tolerance in 0..target".into());
            }
            state(s)
                .dims
                .allowances
                .insert(name.to_string(), Allowance { target, tolerance });
        }
        ["sized", args @ ..] => sized(s, args, dir)?,
        ["datum", name, origin, x, n] => {
            unique(&s.assemblies.dims.frames, name, 1024)?;
            if *name == "world" {
                return Err("world is the fixed global frame".into());
            }
            let f = Frame::new(point(s, origin)?, triple(x, number)?, triple(n, number)?)?;
            state(s).dims.frames.insert(name.to_string(), f);
        }
        ["onframe", obj, datum, p, rest @ ..] if rest.len() <= 1 => {
            let f = frame(s, datum)?;
            let a = triple(rest.first().copied().unwrap_or("0,0,0"), angle)?.map(f64::to_radians);
            let q = f.q * DQuat::from_euler(EulerRot::XYZEx, a.x, a.y, a.z);
            pose(
                s,
                obj,
                Frame {
                    p: f.to_world(point(s, p)?),
                    q: q.normalize(),
                },
            )?;
        }
        ["turnabout", selector, datum, deg] => {
            let f = frame(s, datum)?;
            let q = DQuat::from_axis_angle(f.axis(), angle(deg)?.to_radians());
            for name in s.select(selector)? {
                let o = s.get(&name)?;
                let p = f.p + q * (o.position.as_dvec3() - f.p);
                let target = Frame {
                    p,
                    q: (q * rot(o)).normalize(),
                };
                pose(s, &name, target)?;
            }
        }
        [op @ ("snappoint" | "pivotref"), obj, where_ @ ..] => {
            let p = feature(s, where_)?.to_array().map(|n| n.to_string());
            let act = if *op == "snappoint" { "at" } else { "origin" };
            s.edit(&[act, obj, &p[0], &p[1], &p[2]], dir)?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

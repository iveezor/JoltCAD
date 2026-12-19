//! Directed, editable panel networks. References are captured in the receiver's
//! modeling frame. Operating a hinge changes its pose, never the designed gap.
use super::skin::{Continuity, Grid, Opening, Side, U0, nearest_on_hint};
use super::*;
use glam::DAffine3;
use rayon::prelude::*;
use std::sync::Weak;

fn matrix(o: &Object) -> DAffine3 {
    DAffine3::from_scale_rotation_translation(o.scale.as_dvec3(), rot(o), o.position.as_dvec3())
}
fn allowance(s: &Scene, name: &str) -> Res<dimensions::Allowance> {
    s.assemblies
        .dims
        .allowances
        .get(name)
        .copied()
        .ok_or_else(|| format!("unknown allowance {name:.64}"))
}

#[derive(Clone, Debug)]
struct Input {
    name: String,
    side: Side,
    into: DAffine3,
}
impl Input {
    fn from_object(s: &Scene, name: &str) -> Res<Self> {
        record(s, name)?.grid()?;
        Ok(Self {
            name: name.into(),
            side: U0,
            into: matrix(s.get(name)?),
        })
    }
    fn bind(s: &Scene, token: &str, target: Option<&str>) -> Res<Self> {
        let (name, side) = Side::parse(token)?;
        let mut input = Self::from_object(s, name)?;
        input.side = side;
        if let Some(target) = target {
            input.into = matrix(s.get(target)?).inverse() * input.into;
        }
        Ok(input)
    }
    fn read(&self, s: &Scene) -> Res<Grid> {
        record(s, &self.name)?.grid()?.mapped(self.into)
    }
}

#[derive(Clone, Debug)]
enum Boundary {
    Path(String),
    Edge(Input),
}
impl Boundary {
    fn parse(s: &Scene, token: &str) -> Res<Self> {
        if let Some(name) = token.strip_prefix('@') {
            id(name)?;
            Ok(Self::Path(name.to_string()))
        } else {
            Ok(Self::Edge(Input::bind(s, token, None)?))
        }
    }
    fn read(&self, s: &Scene, n: usize) -> Res<Vec<V>> {
        match self {
            Self::Path(k) => Ok(paths::sample_path(s, k, n + 1)?
                .iter()
                .map(|p| p.as_dvec3())
                .collect()),
            Self::Edge(src) => {
                let g = src.read(s)?;
                Ok((0..=n)
                    .map(|i| src.side.sample(&g, i as f64 / n as f64, 0))
                    .collect())
            }
        }
    }
}

#[derive(Clone, Debug)]
enum Source {
    Controls(usize, usize, Vec<V>),
    Scan(Arc<Grid>),
    Fill(usize, usize, Box<[Boundary; 4]>),
    Blend(Input, Input, usize, Continuity),
    Round(Input, Input, [f64; 2], usize),
    Flange(Input, f64, f64),
    Lining(Input, f64),
    Window(Input, f64, f64),
    Seal(Input, Input, f64, usize),
    Stitches(Input, f64, f64, f64),
}

#[derive(Clone, Debug)]
enum Operation {
    Fit(Side, Input, Continuity, Option<f64>),
    Trim(Side, Vec<f64>),
}

#[derive(Clone, Debug)]
struct Record {
    source: Source,
    thickness: f64,
    operations: Vec<Operation>,
    hole: Option<Opening>,
    evaluated: Option<Arc<Grid>>,
    result: Weak<Mesh>,
}
impl Record {
    fn grid(&self) -> Res<&Grid> {
        self.evaluated
            .as_deref()
            .ok_or_else(|| "expected an editable body surface".into())
    }
    fn inputs(&self) -> Vec<&str> {
        let mut v: Vec<&str> = match &self.source {
            Source::Fill(_, _, bounds) => bounds
                .iter()
                .filter_map(|e| match e {
                    Boundary::Edge(src) => Some(src.name.as_str()),
                    _ => None,
                })
                .collect(),
            Source::Blend(a, b, ..) | Source::Round(a, b, ..) | Source::Seal(a, b, ..) => {
                vec![&a.name, &b.name]
            }
            Source::Flange(src, ..)
            | Source::Window(src, ..)
            | Source::Lining(src, ..)
            | Source::Stitches(src, ..) => vec![&src.name],
            _ => vec![],
        };
        for op in &self.operations {
            if let Operation::Fit(_, src, ..) = op {
                v.push(&src.name);
            }
        }
        v
    }
    fn build(&mut self, s: &Scene) -> Res<Mesh> {
        let mut g = match &self.source {
            Source::Controls(u, v, points) => Grid::bezier(*u, *v, points)?,
            Source::Scan(snapshot) => (**snapshot).clone(),
            Source::Fill(u, v, edges) => Grid::coons(
                *u,
                *v,
                [
                    edges[0].read(s, *v)?,
                    edges[1].read(s, *v)?,
                    edges[2].read(s, *u)?,
                    edges[3].read(s, *u)?,
                ],
            )?,
            Source::Blend(a, b, n, continuity) => {
                Grid::bridge(&a.read(s)?, a.side, &b.read(s)?, b.side, *n, *continuity)?
            }
            Source::Round(a, b, r, n) => {
                Grid::circular(&a.read(s)?, a.side, &b.read(s)?, b.side, *r, *n)?
            }
            Source::Flange(src, width, degrees) => {
                Grid::flange(&src.read(s)?, src.side, *width, *degrees)?
            }
            Source::Lining(src, d) => {
                if let Some(hole) = record(s, &src.name)?.hole {
                    if self
                        .hole
                        .is_some_and(|h| h.lo != hole.lo || h.hi != hole.hi || h.lip > 0.)
                    {
                        return Err("lining already has a different opening".into());
                    }
                    self.hole = Some(Opening {
                        lip: 0.,
                        depth: 0.,
                        ..hole
                    });
                }
                src.read(s)?.offset(*d)?
            }
            Source::Window(src, gap, seat) => {
                let h = record(s, &src.name)?
                    .hole
                    .ok_or("windowfit requires a rebated cutwindow")?;
                if h.lip <= *gap || h.depth < self.thickness + seat {
                    return Err("glass does not fit the specified rebate lip/depth".into());
                }
                src.read(s)?
                    .window(h, *gap, h.depth - self.thickness - seat)?
            }
            Source::Seal(a, b, r, n) => {
                return fittings::seal(&a.read(s)?, a.side, &b.read(s)?, b.side, *r, *n);
            }
            Source::Stitches(src, pitch, length, radius) => {
                return fittings::stitch(&src.read(s)?, src.side, *pitch, *length, *radius);
            }
        };
        // Independent opposite fits leave one another's three boundary
        // rows intact. Adjacent fits may request contradictory corner jets.
        // Fail atomically if an operation would invalidate a prior mate.
        let mut constraints = Vec::new();
        for op in &self.operations {
            match op {
                Operation::Trim(side, widths) => {
                    // An explicit trim cuts away that edge of a fit.
                    constraints.retain(|(e, _, _, _): &(Side, _, _, _)| {
                        e.u != side.u || e.high != side.high
                    });
                    g.trim(*side, widths, None)?;
                }
                Operation::Fit(edge, src, continuity, gap) => {
                    let master = src.read(s)?;
                    g.fit(*edge, &master, src.side, *continuity)?;
                    if let Some(width) = gap {
                        let depths = vec![*width; edge.span(&g) + 1];
                        g.trim(*edge, &depths, Some(&src.side.rail(&master)?))?;
                    }
                    for i in 0..=edge.span(&g) {
                        let t = i as f64 / edge.span(&g) as f64;
                        let order = if gap.is_some() {
                            Continuity::G0
                        } else {
                            *continuity
                        };
                        constraints.push((*edge, t, order, edge.jet(&g, t)));
                    }
                }
            }
        }
        for (edge, t, order, fixed) in constraints {
            let solved = edge.jet(&g, t);
            if fixed.p.distance(solved.p) > 1e-7
                || (order != Continuity::G0 && fixed.d.distance(solved.d) > 1e-7)
                || (order == Continuity::G2 && fixed.dd.distance(solved.dd) > 1e-7)
            {
                return Err(format!(
                    "conflicting panel fits near boundary fraction {t:.6}"
                ));
            }
        }
        let m = g.mesh(self.thickness, self.hole)?;
        // Measurements use the quantized samples actually given to the renderer.
        for p in &mut g.p {
            *p = p.as_vec3().as_dvec3();
        }
        self.evaluated = Some(Arc::new(g));
        Ok(m)
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct Bodies {
    records: BTreeMap<String, Arc<Record>>,
}
impl Bodies {
    pub fn active(&self) -> bool {
        !self.records.is_empty()
    }
    fn schedule(&self, mut dirty: BTreeSet<String>) -> Res<Vec<String>> {
        let mut remaining = BTreeMap::new();
        let mut users = BTreeMap::<&str, Vec<&str>>::new();
        let mut ready = BTreeSet::new();
        for (name, r) in &self.records {
            let inputs = r.inputs();
            for &k in &inputs {
                if !self.records.contains_key(k) {
                    return Err(format!(
                        "{name} still needs {k}, release the dependent first"
                    ));
                }
                users.entry(k).or_default().push(name);
            }
            if inputs.is_empty() {
                ready.insert(name.as_str());
            }
            remaining.insert(name.as_str(), inputs.len());
        }
        let mut output = vec![];
        let mut work = 0;
        while let Some(name) = ready.pop_first() {
            remaining.remove(name);
            let changed = dirty.contains(name);
            if changed {
                let r = &self.records[name];
                work += r.grid().map_or(1, |g| g.p.len()) * (1 + r.operations.len());
                if work > 2_000_000 {
                    return Err("panel network work limit, bake a branch with bodyrelease".into());
                }
                output.push(name.to_owned());
            }
            if let Some(children) = users.get(name) {
                for &k in children {
                    let n = remaining.get_mut(k).unwrap();
                    *n -= 1;
                    if *n == 0 {
                        ready.insert(k);
                    }
                    if changed {
                        dirty.insert(k.into());
                    }
                }
            }
        }
        if let Some(k) = remaining.keys().next() {
            return Err(format!("panel constraint cycle involving {k}"));
        }
        Ok(output)
    }
}

fn record<'a>(s: &'a Scene, name: &str) -> Res<&'a Record> {
    s.assemblies
        .bodies
        .records
        .get(name)
        .map(Arc::as_ref)
        .ok_or_else(|| format!("unknown body surface {name:.64}"))
}
fn record_mut<'a>(s: &'a mut Scene, name: &str) -> Res<&'a mut Record> {
    state(s)
        .bodies
        .records
        .get_mut(name)
        .map(Arc::make_mut)
        .ok_or_else(|| format!("unknown body surface {name:.64}"))
}

pub(super) fn world_grid(s: &Scene, name: &str) -> Res<Grid> {
    let source = s.linked.get(name).map_or(name, String::as_str);
    record(s, source)?.grid()?.mapped(matrix(s.get(name)?))
}
pub(super) fn edge_point(s: &Scene, token: &str, t: f64) -> Res<V> {
    let (name, side) = Side::parse(token)?;
    let rail = side.rail(&world_grid(s, name)?)?;
    Ok(rail.at(t * rail.len()))
}

fn rebuild(s: &mut Scene, roots: BTreeSet<String>, new: Option<(&str, &str)>) -> Res<()> {
    let sequence = s.assemblies.bodies.schedule(roots)?;
    for name in sequence {
        crate::operation::checkpoint()?;
        let mut r = record(s, &name)?.clone();
        let mesh = Arc::new(r.build(s).map_err(|e| format!("{name}: {e}"))?);
        r.result = Arc::downgrade(&mesh);
        if let Some((_, mat)) = new.filter(|(k, _)| *k == name) {
            s.insert(
                &name,
                Object {
                    mesh,
                    mat: mat.to_string(),
                    position: Vec3::ZERO,
                    rotation: Quat::IDENTITY,
                    scale: Vec3::ONE,
                    sockets: Arc::default(),
                },
            )?;
        } else {
            s.replace(&name, mesh)?;
        }
        state(s).bodies.records.insert(name, Arc::new(r));
    }
    s.audit.take();
    Ok(())
}

fn add(s: &mut Scene, name: &str, src: Source, t: f64, opts: &[&str]) -> Res<()> {
    unique(&s.assemblies.bodies.records, name, 512)?;
    if s.objects.contains_key(name) {
        return Err(format!("object {name} exists"));
    }
    let mat = material(s, opts)?;
    let r = Record {
        source: src,
        thickness: t,
        operations: vec![],
        hole: None,
        evaluated: None,
        result: Weak::new(),
    };
    state(s).bodies.records.insert(name.into(), Arc::new(r));
    rebuild(s, BTreeSet::from([name.to_string()]), Some((name, mat)))
}
pub(super) fn material<'a>(s: &Scene, opts: &[&'a str]) -> Res<&'a str> {
    let material = match opts {
        [] => "default",
        [v] => v.strip_prefix(':').ok_or("expected :material")?,
        _ => return Err("expected optional :material".into()),
    };
    s.mat(material)?;
    Ok(material)
}

fn change(s: &mut Scene, name: &str, op: Operation) -> Res<()> {
    let r = record_mut(s, name)?;
    r.grid()?;
    let previous = r.operations.iter_mut().find(|existing| {
        matches!((&op,existing), (Operation::Fit(a,..), Operation::Fit(b,..)) if a.u==b.u && a.high==b.high)
    });
    if let Some(previous) = previous {
        *previous = op;
    } else if r.operations.len() >= 16 {
        return Err("16 operations per panel".into());
    } else {
        r.operations.push(op);
    }
    rebuild(s, BTreeSet::from([name.into()]), None)
}

fn release(s: &mut Scene, names: &[String]) -> Res<()> {
    let before = s.assemblies.bodies.records.len();
    for k in names {
        state(s).bodies.records.remove(k);
    }
    if s.assemblies.bodies.records.len() == before {
        return Err("no editable panels selected".into());
    }
    s.assemblies.bodies.schedule(BTreeSet::new())?;
    Ok(())
}

pub(super) fn refresh(s: &mut Scene, fields: &[&str]) -> Res<()> {
    let mut removed = vec![];
    let mut dirty = BTreeSet::new();
    for (name, r) in &s.assemblies.bodies.records {
        let Some(o) = s.objects.get(name) else {
            removed.push(name.clone());
            continue;
        };
        if !std::ptr::eq(r.result.as_ptr(), Arc::as_ptr(&o.mesh)) {
            return Err(format!(
                "bodyrelease {name} before replacing its evaluated mesh"
            ));
        }
        if let ["curvept" | "curveknot" | "curvejoin", path, ..] = fields
            && let Source::Fill(_, _, edges) = &r.source
            && edges
                .iter()
                .any(|b| matches!(b,Boundary::Path(id) if id==path))
        {
            dirty.insert(name.clone());
        }
    }
    if !removed.is_empty() {
        release(s, &removed)?;
    }
    if !dirty.is_empty() {
        rebuild(s, dirty, None)?;
    }
    Ok(())
}

fn scan(
    s: &Scene,
    host: &str,
    datum: &str,
    [w, h, reach]: [&str; 3],
    [u, v]: [&str; 2],
) -> Res<Grid> {
    let (u, v) = Grid::size(u, v)?;
    let (w, h, limit) = (positive(s, w)?, positive(s, h)?, positive(s, reach)?);
    let plane = frame(s, datum)?;
    let items: Vec<_> = s.selected(host)?.into_iter().map(|(_, d)| d).collect();
    let tree = review::prepare(
        &items,
        (u + 1) * (v + 1),
        160_000_000,
        "scan work limit, narrow the host selection or panel grid",
    )?;
    let dir = (-plane.axis()).as_vec3();
    let points: Res<Vec<V>> = (0..=v)
        .into_par_iter()
        .map(|j| {
            crate::operation::checkpoint()?;
            let mut row = Vec::with_capacity(u + 1);
            for i in 0..=u {
                let origin = checked(plane.to_world(V::new(
                    w * (i as f64 / u as f64 - 0.5),
                    h * (j as f64 / v as f64 - 0.5),
                    0.,
                )))?;
                let hit = tree
                    .cast(&items, origin.as_vec3(), dir, limit as f32)
                    .ok_or_else(|| format!("surface miss at u={i} v={j}"))?;
                row.push(checked(
                    origin.as_vec3().as_dvec3() + dir.as_dvec3() * hit.distance as f64,
                )?);
            }
            Ok(row)
        })
        .collect::<Res<Vec<_>>>()
        .map(|rows| rows.into_iter().flatten().collect());
    Ok(Grid {
        u,
        v,
        p: points?,
        hand: 1.,
    })
}

pub(super) fn edit(s: &mut Scene, f: &[&str]) -> Res<bool> {
    match f {
        ["bodypatch", name, u, v, t, points @ ..] => {
            let (u, v) = Grid::size(u, v)?;
            let (points, opts) = split_suffix(points);
            if !matches!(points.len(), 4 | 9 | 16) {
                return Err("expected 4, 9 or 16 controls".into());
            }
            let controls = points.iter().map(|p| point(s, p)).collect::<Res<_>>()?;
            add(
                s,
                name,
                Source::Controls(u, v, controls),
                positive(s, t)?,
                opts,
            )?;
        }
        ["bodypoint", name, k, p] => {
            let p = point(s, p)?;
            let Source::Controls(_, _, controls) = &mut record_mut(s, name)?.source else {
                return Err("bodypoint needs a bodypatch control net".into());
            };
            let k = count(k, 0, controls.len() - 1)?;
            controls[k] = p;
            rebuild(s, BTreeSet::from([name.to_string()]), None)?;
        }
        [
            "scanbody",
            name,
            host,
            datum,
            w,
            h,
            reach,
            u,
            v,
            t,
            opts @ ..,
        ] => {
            let grid = scan(s, host, datum, [w, h, reach], [u, v])?;
            add(s, name, Source::Scan(Arc::new(grid)), positive(s, t)?, opts)?;
        }
        ["bodyfill", name, u, v, t, a, b, c, d, opts @ ..] => {
            let (u, v) = Grid::size(u, v)?;
            let edges = [
                Boundary::parse(s, a)?,
                Boundary::parse(s, b)?,
                Boundary::parse(s, c)?,
                Boundary::parse(s, d)?,
            ];
            add(
                s,
                name,
                Source::Fill(u, v, Box::new(edges)),
                positive(s, t)?,
                opts,
            )?;
        }
        ["bodyblend", name, a, b, n, t, order, opts @ ..] => {
            let src = Source::Blend(
                Input::bind(s, a, None)?,
                Input::bind(s, b, None)?,
                count(n, 8, 128)?,
                Continuity::parse(order)?,
            );
            add(s, name, src, positive(s, t)?, opts)?;
        }
        ["panelround", name, a, b, r0, r1, n, t, opts @ ..] => {
            let (a, b) = (Input::bind(s, a, None)?, Input::bind(s, b, None)?);
            if a.name == b.name
                || s.get(&a.name)?.scale.abs() != Vec3::ONE
                || s.get(&b.name)?.scale.abs() != Vec3::ONE
            {
                return Err("round needs two unscaled host panels".into());
            }
            let steps = count(n, 6, 128)?;
            let radii = [positive(s, r0)?, positive(s, r1)?];
            let t = positive(s, t)?;
            if t >= radii[0].min(radii[1]) {
                return Err("fillet thickness exceeds local radius".into());
            }
            let [x, y] = Grid::fillet_cuts(&a.read(s)?, a.side, &b.read(s)?, b.side, radii)?;
            change(s, &a.name, Operation::Trim(a.side, x))?;
            change(s, &b.name, Operation::Trim(b.side, y))?;
            add(s, name, Source::Round(a, b, radii, steps), t, opts)?;
        }
        ["panelfit", dst, src, kind, rest @ ..] if rest.len() <= 1 => {
            let (name, side) = Side::parse(dst)?;
            let gap = rest
                .first()
                .map(|k| allowance(s, k).map(|a| a.target))
                .transpose()?;
            let src = Input::bind(s, src, Some(name))?;
            let order = Continuity::parse(kind)?;
            if gap.is_some() && s.get(name)?.scale.abs() != Vec3::ONE {
                return Err("cut physical gaps before scaling the receiving panel".into());
            }
            change(s, name, Operation::Fit(side, src, order, gap))?;
        }
        ["paneltrim", name, edge, first, rest @ ..] if rest.len() <= 1 => {
            if s.get(name)?.scale.abs() != Vec3::ONE {
                return Err("trim physical lengths before scaling the receiving panel".into());
            }
            let edge = Side::read(edge)?;
            let n = edge.span(record(s, name)?.grid()?);
            let (a, b) = (
                positive(s, first)?,
                positive(s, rest.first().unwrap_or(first))?,
            );
            let depths = (0..=n)
                .map(|i| a + (b - a) * (i as f64 / n as f64))
                .collect();
            change(s, name, Operation::Trim(edge, depths))?;
        }
        ["flange", name, host, w, degrees, t, opts @ ..] => {
            let degrees = angle(degrees)?;
            if degrees.abs() >= 180. {
                return Err("return angle must be between -180 and 180".into());
            }
            let src = Source::Flange(Input::bind(s, host, None)?, positive(s, w)?, degrees);
            add(s, name, src, positive(s, t)?, opts)?;
        }
        ["offsetskin", name, host, offset, t, opts @ ..] => {
            let src = Source::Lining(Input::from_object(s, host)?, length(s, offset)?);
            add(s, name, src, positive(s, t)?, opts)?;
        }
        ["cutwindow", name, u0, v0, u1, v1, opts @ ..] => {
            let r = record(s, name)?;
            if r.hole.is_some() {
                return Err("surface already has an opening".into());
            }
            let g = r.grid()?;
            if g.u < 4 || g.v < 4 {
                return Err("need at least four intervals on each axis".into());
            }
            let lo = [count(u0, 1, g.u - 3)?, count(v0, 1, g.v - 3)?];
            let hi = [
                count(u1, lo[0] + 2, g.u - 1)?,
                count(v1, lo[1] + 2, g.v - 1)?,
            ];
            let (lip, depth) = match opts {
                [] => (0., 0.),
                [w, d] => (positive(s, w)?, positive(s, d)?),
                _ => return Err("cutwindow needs u0 v0 u1 v1 [lip depth]".into()),
            };
            record_mut(s, name)?.hole = Some(Opening { lo, hi, lip, depth });
            rebuild(s, BTreeSet::from([name.to_string()]), None)?;
        }
        ["windowfit", name, host, clearance, t, rest @ ..] => {
            let (seat, opts) = split_suffix(rest);
            if seat.len() > 1 {
                return Err("expected optional seat clearance".into());
            }
            let d = contact::minimum(s, seat.first())?;
            let src = Source::Window(
                Input::from_object(s, host)?,
                allowance(s, clearance)?.target,
                d,
            );
            add(s, name, src, positive(s, t)?, opts)?;
        }
        ["gasket", name, a, b, r, n, opts @ ..] => {
            let src = Source::Seal(
                Input::bind(s, a, None)?,
                Input::bind(s, b, None)?,
                positive(s, r)?,
                count(n, 3, 64)?,
            );
            add(s, name, src, 0., opts)?;
        }
        ["stitchrail", name, host, pitch, len, r, opts @ ..] => {
            let src = Source::Stitches(
                Input::bind(s, host, None)?,
                positive(s, pitch)?,
                positive(s, len)?,
                positive(s, r)?,
            );
            add(s, name, src, 0., opts)?;
        }
        ["seattracks", name, datum, len, gauge, w, h, opts @ ..] => {
            let dims = [
                positive(s, len)?,
                positive(s, gauge)?,
                positive(s, w)?,
                positive(s, h)?,
            ];
            fittings::tracks(s, name, frame(s, datum)?, dims, material(s, opts)?)?;
        }
        ["bodyrelease", selector] => release(s, &s.select(selector)?)?,
        _ => return Ok(false),
    }
    Ok(true)
}

fn gap(s: &Scene, a: &str, b: &str, allow: &str, opts: &[&str]) -> Res<String> {
    let (edge, ea) = Side::parse(a)?;
    let (master, eb) = Side::parse(b)?;
    let a_rail = ea.rail(&world_grid(s, edge)?)?;
    let b_rail = eb.rail(&world_grid(s, master)?)?;
    let limit = allowance(s, allow)?;
    let n = count(opts.first().copied().unwrap_or("50"), 2, 256)?;
    let strict = match opts.get(1) {
        None => false,
        Some(&"strict") => true,
        _ => return Err("expected strict".into()),
    };
    let mut values = Vec::with_capacity(n);
    let mut worst = (0., 0usize, V::ZERO, V::ZERO);
    let mut hint = 0usize;
    for i in 0..n {
        let p = a_rail.at(a_rail.len() * (i as f64 / (n - 1) as f64));
        let (dist, q) = nearest_on_hint(&b_rail, p, &mut hint);
        let error = (dist - limit.target).abs();
        if i == 0 || error > worst.0 {
            worst = (error, i, p, q);
        }
        values.push(dist * 1000.);
    }
    let pass = worst.0 <= limit.tolerance + 1e-10;
    let min = values.iter().copied().fold(f64::INFINITY, f64::min);
    let max = values.iter().copied().fold(0., f64::max);
    let detail = values
        .iter()
        .map(|d| format!("{d:.5}"))
        .collect::<Vec<_>>()
        .join(",");
    let report = format!(
        "edges={a},{b} allowance={allow} stations={n} pass={pass} min_mm={min:.6} max_mm={max:.6} target_mm={:.6} tolerance_mm={:.6} worst_mm={:.6} station={} at_m={} closest_m={} start_mm={:.6} end_mm={:.6} samples_mm={detail}",
        limit.target * 1000.,
        limit.tolerance * 1000.,
        worst.0 * 1000.,
        worst.1,
        xyz(worst.2),
        xyz(worst.3),
        values[0],
        values[n - 1]
    );
    if strict && !pass {
        return Err(report);
    }
    Ok(report)
}

// Mesh vertices alternate front and back. Interior aperture samples are
// omitted; use the *rendered* split normals rather than recomputing them
// from a high precision control net that may differ after tessellation.
fn edge_normal(s: &Scene, name: &str, g: &Grid, edge: Side, t: f64) -> Res<V> {
    let o = s.get(name)?;
    let hole = record(s, s.linked.get(name).map_or(name, String::as_str))?.hole;
    let k = t * edge.span(g) as f64;
    let i = (k as usize).min(edge.span(g) - 1);
    let normal = |row| -> Res<V> {
        let (u, v) = edge.coords(g, row, 0);
        let mut sample = g.index(u, v);
        if let Some(h) = hole {
            let nx = h.hi[0] - h.lo[0] - 1;
            let ny = h.hi[1] - h.lo[1] - 1;
            sample -= nx * v.saturating_sub(h.lo[1] + 1).min(ny);
            if v > h.lo[1] && v < h.hi[1] {
                sample -= u.saturating_sub(h.lo[0] + 1).min(nx);
            }
        }
        let n = Vec3::from(
            *o.mesh
                .normals
                .get(2 * sample)
                .ok_or("missing evaluated edge normal")?,
        )
        .as_dvec3();
        (rot(o) * (n / o.scale.as_dvec3()))
            .try_normalize()
            .ok_or_else(|| "invalid edge normal".into())
    };
    normal(i)?
        .lerp(normal(i + 1)?, k - i as f64)
        .try_normalize()
        .ok_or_else(|| "undefined edge normal".into())
}

fn join(s: &Scene, a: &str, b: &str, opts: &[&str]) -> Res<String> {
    let (key_a, ea) = Side::parse(a)?;
    let (key_b, eb) = Side::parse(b)?;
    let ga = world_grid(s, key_a)?;
    let gb = world_grid(s, key_b)?;
    let n = count(opts.first().copied().unwrap_or("50"), 2, 1024)?;
    let (az, el) = match opts {
        [] | [_] => (32., 25.),
        [_, az, el] => (angle(az)?, elevation(el)?),
        _ => return Err("expected [stations [az el]]".into()),
    };
    let view = view_direction(az, el);
    let reflected = |n: V| 2. * n.dot(view) * n - view;
    let mut peak = [(0., 0usize, V::ZERO); 4];
    for i in 0..n {
        let t = i as f64 / (n - 1) as f64;
        let (x, y) = (ea.jet(&ga, t), eb.jet(&gb, t));
        let (na, nb) = (
            edge_normal(s, key_a, &ga, ea, t)?,
            edge_normal(s, key_b, &gb, eb, t)?,
        );
        let metrics = [
            x.p.distance(y.p) * 1000.,
            na.angle_between(nb).to_degrees(),
            (x.curvature(na)? - y.curvature(nb)?).abs(),
            reflected(na).angle_between(reflected(nb)).to_degrees(),
        ];
        for (best, v) in peak.iter_mut().zip(metrics) {
            if !v.is_finite() {
                return Err("undefined panel curvature".into());
            }
            if i == 0 || v > best.0 {
                *best = (v, i, x.p);
            }
        }
    }
    let mut out = format!("edges={a},{b} stations={n} az={az} el={el}");
    for (metric, (peak, station, p)) in [
        "distance_mm",
        "angle_deg",
        "curvature_delta_inv_m",
        "reflection_deg",
    ]
    .into_iter()
    .zip(peak)
    {
        let _ = write!(
            out,
            " {metric}={peak:.9} {metric}_station={station} {metric}_at_m={}",
            xyz(p)
        );
    }
    Ok(out)
}

pub(super) fn query(s: &Scene, f: &[&str]) -> Res<Option<String>> {
    Ok(Some(match f {
        ["panelgap", a, b, id, opts @ ..] if opts.len() <= 2 => gap(s, a, b, id, opts)?,
        ["joinreport", a, b, opts @ ..] => join(s, a, b, opts)?,
        ["bodyinfo", name] => {
            let r = record(s, name)?;
            let dims = if let Some(g) = &r.evaluated {
                format!("{}x{}", g.u, g.v)
            } else {
                "fitting".into()
            };
            format!(
                "body={name} intervals={dims} thickness_mm={:.6} operations={} sources={} opening={} tris={}",
                r.thickness * 1000.,
                r.operations.len(),
                r.inputs().join(","),
                r.hole.is_some(),
                s.get(name)?.tris()
            )
        }
        ["panelat", name, u, v] => {
            let g = world_grid(s, name)?;
            let (u, v) = (range(u, 0., 1.)?, range(v, 0., 1.)?);
            if let Some(h) = record(s, s.linked.get(*name).map_or(*name, String::as_str))?.hole {
                let (x, y) = (u * g.u as f64, v * g.v as f64);
                if x > h.lo[0] as f64
                    && x < (h.hi[0] as f64)
                    && y > h.lo[1] as f64
                    && y < (h.hi[1] as f64)
                {
                    return Err("point lies inside aperture".into());
                }
            }
            let p = g.at(u, v);
            format!("x_m={:.9} y_m={:.9} z_m={:.9}", p.x, p.y, p.z)
        }
        _ => return Ok(None),
    }))
}

impl Bodies {
    pub fn history_cost(&self, other: &Self) -> usize {
        let grid = |g: &Grid| g.p.capacity() * std::mem::size_of::<V>();
        let mut total = self.records.len() * 128;
        for (k, r) in &self.records {
            let next = other.records.get(k);
            if next.is_some_and(|n| Arc::ptr_eq(r, n)) {
                continue;
            }
            total += 1536 + r.operations.capacity() * std::mem::size_of::<Operation>();
            for op in &r.operations {
                if let Operation::Trim(_, d) = op {
                    total += d.capacity() * 8;
                }
            }
            if let Source::Scan(g) = &r.source
                && !next.is_some_and(
                    |n| matches!(&n.source,Source::Scan(other) if Arc::ptr_eq(other,g)),
                )
            {
                total += grid(g);
            }
            if let Some(g) = &r.evaluated {
                total += grid(g);
            }
        }
        total
    }
}

pub(super) fn curvature_comb(
    s: &Scene,
    name: &str,
    axis: &str,
    row: &str,
    gain: &str,
    offset: &str,
) -> Res<String> {
    let g = world_grid(s, name)?;
    let side = match axis {
        "u" => U0,
        "v" => skin::V0,
        _ => return Err("expected u or v".into()),
    };
    let row = count(row, 0, side.span(&g))?;
    if let Some(h) = record(s, s.linked.get(name).map_or(name, String::as_str))?.hole {
        let i = usize::from(side.u);
        if row > h.lo[i] && row < h.hi[i] {
            return Err("opening interrupts this comb, choose an uncut row".into());
        }
    }
    let scale = positive(s, gain)?;
    let total = side.width(&g) - 1;
    let first = count(offset, 0, total - 1)?;
    let more = total > first + 96;
    let mut peak = (0.0f64, 0, V::ZERO);
    let mut traces = String::new();
    for j in 1..side.width(&g) {
        let (u, v) = side.coords(&g, row, j);
        let p = g.get(u, v);
        let (a, b) = (p - side.at(&g, row, j - 1), side.at(&g, row, j + 1) - p);
        let n = g.normal(u, v)?;
        let curvature = 2. * n.dot(b.normalize() - a.normalize()) / (a.length() + b.length());
        if !curvature.is_finite() {
            return Err("invalid curvature sample".into());
        }
        if j == 1 || curvature.abs() > peak.0 {
            peak = (curvature.abs(), j, p);
        }
        if j <= first || j > first + 96 {
            continue;
        }
        let tip = checked(p + n * (curvature * scale))?;
        let _ = write!(
            traces,
            "\n{j} k={curvature:.7} from={} tip={}",
            xyz(p),
            xyz(tip)
        );
    }
    Ok(format!(
        "body={name} axis={axis} row={row} max_abs_inv_m={:.8} station={} at_m={} gain_m_per_inv_m={scale:.8} offset={first} more={more}{traces}",
        peak.0,
        peak.1,
        xyz(peak.2)
    ))
}

//! Grounded rigid mechanisms. Pose and drive graphs are sorted separately:
//! a steering rack can be driven by a wheel without parenting it to the wheel.
use super::*;
use contact::{Budget, Contact, Pairs, SolidCache};

#[derive(Clone, Debug)]
struct Port {
    owner: Option<String>,
    frame: Frame,
}
impl Port {
    fn scaled(&self, s: &Scene) -> Res<Frame> {
        let Some(owner) = &self.owner else {
            return Ok(self.frame);
        };
        let scale = s.get(owner)?.scale.as_dvec3();
        Frame::new(
            scale * self.frame.p,
            scale * (self.frame.q * V::X),
            scale * self.frame.axis(),
        )
    }
    fn world(&self, s: &Scene) -> Res<Frame> {
        if let Some(key) = &self.owner {
            let o = s.get(key)?;
            let f = self.scaled(s)?;
            Ok(Frame {
                p: checked(o.position.as_dvec3() + rot(o) * f.p)?,
                q: (rot(o) * f.q).normalize(),
            })
        } else {
            Ok(self.frame)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Fixed,
    Hinge,
    Slider,
}
impl Kind {
    fn parse(s: &str) -> Res<Self> {
        match s {
            "fixed" => Ok(Self::Fixed),
            "hinge" => Ok(Self::Hinge),
            "slider" => Ok(Self::Slider),
            _ => Err("expected fixed, hinge or slider".into()),
        }
    }
    fn read(self, s: &Scene, v: &str) -> Res<f64> {
        match self {
            Self::Hinge => angle(v),
            Self::Slider => length(s, v),
            Self::Fixed => Err("fixed mechanism has no travel".into()),
        }
    }
    fn unit(self) -> &'static str {
        if self == Self::Hinge { "deg" } else { "m" }
    }
}

#[derive(Clone, Debug)]
struct Gear {
    driver: String,
    ratio: f64,
    bias: f64,
}
#[derive(Clone, Debug)]
struct Mate {
    kind: Kind,
    child: String,
    parent: String,
    min: f64,
    max: f64,
    value: f64,
    gear: Option<Gear>,
    exploded: V,
}
impl Mate {
    fn check(&self, name: &str, v: f64) -> Res<()> {
        if !(self.min..=self.max).contains(&v) {
            return Err(format!(
                "{name}: travel {v} outside {}..{} {}",
                self.min,
                self.max,
                self.kind.unit()
            ));
        }
        Ok(())
    }
    fn target(&self, s: &Scene, value: f64) -> Res<(String, Frame, V)> {
        let motion = &s.assemblies.motion;
        let (a, b) = (&motion.ports[&self.child], &motion.ports[&self.parent]);
        let child = a.owner.as_ref().ok_or("child must have a part")?;
        let (from, to) = (a.scaled(s)?, b.world(s)?);
        let q = if self.kind == Kind::Hinge {
            DQuat::from_rotation_z(value.to_radians())
        } else {
            DQuat::IDENTITY
        };
        let slide = if self.kind == Kind::Slider { value } else { 0. };
        let target = to.to_world(self.exploded + V::Z * slide);
        let q = (to.q * q * from.q.inverse()).normalize();
        Ok((
            child.clone(),
            Frame {
                q,
                p: target - q * from.p,
            },
            target,
        ))
    }
}

#[derive(Clone, Default, Debug)]
pub(super) struct Mechanisms {
    ports: BTreeMap<String, Port>,
    mates: BTreeMap<String, Mate>,
}
impl Mechanisms {
    pub fn active(&self) -> bool {
        !self.ports.is_empty()
    }
    fn get(&self, k: &str) -> Res<&Mate> {
        self.mates
            .get(k)
            .ok_or_else(|| format!("unknown mechanism {k:.64}"))
    }
    fn port(&self, k: &str) -> Res<&Port> {
        self.ports
            .get(k)
            .ok_or_else(|| format!("unknown hardpoint {k:.64}"))
    }
}

// Single-parent graphs. Each walk stops at a completed node, a root, or a
// back-edge, so coincident or very deep hierarchies never recurse.
fn ordered<'a>(graph: &BTreeMap<&'a str, Option<&'a str>>, what: &str) -> Res<Vec<&'a str>> {
    let mut done = BTreeSet::new();
    let mut seen = BTreeSet::new();
    let mut order = Vec::with_capacity(graph.len());
    let mut chain = Vec::new();
    for &name in graph.keys() {
        let mut next = Some(name);
        while let Some(k) = next {
            if done.contains(k) {
                break;
            }
            if !seen.insert(k) {
                return Err(format!("{what} cycle through {k}"));
            }
            chain.push(k);
            next = *graph
                .get(k)
                .ok_or_else(|| format!("missing {what} source {k}"))?;
        }
        while let Some(k) = chain.pop() {
            done.insert(k);
            order.push(k);
        }
    }
    Ok(order)
}

fn solve(s: &mut Scene) -> Res<()> {
    // Borrow a snapshot while mutating only the scene's transform table.
    let state = s.assemblies.clone();
    let m = &state.motion;
    if m.mates.is_empty() {
        return Ok(());
    }
    let mut by_child = BTreeMap::new();
    let mut drivers = BTreeMap::new();
    for (name, mate) in &m.mates {
        let a = m
            .port(&mate.child)?
            .owner
            .as_deref()
            .ok_or("expected child object")?;
        if by_child.insert(a, name.as_str()).is_some() {
            return Err(format!("{a} already has a mechanism parent"));
        }
        drivers.insert(name.as_str(), mate.gear.as_ref().map(|g| g.driver.as_str()));
        // Legacy sockets use translation only. Mixing a driven member and
        // a socket parent in a cycle would silently invalidate one solver.
        let parent = m.port(&mate.parent)?.owner.as_deref();
        if s.attachments.contains_key(a) || parent.is_some_and(|p| s.attachments.contains_key(p)) {
            return Err("unsnap socket-driven objects before mating them".into());
        }
        s.get(a)?;
        if let Some(p) = parent {
            s.get(p)?;
        }
    }
    let mut values = BTreeMap::<&str, f64>::new();
    for name in ordered(&drivers, "gear")? {
        let mate = &m.mates[name];
        let value = if let Some(gear) = &mate.gear {
            values[gear.driver.as_str()] * gear.ratio + gear.bias
        } else {
            mate.value
        };
        mate.check(name, value)?;
        values.insert(name, value);
    }
    let mut parents = BTreeMap::new();
    for (name, mate) in &m.mates {
        let port = &m.ports[&mate.parent];
        let source = port.owner.as_deref().and_then(|p| by_child.get(p)).copied();
        parents.insert(name.as_str(), source);
    }
    for name in ordered(&parents, "mechanism")? {
        let mate = &m.mates[name];
        let (child, f, target) = mate.target(s, values[name])?;
        let o = s.get(&child)?;
        if o.position != f.p.as_vec3() || o.rotation != f.q.as_quat().normalize() {
            pose(s, &child, f)?;
        }
        let measured = m.ports[&mate.child].world(s)?;
        if measured.p.distance(target) > 0.00001 {
            return Err(format!("cannot resolve {name} to 0.01 mm at this scale"));
        }
    }
    if values.iter().any(|(&name, &v)| m.mates[name].value != v) {
        let live = &mut Arc::make_mut(&mut s.assemblies).motion;
        for (name, value) in values {
            live.mates.get_mut(name).unwrap().value = value;
        }
    }
    if !s.attachments.is_empty() {
        s.solve_sockets()?;
    }
    Ok(())
}

pub(super) fn refresh(s: &mut Scene, fields: &[&str]) -> Res<()> {
    let fields = fields.strip_prefix(&["sized"]).unwrap_or(fields);
    if let [op, sel, ..] = fields {
        let selected = |name: &str| {
            sel.strip_suffix('*')
                .map_or(name == *sel, |p| name.starts_with(p))
        };
        let ports = &s.assemblies.motion.ports;
        if matches!(*op, "origin" | "pivotref")
            && ports
                .values()
                .any(|p| p.owner.as_deref().is_some_and(&selected))
        {
            return Err("remove hardpoints before changing the object's local origin".into());
        }
        if matches!(
            *op,
            "at" | "move" | "rotate" | "onframe" | "turnabout" | "snappoint"
        ) {
            for (name, j) in &s.assemblies.motion.mates {
                if ports[&j.child].owner.as_deref().is_some_and(&selected) {
                    return Err(format!(
                        "use drivejoint or unmount {name} before positioning a driven member"
                    ));
                }
            }
        }
    }
    // Unmounted points follow the life of the object. A used mount must be
    // released explicitly, so removing a parent cannot silently rebase a part.
    let removed: Vec<_> = s
        .assemblies
        .motion
        .ports
        .iter()
        .filter(|(_, p)| p.owner.as_ref().is_some_and(|k| !s.objects.contains_key(k)))
        .map(|(k, _)| k.clone())
        .collect();
    if !removed.is_empty() {
        for name in removed {
            drop_port(s, &name)?;
        }
    }
    if !matches!(
        fields.first(),
        Some(
            &("mat"
                | "paint"
                | "pbr"
                | "maps"
                | "wear"
                | "camera"
                | "lighting"
                | "viewpoint"
                | "units"
                | "allowance"
                | "datum")
        )
    ) {
        solve(s)?;
    }
    Ok(())
}

fn drop_port(s: &mut Scene, k: &str) -> Res<()> {
    if let Some((name, _)) = s
        .assemblies
        .motion
        .mates
        .iter()
        .find(|(_, j)| j.child == k || j.parent == k)
    {
        return Err(format!("unmount {name} before removing hardpoint {k}"));
    }
    state(s).motion.ports.remove(k).ok_or("unknown hardpoint")?;
    Ok(())
}

fn drive(s: &mut Scene, name: &str, v: f64) -> Res<()> {
    let j = s.assemblies.motion.get(name)?;
    if let Some(g) = &j.gear {
        return Err(format!("drive {} instead", g.driver));
    }
    j.check(name, v)?;
    state(s).motion.mates.get_mut(name).unwrap().value = v;
    Ok(())
}

pub(super) fn edit(s: &mut Scene, f: &[&str]) -> Res<bool> {
    let motion = &s.assemblies.motion;
    match f {
        ["hardpoint", name, owner, p, x, z] => {
            unique(&motion.ports, name, 2048)?;
            let owner = if *owner == "-" {
                None
            } else {
                s.get(owner)?;
                Some(owner.to_string())
            };
            let frame = Frame::new(point(s, p)?, triple(x, number)?, triple(z, number)?)?;
            state(s)
                .motion
                .ports
                .insert(name.to_string(), Port { owner, frame });
        }
        ["unport", name] => drop_port(s, name)?,
        ["mechanism", name, kind, a, b, opts @ ..] => {
            unique(&motion.mates, name, 1024)?;
            let (child, parent) = (motion.port(a)?, motion.port(b)?);
            if child.owner.is_none() || child.owner == parent.owner {
                return Err("need a child and a distinct parent or ground".into());
            }
            let kind = Kind::parse(kind)?;
            let (min, max, value) = match opts {
                [] if kind == Kind::Fixed => (0., 0., 0.),
                [lo, hi, initial @ ..] if initial.len() <= 1 && kind != Kind::Fixed => {
                    let (min, max) = (kind.read(s, lo)?, kind.read(s, hi)?);
                    if min >= max {
                        return Err("expected increasing travel limits".into());
                    }
                    (
                        min,
                        max,
                        kind.read(s, initial.first().copied().unwrap_or("0"))?,
                    )
                }
                _ => {
                    return Err(
                        "fixed takes no limits. hinge and slider need min max [initial]".into(),
                    );
                }
            };
            let mate = Mate {
                kind,
                child: a.to_string(),
                parent: b.to_string(),
                min,
                max,
                value,
                gear: None,
                exploded: V::ZERO,
            };
            mate.check(name, value)?;
            state(s).motion.mates.insert(name.to_string(), mate);
        }
        ["gearlink", name, driver, ratio, rest @ ..] if rest.len() <= 1 => {
            let (a, b) = (motion.get(name)?, motion.get(driver)?);
            if a.kind == Kind::Fixed || b.kind == Kind::Fixed || a.gear.is_some() {
                return Err("gearlink needs a free follower and two moving mechanisms".into());
            }
            let ratio = number(ratio)?;
            if ratio == 0. {
                return Err("expected nonzero ratio".into());
            }
            let bias = a.kind.read(s, rest.first().copied().unwrap_or("0"))?;
            let gear = Gear {
                driver: driver.to_string(),
                ratio,
                bias,
            };
            state(s).motion.mates.get_mut(*name).unwrap().gear = Some(gear);
        }
        ["ungear", name] => {
            state(s)
                .motion
                .mates
                .get_mut(*name)
                .and_then(|j| j.gear.take())
                .ok_or("expected a geared follower")?;
        }
        ["drivejoint", name, v] => drive(s, name, motion.get(name)?.kind.read(s, v)?)?,
        ["explodejoint", name, v] => {
            let offset = point(s, v)?;
            state(s)
                .motion
                .mates
                .get_mut(*name)
                .ok_or("unknown mechanism")?
                .exploded = offset;
        }
        ["unmount", name] => {
            if motion
                .mates
                .values()
                .any(|m| m.gear.as_ref().is_some_and(|g| g.driver == *name))
            {
                return Err("ungear followers before removing their driver".into());
            }
            state(s)
                .motion
                .mates
                .remove(*name)
                .ok_or("unknown mechanism")?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

// A speed bound per unit of normalized sweep time. For a point fixed
// in a rotating body, |v| <= |v_origin| + |angular speed| * radius.
// Blend neither endpoint transforms nor bounding boxes: a full revolution
// can put every vertex back exactly where it started.
fn speed_bound(s: &Scene, start: &Mechanisms, pairs: &Pairs) -> Res<f64> {
    let m = &s.assemblies.motion;
    let mut owners = BTreeMap::new();
    for (name, mate) in &m.mates {
        let child = m.ports[&mate.child]
            .owner
            .as_deref()
            .ok_or("missing driven object")?;
        owners.insert(child, name.as_str());
    }
    let graph = m
        .mates
        .iter()
        .map(|(name, mate)| {
            let parent = m.ports[&mate.parent]
                .owner
                .as_deref()
                .and_then(|k| owners.get(k))
                .copied();
            (name.as_str(), parent)
        })
        .collect();
    let mut speeds = BTreeMap::new();
    for name in ordered(&graph, "mechanism")? {
        let mate = &m.mates[name];
        let a = start.get(name)?.value;
        let b = mate.value;
        let delta = (b - a).abs();
        let (parent_linear, parent_spin): (f64, f64) =
            graph[name].map_or((0., 0.), |parent| speeds[parent]);
        let mut linear = parent_linear
            + parent_spin * (m.ports[&mate.parent].scaled(s)?.p.length() + mate.exploded.length());
        let mut spin = parent_spin;
        match mate.kind {
            Kind::Fixed => (),
            Kind::Hinge => spin += delta.to_radians(),
            Kind::Slider => linear += delta + parent_spin * a.abs().max(b.abs()),
        }
        linear += spin * m.ports[&mate.child].scaled(s)?.p.length();
        speeds.insert(name, (linear, spin));
    }
    let mut cached = BTreeMap::new();
    pairs.relative_speed(|selected| {
        let mut key = selected;
        // Translation-only socket children follow a point inside the
        // parent's local bounds. No additional angular speed is inherited.
        while let Some(edge) = s.attachments.get(key) {
            key = &edge.parent;
        }
        let Some(&name) = owners.get(key) else {
            return Ok(0.);
        };
        if let Some(&v) = cached.get(name) {
            return Ok(v);
        }
        let (linear, spin) = speeds[name];
        let o = s.get(key)?;
        let mut r2 = 0.0f64;
        if spin > 0. {
            let scale = o.scale.as_dvec3();
            for (i, &v) in o.mesh.positions.iter().enumerate() {
                if i.is_multiple_of(4096) {
                    crate::operation::checkpoint()?;
                }
                r2 = r2.max((Vec3::from(v).as_dvec3() * scale).length_squared());
            }
        }
        let limit = linear + spin * r2.sqrt();
        cached.insert(name, limit);
        Ok(limit)
    })
}

fn sweep(s: &Scene, name: &str, args: &[&str]) -> Res<String> {
    let [from, to, steps, moving, obstacle, opts @ ..] = args else {
        return Err("sweepjoint id from to intervals moving obstacles [minimum]".into());
    };
    if opts.len() > 1 {
        return Err("expected at most one minimum clearance".into());
    }
    let mate = s.assemblies.motion.get(name)?;
    let (from, to) = (mate.kind.read(s, from)?, mate.kind.read(s, to)?);
    let steps = count(steps, 1, 512)?;
    let min = contact::minimum(s, opts.first())?;
    let pairs = Pairs::new(s, moving, obstacle, steps + 1)?;
    let mut work = Budget::default();
    let mut cache = SolidCache::default();
    let mut sim = s.clone();
    // Every gear is affine, so checking both endpoints validates travel
    // even when the first contact occurs before reaching the second pose.
    drive(&mut sim, name, from)?;
    solve(&mut sim)?;
    let start = sim.assemblies.clone();
    let mut left = pairs.nearest_cached(&sim, &mut cache, &mut work)?;
    let end = if from == to {
        left.clone()
    } else {
        drive(&mut sim, name, to)?;
        solve(&mut sim)?;
        pairs.nearest_cached(&sim, &mut cache, &mut work)?
    };
    let speed = speed_bound(&sim, &start.motion, &pairs)?;
    let unit = mate.kind.unit();
    let hit = |c: &Contact| c.contact() || c.gap() + 1e-10 < min;
    let position = |t: f64| if t == 1. { to } else { from + (to - from) * t };
    let report = |lo: f64, hi: f64, c: &Contact, count: usize| {
        format!(
            "joint={name} first_{unit}={:.9} bracket_{unit}={:.9} intervals={steps} poses={count} {}",
            position(hi),
            (position(hi) - position(lo)).abs(),
            c.report(min)
        )
    };
    if hit(&left) {
        return Ok(report(0., 0., &left, 2));
    }
    if from == to {
        return Ok(format!(
            "joint={name} contact=none intervals={steps} poses=1 sample_min_mm={:.7}",
            left.gap() * 1000.
        ));
    }
    let mut samples = 2usize;
    let mut smallest = end.gap().min(left.gap());
    let mut evaluate = |t: f64| -> Res<Contact> {
        crate::operation::checkpoint()?;
        if samples >= pairs.max_poses {
            return Err(
                "sweep refinement budget exceeded, shorten travel or narrow the selection".into(),
            );
        }
        drive(&mut sim, name, position(t))?;
        solve(&mut sim)?;
        samples += 1;
        let c = pairs.nearest_cached(&sim, &mut cache, &mut work)?;
        smallest = smallest.min(c.gap());
        Ok(c)
    };
    // At an interior hit the distances from each clear endpoint to
    // the threshold cannot sum to more than the interval's total travel
    // bound. Subdivide only ambiguous intervals, visiting earlier ones
    // first. This also catches collisions wholly between coarse samples.
    let threshold = min.max(1e-8);
    let mut uncertain = None;
    for i in 1..=steps {
        let t0 = (i - 1) as f64 / steps as f64;
        let t1 = i as f64 / steps as f64;
        let right = if i == steps {
            end.clone()
        } else {
            evaluate(t1)?
        };
        let mut stack = vec![(t0, t1, left.gap(), right.clone(), 0u8)];
        while let Some((a, b, da, c, level)) = stack.pop() {
            if !hit(&c) && (speed == 0. || da + c.gap() - 2. * threshold > speed * (b - a)) {
                continue;
            }
            if level == 24 {
                if hit(&c) {
                    return Ok(report(uncertain.unwrap_or(a), b, &c, samples));
                }
                // Near tangency may be indistinguishable at f32 pose
                // precision. Never advertise such a sweep as collision-free.
                uncertain.get_or_insert(a);
                continue;
            }
            let mid = (a + b) * 0.5;
            let test = evaluate(mid)?;
            if !hit(&test) {
                stack.push((mid, b, test.gap(), c, level + 1));
            }
            stack.push((a, mid, da, test, level + 1));
        }
        left = right;
    }
    if let Some(t) = uncertain {
        return Err(format!(
            "unresolved near-contact at {unit}={:.9}, shorten the sweep around this pose",
            position(t)
        ));
    }
    Ok(format!(
        "joint={name} contact=none intervals={steps} poses={samples} sample_min_mm={:.7}",
        smallest * 1000.
    ))
}

pub(super) fn query(s: &Scene, f: &[&str]) -> Res<Option<String>> {
    let motion = &s.assemblies.motion;
    Ok(Some(match f {
        ["hardpointinfo", name] => {
            let port = motion.port(name)?;
            let f = port.world(s)?;
            format!(
                "hardpoint={name} object={} origin_m={} x={} axis={}",
                port.owner.as_deref().unwrap_or("-"),
                xyz(f.p),
                xyz(f.q * V::X),
                xyz(f.axis())
            )
        }
        ["jointstate", name] => {
            let m = motion.get(name)?;
            let a = &motion.ports[&m.child];
            let b = &motion.ports[&m.parent];
            let from = a.world(s)?;
            let to = b.world(s)?;
            let (_, _, target) = m.target(s, m.value)?;
            let unit = m.kind.unit();
            format!(
                "joint={name} kind={:?} child={} parent={} value_{unit}={:.10} min_{unit}={} max_{unit}={} driver={} exploded_m={} residual_mm={:.8} axis_deg={:.8}",
                m.kind,
                a.owner.as_deref().unwrap_or("-"),
                b.owner.as_deref().unwrap_or("-"),
                m.value,
                m.min,
                m.max,
                m.gear.as_ref().map_or("-", |g| &g.driver),
                xyz(m.exploded),
                from.p.distance(target) * 1000.,
                from.axis().angle_between(to.axis()).to_degrees()
            )
        }
        ["partclear", a, b, opts @ ..] if opts.len() <= 1 => {
            let min = contact::minimum(s, opts.first())?;
            Pairs::new(s, a, b, 1)?
                .nearest(s, &mut Budget::default())?
                .report(min)
        }
        ["sweepjoint", name, args @ ..] => sweep(s, name, args)?,
        _ => return Ok(None),
    }))
}

impl Mechanisms {
    pub fn history_cost(&self) -> usize {
        self.ports.len() * 320 + self.mates.len() * 512
    }
}

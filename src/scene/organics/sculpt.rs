//! Sparse, reversible displacements in a geometric vertex's moving frame.
//! A stroke records rest-space offsets once. Rebuilding a stack never resamples
//! the original world-space brush or subtracts from already displaced geometry.
use super::*;

#[derive(Clone, Debug)]
pub(super) struct Stack {
    base: Arc<Mesh>,
    weights: Option<Arc<[Skin]>>,
    original: Option<rig::SurfaceBinding>,
    masks: Option<Arc<[u32]>>,
    skin_stamp: Option<u64>,
    last: Weak<Mesh>,
    layers: Vec<Layer>,
}
#[derive(Clone, Debug)]
struct Layer {
    name: String,
    level: usize,
    amount: f32,
    strokes: usize,
    offsets: Arc<BTreeMap<usize, Vec3>>,
}
struct Cage {
    index: Vec<usize>,
    adjacent: Vec<Vec<usize>>,
    basis: Vec<Mat3>,
}
impl Cage {
    fn new(m: &Mesh) -> Res<Self> {
        let n = m.positions.len();
        let mut lookup = HashMap::new();
        let index = m
            .positions
            .iter()
            .enumerate()
            .map(|(i, &p)| *lookup.entry(surface::key(p)).or_insert(i))
            .collect::<Vec<_>>();
        let mut adjacent = vec![Vec::new(); n];
        let mut normal = vec![Vec3::ZERO; n];
        for &t in m.indices.as_chunks::<3>().0 {
            let ids = t.map(|i| index[i as usize]);
            let p = points(m, t);
            let n = unit(area(p), "sculpt triangle")?;
            for k in 0..3 {
                let id = ids[k];
                let a = p[(k + 1) % 3] - p[k];
                let b = p[(k + 2) % 3] - p[k];
                normal[id] += n * a.cross(b).length().atan2(a.dot(b));
                adjacent[id].push(ids[(k + 1) % 3]);
                adjacent[id].push(ids[(k + 2) % 3]);
            }
        }
        let mut basis = vec![Mat3::IDENTITY; n];
        for i in 0..n {
            if index[i] != i {
                continue;
            }
            adjacent[i].sort_unstable();
            adjacent[i].dedup();
            let z = unit(normal[i], "sculpt vertex normal")?;
            let p = Vec3::from(m.positions[i]);
            let x = adjacent[i]
                .iter()
                .find_map(|&j| {
                    let edge = Vec3::from(m.positions[j]) - p;
                    (edge - z * z.dot(edge)).try_normalize()
                })
                .ok_or("no tangent at sculpt point")?;
            basis[i] = Mat3::from_cols(x, z.cross(x), z);
        }
        Ok(Self {
            index,
            adjacent,
            basis,
        })
    }
}

struct Evaluation {
    mesh: Mesh,
    weights: Option<Weights>,
    masks: Option<Vec<u32>>,
    frame: Option<Cage>,
}

// Never restore a saved automatic binding over a newly painted or rebound
// object. Check the effective assignments, including split corrective masks.
pub(super) fn skin_stamp(s: &Scene, host: &str) -> Res<Option<u64>> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let d = s.get(host)?.draw(s);
    let Some(weights) = s.rig.surface_weights(host, &d) else {
        return Ok(None);
    };
    let mut h = DefaultHasher::new();
    s.rig.fx_rigid_joint(host).hash(&mut h);
    s.rig.has_pins(host).hash(&mut h);
    s.rig.corrective_masks(host, &d).hash(&mut h);
    for (ids, values) in weights {
        ids.hash(&mut h);
        values.map(f32::to_bits).hash(&mut h);
    }
    Ok(Some(h.finish()))
}
impl Stack {
    pub(super) fn cost(&self) -> (usize, usize, usize) {
        (
            self.layers.len(),
            self.base.indices.len() / 3,
            self.layers.iter().map(|l| l.offsets.len()).sum(),
        )
    }
    pub fn check(&self, s: &Scene, name: &str) -> Res<()> {
        if !self.last.ptr_eq(&Arc::downgrade(&s.get(name)?.mesh)) {
            return Err(format!(
                "{name} changed outside the sculpt stack, use sculptfreeze to keep the current mesh"
            ));
        }
        if self.skin_stamp != skin_stamp(s, name)? {
            return Err("binding changed, sculptfreeze before changing skin".into());
        }
        Ok(())
    }
    pub fn commit(&mut self, s: &mut Scene, name: &str, material: Option<&str>) -> Res<()> {
        let evaluated = self.evaluate(None)?;
        publish(
            s,
            name,
            evaluated.mesh,
            evaluated.weights,
            material,
            evaluated.masks.as_deref(),
        )?;
        // Restoring the actual binding retains auto-weight radius, pin
        // membership and joint order without renormalizing a single float.
        if let Some(binding) = &self.original
            && self
                .layers
                .iter()
                .all(|l| l.amount == 0. || l.offsets.is_empty())
        {
            s.rig.restore_surface_binding(name, binding);
        }
        self.last = Arc::downgrade(&s.get(name)?.mesh);
        self.skin_stamp = skin_stamp(s, name)?;
        Ok(())
    }
    pub fn rebase(&mut self, m: Mesh, w: Option<Weights>) -> Res<()> {
        if self.base.indices != m.indices || self.base.positions.len() != m.positions.len() {
            return Err("sculpt layers need matching base topology".into());
        }
        self.base = Arc::new(m);
        self.original = None;
        if let Some(w) = w {
            self.weights = Some(w.into());
        }
        Ok(())
    }
    // through=Some(level) evaluates that exact lattice for painting. With
    // no active strokes the displayed surface is the original bit-for-bit.
    fn evaluate(&self, through: Option<usize>) -> Res<Evaluation> {
        let max = through.unwrap_or_else(|| {
            self.layers
                .iter()
                .filter(|l| l.amount > 0. && !l.offsets.is_empty())
                .map(|l| l.level)
                .max()
                .unwrap_or(0)
        });
        let mut m = (*self.base).clone();
        let mut w = self.weights.as_ref().map(|v| v.to_vec());
        let mut masks = self.masks.as_deref().map(<[u32]>::to_vec);
        let mut frame = None;
        for level in 0..=max {
            if level > 0 {
                refine::split(&mut m, &mut w, &mut masks, None, &mut Default::default())?;
            }
            let layers = self
                .layers
                .iter()
                .filter(|l| l.level == level && l.amount > 0. && !l.offsets.is_empty());
            if layers.clone().next().is_none() {
                if through == Some(level) {
                    frame = Some(Cage::new(&m)?);
                }
                continue;
            }
            let cage = Cage::new(&m)?;
            let mut shift = vec![Vec3::ZERO; m.positions.len()];
            for layer in layers {
                for (&i, &d) in layer.offsets.iter() {
                    if cage.index.get(i) != Some(&i) {
                        return Err("sculpt point identity changed".into());
                    }
                    shift[i] += cage.basis[i] * d * layer.amount;
                }
            }
            let before = m.clone();
            for (i, p) in m.positions.iter_mut().enumerate() {
                let d = shift[cage.index[i]];
                if d == Vec3::ZERO {
                    continue;
                }
                let next = Vec3::from(*p) + d;
                if !valid(next) {
                    return Err("sculpt leaves coordinate range".into());
                }
                *p = next.into();
            }
            check_change(&before, &m)?;
            adjust_normals(&mut m, &before)?;
            if through == Some(level) {
                frame = Some(cage);
            }
        }
        Ok(Evaluation {
            mesh: m,
            weights: w,
            masks,
            frame,
        })
    }
}

/// Skinning is affine per vertex. Invert its linear part to store a posed
/// displacement in rest space, rejecting singular elbow or twist frames.
fn pose_transforms(
    s: &Scene,
    host: &str,
    pose: Option<&str>,
    w: Option<&[Skin]>,
    masks: Option<&[u32]>,
    m: &Mesh,
) -> Res<Vec<Mat4>> {
    let mut d = s.get(host)?.draw(s);
    let Some(pose) = pose else {
        return Ok(vec![d.matrix; m.positions.len()]);
    };
    let (clip, t) = pose.split_once(',').ok_or("expected pose=clip,second")?;
    let t = range(t, 0., s.rig.duration(clip)?)?;
    let weights = w.ok_or("pose-space strokes require a bound surface")?;
    // The painting lattice may differ from the displayed LOD. Prepare a
    // temporary binding on the exact lattice and use the native evaluator
    // including oriented joints, dual quaternions and driven corrections.
    d.mesh = Arc::new(m.clone());
    let mut rig = s.rig.clone();
    rig.set_surface_weights(host, &d, weights)?;
    if let Some(masks) = masks {
        rig.set_corrective_masks(host, &d, masks)?;
    }
    let transforms = rig.surface_matrices(host, &d, clip, t)?;
    if transforms.iter().any(|m| !m.inverse().is_finite()) {
        return Err("singular posed sculpt frame".into());
    }
    Ok(transforms)
}

fn reflect(mut p: Vec3, axis: Option<usize>) -> Vec3 {
    if let Some(i) = axis {
        p[i] = -p[i]
    }
    p
}
fn stroke(
    s: &Scene,
    st: &State,
    host: &str,
    layer: &Layer,
    args: &[&str],
) -> Res<Vec<(usize, Vec3)>> {
    let [kind, center, radius, strength, rest @ ..] = args else {
        return Err("use help sculptstroke".into());
    };
    if !matches!(
        *kind,
        "grab" | "clay" | "smooth" | "flatten" | "inflate" | "crease" | "scrape" | "pinch"
    ) {
        return Err("unknown sculpt brush".into());
    }
    if layer.amount == 0. {
        return Err("enable the sculpt layer before painting".into());
    }
    let center = xyz(center)?;
    let radius = length(radius)?;
    let strength = range(strength, -1., 1.)?;
    let opts = Options::new(rest, &["dir", "mask", "mirror", "pose"])?;
    let axis = match opts.get("mirror") {
        None => None,
        Some("x") => Some(0),
        Some("y") => Some(1),
        Some("z") => Some(2),
        _ => return Err("mirror expects x, y or z".into()),
    };
    let direction = opts.get("dir").map(xyz).transpose()?;
    if *kind == "grab" && direction.is_none() {
        return Err("grab needs dir=x,y,z in meters".into());
    }
    if direction.is_some()
        && !matches!(
            *kind,
            "grab" | "clay" | "flatten" | "scrape" | "crease" | "pinch"
        )
    {
        return Err("this brush follows the surface, omit dir".into());
    }
    let Evaluation {
        mesh: m,
        weights: w,
        frame,
        masks,
    } = st.sculpts[host].evaluate(Some(layer.level))?;
    let frame = frame.unwrap();
    let transform = pose_transforms(
        s,
        host,
        opts.get("pose"),
        w.as_deref(),
        masks.as_deref(),
        &m,
    )?;
    let mut display = m.clone();
    for (i, p) in display.positions.iter_mut().enumerate() {
        *p = transform[i].transform_point3((*p).into()).into();
        let n = Vec3::from(display.normals[i]);
        display.normals[i] = unit(
            transform[i].inverse().transpose().transform_vector3(n),
            "posed normal",
        )?
        .into();
    }
    check_positions(&display)?;
    let masks = st.zones(&opts.list("mask")?, host, &display)?;
    let normal = if *kind == "grab" {
        Vec3::Z
    } else if let Some(dir) = direction {
        unit(dir, "brush direction")?
    } else {
        Tree::new(&display)?
            .nearest(center)?
            .anchor
            .normal(&display)?
    };
    let mut changes = Vec::new();
    for i in 0..display.positions.len() {
        if frame.index[i] != i {
            continue;
        }
        let p = Vec3::from(display.positions[i]);
        let mirrored = reflect(center, axis);
        let second = axis.is_some() && p.distance_squared(mirrored) < p.distance_squared(center);
        let symmetry = if second { axis } else { None };
        let delta = p - reflect(center, symmetry);
        let r = delta.length() / radius;
        if r >= 1. {
            continue;
        }
        let influence = masks.iter().fold(1f32, |a, m| a * (1. - m.influence(p)));
        if influence <= 0. {
            continue;
        }
        let plane = reflect(normal, symmetry);
        let h = delta.dot(plane);
        let inward = plane * h - delta;
        let n = unit(
            transform[i]
                .inverse()
                .transpose()
                .transform_vector3(frame.basis[i].z_axis),
            "brush normal",
        )?;
        let movement = match *kind {
            "grab" => reflect(direction.unwrap(), symmetry),
            "inflate" => n * (radius * 0.25),
            "clay" => plane * (0.18 * radius - h).clamp(0., 0.35 * radius),
            "flatten" => -plane * h,
            "scrape" => -plane * (h + 0.12 * radius).clamp(0., 0.35 * radius),
            "pinch" => inward * 0.65,
            "crease" => inward * 0.4 - n * (0.2 * radius * (1. - r)),
            "smooth" => {
                let nbrs = &frame.adjacent[i];
                nbrs.iter()
                    .map(|&j| Vec3::from(display.positions[j]))
                    .sum::<Vec3>()
                    / nbrs.len() as f32
                    - p
            }
            _ => unreachable!(),
        };
        let mut shift = movement * (strength * influence * falloff(r));
        if let Some(k) = axis
            && p[k].abs() < 1e-6 * radius
        {
            shift[k] = 0.;
        }
        if p + shift == p {
            continue;
        }
        let rest = transform[i].inverse().transform_vector3(shift);
        if !valid(rest) {
            return Err("invalid projected brush displacement".into());
        }
        changes.push((i, frame.basis[i].transpose() * rest));
    }
    if changes.is_empty() {
        return Err("brush missed all unmasked vertices or produced no displacement".into());
    }
    Ok(changes)
}

impl State {
    fn layer(&self, name: &str) -> Res<(&str, usize)> {
        self.sculpts
            .iter()
            .find_map(|(id, stack)| {
                stack
                    .layers
                    .iter()
                    .position(|l| l.name == name)
                    .map(|i| (id.as_str(), i))
            })
            .ok_or_else(|| format!("unknown sculpt layer {name:.64}"))
    }
    pub(super) fn layer_info(&self, s: &Scene, name: &str) -> Res<String> {
        let (host, i) = self.layer(name)?;
        let stack = &self.sculpts[host];
        stack.check(s, host)?;
        let l = &stack.layers[i];
        Ok(format!(
            "{name} host={host} level={} amount={} strokes={} displaced={} base_tris={} visible_tris={}",
            l.level,
            l.amount,
            l.strokes,
            l.offsets.len(),
            stack.base.indices.len() / 3,
            s.get(host)?.tris()
        ))
    }
    pub(super) fn sculpt_edit(
        &mut self,
        s: &mut Scene,
        name: &str,
        args: &[&str],
        op: &str,
    ) -> Res<()> {
        let host = match (op, args) {
            ("sculptlayer", [host, opts @ ..]) if opts.len() <= 1 => {
                if self.layer(name).is_ok() {
                    return Err("sculpt layer already exists".into());
                }
                let level = opts.first().map_or(Ok(0), |x| {
                    count(x.strip_prefix("level=").unwrap_or(x), 0, 3)
                })?;
                let m = source(s, host)?.mesh.clone();
                s.independent(host)?;
                if let Some(stack) = self.sculpts.get(*host) {
                    stack.check(s, host)?;
                } else {
                    self.sculpts.insert(
                        host.to_string(),
                        Stack {
                            base: m.clone(),
                            weights: skin(s, host)?.map(Arc::from),
                            original: s.rig.save_surface_binding(host),
                            masks: s
                                .rig
                                .corrective_masks(host, &s.get(host)?.draw(s))
                                .map(Arc::from),
                            skin_stamp: skin_stamp(s, host)?,
                            last: Arc::downgrade(&m),
                            layers: vec![],
                        },
                    );
                }
                let stack = self.sculpts.get_mut(*host).unwrap();
                if stack.base.indices.len() / 3 * 4usize.pow(level as u32) > MAX_SURFACE
                    || stack.layers.len() >= 64
                {
                    return Err("sculpt resolution exceeds surface or 64-layer limit".into());
                }
                stack.layers.push(Layer {
                    name: name.to_string(),
                    level,
                    amount: 1.,
                    strokes: 0,
                    offsets: Arc::default(),
                });
                return Ok(());
            }
            ("sculptfreeze", []) => {
                self.sculpts
                    .remove(name)
                    .ok_or("object has no sculpt layers")?;
                // Baking a procedural output also releases its generator.
                self.nodes.remove(name);
                return Ok(());
            }
            ("sculptbase", [dims]) => {
                if self.nodes.contains_key(name) {
                    return Err(
                        "edit the linked anatomy or orgrelease before changing proportions".into(),
                    );
                }
                let scale = xyz(dims)?;
                if scale.min_element() < 1e-5 {
                    return Err("base scale must be positive".into());
                }
                let stack = self
                    .sculpts
                    .get_mut(name)
                    .ok_or("object has no sculpt layers")?;
                stack.check(s, name)?;
                stack.original = None;
                let base = Arc::make_mut(&mut stack.base);
                for p in &mut base.positions {
                    *p = (Vec3::from(*p) * scale).into();
                }
                for n in &mut base.normals {
                    *n = unit(Vec3::from(*n) / scale, "scaled base normal")?.into();
                }
                validate(base)?;
                name.to_string()
            }
            ("sculptbase", ["from", other]) if name != *other => {
                if self.nodes.contains_key(name) {
                    return Err("orgrelease before changing base source".into());
                }
                let stack = self
                    .sculpts
                    .get_mut(name)
                    .ok_or("object has no sculpt layers")?;
                stack.check(s, name)?;
                stack.rebase((*source(s, other)?.mesh).clone(), None)?;
                name.to_string()
            }
            ("sculptset", [_]) | ("sculptstroke", _) => {
                let (host, i) = self.layer(name)?;
                let host = host.to_string();
                self.sculpts[&host].check(s, &host)?;
                if op == "sculptset" {
                    let amount = match args[0] {
                        "off" => 0.,
                        "on" => 1.,
                        x => range(x, 0., 2.)?,
                    };
                    self.sculpts.get_mut(&host).unwrap().layers[i].amount = amount;
                } else {
                    let changes = stroke(s, self, &host, &self.sculpts[&host].layers[i], args)?;
                    let layer = &mut self.sculpts.get_mut(&host).unwrap().layers[i];
                    let offsets = Arc::make_mut(&mut layer.offsets);
                    for (k, d) in changes {
                        *offsets.entry(k).or_default() += d;
                    }
                    layer.strokes += 1;
                }
                host
            }
            _ => return Err(format!("invalid arguments, use help {op}")),
        };
        self.check_limits()?;
        let stack = self.sculpts.get_mut(&host).unwrap();
        stack.commit(s, &host, None)?;
        if let Some(node) = self.nodes.get_mut(&host) {
            node.last = Some(stack.last.clone());
            if node.inherited_skin.is_some() {
                node.inherited_skin = stack.skin_stamp;
            }
        }
        self.rebuild(s, vec![host], false)
    }
}

impl Stack {
    pub(super) fn history_cost(&self) -> usize {
        self.base.storage()
            + self
                .weights
                .as_ref()
                .map_or(0, |v| std::mem::size_of_val(&**v))
            + self.masks.as_ref().map_or(0, |v| v.len() * 4)
            + self
                .layers
                .iter()
                .map(|v| v.offsets.len() * 48 + 192)
                .sum::<usize>()
    }
}

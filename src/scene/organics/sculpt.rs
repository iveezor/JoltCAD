//! Sparse, reversible displacements in a geometric vertex's moving frame.
//! A stroke records rest-space offsets once. Rebuilding a stack never resamples
//! the original world-space brush or subtracts from already displaced geometry.
use super::*;
use rayon::prelude::*;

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
        let index = weld_indices(m);
        let mut adjacent = vec![Vec::new(); n];
        let mut normal = vec![Vec3::ZERO; n];
        for &t in m.indices.as_chunks::<3>().0 {
            let ids = t.map(|i| index[i as usize]);
            let p = points(m, t);
            let fnrm = unit(area(p), "sculpt triangle")?;
            for k in 0..3 {
                let id = ids[k];
                normal[id] += corner_angle_normal(p, k, fnrm);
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

struct PreLevel {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
}

struct Evaluation {
    mesh: Mesh,
    weights: Option<Weights>,
    masks: Option<Vec<u32>>,
    frame: Option<Cage>,
    pre_level: Option<PreLevel>,
}

impl Stack {
    pub(super) fn has(&self, layer: &str) -> bool {
        self.layers.iter().any(|l| l.name == layer)
    }
    fn new(s: &Scene, host: &str) -> Res<Self> {
        let m = source(s, host)?.mesh.clone();
        Ok(Self {
            last: Arc::downgrade(&m),
            base: m,
            weights: skin(s, host)?.map(Arc::from),
            original: s.rig.save_surface_binding(host),
            masks: (s.rig)
                .corrective_masks(host, &s.get(host)?.draw(s))
                .map(Arc::from),
            skin_stamp: skin_stamp(s, host)?,
            layers: vec![],
        })
    }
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
        self.publish_evaluated(s, name, evaluated, material)
    }
    fn publish_evaluated(
        &mut self,
        s: &mut Scene,
        name: &str,
        evaluated: Evaluation,
        material: Option<&str>,
    ) -> Res<()> {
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
    /// Sync inherited weights from a `Mount` (`organlink`/`patchlink`) rebuild
    /// without breaking the sculpt stack or mismatching subdivided vertex counts.
    pub fn rebind(&mut self, s: &mut Scene, name: &str, weights: Weights) -> Res<()> {
        self.check(s, name)?;
        let base_n = self.base.positions.len();
        let base_weights = if weights.len() == base_n {
            weights
        } else if let Some(&w0) = weights.first()
            && weights.iter().all(|&w| w == w0)
        {
            vec![w0; base_n]
        } else {
            return Err("sculpt layers need matching base topology".into());
        };
        self.original = None;
        self.weights = Some(base_weights.into());
        self.commit(s, name, None)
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
    fn active_max_level(&self) -> usize {
        self.layers
            .iter()
            .filter(|l| l.amount > 0. && !l.offsets.is_empty())
            .map(|l| l.level)
            .max()
            .unwrap_or(0)
    }
    fn apply_level(
        &self,
        level: usize,
        m: &mut Mesh,
        cage: &Cage,
        pre_pos: &[[f32; 3]],
        pre_nrm: &[[f32; 3]],
    ) -> Res<()> {
        let mut shift = vec![Vec3::ZERO; m.positions.len()];
        for layer in self
            .layers
            .iter()
            .filter(|l| l.level == level && l.amount > 0. && !l.offsets.is_empty())
        {
            for (&i, &d) in layer.offsets.iter() {
                if cage.index.get(i) != Some(&i) {
                    return Err("sculpt point identity changed".into());
                }
                shift[i] += cage.basis[i] * d * layer.amount;
            }
        }
        for (i, p) in m.positions.iter_mut().enumerate() {
            let d = shift[cage.index[i]];
            if d == Vec3::ZERO {
                *p = pre_pos[i];
                continue;
            }
            let next = Vec3::from(pre_pos[i]) + d;
            if !valid(next) {
                return Err("sculpt leaves coordinate range".into());
            }
            *p = next.into();
        }
        m.normals.copy_from_slice(pre_nrm);
        check_positions_change(&m.indices, pre_pos, &m.positions)?;
        adjust_normals(m, pre_pos, pre_nrm)
    }
    // through=Some(level) evaluates that exact lattice for painting. With
    // no active strokes the displayed surface is the original bit-for-bit.
    fn evaluate(&self, through: Option<usize>) -> Res<Evaluation> {
        let max = through.unwrap_or_else(|| self.active_max_level());
        let mut m = (*self.base).clone();
        let mut w = self.weights.as_ref().map(|v| v.to_vec());
        let mut masks = self.masks.as_deref().map(<[u32]>::to_vec);
        let mut frame = None;
        let mut pre_level = None;
        for level in 0..=max {
            if level > 0 {
                refine::split(&mut m, &mut w, &mut masks, None, &mut Default::default())?;
            }
            let has_active = self
                .layers
                .iter()
                .any(|l| l.level == level && l.amount > 0. && !l.offsets.is_empty());
            if !has_active {
                if through == Some(level) {
                    pre_level = Some(PreLevel {
                        positions: m.positions.clone(),
                        normals: m.normals.clone(),
                    });
                    frame = Some(Cage::new(&m)?);
                }
                continue;
            }
            let cage = Cage::new(&m)?;
            let pre_pos = m.positions.clone();
            let pre_nrm = m.normals.clone();
            self.apply_level(level, &mut m, &cage, &pre_pos, &pre_nrm)?;
            if through == Some(level) {
                frame = Some(cage);
                pre_level = Some(PreLevel {
                    positions: pre_pos,
                    normals: pre_nrm,
                });
            }
        }
        Ok(Evaluation {
            mesh: m,
            weights: w,
            masks,
            frame,
            pre_level,
        })
    }
    /// Reuse the pre-level mesh and `Cage` computed during `stroke` so painting
    /// does not repeat subdivisions or `Cage::new` for `0..=level`.
    fn commit_from_stroke(
        &mut self,
        s: &mut Scene,
        name: &str,
        level: usize,
        mut eval: Evaluation,
    ) -> Res<()> {
        let cage = eval.frame.take().unwrap();
        let pre = eval.pre_level.take().unwrap();
        self.apply_level(level, &mut eval.mesh, &cage, &pre.positions, &pre.normals)?;
        let max = self.active_max_level();
        for next in (level + 1)..=max {
            refine::split(
                &mut eval.mesh,
                &mut eval.weights,
                &mut eval.masks,
                None,
                &mut Default::default(),
            )?;
            let has_active = self
                .layers
                .iter()
                .any(|l| l.level == next && l.amount > 0. && !l.offsets.is_empty());
            if !has_active {
                continue;
            }
            let next_cage = Cage::new(&eval.mesh)?;
            let next_pos = eval.mesh.positions.clone();
            let next_nrm = eval.mesh.normals.clone();
            self.apply_level(next, &mut eval.mesh, &next_cage, &next_pos, &next_nrm)?;
        }
        self.publish_evaluated(s, name, eval, None)
    }
}

impl Stack {
    /// Leave the coarse shape and move everything finer into its maps.
    fn bake(&self, s: &mut Scene, name: &str, size: u32, shade: f32) -> Res<()> {
        let high = self.evaluate(None)?.mesh;
        let low = self.evaluate(Some(0))?;
        let fine = high.indices.len() / 3;
        let coarse = low.mesh.indices.len() / 3;
        if fine == coarse {
            return Err(
                "nothing finer than the base to bake. Sculpt on a layer with level=1..3".into(),
            );
        }
        publish(s, name, low.mesh, low.weights, None, low.masks.as_deref())?;
        let mut canvas = coat::canvas::Canvas::open(s, name, Some(size as usize))?;
        let high = Draw {
            mesh: Arc::new(high),
            ..canvas.items[0].1.clone()
        };
        let high = std::slice::from_ref(&high);
        let tree = crate::rays::Tree::new(high)?;
        let (lo, hi) = canvas.bounds();
        let reach = 0.25 * (hi - lo).max_element();
        let near = |p: Vec3, n: Vec3| {
            // The closest of the two ways, a fold must not catch the far side.
            let out = tree.cast(high, p, n, reach);
            let inward = tree.cast(high, p, -n, reach);
            match (out, inward) {
                (Some(a), Some(b)) if a.distance < b.distance => Some((a.distance, a.normal)),
                (_, Some(b)) => Some((-b.distance, b.normal)),
                (Some(a), None) => Some((a.distance, a.normal)),
                _ => None,
            }
        };
        let most = canvas
            .spots
            .par_iter()
            .step_by(16)
            .filter_map(|t| near(t.p, t.n))
            .map(|h| h.0.abs())
            .reduce(|| 1e-9, f32::max);
        canvas.paint(|_, t| {
            let Some((h, n)) = near(t.p, t.n) else { return };
            let n = if n.dot(t.n) < 0. { -n } else { n };
            t.bump = (n + t.bump - t.n).normalize_or(t.n);
            let tone = (h / most).clamp(-1., 1.);
            t.color *= 1. + shade * tone * if tone < 0. { 0.8 } else { 0.3 };
        })?;
        let told = canvas.store(s, "sculpt")?;
        say(format!(
            "sculptbake {name}: {fine} triangles now {coarse}, {told}"
        ));
        Ok(())
    }
}

enum Transforms {
    Uniform { mat: Mat4, inv: Mat4, inv_t: Mat4 },
    PerVertex(Vec<(Mat4, Mat4, Mat4)>),
}
impl Transforms {
    #[inline]
    fn get(&self, i: usize) -> (Mat4, Mat4, Mat4) {
        match self {
            Self::Uniform { mat, inv, inv_t } => (*mat, *inv, *inv_t),
            Self::PerVertex(v) => v[i],
        }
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
) -> Res<Transforms> {
    let mut d = s.get(host)?.draw(s);
    let Some(pose) = pose else {
        let inv = d.matrix.inverse();
        if !d.matrix.is_finite() || !inv.is_finite() {
            return Err("invalid surface transform".into());
        }
        return Ok(Transforms::Uniform {
            mat: d.matrix,
            inv,
            inv_t: inv.transpose(),
        });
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
    let raw = rig.surface_matrices(host, &d, clip, t)?;
    let mut cached = Vec::with_capacity(raw.len());
    for mat in raw {
        let inv = mat.inverse();
        if !mat.is_finite() || !inv.is_finite() {
            return Err("singular posed sculpt frame".into());
        }
        cached.push((mat, inv, inv.transpose()));
    }
    Ok(Transforms::PerVertex(cached))
}

/// Where a brush meets a vertex: the closest place of the stroke.
#[derive(Clone, Copy)]
struct Touch {
    at: Vec3,
    normal: Vec3,
    radius: f32,
}
/// A round curve through the points of a stroke.
fn curve(path: &[Vec3]) -> Vec<Vec3> {
    let last = path.len() - 1;
    let mut out = vec![];
    for i in 0..last {
        let p = |k: isize| path[(i as isize + k).clamp(0, last as isize) as usize];
        let (a, b, c, d) = (p(-1), p(0), p(1), p(2));
        for k in 0..8 {
            let t = k as f32 / 8.;
            let e = (2. * a - 5. * b + 4. * c - d) * t * t;
            let f = (3. * b - a - 3. * c + d) * t * t * t;
            out.push(0.5 * (2. * b + (c - a) * t + e + f));
        }
    }
    out.push(path[last]);
    out
}
struct Track(Vec<(Touch, f32)>);
impl Track {
    fn new(out: Vec<(Vec3, Vec3)>, radius: f32, taper: f32) -> Self {
        let mut run = 0.;
        let far: Vec<f32> = (0..out.len())
            .map(|i| {
                run += if i > 0 {
                    out[i].0.distance(out[i - 1].0)
                } else {
                    0.
                };
                run
            })
            .collect();
        let thin = |x: f32| {
            let e = (2. * x / run.max(1e-9) - 1.).abs();
            radius * (1. - taper * 0.85 * e * e)
        };
        let one = out.len() == 1;
        let touch = |((at, normal), x): ((Vec3, Vec3), f32)| {
            let radius = if one { radius } else { thin(x) };
            (Touch { at, normal, radius }, x)
        };
        Self(out.into_iter().zip(far).map(touch).collect())
    }
    fn touch(&self, p: Vec3) -> Touch {
        let mut best = (f32::INFINITY, self.0[0].0);
        for w in self.0.windows(2) {
            let (a, b) = (w[0].0, w[1].0);
            let e = b.at - a.at;
            let t = ((p - a.at).dot(e) / e.length_squared().max(1e-20)).clamp(0., 1.);
            let at = a.at + e * t;
            let d = at.distance_squared(p);
            if d < best.0 {
                let normal = a.normal.lerp(b.normal, t).normalize_or(a.normal);
                let radius = a.radius + (b.radius - a.radius) * t;
                best = (d, Touch { at, normal, radius });
            }
        }
        best.1
    }
}

fn stroke(
    s: &Scene,
    st: &State,
    host: &str,
    layer: &Layer,
    args: &[&str],
) -> Res<(Vec<(usize, Vec3)>, Evaluation)> {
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
    let path = center.split('/').map(xyz).collect::<Res<Vec<_>>>()?;
    if path.len() > 64 {
        return Err("a stroke follows 1..64 points x,y,z/x,y,z/..".into());
    }
    let radius = length(radius)?;
    let strength = range(strength, -1., 1.)?;
    if *kind == "smooth" && strength < 0. {
        return Err("smooth strength must be non-negative".into());
    }
    let opts = Options::new(rest, &["dir", "mask", "mirror", "pose", "taper"])?;
    let axis = opts.axis("mirror")?;
    let direction = opts.get("dir").map(xyz).transpose()?;
    let taper = opts.get("taper").map_or(Ok(0.), |t| range(t, 0., 1.))?;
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
    let eval = st.sculpts[host].evaluate(Some(layer.level))?;
    let frame = eval.frame.as_ref().unwrap();
    let transforms = pose_transforms(
        s,
        host,
        opts.get("pose"),
        eval.weights.as_deref(),
        eval.masks.as_deref(),
        &eval.mesh,
    )?;
    let mut display = eval.mesh.clone();
    for (i, p) in display.positions.iter_mut().enumerate() {
        let (mat, _, inv_t) = transforms.get(i);
        *p = mat.transform_point3((*p).into()).into();
        let n = Vec3::from(display.normals[i]);
        display.normals[i] = unit(inv_t.transform_vector3(n), "posed normal")?.into();
    }
    check_positions(&display)?;
    let masks = st.zones(&opts.list("mask")?, host, &display)?;
    let path_start = path[0];
    let path = curve(&path);
    let single = path.len() == 1;
    let follows = matches!(*kind, "grab" | "inflate" | "smooth");
    let side = direction.map(|d| unit(d, "brush direction")).transpose()?;
    // A path lies on the surface even when its points are a little off.
    let path = path
        .par_iter()
        .map(|&p| {
            let normal = if follows { Some(Vec3::Z) } else { side };
            if let (true, Some(n)) = (single, normal) {
                return Ok((p, n));
            }
            let hit = project::nearest_linear(&display, p)?;
            let n = normal.map_or_else(|| hit.anchor.normal(&display), Ok)?;
            Ok((if single { p } else { hit.point }, n))
        })
        .collect::<Res<Vec<_>>>()?;
    let track = Track::new(path, radius, taper);
    let display_normals = if matches!(*kind, "inflate" | "crease") {
        let mut sums = vec![Vec3::ZERO; display.positions.len()];
        for &t in display.indices.as_chunks::<3>().0 {
            let p3 = points(&display, t);
            let fnrm = unit(area(p3), "brush triangle")?;
            for k in 0..3 {
                sums[frame.index[t[k] as usize]] += corner_angle_normal(p3, k, fnrm);
            }
        }
        Some(sums)
    } else {
        None
    };
    let host_mat = s.get(host)?.draw(s).matrix;
    let mirror_plane = axis
        .map(|k| -> Res<(Vec3, Vec3)> {
            let origin = host_mat.transform_point3(Vec3::ZERO);
            let n = unit(host_mat.transform_vector3(Vec3::AXES[k]), "mirror axis")?;
            Ok((origin, n))
        })
        .transpose()?;
    let reflect_point = |p: Vec3, plane: Option<(Vec3, Vec3)>| match plane {
        Some((o, n)) => p - n * (2. * (p - o).dot(n)),
        None => p,
    };
    let reflect_vec = |v: Vec3, plane: Option<(Vec3, Vec3)>| match plane {
        Some((_, n)) => v - n * (2. * v.dot(n)),
        None => v,
    };
    let mirrored_dir = direction.map(|d| reflect_vec(d, mirror_plane));
    let eval_stamp = |p: Vec3, touch: Touch, dir: Option<Vec3>, n: Vec3, i: usize| {
        let (plane, radius) = (touch.normal, touch.radius);
        let delta = p - touch.at;
        let r = delta.length() / radius;
        if r >= 1. {
            return None;
        }
        let w = falloff(r);
        let h = delta.dot(plane);
        let inward = plane * h - delta;
        let movement = match *kind {
            "grab" => dir.unwrap(),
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
        Some((w, movement))
    };
    let mut changes = Vec::new();
    for i in 0..display.positions.len() {
        if frame.index[i] != i {
            continue;
        }
        let p = Vec3::from(display.positions[i]);
        let near = |t: &Touch| p.distance_squared(t.at) < t.radius * t.radius;
        let touch = track.touch(p);
        let other = mirror_plane.map(|_| {
            let t = track.touch(reflect_point(p, mirror_plane));
            Touch {
                at: reflect_point(t.at, mirror_plane),
                normal: reflect_vec(t.normal, mirror_plane),
                ..t
            }
        });
        let touch = Some(touch).filter(near);
        let other = other.filter(near);
        if touch.is_none() && other.is_none() {
            continue;
        }
        let influence = mask_attenuation(&masks, p);
        if influence <= 0. {
            continue;
        }
        let n = if let Some(sums) = &display_normals {
            unit(sums[i], "brush normal")?
        } else {
            Vec3::Z
        };
        let s1 = touch.and_then(|t| eval_stamp(p, t, direction, n, i));
        let s2 = other.and_then(|t| eval_stamp(p, t, mirrored_dir, n, i));
        let combined = match (s1, s2) {
            (Some((w1, m1)), Some((w2, m2))) => {
                let sum_w = w1 + w2;
                if sum_w <= 0. {
                    continue;
                }
                let w_comb = 1. - (1. - w1) * (1. - w2);
                ((m1 * w1 + m2 * w2) / sum_w) * w_comb
            }
            (Some((w1, m1)), None) => m1 * w1,
            (None, Some((w2, m2))) => m2 * w2,
            (None, None) => continue,
        };
        let mut shift = combined * (strength * influence);
        if let Some((o, axis_n)) = mirror_plane
            && (p - o).dot(axis_n).abs() < 1e-6 * radius
        {
            shift -= axis_n * shift.dot(axis_n);
        }
        if p + shift == p {
            continue;
        }
        let (_, inv, _) = transforms.get(i);
        let rest = inv.transform_vector3(shift) / layer.amount;
        if !valid(rest) {
            return Err("invalid projected brush displacement".into());
        }
        changes.push((i, frame.basis[i].transpose() * rest));
    }
    if changes.is_empty() {
        let away = project::nearest_linear(&display, path_start)?;
        return Err(if away.distance > radius {
            let p = away.point;
            format!(
                "brush missed, the surface is {:.3} m away at {:.3},{:.3},{:.3}",
                away.distance, p.x, p.y, p.z
            )
        } else {
            "brush missed all unmasked vertices or produced no displacement. Use a larger radius or a finer layer level".into()
        });
    }
    Ok((changes, eval))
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
    fn restart(&mut self, s: &Scene, host: &str, layer: &str) -> Res<()> {
        let Some(old) = self.sculpts.get(host) else {
            return Ok(());
        };
        let now = Arc::downgrade(&source(s, host)?.mesh);
        if old.last.ptr_eq(&now) || self.nodes.contains_key(host) {
            return Ok(());
        }
        let mut stack = Stack::new(s, host)?;
        stack.layers = (old.layers.iter())
            .filter(|l| l.name != layer)
            .map(|l| Layer {
                name: l.name.clone(),
                level: l.level,
                amount: 1.,
                strokes: 0,
                offsets: Arc::default(),
            })
            .collect();
        self.sculpts.insert(host.to_owned(), stack);
        say(format!(
            "{host} changed since it was sculpted, its layers start over on the new shape"
        ));
        Ok(())
    }
    pub(super) fn sculpt_edit(
        &mut self,
        s: &mut Scene,
        name: &str,
        args: &[&str],
        op: &str,
    ) -> Res<()> {
        let mut stroke_eval: Option<(usize, Evaluation)> = None;
        // A part cut or remade since keeps its shape. Its layers start over.
        match (op, args) {
            ("sculptlayer", [host, ..]) => self.restart(s, host, name)?,
            ("sculptstroke", _) => {
                if let Some(host) = self.layer(name).ok().map(|l| l.0.to_owned()) {
                    self.restart(s, &host, "")?;
                }
            }
            _ => {}
        }
        let host = match (op, args) {
            ("sculptlayer", [host, opts @ ..]) if opts.len() <= 1 => {
                // Layers of a part that was deleted or replaced make room.
                if let Ok((old, _)) = self.layer(name) {
                    let old = old.to_string();
                    if self.sculpts[&old].check(s, &old).is_err() {
                        self.sculpts.remove(&old);
                    }
                }
                if self.layer(name).is_ok() {
                    return Err("sculpt layer already exists".into());
                }
                let level = opts.first().map_or(Ok(0), |x| {
                    count(x.strip_prefix("level=").unwrap_or(x), 0, 3)
                })?;
                s.independent(host)?;
                if !self.sculpts.contains_key(*host) {
                    let stack = Stack::new(s, host)?;
                    self.sculpts.insert(host.to_string(), stack);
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
            ("sculptbake", opts) => {
                let o = Options::new(opts, &["size", "shade"])?;
                let size = o.get("size").map_or(Ok(1024), |x| count(x, 64, 4096))? as u32;
                let shade = o.get("shade").map_or(Ok(0.3), |x| range(x, 0., 1.))?;
                let stack = self
                    .sculpts
                    .remove(name)
                    .ok_or("object has no sculpt layers")?;
                stack.check(s, name)?;
                self.nodes.remove(name);
                return stack.bake(s, name, size, shade);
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
                    let (changes, eval) =
                        stroke(s, self, &host, &self.sculpts[&host].layers[i], args)?;
                    let layer = &mut self.sculpts.get_mut(&host).unwrap().layers[i];
                    let level = layer.level;
                    let offsets = Arc::make_mut(&mut layer.offsets);
                    for (k, d) in changes {
                        *offsets.entry(k).or_default() += d;
                    }
                    layer.strokes += 1;
                    stroke_eval = Some((level, eval));
                }
                host
            }
            _ => return Err(format!("invalid arguments, use help {op}")),
        };
        self.check_limits()?;
        let stack = self.sculpts.get_mut(&host).unwrap();
        if let Some((level, eval)) = stroke_eval {
            stack.commit_from_stroke(s, &host, level, eval)?;
        } else {
            stack.commit(s, &host, None)?;
        }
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
    pub(super) fn history_cost(&self, new: Option<&Self>) -> usize {
        let mut cost = 0;
        if !new.is_some_and(|n| Arc::ptr_eq(&self.base, &n.base)) {
            cost += self.base.storage();
        }
        if let Some(v) = &self.weights
            && !new
                .and_then(|n| n.weights.as_ref())
                .is_some_and(|n| Arc::ptr_eq(v, n))
        {
            cost += std::mem::size_of_val(&**v);
        }
        if let Some(v) = &self.masks
            && !new
                .and_then(|n| n.masks.as_ref())
                .is_some_and(|n| Arc::ptr_eq(v, n))
        {
            cost += v.len() * 4;
        }
        for layer in &self.layers {
            cost += 192;
            if !new.is_some_and(|n| {
                n.layers
                    .iter()
                    .any(|other| Arc::ptr_eq(&layer.offsets, &other.offsets))
            }) {
                cost += layer.offsets.len() * 48;
            }
        }
        cost
    }
}

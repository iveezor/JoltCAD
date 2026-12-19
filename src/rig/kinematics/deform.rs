//! Weighted dual quaternions and driver-space shape corrections are authoring
//! features. The explicit portable bake emits rigid auxiliary transforms and
//! ordinary four-weight LBS in a temporary export skeleton.
use super::*;
use super::{motion::rotation_vector, solve::twist};
use crate::{region::Region, surface::key};

#[derive(Debug, Clone)]
struct Corrective {
    driver: usize,
    axis: DVec3,
    start: f64,
    end: f64,
    delta: Vec3,
}
#[derive(Debug, Clone)]
struct Recipe {
    prefix: String,
    fps: usize,
    limit_mm: f64,
    quant: usize,
}
#[derive(Debug, Default, Clone)]
pub(super) struct Deform {
    dual: bool,
    masks: BTreeMap<[u32; 3], u32>,
    correctives: Vec<Corrective>,
    recipe: Option<Recipe>,
}
#[derive(Clone, Copy)]
struct Pair {
    real: DQuat,
    dual: DQuat,
}
fn dual_quat(m: Mat4) -> Pair {
    let real = Quat::from_mat4(&m).as_dquat().normalize();
    let v = m.w_axis.truncate().as_dvec3();
    let dual = (DQuat::from_xyzw(v.x, v.y, v.z, 0.) * real) * 0.5;
    Pair { real, dual }
}
fn blend_dq(w: &Weights, pairs: &[Pair]) -> Mat4 {
    let hemisphere = pairs[w.ids[0] as usize].real;
    let mut real = DQuat::from_xyzw(0., 0., 0., 0.);
    let mut dual = real;
    for (&j, &weight) in w.ids.iter().zip(&w.values) {
        if weight == 0. {
            break;
        }
        let pair = pairs[j as usize];
        let factor = if pair.real.dot(hemisphere) < 0. {
            -(weight as f64)
        } else {
            weight as f64
        };
        real += pair.real * factor;
        dual += pair.dual * factor;
    }
    // The real-part normalization is also applied to the dual part. Its
    // component parallel to real contributes only a scalar, discarded below.
    let offset = (dual * real.conjugate()).xyz() * (2. / real.length_squared());
    Mat4::from_rotation_translation(real.normalize().as_quat(), offset.as_vec3())
}

pub(in crate::rig) struct Eval<'a> {
    spec: &'a Deform,
    pairs: Vec<Pair>,
    shape: Vec<Vec3>,
}
impl<'a> Eval<'a> {
    fn new(spec: &'a Deform, pose: &[Mat4], c: &Clip, t: f32) -> Self {
        let pairs = if spec.dual {
            pose.iter().copied().map(dual_quat).collect()
        } else {
            vec![]
        };
        let shape = spec
            .correctives
            .iter()
            .map(|s| {
                let q = c.sample(s.driver, t).0.as_dquat();
                let mut theta = rotation_vector(twist(q, s.axis)).dot(s.axis).to_degrees();
                // Avoid ±180° double-cover sign flip snapping an active corrective to 0.
                if theta.abs() >= 179.9 && theta * s.end < 0. {
                    theta = -theta;
                }
                let u = ((theta - s.start) / (s.end - s.start)).clamp(0., 1.);
                pose[s.driver].transform_vector3(s.delta) * smoothstep(u) as f32
            })
            .collect();
        Self { spec, pairs, shape }
    }
    pub(in crate::rig) fn layer(&self, pose: &[Mat4], weights: &Weights, mut mask: u32) -> Mat4 {
        let mut m = if self.spec.dual {
            blend_dq(weights, &self.pairs)
        } else {
            weights.blend(pose)
        };
        while mask != 0 {
            let i = mask.trailing_zeros() as usize;
            m.w_axis += self.shape[i].extend(0.);
            mask &= mask - 1;
        }
        m
    }
}
impl Deform {
    fn mask(&self, p: [f32; 3]) -> u32 {
        self.masks.get(&key(p)).copied().unwrap_or_default()
    }
}

impl Rig {
    pub(in crate::rig) fn discard_deform(&mut self, id: &str) {
        if self.kin.deforms.contains_key(id) {
            Arc::make_mut(&mut self.kin).deforms.remove(id);
        }
    }
    fn deformation(&mut self, id: &str) -> Res<&mut Deform> {
        if !matches!(self.bindings.get(id), Some(Binding::Smooth { .. })) {
            return Err("skin object before adding deformation".into());
        }
        Ok(Arc::make_mut(
            Arc::make_mut(&mut self.kin)
                .deforms
                .entry(id.to_owned())
                .or_default(),
        ))
    }
    pub(super) fn skin_mode(&mut self, id: &str, mode: &str) -> Res<()> {
        let spec = self.deformation(id)?;
        match mode {
            "dual" => spec.dual = true,
            "linear" => spec.dual = false,
            "clear" => *spec = Deform::default(),
            _ => return Err("expected linear, dual, or clear".into()),
        }
        spec.recipe = None;
        if !spec.dual && spec.correctives.is_empty() {
            self.discard_deform(id)
        }
        Ok(())
    }
    pub(crate) fn corrective(&mut self, r: &Region, d: &Draw, args: &[&str]) -> Res<()> {
        let [driver, a, start, end, delta] = args else {
            return Err("corrective region joint axis start end dx,dy,dz".into());
        };
        let driver = self.joint(driver)?;
        let axis = axis(a)?.as_dvec3().normalize();
        let (start, end) = (real(start)?, real(end)?);
        if start.abs() > 180.
            || end.abs() > 180.
            || (start - end).abs() < 1e-6
            || start * end < 0.
            || end.abs() <= start.abs()
        {
            return Err(
                "corrective must ramp from rest toward a signed limit within ±180 degrees".into(),
            );
        }
        let delta = vec(delta)?;
        let spec = self.deformation(&r.object)?;
        if spec.correctives.len() >= 32 {
            return Err("maximum 32 corrective regions on a skin".into());
        }
        let mask = 1u32 << spec.correctives.len();
        for &i in r.corners.iter() {
            *spec.masks.entry(key(d.mesh.positions[i])).or_default() |= mask;
        }
        spec.correctives.push(Corrective {
            driver,
            axis,
            start,
            end,
            delta,
        });
        spec.recipe = None;
        Ok(())
    }
    pub(in crate::rig) fn deformation_eval<'a>(
        &'a self,
        id: &str,
        pose: &[Mat4],
        c: &Clip,
        t: f32,
    ) -> Option<Eval<'a>> {
        self.kin
            .deforms
            .get(id)
            .map(|spec| Eval::new(spec, pose, c, t))
    }
    pub(crate) fn baked_deform_ids(&self) -> Vec<String> {
        self.kin
            .deforms
            .iter()
            .filter(|(_, s)| s.recipe.is_some())
            .map(|(k, _)| k.clone())
            .collect()
    }
    pub(crate) fn skin_bake(
        &mut self,
        id: &str,
        items: &[(String, Draw)],
        prefix: &str,
        args: &[&str],
    ) -> Res<()> {
        identifier(prefix)?;
        let mut seen = BTreeSet::new();
        let mut recipe = Recipe {
            prefix: prefix.to_string(),
            fps: 60,
            limit_mm: 0.1,
            quant: 0,
        };
        for arg in args {
            match option(arg, &mut seen, &[])? {
                ("fps", v) => recipe.fps = count(v, 1, 240)?,
                ("error", v) => recipe.limit_mm = positive(v)?,
                ("quant", v) => recipe.quant = count(v, 1, 65535)?,
                _ => return Err("unknown skinbake option".into()),
            }
        }
        if self.clips.is_empty() || !self.kin.deforms.contains_key(id) {
            return Err("skinbake needs authored clips and dual skin or a corrective".into());
        }
        if self
            .kin
            .deforms
            .iter()
            .any(|(key, s)| key != id && s.recipe.as_ref().is_some_and(|r| r.prefix == prefix))
        {
            return Err("use a distinct helper bone prefix per bake".into());
        }
        let mut trial = self.clone();
        trial.deformation(id)?.recipe = Some(recipe);
        let selected = trial.selection(None)?;
        let sources: Vec<String> = items.iter().map(|(k, _)| k.clone()).collect();
        trial.portable_rig(items, &sources, &selected)?;
        *self = trial;
        Ok(())
    }
    pub(in crate::rig) fn portable_rig(
        &self,
        items: &Items,
        sources: &[String],
        names: &[String],
    ) -> Res<Option<Rig>> {
        if self.kin.deforms.is_empty() {
            return Ok(None);
        }
        let mut target = self.clone();
        let mut budget = 64_000_000;
        let mut draws = BTreeMap::<&str, Vec<&Draw>>::new();
        for (source, (_, d)) in sources.iter().zip(items) {
            if self.kin.deforms.contains_key(source) {
                draws.entry(source).or_default().push(d)
            }
        }
        for (id, parts) in draws {
            let spec = &self.kin.deforms[id];
            let recipe = spec.recipe.as_ref().ok_or_else(|| {
                format!(
                    "skinbake {id} with an error bound before GLB export, or skinmode {id} clear"
                )
            })?;
            self.bake_deform(&mut target, id, &parts, names, recipe)?;
            target.discard_deform(id);
            for name in names {
                let c = self.clip(name)?;
                let double = recipe.fps * 2;
                let verify_fps =
                    if (c.seconds as f64 * double as f64).ceil() as usize + c.count() < MAX_KEYS {
                        double
                    } else {
                        recipe.fps
                    };
                for d in &parts {
                    let error = self.measure_skin(&target, id, d, name, verify_fps, &mut budget)?;
                    if error.max > recipe.limit_mm {
                        return Err(format!(
                            "skinbake {id} {name} {:.6}mm exceeds {}mm at t={}, increase fps or precision",
                            error.max, recipe.limit_mm, error.t
                        ));
                    }
                }
            }
        }
        Ok(Some(target))
    }
    fn bake_deform(
        &self,
        target: &mut Rig,
        id: &str,
        draws: &[&Draw],
        names: &[String],
        recipe: &Recipe,
    ) -> Res<()> {
        let spec = &self.kin.deforms[id];
        let Some(binding @ Binding::Smooth { .. }) = self.bindings.get(id) else {
            return Err("deformation no longer has a smooth binding".into());
        };
        let mut groups = BTreeMap::new();
        let mut drivers = vec![];
        let mut pins = BTreeMap::new();
        let start = target.joints.len();
        let mut helper = |w: Weights, mask: u32| -> Res<u8> {
            let index = drivers.len();
            let quantize = |x: f32| {
                if recipe.quant == 0 {
                    x.to_bits()
                } else {
                    (x * recipe.quant as f32).round() as u32
                }
            };
            let group = (w.ids, w.values.map(quantize), mask);
            if let Some(&i) = groups.get(&group) {
                return Ok(i);
            }
            if start + index >= 256 {
                return Err(format!(
                    "skinbake {id} exceeds 256 joints, prune weights or try quant=16"
                ));
            }
            let name = format!("{}.{index}", recipe.prefix);
            identifier(&name)?;
            if target.joint(&name).is_ok() {
                return Err(format!("bake helper joint {name} exists"));
            }
            // Anchor the helper near the source pivots. A world-origin
            // helper would interpolate large orbital translations linearly,
            // causing avoidable errors far from the model origin.
            let origin = w.ids.iter().zip(w.values).fold(Vec3::ZERO, |p, (&j, v)| {
                p + self.joints[j as usize].origin * v
            });
            target.joints.push(Joint {
                name,
                parent: Some(0),
                origin,
                frame: Quat::IDENTITY,
                control: false,
                limits: None,
            });
            let i = (start + index) as u8;
            groups.insert(group, i);
            drivers.push((w, mask));
            Ok(i)
        };
        for d in draws {
            let ws = self.paint(d, binding);
            for (&p, &w) in d.mesh.positions.iter().zip(ws.iter()) {
                let mask = spec.mask(p);
                let mut baked = w;
                if spec.dual {
                    baked = Weights {
                        ids: [helper(w, mask)?, 0, 0, 0],
                        values: [1., 0., 0., 0.],
                    };
                } else if mask != 0 {
                    for j in 0..4 {
                        if w.values[j] > 0. {
                            let single = Weights {
                                ids: [w.ids[j], 0, 0, 0],
                                values: [1., 0., 0., 0.],
                            };
                            baked.ids[j] = helper(single, mask)?;
                        }
                    }
                }
                pins.insert(key(p), baked);
            }
        }
        if spec.masks.keys().any(|p| !pins.contains_key(p)) {
            return Err(format!(
                "corrective region on {id} is stale or split incompletely"
            ));
        }
        let joints = pins
            .values()
            .flat_map(|w| w.ids)
            .filter(|&j| j > 0)
            .map(|j| j as usize)
            .collect::<BTreeSet<_>>();
        target.bindings.insert(
            id.to_owned(),
            Binding::Smooth {
                radius: 1.,
                joints: joints.into_iter().collect::<Vec<_>>().into(),
                pins: Arc::new(pins),
                cache: Arc::default(),
            },
        );
        for name in names {
            let clip = self.clip(name)?;
            let times = sample_times(clip, recipe.fps, true)?;
            if times.len().saturating_mul(drivers.len()) + target.clip(name)?.count() > MAX_KEYS {
                return Err("portable skin exceeds clip key budget".into());
            }
            let mut tracks = vec![vec![]; drivers.len()];
            for t in times {
                crate::operation::checkpoint()?;
                let pose = self.transforms_at(clip, t);
                let eval = Eval::new(spec, &pose, clip, t);
                let inv_root = pose[0].inverse();
                for (i, (track, (w, mask))) in tracks.iter_mut().zip(&drivers).enumerate() {
                    let m = inv_root * eval.layer(&pose, w, *mask);
                    let rot = Quat::from_mat4(&m).normalize();
                    let p = target.joints[start + i].origin;
                    track.push(Key {
                        t,
                        rot,
                        offset: self.joints[0].frame.conjugate() * (m.transform_point3(p) - p),
                    });
                }
            }
            for (i, track) in tracks.into_iter().enumerate() {
                target.write_track(name, start + i, track)?;
            }
        }
        Ok(())
    }
    pub(crate) fn deform_check(
        &self,
        id: &str,
        d: &Draw,
        name: &str,
        opts: &[&str],
    ) -> Res<String> {
        let mut seen = BTreeSet::new();
        let mut rate = 120;
        let mut limit = f64::INFINITY;
        for arg in opts {
            match option(arg, &mut seen, &[])? {
                ("fps", v) => rate = count(v, 1, 480)?,
                ("error", v) => limit = positive(v)?,
                _ => return Err("unknown deformcheck option".into()),
            }
        }
        let spec = self
            .kin
            .deforms
            .get(id)
            .ok_or("enable dual skin or a corrective before comparing")?;
        let mut target = self.clone();
        if let Some(recipe) = &spec.recipe {
            self.bake_deform(&mut target, id, &[d], &[name.to_owned()], recipe)?;
        }
        let e = self.measure_skin(&target, id, d, name, rate, &mut 64_000_000)?;
        let note = format!(
            "deform={id} target={} helpers={} samples={} peak_mm={:.6} vertex={} t={} rms_mm={:.6} volume_error_pct={:.6}",
            if spec.recipe.is_some() {
                "baked"
            } else {
                "linear"
            },
            target.joints.len() - self.joints.len(),
            e.samples,
            e.max,
            e.vertex,
            e.t,
            (e.sum / e.samples as f64).sqrt(),
            e.volume
        );
        if e.max > limit { Err(note) } else { Ok(note) }
    }
    fn measure_skin(
        &self,
        target: &Rig,
        id: &str,
        d: &Draw,
        name: &str,
        fps: usize,
        budget: &mut usize,
    ) -> Res<Error> {
        if d.mesh.positions.is_empty() {
            return Err(format!("empty mesh {id}"));
        }
        let c = self.clip(name)?;
        let other = target.clip(name)?;
        let times = sample_times(other, fps, true)?;
        spend(
            budget,
            times
                .len()
                .saturating_mul(d.mesh.positions.len() + self.joints.len() + target.joints.len()),
        )?;
        let mut out = Error::default();
        let src = self.paint(d, &self.bindings[id]);
        let dst = target.paint(d, &target.bindings[id]);
        let masks = self.corrective_masks(id, d);
        let rest = world_points(d);
        let faces = d.mesh.indices.as_chunks::<3>().0;
        let volume = super::sweep::volume(&rest, faces).abs();
        let mut a = rest.clone();
        let mut b = a.clone();
        for t in times {
            crate::operation::checkpoint()?;
            let pose = self.transforms_at(c, t);
            let baked = target.transforms_at(other, t);
            let eval = Eval::new(&self.kin.deforms[id], &pose, c, t);
            for (i, &p) in rest.iter().enumerate() {
                let mask = masks.as_ref().map_or(0, |m| m[i]);
                a[i] = eval.layer(&pose, &src[i], mask).transform_point3(p);
                b[i] = dst[i].blend(&baked).transform_point3(p);
                let error = a[i].as_dvec3().distance(b[i].as_dvec3()) * 1000.;
                if !error.is_finite() {
                    return Err("nonfinite deformation".into());
                }
                if error > out.max {
                    out.max = error;
                    out.t = t;
                    out.vertex = i;
                }
                out.sum += error * error;
                out.samples += 1;
            }
            if volume > 1e-15 {
                let delta =
                    (super::sweep::volume(&a, faces) - super::sweep::volume(&b, faces)).abs();
                out.volume = out.volume.max(delta / volume * 100.);
            }
        }
        Ok(out)
    }
}

#[derive(Default)]
struct Error {
    max: f64,
    t: f32,
    vertex: usize,
    sum: f64,
    samples: usize,
    volume: f64,
}

impl Rig {
    pub(in crate::rig) fn offset_masks(
        &mut self,
        id: &str,
        draw: &Draw,
        new: &Mesh,
        indices: &[usize],
    ) {
        let Some(spec) = self.kin.deforms.get(id) else {
            return;
        };
        if spec.masks.is_empty() {
            return;
        }
        // Snapshot before removal. A moved point can occupy another moved
        // point's old location, and every seam copy shares the same mask.
        let moved = indices
            .iter()
            .filter_map(|&i| {
                let p = draw.mesh.positions[i];
                let mask = spec.mask(p);
                (mask != 0).then_some((key(p), key(new.positions[i]), mask))
            })
            .collect::<Vec<_>>();
        if moved.is_empty() {
            return;
        }
        let spec = Arc::make_mut(Arc::make_mut(&mut self.kin).deforms.get_mut(id).unwrap());
        for (from, _, _) in &moved {
            spec.masks.remove(from);
        }
        for (_, to, mask) in moved {
            spec.masks.insert(to, mask);
        }
    }
    pub(crate) fn deformation_flags(&self, id: &str) -> (bool, bool, bool) {
        let spec = self.kin.deforms.get(id);
        (
            self.kin.oriented,
            spec.is_some_and(|x| x.dual),
            spec.is_some_and(|x| !x.correctives.is_empty()),
        )
    }
    pub(crate) fn corrective_masks(&self, id: &str, d: &Draw) -> Option<Vec<u32>> {
        let spec = self.kin.deforms.get(id)?;
        if spec.correctives.is_empty() {
            return None;
        }
        Some(d.mesh.positions.iter().map(|&p| spec.mask(p)).collect())
    }
    pub(crate) fn set_corrective_masks(&mut self, id: &str, d: &Draw, masks: &[u32]) -> Res<()> {
        let spec = self.kin.deforms.get(id).ok_or("no corrective regions")?;
        if masks.len() != d.mesh.positions.len() {
            return Err("expected a corrective mask on each render vertex".into());
        }
        let expected = ((1u64 << spec.correctives.len()) - 1) as u32;
        let mut covered = 0u32;
        let mut next = BTreeMap::new();
        for (&p, &mask) in d.mesh.positions.iter().zip(masks) {
            covered |= mask;
            if let Some(old) = next.insert(key(p), mask)
                && old != mask
            {
                return Err(format!("conflicting split corrective masks on {id}"));
            }
        }
        if covered != expected {
            return Err(format!("lost or invented corrective on {id}"));
        }
        next.retain(|_, mask| *mask != 0);
        self.deformation(id)?.masks = next;
        Ok(())
    }
}

impl Deform {
    pub(super) fn history_cost(&self) -> usize {
        self.masks.len() * 40 + self.correctives.capacity() * size_of::<Corrective>()
    }
}

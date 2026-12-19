use super::*;

#[derive(Clone, Debug)]
pub(super) struct Template(Vec<Joint>);
impl Template {
    pub(super) fn len(&self) -> usize {
        self.0.len()
    }
}

fn degrees(q: Quat) -> Vec3 {
    let (x, y, z) = q.to_euler(EulerRot::XYZEx);
    Vec3::new(x, y, z).map(f32::to_degrees)
}
pub(super) fn euler(x: Vec3) -> Quat {
    euler_xyz_deg(x).normalize()
}
fn wrap180(a: f32) -> f32 {
    let x = (a + 180.).rem_euclid(360.) - 180.;
    if x == -180. && a > 0. { 180. } else { x }
}
fn nearest_equiv(a: f32, lo: f32, hi: f32, shifts: &[f32]) -> f32 {
    let mut best = a;
    let mut best_err = (lo - a).max(a - hi).max(0.);
    for &shift in shifts {
        let cand = a + shift;
        let err = (lo - cand).max(cand - hi).max(0.);
        if err < best_err {
            best_err = err;
            best = cand;
        }
    }
    best
}
fn nearest_vec(d: Vec3, lo: Vec3, hi: Vec3) -> Vec3 {
    const SHIFTS: &[f32] = &[-360., 360.];
    Vec3::new(
        nearest_equiv(d.x, lo.x, hi.x, SHIFTS),
        nearest_equiv(d.y, lo.y, hi.y, SHIFTS),
        nearest_equiv(d.z, lo.z, hi.z, SHIFTS),
    )
}
fn box_err(d: Vec3, lo: Vec3, hi: Vec3) -> f32 {
    (lo - d).max(d - hi).max(Vec3::ZERO).max_element()
}
fn alt_branch(b1: Vec3) -> Vec3 {
    Vec3::new(
        wrap180(b1.x + 180.),
        wrap180(180. - b1.y),
        wrap180(b1.z + 180.),
    )
}
fn gimbal_candidate(b1: Vec3, lo: Vec3, hi: Vec3) -> (Vec3, f32, f32) {
    const SHIFTS: &[f32] = &[-720., -360., 360., 720.];
    let sign = b1.y.signum();
    let y_err = (lo.y - b1.y).max(b1.y - hi.y).max(0.);
    let y = b1.y.clamp(lo.y, hi.y);
    // For Rz(z)*Ry(±90°)*Rx(x), z - sign * x is invariant mod 360°.
    let (s, s_lo, s_hi) = if sign > 0. {
        (b1.z - b1.x, lo.z - hi.x, hi.z - lo.x)
    } else {
        (b1.z + b1.x, lo.z + lo.x, hi.z + hi.x)
    };
    let s_eq = nearest_equiv(s, s_lo, s_hi, SHIFTS);
    let s_err = (s_lo - s_eq).max(s_eq - s_hi).max(0.);
    let d = s_eq.clamp(s_lo, s_hi);
    let (x_lo, x_hi) = if sign > 0. {
        (lo.x.max(lo.z - d), hi.x.min(hi.z - d))
    } else {
        (lo.x.max(d - hi.z), hi.x.min(d - lo.z))
    };
    let x = b1.x.clamp(x_lo, x_hi.max(x_lo));
    let z = if sign > 0. {
        (x + d).clamp(lo.z, hi.z)
    } else {
        (d - x).clamp(lo.z, hi.z)
    };
    (Vec3::new(x, y, z), y_err, s_err)
}
fn quat_angle_deg(a: Quat, b: Quat) -> f64 {
    super::motion::rotation_vector(a.as_dquat().normalize() * b.as_dquat().normalize().conjugate())
        .length()
        .to_degrees()
}
fn in_limits(q: Quat, lo: Vec3, hi: Vec3, tol: f32) -> bool {
    let b1 = degrees(q);
    if box_err(nearest_vec(b1, lo, hi), lo, hi) <= tol {
        return true;
    }
    let b2 = alt_branch(b1);
    if box_err(nearest_vec(b2, lo, hi), lo, hi) <= tol {
        return true;
    }
    if b1.y.abs() >= 89.9 {
        let (cg, y_err, s_err) = gimbal_candidate(b1, lo, hi);
        if y_err <= tol && s_err <= tol && quat_angle_deg(euler(cg), q) <= 0.1 {
            return true;
        }
    }
    false
}
impl Joint {
    pub(in crate::rig) fn limit(&self, q: Quat) -> Quat {
        let Some((lo, hi)) = self.limits else {
            return q;
        };
        if in_limits(q, lo, hi, 1e-4) {
            return q;
        }
        let b1 = degrees(q);
        let b2 = alt_branch(b1);
        let mut best_q = euler(nearest_vec(b1, lo, hi).clamp(lo, hi));
        let mut best_dot = best_q.dot(q).abs();
        let q2 = euler(nearest_vec(b2, lo, hi).clamp(lo, hi));
        if q2.dot(q).abs() > best_dot {
            best_dot = q2.dot(q).abs();
            best_q = q2;
        }
        if b1.y.abs() >= 89.9 {
            let (cg, _, _) = gimbal_candidate(b1, lo, hi);
            let qg = euler(cg);
            if qg.dot(q).abs() > best_dot {
                best_q = qg;
            }
        }
        best_q
    }
    pub(in crate::rig) fn validate(&self, keys: &[Key]) -> Res<()> {
        if let Some((lo, hi)) = self.limits {
            for k in keys {
                if !in_limits(k.rot, lo, hi, 1e-3) {
                    return Err(format!(
                        "{} rotation outside joint limits at t={}",
                        self.name, k.t
                    ));
                }
            }
        }
        Ok(())
    }
}
impl Rig {
    pub(super) fn descendants(&self, root: usize) -> Vec<usize> {
        let mut included = vec![false; self.joints.len()];
        let mut out = vec![];
        for (j, q) in self.joints.iter().enumerate() {
            if j == root
                || q.parent.is_some_and(|p| {
                    debug_assert!(p < j);
                    included[p]
                })
            {
                included[j] = true;
                out.push(j);
            }
        }
        out
    }
    fn template(&self, root: usize) -> Template {
        let mut map = BTreeMap::new();
        let joints = self
            .descendants(root)
            .into_iter()
            .enumerate()
            .map(|(new, id)| {
                let mut j = self.joints[id].clone();
                j.parent = j.parent.and_then(|p| map.get(&p).copied());
                map.insert(id, new);
                j
            })
            .collect();
        Template(joints)
    }
    fn instance(&mut self, mut template: Template, parent: usize) -> Res<()> {
        let start = self.joints.len();
        if start + template.0.len() > 256 {
            return Err("maximum 256 joints".into());
        }
        let mut names = BTreeSet::new();
        for j in &mut template.0 {
            identifier(&j.name)?;
            if !names.insert(j.name.clone()) || self.joint(&j.name).is_ok() {
                return Err(format!("joint {} already exists", j.name));
            }
            if !j.origin.is_finite() || j.origin.abs().max_element() > 1e6 {
                return Err("joint origin out of range".into());
            }
            if j.parent.is_none() && self.joints[parent].control && !j.control {
                return Err(
                    "deform bones cannot depend on a control parent, bake constraints instead"
                        .into(),
                );
            }
            j.parent = Some(j.parent.map_or(parent, |p| start + p));
        }
        self.joints.extend(template.0);
        self.invalidate_rest();
        Ok(())
    }
    pub(in crate::rig) fn invalidate_rest(&mut self) {
        self.rest = Arc::default();
        for b in self.bindings.values_mut() {
            if let Binding::Smooth { cache, .. } = b {
                *cache = Arc::default();
            }
        }
    }
    pub(super) fn control_edit(&mut self, f: &[&str]) -> Res<bool> {
        match f {
            ["controller", name, parent, x, y, z] => {
                let parent = self.joint(parent)?;
                self.instance(
                    Template(vec![Joint {
                        name: name.to_string(),
                        parent: None,
                        origin: xyz(x, y, z)?,
                        frame: Quat::IDENTITY,
                        control: true,
                        limits: None,
                    }]),
                    parent,
                )?;
            }
            ["jointframe", name, aim, up, roll, args @ ..] if args.len() <= 1 => {
                let i = self.joint(name)?;
                let y = axis(aim)?;
                let x = y
                    .cross(axis(up)?)
                    .try_normalize()
                    .ok_or("joint up and aim must not be parallel")?;
                let z = x.cross(y);
                let q = (Quat::from_mat3(&Mat3::from_cols(x, y, z))
                    * Quat::from_rotation_y(number(roll)?.to_radians()))
                .normalize();
                if !q.is_normalized() {
                    return Err("invalid rest orientation".into());
                }
                if let Some(at) = args.first() {
                    let v = vec(at)?;
                    if i == 0 && v != Vec3::ZERO {
                        return Err("keep root at origin".into());
                    }
                    self.joints[i].origin = v;
                }
                self.joints[i].frame = q;
                Arc::make_mut(&mut self.kin).oriented = true;
                self.invalidate_rest();
            }
            ["jointlimit", name, "off"] => {
                let i = self.joint(name)?;
                self.joints[i].limits = None;
            }
            ["jointlimit", name, min, max] => {
                let i = self.joint(name)?;
                let (lo, hi) = (vec(min)?, vec(max)?);
                if lo.cmple(hi).all() && lo.min_element() >= -180. && hi.max_element() <= 180. {
                    let mut candidate = self.joints[i].clone();
                    candidate.limits = Some((lo, hi));
                    for c in self.clips.values() {
                        if let Some(keys) = c.tracks.get(&i) {
                            candidate.validate(keys)?
                        }
                    }
                    self.joints[i] = candidate;
                } else {
                    return Err("expected ordered lower and upper angles in ±180 degrees".into());
                }
            }
            ["rigmirror", root, find, replace, plane, args @ ..] if args.len() <= 1 => {
                let i = self.joint(root)?;
                let parent = match args.first() {
                    Some(s) => self.joint(s)?,
                    None => self.joints[i].parent.ok_or("cannot mirror the root")?,
                };
                let mirror = reflection(plane)?;
                let mut template = self.template(i);
                for j in &mut template.0 {
                    if !j.name.contains(*find) {
                        return Err(format!("{} lacks mirror name fragment", j.name));
                    }
                    j.name = j.name.replacen(find, replace, 1);
                    j.origin *= mirror;
                    let v = -mirror * j.frame.xyz();
                    j.frame = Quat::from_xyzw(v.x, v.y, v.z, j.frame.w);
                    if let Some((a, b)) = j.limits {
                        let (a, b) = (-mirror * a, -mirror * b);
                        j.limits = Some((a.min(b), a.max(b)));
                    }
                }
                self.instance(template, parent)?;
            }
            ["rigtemplate", id, root] => {
                identifier(id)?;
                if self.kin.templates.len() >= 64 || self.kin.templates.contains_key(*id) {
                    return Err("use a new template name, maximum 64 templates".into());
                }
                let t = self.template(self.joint(root)?);
                Arc::make_mut(&mut self.kin)
                    .templates
                    .insert(id.to_string(), Arc::new(t));
            }
            ["rigstamp", id, parent, prefix, pos, args @ ..] if args.len() <= 1 => {
                let mut t = self
                    .kin
                    .templates
                    .get(*id)
                    .ok_or("unknown rig template")?
                    .as_ref()
                    .clone();
                let p = vec(pos)?;
                let base = t.0[0].origin;
                let scale = positive(args.first().copied().unwrap_or("1"))? as f32;
                for j in &mut t.0 {
                    j.origin = p + scale * (j.origin - base);
                    j.name = format!("{prefix}{}", j.name);
                }
                self.instance(t, self.joint(parent)?)?;
            }
            ["rigexport", mode] => {
                Arc::make_mut(&mut self.kin).minimal = match *mode {
                    "minimal" => true,
                    "deform" => false,
                    _ => return Err("rigexport minimal or deform".into()),
                };
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
    pub(super) fn axes(&self, name: &str) -> Res<String> {
        let i = self.joint(name)?;
        let j = &self.joints[i];
        let frame = j.frame;
        Ok(format!(
            "joint={name} role={} rest={:?} x={:?} y={:?} z={:?} limits={:?}",
            if j.control { "control" } else { "deform" },
            j.origin.to_array(),
            (frame * Vec3::X).to_array(),
            (frame * Vec3::Y).to_array(),
            (frame * Vec3::Z).to_array(),
            j.limits
        ))
    }

    // Control trees cannot parent deform bones. Prune their channels after
    // baking, and optionally prune unused deform leaves, never their ancestors.
    pub(in crate::rig) fn export_skeleton(
        &self,
        items: &Items,
        sources: &[String],
        selected: &[String],
    ) -> Res<Option<Self>> {
        if self.joints.is_empty() || (!self.kin.minimal && !self.joints.iter().any(|j| j.control)) {
            return Ok(None);
        }
        let mut keep: Vec<_> = self
            .joints
            .iter()
            .map(|j| !j.control && !self.kin.minimal)
            .collect();
        keep[0] = true;
        if self.kin.minimal {
            for ((_, d), source) in items.iter().zip(sources) {
                match self.bindings.get(source) {
                    Some(Binding::Rigid(j)) => keep[*j] = true,
                    Some(b @ Binding::Smooth { .. }) => {
                        for w in self.paint(d, b).iter() {
                            for i in 0..4 {
                                if w.values[i] > 0. {
                                    keep[w.ids[i] as usize] = true
                                }
                            }
                        }
                    }
                    _ => (),
                }
            }
            for i in (1..keep.len()).rev() {
                if keep[i] {
                    keep[self.joints[i].parent.unwrap()] = true;
                }
            }
        }
        let mut copy = self.clone();
        let mut map = vec![0; keep.len()];
        copy.joints.clear();
        for (i, joint) in self.joints.iter().enumerate() {
            if keep[i] {
                map[i] = copy.joints.len();
                let mut j = joint.clone();
                j.parent = j.parent.map(|p| map[p]);
                copy.joints.push(j);
            }
        }
        copy.clips.clear();
        for name in selected {
            let mut c = self.clip(name)?.clone();
            let source_empty = c.tracks.is_empty();
            c.tracks = c
                .tracks
                .into_iter()
                .filter_map(|(i, t)| keep[i].then_some((map[i], t)))
                .collect();
            if !source_empty && c.tracks.is_empty() {
                c.tracks.insert(
                    0,
                    vec![Key {
                        t: 0.,
                        rot: Quat::IDENTITY,
                        offset: Vec3::ZERO,
                    }],
                );
            }
            copy.clips.insert(name.to_owned(), Arc::new(c));
        }
        // Keep original binding IDs for paint(), including original segment
        // influences. Remap after painting so a pruned tip cannot change weights.
        Arc::make_mut(&mut copy.kin).export_map = Some(map);
        Ok(Some(copy))
    }
}

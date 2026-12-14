//! Bind-space hierarchical animation. Geometry never depends on a sampled frame.
use crate::{Draw, Mesh};
mod matching;
mod pins;
mod reduce;
use glam::{EulerRot, Mat3, Mat4, Quat, Vec3};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, Weak};

type Res<T> = Result<T, String>;
pub const HELP: &str = "joint id parent|- x y z (first root at 0 0 0)
bind id|prefix* joint
skin id|prefix* radius [joint...]
unbind id|prefix*
weights region
pin region joint=weight [joint=weight...]
unpin region
clip name seconds [loop|once]
key clip joint second rx ry rz [dx dy dz]
track clip joint t,rx,ry,rz[,dx,dy,dz] ...
unkey clip joint second
reduce clip new [degrees=.08 [mm=.2 [protect_second...]]]
drift clip candidate [fps=48 [max_mm]]
strain clip second [max_percent]
match source cut target|@pack [fade=.2 [fps=30]]
joinclip new source cut target|@pack [fade=.2 [fps=30]]
pack name clip...
rig [joint]
clips
packs
keys clip [joint]";
pub fn is_edit(op: &str) -> bool {
    matches!(
        op,
        "joint"
            | "bind"
            | "skin"
            | "unbind"
            | "clip"
            | "key"
            | "track"
            | "unkey"
            | "pack"
            | "reduce"
            | "joinclip"
    )
}

#[derive(Clone, Debug)]
struct Joint {
    name: String,
    parent: Option<usize>,
    origin: Vec3,
}
#[derive(Debug, Clone)]
enum Binding {
    Rigid(usize),
    Smooth {
        radius: f32,
        joints: Arc<[usize]>,
        cache: Arc<Mutex<Option<Cache>>>,
        pins: Arc<BTreeMap<[u32; 3], Weights>>,
    },
}
#[derive(Debug)]
struct Cache {
    mesh: Weak<Mesh>,
    matrix: Mat4,
    weights: Arc<[Weights]>,
}
#[derive(Debug, Clone, Copy, Default)]
struct Weights {
    ids: [u8; 4],
    values: [f32; 4],
}
#[derive(Debug, Clone, Copy)]
struct Key {
    t: f32,
    rot: Quat,
    offset: Vec3,
}

#[derive(Debug, Clone)]
struct Clip {
    seconds: f32,
    looping: bool,
    tracks: BTreeMap<usize, Vec<Key>>,
}
impl Key {
    fn parse(values: &[&str], seconds: f32) -> Res<Self> {
        let [time, x, y, z, translation @ ..] = values else {
            return Err("expected t rx ry rz [dx dy dz]".into());
        };
        let t = number(time)?;
        if !(0.0..=seconds).contains(&t) {
            return Err("key time outside clip duration".into());
        }
        let v = xyz(x, y, z)?;
        let rot = Quat::from_euler(
            EulerRot::XYZEx,
            v.x.to_radians(),
            v.y.to_radians(),
            v.z.to_radians(),
        )
        .normalize();
        let offset = match translation {
            [] => Vec3::ZERO,
            [x, y, z] => xyz(x, y, z)?,
            _ => return Err("expected dx dy dz".into()),
        };
        Ok(Self { t, rot, offset })
    }
}
impl Clip {
    fn count(&self) -> usize {
        self.tracks.values().map(Vec::len).sum()
    }
    // Insert missing endpoint poses consistently in the preview and GLB sampler.
    fn endpoints(&self, track: &[Key]) -> (Key, Key) {
        let first = track[0];
        let last = track[track.len() - 1];
        let start = Key { t: 0., ..first };
        let end = Key {
            t: self.seconds,
            ..if self.looping && last.t < self.seconds {
                first
            } else {
                last
            }
        };
        (start, end)
    }
    fn sample(&self, j: usize, t: f32) -> (Quat, Vec3) {
        let Some(track) = self.tracks.get(&j) else {
            return (Quat::IDENTITY, Vec3::ZERO);
        };
        let k = track.partition_point(|key| key.t <= t);
        let (first, last) = self.endpoints(track);
        let a = if k == 0 { first } else { track[k - 1] };
        let b = track.get(k).copied().unwrap_or(last);
        let alpha = if b.t > a.t {
            (t - a.t) / (b.t - a.t)
        } else {
            0.
        };
        (
            a.rot.slerp(b.rot, alpha).normalize(),
            a.offset.lerp(b.offset, alpha),
        )
    }
}

#[derive(Debug, Clone, Default)]
pub struct Rig {
    joints: Vec<Joint>,
    bindings: BTreeMap<String, Binding>,
    clips: BTreeMap<String, Arc<Clip>>,
    packs: BTreeMap<String, Vec<String>>,
}

fn identifier(s: &str) -> Res<()> {
    if s == "-"
        || s.is_empty()
        || s.len() > 60
        || !s
            .bytes()
            .all(|v| v.is_ascii_alphanumeric() || b"._-".contains(&v))
    {
        return Err("rig names require 1..60 ASCII letters/digits/._- except lone -".into());
    }
    Ok(())
}
fn number(s: &str) -> Res<f32> {
    s.parse::<f32>()
        .ok()
        .filter(|x| x.abs() <= 1e6)
        .ok_or_else(|| format!("expected finite number in ±1e6, got {s:.30}"))
}
fn xyz(x: &str, y: &str, z: &str) -> Res<Vec3> {
    Ok(Vec3::new(number(x)?, number(y)?, number(z)?))
}
fn targets<'a>(pattern: &str, objects: &'a [String]) -> Res<Vec<&'a String>> {
    let ids: Vec<_> = objects
        .iter()
        .filter(|id| {
            pattern
                .strip_suffix('*')
                .map_or(id.as_str() == pattern, |p| id.starts_with(p))
        })
        .collect();
    if ids.is_empty() {
        Err(format!("no objects match {pattern:.64}"))
    } else {
        Ok(ids)
    }
}

impl Rig {
    pub fn is_empty(&self) -> bool {
        self.joints.is_empty()
    }
    pub(crate) fn is_bound(&self, id: &str) -> bool {
        self.bindings.contains_key(id)
    }
    pub fn forget(&mut self, id: &str) {
        self.bindings.remove(id);
    }
    fn joint(&self, name: &str) -> Res<usize> {
        self.joints
            .iter()
            .position(|j| j.name == name)
            .ok_or_else(|| format!("unknown joint {name:.60}"))
    }
    fn deform_joint(&self, name: &str) -> Res<usize> {
        let i = self.joint(name)?;
        if i == 0 {
            Err("root cannot influence vertices, bind to a child joint".into())
        } else {
            Ok(i)
        }
    }
    fn clip(&self, name: &str) -> Res<&Clip> {
        self.clips
            .get(name)
            .map(Arc::as_ref)
            .ok_or_else(|| format!("unknown clip {name:.60}"))
    }
    pub fn duration(&self, clip: &str) -> Res<f32> {
        Ok(self.clip(clip)?.seconds)
    }
    pub fn looping(&self, clip: &str) -> Res<bool> {
        Ok(self.clip(clip)?.looping)
    }
    pub fn selection(&self, clip: Option<&str>) -> Res<Vec<String>> {
        match clip {
            None => Ok(self.clips.keys().cloned().collect()),
            Some(s) if s.starts_with('@') => self
                .packs
                .get(&s[1..])
                .cloned()
                .ok_or_else(|| format!("unknown pack {s:.60}")),
            Some(s) => {
                self.clip(s)?;
                Ok(vec![s.into()])
            }
        }
    }
    pub fn edit(&mut self, fields: &[&str], objects: &[String]) -> Res<()> {
        match fields {
            ["joint", name, parent, x, y, z] => {
                identifier(name)?;
                let origin = xyz(x, y, z)?;
                let parent = if *parent == "-" {
                    if !self.is_empty() || origin != Vec3::ZERO {
                        return Err("one root joint, first, at 0 0 0".into());
                    }
                    None
                } else {
                    Some(self.joint(parent)?)
                };
                if self.joint(name).is_ok() {
                    return Err(format!("joint {name} exists"));
                }
                if self.joints.len() >= 256 {
                    return Err("maximum 256 joints".into());
                }
                self.joints.push(Joint {
                    name: name.to_string(),
                    parent,
                    origin,
                });
                // New children can change distance to the parent's outgoing segments.
                for b in self.bindings.values_mut() {
                    if let Binding::Smooth { cache, .. } = b {
                        *cache = Arc::default()
                    }
                }
            }
            ["bind", pattern, name] => {
                let j = self.deform_joint(name)?;
                for id in targets(pattern, objects)? {
                    self.bindings.insert(id.clone(), Binding::Rigid(j));
                }
            }
            ["skin", pattern, radius, names @ ..] => {
                let radius = number(radius)?;
                if radius < 1e-6 {
                    return Err("skin radius must be >=0.000001".into());
                }
                let mut joints = if names.is_empty() {
                    (1..self.joints.len()).collect::<Vec<_>>()
                } else {
                    names
                        .iter()
                        .map(|name| self.deform_joint(name))
                        .collect::<Res<Vec<_>>>()?
                };
                joints.sort_unstable();
                joints.dedup();
                if joints.is_empty() {
                    return Err("skin needs at least one non-root joint".into());
                }
                let joints: Arc<[usize]> = joints.into();
                for id in targets(pattern, objects)? {
                    self.bindings.insert(
                        id.clone(),
                        Binding::Smooth {
                            radius,
                            pins: match self.bindings.get(id) {
                                Some(Binding::Smooth { pins, .. }) => pins.clone(),
                                _ => Arc::default(),
                            },
                            joints: joints.clone(),
                            cache: Arc::default(),
                        },
                    );
                }
            }
            ["unbind", pattern] => {
                for id in targets(pattern, objects)? {
                    self.forget(id)
                }
            }
            ["clip", name, seconds, opts @ ..] => {
                identifier(name)?;
                if self.is_empty() {
                    return Err("create joints before clips".into());
                }
                let seconds = number(seconds)?;
                if !(0.001..=3600.).contains(&seconds) {
                    return Err("duration must be 0.001..3600 seconds".into());
                }
                let looping = match opts {
                    [] | ["once"] => false,
                    ["loop"] => true,
                    _ => return Err("expected once or loop".into()),
                };
                if self.clips.len() >= 128 && !self.clips.contains_key(*name) {
                    return Err("maximum 128 clips".into());
                }
                let clip = Arc::make_mut(self.clips.entry(name.to_string()).or_insert_with(|| {
                    Arc::new(Clip {
                        seconds,
                        looping,
                        tracks: BTreeMap::new(),
                    })
                }));
                if clip
                    .tracks
                    .values()
                    .any(|v| v.last().is_some_and(|k| k.t > seconds))
                {
                    return Err("cannot shorten below an existing key".into());
                }
                clip.seconds = seconds;
                clip.looping = looping;
            }
            ["joinclip", new, from, cut, target, opts @ ..] => {
                self.join_clip(new, from, cut, target, opts)?
            }
            ["reduce", name, new, opts @ ..] => self.reduce(name, new, opts)?,
            ["unkey", name, bone, time] => {
                let j = self.joint(bone)?;
                let t = number(time)?;
                self.clip(name)?;
                let clip = Arc::make_mut(self.clips.get_mut(*name).unwrap());
                let track = clip.tracks.get_mut(&j).ok_or("track missing")?;
                let i = track.iter().position(|k| k.t == t).ok_or("key missing")?;
                track.remove(i);
                if track.is_empty() {
                    clip.tracks.remove(&j);
                }
            }
            [op @ ("key" | "track"), name, bone, args @ ..] if !args.is_empty() => {
                let j = self.joint(bone)?;
                let seconds = self.duration(name)?;
                let updates = if *op == "key" {
                    vec![Key::parse(args, seconds)?]
                } else {
                    args.iter()
                        .map(|s| Key::parse(&s.split(',').collect::<Vec<_>>(), seconds))
                        .collect::<Res<Vec<_>>>()?
                };
                let clip = Arc::make_mut(self.clips.get_mut(*name).unwrap());
                let track = clip.tracks.entry(j).or_default();
                if updates.len() == 1 {
                    let key = updates[0];
                    let i = track.partition_point(|k| k.t < key.t);
                    if track.get(i).is_some_and(|k| k.t == key.t) {
                        track[i] = key
                    } else {
                        track.insert(i, key)
                    }
                } else {
                    // Stable sort by time keeps existing values first on ties.
                    track.extend(updates);
                    track.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap());
                    track.dedup_by(|later, earlier| {
                        if later.t == earlier.t {
                            *earlier = *later;
                            true
                        } else {
                            false
                        }
                    })
                }
            }
            ["pack", name, clips @ ..] if !clips.is_empty() => {
                identifier(name)?;
                if self.packs.len() >= 128 && !self.packs.contains_key(*name) {
                    return Err("maximum 128 packs".into());
                }
                let mut list = Vec::<String>::new();
                for clip in clips {
                    self.clip(clip)?;
                    if list.iter().any(|c| c == clip) {
                        return Err("duplicate clip in pack".into());
                    }
                    list.push(clip.to_string())
                }
                self.packs.insert(name.to_string(), list);
            }
            _ => return Err("invalid rig arguments, use help".into()),
        }
        Ok(())
    }

    pub fn query(&self, fields: &[&str]) -> Res<Option<String>> {
        let text = match fields {
            ["match", from, cut, target, opts @ ..] => self.match_pose(from, cut, target, opts)?,
            ["rig"] => format!(
                "{} joints {} bound {} clips {} packs\n{}",
                self.joints.len(),
                self.bindings.len(),
                self.clips.len(),
                self.packs.len(),
                self.joints
                    .iter()
                    .map(|j| j.name.as_str())
                    .collect::<Vec<_>>()
                    .join(" ")
            ),
            ["rig", name] => {
                let i = self.joint(name)?;
                let j = &self.joints[i];
                let parent = j.parent.map_or("-", |p| &self.joints[p].name);
                let ids = self
                    .bindings
                    .iter()
                    .filter_map(|(name, b)| match b {
                        Binding::Rigid(k) if *k == i => Some(name.clone()),
                        Binding::Smooth { joints, pins, .. }
                            if joints.contains(&i)
                                || (i != 0
                                    && pins.values().any(|w| w.ids.contains(&(i as u8)))) =>
                        {
                            Some(format!("~{name}"))
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                format!(
                    "{name} parent={parent} at={:?} bindings={}",
                    j.origin.to_array(),
                    ids.join(" ")
                )
            }
            ["clips"] => self
                .clips
                .iter()
                .map(|(name, c)| {
                    format!(
                        "{name} {}s {} {} keys",
                        c.seconds,
                        if c.looping { "loop" } else { "once" },
                        c.count()
                    )
                })
                .collect::<Vec<_>>()
                .join("\n"),
            ["packs"] => self
                .packs
                .iter()
                .map(|(name, list)| format!("@{name} {}", list.join(" ")))
                .collect::<Vec<_>>()
                .join("\n"),
            ["keys", name, filter @ ..] if filter.len() <= 1 => {
                let selected = filter.first().map(|s| self.joint(s)).transpose()?;
                let mut lines = Vec::new();
                for (&j, track) in &self.clip(name)?.tracks {
                    if selected.is_some_and(|q| q != j) {
                        continue;
                    }
                    for k in track {
                        let (x, y, z) = k.rot.to_euler(EulerRot::XYZEx);
                        lines.push(format!(
                            "{} {} {:?} {:?}",
                            self.joints[j].name,
                            k.t,
                            [x, y, z].map(f32::to_degrees),
                            k.offset.to_array()
                        ));
                    }
                }
                lines.join("\n")
            }
            _ => return Ok(None),
        };
        Ok(Some(if text.is_empty() {
            "(empty)".into()
        } else {
            text.trim_end().into()
        }))
    }

    fn delta(&self, j: usize) -> Vec3 {
        let joint = &self.joints[j];
        joint.origin - joint.parent.map_or(Vec3::ZERO, |p| self.joints[p].origin)
    }
    fn transforms(&self, clip: &Clip, t: f32) -> Res<Vec<Mat4>> {
        if !t.is_finite() || t < 0. {
            return Err("pose time must be finite and nonnegative".into());
        }
        let t = if clip.looping {
            t % clip.seconds
        } else {
            t.min(clip.seconds)
        };
        Ok(self.transforms_at(clip, t))
    }
    fn transforms_at(&self, clip: &Clip, t: f32) -> Vec<Mat4> {
        let mut transforms = Vec::with_capacity(self.joints.len());
        for (i, joint) in self.joints.iter().enumerate() {
            let (rot, offset) = clip.sample(i, t);
            let parent = joint.parent.map_or(Mat4::IDENTITY, |p| transforms[p]);
            transforms.push(parent * Mat4::from_rotation_translation(rot, self.delta(i) + offset))
        }
        for (joint, world) in self.joints.iter().zip(&mut transforms) {
            *world *= Mat4::from_translation(-joint.origin)
        }
        transforms
    }

    // Distance to outgoing bone segments. A leaf has just a point influence.
    // Candidate assignment is independent of vertex order, UV splits and triangle cuts.
    fn paint(&self, draw: &Draw, binding: &Binding) -> Arc<[Weights]> {
        let Binding::Smooth {
            radius,
            joints,
            pins,
            cache,
        } = binding
        else {
            unreachable!()
        };
        let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
        let source = Arc::downgrade(&draw.mesh);
        if let Some(entry) = guard.as_ref()
            && entry.mesh.ptr_eq(&source)
            && entry.matrix == draw.matrix
        {
            return entry.weights.clone();
        }
        let mut segments = vec![Vec::new(); self.joints.len()];
        for joint in &self.joints {
            if let Some(p) = joint.parent {
                let d = joint.origin - self.joints[p].origin;
                if d.length_squared() > 1e-18 {
                    segments[p].push((d, 1. / d.length_squared()))
                }
            }
        }
        let inv = 0.5 / (*radius * *radius);
        let weights: Arc<[Weights]> = draw
            .mesh
            .positions
            .iter()
            .map(|p| {
                if !pins.is_empty()
                    && let Some(w) = pins.get(&crate::surface::key(*p))
                {
                    return *w;
                }
                let p = draw.matrix.transform_point3((*p).into());
                let mut nearest = [(f32::INFINITY, 0u8); 4];
                for &id in joints.iter() {
                    let v = p - self.joints[id].origin;
                    let mut d2 = v.length_squared();
                    for (dir, inv_len) in &segments[id] {
                        let s = (v.dot(*dir) * inv_len).clamp(0., 1.);
                        d2 = d2.min((v - s * *dir).length_squared())
                    }
                    let k = nearest.partition_point(|e| e.0 <= d2);
                    if k < 4 {
                        nearest.copy_within(k..3, k + 1);
                        nearest[k] = (d2, id as u8);
                    }
                }
                let raw = nearest.map(|(d, _)| ((nearest[0].0 - d) * inv).exp());
                let total = raw.iter().sum::<f32>();
                let values = raw.map(|w| w / total);
                let ids = [0, 1, 2, 3].map(|i| if values[i] == 0. { 0 } else { nearest[i].1 });
                Weights { ids, values }
            })
            .collect::<Vec<_>>()
            .into();
        *guard = Some(Cache {
            mesh: source,
            matrix: draw.matrix,
            weights: weights.clone(),
        });
        weights
    }
    pub fn pose(&self, items: &[(String, Draw)], clip: &str, t: f32) -> Res<Vec<(String, Draw)>> {
        let clip = self.clip(clip)?;
        let transforms = self.transforms(clip, t)?;
        items
            .iter()
            .map(|(id, draw)| {
                let mut d = draw.clone();
                match self.bindings.get(id) {
                    None => (),
                    Some(Binding::Rigid(i)) => d.matrix = transforms[*i] * d.matrix,
                    Some(binding @ Binding::Smooth { .. }) => {
                        let mut mesh = world_mesh(draw)?;
                        let weights = self.paint(draw, binding);
                        for ((p, n), w) in mesh
                            .positions
                            .iter_mut()
                            .zip(&mut mesh.normals)
                            .zip(weights.iter())
                        {
                            let sum = w.blend(&transforms);
                            *p = sum.transform_point3((*p).into()).into();
                            *n = sum
                                .transform_vector3((*n).into())
                                .try_normalize()
                                .unwrap_or((*n).into())
                                .into();
                        }
                        d.mesh = Arc::new(mesh);
                        d.matrix = Mat4::IDENTITY;
                    }
                }
                Ok((id.clone(), d))
            })
            .collect()
    }

    /// Output one skin shared by all bound mesh nodes. The source ID resolves bindings
    /// before a Studio split. Unbound nodes are ordinary static glTF nodes.
    pub fn glb(
        &self,
        items: &[(String, Draw)],
        sources: &[String],
        clip: Option<&str>,
    ) -> Res<Vec<u8>> {
        self.glb_with_panels(items, sources, clip, &[])
    }
    pub(crate) fn glb_with_panels(
        &self,
        items: &[(String, Draw)],
        sources: &[String],
        clip: Option<&str>,
        panels: &[crate::exchange::Panel],
    ) -> Res<Vec<u8>> {
        let selected = self.selection(clip)?;
        if self.is_empty() {
            return crate::exchange::with_panels(items, panels);
        }
        if sources.len() != items.len() {
            return Err("rig source count mismatch".into());
        }
        if !sources.iter().any(|s| self.is_bound(s)) {
            return Err("cannot export rig without any bound object".into());
        }
        let mut baked = Vec::with_capacity(items.len());
        for ((id, draw), source) in items.iter().zip(sources) {
            let mut d = draw.clone();
            if self.is_bound(source) {
                let mesh = world_mesh(draw)?;
                check_rest_faces(&mesh.indices, &mesh.positions)
                    .map_err(|e| format!("{id}: {e}"))?;
                d.mesh = Arc::new(mesh);
                d.matrix = Mat4::IDENTITY;
            }
            baked.push((id.clone(), d))
        }
        let mut out = Binary::from_static(crate::exchange::with_panels(&baked, panels)?)?;
        drop(baked);
        let start = items.len() + panels.len();
        let mut children = vec![Vec::new(); self.joints.len()];
        for (i, j) in self.joints.iter().enumerate() {
            if let Some(p) = j.parent {
                children[p].push(i + start)
            }
        }
        let nodes = out.root["nodes"].as_array_mut().unwrap();
        for (i, joint) in self.joints.iter().enumerate() {
            let mut node = json!({"name":joint.name,"translation":y_up(self.delta(i))});
            if !children[i].is_empty() {
                node["children"] = json!(children[i]);
            }
            nodes.push(node);
        }
        out.root["scenes"][0]["nodes"]
            .as_array_mut()
            .unwrap()
            .push(json!(start));
        let matrices = out.floats(
            "MAT4",
            false,
            self.joints
                .iter()
                .map(|j| Mat4::from_translation(-Vec3::from_array(y_up(j.origin))).to_cols_array()),
        )?;
        out.root["skins"] = json!([{"name":"JoltCADRig","skeleton":start,"joints":(start..start+self.joints.len()).collect::<Vec<_>>(),"inverseBindMatrices":matrices}]);
        for (i, ((_, draw), source)) in items.iter().zip(sources).enumerate() {
            let Some(binding) = self.bindings.get(source) else {
                continue;
            };
            let weights = match binding {
                Binding::Rigid(j) => vec![
                    Weights {
                        ids: [*j as u8, 0, 0, 0],
                        values: [1., 0., 0., 0.]
                    };
                    draw.mesh.positions.len()
                ]
                .into(),
                Binding::Smooth { .. } => self.paint(draw, binding),
            };
            let begin = out.bin.len();
            for w in weights.iter() {
                out.bin.extend_from_slice(&w.ids)
            }
            let joints = out.accessor(begin, "VEC4", 5121, weights.len(), true);
            let weights = out.floats("VEC4", true, weights.iter().map(|w| w.values))?;
            let m = out.root["nodes"][i]["mesh"].as_u64().unwrap() as usize;
            let attributes = &mut out.root["meshes"][m]["primitives"][0]["attributes"];
            attributes["JOINTS_0"] = json!(joints);
            attributes["WEIGHTS_0"] = json!(weights);
            out.root["nodes"][i]["skin"] = json!(0);
        }
        // Some consumers keep the last value of a missing channel when an action
        // changes. Reset any animated channel omitted by a sibling clip explicitly.
        let mut animated = BTreeMap::<usize, bool>::new();
        for name in &selected {
            for (&j, track) in &self.clip(name)?.tracks {
                *animated.entry(j).or_default() |= track.iter().any(|k| k.offset != Vec3::ZERO);
            }
        }
        let rest = [Key {
            t: 0.,
            rot: Quat::IDENTITY,
            offset: Vec3::ZERO,
        }];
        let mut time_cache = BTreeMap::new();
        let mut animations = Vec::new();
        for name in &selected {
            let clip = self.clip(name)?;
            if clip.tracks.is_empty() {
                return Err(format!("clip {name} has no keys"));
            }
            let mut channels = Vec::new();
            let mut samplers = Vec::new();
            for (&j, &has_translation) in &animated {
                let track = clip.tracks.get(&j).map_or(rest.as_slice(), Vec::as_slice);
                let mut keys = Vec::with_capacity(track.len() + 2);
                let (first, last) = clip.endpoints(track);
                if track[0].t > 0. {
                    keys.push(first)
                }
                keys.extend_from_slice(track);
                if track[track.len() - 1].t < clip.seconds {
                    keys.push(last)
                }
                let times: Vec<_> = keys.iter().map(|k| k.t.to_bits()).collect();
                let input = if let Some(&i) = time_cache.get(&times) {
                    i
                } else {
                    let i = out.floats("SCALAR", false, keys.iter().map(|k| [k.t]))?;
                    out.root["accessors"][i]["min"] = json!([0.]);
                    out.root["accessors"][i]["max"] = json!([clip.seconds]);
                    time_cache.insert(times, i);
                    i
                };
                let mut add = |path: &str, output: usize| {
                    channels.push(
                        json!({"sampler":samplers.len(),"target":{"node":j+start,"path":path}}),
                    );
                    samplers.push(json!({"input":input,"output":output,"interpolation":"LINEAR"}));
                };
                // Conjugate X,Y,Z rotations to glTF basis X,Z,-Y and keep the
                // quaternion hemisphere continuous for downstream exporters.
                let mut prev = Quat::IDENTITY;
                let rotations = keys.iter().map(|key| {
                    let q = if key.rot.dot(prev) < 0. {
                        -key.rot
                    } else {
                        key.rot
                    };
                    prev = q;
                    [q.x, q.z, -q.y, q.w]
                });
                add("rotation", out.floats("VEC4", false, rotations)?);
                if has_translation {
                    add(
                        "translation",
                        out.floats(
                            "VEC3",
                            false,
                            keys.iter().map(|k| y_up(self.delta(j) + k.offset)),
                        )?,
                    );
                }
            }
            animations.push(json!({"name":name,"channels":channels,"samplers":samplers,"extras":{"loop":clip.looping}}))
        }
        if !animations.is_empty() {
            out.root["animations"] = Value::Array(animations)
        }
        out.finish()
    }
}

fn y_up(v: Vec3) -> [f32; 3] {
    [v.x, v.z, -v.y]
}

// Skinning stores rest positions in world-space f32s. Translation can round
// nearby vertices together even when every local-space triangle was valid.
pub(crate) fn check_rest_faces(indices: &[u32], positions: &[[f32; 3]]) -> Res<()> {
    for face in indices.as_chunks::<3>().0 {
        let vertex = |i: u32| positions.get(i as usize).copied().map(Vec3::from);
        let [Some(a), Some(b), Some(c)] = face.map(vertex) else {
            return Err("invalid bound mesh index".into());
        };
        let normal = (b - a).cross(c - a);
        if !normal.is_finite() || normal == Vec3::ZERO {
            return Err("triangle collapsed in the rest pose. Move the model and rig closer to the origin or enlarge small details".into());
        }
    }
    Ok(())
}

fn world_mesh(draw: &Draw) -> Res<Mesh> {
    let matrix = draw.matrix;
    let normal = Mat3::from_mat4(matrix).inverse().transpose();
    if !normal.is_finite() {
        return Err("invalid bind matrix".into());
    }
    let mut m = draw.mesh.as_ref().clone();
    for p in &mut m.positions {
        *p = matrix.transform_point3((*p).into()).into()
    }
    for n in &mut m.normals {
        *n = (normal * Vec3::from(*n))
            .try_normalize()
            .ok_or("invalid bind normal")?
            .into()
    }
    if matrix.determinant() < 0. {
        for face in m.indices.as_chunks_mut::<3>().0 {
            face.swap(1, 2)
        }
    }
    Ok(m)
}

// Append skin data to the audited static writer's GLB without duplicating texture
// encoders or changing its instancing conventions for normal unskinned scenes.
struct Binary {
    root: Value,
    bin: Vec<u8>,
}
impl Binary {
    fn from_static(mut bytes: Vec<u8>) -> Res<Self> {
        let len = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
        let root = serde_json::from_slice(&bytes[20..20 + len]).map_err(|e| e.to_string())?;
        bytes.drain(..28 + len);
        Ok(Self { root, bin: bytes })
    }
    fn accessor(
        &mut self,
        start: usize,
        ty: &str,
        component: u32,
        count: usize,
        attribute: bool,
    ) -> usize {
        let views = self.root["bufferViews"].as_array_mut().unwrap();
        let view_id = views.len();
        let mut view = json!({"buffer":0,"byteOffset":start,"byteLength":self.bin.len()-start});
        if attribute {
            view["target"] = json!(34962)
        }
        views.push(view);
        let acc = self.root["accessors"].as_array_mut().unwrap();
        acc.push(json!({"bufferView":view_id,"componentType":component,"count":count,"type":ty}));
        acc.len() - 1
    }
    fn floats<const N: usize>(
        &mut self,
        ty: &str,
        attribute: bool,
        values: impl Iterator<Item = [f32; N]>,
    ) -> Res<usize> {
        let start = self.bin.len();
        for v in values {
            for x in v {
                if !x.is_finite() {
                    return Err("non-finite skin attribute".into());
                }
                self.bin.extend_from_slice(&x.to_le_bytes())
            }
        }
        Ok(self.accessor(
            start,
            ty,
            5126,
            (self.bin.len() - start) / (4 * N),
            attribute,
        ))
    }
    fn finish(mut self) -> Res<Vec<u8>> {
        self.root["buffers"][0]["byteLength"] = json!(self.bin.len());
        let mut header = serde_json::to_vec(&self.root).map_err(|e| e.to_string())?;
        header.resize(header.len().next_multiple_of(4), b' ');
        let len = self.bin.len();
        let total =
            u32::try_from(28 + header.len() + len).map_err(|_| "animated GLB exceeds 4 GiB")?;
        let offset = 20 + header.len();
        self.bin
            .try_reserve_exact(offset + 8)
            .map_err(|_| "insufficient GLB memory")?;
        self.bin.resize(total as usize, 0);
        self.bin.copy_within(0..len, offset + 8);
        self.bin[..4].copy_from_slice(b"glTF");
        self.bin[4..8].copy_from_slice(&2_u32.to_le_bytes());
        self.bin[8..12].copy_from_slice(&total.to_le_bytes());
        self.bin[12..16].copy_from_slice(&(header.len() as u32).to_le_bytes());
        self.bin[16..20].copy_from_slice(b"JSON");
        self.bin[20..offset].copy_from_slice(&header);
        self.bin[offset..offset + 4].copy_from_slice(&(len as u32).to_le_bytes());
        self.bin[offset + 4..offset + 8].copy_from_slice(b"BIN\0");
        Ok(self.bin)
    }
}

impl Rig {
    /// Report the most stretched or compressed skinned edge in one pose.
    pub(crate) fn strain(
        &self,
        items: &[(String, Draw)],
        clip: &str,
        time: &str,
        opts: &[&str],
    ) -> Res<String> {
        let t = number(time)?;
        if t < 0. || t > self.duration(clip)? || opts.len() > 1 {
            return Err("strain clip second [max_percent] inside clip duration".into());
        }
        let max = opts.first().map(|s| number(s)).transpose()?;
        if max.is_some_and(|v| v < 0.) {
            return Err("max_percent must be nonnegative".into());
        }
        let mut peak = -1.;
        let mut worst = String::new();
        for ((id, rest), (_, posed)) in items.iter().zip(self.pose(items, clip, t)?) {
            if !matches!(self.bindings.get(id), Some(Binding::Smooth { .. })) {
                continue;
            }
            for tri in rest.mesh.indices.as_chunks::<3>().0 {
                for i in 0..3 {
                    let (a, b) = (tri[i] as usize, tri[(i + 1) % 3] as usize);
                    let edge = |d: &Draw| {
                        let p = &d.mesh.positions;
                        d.matrix
                            .transform_vector3(Vec3::from(p[a]) - Vec3::from(p[b]))
                            .length()
                    };
                    let before = edge(rest);
                    if before < 1e-7 {
                        continue;
                    }
                    let ratio = edge(&posed) / before;
                    if !ratio.is_finite() {
                        return Err(format!("non-finite deformation on {id}"));
                    }
                    let pct = (ratio - 1.).abs() * 100.;
                    if pct > peak {
                        peak = pct;
                        worst = format!("{id} edge={a},{b} ratio={ratio:.5}");
                    }
                }
            }
        }
        if peak < 0. {
            return Err("strain needs smooth skin on at least one mesh".into());
        }
        let note = format!("strain={peak:.3}% object={worst}");
        if max.is_some_and(|m| peak > m) {
            return Err(format!(
                "{note} above tolerance, check weights or add bend loops"
            ));
        }
        Ok(note)
    }

    pub(crate) fn open_seam(&self) -> Option<&str> {
        self.clips.iter().find_map(|(name, c)| {
            (c.looping
                && c.tracks.iter().any(|(i, keys)| {
                    let (a, b) = (keys.first().unwrap(), keys.last().unwrap());
                    b.t == c.seconds
                        && (a.rot.dot(b.rot).abs() < 0.99999
                            || (*i != 0 && a.offset.distance(b.offset) > 0.001))
                }))
            .then_some(name.as_str())
        })
    }
}

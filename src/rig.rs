//! Bind-space hierarchical animation. Geometry never depends on a sampled frame.
use crate::parse::{bounded, euler_xyz_deg, f32_key, y_up};
use crate::{Draw, Mesh};
mod kinematics;
mod matching;
mod pins;
mod reduce;
use glam::{EulerRot, Mat3, Mat4, Quat, Vec3};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, Weak};

const MAX_KEYS: usize = 65_536;
const MAX_TOTAL_KEYS: usize = 1_048_576;
const PAINT_CACHE_LIMIT: usize = 16;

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
strain clip [second [max_percent]]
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
    frame: Quat,
    control: bool,
    limits: Option<(Vec3, Vec3)>,
}
#[derive(Debug, Clone)]
enum Binding {
    Rigid(usize),
    Smooth {
        radius: f32,
        joints: Arc<[usize]>,
        cache: Arc<Mutex<Vec<Cache>>>,
        pins: Arc<BTreeMap<[u32; 3], Weights>>,
    },
}
/// Snapshot of the complete authoring assignment, including automatic
/// candidates and sparse pins. Restoring a muted layer must not freeze all
/// vertices or change tied influence order.
#[cfg(any(feature = "sculpt", test))]
#[derive(Clone, Debug)]
pub(crate) struct SurfaceBinding(Binding);

#[derive(Debug)]
struct Cache {
    rest: Arc<()>,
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
        let t = canon_zero(number(time)?);
        if !(0.0..=seconds).contains(&t) {
            return Err("key time outside clip duration".into());
        }
        let rot = euler_xyz_deg(xyz(x, y, z)?).normalize();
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
    // Only set on a temporary export copy. Keep source clips and IK/wheel
    // drivers sparse and sample the final, portable transforms at write time.
    pub(crate) delivery_fps: Option<u32>,
    // Every bind-space mutation gets a new identity. A stored authoring
    // assignment can outlive a change to the skeleton that created it.
    rest: Arc<()>,
    joints: Vec<Joint>,
    bindings: BTreeMap<String, Binding>,
    clips: BTreeMap<String, Arc<Clip>>,
    packs: BTreeMap<String, Vec<String>>,
    kin: Arc<kinematics::State>,
}

#[inline]
fn canon_zero(t: f32) -> f32 {
    if t == 0. { 0. } else { t }
}
#[inline]
fn smoothstep(u: f64) -> f64 {
    u * u * (3. - 2. * u)
}
fn sort_dedup_times(times: &mut Vec<f32>) {
    for t in times.iter_mut() {
        *t = canon_zero(*t);
    }
    times.sort_by(f32::total_cmp);
    times.dedup();
}
fn matches_pattern(id: &str, pattern: &str) -> bool {
    crate::scene::picks(pattern, id)
}
fn world_points(d: &Draw) -> Vec<Vec3> {
    d.mesh
        .positions
        .iter()
        .map(|&p| d.matrix.transform_point3(p.into()))
        .collect()
}
#[inline]
fn skin_matrix(pose: &[Mat4], w: &Weights, eval: Option<&kinematics::Eval<'_>>, mask: u32) -> Mat4 {
    match eval {
        Some(e) => e.layer(pose, w, mask),
        None => w.blend(pose),
    }
}
fn fill_skin_matrices(
    pose: &[Mat4],
    weights: &[Weights],
    eval: Option<&kinematics::Eval<'_>>,
    masks: Option<&[u32]>,
    out: &mut Vec<Mat4>,
) {
    out.clear();
    out.reserve(weights.len());
    match (eval, masks) {
        (Some(e), Some(ms)) => {
            out.extend(weights.iter().zip(ms).map(|(w, &m)| e.layer(pose, w, m)));
        }
        (Some(e), None) => {
            out.extend(weights.iter().map(|w| e.layer(pose, w, 0)));
        }
        (None, _) => {
            out.extend(weights.iter().map(|w| w.blend(pose)));
        }
    }
}
impl Weights {
    /// Sort descending by weight (tie-break ascending joint id), keep top 4,
    /// and normalize in f64. If `strict`, error on f32 underflow; otherwise
    /// omit underflowed influences.
    fn from_pairs(pairs: &mut [(u8, f64)], strict: bool, empty_err: &str) -> Res<Self> {
        pairs.sort_unstable_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        let mut ids = [0u8; 4];
        let mut acc = [0f64; 4];
        let mut count = 0;
        for &(id, v) in pairs.iter() {
            if v <= 0. || count == 4 {
                break;
            }
            ids[count] = id;
            acc[count] = v;
            count += 1;
        }
        let sum: f64 = acc[..count].iter().sum();
        if !sum.is_finite() || sum <= 0. {
            return Err(empty_err.into());
        }
        let mut out = Self::default();
        let mut k = 0;
        for i in 0..count {
            let value = (acc[i] / sum) as f32;
            if value == 0. {
                if strict {
                    return Err("weight too small after normalization".into());
                }
                continue;
            }
            out.ids[k] = ids[i];
            out.values[k] = value;
            k += 1;
        }
        if k == 0 {
            return Err(empty_err.into());
        }
        Ok(out)
    }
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
    bounded(s, -1e6, 1e6, "number")
}
fn xyz(x: &str, y: &str, z: &str) -> Res<Vec3> {
    Ok(Vec3::new(number(x)?, number(y)?, number(z)?))
}
fn targets<'a>(pattern: &str, objects: &'a [String]) -> Res<Vec<&'a String>> {
    let ids: Vec<_> = objects
        .iter()
        .filter(|id| matches_pattern(id, pattern))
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
    #[cfg(any(feature = "sculpt", test))]
    pub(crate) fn save_surface_binding(&self, id: &str) -> Option<SurfaceBinding> {
        self.bindings.get(id).cloned().map(SurfaceBinding)
    }
    #[cfg(any(feature = "sculpt", test))]
    pub(crate) fn restore_surface_binding(&mut self, id: &str, binding: &SurfaceBinding) {
        self.bindings.insert(id.into(), binding.0.clone());
    }
    pub(crate) fn is_bound(&self, id: &str) -> bool {
        self.bindings.contains_key(id)
    }
    /// Whether the skeleton starts with these joints. More may follow, such as
    /// the ones of a braid or a cape.
    pub(crate) fn same_joints(&self, names: &[String]) -> bool {
        self.joints.len() >= names.len() && self.joints.iter().zip(names).all(|(j, n)| j.name == *n)
    }
    /// Joint positions at rest and the parent of each joint.
    pub(crate) fn layout(&self) -> (Vec<Vec3>, Vec<usize>) {
        self.joints
            .iter()
            .map(|j| (j.origin, j.parent.unwrap_or(0)))
            .unzip()
    }
    /// Replace or add a clip from sampled turns and shifts for each joint.
    pub(crate) fn put_clip(
        &mut self,
        name: &str,
        seconds: f32,
        looping: bool,
        tracks: Vec<Vec<(f32, Quat, Vec3)>>,
    ) -> Res<()> {
        let mode = if looping { "loop" } else { "once" };
        self.clips.remove(name);
        self.edit(&["clip", name, &seconds.to_string(), mode], &[])?;
        let clip = Arc::make_mut(self.clips.get_mut(name).ok_or("clip was not made")?);
        for (j, keys) in tracks.into_iter().enumerate() {
            if !keys.is_empty() {
                let keys = keys.into_iter().map(|(t, rot, offset)| Key {
                    t: canon_zero(t.min(seconds)),
                    rot,
                    offset,
                });
                clip.tracks.insert(j, keys.collect());
            }
        }
        Ok(())
    }
    /// Turns of one joint in a clip, in place of the ones it had.
    pub(crate) fn put_track(
        &mut self,
        clip: &str,
        j: usize,
        keys: &[(f32, Quat, Vec3)],
    ) -> Res<()> {
        let clip = Arc::make_mut(self.clips.get_mut(clip).ok_or("clip not found")?);
        let end = clip.seconds;
        let keys = keys.iter().map(|&(t, rot, offset)| Key {
            t: canon_zero(t.min(end)),
            rot,
            offset,
        });
        clip.tracks.insert(j, keys.collect());
        Ok(())
    }
    pub(crate) fn oriented(&self) -> bool {
        self.kin.oriented
    }
    /// The one joint that carries a stiff part.
    pub(crate) fn rigid_joint(&self, id: &str) -> Option<usize> {
        match self.bindings.get(id)? {
            Binding::Rigid(j) => Some(*j),
            _ => None,
        }
    }
    /// Hang a part on one joint.
    pub(crate) fn bind_rigid(&mut self, id: &str, joint: usize) {
        self.forget(id);
        self.bindings.insert(id.into(), Binding::Rigid(joint));
    }
    /// Lift the root of a clip, blended in between two times.
    pub(crate) fn raise(&mut self, clip: &str, by: f32, from: f32, to: f32) -> Res<()> {
        let clip = Arc::make_mut(self.clips.get_mut(clip).ok_or("clip not found")?);
        for k in clip.tracks.entry(0).or_default() {
            let t = ((k.t - from) / (to - from)).clamp(0., 1.);
            k.offset.z += by * t * t * (3. - 2. * t);
        }
        Ok(())
    }
    /// Back to an empty rig, clips included.
    pub(crate) fn drop_skeleton(&mut self) {
        *self = Self::default();
    }
    pub fn forget(&mut self, id: &str) {
        self.bindings.remove(id);
        self.discard_deform(id);
    }
    fn joint(&self, name: &str) -> Res<usize> {
        self.joints
            .iter()
            .position(|j| j.name == name)
            .ok_or_else(|| format!("unknown joint {name:.60}"))
    }
    pub(crate) fn clip_names(&self) -> Vec<String> {
        self.clips.keys().cloned().collect()
    }
    pub(crate) fn deform_joint(&self, name: &str) -> Res<usize> {
        let i = self.joint(name)?;
        if i == 0 {
            Err("root cannot influence vertices, bind to a child joint".into())
        } else if self.joints[i].control {
            Err("control cannot influence vertices, bake onto a deform joint".into())
        } else {
            Ok(i)
        }
    }
    fn ancestors(&self, start: usize) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(Some(start), |&i| self.joints[i].parent)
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
                    let i = self.joint(parent)?;
                    if self.joints[i].control {
                        return Err("use a deform parent for a deform joint".into());
                    }
                    Some(i)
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
                    frame: Quat::IDENTITY,
                    control: false,
                    limits: None,
                });
                // New children can change distance to the parent's outgoing segments.
                self.invalidate_rest();
            }
            ["bind", pattern, name] => {
                let j = self.deform_joint(name)?;
                for id in targets(pattern, objects)? {
                    self.discard_deform(id);
                    self.bindings.insert(id.clone(), Binding::Rigid(j));
                }
            }
            ["skin", pattern, radius, names @ ..] => {
                let radius = number(radius)?;
                if radius < 1e-6 {
                    return Err("skin radius must be >=0.000001".into());
                }
                let mut joints = if names.is_empty() {
                    (1..self.joints.len())
                        .filter(|&j| !self.joints[j].control)
                        .collect::<Vec<_>>()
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
                if self
                    .kin
                    .events
                    .get(*name)
                    .is_some_and(|m| m.values().any(|&t| t > seconds))
                {
                    return Err("cannot shorten below an existing marker".into());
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
            ["reduce", name, new, opts @ ..] => self.reduce_protected(name, new, opts)?,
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
                self.joints[j].validate(&updates)?;
                let old = self.clip(name)?;
                let mut track = old.tracks.get(&j).cloned().unwrap_or_default();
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
                let old_count = old.count();
                let new_count = old_count - old.tracks.get(&j).map_or(0, Vec::len) + track.len();
                let total =
                    self.clips.values().map(|c| c.count()).sum::<usize>() - old_count + new_count;
                if new_count > MAX_KEYS || total > MAX_TOTAL_KEYS {
                    return Err("clip exceeds 65536 keys per clip or 1048576 total keys".into());
                }
                Arc::make_mut(self.clips.get_mut(*name).unwrap())
                    .tracks
                    .insert(j, track);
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
                let tracks = &self.clip(name)?.tracks;
                // Too much to read at once becomes one line per joint.
                let many = selected.is_none() && tracks.values().map(Vec::len).sum::<usize>() > 240;
                for (&j, track) in tracks {
                    if selected.is_some_and(|q| q != j) {
                        continue;
                    }
                    if many {
                        let joint = &self.joints[j].name;
                        let ends = [0, track.len() - 1].map(|i| track[i].t);
                        lines.push(format!(
                            "{joint} {} keys {}..{} s, keys {name} {joint} lists them",
                            track.len(),
                            ends[0],
                            ends[1]
                        ));
                        continue;
                    }
                    // Baked motion has a key in every frame.
                    let step = if track.len() > 64 {
                        track.len().div_ceil(24)
                    } else {
                        1
                    };
                    if step > 1 {
                        lines.push(format!("one in {step} of {} keys", track.len()));
                    }
                    for k in track.iter().step_by(step) {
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
        let d = joint.origin - joint.parent.map_or(Vec3::ZERO, |p| self.joints[p].origin);
        if self.kin.oriented {
            joint
                .parent
                .map_or(d, |p| self.joints[p].frame.conjugate() * d)
        } else {
            d
        }
    }
    fn rest_rotation(&self, j: usize) -> Quat {
        let joint = &self.joints[j];
        joint.parent.map_or(joint.frame, |p| {
            (self.joints[p].frame.conjugate() * joint.frame).normalize()
        })
    }
    pub(crate) fn compute_transforms(&self, clip: &str, t: f32) -> Res<Vec<Mat4>> {
        self.transforms(self.clip(clip)?, t)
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
            let rot = if self.kin.oriented {
                (self.rest_rotation(i) * rot).normalize()
            } else {
                rot
            };
            let parent = joint.parent.map_or(Mat4::IDENTITY, |p| {
                debug_assert!(p < i);
                transforms[p]
            });
            transforms.push(parent * Mat4::from_rotation_translation(rot, self.delta(i) + offset))
        }
        for (joint, world) in self.joints.iter().zip(&mut transforms) {
            if self.kin.oriented {
                *world *= Mat4::from_quat(joint.frame.conjugate());
            }
            *world *= Mat4::from_translation(-joint.origin)
        }
        transforms
    }

    /// Joints and shares of every vertex of a bound part.
    pub(crate) fn weights_of(&self, id: &str, draw: &Draw) -> Option<Vec<([u8; 4], [f32; 4])>> {
        Some(match self.bindings.get(id)? {
            Binding::Rigid(j) => {
                let one = ([*j as u8, 0, 0, 0], [1., 0., 0., 0.]);
                vec![one; draw.mesh.positions.len()]
            }
            smooth => {
                let all = self.paint(draw, smooth);
                all.iter().map(|w| (w.ids, w.values)).collect()
            }
        })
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
        let source = Arc::downgrade(&draw.mesh);
        let source_ptr = Weak::as_ptr(&source);
        {
            let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(pos) = guard.iter().position(|entry| {
                entry.mesh.strong_count() > 0
                    && std::ptr::eq(Weak::as_ptr(&entry.mesh), source_ptr)
                    && Arc::ptr_eq(&entry.rest, &self.rest)
                    && entry.matrix == draw.matrix
            }) {
                let last = guard.len() - 1;
                if pos != last {
                    let item = guard.remove(pos);
                    guard.push(item);
                }
                return guard[last].weights.clone();
            }
        }
        let mut segments = vec![Vec::new(); self.joints.len()];
        for joint in &self.joints {
            if !joint.control
                && let Some(p) = joint.parent
            {
                let d = joint.origin - self.joints[p].origin;
                if d.length_squared() > 1e-18 {
                    segments[p].push((d, 1. / d.length_squared()))
                }
            }
        }
        let inv = 0.5 / (*radius * *radius);
        let compute = |p: &[f32; 3]| -> Weights {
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
                    d2 = d2.min((v - s * *dir).length_squared());
                }
                if !d2.is_finite() || d2 >= nearest[3].0 {
                    continue;
                }
                let k = nearest.partition_point(|e| e.0 <= d2);
                if k < 4 {
                    nearest.copy_within(k..3, k + 1);
                    nearest[k] = (d2, id as u8);
                }
            }
            if !nearest[0].0.is_finite() {
                return Weights {
                    ids: [joints[0] as u8, 0, 0, 0],
                    values: [1., 0., 0., 0.],
                };
            }
            let raw = nearest.map(|(d, _)| {
                if d.is_finite() {
                    ((nearest[0].0 - d) * inv).exp()
                } else {
                    0.
                }
            });
            let total = raw.iter().sum::<f32>();
            let values = if total > 0. && total.is_finite() {
                raw.map(|w| w / total)
            } else {
                [1., 0., 0., 0.]
            };
            let ids = [0, 1, 2, 3].map(|i| if values[i] == 0. { 0 } else { nearest[i].1 });
            Weights { ids, values }
        };
        let weights: Arc<[Weights]> = if draw.mesh.positions.len() >= 4096 {
            use rayon::prelude::*;
            draw.mesh
                .positions
                .par_iter()
                .map(compute)
                .collect::<Vec<_>>()
                .into()
        } else {
            draw.mesh
                .positions
                .iter()
                .map(compute)
                .collect::<Vec<_>>()
                .into()
        };
        let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
        guard.retain(|c| c.mesh.strong_count() > 0 && Arc::ptr_eq(&c.rest, &self.rest));
        if let Some(existing) = guard.iter().find(|entry| {
            std::ptr::eq(Weak::as_ptr(&entry.mesh), source_ptr) && entry.matrix == draw.matrix
        }) {
            return existing.weights.clone();
        }
        if guard.len() >= PAINT_CACHE_LIMIT {
            guard.remove(0);
        }
        guard.push(Cache {
            rest: self.rest.clone(),
            mesh: source,
            matrix: draw.matrix,
            weights: weights.clone(),
        });
        weights
    }
    pub fn pose(&self, items: &[(String, Draw)], clip: &str, t: f32) -> Res<Vec<(String, Draw)>> {
        let clip = self.clip(clip)?;
        if !t.is_finite() || t < 0. {
            return Err("pose time must be finite and nonnegative".into());
        }
        let time = if clip.looping {
            t % clip.seconds
        } else {
            t.min(clip.seconds)
        };
        self.pose_frame(items, clip, time)
    }
    pub(crate) fn pose_exact(
        &self,
        items: &[(String, Draw)],
        name: &str,
        t: f32,
    ) -> Res<Vec<(String, Draw)>> {
        let c = self.clip(name)?;
        if !(0. ..=c.seconds).contains(&t) {
            return Err("expected pose time within clip duration".into());
        }
        self.pose_frame(items, c, t)
    }
    /// Per-render-vertex maps from local rest coordinates to the exact posed
    /// world frame. Includes the terminal key even on a looping action.
    pub(crate) fn surface_matrices(
        &self,
        id: &str,
        d: &Draw,
        clip: &str,
        t: f32,
    ) -> Res<Vec<Mat4>> {
        let c = self.clip(clip)?;
        if !(0.0..=c.seconds).contains(&t) {
            return Err("pose time outside clip".into());
        }
        let transforms = self.transforms_at(c, t);
        let b = self.bindings.get(id).ok_or("expected a bound surface")?;
        if let Binding::Rigid(i) = b {
            return Ok(vec![transforms[*i] * d.matrix; d.mesh.positions.len()]);
        }
        let eval = self.deformation_eval(id, &transforms, c, t);
        let masks = eval
            .is_some()
            .then(|| self.corrective_masks(id, d))
            .flatten();
        Ok(self
            .paint(d, b)
            .iter()
            .enumerate()
            .map(|(i, w)| {
                let mask = masks.as_ref().map_or(0, |m| m[i]);
                skin_matrix(&transforms, w, eval.as_ref(), mask) * d.matrix
            })
            .collect())
    }
    fn pose_frame(
        &self,
        items: &[(String, Draw)],
        clip: &Clip,
        t: f32,
    ) -> Res<Vec<(String, Draw)>> {
        let transforms = self.transforms_at(clip, t);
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
                        let eval = self.deformation_eval(id, &transforms, clip, t);
                        let masks = eval
                            .is_some()
                            .then(|| self.corrective_masks(id, draw))
                            .flatten();
                        for (i, ((p, n), w)) in mesh
                            .positions
                            .iter_mut()
                            .zip(&mut mesh.normals)
                            .zip(weights.iter())
                            .enumerate()
                        {
                            let mask = masks.as_ref().map_or(0, |m| m[i]);
                            let sum = skin_matrix(&transforms, w, eval.as_ref(), mask);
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
        let portable = self.portable_rig(items, sources, &selected)?;
        let skin = portable.as_ref().unwrap_or(self);
        let wheel = skin.wheel_export(&selected)?;
        let baked = wheel.as_ref().unwrap_or(skin);
        let stripped = baked.export_skeleton(items, sources, &selected)?;
        stripped
            .as_ref()
            .unwrap_or(baked)
            .write_glb(items, sources, selected, panels, skin)
    }
    fn write_glb(
        &self,
        items: &[(String, Draw)],
        sources: &[String],
        selected: Vec<String>,
        panels: &[crate::exchange::Panel],
        skin: &Rig,
    ) -> Res<Vec<u8>> {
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
        // Explicitly oriented skeletons carry the Z-up to Y-up basis change
        // only on the root. This preserves authored joint-local XYZ axes in
        // round-trip importers. Legacy rigs retain their original encoding.
        let basis = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
        let export_offset = |j: usize, v: Vec3| {
            if self.kin.oriented && j != 0 {
                v.to_array()
            } else {
                y_up(v).to_array()
            }
        };
        let export_rotation = |j: usize, q: Quat| {
            if self.kin.oriented {
                let local = self.rest_rotation(j) * q;
                (if j == 0 { basis * local } else { local }).normalize()
            } else {
                Quat::from_xyzw(q.x, q.z, -q.y, q.w)
            }
        };
        let nodes = out.root["nodes"].as_array_mut().unwrap();
        for (i, joint) in self.joints.iter().enumerate() {
            let mut node = json!({"name":joint.name,"translation":export_offset(i,self.delta(i))});
            if self.kin.oriented {
                node["rotation"] = json!(export_rotation(i, Quat::IDENTITY).to_array());
            }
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
            self.joints.iter().map(|j| {
                let t = Mat4::from_translation(-y_up(j.origin));
                if self.kin.oriented {
                    let q = (basis * j.frame).normalize().conjugate();
                    (Mat4::from_quat(q) * t).to_cols_array()
                } else {
                    t.to_cols_array()
                }
            }),
        )?;
        out.root["skins"] = json!([{"name":"JoltCADRig","skeleton":start,"joints":(start..start+self.joints.len()).collect::<Vec<_>>(),"inverseBindMatrices":matrices}]);
        for (i, ((_, draw), source)) in items.iter().zip(sources).enumerate() {
            let Some(binding) = self.bindings.get(source) else {
                continue;
            };
            let count = draw.mesh.positions.len();
            let begin = out.bin.len();
            let (joints, weights) = match binding {
                Binding::Rigid(j) => {
                    let mapped = match &self.kin.export_map {
                        Some(map) => {
                            let id = map[*j] as u8;
                            if id == 0 {
                                return Err("weighted joint omitted from export".into());
                            }
                            id
                        }
                        None => *j as u8,
                    };
                    let ids = [mapped, 0, 0, 0];
                    out.bin
                        .try_reserve(count * 4)
                        .map_err(|_| "insufficient GLB memory")?;
                    for _ in 0..count {
                        out.bin.extend_from_slice(&ids);
                    }
                    let joints = out.accessor(begin, "VEC4", 5121, count, true);
                    let weights =
                        out.floats("VEC4", true, std::iter::repeat_n([1., 0., 0., 0.], count))?;
                    (joints, weights)
                }
                Binding::Smooth { .. } => {
                    let weights = skin.paint(draw, binding);
                    out.bin
                        .try_reserve(weights.len() * 4)
                        .map_err(|_| "insufficient GLB memory")?;
                    for w in weights.iter() {
                        w.validate(&skin.joints)
                            .map_err(|e| format!("{source}: {e}"))?;
                        if let Some(map) = &self.kin.export_map {
                            let ids = w.ids.map(|j| map[j as usize] as u8);
                            if ids.iter().zip(w.values).any(|(&j, v)| j == 0 && v > 0.) {
                                return Err("weighted joint omitted from export".into());
                            }
                            out.bin.extend_from_slice(&ids)
                        } else {
                            out.bin.extend_from_slice(&w.ids)
                        }
                    }
                    let joints = out.accessor(begin, "VEC4", 5121, weights.len(), true);
                    let weights = out.floats("VEC4", true, weights.iter().map(|w| w.values))?;
                    (joints, weights)
                }
            };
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
        let mut remaining = 1_048_576usize;
        for name in &selected {
            crate::operation::checkpoint()?;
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
                if let Some(rate) = self.delivery_fps {
                    crate::operation::checkpoint()?;
                    if keys.windows(2).any(|k| k[0].rot != k[1].rot) {
                        let ticks = (clip.seconds as f64 * rate as f64).ceil() as usize;
                        if ticks > 65535 || ticks > remaining {
                            return Err("delivery sample budget exceeded, reduce fps".into());
                        }
                        for i in 1..ticks {
                            let t = i as f32 / rate as f32;
                            if t < clip.seconds {
                                let (rot, offset) = clip.sample(j, t);
                                keys.push(Key { t, rot, offset });
                            }
                        }
                        // Stable order preserves the user's key at an exact
                        // coincidence, including off-grid starts and holds.
                        keys.sort_by(|a, b| a.t.total_cmp(&b.t));
                        keys.dedup_by(|a, b| a.t == b.t);
                    }
                    if keys.len() > 65_536 || keys.len() > remaining {
                        return Err(
                            "delivery sample budget exceeded, reduce fps or select fewer clips"
                                .into(),
                        );
                    }
                    remaining -= keys.len();
                }
                let times: Vec<_> = keys.iter().map(|k| f32_key(k.t)).collect();
                let input = if let Some(&i) = time_cache.get(&times) {
                    i
                } else {
                    let i = out.floats("SCALAR", false, keys.iter().map(|k| [canon_zero(k.t)]))?;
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
                // Choose signs in the authored frame to preserve legacy ties
                // at 180 degrees. A fixed change of basis preserves the dot.
                let mut prev = Quat::IDENTITY;
                let rotations = keys.iter().map(|key| {
                    let q = key.rot;
                    let q = if q.dot(prev) < 0. { -q } else { q };
                    prev = q;
                    export_rotation(j, q).to_array()
                });
                add("rotation", out.floats("VEC4", false, rotations)?);
                if has_translation {
                    add(
                        "translation",
                        out.floats(
                            "VEC3",
                            false,
                            keys.iter()
                                .map(|k| export_offset(j, self.delta(j) + k.offset)),
                        )?,
                    );
                }
            }
            let mut extras = json!({"loop":clip.looping});
            if let Some(markers) = self.kin.events.get(name)
                && !markers.is_empty()
            {
                extras["markers"] = json!(markers);
            }
            animations
                .push(json!({"name":name,"channels":channels,"samplers":samplers,"extras":extras}))
        }
        if !animations.is_empty() {
            out.root["animations"] = Value::Array(animations)
        }
        out.finish()
    }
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
pub(crate) struct Binary {
    pub(crate) root: Value,
    pub(crate) bin: Vec<u8>,
}
impl Binary {
    pub(crate) fn from_static(mut bytes: Vec<u8>) -> Res<Self> {
        if bytes.len() < 28 || &bytes[..4] != b"glTF" || &bytes[16..20] != b"JSON" {
            return Err("expected a JoltCAD GLB with JSON and BIN chunks".into());
        }
        let len = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
        if len > bytes.len() - 28 || &bytes[24 + len..28 + len] != b"BIN\0" {
            return Err("invalid JoltCAD GLB chunk layout".into());
        }
        let root: Value =
            serde_json::from_slice(&bytes[20..20 + len]).map_err(|e| e.to_string())?;
        if !root["bufferViews"].is_array()
            || !root["accessors"].is_array()
            || !root["buffers"][0].is_object()
        {
            return Err("missing GLB buffer metadata".into());
        }
        bytes.drain(..28 + len);
        Ok(Self { root, bin: bytes })
    }
    pub(crate) fn accessor(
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
    pub(crate) fn floats<const N: usize>(
        &mut self,
        ty: &str,
        attribute: bool,
        values: impl Iterator<Item = [f32; N]>,
    ) -> Res<usize> {
        self.bin.resize(self.bin.len().next_multiple_of(4), 0);
        let start = self.bin.len();
        let hint = values.size_hint().0;
        if hint > 0 {
            let _ = self.bin.try_reserve(hint.saturating_mul(4 * N));
        }
        for v in values {
            if v.iter().any(|x| !x.is_finite()) {
                return Err("non-finite skin attribute".into());
            }
            let bytes = v.map(f32::to_le_bytes);
            self.bin.extend_from_slice(bytes.as_flattened());
        }
        Ok(self.accessor(
            start,
            ty,
            5126,
            (self.bin.len() - start) / (4 * N),
            attribute,
        ))
    }
    pub(crate) fn finish(mut self) -> Res<Vec<u8>> {
        self.bin.resize(self.bin.len().next_multiple_of(4), 0);
        self.root["buffers"][0]["byteLength"] = json!(self.bin.len());
        let header = serde_json::to_vec(&self.root).map_err(|e| e.to_string())?;
        crate::exchange::pack_glb(header, self.bin)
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
        for ((id, rest), (_, posed)) in items.iter().zip(self.pose_exact(items, clip, t)?) {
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

impl Rig {
    pub(crate) fn detach_changed(&mut self, old: &Self, changed: impl Fn(&str) -> bool) {
        for (id, bind) in &mut self.bindings {
            if let Binding::Smooth { cache, .. } = bind
                && let Some(Binding::Smooth { cache: prior, .. }) = old.bindings.get(id)
                && Arc::ptr_eq(cache, prior)
                && changed(id)
            {
                *cache = Arc::default();
            }
        }
    }
    pub(crate) fn history_cost(&self, next: &Self) -> usize {
        let mut total =
            self.joints.len() * 192 + self.bindings.len() * 192 + self.clips.len() * 128;
        for (id, bind) in &self.bindings {
            if let Binding::Smooth {
                pins,
                cache,
                joints,
                ..
            } = bind
            {
                let other = next.bindings.get(id);
                if !matches!(other,Some(Binding::Smooth{pins:p,..}) if Arc::ptr_eq(p,pins)) {
                    total += pins.len() * 64;
                }
                if !matches!(other,Some(Binding::Smooth{cache:c,..}) if Arc::ptr_eq(c,cache)) {
                    total += joints.len() * 8;
                    for c in cache.lock().unwrap_or_else(|e| e.into_inner()).iter() {
                        if c.mesh.strong_count() > 0 {
                            total += std::mem::size_of_val(&*c.weights);
                        }
                    }
                }
            }
        }
        for (id, clip) in &self.clips {
            if !next.clips.get(id).is_some_and(|c| Arc::ptr_eq(c, clip)) {
                total += clip
                    .tracks
                    .values()
                    .map(|v| 96 + v.capacity() * size_of::<Key>())
                    .sum::<usize>();
            }
        }
        total += self
            .packs
            .values()
            .map(|v| 128 + v.len() * 96)
            .sum::<usize>();
        if !Arc::ptr_eq(&self.kin, &next.kin) {
            total += self.kin.history_cost(&next.kin);
        }
        total
    }
}

#[cfg(test)]
mod binding_cache_tests {
    use super::*;
    use crate::Scene;
    use std::path::Path;

    fn edit(s: &Scene, code: &str) -> Scene {
        s.batch(code, Path::new("."))
            .unwrap_or_else(|e| panic!("{code}: {e}"))
            .0
            .unwrap()
    }
    fn weights(s: &Scene) -> Arc<[Weights]> {
        let d = s.selected("part").unwrap().pop().unwrap().1;
        let rig = s.rig();
        rig.paint(&d, &rig.bindings["part"])
    }
    #[test]
    fn binding_cache_is_shared_only_for_unchanged_inputs() {
        let source = "mat steel 777777;box part .6 .4 2 :steel;joint RootNode - 0 0 0;joint root RootNode 0 0 -1;joint tip root 0 0 1;skin part .3 root tip;clip wave 1;key wave tip .8 25 0 0";
        let a = edit(&Scene::default(), source);
        let original = weights(&a);
        for update in [
            "mat steel 00CCAA",
            "finish steel coat=.7",
            "key wave tip .3 15 0 0",
            "pose wave .4",
            "box extra .1 .1 .1",
        ] {
            let b = edit(&a, update);
            assert!(Arc::ptr_eq(&weights(&b), &original), "{update}");
        }
        for update in [
            "move part .1 0 0",
            "reshape part box .6 .4 1.8",
            "region cap part z max;pin cap root=1",
            "joint tip2 tip 0 .4 1.4",
            "jointframe tip 0,1,0 0,0,1 0 0,0,.8",
            "skin part .1 root tip",
        ] {
            let b = edit(&a, update);
            assert!(!Arc::ptr_eq(&weights(&b), &original), "{update}");
            let fresh = edit(&Scene::default(), &format!("{source};{update}"));
            assert_eq!(
                b.glb(Some("wave")).unwrap(),
                fresh.glb(Some("wave")).unwrap(),
                "{update}"
            );
            assert!(
                Arc::ptr_eq(&original, &weights(&a)),
                "prior checkpoint lost {update}"
            );
        }
    }

    #[test]
    fn lru_paint_cache_and_core_rig_regression_guards() {
        let source = "box part .6 .4 2;joint Root - 0 0 0;joint A Root 0 0 -.5;joint B A 0 0 .5;controller Ctrl Root 0 1 0;skin part .3 A B;clip loop1 1 loop;key loop1 A 0 0 0 0;key loop1 B 0 0 0 0;key loop1 B 1 0 0 0 0 0 .5";
        let s = edit(&Scene::default(), source);
        let rig = s.rig();
        assert_eq!(rig.deform_joint("A").unwrap(), 1);
        assert!(rig.deform_joint("Root").is_err());
        assert!(rig.deform_joint("Ctrl").is_err());
        assert!(rig.deform_joint("Missing").is_err());

        // Multi-mesh LRU cache: alternating two split meshes must not thrash.
        let d1 = s.selected("part").unwrap().pop().unwrap().1;
        let mut d2 = d1.clone();
        d2.mesh = Arc::new((*d1.mesh).clone());
        let w1 = rig.paint(&d1, &rig.bindings["part"]);
        let w2 = rig.paint(&d2, &rig.bindings["part"]);
        assert!(Arc::ptr_eq(&rig.paint(&d1, &rig.bindings["part"]), &w1));
        assert!(Arc::ptr_eq(&rig.paint(&d2, &rig.bindings["part"]), &w2));

        // Rig::strain at t == duration on a looping clip must evaluate t == 1, not wrap to 0.
        let report = rig.strain(&s.draws(), "loop1", "1", &[]).unwrap();
        let pct: f32 = report
            .strip_prefix("strain=")
            .unwrap()
            .split('%')
            .next()
            .unwrap()
            .parse()
            .unwrap();
        assert!(pct > 10., "expected terminal pose strain, got {report}");

        // Negative zero timestamp is canonicalized to +0.0.
        let nz = edit(&s, "key loop1 A -0.0 0 0 0");
        assert_eq!(nz.rig().clip("loop1").unwrap().tracks[&1][0].t.to_bits(), 0);
        nz.glb(Some("loop1")).unwrap();
    }
}

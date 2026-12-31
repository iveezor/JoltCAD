//! Attach in the host's rest coordinates. Recompute from the original command
//! on every pose, never from the preceding frame or a decomposed Euler angle.
use super::*;
use glam::Mat3;
use std::sync::{Mutex, Weak};

// Scene edits and pose sampling usually change transforms alone. Cache a
// socket mesh's local box across frames without keeping old mesh data live.
// A Weak identity also invalidates on Arc::make_mut, including pointer reuse.
#[derive(Clone)]
struct SocketBox {
    mesh: Weak<Mesh>,
    bounds: (Vec3, Vec3),
}

// Keep Debug independent of lazy cache population so inspection lock
// fingerprints stay stable across renders.
#[derive(Clone, Default)]
struct SocketCache(Arc<Mutex<Option<SocketBox>>>);

impl std::fmt::Debug for SocketCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SocketCache")
    }
}

#[derive(Clone, Debug)]
enum Anchor {
    Object,
    Socket(String, SocketCache),
    Surface {
        face: usize,
        vertices: [u32; 3],
        count: usize,
        u: f32,
        v: f32,
    },
    Bone,
}

#[derive(Clone, Debug)]
pub(super) struct Binding {
    host: String,
    anchor: Anchor,
    reference: Option<Mat4>,
}

impl Scene {
    /// The part an effect is fixed to.
    pub(crate) fn fx_host(&self, id: &str) -> Option<&str> {
        let binding = self.lighting.layers.get(id)?.binding.as_deref()?;
        Some(&binding.host)
    }
    pub(crate) fn has_surface_fx_on(&self, id: &str) -> bool {
        self.lighting.layers.values().any(|layer| {
            layer
                .binding
                .as_deref()
                .is_some_and(|b| b.host == id && matches!(b.anchor, Anchor::Surface { .. }))
        })
    }

    pub(crate) fn fx_moving_anchors(&self) -> bool {
        self.lighting.layers.iter().any(|(name, layer)| {
            self.effects.items.contains_key(name)
                && layer
                    .binding
                    .as_deref()
                    .is_some_and(|b| b.joint(self).is_some() || b.smooth(self))
        })
    }
}

impl Binding {
    pub(super) fn parse(scene: &Scene, args: &[&str]) -> Res<Self> {
        let (args, keep) = match args {
            [rest @ .., "keep"] => (rest, true),
            _ => (args, false),
        };
        let (host, anchor) =
            match args {
                ["object", host] => (*host, Anchor::Object),
                ["bone", host] => (*host, Anchor::Bone),
                ["socket", host, socket] => {
                    id(socket)?;
                    (
                        *host,
                        Anchor::Socket((*socket).into(), SocketCache::default()),
                    )
                }
                ["surface", host, face, u, v] => {
                    let face = face
                        .parse::<usize>()
                        .map_err(|_| "expected triangle number")?;
                    let mesh = &scene.get(host)?.mesh;
                    let vertices = *mesh
                        .indices
                        .as_chunks::<3>()
                        .0
                        .get(face)
                        .ok_or("surface triangle out of range")?;
                    let (u, v) = (scalar(u)?, scalar(v)?);
                    if u < 0. || v < 0. || u + v > 1. {
                        return Err("need 0 <= u, v and u + v <= 1".into());
                    }
                    (
                        *host,
                        Anchor::Surface {
                            face,
                            vertices,
                            count: mesh.indices.len(),
                            u,
                            v,
                        },
                    )
                }
                _ => return Err(
                    "fxbind S object ID | socket ID NAME | surface ID TRI U V | bone JOINT [keep]"
                        .into(),
                ),
            };
        id(host)?;
        let mut result = Self {
            host: host.into(),
            anchor,
            reference: None,
        };
        let rest = Pose::new(scene, None).matrix(&result)?;
        if keep {
            result.reference = Some(rest.inverse());
        }
        Ok(result)
    }

    pub(super) fn label(&self) -> String {
        let h = &self.host;
        let label = match &self.anchor {
            Anchor::Object => format!("object {h}"),
            Anchor::Socket(s, _) => format!("socket {h} {s}"),
            Anchor::Surface { face, u, v, .. } => format!("surface {h} {face} {u} {v}"),
            Anchor::Bone => format!("bone {h}"),
        };
        if self.reference.is_some() {
            format!("{label} keep")
        } else {
            label
        }
    }

    pub(super) fn joint<'a>(&'a self, scene: &'a Scene) -> Option<&'a str> {
        if matches!(self.anchor, Anchor::Bone) {
            Some(&self.host)
        } else {
            scene.rig.fx_rigid_joint(&self.host)
        }
    }

    pub(super) fn object(&self) -> Option<&str> {
        (!matches!(self.anchor, Anchor::Bone)).then_some(&self.host)
    }

    pub(super) fn smooth(&self, scene: &Scene) -> bool {
        self.object().is_some_and(|name| {
            scene.rig.is_bound(name) && scene.rig.fx_rigid_joint(name).is_none()
        })
    }
}

pub(super) struct Pose<'a> {
    scene: &'a Scene,
    playback: Option<(&'a str, f32)>,
    joints: BTreeMap<String, Mat4>,
    rest: BTreeMap<String, Mat4>,
    posed: HashMap<String, Draw>,
    bounds: HashMap<*const Mesh, (Vec3, Vec3)>,
}

impl<'a> Pose<'a> {
    pub(super) fn new(scene: &'a Scene, playback: Option<(&'a str, f32)>) -> Self {
        Self::with_rest(scene, playback, BTreeMap::new())
    }

    pub(super) fn with_rest(
        scene: &'a Scene,
        playback: Option<(&'a str, f32)>,
        rest: BTreeMap<String, Mat4>,
    ) -> Self {
        Self {
            scene,
            playback,
            joints: BTreeMap::new(),
            rest,
            posed: Default::default(),
            bounds: Default::default(),
        }
    }

    pub(super) fn matrix(&mut self, binding: &Binding) -> Res<Mat4> {
        let name = binding.host.as_str();
        if self.joints.is_empty()
            && (matches!(binding.anchor, Anchor::Bone)
                || self.playback.is_some() && binding.joint(self.scene).is_some())
        {
            self.joints = self
                .scene
                .rig
                .fx_joints(self.playback)?
                .into_iter()
                .collect();
            if self.playback.is_some() && self.rest.is_empty() {
                self.rest = self.scene.rig.fx_joints(None)?.into_iter().collect();
            }
        }
        let mut m = if matches!(binding.anchor, Anchor::Bone) {
            *self
                .joints
                .get(name)
                .ok_or_else(|| format!("missing FX bone {name}"))?
        } else {
            let obj = self
                .scene
                .get(name)
                .map_err(|_| format!("effect follows {name}, use fxunbind first"))?;
            if binding.smooth(self.scene) && !matches!(binding.anchor, Anchor::Surface { .. }) {
                return Err(format!(
                    "{name} is smoothly skinned, use fxbind S surface or bone"
                ));
            }
            let mut world =
                Mat4::from_scale_rotation_translation(obj.scale, obj.rotation, obj.position);
            if let Some(clip) = self.playback {
                if let Some(bone) = binding.joint(self.scene) {
                    let now = self.joints.get(bone).ok_or("missing joint")?;
                    let rest = self.rest.get(bone).ok_or("missing rest joint")?;
                    world = *now * rest.inverse() * world;
                } else if binding.smooth(self.scene) && !self.posed.contains_key(name) {
                    let host = [(name.to_owned(), obj.draw(self.scene))];
                    let (_, posed) = self
                        .scene
                        .rig
                        .pose(&host, clip.0, clip.1)?
                        .pop()
                        .ok_or("missing posed surface")?;
                    self.posed.insert(name.to_owned(), posed);
                }
            }
            match &binding.anchor {
                Anchor::Object => world,
                Anchor::Socket(key, cache) => {
                    let socket = obj
                        .sockets
                        .get(key)
                        .ok_or_else(|| format!("missing socket {name}.{key}"))?;
                    let ptr = Arc::as_ptr(&obj.mesh);
                    let &(lo, hi) = &*self.bounds.entry(ptr).or_insert_with(|| {
                        let mut slot = cache.0.lock().unwrap_or_else(|e| e.into_inner());
                        if let Some(cached) = slot.as_ref()
                            && cached.mesh.strong_count() > 0
                            && cached.mesh.as_ptr() == ptr
                        {
                            return cached.bounds;
                        }
                        let bounds = obj.mesh.bounds(None).unwrap_or((
                            Vec3::splat(f32::INFINITY),
                            Vec3::splat(f32::NEG_INFINITY),
                        ));
                        *slot = Some(SocketBox {
                            mesh: Arc::downgrade(&obj.mesh),
                            bounds,
                        });
                        bounds
                    });
                    world * Mat4::from_translation(lo + (hi - lo) * socket.fraction)
                }
                Anchor::Surface {
                    face,
                    vertices,
                    count,
                    u,
                    v,
                } => {
                    if obj.mesh.indices.len() != *count
                        || obj.mesh.indices.as_chunks::<3>().0.get(*face) != Some(vertices)
                    {
                        return Err(format!(
                            "FX surface {name} triangle {face} changed, use fxunbind before remeshing"
                        ));
                    }
                    // Skinning may swap winding on reflected objects. Follow
                    // the saved vertex identities, not swapped face columns.
                    let point = |i: u32| -> Res<Vec3> {
                        let (mesh, matrix) = self
                            .posed
                            .get(name)
                            .map_or((&obj.mesh, world), |d| (&d.mesh, d.matrix));
                        let p = *mesh
                            .positions
                            .get(i as usize)
                            .ok_or("missing surface vertex")?;
                        Ok(matrix.transform_point3(Vec3::from(p)))
                    };
                    let [a, b, c] = vertices.map(point);
                    let (a, b, c) = (a?, b?, c?);
                    let x = (b - a).try_normalize().ok_or("collapsed FX surface edge")?;
                    let z = x
                        .cross(c - a)
                        .try_normalize()
                        .ok_or("collapsed FX surface triangle")?
                        * world.determinant().signum();
                    let p = a + (b - a) * *u + (c - a) * *v;
                    Mat4::from_cols(
                        x.extend(0.),
                        z.cross(x).extend(0.),
                        z.extend(0.),
                        p.extend(1.),
                    )
                }
                Anchor::Bone => unreachable!(),
            }
        };
        if let Some(reference) = binding.reference {
            m *= reference;
        }
        if !m.is_finite() || m.determinant() == 0. || !m.inverse().is_finite() {
            return Err(format!("invalid FX anchor matrix for {name}"));
        }
        Ok(m)
    }

    pub(super) fn sample(&mut self, name: &str, fx: &Effect) -> Res<(Effect, Style)> {
        let layer = self.scene.lighting.layers.get(name);
        let mut style = layer.map_or_else(Style::default, |l| l.style);
        let mut result = fx.clone();
        if let Some(binding) = layer.and_then(|l| l.binding.as_deref()) {
            let m = self.matrix(binding)?;
            style.attached = true;
            style.axes = Mat3::from_mat4(m);
            if style
                .axes
                .to_cols_array()
                .into_iter()
                .chain(style.axes.inverse().to_cols_array())
                .any(|n| !n.is_finite() || n.abs() > 1e6)
            {
                return Err(format!("{name} attachment scale exceeds 1e-6..1e6"));
            }
            let point = |p: Vec3| -> Res<Vec3> {
                let p = m.transform_point3(p);
                if !p.is_finite() || p.abs().max_element() > 1e6 {
                    return Err(format!("attached effect {name} exceeds ±1e6 m"));
                }
                Ok(p)
            };
            match &mut result {
                Effect::Beam { from, to, .. } => {
                    style.beam_span = Some(*to - *from);
                    *from = point(*from)?;
                    *to = point(*to)?;
                    if from.distance(*to) < 0.001 {
                        return Err(format!("{name} attached beam collapses below 1 mm"));
                    }
                }
                Effect::Light { position, .. }
                | Effect::Particles { position, .. }
                | Effect::Hologram { position, .. }
                | Effect::Wave { position, .. } => {
                    *position = point(*position)?;
                }
                Effect::Panel { .. } => return Err("panels already follow their target".into()),
            }
        }
        Ok((result, style))
    }
}

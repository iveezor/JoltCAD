//! Groups are appended in source order. Hash tables only locate an existing
//! candidate and are never iterated to decide output order.
use super::*;
use input::{index, list, optional_list};

pub(super) struct Part {
    pub node: usize,
    pub mesh: usize,
    pub skin: Option<usize>,
    pub triangles: usize,
    pub name: String,
    pub matrix: Mat4,
    pub trs: Option<Trs>,
    pub cell: Option<[i64; 3]>,
    pub locked: Option<&'static str>,
}
impl Part {
    pub fn joint_name<'a>(&self, doc: &'a Doc<'_>) -> Option<&'a str> {
        let primitives = &doc.meshes[self.mesh];
        let joint = primitives.first()?.rigid?;
        if primitives.iter().any(|p| p.rigid != Some(joint)) {
            return None;
        }
        let node = doc.root["skins"][self.skin?]["joints"][joint].as_u64()? as usize;
        doc.root["nodes"][node]["name"].as_str()
    }
}
fn array<const N: usize>(v: &Value) -> Res<[f32; N]> {
    let values = v
        .as_array()
        .filter(|v| v.len() == N)
        .ok_or("invalid GLB transform")?;
    let mut result = [0.; N];
    for (field, value) in result.iter_mut().zip(values) {
        *field = value
            .as_f64()
            .map(|v| v as f32)
            .filter(|v| v.is_finite())
            .ok_or("expected finite node transform")?;
    }
    Ok(result)
}
impl Trs {
    fn matrix(self) -> Mat4 {
        Mat4::from_scale_rotation_translation(
            self.scale.into(),
            Quat::from_array(self.rotation),
            self.translation.into(),
        )
    }
    fn exact(self, matrix: Mat4) -> bool {
        let q = Quat::from_array(self.rotation);
        self.scale.iter().all(|&s| s.is_finite() && s > 0.)
            && (q.length_squared() - 1.).abs() < 1e-6
            && self.matrix() == matrix
    }
}
fn transform(node: &Value, authored: Option<&Trs>) -> Res<(Mat4, Option<Trs>)> {
    let matrix = if let Some(m) = node.get("matrix") {
        if ["translation", "rotation", "scale"]
            .iter()
            .any(|k| node.get(*k).is_some())
        {
            return Err("matrix and TRS are mutually exclusive".into());
        }
        Mat4::from_cols_array(&array(m)?)
    } else {
        let trs = Trs {
            translation: node
                .get("translation")
                .map(array)
                .transpose()?
                .unwrap_or([0.; 3]),
            rotation: node
                .get("rotation")
                .map(array)
                .transpose()?
                .unwrap_or([0., 0., 0., 1.]),
            scale: node.get("scale").map(array).transpose()?.unwrap_or([1.; 3]),
        };
        if (Quat::from_array(trs.rotation).length_squared() - 1.).abs() > 1e-5 {
            return Err("invalid node quaternion".into());
        }
        trs.matrix()
    };
    let det = matrix.determinant();
    if !matrix.is_finite()
        || !det.is_finite()
        || det == 0.
        || matrix.transpose().w_axis != glam::Vec4::W
    {
        return Err("expected a nonsingular affine transform".into());
    }
    // Instancing must not change a reflected winding or approximate a local
    // pivot. Prefer the author's TRS in the exported Y-up basis. Decompose
    // only if the reconstructed float matrix is exactly equal.
    let mut candidate = authored.copied().filter(|t| t.exact(matrix));
    if candidate.is_none() && det > 0. {
        let (s, q, t) = matrix.to_scale_rotation_translation();
        let trs = Trs {
            translation: t.to_array(),
            rotation: q.to_array(),
            scale: s.to_array(),
        };
        candidate = Some(trs).filter(|t| t.exact(matrix));
    }
    Ok((matrix, candidate))
}

fn cell(doc: &Doc<'_>, mesh: usize, matrix: Mat4, width: f32) -> Res<[i64; 3]> {
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = -lo;
    for prim in &doc.meshes[mesh] {
        let pos = doc.acc[prim.position];
        for i in 0..pos.count {
            if i.is_multiple_of(32768) {
                operation::checkpoint()?;
            }
            let p = matrix.transform_point3(pos.xyz(i));
            if !p.is_finite() {
                return Err("non-finite rest bounds".into());
            }
            lo = lo.min(p);
            hi = hi.max(p);
        }
    }
    let p = (lo.as_dvec3() + hi.as_dvec3()) * (0.5 / f64::from(width));
    if p.abs().max_element() > (1u64 << 52) as f64 {
        return Err("cell is too small for scene coordinates".into());
    }
    Ok([p.x, -p.z, p.y].map(|v| v.floor() as i64))
}

pub(super) fn parts(doc: &Doc<'_>, opts: &Options) -> Res<Vec<Part>> {
    let root = &doc.root;
    let nodes = list(root, "nodes")?;
    let skins = optional_list(root, "skins")?;
    let mut locked = vec![false; nodes.len()];
    let mut roots = vec![false; nodes.len()];
    for id in list(&root["scenes"][0], "nodes")? {
        let i = index(id, nodes.len())?;
        if roots[i] {
            return Err("duplicate scene root".into());
        }
        roots[i] = true;
    }
    for node in nodes {
        if node.get("extensions").is_some() {
            return Err("unsupported input node extension".into());
        }
        for id in optional_list(node, "children")? {
            locked[index(id, nodes.len())?] = true;
        }
    }
    for skin in skins {
        for j in list(skin, "joints")?.iter().chain(skin.get("skeleton")) {
            locked[index(j, nodes.len())?] = true;
        }
    }
    for anim in optional_list(root, "animations")? {
        for c in list(anim, "channels")? {
            locked[index(&c["target"]["node"], nodes.len())?] = true;
        }
    }
    let mut total = 0;
    let mut names = HashSet::new();
    let mut found = vec![false; opts.keep.len()];
    let mut result = Vec::new();
    for (node, n) in nodes.iter().enumerate() {
        if node.is_multiple_of(256) {
            operation::checkpoint()?;
        }
        let Some(mesh) = n.get("mesh") else { continue };
        let name = n["name"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or("expected named native mesh nodes")?;
        if !names.insert(name) {
            return Err(format!("ambiguous mesh name {name:.128}"));
        }
        let mesh = index(mesh, doc.meshes.len())?;
        let skin = n.get("skin").map(|s| index(s, skins.len())).transpose()?;
        let primitives = &doc.meshes[mesh];
        let mut triangles = 0;
        for p in primitives {
            triangles += p.faces(doc);
            match (skin, p.max_joint) {
                (None, None) => (),
                (Some(s), Some(j)) if j < list(&skins[s], "joints")?.len() => (),
                _ => return Err(format!("{name}: missing skin or invalid joint index")),
            }
        }
        total += triangles;
        if total > MAX_FACES || result.len() >= MAX_PARTS {
            return Err("delivery scene exceeds native limits".into());
        }
        if triangles > opts.limit {
            return Err(format!(
                "{name}: {triangles} triangles exceed limit {}, split the source or increase limit",
                opts.limit
            ));
        }
        let mut keep = opts.protected.contains(name);
        for (selector, hit) in opts.keep.iter().zip(&mut found) {
            if matches(name, selector) {
                *hit = true;
                keep = true;
            }
        }
        let (matrix, trs) = transform(n, opts.transforms.get(name))?;
        let cell = opts.cell.map(|w| cell(doc, mesh, matrix, w)).transpose()?;
        let m = &root["meshes"][mesh];
        let locked = if keep {
            Some("kept")
        } else if locked[node]
            || !roots[node]
            || n.get("children").is_some()
            || n.get("camera").is_some()
        {
            Some("hierarchy_or_animation")
        } else if n.get("extras").is_some()
            || m.get("extras").is_some()
            || m["primitives"][0].get("extras").is_some()
        {
            Some("metadata")
        } else if name.starts_with("panel:") || !primitives[0].opaque {
            Some("layered_surface")
        } else if primitives.len() != 1
            || n.get("weights").is_some()
            || m.get("weights").is_some()
            || m["primitives"][0].get("targets").is_some()
        {
            Some("multi_primitive_or_morph")
        } else {
            None
        };
        result.push(Part {
            node,
            mesh,
            skin,
            name: name.into(),
            triangles,
            matrix,
            trs,
            cell,
            locked,
        });
    }
    for (selector, hit) in opts.keep.iter().zip(found) {
        if !hit {
            return Err(format!(
                "keep selector {selector} did not match an exported node"
            ));
        }
    }
    if result.is_empty() {
        return Err("no geometry to deliver".into());
    }
    Ok(result)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Single,
    Batch,
    Instances,
}
pub(super) struct Group {
    pub kind: Kind,
    pub members: Vec<usize>,
    pub triangles: usize,
}
pub(super) struct Plan {
    pub groups: Vec<Group>,
    pub group_of: Vec<usize>,
    pub draws: usize,
}
#[derive(Hash, Eq, PartialEq)]
struct Key {
    material: usize,
    layout: usize,
    skin: Option<usize>,
    joint: Option<usize>,
    cell: Option<[i64; 3]>,
    matrix: [u32; 16],
    mesh: Option<usize>,
}
impl Plan {
    pub fn new(doc: &Doc<'_>, parts: &[Part], opts: &Options, mode: Mode) -> Res<Self> {
        let mut groups = Vec::<Group>::new();
        let mut group_of = Vec::with_capacity(parts.len());
        let mut buckets = HashMap::<Key, usize>::new();
        let mut uses = vec![0; doc.geometries];
        for p in parts {
            for prim in &doc.meshes[p.mesh] {
                uses[prim.geometry] += 1;
            }
        }
        let mut draws = 0;
        for (i, p) in parts.iter().enumerate() {
            if i.is_multiple_of(512) {
                operation::checkpoint()?;
            }
            let prim = &doc.meshes[p.mesh][0];
            // A material batch never expands a shared geometry definition into
            // separate buffers. The GPU target keeps the definition once too.
            let eligible = p.locked.is_none()
                && match mode {
                    Mode::Edit => false,
                    Mode::Playback => uses[prim.geometry] == 1,
                    Mode::Joint => {
                        p.skin.is_some() && prim.rigid.is_some() && uses[prim.geometry] == 1
                    }
                    Mode::Gpu => p.skin.is_none() && p.trs.is_some(),
                };
            let key = eligible.then(|| Key {
                material: prim.material,
                layout: prim.layout,
                skin: p.skin,
                joint: if mode == Mode::Joint {
                    prim.rigid
                } else {
                    None
                },
                cell: p.cell,
                matrix: if mode == Mode::Gpu {
                    [0; 16]
                } else {
                    p.matrix
                        .to_cols_array()
                        .map(|x| if x == 0. { 0 } else { x.to_bits() })
                },
                mesh: (mode == Mode::Gpu).then_some(prim.geometry),
            });
            let bucket = key
                .as_ref()
                .and_then(|k| buckets.get(k))
                .copied()
                .filter(|&g| {
                    // For instancing the cap is per referenced mesh, not per scene.
                    mode == Mode::Gpu || groups[g].triangles + p.triangles <= opts.limit
                });
            let g = if let Some(g) = bucket {
                groups[g].kind = if mode == Mode::Gpu {
                    Kind::Instances
                } else {
                    Kind::Batch
                };
                g
            } else {
                let g = groups.len();
                if let Some(key) = key {
                    buckets.insert(key, g);
                }
                groups.push(Group {
                    kind: Kind::Single,
                    members: Vec::new(),
                    triangles: 0,
                });
                draws += doc.meshes[p.mesh].len();
                g
            };
            groups[g].members.push(i);
            groups[g].triangles += p.triangles;
            group_of.push(g);
        }
        Ok(Self {
            groups,
            group_of,
            draws,
        })
    }
}

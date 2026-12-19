//! A host is one editable mesh. Split its sorted triangle runs only at the
//! material boundary of the renderer/exporter, and coalesce GLB primitives
//! back into a single node so existing part, bone and animation names survive.
use super::*;
use serde_json::{Value, json};
use std::ops::Range;

fn slice(m: &Arc<Mesh>, range: &Range<usize>) -> (Arc<Mesh>, Range<usize>) {
    if range.len() == m.indices.len() {
        return (m.clone(), 0..m.positions.len());
    }
    let indices = &m.indices[range.clone()];
    let start = *indices.iter().min().unwrap();
    let end = *indices.iter().max().unwrap() as usize + 1;
    let rows = start as usize..end;
    let part = Mesh {
        positions: m.positions[rows.clone()].to_vec(),
        normals: m.normals[rows.clone()].to_vec(),
        uvs: m.uvs[rows.clone()].to_vec(),
        indices: indices.iter().map(|&v| v - start).collect(),
    };
    (Arc::new(part), rows)
}

impl Output {
    // All immutable instances reuse the same compact run allocations in
    // previews, GLB and Studio. An animated pose still slices its own data.
    pub fn run(&self, index: usize) -> (Arc<Mesh>, Range<usize>) {
        if self.slots.len() == 1 {
            return (self.mesh.clone(), 0..self.mesh.positions.len());
        }
        self.display.get_or_init(|| {
            self.slots
                .iter()
                .map(|(_, range)| slice(&self.mesh, range))
                .collect()
        })[index]
            .clone()
    }
}

struct Part<'a> {
    name: String,
    first: usize,
    slot: String,
    sheet: bool,
    faces: &'a [usize],
    tags: &'a [Corner],
}

impl Scene {
    pub(crate) fn has_topology(&self) -> bool {
        active(self)
    }
    pub(crate) fn topology_level(&self, id: &str) -> Option<(usize, bool)> {
        let hidden = self.topology.hidden.contains(id);
        if let Some(m) = model(self, id) {
            return Some((m.export_surface().faces.len(), hidden));
        }
        if hidden {
            self.objects.get(id).map(|o| (o.tris(), true))
        } else {
            None
        }
    }
    pub(crate) fn topology_sheet(&self, id: &str) -> bool {
        model(self, id)
            .is_some_and(|m| m.output.sheet && Arc::ptr_eq(&m.output.mesh, &self.objects[id].mesh))
    }
    /// Match topology_items exactly. Original rows retain object order,
    /// followed by any additional material runs in stable slot order.
    pub(crate) fn topology_draw_ranges(&self) -> Vec<(usize, usize, usize)> {
        let mut rows: Vec<_> = (0..self.objects.len()).map(|i| (i, 0, 0)).collect();
        if self.topology.models.is_empty() {
            return rows;
        }
        for (i, id) in self.objects.keys().enumerate() {
            if self.topology.hidden.contains(id) {
                continue;
            }
            let Some(m) = model(self, id) else {
                continue;
            };
            let out = &m.output;
            if out.slots.len() == 1 {
                continue;
            }
            for (slot, (_, span)) in out.slots.iter().enumerate() {
                let vertex = out.run(slot).1.start;
                let row = (i, span.start / 3, vertex);
                if slot == 0 {
                    rows[i] = row;
                } else {
                    rows.push(row);
                }
            }
        }
        rows
    }
    pub(crate) fn topology_items(&self, mut items: Vec<Draw>) -> Vec<Draw> {
        if !active(self) {
            return items;
        }
        let mut extras = Vec::new();
        for (name, item) in self.objects.keys().zip(items.iter_mut()) {
            if self.topology.hidden.contains(name) {
                // Keep positional indexes for the effects renderer. The cutter
                // has no visible triangles and cannot affect camera fitting.
                item.mesh = Arc::default();
                continue;
            }
            let Some(m) = model(self, name) else {
                continue;
            };
            let out = &m.output;
            if out.slots.len() == 1 && out.slots[0].0.is_empty() {
                continue;
            }
            let mut parts = out.slots.iter().enumerate().map(|(i, (slot, span))| {
                let mut d = item.clone();
                if !slot.is_empty() {
                    let host = &self.objects[name].mat;
                    d.mat = self.slot_material(host, slot);
                }
                if Arc::ptr_eq(&d.mesh, &out.mesh) {
                    d.mesh = out.run(i).0;
                } else {
                    d.mesh = slice(&item.mesh, span).0;
                }
                d
            });
            if let Some(first) = parts.next() {
                extras.extend(parts);
                *item = first;
            }
        }
        items.extend(extras);
        items
    }
    pub(super) fn slot_material(&self, host: &str, slot: &str) -> Material {
        let mut m = self.materials[slot].clone();
        // The normal bake is authored on this object's common UV layout.
        // Each finish keeps its own other maps and optical properties.
        if self.atlas_mats.contains(host) && host.starts_with("bake_") {
            m.maps.normal = self.materials[host].maps.normal.clone();
        }
        m
    }
    pub(crate) fn topology_glb(
        &self,
        clip: Option<&str>,
        panels: &[crate::exchange::Panel<'_>],
    ) -> Res<Vec<u8>> {
        let mut draws = vec![];
        let mut parts = vec![];
        let mut tris = 0;
        let mut requires_join = false;
        for (id, o) in self.objects.iter() {
            if self.topology.hidden.contains(id) {
                continue;
            }
            let mut d = o.draw(self);
            let Some(m) = model(self, id) else {
                tris += o.tris();
                parts.push(None);
                draws.push((id.clone(), d));
                continue;
            };
            let out = m.export_surface();
            if m.export.is_some() && !self.rig.pins_covered(id, &out.mesh) {
                return Err(format!("would remove pinned coordinates on {id}"));
            }
            tris += out.faces.len();
            if tris > MAX_TRIS {
                return Err("export subdivision exceeds scene triangle budget".into());
            }
            let first = parts.len();
            let metadata = out.slots.len() > 1
                || !out.slots[0].0.is_empty()
                || out.sheet
                || out.tags.is_some();
            requires_join |= metadata;
            for (index, (slot, span)) in out.slots.iter().enumerate() {
                let label = if slot.is_empty() {
                    authored_slot(self, id)?
                } else {
                    slot.as_str()
                };
                let slot = if slot.is_empty() { &o.mat } else { slot };
                let (mesh, rows) = out.run(index);
                d.mesh = mesh;
                self.mat(slot)?;
                d.mat = self.slot_material(&o.mat, slot);
                parts.push(metadata.then(|| Part {
                    name: id.clone(),
                    first,
                    slot: label.to_string(),
                    sheet: out.sheet,
                    faces: &out.faces[span.start / 3..span.end / 3],
                    tags: out.tags.as_ref().map(|a| &a[rows]).unwrap_or_default(),
                }));
                draws.push((id.clone(), d.clone()));
                if draws.len() > MAX_OBJECTS * 4 {
                    return Err("delivery primitive limit".into());
                }
            }
        }
        if tris > MAX_TRIS || draws.len() > MAX_OBJECTS * 4 {
            return Err("delivery triangle or primitive limit".into());
        }
        let sources = draws.iter().map(|(k, _)| k.clone()).collect::<Vec<_>>();
        let bytes = self.rig.glb_with_panels(&draws, &sources, clip, panels)?;
        if !requires_join {
            return Ok(bytes);
        }
        assemble(bytes, &parts)
    }
}
impl Model {
    pub fn export_surface(&self) -> &Output {
        self.export.as_ref().unwrap_or(&self.output)
    }
}

fn assemble(bytes: Vec<u8>, parts: &[Option<Part<'_>>]) -> Res<Vec<u8>> {
    let mut file = crate::rig::Binary::from_static(bytes)?;
    let old_nodes = std::mem::take(file.root["nodes"].as_array_mut().unwrap());
    let old_meshes = std::mem::take(file.root["meshes"].as_array_mut().unwrap());
    let mut nodes: Vec<Value> = vec![];
    let mut meshes: Vec<Value> = vec![];
    let mut reused = HashMap::new();
    let mut remap = vec![0usize; old_nodes.len()];
    let mut named_materials = BTreeMap::new();
    for (i, mut node) in old_nodes.into_iter().enumerate() {
        remap[i] = nodes.len();
        if let Some(mi) = node["mesh"].as_u64().map(|x| x as usize) {
            if let Some(Some(part)) = parts.get(i) {
                if part.first != i {
                    remap[i] = remap[part.first];
                }
                let mut primitive = old_meshes[mi]["primitives"][0].clone();
                let source = primitive["material"].as_u64().unwrap() as usize;
                let material = *named_materials
                    .entry((source, part.slot.clone(), part.sheet))
                    .or_insert_with(|| {
                        let mats = file.root["materials"].as_array_mut().unwrap();
                        if !part.sheet
                            && mats[source].get("name").and_then(Value::as_str)
                                == Some(part.slot.as_str())
                        {
                            return source;
                        }
                        let mut m = mats[source].clone();
                        m["name"] = json!(part.slot);
                        m["extras"]["joltMaterialId"] = json!(part.slot);
                        if part.sheet {
                            m["doubleSided"] = json!(true);
                        }
                        let j = mats.len();
                        mats.push(m);
                        j
                    });
                primitive["material"] = json!(material);
                primitive["extras"]["joltSlot"] = json!(part.slot);
                primitive["extras"]["joltFaceIds"] = json!(part.faces);
                if !part.tags.is_empty() {
                    let attrs = &mut primitive["attributes"];
                    if part.tags.iter().any(|c| c.color != Vec3::ONE) {
                        attrs["COLOR_0"] = json!(
                            file.floats(
                                "VEC3",
                                true,
                                part.tags
                                    .iter()
                                    .map(|c| c.color.clamp(Vec3::ZERO, Vec3::ONE).to_array()),
                            )?
                        );
                    }
                    if part.tags.iter().any(|c| c.mask != 0.) {
                        attrs["_JOLT_MASK"] = json!(file.floats(
                            "SCALAR",
                            true,
                            part.tags.iter().map(|c| [c.mask]),
                        )?);
                    }
                    if part.tags.iter().any(|c| c.weights != Vec4::X) {
                        attrs["_JOLT_WEIGHTS"] = json!(file.floats(
                            "VEC4",
                            true,
                            part.tags.iter().map(|c| c.weights.to_array()),
                        )?);
                    }
                }
                if i == part.first {
                    node["mesh"] = json!(meshes.len());
                    node["extras"]["joltSheet"] = json!(part.sheet);
                    meshes.push(json!({"name":part.name,"primitives":[primitive]}));
                } else {
                    let m = nodes[remap[i]]["mesh"].as_u64().unwrap() as usize;
                    meshes[m]["primitives"]
                        .as_array_mut()
                        .unwrap()
                        .push(primitive);
                    continue;
                }
            } else {
                let j = *reused.entry(mi).or_insert_with(|| {
                    let j = meshes.len();
                    meshes.push(old_meshes[mi].clone());
                    j
                });
                node["mesh"] = json!(j);
            }
        }
        nodes.push(node);
    }
    let reindex = |idx: &mut Value| {
        if let Some(i) = idx.as_u64() {
            *idx = json!(remap[i as usize]);
        }
    };
    for node in &mut nodes {
        if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
            children.iter_mut().for_each(reindex);
        }
    }
    for scene in file.root["scenes"].as_array_mut().unwrap() {
        let roots = scene["nodes"].as_array_mut().unwrap();
        roots.iter_mut().for_each(reindex);
        roots.dedup();
    }
    if let Some(skins) = file.root.get_mut("skins").and_then(Value::as_array_mut) {
        for skin in skins {
            if let Some(root) = skin.get_mut("skeleton") {
                reindex(root);
            }
            skin["joints"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .for_each(reindex);
        }
    }
    if let Some(anims) = file
        .root
        .get_mut("animations")
        .and_then(Value::as_array_mut)
    {
        for anim in anims {
            for ch in anim["channels"].as_array_mut().unwrap() {
                reindex(&mut ch["target"]["node"]);
            }
        }
    }
    file.root["nodes"] = Value::Array(nodes);
    file.root["meshes"] = Value::Array(meshes);
    file.finish()
}

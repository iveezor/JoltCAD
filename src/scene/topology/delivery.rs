//! Studio receives one sealed surface per source. Keep its temporary UVs and
//! channel atlases out of the editable cage, native GLB and display cache.
use super::*;

pub(super) fn edit_bake(scene: &mut Scene, id: &str, opts: &[&str]) -> Res<()> {
    scene.independent(id)?;
    let mut m = need(scene, id)?.clone();
    if opts == ["off"] {
        m.studio_bake.take().ok_or("no Studio slot bake")?;
    } else {
        let (size, pad) = atlas_params(opts)?;
        if !(64..=2048).contains(&size) {
            return Err("slot_bake size must be 64..2048".into());
        }
        let d = scene.get(id)?.draw(scene);
        // Validate this exact recipe before committing it to the journal.
        bake(scene, id, m.export_surface(), &d, size, pad)?;
        m.studio_bake = Some((size, pad));
    }
    Arc::make_mut(&mut scene.topology)
        .models
        .insert(id.into(), Arc::new(m));
    Ok(())
}

fn scalar_texture(value: f32) -> Arc<Texture> {
    Arc::new(Texture {
        width: 1,
        height: 1,
        rgb: vec![(value * 255.).round() as u8],
    })
}

fn bake(
    s: &Scene,
    id: &str,
    out: &Output,
    d: &Draw,
    size: u32,
    pad: u32,
) -> Res<(Arc<Mesh>, Material)> {
    if out.sheet {
        return Err(format!(
            "{id} is open. Give it thickness with membrane before Studio delivery"
        ));
    }
    let host = &s.objects[id].mat;
    let mut runs = Vec::with_capacity(out.slots.len());
    let mut starts = Vec::with_capacity(out.slots.len());
    for (index, (slot, _)) in out.slots.iter().enumerate() {
        let slot = if slot.is_empty() { host } else { slot };
        s.mat(slot)?;
        let mat = s.slot_material(host, slot);
        if mat.finish.is_some() || mat.subsurface.weight > 0. {
            return Err(format!(
                "{id} slot {slot} has optical properties outside the Studio slot bake. Use opaque base PBR slots or export a native GLB"
            ));
        }
        let (mesh, rows) = out.run(index);
        runs.push((
            slot.to_string(),
            Draw {
                mat,
                mesh,
                matrix: d.matrix,
            },
        ));
        starts.push(rows.start);
    }
    let meshes = atlas::unwrap(&runs, size, pad)?;
    let albedo = if let Some(tags) = &out.tags {
        let mut t = atlas::empty(size);
        let mut mask = vec![0; (size * size) as usize];
        atlas::raster(&runs, Some(&meshes), size, &mut mask, |k, i, f, b, _| {
            let d = &runs[k].1;
            let [a, c, e] =
                d.mesh.indices.as_chunks::<3>().0[f].map(|j| tags[starts[k] + j as usize].color);
            let rgb = atlas::albedo(d, f, b) * (a * b.x + c * b.y + e * b.z);
            t.rgb[i * 3..i * 3 + 3].copy_from_slice(&atlas::srgb(rgb));
        })?;
        atlas::bleed(&mut t, mask, pad);
        t
    } else {
        atlas::bake(&runs, &meshes, size, pad)?
    };
    // Existing map repacking also rotates tangent normals into the new chart
    // basis. Seed varying scalar-only channels so they are repacked too.
    let (rough, metal) = (runs[0].1.mat.roughness, runs[0].1.mat.metallic);
    if runs.iter().any(|(_, d)| d.mat.roughness != rough) {
        runs[0]
            .1
            .mat
            .maps
            .roughness
            .get_or_insert_with(|| scalar_texture(rough));
    }
    if runs.iter().any(|(_, d)| d.mat.metallic != metal) {
        runs[0]
            .1
            .mat
            .maps
            .metallic
            .get_or_insert_with(|| scalar_texture(metal));
    }
    atlas::repack_maps(&mut runs, &meshes, size, pad)?;
    let mut mesh = Mesh::default();
    for mut run in meshes {
        let offset = mesh.positions.len() as u32;
        mesh.positions.append(&mut run.positions);
        mesh.normals.append(&mut run.normals);
        mesh.uvs.append(&mut run.uvs);
        mesh.indices
            .extend(run.indices.into_iter().map(|i| offset + i));
    }
    if surface::audit(&mesh) != [0; 3] {
        return Err(format!(
            "invalid Studio UVs or closure on {id} after slot bake"
        ));
    }
    let mat = Material {
        name: Some(Arc::from(format!("slots_{id}"))),
        color: [1.; 3],
        texture: Some(Arc::new(albedo)),
        roughness: rough,
        metallic: metal,
        maps: runs[0].1.mat.maps.clone(),
        ..Default::default()
    };
    Ok((Arc::new(mesh), mat))
}

impl Scene {
    pub(crate) fn studio_sources(&self) -> Res<Vec<(String, Draw)>> {
        if self.topology.models.is_empty() {
            return Ok(self.draws());
        }
        let mut draws = Vec::new();
        let mut generated = HashMap::new();
        let mut seen = HashSet::new();
        let mut bytes = 0;
        let mut tris = 0;
        for (id, o) in self.objects.iter() {
            if self.topology.hidden.contains(id) {
                continue;
            }
            let mut d = o.draw(self);
            if let Some(m) = model(self, id) {
                let out = m.export_surface();
                if out.sheet {
                    return Err(format!(
                        "{id} is a sheet, use membrane to give it thickness before Studio export"
                    ));
                }
                if tris + out.faces.len() > MAX_TRIS {
                    return Err("Studio export subdivision exceeds scene triangle budget".into());
                }
                if let Some((size, pad)) = m.studio_bake {
                    let scale = [d.matrix.x_axis, d.matrix.y_axis, d.matrix.z_axis]
                        .map(|axis| axis.length().to_bits());
                    let key = (Arc::as_ptr(&out.mesh), o.mat.clone(), scale, size, pad);
                    let pair = match generated.entry(key) {
                        std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                        std::collections::hash_map::Entry::Vacant(e) => {
                            e.insert(bake(self, id, out, &d, size, pad)?)
                        }
                    };
                    (d.mesh, d.mat) = pair.clone();
                } else {
                    if out.slots.len() > 1
                        || out
                            .tags
                            .as_ref()
                            .is_some_and(|tags| tags.iter().any(|c| c.color != Vec3::ONE))
                    {
                        return Err(format!(
                            "Studio needs one finish on {id}. Use slot_bake {id} [size [padding]] to preserve its colors and maps"
                        ));
                    }
                    d.mesh = out.mesh.clone();
                    if !out.slots[0].0.is_empty() {
                        d.mat = self.slot_material(&o.mat, &out.slots[0].0);
                    }
                }
            }
            tris += d.mesh.indices.len() / 3;
            bytes += d
                .mat
                .textures()
                .filter(|t| seen.insert(Arc::as_ptr(t)))
                .map(|t| t.rgb.len())
                .sum::<usize>();
            if bytes > crate::resources::texture_limit() {
                return Err(format!(
                    "Studio textures exceed {} MiB. Reduce slot_bake size",
                    crate::resources::texture_limit() >> 20
                ));
            }
            if tris > MAX_TRIS {
                return Err("Studio export exceeds scene triangle budget".into());
            }
            draws.push((id.clone(), d));
        }
        Ok(draws)
    }
}

//! The report uses bytes from an actual in-memory write. Submitted primitives
//! are an estimate. GPU counters and import timings require a separate player.
use super::*;
use codecs::Textures;
use input::{list, optional_list};
use std::fmt::Write;

#[derive(Default)]
struct Cost {
    objects: usize,
    triangles: usize,
    primitives: usize,
    transformed: usize,
    skinned: usize,
    rigid: usize,
    raw: usize,
    vertices: usize,
    distinct: usize,
    views: HashSet<usize>,
    positions: usize,
    before: usize,
    after: usize,
    slots: usize,
    meshes: HashSet<usize>,
    materials: HashSet<usize>,
    geometry: HashSet<usize>,
    images: HashSet<usize>,
    groups: HashSet<(usize, usize)>,
    image_bytes: usize,
}
impl Cost {
    fn add(&mut self, doc: &Doc<'_>, part: &Part, group: usize, counts: &[Counts], tex: &Textures) {
        self.objects += 1;
        self.triangles += part.triangles;
        self.transformed += usize::from(part.matrix != Mat4::IDENTITY);
        self.skinned += usize::from(part.skin.is_some());
        self.rigid += usize::from(part.joint_name(doc).is_some());
        self.meshes.insert(part.mesh);
        for (k, p) in doc.meshes[part.mesh].iter().enumerate() {
            self.primitives += 1;
            self.groups.insert((group, k));
            self.materials.insert(p.material);
            let slots = &tex.slots[p.material];
            self.slots += slots.len();
            for &(t, _) in slots {
                let image = tex.sources[t];
                if self.images.insert(image) {
                    self.image_bytes += doc.views[tex.views[image]].len();
                }
            }
            if self.geometry.insert(p.geometry) {
                let c = counts[p.geometry];
                self.raw += c.raw;
                self.positions += c.positions;
                self.vertices += c.vertices;
                self.distinct += c.distinct;
                for id in p
                    .columns
                    .iter()
                    .map(|c| c.id)
                    .chain(std::iter::once(p.indices))
                {
                    let view = doc.root["accessors"][id]["bufferView"].as_u64().unwrap() as usize;
                    if self.views.insert(view) {
                        self.before += doc.views[view].len();
                    }
                }
                self.after += c.after;
            }
        }
    }
    fn instances(&self) -> usize {
        self.objects - self.meshes.len()
    }
    fn splits(&self) -> usize {
        self.distinct - self.positions
    }
    fn line(&self) -> String {
        let mut ids = self.materials.iter().copied().collect::<Vec<_>>();
        ids.sort_unstable();
        let ids = ids
            .iter()
            .take(8)
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(",");
        format!(
            "objects={} triangles={} records={}->{} splits={} geometry_bytes={}->{} materials={} transformed={} instances={} skinned={} rigid={} textures={} texture_bytes={} slots={} estimated_draws={}->{} duplicate_records={} material_ids={ids}",
            self.objects,
            self.triangles,
            self.raw,
            self.vertices,
            self.splits(),
            self.before,
            self.after,
            self.materials.len(),
            self.transformed,
            self.instances(),
            self.skinned,
            self.rigid,
            self.images.len(),
            self.image_bytes,
            self.slots,
            self.primitives,
            self.groups.len(),
            self.raw - self.distinct
        )
    }
}

pub(super) fn finish(
    doc: &Doc<'_>,
    parts: &[Part],
    plan: &Plan,
    opts: &Options,
    built: output::Built,
    input_bytes: usize,
) -> Res<Delivery> {
    let tex = Textures::read(doc)?;
    let skins = optional_list(&doc.root, "skins")?;
    let joints: usize = skins
        .iter()
        .map(|s| s["joints"].as_array().map_or(0, Vec::len))
        .sum();
    let materials = list(&doc.root, "materials")?.len();
    let mut total = Cost::default();
    let mut rows = BTreeMap::<&str, Cost>::new();
    let mut misses_in = 0;
    let mut misses_out = 0;
    let mut cells = HashSet::new();
    for (i, p) in parts.iter().enumerate() {
        let group = plan.group_of[i];
        total.add(doc, p, group, &built.counts, &tex);
        if let Some(cell) = p.cell {
            cells.insert(cell);
        }
        for prim in &doc.meshes[p.mesh] {
            misses_in += built.counts[prim.geometry].misses_in;
            misses_out += built.counts[prim.geometry].misses_out;
        }
        if opts.query && opts.filter.as_ref().is_none_or(|s| matches(&p.name, s)) {
            let key = if opts.objects {
                &p.name
            } else {
                p.name
                    .split_once('.')
                    .map_or(p.name.as_str(), |(key, _)| key)
            };
            rows.entry(key)
                .or_default()
                .add(doc, p, group, &built.counts, &tex);
        }
    }
    let mut estimates = json!({});
    for mode in [Mode::Edit, Mode::Playback, Mode::Joint, Mode::Gpu] {
        let draws = if mode == opts.mode {
            plan.draws
        } else {
            Plan::new(doc, parts, opts, mode)?.draws
        };
        estimates[mode.name()] = json!(draws);
    }
    let instances = plan
        .groups
        .iter()
        .filter(|g| g.kind == Kind::Instances)
        .count();
    let summary = format!(
        "profile={} objects={} groups={} triangles={} joints={joints} materials={materials} records={}->{} model_bytes={} native_bytes={input_bytes}",
        opts.mode.name(),
        parts.len(),
        plan.groups.len(),
        total.triangles,
        total.raw,
        total.vertices,
        built.bytes.len()
    );
    let ranges = encode(&built.ranges)?;
    let fallback = if opts.mode == Mode::Gpu {
        input_bytes
    } else {
        0
    };
    let remaining = MAX_BYTES
        .checked_sub(built.bytes.len() + ranges.len() + fallback)
        .ok_or("delivery bundle exceeds 1 GiB")?;
    let (textures, dds) = if opts.dds {
        tex.sidecars(doc, remaining)?
    } else {
        (Vec::new(), Vec::new())
    };
    let texture_bytes: usize = textures.iter().map(|(_, data)| data.len()).sum();
    let mut manifest = json!({
        "version":1, "profile":opts.mode.name(), "model":"Model.glb", "ranges":"ranges.json",
        "clip":opts.clip,"panels":opts.panels.as_deref().unwrap_or("panels=0"),
        "objects":parts.len(),"groups":plan.groups.len(),"meshes":built.meshes,"triangles":total.triangles,
        "joints":joints,"materials":materials,"records_before":total.raw,"records_after":total.vertices,
        "duplicate_records":total.raw-total.distinct, "vertex_splits":total.splits(),"unique_positions":total.positions,"instances":total.instances(),
        "transformed_nodes":total.transformed,"skinned_nodes":total.skinned,"rigid_nodes":total.rigid,
        "sampled_images":total.images.len(),"image_bytes":total.image_bytes,"texture_slots":total.slots,
        "geometry_bytes_before":total.before,"geometry_bytes_after":total.after,
        "model_bytes":built.bytes.len(),"native_bytes":input_bytes,"binary_bytes":built.binary_bytes,
        "decoded_binary_bytes":built.decoded_bytes,"required_extensions":built.required,
    });
    let mut options = json!({
        "compressed_views":built.compressed_views,"max_component_error":built.quant_error,
        "fifo16_misses_before":misses_in,"fifo16_misses_after":misses_out,
        "instance_groups":instances,"cell_meters":opts.cell,"cells":cells.len(),
        "mesh_triangle_limit":opts.limit,"keep":opts.keep,"weld":opts.weld,"cache":opts.cache,
        "quant":if opts.quant {"snorm16"} else {"none"},"compression":if opts.compress {"meshopt"} else {"none"},
        "estimated_draws":plan.draws,"draw_estimates":estimates,"actual_draws":null,"import_ms":null,
        "fallback":(opts.mode == Mode::Gpu).then_some("Fallback.glb"),"fallback_bytes":fallback,
        "dds":dds,"dds_bytes":texture_bytes,
    });
    manifest
        .as_object_mut()
        .unwrap()
        .append(options.as_object_mut().unwrap());
    let manifest = encode(&manifest)?;
    let bundle_bytes = built.bytes.len() + ranges.len() + fallback + manifest.len() + texture_bytes;
    if bundle_bytes > MAX_BYTES {
        return Err("delivery bundle exceeds 1 GiB".into());
    }
    let mut report = String::new();
    if opts.query {
        let mut rows: Vec<_> = rows.into_iter().collect();
        rows.sort_unstable_by_key(|(name, c)| {
            (
                std::cmp::Reverse(c.objects),
                std::cmp::Reverse(c.triangles),
                *name,
            )
        });
        if opts.offset >= rows.len() {
            return Err(format!(
                "no cost rows at offset {}, matched {} rows",
                opts.offset,
                rows.len()
            ));
        }
        let end = rows.len().min(opts.offset + 24);
        writeln!(&mut report,"{summary} bundle_bytes={bundle_bytes} decoded_binary_bytes={} dds_bytes={texture_bytes}",built.decoded_bytes).unwrap();
        writeln!(
            &mut report,
            "scene {} cells={} instance_groups={instances}",
            total.line(),
            cells.len()
        )
        .unwrap();
        writeln!(&mut report,"estimated_draws edit={} playback={} joint={} gpu={} actual_draws=unmeasured import_ms=unmeasured",estimates["edit"],estimates["playback"],estimates["joint"],estimates["gpu"]).unwrap();
        writeln!(&mut report,"fifo16_misses={misses_in}->{misses_out} compressed_views={} max_component_error={:.9} rows={}-{} of {}",built.compressed_views,built.quant_error,opts.offset+1,end,rows.len()).unwrap();
        for (name, c) in &rows[opts.offset..end] {
            writeln!(&mut report, "{name} {}", c.line()).unwrap();
        }
        if end < rows.len() {
            write!(&mut report, "next offset={end}").unwrap();
        }
    }
    Ok(Delivery {
        glb: built.bytes,
        ranges,
        manifest,
        textures,
        report,
        summary,
    })
}

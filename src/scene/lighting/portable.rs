//! Opt-in output adds standard nodes, geometry and scale samplers to the same
//! GLB that carries the rig. Unmapped scenes never parse or rebuild a GLB here.
mod geometry;
use super::*;
use crate::{rig::Binary, view::inspection::linear};
use geometry::{Geometry, UV};

const SAMPLE_BUDGET: usize = 1024;
const TRACK_BUDGET: usize = 8192;
const KEY_BUDGET: usize = 131_072;
const BAKE_BUDGET: usize = 64 << 20;
const SKIN_BUDGET: usize = 8_000_000;

fn push(list: &mut Value, value: Value) -> Res<usize> {
    if list.is_null() {
        *list = Value::Array(Vec::new());
    }
    let list = list.as_array_mut().ok_or("expected GLB array")?;
    list.push(value);
    Ok(list.len() - 1)
}

fn y_up(p: Vec3) -> [f32; 3] {
    [p.x, p.z, -p.y]
}

#[derive(Clone, Copy)]
struct Timing {
    fps: f32,
    duration: f32,
    count: usize,
    repeat: bool,
}
impl Timing {
    fn new(fx: &Effect, mapping: Mapping) -> Res<Self> {
        match mapping {
            Mapping::Ribbon(fps, duration) | Mapping::Sequence(fps, duration) => Ok(Self {
                fps: fps as f32,
                duration,
                count: (duration * fps as f32).ceil() as usize,
                repeat: false,
            }),
            Mapping::Flipbook => {
                let (Effect::Panel { sheet, .. } | Effect::Hologram { sheet, .. }) = fx else {
                    return Err("expected a sheet".into());
                };
                validate_sheet(sheet)?;
                let count = (sheet.rows * sheet.cols) as usize;
                Ok(Self {
                    fps: sheet.fps,
                    duration: count as f32 / sheet.fps,
                    count,
                    repeat: true,
                })
            }
            _ => Ok(Self {
                fps: 1.,
                duration: 0.,
                count: 1,
                repeat: false,
            }),
        }
    }
}

fn validate_sheet(sheet: &effects::Sheet) -> Res<()> {
    let img = &sheet.image;
    if !(1..=256).contains(&sheet.rows)
        || !(1..=256).contains(&sheet.cols)
        || sheet.rows * sheet.cols > 256
        || !(1..=4096).contains(&img.width)
        || !(1..=4096).contains(&img.height)
        || !img.width.is_multiple_of(sheet.cols)
        || !img.height.is_multiple_of(sheet.rows)
        || img.rgba.len() != img.width as usize * img.height as usize * 4
        || !(0.0..=60.).contains(&sheet.fps)
        || (sheet.cols * sheet.rows > 1 && sheet.fps < 0.01)
    {
        return Err("invalid FX sheet for GLB".into());
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct Parent {
    node: Option<usize>,
    inverse: Mat4,
}
impl Default for Parent {
    fn default() -> Self {
        Self {
            node: None,
            inverse: Mat4::IDENTITY,
        }
    }
}

struct Writer {
    file: Binary,
    original: usize,
    animations: Vec<f32>,
    keys: usize,
    sampler: Option<usize>,
    unlit: Option<usize>,
}

impl Writer {
    fn new(bytes: Vec<u8>, s: &Scene, duration: f32, clips: &[String]) -> Res<Self> {
        let mut file = Binary::from_static(bytes)?;
        let original = file.bin.len();
        let mut animations = Vec::new();
        if duration > 0. {
            if clips.is_empty() {
                push(
                    &mut file.root["animations"],
                    json!({"name":"JoltFX","channels":[],"samplers":[],"extras":{"loop":true}}),
                )?;
                animations.push(duration);
            } else {
                let present = file.root["animations"]
                    .as_array()
                    .ok_or("missing GLB animations")?;
                if present.len() != clips.len() {
                    return Err("FX clip count mismatch".into());
                }
                for (actual, clip) in present.iter().zip(clips) {
                    if actual["name"] != *clip {
                        return Err("FX clip order mismatch".into());
                    }
                    animations.push(s.rig.duration(clip)?);
                }
            }
        }
        Ok(Self {
            file,
            original,
            animations,
            keys: 0,
            sampler: None,
            unlit: None,
        })
    }
    fn budget(&self) -> Res<()> {
        if self.file.bin.len().saturating_sub(self.original) > BAKE_BUDGET {
            return Err("GLB effects exceed 64 MiB, reduce duration or sheet size".into());
        }
        Ok(())
    }
    fn extension(&mut self, name: &str) -> Res<()> {
        let extensions = &mut self.file.root["extensionsUsed"];
        if !extensions
            .as_array()
            .is_some_and(|v| v.iter().any(|item| item == name))
        {
            push(extensions, json!(name))?;
        }
        Ok(())
    }
    fn ribbon_material(&mut self) -> Res<usize> {
        if let Some(id) = self.unlit {
            return Ok(id);
        }
        self.extension("KHR_materials_unlit")?;
        let mat = push(
            &mut self.file.root["materials"],
            json!({
                "name":"JoltFX ribbons", "doubleSided":true, "alphaMode":"BLEND",
                "pbrMetallicRoughness":{"baseColorFactor":[1.,1.,1.,1.],"metallicFactor":0.,"roughnessFactor":1.},
                "extensions":{"KHR_materials_unlit":{}}
            }),
        )?;
        self.unlit = Some(mat);
        Ok(mat)
    }

    fn texture_material(
        &mut self,
        name: &str,
        png: &[u8],
        color: Vec3,
        opacity: f32,
    ) -> Res<usize> {
        if png.is_empty()
            || png.len() > BAKE_BUDGET.saturating_sub(self.file.bin.len() - self.original)
            || !color.is_finite()
            || !(0.0..=1.).contains(&opacity)
        {
            return Err("invalid FX image material or GLB effects exceed 64 MiB".into());
        }
        let start = self.file.bin.len();
        self.file.bin.extend_from_slice(png);
        self.file
            .bin
            .resize(self.file.bin.len().next_multiple_of(4), 0);
        let root = &mut self.file.root;
        let view = push(
            &mut root["bufferViews"],
            json!({"buffer":0,"byteOffset":start,"byteLength":png.len()}),
        )?;
        let image = push(
            &mut root["images"],
            json!({"name":name,"bufferView":view,"mimeType":"image/png"}),
        )?;
        let sampler = match self.sampler {
            Some(i) => i,
            None => {
                let i = push(
                    &mut root["samplers"],
                    json!({"wrapS":33071,"wrapT":33071,"minFilter":9729,"magFilter":9729}),
                )?;
                self.sampler = Some(i);
                i
            }
        };
        let texture = push(
            &mut root["textures"],
            json!({"source":image,"sampler":sampler}),
        )?;
        // Emissive textures have no alpha channel in glTF shading. Use the
        // same image as a black base to provide coverage under alpha blending.
        push(
            &mut root["materials"],
            json!({
                "name":name,"doubleSided":true,"alphaMode":"BLEND",
                "pbrMetallicRoughness":{"baseColorFactor":[0.,0.,0.,opacity],"baseColorTexture":{"index":texture},
                                        "metallicFactor":0.,"roughnessFactor":1.},
                "emissiveTexture":{"index":texture},"emissiveFactor":color.clamp(Vec3::ZERO,Vec3::ONE).to_array()
            }),
        )
    }

    fn node(&mut self, node: Value, parent: Parent) -> Res<usize> {
        let id = push(&mut self.file.root["nodes"], node)?;
        let children = if let Some(i) = parent.node {
            &mut self.file.root["nodes"][i]["children"]
        } else {
            &mut self.file.root["scenes"][0]["nodes"]
        };
        push(children, json!(id))?;
        Ok(id)
    }

    fn mount(&self, s: &Scene, binding: Option<&Binding>) -> Res<Parent> {
        let Some(binding) = binding else {
            return Ok(Parent::default());
        };
        if let Some(bone) = binding.joint(s) {
            // The writer may move the Z-up conversion to the root of
            // oriented skeletons. Reuse the actual inverse bind for this
            // node, including whichever basis the mesh skin consumes.
            let root = &self.file.root;
            let skin = &root["skins"][0];
            let (index, node) = skin["joints"]
                .as_array()
                .ok_or("missing FX joints")?
                .iter()
                .enumerate()
                .filter_map(|(i, n)| Some((i, n.as_u64()? as usize)))
                .find(|&(_, n)| root["nodes"][n]["name"] == bone)
                .ok_or_else(|| format!("missing FX bone {bone}"))?;
            let accessor = &root["accessors"][skin["inverseBindMatrices"]
                .as_u64()
                .ok_or("missing rest transforms")?
                as usize];
            if accessor["type"] != "MAT4" || accessor["componentType"] != 5126 {
                return Err("invalid rest transform type".into());
            }
            let view = &root["bufferViews"][accessor["bufferView"]
                .as_u64()
                .ok_or("missing rest transform buffer")?
                as usize];
            let offset = view["byteOffset"].as_u64().unwrap_or(0) as usize + index * 64;
            let bytes = self
                .file
                .bin
                .get(offset..offset + 64)
                .ok_or("missing rest transform data")?;
            let matrix = Mat4::from_cols_array(&std::array::from_fn(|i| {
                f32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap())
            }));
            let basis = Mat4::from_cols(
                Vec3::X.extend(0.),
                (-Vec3::Z).extend(0.),
                Vec3::Y.extend(0.),
                glam::Vec4::W,
            );
            Ok(Parent {
                node: Some(node),
                inverse: basis.transpose() * matrix * basis,
            })
        } else if let Some(id) = binding.object()
            && !binding.smooth(s)
        {
            let nodes = self.file.root["nodes"]
                .as_array()
                .ok_or("missing GLB nodes")?;
            let index = nodes
                .iter()
                .position(|n| n["name"] == id && n["mesh"].is_number())
                .ok_or_else(|| format!("missing FX host node {id}"))?;
            Ok(Parent {
                node: Some(index),
                inverse: s.get(id)?.draw(s).matrix.inverse(),
            })
        } else {
            Ok(Parent::default())
        }
    }

    fn light(&mut self, name: &str, fx: &Effect, style: Style, parent: Parent) -> Res<()> {
        let Effect::Light {
            position,
            color,
            brightness,
            range,
        } = *fx
        else {
            return Err("expected light".into());
        };
        self.extension("KHR_lights_punctual")?;
        let range = style.glow.map_or(range, |g| g.range);
        let intensity = style.glow.map_or(brightness, |g| g.spill) * style.gain(0.);
        let p = parent.inverse.transform_point3(position);
        if !p.is_finite() || !intensity.is_finite() {
            return Err("invalid light transform".into());
        }
        let index = push(
            &mut self.file.root["extensions"]["KHR_lights_punctual"]["lights"],
            json!({"name":name,"type":"point","color":linear(color).to_array(),"range":range,"intensity":intensity}),
        )?;
        self.node(
            json!({"name":format!("fx:{name}"),"translation":y_up(p),
            "extensions":{"KHR_lights_punctual":{"light":index}}}),
            parent,
        )?;
        Ok(())
    }

    /// Core glTF has no animated visibility or animated texture selection.
    /// Switch one mesh on at a time with STEP scale tracks. Each track needs
    /// at most four keys for a single cycle. Keep the host action's duration.
    fn gate(&mut self, node: usize, frame: usize, timing: Timing) -> Res<()> {
        let step = 1. / timing.fps as f64;
        for (index, &duration) in self.animations.iter().enumerate() {
            let mut keys = vec![(0., frame == 0)];
            let mut offset = 0.0;
            let period = timing.count as f64 * step;
            loop {
                let start = (offset + frame as f64 * step) as f32;
                let end = (offset + (frame + 1) as f64 * step) as f32;
                if start >= duration {
                    break;
                }
                if start > 0. {
                    keys.push((start, true));
                }
                if end < duration && (timing.repeat || frame + 1 < timing.count) {
                    keys.push((end, false));
                }
                if !timing.repeat || offset + period >= duration as f64 {
                    break;
                }
                if keys.len() + self.keys > KEY_BUDGET {
                    return Err("too many flipbook keys for this action".into());
                }
                offset += period;
            }
            keys.push((duration, keys.last().unwrap().1));
            self.keys += keys.len();
            if self.keys > KEY_BUDGET || keys.windows(2).any(|w| w[1].0 <= w[0].0) {
                return Err("FX key count or time precision limit, reduce FPS or duration".into());
            }
            let input = self
                .file
                .floats("SCALAR", false, keys.iter().map(|k| [k.0]))?;
            self.file.root["accessors"][input]["min"] = json!([0.]);
            self.file.root["accessors"][input]["max"] = json!([duration]);
            let output = self.file.floats(
                "VEC3",
                false,
                keys.iter().map(|k| [if k.1 { 1. } else { 0. }; 3]),
            )?;
            let animation = &mut self.file.root["animations"][index];
            let sampler = push(
                &mut animation["samplers"],
                json!({"input":input,"output":output,"interpolation":"STEP"}),
            )?;
            push(
                &mut animation["channels"],
                json!({"sampler":sampler,"target":{"node":node,"path":"scale"}}),
            )?;
        }
        Ok(())
    }
}

/// Capped copies of actual sheet cells for the separate-texture sequence route.
fn cell_png(sheet: &effects::Sheet, index: u32) -> Res<Vec<u8>> {
    validate_sheet(sheet)?;
    let (w, h) = (
        sheet.image.width / sheet.cols,
        sheet.image.height / sheet.rows,
    );
    let (ox, oy) = (index % sheet.cols * w, index / sheet.cols * h);
    let mut bytes = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut bytes, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Fast);
        let mut writer = enc.write_header().map_err(|e| e.to_string())?;
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for y in oy..oy + h {
            let start = ((y * sheet.image.width + ox) * 4) as usize;
            rgba.extend_from_slice(&sheet.image.rgba[start..start + (w * 4) as usize]);
        }
        writer.write_image_data(&rgba).map_err(|e| e.to_string())?;
        writer.finish().map_err(|e| e.to_string())?;
    }
    Ok(bytes)
}

struct Plan<'a> {
    id: &'a str,
    fx: &'a Effect,
    binding: Option<&'a Binding>,
    mapping: Mapping,
    timing: Timing,
    panel_layer: usize,
}

impl Plan<'_> {
    fn append(&self, s: &Scene, out: &mut Writer, clips: &[String]) -> Res<()> {
        let Self {
            id,
            fx,
            binding,
            mapping,
            timing,
            panel_layer,
        } = *self;
        let static_sample = matches!(mapping, Mapping::Still(_));
        let parent = if static_sample {
            Parent::default()
        } else {
            out.mount(s, binding)?
        };
        let smooth = binding.is_some_and(|b| b.smooth(s));
        let mut rest = Pose::new(s, None);
        let (base, style) = rest.sample(id, fx)?;
        if mapping == Mapping::Native {
            return out.light(id, &base, style, parent);
        }
        let mut atlas = None;
        let mut cells = HashMap::new();
        let mut visible = 0usize;
        for i in 0..timing.count {
            crate::operation::checkpoint()?;
            let time = if let Mapping::Still(t) = mapping {
                t
            } else {
                i as f32 / timing.fps
            };
            let (effect, style) = if (smooth || static_sample) && !clips.is_empty() {
                if clips.len() != 1 && !static_sample {
                    return Err(
                        "animated FX on a smoothly skinned triangle require a single clip".into(),
                    );
                }
                let playback = if clips.len() == 1 {
                    Some((clips[0].as_str(), time))
                } else {
                    s.fx_playback(time, None)
                };
                Pose::new(s, playback).sample(id, fx)?
            } else {
                (base.clone(), style)
            };
            if matches!(effect, Effect::Wave { .. }) && motion::wave_sample(&effect, time).is_none()
            {
                continue;
            }
            let name = if timing.count > 1 {
                format!("fx:{id}:{i:03}")
            } else {
                format!("fx:{id}")
            };
            let (geometry, material) = match (&effect, mapping) {
                (_, Mapping::Ribbon(..)) => {
                    let geometry = Geometry::ribbon(&effect, style, time, s.fx_lens())?;
                    (geometry, out.ribbon_material()?)
                }
                (Effect::Panel { sheet, .. }, _)
                | (Effect::Hologram { sheet, .. }, Mapping::Flipbook) => {
                    validate_sheet(sheet)?;
                    let (tint, opacity) = match &effect {
                        Effect::Panel { opacity, .. } => (Vec3::ONE, *opacity),
                        Effect::Hologram { color, .. } => (linear(*color), 0.7),
                        _ => unreachable!(),
                    };
                    let corners = geometry::sheet_corners(s, &effect, style, time, panel_layer)?;
                    if mapping == Mapping::Flipbook {
                        let mat = match atlas {
                            Some(mat) => mat,
                            None => {
                                let mat =
                                    out.texture_material(id, &sheet.image.png, tint, opacity)?;
                                atlas = Some(mat);
                                mat
                            }
                        };
                        (
                            Geometry::card(corners, geometry::cell_uv(sheet, i as u32)),
                            mat,
                        )
                    } else {
                        let cell = sheet.frame(time);
                        let mat = match cells.get(&cell) {
                            Some(&mat) => mat,
                            None => {
                                let png = cell_png(sheet, cell)?;
                                let mat = out.texture_material(&name, &png, tint, opacity)?;
                                cells.insert(cell, mat);
                                mat
                            }
                        };
                        (Geometry::card(corners, UV), mat)
                    }
                }
                _ => {
                    let (corners, png) = effect.fx_card(id, style, time, s.fx_lens())?;
                    let mat = out.texture_material(&name, &png, Vec3::ONE, 1.)?;
                    (Geometry::card(corners, UV), mat)
                }
            };
            let Some(mesh) = geometry.emit(&mut out.file, &name, material, parent.inverse)? else {
                continue;
            };
            let mut node = json!({"name":name,"mesh":mesh,"extras":{"joltFx":id,"sample":time}});
            if i > 0 {
                node["scale"] = json!([0., 0., 0.]);
            }
            let node = out.node(node, parent)?;
            if timing.count > 1 {
                out.gate(node, i, timing)?;
            }
            visible += 1;
            out.budget()?;
        }
        if visible == 0 {
            return Err("no visible FX samples, include a time inside the wave".into());
        }
        Ok(())
    }
}

impl Scene {
    pub(crate) fn fx_portable_panel(&self, id: &str) -> Option<bool> {
        match self.fx_mapping(id, Target::Glb) {
            Mapping::Omit => None,
            Mapping::Auto => Some(true),
            _ => Some(false),
        }
    }

    fn fx_glb_plans(&self, clips: &[String], panels: bool) -> Res<Vec<Plan<'_>>> {
        let max_clip = clips
            .iter()
            .try_fold(0.0f32, |max, id| self.rig.duration(id).map(|d| max.max(d)))?;
        let mut plans = Vec::new();
        let mut samples = 0usize;
        let mut vertices = 0usize;
        let mut tracks = 0usize;
        let mut layers = HashMap::new();
        for (id, fx) in &self.effects.items {
            let mapping = self.fx_mapping(id, Target::Glb);
            if mapping == Mapping::Omit {
                continue;
            }
            let mut panel_layer = 0;
            if let Effect::Panel { target, face, .. } = fx {
                if !panels {
                    continue;
                }
                let layer = layers.entry((target, *face as u8)).or_insert(0usize);
                panel_layer = *layer;
                *layer += 1;
            }
            if mapping == Mapping::Auto {
                continue;
            }
            mapping.check(Target::Glb, fx)?;
            let timing = Timing::new(fx, mapping)?;
            if !(1..=256).contains(&timing.count) || !timing.duration.is_finite() {
                return Err("invalid FX frame count".into());
            }
            if let Effect::Wave {
                duration, delay, ..
            } = fx
            {
                let end = if clips.is_empty() {
                    timing.duration
                } else {
                    max_clip
                };
                let visible = match mapping {
                    Mapping::Still(t) => motion::wave_sample(fx, t).is_some(),
                    _ => (0..timing.count).any(|i| {
                        let t = i as f32 / timing.fps;
                        t < end && motion::wave_sample(fx, t).is_some()
                    }),
                };
                if !visible {
                    let peak = delay + duration * 0.25;
                    return Err(if motion::wave_sample(fx, peak).is_some() {
                        format!("{id} has no visible samples, try fxmap {id} glb still {peak}")
                    } else {
                        format!("{id} is transparent, increase the authored opacity")
                    });
                }
            }
            samples += timing.count;
            if timing.count > 1 {
                tracks += timing.count * clips.len().max(1);
                if !clips.is_empty() && max_clip * timing.fps <= 1. {
                    return Err(format!(
                        "{id} clip shorter than two FX samples, increase FPS or use still"
                    ));
                }
            }
            if samples > SAMPLE_BUDGET || tracks > TRACK_BUDGET {
                return Err("GLB FX limit is 1024 samples and 8192 sample/clip pairs, reduce FPS or select fewer clips".into());
            }
            let binding = self
                .lighting
                .layers
                .get(id)
                .and_then(|layer| layer.binding.as_deref());
            if let Some(b) = binding
                && b.smooth(self)
                && let Some(obj) = b.object()
            {
                vertices = vertices.saturating_add(
                    self.get(obj)?
                        .mesh
                        .positions
                        .len()
                        .saturating_mul(timing.count),
                );
                if vertices > SKIN_BUDGET {
                    return Err(
                        "GLB FX exceed 8 million posed surface vertices, bind to a bone".into(),
                    );
                }
            }
            if timing.count > 1 && binding.is_some_and(|b| b.smooth(self)) && clips.len() > 1 {
                return Err(format!(
                    "{id} needs one clip for motion on a skinned surface"
                ));
            }
            plans.push(Plan {
                id,
                fx,
                binding,
                mapping,
                timing,
                panel_layer,
            });
        }
        Ok(plans)
    }

    pub(super) fn fx_glb_budget(&self, clips: &[String], panels: bool) -> Res<(usize, usize)> {
        let plans = self.fx_glb_plans(clips, panels)?;
        let samples = plans.iter().map(|p| p.timing.count).sum();
        let tracks = plans
            .iter()
            .filter(|p| p.timing.count > 1)
            .map(|p| p.timing.count * clips.len().max(1))
            .sum();
        Ok((samples, tracks))
    }

    pub(crate) fn fx_finish_glb(
        &self,
        bytes: Vec<u8>,
        clip: Option<&str>,
        panels: bool,
    ) -> Res<Vec<u8>> {
        if !self
            .lighting
            .layers
            .values()
            .any(|l| l.mappings.contains_key(&Target::Glb))
        {
            return Ok(bytes);
        }
        let clips = self.rig.selection(clip)?;
        let plans = self.fx_glb_plans(&clips, panels)?;
        if plans.is_empty() {
            return Ok(bytes);
        }
        let duration = plans.iter().map(|p| p.timing.duration).fold(0f32, f32::max);
        let mut writer = Writer::new(bytes, self, duration, &clips)?;
        for p in plans {
            crate::operation::checkpoint()?;
            p.append(self, &mut writer, &clips)
                .map_err(|e| format!("FX {}: {e}", p.id))?;
        }
        writer.budget()?;
        writer.file.finish()
    }
}

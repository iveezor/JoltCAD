//! Portable, unlit RGBA snapshots of the same outward faces used in the viewport.
use super::Export;
use crate::{
    Draw, Mesh, Scene,
    effects::{Effect, Sheet},
};
use glam::Mat4;
use serde_json::json;
use std::{collections::HashMap, sync::Arc};

pub(crate) struct Panel<'a> {
    name: String,
    draw: Draw,
    sheet: &'a Sheet,
    frame: u32,
    opacity: f32,
}
fn panel_time(option: &str) -> Result<Option<f32>, String> {
    if option == "off" {
        return Ok(None);
    }
    option
        .parse::<f32>()
        .ok()
        .filter(|t| t.is_finite() && *t >= 0.)
        .map(Some)
        .ok_or_else(|| "expected panels=SECONDS (nonnegative) or panels=off".into())
}
impl Scene {
    /// Read-only effects compatibility summary. Export still validates geometry and clips.
    pub fn glb_check(&self, args: &[&str]) -> Result<String, String> {
        let (mut target, mut selector, mut offset, mut panels) = (None, None, None, None);
        for option in args {
            let (key, value) = option
                .split_once('=')
                .ok_or("expected glb_check key=value")?;
            let item =
                match key {
                    "target" => &mut target,
                    "fx" => &mut selector,
                    "offset" => &mut offset,
                    "panels" => &mut panels,
                    _ => return Err(
                        "expected glb_check [panels=SECONDS|off] [target=...] [fx=S] [offset=N]"
                            .into(),
                    ),
                };
            if item.replace(value).is_some() {
                return Err("duplicate glb_check option".into());
            }
        }
        let time = panel_time(panels.unwrap_or("0"))?;
        let target = target.unwrap_or("glb");
        if target != "glb" && panels.is_some() {
            return Err("panels= only applies to GLB".into());
        }
        if target != "glb" || selector.is_some() || offset.is_some() {
            return self.fx_glb_report(target, selector, offset, time);
        }
        let report = if self.effects.items.is_empty() && self.rig().is_empty() {
            self.finish_warnings(target)
        } else {
            self.fx_glb_report(target, selector, offset, time)?
        };
        let mut groups = std::collections::BTreeMap::<&str, Vec<&str>>::new();
        for (id, effect) in &self.effects.items {
            let group = self
                .fx_glb_group(id, effect, time)
                .unwrap_or_else(|| match effect {
                    Effect::Panel { .. } if time.is_none() => "omitted.panels",
                    Effect::Panel { sheet, .. } if sheet.fps > 0. => "snapshot.flipbooks",
                    Effect::Panel { .. } => "embedded.panels",
                    Effect::Hologram { .. } => "omitted.holograms",
                    Effect::Light { .. } => "omitted.lights",
                    Effect::Beam { .. } => "omitted.beams",
                    Effect::Wave { .. } => "omitted.waves",
                    Effect::Particles { .. } => "omitted.particles",
                });
            groups.entry(group).or_default().push(id);
        }
        let lighting = if groups.contains_key("native.lights") {
            "KHR_lights_punctual environment=omitted"
        } else {
            "omitted"
        };
        let mut result = format!(
            "GLB panels={} lighting={lighting}",
            time.map_or_else(|| "off".into(), |t| format!("{t}s"))
        );
        for (group, ids) in groups {
            result.push_str(&format!("\n{group}={} {}", ids.len(), ids.join(" ")));
        }
        if !report.is_empty() {
            result.push('\n');
            result.push_str(&report);
        }
        Ok(result)
    }

    /// User-facing GLB export. Raw glb() stays mesh-only for native Studio delivery.
    pub fn export_glb(&self, opts: &[&str]) -> Result<Vec<u8>, String> {
        if let Some(rate) = opts.iter().find_map(|s| s.strip_prefix("fps=")) {
            let fps = rate
                .parse::<u32>()
                .ok()
                .filter(|r| (1..=240).contains(r))
                .ok_or("expected fps=1..240")?;
            let rest = opts
                .iter()
                .copied()
                .filter(|s| !s.starts_with("fps="))
                .collect::<Vec<_>>();
            if rest.len() + 1 != opts.len() {
                return Err("duplicate export fps".into());
            }
            if self
                .rig
                .selection(rest.first().copied().filter(|v| !v.contains('=')))?
                .is_empty()
            {
                return Err("export fps requires an animated clip".into());
            }
            let mut copy = self.clone();
            copy.rig.delivery_fps = Some(fps);
            return copy.export_glb(&rest);
        }
        if let Some(at) = opts.iter().position(|s| s.starts_with("images=")) {
            let light = match &opts[at][7..] {
                "png" => false,
                "jpeg" | "jpg" => true,
                _ => return Err("expected images=png|jpeg".into()),
            };
            let rest = [&opts[..at], &opts[at + 1..]].concat();
            return super::light(light, || self.user_glb(&rest));
        }
        super::light(super::heavy(&self.draws()), || self.user_glb(opts))
    }
    fn user_glb(&self, opts: &[&str]) -> Result<Vec<u8>, String> {
        let (clip, option) = match opts {
            [args @ .., last] if last.starts_with("panels=") => (args, &last[7..]),
            _ => (opts, "0"),
        };
        let clip = match clip {
            [] => None,
            [name] if !name.contains('=') => Some(*name),
            _ => return Err("expected [clip|@pack] [panels=SECONDS|panels=off]".into()),
        };
        let Some(time) = panel_time(option)? else {
            return self.fx_finish_glb(self.glb(clip)?, clip, false);
        };
        let draws = self.draws();
        let mut panels = Vec::new();
        let mut layers = HashMap::new();
        for (id, effect) in &self.effects.items {
            let Effect::Panel {
                target,
                face,
                sheet,
                opacity,
            } = effect
            else {
                continue;
            };
            let Some(automatic) = self.fx_portable_panel(id) else {
                continue;
            };
            if !(0.0..=1.).contains(opacity)
                || !(1..=256).contains(&sheet.rows)
                || !(1..=256).contains(&sheet.cols)
                || !(0.0..=60.).contains(&sheet.fps)
            {
                return Err(format!("invalid panel {id}"));
            }
            let index = draws
                .binary_search_by(|(key, _)| key.cmp(target))
                .map_err(|_| format!("panel {id} missing {target}"))?;
            let host = &draws[index].1;
            let (center, normal, u, v) = face.frame(host);
            let layer = layers.entry((index, *face as u8)).or_insert(0_u32);
            let center =
                center + normal * (0.004 * crate::parse::M_PER_STUD + *layer as f32 * 0.0001);
            *layer += 1;
            if !automatic {
                continue;
            }
            let positions = [-u - v, u - v, u + v, -u + v]
                .map(|corner| (center + corner * 0.5).to_array())
                .to_vec();
            let mesh = Arc::new(Mesh {
                positions,
                normals: vec![normal.to_array(); 4],
                uvs: vec![[0., 1.], [1., 1.], [1., 0.], [0., 0.]],
                indices: vec![0, 1, 2, 0, 2, 3],
            });
            panels.push(Panel {
                name: format!("panel:{id}"),
                draw: Draw {
                    mesh,
                    matrix: Mat4::IDENTITY,
                    mat: crate::Material::default(),
                },
                sheet,
                frame: sheet.frame(time),
                opacity: *opacity,
            });
        }
        if self.has_topology() {
            return self.fx_finish_glb(self.topology_glb(clip, &panels)?, clip, true);
        }
        if clip.is_none() && self.rig().is_empty() {
            return self.fx_finish_glb(super::with_panels(&draws, &panels)?, None, true);
        }
        let sources = draws.iter().map(|(id, _)| id.clone()).collect::<Vec<_>>();
        let bytes = self
            .rig()
            .glb_with_panels(&draws, &sources, clip, &panels)?;
        self.fx_finish_glb(bytes, clip, true)
    }
}
impl Export {
    fn panel_image(&mut self, p: &Panel) -> Result<(usize, bool), String> {
        let sheet = p.sheet;
        let image = &sheet.image;
        let (w, h) = (image.width, image.height);
        if w == 0
            || h == 0
            || !w.is_multiple_of(sheet.cols)
            || !h.is_multiple_of(sheet.rows)
            || u64::from(w) * u64::from(h) != image.rgba.len() as u64 / 4
            || !image.rgba.len().is_multiple_of(4)
        {
            return Err(format!("invalid RGBA image for {}", p.name));
        }
        let (tw, th) = (w / sheet.cols, h / sheet.rows);
        let cropped;
        let rgba: &[u8] = if sheet.cols == 1 && sheet.rows == 1 {
            &image.rgba
        } else {
            let (x, y) = (p.frame % sheet.cols * tw, p.frame / sheet.cols * th);
            let mut buf = Vec::with_capacity(tw as usize * th as usize * 4);
            for line in y..y + th {
                let start = (line as usize * w as usize + x as usize) * 4;
                buf.extend_from_slice(&image.rgba[start..start + tw as usize * 4]);
            }
            cropped = buf;
            &cropped
        };
        let index = self.images.len();
        self.panel_start.get_or_insert(index);
        self.images
            .push(self.buffer.png(tw, th, png::ColorType::Rgba, rgba)?);
        Ok((index, rgba.as_chunks::<4>().0.iter().any(|p| p[3] != 255)))
    }
    pub(super) fn panels(&mut self, panels: &[Panel]) -> Result<(), String> {
        let mut textures = HashMap::new();
        let mut materials = HashMap::new();
        for panel in panels {
            let sheet = panel.sheet;
            let key = (
                Arc::as_ptr(&sheet.image),
                sheet.cols,
                sheet.rows,
                panel.frame,
            );
            let (index, alpha) = match textures.entry(key) {
                std::collections::hash_map::Entry::Occupied(e) => *e.get(),
                std::collections::hash_map::Entry::Vacant(e) => *e.insert(self.panel_image(panel)?),
            };
            let mat=materials.entry((index,panel.opacity.to_bits())).or_insert_with(||{
                let id=self.materials.len();
                self.materials.push(json!({
                    "name":panel.name,
                    "pbrMetallicRoughness":{"baseColorTexture":{"index":index},"baseColorFactor":[1.,1.,1.,panel.opacity],"metallicFactor":0.,"roughnessFactor":1.},
                    "alphaMode":if alpha||panel.opacity<1. {"BLEND"}else{"OPAQUE"},
                    "extensions":{"KHR_materials_unlit":{}}
                }));
                id
            });
            self.node(&panel.name, &panel.draw, *mat)?;
        }
        Ok(())
    }
}

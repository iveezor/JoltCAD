//! Resolve a rest-pose Studio sidecar. Each point carries a binding to an
//! imported host or a bone, never to the primary part by mere coincidence.
use super::*;
use crate::studio_bridge::{frame, studs};

impl Scene {
    pub(crate) fn fx_studio_scene(&self) -> Res<Cow<'_, Scene>> {
        let mut mapped = self.fx_filtered(Target::Studio);
        if !self.lighting.layers.values().any(Layer::visual) {
            return Ok(mapped);
        }
        let mut pose = Pose::new(self, None);
        let staged = mapped.to_mut();
        let layers = Arc::make_mut(&mut staged.lighting);
        for (name, layer) in &mut layers.layers {
            let Some(fx) = staged.effects.items.get_mut(name) else {
                continue;
            };
            let (mut exposed, style) = pose.sample(name, fx)?;
            layer.style = style;
            if let Effect::Light {
                brightness, range, ..
            } = &mut exposed
                && let Some(glow) = style.glow
            {
                *brightness = glow.spill;
                *range = glow.range;
            }
            *fx = exposed;
        }
        Ok(mapped)
    }

    pub(crate) fn fx_native_item(
        &self,
        name: &str,
        item: &mut Value,
        host: impl Fn(&str) -> Res<Value>,
    ) -> Res<()> {
        let Some(layer) = self.lighting.layers.get(name) else {
            return Ok(());
        };
        let style = layer.style;
        let fx = &self.effects.items[name];
        if let Some(bind) = &layer.binding {
            let mut follow = json!({});
            if let Some(object) = bind.object() {
                follow["host"] = host(object)?;
            }
            if let Some(bone) = bind.joint(self) {
                let (_, m) = self
                    .rig
                    .fx_joints(None)?
                    .into_iter()
                    .find(|(id, _)| id == bone)
                    .ok_or_else(|| format!("unknown FX bone {bone}"))?;
                if bind.object().is_none() {
                    // Prefer a rigid owner on this bone, falling back to any
                    // bound MeshPart so Studio can disambiguate duplicated
                    // skeletons on smoothly-skinned multi-part rigs.
                    if let Some((object, _)) = self
                        .objects
                        .iter()
                        .find(|(id, _)| self.rig.fx_rigid_joint(id) == Some(bone))
                        .or_else(|| self.objects.iter().find(|(id, _)| self.rig.is_bound(id)))
                    {
                        follow["host"] = host(object)?;
                    }
                }
                follow["bone"] = json!({"name":bone,"rest":frame(m.w_axis.truncate(),m.x_axis.truncate(),m.z_axis.truncate())});
            }
            let x = style.axes.x_axis.normalize_or(Vec3::X);
            let up = style.axes.z_axis;
            let z = (up - x * up.dot(x))
                .try_normalize()
                .ok_or("invalid FX attachment orientation")?;
            follow["orientation"] = json!(frame(Vec3::ZERO, x, z));
            if let Effect::Beam { bend, .. } = fx {
                let v = studs(up * *bend);
                if v.iter().any(|x| !x.is_finite() || x.abs() > 1000.) {
                    return Err(format!("{name} transformed beam bend exceeds Studio range"));
                }
                item["lift"] = json!(v);
            }
            item["follow"] = follow;
        }
        if let Some(p) = style.pulse {
            if let Some(path) = motion::stroke(fx, style, 16) {
                let mut branches = Vec::new();
                for row in path.branches {
                    let mut points = Vec::new();
                    for k in row {
                        if !k.base.is_finite()
                            || !k.fork.is_finite()
                            || k.base.abs().max_element() > 1e6
                            || k.fork.abs().max_element() > 1e6
                        {
                            return Err(format!("{name} exceeds Studio stroke bounds"));
                        }
                        points.push(json!({
                            "position":studs(k.base),"t":k.t,"width":k.width/0.28,
                            "drift":k.drift.to_array(),"fork":k.fork.to_array(),"phase":k.phase.to_array()
                        }));
                    }
                    branches.push(points);
                }
                item["stroke"] =
                    json!({"side":studs(path.side),"up":studs(path.up),"branches":branches});
            }
            item["pulse"] = json!({
                "phase":[motion::noise(p.seed),motion::noise(p.seed.wrapping_add(1))],
                "flicker":p.flicker,"impact":p.impact.unwrap_or(-1.),"period":p.period,
            });
        }
        if let Some(g) = style.glow {
            item["core"] = json!(g.core);
            if !matches!(fx, Effect::Light { .. }) && g.spill > 0. {
                let (point, color) = location(self, fx, style, 0.)?;
                item["spill"] = json!({"position":studs(point),"color":color,
                    "range":g.range/0.28,"brightness":g.spill});
                if let Effect::Panel { target, .. } = fx {
                    item["follow"] = json!({"host":host(target)?});
                }
            }
        }
        Ok(())
    }
    pub(crate) fn fx_studio_stats(&self) -> (usize, usize) {
        let mapped = self.fx_filtered(Target::Studio);
        let missing = mapped
            .effects
            .images()
            .keys()
            .filter(|n| !mapped.effects.assets.contains_key(**n))
            .count();
        (mapped.effects.items.len(), missing)
    }
}

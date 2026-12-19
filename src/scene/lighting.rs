//! Optional effect metadata stays out of ordinary scene traversal, geometry
//! budgets and the command history. All mutations replay from the source.
mod anchors;
mod native;
mod output;
mod portable;
use super::*;
use crate::effects::{
    Effect, Effects,
    lighting::{self as motion, Glow, Lens, Pulse, Style},
};
use anchors::{Binding, Pose};
use glam::Mat3;
use output::{Mapping, Target};
use serde_json::{Value, json};

pub(super) const HELP: &str = "fxbind S object id | socket id name | surface id triangle u v | bone joint [keep]
fxunbind S
fxpulse S seed [branches=2 [drift=.025 [flicker=.25 [impact [period=0 [taper=1]]]]]] | off
fxglow S core spill bloom [radius=8 [knee=.68 [focus=1 [range=1.5]]]] | off
fxlens EV [on|off]
fxsample S [second=0 [clip]]
fxpath beam [second=0 [clip]]
fxexposure S [second=0 [EV [az=32 el=25]]]
fxmap S glb|studio|frames auto|omit|native|still [second]|ribbon [fps seconds]|flipbook|sequence [fps seconds]
fxreport glb|studio|frames|trace|static [S [offset]]";

#[derive(Clone, Debug, Default)]
pub(super) struct State {
    layers: BTreeMap<String, Layer>,
    lens: Lens,
    sampled: Option<f32>,
}

impl State {
    /// For a review with lighting locked, retain the current geometry's FX
    /// styles but restore the baseline lighting rig and lens response.
    pub(super) fn preserve_lights(&self, other: &Self) -> Self {
        let mut state = self.clone();
        state.lens = other.lens;
        state.layers.retain(|_, layer| layer.kind != "light");
        for (name, layer) in &other.layers {
            if layer.kind == "light" {
                state.layers.insert(name.clone(), layer.clone());
            }
        }
        state
    }
}

#[derive(Clone, Debug, Default)]
struct Layer {
    kind: &'static str,
    binding: Option<Arc<Binding>>,
    style: Style,
    mappings: BTreeMap<Target, Mapping>,
}
impl Layer {
    fn visual(&self) -> bool {
        self.binding.is_some() || self.style.pulse.is_some() || self.style.glow.is_some()
    }
}

fn kind(fx: &Effect) -> &'static str {
    match fx {
        Effect::Beam { .. } => "beam",
        Effect::Particles { .. } => "particles",
        Effect::Light { .. } => "light",
        Effect::Panel { .. } => "panel",
        Effect::Hologram { .. } => "hologram",
        Effect::Wave { .. } => "wave",
    }
}

fn select(scene: &Scene, selector: &str) -> Res<Vec<String>> {
    if selector != "*" {
        id(selector.strip_suffix('*').unwrap_or(selector))?;
    }
    scene.effects.check_focus(selector)?;
    Ok(scene
        .effects
        .items
        .keys()
        .filter(|name| effects::selected(name, selector))
        .cloned()
        .collect())
}

fn exposure(value: &str) -> Res<f32> {
    let ev = scalar(value)?;
    if !(-12.0..=12.0).contains(&ev) {
        return Err("expected exposure -12..12 EV".into());
    }
    Ok(ev)
}
fn seconds(value: &str) -> Res<f32> {
    let t = scalar(value)?;
    if t < 0. {
        return Err("expected nonnegative seconds".into());
    }
    Ok(t)
}

pub(super) fn edit(s: &mut Scene, fields: &[&str], _dir: &Path) -> Res<bool> {
    let [op, selector, args @ ..] = fields else {
        return Ok(false);
    };
    if *op == "fxlens" {
        let ev = exposure(selector)?;
        let bloom = match args {
            [] | ["on"] => true,
            ["off"] => false,
            _ => return Err("fxlens EV [on|off]".into()),
        };
        Arc::make_mut(&mut s.lighting).lens = Lens { ev, bloom };
        return Ok(true);
    }
    if !matches!(*op, "fxbind" | "fxunbind" | "fxpulse" | "fxglow" | "fxmap") {
        return Ok(false);
    }
    let names = select(s, selector)?;
    let binding = (*op == "fxbind")
        .then(|| Binding::parse(s, args).map(Arc::new))
        .transpose()?;
    let state = Arc::make_mut(&mut s.lighting);
    for name in names {
        let fx = &s.effects.items[&name];
        let layer = state.layers.entry(name.clone()).or_insert_with(|| Layer {
            kind: kind(fx),
            ..Layer::default()
        });
        match (*op, args) {
            ("fxbind", _) => {
                if matches!(fx, Effect::Panel { .. }) {
                    return Err(format!("{name} is already mounted, edit its panel target"));
                }
                layer.binding = binding.clone();
            }
            ("fxunbind", []) => {
                layer
                    .binding
                    .take()
                    .ok_or_else(|| format!("{name} is not bound"))?;
                layer.style.axes = Mat3::IDENTITY;
            }
            ("fxpulse", ["off"]) => layer.style.pulse = None,
            ("fxpulse", _) => layer.style.pulse = Some(Pulse::parse(args)?),
            ("fxglow", ["off"]) => layer.style.glow = None,
            ("fxglow", _) => layer.style.glow = Some(Glow::parse(args)?),
            ("fxmap", [target, recipe @ ..]) => {
                let target = Target::parse(target)?;
                let map = Mapping::parse(target, fx, recipe)?;
                if matches!(map, Mapping::Auto) {
                    layer.mappings.remove(&target);
                } else {
                    layer.mappings.insert(target, map);
                }
            }
            _ => return Err(format!("see help {op}")),
        }
    }
    state
        .layers
        .retain(|_, l| l.visual() || !l.mappings.is_empty());
    Ok(true)
}

pub(super) fn active(s: &Scene) -> bool {
    !s.lighting.layers.is_empty()
}

// Stale links must never silently attach to an unrelated replacement. unfx
// and automatic panel removal also remove their per-destination choices.
pub(super) fn refresh(s: &mut Scene, _fields: &[&str]) -> Res<()> {
    if s.lighting
        .layers
        .keys()
        .any(|id| !s.effects.items.contains_key(id))
    {
        Arc::make_mut(&mut s.lighting)
            .layers
            .retain(|id, _| s.effects.items.contains_key(id));
    }
    let mut check = Pose::new(s, None);
    let mut lights = s
        .effects
        .items
        .values()
        .filter(|e| matches!(e, Effect::Light { .. }))
        .count();
    for (name, layer) in &s.lighting.layers {
        let fx = &s.effects.items[name];
        if kind(fx) != layer.kind {
            return Err(format!(
                "{name} has FX settings, use unfx {name} before changing its kind"
            ));
        }
        if layer.binding.is_some() {
            check.sample(name, fx)?;
        }
        if !matches!(fx, Effect::Light { .. }) && layer.style.glow.is_some_and(|g| g.spill > 0.) {
            lights += 1;
        }
        for (&target, &mapping) in &layer.mappings {
            mapping.check(target, fx)?;
        }
    }
    if lights > 16 {
        return Err("16 lights including FX spill. Set spill to zero on supporting layers".into());
    }
    Ok(())
}

fn location(scene: &Scene, fx: &Effect, style: Style, time: f32) -> Res<(Vec3, [u8; 3])> {
    Ok(match fx {
        Effect::Beam {
            from,
            to,
            bend,
            color,
            ..
        } => {
            let point = if style.pulse.is_some() {
                motion::paths(fx, style, time, 16)[0][8].point
            } else {
                from.lerp(*to, 0.5) + style.axes.z_axis * *bend
            };
            (point, *color)
        }
        Effect::Light {
            position, color, ..
        }
        | Effect::Particles {
            position, color, ..
        }
        | Effect::Hologram {
            position, color, ..
        }
        | Effect::Wave {
            position, color, ..
        } => (*position, *color),
        Effect::Panel { target, face, .. } => {
            let (p, n, ..) = face.frame(&scene.get(target)?.draw(scene));
            (p + n * 0.01, [255; 3])
        }
    })
}

impl Scene {
    fn fx_playback<'a>(&'a self, time: f32, clip: Option<&'a str>) -> Option<(&'a str, f32)> {
        if let Some(clip) = clip {
            return Some((clip, time));
        }
        self.playback
            .as_ref()
            .map(|(id, t)| (id.as_str(), t.unwrap_or(time)))
    }

    pub(crate) fn fx_frame(&self, time: f32, clip: Option<&str>) -> Res<Cow<'_, Scene>> {
        if self.lighting.sampled.is_some() || !self.lighting.layers.values().any(Layer::visual) {
            return Ok(Cow::Borrowed(self));
        }
        if !time.is_finite() || time < 0. {
            return Err("invalid effect sample time".into());
        }
        self.fx_resolved(time, self.fx_playback(time, clip))
            .map(Cow::Owned)
    }

    fn fx_resolved(&self, time: f32, playback: Option<(&str, f32)>) -> Res<Scene> {
        let mut result = self.clone();
        let layers = Arc::make_mut(&mut result.lighting);
        layers.sampled = Some(time);
        let mut pose = Pose::new(self, playback);
        for (name, layer) in &mut layers.layers {
            if !layer.visual() {
                continue;
            }
            let Some(fx) = self.effects.items.get(name) else {
                continue;
            };
            let (mut sample, style) = pose.sample(name, fx)?;
            layer.style = style;
            if let Effect::Light {
                brightness, range, ..
            } = &mut sample
            {
                if let Some(glow) = style.glow {
                    *range = glow.range;
                }
                *brightness = style.glow.map_or(*brightness, |g| g.spill) * style.gain(time);
            }
            result.effects.items.insert(name.clone(), sample);
        }
        Ok(result)
    }

    pub(crate) fn fx_animated(&self) -> bool {
        self.effects.animated()
            || self
                .lighting
                .layers
                .values()
                .any(|l| l.style.pulse.is_some())
    }
    pub(crate) fn fx_needs_shading(&self) -> bool {
        self.lighting.layers.values().any(|l| {
            l.style.pulse.is_some()
                && (l.kind == "light" || l.style.glow.is_some_and(|g| g.spill > 0.))
        })
    }
    pub(crate) fn fx_style(&self, name: &str) -> Style {
        self.lighting
            .layers
            .get(name)
            .map_or_else(Style::default, |l| l.style)
    }
    pub(crate) fn fx_lens(&self) -> Lens {
        self.lighting.lens
    }

    // Spill lights exist only in the shading pass. They do not consume object
    // IDs, become new emitters, alter focus selectors or leak into exports.
    pub(crate) fn fx_lights(&self) -> Cow<'_, Effects> {
        let mut lights = Cow::Borrowed(&self.effects);
        for (name, layer) in &self.lighting.layers {
            let Some(g) = layer.style.glow else {
                continue;
            };
            let Some(fx) = self.effects.items.get(name) else {
                continue;
            };
            if g.spill > 0.
                && !matches!(fx, Effect::Light { .. })
                && let Ok((position, color)) =
                    location(self, fx, layer.style, self.lighting.sampled.unwrap_or(0.))
            {
                lights.to_mut().items.insert(
                    format!("@spill.{name}"),
                    Effect::Light {
                        position,
                        color,
                        range: g.range,
                        brightness: g.spill * layer.style.gain(self.lighting.sampled.unwrap_or(0.)),
                    },
                );
            }
        }
        lights
    }
}

fn probe(s: &Scene, selector: &str, opts: &[&str], path: bool) -> Res<String> {
    if opts.len() > 2 {
        return Err("expected S [second [clip]]".into());
    }
    let time = seconds(opts.first().unwrap_or(&"0"))?;
    let clip = opts.get(1).copied();
    if let Some(id) = clip {
        s.rig.duration(id)?;
    }
    let timed = s.fx_frame(time, clip)?;
    let mut out = serde_json::Map::new();
    if path {
        id(selector)?;
    }
    for name in select(s, selector)? {
        let fx = &timed.effects.items[&name];
        let style = timed.fx_style(&name);
        if path {
            if !matches!(fx, Effect::Beam { .. }) {
                return Err("fxpath expects one beam".into());
            }
            let paths = motion::paths(fx, style, time, 16);
            let branches: Vec<_> = paths
                .into_iter()
                .map(|branch| {
                    branch
                        .into_iter()
                        .map(|k| json!({"point":k.point.to_array(),"width":k.width}))
                        .collect::<Vec<_>>()
                })
                .collect();
            return Ok(json!({"branches":branches,"t":time}).to_string());
        }
        let position = match fx {
            Effect::Beam { from, .. } => *from,
            Effect::Panel { target, face, .. } => face.frame(&timed.get(target)?.draw(&timed)).0,
            _ => location(&timed, fx, style, time)?.0,
        };
        let mut item =
            json!({"kind":kind(fx),"position":position.to_array(),"gain":style.gain(time)});
        if let Some(layer) = timed.lighting.layers.get(&name)
            && let Some(binding) = &layer.binding
        {
            item["bind"] = json!(binding.label());
        }
        if let Some(pulse) = style.pulse {
            item["seed"] = json!(pulse.seed);
        }
        match fx {
            Effect::Beam { to, .. } => item["to"] = json!(to.to_array()),
            Effect::Light {
                brightness, range, ..
            } => {
                item["brightness"] = json!(*brightness);
                item["range"] = json!(*range);
            }
            _ => (),
        }
        if let Some(glow) = style.glow {
            item["core"] = json!(glow.core * style.gain(time));
            item["spill"] = json!(glow.spill * style.gain(time));
            if glow.spill > 0. {
                item["spill_position"] = json!(location(&timed, fx, style, time)?.0.to_array());
            }
        }
        out.insert(name, item);
    }
    Ok(Value::Object(out).to_string())
}

pub(super) fn query(s: &Scene, fields: &[&str]) -> Res<Option<String>> {
    Ok(Some(match fields {
        ["fxsample", selector, opts @ ..] => probe(s, selector, opts, false)?,
        ["fxpath", selector, opts @ ..] => probe(s, selector, opts, true)?,
        ["fxexposure", selector, opts @ ..] if matches!(opts.len(), 0 | 1 | 2 | 4) => {
            let selected = select(s, selector)?;
            if !selected.iter().any(|name| s.fx_style(name).glow.is_some()) {
                return Err("fxexposure requires a selected fxglow layer".into());
            }
            let time = seconds(opts.first().unwrap_or(&"0"))?;
            let ev = opts
                .get(1)
                .map(|v| exposure(v))
                .transpose()?
                .unwrap_or(s.fx_lens().ev);
            let az = scalar(opts.get(2).unwrap_or(&"32"))?;
            let el = scalar(opts.get(3).unwrap_or(&"25"))?;
            if !(-90.0..=90.).contains(&el) {
                return Err("expected elevation -90..90".into());
            }
            s.exposure_report(selector, time, ev, az, el)?
        }
        ["fxreport", target, opts @ ..] if opts.len() <= 2 => output::report(
            s,
            Target::parse(target)?,
            opts.first().copied(),
            opts.get(1).copied(),
            Some(0.),
        )?,
        _ => return Ok(None),
    }))
}

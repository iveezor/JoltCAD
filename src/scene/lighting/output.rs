//! The same per-effect decision gates both package construction and reporting.
//! An unsupported shader must never be described as native playback.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Target {
    Glb,
    Studio,
    Frames,
    Trace,
    Static,
}
const TARGETS: [(&str, Target); 5] = [
    ("glb", Target::Glb),
    ("studio", Target::Studio),
    ("frames", Target::Frames),
    ("trace", Target::Trace),
    ("static", Target::Static),
];
impl Target {
    pub(super) fn parse(name: &str) -> Res<Self> {
        TARGETS
            .iter()
            .find_map(|&(k, v)| (k == name).then_some(v))
            .ok_or_else(|| "expected glb, studio, frames, trace or static".into())
    }
    fn label(self) -> &'static str {
        TARGETS.iter().find(|&&(_, v)| v == self).unwrap().0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Mapping {
    Auto,
    Omit,
    Still(f32),
    Native,
    Ribbon(u32, f32),
    Sequence(u32, f32),
    Flipbook,
    Frames,
}
impl Mapping {
    pub(super) fn parse(target: Target, fx: &Effect, args: &[&str]) -> Res<Self> {
        let result = match args {
            ["auto"] => Self::Auto,
            ["omit"] => Self::Omit,
            ["native"] => Self::Native,
            ["still", opts @ ..] if opts.len() <= 1 => {
                Self::Still(seconds(opts.first().unwrap_or(&"0"))?)
            }
            ["flipbook"] => Self::Flipbook,
            ["sequence"] if target == Target::Frames => Self::Frames,
            [op @ ("ribbon" | "sequence"), opts @ ..] if opts.len() <= 2 => {
                let fps = crate::parse::count(opts.first().unwrap_or(&"24"), 1, 60, "fps")
                    .map_err(|_| "expected 1..60 fps")? as u32;
                let duration = seconds(opts.get(1).unwrap_or(&"1"))?;
                if !(2.0..=256.).contains(&(duration * fps as f32).ceil()) {
                    return Err("expected 2..256 FX samples".into());
                }
                if *op == "ribbon" {
                    Self::Ribbon(fps, duration)
                } else {
                    Self::Sequence(fps, duration)
                }
            }
            _ => return Err("see help fxmap".into()),
        };
        result.check(target, fx)?;
        Ok(result)
    }
    pub(super) fn check(self, target: Target, fx: &Effect) -> Res<()> {
        let allowed = match (target, self) {
            (Target::Glb | Target::Studio | Target::Frames, Self::Auto | Self::Omit)
            | (Target::Glb, Self::Still(_))
            | (Target::Studio, Self::Native)
            | (Target::Frames, Self::Frames) => true,
            (Target::Glb, Self::Native) => matches!(fx, Effect::Light { .. }),
            (Target::Glb, Self::Ribbon(..)) => {
                matches!(fx, Effect::Beam { .. } | Effect::Wave { .. })
            }
            (Target::Glb, Self::Sequence(..)) => !matches!(fx, Effect::Light { .. }),
            (Target::Glb, Self::Flipbook) => {
                matches!(fx, Effect::Panel { sheet, .. } | Effect::Hologram { sheet, .. } if sheet.fps > 0.)
            }
            _ => false,
        };
        allowed.then_some(()).ok_or_else(|| {
            format!(
                "unsupported {} mapping for {}, use fxreport {}",
                target.label(),
                kind(fx),
                target.label()
            )
        })
    }
}

impl Scene {
    pub(crate) fn fx_frames(&self) -> Cow<'_, Scene> {
        self.fx_filtered(Target::Frames)
    }
    pub(super) fn fx_filtered(&self, target: Target) -> Cow<'_, Scene> {
        if !self
            .lighting
            .layers
            .values()
            .any(|l| l.mappings.get(&target) == Some(&Mapping::Omit))
        {
            return Cow::Borrowed(self);
        }
        let mut copy = self.clone();
        copy.effects
            .items
            .retain(|name, _| self.fx_mapping(name, target) != Mapping::Omit);
        Cow::Owned(copy)
    }
    pub(crate) fn fx_glb_group(
        &self,
        id: &str,
        effect: &Effect,
        time: Option<f32>,
    ) -> Option<&'static str> {
        if matches!(effect, Effect::Panel { .. }) && time.is_none() {
            return Some("omitted.panels");
        }
        match self.fx_mapping(id, Target::Glb) {
            Mapping::Still(_) => Some("baked.stills"),
            Mapping::Ribbon(..) => Some("animated.ribbons"),
            Mapping::Sequence(..) => Some("animated.sequences"),
            Mapping::Flipbook => Some("animated.flipbooks"),
            Mapping::Native => Some("native.lights"),
            Mapping::Omit if matches!(effect, Effect::Panel { .. }) => Some("omitted.panels"),
            _ => None,
        }
    }
    pub(super) fn fx_mapping(&self, id: &str, target: Target) -> Mapping {
        self.lighting
            .layers
            .get(id)
            .and_then(|l| l.mappings.get(&target))
            .copied()
            .unwrap_or(Mapping::Auto)
    }
    pub(crate) fn fx_glb_report(
        &self,
        target: &str,
        selector: Option<&str>,
        offset: Option<&str>,
        time: Option<f32>,
    ) -> Res<String> {
        report(self, Target::parse(target)?, selector, offset, time)
    }
}

fn suggest(name: &str, fx: &Effect, target: Target, recipe: &str) -> String {
    match recipe {
        r if r.starts_with("glb ") => format!("fxmap {name} {r}"),
        "wave-still" => match *fx {
            Effect::Wave {
                delay, duration, ..
            } if motion::wave_sample(fx, delay + duration * 0.25).is_some() => {
                format!("fxmap {name} glb still {}", delay + duration * 0.25)
            }
            _ => "help wave".into(),
        },
        "auto" => format!("fxmap {name} {} auto", target.label()),
        "asset" => format!("asset {} IMAGE_ID", fx.image().unwrap().file),
        "frames" => "frames fx:1 FXDelivery".into(),
        _ => recipe.into(),
    }
}

fn effect_line(
    s: &Scene,
    name: &str,
    target: Target,
    time: Option<f32>,
    clips: &[String],
    keyed: usize,
    trace_blocked: bool,
) -> String {
    let fx = &s.effects.items[name];
    let layer = s.lighting.layers.get(name);
    let bound = layer.and_then(|l| l.binding.as_deref());
    let (pulse, glow) = (
        layer.is_some_and(|l| l.style.pulse.is_some()),
        layer.and_then(|l| l.style.glow),
    );
    let moving = pulse
        || (keyed > 0 && bound.is_some_and(|b| b.joint(s).is_some() || b.smooth(s)))
        || match fx {
            Effect::Panel { sheet, .. } => sheet.fps > 0.,
            Effect::Beam { speed, .. } => *speed != 0.,
            Effect::Light { .. } => false,
            _ => true,
        };
    let (mut loss, mut recipe, map) = (Vec::new(), "", s.fx_mapping(name, target));
    let (action, playback) = match (target, map) {
        (_, Mapping::Omit) => {
            loss.push("explicit");
            recipe = "auto";
            ("omit".into(), "none")
        }
        (Target::Glb, _) if matches!(fx, Effect::Panel { .. }) && time.is_none() => {
            loss.push("panels-off");
            recipe = "panels=0";
            ("omit".into(), "none")
        }
        (Target::Glb, Mapping::Auto) if matches!(fx, Effect::Panel { .. }) => {
            if matches!(fx, Effect::Panel { sheet, .. } if sheet.fps > 0.) {
                loss.push("sheet-motion");
                recipe = "glb flipbook";
            }
            (format!("panel@{}", time.unwrap_or(0.)), "still")
        }
        (Target::Glb, Mapping::Still(t)) => {
            if moving {
                loss.push("motion");
            }
            if matches!(fx, Effect::Light { .. }) {
                loss.push("illumination");
                recipe = "glb native";
            }
            (format!("bake@{t}"), "still")
        }
        (Target::Glb, Mapping::Native) => {
            if bound.is_some_and(|b| b.smooth(s)) {
                loss.push("skinned-motion");
                recipe = "frames";
            }
            if pulse {
                loss.push("intensity-motion");
                recipe = "frames";
            }
            (
                "KHR_lights_punctual".into(),
                if bound.and_then(|b| b.joint(s)).is_some() && keyed > 0 {
                    "rig"
                } else {
                    "still"
                },
            )
        }
        (Target::Glb, Mapping::Ribbon(fps, d)) => (format!("ribbon@{fps}/{d}s"), "STEP"),
        (Target::Glb, Mapping::Sequence(fps, d)) => (format!("sequence@{fps}/{d}s"), "STEP"),
        (Target::Glb, Mapping::Flipbook) => ("flipbook".into(), "STEP"),
        (Target::Studio, _) => {
            if bound.is_some_and(|b| b.smooth(s)) {
                loss.push("skinned-anchor");
                recipe = "frames";
            }
            let missing = fx
                .image()
                .is_some_and(|img| !s.effects.assets.contains_key(&img.file));
            if missing {
                loss.push("asset-id");
                recipe = "asset";
            }
            if pulse && matches!(fx, Effect::Particles { .. }) {
                loss.push("particle-randomness");
            }
            if glow.is_some_and(|g| g.core > 0.) && matches!(fx, Effect::Light { .. }) {
                loss.push("visible-core");
            }
            let native = match fx {
                Effect::Light { .. } => "PointLight",
                Effect::Beam { .. } => "Beam",
                Effect::Wave { .. } => "Beam-ring",
                Effect::Particles { .. } => "ParticleEmitter",
                Effect::Panel { .. } => "SurfaceGui",
                Effect::Hologram { .. } => "BillboardGui",
            };
            (
                native.into(),
                if missing {
                    "needs-asset"
                } else if moving {
                    "native"
                } else {
                    "still"
                },
            )
        }
        (Target::Frames, _) if s.effects.mode != effects::Mode::Solid => {
            ("PNG-sequence".into(), "baked")
        }
        (Target::Trace, _) if trace_blocked => {
            loss.push("non-light-FX");
            recipe = "frames";
            ("blocked".into(), "none")
        }
        (Target::Trace, _) => {
            if glow.is_some_and(|g| g.core > 0.) {
                loss.push("visible-core");
            }
            ("point@0".into(), "still")
        }
        _ => {
            loss.push(if target == Target::Frames {
                "solid"
            } else {
                "unsupported"
            });
            recipe = match (target, fx) {
                (Target::Frames, _) => "lighting studio",
                (Target::Glb, Effect::Wave { .. })
                    if !(0..16).any(|i| motion::wave_sample(fx, i as f32 / 16.).is_some()) =>
                {
                    "wave-still"
                }
                (Target::Glb, Effect::Beam { .. } | Effect::Wave { .. }) => "glb ribbon 16 1",
                (Target::Glb, Effect::Light { .. }) => "glb native",
                (Target::Glb, Effect::Particles { .. } | Effect::Hologram { .. }) => {
                    "glb sequence 16 1"
                }
                _ => "frames",
            };
            ("omit".into(), "none")
        }
    };
    if let Some(g) = glow
        && target != Target::Frames
        && playback != "none"
    {
        let baked = target == Target::Glb
            && matches!(map, Mapping::Still(..) | Mapping::Sequence(..))
            && !matches!(fx, Effect::Panel { .. });
        if !baked && g.bloom * g.focus > 0. {
            loss.push("lens");
        }
        if target == Target::Glb && map != Mapping::Native && g.spill > 0. {
            loss.push("spill");
        }
        if target == Target::Glb && map == Mapping::Native && g.core > 0. {
            loss.push("visible-core");
        }
    }
    if target == Target::Glb && playback != "none" {
        match fx {
            Effect::Hologram { .. } => {
                loss.push("billboard");
                if map == Mapping::Flipbook {
                    loss.push("scan-pulse");
                }
            }
            Effect::Panel { .. } if pulse || glow.is_some() => loss.push("panel-style"),
            Effect::Particles { .. } => loss.push("fixed-card"),
            _ => {}
        }
        if bound.is_some_and(|b| b.smooth(s)) && playback == "STEP" && clips.len() > 1 {
            loss.push("single-clip-only");
        }
        if let Mapping::Ribbon(fps, d) | Mapping::Sequence(fps, d) = map
            && clips.iter().any(|id| {
                s.rig
                    .duration(id)
                    .is_ok_and(|t| t < d || t * fps as f32 <= 1.)
            })
        {
            loss.push("clip-trims-samples");
        }
    }
    if !loss.is_empty() && recipe.is_empty() && target != Target::Frames {
        recipe = "frames";
    }
    let mut line = format!("{} {name} action={action} playback={playback}", kind(fx));
    if let Some(binding) = bound {
        line += &format!(" bind=[{}]", binding.label());
    }
    if !loss.is_empty() {
        line += &format!(" loss={}", loss.join(","));
    }
    if !recipe.is_empty() {
        line += &format!(" try={}", suggest(name, fx, target, recipe));
    }
    line
}

pub(super) fn report(
    s: &Scene,
    target: Target,
    selector: Option<&str>,
    offset: Option<&str>,
    time: Option<f32>,
) -> Res<String> {
    let start = offset
        .unwrap_or("0")
        .parse::<usize>()
        .map_err(|_| "invalid FX offset")?;
    let names: Vec<String> = match selector {
        Some(sel) if sel != "*" => select(s, sel)?,
        _ => s.effects.items.keys().cloned().collect(),
    };
    let clips = s.rig.selection(None)?;
    let mut out = format!(
        "target={} effects={} animations={} source=retained",
        target.label(),
        names.len(),
        clips.len()
    );
    let rig_target = matches!(target, Target::Glb | Target::Studio);
    if s.objects.is_empty() && rig_target {
        out += " blocked=no-geometry";
    }
    let trace_blocked = target == Target::Trace
        && s.effects
            .items
            .values()
            .any(|e| !matches!(e, Effect::Light { .. }));
    if trace_blocked {
        out += " blocked=non-light-FX";
    }
    let keyed = clips.iter().try_fold(0usize, |n, c| {
        s.rig.fx_has_keys(c).map(|k| n + usize::from(k))
    })?;
    if keyed < clips.len() && rig_target {
        out += " blocked=empty-clip";
    }
    if target == Target::Glb {
        match s.fx_glb_budget(&clips, time.is_some()) {
            Ok((samples, tracks)) if samples > 0 => {
                out += &format!(" samples={samples}/1024 tracks={tracks}/8192")
            }
            Err(reason) => out += &format!(" blocked={reason}"),
            _ => {}
        }
    }
    let warnings = s.finish_warnings(target.label());
    if !warnings.is_empty() {
        out.push('\n');
        out.push_str(&warnings);
    }
    let mut lines: Vec<String> = names
        .iter()
        .map(|n| effect_line(s, n, target, time, &clips, keyed, trace_blocked))
        .collect();
    let root = (keyed < clips.len() && rig_target)
        .then(|| {
            s.rig
                .fx_joints(None)
                .map(|j| j.into_iter().next().map(|(n, _)| n))
        })
        .transpose()?
        .flatten();
    for clip in &clips {
        let (playback, hint) = match target {
            Target::Glb | Target::Studio if !s.rig.fx_has_keys(clip)? => (
                "none",
                format!(
                    " loss=no-keys try=key {clip} {} 0 0 0 0",
                    root.as_deref().unwrap_or("Root")
                ),
            ),
            Target::Glb | Target::Studio => ("skeletal", String::new()),
            Target::Frames => ("baked", String::new()),
            _ => (
                "none",
                format!(" loss=static-only try=frames {clip} FXDelivery"),
            ),
        };
        lines.push(format!(
            "animation {clip} playback={playback} duration={}{hint}",
            s.rig.duration(clip)?
        ));
    }
    if start > lines.len() {
        return Err("FX offset out of range".into());
    }
    for (i, line) in lines.iter().enumerate().skip(start) {
        if out.len() + line.len() > 21000 {
            let panels = if target == Target::Glb {
                time.map_or_else(|| " panels=off".into(), |t| format!(" panels={t}"))
            } else {
                String::new()
            };
            out += &format!(
                "\nnext=glb_check target={} fx={} offset={i}{panels}",
                target.label(),
                selector.unwrap_or("*")
            );
            break;
        }
        out.push('\n');
        out.push_str(line);
    }
    Ok(out)
}

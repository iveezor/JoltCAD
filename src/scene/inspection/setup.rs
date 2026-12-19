//! Locks own the parameters used to review a revision. A later camera, lamp
//! or palette edit can therefore be measured without changing the reference.
use super::*;
use crate::effects::{Effect, Effects};
use crate::view::Saved;
use ring::digest::{Context, SHA256};

pub(super) fn options<'a>(tokens: &'a [&str], keys: &[&str]) -> Res<BTreeMap<&'a str, &'a str>> {
    let mut map = BTreeMap::new();
    for token in tokens {
        let (k, v) = token.split_once('=').ok_or("expected key=value")?;
        if !keys.contains(&k) || v.is_empty() || map.insert(k, v).is_some() {
            return Err(format!("invalid or duplicate option {k:.40}"));
        }
    }
    Ok(map)
}

pub(super) fn number(s: &str, min: f32, max: f32) -> Res<f32> {
    scalar(s).and_then(|v| {
        (min..=max)
            .contains(&v)
            .then_some(v)
            .ok_or_else(|| format!("expected a number in {min}..{max}"))
    })
}

pub(super) fn count(s: &str, min: usize, max: usize) -> Res<usize> {
    s.parse::<usize>()
        .ok()
        .filter(|v| (min..=max).contains(v))
        .ok_or_else(|| format!("expected integer in {min}..{max}"))
}

pub(super) fn split<const N: usize>(s: &str, delim: char) -> Res<[&str; N]> {
    s.split(delim)
        .take(N + 1)
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| format!("expected {N} values separated by {delim}"))
}

pub(super) fn toggle(token: &str) -> Res<bool> {
    match token {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err("expected on or off".into()),
    }
}

pub(super) fn name_list<T>(map: &BTreeMap<String, T>) -> Value {
    json!(map.keys().collect::<Vec<_>>())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Transform {
    Srgb,
    Neutral,
    Filmic,
}

impl Transform {
    fn parse(token: &str) -> Res<Self> {
        match token {
            "srgb" => Ok(Self::Srgb),
            "neutral" => Ok(Self::Neutral),
            "filmic" => Ok(Self::Filmic),
            _ => Err("transform must be srgb, neutral or filmic".into()),
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Srgb => "srgb",
            Self::Neutral => "neutral",
            Self::Filmic => "filmic",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Panel {
    pub az: f32,
    pub el: f32,
    pub distance: f32,
    pub width: f32,
    pub height: f32,
    pub radiance: f32,
    pub color: [u8; 3],
    pub card: bool,
}
impl Panel {
    fn parse(token: &str, kind: &str) -> Res<Self> {
        let [az, el, d, w, h, energy, color] = split(token, ',')?;
        if color.len() != 6 || !color.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("panel needs RRGGBB".into());
        }
        let rgb = u32::from_str_radix(color, 16)
            .map_err(|_| "panel color")?
            .to_be_bytes();
        let width = number(w, 0.0001, 10000.)?;
        let height = number(h, 0.0001, 10000.)?;
        if kind == "strip" && width.max(height) < 3. * width.min(height) {
            return Err("strip long side must be at least 3x the short side".into());
        }
        Ok(Self {
            az: number(az, -360., 360.)?,
            el: number(el, -90., 90.)?,
            distance: number(d, 0.001, 1e5)?,
            width,
            height,
            radiance: number(energy, 0., 1e4)?,
            color: [rgb[1], rgb[2], rgb[3]],
            card: kind == "card",
        })
    }
    fn json(&self) -> Value {
        json!({"azimuth":self.az,"elevation":self.el,"distance_m":self.distance,
            "size_m":[self.width,self.height],"radiance":self.radiance,"srgb":self.color,
            "reflect_only":self.card})
    }
}
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Look {
    pub base: String,
    pub rotate: f32,
    pub ev: f32,
    pub transform: Transform,
    pub panels: Vec<Panel>,
    pub chart: bool,
}

impl Look {
    pub fn preset(token: &str) -> Res<Self> {
        if !matches!(token, "scene" | "studio" | "daylight" | "strip") {
            return Err("expected scene, studio, daylight, strip or @profile".into());
        }
        Ok(Self {
            base: token.to_owned(),
            rotate: 0.,
            ev: 0.,
            transform: Transform::Neutral,
            panels: Vec::new(),
            chart: false,
        })
    }
    pub fn parse(base: &str, args: &[&str]) -> Res<Self> {
        let mut profile = Self::preset(base)?;
        let mut seen = BTreeSet::new();
        for word in args {
            let (k, v) = word.split_once('=').ok_or("lookdev expects key=value")?;
            if matches!(k, "area" | "strip" | "card") {
                if profile.panels.len() >= 8 {
                    return Err("at most eight extra panels".into());
                }
                profile.panels.push(Panel::parse(v, k)?);
                continue;
            }
            if !seen.insert(k) {
                return Err("duplicate lookdev setting".into());
            }
            match k {
                "rotate" => profile.rotate = number(v, -360., 360.)?,
                "ev" => profile.ev = number(v, -12., 12.)?,
                "transform" => profile.transform = Transform::parse(v)?,
                "chart" => profile.chart = toggle(v)?,
                _ => return Err(format!("unknown lookdev setting {k:.32}")),
            }
        }
        Ok(profile)
    }
    pub fn json(&self) -> Value {
        json!({"base":self.base,"rotate":self.rotate,"ev":self.ev,
            "transform":self.transform.name(),"chart":self.chart,
            "panels":self.panels.iter().map(Panel::json).collect::<Vec<_>>()})
    }
}

#[derive(Clone, Debug)]
pub(super) struct Override {
    pub selector: String,
    pub name: String,
    pub mat: Material,
    pub signature: String,
}

fn finish(ctx: Context) -> String {
    ctx.finish()
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub(super) fn geometry_key(m: &Mesh) -> String {
    let mut hash = Context::new(&SHA256);
    hash.update(&(m.positions.len() as u64).to_le_bytes());
    hash.update(bytemuck::cast_slice(&m.positions));
    hash.update(bytemuck::cast_slice(&m.indices));
    finish(hash)
}

fn material_key(m: &Material) -> String {
    material_signature(m, &mut HashMap::new())
}

fn material_signature(
    m: &Material,
    images: &mut HashMap<*const Texture, ring::digest::Digest>,
) -> String {
    let mut ctx = Context::new(&SHA256);
    ctx.update(bytemuck::cast_slice(&m.color));
    ctx.update(&m.metallic.to_le_bytes());
    ctx.update(&m.roughness.to_le_bytes());
    ctx.update(bytemuck::cast_slice(&m.subsurface.key()));
    ctx.update(&[m.maps.fixed_uv as u8]);
    ctx.update(&[m.finish.is_some() as u8]);
    if let Some(f) = &m.finish {
        ctx.update(bytemuck::cast_slice(&f.factors()));
    }
    let extra = m.finish.iter().flat_map(|f| f.channels());
    for (k, t) in m.channels().into_iter().chain(extra).enumerate() {
        ctx.update(&[k as u8, t.is_some() as u8]);
        if let Some(t) = t {
            ctx.update(&t.width.to_le_bytes());
            ctx.update(&t.height.to_le_bytes());
            ctx.update(&(t.rgb.len() as u64).to_le_bytes());
            let digest = images
                .entry(Arc::as_ptr(t))
                .or_insert_with(|| ring::digest::digest(&SHA256, &t.rgb));
            ctx.update(digest.as_ref());
        }
    }
    finish(ctx)
}

#[derive(Clone, Debug)]
pub(super) struct Snapshot {
    pub model: String,
    pub material: String,
    pub effects: String,
}
impl Snapshot {
    pub fn capture(s: &Scene) -> Self {
        let mut model = Context::new(&SHA256);
        let mut material = Context::new(&SHA256);
        let mut meshes = HashMap::new();
        let mut mats = HashMap::new();
        let mut images = HashMap::new();
        for (name, o) in s.objects.iter() {
            model.update(&[name.len() as u8]);
            model.update(name.as_bytes());
            model.update(bytemuck::cast_slice(&o.draw(s).matrix.to_cols_array()));
            let digest = meshes.entry(Arc::as_ptr(&o.mesh)).or_insert_with(|| {
                let mut mesh = Context::new(&SHA256);
                mesh.update(geometry_key(&o.mesh).as_bytes());
                mesh.update(bytemuck::cast_slice(&o.mesh.normals));
                mesh.update(bytemuck::cast_slice(&o.mesh.uvs));
                mesh.finish()
            });
            model.update(digest.as_ref());
            material.update(&[name.len() as u8]);
            material.update(name.as_bytes());
            material.update(&[o.mat.len() as u8]);
            material.update(o.mat.as_bytes());
            material.update(
                mats.entry(&o.mat)
                    .or_insert_with(|| material_signature(&s.materials[&o.mat], &mut images))
                    .as_bytes(),
            );
        }
        if s.has_topology() {
            // A material boundary may split a single source into multiple
            // render slots. Include slot surfaces and hidden cutter state.
            for ((source, first, _), d) in s.topology_draw_ranges().into_iter().zip(s.items()) {
                model.update(&(source as u64).to_le_bytes());
                model.update(&(first as u64).to_le_bytes());
                model.update(&(d.mesh.indices.len() as u64).to_le_bytes());
                material.update(material_signature(&d.mat, &mut images).as_bytes());
            }
        }
        let mut effects = Context::new(&SHA256);
        let mut artwork = HashSet::new();
        for (name, effect) in &s.effects.items {
            if matches!(effect, Effect::Light { .. }) {
                continue;
            }
            let command = s
                .effects
                .query(&["effects", name])
                .expect("effect from this scene");
            effects.update(&(command.len() as u64).to_le_bytes());
            effects.update(command.as_bytes());
            if let Some(image) = effect.image()
                && artwork.insert(Arc::as_ptr(image))
            {
                effects.update(&image.width.to_le_bytes());
                effects.update(&image.height.to_le_bytes());
                effects.update(&image.rgba);
            }
        }
        // Exclude point-light controllers and the FX lens. They are
        // reported independently from edits to the live effect recipes.
        effects.update(controller_key(&s.lighting.preserve_lights(&Default::default())).as_bytes());
        Self {
            model: finish(model),
            material: finish(material),
            effects: finish(effects),
        }
    }
}

fn pose_key(s: &Scene, clip: Option<&str>, time: f32) -> Res<Option<String>> {
    let Some(clip) = clip else {
        return Ok(None);
    };
    let mut digest = Context::new(&SHA256);
    for (name, d) in s.rig.pose(&s.draws(), clip, time)? {
        if !s.rig.is_bound(&name) {
            continue;
        }
        digest.update(&[name.len() as u8]);
        digest.update(name.as_bytes());
        digest.update(bytemuck::cast_slice(&d.matrix.to_cols_array()));
        digest.update(bytemuck::cast_slice(&d.mesh.positions));
        digest.update(bytemuck::cast_slice(&d.mesh.normals));
    }
    Ok(Some(finish(digest)))
}

pub(super) fn light_values(fx: &Effects) -> Value {
    let points:Vec<_> = fx.items.iter().filter_map(|(id,e)| match e {
        Effect::Light{position,color,range,brightness} => Some(json!({
            "name":id,"position":position.to_array(),"color":color,"range":range,"brightness":brightness
        })),
        _ => None,
    }).collect();
    json!({"mode":format!("{:?}",fx.mode),"clock":fx.clock,"brightness":fx.brightness,
        "ambient":fx.ambient,"points":points})
}

fn controllers(s: &Scene) -> lighting::State {
    lighting::State::default().preserve_lights(&s.lighting)
}

// These values are compared in-process after command replay. The journal
// contains the original binding, pulse and lens commands, never this key.
fn controller_key(lights: &lighting::State) -> String {
    let mut hash = Context::new(&SHA256);
    hash.update(format!("{lights:?}").as_bytes());
    finish(hash)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Cut {
    pub axis: usize,
    pub plane: f32,
    pub sign: f32,
}
impl Cut {
    fn parse(token: &str) -> Res<Self> {
        let [axis, level, side] = split(token, ',')?;
        Ok(Self {
            axis: match axis {
                "x" => 0,
                "y" => 1,
                "z" => 2,
                _ => return Err("cut needs x, y or z".into()),
            },
            plane: scalar(level)?,
            sign: match side {
                "+" => 1.,
                "-" => -1.,
                _ => return Err("cut side must be + or -".into()),
            },
        })
    }
}

#[derive(Clone, Debug)]
pub(super) struct Lock {
    pub name: String,
    pub kind: String,
    pub camera_name: String,
    pub camera: Saved,
    pub film: (usize, usize),
    pub crop: [usize; 4],
    pub clip: Option<String>,
    pub time: f32,
    pub duration: f32,
    pub frames: usize,
    pub temporal: usize,
    pub shutter: f32,
    pub samples: usize,
    pub seed: u32,
    pub budget: usize,
    pub texels: usize,
    pub look_name: String,
    pub look: Look,
    source_profile: Option<Look>,
    source_playback: Option<(String, Option<f32>)>,
    pub lights: Effects,
    controllers: Arc<lighting::State>,
    controller_key: String,
    pub snapshot: Snapshot,
    pose: Option<String>,
    pub overrides: Vec<Override>,
    pub isolate: Option<String>,
    pub cut: Option<Cut>,
    pub focus: Option<Vec3>,
    pub zoom: f32,
    pub fx: bool,
}

impl Lock {
    pub fn parse(s: &Scene, name: &str, camera_name: &str, kind: &str, args: &[&str]) -> Res<Self> {
        id(name)?;
        let camera = *s.cameras.get(camera_name).ok_or("unknown saved camera")?;
        if !matches!(kind, "full" | "profile" | "detail" | "turntable") {
            return Err("expected full, profile, detail or turntable".into());
        }
        if args.len() > 40 {
            return Err("too many lockview arguments".into());
        }
        let mut overrides = Vec::new();
        let mut keys = Vec::new();
        for &word in args {
            if let Some(v) = word.strip_prefix("mat=") {
                let [selector, key] = split(v, ':')?;
                if overrides.len() >= 8 {
                    return Err("at most eight material overrides".into());
                }
                s.select(selector)?;
                let mut mat = s
                    .materials
                    .get(key)
                    .ok_or("unknown override material")?
                    .clone();
                mat.name = Some(Arc::from(key));
                overrides.push(Override {
                    selector: selector.into(),
                    name: key.into(),
                    signature: material_key(&mat),
                    mat,
                });
            } else {
                keys.push(word);
            }
        }
        let opts = options(
            &keys,
            &[
                "size",
                "crop",
                "clip",
                "t",
                "duration",
                "frames",
                "temporal",
                "samples",
                "shutter",
                "seed",
                "budget",
                "texels",
                "look",
                "ev",
                "transform",
                "rotate",
                "cut",
                "isolate",
                "focus",
                "zoom",
                "fx",
            ],
        )?;
        let get = |key| opts.get(key).copied();
        let film = if let Some(v) = get("size") {
            let [x, y] = split(v, 'x')?;
            (count(x, 1, 4096)?, count(y, 1, 4096)?)
        } else {
            view::size(camera)
        };
        if film.0 * film.1 > 8 * 1024 * 1024 {
            return Err("film exceeds 8 MP".into());
        }
        let crop = if let Some(v) = get("crop") {
            let [x, y, w, h] = split(v, ',')?;
            [
                count(x, 0, 4095)?,
                count(y, 0, 4095)?,
                count(w, 1, 4096)?,
                count(h, 1, 4096)?,
            ]
        } else {
            [0, 0, film.0, film.1]
        };
        if crop[0] + crop[2] > film.0 || crop[1] + crop[3] > film.1 {
            return Err("crop outside film".into());
        }
        let (clip, pose_time) = match get("clip") {
            Some("rest") => (None, None),
            Some(v) => (Some(v.to_owned()), None),
            None => s
                .playback
                .clone()
                .map_or((None, None), |(c, t)| (Some(c), t)),
        };
        let clip_duration = clip.as_deref().map(|c| s.rig.duration(c)).transpose()?;
        let time = get("t")
            .map(|v| number(v, 0., 1e4))
            .transpose()?
            .or(pose_time)
            .unwrap_or(0.);
        if !time.is_finite() || time > 1e4 {
            return Err("time outside 0..10000 seconds".into());
        }
        let duration = get("duration")
            .map(|v| number(v, 0.0001, 600.))
            .transpose()?
            .or(clip_duration)
            .unwrap_or(2.);
        let frames = count(
            get("frames").unwrap_or(if kind == "turntable" { "24" } else { "1" }),
            1,
            600,
        )?;
        let temporal = count(get("temporal").unwrap_or("1"), 1, 16)?;
        let samples = count(get("samples").unwrap_or("4"), 1, 128)?;
        let shutter = number(get("shutter").unwrap_or("0"), 0., 1.)?;
        if (temporal > 1) != (shutter > 0.) {
            return Err(
                "use temporal=2..16 with shutter=(0,1], or temporal=1 with shutter=0".into(),
            );
        }
        let look_name = get("look").unwrap_or("scene");
        let mut look = if let Some(k) = look_name.strip_prefix('@') {
            s.inspection
                .looks
                .get(k)
                .ok_or("unknown lookdev profile")?
                .clone()
        } else {
            Look::preset(look_name)?
        };
        let source_profile = look_name.starts_with('@').then(|| look.clone());
        if let Some(v) = get("rotate") {
            look.rotate = number(v, -360., 360.)?;
        }
        if let Some(v) = get("transform") {
            look.transform = Transform::parse(v)?;
        }
        look.ev = if let Some(v) = get("ev") {
            number(v, -12., 12.)?
        } else {
            view::exposure(camera) + look.ev
        };
        if !(-12.0..=12.).contains(&look.ev) {
            return Err("combined exposure must be within ±12 EV".into());
        }
        let mut lights = s.effects.clone();
        lights
            .items
            .retain(|_, e| matches!(e, Effect::Light { .. }));
        lights.assets.clear();
        let controllers = Arc::new(controllers(s));
        let isolate = get("isolate")
            .map(|v| {
                s.select(v)?;
                Ok::<_, String>(v.to_owned())
            })
            .transpose()?;
        let focus = get("focus")
            .map(|v| {
                let m = mark(s, v)?;
                let items = posed(s, clip.as_deref(), time)?;
                m.anchor.position(s, &items)
            })
            .transpose()?;
        let lock = Self {
            name: name.into(),
            kind: kind.into(),
            camera_name: camera_name.into(),
            camera,
            film,
            crop,
            pose: pose_key(s, clip.as_deref(), time)?,
            clip,
            time,
            duration,
            frames,
            temporal,
            samples,
            shutter,
            seed: get("seed")
                .unwrap_or("1")
                .parse()
                .map_err(|_| "expected u32 seed")?,
            budget: count(get("budget").unwrap_or("20000"), 1, MAX_TRIS)?,
            texels: count(get("texels").unwrap_or("1024"), 1, 16384)?,
            look_name: look_name.into(),
            look,
            lights,
            source_profile,
            source_playback: s.playback.clone(),
            controller_key: controller_key(&controllers),
            controllers,
            snapshot: Snapshot::capture(s),
            overrides,
            isolate,
            cut: get("cut").map(Cut::parse).transpose()?,
            focus,
            zoom: number(get("zoom").unwrap_or("1"), 0.01, 100.)?,
            fx: toggle(get("fx").unwrap_or("on"))?,
        };
        lock.check_time()?;
        Ok(lock)
    }

    pub fn size(&self) -> (usize, usize) {
        (self.crop[2], self.crop[3])
    }

    pub fn apply_overrides(&self, s: &Scene, items: &mut [Draw]) {
        if self.overrides.is_empty() {
            return;
        }
        let names = s.objects.keys().collect::<Vec<_>>();
        for ((slot, _, _), d) in s.topology_draw_ranges().into_iter().zip(items) {
            let name = names[slot];
            for o in &self.overrides {
                if effects::selected(name, &o.selector) {
                    d.mat = o.mat.clone();
                }
            }
        }
    }

    pub fn projection(&self, phase: f32) -> Projection {
        let degrees = if self.kind == "turntable" {
            phase * 360.
        } else {
            0.
        };
        Projection::camera(
            self.camera,
            self.film,
            self.crop,
            degrees,
            self.focus,
            self.zoom,
        )
    }

    pub fn json(&self) -> Value {
        let camera: Value =
            serde_json::from_str(&self.camera.json()).expect("saved camera produces JSON");
        json!({
            "lock":self.name,"kind":self.kind,"camera_name":self.camera_name,"camera":camera,
            "film":self.film,"crop":self.crop,"output":self.size(),"focus":self.focus.map(|p|p.to_array()),"zoom":self.zoom,
            "clip":self.clip,"t":self.time,"duration":self.duration,"frames":self.frames,
            "samples":self.samples,"shutter":self.shutter,"temporal":self.temporal,"seed":self.seed,
            "texels":self.texels,"budget":self.budget,"look_name":self.look_name,"look":self.look.json(),
            "lighting":light_values(&self.lights),"light_controls":self.controller_key,"fx":self.fx,
            "model":self.snapshot.model,"materials":self.snapshot.material,"effects":self.snapshot.effects,"pose":self.pose,
            "overrides":self.overrides.iter().map(|o|json!({"selector":o.selector,"material":o.name,"signature":o.signature})).collect::<Vec<_>>(),
            "isolate":self.isolate,"cut":self.cut.map(|c|json!({"axis":c.axis,"plane":c.plane,"side":c.sign}))
        })
    }

    pub fn changes(&self, s: &Scene, second: Option<&Self>) -> Value {
        let live;
        let snapshot = if let Some(v) = second {
            &v.snapshot
        } else {
            live = Snapshot::capture(s);
            &live
        };
        let camera = second
            .map(|x| &x.camera)
            .or_else(|| s.cameras.get(&self.camera_name));
        let lighting = second.map_or(&s.effects, |x| &x.lights);
        let framing = camera.is_none_or(|c| !view::same_camera(*c, self.camera))
            || second.is_some_and(|b| {
                b.film != self.film
                    || b.crop != self.crop
                    || b.kind != self.kind
                    || b.focus != self.focus
                    || b.zoom != self.zoom
            });
        let controls_changed = second.map_or_else(
            || controller_key(&controllers(s)) != self.controller_key,
            |v| v.controller_key != self.controller_key,
        );
        let compared = if let Some(b) = second {
            Some((&self.look, &b.look))
        } else {
            self.source_profile.as_ref().zip(
                self.look_name
                    .strip_prefix('@')
                    .and_then(|name| s.inspection.looks.get(name)),
            )
        };
        let profile_changed = second.is_none() && compared.is_some_and(|(a, b)| a != b);
        let lighting_changed = light_values(lighting) != light_values(&self.lights)
            || controls_changed
            || compared.is_some_and(|(a, b)| {
                a.base != b.base || a.panels != b.panels || a.rotate != b.rotate
            });
        let time_changed = second.map_or_else(
            || s.playback != self.source_playback,
            |b| {
                self.clip != b.clip
                    || self.time != b.time
                    || self.duration != b.duration
                    || self.frames != b.frames
            },
        );
        let exposure_changed = compared.is_some_and(|(a, b)| a.ev != b.ev)
            || second.is_none()
                && camera.is_some_and(|c| view::exposure(*c) != view::exposure(self.camera));
        let pose = second.map_or_else(
            || pose_key(s, self.clip.as_deref(), self.time),
            |v| Ok(v.pose.clone()),
        );
        let overrides_changed = if let Some(b) = second {
            self.overrides.len() != b.overrides.len()
                || self.overrides.iter().zip(&b.overrides).any(|(a, b)| {
                    a.name != b.name || a.signature != b.signature || a.selector != b.selector
                })
        } else {
            self.overrides.iter().any(|o| {
                s.materials
                    .get(&o.name)
                    .is_none_or(|m| material_key(m) != o.signature)
            })
        };
        json!({"lock":self.name,"compared_to":second.map_or("current",|b|b.name.as_str()),
            "camera_changed":framing,"lighting_changed":lighting_changed,
            "profile_changed":profile_changed,"light_controls_changed":controls_changed,
            "exposure_changed":exposure_changed,"transform_changed":compared.is_some_and(|(a,b)|a.transform!=b.transform),
            "chart_changed":compared.is_some_and(|(a,b)|a.chart!=b.chart),
            "sampling_changed":second.is_some_and(|v|v.shutter!=self.shutter || v.temporal!=self.temporal ||
                v.samples!=self.samples || v.seed!=self.seed),
            "model_changed":self.snapshot.model!=snapshot.model,"materials_changed":self.snapshot.material!=snapshot.material,
            "pose_changed":pose.as_ref().ok()!=Some(&self.pose),"pose_error":pose.err(),
            "override_changed":overrides_changed,
            "time_changed":time_changed,"fx_changed":self.snapshot.effects!=snapshot.effects || second.is_some_and(|v|v.fx!=self.fx),
            "selection_changed":second.is_some_and(|b|self.isolate!=b.isolate||self.cut!=b.cut)})
    }

    /// Clone only the scene shell. Meshes, images, rigs and the inspection
    /// cache stay shared. A stored setup never mutates the live lamp list.
    pub fn apply<'a>(&self, s: &'a Scene) -> Res<Cow<'a, Scene>> {
        if self.fx
            && (self.clip.is_some() || s.playback.is_none())
            && light_values(&self.lights) == light_values(&s.effects)
            && self.controller_key == controller_key(&controllers(s))
        {
            return Ok(Cow::Borrowed(s));
        }
        let mut copy = s.clone();
        copy.lighting = if self.fx {
            Arc::new(s.lighting.preserve_lights(&self.controllers))
        } else {
            Arc::default()
        };
        if self.clip.is_none() {
            copy.playback = None;
        }
        copy.effects
            .items
            .retain(|_, e| self.fx && !matches!(e, Effect::Light { .. }));
        for (key, light) in &self.lights.items {
            if copy
                .effects
                .items
                .insert(key.clone(), light.clone())
                .is_some()
            {
                return Err(format!("locked light {key} now names a different effect"));
            }
        }
        copy.effects.mode = self.lights.mode;
        copy.effects.brightness = self.lights.brightness;
        copy.effects.ambient = self.lights.ambient;
        copy.effects.clock = self.lights.clock;
        Ok(Cow::Owned(copy))
    }
}

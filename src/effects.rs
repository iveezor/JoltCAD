//! Scene attachments, image sheets and world-space effects for preview and Studio.
use crate::scene::{id, vec3};
use glam::Vec3;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
    path::Path,
    sync::Arc,
};

mod design;
pub(crate) mod lighting;
pub use design::DESIGN;

type Res<T> = Result<T, String>;
const MAX_EFFECTS: usize = 128;
const MAX_PNG: u64 = 32 << 20;

pub const HELP: &str = "lighting solid|classic
lighting studio [clock=14 [brightness=2 [ambient=646978]]]
panel id target front|back|left|right|top|bottom file.png [opacity=1 [cols rows fps]]
hologram id file.png x y z width height [RRGGBB=FFFFFF [cols rows fps]]
particles id fire|smoke|sparks x y z [rate [life [speed [size [RRGGBB [sprite.png]]]]]]
light id x y z RRGGBB range [brightness=1]
beam id x1 y1 z1 x2 y2 z2 width RRGGBB [end_width [end_RRGGBB [bend=0 [speed=0 [opacity=1]]]]]
wave id x y z radius RRGGBB [width [duration=1 [delay=0 [period=0 [opacity=1]]]]]
fx id gate|beacon|fountain|halo x y z [scale=1 [RRGGBB]]
fxcheck id|prefix* [second=0 [az=32 el=25]]
fxfocus primary support [factor=.35]
fxedit id|prefix*|* move dx dy dz | speed factor | tint RRGGBB
asset file.png image_id|-
unfx id|prefix*|*
effects [id]
assets [offset]";

pub(crate) fn is_edit(op: &str) -> bool {
    matches!(
        op,
        "lighting"
            | "panel"
            | "hologram"
            | "particles"
            | "light"
            | "beam"
            | "wave"
            | "fx"
            | "fxedit"
            | "fxfocus"
            | "asset"
            | "unfx"
    )
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Classic,
    Solid,
    Studio,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    Front,
    Back,
    Left,
    Right,
    Top,
    Bottom,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Fire,
    Smoke,
    Sparks,
}
#[derive(Clone, Debug)]
pub struct Image {
    pub file: String,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub png: Vec<u8>,
}
#[derive(Clone, Debug)]
pub struct Sheet {
    pub image: Arc<Image>,
    pub cols: u32,
    pub rows: u32,
    pub fps: f32,
}
#[derive(Clone, Debug)]
pub enum Effect {
    // Face-filling panel on local bounding box. Front -Y, right +X, top +Z.
    Panel {
        target: String,
        face: Face,
        sheet: Sheet,
        opacity: f32,
    },
    // World space, meters, camera-facing. RGB in sRGB bytes.
    Hologram {
        position: Vec3,
        width: f32,
        height: f32,
        color: [u8; 3],
        sheet: Sheet,
    },
    Particles {
        position: Vec3,
        kind: Kind,
        rate: f32,
        lifetime: f32,
        speed: f32,
        size: f32,
        color: [u8; 3],
        sprite: Option<Arc<Image>>,
    },
    Beam {
        from: Vec3,
        to: Vec3,
        width: f32,
        end_width: f32,
        bend: f32,
        color: [u8; 3],
        end_color: [u8; 3],
        opacity: f32,
        speed: f32,
    },
    Wave {
        position: Vec3,
        radius: f32,
        width: f32,
        duration: f32,
        delay: f32,
        period: f32,
        color: [u8; 3],
        opacity: f32,
    },
    Light {
        position: Vec3,
        color: [u8; 3],
        range: f32,
        brightness: f32,
    },
}
#[derive(Clone, Debug)]
pub struct Effects {
    pub mode: Mode,
    pub clock: f32,
    pub brightness: f32,
    pub ambient: [u8; 3],
    pub items: BTreeMap<String, Effect>,
    // Map local PNG basename to a Roblox image asset ID.
    pub assets: BTreeMap<String, u64>,
}
impl Default for Effects {
    fn default() -> Self {
        Self {
            mode: Mode::Classic,
            clock: 14.,
            brightness: 2.,
            ambient: [100, 105, 120],
            items: Default::default(),
            assets: Default::default(),
        }
    }
}

impl Effects {
    /// Whether the scene contains any moving effect, independent of viewport mode.
    pub fn animated(&self) -> bool {
        self.items.values().any(|fx| match fx {
            Effect::Panel { sheet, .. } => sheet.fps > 0.,
            Effect::Hologram { .. } | Effect::Particles { .. } => true,
            Effect::Beam { speed, .. } => *speed != 0.,
            Effect::Wave { .. } => true,
            Effect::Light { .. } => false,
        })
    }
}

fn number(value: &str, name: &str, lo: f32, hi: f32) -> Res<f32> {
    crate::parse::bounded(value, lo, hi, name).map_err(|_| format!("{name} must be {lo}..{hi}"))
}

fn color(value: &str) -> Res<[u8; 3]> {
    crate::parse::hex_rgb(value).map_err(|_| "expected RRGGBB color".into())
}

fn basename(file: &str) -> Res<()> {
    if !crate::delivery::safe(file) || !file.ends_with(".png") {
        return Err("expected a sibling filename.png".into());
    }
    Ok(())
}

impl Image {
    fn load(dir: &Path, file: &str, budget: usize) -> Res<Self> {
        basename(file)?;
        let path = dir.join(file);
        let err = |e: std::io::Error| format!("{file}: {e}");
        let metadata = path.symlink_metadata().map_err(err)?;
        if !metadata.is_file() || metadata.len() > MAX_PNG {
            return Err("expected a regular PNG up to 32 MiB".into());
        }
        let mut png = Vec::new();
        std::fs::File::open(&path)
            .map_err(err)?
            .take(MAX_PNG + 1)
            .read_to_end(&mut png)
            .map_err(err)?;
        if png.len() > MAX_PNG as usize {
            return Err("PNG grew beyond 32 MiB while reading".into());
        }
        crate::session::assets::effect(file, &png);
        let mut decoder = png::Decoder::new(png.as_slice());
        decoder.set_transformations(png::Transformations::EXPAND);
        decoder.set_ignore_text_chunk(true);
        decoder.set_ignore_iccp_chunk(true);
        let decode_err = |e: png::DecodingError| format!("{file}: invalid PNG ({e})");
        let mut reader = decoder.read_info().map_err(decode_err)?;
        let info = reader.info();
        let (width, height) = (info.width, info.height);
        let (_, depth) = reader.output_color_type();
        if width == 0
            || height == 0
            || width > 4096
            || height > 4096
            || info.animation_control.is_some()
            || depth != png::BitDepth::Eight
        {
            return Err(
                "expected static 8-bit PNG up to 4096 per side, use a sheet for motion".into(),
            );
        }
        let bytes = width as usize * height as usize * 4;
        if bytes + png.len() > budget {
            return Err(format!(
                "{} MiB effects image limit (source PNGs plus RGBA)",
                crate::resources::texture_limit() >> 20
            ));
        }
        let mut rgba = Vec::new();
        rgba.try_reserve_exact(bytes)
            .map_err(|_| "insufficient memory for PNG image")?;
        rgba.resize(bytes, 0);
        let frame = reader.next_frame(&mut rgba).map_err(decode_err)?;
        reader.finish().map_err(decode_err)?;
        // Expand backwards so even a full-resolution RGB file needs one pixel buffer.
        let channels = frame.color_type.samples();
        if channels != 4 {
            for i in (0..bytes / 4).rev() {
                let p = &rgba[i * channels..][..channels];
                let pixel = match *p {
                    [g] => [g, g, g, 255],
                    [g, a] => [g, g, g, a],
                    [r, g, b] => [r, g, b, 255],
                    _ => return Err("unsupported PNG color type".into()),
                };
                rgba[i * 4..][..4].copy_from_slice(&pixel);
            }
        }
        Ok(Self {
            file: file.into(),
            width,
            height,
            rgba,
            png,
        })
    }
}

impl Face {
    /// World center, outward normal, full width and height. Keep mirrored signs readable.
    pub(crate) fn frame(self, target: &crate::Draw) -> (Vec3, Vec3, Vec3, Vec3) {
        let (u, v) = match self {
            Face::Front => (Vec3::X, Vec3::Z),
            Face::Back => (Vec3::NEG_X, Vec3::Z),
            Face::Right => (Vec3::Y, Vec3::Z),
            Face::Left => (Vec3::NEG_Y, Vec3::Z),
            Face::Top => (Vec3::X, Vec3::Y),
            Face::Bottom => (Vec3::X, Vec3::NEG_Y),
        };
        let n = u.cross(v);
        let m = target.matrix;
        let (lo, hi) = target
            .mesh
            .bounds(None)
            .unwrap_or((Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)));
        let span = hi - lo;
        let position = m.transform_point3((lo + hi + n * span) * 0.5);
        let normal = m.transform_vector3(n).normalize_or_zero();
        (
            position,
            normal,
            m.transform_vector3(u * span) * m.determinant().signum(),
            m.transform_vector3(v * span),
        )
    }
}

impl Sheet {
    pub(crate) fn frame(&self, time: f32) -> u32 {
        (time as f64 * self.fps as f64)
            .floor()
            .rem_euclid((self.rows * self.cols) as f64) as u32
    }
    fn new(image: Arc<Image>, opts: &[&str]) -> Res<Self> {
        let (cols, rows, fps) = match opts {
            [] => (1, 1, 0.),
            [c, r, f] => {
                let count = |s: &str| {
                    s.parse::<u32>()
                        .ok()
                        .filter(|i| (1..=256).contains(i))
                        .ok_or("sheet dimension must be 1..256")
                };
                let (cols, rows) = (count(c)?, count(r)?);
                if !(2..=256).contains(&(cols * rows))
                    || !image.width.is_multiple_of(cols)
                    || !image.height.is_multiple_of(rows)
                {
                    return Err("sheet must divide PNG into 2..256 equal cells".into());
                }
                (cols, rows, number(f, "sheet fps", 0.01, 60.)?)
            }
            _ => return Err("append cols rows fps together".into()),
        };
        Ok(Self {
            image,
            cols,
            rows,
            fps,
        })
    }
    fn suffix(&self) -> String {
        if self.fps == 0. {
            String::new()
        } else {
            format!(" {} {} {}", self.cols, self.rows, self.fps)
        }
    }
}

fn hex([r, g, b]: [u8; 3]) -> String {
    format!("{r:02X}{g:02X}{b:02X}")
}
impl Effect {
    pub fn image(&self) -> Option<&Arc<Image>> {
        match self {
            Self::Panel { sheet, .. } | Self::Hologram { sheet, .. } => Some(&sheet.image),
            Self::Particles { sprite, .. } => sprite.as_ref(),
            Self::Light { .. } | Self::Beam { .. } | Self::Wave { .. } => None,
        }
    }
    /// Return a normalized, replayable command suitable for editing in one call.
    fn command(&self, name: &str) -> String {
        let xyz = |p: &Vec3| format!("{} {} {}", p.x, p.y, p.z);
        match self {
            Self::Panel {
                target,
                face,
                sheet,
                opacity,
            } => format!(
                "panel {name} {target} {} {} {opacity}{}",
                format!("{face:?}").to_ascii_lowercase(),
                sheet.image.file,
                sheet.suffix()
            ),
            Self::Hologram {
                position,
                width,
                height,
                color,
                sheet,
            } => format!(
                "hologram {name} {} {} {width} {height} {}{}",
                sheet.image.file,
                xyz(position),
                hex(*color),
                sheet.suffix()
            ),
            Self::Particles {
                position,
                kind,
                rate,
                lifetime,
                speed,
                size,
                color,
                sprite,
            } => format!(
                "particles {name} {} {} {rate} {lifetime} {speed} {size} {}{}",
                format!("{kind:?}").to_ascii_lowercase(),
                xyz(position),
                hex(*color),
                sprite
                    .as_ref()
                    .map(|img| format!(" {}", img.file))
                    .unwrap_or_default()
            ),
            Self::Beam {
                from,
                to,
                width,
                end_width,
                bend,
                color,
                end_color,
                opacity,
                speed,
            } => format!(
                "beam {name} {} {} {width} {} {end_width} {} {bend} {speed} {opacity}",
                xyz(from),
                xyz(to),
                hex(*color),
                hex(*end_color)
            ),
            Self::Wave {
                position,
                radius,
                width,
                duration,
                delay,
                period,
                color,
                opacity,
            } => format!(
                "wave {name} {} {radius} {} {width} {duration} {delay} {period} {opacity}",
                xyz(position),
                hex(*color)
            ),
            Self::Light {
                position,
                color,
                range,
                brightness,
            } => format!(
                "light {name} {} {} {range} {brightness}",
                xyz(position),
                hex(*color)
            ),
        }
    }
}

impl Effects {
    pub fn images(&self) -> BTreeMap<&str, &Image> {
        self.items
            .values()
            .filter_map(Effect::image)
            .map(|img| (img.file.as_str(), img.as_ref()))
            .collect()
    }
    fn image(&self, dir: &Path, file: &str, replacing: &str) -> Res<Arc<Image>> {
        let mut bytes = 0;
        let mut seen = BTreeSet::new();
        for (id, fx) in &self.items {
            if id == replacing {
                continue;
            }
            if let Some(image) = fx.image() {
                if image.file == file {
                    return Ok(image.clone());
                }
                if seen.insert(&image.file) {
                    bytes += image.png.len() + image.rgba.len()
                }
            }
        }
        Image::load(
            dir,
            file,
            crate::resources::texture_limit().saturating_sub(bytes),
        )
        .map(Arc::new)
    }
    pub(crate) fn forget(&mut self, target: &str) {
        self.items
            .retain(|_, fx| !matches!(fx, Effect::Panel{target:name,..} if name == target))
    }
    pub(crate) fn query(&self, fields: &[&str]) -> Res<String> {
        match fields {
            ["effects"] => {
                let mode = match self.mode {
                    Mode::Classic => "classic",
                    Mode::Solid => "solid",
                    Mode::Studio => "studio",
                };
                let mut out = format!(
                    "lighting={mode} clock={} brightness={} ambient={} effects={} assets={}",
                    self.clock,
                    self.brightness,
                    hex(self.ambient),
                    self.items.len(),
                    self.assets.len()
                );
                for name in self.items.keys() {
                    out.push(' ');
                    out.push_str(name)
                }
                Ok(out)
            }
            ["effects", name] => self
                .items
                .get(*name)
                .map(|fx| fx.command(name))
                .ok_or_else(|| format!("unknown effect {name:.64}")),
            ["assets", opts @ ..] if opts.len() <= 1 => {
                let offset = opts
                    .first()
                    .copied()
                    .unwrap_or("0")
                    .parse::<usize>()
                    .map_err(|_| "expected asset offset")?;
                let mut files = self.images().into_keys().collect::<BTreeSet<_>>();
                files.extend(self.assets.keys().map(String::as_str));
                let mut page = files
                    .into_iter()
                    .skip(offset)
                    .take(33)
                    .map(|file| {
                        let asset_id = self
                            .assets
                            .get(file)
                            .map(u64::to_string)
                            .unwrap_or_else(|| "-".into());
                        format!("{file}={asset_id}")
                    })
                    .collect::<Vec<_>>();
                if page.is_empty() {
                    return Ok("(empty)".into());
                }
                if page.len() == 33 {
                    page[32] = "...".into();
                }
                Ok(page.join(" "))
            }
            _ => Err("expected effects [id] or assets [offset]".into()),
        }
    }
    fn lighting(&mut self, args: &[&str]) -> Res<()> {
        self.mode = match args {
            ["solid"] => Mode::Solid,
            ["classic"] => Mode::Classic,
            ["studio", opts @ ..] if opts.len() <= 3 => {
                let opts = crate::parse::slots(opts, &["clock", "brightness", "ambient"])?;
                self.clock = number(opts[0].unwrap_or("14"), "clock", 0., 24.)?;
                self.brightness = number(opts[1].unwrap_or("2"), "brightness", 0., 10.)?;
                self.ambient = color(opts[2].unwrap_or("646978"))?;
                Mode::Studio
            }
            _ => {
                return Err(
                    "lighting solid|classic or lighting studio [clock [brightness [ambient]]]"
                        .into(),
                );
            }
        };
        Ok(())
    }
    fn asset(&mut self, file: &str, value: &str) -> Res<()> {
        basename(file)?;
        if value == "-" {
            self.assets.remove(file).ok_or("image ID not mapped")?;
        } else {
            if self.assets.len() >= MAX_EFFECTS && !self.assets.contains_key(file) {
                return Err("128 image ID mappings per scene".into());
            }
            let asset = value
                .parse::<u64>()
                .ok()
                .filter(|n| (1..=9007199254740991).contains(n))
                .ok_or("image ID must be a positive integer up to 2^53-1")?;
            self.assets.insert(file.into(), asset);
        }
        Ok(())
    }
    pub(crate) fn edit(
        &mut self,
        fields: &[&str],
        dir: &Path,
        can_mount: impl Fn(&str) -> bool,
    ) -> Res<()> {
        match fields {
            ["lighting", args @ ..] => return self.lighting(args),
            ["fxfocus", primary, support, args @ ..] if args.len() <= 1 => {
                return self.focus(primary, support, args.first().copied().unwrap_or(".35"));
            }
            ["fxedit", selector, args @ ..] => return self.adjust(selector, args),
            ["fx", args @ ..] => {
                let layers = design::layers(args)?;
                let prefix = format!("{}.", args[0]);
                if self.items.keys().any(|k| k.starts_with(&prefix)) {
                    return Err(format!(
                        "effect prefix {prefix} already exists. Use a fresh ID or unfx {prefix}*"
                    ));
                }
                for (name, effect) in layers {
                    self.insert(&name, effect)?;
                }
                return Ok(());
            }
            ["asset", file, value] => return self.asset(file, value),
            ["unfx", "*"] => {
                self.items.clear();
                return Ok(());
            }
            ["unfx", selector] if selector.ends_with('*') => {
                let prefix = selector.strip_suffix('*').unwrap();
                id(prefix)?;
                let before = self.items.len();
                self.items.retain(|key, _| !key.starts_with(prefix));
                return (before != self.items.len())
                    .then_some(())
                    .ok_or_else(|| "unknown effect prefix".into());
            }
            ["unfx", name] => {
                self.items.remove(*name).ok_or("unknown effect")?;
                return Ok(());
            }
            _ => {}
        }
        let [op, name, args @ ..] = fields else {
            return Err("expected effect id, use help effects".into());
        };
        id(name)?;
        if self.items.len() >= MAX_EFFECTS && !self.items.contains_key(*name) {
            return Err("128 effects per scene".into());
        }
        let image = |file: &str| self.image(dir, file, name);
        let fx = match (*op, args) {
            ("panel", [target, face, file, opts @ ..]) if matches!(opts.len(), 0 | 1 | 4) => {
                if !can_mount(target) {
                    return Err("panel target must be an existing unbound object".into());
                }
                let face = match *face {
                    "front" => Face::Front,
                    "back" => Face::Back,
                    "top" => Face::Top,
                    "bottom" => Face::Bottom,
                    "left" => Face::Left,
                    "right" => Face::Right,
                    _ => return Err("expected front, back, left, right, top or bottom".into()),
                };
                let opacity = number(opts.first().copied().unwrap_or("1"), "opacity", 0., 1.)?;
                let sheet = Sheet::new(image(file)?, opts.get(1..).unwrap_or_default())?;
                Effect::Panel {
                    target: (*target).into(),
                    face,
                    sheet,
                    opacity,
                }
            }
            ("hologram", [file, x, y, z, w, h, opts @ ..]) if matches!(opts.len(), 0 | 1 | 4) => {
                let position = vec3(&[x, y, z])?;
                let width = number(w, "width", 0.001, 573.44)?;
                let height = number(h, "height", 0.001, 573.44)?;
                let color = color(opts.first().copied().unwrap_or("FFFFFF"))?;
                let sheet = Sheet::new(image(file)?, opts.get(1..).unwrap_or_default())?;
                Effect::Hologram {
                    position,
                    width,
                    height,
                    color,
                    sheet,
                }
            }
            ("particles", [kind, x, y, z, opts @ ..]) if opts.len() <= 6 => {
                let position = vec3(&[x, y, z])?;
                let (kind, defaults) = match *kind {
                    "fire" => (Kind::Fire, ["28", ".85", "1.35", ".45", "FF7818"]),
                    "smoke" => (Kind::Smoke, ["8", "2.4", ".75", ".55", "55566B"]),
                    "sparks" => (Kind::Sparks, ["14", ".8", "2.7", ".045", "FFD55C"]),
                    _ => return Err("expected fire, smoke or sparks".into()),
                };
                let arg = |i: usize| opts.get(i).copied().unwrap_or(defaults[i]);
                let rate = number(arg(0), "rate", 1., 400.)?;
                let lifetime = number(arg(1), "lifetime", 0.01, 20.)?;
                let speed = number(arg(2), "speed", 0., 100.)?;
                let size = number(arg(3), "size", 0.001, 2.8)?;
                let color = color(arg(4))?;
                let sprite = opts.get(5).map(|file| image(file)).transpose()?;
                Effect::Particles {
                    position,
                    kind,
                    rate,
                    lifetime,
                    speed,
                    size,
                    color,
                    sprite,
                }
            }
            ("beam", [x, y, z, a, b, c, w, start, opts @ ..]) if opts.len() <= 5 => {
                let from = vec3(&[x, y, z])?;
                let to = vec3(&[a, b, c])?;
                if from.distance(to) < 0.001 {
                    return Err("beam endpoints must be at least 0.001 m apart".into());
                }
                Effect::Beam {
                    from,
                    to,
                    width: number(w, "width", 0.001, 28.)?,
                    color: color(start)?,
                    end_width: number(opts.first().unwrap_or(w), "end_width", 0., 28.)?,
                    end_color: color(opts.get(1).unwrap_or(start))?,
                    bend: number(opts.get(2).unwrap_or(&"0"), "bend", -280., 280.)?,
                    speed: number(opts.get(3).unwrap_or(&"0"), "speed", -10., 10.)?,
                    opacity: number(opts.get(4).unwrap_or(&"1"), "opacity", 0., 1.)?,
                }
            }
            ("wave", [x, y, z, r, c, opts @ ..]) if opts.len() <= 5 => {
                let radius = number(r, "radius", 0.01, 140.)?;
                let duration = number(opts.get(1).unwrap_or(&"1"), "duration", 0.05, 60.)?;
                let period = number(opts.get(3).unwrap_or(&"0"), "period", 0., 600.)?;
                if period > 0. && period < duration {
                    return Err("wave period must be 0 or at least duration".into());
                }
                Effect::Wave {
                    position: vec3(&[x, y, z])?,
                    radius,
                    color: color(c)?,
                    width: opts.first().map_or(Ok((radius * 0.08).max(0.001)), |w| {
                        number(w, "width", 0.001, radius.min(28.))
                    })?,
                    duration,
                    delay: number(opts.get(2).unwrap_or(&"0"), "delay", 0., 600.)?,
                    period,
                    opacity: number(opts.get(4).unwrap_or(&"1"), "opacity", 0., 1.)?,
                }
            }
            ("light", [x, y, z, c, r, opts @ ..]) if opts.len() <= 1 => {
                let position = vec3(&[x, y, z])?;
                let color = color(c)?;
                let range = number(r, "range", 0.01, 16.8)?;
                let brightness =
                    number(opts.first().copied().unwrap_or("1"), "brightness", 0., 10.)?;
                Effect::Light {
                    position,
                    color,
                    range,
                    brightness,
                }
            }
            _ => return Err("expected effect arguments, use help effects".into()),
        };
        self.insert(name, fx)
    }
    fn insert(&mut self, name: &str, fx: Effect) -> Res<()> {
        if self.items.len() >= MAX_EFFECTS && !self.items.contains_key(name) {
            return Err("128 effects per scene".into());
        }
        let mut particles = 0;
        let mut lights = 0;
        let (mut beams, mut waves) = (0, 0);
        for effect in self
            .items
            .iter()
            .filter(|(id, _)| id.as_str() != name)
            .map(|(_, fx)| fx)
            .chain([&fx])
        {
            match effect {
                Effect::Particles { rate, lifetime, .. } => {
                    particles += (rate * lifetime - 0.00025).max(0.).ceil() as usize
                }
                Effect::Beam { .. } => beams += 1,
                Effect::Wave { .. } => waves += 1,
                Effect::Light { .. } => lights += 1,
                _ => (),
            }
        }
        if beams > 32 || waves > 16 {
            return Err("scene limit is 32 beams and 16 waves".into());
        }
        if lights > 16 || particles > 2048 {
            return Err("scene limit is 16 lights and 2048 simultaneous particles".into());
        }
        self.items.insert(name.into(), fx);
        Ok(())
    }
}

pub(crate) fn selected(id: &str, selector: &str) -> bool {
    selector
        .strip_suffix('*')
        .map_or(id == selector, |s| id.starts_with(s))
}

impl Effects {
    pub(crate) fn check_focus(&self, primary: &str) -> Res<()> {
        if !self.items.keys().any(|k| selected(k, primary)) {
            return Err(format!("unknown primary effect {primary:.64}"));
        }
        Ok(())
    }
    fn focus(&mut self, primary: &str, support: &str, factor: &str) -> Res<()> {
        self.check_focus(primary)?;
        let k = number(factor, "support factor", 0.01, 1.)?;
        let mut matched = false;
        for (id, layer) in &mut self.items {
            if selected(id, primary) || !selected(id, support) {
                continue;
            }
            match layer {
                Effect::Light { brightness, .. } => *brightness *= k,
                Effect::Wave { opacity, .. } | Effect::Beam { opacity, .. } => *opacity *= k,
                Effect::Particles { rate, .. } => *rate = (*rate * k).max(1.),
                Effect::Panel { .. } | Effect::Hologram { .. } => continue,
            }
            matched = true;
        }
        if !matched {
            return Err(
                "no supporting lights, beams, waves or particles selected outside primary".into(),
            );
        }
        Ok(())
    }
}

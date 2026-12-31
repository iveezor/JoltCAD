//! Finished pictures. A path tracer that keeps the GPU on rays while the CPU
//! poses the next frame, packs geometry and writes the previous image.
//!
//! Units follow the offline integrator in `reference`: a sun or lamp of energy
//! E lights a facing white surface to E / pi. Colors are linear Rec. 709.
use super::*;
use crate::{delivery, operation};
use framing::{Framing, bounds, is_ground};
use inspection::Projection;
use std::sync::Arc;
mod canvas;
#[cfg(feature = "gpu")]
mod device;
mod look;
#[cfg(feature = "gpu")]
mod net;
#[cfg(feature = "gpu")]
mod pack;
mod reel;
pub(super) mod sky;
mod stage;
use canvas::{Backdrop, Band, Canvas, Trim, band};
use look::Look;
type Res<T> = Result<T, String>;

pub(crate) const HELP: &str = "photo [camera|auto|PART[*]] NEW.png [quality=good sky=auto look=auto size=WxH time=0 clip=NAME focus=part|m fstop=0 ev=0 floor=auto bg=scene view=AZ,EL lens=60 pad=.07 fog=off|METRES[:RRGGBB] shutter=0 samples=N noise=0 denoise=on bounces=N lamp=.1 scatter=single seed=1 hdr=off device=auto]
icon PART[*][,PART..]|each NEW.png|NEW_FOLDER [size=512 view=hero bg=none outline=PX[:RRGGBB] glow=PX[:RRGGBB] shadow=off roll=0 pad=.06 lens=85 fit=each and any photo option]
film camera[,camera...]|orbit NEW.mp4|NEW_FOLDER seconds [fps=24 and any photo option]";

pub(crate) const GUIDE: &str = "photo [camera|auto] NEW.png [options]. A finished path traced picture, sent alone. auto frames the scene. Needs no lights: sky=studio softboxes, sky=soft bright and even, sky=day sun and sky at the lighting clock, sky=FILE.hdr panorama, sky=scene your own lights only. auto picks day after lighting studio CLOCK, otherwise studio.
quality=draft|good|final|max. size=1920x1080. fstop=2.8 blurs the background, focus=PART or metres. ev=.5 brightens. look follows the style: film for realistic, neutral keeps flat colors true, toon cel shading with ink lines, pixel and psx low resolution. floor=off|RRGGBB. clip=NAME time=1.5 for a pose. fog=40 hides what lies 40 m away and lets lamps and windows glow, fog=40:C8D8FF tints it. hdr=on adds linear .pfm.
icon sword* sword.png renders one subject alone on a clear background, framed to fill the picture, for inventories, shops and buttons. icon sword*,shield,potion* icons writes one PNG each into a folder, or one sheet into a .png. icon each icons makes one for every group of names before the first . _ or -. view=hero|front|back|left|right|top|iso|low|AZ,EL|CAMERA. bg=none|RRGGBB|CENTER:EDGE. outline=8 white sticker edge, outline=8:201040 colored, glow=24:FFD040, shadow=on contact shadow. roll=-35 tilts a sword. fit=same keeps relative sizes. Check with preview=icon:sword*:outline=8.
film camera[,camera...]|orbit NEW.mp4|NEW_FOLDER seconds [fps=24 and any option] writes a video, or numbered frames. shutter=.5 adds film motion blur. The camera glides through the named cameras.
MCP: preview=photo, or preview=photo:CAMERA:quality=draft:sky=day while working.";

#[derive(Clone, Copy, PartialEq, Debug)]
enum Runner {
    Auto,
    Gpu,
    /// GPU without ray tracing hardware. Useful to test the fallback.
    Compute,
    Cpu,
}
/// Why a preview uses the quick renderer after all.
const TOO_SLOW: &str = "this graphics card is too slow for previews";
#[derive(Clone, Debug)]
struct Settings {
    samples: u32,
    noise: f32,
    bounces: u32,
    denoise: bool,
    sky: String,
    look: Option<Look>,
    size: Option<(u32, u32)>,
    time: f32,
    clip: Option<String>,
    focus: Option<String>,
    fstop: f32,
    ev: f32,
    floor: String,
    /// Distance that fades from view, and the tint of the haze.
    fog: Option<(f32, Vec3)>,
    /// Share of the time between frames that the shutter stays open.
    shutter: f32,
    lamp: f32,
    walk: bool,
    seed: u32,
    hdr: bool,
    runner: Runner,
    fps: u32,
    clamp: f32,
    filter: f32,
    trim: Trim,
    view: Option<String>,
    lens: Option<f32>,
    pad: Option<f32>,
    /// Degrees that the subject leans in the picture.
    roll: f32,
    /// Whether icons of one set share their scale.
    same: bool,
    /// Seconds that sampling may take before the picture is given up.
    patience: f32,
}
/// Samples, early-stop noise level and bounces for each named quality. Fixed
/// counts beat noise tests per second spent, so only the longest run has one.
fn preset(name: &str) -> Res<(u32, f32, u32)> {
    Ok(match name {
        "draft" => (32, 0., 4),
        "good" => (128, 0., 6),
        "final" => (512, 0., 8),
        "max" => (4096, 0.004, 12),
        _ => return Err("quality is draft, good, final or max".into()),
    })
}
impl Settings {
    fn parse(words: &[&str]) -> Res<Self> {
        let quality = words
            .iter()
            .find_map(|w| w.strip_prefix("quality="))
            .unwrap_or("good");
        let (samples, noise, bounces) = preset(quality)?;
        let mut s = Self {
            samples,
            noise,
            bounces,
            denoise: true,
            sky: "auto".into(),
            look: None,
            size: None,
            time: 0.,
            clip: None,
            focus: None,
            fstop: 0.,
            ev: 0.,
            floor: "auto".into(),
            fog: None,
            shutter: 0.,
            lamp: 0.1,
            walk: false,
            seed: 1,
            hdr: false,
            runner: Runner::Auto,
            fps: 24,
            clamp: 10.,
            filter: 1.5,
            trim: Trim {
                backdrop: Backdrop::Scene,
                outline: None,
                glow: None,
                shadow: 0.,
            },
            view: None,
            lens: None,
            pad: None,
            roll: 0.,
            same: false,
            patience: 0.,
        };
        let mut seen = std::collections::BTreeSet::new();
        for word in words {
            let (k, v) = word.split_once('=').ok_or(HELP)?;
            if !seen.insert(k) {
                return Err(format!("duplicate option {k}"));
            }
            let number = |lo: f32, hi: f32| {
                v.parse::<f32>()
                    .ok()
                    .filter(|x| (lo..=hi).contains(x))
                    .ok_or(format!("{k} must be {lo}..{hi}"))
            };
            match (k, v) {
                ("quality", _) => {}
                ("denoise", "on" | "off") => s.denoise = v == "on",
                ("hdr", "on" | "off") => s.hdr = v == "on",
                ("scatter", "walk" | "single") => s.walk = v == "walk",
                ("sky", _) => s.sky = v.into(),
                ("look", "auto") => {}
                ("look", _) => s.look = Some(Look::parse(v)?),
                ("clip", _) => s.clip = Some(v.into()),
                ("focus", _) => s.focus = Some(v.into()),
                ("floor", _) => s.floor = v.into(),
                ("fog", "off") => {}
                ("fog", _) => {
                    let (far, tint) = v.split_once(':').unwrap_or((v, "FFFFFF"));
                    let far = far.parse().ok().filter(|m| (0.01..=1e5).contains(m));
                    let tint = crate::parse::hex_linear(tint).ok().map(Vec3::from);
                    s.fog = Some(far.zip(tint).ok_or("fog is METRES or METRES:RRGGBB")?);
                }
                ("shutter", _) => s.shutter = number(0., 1.)?,
                ("size", _) => s.size = Some(framing::size(v)?),
                ("bg", _) => s.trim.backdrop = Backdrop::parse(v)?,
                ("outline", _) => s.trim.outline = band(v, Vec3::ONE)?,
                ("glow", _) => s.trim.glow = band(v, Vec3::ONE)?,
                ("shadow", "off") => {}
                ("shadow", "on") => s.trim.shadow = 1.,
                ("shadow", _) => s.trim.shadow = number(0., 1.)?,
                ("view", _) => s.view = Some(v.into()),
                ("lens", _) => s.lens = Some(number(5., 1000.)?),
                ("pad", _) => s.pad = Some(number(0., 0.45)?),
                ("roll", _) => s.roll = number(-360., 360.)?,
                ("fit", "each" | "same") => s.same = v == "same",
                ("samples", _) => s.samples = number(1., 65536.)? as u32,
                ("noise", _) => s.noise = number(0., 1.)?,
                ("bounces", _) => s.bounces = number(1., 32.)? as u32,
                ("time", _) => s.time = number(0., 86400.)?,
                ("fstop", _) => s.fstop = number(0., 64.)?,
                ("ev", _) => s.ev = number(-12., 12.)?,
                ("lamp", _) => s.lamp = number(0., 10.)?,
                ("clamp", _) => s.clamp = number(0., 1e6)?,
                ("filter", _) => s.filter = number(0., 4.)?,
                ("fps", _) => s.fps = number(1., 120.)? as u32,
                ("seed", _) => s.seed = v.parse().map_err(|_| "seed is a whole number")?,
                ("device", _) => {
                    s.runner = match v {
                        "auto" => Runner::Auto,
                        "gpu" => Runner::Gpu,
                        "compute" => Runner::Compute,
                        "cpu" => Runner::Cpu,
                        _ => return Err("device is auto, gpu, compute or cpu".into()),
                    }
                }
                _ => return Err(format!("unknown option {word}. {HELP}")),
            }
        }
        let t = &s.trim;
        if t.backdrop == Backdrop::Scene
            && (t.outline.is_some() || t.glow.is_some() || t.shadow > 0.)
        {
            return Err("outline, glow and shadow need bg=none or a bg color".into());
        }
        Ok(s)
    }
}

impl Settings {
    /// A clock set by the author means a time of day. Otherwise light the
    /// subject like a product.
    fn sky(&self, scene: &Scene) -> &str {
        match self.sky.as_str() {
            "auto" if scene.effects.mode == Mode::Studio => "day",
            "auto" => "studio",
            other => other,
        }
    }
    /// Look down on products. Outdoors, stay low enough to show some sky.
    fn elevation(&self, scene: &Scene) -> f32 {
        if matches!(self.sky(scene), "studio" | "soft") {
            14.
        } else {
            8.
        }
    }
    fn angles(&self, scene: &Scene) -> Res<[f32; 2]> {
        match &self.view {
            Some(view) => framing::angles(view),
            None => Ok([32., self.elevation(scene)]),
        }
    }
    fn framing(&self, scene: &Scene, size: (u32, u32)) -> Res<Framing> {
        let wide = |b: Band| b.map_or(0., |b| b.0 + 1.);
        Ok(Framing {
            lens: self.lens,
            pad: self.pad,
            trim: wide(self.trim.outline) + wide(self.trim.glow),
            ..Framing::new(self.angles(scene)?, self.size.unwrap_or(size))
        })
    }
    fn cut(&self) -> bool {
        self.trim.backdrop != Backdrop::Scene
    }
}

/// First surface seen through a pixel.
#[derive(Clone, Copy)]
struct Hit {
    /// Index of the drawn part, or u32::MAX for open sky.
    id: u32,
    /// Order used to layer effects.
    depth: f32,
    /// One over the distance in metres. A flat surface changes it evenly
    /// across the picture, and open sky has none.
    near: f32,
    surface: Vec3,
}
/// A finished frame in linear light, before display mapping.
struct Radiance {
    /// Empty when the GPU already mapped `display` and nobody asked for both.
    pixels: Vec<Vec3>,
    display: Option<Vec<u32>>,
    /// Share of each pixel in front of a clear background, and the shadow.
    cover: Vec<u8>,
    shade: Vec<u8>,
    /// Only filled for effects and drawn looks.
    hits: Vec<Hit>,
    note: String,
}
/// Everything that stays constant while a sequence renders.
struct Studio<'a> {
    #[cfg_attr(not(feature = "gpu"), allow(dead_code))]
    scene: &'a Scene,
    settings: Settings,
    look: Look,
    set: Vec<Draw>,
    /// Whether the set only catches the shadow of the subject.
    #[cfg_attr(not(feature = "gpu"), allow(dead_code))]
    catcher: bool,
    light: Option<Arc<Lit>>,
    /// Bottom and top of the scene and the highest camera.
    #[cfg_attr(not(feature = "gpu"), allow(dead_code))]
    layer: [f32; 2],
}
/// Light around the scene, shared by every picture of a set.
struct Lit {
    light: sky::Light,
    #[cfg(feature = "gpu")]
    dome: Option<pack::Packed>,
}
/// One posed frame.
struct Shot<'s> {
    timed: std::borrow::Cow<'s, Scene>,
    items: Vec<Draw>,
    view: Saved,
    /// Cameras from opening to closing the shutter. Empty for a frozen moment.
    #[cfg_attr(not(feature = "gpu"), allow(dead_code))]
    path: Vec<Saved>,
    /// Poses between those cameras. Empty when only the camera moves.
    #[cfg_attr(not(feature = "gpu"), allow(dead_code))]
    moments: Vec<(std::borrow::Cow<'s, Scene>, Vec<Draw>)>,
}
impl<'a> Studio<'a> {
    fn light(scene: &Scene, dir: &Path, sky: &str, view: Saved) -> Res<Option<Arc<Lit>>> {
        let effects = &scene.effects;
        let light = match sky {
            "scene" => None,
            "studio" => Some(sky::studio(view.eye_direction())),
            "soft" => Some(sky::soft(view.eye_direction())),
            "day" => {
                let night = !(5.75..18.25).contains(&effects.clock);
                let probe = Lights::new(&view.frame(16, 16), Mode::Studio, Some(effects));
                Some(sky::daylight(probe.key, night))
            }
            file if file.ends_with(".hdr") && delivery::safe(file) => {
                let bytes = std::fs::read(dir.join(file)).map_err(|e| format!("{file}: {e}"))?;
                Some(sky::panorama(&bytes)?)
            }
            _ => return Err("sky is auto, scene, day, studio, soft or a sibling .hdr file".into()),
        };
        Ok(light.map(|light| {
            Arc::new(Lit {
                #[cfg(feature = "gpu")]
                dome: light.dome.as_ref().map(pack::dome),
                light,
            })
        }))
    }
    fn new(scene: &'a Scene, dir: &Path, settings: Settings, view: Saved) -> Res<Self> {
        let light = Self::light(scene, dir, settings.sky(scene), view)?;
        Self::lit(scene, settings, view, light)
    }
    fn lit(
        scene: &'a Scene,
        settings: Settings,
        view: Saved,
        light: Option<Arc<Lit>>,
    ) -> Res<Self> {
        let (_, items) = Self::pose(scene, &settings, settings.time)?;
        let bounds = bounds(&items)?;
        // From below, the ground would hide the subject.
        let above = view.position().z > bounds.0.z;
        let catcher = settings.cut() && settings.trim.shadow > 0. && above;
        let floor = match settings.floor.as_str() {
            "auto" if settings.cut() => "off",
            floor => floor,
        };
        let set = if catcher {
            vec![stage::catcher(bounds)]
        } else {
            stage::set(&items, bounds, floor, settings.sky(scene), view.position())?
        };
        let look = settings.look.unwrap_or_else(|| Look::of(scene.style));
        Ok(Self {
            scene,
            layer: [bounds.0.z, bounds.1.z.max(view.position().z)],
            look,
            settings: Settings {
                // Stepped light needs the same sample count in every pixel.
                noise: if look.drawn() || catcher {
                    0.
                } else {
                    settings.noise
                },
                // Large pixels stay crisp with a plain square filter.
                filter: if look.rows().is_some() {
                    0.
                } else {
                    settings.filter
                },
                ..settings
            },
            set,
            catcher,
            light,
        })
    }
    fn pose<'s>(
        scene: &'s Scene,
        settings: &Settings,
        time: f32,
    ) -> Res<(std::borrow::Cow<'s, Scene>, Vec<Draw>)> {
        let timed = scene.fx_frame(time, settings.clip.as_deref())?;
        let mut items = match &settings.clip {
            Some(clip) => timed.pose(clip, time)?,
            None => timed.display(time)?,
        };
        if settings.roll != 0. {
            if timed.inspection_has_overlay() {
                return Err("roll cannot tilt particles, beams or panels".into());
            }
            let [toward, ..] = framing::axes(settings.angles(scene)?);
            let lean = glam::Mat4::from_axis_angle(toward, -settings.roll.to_radians());
            for d in &mut items {
                d.matrix = lean * d.matrix;
            }
        }
        Ok((timed, items))
    }
    /// Pose a frame, and the moments its shutter sees when something moves.
    /// `eye` gives the camera some seconds away from the frame.
    fn shoot(&self, time: f32, eye: impl Fn(f32) -> Res<Saved>) -> Res<Shot<'a>> {
        let s = &self.settings;
        let (timed, items) = Self::pose(self.scene, s, time)?;
        let mut shot = Shot {
            timed,
            items,
            view: self.grid(eye(0.)?),
            path: Vec::new(),
            moments: Vec::new(),
        };
        let open = s.shutter / s.fps as f32;
        if open <= 0. || s.runner == Runner::Cpu {
            return Ok(shot);
        }
        let steps = (s.samples / 8).clamp(4, 32).next_power_of_two() as usize;
        let token = operation::token();
        let moments = (0..steps)
            .into_par_iter()
            .map(|i| {
                let at = time + open * ((i as f32 + 0.5) / steps as f32 - 0.5);
                token.on_worker(|| Self::pose(self.scene, s, at.max(0.)))
            })
            .collect::<Res<Vec<_>>>()?;
        let glow = |t: &Scene| format!("{:?}", t.fx_lights().items);
        let light = glow(&shot.timed);
        let calm = moments.iter().all(|(t, m)| {
            m.len() == shot.items.len()
                && m.iter()
                    .zip(&shot.items)
                    .all(|(a, b)| Arc::ptr_eq(&a.mesh, &b.mesh) && a.matrix == b.matrix)
                && glow(t) == light
        });
        let steps = if calm { 1 } else { steps };
        shot.path = (0..=steps)
            .map(|i| Ok(self.grid(eye(open * (i as f32 / steps as f32 - 0.5))?)))
            .collect::<Res<_>>()?;
        if !calm {
            shot.moments = moments;
        }
        Ok(shot)
    }
    /// Thin lens radius and focal distance.
    #[cfg(feature = "gpu")]
    fn lens(&self, view: Saved) -> Res<(f32, f32)> {
        let s = &self.settings;
        let to_target = view.distance();
        let distance = match s.focus.as_deref() {
            None => to_target,
            Some(v) => match v.parse::<f32>() {
                Ok(m) if m > 0. && m < 1e5 => m,
                _ => {
                    let parts = self.scene.selected(v)?;
                    let (lo, hi) = parts
                        .iter()
                        .filter_map(|(_, d)| d.world_bounds())
                        .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
                        .ok_or("focus needs a visible part or a distance in metres")?;
                    (view.position() - (lo + hi) * 0.5)
                        .dot(view.eye_direction())
                        .max(0.001)
                }
            },
        };
        let radius = if s.fstop > 0. {
            view.lens_mm() * 0.0005 / s.fstop
        } else {
            0.
        };
        Ok((radius, distance))
    }
    fn gain(&self, view: Saved) -> f32 {
        (view.ev + self.settings.ev).exp2()
    }
    /// Map linear light to display pixels and layer particles, beams and panels.
    fn develop(&self, shot: &Shot<'_>, time: f32, image: Radiance) -> Res<Canvas> {
        let (timed, items, view) = (shot.timed.as_ref(), &shot.items[..], shot.view);
        let gain = self.gain(view);
        let look = self.look;
        let mut mapped = image.display.unwrap_or_else(|| {
            image
                .pixels
                .par_iter()
                .enumerate()
                .map(|(i, c)| {
                    // Color belongs to the covered part of a pixel alone.
                    let gain = match image.cover.get(i) {
                        Some(a) => gain * 255. / f32::from(*a).max(1.),
                        None => gain,
                    };
                    let c = match image.hits.get(i).filter(|h| h.id != u32::MAX) {
                        Some(h) => look.step(*c * gain, h.surface),
                        None => *c * gain,
                    };
                    fx::encode(look.map(c))
                })
                .collect()
        });
        let mut cover = image.cover;
        if timed.inspection_has_overlay() {
            let layer = |pixels: Vec<u32>| {
                timed.inspection_composite(items, project(view), time, pixels, |i| {
                    let h = image.hits[i];
                    ((h.id as usize) < items.len()).then_some((h.id, h.depth))
                })
            };
            mapped = if cover.is_empty() {
                layer(mapped)?
            } else {
                // Whatever differs between black and white behind it is clear.
                let on = |back: u32| {
                    let mix = |p: u32, a: u8| {
                        [16, 8, 0].into_iter().fold(0, |out, shift| {
                            let a = u32::from(a);
                            let c = ((p >> shift) & 255) * a + back * (255 - a);
                            out | (((c + 127) / 255) << shift)
                        })
                    };
                    layer(
                        mapped
                            .iter()
                            .zip(&cover)
                            .map(|(p, a)| mix(*p, *a))
                            .collect(),
                    )
                };
                let (dark, light) = (on(0)?, on(255)?);
                dark.into_iter()
                    .zip(light)
                    .zip(&mut cover)
                    .map(|((b, w), cover)| {
                        let part = |v: u32| [v >> 16 & 255, v >> 8 & 255, v & 255];
                        let (b, w) = (part(b), part(w));
                        let gap: u32 = (0..3).map(|i| w[i].saturating_sub(b[i])).sum();
                        let a = (255 - gap / 3).max(u32::from(*cover));
                        *cover = a as u8;
                        b.into_iter()
                            .fold(0, |out, c| out << 8 | (c * 255 / a.max(1)).min(255))
                    })
                    .collect()
            };
        }
        look.finish(&mut mapped, view.size().0, &image.hits, items.len());
        let mut trim = self.settings.trim;
        if look.rows().is_some() {
            // Large pixels are either there or not.
            cover.iter_mut().for_each(|a| *a = u8::from(*a > 127) * 255);
            let scale = view.size().1 as f32
                / self
                    .settings
                    .size
                    .map_or(view.size().1 as f32, |s| s.1 as f32);
            for band in [&mut trim.outline, &mut trim.glow].into_iter().flatten() {
                band.0 = (band.0 * scale).round().max(1.);
            }
        }
        let mut shade = image.shade;
        if !shade.is_empty() {
            canvas::settle(&mut shade, &cover, view.size().0);
            self.gather(&mut shade, items, view)?;
        }
        let canvas = Canvas {
            rgb: mapped,
            cover,
            shade,
        };
        Ok(canvas.trim(view.size().0, trim))
    }
    /// Keep the shadow close to its subject. The faint rest would run into the
    /// edges of the picture and show them.
    fn gather(&self, shade: &mut [u8], items: &[Draw], view: Saved) -> Res<()> {
        let (lo, hi) = bounds(items)?;
        let p = project(view);
        let (width, height) = view.size();
        let center = (lo + hi).truncate() * 0.5;
        let half = (hi - lo) * 0.5;
        let reach = (half.truncate() + half.z * 0.25).max(Vec2::splat(1e-6));
        let ease = |x: f32| {
            let x = x.clamp(0., 1.);
            x * x * (3. - 2. * x)
        };
        shade.par_iter_mut().enumerate().for_each(|(i, s)| {
            if *s == 0 {
                return;
            }
            let (o, d) = p.ray(p.pixel(i));
            let t = (lo.z - o.z) / d.z.min(-1e-6);
            let far = (((o + d * t).truncate() - center) / reach).length();
            let (x, y) = (i % width, i / width);
            let band = width.min(height) as f32 * 0.12;
            let rim = |v: usize, n: usize| ease(v.min(n - 1 - v) as f32 / band);
            let level = (f32::from(*s) - 12.).max(0.) * 255. / 243.;
            let far = (far - 0.8).max(0.);
            *s = (level * (-1.6 * far * far).exp() * rim(x, width) * rim(y, height)) as u8;
        });
        Ok(())
    }
    /// The view to trace: the camera's own size, or fewer rows for chunky looks.
    fn grid(&self, view: Saved) -> Saved {
        let (w, h) = view.size();
        match self.look.rows() {
            Some(rows) => {
                let scale = ((h as f32 / rows as f32).round() as usize).max(1);
                view.resized(w.div_ceil(scale) as u32, h.div_ceil(scale) as u32)
            }
            None => view,
        }
    }
    /// Compress a developed frame at the camera's own size.
    fn print(&self, picture: Canvas, view: Saved) -> Res<Vec<u8>> {
        self.full(picture, view).png(view.size())
    }
    fn full(&self, picture: Canvas, view: Saved) -> Canvas {
        picture.enlarge(self.grid(view).size(), view.size())
    }
}
fn nearness(p: Projection, id: u32, depth: f32) -> f32 {
    if id == u32::MAX {
        0.
    } else {
        1. / p.distance(depth).max(1e-6)
    }
}
fn project(c: Saved) -> Projection {
    let film = c.size();
    Projection::camera(c, film, [0, 0, film.0, film.1], 0., None, 1.)
}

#[cfg(feature = "gpu")]
thread_local! {
    static ENGINE: std::cell::RefCell<Option<device::Engine>> = const { std::cell::RefCell::new(None) };
}
#[cfg(feature = "gpu")]
type Opening = std::thread::JoinHandle<Res<device::Engine>>;
#[cfg(feature = "gpu")]
static OPENING: std::sync::Mutex<Option<Opening>> = std::sync::Mutex::new(None);
/// Keeps an engine that nobody collected from outliving the process.
pub(crate) struct Warm;
impl Drop for Warm {
    fn drop(&mut self) {
        #[cfg(feature = "gpu")]
        drop(collect());
    }
}
#[cfg(feature = "gpu")]
fn collect() -> Option<Res<device::Engine>> {
    let opening = OPENING.lock().unwrap_or_else(|e| e.into_inner()).take()?;
    Some(
        opening
            .join()
            .unwrap_or_else(|_| Err("GPU setup failed".into())),
    )
}
/// Drivers take half a second to start. Do it beside other work when the
/// commands ahead include a picture.
pub(crate) fn warm(code: &str) -> Warm {
    #[cfg(feature = "gpu")]
    if ["photo ", "film ", "icon "]
        .iter()
        .any(|c| code.contains(c))
        && !code.contains("device=c")
        && std::env::var_os("JOLTCAD_GPU").is_none_or(|v| v != "off")
        && ENGINE.with_borrow(Option::is_none)
    {
        let mut opening = OPENING.lock().unwrap_or_else(|e| e.into_inner());
        opening.get_or_insert_with(|| std::thread::spawn(|| device::Engine::open(false)));
    }
    let _ = code;
    Warm
}
/// Whether a graphics card can trace pictures, with the reason if not.
fn card() -> Res<()> {
    #[cfg(feature = "gpu")]
    {
        if std::env::var_os("JOLTCAD_GPU").is_some_and(|v| v == "off") {
            return Err("GPU disabled".into());
        }
        ENGINE.with_borrow_mut(|slot| {
            if slot.is_none() {
                let open = || collect().unwrap_or_else(|| device::Engine::open(false));
                *slot =
                    Some(std::panic::catch_unwind(open).unwrap_or_else(|_| Err("no GPU".into()))?);
            }
            Ok(())
        })
    }
    #[cfg(not(feature = "gpu"))]
    Err("CPU build".into())
}
/// Render one posed frame on the best available device.
fn expose(studio: &Studio<'_>, shot: &Shot<'_>, frame: u32) -> Res<Radiance> {
    let s = &studio.settings;
    let overlay = shot.timed.inspection_has_overlay() || studio.look.drawn();
    #[cfg(feature = "gpu")]
    if s.runner != Runner::Cpu {
        let off = std::env::var_os("JOLTCAD_GPU").is_some_and(|v| v == "off");
        let software = s.runner == Runner::Compute;
        let result = if off && s.runner == Runner::Auto {
            Err("GPU disabled".to_string())
        } else {
            ENGINE.with_borrow_mut(|slot| {
                let result =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Res<Radiance> {
                        if slot.as_ref().is_none_or(|e| e.software != software) {
                            *slot = None;
                            let early = if software { None } else { collect() };
                            *slot = Some(early.unwrap_or_else(|| device::Engine::open(software))?);
                        }
                        let engine = slot.as_mut().unwrap();
                        on_gpu(engine, studio, shot, frame, overlay)
                    }))
                    .unwrap_or_else(|_| Err("GPU render failed".into()));
                if result.is_err() {
                    *slot = None;
                }
                result
            })
        };
        match result {
            Ok(image) => return Ok(image),
            Err(e) if s.runner != Runner::Auto => return Err(e),
            Err(e) => operation::checkpoint().map_err(|_| e)?,
        }
    }
    #[cfg(not(feature = "gpu"))]
    if matches!(s.runner, Runner::Gpu | Runner::Compute) {
        return Err("CPU build. Rebuild with --features gpu or use device=cpu".into());
    }
    on_cpu(studio, shot, frame, overlay)
}

/// Load a posed scene and describe it, seen by a camera that glides from
/// `view` to `next` while the shutter is open.
#[cfg(feature = "gpu")]
fn arrange(
    engine: &mut device::Engine,
    studio: &Studio<'_>,
    (timed, items): (&Scene, &[Draw]),
    (view, next): (Saved, Option<Saved>),
    frame: u32,
) -> Res<(device::Params, usize)> {
    let s = &studio.settings;
    let mut draws: Vec<Draw> = Vec::with_capacity(items.len() + studio.set.len());
    draws.extend_from_slice(items);
    draws.extend_from_slice(&studio.set);
    let effects = timed.fx_lights();
    let moving = engine.moving(&draws);
    let packed = pack::Frame3::new(
        &draws,
        &effects,
        &mut engine.images,
        s.lamp,
        !engine.hardware,
        &moving,
    )?;
    engine.load(&draws, &packed, studio.light.as_ref(), moving)?;
    let f = view.frame(view.size().0, view.size().1);
    let to = next.unwrap_or(view).frame(view.size().0, view.size().1);
    let sweep = |a: Vec3, b: Vec3, x: f32, y: f32| (b - a).extend(y - x).to_array();
    let ambient = Lights::new(&f, Mode::Studio, Some(&effects));
    let (sky, horizon, below, day) = ambient.gradient();
    let sun = studio.light.as_ref().map_or(
        sky::Sun {
            direction: ambient.key,
            energy: ambient.sun,
            slope: 0.015,
        },
        |l| l.light.sun,
    );
    let (aperture, focus) = studio.lens(view)?;
    let size = [view.size().0 as u32, view.size().1 as u32];
    let params = device::Params {
        size,
        first: 0,
        count: 0,
        right: f.right.to_array(),
        origin_x: f.origin.x,
        up: f.up.to_array(),
        origin_y: f.origin.y,
        eye: f.eye.to_array(),
        scale: f.scale,
        center: f.center.to_array(),
        inv_distance: f.inv_distance,
        sun_dir: sun.direction.to_array(),
        sun_slope: sun.slope,
        sun: sun.energy.to_array(),
        extent: f.extent,
        sky: sky.to_array(),
        day,
        horizon: horizon.to_array(),
        aperture,
        below: below.to_array(),
        focus,
        env_size: studio
            .light
            .as_ref()
            .and_then(|l| l.light.dome.as_ref())
            .map_or([0; 2], |d| [d.size.0 as u32, d.size.1 as u32]),
        env_turn: 0.,
        env_gain: 1.,
        opaque: packed.opaque as u32,
        lamps: packed.lamps as u32,
        lights: packed.lights as u32,
        spare: 0,
        // Light finds its way out of thick fog over many turns.
        bounces: s.bounces + if s.fog.is_some() { 6 } else { 0 },
        // Scrambles differ in quality. This one measured best from 32 to 512
        // samples, so seeds and frames move the pattern over the film instead.
        seed: 15,
        clamp: s.clamp,
        filter_width: s.filter * 2.,
        log_samples: sample_bits(size, s.samples),
        walk: u32::from(s.walk),
        first_light: packed.tree.1,
        tiles: 0,
        offset: {
            let h = crate::parse::mix32(s.seed.wrapping_add(frame.wrapping_mul(0x9e37_79b9)));
            [h & 0xfff, h >> 16 & 0xfff]
        },
        shutter: [f32::from(u8::from(next.is_some())), 0.],
        layer: s.fog.map_or([0.; 2], |(far, _)| {
            [studio.layer[0] - far * 0.1, studio.layer[1] + far * 0.1]
        }),
        cutout: [
            u32::from(s.cut()),
            if studio.catcher {
                items.len() as u32 + 1
            } else {
                0
            },
        ],
        // Contrast falls to a fiftieth at the distance named.
        mist: s.fog.map_or([0.; 4], |(far, tint)| {
            tint.extend(50_f32.ln() / far).to_array()
        }),
        sweep: [
            sweep(f.right, to.right, 0., 0.),
            sweep(f.up, to.up, 0., 0.),
            sweep(f.eye, to.eye, f.scale, to.scale),
            sweep(f.center, to.center, f.inv_distance, to.inv_distance),
        ],
    };
    Ok((params, packed.triangles))
}
#[cfg(feature = "gpu")]
fn on_gpu(
    engine: &mut device::Engine,
    studio: &Studio<'_>,
    shot: &Shot<'_>,
    frame: u32,
    overlay: bool,
) -> Res<Radiance> {
    let s = &studio.settings;
    let view = shot.view;
    let size = [view.size().0 as u32, view.size().1 as u32];
    let mut run = engine.begin(size, s.denoise)?;
    run.patience = s.patience;
    // The middle comes first. It describes the pixels for outlines and effects.
    let steps = shot.moments.len().max(1);
    let samples = s.samples.max(2).next_multiple_of(2 * steps as u32);
    let noise = if steps == 1 { s.noise } else { 0. };
    let (mut geometry, mut triangles) = (0., 0);
    for n in 0..steps {
        let i = (n + steps / 2) % steps;
        let begin = Instant::now();
        let posed = match shot.moments.get(i) {
            Some((timed, items)) => (timed.as_ref(), &items[..]),
            None => (shot.timed.as_ref(), &shot.items[..]),
        };
        let eyes = match shot.path.get(i..i + 2) {
            Some(p) => (p[0], Some(p[1])),
            None => (view, None),
        };
        let (mut params, count) = arrange(engine, studio, posed, eyes, frame)?;
        params.log_samples = sample_bits(size, samples);
        params.shutter[1] = if steps == 1 { 0.5 } else { 0. };
        triangles = count;
        geometry += begin.elapsed().as_secs_f64();
        run.skip(begin.elapsed());
        let until = samples / steps as u32 * (n as u32 + 1);
        engine.sample(&mut run, params, until, noise)?;
    }
    let code = studio.look.code();
    let want = device::Want {
        linear: s.hdr || code.is_none(),
        display: code.map(|look| (look, studio.gain(view))),
        cutout: u32::from(s.cut()) + u32::from(studio.catcher),
    };
    let mut plate = engine.finish(run, want)?;
    let t = plate.timing;
    let mut cover = Vec::new();
    if s.cut() {
        cover = plate.display.iter().map(|p| (p >> 24) as u8).collect();
        plate.display.iter_mut().for_each(|p| *p &= 0xffffff);
    }
    let hits = if overlay {
        let p = project(view);
        let t_samples = t.samples as f32;
        engine
            .guides(size)?
            .into_par_iter()
            .enumerate()
            .map(|(i, (id, t, surface))| {
                let (o, d) = p.ray(p.pixel(i));
                let depth = p.depth(o + d * t);
                Hit {
                    id,
                    depth,
                    near: nearness(p, id, depth),
                    surface: surface / t_samples,
                }
            })
            .collect()
    } else {
        Vec::new()
    };
    let note = format!(
        "{} triangles, up to {} samples{}, geometry {:.0} ms, trace {:.0} ms, denoise {:.0} ms, read {:.0} ms on {}{}{}",
        triangles,
        t.samples,
        if steps > 1 {
            format!(" over {steps} moments")
        } else {
            String::new()
        },
        geometry * 1e3,
        t.trace * 1e3,
        t.denoise * 1e3,
        t.read * 1e3,
        engine.name,
        if engine.hardware {
            ", hardware rays"
        } else {
            ", compute rays"
        },
        if t.compile > 0.5 {
            format!(", {:.1} s first-time shader setup", t.compile)
        } else {
            String::new()
        }
    );
    Ok(Radiance {
        pixels: plate.linear,
        display: code.map(|_| plate.display),
        cover,
        shade: plate.shade.iter().map(|s| *s as u8).collect(),
        hits,
        note,
    })
}
/// Bits of the sequence index given to samples. The rest order pixels.
#[cfg(feature = "gpu")]
fn sample_bits(size: [u32; 2], samples: u32) -> u32 {
    let side = size[0].max(size[1]).next_power_of_two().trailing_zeros();
    let need = samples.max(2).next_power_of_two().trailing_zeros();
    need.min(32 - 2 * side)
}

/// Same light and materials without a GPU, through the offline integrator.
#[cfg(feature = "reference")]
fn on_cpu(studio: &Studio<'_>, shot: &Shot<'_>, frame: u32, overlay: bool) -> Res<Radiance> {
    let s = &studio.settings;
    let (timed, items, view) = (shot.timed.as_ref(), &shot.items[..], shot.view);
    let begin = Instant::now();
    let mut draws = items.to_vec();
    if !studio.catcher {
        draws.extend_from_slice(&studio.set);
    }
    let p = project(view);
    let image = reference::develop(
        timed,
        &draws,
        p,
        reference::Request {
            samples: s.samples,
            seed: s.seed.wrapping_add(frame.wrapping_mul(0x9e37_79b9)),
            bounces: s.bounces as usize,
            denoise: s.denoise,
            radius: s.lamp,
            walk: s.walk,
            guides: overlay,
            clear: s.cut(),
        },
        studio.light.as_ref().map(|l| &l.light),
    )?;
    Ok(Radiance {
        pixels: image.0,
        display: None,
        cover: image.2,
        shade: Vec::new(),
        hits: image
            .1
            .into_iter()
            .map(|(id, depth)| Hit {
                id,
                depth,
                near: nearness(p, id, depth),
                surface: items
                    .get(id as usize)
                    .filter(|d| d.mat.texture.is_none())
                    .map_or(Vec3::ONE, |d| d.mat.color.into()),
            })
            .collect(),
        note: format!(
            "{} samples, {:.1} s on the CPU{}",
            s.samples,
            begin.elapsed().as_secs_f64(),
            match (
                s.fstop > 0.,
                s.fog.is_some() || s.shutter > 0. || s.trim.shadow > 0.
            ) {
                (_, true) => ". fog, shutter, shadow and fstop need a GPU and were left out",
                (true, _) => ". fstop needs a GPU, so everything is in focus",
                _ => "",
            }
        ),
    })
}
#[cfg(not(feature = "reference"))]
fn on_cpu(_: &Studio<'_>, _: &Shot<'_>, _: u32, _: bool) -> Res<Radiance> {
    Err("no GPU for rendering, and the CPU renderer was omitted from this build".into())
}

/// A saved camera, or one that fits itself to the scene or some parts.
fn camera(scene: &Scene, name: &str, s: &Settings) -> Res<Saved> {
    let name = match s.view.as_deref() {
        Some(view) if name == "auto" && scene.cameras.contains_key(view) => view,
        _ => name,
    };
    if let Some(view) = scene.cameras.get(name) {
        return Ok(match s.size {
            Some((w, h)) => view.resized(w, h),
            None => *view,
        });
    }
    let part;
    let subject = if name == "auto" {
        scene
    } else {
        part = scene.isolate(&[name]).map_err(|_| {
            let known: Vec<_> = scene.cameras.keys().take(8).map(String::as_str).collect();
            format!(
                "unknown camera or part {name}. Use auto{}{}",
                if known.is_empty() { "" } else { " or " },
                known.join(", ")
            )
        })?;
        &part
    };
    let (_, items) = Studio::pose(subject, s, s.time)?;
    s.framing(scene, (1600, 1200))?.portrait(&items)
}
/// A PNG, what it took, and linear light when asked.
type Still = (Vec<u8>, String, Option<Vec<u8>>);
fn still(scene: &Scene, dir: &Path, name: &str, settings: Settings) -> Res<Still> {
    let view = camera(scene, name, &settings)?;
    capture(scene, dir, view, settings)
}
/// Save the view of a window beside its document.
pub(super) fn snapshot(
    scene: &Scene,
    path: &Path,
    view: Saved,
    time: f32,
    clear: bool,
) -> Res<String> {
    let options: &[&str] = if clear { &["bg=none", "sky=soft"] } else { &[] };
    let mut settings = Settings::parse(options)?;
    settings.time = time;
    let dir = path.parent().unwrap_or(Path::new("."));
    let (png, ..) = capture(scene, dir, view, settings)?;
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    for n in 1..10_000 {
        let name = format!("{stem}-{n}.png");
        let path = dir.join(&name);
        if !path.exists() {
            crate::session::write_atomic(&path, &png, false)?;
            return Ok(name);
        }
    }
    Err("too many pictures beside this document".into())
}
fn capture(scene: &Scene, dir: &Path, view: Saved, settings: Settings) -> Res<Still> {
    let started = Instant::now();
    let _gpu = match settings.runner {
        Runner::Auto | Runner::Gpu => Some(warm("photo ")),
        _ => None,
    };
    operation::stage("prepare");
    let time = settings.time;
    let studio = Studio::new(scene, dir, settings, view)?;
    let shot = studio.shoot(time, |_| Ok(view))?;
    operation::stage("trace");
    let grid = shot.view;
    let image = expose(&studio, &shot, 0)?;
    operation::stage("resolve");
    let note = image.note.clone();
    let hdr = (studio.settings.hdr).then(|| look::pfm(&image.pixels, grid.size()));
    let pixels = studio.develop(&shot, time, image)?;
    operation::stage("encode");
    let (w, h) = view.size();
    let png = studio.print(pixels, view)?;
    Ok((
        png,
        format!(
            "{w}x{h} in {:.2} s: {note}",
            started.elapsed().as_secs_f64()
        ),
        hdr,
    ))
}

/// The subjects of a set of icons, each with a file name and its own scene.
fn subjects(scene: &Scene, spec: &str) -> Res<Vec<(String, Scene)>> {
    let mut groups: Vec<(String, Vec<&str>)> = Vec::new();
    if spec == "each" {
        for id in scene.object_names() {
            let root = id.split(['.', '_', '-']).next().filter(|r| !r.is_empty());
            let root = root.unwrap_or(id);
            match groups.last_mut().filter(|g| g.0 == root) {
                Some(group) => group.1.push(id),
                None => groups.push((root.into(), vec![id])),
            }
        }
    } else {
        for part in spec.split(',').filter(|p| !p.is_empty()) {
            let name = part.trim_end_matches(['*', '.', '_', '-']);
            groups.push((
                if name.is_empty() { "all" } else { name }.into(),
                vec![part],
            ));
        }
    }
    if groups.is_empty() || groups.len() > 256 {
        return Err("icon needs 1..256 subjects".into());
    }
    let mut names = std::collections::BTreeSet::new();
    groups
        .into_iter()
        .map(|(name, parts)| {
            if !names.insert(name.clone()) {
                return Err(format!("two icons would be named {name}"));
            }
            Ok((name, scene.isolate(&parts)?))
        })
        .collect()
}
/// Named pictures, how many finished on which passes, and a note.
type Icons = (Vec<(String, Canvas)>, (usize, usize), String);
/// Subjects alone on a clear background, each framed to fill its picture.
fn icons(scene: &Scene, dir: &Path, spec: &str, options: &[&str], small: u32) -> Res<Icons> {
    let started = Instant::now();
    let given = |key: &str| options.iter().any(|o| o.split('=').next() == Some(key));
    let mut options = options.to_vec();
    for (key, default) in [
        ("bg", "bg=none"),
        ("view", "view=hero"),
        ("lens", "lens=85"),
        (
            "pad",
            if given("shadow") {
                "pad=.12"
            } else {
                "pad=.06"
            },
        ),
        ("sky", "sky=soft"),
    ] {
        if !given(key) {
            options.push(default);
        }
    }
    let mut settings = Settings::parse(&options)?;
    let size = *settings.size.get_or_insert((small, small));
    let _gpu = match settings.runner {
        Runner::Auto | Runner::Gpu => Some(warm("photo ")),
        _ => None,
    };
    operation::stage("prepare");
    let mut subjects = subjects(scene, spec)?;
    if size.0 as usize * size.1 as usize * subjects.len() > 256 << 20 {
        return Err("too many pixels for one set. Use a smaller size or fewer icons".into());
    }
    let token = operation::token();
    let saved = settings
        .view
        .as_deref()
        .and_then(|name| scene.cameras.get(name))
        .map(|view| view.resized(size.0, size.1));
    let views: Vec<Saved> = if let Some(view) = saved {
        vec![view; subjects.len()]
    } else {
        let framing = settings.framing(scene, size)?;
        let fits = subjects
            .par_iter()
            .map(|(name, s)| {
                let (_, items) = token.on_worker(|| Studio::pose(s, &settings, settings.time))?;
                let fit = framing.fit(&items).and_then(|f| Ok((f, bounds(&items)?)));
                fit.map_err(|e| format!("{name}: {e}"))
            })
            .collect::<Res<Vec<_>>>()?;
        let area = fits
            .iter()
            .map(|f| f.1)
            .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
            .unwrap();
        // The ground is no item, unless there is nothing else.
        let ground: Vec<_> = fits.iter().map(|f| is_ground(f.1, area)).collect();
        let keep = |i: usize| spec != "each" || !ground[i] || ground.iter().all(|g| *g);
        let mut at = 0..;
        subjects.retain(|_| keep(at.next().unwrap()));
        let fits: Vec<_> = (0..)
            .zip(fits)
            .filter(|(i, _)| keep(*i))
            .map(|(_, (fit, _))| fit)
            .collect();
        let most = fits.iter().map(framing::Fit::back).fold(0., f32::max);
        fits.iter()
            .map(|f| f.view(if settings.same { most } else { f.back() }))
            .collect::<Res<_>>()?
    };
    let light = Studio::light(scene, dir, settings.sky(scene), views[0])?;
    let time = settings.time;
    let shots = subjects
        .par_iter()
        .zip(&views)
        .map(|((_, s), &view)| {
            token.on_worker(|| {
                let studio = Studio::lit(s, settings.clone(), view, light.clone())?;
                let shot = studio.shoot(time, |_| Ok(view))?;
                Ok((studio, shot))
            })
        })
        .collect::<Res<Vec<_>>>()?;
    operation::stage("trace");
    let mut note = String::new();
    let mut done = Vec::with_capacity(shots.len());
    std::thread::scope(|threads| {
        let mut finishing = Vec::new();
        for ((studio, shot), &view) in shots.iter().zip(&views) {
            operation::checkpoint()?;
            let image = expose(studio, shot, 0)?;
            if note.is_empty() {
                note = image.note.clone();
            }
            finishing.push(threads.spawn(move || {
                Ok::<_, String>(studio.full(studio.develop(shot, time, image)?, view))
            }));
        }
        for canvas in finishing {
            done.push(canvas.join().map_err(|_| "icon finishing failed")??);
        }
        Ok::<_, String>(())
    })?;
    let spent = started.elapsed().as_secs_f64();
    let count = done.len();
    let names = subjects.into_iter().map(|(name, _)| name);
    Ok((
        names.zip(done).collect(),
        views[0].size(),
        format!(
            "{}x{} in {spent:.2} s{}: {note}",
            size.0,
            size.1,
            if count > 1 {
                format!(", {:.0} ms each. First", spent * 1e3 / count as f64)
            } else {
                String::new()
            }
        ),
    ))
}
/// Columns that keep a sheet close to square.
fn columns(count: usize) -> usize {
    (count as f64).sqrt().ceil() as usize
}
fn write_icons(scene: &Scene, words: &[&str], dir: &Path) -> Res<String> {
    let [spec, file, options @ ..] = words else {
        return Err(HELP.lines().nth(1).unwrap().into());
    };
    let target = sibling(dir, file)?;
    if file.ends_with(".png") {
        crate::session::vacant(&target)?;
    } else if target.exists() {
        return Err(format!("{file} exists. Choose an unused name"));
    }
    let (icons, size, note) = icons(scene, dir, spec, options, 512)?;
    let count = icons.len();
    operation::stage("encode");
    if file.ends_with(".png") {
        let (names, cells): (Vec<_>, Vec<_>) = icons.into_iter().unzip();
        let columns = columns(count);
        let (sheet, film) = if count == 1 {
            (cells.into_iter().next().unwrap(), size)
        } else {
            Canvas::sheet(&cells, size, columns)
        };
        let png = sheet.png(film)?;
        operation::stage("publish");
        crate::session::publish(&target, &png)?;
        return Ok(if count == 1 {
            format!("{file} {note}")
        } else {
            format!(
                "{file} {count} icons, {columns} per row: {}. {note}",
                names.join(" ")
            )
        });
    }
    let files = icons
        .into_par_iter()
        .map(|(name, canvas)| {
            let name = format!("{name}.png");
            if !delivery::safe(&name) {
                return Err(format!("{name} is not a usable file name"));
            }
            Ok((name, canvas.png(size)?))
        })
        .collect::<Res<Vec<_>>>()?;
    operation::stage("publish");
    delivery::bundle(&target, |out| {
        for (name, png) in &files {
            out.put(name, png)?;
        }
        let names: Vec<_> = files.iter().map(|f| f.0.trim_end_matches(".png")).collect();
        Ok(format!("{file} {count} icons: {}. {note}", names.join(" ")))
    })
}
fn sibling(dir: &Path, name: &str) -> Res<std::path::PathBuf> {
    if delivery::safe(name) {
        Ok(dir.join(name))
    } else {
        Err("use a sibling name (no paths), ASCII letters digits . _ -".into())
    }
}
/// Options joined by colons. Some values hold a colon of their own.
fn inline(spec: &str) -> Vec<String> {
    let mut options: Vec<String> = Vec::new();
    for piece in spec.split(':').filter(|p| !p.is_empty()) {
        match options.last_mut().filter(|_| !piece.contains('=')) {
            Some(last) => *last += &format!(":{piece}"),
            None => options.push(piece.into()),
        }
    }
    options
}
/// Icons for review inside a conversation, several on one sheet.
pub(crate) fn preview_icons(scene: &Scene, dir: &Path, spec: &str) -> Res<(Vec<u8>, String)> {
    let (subjects, options) = spec.split_once(':').unwrap_or((spec, ""));
    let options = inline(options);
    let mut options: Vec<&str> = options.iter().map(String::as_str).collect();
    if !options.iter().any(|o| o.starts_with("bg=")) {
        // Clear pixels would look black or white to a reader.
        options.push("bg=70757C");
    }
    let many = subjects == "each" || subjects.contains(',');
    let (icons, size, note) = icons(scene, dir, subjects, &options, if many { 256 } else { 512 })?;
    let (names, cells): (Vec<_>, Vec<_>) = icons.into_iter().unzip();
    let columns = columns(cells.len());
    if size.0 * size.1 * cells.len() > 2_097_152 {
        return Err("icon previews are at most 2 MP. Use fewer subjects or a smaller size".into());
    }
    let (sheet, film) = Canvas::sheet(&cells, size, columns);
    Ok((
        sheet.png(film)?,
        format!("{columns} per row: {}. {note}", names.join(" ")),
    ))
}

/// Path traced preview for review inside a conversation.
pub(crate) fn preview(scene: &Scene, dir: &Path, spec: &str) -> Res<(Vec<u8>, String)> {
    let (name, options) = spec.split_once(':').unwrap_or((spec, ""));
    let name = if name.is_empty() { "auto" } else { name };
    let options = inline(options);
    let mut options: Vec<&str> = options.iter().map(String::as_str).collect();
    if !options.iter().any(|o| o.starts_with("size=")) {
        options.push("size=960x720");
    }
    let settings = Settings::parse(&options)?;
    let size = settings.size.unwrap();
    if size.0 * size.1 > 2_097_152 {
        return Err("photo previews are at most 2 MP. Use the photo command for files".into());
    }
    let (png, note, _) = still(scene, dir, name, settings)?;
    Ok((png, note))
}

/// Set once a preview took too long, so that later ones do not try.
static SLOW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The same scene and light seen by several cameras, as rows of pixels. Only
/// with a graphics card: a room takes a processor minutes, and the callers have
/// a quicker renderer for it.
pub(crate) fn album(
    scene: &Scene,
    dir: &Path,
    shots: &[marks::Shot],
    (w, h): (usize, usize),
) -> Res<(Vec<Vec<u32>>, String)> {
    if SLOW.load(std::sync::atomic::Ordering::Relaxed) {
        return Err("previews use the quick renderer on this graphics card".into());
    }
    let started = Instant::now();
    card()?;
    operation::stage("prepare");
    let views = shots
        .iter()
        .map(|s| {
            let t = (s.fov * 0.5).to_radians().tan();
            // The field of view is the vertical one.
            let lens = 0.5 * framing::SENSOR * h as f32 / w as f32 / t;
            Saved::aim(s.eye, s.target, lens, framing::SENSOR, (w as u32, h as u32))
        })
        .collect::<Res<Vec<_>>>()?;
    let first = *views.first().ok_or("nothing to look at")?;
    let mut settings = Settings::parse(&["quality=draft", "floor=70757C", "device=gpu"])?;
    settings.patience = 10.;
    // Colors as other programs show them, or they are chosen too dull here.
    if Look::of(scene.style) == Look::Film {
        settings.look = Some(Look::Plain);
    }
    let studio = Studio::new(scene, dir, settings, first)?;
    operation::stage("trace");
    let mut tiles = vec![];
    for &view in &views {
        operation::checkpoint()?;
        let shot = studio.shoot(0., |_| Ok(view))?;
        let image = expose(&studio, &shot, 0).inspect_err(|e| {
            if e == TOO_SLOW {
                SLOW.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        })?;
        tiles.push(studio.full(studio.develop(&shot, 0., image)?, view).rgb);
    }
    let spent = started.elapsed().as_secs_f64();
    Ok((tiles, format!("{} views in {spent:.2} s", views.len())))
}

pub(crate) fn write(scene: &Scene, words: &[&str], dir: &Path) -> Res<String> {
    let target = |name: &str| sibling(dir, name);
    match words {
        ["icon", rest @ ..] => write_icons(scene, rest, dir),
        ["photo", rest @ ..] => {
            let (name, file, options) = match rest {
                [file, options @ ..] if file.ends_with(".png") => ("auto", file, options),
                [name, file, options @ ..] if file.ends_with(".png") => (*name, file, options),
                _ => return Err(HELP.lines().next().unwrap().into()),
            };
            let path = target(file)?;
            crate::session::vacant(&path)?;
            let settings = Settings::parse(options)?;
            let (png, note, hdr) = still(scene, dir, name, settings)?;
            operation::stage("publish");
            if let Some(hdr) = hdr {
                let path = target(&format!("{}.pfm", file.trim_end_matches(".png")))?;
                crate::session::publish(&path, &hdr)?;
            }
            crate::session::publish(&path, &png)?;
            Ok(format!("{file} {note}"))
        }
        ["film", path, name, seconds, options @ ..] => {
            let seconds: f32 = seconds
                .parse()
                .ok()
                .filter(|s| (0.01..=600.).contains(s))
                .ok_or("film needs seconds, up to 600")?;
            let mut options = options.to_vec();
            if !options.iter().any(|o| o.starts_with("quality=")) {
                options.push("quality=good");
            }
            film(
                scene,
                dir,
                path,
                &target(name)?,
                seconds,
                Settings::parse(&options)?,
            )
        }
        _ => Err(HELP.into()),
    }
}

/// Frames leave the GPU, then map, composite and compress on CPU threads
/// while the next frame is already tracing.
fn film(
    scene: &Scene,
    dir: &Path,
    path: &str,
    target: &Path,
    seconds: f32,
    settings: Settings,
) -> Res<String> {
    let count = ((seconds * settings.fps as f32).round() as usize).max(1);
    if count > 3600 {
        return Err("film is limited to 3600 frames".into());
    }
    type Path<'a> = Box<dyn Fn(f32) -> Res<Saved> + Sync + 'a>;
    // The camera at any frame, or between two of them.
    let route: Path = if path == "orbit" {
        let (_, items) = Studio::pose(scene, &settings, settings.time)?;
        let size = settings.size.unwrap_or((1280, 720));
        let turn = stage::orbit(bounds(&items)?, settings.angles(scene)?[1], size);
        Box::new(move |i| turn(i / count as f32))
    } else {
        let stops = path
            .split(',')
            .map(|name| camera(scene, name, &settings))
            .collect::<Res<Vec<_>>>()?;
        if stops.iter().any(|c| c.size() != stops[0].size()) {
            return Err("film cameras need one frame size. Set size=WxH".into());
        }
        Box::new(move |i| Ok(Saved::travel(&stops, i / (count - 1).max(1) as f32)))
    };
    let opening = route(0.)?;
    let size = opening.size();
    let mut studio = Studio::new(scene, dir, settings, opening)?;
    for i in 0..count {
        studio.layer[1] = studio.layer[1].max(route(i as f32)?.position().z);
    }
    let fps = studio.settings.fps;
    let video = target.extension().is_some_and(|e| e == "mp4");
    if video && studio.settings.trim.backdrop == Backdrop::Clear {
        return Err(
            "mp4 has no transparency. Name a folder for PNG frames, or set bg=RRGGBB".into(),
        );
    }
    if video {
        if target.try_exists().map_err(|e| e.to_string())? {
            return Err("that file exists. Choose an unused name".into());
        }
        let mut reel = reel::Reel::open(target, size, fps)?;
        let report = roll(&studio, &route, count, true, &mut |_, rgb| reel.put(&rgb))?;
        let bytes = reel.close(target)?;
        return Ok(format!("{} {report}, {bytes} bytes", target.display()));
    }
    delivery::bundle(target, |out| {
        roll(&studio, &route, count, false, &mut |i, png| {
            out.put(&format!("{i:04}.png"), &png)
        })
    })
}
/// Trace every frame and hand them over in order, as PNG files or raw RGB.
fn roll(
    studio: &Studio<'_>,
    route: &(dyn Fn(f32) -> Res<Saved> + Sync),
    count: usize,
    raw: bool,
    put: &mut dyn FnMut(usize, Vec<u8>) -> Res<()>,
) -> Res<String> {
    let started = Instant::now();
    let token = operation::token();
    let fps = studio.settings.fps;
    let mut note = String::new();
    let mut size = (0, 0);
    std::thread::scope(|threads| {
        // Pose ahead of the GPU. One waiting frame bounds memory.
        let (posed_in, posed) = std::sync::mpsc::sync_channel(1);
        let ahead = token.clone();
        threads.spawn(move || {
            for i in 0..count {
                let time = studio.settings.time + i as f32 / fps as f32;
                let frame = ahead
                    .on_worker(|| studio.shoot(time, |later| route(i as f32 + later * fps as f32)));
                let failed = frame.is_err();
                if posed_in.send((time, frame)).is_err() || failed {
                    break;
                }
            }
        });
        type Finishing<'s> = std::thread::ScopedJoinHandle<'s, Res<Vec<u8>>>;
        let mut finishing: std::collections::VecDeque<Finishing<'_>> = Default::default();
        let mut written = 0;
        for i in 0..count {
            operation::checkpoint()?;
            let (time, shot) = posed.recv().map_err(|_| "posing stopped")?;
            let shot = shot?;
            let view = route(i as f32)?;
            size = view.size();
            let image = expose(studio, &shot, i as u32)?;
            if i == 0 {
                note = image.note.clone();
            }
            finishing.push_back(threads.spawn(move || {
                let pixels = studio.develop(&shot, time, image)?;
                if raw {
                    Ok(studio
                        .full(pixels, view)
                        .rgb
                        .iter()
                        .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8])
                        .collect())
                } else {
                    studio.print(pixels, view)
                }
            }));
            while finishing.len() > 3 || (i + 1 == count && !finishing.is_empty()) {
                let done = finishing.pop_front().unwrap().join();
                put(written, done.map_err(|_| "frame encoding failed")??)?;
                written += 1;
            }
        }
        Ok::<_, String>(())
    })?;
    let spent = started.elapsed().as_secs_f64();
    let (w, h) = size;
    Ok(format!(
        "{count} frames {w}x{h} at {fps} fps in {spent:.1} s, {:.0} ms a frame. First: {note}",
        spent * 1e3 / count as f64
    ))
}

#[cfg(test)]
mod tests;

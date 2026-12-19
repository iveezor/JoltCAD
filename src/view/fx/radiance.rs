//! Linear, unclamped FX overlays. Only opt-in layers allocate this pass.
//! Accumulate lens energy in a bounded mip chain before the display shoulder.
use super::*;
use crate::effects::lighting::Glow;

pub(super) struct Radiant {
    pub name: String,
    pub fx: Effect,
    pub style: Style,
    pub panel: Option<(u32, Quad)>,
}

struct Level {
    step: usize,
    size: (usize, usize),
    energy: Vec<Vec3>,
}
impl Level {
    fn new((w, h): (usize, usize), step: usize) -> Self {
        Self {
            step,
            size: (w.div_ceil(step), h.div_ceil(step)),
            energy: Vec::new(),
        }
    }
    fn add(&mut self, x: usize, y: usize, energy: Vec3) {
        let (w, h) = self.size;
        if self.energy.is_empty() {
            self.energy.resize(w * h, Vec3::ZERO);
        }
        let step = self.step;
        self.energy[x / step + y / step * w] += energy / (step * step) as f32;
    }
    fn blur(&mut self) {
        if self.energy.is_empty() {
            return;
        }
        let (w, h) = self.size;
        let mut tmp = vec![Vec3::ZERO; w * h];
        for (dx, dy) in [(1, 0), (0, 1)] {
            for y in 0..h {
                for x in 0..w {
                    let at = |i: isize| {
                        let a = (x as isize + i * dx).clamp(0, w as isize - 1) as usize;
                        let b = (y as isize + i * dy).clamp(0, h as isize - 1) as usize;
                        self.energy[b * w + a]
                    };
                    tmp[y * w + x] = (at(-2) + at(2) + (at(-1) + at(1)) * 4. + at(0) * 6.) / 16.;
                }
            }
            std::mem::swap(&mut tmp, &mut self.energy);
        }
    }
    fn read(&self, x: usize, y: usize) -> Vec3 {
        let (w, h) = self.size;
        let p = ((vec2(x as f32, y as f32) + 0.5) / self.step as f32 - 0.5).max(Vec2::ZERO);
        let (x, y) = (p.x as usize, p.y as usize);
        let (i, j) = ((x + 1).min(w - 1), (y + 1).min(h - 1));
        let f = p.fract();
        let at = |a: usize, b: usize| self.energy[a + b * w];
        at(x, y)
            .lerp(at(i, y), f.x)
            .lerp(at(x, j).lerp(at(i, j), f.x), f.y)
    }
}

#[derive(Default, Clone, Copy)]
struct Pixel {
    rgb: Vec3,
    alpha: f32,
    knee: f32,
}
pub(super) struct Hdr {
    size: (usize, usize),
    cores: Vec<Pixel>,
    levels: Vec<Level>,
    focus: Vec<bool>,
}
impl Hdr {
    fn new(size: (usize, usize), inspect: bool) -> Self {
        let (w, h) = size;
        let base = w.max(h).div_ceil(1024).next_power_of_two();
        let levels = (0..8).map(|n| Level::new(size, base << n)).collect();
        Self {
            size,
            cores: vec![Pixel::default(); w * h],
            levels,
            focus: if inspect {
                vec![false; w * h]
            } else {
                Vec::new()
            },
        }
    }
    fn deposit(&mut self, i: usize, light: Vec3, alpha: f32, settings: &Settings) {
        let Settings {
            gain,
            focus,
            knee,
            bloom,
            lo,
            fraction,
        } = *settings;
        let c = light * gain;
        // Define the mask from source coverage. Reducing exposure must
        // never make the measured silhouette disappear from the report.
        if focus && alpha > 0.08 && c.max_element() > 0. {
            self.focus[i] = true;
        }
        let alpha = alpha * gain.min(1.);
        if c.max_element() <= 0. && alpha <= 0. {
            return;
        }
        let p = &mut self.cores[i];
        p.rgb = p.rgb * (1. - alpha) + c;
        p.alpha += (1. - p.alpha) * alpha;
        p.knee = if p.knee == 0. { knee } else { p.knee.min(knee) };
        if bloom > 0. {
            let (x, y) = (i % self.size.0, i / self.size.0);
            let lens = c * bloom;
            if fraction < 1. {
                self.levels[lo].add(x, y, lens * (1. - fraction));
            }
            if fraction > 0. {
                self.levels[lo + 1].add(x, y, lens * fraction);
            }
        }
    }
    fn display(&self, i: usize, background: u32, bloom: bool) -> (Vec3, Vec3) {
        let p = self.cores[i];
        let [_, r, g, b] = background.to_be_bytes();
        let base = linear([r, g, b]);
        let (x, y) = (i % self.size.0, i / self.size.0);
        let glare = if bloom {
            self.levels
                .iter()
                .fold(Vec3::ZERO, |sum, level| sum + level.read(x, y))
        } else {
            Vec3::ZERO
        };
        let raw = base * (1. - p.alpha) + p.rgb + glare;
        // Roll each linear channel into the shoulder separately. The hot
        // center can brighten past a saturated edge on a daylight plate.
        let knee = if p.knee > 0. { p.knee } else { 0.68 };
        let excess = (raw - knee).max(Vec3::ZERO);
        let display = raw.min(Vec3::splat(knee)) + excess / (1. + excess / (1. - knee));
        (raw, display.max(base * (1. - p.alpha)))
    }
    pub(super) fn resolve(&self, pixels: &mut [u32], bloom: bool) {
        pixels.par_iter_mut().enumerate().for_each(|(i, p)| {
            if self.cores[i].knee == 0. && (!bloom || self.levels.is_empty()) {
                return;
            }
            let (_, rgb) = self.display(i, *p, bloom);
            if self.cores[i].knee != 0.
                || rgb != linear([(*p >> 16) as u8, (*p >> 8) as u8, *p as u8])
            {
                *p = encode(rgb);
            }
        });
    }
}

struct Settings {
    gain: f32,
    focus: bool,
    knee: f32,
    bloom: f32,
    lo: usize,
    fraction: f32,
}

impl Backdrop {
    pub(super) fn hdr(&self, time: f32, selector: Option<&str>) -> Hdr {
        let mut field = Hdr::new(self.size, selector.is_some());
        let mut scratch = Vec::new();
        for item in &self.radiant {
            let style = item.style;
            let glow = style.glow.unwrap_or(Glow {
                core: 1.,
                spill: 0.,
                bloom: 0.,
                radius: 8.,
                knee: 0.94,
                focus: 0.,
                range: 1.,
            });
            let scale = glow.radius * self.size.1 as f32 / (512. * field.levels[0].step as f32);
            let level = scale.max(1.).log2().min((field.levels.len() - 1) as f32);
            let settings = Settings {
                gain: glow.core * style.gain(time) * self.lens.ev.exp2(),
                focus: selector.is_some_and(|sel| crate::effects::selected(&item.name, sel)),
                knee: glow.knee,
                bloom: if self.lens.bloom || selector.is_some() {
                    glow.focus * glow.bloom * 0.12
                } else {
                    0.
                },
                lo: level.floor() as usize,
                fraction: level.fract(),
            };
            let mut write = |i, c, a| field.deposit(i, c, a, &settings);
            let mut sprite = |s: Sprite| {
                self.visit(0, self.size.1, s.quad, None, |i, uv| {
                    let c = s.sample(uv);
                    if c.w > 1. / 1024. {
                        write(i, c.truncate(), c.w);
                    }
                });
            };
            match &item.fx {
                Effect::Beam { .. } | Effect::Wave { .. } => {
                    if let Some(beam) = energy::Beam::styled(&self.frame, &item.fx, style, time) {
                        beam.visit(
                            self,
                            0,
                            self.size.1,
                            &mut scratch,
                            style.glow.is_none(),
                            write,
                        );
                    }
                }
                Effect::Particles { .. } => {
                    self.sprites(&item.fx, style.seed(&item.name), time, style.axes, sprite)
                }
                Effect::Panel { sheet, opacity, .. } => {
                    if let (Some((id, q)), Some(tile)) = (item.panel, Tile::sheet(sheet, time)) {
                        self.visit(0, self.size.1, q, Some(id), |i, uv| {
                            let c = tile.sample(uv) * *opacity;
                            if c.w > 1. / 1024. {
                                write(i, c.truncate(), c.w);
                            }
                        });
                    }
                }
                Effect::Hologram {
                    position,
                    width,
                    height,
                    color,
                    sheet,
                } => {
                    let phase = (f64::from(time) * 0.55).fract() * std::f64::consts::TAU;
                    let center =
                        *position + style.axes.z_axis * (0.055 * height * phase.sin() as f32);
                    if let (Some(quad), Some(tile)) = (
                        Quad::billboard(&self.frame, center, vec2(*width, *height), 0.),
                        Tile::sheet(sheet, time),
                    ) {
                        sprite(Sprite {
                            quad,
                            tile: Some(tile),
                            tint: linear(*color),
                            kind: None,
                            age: time,
                        });
                    }
                }
                Effect::Light {
                    position, color, ..
                } => {
                    if let Some(q) =
                        Quad::billboard(&self.frame, *position, Vec2::splat(glow.range * 0.075), 0.)
                    {
                        self.visit(0, self.size.1, q, None, |i, uv| {
                            let a = (1. - (uv * 2. - 1.).length_squared()).max(0.).powi(2);
                            if a > 1. / 1024. {
                                write(i, linear(*color) * a, a);
                            }
                        });
                    }
                }
            }
        }
        field.levels.retain(|level| !level.energy.is_empty());
        for level in &mut field.levels {
            level.blur();
        }
        field
    }
}

impl Hdr {
    /// Compare the exact same visible core against a two-pixel neighbourhood.
    /// Excluding other core pixels avoids measuring a thick stroke against itself.
    fn metrics(&self, pixels: &[u32], bloom: bool) -> serde_json::Value {
        let (w, h) = self.size;
        let mut core = 0;
        let mut raw_clipped = 0;
        let mut clipped = 0;
        let mut mean_core = 0.;
        let mut peak = 0f32;
        let mut ring = vec![false; pixels.len()];
        let luminance = |c: Vec3| c.dot(vec3(0.2126, 0.7152, 0.0722)) as f64;
        for (i, &is_core) in self.focus.iter().enumerate() {
            if !is_core {
                continue;
            }
            let (raw, display) = self.display(i, pixels[i], bloom);
            let (x, y) = (i % w, i / w);
            core += 1;
            mean_core += luminance(display);
            peak = peak.max(raw.max_element());
            raw_clipped += usize::from(raw.max_element() >= 1.);
            clipped += usize::from(encode(display).to_be_bytes()[1..].contains(&255));
            for b in y.saturating_sub(2)..=(y + 2).min(h - 1) {
                for a in x.saturating_sub(2)..=(x + 2).min(w - 1) {
                    ring[b * w + a] = !self.focus[b * w + a];
                }
            }
        }
        let mut mean_neighbor = 0.;
        let mut neighbors = 0;
        for (i, is_neighbor) in ring.into_iter().enumerate() {
            if is_neighbor {
                mean_neighbor += luminance(self.display(i, pixels[i], bloom).1);
                neighbors += 1;
            }
        }
        let contrast = if core > 0 && neighbors > 0 {
            let a = mean_core / core as f64;
            let b = mean_neighbor / neighbors as f64;
            Some((a.max(b) + 0.05) / (a.min(b) + 0.05))
        } else {
            None
        };
        serde_json::json!({
            "core_px":core,"raw_clipped_px":raw_clipped,"clipped_px":clipped,
            "clipped_area":if core>0 {Some(clipped as f64/core as f64)} else {None},
            "raw_clipped_area":if core>0 {Some(raw_clipped as f64/core as f64)} else {None},
            "neighbor_px":neighbors,
            "core_luminance":if core>0 {Some(mean_core/core as f64)} else {None},
            "neighbor_luminance":if neighbors>0 {Some(mean_neighbor/neighbors as f64)} else {None},
            "peak_linear":peak,"contrast":contrast,
        })
    }
}

impl Scene {
    pub(crate) fn exposure_report(
        &self,
        selector: &str,
        time: f32,
        ev: f32,
        azimuth: f32,
        elevation: f32,
    ) -> Result<String, String> {
        use crate::view::{Camera, Mode, frame};
        let items = self.display(time)?;
        let timed = self.fx_frame(time, None)?;
        let mut sample = timed.into_owned();
        sample.effects.mode = Mode::Studio;
        let mut report = serde_json::json!({"focus":selector,"time":time,"ev":ev,"size":[256,192]});
        let camera = Camera {
            azimuth,
            elevation,
            ..Camera::default()
        };
        for (name, hour, ambient) in [("bright", 14., [128, 130, 146]), ("dark", 0., [12, 14, 25])]
        {
            sample.effects.clock = hour;
            sample.effects.ambient = ambient;
            sample.effects.brightness = 2.;
            let mut image = frame(
                &items,
                (256, 192),
                camera,
                None,
                &[],
                Some(&sample),
                Mode::Studio,
            );
            image.lens.ev = ev;
            let mut pixels = std::mem::take(&mut image.pixels);
            image.layers(time, &mut pixels);
            let hdr = image.hdr(time, Some(selector));
            report[name] = serde_json::json!({"bloom_off":hdr.metrics(&pixels,false),"bloom_on":hdr.metrics(&pixels,true)});
        }
        Ok(report.to_string())
    }
}

impl Effect {
    /// Bake a single unoccluded emissive RGBA card using the same linear
    /// compositor as the preview. The card keeps its own world frame. Occlusion
    /// belongs to the destination depth buffer, never to the source camera.
    pub(crate) fn fx_card(
        &self,
        name: &str,
        style: Style,
        time: f32,
        lens: Lens,
    ) -> Result<([Vec3; 4], Vec<u8>), String> {
        const N: usize = 128;
        let axes = style.axes;
        let (origin, x, y) = match self {
            Effect::Beam { from, to, .. } => {
                let dir = (*to - *from).normalize_or(Vec3::X);
                let up = if dir.dot(axes.z_axis.normalize_or(Vec3::Z)).abs() < 0.94 {
                    axes.z_axis
                } else {
                    axes.x_axis
                };
                (*from, dir, up)
            }
            Effect::Wave { position, .. } => (*position, axes.x_axis, axes.y_axis),
            Effect::Particles { position, .. }
            | Effect::Hologram { position, .. }
            | Effect::Light { position, .. } => (*position, axes.x_axis, axes.z_axis),
            Effect::Panel { .. } => return Err("use the mounted artwork frame for panel FX".into()),
        };
        let right = x.try_normalize().ok_or("invalid FX card tangent")?;
        let eye = right
            .cross(y)
            .try_normalize()
            .ok_or("invalid FX card orientation")?;
        let up = eye.cross(right);
        let mut lo = Vec2::splat(f32::INFINITY);
        let mut hi = -lo;
        let mut include = |p: Vec3, r: Vec2| {
            let v = p - origin;
            let c = vec2(v.dot(right), v.dot(up));
            lo = lo.min(c - r);
            hi = hi.max(c + r);
        };
        match self {
            Effect::Beam { .. } => {
                for k in motion::paths(self, style, time, 16).into_iter().flatten() {
                    include(k.point, Vec2::splat(k.width * 1.25));
                }
            }
            Effect::Wave { radius, width, .. } => {
                include(
                    origin,
                    Vec2::splat(radius * axes.x_axis.length().max(axes.y_axis.length()) + width),
                );
            }
            Effect::Particles { size, .. } => {
                include(origin, Vec2::splat(*size));
                motion::particles(self, axes, style.seed(name), time, 1, |p| {
                    include(p.position, Vec2::splat(p.diameter * 0.75))
                });
            }
            Effect::Hologram { width, height, .. } => {
                include(
                    origin,
                    vec2(width * 0.5, height * (0.5 + 0.055 * axes.z_axis.length())),
                );
            }
            Effect::Light { .. } => include(
                origin,
                Vec2::splat(style.glow.map_or(0.05, |g| g.range * 0.05)),
            ),
            Effect::Panel { .. } => unreachable!(),
        }
        let half = (lo + hi) * 0.5;
        let center = origin + right * half.x + up * half.y;
        let side = (hi - lo).max_element().max(0.001) * 1.22;
        if !center.is_finite() || !side.is_finite() || side > 2e6 {
            return Err("invalid FX card extent".into());
        }
        let frame = Frame {
            center,
            eye,
            right,
            up,
            origin: Vec2::splat(N as f32 * 0.5 - 0.5),
            scale: N as f32 / side,
            inv_distance: 0.,
            near: 0.,
            extent: side,
            floor: 0.,
        };
        let layer = Backdrop {
            frame,
            size: (N, N),
            pixels: Vec::new(),
            depth: vec![crate::view::EMPTY; N * N],
            panels: Vec::new(),
            emitters: Vec::new(),
            radiant: vec![Radiant {
                name: name.into(),
                fx: self.clone(),
                style,
                panel: None,
            }],
            lens,
        };
        let hdr = layer.hdr(time, None);
        let mut rgba = Vec::with_capacity(4 * N * N);
        for i in 0..N * N {
            let (_, rgb) = hdr.display(i, 0, lens.bloom);
            // Destinations expect straight alpha. Reserve enough coverage for
            // the brightest halo channel before unpremultiplying.
            let alpha = hdr.cores[i].alpha.max(rgb.max_element()).clamp(0., 1.);
            let [_, r, g, b] = encode(rgb / alpha.max(1e-8)).to_be_bytes();
            rgba.extend_from_slice(&[r, g, b, (alpha * 255. + 0.5) as u8]);
        }
        let mut png = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut png, N as u32, N as u32);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.set_compression(png::Compression::Fast);
            let mut writer = enc.write_header().map_err(|e| e.to_string())?;
            writer.write_image_data(&rgba).map_err(|e| e.to_string())?;
            writer.finish().map_err(|e| e.to_string())?;
        }
        let corners =
            [-right - up, right - up, right + up, -right + up].map(|d| center + d * (side * 0.5));
        Ok((corners, png))
    }
}

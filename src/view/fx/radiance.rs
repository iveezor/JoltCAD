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
    fn blur(&mut self) {
        if self.energy.is_empty() {
            return;
        }
        let (w, h) = self.size;
        let mut tmp = vec![Vec3::ZERO; w * h];
        for (dx, dy) in [(1isize, 0isize), (0, 1)] {
            let src = &self.energy;
            tmp.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
                for (x, out) in row.iter_mut().enumerate() {
                    let at = |i: isize| {
                        let a = (x as isize + i * dx).clamp(0, w as isize - 1) as usize;
                        let b = (y as isize + i * dy).clamp(0, h as isize - 1) as usize;
                        src[b * w + a]
                    };
                    *out = (at(-2) + at(2) + (at(-1) + at(1)) * 4. + at(0) * 6.) / 16.;
                }
            });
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
    fn display(&self, i: usize, background: u32, bloom: bool) -> (Vec3, Vec3) {
        let p = self.cores[i];
        let base = linear(crate::media::unpack_rgb(background));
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
        let knee = if p.knee > 0. { p.knee.min(0.999) } else { 0.68 };
        let excess = (raw - knee).max(Vec3::ZERO);
        let display = raw.min(Vec3::splat(knee)) + excess / (1. + excess / (1. - knee));
        (raw, display.max(base * (1. - p.alpha)))
    }
    pub(super) fn resolve(&self, pixels: &mut [u32], bloom: bool) {
        let has_bloom = bloom && !self.levels.is_empty();
        pixels.par_iter_mut().enumerate().for_each(|(i, p)| {
            let has_core = self.cores[i].knee != 0.;
            if !has_core && !has_bloom {
                return;
            }
            if !has_core {
                let (x, y) = (i % self.size.0, i / self.size.0);
                let glare = self
                    .levels
                    .iter()
                    .fold(Vec3::ZERO, |sum, level| sum + level.read(x, y));
                if glare == Vec3::ZERO {
                    return;
                }
                let base = linear(crate::media::unpack_rgb(*p));
                let raw = base + glare;
                let knee = 0.68;
                let excess = (raw - knee).max(Vec3::ZERO);
                let rgb =
                    (raw.min(Vec3::splat(knee)) + excess / (1. + excess / (1. - knee))).max(base);
                if rgb != base {
                    *p = encode(rgb);
                }
                return;
            }
            let (_, rgb) = self.display(i, *p, has_bloom);
            *p = encode(rgb);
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

enum PreparedKind<'a> {
    Beam(energy::Beam, bool),
    Sprites(Vec<Sprite<'a>>),
    Panel(u32, Quad, Tile<'a>, f32),
    Light(Quad, Vec3),
}

struct BandLevels {
    rows: [(usize, usize); 8],
    widths: [usize; 8],
    steps: [usize; 8],
    energy: [Vec<Vec3>; 8],
}
impl BandLevels {
    fn new(levels: &[Level], start: usize, end: usize) -> Self {
        let mut rows = [(0, 0); 8];
        let mut widths = [0; 8];
        let mut steps = [1; 8];
        for (k, level) in levels.iter().enumerate() {
            let s = level.step;
            let ly0 = start / s;
            let ly1 = (end.saturating_sub(1)) / s;
            rows[k] = (ly0, ly1 - ly0 + 1);
            widths[k] = level.size.0;
            steps[k] = s;
        }
        Self {
            rows,
            widths,
            steps,
            energy: std::array::from_fn(|_| Vec::new()),
        }
    }
    fn add(&mut self, level: usize, x: usize, y: usize, energy: Vec3) {
        let (ly0, lh) = self.rows[level];
        let lw = self.widths[level];
        let step = self.steps[level];
        let buf = &mut self.energy[level];
        if buf.is_empty() {
            buf.resize(lw * lh, Vec3::ZERO);
        }
        let ly = y / step - ly0;
        buf[x / step + ly * lw] += energy / (step * step) as f32;
    }
}

impl Backdrop {
    pub(super) fn hdr(&self, time: f32, selector: Option<&str>) -> Hdr {
        let mut field = Hdr::new(self.size, selector.is_some());
        let mut prepared = Vec::with_capacity(self.radiant.len());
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
            let kind = match &item.fx {
                Effect::Beam { .. } | Effect::Wave { .. } => {
                    let Some(beam) = energy::Beam::styled(&self.frame, &item.fx, style, time)
                    else {
                        continue;
                    };
                    PreparedKind::Beam(beam, style.glow.is_none())
                }
                Effect::Particles { .. } => {
                    let mut list = Vec::new();
                    self.sprites(&item.fx, style.seed(&item.name), time, style.axes, |s| {
                        list.push(s)
                    });
                    if list.is_empty() {
                        continue;
                    }
                    PreparedKind::Sprites(list)
                }
                Effect::Panel { sheet, opacity, .. } => {
                    let (Some((id, q)), Some(tile)) = (item.panel, Tile::sheet(sheet, time)) else {
                        continue;
                    };
                    PreparedKind::Panel(id, q, tile, *opacity)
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
                    let (Some(quad), Some(tile)) = (
                        Quad::billboard(&self.frame, center, vec2(*width, *height), 0.),
                        Tile::sheet(sheet, time),
                    ) else {
                        continue;
                    };
                    PreparedKind::Sprites(vec![Sprite {
                        quad,
                        tile: Some(tile),
                        tint: linear(*color),
                        kind: None,
                        age: time,
                    }])
                }
                Effect::Light {
                    position, color, ..
                } => {
                    let Some(q) = Quad::billboard(
                        &self.frame,
                        *position,
                        Vec2::splat(glow.range * 0.075),
                        0.,
                    ) else {
                        continue;
                    };
                    PreparedKind::Light(q, linear(*color))
                }
            };
            prepared.push((settings, kind));
        }
        let (w, h) = self.size;
        let rows = h
            .div_ceil((rayon::current_num_threads() * 4).min(48))
            .max(24);
        let levels_meta = &field.levels;
        let fill_band = |band: usize,
                         cores_band: &mut [Pixel],
                         mut focus_band: Option<&mut [bool]>| {
            let start = band * rows;
            let band_rows = cores_band.len() / w;
            let end = start + band_rows;
            let mut local_levels = BandLevels::new(levels_meta, start, end);
            let mut scratch = Vec::new();
            for (settings, kind) in &prepared {
                let mut deposit = |local_i: usize, light: Vec3, alpha: f32| {
                    let c = light * settings.gain;
                    if let Some(focus) = focus_band.as_deref_mut()
                        && settings.focus
                        && alpha > 0.08
                        && c.max_element() > 0.
                    {
                        focus[local_i] = true;
                    }
                    let alpha = alpha * settings.gain.min(1.);
                    if c.max_element() <= 0. && alpha <= 0. {
                        return;
                    }
                    let p = &mut cores_band[local_i];
                    p.rgb = p.rgb * (1. - alpha) + c;
                    p.alpha += (1. - p.alpha) * alpha;
                    p.knee = if p.knee == 0. {
                        settings.knee
                    } else {
                        p.knee.min(settings.knee)
                    };
                    if settings.bloom > 0. {
                        let x = local_i % w;
                        let y = start + local_i / w;
                        let lens = c * settings.bloom;
                        if settings.fraction < 1. {
                            local_levels.add(settings.lo, x, y, lens * (1. - settings.fraction));
                        }
                        if settings.fraction > 0. {
                            local_levels.add(settings.lo + 1, x, y, lens * settings.fraction);
                        }
                    }
                };
                match kind {
                    PreparedKind::Beam(beam, halo) => {
                        beam.visit(self, start, band_rows, &mut scratch, *halo, deposit);
                    }
                    PreparedKind::Sprites(list) => {
                        for s in list {
                            self.visit(start, end, s.quad, None, |i, uv| {
                                let c = s.sample(uv);
                                if c.w > 1. / 1024. {
                                    deposit(i, c.truncate(), c.w);
                                }
                            });
                        }
                    }
                    PreparedKind::Panel(id, q, tile, opacity) => {
                        self.visit(start, end, *q, Some(*id), |i, uv| {
                            let c = tile.sample(uv) * *opacity;
                            if c.w > 1. / 1024. {
                                deposit(i, c.truncate(), c.w);
                            }
                        });
                    }
                    PreparedKind::Light(q, tint) => {
                        self.visit(start, end, *q, None, |i, uv| {
                            let a = (1. - (uv * 2. - 1.).length_squared()).max(0.).powi(2);
                            if a > 1. / 1024. {
                                deposit(i, *tint * a, a);
                            }
                        });
                    }
                }
            }
            local_levels
        };
        let band_levels: Vec<BandLevels> = if selector.is_some() {
            field
                .cores
                .par_chunks_mut(w * rows)
                .zip(field.focus.par_chunks_mut(w * rows))
                .enumerate()
                .map(|(band, (cores_band, focus_band))| {
                    fill_band(band, cores_band, Some(focus_band))
                })
                .collect()
        } else {
            field
                .cores
                .par_chunks_mut(w * rows)
                .enumerate()
                .map(|(band, cores_band)| fill_band(band, cores_band, None))
                .collect()
        };
        for local in band_levels {
            for (k, buf) in local.energy.into_iter().enumerate() {
                if buf.is_empty() {
                    continue;
                }
                let level = &mut field.levels[k];
                let (lw, lh) = level.size;
                if level.energy.is_empty() {
                    level.energy.resize(lw * lh, Vec3::ZERO);
                }
                let offset = local.rows[k].0 * lw;
                for (dst, src) in level.energy[offset..offset + buf.len()].iter_mut().zip(buf) {
                    *dst += src;
                }
            }
        }
        field.levels.retain(|level| !level.energy.is_empty());
        field.levels.par_iter_mut().for_each(Level::blur);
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
        let luminance = |c: Vec3| crate::media::luma(c) as f64;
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
            let [r, g, b] = crate::media::unpack_rgb(encode(rgb / alpha.max(1e-8)));
            rgba.extend_from_slice(&[r, g, b, (alpha * 255. + 0.5) as u8]);
        }
        let png = crate::media::encode_rgba_png(N as u32, N as u32, &rgba, true)?;
        let corners =
            [-right - up, right - up, right + up, -right + up].map(|d| center + d * (side * 0.5));
        Ok((corners, png))
    }
}

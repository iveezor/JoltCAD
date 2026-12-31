//! Lighting domes. A real sky, a photographic studio or an HDR panorama turns
//! any scene into a finished picture without placing lamps by hand.
use super::*;
use std::f32::consts::{PI, TAU};

pub(in crate::view) struct Dome {
    pub size: (usize, usize),
    pub texels: Vec<Vec3>,
}
/// A distant source too small and bright to store in the dome.
#[derive(Clone, Copy)]
pub(in crate::view) struct Sun {
    pub direction: Vec3,
    pub energy: Vec3,
    pub slope: f32,
}
pub(in crate::view) struct Light {
    pub dome: Option<Dome>,
    pub sun: Sun,
}
fn direction(u: f32, v: f32) -> Vec3 {
    let (s, c) = (v * PI).sin_cos();
    let (y, x) = (u * TAU).sin_cos();
    vec3(s * x, s * y, c)
}
impl Dome {
    fn paint(size: (usize, usize), color: impl Fn(Vec3) -> Vec3 + Sync) -> Self {
        let (w, h) = size;
        let texels = (0..w * h)
            .into_par_iter()
            .map(|i| {
                color(direction(
                    ((i % w) as f32 + 0.5) / w as f32,
                    ((i / w) as f32 + 0.5) / h as f32,
                ))
            })
            .collect();
        Self { size, texels }
    }
    /// Bilinear radiance in a direction. Matches background() in trace.wgsl.
    #[cfg(feature = "reference")]
    pub fn at(&self, d: Vec3) -> Vec3 {
        let (w, h) = self.size;
        let u = (d.y.atan2(d.x) / TAU).rem_euclid(1.);
        let p = vec2(u * w as f32, d.z.clamp(-1., 1.).acos() / PI * h as f32) - 0.5;
        let f = p.floor();
        let t = p - f;
        let get = |x: i32, y: i32| {
            let x = (f.x as i32 + x).rem_euclid(w as i32) as usize;
            let y = (f.y as i32 + y).clamp(0, h as i32 - 1) as usize;
            self.texels[y * w + x]
        };
        get(0, 0)
            .lerp(get(1, 0), t.x)
            .lerp(get(0, 1).lerp(get(1, 1), t.x), t.y)
    }
    /// Light arriving on a level white surface, divided by pi.
    fn level(&self) -> f32 {
        let (w, h) = self.size;
        let rows: f64 = self
            .texels
            .par_chunks_exact(w)
            .enumerate()
            .map(|(y, row)| {
                let theta = (y as f32 + 0.5) / h as f32 * PI;
                let mean = row.iter().map(|c| crate::media::luma(*c)).sum::<f32>() / w as f32;
                (mean * theta.cos().max(0.) * theta.sin()) as f64
            })
            .sum();
        (rows * 2. * std::f64::consts::PI / h as f64) as f32
    }
    fn scale(&mut self, gain: f32) {
        self.texels.par_iter_mut().for_each(|c| *c *= gain);
    }
}

/// Single scattering through an exponential atmosphere. Air, haze and ozone
/// give the blue zenith, pale horizon and warm low sun.
struct Air {
    sun: Vec3,
}
impl Air {
    const GROUND: f32 = 6_360_000.;
    const TOP: f32 = 6_420_000.;
    const RAYLEIGH: Vec3 = Vec3::new(5.8e-6, 13.5e-6, 33.1e-6);
    const OZONE: Vec3 = Vec3::new(0.65e-6, 1.88e-6, 0.085e-6);
    const HAZE: f32 = 5e-6;
    fn exit(p: Vec3, d: Vec3) -> f32 {
        let b = p.dot(d);
        (b * b - p.length_squared() + Self::TOP * Self::TOP)
            .max(0.)
            .sqrt()
            - b
    }
    /// Air, haze and ozone amounts at an altitude.
    fn density(p: Vec3) -> Vec3 {
        let h = (p.length() - Self::GROUND).max(0.);
        vec3(
            (-h / 8000.).exp(),
            (-h / 1200.).exp(),
            (1. - (h - 25000.).abs() / 15000.).max(0.),
        )
    }
    fn fade(depth: Vec3) -> Vec3 {
        (-(Self::RAYLEIGH * depth.x
            + Vec3::splat(Self::HAZE * 1.1 * depth.y)
            + Self::OZONE * depth.z))
            .exp()
    }
    fn toward_sun(&self, p: Vec3) -> Vec3 {
        const STEPS: usize = 8;
        let length = Self::exit(p, self.sun) / STEPS as f32;
        let mut depth = Vec3::ZERO;
        for i in 0..STEPS {
            let q = p + self.sun * ((i as f32 + 0.5) * length);
            if q.length() < Self::GROUND {
                return Vec3::ZERO;
            }
            depth += Self::density(q) * length;
        }
        Self::fade(depth)
    }
    fn color(&self, d: Vec3) -> Vec3 {
        const STEPS: usize = 20;
        let start = vec3(0., 0., Self::GROUND + 60.);
        let d = vec3(d.x, d.y, d.z.max(0.004)).normalize();
        let end = Self::exit(start, d);
        let mu = d.dot(self.sun);
        let air = 3. / (16. * PI) * (1. + mu * mu);
        let g = 0.76f32;
        let haze = (1. - g * g) / (4. * PI * (1. + g * g - 2. * g * mu).powf(1.5));
        let mut depth = Vec3::ZERO;
        let mut sum = Vec3::ZERO;
        let mut near = 0.;
        for i in 0..STEPS {
            // Finer steps close to the ground, where the density is.
            let far = end * ((i + 1) as f32 / STEPS as f32).powi(2);
            let step = far - near;
            let p = start + d * (near + step * 0.5);
            let rho = Self::density(p);
            depth += rho * step * 0.5;
            let lit = self.toward_sun(p);
            let fade = Self::fade(depth);
            let once = Self::RAYLEIGH * (rho.x * air) + Vec3::splat(Self::HAZE * rho.y * haze);
            // An even glow stands in for repeated scattering.
            let again = (Self::RAYLEIGH * rho.x + Vec3::splat(Self::HAZE * rho.y))
                * (0.055 * (0.25 + 0.75 * self.sun.z.max(0.)));
            sum += fade * (once * lit + again * lit.lerp(Vec3::ONE, 0.25)) * step;
            depth += rho * step * 0.5;
            near = far;
        }
        sum
    }
}

/// Clear sky for a sun direction, exposed so that a level white surface under
/// full daylight sits just below display white.
pub(in crate::view) fn daylight(sun: Vec3, night: bool) -> Light {
    let air = Air { sun };
    let low = Air {
        sun: vec3(sun.x, sun.y, sun.z.max(0.)).normalize_or(Vec3::Z),
    };
    let mut dome = Dome::paint((1024, 512), |d| air.color(d));
    let through = low.toward_sun(vec3(0., 0., Air::GROUND + 60.));
    // The solar disc is about 0.27 degrees in radius. A slightly larger one
    // keeps contact shadows soft at the scale of small props.
    let slope = 0.0075;
    let mut energy = through * (sun.z * 12.).clamp(0., 1.);
    // Thin haze and clouds scatter more light than clear air alone, so open
    // shade keeps about a quarter of the light and loses some of its blue.
    let sky = dome.level();
    let direct = crate::media::luma(energy) * sun.z.max(0.) / PI;
    let lift = (0.34 * direct / sky.max(1e-9)).max(1.);
    dome.texels.par_iter_mut().for_each(|c| {
        let gray = crate::media::luma(*c);
        *c = c.lerp(Vec3::splat(gray), 0.36) * lift;
    });
    // Ground below the horizon reflects the light that falls on it.
    let falling = dome.level() * PI + crate::media::luma(energy) * sun.z.max(0.);
    let bounce = vec3(0.38, 0.355, 0.32) * (falling / PI);
    let (w, h) = dome.size;
    dome.texels.par_iter_mut().enumerate().for_each(|(i, c)| {
        let z = direction(0., ((i / w) as f32 + 0.5) / h as f32).z;
        let t = (-z * 24.).clamp(0., 1.);
        *c = c.lerp(bounce, t * t * (3. - 2. * t));
    });
    let level = dome.level() + crate::media::luma(energy) * sun.z.max(0.) / PI;
    // Eyes and cameras open up at dusk, but not all the way.
    let target = if night {
        0.05
    } else {
        0.3 + 0.95 * (sun.z * 3.).clamp(0., 1.)
    };
    let gain = target / level.max(1e-9);
    dome.scale(gain);
    energy *= gain;
    if night {
        let tint = vec3(0.62, 0.78, 1.25);
        dome.texels.par_iter_mut().for_each(|c| *c *= tint);
        energy *= tint;
    }
    Light {
        dome: Some(dome),
        sun: Sun {
            direction: sun,
            energy,
            slope,
        },
    }
}

fn ramp(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
/// Product photography: a large key, a broad fill, a strip light behind and a
/// pale sweep. Lights stay fixed relative to the camera.
pub(in crate::view) fn studio(eye: Vec3) -> Light {
    boxes(eye, false)
}
/// Even, bright light for small pictures, with the glow of a white table from
/// below. Metal finds something bright to mirror, and shade keeps its color.
pub(in crate::view) fn soft(eye: Vec3) -> Light {
    boxes(eye, true)
}
fn boxes(eye: Vec3, soft: bool) -> Light {
    let front = vec3(eye.x, eye.y, 0.).normalize_or(-Vec3::Y);
    let left = Vec3::Z.cross(front) * -1.;
    let panel = |toward: Vec3, wide: f32, tall: f32| {
        let n = toward.normalize();
        let x = Vec3::Z.cross(n).normalize_or(Vec3::X);
        (n, x, n.cross(x), wide, tall)
    };
    let key = panel(front * 0.62 + left * 0.95 + Vec3::Z * 0.95, 0.62, 0.52);
    let fill = panel(front * 0.55 - left * 1.0 + Vec3::Z * 0.42, 0.75, 0.65);
    let rim = panel(-front * 1.0 - left * 0.55 + Vec3::Z * 0.75, 0.22, 0.75);
    let top = panel(Vec3::Z + front * 0.05, 0.55, 0.35);
    // Key, fill, rim, top, then the room below and above.
    let power = if soft {
        [7., 2.6, 12., 2.5, 2.2, 1.4]
    } else {
        [10., 1.3, 12., 2.5, 0.10, 0.34]
    };
    let glow = move |(n, x, y, wide, tall): (Vec3, Vec3, Vec3, f32, f32), d: Vec3| {
        let c = d.dot(n);
        if c <= 0. {
            return 0.;
        }
        let (u, v) = (d.dot(x) / c / wide, d.dot(y) / c / tall);
        ramp(1.06, 0.94, u.abs()) * ramp(1.06, 0.94, v.abs()) * (1. - 0.25 * (u * u + v * v) * 0.5)
    };
    let mut dome = Dome::paint((1024, 512), |d| {
        let mut room = power[4] + (power[5] - power[4]) * ramp(-0.3, 0.9, d.z);
        if soft {
            // Darker behind and to one side, so that flat metal has a gradient.
            room *= 0.7 + 0.3 * d.dot((front + left * 0.8).normalize());
        }
        Vec3::splat(room)
            + vec3(1., 0.965, 0.92) * (power[0] * glow(key, d))
            + vec3(0.86, 0.93, 1.) * (power[1] * glow(fill, d))
            + vec3(0.95, 0.98, 1.) * (power[2] * glow(rim, d))
            + Vec3::splat(power[3] * glow(top, d))
    });
    let gain = if soft { 1.55 } else { 1.3 } / dome.level();
    dome.scale(gain);
    Light {
        dome: Some(dome),
        sun: Sun {
            direction: Vec3::Z,
            energy: Vec3::ZERO,
            slope: 0.01,
        },
    }
}

/// Radiance RGBE panorama, normalized to daylight exposure.
pub(in crate::view) fn panorama(bytes: &[u8]) -> Res<Light> {
    const BAD: &str = "expected a Radiance .hdr panorama, at most 8192x4096";
    let mut at = 0;
    let mut line = || {
        let rest = bytes.get(at..)?;
        let n = rest.iter().position(|&b| b == b'\n')?;
        at += n + 1;
        std::str::from_utf8(&rest[..n]).ok()
    };
    if !line().is_some_and(|l| l.starts_with("#?")) {
        return Err(BAD.into());
    }
    while !line().ok_or(BAD)?.trim().is_empty() {}
    let size: Vec<_> = line().ok_or(BAD)?.split_whitespace().collect();
    let ["-Y", h, "+X", w] = size[..] else {
        return Err(BAD.into());
    };
    let (w, h): (usize, usize) = (w.parse().map_err(|_| BAD)?, h.parse().map_err(|_| BAD)?);
    if !(8..=8192).contains(&w) || !(4..=4096).contains(&h) {
        return Err(BAD.into());
    }
    let mut data = bytes[at..].iter().copied();
    let mut next = || data.next().ok_or(BAD);
    let mut rows = vec![[0u8; 4]; w * h];
    for row in rows.chunks_exact_mut(w) {
        let lead = [next()?, next()?, next()?, next()?];
        let coded = lead[0] == 2 && lead[1] == 2 && lead[2] < 128;
        if !coded {
            row[0] = lead;
            for p in &mut row[1..] {
                *p = [next()?, next()?, next()?, next()?];
            }
            continue;
        }
        if (lead[2] as usize) << 8 | lead[3] as usize != w {
            return Err(BAD.into());
        }
        for channel in 0..4 {
            let mut x = 0;
            while x < w {
                let n = next()?;
                let (run, repeat) = if n > 128 {
                    (n as usize - 128, Some(next()?))
                } else {
                    (n as usize, None)
                };
                if run == 0 || x + run > w {
                    return Err(BAD.into());
                }
                for p in &mut row[x..x + run] {
                    p[channel] = match repeat {
                        Some(v) => v,
                        None => next()?,
                    };
                }
                x += run;
            }
        }
    }
    // Panoramas turn clockwise seen from above. The dome turns the other way.
    let texels = (0..w * h)
        .into_par_iter()
        .map(|i| {
            let [r, g, b, e] = rows[i / w * w + (w - 1 - i % w)];
            if e == 0 {
                return Vec3::ZERO;
            }
            vec3(r as f32, g as f32, b as f32) * 2f32.powi(e as i32 - 136)
        })
        .collect();
    let mut dome = Dome {
        size: (w, h),
        texels,
    };
    let gain = 1. / dome.level().max(1e-9);
    dome.scale(gain);
    Ok(Light {
        dome: Some(dome),
        sun: Sun {
            direction: Vec3::Z,
            energy: Vec3::ZERO,
            slope: 0.01,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn daylight_is_bright_blue_above_and_warm_at_dusk() {
        let noon = daylight(vec3(0.3, -0.2, 0.9).normalize(), false);
        let d = noon.dome.unwrap();
        let up = d.texels[0];
        assert!(up.z > up.x * 1.25, "zenith {up}");
        let sun = noon.sun.energy;
        assert!(sun.x > sun.z && sun.x < sun.z * 1.6, "noon sun {sun}");
        let level = d.level() + crate::media::luma(sun) * noon.sun.direction.z / PI;
        assert!((level - 1.25).abs() < 0.04, "{level}");
        // Direct light dominates a clear day, with readable shade.
        let ratio = crate::media::luma(sun) * noon.sun.direction.z / PI / d.level();
        assert!((2.0..4.0).contains(&ratio), "{ratio}");
        let dusk = daylight(vec3(1., 0., 0.06).normalize(), false).sun.energy;
        assert!(dusk.x > 3. * dusk.z, "dusk sun {dusk}");
    }
    #[test]
    fn panorama_reads_flat_and_run_length_rows() {
        let mut file = b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 4 +X 8\n".to_vec();
        for y in 0..4u8 {
            if y == 1 {
                file.extend([2, 2, 0, 8]);
                for v in [128u8, 128, 128, 129] {
                    file.extend([136, v]);
                }
            } else {
                for _ in 0..8 {
                    file.extend([128, 128, 128, 129]);
                }
            }
        }
        let light = panorama(&file).unwrap().dome.unwrap();
        assert_eq!(light.size, (8, 4));
        assert!(
            light
                .texels
                .iter()
                .all(|c| c.distance(light.texels[0]) < 1e-6)
        );
        assert!(panorama(&file[..60]).is_err());
        assert!(panorama(b"P6").is_err());
    }
}

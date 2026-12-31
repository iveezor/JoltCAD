//! High-quality offline path. Color stays scene-linear until display mapping.
//! Only this opt-in path allocates a second image for HDR and filtering.
use super::*;
use crate::{delivery, operation};
use inspection::Projection;
use serde_json::json;
mod transport;
use transport::World;
type Res<T> = Result<T, String>;
pub(crate) const HELP: &str = "reference camera|@lock NEW_FOLDER samples seed [bounces=6 every=N denoise=off radius=.1 scatter=single|walk time=0 frame=0]";

#[derive(Clone, Copy)]
struct Settings {
    samples: u32,
    seed: u32,
    bounces: usize,
    every: u32,
    denoise: bool,
    radius: f32,
    walk: bool,
    frame: usize,
    time: f32,
}
impl Settings {
    fn parse(camera: &str, samples: &str, seed: &str, opts: &[&str]) -> Res<Self> {
        let samples = samples.parse().map_err(|_| "expected sample count")?;
        let seed = seed.parse().map_err(|_| "expected integer seed")?;
        let mut cfg = Self {
            samples,
            seed,
            bounces: 6,
            every: samples,
            denoise: false,
            radius: 0.1,
            walk: false,
            frame: 0,
            time: 0.,
        };
        let mut seen = std::collections::BTreeSet::new();
        for word in opts {
            let (k, v) = word.split_once('=').ok_or(HELP)?;
            if !seen.insert(k) {
                return Err(format!("duplicate reference option {k}"));
            }
            match (k, v) {
                ("denoise", "on" | "off") => cfg.denoise = v == "on",
                ("scatter", "walk" | "single") => cfg.walk = v == "walk",
                ("radius", _) => cfg.radius = v.parse().map_err(|_| "expected radius in metres")?,
                ("time", _) if !camera.starts_with('@') => {
                    cfg.time = v.parse().map_err(|_| "expected seconds")?
                }
                ("frame", _) if camera.starts_with('@') => {
                    cfg.frame = v.parse().map_err(|_| "expected frame number")?
                }
                ("bounces", _) => cfg.bounces = v.parse().map_err(|_| "expected bounce count")?,
                ("every", _) => {
                    cfg.every = v
                        .parse()
                        .map_err(|_| "expected positive progress interval")?
                }
                _ => return Err(format!("invalid reference option {word}. {HELP}")),
            }
        }
        if !(1..=4096).contains(&samples)
            || !(1..=samples).contains(&cfg.every)
            || samples.div_ceil(cfg.every) > 64
            || !(1..=16).contains(&cfg.bounces)
            || !(0.0..=10.).contains(&cfg.radius)
            || !(0.0..=86400.).contains(&cfg.time)
        {
            return Err("reference needs 1..4096 samples, <=64 passes, 1..16 bounces, radius 0..10 m and time 0..86400 s".into());
        }
        Ok(cfg)
    }
}
struct Guide {
    id: u32,
    depth: f32,
    n: Vec3,
    albedo: Vec3,
}
fn mapped(x: Vec3) -> u32 {
    fx::encode(x / (1. + x))
}
fn filter(
    mut src: Vec<Vec3>,
    guide: &[Guide],
    cover: &[u8],
    (w, h): (usize, usize),
    spp: u32,
) -> Res<Vec<Vec3>> {
    // Partly clear pixels hold as much light as they are covered.
    let share = |i: usize| cover.get(i).map_or(1., |c| f32::from(*c) / 255.);
    let stop = operation::token();
    // À trous cross-bilateral filter. Never borrow pixels across part IDs.
    for step in [1, 2] {
        src = (0..src.len())
            .into_par_iter()
            .map(|i| {
                if i % 256 == 0 {
                    stop.check()?;
                }
                let g = &guide[i];
                let rim = g.id == u32::MAX;
                if rim && matches!(share(i), 0. | 1.) {
                    return Ok(src[i]);
                }
                let (x, y) = ((i % w) as i32, (i / w) as i32);
                let mut total = 0.;
                let mut sum = Vec3::ZERO;
                for v in -2..=2i32 {
                    for u in -2..=2i32 {
                        let (cx, cy) = (x + u * step, y + v * step);
                        if !(0..w as i32).contains(&cx) || !(0..h as i32).contains(&cy) {
                            continue;
                        }
                        let j = cy as usize * w + cx as usize;
                        let b = &guide[j];
                        let (a, b_col) = (src[i], src[j]);
                        let spatial = (u * u + v * v) as f32 * 0.32;
                        if rim {
                            total += (-spatial).exp() * share(j);
                            sum += b_col * (-spatial).exp();
                            continue;
                        }
                        if g.id != b.id {
                            continue;
                        }
                        let scale = a.abs().max_element().max(b_col.abs().max_element()).max(1.);
                        let (sa, sb) = (a / scale, b_col / scale);
                        let d = sa.distance_squared(sb)
                            / (0.1 / (scale * scale) + sa.length_squared() + sb.length_squared());
                        let e = spatial
                            + 8. * g.albedo.distance_squared(b.albedo)
                            + 16. * g.n.distance_squared(b.n)
                            + 0.55 * (g.depth - b.depth).abs() / step as f32
                            + d * (spp as f32).sqrt().min(16.);
                        let weight = (-e).exp();
                        total += weight * share(j);
                        sum += b_col * weight;
                    }
                }
                Ok(if total > 0. {
                    sum / total * share(i)
                } else {
                    src[i]
                })
            })
            .collect::<Res<Vec<_>>>()?;
    }
    Ok(src)
}
fn pfm(values: &[Vec3], (w, h): (usize, usize)) -> Vec<u8> {
    let mut file = format!("PF\n{w} {h}\n-1.0\n").into_bytes();
    file.reserve(values.len() * 12);
    for row in values.chunks_exact(w).rev() {
        for p in row {
            for x in p.to_array() {
                file.extend(x.to_le_bytes());
            }
        }
    }
    file
}
fn project(c: Saved) -> Projection {
    let film = c.size();
    Projection::camera(c, film, [0, 0, film.0, film.1], 0., None, 1.)
}
fn add(world: &World<'_>, sums: &mut [Vec3], samples: std::ops::Range<u32>) -> Res<()> {
    let stop = operation::token();
    sums.par_iter_mut().enumerate().try_for_each(|(i, p)| {
        for k in samples.clone() {
            if k % 32 == 0 || k == samples.start {
                stop.check()?;
            }
            *p += world.sample(i, k);
        }
        if p.is_finite() && p.min_element() >= 0. {
            Ok(())
        } else {
            Err("nonfinite reference radiance, check scene scale and lights".into())
        }
    })
}
fn image(values: &[Vec3], scale: f32, film: (usize, usize)) -> Res<Vec<u8>> {
    inspection::png(values.iter().map(|c| mapped(*c * scale)).collect(), film)
}
pub(super) fn trace(
    scene: &Scene,
    c: Saved,
    items: &[Draw],
    samples: u32,
    seed: u32,
    radius: f32,
) -> Res<Vec<u8>> {
    let p = project(c);
    let cfg = Settings {
        samples,
        seed,
        radius,
        bounces: 6,
        every: samples,
        denoise: false,
        walk: false,
        frame: 0,
        time: 0.,
    };
    let world = World::new(scene, items, p, cfg, None)?;
    let mut sums = vec![Vec3::ZERO; p.size.0 * p.size.1];
    add(&world, &mut sums, 0..samples)?;
    image(&sums, c.ev.exp2() / samples as f32, p.size)
}
/// Settings shared with `photo` when it runs without a GPU.
pub(super) struct Request {
    pub samples: u32,
    pub seed: u32,
    pub bounces: usize,
    pub denoise: bool,
    pub radius: f32,
    pub walk: bool,
    pub guides: bool,
    /// Leave the sky out and report how much of each pixel is covered.
    pub clear: bool,
}
/// Object and view depth in each pixel.
type Guides = Vec<(u32, f32)>;
/// Linear radiance and, when asked, what each pixel shows.
pub(super) fn develop(
    scene: &Scene,
    items: &[Draw],
    projection: Projection,
    r: Request,
    light: Option<&auger::sky::Light>,
) -> Res<(Vec<Vec3>, Guides, Vec<u8>)> {
    let cfg = Settings {
        samples: r.samples,
        seed: r.seed,
        bounces: r.bounces,
        every: r.samples,
        denoise: r.denoise,
        radius: r.radius,
        walk: r.walk,
        frame: 0,
        time: 0.,
    };
    let mut world = World::new(scene, items, projection, cfg, light)?;
    world.clear = r.clear;
    let size = projection.size;
    let mut pixels = vec![Vec3::ZERO; size.0 * size.1];
    add(&world, &mut pixels, 0..r.samples)?;
    let gain = (r.samples as f32).recip();
    pixels.par_iter_mut().for_each(|p| *p *= gain);
    let cover = if r.clear {
        (0..pixels.len())
            .into_par_iter()
            .map(|i| world.cover(i, r.samples))
            .collect()
    } else {
        Vec::new()
    };
    if !r.denoise && !r.guides {
        return Ok((pixels, Vec::new(), cover));
    }
    let guide: Vec<_> = (0..pixels.len())
        .into_par_iter()
        .map(|i| world.guide(i))
        .collect();
    let hits = if r.guides {
        guide.iter().map(|g| (g.id, g.depth)).collect()
    } else {
        Vec::new()
    };
    if r.denoise {
        pixels = filter(pixels, &guide, &cover, size, r.samples)?;
    }
    Ok((pixels, hits, cover))
}
pub(crate) fn write(scene: &Scene, fields: &[&str], dir: &Path) -> Res<String> {
    let ["reference", name, folder, samples, seed, opts @ ..] = fields else {
        return Err(HELP.into());
    };
    if !delivery::safe(folder) {
        return Err("expected an unused sibling folder".into());
    }
    let cfg = Settings::parse(name, samples, seed, opts)?;
    let lock = name.strip_prefix('@');
    let poses = if let Some(key) = lock {
        scene.inspection_samples(key, cfg.frame)?
    } else {
        vec![(
            cfg.time,
            project(*scene.cameras.get(*name).ok_or("unknown saved camera")?),
        )]
    };
    let film = poses.first().ok_or("empty reference shutter")?.1.size;
    let pixels = film.0 * film.1;
    let count = poses.len();
    if pixels > MAX_AREA
        || pixels as u64 * cfg.samples as u64 * count as u64 > 268_435_456
        || cfg.samples.div_ceil(cfg.every) as usize * count > 128
    {
        return Err(
            "reference exceeds 8M pixels, 256M samples or 128 passes. Use a crop or reduce samples"
                .into(),
        );
    }
    delivery::bundle(&dir.join(folder), |out| {
        let mut linear = vec![Vec3::ZERO; pixels];
        let mut beauty = vec![Vec3::ZERO; pixels];
        let mut reports = Vec::new();
        let mut passes = Vec::new();
        let mut ev = 0.;
        let started = Instant::now();
        for (frame, &(time, projection)) in poses.iter().enumerate() {
            operation::stage("prepare");
            operation::checkpoint()?;
            let (timed, items, exposure) = if let Some(key) = lock {
                scene.inspection_reference(key, time)?
            } else {
                let timed = scene.fx_frame(time, None)?;
                let items = timed.display(time)?;
                (timed.into_owned(), items, scene.cameras[*name].ev)
            };
            ev = exposure;
            let world = World::new(&timed, &items, projection, cfg, None)?;
            let mut current = vec![Vec3::ZERO; pixels];
            for begin in (0..cfg.samples).step_by(cfg.every as usize) {
                operation::stage("trace");
                let end = (begin + cfg.every).min(cfg.samples);
                let base = frame as u32 * cfg.samples;
                add(&world, &mut current, base + begin..base + end)?;
                let file = if count == 1 {
                    format!("pass-{end:04}.png")
                } else {
                    format!("shutter-{frame:02}-{end:04}.png")
                };
                if cfg.every < cfg.samples {
                    operation::stage("encode");
                    out.put(&file, &image(&current, ev.exp2() / end as f32, film)?)?;
                }
                passes.push(json!({"shutter":frame,"samples":end,"elapsed_ms":started.elapsed().as_secs_f64()*1000.,"png":(cfg.every<cfg.samples).then_some(file)}));
            }
            for (sum, c) in linear.iter_mut().zip(&mut current) {
                *c /= cfg.samples as f32;
                *sum += *c / count as f32;
            }
            let effects = timed.inspection_has_overlay()
                && match lock {
                    None => true,
                    Some(key) => scene.inspection_overlay_enabled(key)?,
                };
            operation::stage("resolve");
            let guide = if cfg.denoise || effects {
                let stop = operation::token();
                (0..pixels)
                    .into_par_iter()
                    .map(|i| {
                        if i % 64 == 0 {
                            stop.check()?;
                        }
                        Ok(world.guide(i))
                    })
                    .collect::<Res<Vec<_>>>()?
            } else {
                vec![]
            };
            if cfg.denoise {
                current = filter(current, &guide, &[], film, cfg.samples)?;
            }
            if effects {
                let display = current.iter().map(|c| mapped(*c * ev.exp2())).collect();
                let composed =
                    timed.inspection_composite(&items, projection, time, display, |i| {
                        let g = &guide[i];
                        (g.id != u32::MAX).then_some((g.id, g.depth))
                    })?;
                for (sum, p) in beauty.iter_mut().zip(composed) {
                    *sum += inspection::decode(p) / count as f32;
                }
            } else {
                for (sum, p) in beauty.iter_mut().zip(current) {
                    let c = p * ev.exp2();
                    *sum += c / (1. + c) / count as f32;
                }
            }
            reports.push(json!({"time":time,"items":items.len(),"ev":ev,"composite_fx":effects}));
        }
        operation::stage("encode");
        out.put("linear.pfm", &pfm(&linear, film))?;
        out.put("raw.png", &image(&linear, ev.exp2(), film)?)?;
        out.put(
            "beauty.png",
            &inspection::png(beauty.into_iter().map(fx::encode).collect(), film)?,
        )?;
        let manifest = json!({"version":1,"size":film,"offset":poses[0].1.offset,"camera":name,
          "samples":cfg.samples,"seed":cfg.seed,"bounces":cfg.bounces,"radius_m":cfg.radius,"denoise":cfg.denoise,
          "scatter":if cfg.walk{"walk"}else{"single"},"passes":passes,"times":reports,
          "hdr":"linear.pfm: RGB f32 little endian, bottom up, pre-exposure, unfiltered, no FX overlays",
          "display":"beauty.png: shutter average after exposure, Reinhard, optional joint bilateral filter before mapping, then depth tested FX",
          "elapsed_ms":started.elapsed().as_secs_f64()*1000.});
        out.put(
            "manifest.json",
            &serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?,
        )?;
        Ok(format!(
            "{}x{} reference, {} x {} spp",
            film.0, film.1, count, cfg.samples
        ))
    })
}

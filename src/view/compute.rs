//! Opt-in pass measurements from a real saved camera. The host and device
//! consume identical attributes, so material error is independent of edge
//! quantization in the hardware rasterizer. No adapter is opened on edits.
use super::*;
use crate::operation;
use glam::{Mat4, Vec4, vec4};
use serde_json::{Value, json};
type Res<T> = Result<T, String>;
pub(crate) const HELP: &str = "gpucheck camera [clip time] [backend=auto|cpu|gpu] [runs=5]";
#[cfg(feature = "gpu")]
mod hardware;
#[cfg(feature = "gpu")]
use hardware::Device;
type Record = [[f32; 4]; 4];
struct Data<'a> {
    input: &'a [Record],
    bones: &'a [Mat4],
    film: (usize, usize),
    pass: usize,
}
struct DeviceRun {
    pixels: Vec<[f32; 4]>,
    elapsed: Vec<f64>,
    upload: f64,
    read: f64,
}
#[cfg(not(feature = "gpu"))]
struct Device {
    label: String,
}
#[cfg(not(feature = "gpu"))]
impl Device {
    fn open() -> Res<Self> {
        Err("GPU omitted from this build".into())
    }
    fn run(&self, _: &Data<'_>, _: usize) -> Res<DeviceRun> {
        Err("GPU omitted from this build".into())
    }
}
fn elapsed(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1e6
}
fn stats(mut t: Vec<f64>) -> Value {
    t.sort_by(f64::total_cmp);
    json!({"median":t[t.len()/2],"p95":t[(95*t.len()).div_ceil(100)-1],"min":t[0]})
}
const PASSES: [&str; 8] = [
    "skin",
    "cull",
    "material",
    "lighting",
    "ao",
    "transparency",
    "post",
    "frame",
];

fn visibility_mask(t: [Vec4; 3]) -> bool {
    // Conservative homogeneous half-space rejection. Near-plane straddlers
    // go on to clipping, exactly as in the hardware pipeline.
    !(t.iter().all(|p| p.z <= 0.)
        || t.iter().all(|p| p.x < -p.w)
        || t.iter().all(|p| p.x > p.w)
        || t.iter().all(|p| p.y < -p.w)
        || t.iter().all(|p| p.y > p.w))
}
fn tone(c: Vec3) -> Vec3 {
    (c / (1. + c)).map(|x| {
        if x <= 0.0031308 {
            12.92 * x
        } else {
            1.055 * x.powf(1. / 2.4) - 0.055
        }
    })
}
impl Data<'_> {
    fn ao(&self, i: usize, z: f32) -> f32 {
        let (w, h) = self.film;
        let mut blocked = 0.;
        for (dx, dy) in [
            (-3, 0),
            (3, 0),
            (0, 3),
            (0, -3),
            (2, 2),
            (-2, 2),
            (2, -2),
            (-2, -2),
        ] {
            let (x, y) = ((i % w) as i32 + dx, (i / w) as i32 + dy);
            if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 {
                continue;
            }
            let delta = self.input[y as usize * w + x as usize][1][3] - z;
            if delta > 0.5 {
                blocked += 1. / (1. + delta * delta * 0.02);
            }
        }
        1. - 0.09 * blocked
    }
    fn eval(&self, i: usize) -> [f32; 4] {
        let [a, b, c, d] = self.input[i].map(Vec4::from);
        if self.pass == 0 {
            let mut result = Vec4::ZERO;
            for k in 0..4 {
                result += (self.bones[b[k] as usize] * a) * c[k];
            }
            return result.to_array();
        }
        if self.pass == 1 {
            return [if visibility_mask([a, b, c]) { 1. } else { 0. }, 0., 0., 1.];
        }
        let base = a.truncate();
        let f0 = Vec3::splat(0.04).lerp(base, a.w);
        let alpha = (c.w * c.w).max(0.003);
        if self.pass == 2 {
            return f0.extend(alpha).to_array();
        }
        let ao = if matches!(self.pass, 4 | 7) {
            self.ao(i, b.w)
        } else {
            1.
        };
        if self.pass == 4 {
            return Vec3::splat(ao).extend(1.).to_array();
        }
        let v = c.truncate();
        let n = b.truncate();
        let key = vec3(-0.4, -0.6, 0.7).normalize();
        let sky = vec3(0.14, 0.22, 0.32) * (0.7 + 0.25 * v.z);
        let lit = if b.w < -1.0e18 {
            sky
        } else {
            let h = (v + key).normalize_or(n);
            let nl = n.dot(key).max(0.);
            let nh = n.dot(h).clamp(0., 1.);
            let q = 1. + (alpha * alpha - 1.) * nh * nh;
            let dggx = alpha * alpha / (std::f32::consts::PI * q * q).max(1e-8);
            let spec = f0.lerp(Vec3::ONE, (1. - v.dot(h).clamp(0., 1.)).powi(5)) * dggx;
            (base * (1. - a.w) * (0.18 + 0.64 * nl) + spec * (0.12 * nl)) * ao + d.truncate()
        };
        let composite = sky.lerp(lit, d.w);
        let color = match self.pass {
            3 => lit,
            5 => composite,
            _ => tone(composite),
        };
        color.extend(1.).to_array()
    }
}
struct Run {
    device: Option<Device>,
    reason: Option<String>,
    required: bool,
    runs: usize,
    report: Value,
}
impl Run {
    fn new(backend: &str, runs: usize) -> Res<Self> {
        let mut reason = None;
        let required = backend == "gpu";
        let device = if backend == "cpu" {
            None
        } else if std::env::var_os("JOLTCAD_GPU").is_some_and(|v| v == "off") {
            if required {
                return Err("hardware probe disabled by JOLTCAD_GPU=off".into());
            }
            reason = Some("disabled by JOLTCAD_GPU=off".to_owned());
            None
        } else {
            match std::panic::catch_unwind(Device::open)
                .unwrap_or_else(|_| Err("adapter initialization failed".into()))
            {
                Ok(x) => Some(x),
                Err(e) if required => return Err(e),
                Err(e) => {
                    reason = Some(e);
                    None
                }
            }
        };
        Ok(Self {
            device,
            reason,
            required,
            runs,
            report: json!({}),
        })
    }
    fn pass(&mut self, data: Data<'_>, tol: f32) -> Res<Vec<[f32; 4]>> {
        let name = PASSES[data.pass];
        let mut times = Vec::new();
        let mut cpu = vec![[0.; 4]; data.input.len()];
        let stop = operation::token();
        for r in 0..=self.runs {
            let t = Instant::now();
            cpu.par_iter_mut().enumerate().try_for_each(|(i, p)| {
                if i % 2048 == 0 {
                    stop.check()?;
                }
                *p = data.eval(i);
                Ok::<_, String>(())
            })?;
            if r != 0 {
                times.push(elapsed(t));
            }
            std::hint::black_box(&cpu);
        }
        if !cpu.iter().flatten().all(|v| v.is_finite()) {
            return Err(format!("nonfinite CPU {name} reference"));
        }
        let mut result =
            json!({"count":cpu.len(),"cpu_us":stats(times),"tolerance":tol,"choice":"cpu"});
        if let Some(device) = &self.device {
            let sampled = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                device.run(&data, self.runs)
            }))
            .unwrap_or_else(|_| Err(format!("GPU {name} failed")));
            match sampled {
                Ok(gpu) => {
                    let mut max = 0f32;
                    let mut sum = 0.;
                    if gpu.pixels.len() != cpu.len() {
                        return Err("short GPU readback".into());
                    }
                    for (a, b) in cpu.iter().flatten().zip(gpu.pixels.iter().flatten()) {
                        if !b.is_finite() {
                            return Err(format!("nonfinite GPU {name}"));
                        }
                        let error = (a - b).abs();
                        max = max.max(error);
                        sum += f64::from(error).powi(2);
                    }
                    let gpu_time = stats(gpu.elapsed);
                    let fast = gpu_time["median"].as_f64().unwrap() + gpu.upload + gpu.read
                        < result["cpu_us"]["median"].as_f64().unwrap();
                    result["gpu_us"] = gpu_time;
                    result["upload_us"] = json!(gpu.upload);
                    result["readback_us"] = json!(gpu.read);
                    result["max_error"] = json!(max);
                    result["rmse"] = json!((sum / (cpu.len() * 4) as f64).sqrt());
                    result["within_tolerance"] = json!(max <= tol);
                    if max <= tol && fast {
                        result["choice"] = json!("gpu");
                    }
                }
                Err(e) if self.required => return Err(e),
                Err(e) => {
                    self.reason = Some(e);
                    self.device = None;
                }
            }
        }
        self.report[name] = result;
        Ok(cpu)
    }
}
fn surfaces(items: &[Draw], f: &Frame, film: (usize, usize)) -> Vec<Record> {
    let hits = visibility(items, f, film);
    let normal: Vec<_> = items.iter().map(Draw::normal_matrix).collect();
    hits.into_par_iter()
        .enumerate()
        .map(|(i, hit)| {
            let plane = f.image_plane(vec2((i % film.0) as f32, (i / film.0) as f32));
            let v = f.toward_eye(plane);
            if !hit.z.is_finite() {
                return [
                    [0.; 4],
                    [0., 0., 0., -1.0e20],
                    v.extend(1.).to_array(),
                    [0.; 4],
                ];
            }
            let id = hit.id as usize;
            let obj = &items[id];
            let face = hit.first as usize / 3;
            let b = hit.b as f32 / 65535.;
            let c = hit.c as f32 / 65535.;
            let w = vec3(1. - b - c, b, c);
            let [n0, n1, n2] = obj.mesh.indices.as_chunks::<3>().0[face]
                .map(|j| Vec3::from(obj.mesh.normals[j as usize]));
            let mut n = (normal[id] * (n0 * w.x + n1 * w.y + n2 * w.z)).normalize_or(Vec3::Z);
            if v.dot(n) < 0. {
                n = -n;
            }
            let p = f.center + f.relative(plane, hit.z);
            let s = optics::Surface::sample(obj, face, optics::coords(obj, face, w), p, n);
            [
                s.base.extend(s.metal).to_array(),
                s.n.extend(hit.z).to_array(),
                v.extend(s.rough).to_array(),
                s.emission.extend(s.opacity * (1. - s.through())).to_array(),
            ]
        })
        .collect()
}
pub(crate) fn check(scene: &Scene, args: &[&str]) -> Res<String> {
    let [name, opts @ ..] = args else {
        return Err(HELP.into());
    };
    let camera = *scene.cameras.get(*name).ok_or("unknown saved camera")?;
    let film = camera.size();
    if film.0 * film.1 > 1_048_576 {
        return Err("gpucheck camera limit 1M pixels".into());
    }
    let (clip, t, opts) = match opts {
        [action, second, more @ ..] if !action.contains('=') => (
            Some(*action),
            second
                .parse::<f32>()
                .ok()
                .filter(|v| v.is_finite() && *v >= 0.)
                .ok_or(HELP)?,
            more,
        ),
        _ => (None, 0., opts),
    };
    let mut runs = 5;
    let mut backend = "auto";
    let mut keys = std::collections::BTreeSet::new();
    for arg in opts {
        let (k, v) = arg.split_once('=').ok_or(HELP)?;
        if !keys.insert(k) {
            return Err(format!("duplicate option {k}"));
        }
        match (k, v) {
            ("backend", "cpu" | "gpu" | "auto") => backend = v,
            ("runs", _) => runs = v.parse().map_err(|_| HELP)?,
            _ => return Err(HELP.into()),
        }
    }
    if !(1..=31).contains(&runs) {
        return Err("gpucheck runs must be 1..31".into());
    }
    let mut run = Run::new(backend, runs)?;
    let start = Instant::now();
    let originals = scene.draws();
    let count: usize = originals.iter().map(|(_, d)| d.mesh.positions.len()).sum();
    if count == 0
        || count > 1_048_576
        || originals
            .iter()
            .map(|(_, d)| d.mesh.indices.len() / 3)
            .sum::<usize>()
            > 1_048_576
    {
        return Err("gpucheck requires 1..1048576 vertices and triangles".into());
    }
    let native = if let Some(c) = clip {
        scene.rig.pose(&originals, c, t)?
    } else {
        originals.clone()
    };
    let mut bones = if let Some(c) = clip {
        scene.rig.compute_transforms(c, t)?
    } else {
        Vec::new()
    };
    let fixed = bones.len() as f32;
    bones.push(Mat4::IDENTITY);
    let mut weighted = 0;
    let mut fallback = 0;
    let mut groups = Vec::with_capacity(count);
    let mut cpu = Vec::with_capacity(count);
    for ((id, d), (_, posed)) in originals.iter().zip(&native) {
        let (_, dual, corrected) = scene.rig.deformation_flags(id);
        let nonlinear = (dual || corrected) && clip.is_some();
        let influences = if clip.is_some() && !nonlinear {
            scene.rig.surface_weights(id, d)
        } else {
            None
        };
        if nonlinear {
            fallback += d.mesh.positions.len();
        }
        if influences.is_some() {
            weighted += d.mesh.positions.len();
        }
        for (i, position) in d.mesh.positions.iter().enumerate() {
            let reference = posed
                .matrix
                .transform_point3(posed.mesh.positions[i].into());
            cpu.push(reference);
            let p = if nonlinear {
                reference
            } else {
                d.matrix.transform_point3((*position).into())
            };
            let (ids, weights) = influences
                .as_ref()
                .map_or(([fixed; 4], [1., 0., 0., 0.]), |a| {
                    (a[i].0.map(f32::from), a[i].1)
                });
            groups.push([p.extend(1.).to_array(), ids, weights, [0.; 4]]);
        }
    }
    let setup = elapsed(start);
    let mut measure = |pass, input: &[Record], tolerance| {
        run.pass(
            Data {
                input,
                bones: &bones,
                film,
                pass,
            },
            tolerance,
        )
    };
    let result = measure(0, &groups, 0.0001)?;
    let peak = cpu
        .iter()
        .zip(&result)
        .map(|(p, r)| p.distance(Vec4::from(*r).truncate()) * 1000.)
        .fold(0f32, f32::max);
    drop(groups);
    drop(cpu);
    drop(result);
    drop(native);
    let f = camera.frame(film.0, film.1);
    let items = if let Some(c) = clip {
        scene.pose(c, t)?
    } else {
        scene.items()
    };
    let clip_position = |p: Vec3| {
        let d = (p - f.center) * f.scale;
        let w = 1. - d.dot(f.eye) * f.inv_focal();
        vec4(
            (d.dot(f.right) + w * (f.origin.x + 0.5)) * 2. / film.0 as f32 - w,
            (-d.dot(f.up) + w * (f.origin.y + 0.5)) * 2. / film.1 as f32 - w,
            w - f.near,
            w,
        )
        .to_array()
    };
    let mut triangles = Vec::new();
    for obj in &items {
        for tri in obj.mesh.indices.as_chunks::<3>().0 {
            let mut input = [[0.; 4]; 4];
            input[..3].copy_from_slice(&tri.map(|j| {
                clip_position(
                    obj.matrix
                        .transform_point3(obj.mesh.positions[j as usize].into()),
                )
            }));
            triangles.push(input);
        }
    }
    let keep = measure(1, &triangles, 0.)?
        .iter()
        .filter(|v| v[0] > 0.)
        .count();
    drop(triangles);
    let start = Instant::now();
    let inputs = surfaces(&items, &f, film);
    let prep = elapsed(start);
    for (i, &tol) in [0.00001, 0.005, 0.00001, 0.005, 0.001, 0.001]
        .iter()
        .enumerate()
    {
        operation::checkpoint()?;
        measure(i + 2, &inputs, tol)?;
    }
    Ok(json!({"schema":"joltcad.compute.v1","backend":run.device.as_ref().map_or("cpu",|d|&d.label),
        "cpu_fallback":run.reason,"runs":runs,"weighted_vertices":weighted,"nonlinear_cpu_vertices":fallback,
        "pixels":inputs.len(),"native_skin_peak_mm":peak,"potentially_visible_triangles":keep,
        "geometry_prepare_us":setup,"cpu_visibility_and_maps_us":prep,"passes":run.report,
        "method":"Independent synchronized kernels, common host inputs. Frame is fused shading after visibility and texture sampling. Choice includes transfers and applies to this measurement only."}).to_string())
}

// The fast material draft is a separate review mode. It never substitutes
// for full lighting, shadows, FX or refraction in existing previews.
fn cpu_frame(data: &Data<'_>) -> Vec<[f32; 4]> {
    (0..data.input.len())
        .into_par_iter()
        .map(|i| data.eval(i))
        .collect()
}
#[cfg(feature = "gpu")]
fn selected(data: &Data<'_>) -> Vec<[f32; 4]> {
    use std::cell::RefCell;
    // Test the actual adapter only after a user requests a draft. Cache one
    // decision per film size class and discard the device on a lost submission.
    type Calibrated = Option<(Device, [Option<bool>; 8])>;
    thread_local! {static DEVICE:RefCell<Option<Calibrated>>=const{RefCell::new(None)};}
    if std::env::var_os("JOLTCAD_GPU").is_some_and(|p| p == "off") || data.input.len() < 65536 {
        return cpu_frame(data);
    }
    let result = DEVICE.with_borrow_mut(|cache| {
        let work = std::panic::catch_unwind(std::panic::AssertUnwindSafe(
            || -> Res<Option<Vec<[f32; 4]>>> {
                let Some((device, table)) =
                    cache.get_or_insert_with(|| Device::open().ok().map(|d| (d, [None; 8])))
                else {
                    return Ok(None);
                };
                let key = (data.input.len().ilog2() - 16) as usize;
                if table[key] == Some(false) {
                    return Ok(None);
                }
                if table[key].is_none() {
                    // Driver compilation and first submission are one-time
                    // costs. Compare warm end-to-end work including transfers.
                    device.run(data, 0)?;
                }
                let t = Instant::now();
                let gpu = device.run(data, 0)?.pixels;
                let cost = t.elapsed();
                if gpu.len() != data.input.len() || !gpu.iter().flatten().all(|c| c.is_finite()) {
                    return Err("invalid draft device output".into());
                }
                if table[key].is_none() {
                    let t = Instant::now();
                    let cpu = cpu_frame(data);
                    let benefit = cost < t.elapsed();
                    let accurate = cpu
                        .iter()
                        .flatten()
                        .zip(gpu.iter().flatten())
                        .all(|(x, y)| (x - y).abs() <= 0.001);
                    table[key] = Some(benefit && accurate);
                    if table[key] == Some(false) {
                        return Ok(Some(cpu));
                    }
                }
                Ok(Some(gpu))
            },
        ));
        match work {
            Ok(Ok(value)) => value,
            _ => {
                *cache = Some(None);
                None
            }
        }
    });
    result.unwrap_or_else(|| cpu_frame(data))
}
pub(crate) fn draft(scene: &Scene, spec: &str) -> Res<Vec<u8>> {
    let (name, t) = spec.split_once(':').unwrap_or((spec, "0"));
    let time = t
        .parse::<f32>()
        .ok()
        .filter(|v| v.is_finite() && *v >= 0.)
        .ok_or("draft:camera[:second]")?;
    let c = *scene.cameras.get(name).ok_or("unknown saved camera")?;
    let film = c.size();
    if film.0 * film.1 > 1_048_576 {
        return Err("draft camera limit 1M pixels".into());
    }
    let f = c.frame(film.0, film.1);
    let items = scene.display(time)?;
    let input = surfaces(&items, &f, film);
    operation::checkpoint()?;
    let data = Data {
        input: &input,
        bones: &[Mat4::IDENTITY],
        film,
        pass: 7,
    };
    #[cfg(feature = "gpu")]
    let result = selected(&data);
    #[cfg(not(feature = "gpu"))]
    let result = cpu_frame(&data);
    operation::checkpoint()?;
    let pixels = result
        .into_iter()
        .map(|p| {
            let [r, g, b, _] = p.map(|v| (v.clamp(0., 1.) * 255.).round() as u8);
            crate::media::pack_rgb(r, g, b)
        })
        .collect();
    inspection::png(pixels, film)
}

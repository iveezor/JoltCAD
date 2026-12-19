//! Review passes are opt-in. All color paths get the same temporal
//! instants, camera, pose and FX frame. Diagnostic hits use the exact frame
//! instant so probing a mask never picks an averaged motion-blur sample.
use super::*;
use crate::operation;
use rayon::prelude::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Pass {
    Quick,
    Trace,
    Native,
    Fx,
    Highlights,
    Diagnostic(Metric),
    Ids,
    Normal,
    Depth,
    Object(String),
    Mask(String),
    Markup(String),
}
impl Pass {
    pub fn parse(s: &Scene, word: &str) -> Res<Self> {
        Ok(match word {
            "quick" => Self::Quick,
            "trace" => Self::Trace,
            "native" => Self::Native,
            "fx" => Self::Fx,
            "highlights" => Self::Highlights,
            "ids" => Self::Ids,
            "normal" => Self::Normal,
            "depth" => Self::Depth,
            _ => match word.split_once('.') {
                Some(("mask", key)) => {
                    mark(s, key)?.validate(s)?;
                    Self::Mask(key.into())
                }
                Some(("markup", key)) => {
                    mark(s, key)?.validate(s)?;
                    Self::Markup(key.into())
                }
                Some(("object", sel)) => {
                    s.select(sel)?;
                    Self::Object(sel.into())
                }
                _ => Self::Diagnostic(Metric::parse(word)?),
            },
        })
    }
    pub fn name(&self) -> String {
        match self {
            Self::Quick => "quick".into(),
            Self::Trace => "trace".into(),
            Self::Native => "native".into(),
            Self::Fx => "fx".into(),
            Self::Highlights => "highlights".into(),
            Self::Ids => "ids".into(),
            Self::Normal => "normal".into(),
            Self::Depth => "depth".into(),
            Self::Diagnostic(m) => m.name().into(),
            Self::Mask(k) => format!("mask.{k}"),
            Self::Markup(k) => format!("markup.{k}"),
            Self::Object(sel) => format!("object.{sel}"),
        }
    }
}

fn uses_overlay(s: &Scene, lock: &Lock, passes: &[Pass]) -> bool {
    lock.fx
        && passes
            .iter()
            .any(|p| matches!(p, Pass::Quick | Pass::Trace | Pass::Markup(_) | Pass::Fx))
        && has_overlay(s)
}

/// Keep a single account for publication, the optional fresh reference
/// (including a full-film reference for crops), and all temporal samples.
#[derive(Default)]
pub(super) struct Work {
    pixels: u64,
    samples: u64,
    posed: u64,
}
impl Work {
    pub fn reserve(
        &mut self,
        s: &Scene,
        lock: &Lock,
        passes: &[Pass],
        frames: usize,
        retained: usize,
    ) -> Res<()> {
        if passes.is_empty() || passes.len() > 24 || frames * passes.len() > 1800 {
            return Err("choose 1..24 passes and at most 1800 images".into());
        }
        let (w, h) = lock.size();
        let area = w * h;
        let native = passes.contains(&Pass::Native);
        if native {
            lock.require_scene_only("native uses the saved scene lights without inspection panels, rotation, isolation or cut")?;
        }
        let quick = passes
            .iter()
            .any(|p| matches!(p, Pass::Quick | Pass::Markup(_)));
        let trace = passes.contains(&Pass::Trace);
        let highlights = passes.contains(&Pass::Highlights);
        let traced = trace || highlights;
        let color_count = usize::from(quick)
            + usize::from(trace)
            + usize::from(native)
            + usize::from(passes.contains(&Pass::Fx));
        if area * (passes.len() + (color_count + usize::from(highlights && !trace)) * 4) + retained
            > 64 * 1024 * 1024
        {
            return Err("review working set too large, use fewer passes or a crop".into());
        }
        self.pixels += frames as u64 * area as u64 * passes.len() as u64;
        if self.pixels > 128 * 1024 * 1024 {
            return Err(
                "review exceeds 128 MP including verification, request a smaller crop or frame=N"
                    .into(),
            );
        }
        let temporal_rays =
            area as u64 * (u64::from(quick) + u64::from(trace) * lock.samples as u64);
        let single_rays = if highlights && !trace {
            area as u64 * lock.samples as u64
        } else {
            0
        };
        let composites = if uses_overlay(s, lock, passes) {
            color_count - usize::from(native)
        } else {
            0
        };
        let screen_samples =
            (u64::from(native) + composites as u64) * (lock.film.0 * lock.film.1) as u64;
        self.samples +=
            frames as u64 * ((temporal_rays + screen_samples) * lock.temporal as u64 + single_rays);
        if self.samples > 64 * 1024 * 1024 {
            return Err(
                "review exceeds 64M color samples, reduce samples, crop, temporal or frames".into(),
            );
        }
        // Bound repeated deformation even when shading a single output pixel.
        if lock.clip.is_some() {
            let moving = s
                .objects
                .iter()
                .filter(|(id, _)| s.rig.is_bound(id))
                .map(|(_, o)| o.tris())
                .sum::<usize>();
            let evaluations = 1 + if lock.shutter > 0. && color_count > 0 {
                lock.temporal
            } else if lock.shutter > 0. && traced {
                1
            } else {
                0
            };
            self.posed += moving as u64 * frames as u64 * evaluations as u64;
            if self.posed > 256 * 1024 * 1024 {
                return Err("review exceeds 256M posed triangles, reduce temporal samples or request frame=N".into());
            }
        }
        Ok(())
    }
}

pub(super) struct ResultFrame {
    pub images: Vec<Vec<u32>>,
    pub report: Value,
}

/// Selective ray shading can use a local film window. Bloom and sprite
/// occlusion depend on light outside that window, so the FX pass gets a
/// full-depth buffer and the original film resolution. The compositor
/// reads the base color only at its destination pixel.
struct Visibility {
    local: Arc<Vec<Sample>>,
    full: Option<(Projection, Arc<Vec<Sample>>)>,
    reused: bool,
}
impl Visibility {
    fn capture(world: &World, lock: &Lock, overlay: bool) -> Res<Self> {
        let p = world.projection;
        if overlay && lock.film != p.size {
            let full = p.full(lock.film);
            let (hits, reused) = world.primary_in(full)?;
            let local = Arc::new(p.window(&hits, lock.film.0));
            Ok(Self {
                local,
                full: Some((full, hits)),
                reused,
            })
        } else {
            let (local, reused) = world.primary()?;
            Ok(Self {
                local,
                full: None,
                reused,
            })
        }
    }
    fn composite(&self, world: &World, s: &Scene, time: f32, pixels: Vec<u32>) -> Vec<u32> {
        let p = world.projection;
        let Some((full, hits)) = &self.full else {
            return composite(world, p, &self.local, s, time, pixels);
        };
        let film = p.expand(&pixels);
        let film = composite(world, *full, hits, s, time, film);
        p.window(&film, full.size.0)
    }
}

struct Accumulate {
    color: Vec<Vec3>,
    display_referred: bool,
    exact: Option<Vec<u32>>,
}
impl Accumulate {
    fn new(n: usize) -> Self {
        Self {
            color: vec![Vec3::ZERO; n],
            display_referred: false,
            exact: None,
        }
    }
    fn add_rgb(&mut self, pixels: Vec<u32>, temporal: usize) {
        if temporal == 1 {
            self.exact = Some(pixels);
            return;
        }
        self.display_referred = true;
        self.color
            .par_iter_mut()
            .zip(pixels.par_iter())
            .for_each(|(sum, &p)| *sum += view::decode(p));
    }
    fn add_linear(&mut self, color: &[Vec3]) {
        self.color
            .par_iter_mut()
            .zip(color.par_iter())
            .for_each(|(sum, &p)| *sum += p);
    }
    fn finish(mut self, lock: &Lock) -> Vec<u32> {
        if let Some(pixels) = self.exact {
            return pixels;
        }
        if self.display_referred {
            self.color
                .par_iter()
                .map(|c| view::encode(*c / lock.temporal as f32))
                .collect()
        } else {
            self.color
                .par_iter_mut()
                .for_each(|c| *c /= lock.temporal as f32);
            beauty::encode(&self.color, &lock.look)
        }
    }
}
fn average(
    acc: &mut Option<Accumulate>,
    s: &Scene,
    lock: &Lock,
    world: &World,
    hits: &Visibility,
    t: f32,
    linear: &[Vec3],
) {
    let Some(acc) = acc else {
        return;
    };
    if lock.fx && has_overlay(s) {
        let pixels = hits.composite(world, s, t, beauty::encode(linear, &lock.look));
        acc.add_rgb(pixels, lock.temporal);
    } else {
        acc.add_linear(linear);
    }
}

fn overlay(base: &[u32], mask: &[u32], width: usize) -> Vec<u32> {
    let accent = view::linear([255, 153, 40]);
    base.par_iter()
        .zip(mask.par_iter())
        .enumerate()
        .map(|(i, (&p, &m))| {
            if m == 0 {
                return p;
            }
            let edge = i < width
                || i + width >= mask.len()
                || i % width == 0
                || i % width + 1 == width
                || [i - 1, i + 1, i - width, i + width]
                    .into_iter()
                    .any(|j| mask[j] == 0);
            if edge {
                0xff9826
            } else {
                view::encode(view::decode(p).lerp(accent, 0.35))
            }
        })
        .collect()
}

pub(super) fn frame(
    s: &Scene,
    lock: &Lock,
    passes: &[Pass],
    index: usize,
    cache: bool,
) -> Res<ResultFrame> {
    operation::checkpoint()?;
    operation::stage("inspection_geometry");
    let (time, phase) = lock.instant(index);
    let sample_times = lock.samples_at(index);
    if passes.iter().all(|p| matches!(p, Pass::Native)) {
        let (w, h) = lock.size();
        let mut acc = Accumulate::new(w * h);
        let mut base_items = None;
        for &(t, sample_phase) in &sample_times {
            operation::checkpoint()?;
            operation::stage("inspection_sample");
            let items = if lock.shutter == 0. {
                if base_items.is_none() {
                    let mut posed_items = posed(s, lock.clip.as_deref(), time)?;
                    lock.apply_overrides(s, &mut posed_items);
                    base_items = Some(posed_items);
                }
                base_items.as_deref().unwrap()
            } else {
                let mut posed_items = posed(s, lock.clip.as_deref(), t)?;
                lock.apply_overrides(s, &mut posed_items);
                base_items = Some(posed_items);
                base_items.as_deref().unwrap()
            };
            let timed = s.fx_frame(t, lock.clip.as_deref())?;
            let image = lock.projection(sample_phase).native(
                &timed,
                items,
                lock.camera,
                lock.look.ev,
                t,
                lock.fx,
            );
            acc.add_rgb(image, lock.temporal);
        }
        let report = json!({
            "frame": index,
            "time": time,
            "phase": phase,
            "static_triangles": 0,
            "dynamic_triangles": 0,
            "static_tree_reused": false,
            "static_hits_reused": false,
            "full_film_fx": false,
            "active_objects": s.objects.len(),
            "sample_times": sample_times.iter().map(|pair| pair.0).collect::<Vec<_>>(),
            "passes": {"native": Value::Null}
        });
        return Ok(ResultFrame {
            images: vec![acc.finish(lock)],
            report,
        });
    }
    let world = World::at(s, lock, time, phase, cache)?;
    let overlay_present = uses_overlay(s, lock, passes);
    let visibility = Visibility::capture(&world, lock, overlay_present)?;
    let base = visibility.local.as_slice();
    let n = base.len();
    let mut report = json!({"frame":index,"time":time,"phase":phase,
        "static_triangles":world.static_tris,"dynamic_triangles":world.dynamic_tris,
        "static_tree_reused":world.reused_tree,"static_hits_reused":visibility.reused,
        "full_film_fx":visibility.full.is_some(),
        "active_objects":world.active.iter().take(s.objects.len()).filter(|&&v|v).count(),
        "sample_times":sample_times.iter().map(|pair|pair.0).collect::<Vec<_>>(),
        "passes":{}});
    let mut quick = passes
        .iter()
        .any(|p| matches!(p, Pass::Quick | Pass::Markup(_)))
        .then(|| Accumulate::new(n));
    let mut traced = passes.contains(&Pass::Trace).then(|| Accumulate::new(n));
    let mut native = passes.contains(&Pass::Native).then(|| Accumulate::new(n));
    let mut fx = passes.contains(&Pass::Fx).then(|| Accumulate::new(n));
    let highlights = passes.contains(&Pass::Highlights);
    let temporal_color = quick.is_some() || traced.is_some() || native.is_some() || fx.is_some();
    let mut heat = None;
    let mut first = true;
    if temporal_color || highlights {
        for (t, phase) in sample_times {
            operation::checkpoint()?;
            operation::stage("inspection_sample");
            let posed;
            let capture;
            let (w, visible) = if lock.shutter == 0. {
                (&world, &visibility)
            } else {
                posed = World::at(s, lock, t, phase, cache)?;
                capture = Visibility::capture(&posed, lock, overlay_present)?;
                (&posed, &capture)
            };
            let hits = visible.local.as_slice();
            let timed = s.fx_frame(t, lock.clip.as_deref())?;
            if let Some(a) = &mut native {
                let image =
                    w.projection
                        .native(&timed, &w.items, lock.camera, lock.look.ev, t, lock.fx);
                a.add_rgb(image, lock.temporal);
            }
            if let Some(a) = &mut fx {
                let image = if overlay_present {
                    visible.composite(w, &timed, t, vec![0; n])
                } else {
                    vec![0; n]
                };
                a.add_rgb(image, lock.temporal);
            }
            if quick.is_some() {
                operation::stage("inspection_quick");
                let (linear, reused) = w.colors(&timed, lock, hits, false)?;
                if first {
                    report["quick_radiance_reused"] = json!(reused);
                    report["quick_highlights"] =
                        beauty::highlights(w, hits, &linear, &lock.look, false).1;
                }
                average(&mut quick, &timed, lock, w, visible, t, &linear);
            }
            if traced.is_some() || (highlights && first) {
                operation::stage("inspection_trace");
                let (linear, reused) = w.colors(&timed, lock, hits, true)?;
                if first {
                    report["trace_radiance_reused"] = json!(reused);
                    let (mask, info) = beauty::highlights(w, hits, &linear, &lock.look, highlights);
                    report["trace_highlights"] = info;
                    heat = mask;
                }
                average(&mut traced, &timed, lock, w, visible, t, &linear);
            }
            if !temporal_color {
                break;
            }
            first = false;
        }
    }
    let mut quick = quick.map(|a| a.finish(lock));
    let mut traced = traced.map(|a| a.finish(lock));
    let mut native = native.map(|a| a.finish(lock));
    if let (Some(a), Some(b)) = (&quick, &traced) {
        report["quick_trace_delta"] = rgb_delta(a, b);
    }
    if let (Some(a), Some(b)) = (&native, &traced) {
        report["native_trace_delta"] = rgb_delta(a, b);
    }
    let mut fx = fx.map(|a| a.finish(lock));
    let has_markup = passes.iter().any(|p| matches!(p, Pass::Markup(_)));
    let diagnostics = passes
        .iter()
        .any(|p| matches!(p, Pass::Diagnostic(_)))
        .then(|| Diagnostics::new(s, &world, Parameters::from(lock)));
    let mut images = Vec::with_capacity(passes.len());
    for pass in passes {
        operation::checkpoint()?;
        operation::stage("inspection_pass");
        let mut stats = Value::Null;
        let pixels = match pass {
            Pass::Quick => {
                if has_markup {
                    quick.as_ref().unwrap().clone()
                } else {
                    quick.take().unwrap()
                }
            }
            Pass::Trace => traced.take().unwrap(),
            Pass::Native => native.take().unwrap(),
            Pass::Fx => fx.take().unwrap(),
            Pass::Highlights => heat.take().unwrap(),
            Pass::Diagnostic(metric) => {
                let (pixels, measurements) = diagnostics.as_ref().unwrap().heat(*metric, base)?;
                stats = measurements;
                pixels
            }
            Pass::Ids => base
                .par_iter()
                .map(|hit| {
                    if hit.present() {
                        world.ranges[hit.slot as usize].0 as u32 + 1
                    } else {
                        0
                    }
                })
                .collect(),
            Pass::Object(sel) => {
                let active: Vec<_> = world
                    .names
                    .iter()
                    .map(|id| effects::selected(id, sel))
                    .collect();
                base.par_iter()
                    .map(|hit| {
                        if hit.present() && active[hit.slot as usize] {
                            0xffffff
                        } else {
                            0
                        }
                    })
                    .collect()
            }
            Pass::Mask(key) | Pass::Markup(key) => {
                let m = mark(s, key)?;
                stats = m.info(s, &world.items, Some(world.projection))?;
                let mask = m.mask(s, &world, base)?;
                if matches!(pass, Pass::Markup(_)) {
                    let mut image = overlay(quick.as_ref().unwrap(), &mask, lock.size().0);
                    if m.kind == "point" && mask.iter().any(|&p| p != 0) {
                        let (_, pixel, _) = m.surface(s, &world)?;
                        view::ring(&mut image, lock.size(), pixel, 0xb3ff50);
                    }
                    image
                } else {
                    mask
                }
            }
            Pass::Normal => base
                .par_iter()
                .map(|&hit| {
                    if !hit.present() {
                        return 0;
                    }
                    let normal = world.normal(hit);
                    let [r, g, b] = normal.to_array().map(|c| (c * 127.5 + 127.5).round() as u8);
                    crate::media::pack_rgb(r, g, b)
                })
                .collect(),
            Pass::Depth => {
                let far = base
                    .iter()
                    .filter(|h| h.present())
                    .map(|h| h.distance)
                    .fold(0f32, f32::max)
                    .max(1e-10);
                stats = json!({"range_m":[0.,far],"background":0,"encoding":"1+round(254*distance/far)"});
                base.par_iter()
                    .map(|hit| {
                        if hit.present() {
                            (1 + (hit.distance / far * 254.).round() as u32) * 0x010101
                        } else {
                            0
                        }
                    })
                    .collect()
            }
        };
        report["passes"][pass.name()] = stats;
        images.push(pixels);
    }
    operation::checkpoint()?;
    Ok(ResultFrame { images, report })
}

pub(super) fn preview(s: &Scene, spec: &str) -> Res<Vec<u8>> {
    let tokens = spec.split(':').take(4).collect::<Vec<_>>();
    let [key, pass, args @ ..] = tokens.as_slice() else {
        return Err("expected LOCK:PASS[:FRAME]".into());
    };
    if args.len() > 1 {
        return Err("expected LOCK:PASS[:FRAME]".into());
    }
    let lock = lock(s, key)?;
    let pass = Pass::parse(s, pass)?;
    let index = count(args.first().copied().unwrap_or("0"), 0, lock.frames - 1)?;
    let passes = [pass];
    let prepared = lock.apply(s)?;
    Work::default().reserve(&prepared, lock, &passes, 1, 0)?;
    let pixels = frame(&prepared, lock, &passes, index, true)?
        .images
        .remove(0);
    view::png(pixels, lock.size())
}

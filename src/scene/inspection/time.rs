//! A single clock for pose, camera, lighting, panel and emitter samples.
use super::*;

impl Lock {
    fn fraction(&self, frame: usize, offset: f64) -> (f32, f32) {
        let phase = (frame as f64 + offset) / self.frames as f64;
        (
            (self.time as f64 + phase * self.duration as f64) as f32,
            phase as f32,
        )
    }
    pub fn instant(&self, frame: usize) -> (f32, f32) {
        self.fraction(frame, 0.)
    }
    pub fn samples_at(&self, frame: usize) -> Vec<(f32, f32)> {
        (0..self.temporal)
            .map(|i| {
                let offset = (i as f64 + 0.5) * self.shutter as f64 / self.temporal as f64;
                self.fraction(frame, offset)
            })
            .collect()
    }
    pub fn check_time(&self) -> Res<()> {
        if !(0.0001..=600.).contains(&self.duration) {
            return Err("duration needs 0.0001..600 seconds".into());
        }
        for i in 0..self.frames {
            let (start, _) = self.instant(i);
            let (end, _) = self.instant(i + 1);
            if start >= end
                || self.shutter > 0. && {
                    let width = self.shutter as f64 / self.temporal as f64;
                    let (last, _) = self.fraction(i, (self.temporal as f64 - 0.5) * width);
                    let ulp = (end - end.next_down()) as f64;
                    last >= end || width * self.duration as f64 / (self.frames as f64) < ulp
                }
            {
                return Err(
                    "time spacing loses precision, reduce start time or frame/sample count".into(),
                );
            }
        }
        Ok(())
    }
}

/// Evaluate left of the end as well as exactly on it. The rig wraps a
/// looping clip at exactly its duration, which would mask a bad last key.
fn displacement(first: &[Draw], next: &[Draw]) -> Res<f32> {
    if first.len() != next.len() {
        return Err("clip changed draw slots".into());
    }
    let mut max = 0f32;
    let stop = crate::operation::token();
    for (a, b) in first.iter().zip(next) {
        stop.check()?;
        if Arc::ptr_eq(&a.mesh, &b.mesh) && a.matrix == b.matrix {
            continue;
        }
        if a.mesh.positions.len() != b.mesh.positions.len() {
            return Err("clip topology changed".into());
        }
        for (&x, &y) in a.mesh.positions.iter().zip(&b.mesh.positions) {
            let delta = a
                .matrix
                .transform_point3(x.into())
                .distance(b.matrix.transform_point3(y.into()));
            if !delta.is_finite() {
                return Err("nonfinite motion".into());
            }
            max = max.max(delta);
        }
    }
    Ok(max)
}

fn clip_endpoint(s: &Scene, clip: &str, time: f32) -> Res<Vec<Draw>> {
    crate::operation::checkpoint()?;
    let items = s.rig.pose_exact(&s.draws(), clip, time)?;
    Ok(s.topology_items(items.into_iter().map(|(_, draw)| draw).collect()))
}

type Lamps = BTreeMap<String, (Vec3, f32)>;
fn lamps(s: &Scene, lock: &Lock, time: f32) -> Res<Lamps> {
    let frame = s.fx_frame(time, lock.clip.as_deref())?;
    Ok(frame
        .fx_lights()
        .items
        .iter()
        .filter_map(|(name, e)| match e {
            effects::Effect::Light {
                position,
                brightness,
                ..
            } => Some((name.clone(), (*position, *brightness))),
            _ => None,
        })
        .collect())
}
fn light_delta(a: &Lamps, b: &Lamps) -> Value {
    let mut distance = 0f32;
    let mut brightness = 0f32;
    for (name, (position, power)) in a {
        if let Some((other, energy)) = b.get(name) {
            distance = distance.max(position.distance(*other));
            brightness = brightness.max((power - energy).abs());
        }
    }
    json!({"same_lights":a.keys().eq(b.keys()),"max_position_m":distance,
        "max_brightness_delta":brightness,"exact_repeat":a==b})
}

pub(super) fn has_overlay(s: &Scene) -> bool {
    s.effects
        .items
        .iter()
        .any(|(id, e)| !matches!(e, effects::Effect::Light { .. }) || s.fx_style(id).glow.is_some())
}

fn effect_depth(world: &World, p: Projection, i: usize, mut hit: Sample) -> Option<(u32, f32)> {
    // The geometric ID and mask passes deliberately pick transparent
    // surfaces. Completely cut-out faces must not hide a visible emitter.
    for _ in 0..16 {
        if !hit.present() {
            break;
        }
        let slot = hit.slot as usize;
        let draw = &world.items[slot];
        let point = hit.pos(draw);
        if draw
            .mat
            .finish
            .as_ref()
            .is_none_or(|f| beauty::opacity(f, hit.uv(draw)) > 0.)
        {
            return Some((world.ranges[slot].0 as u32, p.depth(point)));
        }
        let (_, dir) = p.ray(p.pixel(i));
        let g = world.face_normal(slot, hit.face as usize);
        let step = if g.length_squared() > 0. {
            if dir.dot(g) >= 0. { g } else { -g }
        } else {
            dir
        };
        hit = world.cast(point + step * epsilon(point), dir, f32::INFINITY)?;
    }
    None
}

pub(super) fn composite(
    world: &World,
    p: Projection,
    hits: &[Sample],
    s: &Scene,
    time: f32,
    pixels: Vec<u32>,
) -> Vec<u32> {
    p.composite(s, &world.items, time, pixels, |i| {
        effect_depth(world, p, i, hits[i])
    })
}

fn fx_layer(s: &Scene, lock: &Lock, time: f32) -> Res<Vec<u32>> {
    // An identical small film and black opaque layer isolate visible FX
    // changes from variations in lighting and from turntable movement.
    let mut world = World::at(s, lock, time, 0., true)?;
    world.projection = world.projection.proxy(128);
    let (hits, _) = world.primary()?;
    let timed = s.fx_frame(time, lock.clip.as_deref())?;
    Ok(composite(
        &world,
        world.projection,
        &hits,
        &timed,
        time,
        vec![0; hits.len()],
    ))
}

pub(super) fn rgb_delta(a: &[u32], b: &[u32]) -> Value {
    let mut sum = 0u64;
    let mut changed = 0;
    let mut peak = 0;
    for (&x, &y) in a.iter().zip(b) {
        changed += usize::from(x != y);
        let (ax, by) = (crate::media::unpack_rgb(x), crate::media::unpack_rgb(y));
        for k in 0..3 {
            let d = ax[k].abs_diff(by[k]);
            peak = peak.max(d);
            sum += d as u64;
        }
    }
    json!({"changed_pixels":changed,"peak_channel":peak,"mean_abs_rgb":sum as f64/(a.len()*3).max(1) as f64})
}

pub(super) fn timecheck(s: &Scene, lock: &Lock) -> Res<Value> {
    crate::operation::checkpoint()?;
    let start = lock.time;
    let end = lock.instant(lock.frames).0;
    let left = end.next_down();
    let timestamps: Vec<_> = (0..lock.frames).map(|i| lock.instant(i).0).collect();
    let duplicate =
        timestamps.windows(2).any(|t| t[0] >= t[1]) || timestamps[lock.frames - 1] >= end;
    let mut result = json!({
        "lock":lock.name,"clip":lock.clip,"frames":lock.frames,"start":start,
        "end_exclusive":end,"timestamps":timestamps,"duplicate_timestamp":duplicate,
        "shutter":lock.shutter,"temporal":lock.temporal,"first_samples":lock.samples_at(0).iter().map(|t|t.0).collect::<Vec<_>>(),
        "last_samples":lock.samples_at(lock.frames-1).iter().map(|t|t.0).collect::<Vec<_>>(),
    });
    let s = lock.apply(s)?;
    if let Some(clip) = lock.clip.as_deref() {
        let duration = s.rig.duration(clip)?;
        let first = s.pose(clip, start)?;
        let before = displacement(&first, &s.pose(clip, left)?)?;
        let exact = displacement(&first, &s.pose(clip, end)?)?;
        let last = displacement(&first, &s.pose(clip, timestamps[lock.frames - 1])?)?;
        let clip_first = if start == 0. {
            first
        } else {
            clip_endpoint(&s, clip, 0.)?
        };
        let authored = displacement(&clip_first, &clip_endpoint(&s, clip, duration)?)?;
        result["pose"] = json!({
            "looping":s.rig.looping(clip)?,"clip_duration":duration,
            "authored_endpoint_max_m":authored,"authored_closure_within_1mm":authored<=0.001,
            "end_left_max_m":before,"end_exact_max_m":exact,"last_rendered_max_m":last,
            "closure_within_1mm":before<=0.001 && exact<=0.001,
        });
    }
    if !s.effects.items.is_empty() {
        let first = lamps(&s, lock, start)?;
        if !first.is_empty() {
            result["lighting"] = json!({"lights":first.len(),
                "end_left":light_delta(&first,&lamps(&s,lock,left)?),
                "end_exact":light_delta(&first,&lamps(&s,lock,end)?),
                "last_rendered":light_delta(&first,&lamps(&s,lock,timestamps[lock.frames-1])?)});
        }
    }
    if lock.fx && has_overlay(&s) {
        // A timeline query should neither evict a cached full-resolution
        // visibility buffer nor count its own small probes as warm renders.
        let mut proxy = (*s).clone();
        Arc::make_mut(&mut proxy.inspection).cache = Arc::default();
        let start_layer = fx_layer(&proxy, lock, start)?;
        let before = fx_layer(&proxy, lock, left)?;
        let exact = fx_layer(&proxy, lock, end)?;
        let last = fx_layer(&proxy, lock, timestamps[lock.frames - 1])?;
        let left_delta = rgb_delta(&start_layer, &before);
        let end_delta = rgb_delta(&start_layer, &exact);
        let within_one_level = [&left_delta, &end_delta]
            .iter()
            .all(|d| d["peak_channel"].as_u64().is_some_and(|v| v <= 1));
        result["fx"] = json!({
            "proxy_long_side_max":128,"end_left":left_delta,
            "end_exact":end_delta,"exact_repeat":start_layer==exact,
            "closure_within_one_rgb_level":within_one_level,
            "last_rendered":rgb_delta(&start_layer,&last),
            "active_pixels":start_layer.iter().filter(|&&x|x!=0).count(),
        });
    }
    Ok(result)
}

#[cfg(any(feature = "gpu", feature = "reference"))]
impl Scene {
    pub(crate) fn inspection_has_overlay(&self) -> bool {
        has_overlay(self)
    }
    #[cfg(feature = "reference")]
    pub(crate) fn inspection_overlay_enabled(&self, name: &str) -> Res<bool> {
        Ok(lock(self, name)?.fx)
    }

    /// Share the transport's own center-ray guide inside the crop. Outside
    /// its window, only geometry and FX energy are needed for screen filters.
    pub(crate) fn inspection_composite(
        &self,
        items: &[Draw],
        p: Projection,
        time: f32,
        pixels: Vec<u32>,
        depth: impl Fn(usize) -> Option<(u32, f32)>,
    ) -> Res<Vec<u32>> {
        if pixels.len() != p.size.0 * p.size.1 {
            return Err("inspection FX dimensions differ from guide".into());
        }
        if !self.inspection_has_overlay() {
            return Ok(pixels);
        }
        let ranges = self.topology_draw_ranges();
        if ranges.len() != items.len() {
            return Err("inspection FX draw slots changed".into());
        }
        let local =
            |i| depth(i).and_then(|(id, z)| ranges.get(id as usize).map(|r| (r.0 as u32, z)));
        if p.size == p.film {
            return Ok(p.composite(self, items, time, pixels, local));
        }
        let full = p.full(p.film);
        let world = World::build(self, items.to_vec(), full, None, true)?;
        let hits = world.primary()?.0;
        let image = full.composite(self, items, time, p.expand(&pixels), |i| {
            let x = (i % p.film.0).wrapping_sub(p.offset.0);
            let y = (i / p.film.0).wrapping_sub(p.offset.1);
            if x < p.size.0 && y < p.size.1 {
                local(x + y * p.size.0)
            } else {
                effect_depth(&world, full, i, hits[i])
            }
        });
        crate::operation::checkpoint()?;
        Ok(p.window(&image, p.film.0))
    }

    /// The separate reference renderer uses the same shutter instants and
    /// film gate without constructing an inspection BVH of its own.
    #[cfg(feature = "reference")]
    pub(crate) fn inspection_samples(
        &self,
        name: &str,
        frame: usize,
    ) -> Res<Vec<(f32, Projection)>> {
        let setup = lock(self, name)?;
        if frame >= setup.frames {
            return Err("inspection frame outside lock".into());
        }
        Ok(setup
            .samples_at(frame)
            .into_iter()
            .map(|(t, phase)| (t, setup.projection(phase)))
            .collect())
    }
    #[cfg(feature = "reference")]
    pub(crate) fn inspection_reference(
        &self,
        name: &str,
        time: f32,
    ) -> Res<(Scene, Vec<Draw>, f32)> {
        let setup = lock(self, name)?;
        if !(setup.time..setup.instant(setup.frames).0).contains(&time) {
            return Err("reference sample outside inspection timeline".into());
        }
        setup.require_scene_only(
            "reference requires scene lighting, no inspection panels, rotation, cut or isolation",
        )?;
        let prepared = setup.apply(self)?;
        let mut items = posed(&prepared, setup.clip.as_deref(), time)?;
        setup.apply_overrides(&prepared, &mut items);
        let timed = prepared.fx_frame(time, setup.clip.as_deref())?.into_owned();
        Ok((timed, items, setup.look.ev))
    }
}

//! Separate acceleration, visibility and shading caches. A lighting or
//! finish change keeps geometry and visibility but invalidates all radiance.
use super::*;
use crate::rays::{Contact, Tree};
use rayon::prelude::*;
use std::sync::{Mutex, Weak};

pub(super) fn posed(s: &Scene, clip: Option<&str>, t: f32) -> Res<Vec<Draw>> {
    if let Some(c) = clip {
        s.pose(c, t)
    } else {
        Ok(s.items())
    }
}

pub(super) fn vertex(d: &Draw, i: u32) -> Vec3 {
    d.matrix
        .transform_point3(d.mesh.positions[i as usize].into())
}

pub(super) fn epsilon(p: Vec3) -> f32 {
    (p.abs().max_element() * 8. * f32::EPSILON).max(1e-7)
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Sample {
    pub slot: u32,
    pub face: u32,
    pub b: f32,
    pub c: f32,
    pub distance: f32,
}
impl Sample {
    pub const MISS: Self = Self {
        slot: u32::MAX,
        face: 0,
        b: 0.,
        c: 0.,
        distance: f32::INFINITY,
    };
    pub fn present(self) -> bool {
        self.slot != u32::MAX
    }
    pub fn pos(self, d: &Draw) -> Vec3 {
        let [a, b, c] = d.tri_world(self.face as usize);
        a + (b - a) * self.b + (c - a) * self.c
    }
    pub fn uv(self, d: &Draw) -> Vec2 {
        let [a, b, c] = d.tri_uvs(self.face as usize);
        a + (b - a) * self.b + (c - a) * self.c
    }
}
impl From<Contact> for Sample {
    fn from(c: Contact) -> Self {
        Self {
            slot: c.object as u32,
            face: c.face as u32,
            b: c.weights.y,
            c: c.weights.z,
            distance: c.distance,
        }
    }
}

struct Identity {
    mesh: Weak<Mesh>,
    matrix: Mat4,
    slot: usize,
}
struct Static {
    tree: Arc<Tree>,
    objects: Vec<Identity>,
}
impl Static {
    fn matches(&self, slots: &[usize], draws: &[Draw]) -> bool {
        self.objects.len() == slots.len()
            && self.objects.iter().zip(slots).all(|(k, &i)| {
                k.slot == i
                    && k.matrix == draws[i].matrix
                    && k.mesh.ptr_eq(&Arc::downgrade(&draws[i].mesh))
            })
    }
}
struct Primary {
    tree: Weak<Tree>,
    projection: Projection,
    cut: Option<Cut>,
    hits: Arc<Vec<Sample>>,
}

// A weak handle pins the allocation identity without owning image bytes.
// Arc::make_mut also detaches a weak handle, so an in-place image edit
// cannot accidentally validate an earlier render.
struct Paint {
    base: [u32; 3],
    rough: u32,
    metal: u32,
    maps: [Option<Weak<Texture>>; 4],
    fixed: bool,
    finish: Option<Weak<crate::Finish>>,
    scattering: [u32; 5],
}
impl Paint {
    fn new(m: &Material) -> Self {
        Self {
            base: m.color.map(f32::to_bits),
            rough: m.roughness.to_bits(),
            metal: m.metallic.to_bits(),
            maps: m.channels().map(|t| t.map(Arc::downgrade)),
            fixed: m.maps.fixed_uv,
            finish: m.finish.as_ref().map(Arc::downgrade),
            scattering: m.subsurface.key(),
        }
    }
    fn matches(&self, m: &Material) -> bool {
        fn same<T>(before: &Option<Weak<T>>, now: Option<&Arc<T>>) -> bool {
            match (before, now) {
                (None, None) => true,
                (Some(old), Some(new)) => std::ptr::eq(old.as_ptr(), Arc::as_ptr(new)),
                _ => false,
            }
        }
        self.base == m.color.map(f32::to_bits)
            && self.rough == m.roughness.to_bits()
            && self.metal == m.metallic.to_bits()
            && self.fixed == m.maps.fixed_uv
            && self.scattering == m.subsurface.key()
            && same(&self.finish, m.finish.as_ref())
            && self.maps.iter().zip(m.channels()).all(|(a, b)| same(a, b))
    }
}
struct Shaded {
    tree: Weak<Tree>,
    projection: Projection,
    film: (usize, usize),
    cut: Option<Cut>,
    look: Look,
    lights: Value,
    seed: u32,
    samples: usize,
    paints: Vec<Paint>,
    pixels: Arc<Vec<Vec3>>,
}
#[derive(Default)]
struct Entries {
    geometry: Option<Static>,
    primary: Option<Primary>,
    colors: [Option<Shaded>; 2],
}
#[derive(Default)]
pub(super) struct Cache(Mutex<Entries>);
impl std::fmt::Debug for Cache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("inspection cache")
    }
}

struct Layer {
    tree: Arc<Tree>,
    draws: Vec<Draw>,
    slots: Vec<usize>,
}

impl Layer {
    fn cast(&self, o: Vec3, d: Vec3, limit: f32) -> Option<Sample> {
        let mut hit = self.tree.cast(&self.draws, o, d, limit)?;
        hit.object = self.slots[hit.object];
        Some(hit.into())
    }
}
pub(super) struct World {
    pub items: Vec<Draw>,
    pub projection: Projection,
    pub names: Vec<String>,
    /// Source object, first source triangle and vertex offset for each
    /// display draw. Topology material runs share their source identity.
    pub ranges: Vec<(usize, usize, usize)>,
    pub active: Vec<bool>,
    pub reused_tree: bool,
    pub dynamic_tris: usize,
    pub static_tris: usize,
    normal_mats: Vec<Mat3>,
    det_signs: Vec<f32>,
    fixed: Option<Layer>,
    moving: Option<Layer>,
    cut: Option<Cut>,
    cache: Option<Arc<Cache>>,
}

impl World {
    pub fn at(s: &Scene, lock: &Lock, time: f32, phase: f32, cached: bool) -> Res<Self> {
        let mut items = posed(s, lock.clip.as_deref(), time)?;
        lock.apply_overrides(s, &mut items);
        Self::build(s, items, lock.projection(phase), Some(lock), cached)
    }
    pub fn build(
        s: &Scene,
        items: Vec<Draw>,
        projection: Projection,
        lock: Option<&Lock>,
        cached: bool,
    ) -> Res<Self> {
        let ranges = s.topology_draw_ranges();
        if items.len() != ranges.len() {
            return Err("inspection requires matching draw slots".into());
        }
        let sources = s.objects.keys().collect::<Vec<_>>();
        let names = ranges
            .iter()
            .map(|&(i, _, _)| sources[i].clone())
            .collect::<Vec<_>>();
        let isolate = lock.and_then(|l| l.isolate.as_ref());
        let active = names
            .iter()
            .zip(&items)
            .map(|(name, d)| {
                !d.mesh.indices.is_empty() && isolate.is_none_or(|sel| effects::selected(name, sel))
            })
            .collect::<Vec<_>>();
        if isolate.is_some() && !active.iter().any(|&v| v) {
            return Err("no remaining objects in isolated selection".into());
        }
        let mut fixed = Vec::new();
        let mut moving = Vec::new();
        let (mut static_tris, mut dynamic_tris) = (0, 0);
        for (i, (key, d)) in names.iter().zip(&items).enumerate() {
            if !active[i] || d.mesh.indices.is_empty() {
                continue;
            }
            if !d.matrix.is_finite()
                || !d.matrix.determinant().is_finite()
                || d.matrix.determinant() == 0.
            {
                return Err(format!("invalid transform on {key}"));
            }
            if lock.is_none_or(|l| l.clip.is_some()) && s.rig.is_bound(key) {
                moving.push(i);
                dynamic_tris += d.mesh.indices.len() / 3;
            } else {
                fixed.push(i);
                static_tris += d.mesh.indices.len() / 3;
            }
        }
        if static_tris + dynamic_tris > MAX_TRIS {
            return Err("inspection exceeds triangle limit".into());
        }
        let cache = cached.then(|| s.inspection.cache.clone());
        let mut reused_tree = false;
        let mut layer = |slots: Vec<usize>, can_reuse: bool| -> Res<Option<Layer>> {
            if slots.is_empty() {
                return Ok(None);
            }
            let draws = slots.iter().map(|&i| items[i].clone()).collect::<Vec<_>>();
            let cache = cache.as_ref().filter(|_| can_reuse);
            let previous = cache.and_then(|c| {
                let guard = c.0.lock().unwrap_or_else(|e| e.into_inner());
                guard
                    .geometry
                    .as_ref()
                    .filter(|k| k.matches(&slots, &items))
                    .map(|k| k.tree.clone())
            });
            let tree = if let Some(tree) = previous {
                reused_tree = true;
                tree
            } else {
                crate::operation::checkpoint()?;
                let tree = Arc::new(Tree::new(&draws)?);
                crate::operation::checkpoint()?;
                if let Some(c) = cache {
                    let objects = slots
                        .iter()
                        .map(|&slot| Identity {
                            mesh: Arc::downgrade(&items[slot].mesh),
                            matrix: items[slot].matrix,
                            slot,
                        })
                        .collect();
                    let mut guard = c.0.lock().unwrap_or_else(|e| e.into_inner());
                    guard.geometry = Some(Static {
                        tree: tree.clone(),
                        objects,
                    });
                    guard.primary = None;
                    guard.colors = [None, None];
                }
                tree
            };
            Ok(Some(Layer { tree, draws, slots }))
        };
        let fixed = layer(fixed, true)?;
        let moving = layer(moving, false)?;
        let normal_mats = items.iter().map(Draw::normal_matrix).collect();
        let det_signs = items
            .iter()
            .map(|d| d.matrix.determinant().signum())
            .collect();
        Ok(Self {
            items,
            names,
            ranges,
            projection,
            normal_mats,
            det_signs,
            fixed,
            moving,
            static_tris,
            dynamic_tris,
            active,
            cut: lock.and_then(|l| l.cut),
            cache,
            reused_tree,
        })
    }

    pub fn normal(&self, hit: Sample) -> Vec3 {
        let slot = hit.slot as usize;
        let d = &self.items[slot];
        let [a, b, c] = d.mesh.indices.as_chunks::<3>().0[hit.face as usize]
            .map(|i| Vec3::from(d.mesh.normals[i as usize]));
        let smooth = a + (b - a) * hit.b + (c - a) * hit.c;
        (self.normal_mats[slot] * smooth).normalize_or(Vec3::Z)
    }

    pub fn face_normal(&self, slot: usize, face: usize) -> Vec3 {
        self.items[slot].face_normal(face) * self.det_signs[slot]
    }

    /// Static opaque shading can be reused under a moving sprite, beam or
    /// panel. Any mesh, transform, material, source light, film or cut change
    /// invalidates *all* radiance, including indirect off-camera reflections.
    pub fn colors(
        &self,
        s: &Scene,
        lock: &Lock,
        hits: &[Sample],
        trace: bool,
    ) -> Res<(Arc<Vec<Vec3>>, bool)> {
        let cache = self
            .cache
            .as_ref()
            .filter(|_| self.moving.is_none() && hits.len() <= 2 * 1024 * 1024);
        let Some((cache, layer)) = cache.zip(self.fixed.as_ref()) else {
            return Ok((Arc::new(beauty::shade(s, lock, self, hits, trace)?), false));
        };
        let lights = light_values(&s.fx_lights());
        let tree = Arc::downgrade(&layer.tree);
        let slot = usize::from(trace);
        {
            let guard = cache.0.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(old) = &guard.colors[slot]
                && old.tree.ptr_eq(&tree)
                && old.projection == self.projection
                && old.cut == self.cut
                && old.film == lock.film
                && old.look == lock.look
                && old.lights == lights
                && old.seed == lock.seed
                && old.samples == lock.samples
                && old.paints.len() == layer.draws.len()
                && old
                    .paints
                    .iter()
                    .zip(&layer.draws)
                    .all(|(k, d)| k.matches(&d.mat))
            {
                return Ok((old.pixels.clone(), true));
            }
        }
        let pixels = Arc::new(beauty::shade(s, lock, self, hits, trace)?);
        let entry = Shaded {
            tree,
            projection: self.projection,
            film: lock.film,
            cut: self.cut,
            look: lock.look.clone(),
            lights,
            seed: lock.seed,
            samples: lock.samples,
            paints: layer.draws.iter().map(|d| Paint::new(&d.mat)).collect(),
            pixels: pixels.clone(),
        };
        let mut guard = cache.0.lock().unwrap_or_else(|e| e.into_inner());
        guard.colors[slot] = Some(entry);
        Ok((pixels, false))
    }

    /// Intersect a ray interval with the kept half-space. This clips rays,
    /// including shadow and reflection rays, without rewriting triangle IDs.
    pub fn keeps(&self, point: Vec3) -> bool {
        self.cut
            .is_none_or(|c| (point[c.axis] - c.plane) * c.sign >= 0.)
    }
    fn interval(&self, o: Vec3, d: Vec3, mut end: f32) -> Option<(f32, f32)> {
        let mut start = 0.;
        if let Some(c) = self.cut {
            let dist = (o[c.axis] - c.plane) * c.sign;
            let slope = d[c.axis] * c.sign;
            if slope.abs() <= 1e-12 {
                if dist < 0. {
                    return None;
                }
            } else if slope > 0. {
                start = (-dist / slope).max(0.);
            } else {
                end = end.min(-dist / slope);
            }
        }
        (start < end && start.is_finite()).then_some((start, end))
    }

    fn trace(&self, o: Vec3, d: Vec3, limit: f32, fixed: bool, moving: bool) -> Option<Sample> {
        let (start, end) = self.interval(o, d, limit)?;
        let a = o + d * start;
        let mut hit = if fixed {
            self.fixed.as_ref().and_then(|f| f.cast(a, d, end - start))
        } else {
            None
        };
        if moving
            && let Some(m) = &self.moving
            && let Some(dynamic) = m.cast(a, d, hit.map_or(end - start, |x| x.distance))
        {
            hit = Some(dynamic);
        }
        if let Some(ref mut h) = hit {
            h.distance += start;
        }
        hit
    }
    pub fn cast(&self, o: Vec3, d: Vec3, limit: f32) -> Option<Sample> {
        self.trace(o, d, limit, true, true)
    }

    pub fn layers(&self, pixel: Vec2, max: usize, mut emit: impl FnMut(Sample)) {
        let (o, d) = self.projection.ray(pixel);
        let mut origin = o;
        let mut last = None;
        let mut emitted = 0;
        for _ in 0..max.saturating_mul(2) {
            if emitted >= max {
                break;
            }
            let Some(mut hit) = self.cast(origin, d, f32::INFINITY) else {
                break;
            };
            let p = origin + d * hit.distance;
            hit.distance = (p - o).dot(d).max(0.);
            let eps = epsilon(p).max(hit.distance * 4. * f32::EPSILON);
            if last == Some((hit.slot, hit.face)) {
                origin = p + d * (eps * 8.);
                continue;
            }
            last = Some((hit.slot, hit.face));
            emit(hit);
            emitted += 1;
            let g = self.face_normal(hit.slot as usize, hit.face as usize);
            let step = if g.length_squared() > 0. {
                if d.dot(g) >= 0. { g } else { -g }
            } else {
                d
            };
            origin = p + step * eps;
        }
    }
    pub fn pick(&self, pixel: Vec2, depth: usize) -> Option<Sample> {
        let mut sample = None;
        let mut n = 0;
        self.layers(pixel, depth + 1, |hit| {
            if n == depth {
                sample = Some(hit);
            }
            n += 1;
        });
        sample
    }

    /// Compare the complete static geometry identity, film and cut before
    /// reusing any sample. A moving mesh is intersected at every pixel and
    /// depth-tested against this immutable layer, even if it moved offscreen.
    pub fn primary(&self) -> Res<(Arc<Vec<Sample>>, bool)> {
        self.primary_in(self.projection)
    }
    pub fn primary_in(&self, p: Projection) -> Res<(Arc<Vec<Sample>>, bool)> {
        let stop = crate::operation::token();
        stop.check()?;
        let n = p.size.0 * p.size.1;
        let cache = self.cache.as_ref().filter(|_| n <= 2 * 1024 * 1024);
        let fixed_key = self.fixed.as_ref().map(|f| Arc::downgrade(&f.tree));
        let saved = cache.and_then(|c| {
            let guard = c.0.lock().unwrap_or_else(|e| e.into_inner());
            guard
                .primary
                .as_ref()
                .filter(|b| {
                    b.projection == p
                        && b.cut == self.cut
                        && fixed_key.as_ref().is_some_and(|tree| b.tree.ptr_eq(tree))
                })
                .map(|b| b.hits.clone())
        });
        let reused = saved.is_some();
        let fixed = if let Some(saved) = saved {
            Some(saved)
        } else if let Some(key) = fixed_key {
            let mut hits = vec![Sample::MISS; n];
            hits.par_chunks_mut(256)
                .enumerate()
                .try_for_each(|(chunk, row)| -> Res<()> {
                    stop.check()?;
                    for (j, hit) in row.iter_mut().enumerate() {
                        let (o, d) = p.ray(p.pixel(chunk * 256 + j));
                        *hit = self
                            .trace(o, d, f32::INFINITY, true, false)
                            .unwrap_or(Sample::MISS);
                    }
                    Ok(())
                })?;
            stop.check()?;
            let hits = Arc::new(hits);
            if let Some(c) = cache {
                let mut guard = c.0.lock().unwrap_or_else(|e| e.into_inner());
                guard.primary = Some(Primary {
                    tree: key,
                    projection: p,
                    cut: self.cut,
                    hits: hits.clone(),
                });
            }
            Some(hits)
        } else {
            None
        };
        if self.moving.is_none() {
            return Ok((
                fixed.unwrap_or_else(|| Arc::new(vec![Sample::MISS; n])),
                reused,
            ));
        }
        let mut hits = vec![Sample::MISS; n];
        hits.par_chunks_mut(256)
            .enumerate()
            .try_for_each(|(chunk, row)| -> Res<()> {
                stop.check()?;
                for (j, hit) in row.iter_mut().enumerate() {
                    let i = chunk * 256 + j;
                    let base = fixed.as_ref().map_or(Sample::MISS, |hits| hits[i]);
                    let (o, d) = p.ray(p.pixel(i));
                    *hit = self.trace(o, d, base.distance, false, true).unwrap_or(base);
                }
                Ok(())
            })?;
        Ok((Arc::new(hits), reused))
    }
}

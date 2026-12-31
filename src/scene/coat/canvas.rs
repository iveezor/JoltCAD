//! Every texel of a model with its place on the surface, so detail and color
//! can be worked out in meters and never show a UV seam.
use super::*;
use crate::{Finish, SurfaceMaps, atlas, rays::Tree, view};

#[derive(Clone)]
pub(in crate::scene) struct Spot {
    pub px: u32,
    pub item: u16,
    pub face: u32,
    /// World place, smooth normal and the normal with its relief.
    pub p: Vec3,
    pub n: Vec3,
    pub bump: Vec3,
    /// Linear light.
    pub color: Vec3,
    pub glow: Vec3,
    pub rough: f32,
    pub metal: f32,
}
pub(in crate::scene) struct Canvas {
    pub size: u32,
    pub items: Vec<(String, Draw)>,
    /// Parts after this many share the picture and stay as they are.
    active: usize,
    still: Vec<Spot>,
    /// Linked copies follow the look of their source.
    copies: Vec<(String, u16)>,
    /// The parts got new UVs.
    fresh: bool,
    pub spots: Vec<Spot>,
    /// Meters covered by one texel.
    pub texel: f32,
    strength: f32,
    finish: Option<Arc<Finish>>,
    around: Arc<Around>,
}

/// What a page belongs to: everything the command is about, and the scene
/// that shades it.
#[derive(Default)]
pub(in crate::scene) struct Around {
    whole: Option<(Vec3, Vec3)>,
    selected: Vec<Draw>,
    scene: Vec<Draw>,
    tree: std::sync::OnceLock<Tree>,
}
impl Around {
    fn new(s: &Scene, all: &[(String, Draw)]) -> Self {
        let selected: Vec<Draw> = all.iter().map(|a| a.1.clone()).collect();
        let scene = (s.objects.keys())
            .filter_map(|id| Some(s.get(id).ok()?.draw(s)))
            .filter(|d| !glass(d))
            .collect();
        Self {
            whole: reach(&selected),
            selected,
            scene,
            tree: std::sync::OnceLock::new(),
        }
    }
    /// All solid parts of the scene with their search tree.
    pub fn scene(&self) -> Res<(&[Draw], &Tree)> {
        if self.tree.get().is_none() {
            let _ = self.tree.set(Tree::swift(&self.scene)?);
        }
        Ok((&self.scene, self.tree.get().unwrap()))
    }
}
fn glass(d: &Draw) -> bool {
    (d.mat.finish.as_ref()).is_some_and(|f| f.transparent() || f.holed())
}
fn reach(all: &[Draw]) -> Option<(Vec3, Vec3)> {
    (all.iter().filter_map(Draw::world_bounds)).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
}
fn surface(d: &Draw) -> f32 {
    (0..d.mesh.indices.len() / 3)
        .map(|i| d.tri_world(i))
        .map(|[a, b, c]| (b - a).cross(c - a).length() * 0.5)
        .sum()
}
/// Whether every triangle has a place of its own on the picture.
fn clean(list: &[(String, Draw)], size: u32) -> bool {
    let mut free = vec![0; (size * size) as usize];
    atlas::preflight(list, size.min(1024), 1).is_ok()
        && atlas::raster(list, None, size, &mut free, |_, _, _, _, _| {}).is_ok()
}
/// Pixels per meter that still look sharp in a close-up. Large scenes get as
/// many as the memory for pictures allows, and never fewer than a view of the
/// whole needs.
fn sharp(s: &Scene) -> f32 {
    let mut area = 0.;
    let mut all: Vec<Draw> = vec![];
    for id in s.objects.keys() {
        if let Ok(o) = s.get(id) {
            let d = o.draw(s);
            if !s.linked.contains_key(id) {
                area += surface(&d);
            }
            all.push(d);
        }
    }
    let (lo, hi) = reach(&all).unwrap_or_default();
    let whole = 1300. / (hi - lo).max_element().max(1e-6);
    let room = 0.55 * crate::resources::texture_limit() as f32 / BYTES as f32;
    (room * FILL / area.max(1e-12))
        .sqrt()
        .clamp(whole, 1.5 * whole)
}
/// Charts fill about this share of a picture.
const FILL: f32 = 0.62;
/// Bytes a pixel takes with all four maps.
const BYTES: usize = 8;

/// What `store` did with one page.
pub(in crate::scene) struct Told {
    parts: usize,
    size: u32,
    dense: f32,
    maps: Vec<&'static str>,
    more: String,
}
impl std::fmt::Display for Told {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&sum_up(std::slice::from_ref(self)))
    }
}
/// One line about all pages of a command.
fn sum_up(all: &[Told]) -> String {
    let parts: usize = all.iter().map(|t| t.parts).sum();
    let mut sizes: Vec<u32> = all.iter().map(|t| t.size).collect();
    sizes.sort_unstable_by(|a, b| b.cmp(a));
    let (lo, hi) =
        (all.iter().map(|t| t.dense)).fold((f32::MAX, 0f32), |a, d| (a.0.min(d), a.1.max(d)));
    let mut maps: Vec<&str> = vec![];
    for m in all.iter().flat_map(|t| &t.maps) {
        if !maps.contains(m) {
            maps.push(m);
        }
    }
    let more: String = all.iter().map(|t| t.more.as_str()).collect();
    let on = match sizes[..] {
        [n] => format!("one {n} picture, {lo:.0}"),
        _ => {
            let mut list = vec![];
            for n in [4096, 2048, 1024, 512, 256, 128, 64] {
                let k = sizes.iter().filter(|s| **s == n).count();
                if k > 0 {
                    list.push(format!("{k}x{n}"));
                }
            }
            format!(
                "{} pictures ({}), {lo:.0}..{hi:.0}",
                sizes.len(),
                list.join(" ")
            )
        }
    };
    format!(
        "{parts} parts on {on} pixels per meter, {}{more}",
        maps.join(" ")
    )
}

/// Parts by name.
type Parts = Vec<(String, Draw)>;

/// Run a change over a selection of any size. Parts that share a picture keep
/// it with its sharpness. The rest get as many new pictures as they need to
/// look sharp, so one command can finish a whole model.
pub(super) fn book(
    s: &mut Scene,
    selector: &str,
    res: Option<usize>,
    mut page: impl FnMut(&mut Scene, Canvas) -> Res<Option<Told>>,
) -> Res<String> {
    let mut all = Canvas::solid(s, selector)?;
    // A full budget would leave these parts a picture of no use.
    let need = |all: &[(String, Draw)]| {
        let bare = (all.iter()).filter(|(id, _)| !s.linked.contains_key(id));
        let area: f32 = bare.map(|(_, d)| surface(d)).sum();
        let least = res.map_or(256, |n| n.min(2048));
        ((area * sharp(s).powi(2) / FILL) as usize)
            .clamp(least * least, 3 << 22)
            .saturating_mul(BYTES)
    };
    let need = need(&all).saturating_sub(Canvas::freed(s, &all));
    if s.texture_room() < need {
        s.make_room(need);
        all = Canvas::solid(s, selector)?;
    }
    let around = Arc::new(Around::new(s, &all));
    // Linked copies follow their source.
    let of = |id: &str| match s.linked.get(id) {
        Some(source) if all.iter().any(|a| a.0 == *source) => Some(source.clone()),
        _ => None,
    };
    let mut pages: Vec<(Option<Arc<Texture>>, Parts)> = vec![];
    let mut plain = vec![];
    for (id, d) in all.iter().filter(|(id, _)| of(id).is_none()) {
        let own = (d.mat.texture.as_ref()).filter(|_| s.atlas_mats.contains(&s.objects[id].mat));
        match own {
            None => plain.push((id.clone(), d.clone())),
            Some(t) => {
                let at = (pages.iter()).position(|p| Arc::ptr_eq(p.0.as_ref().unwrap(), t));
                let at = at.unwrap_or_else(|| {
                    pages.push((Some(t.clone()), vec![]));
                    pages.len() - 1
                });
                pages[at].1.push((id.clone(), d.clone()));
            }
        }
    }
    // A pattern that repeats has no room for wear in one place.
    let mut keep = vec![];
    for (t, list) in pages {
        let t = t.unwrap();
        if t.width == t.height && clean(&list, t.width.min(1024)) {
            keep.push((list, t.width));
        } else {
            plain.extend(list);
        }
    }
    plain.sort_by(|a, b| a.0.cmp(&b.0));
    let pages = keep;
    let alone = pages.len() + usize::from(!plain.is_empty()) == 1;
    let dense = sharp(s);
    let mut jobs: Vec<(Parts, Option<u32>)> = (pages.into_iter())
        .map(|(list, own)| {
            let most = res.map_or(2048, |n| n as u32);
            let area: f32 = list.iter().map(|(_, d)| surface(d)).sum();
            let side = Canvas::side(area * dense * dense / FILL).min(most).max(own);
            (
                list,
                if alone {
                    res.map(|n| n as u32)
                } else {
                    Some(side)
                },
            )
        })
        .collect();
    if !plain.is_empty() {
        let sizes: Vec<f32> = plain.iter().map(|(_, d)| surface(d)).collect();
        let total: f32 = sizes.iter().sum();
        let need = total * dense * dense / FILL;
        let side = res.map_or_else(|| Canvas::side(need), |n| (n as u32).next_power_of_two());
        let room = crate::resources::texture_limit().saturating_sub(s.texture_bytes());
        let fits = (room * 7 / 10) / (BYTES * (side as usize).pow(2));
        // A small size is asked for to save room.
        let most = if side < 1024 { 1 } else { 6 };
        let count = ((need / (side as f32).powi(2) - 0.25).ceil() as usize)
            .clamp(1, most)
            .min(fits.max(1))
            .min(plain.len());
        // Neighbors by name stay together.
        let (mut list, mut run) = (vec![], 0.);
        let mut made = 0;
        for (part, size) in plain.into_iter().zip(sizes) {
            let full = total * (made + 1) as f32 / count as f32;
            if !list.is_empty() && made + 1 < count && run + 0.5 * size > full {
                jobs.push((std::mem::take(&mut list), Some(side)));
                made += 1;
            }
            run += size;
            list.push(part);
        }
        jobs.push((list, Some(side)));
    }
    let copies: Vec<(String, String)> = (all.iter())
        .filter_map(|(id, _)| Some((id.clone(), of(id)?)))
        .collect();
    let mut told = vec![];
    for (mut list, size) in jobs {
        for (id, source) in &copies {
            if list.iter().any(|p| p.0 == *source) {
                list.push((id.clone(), s.get(id)?.draw(s)));
            }
        }
        let mut canvas = Canvas::lay(s, list, size, false)?;
        canvas.around = around.clone();
        told.extend(page(s, canvas)?);
    }
    if told.is_empty() {
        return Ok(String::new());
    }
    Ok(sum_up(&told))
}

impl Canvas {
    /// Without a size, 1024 or the larger one the parts already have.
    pub fn open(s: &Scene, selector: &str, size: Option<usize>) -> Res<Self> {
        let all = Self::solid(s, selector)?;
        let around = Arc::new(Around::new(s, &all));
        let mut canvas = Self::lay(s, all, size.map(|n| n as u32), false)?;
        canvas.around = around;
        Ok(canvas)
    }
    /// Paint would close a window. Glass stays unless it is all there is.
    pub fn solid(s: &Scene, selector: &str) -> Res<Vec<(String, Draw)>> {
        let mut all = s.selected(selector)?;
        if all.iter().any(|(_, d)| !glass(d)) {
            all.retain(|(_, d)| !glass(d));
        } else if let Some((id, _)) = all.iter().find(|(_, d)| {
            let f = d.mat.finish.as_ref();
            f.is_some_and(|f| f.cutout.is_some())
        }) {
            return Err(format!(
                "{id} is cut out of see-through cards, paint would fill the gaps. Color fur, hair and leaves where they are made: tint=RRGGBB tip=RRGGBB"
            ));
        }
        // A copy wears what its source wears, so the source comes along.
        let mut more: Vec<&String> = (all.iter())
            .filter_map(|(id, _)| s.linked.get(id))
            .filter(|source| !all.iter().any(|a| a.0 == **source))
            .collect();
        more.sort();
        more.dedup();
        for source in more {
            all.push((source.clone(), s.get(source)?.draw(s)));
        }
        Ok(all)
    }
    /// The side of a picture with room for this many pixels.
    fn side(need: f32) -> u32 {
        ((0.72 * need.sqrt()) as u32)
            .clamp(256, 2048)
            .next_power_of_two()
    }
    /// A picture of its own that shows `long` meters with many pixels.
    pub fn apart_for(s: &Scene, ids: &str, long: f32) -> Res<Self> {
        let all = Self::solid(s, ids)?;
        let total: f32 = all.iter().map(|(_, d)| surface(d)).sum();
        let dense = (900. / long.max(1e-9)).min(6. * sharp(s));
        let side = Self::side(total * dense * dense / FILL);
        let around = Arc::new(Around::new(s, &all));
        let mut canvas = Self::lay(s, all, Some(side), true)?;
        canvas.around = around;
        Ok(canvas)
    }
    /// Bytes of the old surfaces of these parts, if nothing else wears them.
    fn freed(s: &Scene, all: &[(String, Draw)]) -> usize {
        let mine: std::collections::HashSet<_> = all.iter().map(|(id, _)| id.as_str()).collect();
        let kept: std::collections::HashSet<_> = (s.objects.iter())
            .filter(|(id, _)| !mine.contains(id.as_str()))
            .map(|(_, o)| o.mat.as_str())
            .collect();
        let bytes = |m: &Material| m.textures().map(|t| t.rgb.len()).sum::<usize>();
        let worn: std::collections::HashSet<_> = (all.iter())
            .filter_map(|(id, _)| s.objects.get(id))
            .map(|o| o.mat.as_str())
            .filter(|m| !kept.contains(m))
            .collect();
        (worn.iter())
            .filter_map(|m| s.materials.get(*m))
            .map(bytes)
            .sum()
    }
    /// The largest picture up to `size` that still fits the texture budget,
    /// counting what the old surfaces free.
    fn fitting(s: &Scene, all: &[(String, Draw)], size: u32) -> u32 {
        let room = crate::resources::texture_limit()
            .saturating_sub(s.texture_bytes().saturating_sub(Self::freed(s, all)));
        let mut size = size;
        while size > 128 && BYTES * (size as usize).pow(2) > room {
            size /= 2;
        }
        size
    }
    pub fn of(s: &Scene, all: Vec<(String, Draw)>, size: Option<u32>) -> Res<Self> {
        Self::lay(s, all, size, false)
    }
    fn lay(s: &Scene, all: Vec<(String, Draw)>, size: Option<u32>, apart: bool) -> Res<Self> {
        let page = |d: &Draw| d.mat.texture.as_ref().map_or(0, |t| t.width.max(t.height));
        let has = all.iter().map(|(_, d)| page(d)).max().unwrap_or(0);
        let wish = size.unwrap_or_else(|| {
            let own = all.iter().filter(|(id, _)| !s.linked.contains_key(id));
            let total: f32 = own.map(|(_, d)| surface(d)).sum();
            let side = has.max(Self::side(total * sharp(s).powi(2) / FILL));
            side.min(4096).next_power_of_two()
        });
        let size = Self::fitting(s, &all, wish);
        let mut old: Vec<(String, Draw)> = vec![];
        let mut copies = vec![];
        for (id, d) in &all {
            match s.linked.get(id) {
                Some(source) if all.iter().any(|a| a.0 == *source) => {
                    copies.push((id.clone(), source.clone()));
                }
                _ => {
                    s.independent(id)?;
                    old.push((id.clone(), d.clone()));
                }
            }
        }
        if old.is_empty() || old.len() > 4096 {
            return Err("paint 1..4096 parts at once".into());
        }
        let mut copies: Vec<(String, u16)> = copies
            .into_iter()
            .map(|(id, source)| {
                let at = old.iter().position(|o| o.0 == source).unwrap();
                (id, at as u16)
            })
            .collect();
        // Parts that already share a clean atlas keep it.
        let page = old[0].1.mat.texture.clone();
        let same = |d: &Draw| {
            let both = d.mat.texture.as_ref().zip(page.as_ref());
            both.is_some_and(|(a, b)| Arc::ptr_eq(a, b))
        };
        let laid = !apart
            && page.as_ref().is_some_and(|p| p.width == p.height)
            && old.iter().all(|(_, d)| same(d))
            && clean(&old, size);
        // Others on the same picture come along unchanged, so the model keeps
        // one picture and one material.
        let active = old.len();
        let mut size = size;
        if laid {
            let mats: std::collections::HashSet<_> = all
                .iter()
                .map(|(id, _)| s.objects[id].mat.clone())
                .collect();
            let mine: std::collections::HashSet<_> = all.iter().map(|a| a.0.as_str()).collect();
            let wear = |id: &str| {
                !mine.contains(id) && s.objects.get(id).is_some_and(|o| mats.contains(&o.mat))
            };
            let mut others = old.clone();
            for id in s.objects.keys().filter(|id| wear(id)) {
                if !s.linked.contains_key(id) {
                    others.push((id.clone(), s.get(id)?.draw(s)));
                }
            }
            let whole = size.max(page.as_ref().unwrap().width);
            if others.len() > active && others.len() <= 4096 && clean(&others, whole) {
                size = whole;
                old = others;
                for (id, source) in s.linked.iter().filter(|(id, _)| wear(id)) {
                    if let Some(at) = old.iter().position(|o| o.0 == *source) {
                        copies.push((id.clone(), at as u16));
                    }
                }
            }
        }
        let items = if laid {
            old.clone()
        } else {
            // Many small parts may need more room than was asked for.
            let mut meshes = atlas::unwrap(&old, size, 4);
            while size < 2048 && meshes.as_ref().is_err_and(|e| e.contains("do not fit")) {
                size *= 2;
                meshes = atlas::unwrap(&old, size, 4);
            }
            let meshes = meshes?;
            old.iter()
                .zip(meshes)
                .map(|((id, d), m)| {
                    let mesh = Arc::new(crate::optimize::spread_slivers(&m).unwrap_or(m));
                    (id.clone(), Draw { mesh, ..d.clone() })
                })
                .collect()
        };
        let strength = old
            .iter()
            .filter_map(|(_, d)| d.mat.finish.as_ref())
            .map(|f| f.strength)
            .fold(0f32, f32::max);
        let finish = old[0].1.mat.finish.clone().filter(|f| {
            let same = |d: &Draw| d.mat.finish.as_ref().is_some_and(|g| Arc::ptr_eq(f, g));
            old.iter().all(|(_, d)| same(d))
        });
        let turns: Vec<(Mat3, Mat3)> = items
            .iter()
            .map(|(_, d)| (d.normal_matrix(), Mat3::from_mat4(d.matrix)))
            .collect();
        let mut spots: Vec<Spot> = Vec::with_capacity((size * size) as usize * 3 / 4);
        let mut mask = vec![0u8; (size * size) as usize];
        atlas::parallel_raster(
            &items,
            size,
            &mut mask,
            128,
            65536,
            2048,
            u64::MAX,
            |k, f, w, _| {
                let (now, was) = (&items[k].1, &old[k].1);
                let ids = now.mesh.indices.as_chunks::<3>().0[f].map(|i| i as usize);
                let mix =
                    |v: &[[f32; 3]]| -> Vec3 { (0..3).map(|c| Vec3::from(v[ids[c]]) * w[c]).sum() };
                let p = now.matrix.transform_point3(mix(&now.mesh.positions));
                let n = (turns[k].0 * mix(&now.mesh.normals)).normalize_or(Vec3::Z);
                let uv = was.tri_uvs(f);
                let uv = uv[0] * w.x + uv[1] * w.y + uv[2] * w.z;
                let data = |t: &Option<Arc<Texture>>, k: f32| {
                    t.as_ref().map_or(k, |t| view::sample_map(t, uv, false).x)
                };
                let bump = was.mat.maps.normal.as_ref().map_or(n, |t| {
                    let v = view::sample_map(t, uv, false) * 2. - 1.;
                    let frame = view::tangent_frame(&was.mesh, f, n, turns[k].1);
                    (frame * v).normalize_or(n)
                });
                let glow = was.mat.finish.as_ref().map_or(Vec3::ZERO, |f| {
                    let c = f
                        .emitter
                        .as_ref()
                        .map_or(Vec3::ONE, |t| view::texture(t, uv));
                    Vec3::from(f.emission) * c * (f.strength / strength.max(1e-9))
                });
                Some(Spot {
                    px: 0,
                    item: k as u16,
                    face: f as u32,
                    p,
                    n,
                    bump,
                    color: atlas::albedo(was, f, w),
                    glow,
                    rough: data(&was.mat.maps.roughness, was.mat.roughness),
                    metal: data(&was.mat.maps.metallic, was.mat.metallic),
                })
            },
            |i, _, mut t| {
                t.px = i as u32;
                spots.push(t);
            },
        )?;
        let (spots, still): (Vec<Spot>, Vec<Spot>) = if old.len() > active {
            spots.into_iter().partition(|t| (t.item as usize) < active)
        } else {
            (spots, vec![])
        };
        if spots.is_empty() {
            return Err("the parts cover no texel, use a larger size".into());
        }
        let area: f32 = items[..active]
            .iter()
            .flat_map(|(_, d)| (0..d.mesh.indices.len() / 3).map(move |i| d.tri_world(i)))
            .map(|[a, b, c]| (b - a).cross(c - a).length() * 0.5)
            .sum();
        Ok(Self {
            size,
            active,
            still,
            copies,
            fresh: !laid,
            texel: (area / spots.len() as f32).sqrt().max(1e-7),
            spots,
            strength,
            finish,
            items,
            around: Arc::default(),
        })
    }
    pub fn draws(&self) -> Vec<Draw> {
        self.items.iter().map(|d| d.1.clone()).collect()
    }
    /// Whether other parts wear the same picture.
    pub fn shared(&self) -> bool {
        !self.still.is_empty()
    }
    /// Make room for a glow of this strength, returns the common strength.
    pub fn shine(&mut self, glow: f32) -> f32 {
        let has = if self.spots.iter().any(|t| t.glow != Vec3::ZERO) {
            self.strength
        } else {
            0.
        };
        let most = has.max(glow).max(1.);
        if has > 0. && most > has {
            let k = has / most;
            (self.spots.iter_mut().chain(&mut self.still)).for_each(|t| t.glow *= k);
        }
        self.strength = most;
        most
    }
    /// The parts this change is about.
    pub fn parts(&self) -> &[(String, Draw)] {
        &self.items[..self.active]
    }
    /// How a value that is known at every texel climbs along the surface.
    /// Nothing where the picture ends on both sides.
    pub fn slope(&self, value: &[f32]) -> Vec<Option<Vec3>> {
        let n = self.size as usize;
        let mut index = vec![u32::MAX; n * n];
        for (k, s) in self.spots.iter().enumerate() {
            index[s.px as usize] = k as u32;
        }
        let far = (4. * self.texel).powi(2);
        let one = |(k, s): (usize, &Spot)| {
            let (x, y) = (s.px as usize % n, s.px as usize / n);
            let step = |to: [Option<usize>; 2]| {
                to.into_iter().flatten().find_map(|i| {
                    let j = *index.get(i)? as usize;
                    let o = self.spots.get(j)?;
                    let way = o.p - s.p;
                    let near = o.item == s.item
                        && o.n.dot(s.n) > 0.6
                        && way.length_squared() < far
                        && way != Vec3::ZERO;
                    let rise = value[j] - value[k];
                    near.then_some((way, if rise.is_finite() { rise } else { 0. }))
                })
            };
            let (dx, hx) = step([
                (x + 1 < n).then(|| y * n + x + 1),
                (x > 0).then(|| y * n + x - 1),
            ])?;
            let (dy, hy) = step([
                (y + 1 < n).then(|| (y + 1) * n + x),
                (y > 0).then(|| (y - 1) * n + x),
            ])?;
            let up = dx.cross(dy);
            let size = up.length_squared();
            // Two ways that run together say nothing about the third.
            (size > 0.01 * dx.length_squared() * dy.length_squared())
                .then(|| (hx * dy.cross(up) + hy * up.cross(dx)) / size)
        };
        self.spots.par_iter().enumerate().map(one).collect()
    }
    /// Everything the command is about, on this picture or another one.
    pub fn chosen(&self) -> &[Draw] {
        &self.around.selected
    }
    /// Painted for the first time: the parts had no picture of their own.
    pub fn new_to_paint(&self) -> bool {
        self.fresh
    }
    /// Linked copies with the part they follow.
    pub fn followers(&self) -> Vec<(String, String)> {
        let of = |c: &(String, u16)| (c.0.clone(), self.items[c.1 as usize].0.clone());
        self.copies.iter().map(of).collect()
    }
    /// The box around everything the command is about.
    pub fn bounds(&self) -> (Vec3, Vec3) {
        if let Some(b) = self.around.whole {
            return b;
        }
        self.parts()
            .iter()
            .filter_map(|(_, d)| d.world_bounds())
            .fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |a, b| {
                (a.0.min(b.0), a.1.max(b.1))
            })
    }
    /// A clear coat over the whole picture. What renders it shines, the rest
    /// goes by the roughness.
    pub fn varnish(&mut self, amount: f32) {
        let mut f = self.finish.as_deref().cloned().unwrap_or_default();
        f.coat = f.coat.max(amount);
        f.coat_rough = 0.05;
        self.finish = Some(Arc::new(f));
    }
    /// A search tree over everything the command is about.
    pub fn tree(&self) -> Res<Tree> {
        if self.around.selected.is_empty() {
            return Tree::new(&self.draws()[..self.active]);
        }
        Tree::new(&self.around.selected)
    }
    /// All solid parts of the scene with their search tree.
    pub fn scene(&self) -> Res<(&[Draw], &Tree)> {
        self.around.scene()
    }
    /// Run a change over all texels, given their place in `spots`.
    pub fn paint(&mut self, f: impl Fn(usize, &mut Spot) + Sync) -> Res<()> {
        let token = crate::operation::token();
        self.spots
            .par_chunks_mut(2048)
            .enumerate()
            .for_each(|(i, c)| {
                if !token.cancelled() {
                    c.iter_mut()
                        .enumerate()
                        .for_each(|(k, t)| f(i * 2048 + k, t));
                }
            });
        token.check()
    }
    /// Write the maps and give every part the finished material.
    pub fn store(mut self, s: &mut Scene, name: &str) -> Res<Told> {
        crate::operation::stage("maps");
        let done = self.active
            + self
                .copies
                .iter()
                .filter(|c| (c.1 as usize) < self.active)
                .count();
        let still = std::mem::take(&mut self.still);
        self.spots.extend(still);
        let n = (self.size * self.size) as usize;
        let mut cover = vec![0u8; n];
        let mut color = atlas::empty(self.size);
        // Color, normal, roughness, metalness, glow and whether it is flat.
        type Texel = ([u8; 3], [u8; 3], u8, u8, [u8; 3], bool);
        // A map that was there may hold the soft shape of a finer mesh.
        let had = self.items.iter().any(|(_, d)| d.mat.maps.normal.is_some());
        let flat = if had { 0.99995 } else { 0.9992 };
        let bytes: Vec<Texel> = self
            .spots
            .par_iter()
            .map(|t| {
                let d = &self.items[t.item as usize].1;
                let turn = Mat3::from_mat4(d.matrix);
                let frame = view::tangent_frame(&d.mesh, t.face as usize, t.n, turn);
                let mut v = frame.transpose() * t.bump;
                v.z = v.z.max(0.1);
                let v = v.normalize_or(Vec3::Z);
                let byte = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
                (
                    atlas::srgb(t.color.clamp(Vec3::ZERO, Vec3::ONE)),
                    v.to_array().map(|v| byte(v * 0.5 + 0.5)),
                    byte(t.rough),
                    byte(t.metal),
                    atlas::srgb(t.glow.clamp(Vec3::ZERO, Vec3::ONE)),
                    v.z < flat,
                )
            })
            .collect();
        // Gaps in the layout hold the middle of the picture, so its small
        // copies for a distance have no dark lines between the parts.
        let ground = |t: &mut Texture, pick: &dyn Fn(usize) -> [u8; 3]| {
            let step = (bytes.len() / 4096).max(1);
            let mut sum = [0usize; 4];
            for k in (0..bytes.len()).step_by(step) {
                let c = pick(k);
                (0..3).for_each(|i| sum[i] += c[i] as usize);
                sum[3] += 1;
            }
            let mean = [0, 1, 2].map(|i| (sum[i] / sum[3].max(1)) as u8);
            t.rgb.as_chunks_mut::<3>().0.fill(mean);
        };
        ground(&mut color, &|k| bytes[k].0);
        for (t, b) in self.spots.iter().zip(&bytes) {
            let i = t.px as usize;
            cover[i] = 255;
            color.rgb[i * 3..i * 3 + 3].copy_from_slice(&b.0);
        }
        atlas::bleed(&mut color, cover.clone(), 6);
        let mut told = vec!["color"];
        let wide = |pick: &dyn Fn(usize) -> [u8; 3]| {
            let mut t = atlas::empty(self.size);
            ground(&mut t, &|k| pick(k));
            for (k, s) in self.spots.iter().enumerate() {
                let i = s.px as usize * 3;
                t.rgb[i..i + 3].copy_from_slice(&pick(k));
            }
            atlas::bleed(&mut t, cover.clone(), 6);
            t
        };
        let gray = |pick: &dyn Fn(usize) -> u8| -> (Option<Arc<Texture>>, f32) {
            let all = (0..bytes.len()).map(pick);
            let (lo, hi, sum) = all.fold((255u8, 0u8, 0f64), |a, v| {
                (a.0.min(v), a.1.max(v), a.2 + f64::from(v))
            });
            if hi.saturating_sub(lo) < 6 {
                return (None, (sum / bytes.len() as f64 / 255.) as f32);
            }
            let mut t = wide(&|k| [pick(k); 3]);
            t.compact_red();
            (Some(Arc::new(t)), 1.)
        };
        let (rough_map, roughness) = gray(&|k| bytes[k].2);
        let (metal_map, metallic) = gray(&|k| bytes[k].3);
        let relief = bytes.iter().filter(|b| b.5).count() * 200 > bytes.len();
        let normal = relief.then(|| Arc::new(wide(&|k| bytes[k].1)));
        let mut finish = self.finish.as_deref().cloned();
        if self.spots.iter().any(|t| t.glow.max_element() > 0.004) {
            let f = finish.get_or_insert_with(Finish::default);
            f.emission = [1.; 3];
            f.strength = self.strength.max(1.);
            f.emitter = Some(Arc::new(wide(&|k| bytes[k].4)));
            told.push("glow");
        }
        if normal.is_some() {
            told.push("relief");
        }
        if rough_map.is_some() {
            told.push("roughness");
        }
        if metal_map.is_some() {
            told.push("metalness");
        }
        let subsurface = self.items[0].1.mat.subsurface;
        let mat = Material {
            name: None,
            color: [1.; 3],
            texture: Some(Arc::new(color)),
            roughness,
            metallic,
            maps: SurfaceMaps {
                fixed_uv: false,
                roughness: rough_map,
                metallic: metal_map,
                normal,
            },
            finish: finish.map(Arc::new),
            subsurface,
        };
        if self.fresh {
            for (id, d) in &self.items {
                intake::relaid(s, id, &d.mesh)?;
            }
        }
        let key = s.alloc_generated(name, mat)?;
        let objects = Arc::make_mut(&mut s.objects);
        let copies = self.copies.iter().map(|c| &c.0);
        for id in self.items.iter().map(|i| &i.0).chain(copies) {
            objects.get_mut(id).unwrap().mat = key.clone();
        }
        let mut told_more = String::new();
        if s.texture_bytes() > crate::resources::texture_limit() {
            // The pictures of the old surfaces make room if nothing wears them.
            let used: std::collections::HashSet<_> =
                s.objects.values().map(|o| o.mat.clone()).collect();
            let old: std::collections::BTreeSet<String> = self
                .items
                .iter()
                .filter_map(|(_, d)| d.mat.name.as_deref().map(str::to_owned))
                .filter(|m| !used.contains(m))
                .collect();
            // A plain color takes none, and later commands may name it.
            let materials = Arc::make_mut(&mut s.materials);
            let old: Vec<_> = old
                .into_iter()
                .filter(|m| {
                    materials
                        .get(m)
                        .is_some_and(|m| m.textures().next().is_some())
                })
                .collect();
            for m in &old {
                materials.remove(m);
            }
            // Nobody asks for a generated one by name.
            let named: Vec<_> = (old.into_iter())
                .filter(|m| !s.atlas_mats.contains(m))
                .collect();
            if !named.is_empty() {
                told_more = format!(". Removed to make room: {}", named.join(" "));
            }
        }
        s.prune_generated()?;
        s.texture_budget()?;
        Ok(Told {
            parts: done,
            size: self.size,
            dense: 1. / self.texel,
            maps: told,
            more: told_more,
        })
    }
}

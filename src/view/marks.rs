//! Pictures that point at something: numbered mistakes with close-ups, only
//! the part that changed, a model next to its reference and a final sheet.
use super::camera::interior;
use super::*;
use crate::scene::critic::{self, Mistake};
use crate::scene::intake::image::{self, Picture};
use std::path::Path;

type Res<T> = Result<T, String>;
const ORANGE: u32 = 0xFF7A1A;
const FOV: f32 = 32.;

/// A perspective camera that also tells where a point lands.
#[derive(Clone, Copy)]
pub(crate) struct Shot {
    pub eye: Vec3,
    pub target: Vec3,
    pub fov: f32,
}
pub(crate) fn direction(az: f32, el: f32) -> Vec3 {
    let (sa, ca) = az.to_radians().sin_cos();
    let (se, ce) = el.clamp(-88., 88.).to_radians().sin_cos();
    vec3(ce * sa, -ce * ca, se)
}
fn axes(dir: Vec3) -> (Vec3, Vec3) {
    let right = Vec3::Z.cross(dir).normalize_or(Vec3::X);
    (right, dir.cross(right))
}
impl Shot {
    /// As close as the box allows with a little air around it.
    fn fit(lo: Vec3, hi: Vec3, dir: Vec3, aspect: f32, air: f32) -> Self {
        Self::lens(lo, hi, dir, aspect, air, FOV)
    }
    pub(crate) fn lens(lo: Vec3, hi: Vec3, dir: Vec3, aspect: f32, air: f32, fov: f32) -> Self {
        let target = (lo + hi) * 0.5;
        let (right, up) = axes(dir);
        let t = (fov * 0.5).to_radians().tan();
        let mut d = 1e-3f32;
        for i in 0..8 {
            let p = vec3(
                if i & 1 == 0 { lo.x } else { hi.x },
                if i & 2 == 0 { lo.y } else { hi.y },
                if i & 4 == 0 { lo.z } else { hi.z },
            ) - target;
            let wide = (p.dot(right).abs() / aspect).max(p.dot(up).abs()) * air / t;
            d = d.max(wide + p.dot(dir));
        }
        Self {
            eye: target + dir * d,
            target,
            fov,
        }
    }
    /// As close as the points themselves allow. A box around a slim or
    /// slanted thing would leave half of the picture empty.
    fn tight(points: &[Vec3], dir: Vec3, aspect: f32, air: f32) -> Self {
        let (right, up) = axes(dir);
        let t = (FOV * 0.5).to_radians().tan() / air;
        let mut most = [f32::NEG_INFINITY; 4];
        for p in points {
            let (x, y, z) = (p.dot(right), p.dot(up), p.dot(dir) * t);
            for (m, v) in most
                .iter_mut()
                .zip([x + z * aspect, z * aspect - x, y + z, z - y])
            {
                *m = m.max(v);
            }
        }
        let [a, b, c, e] = most;
        let away = ((a + b) / (2. * t * aspect)).max((c + e) / (2. * t));
        let side = right * (a - b) * 0.5 + up * (c - e) * 0.5;
        // The target lies in the middle of the depth.
        let near = points.iter().map(|p| p.dot(dir));
        let (lo, hi) = near.fold((f32::MAX, f32::MIN), |r, z| (r.0.min(z), r.1.max(z)));
        let mid = ((lo + hi) * 0.5).min(away - 1e-3);
        Self {
            eye: side + dir * away,
            target: side + dir * mid,
            fov: FOV,
        }
    }
    pub(crate) fn place(&self, p: Vec3, (w, h): (usize, usize)) -> Option<Vec2> {
        let dir = (self.eye - self.target).normalize();
        let (right, up) = axes(dir);
        let v = p - self.eye;
        let z = -v.dot(dir);
        if z <= 1e-6 {
            return None;
        }
        let f = h as f32 / (2. * (self.fov * 0.5).to_radians().tan());
        Some(vec2(
            w as f32 * 0.5 + v.dot(right) * f / z,
            h as f32 * 0.5 - v.dot(up) * f / z,
        ))
    }
    pub(crate) fn pixels(
        &self,
        scene: &Scene,
        items: &[Draw],
        size: (usize, usize),
    ) -> Res<Vec<u32>> {
        let view = (self.eye.to_array(), self.target.to_array(), self.fov);
        let mode = scene.effects.mode;
        Ok(interior(scene, items, &[], size, view, None, mode)?.flatten(0.))
    }
}

struct Sheet {
    w: usize,
    h: usize,
    px: Vec<u32>,
}
impl Sheet {
    fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            px: vec![0x202331; w * h],
        }
    }
    fn paste(&mut self, x: usize, y: usize, w: usize, tile: &[u32]) {
        for (row, line) in tile.chunks_exact(w).enumerate() {
            let at = (y + row) * self.w + x;
            self.px[at..at + w].copy_from_slice(line);
        }
    }
    fn text(&mut self, x: f32, y: f32, size: f32, color: u32, text: &str) {
        let dims = (self.w, self.h);
        let y = y + 0.8 * size;
        crate::media::draw_text_u32(&mut self.px, dims, (x + 1., y + 1.), size, 0, text);
        crate::media::draw_text_u32(&mut self.px, dims, (x, y), size, color, text);
    }
    /// A ring, or a filled disc without `thick`.
    fn ring(&mut self, c: Vec2, r: f32, thick: Option<f32>, color: u32) {
        let (x0, x1) = (
            (c.x - r - 2.).max(0.) as usize,
            (c.x + r + 2.).max(0.) as usize,
        );
        let (y0, y1) = (
            (c.y - r - 2.).max(0.) as usize,
            (c.y + r + 2.).max(0.) as usize,
        );
        for y in y0..y1.min(self.h) {
            for x in x0..x1.min(self.w) {
                let d = vec2(x as f32, y as f32).distance(c) - r;
                let a = match thick {
                    Some(t) => (0.5 + t * 0.5 - (d + t * 0.5).abs()).clamp(0., 1.),
                    None => (0.5 - d).clamp(0., 1.),
                };
                if a > 0. {
                    let p = &mut self.px[y * self.w + x];
                    let mix = |s: u32| {
                        let (o, n) = ((*p >> s & 255) as f32, (color >> s & 255) as f32);
                        ((o + (n - o) * a) as u32) << s
                    };
                    *p = mix(16) | mix(8) | mix(0);
                }
            }
        }
    }
    fn number(&mut self, c: Vec2, n: usize) {
        let c = c.clamp(Vec2::splat(12.), vec2(self.w as f32, self.h as f32) - 12.);
        self.ring(c, 11., None, 0x15161C);
        self.ring(c, 10., None, ORANGE);
        let text = n.to_string();
        let x = c.x - 4.2 * text.len() as f32;
        let dims = (self.w, self.h);
        crate::media::draw_text_u32(&mut self.px, dims, (x, c.y + 5.5), 15., 0x15161C, &text);
    }
    fn png(self) -> Res<Vec<u8>> {
        encode_png(self.px, self.w as u32, self.h as u32)
    }
}

fn hull<'a>(items: impl IntoIterator<Item = &'a Draw>) -> Option<(Vec3, Vec3)> {
    items
        .into_iter()
        .filter_map(Draw::world_bounds)
        .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
}

/// Directions to look from, the usual front views first.
const LOOKS: [(f32, f32); 14] = [
    (32., 22.),
    (-32., 22.),
    (0., 8.),
    (90., 12.),
    (-90., 12.),
    (148., 22.),
    (-148., 22.),
    (180., 8.),
    (32., 65.),
    (-148., 65.),
    (32., -28.),
    (-32., -28.),
    (148., -28.),
    (-148., -28.),
];
/// The direction that shows a spot without something in front of it.
fn best_look(m: &Mistake, items: &[Draw], tree: &crate::rays::Tree) -> Vec3 {
    let mut best = (f32::NEG_INFINITY, Vec3::NEG_Y);
    for (i, (az, el)) in LOOKS.into_iter().enumerate() {
        let d = direction(az, el);
        let away = 0.02 * m.reach + 1e-4;
        // Walls right at the spot belong to it, those in front hide it.
        let free = tree
            .cast(items, m.at + d * away, d, 1e6)
            .map_or(1., |h| (h.distance / (3. * m.reach).max(1e-6)).min(1.));
        let score = 2. * free + 1.2 * m.normal.dot(d) - 0.04 * i as f32;
        if score > best.0 {
            best = (score, d);
        }
    }
    best.1
}

/// The whole model with numbers, close-ups of the worst places and the list.
pub(crate) fn mistakes(scene: &Scene) -> Res<(Vec<u8>, String)> {
    let items = scene.display(0.)?;
    let (lo, hi) = hull(&items).ok_or("marks needs geometry")?;
    let found = scene.mistakes()?;
    let tree = crate::rays::Tree::new(&items)?;
    let (w, h) = (640usize, 440usize);
    let shown = found.len().min(4);
    let (tw, th) = match shown {
        1 => (640, 320),
        _ => (320, 240),
    };
    let rows = if shown == 0 {
        0
    } else {
        shown.div_ceil(640 / tw)
    };
    let mut sheet = Sheet::new(w, h + rows * th);
    // Look from where most marks are free.
    let look = LOOKS[..8]
        .iter()
        .map(|&(az, el)| direction(az, el))
        .max_by_key(|d| {
            let free = |m: &&Mistake| {
                tree.cast(&items, m.at + *d * (0.03 * m.reach + 1e-4), *d, 1e6)
                    .is_none()
            };
            found.iter().take(9).filter(free).count() * 8
                + usize::from(d.y < 0.) * 4
                + usize::from(d.x > 0.5 && d.y < -0.5)
        })
        .unwrap();
    let shot = Shot::fit(lo, hi, look, w as f32 / h as f32, 1.12);
    let timed = scene.fx_frame(0., None)?;
    sheet.paste(0, 0, w, &shot.pixels(timed.as_ref(), &items, (w, h))?);
    for (i, m) in found.iter().take(9).enumerate().rev() {
        let Some(c) = shot.place(m.at, (w, h)) else {
            continue;
        };
        let edge = shot
            .place(m.at + axes(look).0 * m.reach * 0.6, (w, h))
            .map_or(16., |e| e.distance(c).clamp(10., 60.));
        sheet.ring(c, edge, Some(2.), ORANGE);
        let off = vec2(edge * 0.72, -edge * 0.72);
        let c = (c + off).min(vec2(w as f32 - 12., h as f32 - 12.));
        sheet.number(c, i + 1);
    }
    for (i, m) in found.iter().take(shown).enumerate() {
        let dir = best_look(m, &items, &tree);
        let r = Vec3::splat(m.reach.max(0.01 * (hi - lo).length()) * 0.62);
        let shot = Shot::fit(m.at - r, m.at + r, dir, tw as f32 / th as f32, 1.05);
        let tile = shot.pixels(timed.as_ref(), &items, (tw, th))?;
        let (x, y) = (i % (640 / tw) * tw, h + i / (640 / tw) * th);
        sheet.paste(x, y, tw, &tile);
        sheet.number(vec2(x as f32 + 16., y as f32 + 16.), i + 1);
    }
    Ok((sheet.png()?, critic::report(&found, items.len(), 9)))
}

/// Before and after of the changed parts alone, from the same place.
pub(crate) fn changed(old: &Scene, new: &Scene) -> Res<(Vec<u8>, String)> {
    let (ids, _) = new.changed_parts(old);
    let ids: std::collections::HashSet<&str> = ids.into_iter().collect();
    let pick = |s: &Scene| -> Vec<Draw> {
        s.draws()
            .into_iter()
            .filter(|(id, _)| ids.contains(id.as_str()))
            .map(|d| d.1)
            .collect()
    };
    let (was, now) = (pick(old), pick(new));
    let Some((lo, hi)) = hull(was.iter().chain(&now)) else {
        return Ok((quick(new)?, "changed=0 parts".into()));
    };
    let items = new.display(0.)?;
    let note = format!("changed={} parts", ids.len());
    let blank = old.draws().is_empty();
    let all = hull(&items).unwrap_or((lo, hi));
    if blank || (hi - lo).length() > 0.85 * (all.1 - all.0).length() && was.is_empty() {
        return Ok((quick(new)?, note));
    }
    // Show some of the neighborhood so the place can be recognized.
    let mark = Mistake {
        weight: 0.,
        text: String::new(),
        at: (lo + hi) * 0.5,
        normal: Vec3::ZERO,
        reach: 0.5 * (hi - lo).length(),
    };
    let dir = if now.is_empty() || items.is_empty() {
        direction(32., 22.)
    } else {
        let near = Mistake {
            at: mark.at,
            ..mark.clone()
        };
        let others: Vec<Draw> = new
            .draws()
            .into_iter()
            .filter(|(id, _)| !ids.contains(id.as_str()))
            .map(|d| d.1)
            .collect();
        match crate::rays::Tree::new(&others) {
            Ok(tree) => best_look(&near, &others, &tree),
            Err(_) => direction(32., 22.),
        }
    };
    let (w, h) = (336usize, 300usize);
    let shot = Shot::fit(lo, hi, dir, w as f32 / h as f32, 1.35);
    let mut sheet = Sheet::new(2 * w + 4, h);
    for (i, (s, name)) in [(old, "before"), (new, "after")].into_iter().enumerate() {
        let timed = s.fx_frame(0., None)?;
        let tile = shot.pixels(timed.as_ref(), &s.display(0.)?, (w, h))?;
        let x = i * (w + 4);
        sheet.paste(x, 0, w, &tile);
        sheet.text(x as f32 + 8., 6., 15., 0xFFFFFF, name);
    }
    Ok((sheet.png()?, note))
}

/// The moments of one or more clips in one picture, all in the same frame.
/// `Walk`, `Idle,Walk` or `Walk:75,10` with the direction to look from. One
/// clip without a direction is seen from the side and from the front.
pub(crate) fn moments(scene: &Scene, spec: &str) -> Res<(Vec<u8>, String)> {
    let (names, angles) = spec.split_once(':').unwrap_or((spec, ""));
    let views = if !angles.is_empty() {
        vec![crate::parse::split::<2>(angles, "clip:NAME:AZ,EL")?]
    } else if names.contains(',') {
        vec![[90., 6.]]
    } else {
        vec![[90., 6.], [-35., 12.]]
    };
    let names: Vec<&str> = names.split(',').collect();
    if names.len() > 6 {
        return Err("clip shows up to 6 clips at once".into());
    }
    // One clip gets two rows, several get one row each.
    let (columns, rows) = if names.len() == 1 {
        (4, 2)
    } else {
        (6, names.len())
    };
    let count = if rows == 2 && names.len() == 1 { 8 } else { 6 };
    let mut tiles = vec![];
    let mut note = String::new();
    for name in &names {
        let (long, looping) = (scene.rig.duration(name)?, scene.rig.looping(name)?);
        // The end of a loop is its start again.
        let last = if looping { count } else { count - 1 };
        for i in 0..count {
            // Two views take turns, each goes through the whole clip.
            let i = if views.len() == 2 {
                i % 4 * 2 + i / 4
            } else {
                i
            };
            let t = long * i as f32 / last as f32;
            tiles.push((name, t, scene.pose(name, t)?));
        }
        let mode = if looping { "loop" } else { "once" };
        note += &format!("{name} {long:.2} s {mode}, {count} moments");
        note += if views.len() == 2 {
            ", the lower row from the front\n"
        } else {
            "\n"
        };
    }
    let points = corners(tiles.iter().flat_map(|t| &t.2));
    if points.is_empty() {
        return Err("clip needs parts bound to joints".into());
    }
    // Tiles as wide or tall as the body that moves in them.
    let dirs: Vec<Vec3> = views.iter().map(|[az, el]| direction(*az, *el)).collect();
    let reach = |axis: Vec3| {
        let (lo, hi) = (points.iter().map(|p| p.dot(axis)))
            .fold((f32::MAX, f32::MIN), |r, v| (r.0.min(v), r.1.max(v)));
        (hi - lo).max(1e-6)
    };
    let shape = |dir: &Vec3| {
        let (right, up) = axes(*dir);
        reach(right) / reach(up)
    };
    let aspect = dirs.iter().map(shape).fold(0., f32::max).clamp(0.75, 1.5);
    let w = 1560 / columns;
    let h = ((w as f32 / aspect) as usize).min(1560 / rows);
    let fit = |dir: &Vec3| Shot::tight(&points, *dir, w as f32 / h as f32, 1.08);
    let shots: Vec<Shot> = dirs.iter().map(fit).collect();
    let mut sheet = Sheet::new(columns * w, rows * h);
    for (i, (name, t, items)) in tiles.iter().enumerate() {
        crate::operation::checkpoint()?;
        let timed = scene.fx_frame(*t, None)?;
        let shot = &shots[(i / columns).min(shots.len() - 1)];
        let tile = shot.pixels(timed.as_ref(), items, (w, h))?;
        let (x, y) = (i % columns * w, i / columns * h);
        sheet.paste(x, y, w, &tile);
        let label = format!("{name} {t:.2}");
        sheet.text(x as f32 + 7., y as f32 + 5., 13., 0xFFFFFF, &label);
    }
    Ok((sheet.png()?, note.trim_end().into()))
}

/// The color behind the subject as a smooth curve over the picture.
struct Backdrop {
    curve: [[f32; 3]; 6],
    /// How far real pixels stray from it.
    rough: f32,
}
impl Backdrop {
    fn terms(i: usize, w: usize, h: usize) -> [f32; 6] {
        let x = 2. * (i % w) as f32 / w as f32 - 1.;
        let y = 2. * (i / w) as f32 / h as f32 - 1.;
        [1., x, y, x * x, x * y, y * y]
    }
    fn fit(from: &[usize], w: usize, h: usize, color: &dyn Fn(usize) -> [f32; 3]) -> Self {
        // Least squares, the last three columns are the right-hand side.
        let mut m = [[0f64; 9]; 6];
        for &i in from {
            let (t, c) = (Self::terms(i, w, h), color(i));
            for (a, row) in m.iter_mut().enumerate() {
                let right = t.iter().chain(&c);
                row.iter_mut()
                    .zip(right)
                    .for_each(|(v, r)| *v += f64::from(t[a]) * f64::from(*r));
            }
        }
        (0..6).for_each(|k| m[k][k] += 1e-3 * from.len() as f64 + 1e-9);
        for k in 0..6 {
            let row = m[k].map(|v| v / m[k][k]);
            m[k] = row;
            for (_, other) in m.iter_mut().enumerate().filter(|r| r.0 != k) {
                let f = other[k];
                other.iter_mut().zip(row).for_each(|(v, r)| *v -= f * r);
            }
        }
        let curve = m.map(|r| [r[6] as f32, r[7] as f32, r[8] as f32]);
        let mut back = Self { curve, rough: 0. };
        let stray = |&i: &usize| {
            let (a, b) = (back.at(i, w, h), color(i));
            (0..3).map(|c| (a[c] - b[c]).powi(2)).sum::<f32>()
        };
        back.rough = (from.iter().map(stray).sum::<f32>() / from.len().max(1) as f32 / 3.).sqrt();
        back
    }
    fn at(&self, i: usize, w: usize, h: usize) -> [f32; 3] {
        let t = Self::terms(i, w, h);
        [0, 1, 2].map(|c| (0..6).map(|k| t[k] * self.curve[k][c]).sum())
    }
}

/// Which pixels of a picture show the subject.
pub(crate) fn subject(p: &Picture) -> Option<Vec<bool>> {
    let (w, h) = (p.width, p.height);
    let n = w * h;
    let mask: Vec<bool> = if p.alpha.iter().filter(|a| **a < 100).count() * 50 > n {
        p.alpha.iter().map(|a| *a > 128).collect()
    } else {
        // Everything like the backdrop that is reachable from the border.
        let at = |i: usize| -> [f32; 3] { [0, 1, 2].map(|c| f32::from(p.rgb[i * 3 + c])) };
        let far = |a: [f32; 3], b: [f32; 3]| (0..3).map(|c| (a[c] - b[c]).abs()).fold(0., f32::max);
        let rim: Vec<usize> = (0..w)
            .flat_map(|x| [x, (h - 1) * w + x])
            .chain((0..h).flat_map(|y| [y * w, y * w + w - 1]))
            .collect();
        let mut usual: Vec<[f32; 3]> = rim.iter().map(|&i| at(i)).collect();
        usual.sort_by(|a, b| a.iter().sum::<f32>().total_cmp(&b.iter().sum()));
        let usual = usual[usual.len() / 2];
        let plain: Vec<usize> = rim
            .iter()
            .copied()
            .filter(|&i| far(at(i), usual) < 60.)
            .collect();
        let back = Backdrop::fit(&plain, w, h, &at);
        let limit = (14. + 2.5 * back.rough).min(70.);
        let like = |i: usize, d: [f32; 3]| {
            let b = back.at(i, w, h);
            // A soft shadow darkens the backdrop and keeps its hue.
            let k = [0, 1, 2].map(|c| (d[c] + 4.) / (b[c] + 4.));
            let mean = (k[0] + k[1] + k[2]) / 3.;
            far(d, b) < limit
                || (0.6..1.02).contains(&mean) && k.iter().all(|k| (k - mean).abs() < 0.035)
        };
        let mut out = vec![false; n];
        let mut stack: Vec<(usize, [f32; 3])> = vec![];
        for i in plain {
            if !out[i] && like(i, at(i)) {
                out[i] = true;
                stack.push((i, at(i)));
            }
        }
        while let Some((i, c)) = stack.pop() {
            let (x, y) = (i % w, i / w);
            let next = [
                (x > 0).then(|| i - 1),
                (x + 1 < w).then(|| i + 1),
                (y > 0).then(|| i - w),
                (y + 1 < h).then(|| i + w),
            ];
            for j in next.into_iter().flatten() {
                let d = at(j);
                if !out[j] && far(d, c) < 9. && like(j, d) {
                    out[j] = true;
                    stack.push((j, d));
                }
            }
        }
        out.iter().map(|b| !b).collect()
    };
    // Keep the big pieces, drop specks.
    let mut label = vec![0u32; n];
    let mut sizes = vec![0usize];
    for s in 0..n {
        if !mask[s] || label[s] != 0 {
            continue;
        }
        let id = sizes.len() as u32;
        sizes.push(0);
        let mut stack = vec![s];
        label[s] = id;
        while let Some(i) = stack.pop() {
            sizes[id as usize] += 1;
            let (x, y) = (i % w, i / w);
            let next = [
                (x > 0).then(|| i - 1),
                (x + 1 < w).then(|| i + 1),
                (y > 0).then(|| i - w),
                (y + 1 < h).then(|| i + w),
            ];
            for j in next.into_iter().flatten() {
                if mask[j] && label[j] == 0 {
                    label[j] = id;
                    stack.push(j);
                }
            }
        }
    }
    let most = *sizes.iter().max()?;
    let keep: Vec<bool> = label
        .iter()
        .map(|&l| l != 0 && sizes[l as usize] * 12 > most)
        .collect();
    let count = keep.iter().filter(|k| **k).count();
    (count * 200 > n && count * 100 < 96 * n).then_some(keep)
}

/// Shape inside its own frame: `SIDE` rows from top to bottom, square cells,
/// centered.
const SIDE: usize = 80;
const WIDE: usize = 200;
struct Outline {
    cells: Vec<bool>,
    /// Width by height.
    aspect: f32,
}
impl Outline {
    fn same(&self, o: &Self) -> f32 {
        let (mut both, mut any) = (0, 0);
        for (a, b) in self.cells.iter().zip(&o.cells) {
            both += usize::from(*a && *b);
            any += usize::from(*a || *b);
        }
        both as f32 / any.max(1) as f32
    }
    fn span(&self, row: usize) -> f32 {
        let r = &self.cells[row * WIDE..(row + 1) * WIDE];
        r.iter().filter(|c| **c).count() as f32 / SIDE as f32
    }
    fn picture(mask: &[bool], w: usize) -> (Self, [usize; 4]) {
        let h = mask.len() / w;
        let mut b = [w, h, 0, 0];
        for (i, _) in mask.iter().enumerate().filter(|m| *m.1) {
            let (x, y) = (i % w, i / w);
            b = [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)];
        }
        let (bw, bh) = ((b[2] - b[0]) as f32, (b[3] - b[1]) as f32);
        let s = bh / SIDE as f32;
        let cells = (0..SIDE * WIDE)
            .map(|i| {
                let x = b[0] as f32 + bw * 0.5 + (i % WIDE) as f32 * s - WIDE as f32 * 0.5 * s;
                let y = b[1] as f32 + ((i / WIDE) as f32 + 0.5) * s;
                let (x, y) = ((x + 0.5 * s).floor(), y as usize);
                x >= 0. && x < w as f32 && y < h && mask[y * w + x as usize]
            })
            .collect();
        (
            Self {
                cells,
                aspect: bw / bh,
            },
            b,
        )
    }
    fn model(points: &[(Vec<Vec3>, &[u32])], shot: &Shot) -> Option<Self> {
        let size = (1000, 1000);
        let flat: Vec<Vec<Vec2>> = points
            .iter()
            .map(|(p, _)| {
                p.iter()
                    .map(|p| shot.place(*p, size).unwrap_or(Vec2::NAN))
                    .collect()
            })
            .collect();
        let mut lo = Vec2::INFINITY;
        let mut hi = Vec2::NEG_INFINITY;
        for ((_, f), v) in points.iter().zip(&flat) {
            for &i in *f {
                let p = v[i as usize];
                if p.is_finite() {
                    lo = lo.min(p);
                    hi = hi.max(p);
                }
            }
        }
        let s = SIDE as f32 / (hi.y - lo.y);
        if !s.is_finite() {
            return None;
        }
        let mid = (lo.x + hi.x) * 0.5;
        let mut cells = vec![false; SIDE * WIDE];
        for ((_, f), v) in points.iter().zip(&flat) {
            for t in f.as_chunks::<3>().0 {
                let [a, b, c] = t.map(|i| {
                    let p = v[i as usize];
                    vec2((p.x - mid) * s + WIDE as f32 * 0.5, (p.y - lo.y) * s)
                });
                if !(a.is_finite() && b.is_finite() && c.is_finite()) {
                    continue;
                }
                let min = a.min(b).min(c);
                let max = a.max(b).max(c);
                let area = (b - a).perp_dot(c - a);
                let xs = min.x.max(0.) as usize..(max.x.max(0.).ceil() as usize + 1).min(WIDE);
                let ys = min.y.max(0.) as usize..(max.y.max(0.).ceil() as usize + 1).min(SIDE);
                for y in ys {
                    for x in xs.clone() {
                        let p = vec2(x as f32 + 0.5, y as f32 + 0.5);
                        let e = [(a, b), (b, c), (c, a)].map(|(u, v)| {
                            (v - u).normalize_or_zero().perp_dot(p - u) * area.signum()
                        });
                        if e.iter().all(|e| *e >= -0.2) {
                            cells[y * WIDE + x] = true;
                        }
                    }
                }
            }
        }
        Some(Self {
            cells,
            aspect: (hi.x - lo.x) / (hi.y - lo.y),
        })
    }
}
fn percent(v: f32) -> String {
    format!("{:.0}%", (v * 100.).abs())
}

type Points<'a> = Vec<(Vec<Vec3>, &'a [u32])>;
fn world(items: &[Draw]) -> Points<'_> {
    items
        .iter()
        .map(|d| {
            let p = d.mesh.positions.iter();
            (
                p.map(|p| d.matrix.transform_point3((*p).into())).collect(),
                &d.mesh.indices[..],
            )
        })
        .collect()
}
/// The camera a picture of these items was most likely taken with, given as
/// azimuth, elevation and field of view.
fn aim(
    scene: &Scene,
    items: &[Draw],
    points: &Points,
    picture: &Picture,
    mask: &[bool],
    angles: Option<[f32; 2]>,
    shot: &(dyn Fn([f32; 3]) -> Shot + Sync),
) -> [f32; 3] {
    let (want, frame) = Outline::picture(mask, picture.width);
    let mut pose = angles.map_or([32., 15., FOV], |a| [a[0], a[1], FOV]);
    let score = |a: [f32; 3]| Outline::model(points, &shot(a)).map_or(0., |o| o.same(&want));
    // Thin legs only match from very near the right side, so many starts
    // walk uphill on their own.
    let climb = |start: [f32; 3], turn: bool| {
        let mut best = (score(start), start);
        for step in [7f32, 3.5, 1.7, 0.8] {
            for _ in 0..3 {
                let [az, el, fov] = best.1;
                let turns = if turn { 9 } else { 1 };
                let near = (0..turns)
                    .map(|i| {
                        let (x, y) = (((i + 4) % 3) as f32 - 1., ((i + 4) % 9 / 3) as f32 - 1.);
                        [az + x * step, (el + y * step).clamp(-80., 80.), fov]
                    })
                    .chain(
                        [1. + 0.08 * step, 1. / (1. + 0.08 * step)]
                            .map(|k| [az, el, (fov * k).clamp(6., 70.)]),
                    );
                let next = near
                    .map(|a| (score(a), a))
                    .fold(best, |a, b| if b.0 > a.0 + 1e-4 { b } else { a });
                if next.1 == best.1 {
                    break;
                }
                best = next;
            }
        }
        best
    };
    if angles.is_none() {
        let tests: Vec<[f32; 3]> = [0., 11., 24., 40., 58.]
            .into_iter()
            .flat_map(|el| (0..24).map(move |i| [i as f32 * 15., el, 24.]))
            .collect();
        let mut seen: Vec<(f32, [f32; 3])> = tests.par_iter().map(|&a| (score(a), a)).collect();
        seen.sort_by(|a, b| b.0.total_cmp(&a.0));
        seen.truncate(16);
        let mut seen: Vec<_> = seen.par_iter().map(|s| climb(s.1, true)).collect();
        seen.sort_by(|a, b| b.0.total_cmp(&a.0));
        // Outlines from the front and the back are alike, colors are not.
        let close = seen.iter().filter(|s| s.0 > seen[0].0 - 0.05).take(8);
        pose = close
            .map(|&(s, a)| {
                let small = shot(a).pixels(scene, items, (96, 96));
                let off = small.map_or(1., |px| {
                    color_gap(picture, mask, frame, &px, 96, points, &shot(a)).0
                });
                // Pictures mostly show the front.
                let front = 0.015 * a[0].to_radians().cos();
                (s - 0.6 * off + front, a)
            })
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map_or(pose, |b| b.1);
    } else {
        pose = climb(pose, false).1;
    }
    pose
}
/// Camera, its angles and how well the outlines agree, 0..1.
pub(crate) fn taken_from(
    scene: &Scene,
    items: &[Draw],
    picture: &Picture,
    mask: &[bool],
    angles: Option<[f32; 2]>,
) -> Res<(Shot, [f32; 3], f32)> {
    let (lo, hi) = hull(items).ok_or("nothing to look at")?;
    let points = world(items);
    let shot = |[az, el, fov]: [f32; 3]| Shot::lens(lo, hi, direction(az, el), 1., 1.06, fov);
    let pose = aim(scene, items, &points, picture, mask, angles, &shot);
    let (want, _) = Outline::picture(mask, picture.width);
    let have = Outline::model(&points, &shot(pose)).ok_or("empty outline")?;
    Ok((shot(pose), pose, have.same(&want)))
}

/// Reference, model from the best matching side and both outlines.
pub(crate) fn beside(scene: &Scene, dir: &Path, spec: &str) -> Res<(Vec<u8>, String)> {
    let (file, angles) = spec
        .split_once(':')
        .map_or((spec, None), |(f, a)| (f, Some(a)));
    let angles = angles
        .map(|a| {
            let v: Vec<f32> = a.split(',').filter_map(|v| v.parse().ok()).collect();
            <[f32; 2]>::try_from(v).map_err(|_| "ref:FILE.png or ref:FILE.png:AZIMUTH,ELEVATION")
        })
        .transpose()?;
    let picture = image::open(dir, file)?;
    let items = scene.display(0.)?;
    let (lo, hi) = hull(&items).ok_or("ref needs geometry")?;
    let mask = subject(&picture);
    let points = world(&items);
    // Azimuth, elevation and the field of view, a close camera bends more.
    let shot = |[az, el, fov]: [f32; 3]| Shot::lens(lo, hi, direction(az, el), 1., 1.06, fov);
    let mut note = String::new();
    let mut pose = angles.map_or([32., 15., FOV], |a| [a[0], a[1], FOV]);
    let mut lines = None;
    let (w, h) = (320usize, 320usize);
    if let Some(mask) = &mask {
        let (want, frame) = Outline::picture(mask, picture.width);
        pose = aim(scene, &items, &points, &picture, mask, angles, &shot);
        let have = Outline::model(&points, &shot(pose)).ok_or("empty outline")?;
        note = format!(
            "match={} from azimuth {:.0} elevation {:.0}",
            percent(have.same(&want)),
            (pose[0] + 180.).rem_euclid(360.) - 180.,
            pose[1]
        );
        let off = have.aspect / want.aspect - 1.;
        if off.abs() > 0.04 {
            note += &format!(
                ". The model is {} too {} for its height",
                percent(off),
                if off > 0. { "wide" } else { "narrow" }
            );
        }
        // Widths by height tell which mass is off.
        const BANDS: usize = 6;
        let mut bands: Vec<(f32, String)> = vec![];
        for b in 0..BANDS {
            let rows = b * SIDE / BANDS..(b + 1) * SIDE / BANDS;
            let sum =
                |o: &Outline| rows.clone().map(|r| o.span(r)).sum::<f32>() / rows.len() as f32;
            let (a, m) = (sum(&want), sum(&have));
            if (a - m).abs() > 0.035 {
                let place = [
                    "top",
                    "upper",
                    "upper middle",
                    "lower middle",
                    "lower",
                    "bottom",
                ][b];
                bands.push((
                    (a - m).abs(),
                    format!("{place} sixth {:.2} of the height wide, picture {a:.2}", m),
                ));
            }
        }
        bands.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (_, t) in bands.into_iter().take(3) {
            note += &format!(". {t}");
        }
        let view = shot(pose);
        let px = view.pixels(scene, &items, (w, h))?;
        let (_, colors) = color_gap(&picture, mask, frame, &px, w, &points, &view);
        for c in colors.into_iter().take(3) {
            note += &format!(". {c}");
        }
        lines = Some((want, have, px, frame));
    } else {
        note +=
            "No clear subject in the picture, use a plain background or alpha for a measured match";
    }
    let mut sheet = Sheet::new(if lines.is_some() { 3 * w } else { 2 * w }, h);
    // The picture in the same size as the model.
    let (pw, ph) = (picture.width as f32, picture.height as f32);
    let frame = lines
        .as_ref()
        .map_or([0., 0., pw, ph], |l| l.3.map(|v| v as f32));
    let model = lines.as_ref().and_then(|_| {
        let view = shot(pose);
        let all = points.iter().flat_map(|p| &p.0);
        all.filter_map(|p| view.place(*p, (w, h)))
            .fold(None, |a: Option<(Vec2, Vec2)>, p| {
                Some(a.map_or((p, p), |a| (a.0.min(p), a.1.max(p))))
            })
    });
    let (scale, from, to) = match model {
        Some((a, b)) => (
            (frame[3] - frame[1]) / (b.y - a.y),
            vec2((frame[0] + frame[2]) * 0.5, (frame[1] + frame[3]) * 0.5),
            (a + b) * 0.5,
        ),
        None => (
            pw.max(ph) / w as f32,
            vec2(pw, ph) * 0.5,
            Vec2::splat(w as f32 * 0.5),
        ),
    };
    for y in 0..h {
        for x in 0..w {
            let p = from + (vec2(x as f32, y as f32) - to) * scale;
            if p.x >= 0. && p.y >= 0. && p.x < pw && p.y < ph {
                sheet.px[y * sheet.w + x] = average(&picture, p, scale);
            }
        }
    }
    match lines {
        Some((want, have, px, _)) => {
            sheet.paste(w, 0, w, &px);
            for y in 0..h {
                for x in 0..w {
                    let cell = |v: usize, n: usize, side: usize| {
                        let c = (v as f32 + 0.5 - w as f32 * 0.5) * SIDE as f32 / (0.86 * w as f32);
                        let c = c + n as f32 * 0.5;
                        (c >= 0. && c < side as f32).then_some(c as usize)
                    };
                    let hit = cell(x, WIDE, WIDE)
                        .zip(cell(y, SIDE, SIDE))
                        .map(|(cx, cy)| cy * WIDE + cx);
                    let (a, b) = hit.map_or((false, false), |i| (want.cells[i], have.cells[i]));
                    sheet.px[y * sheet.w + 2 * w + x] = match (a, b) {
                        (true, true) => 0x8A8F9C,
                        (true, false) => 0xE5484D,
                        (false, true) => 0x3E8BFF,
                        _ => 0x202331,
                    };
                }
            }
            sheet.text(
                2. * w as f32 + 8.,
                6.,
                14.,
                0xFFFFFF,
                "red: missing  blue: too much",
            );
        }
        None => {
            let px = shot(pose).pixels(scene, &items, (w, h))?;
            sheet.paste(w, 0, w, &px);
        }
    }
    sheet.text(8., 6., 14., 0xFFFFFF, "reference");
    sheet.text(w as f32 + 8., 6., 14., 0xFFFFFF, "model");
    Ok((sheet.png()?, note))
}
fn average(p: &Picture, at: Vec2, size: f32) -> u32 {
    let r = ((size * 0.5) as usize).min(12);
    let (x, y) = (at.x as usize, at.y as usize);
    let step = (r / 3).max(1);
    let mut sum = [0u32; 3];
    let mut n = 0;
    for y in (y.saturating_sub(r)..=(y + r).min(p.height - 1)).step_by(step) {
        for x in (x.saturating_sub(r)..=(x + r).min(p.width - 1)).step_by(step) {
            let i = 3 * (y * p.width + x);
            for c in 0..3 {
                sum[c] += u32::from(p.rgb[i + c]);
            }
            n += 1;
        }
    }
    let [r, g, b] = sum.map(|s| (s / n.max(1)) as u8);
    crate::media::pack_rgb(r, g, b)
}

/// Mean color difference and the zones that differ most.
fn color_gap(
    picture: &Picture,
    mask: &[bool],
    frame: [usize; 4],
    px: &[u32],
    w: usize,
    points: &[(Vec<Vec3>, &[u32])],
    shot: &Shot,
) -> (f32, Vec<String>) {
    let h = px.len() / w;
    let Some((lo, hi)) = points
        .iter()
        .flat_map(|p| &p.0)
        .filter_map(|p| shot.place(*p, (w, h)))
        .fold(None, |a: Option<(Vec2, Vec2)>, p| {
            Some(a.map_or((p, p), |a| (a.0.min(p), a.1.max(p))))
        })
    else {
        return (1., vec![]);
    };
    let Some(have) = Outline::model(points, shot) else {
        return (1., vec![]);
    };
    const N: usize = 3;
    let mut a = [[0f32; 4]; N * N];
    let mut b = [[0f32; 4]; N * N];
    for i in 0..60 * 60 {
        let (u, v) = (((i % 60) as f32 + 0.5) / 60., ((i / 60) as f32 + 0.5) / 60.);
        let zone = (v * N as f32) as usize * N + (u * N as f32) as usize;
        let x = frame[0] as f32 + u * (frame[2] - frame[0]) as f32;
        let y = frame[1] as f32 + v * (frame[3] - frame[1]) as f32;
        let k = y as usize * picture.width + x as usize;
        if mask[k] {
            for c in 0..3 {
                a[zone][c] += f32::from(picture.rgb[3 * k + c]);
            }
            a[zone][3] += 1.;
        }
        let half = 0.5 * have.aspect * SIDE as f32;
        let cx = WIDE as f32 * 0.5 + (2. * u - 1.) * half;
        let cell = (v * SIDE as f32) as usize * WIDE + (cx.max(0.) as usize).min(WIDE - 1);
        if have.cells[cell] {
            let p = lo + (hi - lo) * vec2(u, v);
            let p = p.clamp(Vec2::ZERO, vec2(w as f32 - 1., h as f32 - 1.));
            let c = crate::media::unpack_rgb(px[p.y as usize * w + p.x as usize]);
            for (s, c) in b[zone].iter_mut().zip(c) {
                *s += f32::from(c);
            }
            b[zone][3] += 1.;
        }
    }
    let names = [
        "top left",
        "top",
        "top right",
        "left",
        "middle",
        "right",
        "bottom left",
        "bottom",
        "bottom right",
    ];
    let mut total = 0.;
    let mut count = 0.;
    let mut far: Vec<(f32, String)> = vec![];
    for i in 0..N * N {
        if a[i][3] < 40. || b[i][3] < 40. {
            continue;
        }
        let mean = |v: [f32; 4]| Vec3::new(v[0], v[1], v[2]) / v[3];
        let (p, m) = (mean(a[i]), mean(b[i]));
        let d = (p - m).length() / 441.7;
        total += d;
        count += 1.;
        if d > 0.16 {
            let hex = |c: Vec3| format!("{:02X}{:02X}{:02X}", c.x as u8, c.y as u8, c.z as u8);
            far.push((d, format!("{} is {}, picture {}", names[i], hex(m), hex(p))));
        }
    }
    far.sort_by(|a, b| b.0.total_cmp(&a.0));
    (
        if count > 0. { total / count } else { 1. },
        far.into_iter().map(|f| f.1).collect(),
    )
}

/// Several cameras on one sheet, path traced where that is built in.
fn spread(
    scene: &Scene,
    dir: &Path,
    shots: &[(Shot, String)],
    columns: usize,
) -> Res<(Vec<u8>, String)> {
    let (w, h, gap) = (620usize, 560usize, 4usize);
    let all: Vec<Shot> = shots.iter().map(|s| s.0).collect();
    let (tiles, note) = match auger::album(scene, dir, &all, (w, h)) {
        Ok(done) => done,
        Err(e) => {
            crate::operation::checkpoint().map_err(|_| e)?;
            let items = scene.display(0.)?;
            let timed = scene.fx_frame(0., None)?;
            let draw = |s: &Shot| s.pixels(timed.as_ref(), &items, (w, h));
            let tiles = all.iter().map(draw).collect::<Res<Vec<_>>>()?;
            (tiles, format!("{} views", all.len()))
        }
    };
    let columns = columns.min(tiles.len());
    let rows = tiles.len().div_ceil(columns);
    let mut sheet = Sheet::new(columns * (w + gap) - gap, rows * (h + gap) - gap);
    for (i, (tile, (_, name))) in tiles.iter().zip(shots).enumerate() {
        let (x, y) = (i % columns * (w + gap), i / columns * (h + gap));
        sheet.paste(x, y, w, tile);
        sheet.text(x as f32 + 8., y as f32 + 6., 15., 0xFFFFFF, name);
    }
    Ok((sheet.png()?, note))
}
/// One free camera, path traced where that is built in.
pub(crate) fn aimed(scene: &Scene, dir: &Path, shot: Shot, (w, h): (usize, usize)) -> Res<Vec<u8>> {
    let ahead = shot.eye.is_finite() && shot.eye.distance(shot.target) > 1e-5;
    let upright = (shot.target - shot.eye).truncate().length() > 1e-5;
    // The other renderer names what is wrong with a view it cannot show.
    if ahead
        && upright
        && (5.0..=140.).contains(&shot.fov)
        && let Ok((mut tiles, _)) = auger::album(scene, dir, &[shot], (w, h))
    {
        return encode_png(tiles.remove(0), w as u32, h as u32);
    }
    crate::operation::checkpoint()?;
    let Shot { eye, target, fov } = shot;
    render_camera(
        scene,
        0.,
        w as u32,
        h as u32,
        eye.to_array(),
        target.to_array(),
        fov,
    )
}
/// Up to 200000 corners of the triangles, enough for a tight frame.
fn corners<'a>(items: impl IntoIterator<Item = &'a Draw> + Clone) -> Vec<Vec3> {
    let all: usize = (items.clone().into_iter())
        .map(|d| d.mesh.positions.len())
        .sum();
    let step = all.div_ceil(200_000).max(1);
    let world = |d: &'a Draw| {
        let p = d.mesh.positions.iter().step_by(step);
        p.map(|p| d.matrix.transform_point3((*p).into()))
    };
    items.into_iter().flat_map(world).collect()
}
/// Views of the whole model by name.
fn whole(points: &[Vec3], name: &str, az: f32, el: f32) -> (Shot, String) {
    let shot = Shot::tight(points, direction(az, el), 620. / 560., 1.07);
    (shot, name.into())
}
/// Close-ups of the places with the most to see, away from each other.
fn busy(scene: &Scene, items: &[Draw], count: usize) -> Res<Vec<(Shot, String)>> {
    let (lo, hi) = hull(items).ok_or("nothing to look at")?;
    let size = (hi - lo).length();
    let reach = 0.2 * size;
    let names: Vec<String> = scene.object_names().map(|n| n.to_string()).collect();
    let mut alike: std::collections::HashMap<usize, f32> = Default::default();
    for d in items {
        *alike.entry(d.mesh.indices.len()).or_default() += 1.;
    }
    // Hundreds of equal tiles say less than one face or one lock.
    let parts: Vec<(usize, Vec3, f32)> = (items.iter().enumerate())
        .filter_map(|(i, d)| {
            let (a, b) = d.world_bounds()?;
            let own = (b - a).length();
            let rare = alike[&d.mesh.indices.len()].powf(-0.7);
            (own < 0.45 * size).then_some((i, (a + b) * 0.5, rare))
        })
        .collect();
    let step = parts.len().div_ceil(300).max(1);
    let parts: Vec<_> = parts.into_iter().step_by(step).collect();
    let tree = crate::rays::Tree::new(items)?;
    let looks: Vec<Vec3> = (LOOKS[..8].iter())
        .map(|&(az, el)| direction(az, el))
        .collect();
    let seen: Vec<Vec<bool>> = parts
        .par_iter()
        .map(|&(i, c, _)| {
            let open = |d: &Vec3| {
                // From outside, the part itself comes first.
                (tree.cast(items, c + *d * 2. * size, -*d, 4. * size))
                    .is_some_and(|h| h.object == i || h.distance > 1.99 * size - 0.02 * size)
            };
            looks.iter().map(open).collect()
        })
        .collect();
    let mut found: Vec<(f32, Vec3, usize, String)> = vec![];
    for (j, &(i, c, _)) in parts.iter().enumerate() {
        for k in 0..looks.len() {
            if !seen[j][k] {
                continue;
            }
            let near = |p: &(usize, Vec3, f32)| (1. - p.1.distance(c) / reach).max(0.) * p.2;
            let sum: f32 = (parts.iter().zip(&seen))
                .filter(|(_, s)| s[k])
                .map(|(p, _)| near(p))
                .sum();
            let name = names.get(i).filter(|_| names.len() == items.len());
            let score = sum * (1. - 0.05 * k as f32);
            found.push((score, c, k, name.cloned().unwrap_or_default()));
        }
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut taken: Vec<(Vec3, usize, String)> = vec![];
    for (_, c, k, name) in found {
        if taken.len() == count {
            break;
        }
        if taken.iter().all(|t| t.0.distance(c) > 1.3 * reach) {
            taken.push((c, k, name));
        }
    }
    let mid = (lo + hi) * 0.5;
    while taken.len() < count {
        // One smooth body: look at its upper half and its foot.
        let up = [0.28, -0.28, 0.][taken.len() % 3] * (hi.z - lo.z);
        taken.push((
            mid + Vec3::Z * up,
            [0, 5, 3][taken.len() % 3],
            String::new(),
        ));
    }
    let r = Vec3::splat(0.4 * reach);
    Ok((taken.into_iter())
        .map(|(c, k, name)| {
            let shot = Shot::fit(c - r, c + r, looks[k], 620. / 560., 1.);
            (shot, format!("close-up {name}"))
        })
        .collect())
}
/// Front, back and two close-ups: what a buyer looks at.
pub(crate) fn photos(scene: &Scene, dir: &Path) -> Res<(Vec<u8>, String)> {
    let items = scene.display(0.)?;
    let points = corners(&items);
    if points.is_empty() {
        return Err("photo needs geometry".into());
    }
    let mut shots = vec![
        whole(&points, "front", 32., 18.),
        whole(&points, "back", -145., 24.),
    ];
    shots.extend(busy(scene, &items, 2)?);
    spread(scene, dir, &shots, 2)
}
/// Close-ups of named parts, each from its open side: `eye*,buckle,boot.l`.
pub(crate) fn near(scene: &Scene, dir: &Path, spec: &str) -> Res<(Vec<u8>, String)> {
    let names: Vec<&str> = spec.split(',').filter(|n| !n.is_empty()).collect();
    if !(1..=6).contains(&names.len()) {
        return Err("near:PART,PART.. shows 1 to 6 parts or groups".into());
    }
    let items = scene.display(0.)?;
    let ids: Vec<String> = scene.object_names().map(|n| n.to_string()).collect();
    let tree = crate::rays::Tree::new(&items)?;
    let mut shots = vec![];
    for name in names {
        let still = scene.selected(name)?;
        let own: Vec<bool> = (ids.iter())
            .map(|id| ids.len() == items.len() && still.iter().any(|s| s.0 == *id))
            .collect();
        let posed: Vec<&Draw> = (own.iter().zip(&items))
            .filter(|(own, _)| **own)
            .map(|p| p.1)
            .collect();
        let posed = if posed.is_empty() {
            still.iter().map(|s| &s.1).collect()
        } else {
            posed
        };
        if posed.is_empty() {
            return Err(format!("{name} has no geometry"));
        }
        let points = corners(posed.iter().copied());
        // The side that shows most of it. A pair of eyes has the head between
        // them, and a hinge sits behind its door.
        let some = points.len().div_ceil(160).max(1);
        let shown = |i: usize| {
            let (az, el) = LOOKS[i];
            let shot = Shot::tight(&points, direction(az, el), 620. / 560., 1.3);
            let open = |p: &&Vec3| {
                let way = **p - shot.eye;
                let far = way.length();
                (tree.cast(&items, shot.eye, way / far, 1.02 * far)).is_none_or(|h| {
                    own.get(h.object).is_some_and(|o| *o) || h.distance > 0.995 * far
                })
            };
            let seen = points.iter().step_by(some).filter(open).count();
            seen as f32 * (1. - 0.02 * i as f32)
        };
        let best = (0..LOOKS.len())
            .max_by(|a, b| shown(*a).total_cmp(&shown(*b)))
            .unwrap_or(0);
        let dir = direction(LOOKS[best].0, LOOKS[best].1);
        shots.push((
            Shot::tight(&points, dir, 620. / 560., 1.3),
            name.to_string(),
        ));
    }
    let columns = if shots.len() > 4 { 3 } else { 2 };
    spread(scene, dir, &shots, columns)
}

/// Everything a last look needs: all sides, three close-ups and the list of
/// open mistakes.
pub(crate) fn last_look(scene: &Scene, dir: &Path) -> Res<(Vec<u8>, String)> {
    let items = scene.display(0.)?;
    let (lo, hi) = hull(&items).ok_or("final needs geometry")?;
    let points = corners(&items);
    let mut shots = vec![
        whole(&points, "front", 32., 18.),
        whole(&points, "back", -145., 24.),
        whole(&points, "side", -90., 6.),
    ];
    shots.extend(busy(scene, &items, 3)?);
    let (png, seen) = spread(scene, dir, &shots, 3)?;
    let size = hi - lo;
    let mut note = format!(
        "{} size={:.3} {:.3} {:.3} m, {seen}",
        scene.stats(),
        size.x,
        size.y,
        size.z
    );
    if let Ok(found) = scene.mistakes() {
        note += &format!("\n{}", critic::report(&found, items.len(), 5));
    }
    Ok((png, note))
}

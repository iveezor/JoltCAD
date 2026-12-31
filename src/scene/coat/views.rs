//! Pictures as paint. `viewkit` writes one sheet with the model from every
//! side for an image generator, `viewpaint` lays the painted sheet, or one
//! picture from any side, back onto the surface and closes what nobody saw.
use super::area::{self, Area, flip};
use super::canvas::Spot;
use super::noise::{Cells, smooth};
use super::*;
use crate::scene::intake::image::{self, Picture};
use crate::view::marks::{self, Shot};
use crate::{
    delivery,
    rays::{Contact, Tree},
};
use glam::{Vec2, vec2};

const SIX: [(&str, f32, f32); 6] = [
    ("front", 0., 6.),
    ("left side", 90., 6.),
    ("back", 180., 6.),
    ("right side", 270., 6.),
    ("top", 0., 80.),
    ("below", 0., -80.),
];
const BACK: u32 = 0x7F8083;
const FOV: f32 = 12.;

/// Cameras of a sheet at one common scale, with columns and rows.
fn cameras(items: &[Draw], count: usize) -> Res<(Vec<Shot>, usize, usize)> {
    let (lo, hi) = items
        .iter()
        .filter_map(Draw::world_bounds)
        .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
        .ok_or("nothing to look at")?;
    let mut all: Vec<Shot> = SIX[..count]
        .iter()
        .map(|&(_, az, el)| Shot::lens(lo, hi, marks::direction(az, el), 1., 1.08, FOV))
        .collect();
    let far = all
        .iter()
        .map(|s| s.eye.distance(s.target))
        .fold(0., f32::max);
    for s in &mut all {
        s.eye = s.target + (s.eye - s.target).normalize() * far;
    }
    Ok((all, count / 2, 2))
}

/// Distance to the model at every pixel of a view, infinite beside it.
struct Depth {
    side: usize,
    far: Vec<f32>,
    /// Pixels to the nearest outline or fold, where paint of one part could
    /// land on another.
    safe: Vec<f32>,
}
impl Depth {
    fn new(shot: &Shot, items: &[Draw], tree: &Tree, side: usize) -> (Self, Vec<Option<Contact>>) {
        let dir = (shot.eye - shot.target).normalize();
        let right = Vec3::Z.cross(dir).normalize_or(Vec3::X);
        let up = dir.cross(right);
        let t = (shot.fov * 0.5).to_radians().tan();
        let hits: Vec<Option<Contact>> = (0..side * side)
            .into_par_iter()
            .map(|i| {
                let x = ((i % side) as f32 + 0.5) / side as f32 * 2. - 1.;
                let y = 1. - ((i / side) as f32 + 0.5) / side as f32 * 2.;
                let d = (right * x * t + up * y * t - dir).normalize();
                tree.cast(items, shot.eye, d, f32::INFINITY)
            })
            .collect();
        let far: Vec<f32> = hits
            .iter()
            .map(|h| h.as_ref().map_or(f32::INFINITY, |h| h.distance))
            .collect();
        let pixel = 2. * t * shot.eye.distance(shot.target) / side as f32;
        let mut safe = vec![1e3f32; side * side];
        for y in 0..side {
            for x in 0..side {
                let i = y * side + x;
                let mut near = |j: usize| {
                    let (a, b) = (far[i], far[j]);
                    if a.is_finite() != b.is_finite() || (a - b).abs() > 6. * pixel {
                        safe[i] = 0.;
                        safe[j] = 0.;
                    }
                };
                if x + 1 < side {
                    near(i + 1);
                }
                if y + 1 < side {
                    near(i + side);
                }
            }
        }
        // Two sweeps spread the distance.
        for turn in 0..2 {
            for k in 0..side * side {
                let i = if turn == 0 { k } else { side * side - 1 - k };
                let (x, y) = ((i % side) as isize, (i / side) as isize);
                let s = if turn == 0 { -1 } else { 1 };
                for (dx, dy, l) in [(s, 0, 1.), (0, s, 1.), (s, s, 1.414), (-s, s, 1.414)] {
                    let (u, v) = (x + dx, y + dy);
                    if u >= 0 && v >= 0 && u < side as isize && v < side as isize {
                        safe[i] = safe[i].min(safe[v as usize * side + u as usize] + l);
                    }
                }
            }
        }
        (Self { side, far, safe }, hits)
    }
    fn mask(&self) -> Vec<bool> {
        self.far.iter().map(|d| d.is_finite()).collect()
    }
}
type Frame = [f32; 4];
fn frame(mask: &[bool], w: usize) -> Option<Frame> {
    let mut b = [f32::INFINITY, f32::INFINITY, 0., 0.];
    for (i, _) in mask.iter().enumerate().filter(|m| *m.1) {
        let (x, y) = ((i % w) as f32, (i / w) as f32);
        b = [b[0].min(x), b[1].min(y), b[2].max(x + 1.), b[3].max(y + 1.)];
    }
    b[0].is_finite().then_some(b)
}

pub(super) fn write(s: &Scene, fields: &[&str], dir: &Path) -> Res<String> {
    let ["viewkit", selector, folder, rest @ ..] = fields else {
        return Err("viewkit S NEW_FOLDER [views=6|4] [tile=512]".into());
    };
    if !delivery::safe(folder) {
        return Err("viewkit needs a new folder name (ASCII letters, digits, . _ -)".into());
    }
    let mut o = crate::parse::Options::parse(rest, &["views", "tile"])?;
    let count = views(&mut o)?.unwrap_or(6);
    let tile = o.count("tile", 256, 1024)?.unwrap_or(512);
    let items: Vec<Draw> = s.selected(selector)?.into_iter().map(|d| d.1).collect();
    let (shots, cols, rows) = cameras(&items, count)?;
    let tree = Tree::new(&items)?;
    let (w, h) = (cols * tile, rows * tile);
    let mut now = vec![BACK; w * h];
    let mut guide = vec![BACK; w * h];
    let back = Vec3::from([BACK >> 16, BACK >> 8, BACK].map(|c| (c & 255) as f32));
    for (k, shot) in shots.iter().enumerate() {
        // Pure surface color with just enough shade to read the shape.
        let (depth, hits) = Depth::new(shot, &items, &tree, 2 * tile);
        let color = |i: usize| {
            let Some(h) = &hits[i] else {
                return (back, back);
            };
            let d = &items[h.object];
            let to = (shot.eye - shot.target).normalize();
            let shade = 0.62 + 0.38 * h.normal.dot(to).abs();
            let c = crate::atlas::albedo(d, h.face, h.weights) * shade;
            let line = 235. * smooth(1., 4., depth.safe[i]) * (0.4 + 0.6 * h.normal.dot(to).abs());
            (
                Vec3::from(crate::atlas::srgb(c).map(f32::from)),
                Vec3::splat(line),
            )
        };
        let (x0, y0) = (k % cols * tile, k / cols * tile);
        for i in 0..tile * tile {
            let (x, y) = (i % tile, i / tile);
            let four = [(0, 0), (1, 0), (0, 1), (1, 1)]
                .map(|(a, b)| color((2 * y + b) * 2 * tile + 2 * x + a));
            let pack = |c: Vec3| {
                let [r, g, b] = (c * 0.25).to_array().map(|v| v.round() as u32);
                r << 16 | g << 8 | b
            };
            let at = (y0 + y) * w + x0 + x;
            now[at] = pack(four.iter().map(|c| c.0).sum());
            guide[at] = pack(four.iter().map(|c| c.1).sum());
        }
    }
    let names: Vec<&str> = SIX[..count].iter().map(|v| v.0).collect();
    let prompt = format!(
        "Edit views.png. It shows one 3D model from {count} sides in {cols} columns and {rows} rows: {}. \
Paint the finished surface of the model: materials, colors, patterns and small details of [SUBJECT AND STYLE]. \
Keep the picture size {w}x{h}, every outline, position, pose and scale and the plain gray background exactly as they are. \
All views show the same object, so colors and patterns must agree between them. \
Even, flat light without cast shadows, highlights, outlines, text or labels. guide.png shows the outlines.\n",
        names.join(", ")
    );
    delivery::bundle(&dir.join(folder), |out| {
        let png = |px: &[u32]| crate::media::encode_u32_png(w as u32, h as u32, px, false);
        out.put("views.png", &png(&now)?)?;
        out.put("guide.png", &png(&guide)?)?;
        out.put("prompt.txt", prompt.as_bytes())?;
        Ok(format!(
            "{folder}: views.png {w}x{h} ({}), guide.png, prompt.txt. Paint views.png, save it next to the document, then viewpaint {selector} PAINTED.png views={count}",
            names.join(", ")
        ))
    })
}
fn views(o: &mut crate::parse::Options) -> Res<Option<usize>> {
    match o.take("views") {
        None => Ok(None),
        Some("4") => Ok(Some(4)),
        Some("6") => Ok(Some(6)),
        _ => Err("views is 4 or 6".into()),
    }
}

/// One side of the model with the picture that belongs to it.
struct Side {
    shot: Shot,
    depth: Depth,
    picture: Picture,
    /// Where a place of the view lies in the picture.
    zoom: Vec2,
    shift: Vec2,
    /// Paints the other half, see `Area::mirror`.
    flipped: Option<(usize, f32)>,
    tolerance: f32,
    agree: f32,
}
impl Side {
    /// Weight and linear color at a place of the surface.
    fn color(&self, p: Vec3, n: Vec3) -> Option<(f32, Vec3)> {
        let (p, n) = match self.flipped {
            Some(m) => {
                let mut n = n;
                n[m.0] = -n[m.0];
                (flip(p, m), n)
            }
            None => (p, n),
        };
        let to = self.shot.eye - p;
        let far = to.length();
        let facing = n.dot(to / far);
        if facing < 0.12 {
            return None;
        }
        let side = self.depth.side;
        let at = self.shot.place(p, (side, side))?;
        if at.min_element() < 0. || at.max_element() >= side as f32 {
            return None;
        }
        let i = at.y as usize * side + at.x as usize;
        if far > self.depth.far[i] + self.tolerance / facing.max(0.25) {
            return None;
        }
        let safe = smooth(0.8, 5., self.depth.safe[i]);
        let c = sample(&self.picture, at * self.zoom + self.shift)?;
        let w = smooth(0.12, 0.9, facing).powi(2) * (0.02 + safe);
        Some((w, c))
    }
}
fn sample(p: &Picture, at: Vec2) -> Option<Vec3> {
    let at = at - 0.5;
    if at.x < -0.5 || at.y < -0.5 || at.x > p.width as f32 - 0.5 || at.y > p.height as f32 - 0.5 {
        return None;
    }
    let (f, i) = (at - at.floor(), at.floor());
    let px = |x: f32, y: f32| {
        let x = (x.max(0.) as usize).min(p.width - 1);
        let y = (y.max(0.) as usize).min(p.height - 1);
        let i = (y * p.width + x) * 3;
        Vec3::from([0, 1, 2].map(|c| crate::media::srgb_to_linear_u8(p.rgb[i + c])))
    };
    let a = px(i.x, i.y).lerp(px(i.x + 1., i.y), f.x);
    let b = px(i.x, i.y + 1.).lerp(px(i.x + 1., i.y + 1.), f.x);
    Some(a.lerp(b, f.y))
}
fn crop(p: &Picture, [x0, y0, x1, y1]: [usize; 4]) -> Picture {
    let rows = |data: &[u8], c: usize| -> Vec<u8> {
        (y0..y1)
            .flat_map(|y| &data[(y * p.width + x0) * c..(y * p.width + x1) * c])
            .copied()
            .collect()
    };
    Picture {
        width: x1 - x0,
        height: y1 - y0,
        rgb: rows(&p.rgb, 3),
        alpha: if p.alpha.is_empty() {
            vec![]
        } else {
            rows(&p.alpha, 1)
        },
    }
}
/// Lay the outline of the view over the outline in the picture. Returns zoom,
/// shift and the agreement of the two.
fn align(depth: &Depth, picture: &Picture, free: bool) -> (Vec2, Vec2, f32) {
    let side = depth.side as f32;
    let size = vec2(picture.width as f32, picture.height as f32);
    let plain = (size / side, Vec2::ZERO);
    let want = depth.mask();
    let Some(have) = marks::subject(picture) else {
        return (plain.0, plain.1, 0.);
    };
    let score = |(zoom, shift): (Vec2, Vec2)| {
        let (mut both, mut any) = (0u32, 0u32);
        for i in (0..want.len()).step_by(3) {
            let at = vec2((i % depth.side) as f32 + 0.5, (i / depth.side) as f32 + 0.5);
            let q = at * zoom + shift;
            let hit = q.min_element() >= 0.
                && q.x < size.x
                && q.y < size.y
                && have[q.y as usize * picture.width + q.x as usize];
            both += u32::from(hit && want[i]);
            any += u32::from(hit || want[i]);
        }
        both as f32 / any.max(1) as f32
    };
    let (Some(a), Some(b)) = (frame(&want, depth.side), frame(&have, picture.width)) else {
        return (plain.0, plain.1, 0.);
    };
    let ends = |f: Frame| (vec2(f[0], f[1]), vec2(f[2], f[3]));
    let ((a0, a1), (b0, b1)) = (ends(a), ends(b));
    let zoom = (b1 - b0) / (a1 - a0);
    let fitted = (zoom, b0 - a0 * zoom);
    let mut best = (score(plain), plain);
    // A generator moves things a little, never far.
    let near = zoom / plain.0;
    if free || near.min_element() > 0.8 && near.max_element() < 1.25 {
        let even = Vec2::splat(zoom.y);
        let middle = (even, (b0 + b1) * 0.5 - (a0 + a1) * 0.5 * even);
        for f in [fitted, middle] {
            let s = score(f);
            if s > best.0 + 0.002 {
                best = (s, f);
            }
        }
        let mut step = 0.01 * size.max_element();
        while step > 0.3 {
            let (zoom, shift) = best.1;
            let grow = step / side;
            let c = Vec2::splat(side * 0.5);
            let tries = [
                (zoom, shift + vec2(step, 0.)),
                (zoom, shift - vec2(step, 0.)),
                (zoom, shift + vec2(0., step)),
                (zoom, shift - vec2(0., step)),
                (zoom + grow, shift - c * grow),
                (zoom - grow, shift + c * grow),
            ];
            let next = tries
                .into_par_iter()
                .map(|t| (score(t), t))
                .max_by(|a, b| a.0.total_cmp(&b.0))
                .unwrap();
            if next.0 > best.0 + 1e-4 {
                best = next;
            } else {
                step *= 0.5;
            }
        }
    }
    (best.1.0, best.1.1, best.0)
}

/// Brings the sides to one exposure where they meet: a factor per side.
fn even_out(sides: &[Side], spots: &[Spot]) -> Vec<Vec3> {
    let n = sides.len();
    let log = |c: Vec3| (c + 0.02).map(f32::ln);
    let sums = spots
        .par_iter()
        .step_by(11)
        .fold(
            || vec![(Vec3::ZERO, 0f32); n * n],
            |mut sums, t| {
                let seen: Vec<_> = sides
                    .iter()
                    .enumerate()
                    .filter_map(|(k, s)| s.color(t.p, t.n).map(|(w, c)| (k, w, log(c))))
                    .filter(|s| s.1 > 0.05)
                    .collect();
                for (i, a) in seen.iter().enumerate() {
                    for b in &seen[i + 1..] {
                        let w = a.1 * b.1;
                        let d = (b.2 - a.2).clamp_length_max(0.8);
                        sums[a.0 * n + b.0].0 += d * w;
                        sums[a.0 * n + b.0].1 += w;
                    }
                }
                sums
            },
        )
        .reduce(
            || vec![(Vec3::ZERO, 0.); n * n],
            |a, b| {
                a.iter()
                    .zip(b)
                    .map(|(a, b)| (a.0 + b.0, a.1 + b.1))
                    .collect()
            },
        );
    let total: f32 = sums.iter().map(|s| s.1).sum::<f32>().max(1e-6);
    let mut gain = vec![Vec3::ZERO; n];
    for _ in 0..60 {
        for k in 0..n {
            let (mut sum, mut w) = (Vec3::ZERO, 0.05);
            for j in 0..n {
                let (d, share) = if k < j {
                    (sums[k * n + j].0, sums[k * n + j].1)
                } else {
                    (-sums[j * n + k].0, sums[j * n + k].1)
                };
                if j != k {
                    sum += (d + gain[j] * share) / total;
                    w += share / total;
                }
            }
            gain[k] = (sum / w).clamp(Vec3::splat(-0.35), Vec3::splat(0.35));
        }
    }
    // Mostly brightness: hues that differ are meant to.
    gain.into_iter()
        .map(|g| (Vec3::splat(g.element_sum() / 3.).lerp(g, 0.25)).map(f32::exp))
        .collect()
}

/// Color for places nobody saw, from painted ones around them in space.
struct Fill(Vec<(f32, Lights)>);
/// Sum of colors and their weight for each cell.
type Lights = Cells<(Vec3, f32)>;
impl Fill {
    fn new(spots: &[Spot], paint: &[(Vec3, f32)], texel: f32, extent: f32) -> Self {
        let mut levels = vec![];
        let mut cell = 5. * texel;
        let mut now = Lights::default();
        for (t, (c, w)) in spots.iter().zip(paint).filter(|p| p.1.1 > 0.02) {
            let e = now.entry((t.p / cell).floor().as_ivec3()).or_default();
            *e = (e.0 + *c * *w, e.1 + w);
        }
        while cell < 2. * extent {
            let mut next = Lights::default();
            // Sums in a fixed order give the same picture every time.
            let mut order: Vec<_> = now.iter().collect();
            order.sort_unstable_by_key(|k| k.0.to_array());
            for (k, v) in order {
                let e = next.entry(*k >> 1).or_default();
                *e = (e.0 + v.0, e.1 + v.1);
            }
            levels.push((cell, std::mem::replace(&mut now, next)));
            cell *= 2.;
        }
        Self(levels)
    }
    fn at(&self, p: Vec3) -> Option<Vec3> {
        for (cell, map) in &self.0 {
            let q = p / cell;
            let i = q.floor().as_ivec3();
            let (mut sum, mut total) = (Vec3::ZERO, 0.);
            for z in -1..=1 {
                for y in -1..=1 {
                    for x in -1..=1 {
                        let k = i + glam::ivec3(x, y, z);
                        if let Some((c, w)) = map.get(&k) {
                            let d = q.distance(k.as_vec3() + 0.5) / 1.6;
                            let s = (1. - d * d).max(0.).powi(2) / w * w.min(4.);
                            sum += *c * s;
                            total += w * s;
                        }
                    }
                }
            }
            if total > 0.05 {
                return Some(sum / total);
            }
        }
        None
    }
}

/// Light and dark of the paint as height, measured across the surface.
fn raise(canvas: &mut Canvas, relief: f32) {
    let n = canvas.size as usize;
    let mut index = vec![u32::MAX; n * n];
    for (k, s) in canvas.spots.iter().enumerate() {
        index[s.px as usize] = k as u32;
    }
    let spots = &canvas.spots;
    let tone = |s: &Spot| crate::media::luma(s.color).max(0.).sqrt();
    let next: Vec<Vec3> = spots
        .par_iter()
        .map(|s| {
            let i = s.px as usize;
            let side = |j: Option<usize>| {
                let o = spots.get(index[j?] as usize)?;
                (o.item == s.item && o.n.dot(s.n) > 0.7).then_some(o)
            };
            let across = |a: Option<&Spot>, b: Option<&Spot>| {
                let (a, b) = (a.unwrap_or(s), b.unwrap_or(s));
                (b.p - a.p, tone(b) - tone(a))
            };
            let (x, y) = (i % n, i / n);
            let (u, du) = across(
                side((x > 0).then(|| i - 1)),
                side((x + 1 < n).then(|| i + 1)),
            );
            let (v, dv) = across(
                side((y > 0).then(|| i - n)),
                side((y + 1 < n).then(|| i + n)),
            );
            let z = u.cross(v);
            let area = z.length_squared();
            if area < 1e-24 {
                return s.bump;
            }
            // The slope whose steps along u and v give the measured change.
            let slope = (v.cross(z) * du + z.cross(u) * dv) / area;
            let g = slope * (3. * relief * canvas.texel);
            (s.bump - g.clamp_length_max(0.8)).normalize_or(s.bump)
        })
        .collect();
    canvas
        .spots
        .iter_mut()
        .zip(next)
        .for_each(|(s, b)| s.bump = b);
}

pub(super) fn paint(s: &mut Scene, fields: &[&str], dir: &Path) -> Res<String> {
    let ["viewpaint", selector, file, rest @ ..] = fields else {
        return Err("viewpaint S PICTURE.png [views=6|4] [view=auto|AZ,EL]".into());
    };
    let mut keys = vec!["views", "view", "res", "relief", "amount", "even", "fill"];
    keys.extend(area::AREA);
    let mut o = crate::parse::Options::parse(rest, &keys)?;
    let count = views(&mut o)?;
    let view = o.take("view");
    let relief = o.number("relief", 0., 1.)?.unwrap_or(0.);
    let amount = o.number("amount", 0., 1.)?.unwrap_or(1.);
    let even = o.toggle("even")?.unwrap_or(true);
    let closed = o.toggle("fill")?.unwrap_or(true);
    let res = o.count("res", 64, 4096)?;
    let picture = image::decode(&intake::load(dir, file)?)?;
    let mut canvas = Canvas::open(s, selector, res)?;
    let area = Area::read(&mut o, &canvas)?;
    let draws = canvas.draws();
    let tree = Tree::new(&draws)?;
    let (lo, hi) = canvas.bounds();
    let extent = (hi - lo).max_element();
    let mut told = vec![];
    let mut sides = vec![];
    let add = |shot: Shot, picture: Picture, free: bool, sides: &mut Vec<Side>| {
        let side = 768;
        let (depth, _) = Depth::new(&shot, &draws, &tree, side);
        let (zoom, shift, agree) = align(&depth, &picture, free);
        let far = shot.eye.distance(shot.target);
        let pixel = 2. * (shot.fov * 0.5).to_radians().tan() * far / side as f32;
        sides.push(Side {
            shot,
            depth,
            picture,
            zoom,
            shift,
            flipped: None,
            tolerance: 1.5 * pixel + 0.0015 * extent,
            agree,
        });
    };
    if let Some(view) = view {
        if count.is_some() {
            return Err("view= is for one picture, views= for a sheet from viewkit".into());
        }
        let angles = match view {
            "auto" => None,
            v => Some(crate::parse::split::<2>(v, "view")?),
        };
        let mask = marks::subject(&picture)
            .ok_or("no clear subject in the picture, use a plain background or alpha")?;
        let (shot, pose, agree) = marks::taken_from(s, &draws, &picture, &mask, angles)?;
        if agree < 0.55 {
            return Err(format!(
                "the outline in the picture matches the model by only {:.0}% from azimuth {:.0} elevation {:.0}. Check with preview=ref:{file}, fix the shape or give view=AZ,EL",
                agree * 100.,
                pose[0],
                pose[1]
            ));
        }
        told.push(format!("seen from {:.0},{:.0}", pose[0], pose[1]));
        add(shot, picture, true, &mut sides);
    } else {
        let (w, h) = (picture.width, picture.height);
        let count = count.unwrap_or(if w * 10 > h * 12 { 6 } else { 4 });
        let (shots, cols, rows) = cameras(&draws, count)?;
        let shape = w as f32 / h as f32 / (cols as f32 / rows as f32);
        if !(0.9..1.12).contains(&shape) {
            return Err(format!(
                "{file} is {w}x{h}, a sheet of {count} views is {cols} to {rows}. For one picture give view=auto or view=AZ,EL"
            ));
        }
        for (k, shot) in shots.into_iter().enumerate() {
            let cut = |i: usize, of: usize, n: usize| (i * n / of, (i + 1) * n / of);
            let (x0, x1) = cut(k % cols, cols, w);
            let (y0, y1) = cut(k / cols, rows, h);
            add(shot, crop(&picture, [x0, y0, x1, y1]), false, &mut sides);
        }
    }
    let agree: Vec<String> = sides
        .iter()
        .map(|s| format!("{:.0}", s.agree * 100.))
        .collect();
    told.push(format!("outlines agree {}%", agree.join(" ")));
    if let Some(m) = area.mirror {
        for k in 0..sides.len() {
            let a = &sides[k];
            let twin = Side {
                shot: a.shot,
                depth: Depth {
                    side: a.depth.side,
                    far: a.depth.far.clone(),
                    safe: a.depth.safe.clone(),
                },
                picture: crop(&a.picture, [0, 0, a.picture.width, a.picture.height]),
                flipped: Some(m),
                ..*a
            };
            sides.push(twin);
        }
    }
    crate::operation::checkpoint()?;
    let gain = if even && sides.len() > 1 {
        even_out(&sides, &canvas.spots)
    } else {
        vec![Vec3::ONE; sides.len()]
    };
    let paint: Vec<(Vec3, f32)> = canvas
        .spots
        .par_iter()
        .map(|t| {
            let mut seen = [(0f32, Vec3::ZERO); 12];
            let mut most = 0f32;
            for (k, side) in sides.iter().enumerate() {
                if let Some((w, c)) = side.color(t.p, t.n) {
                    seen[k] = (w, c * gain[k]);
                    most = most.max(w);
                }
            }
            // The best side wins, others only soften the change.
            let (mut sum, mut total) = (Vec3::ZERO, 0.);
            for (w, c) in seen {
                let w = w * smooth(0.35, 1., w / most.max(1e-9));
                sum += c * w;
                total += w;
            }
            (sum / total.max(1e-9), total)
        })
        .collect();
    let seen = paint.iter().filter(|p| p.1 > 0.02).count() as f32 / paint.len() as f32;
    if seen < 0.01 {
        return Err("the picture reaches no part of the surface".into());
    }
    told.push(format!("{:.0}% of the surface seen", seen * 100.));
    let fill = Fill::new(&canvas.spots, &paint, canvas.texel, extent);
    canvas.paint(|i, t| {
        let share = area.share(t) * amount;
        let (c, w) = paint[i];
        let k = smooth(0.004, 0.06, w);
        let rest = match closed && k < 1. {
            true => fill.at(t.p).unwrap_or(t.color),
            false => t.color,
        };
        let c = rest.lerp(c, k);
        t.color = t.color.lerp(c, share);
    })?;
    if relief > 0. {
        raise(&mut canvas, relief);
    }
    let maps = canvas.store(s, "views")?;
    Ok(format!("viewpaint {}, {maps}", told.join(", ")))
}

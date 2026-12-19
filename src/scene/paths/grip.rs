//! An unrolled helical strip on a homothetic oval taper. Profile creases and
//! recessed stitch holes constrain the same triangulation as the leather.
//! Thread centres use measured 3D distance along each turn, not angle.
use super::*;
use std::f32::consts::TAU;

struct Oval {
    radius: Vec2,
    taper: f32,
    length: f32,
    slant: f32,
    perimeter: f32,
    table: Vec<f32>,
    seam: f32,
    pitch: f32,
    profile: Vec<(f32, f32)>,
}
impl Oval {
    fn new(
        radius: Vec2,
        taper: f32,
        length: f32,
        seam: f32,
        pitch: f32,
        overlap: f32,
        roll: f32,
    ) -> Self {
        let mut table = vec![0.];
        let mut perimeter = 0.;
        let mut prev = radius * Vec2::from_angle(seam);
        for i in 1..=1024 {
            let p = radius * Vec2::from_angle(seam + TAU * i as f32 / 1024.);
            perimeter += prev.distance(p);
            table.push(perimeter);
            prev = p;
        }
        for d in &mut table {
            *d /= perimeter;
        }
        let slant = length.hypot((taper - 1.) * perimeter / TAU);
        let profile = vec![
            (0., roll * 0.25),
            (0.17 * overlap, roll * 0.91),
            (0.31 * overlap, roll),
            (0.52 * overlap, roll * 0.65),
            (overlap, 0.),
            (pitch - overlap * 0.17, 0.),
            (pitch, roll * 0.25),
        ];
        Self {
            radius,
            taper,
            length,
            slant,
            perimeter,
            table,
            seam,
            pitch,
            profile,
        }
    }
    fn phase(&self, u: f32, s: f32) -> f32 {
        (s - self.pitch
            * if u >= self.perimeter {
                0.
            } else {
                u / self.perimeter
            })
        .rem_euclid(self.pitch)
    }
    fn relief(&self, u: f32, s: f32) -> f32 {
        let t = self.phase(u, s);
        let i = self
            .profile
            .partition_point(|p| p.0 < t)
            .clamp(1, self.profile.len() - 1);
        let ((a, y), (b, z)) = (self.profile[i - 1], self.profile[i]);
        y + (z - y) * (t - a) / (b - a)
    }
    fn at(&self, uv: Vec2, depth: f32) -> (Vec3, Vec3) {
        let f = if uv.x >= self.perimeter {
            0.
        } else {
            uv.x / self.perimeter
        };
        let i = self
            .table
            .partition_point(|&u| u < f)
            .clamp(1, self.table.len() - 1);
        let t = (f - self.table[i - 1]) / (self.table[i] - self.table[i - 1]);
        let angle = self.seam + TAU * (i as f32 - 1. + t) / 1024.;
        let d = Vec2::from_angle(angle);
        let n = (d / self.radius).normalize();
        let u = uv.y / self.slant;
        let p =
            self.radius * d * (1. + (self.taper - 1.) * u) + n * (self.relief(uv.x, uv.y) - depth);
        let normal = n
            .extend(-(self.taper - 1.) * (self.radius * d).dot(n) / self.length)
            .normalize();
        (p.extend(u * self.length), normal)
    }
}

#[derive(Default)]
struct Strip {
    uv: Vec<Vec2>,
    depth: Vec<f32>,
    by_uv: HashMap<[u32; 2], usize>,
    creases: Vec<[usize; 2]>,
}
impl Strip {
    fn point(&mut self, p: Vec2, depth: f32) -> Res<usize> {
        if self.uv.len() >= MAX_FACES / 2 {
            return Err("wrap exceeds triangulation limit".into());
        }
        let key = p.to_array().map(|x| if x == 0. { 0 } else { x.to_bits() });
        if let Some(&i) = self.by_uv.get(&key) {
            if self.depth[i] != depth {
                return Err("overlapping needle holes".into());
            }
            return Ok(i);
        }
        let i = self.uv.len();
        self.uv.push(p);
        self.depth.push(depth);
        self.by_uv.insert(key, i);
        Ok(i)
    }
    fn hole(&mut self, oval: &Oval, center: Vec2, r: f32, depth: f32) -> Res<()> {
        let u_scale = (1. + (oval.taper - 1.) * center.y / oval.slant).recip();
        for (size, z) in [(r, 0.), (r * 0.54, depth)] {
            let mut ring = vec![];
            for i in 0..8 {
                let delta = Vec2::from_angle(TAU * i as f32 / 8.) * Vec2::new(u_scale, 1.) * size;
                let p = center + delta;
                if p.min_element() <= 0. || p.x >= oval.perimeter || p.y >= oval.slant {
                    return Err(
                        "needle hole meets an end or seam; reduce hole or increase stitch".into(),
                    );
                }
                ring.push(self.point(p, z)?);
            }
            for i in 0..ring.len() {
                self.creases.push([ring[i], ring[(i + 1) % ring.len()]]);
            }
        }
        Ok(())
    }
}
fn thread(b: &mut Builder, oval: &Oval, a: Vec2, c: Vec2, r: f32, depth: f32) -> Res<()> {
    let mut rows = vec![];
    let mut dist = 0.;
    let mut prev = None;
    let fractions = [0., 0.12, 0.35, 0.65, 0.88, 1.];
    let centers = fractions
        .iter()
        .map(|&t| {
            let (p, n) = oval.at(a.lerp(c, t), 0.);
            (
                p + n * if t == 0. || t == 1. {
                    -depth * 0.48
                } else {
                    r * 0.72
                },
                n,
            )
        })
        .collect::<Vec<_>>();
    for (i, &(p, n)) in centers.iter().enumerate() {
        let t = (centers[(i + 1).min(centers.len() - 1)].0 - centers[i.saturating_sub(1)].0)
            .normalize();
        let x = n
            .cross(t)
            .try_normalize()
            .ok_or("coincident stitch endpoints")?;
        let y = t.cross(x);
        if let Some(last) = prev {
            dist += p.distance(last);
        }
        prev = Some(p);
        let pts = (0..6)
            .map(|j| {
                let angle = TAU * j as f32 / 6.;
                p + (x * angle.cos() + y * angle.sin()) * r
            })
            .collect();
        rows.push(Ring::new(pts, dist));
    }
    b.tube(&rows, &[3], true)
}

pub(super) fn grip(spec: &Spec, q: Quality) -> Res<Built> {
    spec.check(&[
        "length",
        "width",
        "height",
        "taper",
        "pitch",
        "overlap",
        "roll",
        "stitch",
        "thread",
        "hole",
        "seam",
        "sides",
        "threadmat",
        "holemat",
        "edgemat",
    ])?;
    if !spec.args.is_empty() {
        return Err("gripwrap id [key=value ...]".into());
    }
    let o = &spec.opts;
    let length = o.number("length", 0.16, 1e-4, 1e4)?;
    let w = o.number("width", 0.035, 1e-4, 1e4)?;
    let h = o.number("height", 0.028, 1e-4, 1e4)?;
    let taper = o.number("taper", 0.83, 0.25, 4.)?;
    let seam = o.number("seam", 90., -360., 360.)?.to_radians();
    let pitch = o.number("pitch", 0.016, 1e-5, 1e4)?;
    let overlap = o.number("overlap", pitch * 0.18, pitch * 0.04, pitch * 0.48)?;
    let roll = o.number("roll", overlap * 0.21, 1e-7, overlap * 0.6)?;
    let stitch = o.number("stitch", 0.006, 0., 1e4)?;
    let r = o.number("thread", 0.00023, 1e-7, 1e3)?;
    let hole = o.number("hole", r * 1.65, 1e-7, 1e3)?;
    let minr = w.min(h) * taper.min(1.) * 0.5;
    if roll > minr * 0.4
        || w.max(h) > w.min(h) * 8.
        || pitch < length / 256.
        || (stitch > 0.
            && (hole < r || hole * 7. > stitch || hole > pitch * 0.08 || hole > minr * 0.2))
    {
        return Err("invalid wrap proportions, stitch spacing or over 256 turns".into());
    }
    let oval = Oval::new(
        Vec2::new(w, h) * 0.5,
        taper,
        length,
        seam,
        pitch,
        overlap,
        roll,
    );
    let turns = oval.slant / pitch;
    if !(0.5..=256.).contains(&turns) {
        return Err("need 0.5..256 complete or partial turns".into());
    }
    let sides = if o.contains_key("sides") {
        o.count("sides", 32, 12, 256)?
    } else {
        q.arc(w.max(h) * 0.5 * taper.max(1.), TAU, 20, 256)?
            .next_multiple_of(4)
    };
    if (turns.ceil() as usize + 2) * sides * 6 > MAX_FACES / 2 {
        return Err("reduce wrap turns or sides".into());
    }
    let mut strip = Strip::default();
    let mut b = Builder::new(spec.repeat()?);
    for i in 0..=sides {
        let u = oval.perimeter * i as f32 / sides as f32;
        let u = if i == sides { oval.perimeter } else { u };
        for z in [0., oval.slant] {
            strip.point(Vec2::new(u, z), 0.)?;
        }
    }
    // Clip each seam crease at both ends of the handle. The final angular
    // sample is evaluated as the first one of the next turn for exact welds.
    let eps = oval.slant * f32::EPSILON * 8.;
    for k in -1..=turns.ceil() as i32 {
        crate::operation::checkpoint()?;
        for &(phase, _) in &oval.profile[..oval.profile.len() - 1] {
            let start = k as f64 * pitch as f64 + phase as f64;
            let mut prev: Option<usize> = None;
            for i in 0..=sides {
                let f = i as f64 / sides as f64;
                let z = start + pitch as f64 * f;
                if z < -(eps as f64) && i != 0 {
                    continue;
                }
                if z > oval.slant as f64 + eps as f64 && i != sides {
                    continue;
                }
                let (frac, sval) = if z <= eps as f64 {
                    ((-start / pitch as f64).clamp(0., 1.), 0.)
                } else if z >= oval.slant as f64 - eps as f64 {
                    (
                        ((oval.slant as f64 - start) / pitch as f64).clamp(0., 1.),
                        oval.slant,
                    )
                } else {
                    (f, z as f32)
                };
                if start + pitch as f64 <= eps as f64 || start >= oval.slant as f64 - eps as f64 {
                    continue;
                }
                let near = (frac * sides as f64).round();
                let u = if (near - frac * sides as f64).abs() < 1e-5 {
                    if near == sides as f64 {
                        oval.perimeter
                    } else {
                        oval.perimeter * near as f32 / sides as f32
                    }
                } else {
                    (frac * oval.perimeter as f64) as f32
                };
                let index = strip.point(Vec2::new(u, sval), 0.)?;
                if let Some(last) = prev
                    && last != index
                {
                    let p = strip.uv[last];
                    if p.x != u && p.y != sval {
                        strip.creases.push([last, index]);
                    }
                }
                prev = Some(index);
            }
        }
    }
    let mut stitches = 0;
    let mut minstep = f32::INFINITY;
    let mut maxstep = 0_f32;
    if stitch > 0. {
        let phase = overlap + (pitch - overlap) * 0.27;
        for k in -1..=turns.ceil() as i32 {
            crate::operation::checkpoint()?;
            let z = k as f32 * pitch + phase;
            let lo = ((hole * 1.6 - z) / pitch).max(0.);
            let hi = ((oval.slant - hole * 1.6 - z) / pitch).min(1.);
            if hi <= lo {
                continue;
            }
            let uv = |u: f32| Vec2::new(u * oval.perimeter, z + u * pitch);
            let mut line = vec![(0., lo)];
            let mut dist = 0.;
            let mut prev = oval.at(uv(lo), 0.).0;
            for j in 1..=256 {
                let u = lo + (hi - lo) * j as f32 / 256.;
                let p = oval.at(uv(u), 0.).0;
                dist += prev.distance(p);
                line.push((dist, u));
                prev = p;
            }
            let count = (dist / stitch).round() as usize;
            if count == 0 {
                continue;
            }
            if count > 1024 - stitches {
                return Err("over 1024 stitches, increase spacing".into());
            }
            let at = |d: f32| {
                let j = line.partition_point(|p| p.0 < d).clamp(1, line.len() - 1);
                let ((a, u), (c, v)) = (line[j - 1], line[j]);
                uv(u + (v - u) * (d - a) / (c - a))
            };
            let step = dist / count as f32;
            minstep = minstep.min(step);
            maxstep = maxstep.max(step);
            for i in 0..count {
                let a = at((i as f32 + 0.22) * step);
                let c = at((i as f32 + 0.78) * step);
                let depth = hole * 1.15;
                strip.hole(&oval, a, hole, depth)?;
                strip.hole(&oval, c, hole, depth)?;
                thread(&mut b, &oval, a, c, r, depth)?;
                stitches += 1;
            }
        }
        if stitches == 0 {
            return Err("stitch interval exceeds usable grip length; set stitch=0 to omit".into());
        }
    }
    let mut border = vec![];
    let mut caps = vec![];
    for (axis, value) in [(1, 0.), (1, oval.slant), (0, 0.), (0, oval.perimeter)] {
        let mut ids = (0..strip.uv.len())
            .filter(|&i| strip.uv[i][axis] == value)
            .collect::<Vec<_>>();
        ids.sort_by(|&i, &j| strip.uv[i][1 - axis].total_cmp(&strip.uv[j][1 - axis]));
        for w in ids.windows(2) {
            border.push([w[0], w[1]]);
        }
        if axis == 1 {
            ids.pop();
            caps.push(ids);
        }
    }
    // Round the circumference to whole tiles at the mean radius. Both
    // sides of the hidden back seam then sample the same texel modulo one.
    let repeat = spec.repeat()?;
    let tiles = (oval.perimeter * (1. + taper) * 0.5 / repeat)
        .round()
        .max(1.);
    let faces = triangulate(&strip.uv, &border, &strip.creases)?;
    let pts = strip
        .uv
        .iter()
        .zip(&strip.depth)
        .map(|(&uv, &d)| oval.at(uv, d).0)
        .collect::<Vec<_>>();
    for face in faces {
        let center = face.map(|i| strip.uv[i]).into_iter().sum::<Vec2>() / 3.;
        let phase = oval.phase(center.x, center.y);
        let tag = if face.iter().any(|&i| strip.depth[i] > 0.) {
            2
        } else if phase < overlap || phase > pitch - overlap * 0.17 {
            1
        } else {
            0
        };
        b.tri(
            face.map(|i| pts[i]),
            face.map(|i| {
                Vec2::new(
                    strip.uv[i].x / oval.perimeter * tiles * repeat,
                    -strip.uv[i].y,
                )
            }),
            tag,
        )?;
    }
    for (i, ids) in caps.iter().enumerate() {
        let ring = ids.iter().map(|&i| pts[i]).collect::<Vec<_>>();
        b.cap(&[&ring], if i == 0 { -Vec3::Z } else { Vec3::Z }, 0)?;
    }
    let mut out = b.finish(spec.crease(36.)?)?;
    out.describe(0, "leather", pitch, None);
    out.describe(1, "rolled_seam", overlap, o.get("edgemat"));
    if stitches > 0 {
        out.describe(2, "needle_hole", hole * 2., o.get("holemat"));
        out.describe(3, "thread", r * 2., o.get("threadmat"));
    } else {
        minstep = 0.;
    }
    out.report = format!(
        "turns={turns:.6} around_repeats={tiles} pitch_m={pitch} overlap_m={overlap} strip_m={} stitches={stitches} holes={} min_spacing_m={minstep:.8} max_spacing_m={maxstep:.8}",
        pitch + overlap,
        stitches * 2
    );
    Ok(out)
}

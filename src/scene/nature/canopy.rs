//! Low poly crowns: many broken chunks in colors of one family, with loose
//! leaves at the rim. And fruit for any tree.
use super::tree::Blob;
use super::*;

/// Hues across and shades down in the right half of the sheet.
const HUES: usize = 4;
const SHADES: usize = 8;

/// A color of the same family: turned on the color wheel, richer or paler,
/// darker or lighter.
pub(super) fn kin(c: Vec3, turn: f32, rich: f32, light: f32) -> Vec3 {
    let s = c.max(Vec3::ZERO).map(|v| v.powf(1. / 2.2));
    let (hi, lo) = (s.max_element(), s.min_element());
    let span = hi - lo;
    let hue = if span < 1e-4 {
        0.
    } else if hi == s.x {
        ((s.y - s.z) / span).rem_euclid(6.)
    } else if hi == s.y {
        (s.z - s.x) / span + 2.
    } else {
        (s.x - s.y) / span + 4.
    };
    let hue = (hue + turn / 60.).rem_euclid(6.);
    let sat = (span / hi.max(1e-4) * rich).clamp(0., 1.);
    let hi = (hi * light).clamp(0., 1.);
    let part = |k: f32| {
        let k = (k + hue).rem_euclid(6.);
        hi * (1. - sat * k.min(4. - k).clamp(0., 1.))
    };
    vec3(part(5.), part(3.), part(1.)).map(|v| v.powf(2.2))
}
/// The texel color of the sheet's right half, 32 by 64.
pub(super) fn palette(color: Vec3, x: usize, y: usize) -> Vec3 {
    let (hue, shade) = (x * HUES / 32, y * SHADES / 64);
    let t = shade as f32 / (SHADES - 1) as f32;
    // Fall runs from red to gold, never to pink. Greens go both ways.
    let warm = color.x > color.y && color.y >= color.z;
    let turn = if warm {
        [-3., 5., 13., 22.]
    } else {
        [-13., -5., 4., 10.]
    }[hue];
    let light = [0.93, 0.98, 1.01, 1.04][hue] * (1.16 - 0.7 * t);
    // Shadows are richer and lean to red, light pales a little.
    let lean = if warm { 3. } else { 6. };
    kin(color, turn - lean * t, 0.96 + 0.12 * t, light)
}
/// The middle of a color, spread a little so the faces keep an area.
fn pick(hue: f32, shade: f32, corner: usize) -> Vec2 {
    let h = (hue.clamp(0., 0.999) * HUES as f32).floor();
    let s = (shade.clamp(0., 0.999) * SHADES as f32).floor();
    let off = [vec2(-0.1, -0.1), vec2(0.1, -0.1), vec2(0., 0.1)][corner];
    vec2(
        0.5 + (h + 0.5 + off.x) / (2. * HUES as f32),
        (s + 0.5 + off.y) / SHADES as f32,
    )
}

struct Chunk {
    at: Vec3,
    r: Vec3,
    hue: f32,
    p: Vec<Vec3>,
    f: Vec<[u32; 3]>,
}
impl Chunk {
    fn new(at: Vec3, r: Vec3, divide: u32, hue: f32, dice: &mut Dice) -> Self {
        let (p, f) = ball(divide);
        // Turned at random, or all chunks show the same corner.
        let spin = Quat::from_euler(
            glam::EulerRot::XYZ,
            dice.span(0., TAU),
            dice.span(0., TAU),
            dice.span(0., TAU),
        );
        let rough = 0.25;
        let p = p
            .into_iter()
            .map(|q| {
                let q = spin * q;
                // Growth looks for light and is flat below.
                let low = if q.z < -0.3 { 0.72 } else { 1. };
                at + q * r * dice.span(1. - rough, 1. + rough) * vec3(1., 1., low)
            })
            .collect();
        Self { at, r, hue, p, f }
    }
    fn holds(&self, p: Vec3, share: f32) -> bool {
        ((p - self.at) / (self.r * share)).length_squared() < 1.
    }
}

/// Fill the masses of a crown with chunks and leaves, up to a budget.
pub(super) fn crown(b: &mut Build, blobs: &[Blob], budget: usize, leaf: f32, seed: u32) {
    if blobs.is_empty() {
        return;
    }
    let mut dice = Dice::new(seed, 7717);
    let solid = budget - budget / 5;
    // About a third of all faces lie inside of a neighbor and go.
    let total = solid * 3 / 2;
    let each = total / blobs.len();
    // Faces of one size all over, 80 a chunk, or 20 on a small budget.
    let (fine, cost) = if each >= 160 { (1, 80) } else { (0, 20) };
    let small = (each.saturating_sub(cost) / cost).min(6);
    let mut chunks: Vec<Chunk> = vec![];
    for m in blobs {
        let hue = dice.next();
        chunks.push(Chunk::new(m.at, m.r * 0.8, fine, hue, &mut dice));
        let turn = dice.span(0., TAU);
        for i in 0..small {
            // Around the rim and on top.
            let a = turn + i as f32 * 2.4;
            let up = dice.span(-0.35, 0.95);
            let flat = (1. - up * up).max(0.).sqrt();
            let d = vec3(a.cos() * flat, a.sin() * flat, up);
            let r = m.r * dice.span(0.4, 0.62);
            let hue = (hue + dice.span(-0.3, 0.3)).clamp(0., 1.);
            chunks.push(Chunk::new(m.at + d * m.r * 0.74, r, fine, hue, &mut dice));
        }
    }
    let (lo, hi) = chunks.iter().fold((f32::MAX, f32::MIN), |a, c| {
        (a.0.min(c.at.z - c.r.z), a.1.max(c.at.z + c.r.z))
    });
    let shade = |n: Vec3, z: f32| 0.5 - 0.34 * n.z - 0.22 * ((z - lo) / (hi - lo).max(1e-6) - 0.5);
    let mut skin: Vec<(Vec3, Vec3, f32)> = vec![];
    let mut faces: Vec<([Vec3; 3], Vec3, f32)> = vec![];
    for (i, c) in chunks.iter().enumerate() {
        for t in &c.f {
            let p = t.map(|k| c.p[k as usize]);
            let inside =
                |q: &Vec3| (chunks.iter().enumerate()).any(|(j, o)| j != i && o.holds(*q, 0.78));
            let mid = (p[0] + p[1] + p[2]) / 3.;
            if p.iter().all(inside) && inside(&mid) {
                continue;
            }
            let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or(Vec3::Z);
            faces.push((p, n, c.hue));
            skin.push((mid, n, c.hue));
        }
    }
    let loose = (budget.saturating_sub(faces.len()) / 4).min(budget / 12);
    let flat = |b: &mut Build, p: [Vec3; 3], n: Vec3, uv: [Vec2; 3]| {
        let k = [0, 1, 2].map(|k| b.point(p[k], n, uv[k]));
        b.face(k[0], k[1], k[2]);
    };
    for (p, n, hue) in faces {
        let mid = (p[0] + p[1] + p[2]) / 3.;
        let s = shade(n, mid.z) + dice.span(-0.17, 0.17);
        let h = hue + dice.span(-0.42, 0.42);
        flat(b, p, n, [0, 1, 2].map(|k| pick(h, s, k)));
    }
    // Leaves that stand off, seen from both sides.
    for i in 0..loose {
        // Every other one is a whole twig of them that breaks the outline.
        let leaf = leaf * if i % 2 == 0 { 2.1 } else { 1. };
        let (at, n, hue) = skin[(dice.next() * skin.len() as f32) as usize % skin.len()];
        let out = (n + dice.ball() * 0.9).normalize_or(n);
        let side = out.cross(dice.ball()).normalize_or(Vec3::X);
        let size = leaf * dice.span(0.7, 1.35);
        let foot = at + dice.ball() * leaf * 0.8 - out * 0.25 * size;
        let tip = foot + out * 1.5 * size;
        let wide = foot + out * 0.65 * size;
        let fold = side.cross(out) * 0.18 * size;
        let (h, s) = (
            hue + dice.span(-0.45, 0.45),
            shade(n, at.z) + dice.span(-0.3, 0.1),
        );
        for (k, side) in [side, -side].into_iter().enumerate() {
            let p = [foot, wide + side * 0.45 * size + fold, tip];
            let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or(n);
            let s = s + 0.12 * k as f32;
            flat(b, p, n, [0, 1, 2].map(|k| pick(h, s, k)));
            flat(b, [p[0], p[2], p[1]], -n, [0, 2, 1].map(|k| pick(h, s, k)));
        }
    }
}

/// Fruit hangs below the masses of a crown, near their rim.
pub(super) fn fruit(
    s: &mut Scene,
    name: &str,
    blobs: &[Blob],
    (color, count): (Vec3, usize),
    r: f32,
    place_at: Vec3,
    seed: u32,
) -> Res<usize> {
    let flat = matches!(s.style, Some(style::Style::LowPoly | style::Style::Psx));
    let mut dice = Dice::new(seed, 6571);
    let mut spots: Vec<Vec3> = vec![];
    for _ in 0..count * 60 {
        if spots.len() == count {
            break;
        }
        let m = &blobs[(dice.next() * blobs.len() as f32) as usize % blobs.len()];
        let d = dice.ball().normalize_or(Vec3::X);
        if !(-0.75..0.15).contains(&d.z) {
            continue;
        }
        let at = m.at + d * m.r * vec3(1., 1., 0.8) - Vec3::Z * 0.4 * r;
        let hidden = |o: &Blob| ((at - o.at) / (o.r * 0.95)).length_squared() < 0.9;
        if at.z > r && !blobs.iter().any(hidden) && spots.iter().all(|q| q.distance(at) > 3. * r) {
            spots.push(at);
        }
    }
    if spots.is_empty() {
        return Ok(0);
    }
    let mut b = Build::default();
    let (p, f) = ball(1);
    for at in &spots {
        let r = r * dice.span(0.85, 1.12);
        let first = b.0.positions.len() as u32;
        for q in &p {
            // Drawn in where the stem sits.
            let dent = 1. - 0.28 * smooth(0.75, 1., q.z);
            let uv = vec2(0.5 + 0.1 * q.x, 0.5 - 0.1 * q.z + 0.02 * q.y);
            b.point(*at + *q * r * vec3(1., 1., 0.92 * dent), *q, uv);
        }
        f.iter()
            .for_each(|t| b.face(first + t[0], first + t[1], first + t[2]));
        let stem = *at + Vec3::Z * 0.6 * r;
        let tip = stem + (Vec3::Z + dice.ball() * 0.3) * 1.3 * r;
        let foot = [0., 2.1, 4.2].map(|a: f32| {
            let d = vec3(a.cos(), a.sin(), 0.);
            b.point(stem + d * 0.1 * r, d, vec2(0.45 + 0.02 * a, 0.2))
        });
        let tip = b.point(tip, Vec3::Z, vec2(0.5, 0.1));
        (0..3).for_each(|i| b.face(foot[i], foot[(i + 1) % 3], tip));
    }
    if flat {
        b.facet();
    }
    let mat = s.alloc_generated(
        name,
        Material {
            color: color.into(),
            roughness: if flat { 0.8 } else { 0.38 },
            ..Default::default()
        },
    )?;
    let made = spots.len();
    place(s, name, b.finish()?, mat, place_at)?;
    Ok(made)
}

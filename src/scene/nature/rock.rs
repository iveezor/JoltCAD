//! Rocks are balls cut by planes the way stone breaks, thinned to a budget
//! and given a finished surface.
use super::*;
use crate::scene::{coat, coat::noise::fbm};

struct Cut {
    planes: Vec<(Vec3, f32)>,
    sharp: f32,
    seed: u32,
}
impl Cut {
    fn new(sharp: f32, seed: u32) -> Self {
        let mut dice = Dice::new(seed, 311);
        let planes = (0..15)
            .map(|_| {
                let n = dice.ball().normalize_or(Vec3::X);
                (n, dice.span(0.58, 0.98))
            })
            .collect();
        Self {
            planes,
            sharp,
            seed,
        }
    }
    /// How far the stone reaches along a direction.
    fn reach(&self, d: Vec3) -> f32 {
        let lump = 1. + 0.22 * fbm(d * 1.3 + 5., 2, self.seed);
        let soft = 0.03 + 0.3 * (1. - self.sharp);
        let mut r = lump;
        for (n, far) in &self.planes {
            let c = n.dot(d);
            if c > 0.05 {
                let k = far / c;
                // A round meeting of two faces.
                let h = (0.5 + 0.5 * (k - r) / soft).clamp(0., 1.);
                r = k + (r - k) * h - soft * h * (1. - h);
            }
        }
        r * (1. + 0.035 * fbm(d * 6., 3, self.seed ^ 9))
    }
}
/// `raw` leaves shelves and small forms to the carving.
fn stone(
    b: &mut Build,
    kind: &str,
    half: Vec3,
    sharp: f32,
    tris: usize,
    seed: u32,
    raw: bool,
) -> Res<()> {
    if kind == "cliff" {
        return thin(
            b,
            &cliff::dense(half, sharp, seed),
            if raw { 12_000 } else { tris },
        );
    }
    let mut cut = Cut::new(sharp, seed);
    if raw {
        cut.planes.truncate(5);
    }
    let (dirs, faces) = ball(4);
    let layers = kind == "pillar";
    let positions: Vec<[f32; 3]> = dirs
        .par_iter()
        .map(|d| {
            let mut p = *d * cut.reach(*d);
            if layers {
                // Upright sides and shelves of harder stone.
                let flat = p.truncate().length().max(1e-4);
                let square = d.truncate().length() / d.truncate().abs().max_element().max(1e-4);
                let to = flat.max(0.8 * (1. - d.z.abs().powi(6))) * (0.6 + 0.4 * square);
                let shelf = (p.z * 3.1 + 0.5 * fbm(*d * 1.5, 2, seed ^ 3)).fract().abs();
                let step = smooth(0.15, 0.4, shelf) * (1. - smooth(0.8, 1., shelf));
                let to = to * (0.9 + if raw { 0.06 } else { 0.13 * step });
                let xy = p.truncate() / flat * to;
                p = xy.extend(p.z.signum() * p.z.abs().powf(0.75));
            }
            // It rests on a flat side.
            p.z = p.z.max(-0.62 + 0.05 * p.z);
            (p * half).into()
        })
        .collect();
    let dense = Mesh {
        normals: positions
            .iter()
            .map(|p| Vec3::from(*p).normalize_or(Vec3::Z).into())
            .collect(),
        uvs: dirs
            .iter()
            // Askew, so that no face collapses to a line.
            .map(|d| [d.x * 0.4 + d.y * 0.11 + 0.5, d.z * 0.4 + d.y * 0.07 + 0.5])
            .collect(),
        positions,
        indices: faces.into_flattened(),
    };
    thin(b, &dense, tris.min(5000))
}
/// The same count for a shape whose own edges allow no less.
fn melted(dense: &Mesh, tris: usize) -> Res<Mesh> {
    let points: Vec<Vec3> = dense.positions.iter().map(|p| (*p).into()).collect();
    let from = (points, dense.indices.as_chunks::<3>().0.to_vec());
    let (p, f) = (crate::scene::budget::melt::melt(&from, &[tris])?.pop())
        .ok_or("this rock is too small for its triangles, use a larger size")?;
    let (lo, hi) = (p.iter()).fold((f32::MAX, f32::MIN), |b, p| (b.0.min(p.z), b.1.max(p.z)));
    let tall = (hi - lo).max(1e-6);
    Ok(Mesh {
        uvs: (p.iter().map(|p| *p / tall))
            .map(|p| [p.x * 0.4 + p.y * 0.11 + 0.5, p.z * 0.4 + p.y * 0.07])
            .collect(),
        normals: vec![[0., 0., 1.]; p.len()],
        positions: p.into_iter().map(Into::into).collect(),
        indices: f.into_flattened(),
    })
}
/// Down to the budget, standing on the ground.
fn thin(b: &mut Build, dense: &Mesh, tris: usize) -> Res<()> {
    // The smallest ones cannot always go down to the last face.
    let mut target = tris.max(24);
    let m = loop {
        match crate::optimize::edit(dense, "decimate", &[&target.to_string()]) {
            Err(_) if target < 80 => target += 8,
            Ok(m) => break m,
            // Layers and clefts lock the edges of a cliff.
            Err(_) => break melted(dense, target)?,
        }
    };
    let low = m
        .positions
        .iter()
        .map(|p| p[2])
        .fold(f32::INFINITY, f32::min);
    let first = b.0.positions.len() as u32;
    let mut normal = vec![Vec3::ZERO; m.positions.len()];
    for t in m.indices.as_chunks::<3>().0 {
        let [x, y, z] = t.map(|i| Vec3::from(m.positions[i as usize]));
        let n = (y - x).cross(z - x);
        t.iter().for_each(|i| normal[*i as usize] += n);
    }
    for (i, p) in m.positions.iter().enumerate() {
        let p = Vec3::from(*p) - Vec3::Z * low;
        b.point(p, normal[i], m.uvs[i].into());
    }
    b.0.indices.extend(m.indices.iter().map(|i| i + first));
    Ok(())
}
fn crystals(b: &mut Build, half: Vec3, dice: &mut Dice) {
    for i in 0..9 {
        let main = i == 0;
        let a = i as f32 * 2.4;
        let lean = if main { 0.08 } else { dice.span(0.25, 0.75) };
        let d = vec3(a.cos() * lean, a.sin() * lean, 1.).normalize();
        let long = if main { 2. } else { dice.span(0.55, 1.35) } * half.z;
        let r = if main { 0.3 } else { dice.span(0.12, 0.22) } * half.x;
        let from = vec3(a.cos(), a.sin(), 0.) * if main { 0. } else { 0.38 * half.x };
        let x = d.any_orthonormal_vector();
        let y = d.cross(x);
        let ring = |t: f32, r: f32, k: usize| {
            let a = k as f32 / 6. * TAU;
            from + d * t - Vec3::Z * 0.06 * half.z + (x * a.cos() + y * a.sin()) * r
        };
        let tip = from + d * long;
        for k in 0..6 {
            let quad = [
                ring(0., 0.85 * r, k),
                ring(0., 0.85 * r, k + 1),
                ring(0.76 * long, r, k + 1),
                ring(0.76 * long, r, k),
            ];
            let n = (quad[1] - quad[0]).cross(quad[2] - quad[0]);
            let q = quad.map(|p| b.point(p, n, vec2(0.5, 0.8 - 0.5 * (p.z / long.max(1e-3)))));
            b.face(q[0], q[1], q[2]);
            b.face(q[0], q[2], q[3]);
            let n = (quad[2] - quad[3]).cross(tip - quad[3]);
            let t = [quad[3], quad[2], tip].map(|p| b.point(p, n, vec2(0.5, 0.2)));
            b.face(t[0], t[1], t[2]);
        }
    }
}

pub(super) fn run(s: &mut Scene, name: &str, kind: &str, rest: &[&str]) -> Res<()> {
    let shape = match kind {
        "boulder" => vec3(1., 0.85, 0.72),
        "slab" => vec3(1., 0.8, 0.26),
        "cliff" => vec3(1., 0.55, 0.8),
        "pillar" => vec3(0.42, 0.4, 1.),
        "pebbles" => vec3(1., 1., 0.2),
        "crystal" => vec3(0.6, 0.6, 0.5),
        _ => return Err("rock ID boulder|slab|cliff|pillar|pebbles|crystal".into()),
    };
    let mut o = Options::parse(
        rest,
        &["size", "seed", "look", "tint", "sharp", "tris", "res", "at"],
    )?;
    let half = match o.take("size") {
        None => shape * 0.75,
        Some(v) if v.contains(',') => Vec3::from(crate::parse::split::<3>(v, "size")?) * 0.5,
        Some(v) => shape * 0.5 * crate::parse::number(v, "size")?,
    };
    if half.min_element() < 1e-3 || half.max_element() > 500. {
        return Err("size is 0.002..1000 m".into());
    }
    let seed = o.count("seed", 0, 1 << 30)?.unwrap_or(1) as u32;
    let sharp = o.number("sharp", 0., 1.)?.unwrap_or(0.6);
    let flat = s.flat_style();
    let tris = o
        .count("tris", 24, 20_000)?
        .unwrap_or(match (flat, half.max_element() > 3.) {
            (true, false) => 90,
            (true, true) if kind == "cliff" => 420,
            (true, true) => 160,
            (false, false) => 600,
            (false, true) if kind == "cliff" => 3000,
            (false, true) => 1400,
        });
    let carved = !flat && !matches!(kind, "pebbles" | "crystal");
    let big = carved && half.max_element() > 0.4;
    let res = o
        .count("res", 64, 2048)?
        .unwrap_or(match half.max_element() {
            _ if !big => 512,
            r if r > 3. => 2048,
            _ => 1024,
        });
    let res = s.sheet_side(res);
    let look = o.take("look");
    let color = tint(&mut o)?;
    let at = at(&mut o)?;
    let mut b = Build::default();
    let mut dice = Dice::new(seed, 41);
    match kind {
        "crystal" => crystals(&mut b, half, &mut dice),
        "pebbles" => {
            for i in 0..9 {
                let a = i as f32 * 2.4;
                let r = half.x * dice.span(0.16, 0.36) * if i == 0 { 1.4 } else { 1. };
                let far = half.x * 0.24 * (i as f32).sqrt();
                let start = b.0.positions.len();
                stone(
                    &mut b,
                    kind,
                    vec3(r, r * 0.85, r * 0.6),
                    sharp * 0.6,
                    tris / 9,
                    seed ^ (i * 31),
                    false,
                )?;
                let turn = Quat::from_rotation_z(dice.span(0., TAU));
                let to = vec3(a.cos(), a.sin(), 0.) * far;
                for k in start..b.0.positions.len() {
                    b.0.positions[k] = (turn * Vec3::from(b.0.positions[k]) + to).into();
                    b.0.normals[k] = (turn * Vec3::from(b.0.normals[k])).into();
                }
            }
        }
        _ if carved => stone(&mut b, kind, half, sharp, 5000, seed, true)?,
        _ => stone(&mut b, kind, half, sharp, tris, seed, false)?,
    }
    if flat {
        b.facet();
    }
    let count = if carved { tris } else { b.faces() };
    let plain = if kind == "crystal" {
        let c = color.unwrap_or(vec3(0.12, 0.45, 0.85));
        let finish = crate::Finish {
            emission: (c * 0.6).into(),
            strength: 0.5,
            ..Default::default()
        };
        Material {
            color: c.into(),
            roughness: 0.12,
            finish: Some(Arc::new(finish)),
            ..Default::default()
        }
    } else {
        Material {
            color: color.unwrap_or(Vec3::splat(0.22)).into(),
            roughness: 0.9,
            ..Default::default()
        }
    };
    let mat = s.alloc_generated("rock", plain)?;
    place(s, name, b.finish()?, mat, at)?;
    if carved {
        let wide = 2. * half.max_element();
        let tall = 2. * half.z / wide;
        // Layers for sandstone, else blocks and clefts.
        let (form, size, depth) = match (look, kind) {
            (_, "cliff") => ("strata", 0.115 * tall, 0.052 * tall),
            (Some("strata"), _) => ("strata", 0.16, 0.08),
            (_, "slab") => ("rock", 0.2, 0.07),
            _ => ("rock", 0.3, 0.17),
        };
        let own = [
            format!("size={}", size * wide),
            format!("depth={}", depth * wide * (0.5 + sharp * 0.8)),
            format!("tris={}", tris.max(60)),
            format!("texture={res}"),
            format!("seed={}", seed % 9973),
        ];
        let mut args = vec![form];
        args.extend(own.iter().map(String::as_str));
        intake::carve::run(s, name, &args)?;
        // It lies in the ground a little instead of on one corner.
        let o = Arc::make_mut(&mut s.objects)
            .get_mut(name)
            .ok_or("rock is gone")?;
        o.position.z = at.z - if kind == "cliff" { 0.09 } else { 0.05 } * half.z;
    }
    let mut told = String::new();
    if look.is_some() || !flat && kind != "crystal" {
        let look = look.unwrap_or("raw-rock");
        let (res, seed) = (format!("res={res}"), format!("seed={seed}"));
        let color = color.map(|c| {
            let [r, g, b] = crate::atlas::srgb(c);
            format!("tint={r:02x}{g:02x}{b:02x}")
        });
        // The grain grows with a cliff, or it would look woven from afar.
        let wide = 2. * half.max_element();
        let scale = (wide > 3.).then(|| format!("scale={:.2}", (wide / 3.).powf(0.8)));
        let mut args = vec![res.as_str(), seed.as_str()];
        args.extend(color.as_deref());
        args.extend(scale.as_deref());
        told = format!(", {}", coat::dress_up(s, name, look, &args)?);
    }
    let size = 2. * half;
    say(format!(
        "rock {name}: {kind} {:.2} x {:.2} x {:.2} m, {count} triangles{told}",
        size.x, size.y, size.z
    ));
    Ok(())
}

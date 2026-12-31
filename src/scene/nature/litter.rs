//! What lies on the ground: fallen leaves, petals, scraps, straw. One mesh,
//! thick around the things it drifts against and thin in the open.
use super::scatter::{Ground, RULES, Rule};
use super::*;
use crate::scene::coat::noise::fbm;

/// Outline of one piece in shares of its length: half widths from foot to tip
/// and how much it bends.
struct Piece {
    name: &'static str,
    wide: f32,
    curl: f32,
    size: f32,
    tints: &'static [u32],
}
#[rustfmt::skip]
const PIECES: [Piece; 6] = [
    Piece { name: "leaves", wide: 0.36, curl: 0.5, size: 0.09, tints: &[0xc8501e, 0xe09a26, 0x9c2f1c, 0x8a5a2c] },
    Piece { name: "petals", wide: 0.42, curl: 0.35, size: 0.045, tints: &[0xf2b6cb, 0xf8d8e2, 0xe690b0] },
    Piece { name: "needles", wide: 0.045, curl: 0.12, size: 0.07, tints: &[0x7a5a30, 0x94703c, 0x5c4526] },
    Piece { name: "straw", wide: 0.03, curl: 0.2, size: 0.22, tints: &[0xd8b860, 0xc09a44, 0xe6cc84] },
    Piece { name: "scraps", wide: 0.5, curl: 0.25, size: 0.07, tints: &[0x3f5f7a, 0xa04a3a, 0xd8c8a4, 0x4f6b50] },
    Piece { name: "chips", wide: 0.4, curl: 0.1, size: 0.05, tints: &[0xb88a58, 0xd0a878, 0x94683c] },
];

pub(super) fn run(s: &mut Scene, name: &str, rest: &[&str]) -> Res<()> {
    let mut keys = vec![
        "on", "kind", "near", "count", "size", "tint", "heap", "seed",
    ];
    keys.extend(RULES);
    let mut o = Options::parse(rest, &keys)?;
    let on = o.take("on").ok_or("litter needs on=SURFACE")?;
    let ground = Ground::new(s, on)?;
    let kind = o.take("kind").unwrap_or("leaves");
    let piece = PIECES.iter().find(|p| p.name == kind).ok_or_else(|| {
        let names: Vec<_> = PIECES.iter().map(|p| p.name).collect();
        format!("kind={}", names.join("|"))
    })?;
    let origin = (ground.items.iter().filter_map(Draw::world_bounds))
        .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
        .unwrap_or_default();
    // Drawn scenes are seen from afar and show fewer, larger leaves.
    let drawn = !matches!(
        s.style,
        None | Some(style::Style::Realistic | style::Style::Semi)
    );
    let wide = (origin.1 - origin.0).max_element();
    let usual = if drawn {
        piece.size.max(0.009 * wide * piece.size / 0.09)
    } else {
        piece.size
    };
    let origin = (origin.0 + origin.1) * 0.5;
    let size = o.number("size", 1e-3, 10.)?.unwrap_or(usual);
    let count = o.count("count", 1, 5000)?.unwrap_or(1400);
    let heap = o.number("heap", 0., 1.)?.unwrap_or(0.5);
    let seed = o.count("seed", 0, 1 << 30)?.unwrap_or(1) as u32;
    let hex = |c: &str| crate::parse::hex_linear(c).map(Vec3::from);
    let tints: Vec<Vec3> = match o.take("tint") {
        Some(v) => v.split([',', '/']).map(hex).collect::<Res<_>>()?,
        None => piece
            .tints
            .iter()
            .map(|c| hex(&format!("{c:06x}")))
            .collect::<Res<_>>()?,
    };
    if tints.len() > 8 {
        return Err("tint takes up to 8 colors".into());
    }
    // Leaves lie deep where something stops them or where their tree stands.
    let mut near: Vec<(Vec3, Vec3)> = vec![];
    for id in o.take("near").into_iter().flat_map(|v| v.split(',')) {
        near.extend(s.selected(id)?.iter().filter_map(|(_, d)| d.world_bounds()));
    }
    let rule = Rule::read(s, &mut o, "")?;
    let mut dice = Dice::new(seed, 9349);
    // 1 against a part, fading over a third of its height or width. Drifts at
    // a stone are thicker than the carpet below a tree.
    let broad = |b: &(Vec3, Vec3)| (b.1 - b.0).truncate().min_element().max(size);
    let least = near.iter().map(broad).fold(f32::MAX, f32::min);
    let close = |p: Vec3| {
        (near.iter())
            .map(|b| {
                let d = (b.0 - p).max(p - b.1).truncate().max(Vec2::ZERO).length();
                let reach = (0.32 * (b.1 - b.0).max_element().min(3.)).max(4. * size);
                (-(d / reach).powi(2)).exp() * (1.3 * least / broad(b)).clamp(0.3, 1.)
            })
            .fold(0., f32::max)
    };
    let mut b = Build::default();
    let (mut made, mut tried) = (0, 0);
    let cell = 1. / 8.;
    while made < count && tried < 150 * count {
        tried += 1;
        let spot = ground.pick(&mut dice);
        let deep = if near.is_empty() { 0.3 } else { close(spot.p) };
        // Patches, as wind leaves them.
        let patch = fbm(spot.p / (9. * size), 2, seed);
        let chance = (0.05 + 0.95 * deep) * (0.55 + 0.9 * patch).clamp(0.05, 1.);
        if dice.next() > chance || !rule.allows(&spot, 0.) {
            continue;
        }
        made += 1;
        let long = size * dice.span(0.65, 1.3);
        let high = heap * deep * dice.next() * 1.6 * size;
        let wild = 0.16 + 0.75 * heap * deep;
        let up = (spot.n + dice.ball() * wild).normalize_or(spot.n);
        let a = dice.span(0., TAU);
        let run = vec3(a.cos(), a.sin(), 0.);
        let run = (run - up * up.dot(run)).normalize_or(up.any_orthonormal_vector());
        let side = up.cross(run);
        let foot = spot.p - origin + spot.n * (0.06 * size + high);
        let curl = piece.curl * dice.span(0.2, 1.) * long;
        let wide = piece.wide * long * dice.span(0.8, 1.15);
        let tint = (dice.next() * tints.len() as f32) as usize % tints.len();
        let shade = (dice.next() * 7.99).floor();
        let uv = |x: f32, y: f32| {
            vec2(
                (tint as f32 + 0.5 + 0.12 * x) * cell,
                (shade + 0.5 + 0.12 * y) * cell,
            )
        };
        // Folded along the middle, tips up. Scraps are cut square.
        let cut = matches!(kind, "scraps" | "chips");
        let (w0, w1) = if cut { (0.9, 0.8) } else { (0., 0.) };
        let at = |x: f32, y: f32, z: f32| foot + run * x * long + side * y * wide + up * z * curl;
        let left = [at(-0.5, w0, 0.4), at(-0.05, 1., 0.35), at(0.5, w1, 0.5)];
        let right = [at(-0.5, -w0, 0.4), at(-0.05, -1., 0.35), at(0.5, -w1, 0.5)];
        let mid = [at(-0.5, 0., 0.25), at(0.5, 0., 0.3)];
        let mut flat = |p: [Vec3; 3], y: f32| {
            let n = (p[1] - p[0]).cross(p[2] - p[0]);
            if n.length_squared() < 1e-20 {
                return;
            }
            let n = if n.dot(up) < 0. { -n } else { n };
            let k = [(0, 0.), (1, 1.), (2, -1.)].map(|(i, x)| b.point(p[i], n, uv(x, y + 0.5 * x)));
            // Both sides are seen.
            let turned = (p[1] - p[0]).cross(p[2] - p[0]).dot(n) < 0.;
            if turned {
                b.face(k[0], k[2], k[1]);
            } else {
                b.face(k[0], k[1], k[2]);
            }
        };
        for (y, l) in [(1., left), (-1., right)] {
            if cut {
                flat([mid[0], l[0], l[1]], y);
                flat([mid[0], l[1], mid[1]], y);
                flat([l[1], l[2], mid[1]], y);
            } else {
                flat([mid[0], l[1], mid[1]], y);
            }
        }
    }
    if made == 0 {
        return Err(format!(
            "no place on {on} fits. Loosen near=, slope=, clear= or path="
        ));
    }
    let mut m = picture(64, 1., |x, y| {
        let c = tints[(x / 8).min(tints.len() - 1)];
        let t = (y / 8) as f32 / 7.;
        let turn = [-9., 6., 0., 12., -4., 9., -12., 3.][y / 8];
        (canopy::kin(c, turn, 1., 1.18 - 0.42 * t), 0., 0.85)
    });
    m.maps = Default::default();
    m.roughness = 0.85;
    foliage::two_sided(&mut m);
    let mat = s.alloc_generated(name, m)?;
    let faces = b.faces();
    place(s, name, b.finish()?, mat, origin)?;
    say(format!("litter {name}: {made} {kind}, {faces} triangles"));
    Ok(())
}

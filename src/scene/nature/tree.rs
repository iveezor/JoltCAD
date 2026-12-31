//! Trees grow from a trunk path, main branches in a spiral and their side
//! branches. Painted twigs on cards make the crown, palms have real leaves.
use super::foliage::{self, Shape, Twig, card};
use super::*;
use crate::scene::coat::noise::{cells, fbm, noise};

#[derive(Clone, Copy, PartialEq)]
enum Crown {
    Round,
    Slim,
    Cone,
    Palm,
    Hang,
    Bush,
}
struct Kind {
    name: &'static str,
    crown: Crown,
    height: f32,
    /// Trunk radius, first branch, branch length: shares of the height.
    trunk: f32,
    bare: f32,
    reach: f32,
    branches: usize,
    /// Degrees from upright for the lowest and the highest branch.
    lean: [f32; 2],
    /// Pull of the tips, up or down.
    lift: f32,
    /// Leaf length and width as shares of the height, zero without any.
    leaf: [f32; 2],
    /// What a card shows and how tall it is next to the plant.
    twig: Twig,
    card: f32,
    green: u32,
    autumn: u32,
    bark: (&'static str, u32),
}
#[rustfmt::skip]
const KINDS: &[Kind] = &[
    Kind { name: "oak", crown: Crown::Round, height: 7., trunk: 0.046, bare: 0.33, reach: 0.6, branches: 11, lean: [84., 22.], lift: 0.36, leaf: [0.05, 0.03], twig: Twig::Leafy(Shape::Lobed, 17, 0.29), card: 0.145, green: 0x4f7f2a, autumn: 0xc8641e, bark: ("bark", 0x5e4a38) },
    Kind { name: "birch", crown: Crown::Slim, height: 9., trunk: 0.017, bare: 0.3, reach: 0.24, branches: 16, lean: [58., 24.], lift: 0.1, leaf: [0.028, 0.02], twig: Twig::Leafy(Shape::Oval, 21, 0.21), card: 0.1, green: 0x86ab38, autumn: 0xe2b02a, bark: ("birch", 0xe6e2da) },
    Kind { name: "pine", crown: Crown::Cone, height: 10., trunk: 0.022, bare: 0.12, reach: 0.27, branches: 80, lean: [104., 56.], lift: 0.16, leaf: [0.066, 0.015], twig: Twig::Spray, card: 0.205, green: 0x4f8242, autumn: 0x4f8242, bark: ("bark", 0x6b4a34) },
    Kind { name: "palm", crown: Crown::Palm, height: 7., trunk: 0.024, bare: 0.97, reach: 0.42, branches: 13, lean: [70., 20.], lift: -1., leaf: [0.1, 0.014], twig: Twig::Spray, card: 0., green: 0x55913b, autumn: 0x55913b, bark: ("rings", 0x96633d) },
    Kind { name: "willow", crown: Crown::Hang, height: 7., trunk: 0.04, bare: 0.3, reach: 0.46, branches: 13, lean: [58., 16.], lift: 0.1, leaf: [0.036, 0.011], twig: Twig::Strand, card: 0.18, green: 0x86a344, autumn: 0xd0b040, bark: ("bark", 0x5a4c3a) },
    Kind { name: "cherry", crown: Crown::Round, height: 5., trunk: 0.036, bare: 0.34, reach: 0.56, branches: 10, lean: [72., 28.], lift: 0.25, leaf: [0.042, 0.034], twig: Twig::Bloom, card: 0.155, green: 0xf2a6c0, autumn: 0xd8583a, bark: ("bark", 0x4e3a34) },
    Kind { name: "cypress", crown: Crown::Round, height: 9., trunk: 0.034, bare: 0.5, reach: 0.36, branches: 11, lean: [88., 30.], lift: 0.3, leaf: [0.03, 0.012], twig: Twig::Leafy(Shape::Oval, 25, 0.12), card: 0.115, green: 0x5f7f3a, autumn: 0xb0642c, bark: ("bark", 0x7a6a5a) },
    Kind { name: "bush", crown: Crown::Bush, height: 1.2, trunk: 0.03, bare: 0., reach: 0.62, branches: 9, lean: [70., 8.], lift: 0.3, leaf: [0.13, 0.075], twig: Twig::Leafy(Shape::Oval, 15, 0.3), card: 0.34, green: 0x568a36, autumn: 0xb8502a, bark: ("bark", 0x5a4434) },
    Kind { name: "dead", crown: Crown::Round, height: 6., trunk: 0.036, bare: 0.24, reach: 0.4, branches: 13, lean: [72., 18.], lift: 0.25, leaf: [0., 0.], twig: Twig::Spray, card: 0., green: 0, autumn: 0, bark: ("bark", 0x7a7066) },
];

#[derive(Clone, Copy, PartialEq)]
enum Form {
    Leafy,
    Puffy,
    Facet,
    Voxel,
}
/// Branches in one ring of a conifer.
const WHORL: usize = 5;
// Three five-sided rings and two caps.
const DRIFT_TRIS: usize = 26;
/// A wooden part: points with their radius.
type Limb = Vec<(Vec3, f32)>;

fn along(l: &Limb, t: f32) -> (Vec3, f32, Vec3) {
    let x = t.clamp(0., 1.) * (l.len() - 1) as f32;
    let i = (x as usize).min(l.len() - 2);
    let (a, b) = (l[i], l[i + 1]);
    let f = x - i as f32;
    (
        a.0.lerp(b.0, f),
        a.1 + (b.1 - a.1) * f,
        (b.0 - a.0).normalize_or(Vec3::Z),
    )
}
/// Grow from `p` along `d`. `lift` turns the way up or down as it goes.
fn limb(p: Vec3, d: Vec3, long: f32, r: f32, lift: f32, twist: f32, dice: &mut Dice) -> Limb {
    let steps = 5;
    let (mut p, mut d) = (p, d);
    let mut out = vec![(p, r)];
    for i in 1..=steps {
        let t = i as f32 / steps as f32;
        d = (d + Vec3::Z * lift / steps as f32 + dice.ball() * twist).normalize_or(d);
        p += d * long / steps as f32;
        out.push((p, r * (1. - 0.88 * t)));
    }
    out
}
struct Wood {
    trunk: Vec<Limb>,
    main: Vec<Limb>,
    side: Vec<Limb>,
}

fn grow(k: &Kind, h: f32, spread: f32, crook: f32, dice: &mut Dice) -> Wood {
    let mut wood = Wood {
        trunk: vec![],
        main: vec![],
        side: vec![],
    };
    let r0 = k.trunk * h;
    let turn = dice.span(0., TAU);
    let out = |a: f32, lean: f32| {
        let (s, c) = lean.to_radians().sin_cos();
        vec3(a.cos() * s, a.sin() * s, c)
    };
    if k.crown != Crown::Bush {
        let steps = 12;
        let bend = if k.crown == Crown::Palm { 0.19 } else { 0.035 };
        let way = vec3(turn.cos(), turn.sin(), 0.);
        let mut wander = Vec3::ZERO;
        let turns = [dice.span(0., TAU), dice.span(0., TAU)];
        let beat = dice.span(1.1, 1.7);
        // An old tree leans one way, then the other.
        let sway = |t: f32| {
            let s = |k: f32, a: f32| (t * PI * beat * k + a).sin() - a.sin();
            vec3(s(1., turns[0]), s(1.25, turns[1]), 0.) * (0.11 * crook * h)
        };
        let top = if matches!(k.crown, Crown::Round | Crown::Hang) {
            0.86
        } else {
            1.
        };
        // The foot needs more rings than the rest.
        let places = [0., 0.018, 0.045].into_iter();
        let places = places.chain((1..=steps).map(|i| i as f32 / steps as f32));
        let l = places
            .map(|t| {
                if t > 0.1 {
                    wander += dice.ball() * vec3(0.012, 0.012, 0.) * h;
                }
                let flare = 0.45 * (1. - t / 0.1).max(0.).powi(2);
                let thin = if k.crown == Crown::Palm {
                    1. - 0.35 * t
                } else {
                    (1. - 0.93 * t).powf(0.8)
                };
                let p = vec3(0., 0., t * h * top) + way * (bend * h * t * t) + wander * t;
                let p = p + sway(t);
                (p, r0 * (thin + flare))
            })
            .collect();
        wood.trunk.push(l);
    }
    let golden = 137.508f32.to_radians();
    for i in 0..k.branches {
        let mut x = (i as f32 + 0.5) / k.branches as f32;
        let mut a = turn + i as f32 * golden + dice.span(-0.25, 0.25);
        if k.crown == Crown::Cone {
            // Conifers grow a ring of branches each year.
            let (ring, rings) = (i / WHORL, k.branches / WHORL);
            x = (ring as f32 + 0.5 + dice.span(-0.3, 0.3)) / rings as f32;
            // Rings lie closer toward the top.
            x = 1. - (1. - x).powf(1.2);
            a = turn + (i % WHORL) as f32 * TAU / WHORL as f32;
            a += ring as f32 * 0.6 + dice.span(-0.14, 0.14);
        }
        let lean = k.lean[0] + (k.lean[1] - k.lean[0]) * x + dice.span(-7., 7.);
        let shape = match k.crown {
            Crown::Round => (1. - (1.55 * x - 0.6).powi(2)).max(0.12).sqrt(),
            Crown::Slim => (1. - (1.5 * x - 0.45).powi(2)).max(0.1).sqrt(),
            Crown::Cone => 1.03 - x,
            Crown::Hang => 0.9 - 0.3 * x,
            Crown::Palm | Crown::Bush => 1. - 0.25 * x,
        };
        let long = k.reach * h * shape * spread * dice.span(0.86, 1.14);
        let (p, r) = match wood.trunk.first() {
            Some(l) => {
                let (p, r, _) = along(l, k.bare + (0.97 - k.bare) * x);
                let thin = if k.crown == Crown::Cone { 0.6 } else { 1. };
                (p, (0.62 * r).min(0.05 * long + 0.1 * r0) * thin)
            }
            None => (out(a, 90.) * r0 * dice.span(0., 2.), r0),
        };
        if k.crown == Crown::Palm {
            // An arch from the crown to a hanging tip, younger fronds stand higher.
            let root = along(&wood.trunk[0], 0.965 + 0.033 * x).0;
            let rise = dice.span(0.38, 0.57) + 0.84 * x;
            let fall = dice.span(0.88, 1.1);
            let out = out(a, 90.);
            let sweep = Vec3::Z.cross(out) * dice.span(-0.13, 0.13);
            let arc = (0..=10)
                .map(|i| {
                    let t = i as f32 / 10.;
                    let run = out * (t - 0.18 * t * t * t) + sweep * t * t;
                    let z = (rise * t - fall * t * t) / spread.max(1.).sqrt();
                    (root + long * (run + Vec3::Z * z), h * (0.008 - 0.007 * t))
                })
                .collect();
            wood.main.push(arc);
            continue;
        }
        let lean = lean + 22. * crook * dice.span(-1., 1.);
        let twist = 0.09 + 0.3 * crook;
        let l = limb(p, out(a, lean), long, r, k.lift, twist, dice);
        let children = match k.crown {
            Crown::Palm => 0,
            Crown::Cone => 0,
            Crown::Bush => 3,
            Crown::Hang => 3,
            _ => 5,
        };
        for c in 0..children {
            let t = 0.3 + 0.62 * (c as f32 + 0.5) / children as f32;
            let (p, r, d) = along(&l, t);
            let side = d.cross(Vec3::Z).normalize_or(Vec3::X) * if c % 2 == 0 { 1. } else { -1. };
            let up = dice.span(-0.1, 0.7);
            let to = (d * 0.75 + side * dice.span(0.6, 1.) + Vec3::Z * up).normalize();
            let len = long * (0.62 - 0.32 * t) * dice.span(0.8, 1.2);
            wood.side.push(limb(
                p,
                to,
                len,
                0.7 * r,
                k.lift * 0.6,
                0.12 + 0.3 * crook,
                dice,
            ));
        }
        wood.main.push(l);
    }
    wood
}

/// Bark lies in the left half of the picture and repeats upward.
/// `roots` swells the foot into arms: their number, the height they reach and
/// how far they stand out.
fn tube(
    b: &mut Build,
    l: &Limb,
    sides: u32,
    tile: f32,
    skip: usize,
    roots: Option<(f32, f32, f32)>,
) {
    let mut up = Vec3::Z.cross((l[1].0 - l[0].0).normalize_or(Vec3::Z));
    if up.length_squared() < 1e-4 {
        up = Vec3::X;
    }
    let first = b.0.positions.len() as u32;
    let mut run = 0.;
    let mut rows = 0;
    let last = l.len() - 1;
    for i in 0..l.len() {
        if i > 0 {
            run += l[i].0.distance(l[i - 1].0);
        }
        if i != last && i % skip != 0 {
            continue;
        }
        let d = (l[(i + 1).min(last)].0 - l[i.saturating_sub(1)].0).normalize_or(Vec3::Z);
        let x = (up - d * up.dot(d)).normalize_or(d.any_orthonormal_vector());
        up = x;
        let y = d.cross(x);
        for k in 0..=sides {
            let a = k as f32 / sides as f32;
            let n = x * (a * TAU).cos() + y * (a * TAU).sin();
            let r = match roots {
                Some((count, high, far)) => {
                    let low = (1. - (l[i].0.z - l[0].0.z) / high).max(0.);
                    let turn = n.y.atan2(n.x) * count;
                    let arm = (0.5 + 0.5 * (turn + (turn * 0.4).sin()).cos()).powi(2);
                    l[i].1 * (1. + far * low.powi(3) * (1.25 * arm - 0.1) + 0.2 * far * low * arm)
                }
                None => l[i].1,
            };
            let u = 0.012 + 0.476 * a;
            b.point(l[i].0 + n * r, n, vec2(u, -run / tile));
        }
        rows += 1;
    }
    let w = sides + 1;
    for r in 0..rows - 1 {
        for k in 0..sides {
            let a = first + r * w + k;
            b.face(a, a + 1, a + w + 1);
            b.face(a, a + w + 1, a + w);
        }
    }
}
/// Leaves lie in the right half, three kinds and a dark mass.
fn leaf_uv(row: usize, x: f32, y: f32) -> Vec2 {
    vec2(
        0.512 + 0.476 * x.clamp(0., 1.),
        (row as f32 + 0.04 + 0.92 * y.clamp(0., 1.)) * 0.25,
    )
}
/// One mass of leaves.
pub(super) struct Blob {
    pub at: Vec3,
    pub r: Vec3,
}
fn blob(
    b: &mut Build,
    m: &Blob,
    divide: u32,
    rough: f32,
    seed: u32,
    center: Vec3,
    place: impl Fn(f32, f32) -> Vec2,
) {
    let (p, f) = ball(divide);
    let first = b.0.positions.len() as u32;
    for q in &p {
        let bump = 1. + rough * fbm(*q * 2.1 + m.at * 3., 2, seed);
        // Flat below, as growth looks for light.
        let low = if q.z < -0.35 { 0.75 } else { 1. };
        let at = m.at + *q * m.r * bump * vec3(1., 1., low);
        let n = *q / m.r;
        let n = n.normalize_or(Vec3::Z) + (at - center).normalize_or(Vec3::Z) * 0.35;
        // Tops are lighter than undersides.
        let shade = 0.5 + 0.5 * q.z;
        b.point(
            at,
            n,
            place(0.5 + 0.48 * q.x * (1. - 0.4 * q.y), 1. - shade),
        );
    }
    for t in f {
        b.face(first + t[0], first + t[1], first + t[2]);
    }
}

pub(super) fn run(s: &mut Scene, name: &str, kind: &str, rest: &[&str]) -> Res<()> {
    let k = KINDS.iter().find(|k| k.name == kind).ok_or_else(|| {
        let names: Vec<_> = KINDS.iter().map(|k| k.name).collect();
        format!("tree ID {}", names.join("|"))
    })?;
    let mut o = Options::parse(
        rest,
        &[
            "height", "seed", "season", "leaves", "spread", "form", "tint", "tris", "at", "fruit",
            "bend", "roots", "moss",
        ],
    )?;
    let h = o.number("height", 0.05, 200.)?.unwrap_or(k.height);
    let seed = o.count("seed", 0, 1 << 30)?.unwrap_or(1) as u32;
    let full = o.number("leaves", 0., 2.)?.unwrap_or(1.);
    let spread = o.number("spread", 0.3, 3.)?.unwrap_or(1.);
    let tris = o.count("tris", 60, 60_000)?;
    let crook = o.number("bend", 0., 1.)?.unwrap_or(match k.name {
        "oak" | "cherry" | "willow" => 0.25,
        "cypress" => 0.45,
        "dead" => 0.5,
        _ => 0.,
    });
    let old = if k.name == "cypress" { 1. } else { 0.4 };
    let roots = o.number("roots", 0., 1.)?;
    let moss = match o.take("moss") {
        None => (k.name == "cypress").then_some((0.5, None)),
        Some(v) => {
            let (much, color) = v.split_once(':').map_or((v, None), |(a, c)| (a, Some(c)));
            let color = color.map(|c| crate::parse::hex_linear(c).map(Vec3::from));
            let much = crate::parse::bounded(much, 0., 1., "moss")?;
            (much > 0.).then_some((much, color.transpose()?))
        }
    };
    let place_at = at(&mut o)?;
    let fruit = match o.take("fruit") {
        Some(v) => {
            let (color, count) = v.split_once(',').unwrap_or((v, "18"));
            let count = count
                .parse::<usize>()
                .ok()
                .filter(|n| (1..=200).contains(n));
            let color = Vec3::from(crate::parse::hex_linear(color)?);
            Some((color, count.ok_or("fruit=RRGGBB[,COUNT]")?))
        }
        None => None,
    };
    let form = match o.take("form") {
        Some("leafy") => Form::Leafy,
        Some("puffy") => Form::Puffy,
        Some("facet") => Form::Facet,
        Some("voxel") => Form::Voxel,
        Some(_) => return Err("form=leafy|puffy|facet|voxel".into()),
        None => match s.style {
            Some(style::Style::Cartoon) => Form::Puffy,
            Some(style::Style::LowPoly | style::Style::Psx) => Form::Facet,
            Some(style::Style::Voxel | style::Style::Pixel) => Form::Voxel,
            _ => Form::Leafy,
        },
    };
    let season = o.take("season").unwrap_or("summer");
    let hex =
        |c: u32| Vec3::from([c >> 16, c >> 8, c].map(|c| crate::media::srgb_to_linear_u8(c as u8)));
    let color = match season {
        "summer" => hex(k.green),
        "spring" => hex(k.green).lerp(vec3(0.42, 0.62, 0.1), 0.35),
        "autumn" => hex(k.autumn),
        "winter" => hex(k.green),
        _ => return Err("season=summer|spring|autumn|winter".into()),
    };
    let color = tint(&mut o)?.unwrap_or(color);
    let evergreen = matches!(k.crown, Crown::Cone | Crown::Palm);
    let bare = k.leaf[0] == 0. || full == 0. || season == "winter" && !evergreen;
    let winter = season == "winter" && form != Form::Voxel && k.crown != Crown::Palm;
    let budget = tris.unwrap_or(match (form, bare) {
        (Form::Leafy, false) => 7000,
        (Form::Leafy, true) => 2500,
        (Form::Puffy, _) => 2400,
        (Form::Facet, false) if k.crown == Crown::Palm => 1500,
        (Form::Facet, false) if k.crown != Crown::Cone => 2600,
        _ => 700,
    });
    let mut dice = Dice::new(seed, k.name.len() as u32 * 7919 + k.branches as u32);
    // Moss hangs in a part of its own, within the same budget.
    let hangs = if moss.is_some() { budget / 6 } else { 0 };
    let budget = budget - hangs;
    let mut wood = grow(k, h, spread, crook, &mut dice);
    let tile = 0.16 * h.max(0.5);
    let rich = form == Form::Leafy && budget >= 3000;
    // Boughs of a solid conifer would only poke through it, and side branches
    // hide inside a dense crown.
    let boughs = k.crown != Crown::Palm && (k.crown != Crown::Cone || form == Form::Leafy);
    let twigs = form == Form::Leafy || bare;
    let timber = |level: usize| {
        let mut b = Build::default();
        let (trunk, bough) = [(25, 6), (9, 4), (5, 3), (4, 3), (3, 3)][level];
        let step = [1, 2, 3, 6, 12][level];
        for l in &wood.trunk {
            let arms = matches!(k.crown, Crown::Round | Crown::Hang) || roots.is_some();
            let far = roots.unwrap_or(old);
            let high = (0.1 + 0.075 * far) * h;
            let arms = (arms && trunk > 6).then_some((5., high, 0.4 + 1.5 * far));
            tube(&mut b, l, trunk, tile, step, arms);
        }
        if boughs {
            for l in wood.main.iter().step_by(if level > 3 { 2 } else { 1 }) {
                tube(&mut b, l, bough, tile, step.min(5), None);
            }
        }
        if twigs && level < 3 {
            let step = if bare && level < 2 { 2 } else { 5 };
            for l in wood.side.iter().step_by(level.max(1)) {
                // Between leaves only the start of a twig is seen.
                let l = &if bare { l.clone() } else { l[..4].to_vec() };
                tube(
                    &mut b,
                    l,
                    if bare && level < 2 { 4 } else { 3 },
                    tile,
                    step,
                    None,
                );
            }
        }
        b
    };
    // Wood may use this many triangles, the leaves get the rest.
    let share = if winter && bare {
        budget - (wood.main.len() * DRIFT_TRIS).min(budget / 3)
    } else if bare {
        budget
    } else {
        budget * 2 / 5
    };
    let mut detail = 0;
    let mut b = Build::default();
    if k.crown == Crown::Palm && form != Form::Voxel {
        b = palm(&wood, h, budget, if bare { 0. } else { full }, &mut dice);
    } else if form != Form::Voxel {
        for level in usize::from(!rich)..5 {
            detail = level;
            b = timber(level);
            if b.faces() <= share {
                break;
            }
        }
    }
    if winter && boughs {
        let needles = !bare;
        let room = budget.saturating_sub(b.faces());
        let limit = if needles { room * 2 / 5 } else { room };
        let step = [1, 2, 3, 5, 5][detail];
        let mut snow = Dice::new(seed, 397);
        let stride = if detail > 3 { 2 } else { 1 };
        let limbs = wood
            .main
            .iter()
            .step_by(stride)
            .filter(|l| needles || along(l, 0.3).2.z < 0.92)
            .collect::<Vec<_>>();
        let count = (limit / DRIFT_TRIS).min(limbs.len());
        for i in 0..count {
            let l = limbs[((2 * i + 1) * limbs.len()) / (2 * count)];
            let path = l
                .iter()
                .copied()
                .enumerate()
                .filter_map(|(j, p)| (j % step == 0 || j + 1 == l.len()).then_some(p))
                .collect();
            snow_branch(&mut b, &path, needles, h, &mut snow);
        }
    }
    let crown = {
        let ends: Vec<Vec3> = wood.main.iter().map(|l| along(l, 0.75).0).collect();
        ends.iter().sum::<Vec3>() / ends.len() as f32
    };
    let mut blobs = vec![];
    if !bare && !matches!(k.crown, Crown::Palm) {
        if k.crown == Crown::Cone {
            let layers = if matches!(form, Form::Leafy | Form::Voxel) {
                0
            } else {
                5
            };
            for i in 0..layers {
                let t = i as f32 / layers as f32;
                let z = (k.bare + (0.9 - k.bare) * t) * h;
                let r = k.reach * h * spread * (1.02 - t);
                skirt(
                    &mut b,
                    wood.trunk[0].as_slice(),
                    z,
                    r,
                    h * 0.3 * (1. - 0.4 * t),
                    form,
                    seed ^ i,
                    winter.then_some(t),
                );
            }
        } else {
            // A swamp tree carries flat tiers with air between them.
            let airy = if k.name == "cypress" { 0.74 } else { 1. };
            let big = 0.62 * airy * k.reach * h * spread.sqrt() * full.sqrt();
            for (i, l) in wood.main.iter().enumerate() {
                let (p, ..) = along(l, 0.82);
                let r = big * dice.span(0.62, 0.95) * if i % 3 == 0 { 1.1 } else { 0.9 };
                let r = if form == Form::Leafy { 0.62 * r } else { r };
                blobs.push(Blob {
                    at: p,
                    r: vec3(r, r, if k.name == "cypress" { 0.5 } else { 0.82 } * r),
                });
            }
            // The middle, so no light falls through.
            let r = big * if form == Form::Leafy { 0.8 } else { 1.15 };
            blobs.push(Blob {
                at: crown + Vec3::Z * 0.15 * r,
                r: vec3(r, r, 0.9 * r),
            });
        }
    }
    let crown = if k.crown == Crown::Cone {
        vec3(0., 0., 0.4 * h)
    } else {
        crown - Vec3::Z * 0.1 * h
    };
    match form {
        Form::Voxel => {
            voxels(&mut b, &wood, &blobs, k, h, bare);
        }
        Form::Leafy => {
            let divide = u32::from(80 * blobs.len() * 4 < budget);
            for (i, m) in blobs.iter().enumerate() {
                let small = Blob {
                    at: m.at,
                    r: m.r * 0.76,
                };
                blob(
                    &mut b,
                    &small,
                    divide,
                    0.35,
                    seed ^ i as u32,
                    crown,
                    mass_uv,
                );
            }
            if !bare && k.crown != Crown::Palm {
                cards(&mut b, k, &wood, &blobs, h, budget, full, crown, &mut dice);
            }
        }
        Form::Facet if !blobs.is_empty() => {
            b.facet();
            let hang = if k.crown == Crown::Hang { 432 } else { 0 };
            let room = budget.saturating_sub(b.faces());
            let leaves = room.saturating_sub(hang.min(room / 3));
            canopy::crown(&mut b, &blobs, leaves, 0.032 * h.max(1.5), seed);
            if hang > 0 {
                let mut s = Build::default();
                strands(&mut s, &blobs, wood.main.len(), h, room - leaves, &mut dice);
                s.facet();
                let first = b.0.positions.len() as u32;
                b.0.positions.extend(s.0.positions);
                b.0.normals.extend(s.0.normals);
                b.0.uvs.extend(s.0.uvs);
                b.0.indices.extend(s.0.indices.iter().map(|i| i + first));
            }
        }
        _ => {
            let each = budget.saturating_sub(b.faces()) / blobs.len().max(1);
            let divide = match each {
                0..80 => 0,
                _ if form == Form::Facet => 1,
                80..300 => 1,
                _ => 2,
            };
            let rough = if form == Form::Facet { 0.5 } else { 0.28 };
            for (i, m) in blobs.iter().enumerate() {
                blob(&mut b, m, divide, rough, seed ^ i as u32, crown, |x, y| {
                    leaf_uv(3, x, y)
                });
            }

            if k.crown == Crown::Hang && !bare {
                let room = budget.saturating_sub(b.faces());
                strands(&mut b, &blobs, wood.main.len(), h, room, &mut dice);
            }
            if form == Form::Facet {
                b.facet();
            }
        }
    }
    if k.crown == Crown::Bush {
        // It lies on the ground, not in it.
        let old = std::mem::take(&mut b.0.indices);
        for t in old.as_chunks::<3>().0 {
            if t.iter().any(|i| b.0.positions[*i as usize][2] > 0.) {
                b.0.indices.extend(t);
            }
        }
        b.0.positions.iter_mut().for_each(|p| p[2] = p[2].max(0.));
    }
    // The height asked for is the height of the whole tree with its crown.
    let top = b.0.positions.iter().fold(0f32, |a, p| a.max(p[2]));
    if k.crown != Crown::Bush && top > 0.1 * h {
        let fit = h / top;
        for p in &mut b.0.positions {
            *p = (Vec3::from(*p) * fit).into();
        }
        for l in [&mut wood.trunk, &mut wood.main, &mut wood.side] {
            for (p, r) in l.iter_mut().flatten() {
                *p *= fit;
                *r *= fit;
            }
        }
        for m in &mut blobs {
            m.at *= fit;
            m.r *= fit;
        }
    }
    let count = b.faces();
    let bark = hex(k.bark.1);
    let key = color.to_array().map(f32::to_bits).into_iter();
    let key = key.fold(form as u32 * 2 + u32::from(bare), |a, b| mix32(a ^ b));
    let key = if winter { mix32(key ^ 0x534e4f57) } else { key };
    let mat = foliage::shared(s, format!("{}_{key:08x}", k.name), || {
        if form == Form::Leafy && !bare && k.crown != Crown::Palm {
            leafy(k, bark, color, tile, winter)
        } else {
            let mut m = skin(k, bark, color, tile, form, 7, winter);
            if matches!(k.crown, Crown::Palm | Crown::Hang) && form != Form::Voxel {
                foliage::two_sided(&mut m);
            }
            m
        }
    });
    place(s, name, b.finish()?, mat, place_at)?;
    let mut hung = String::new();
    if let Some((much, color)) = moss {
        let color = color.unwrap_or(hex(0x8f9c78));
        let n = beard(
            s,
            name,
            &wood,
            h,
            (much, hangs),
            color,
            form,
            place_at,
            seed,
        )?;
        hung = format!(", {n} strands of moss in {name}.moss");
    }
    if let Some((color, n)) = fruit
        && !blobs.is_empty()
    {
        // Painted twigs reach past the masses they grow from.
        let grow = match form {
            Form::Leafy => 1.06,
            Form::Facet => 0.86,
            _ => 1.,
        };
        blobs.iter_mut().for_each(|m| m.r *= grow);
        let id = format!("{name}.fruit");
        let n = canopy::fruit(s, &id, &blobs, (color, n), 0.016 * h, place_at, seed)?;
        hung += &format!(", {n} fruit in {id}");
    }
    say(format!(
        "tree {name}: {kind} {h:.1} m high, {count} triangles, one mesh and one texture{hung}"
    ));
    Ok(())
}

/// Moss that hangs in tufts of long and short strands below the branches.
#[allow(clippy::too_many_arguments)]
fn beard(
    s: &mut Scene,
    name: &str,
    wood: &Wood,
    h: f32,
    (much, room): (f32, usize),
    color: Vec3,
    form: Form,
    place_at: Vec3,
    seed: u32,
) -> Res<usize> {
    let drawn = form != Form::Leafy;
    let mut dice = Dice::new(seed, 2203);
    let each = 7;
    let tufts = ((room as f32 * much.sqrt() * 1.2) as usize / (each * 5)).max(3);
    let mut b = Build::default();
    let limbs: Vec<&Limb> = wood.main.iter().chain(&wood.side).collect();
    let mut made = 0;
    for i in 0..tufts {
        let l = limbs[if i < wood.main.len() {
            i
        } else {
            (dice.next() * limbs.len() as f32) as usize % limbs.len()
        }];
        let (p, r, d) = along(l, dice.span(0.35, 0.95));
        let long = h * dice.span(0.07, 0.2) * (0.6 + 0.8 * much);
        for _ in 0..each {
            let along = d * dice.span(-0.035, 0.035) * h;
            let foot = p + along + dice.ball() * vec3(0.012, 0.012, 0.) * h - Vec3::Z * 0.6 * r;
            // A few long ones among many short.
            let long = (long * (0.3 + 0.9 * dice.next().powi(2))).min(0.8 * foot.z);
            let a = dice.span(0., PI);
            let side = vec3(a.cos(), a.sin(), 0.);
            let n = vec3(-side.y, side.x, 0.);
            let wide = h * dice.span(0.004, 0.0085) * if drawn { 1.5 } else { 2.2 };
            let sway = dice.ball() * vec3(0.12, 0.12, 0.) * long;
            let cell = (dice.next() * 4.) as usize % 4;
            let mut last = [0; 2];
            for j in 0..3 {
                let t = j as f32 / 3.;
                let mid = foot - Vec3::Z * long * t + sway * (t * 4.).sin();
                let w = wide * [0.55, 1., 0.7][j];
                let row = [-1f32, 1.].map(|x| {
                    let uv = vec2((cell as f32 + 0.5 + 0.42 * x) / 4., 0.02 + 0.96 * t);
                    b.point(mid + side * x * w, n + side * x * 0.5 + Vec3::Z * 0.4, uv)
                });
                if j > 0 {
                    b.face(last[0], row[1], row[0]);
                    b.face(last[0], last[1], row[1]);
                }
                last = row;
            }
            let tip = foot - Vec3::Z * long + sway * 0.5;
            let uv = vec2((cell as f32 + 0.5) / 4., 0.98);
            let tip = b.point(tip, n + Vec3::Z * 0.4, uv);
            b.face(last[0], last[1], tip);
            made += 1;
        }
    }
    let side = 128;
    let mut m = picture(side, 1., |x, y| {
        let cell = x * 4 / side;
        let t = y as f32 / side as f32;
        let c = canopy::kin(color, [-8., 5., 0., 12.][cell], 1., 0.72 + 0.4 * t);
        let q = vec3(x as f32 * 0.55, y as f32 * 0.035, 0.);
        let fiber = if drawn { 0. } else { noise(q, 91) };
        (c * (1. + 0.45 * fiber), 0., 0.95)
    });
    m.maps = Default::default();
    m.roughness = 0.95;
    foliage::two_sided(&mut m);
    if !drawn {
        // Fibers with gaps between them and a ragged rim.
        let mut finish = (**m.finish.as_ref().unwrap()).clone();
        let mask = (0..side * side).map(|i| {
            let (x, y) = (i % side, i / side);
            let q = (x % (side / 4)) as f32 / (side / 4) as f32 * 2. - 1.;
            let f = fbm(vec3(x as f32 * 0.42, y as f32 * 0.05, 3.), 2, 17);
            let keep = 0.75 - q.abs() * 0.75 + 0.75 * f;
            if keep > 0.12 { 255 } else { 0 }
        });
        finish.cutout = Some(Arc::new(crate::Texture {
            width: side as u32,
            height: side as u32,
            rgb: mask.collect(),
        }));
        m.finish = Some(Arc::new(finish));
    }
    let id = format!("{name}.moss");
    let mat = s.alloc_generated(&id, m)?;
    place(s, &id, b.finish()?, mat, place_at)?;
    Ok(made)
}

/// Long sprays that hang from the outer third of the crown.
fn strands(b: &mut Build, blobs: &[Blob], mains: usize, h: f32, room: usize, dice: &mut Dice) {
    let strands = (room / 6).min(72);
    for i in 0..strands {
        let m = &blobs[i % mains];
        let a = m.at.y.atan2(m.at.x) + dice.span(-0.84, 0.84);
        let width = h * dice.span(0.034, 0.061);
        let side = vec3(a.sin(), -a.cos(), 0.);
        let n = side.cross(-Vec3::Z);
        let base = m.at + n * m.r.x * 0.67;
        let drop = (h * dice.span(0.44, 0.72)).min(base.z * 0.93);
        for j in 0..4 {
            let t = j as f32 / 3.;
            let mid = base - Vec3::Z * t * drop + n * (t * 2.16).sin() * width * 1.65;
            for sign in [-1., 1.] {
                let v = b.point(
                    mid + side * sign * width * (1. - t.powi(2) * 0.96),
                    n,
                    leaf_uv(3, 0.5 + sign * 0.4, t),
                );
                if j > 0 && sign > 0. {
                    b.face(v - 3, v - 2, v);
                    b.face(v - 3, v, v - 1);
                }
            }
        }
    }
}

/// A layer of a conifer: a ragged cone around the trunk.
#[allow(clippy::too_many_arguments)]
fn skirt(
    b: &mut Build,
    trunk: &[(Vec3, f32)],
    z: f32,
    r: f32,
    high: f32,
    form: Form,
    seed: u32,
    snow: Option<f32>,
) {
    let limb = trunk.to_vec();
    let top = limb.last().unwrap().0.z.max(1e-3);
    let mid = along(&limb, z / top).0;
    let high = if snow.is_some() && z + high > 0.88 * top {
        high.max(top - z)
    } else {
        high
    };
    let tip = along(&limb, ((z + high) / top).min(1.)).0.with_z(z + high);
    let n = if form == Form::Facet { 9 } else { 18 };
    let mut dice = Dice::new(seed, 77);
    let turn = dice.span(0., TAU);
    let first = b.point(tip, Vec3::Z, leaf_uv(3, 0.5, 0.));
    let under = b.point(
        mid.with_z(z + 0.25 * high),
        Vec3::NEG_Z,
        leaf_uv(3, 0.5, 1.),
    );
    for i in 0..=n {
        let a = turn + (i % n) as f32 / n as f32 * TAU;
        let index = if snow.is_some() { i % n } else { i };
        let ragged = if index % 2 == 0 { 1. } else { 0.78 };
        let mut d = Dice::new(seed ^ (i % n), 5);
        let r = r * ragged * d.span(0.9, 1.1);
        let out = vec3(a.cos(), a.sin(), 0.);
        let p = mid.with_z(z - 0.06 * high * ragged) + out * r;
        b.point(
            p,
            out + Vec3::Z * 0.7,
            leaf_uv(3, i as f32 / n as f32, 0.62),
        );
    }
    for i in 0..n {
        let k = under + 1 + i;
        b.face(first, k, k + 1);
        b.face(under, k + 1, k);
    }
    if let Some(load) = snow {
        let edge = (0..n)
            .map(|i| Vec3::from(b.0.positions[(under + 1 + i) as usize]))
            .collect::<Vec<_>>();
        snow_cap(b, tip, &edge, high, load, seed);
    }
}

// Snow uses spare space on the same atlas as the wood. Needle cards
// occupy the first 88 percent, while a solid pine only uses the last row.
fn snow_uv(needles: bool, x: f32, shade: f32) -> Vec2 {
    vec2(
        0.55 + 0.4 * x,
        if needles { 0.898 } else { 0.28 } + 0.082 * shade,
    )
}

fn frost(t: f32) -> Vec3 {
    vec3(0.91, 0.97, 1.).lerp(vec3(0.49, 0.66, 0.83), t.clamp(0., 1.))
}

fn snow_cap(b: &mut Build, tip: Vec3, edge: &[Vec3], high: f32, load: f32, seed: u32) {
    let mut dice = Dice::new(seed, 401);
    let upper = b.point(
        tip + Vec3::Z * high * (0.046 + 0.063 * load),
        Vec3::Z,
        snow_uv(false, 0.5, 0.),
    );
    let inner = b.point(
        tip - Vec3::Z * high * 0.32,
        -Vec3::Z,
        snow_uv(false, 0.5, 1.),
    );
    let n = edge.len() as u32;
    for (i, &p) in edge.iter().enumerate() {
        let t = dice.span(0.60, 0.84) + load * 0.146;
        let out = (p - tip).with_z(0.).normalize_or(Vec3::X);
        let rim = tip.lerp(p, t);
        let x = i as f32 / n as f32;
        let depth = high * dice.span(0.064, 0.116) * (0.87 + load * 0.56);
        b.point(
            rim + Vec3::Z * depth,
            out + Vec3::Z,
            snow_uv(false, x, 0.18),
        );
        b.point(
            rim + out * depth * 0.27 + Vec3::Z * depth * 0.29,
            out,
            snow_uv(false, x, 0.46),
        );
        b.point(
            rim - Vec3::Z * depth * 0.27,
            -Vec3::Z,
            snow_uv(false, x, 0.96),
        );
    }
    for i in 0..n {
        let a = inner + 1 + i * 3;
        let c = inner + 1 + (i + 1) % n * 3;
        b.face(upper, a, c);
        b.face(inner, c + 2, a + 2);
        for j in 0..2 {
            b.face(a + j, a + j + 1, c + j);
            b.face(c + j, a + j + 1, c + j + 1);
        }
    }
}

// Lay a tapered drift along the actual bough. Bare branches only catch
// a narrow ridge, needle sprays support snow well beyond the wood.
fn snow_branch(b: &mut Build, limb: &Limb, needles: bool, h: f32, dice: &mut Dice) {
    let start = dice.span(0.06, 0.23);
    let end = if needles {
        dice.span(0.86, 1.0)
    } else {
        dice.span(0.54, 0.84)
    };
    let long = limb[0].0.distance(limb.last().unwrap().0);
    let first = b.0.positions.len() as u32;
    let load = dice.span(0.68, 1.16) * (0.74 + 0.63 * limb[0].0.z / h);
    for (t, f) in [(start, 0.48), ((start + end) * 0.5, 1.), (end, 0.32)] {
        let (p, r, d) = along(limb, t);
        let across = Vec3::Z.cross(d).normalize_or(Vec3::X);
        let up = d.cross(across);
        let (p, w, depth) = if needles {
            let w = (0.31 * long + 0.029 * h) * load;
            (
                p + up * h * 0.023 + d * t * t * h * 0.097,
                w,
                0.036 * h * load,
            )
        } else {
            (p + up * r * 0.78, 1.02 * r, r * 0.71)
        };
        for (x, y) in [(0., -0.65), (1., 0.), (0.51, 0.91), (-0.53, 1.), (-1., 0.)] {
            b.point(
                p + (across * w * x + up * depth * y) * f,
                across * x + up * y,
                snow_uv(needles, 0.1 + 0.8 * t + 0.063 * x, 0.56 - 0.44 * y),
            );
        }
    }
    for i in 0..5 {
        let a = first + i;
        let c = first + (i + 1) % 5;
        for j in [0, 5] {
            b.face(a + j, c + j, c + j + 5);
            b.face(a + j, c + j + 5, a + j + 5);
        }
        if i > 0 && i < 4 {
            b.face(first, c, a);
            b.face(first + 10, a + 10, c + 10);
        }
    }
}

/// Palm leaves: two rows of leaflets along every rib.
/// Leaf scars flare just below each ring. Save most of the budget for pinnae.
fn palm(wood: &Wood, h: f32, budget: usize, full: f32, dice: &mut Dice) -> Build {
    let mut b = Build::default();
    let sides = (budget / 190).clamp(3, 14);
    let rings = (budget / (sides * 16)).clamp(1, 19);
    let path = &wood.trunk[0];
    let mut trunk = vec![];
    for j in 0..=rings {
        let t = j as f32 / rings as f32;
        if j > 0 {
            let (p, r, _) = along(path, t - 0.12 / rings as f32);
            trunk.push((p, r * 1.23));
        }
        let (p, r, _) = along(path, t);
        trunk.push((p, r));
    }
    tube(&mut b, &trunk, sides as u32, h * 0.31, 1, None);
    for p in &mut b.0.positions {
        p[2] = p[2].max(0.);
    }
    if full == 0. {
        return b;
    }
    if budget >= 360 {
        let (points, faces) = ball(u32::from(budget >= 3000));
        for j in 0..4 {
            let a = j as f32 * 2.4;
            let p = along(path, dice.span(0.914, 0.96)).0 + vec3(a.cos(), a.sin(), 0.) * h * 0.029;
            let start = b.0.positions.len() as u32;
            for &n in &points {
                b.point(
                    p + n * vec3(0.021, 0.021, 0.028) * h,
                    n,
                    leaf_uv(3, 0.5 + n.x * 0.4, 0.5 - n.z * 0.45),
                );
            }
            for &[x, y, z] in &faces {
                b.face(start + x, start + y, start + z);
            }
        }
    }
    let fronds = ((9. + 3. * full) as usize)
        .min(wood.main.len())
        .min((budget - b.faces()) / 6);
    let each = (budget - b.faces()) / fronds;
    let spans = (each / 13).clamp(1, 10).min((each - 4) / 2);
    let rich = each > 145;
    let pairs = ((each - 2 * spans) / if rich { 6 } else { 4 }).min((20. + 14. * full) as usize);
    for (j, l) in wood.main.iter().take(fronds).enumerate() {
        let rib: Limb = (0..=spans)
            .map(|i| {
                let (p, r, _) = along(l, i as f32 / spans as f32);
                (p, r)
            })
            .collect();
        let turn = along(&rib, 0.).2;
        let side = turn.cross(Vec3::Z).normalize_or(Vec3::X);
        let tone = if j < 4 {
            1
        } else if j >= 9 {
            2
        } else {
            0
        };
        let mut last: Option<[u32; 2]> = None;
        for i in 0..=spans {
            let t = i as f32 / spans as f32;
            let (p, r, d) = along(&rib, t);
            let now = [-1., 1.].map(|s| {
                b.point(
                    p + side * r * s,
                    side.cross(d),
                    leaf_uv(2, t, 0.5 + s * 0.07),
                )
            });
            if let Some([a, c]) = last {
                b.face(a, c, now[1]);
                b.face(a, now[1], now[0]);
            }
            last = Some(now);
        }
        for i in 0..pairs {
            for sign in [-1., 1.] {
                let t = 0.08 + 0.9 * (i as f32 + dice.span(0.27, 0.72)) / pairs as f32;
                let (p, _, d) = along(&rib, t);
                let up = side.cross(d);
                let long = h * 0.118 * (PI * (0.09 + 0.89 * t)).sin().sqrt() * dice.span(0.88, 1.1);
                let run =
                    (side * sign + d * (0.42 + t * 1.1) - up * dice.span(0.04, 0.33)).normalize();
                let width = (l[0].0.distance(l.last().unwrap().0) / pairs as f32).min(0.04 * h)
                    * dice.span(0.79, 1.12);
                let cross = run.cross(up).normalize_or(d);
                let row = if dice.next() < 0.23 {
                    (tone + 1) % 3
                } else {
                    tone
                };
                let point = |b: &mut Build, u: f32, v: f32| {
                    let curve = run * u - Vec3::Z * (0.41 * u * u);
                    let n = up + run * (u * 0.56) + cross * v * 0.38;
                    b.point(
                        p + curve * long + cross * width * v,
                        n,
                        leaf_uv(row, u, v + 0.5),
                    )
                };
                let a = point(&mut b, 0., 0.);
                let c = point(&mut b, 0.43, 0.5);
                let e = point(&mut b, 0.43, -0.5);
                let tip = point(&mut b, 1., 0.);
                if rich {
                    let root = point(&mut b, 0., 0.26);
                    b.face(a, root, c);
                }
                b.face(a, c, tip);
                b.face(a, tip, e);
            }
        }
    }
    b
}

/// The two twigs lie above each other in the right half of the picture, the
/// inside of the crown below them.
fn twig_uv(row: usize, flip: bool) -> [Vec2; 2] {
    let v = 0.44 * row as f32;
    let (a, b) = (vec2(0.512, v + 0.003), vec2(0.988, v + 0.437));
    if flip {
        [vec2(b.x, a.y), vec2(a.x, b.y)]
    } else {
        [a, b]
    }
}
fn mass_uv(x: f32, y: f32) -> Vec2 {
    vec2(
        0.512 + 0.476 * x.clamp(0., 1.),
        0.89 + 0.105 * y.clamp(0., 1.),
    )
}
#[allow(clippy::too_many_arguments)]
fn cards(
    b: &mut Build,
    k: &Kind,
    wood: &Wood,
    blobs: &[Blob],
    h: f32,
    budget: usize,
    full: f32,
    crown: Vec3,
    dice: &mut Dice,
) {
    let count = budget.saturating_sub(b.faces()) / 4;
    if count == 0 {
        return;
    }
    let most = if k.crown == Crown::Cone { 1.4 } else { 2.2 };
    // Fewer cards grow larger, so the crown stays as dense.
    let grow = (850. / count as f32).powf(0.4).clamp(0.55, most) * full.sqrt();
    let tall = k.card * h * grow;
    let size = vec2(1.08, 1.) * tall;
    match k.crown {
        Crown::Cone => {
            let reach = |l: &Limb| l[0].0.distance(l[5].0);
            let most = wood.main.iter().map(reach).fold(1e-6, f32::max);
            // Short branches at the top get finer twigs, and more for their size.
            let share = |l: &Limb| (reach(l) / most).max(0.05).powf(0.7);
            let total: f32 = wood.main.iter().map(share).sum();
            // The leader ends in upright twigs.
            let tip = (count / 24).clamp(3, 10);
            let count = count.saturating_sub(tip);
            if let Some(l) = wood.trunk.first() {
                for i in 0..tip {
                    let (p, _, d) = along(l, 0.99 - 0.075 * i as f32 / tip as f32);
                    let a = i as f32 * 2.4;
                    let side = vec3(a.cos(), a.sin(), 0.);
                    let open = 0.12 + 0.75 * i as f32 / tip as f32;
                    let to = (d + side * open).normalize_or(Vec3::Z);
                    let size = size * (0.42 + 0.16 * i as f32 / tip as f32);
                    let uv = twig_uv(0, i % 2 == 0);
                    card(b, p, to, side, size, uv, (side + Vec3::Z).normalize());
                }
            }
            for l in &wood.main {
                let long = share(l);
                let small = 0.55 + 0.45 * reach(l) / most;
                let n = ((count as f32 * long / total) as usize).max(1);
                for i in 0..n {
                    let t = 0.08 + 0.86 * (i as f32 + dice.next()) / n as f32;
                    let (p, _, d) = along(l, t);
                    let side = d.cross(Vec3::Z).normalize_or(Vec3::X);
                    let a = dice.span(-1.2, 1.2) * (1.1 - 0.75 * t);
                    let to =
                        (d * a.cos() + side * a.sin() - Vec3::Z * dice.span(0.1, 0.5)).normalize();
                    let up = (side.cross(d) + dice.ball() * 0.3).normalize_or(Vec3::Z);
                    let up = if up.z < 0. { -up } else { up };
                    let soft = ((p - crown) * vec3(1., 1., 0.3)).normalize_or(up) + Vec3::Z * 0.6;
                    // Close to the stem it is dark.
                    let row = usize::from(t < 0.45);
                    let p = p + Vec3::Z * 0.06 * size.y;
                    let size = size * small * dice.span(0.85, 1.15);
                    let uv = twig_uv(row, dice.next() < 0.5);
                    card(b, p, to, up, size, uv, soft.normalize());
                }
            }
        }
        Crown::Hang => {
            // Long strands fall from the crown, three cards or more each.
            let strands = (count * 6 / 10 / 4).max(6);
            for i in 0..strands {
                let l = &wood.side[i % wood.side.len()];
                let (from, ..) = along(l, dice.span(0.2, 1.));
                let from = from + dice.ball() * 0.06 * h;
                let out = ((from - crown) * vec3(1., 1., 0.)).normalize_or(Vec3::X);
                let low = 0.08 * h + dice.span(0., 0.25) * h;
                let long = (from.z - low).max(0.15 * h);
                let at = |t: f32| {
                    from + out * 0.1 * h * (t * 2.).min(1.) - Vec3::Z * long * t * t.sqrt()
                };
                for j in 0..4 {
                    let (p, q) = (at(j as f32 / 4.), at((j as f32 + 1.) / 4.));
                    let to = (q - p).normalize_or(Vec3::NEG_Z);
                    let n = (out + dice.ball() * 0.6).normalize_or(out);
                    let size = vec2(0.7 * tall, 1.15 * p.distance(q)) * dice.span(0.9, 1.15);
                    let uv = twig_uv(usize::from(dice.next() < 0.3), dice.next() < 0.5);
                    card(b, p, to, n, size, uv, out + Vec3::Z * 0.3);
                }
            }
        }
        _ => {}
    }
    if k.crown == Crown::Cone {
        return;
    }
    let count = if k.crown == Crown::Hang {
        count * 4 / 10
    } else {
        count
    };
    let weight: Vec<f32> = blobs.iter().map(|m| m.r.x * m.r.x).collect();
    let total: f32 = weight.iter().sum();
    for (m, w) in blobs.iter().zip(weight) {
        let n = (count as f32 * w / total) as usize;
        let mut made = 0;
        for _ in 0..n * 4 {
            if made == n {
                break;
            }
            let q = dice.ball().normalize_or(Vec3::Z);
            let far = dice.span(0.86, 1.16);
            let p = m.at + q * m.r * far;
            // Twigs inside another ball stay unseen.
            if blobs
                .iter()
                .any(|o| ((p - o.at) / o.r).length_squared() < 0.72)
            {
                continue;
            }
            made += 1;
            let soft = ((p - crown).normalize_or(q) + q * 0.7).normalize_or(q);
            // Most lie like shingles, some stand out and break the outline.
            let (to, n) = if dice.next() < 0.68 {
                let n = (q + dice.ball() * 0.55).normalize_or(q);
                let to = dice.ball() + q * 0.35 + Vec3::Z * 0.25;
                (
                    (to - n * to.dot(n)).normalize_or(n.any_orthonormal_vector()),
                    n,
                )
            } else {
                let to = (q + dice.ball() * 0.6).normalize_or(q);
                (to, (Vec3::Z + dice.ball() * 0.8).normalize_or(q))
            };
            let row = usize::from(far < 0.95 || q.z < -0.45);
            let size = size * dice.span(0.78, 1.25);
            let uv = twig_uv(row, dice.next() < 0.5);
            card(b, p - to * size.y * 0.5, to, n, size, uv, soft);
        }
    }
}

fn voxels(b: &mut Build, wood: &Wood, blobs: &[Blob], k: &Kind, h: f32, bare: bool) {
    let bush = k.crown == Crown::Bush;
    let u = h / if bush { 6. } else { 14. };
    let mut cells: HashMap<glam::IVec3, bool> = HashMap::new();
    let mut put = |p: Vec3, leaf: bool| {
        let c = (p / u + vec3(0.5, 0.5, 0.)).floor().as_ivec3();
        let e = cells.entry(c).or_insert(leaf);
        *e &= leaf;
    };
    for l in &wood.trunk {
        let top = if k.crown == Crown::Cone && !bare {
            20
        } else {
            28
        };
        for i in 0..=top {
            let p = along(l, i as f32 / 28.).0;
            put(vec3(p.x * 0.3, p.y * 0.3, p.z), false);
        }
    }
    if bare || k.crown == Crown::Palm {
        for l in &wood.main {
            (0..=12).for_each(|i| put(along(l, i as f32 / 12.).0, k.crown == Crown::Palm));
        }
    }
    if k.crown == Crown::Cone && !bare {
        for z in 2..15 {
            let r = k.reach * 14. * (1.05 - z as f32 / 14.5) * if z % 3 == 0 { 1.1 } else { 0.7 };
            let n = r.ceil() as i32;
            for (x, y) in (-n..=n).flat_map(|x| (-n..=n).map(move |y| (x, y))) {
                if vec2(x as f32, y as f32).length() <= r {
                    put(vec3(x as f32, y as f32, z as f32 + 0.5) * u, true);
                }
            }
        }
    }
    for m in blobs {
        let n = (m.r / u).ceil().as_ivec3();
        for z in -n.z..=n.z {
            for y in -n.y..=n.y {
                for x in -n.x..=n.x {
                    let p = vec3(x as f32, y as f32, z as f32) * u;
                    if (p / m.r).length_squared() < 0.9 {
                        put(m.at + p, true);
                    }
                }
            }
        }
    }
    let mut order: Vec<_> = cells.iter().map(|(c, l)| (*c, *l)).collect();
    order.sort_unstable_by_key(|c| c.0.to_array());
    for (c, leaf) in order {
        for (axis, sign) in (0..3).flat_map(|a| [(a, -1), (a, 1)]) {
            let mut n = glam::IVec3::ZERO;
            n[axis] = sign;
            if cells.contains_key(&(c + n)) {
                continue;
            }
            let n = n.as_vec3();
            let (x, y) = (
                n.any_orthonormal_vector(),
                n.cross(n.any_orthonormal_vector()),
            );
            let mid = (c.as_vec3() + vec3(0., 0., 0.5) + n * 0.5) * u;
            let shade = (mix32((c.x * 73 + c.y * 179 + c.z * 283) as u32) % 100) as f32 / 100.;
            let uv = if leaf {
                leaf_uv(3, 0.5, 0.15 + 0.6 * shade)
            } else {
                vec2(0.25, 0.2 * shade)
            };
            let q = [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)]
                .map(|(a, d)| b.point(mid + (x * a + y * d) * 0.5 * u, n, uv));
            b.face(q[0], q[1], q[2]);
            b.face(q[0], q[2], q[3]);
        }
    }
}

/// Bark on the left, three leaves and a leafy mass on the right.
fn skin(
    k: &Kind,
    bark: Vec3,
    green: Vec3,
    tile: f32,
    form: Form,
    seed: u32,
    winter: bool,
) -> Material {
    if matches!(form, Form::Facet | Form::Voxel) {
        let mut m = picture(64, 1., |x, y| {
            if x < 32 {
                return (bark * (0.85 + 0.3 * (y / 8 % 2) as f32), 0., 0.9);
            }
            if winter && y < 32 {
                return (frost((y as f32 / 64. - 0.28) / 0.082), 0., 0.82);
            }
            let row = y / 16;
            let t = (y % 16) as f32 / 16.;
            if k.crown == Crown::Palm {
                let shade = [1., 0.64, 1.42, 1.][row];
                return (
                    if row == 3 {
                        bark * (0.85 - 0.58 * t)
                    } else {
                        green * shade
                    },
                    0.,
                    0.85,
                );
            }
            if form == Form::Facet && k.crown != Crown::Cone {
                return (canopy::palette(green, x - 32, y), 0., 0.9);
            }
            let c = if row == 3 {
                1.2 - 0.55 * t
            } else {
                0.9 + 0.12 * row as f32
            };
            (green * c, 0., 0.9)
        });
        m.maps = Default::default();
        m.roughness = 0.9;
        return m;
    }
    let side = 512;
    let nut = bark;
    let bark = Bark::new(k, bark, tile, seed);
    picture(side, 2. * tile, move |x, y| {
        let (u, v) = (x as f32 / side as f32, y as f32 / side as f32);
        if x < side / 2 {
            return bark.at(vec2(2. * u, v));
        }
        if winter && v < 0.5 {
            return (frost((v - 0.28) / 0.082), 0., 0.82);
        }
        let row = y * 4 / side;
        let (a, c) = (2. * u - 1., (v * 4.).fract() - 0.5);
        let tone = [1., 0.82, 1.2, 1.][row];
        let hue = [
            vec3(1., 1., 1.),
            vec3(0.92, 1., 1.05),
            vec3(1.12, 1., 0.8),
            Vec3::ONE,
        ][row];
        if row < 3 {
            // Veins run forward from the middle.
            let rib = (-(c / 0.025).powi(2)).exp();
            let vein = ((a - c.abs() * 0.9) * 9.).fract();
            let vein = smooth(0.8, 0.95, vein) * (1. - smooth(0.95, 1., vein));
            let light = 0.72 + 0.5 * a + 0.12 * noise(vec3(a * 9., c * 9., row as f32), seed);
            let col = green * hue * tone * light + (green * 0.5 + 0.02) * (0.7 * rib + 0.35 * vein);
            (col, 0.004 * tile * (rib + 0.5 * vein), 0.62)
        } else {
            if k.crown == Crown::Palm {
                return (nut * (0.48 - 0.45 * c), 0., 0.8);
            }
            let deep = 1.05 - 0.75 * (c + 0.5);
            if form == Form::Puffy {
                let soft = 0.07 * noise(vec3(a * 4., c * 3., 1.), seed);
                return (green * (0.32 + 0.85 * deep + soft), 0., 0.85);
            }
            // Light above, dark below, broken up like leaves in shade.
            let p = vec3(a * 11., (c + 0.5) * 11., 3.);
            let cell = crate::scene::coat::noise::cells(p, seed);
            let k = smooth(0.02, 0.3, cell.edge);
            (
                green * deep * (0.4 + 0.6 * k) * (0.75 + 0.5 * cell.id),
                0.03 * tile * k,
                0.8,
            )
        }
    })
}

struct Bark {
    kind: &'static str,
    color: Vec3,
    tile: f32,
    seed: u32,
}
impl Bark {
    fn new(k: &Kind, color: Vec3, tile: f32, seed: u32) -> Self {
        Self {
            kind: k.bark.0,
            color,
            tile,
            seed,
        }
    }
    /// The bark once around a stem. Its last strip fades into what lies before
    /// its first, so the two ends meet without a seam.
    fn at(&self, uv: Vec2) -> (Vec3, f32, f32) {
        let x = (uv.x - 0.024) / 0.952;
        let a = self.strip(x, uv.y);
        let t = smooth(0.84, 1., x);
        if t <= 0. {
            return a;
        }
        let b = self.strip(x - 1., uv.y);
        // What stands higher wins, or the plates would melt together.
        let lead = (a.1 - b.1) / (0.03 * self.tile);
        let t = smooth(0.25, 0.75, t - 0.35 * lead * 4. * t * (1. - t));
        (
            a.0.lerp(b.0, t),
            a.1 + (b.1 - a.1) * t,
            a.2 + (b.2 - a.2) * t,
        )
    }
    fn strip(&self, x: f32, v: f32) -> (Vec3, f32, f32) {
        // A loop through solid noise repeats upward without a seam.
        let ring = vec3(x * 6., (v * TAU).cos(), (v * TAU).sin());
        match self.kind {
            "birch" => {
                let tone = 0.92 + 0.1 * fbm(ring * 2., 3, self.seed);
                let long = noise(ring * vec3(1.1, 7., 7.), self.seed ^ 5);
                let fine = noise(ring * vec3(2.6, 22., 22.), self.seed ^ 9);
                let mark = smooth(0.3, 0.42, long) + 0.8 * smooth(0.35, 0.5, fine);
                let mark = mark.min(1.);
                (
                    (self.color * tone).lerp(vec3(0.02, 0.018, 0.016), 0.92 * mark),
                    -0.003 * self.tile * mark,
                    0.6 + 0.3 * mark,
                )
            }
            "rings" => {
                let wave = (v * 8. + 0.12 * noise(ring * 3., self.seed)).fract();
                let lip = smooth(0., 0.75, wave) * (1. - smooth(0.88, 1., wave));
                let hair = noise(ring * vec3(16., 3., 3.), self.seed ^ 3);
                (
                    self.color * (0.45 + 0.65 * lip + 0.18 * hair),
                    0.03 * self.tile * lip,
                    0.85,
                )
            }
            _ => {
                // Plates pulled long by growth, with dark clefts between them.
                let q = ring * vec3(3., 0.62, 0.62);
                let bend = vec3(0.75 * fbm(ring * vec3(1.2, 1.6, 1.6), 3, self.seed), 0., 0.);
                let k = cells(q + bend, self.seed ^ 3);
                let small = cells(q * vec3(2., 2.6, 2.6) + 2. * bend, self.seed ^ 8);
                let fiber = fbm(ring * vec3(26., 3.2, 3.2), 3, self.seed ^ 13);
                let broad = fbm(ring * 1.3, 3, self.seed ^ 21);
                let plate = smooth(0.02, 0.24, k.edge + 0.05 * fiber);
                let split = smooth(0., 0.13, small.edge + 0.04 * fiber);
                let up = plate * (0.72 + 0.28 * split) * (0.9 + 0.1 * (k.id - 0.5));
                let tone = 0.3 + 0.86 * up + 0.26 * fiber * up + 0.2 * broad;
                let gray = Vec3::splat(crate::media::luma(self.color)) * vec3(1.16, 1.12, 1.02);
                let c = self
                    .color
                    .lerp(gray, (0.45 * up + 0.4 * broad).clamp(0., 0.7));
                let deep = vec3(1., 0.82, 0.68).lerp(Vec3::ONE, up);
                (
                    c * deep * tone.max(0.12) * 1.12,
                    self.tile * (0.052 * up + 0.006 * fiber),
                    0.92,
                )
            }
        }
    }
}

/// Bark on the left, a twig in light, one in shade and the dim inside on the
/// right.
fn leafy(k: &Kind, bark: Vec3, green: Vec3, tile: f32, winter: bool) -> Material {
    // Real leaves let light through. Painted ones make up for it, or crowns
    // look black wherever they shade themselves.
    let green = (green * 1.55 + vec3(0.02, 0.022, 0.004)).min(Vec3::splat(0.85));
    let side = 1024;
    let seed = 7;
    let half = side / 2;
    let (rows, dark) = (side * 44 / 100, side * 88 / 100);
    let wood = bark.lerp(green, 0.35);
    let sprigs = [true, false].map(|lit| {
        let leaves = match k.twig {
            Twig::Leafy(..) | Twig::Bloom => foliage::bough(k.twig, green, wood, lit, seed),
            _ => foliage::twig(k.twig, green, wood, lit, seed),
        };
        foliage::Sprig::paint((half - 25, rows - 8), &leaves, seed)
    });
    let bark = Bark::new(k, bark, tile, seed);
    let tall = k.card / 0.15;
    foliage::sheet(side, 2. * tile, move |x, y| {
        if x < half {
            let (c, h, r) = bark.at(vec2(x as f32 / half as f32, y as f32 / side as f32));
            return (c, h, r, 1.);
        }
        let x = x - half;
        if y >= dark {
            if winter {
                return (
                    frost((y as f32 / side as f32 - 0.898) / 0.082),
                    0.,
                    0.82,
                    1.,
                );
            }
            // Leaves in deep shade, lighter towards the top.
            let t = (y - dark) as f32 / (side - dark) as f32;
            let p = vec3(x as f32 / 40., (y - dark) as f32 / 9., 3.);
            let cell = crate::scene::coat::noise::cells(p, seed);
            let e = smooth(0.02, 0.35, cell.edge);
            let c = green * (0.62 - 0.4 * t) * (0.45 + 0.55 * e) * (0.75 + 0.5 * cell.id);
            return (c, 0.01 * tile * e, 0.85, 1.);
        }
        let (row, y) = (y / rows, y % rows);
        if !(12..half - 13).contains(&x) || !(4..rows - 4).contains(&y) {
            return (green * 0.7, 0., 0.7, 0.);
        }
        let (c, h, there) = sprigs[row.min(1)].at(x - 12, y - 4);
        (c, h * tile * tall, 0.62, there)
    })
}

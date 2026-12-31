//! Small plants share a palette of leaves, petals and stems.
use super::*;

fn palette(flat: bool, painted: bool) -> Material {
    let colors = [
        0x428247u32,
        0x81b943,
        0x326743,
        0x9db535,
        0xe3b853,
        0x89a046,
        0x438573,
        0x8aba89,
        0x78432a,
        0xb37738,
        0xffc133,
        0xf9edce,
        0xf16b86,
        0x9774df,
        0xdc402c,
        0xf5cea0,
    ]
    .map(|c| Vec3::from([c >> 16, c >> 8, c].map(|v| crate::media::srgb_to_linear_u8(v as u8))));
    let size = if flat { 64 } else { 256 };
    let mut m = picture(size, 1., |x, y| {
        let w = size / 4;
        let id = 4 * (y / w) + x / w;
        let (u, v) = ((x % w) as f32 / w as f32, (y % w) as f32 / w as f32);
        let c = colors[id];
        if flat {
            return (c, 0., 0.83);
        }
        let rib = 1. - smooth(0.005, 0.055, (u - 0.5).abs());
        let vein = ((v + (u - 0.5).abs() * 0.51) * TAU * 9.).cos();
        let tone = if id < 8 {
            0.24 * rib + if painted { 0.02 } else { 0.085 } * vein
        } else {
            0.
        };
        (c * (1.24 - 0.61 * v + tone), 0.0014 * tone, 0.68)
    });
    if flat {
        m.maps = Default::default();
        m.roughness = 0.83;
    }
    foliage::two_sided(&mut m);
    m
}

fn uv(id: usize, x: f32, t: f32) -> Vec2 {
    (vec2((id % 4) as f32, (id / 4) as f32) + vec2(0.5 + x * 0.4, 0.9 - 0.8 * t)) * 0.25
}
fn out(a: f32) -> Vec3 {
    vec3(a.cos(), a.sin(), 0.)
}

/// A blade folded lengthwise and arched between base and tip.
fn blade(b: &mut Build, base: Vec3, delta: Vec3, side: Vec3, bow: f32, id: usize) {
    let n = side.cross(delta).normalize_or(Vec3::Z);
    let mid = base + delta * 0.46 + Vec3::Z * bow;
    let a = b.point(base, n, uv(id, 0., 0.));
    let l = b.point(
        mid - side,
        n - side.normalize_or_zero() * 0.28,
        uv(id, -1., 0.46),
    );
    let r = b.point(
        mid + side,
        n + side.normalize_or_zero() * 0.28,
        uv(id, 1., 0.46),
    );
    let t = b.point(base + delta, n, uv(id, 0., 1.));
    let c = b.point(mid + n * side.length() * 0.3, n, uv(id, 0., 0.46));
    b.face(a, r, c);
    b.face(a, c, l);
    b.face(c, r, t);
    b.face(c, t, l);
}

/// Tapered stem or cap, rings perpendicular to the stem.
fn stem(b: &mut Build, base: Vec3, delta: Vec3, profile: &[(f32, f32)], sides: u32, id: usize) {
    let d = delta.normalize_or(Vec3::Z);
    let x = d.any_orthonormal_vector();
    let y = d.cross(x);
    for (j, &(t, r)) in profile.iter().enumerate() {
        let first = b.0.positions.len() as u32;
        for i in 0..sides {
            let a = TAU * i as f32 / sides as f32;
            let n = x * a.cos() + y * a.sin();
            b.point(
                base + delta * t + n * r,
                if r == 0. { d } else { n },
                uv(id, a.cos(), t),
            );
        }
        if j > 0 {
            for i in 0..sides {
                let p = first + i;
                let q = first + (i + 1) % sides;
                if r > 0. {
                    b.face(p - sides, q, p);
                }
                if profile[j - 1].1 > 0. {
                    b.face(p - sides, q - sides, q);
                }
            }
        }
    }
}

fn flower(b: &mut Build, p: Vec3, r: f32, id: usize, dice: &mut Dice) {
    let turn = dice.span(0., TAU);
    let petals = if id == 11 { 10 } else { 7 };
    for i in 0..petals {
        let a = turn + TAU * i as f32 / petals as f32;
        let h = if i % 2 == 0 { 0.35 } else { 0.16 };
        let run = out(a);
        blade(
            b,
            p,
            (run + Vec3::Z * h) * r,
            run.cross(Vec3::Z) * r * 0.34,
            0.04 * r,
            id,
        );
    }
    stem(
        b,
        p,
        Vec3::Z * r * 0.37,
        &[(0., 0.27 * r), (0.7, 0.26 * r), (1., 0.)],
        7,
        10,
    );
}

fn lily(b: &mut Build, dice: &mut Dice) {
    let turn = dice.span(0., TAU);
    let p = Vec3::Z * 0.008;
    let c = b.point(p, Vec3::Z, uv(0, 0., 0.));
    for j in 0..=16 {
        let a = turn + 0.14 + (TAU - 0.28) * j as f32 / 16.;
        let v = out(a) * dice.span(0.44, 0.53);
        let k = b.point(
            v + Vec3::Z * dice.span(0.014, 0.036),
            Vec3::Z,
            uv(0, v.x * 1.8, 0.9),
        );
        if j > 0 {
            b.face(c, k - 1, k);
        }
    }
    if dice.next() < 0.46 {
        flower(b, p, 0.24, 11, dice);
        flower(b, p + Vec3::Z * 0.025, 0.16, 12, dice);
    }
}
fn fern(b: &mut Build, dice: &mut Dice) {
    for j in 0..7 {
        let a = 2.4 * j as f32;
        let radial = out(a);
        let side = radial.cross(Vec3::Z);
        let span = dice.span(0.69, 1.04);
        let high = dice.span(0.26, 0.72);
        let point =
            |t: f32| (radial * span * t + Vec3::Z * (high * t + 1.61 * t * (1. - t))) * 0.96;
        let mut prev = [0; 2];
        for i in 0..=9 {
            let t = i as f32 / 9.;
            let p = point(t);
            let stem = [-1., 1.]
                .map(|v| b.point(p + side * v * (0.019 - 0.014 * t), Vec3::Z, uv(3, v, t)));
            if i == 0 {
                prev = stem;
                continue;
            }
            b.face(prev[0], prev[1], stem[1]);
            b.face(prev[0], stem[1], stem[0]);
            for sign in [-1., 1.] {
                let len = (1. - 0.68 * t * t) * dice.span(0.24, 0.32);
                let d = (side * sign + radial * 0.58) * len - Vec3::Z * len * 0.33;
                let edge = d.cross(Vec3::Z).normalize() * len * 0.29;
                let n = edge.cross(d);
                let id = if j % 3 == 0 { 0 } else { 1 };
                let k = b.point(p, n, uv(id, 0., 0.));
                b.point(p + d * 0.42 + edge, n, uv(id, 1., 0.4));
                b.point(p + d, n, uv(id, 0., 1.));
                b.point(p + d * 0.42 - edge, n, uv(id, -1., 0.4));
                b.face(k, k + 1, k + 2);
                b.face(k, k + 2, k + 3);
            }
            prev = stem;
        }
    }
}

fn grow(kind: &str, dice: &mut Dice) -> Build {
    let mut b = Build::default();
    let z = Vec3::Z;
    let foot = Vec3::ZERO;
    match kind {
        "lily" => lily(&mut b, dice),
        "fern" => fern(&mut b, dice),
        "mushroom" => {
            let d = z * 0.69 + out(dice.span(0., TAU)) * 0.12;
            stem(
                &mut b,
                foot,
                d,
                &[(0., 0.15), (0.53, 0.095), (1., 0.13)],
                7,
                15,
            );
            stem(
                &mut b,
                d - z * 0.14,
                z * 0.46,
                &[(0., 0.), (0.18, 0.51), (0.63, 0.39), (0.92, 0.2), (1., 0.)],
                10,
                14,
            );
        }
        "flowers" => {
            let d = z * 0.9 + out(dice.span(0., TAU)) * 0.19;
            stem(&mut b, foot, d, &[(0., 0.024), (1., 0.014)], 4, 2);
            for i in 0..4 {
                let v = out(i as f32 * 2.4);
                blade(
                    &mut b,
                    d * (0.1 + 0.14 * i as f32),
                    0.38 * v + z * 0.21,
                    v.cross(z) * 0.091,
                    0.055,
                    i % 3,
                );
            }
            flower(&mut b, d, 0.32, dice.span(10., 14.) as usize, dice);
        }
        _ => {
            let (n, reach, width, bow, ids) = match kind {
                "agave" => (17, 0.86, 0.126, -0.05, [6, 7, 6, 2]),
                "grass" => (22, 0.69, 0.044, 0.13, [3, 4, 5, 4]),
                _ => (15, 0.39, 0.036, 0.09, [0, 1, 2, 3]),
            };
            for i in 0..n {
                let t = (i as f32 + 0.5) / n as f32;
                let v = out(2.4 * i as f32 + dice.span(-0.24, 0.24));
                let len = dice.span(0.79, 1.12);
                let h = if kind == "cattails" { 0.74 } else { 1. };
                let p = v * (0.07 * t);
                let d = (v * (reach * t) + z * (h * (1. - 0.78 * t * t))) * len;
                blade(&mut b, p, d, v.cross(z) * width, bow, ids[i % 4]);
            }
            if kind == "cattails" {
                for i in 0..3 {
                    let v = out(i as f32 * 2.4);
                    let d = v * 0.11 + z * dice.span(0.63, 0.89);
                    let p = v * 0.061;
                    stem(&mut b, p, d, &[(0., 0.012), (1., 0.008)], 4, 3);
                    stem(
                        &mut b,
                        p + d,
                        z * 0.22,
                        &[(0., 0.012), (0.1, 0.031), (0.82, 0.027), (1., 0.)],
                        6,
                        8,
                    );
                }
            }
        }
    }
    b
}

/// Intersect the ground with the water plane. Only keep segments inside the lake.
fn bank(ground: &Ground, water: &[Draw], tree: &Tree) -> Res<Vec<(Vec3, Vec3)>> {
    let z = water[0].world_bounds().ok_or("empty water")?.1.z;
    let mut segments = vec![];
    for &(_, item, face) in &ground.faces {
        let v = ground.items[item as usize].tri_world(face as usize);
        let mut first = None;
        for i in 0..3 {
            let (a, b) = (v[i], v[(i + 1) % 3]);
            if (a.z >= z) == (b.z >= z) {
                continue;
            }
            let p = a.lerp(b, (z - a.z) / (b.z - a.z));
            if let Some(q) = first {
                if tree.nearest(p.lerp(q, 0.5), None, 1e-3).is_some() {
                    segments.push((q, p));
                }
            } else {
                first = Some(p);
            }
        }
    }
    if segments.is_empty() {
        return Err("no shore on this ground".into());
    }
    Ok(segments)
}

pub(in crate::scene::nature) fn run(
    s: &mut Scene,
    name: &str,
    kind: &str,
    rest: &[&str],
) -> Res<()> {
    let mut o = Options::parse(
        rest,
        &[
            "size", "at", "on", "count", "gap", "radius", "seed", "shore",
        ],
    )?;
    let kinds = kind
        .split(',')
        .map(|k| {
            let size = match k {
                "reeds" => 0.65,
                "cattails" => 0.95,
                "grass" => 0.34,
                "fern" => 0.54,
                "agave" => 0.61,
                "flowers" => 0.31,
                "mushroom" => 0.18,
                "lily" => 0.39,
                _ => {
                    return Err(
                        "plant ID reeds|cattails|fern|grass|agave|lily|flowers|mushroom"
                            .to_string(),
                    );
                }
            };
            Ok((k, size))
        })
        .collect::<Res<Vec<_>>>()?;
    let size = o.number("size", 0.01, 100.)?;
    let count = o.count("count", 1, 2048)?.unwrap_or(1);
    let gap = o.number("gap", 0., 1e4)?.unwrap_or(0.);
    let shore = o.toggle("shore")?.unwrap_or(false);
    // Plants at the water find the one ground that has some.
    let wet = || {
        let mut all = s
            .objects
            .keys()
            .filter_map(|k| k.strip_suffix(".water"))
            .filter(|k| s.objects.contains_key(*k));
        all.next()
            .filter(|_| all.next().is_none())
            .map(str::to_owned)
    };
    let lilies = kinds.iter().all(|k| k.0 == "lily");
    let on = match (o.take("on"), o.get("at")) {
        (Some(id), _) if shore => Some(id.strip_suffix(".water").unwrap_or(id).to_owned()),
        (Some(id), _) if lilies && s.objects.contains_key(&format!("{id}.water")) => {
            Some(format!("{id}.water"))
        }
        (Some(id), _) => Some(id.to_owned()),
        (None, _) if shore => wet(),
        (None, None) if lilies => wet().map(|id| id + ".water"),
        _ => None,
    };
    let on = on.as_deref();
    let anchored = o.get("at").is_some();
    let center = at(&mut o)?;
    let radius = o.number("radius", 0., 1e4)?.unwrap_or(0.);
    let seed = o.count("seed", 0, 1 << 30)?.unwrap_or(1) as u32;
    let mut dice = Dice::new(seed, 825);
    let ground = on.map(|id| Ground::new(s, id)).transpose()?;
    let tree = ground.as_ref().map(|g| Tree::new(&g.items)).transpose()?;
    let top = ground
        .iter()
        .flat_map(|g| &g.items)
        .filter_map(Draw::world_bounds)
        .map(|b| b.1.z)
        .fold(0., f32::max)
        + 1.;
    let floor = |p: Vec3| {
        let Some(g) = &ground else {
            return Some(center.z);
        };
        tree.as_ref()?
            .cast(&g.items, p.with_z(top), Vec3::NEG_Z, f32::INFINITY)
            .map(|t| top - t.distance)
    };
    // The water mesh runs under the bank. Skip covered places on either surface.
    let other = on
        .map(|id| {
            id.strip_suffix(".water")
                .map_or_else(|| format!("{id}.water"), str::to_owned)
        })
        .filter(|id| s.objects.contains_key(id))
        .map(|id| Ground::new(s, &id))
        .transpose()?;
    let cover = other.as_ref().map(|g| Tree::new(&g.items)).transpose()?;
    let hidden = |p: Vec3| match (&other, &cover) {
        (Some(g), Some(tree)) => tree.cast(&g.items, p, Vec3::Z, f32::INFINITY).is_some(),
        _ => false,
    };
    let edge = if shore {
        let (Some(g), Some(w), Some(tree)) = (&ground, &other, &cover) else {
            return Err("shore=on needs on=TERRAIN with water".into());
        };
        bank(g, &w.items, tree)?
    } else {
        vec![]
    };
    if count > 1 && !shore && (anchored || on.is_none()) && radius == 0. {
        return Err("use radius= or on= for multiple plants".into());
    }
    if shore && anchored && radius == 0. {
        return Err("shore=on with at= needs radius=".into());
    }
    let flat = matches!(
        s.style,
        Some(style::Style::LowPoly | style::Style::Psx | style::Style::Voxel | style::Style::Pixel)
    );
    let painted = s.style == Some(style::Style::Cartoon);
    let key = format!(
        "plants_{}",
        if flat {
            "facet"
        } else if painted {
            "paint"
        } else {
            "leaf"
        }
    );
    let mat = foliage::shared(s, key, || palette(flat, painted));
    let mut spots = vec![];
    let mut total = 0;
    let site = match (&ground, on) {
        (Some(g), Some(on)) if !on.ends_with(".water") => {
            let site = site(s, g, on, &[])?;
            // At the shore the water itself is no obstacle.
            (!shore).then_some(site)
        }
        _ => None,
    };
    // A bank of many plants repeats a few of them, turned and scaled.
    let kept = kinds.len() * 8;
    let mut grown: Vec<(String, f32)> = vec![];
    for _ in 0..count * 48 {
        let i = spots.len();
        if i == count {
            break;
        }
        let (k, usual) = kinds[i % kinds.len()];
        let h = size.unwrap_or(usual) * if count > 1 { dice.span(0.75, 1.17) } else { 1. };
        let mut p = if shore {
            let (a, b) = edge[(dice.next() * edge.len() as f32) as usize];
            let p = a.lerp(b, dice.next());
            if anchored && (p - center).truncate().length() > radius {
                continue;
            }
            p + out(dice.span(0., TAU)) * dice.span(0., 0.43) * h
        } else if let Some(g) = &ground
            && !anchored
            && radius == 0.
        {
            let spot = g.pick(&mut dice);
            if spot.n.z < 0.69 {
                continue;
            }
            spot.p
        } else {
            center + out(dice.span(0., TAU)) * radius * dice.next().sqrt()
        };
        let Some(z) = floor(p) else {
            continue;
        };
        p.z = z;
        if site.as_ref().is_some_and(|s| !s.allows(p.truncate(), 0.1)) {
            continue;
        }
        if hidden(p)
            || k == "lily" && (0..6).any(|j| hidden(p + out(j as f32 * TAU / 6.) * h * 0.46))
        {
            continue;
        }
        if gap > 0.
            && spots
                .iter()
                .any(|q: &Vec3| q.distance_squared(p) < gap * gap)
        {
            continue;
        }
        let turn = Quat::from_rotation_z(dice.next() * TAU);
        let id = if i == 0 {
            name.to_owned()
        } else {
            format!("{name}.{i}")
        };
        if count > 2 * kept && i >= kept {
            let (root, tall) =
                grown[i % kinds.len() + kinds.len() * (dice.next() * 7.99) as usize].clone();
            let mut o = s.objects[&root].clone();
            (o.position, o.rotation) = (p, turn);
            o.scale = Vec3::splat(h / tall);
            total += o.tris();
            s.insert(&id, o)?;
            Arc::make_mut(&mut s.linked).insert(id, root);
            spots.push(p);
            continue;
        }
        grown.push((id.clone(), h));
        let mut b = grow(k, &mut dice);
        for (v, n) in b.0.positions.iter_mut().zip(&mut b.0.normals) {
            let mut q = turn * Vec3::from(*v) * h;
            if count <= 2 * kept
                && let Some(f) = floor(p + q)
            {
                q.z = q.z.max(f - z);
            }
            *v = q.into();
            *n = (turn * Vec3::from(*n)).into();
        }
        if flat {
            b.facet();
        }
        let mesh = b.finish()?;
        total += mesh.indices.len() / 3;
        place(s, &id, mesh, mat.clone(), p)?;
        spots.push(p);
    }
    if spots.is_empty() {
        return Err("no place fits the plants".into());
    }
    s.texture_budget()?;
    say(format!(
        "plant {name}: {} of {count} {kind}, {total} triangles",
        spots.len()
    ));
    Ok(())
}

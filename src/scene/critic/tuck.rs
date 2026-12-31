//! Clothes and covers that what lies below shows through: found, and put right
//! by drawing the hidden part in.
use super::*;

/// How far through a cover something may come and still be an accident.
fn shallow(cover: &Part) -> f32 {
    0.009 * cover.size().length()
}
/// Whether a thin wide skin has the other part on its inner side.
fn over(a: &Part, b: &Part) -> bool {
    // Trims, laces and lids are no covers.
    let thick = 2. * a.volume / a.area;
    if a.volume <= 0. || a.area < 0.25 * b.area || thick > 0.03 * a.size().length() {
        return false;
    }
    let reach = 0.04 * a.size().length();
    let other = std::slice::from_ref(b.draw);
    let c = a.center();
    let (mut inside, mut outside) = (0., 0.);
    for (p, n, area) in a.spots.iter().step_by(2) {
        if b.tree.cast(other, *p, *n, reach).is_some() {
            *(if n.dot(*p - c) < 0. {
                &mut inside
            } else {
                &mut outside
            }) += area;
        }
    }
    inside > 0.01 * a.area && inside > 3. * outside
}
/// Places where a part comes a little through its cover, with their depth.
fn through(cover: &Part, below: &Part) -> Vec<(Vec3, f32)> {
    let limit = shallow(cover);
    let (lo, hi) = (cover.lo.max(below.lo), cover.hi.min(below.hi));
    let mut out = vec![];
    // An edge of one that dips into the other and comes out again, or ends in
    // it, close to its surface.
    let mut look = |from: &Part, into: &Part| {
        let other = std::slice::from_ref(into.draw);
        for i in 0..from.tris().min(12_000) {
            let t = from.draw.tri_world(i);
            let (a, b) = (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]));
            if a.cmpgt(hi).any() || b.cmplt(lo).any() {
                continue;
            }
            for k in 0..3 {
                let (p, q) = (t[k], t[(k + 1) % 3]);
                let l = p.distance(q);
                if l < 1e-9 {
                    continue;
                }
                let d = (q - p) / l;
                let Some(first) = into.tree.cast(other, p, d, l) else {
                    continue;
                };
                let Some(last) = into.tree.cast(other, q, -d, l) else {
                    continue;
                };
                let at = p + d * ((first.distance + l - last.distance) * 0.5);
                let deep = |p: Vec3| {
                    let n = into.tree.nearest(p, None, limit * 2.);
                    n.map_or(f32::INFINITY, |n| n.distance)
                };
                let depth = deep(at);
                if depth < limit && depth > 1e-6 && deep(p).min(deep(q)) < 3. * limit {
                    out.push((at, depth));
                }
            }
        }
    };
    look(cover, below);
    look(below, cover);
    out
}
pub(super) fn poking(
    parts: &[Part],
    pairs: &[(usize, usize)],
    touch: &[bool],
    out: &mut Vec<Mistake>,
) {
    let found: Vec<Mistake> = pairs
        .par_iter()
        .zip(touch)
        .filter(|(_, t)| **t)
        .flat_map_iter(|(&(i, j), _)| [(i, j), (j, i)])
        .filter_map(|(i, j)| {
            let (cover, below) = (&parts[i], &parts[j]);
            // A trim belongs on its own cloth.
            let stem = |id: &'_ str| id.split('.').next().unwrap_or_default().to_owned();
            if stem(cover.id) == stem(below.id) {
                return None;
            }
            // Two that cover each other are boards that cross, not clothes.
            if !over(cover, below) || over(below, cover) {
                return None;
            }
            let spots = through(cover, below);
            let worst = spots.iter().max_by(|a, b| a.1.total_cmp(&b.1))?;
            // One crossing alone is a seam, not a slit.
            if spots.len() < 3 {
                return None;
            }
            let near = cover.tree.nearest(worst.0, None, f32::INFINITY)?;
            Some(Mistake {
                weight: 0.8,
                text: format!(
                    "poking: {} shows through {} at {}. tuck {} in={}",
                    below.id,
                    cover.id,
                    short(worst.0),
                    below.id,
                    cover.id
                ),
                at: worst.0,
                normal: if near.flat.dot(worst.0 - cover.center()) < 0. {
                    -near.flat
                } else {
                    near.flat
                },
                reach: (0.12 * cover.size().length()).max(8. * worst.1),
            })
        })
        .collect();
    out.extend(found);
}

/// Draw parts in until nothing of them comes through their covers.
pub(super) fn tuck(s: &mut Scene, fields: &[&str]) -> Res<()> {
    const FORM: &str = "tuck PARTS in=COVERS [gap=m] [cut=on]";
    let [selector, rest @ ..] = fields else {
        return Err(FORM.into());
    };
    let mut o = crate::parse::Options::parse(rest, &["in", "gap", "cut"])?;
    let covers = s.selected(o.take("in").ok_or(FORM)?)?;
    let gap: Option<f32> = o.number("gap", 0., 1.)?;
    let cut = match o.take("cut") {
        None | Some("off") => false,
        Some("on") => true,
        _ => return Err("cut must be on or off".into()),
    };
    let items = s.selected(selector)?;
    let draws: Vec<Draw> = covers.iter().map(|c| unmirrored(&c.1)).collect();
    let above = Tree::new(&draws)?;
    let mut told = vec![];
    for (id, draw) in items {
        if covers.iter().any(|c| c.0 == id) {
            continue;
        }
        if s.linked.contains_key(&id) {
            return Err(format!("{id} is a linked copy, unlink {id} first"));
        }
        let (lo, hi) = draw.world_bounds().ok_or("empty part")?;
        let size = (hi - lo).length();
        // Cut alone leaves the shape as it is.
        let (mesh, most) = if cut && gap.is_none() {
            ((*draw.mesh).clone(), 0.)
        } else {
            let gap = gap.unwrap_or(0.004 * size);
            let samples = samples(&draws, lo - 0.05 * size, hi + 0.05 * size);
            drawn_in(&draw, &draws, &above, &samples, gap)
        };
        if most > 0. {
            told.push(format!("{id} by up to {}", mm(most)));
        }
        let bare = if cut {
            let now = Draw {
                mesh: Arc::new(mesh.clone()),
                ..draw.clone()
            };
            seen(&now, &draws, &above)
        } else {
            None
        };
        if bare.as_ref().is_some_and(|m| m.indices.is_empty()) {
            told.push(format!("nothing of {id}, it is hidden from all sides"));
        } else if let Some(mesh) = bare {
            let gone = (draw.mesh.indices.len() - mesh.indices.len()) / 3;
            told.push(format!("{id} without {gone} hidden faces"));
            let mesh = Arc::new(mesh);
            s.replace(&id, mesh.clone())?;
            s.keep_figure(&id, draw.mesh.clone(), &mesh);
            super::intake::grown(s, &id, &mesh);
        } else if most > 0. {
            s.replace(&id, Arc::new(mesh))?;
        }
    }
    say(if told.is_empty() {
        if cut {
            "tuck: nothing is hidden".into()
        } else {
            "tuck: nothing came through".into()
        }
    } else {
        format!("tucked {}", told.join(", "))
    });
    Ok(())
}
/// What of a part can be seen from anywhere past its covers, with one more row
/// of faces. None when that is all of it.
fn seen(draw: &Draw, covers: &[Draw], above: &Tree) -> Option<Mesh> {
    let (lo, hi) = draw.world_bounds()?;
    let far = 2. * (hi - lo).length();
    let turned = if draw.matrix.determinant() < 0. {
        -1.
    } else {
        1.
    };
    // Straight up and three rings, down to almost flat. None in line with the
    // edges of the covers, where a ray may slip through.
    let mut ways = vec![Vec3::new(0.013, 0.029, 1.).normalize()];
    for (tilt, n) in [(35f32, 5), (62., 8), (80., 10)] {
        let (s, c) = tilt.to_radians().sin_cos();
        ways.extend((0..n).map(|i| {
            let (y, x) = ((i as f32 + 0.0137 * tilt) / n as f32 * std::f32::consts::TAU).sin_cos();
            Vec3::new(x * s, y * s, c)
        }));
    }
    let faces = draw.mesh.indices.as_chunks::<3>().0;
    let open: Vec<bool> = (0..faces.len())
        .into_par_iter()
        .map(|i| {
            let t = draw.tri_world(i);
            let n = (turned * (t[1] - t[0]).cross(t[2] - t[0])).normalize_or_zero();
            let mid = t[0] * 0.35 + t[1] * 0.31 + t[2] * 0.34;
            let turn = glam::Quat::from_rotation_arc(Vec3::Z, n.normalize_or(Vec3::Z));
            ([mid, t[0], t[1], t[2]].iter()).any(|p| {
                let p = mid.lerp(*p, 0.9) + n * 1e-5 * far;
                (ways.iter()).any(|w| above.cast(covers, p, turn * *w, far).is_none())
            })
        })
        .collect();
    // Points that share a place, or the seams would lose the extra row.
    let place = |i: u32| draw.mesh.positions[i as usize].map(f32::to_bits);
    let near: std::collections::HashSet<[u32; 3]> = (faces.iter().zip(&open))
        .filter(|f| *f.1)
        .flat_map(|f| f.0.map(place))
        .collect();
    let kept: Vec<u32> = (faces.iter())
        .filter(|f| f.iter().any(|i| near.contains(&place(*i))))
        .flatten()
        .copied()
        .collect();
    (kept.len() < draw.mesh.indices.len()).then(|| ship::level::pick(&draw.mesh, kept.into_iter()))
}
/// Corners, edge middles and face centers of the covers near a part.
fn samples(covers: &[Draw], lo: Vec3, hi: Vec3) -> Vec<Vec3> {
    let mut out = vec![];
    for d in covers {
        for i in 0..d.mesh.indices.len() / 3 {
            let [a, b, c] = d.tri_world(i);
            let all = [
                a,
                (a + b) * 0.5,
                (b + c) * 0.5,
                (c + a) * 0.5,
                (a + b + c) / 3.,
            ];
            out.extend(
                all.into_iter()
                    .filter(|p| p.cmpge(lo).all() && p.cmple(hi).all()),
            );
        }
    }
    out.sort_by(|a, b| {
        (a.x.total_cmp(&b.x))
            .then(a.y.total_cmp(&b.y))
            .then(a.z.total_cmp(&b.z))
    });
    out.dedup();
    out
}
fn drawn_in(draw: &Draw, covers: &[Draw], above: &Tree, samples: &[Vec3], gap: f32) -> (Mesh, f32) {
    let place = draw.matrix;
    let back = place.inverse();
    let mut mesh = (*draw.mesh).clone();
    // Corners that share a place move together.
    let mut names: HashMap<[u32; 3], u32> = HashMap::new();
    let mut own: Vec<Vec3> = vec![];
    let weld: Vec<u32> = (mesh.positions.iter())
        .map(|p| {
            *names.entry(p.map(f32::to_bits)).or_insert_with(|| {
                own.push((*p).into());
                own.len() as u32 - 1
            })
        })
        .collect();
    let mut points: Vec<Vec3> = own.iter().map(|p| place.transform_point3(*p)).collect();
    let faces: Vec<[usize; 3]> = (mesh.indices.as_chunks::<3>().0.iter())
        .map(|t| t.map(|i| weld[i as usize] as usize))
        .collect();
    let turned = if place.determinant() < 0. { -1. } else { 1. };
    let mut normals = vec![Vec3::ZERO; points.len()];
    for t in &faces {
        let [a, b, c] = t.map(|i| points[i]);
        for i in *t {
            normals[i] += turned * (b - a).cross(c - a);
        }
    }
    let first = points.clone();
    let across = optimize::twins(&draw.mesh, &own, &weld);
    let (lo, hi) = draw.world_bounds().unwrap_or_default();
    let reach = (0.04 * (hi - lo).length())
        .min(0.2 * (hi - lo).min_element())
        .max(2. * gap);
    let limit = 0.012 * (hi - lo).length() + gap;
    // Slits need little. What goes further is meant to come through.
    let push = |points: &mut Vec<Vec3>, by: &[Vec3]| {
        let mut most = 0f32;
        for (i, d) in by.iter().enumerate() {
            if *d == Vec3::ZERO {
                continue;
            }
            let to = first[i] + (points[i] + *d - first[i]).clamp_length_max(1.5 * limit);
            let d = to - points[i];
            most = most.max(d.length());
            points[i] = to;
            // The inner side of a skin goes along.
            if let Some(&q) = across.get(i)
                && q != u32::MAX
                && by[q as usize] == Vec3::ZERO
            {
                points[q as usize] += d;
            }
        }
        most
    };
    let by: Vec<Vec3> = (0..points.len())
        .into_par_iter()
        .map(|i| {
            let n = normals[i].normalize_or_zero();
            if n == Vec3::ZERO {
                return n;
            }
            let hit = above.cast(covers, points[i] - n * reach, n, reach + gap);
            let hit = hit.filter(|h| h.normal.dot(n) < 0. && h.distance > reach - limit);
            hit.map_or(Vec3::ZERO, |h| n * (h.distance - reach - gap))
        })
        .collect();
    push(&mut points, &by);
    for round in 0..16 {
        for (p, i) in mesh.positions.iter_mut().zip(&weld) {
            *p = back.transform_point3(points[*i as usize]).into();
        }
        let now = Draw {
            mesh: Arc::new(mesh.clone()),
            ..draw.clone()
        };
        let Ok(tree) = Tree::new(std::slice::from_ref(&unmirrored(&now))) else {
            break;
        };
        let sunk = |p: &Vec3| {
            let n = tree.nearest(*p, None, reach.max(limit) * 1.5)?;
            let up = (*p - n.point).dot(n.flat);
            // Straight above or below a face, not past a rim.
            let straight = (*p - n.point).length() - up.abs() < 0.05 * gap;
            (up < gap * 0.98 && straight).then_some((n, up))
        };
        let near: Vec<_> = samples
            .par_iter()
            .filter_map(|p| Some((*p, sunk(p)?)))
            .collect();
        // Where a cover is sewn on it goes in deep. That place stays.
        let sewn: Vec<Vec3> = near
            .iter()
            .filter(|s| s.1.1 < -limit)
            .map(|s| s.0)
            .collect();
        let mut by = vec![Vec3::ZERO; points.len()];
        for (p, (n, up)) in &near {
            if sewn
                .iter()
                .any(|q| q.distance_squared(*p) < limit * limit * 6.)
            {
                continue;
            }
            let w = n.weights;
            let d = n.flat * ((up - gap) / w.length_squared());
            for (k, i) in faces[n.face].into_iter().enumerate() {
                let d = d * w[k];
                if d.length_squared() > by[i].length_squared() {
                    by[i] = d;
                }
            }
        }
        let most = push(&mut points, &by);
        if most < 0.02 * gap || round == 15 {
            break;
        }
    }
    let most = (first.iter().zip(&points))
        .map(|(a, b)| a.distance(*b))
        .fold(0., f32::max);
    for (p, i) in mesh.positions.iter_mut().zip(&weld) {
        *p = back.transform_point3(points[*i as usize]).into();
    }
    (mesh, most)
}

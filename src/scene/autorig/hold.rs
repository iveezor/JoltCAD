//! Puts a tool into a closed hand: the opening that the fingers leave is found
//! in the shape itself, the handle goes through it and hangs on that hand.
use super::*;
use glam::{Mat3, Vec2, vec3};
use rayon::prelude::*;

const FORM: &str = "hold BODY r|l PARTS [grip=PART] [at=0..1] [turn=deg] [flip=on]";

/// What a fist closes round.
struct Fist {
    center: Vec3,
    /// Toward the thumb.
    axis: Vec3,
    /// Away from the wrist.
    out: Vec3,
    radius: f32,
    width: f32,
}
/// Where a hand takes a tool.
struct Handle {
    center: Vec3,
    /// Toward the far end.
    axis: Vec3,
    /// The side that points away from the wrist.
    front: Vec3,
    radius: f32,
}

/// Points spread over the faces, with the area each stands for.
fn cloud(draws: &[Draw], near: impl Fn(Vec3) -> bool, step: f32) -> Vec<(Vec3, f32)> {
    let mut out = vec![];
    for d in draws {
        for i in 0..d.mesh.indices.len() / 3 {
            let [a, b, c] = d.tri_world(i);
            if ![a, b, c].into_iter().any(&near) {
                continue;
            }
            let (u, v) = (b - a, c - a);
            let area = u.cross(v).length() / 2.;
            let long = u.length().max(v.length()).max((c - b).length());
            let n = ((long / step).ceil() as usize).clamp(1, 24);
            let each = area / (n * n) as f32;
            for i in 0..n {
                for j in 0..n - i {
                    let at = |i: usize, j: usize, by: f32| {
                        a + u * ((i as f32 + by) / n as f32) + v * ((j as f32 + by) / n as f32)
                    };
                    out.push((at(i, j, 1. / 3.), each));
                    if i + j + 1 < n {
                        out.push((at(i, j, 2. / 3.), each));
                    }
                }
            }
        }
    }
    out
}
/// Two directions square to a third.
fn across(axis: Vec3) -> (Vec3, Vec3) {
    axis.any_orthonormal_pair()
}
/// The widest circle round a point that stays free of the hand, if fingers and
/// palm close round it. No wider than `known` counts as nothing. The third
/// number of a point is how far along the opening it lies.
fn free(points: &[Vec3], c: Vec2, most: f32, known: f32, deep: f32) -> f32 {
    let known = known * known;
    let flat = |p: &Vec3| p.truncate() - c;
    if points.iter().any(|p| flat(p).length_squared() <= known) {
        return 0.;
    }
    let part = |d: Vec2| ((d.y.atan2(d.x) / std::f32::consts::TAU + 1.) * 16.) as usize % 16;
    let mut near = [f32::INFINITY; 16];
    for p in points {
        let d = flat(p);
        let i = part(d);
        near[i] = near[i].min(d.length());
    }
    let r = near.iter().copied().fold(f32::INFINITY, f32::min);
    let wall = 1.7 * r + 0.12 * most;
    if r >= most || near.iter().filter(|l| **l < wall).count() < 15 {
        return 0.;
    }
    // Four fingers and a palm go on along the handle, a thumb does not.
    let mut span = [(f32::INFINITY, f32::NEG_INFINITY); 16];
    for p in points {
        let d = flat(p);
        if d.length() < wall {
            let s = &mut span[part(d)];
            *s = (s.0.min(p.z), s.1.max(p.z));
        }
    }
    let long = span.iter().filter(|s| s.1 - s.0 > deep).count();
    if long >= 12 { r } else { 0. }
}
fn fist(body: &[Draw], left: bool, wrist: Option<Vec3>) -> Option<Fist> {
    let bounds = body.iter().filter_map(Draw::world_bounds);
    let (lo, hi) = bounds.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))?;
    let tall = hi.z - lo.z;
    let side = if left { 1. } else { -1. };
    let corners = body
        .iter()
        .flat_map(|d| (d.mesh.positions.iter()).map(|p| d.matrix.transform_point3((*p).into())));
    let tip = corners.max_by(|a, b| (a.x * side).total_cmp(&(b.x * side)))?;
    let reach = 0.1 * tall;
    let step = 0.004 * tall;
    let near = cloud(body, |p| p.distance(tip) < 1.6 * reach, step);
    let hand: Vec<Vec3> = (near.iter().map(|p| p.0))
        .filter(|p| p.distance(tip) < reach)
        .collect();
    // Without joints the arm tells where the hand begins.
    let wrist = wrist.or_else(|| {
        let arm = near.iter().filter(|p| p.0.distance(tip) > 1.3 * reach);
        let (sum, n) = arm.fold((Vec3::ZERO, 0.), |s, p| (s.0 + p.0, s.1 + 1.));
        (n > 0.).then(|| sum / n)
    })?;
    let most = 0.03 * tall;
    // One point for each small cell is plenty to find the opening.
    let mut cells = std::collections::HashSet::new();
    let mut few = hand.clone();
    few.retain(|p| cells.insert((*p / (1.5 * step)).round().as_ivec3()));
    let look = |points: &[Vec3], axis: Vec3, from: Vec3, spread: f32, cells: i32| {
        let (u, v) = across(axis);
        let flat: Vec<Vec3> = points
            .iter()
            .map(|p| *p - from)
            .map(|d| vec3(d.dot(u), d.dot(v), d.dot(axis)))
            .collect();
        let mut best = (0.003 * tall, from);
        for i in -cells..=cells {
            for j in -cells..=cells {
                let c = Vec2::new(i as f32, j as f32) * (spread / cells as f32);
                let r = free(&flat, c, most, best.0, 0.022 * tall);
                if r > best.0 {
                    best = (r, from + u * c.x + v * c.y);
                }
            }
        }
        best
    };
    // Directions over half a ball, first coarse and then round the best.
    let middle = hand.iter().copied().sum::<Vec3>() / hand.len().max(1) as f32;
    let ways: Vec<Vec3> = (0..120)
        .map(|i| {
            let z = (i as f32 + 0.5) / 120.;
            let (s, c) = (i as f32 * 2.399_963).sin_cos();
            let r = (1. - z * z).sqrt();
            Vec3::new(r * c, r * s, z)
        })
        .collect();
    let found = ways
        .par_iter()
        .map(|w| (look(&few, *w, middle, reach, 20), *w));
    let ((mut r, mut c), mut axis) = found.reduce(
        || ((0., middle), Vec3::Z),
        |a, b| if b.0.0 > a.0.0 { b } else { a },
    );
    if r < 0.0032 * tall {
        return None;
    }
    let mut turn = 0.12;
    while turn > 0.004 {
        let (u, v) = across(axis);
        let better = (0..8)
            .into_par_iter()
            .map(|k| {
                let (s, q) = (k as f32 * std::f32::consts::TAU / 8.).sin_cos();
                let w = (axis + (u * q + v * s) * turn).normalize();
                (look(&hand, w, c, r, 6), w)
            })
            .chain([(look(&hand, axis, c, 0.5 * r, 6), axis)])
            .reduce(|| ((0., c), axis), |a, b| if b.0.0 > a.0.0 { b } else { a });
        if better.0.0 > r * 1.001 {
            ((r, c), axis) = better;
        } else {
            turn *= 0.5;
        }
    }
    // Straight ahead when that way is almost as free.
    let ahead = look(&hand, Vec3::Y, c, r, 16);
    if ahead.0 > 0.8 * r {
        ((r, c), axis) = (ahead, Vec3::Y);
    }
    // The thumb is in front, or on top of a raised hand.
    if axis.y > 0.3 || axis.y.abs() <= 0.3 && axis.z < 0. {
        axis = -axis;
    }
    let mut ring: Vec<f32> = (hand.iter())
        .map(|p| *p - c)
        .filter(|d| d.reject_from_normalized(axis).length() < 1.5 * r)
        .map(|d| d.dot(axis))
        .collect();
    ring.sort_by(f32::total_cmp);
    let (a, b) = (ring[ring.len() / 20], ring[ring.len() * 19 / 20]);
    let center = c + axis * ((a + b) / 2.);
    let out = (center - wrist).reject_from_normalized(axis);
    Some(Fist {
        center,
        axis,
        out: out.normalize_or(across(axis).0),
        radius: r,
        width: b - a,
    })
}
/// Directions of the most, middle and least spread, with their variance.
fn spread(points: &[(Vec3, f32)], center: Vec3) -> [(Vec3, f32); 3] {
    let mut m = [[0f32; 3]; 3];
    let mut all = 0.;
    for (p, w) in points {
        let d = (*p - center).to_array();
        for i in 0..3 {
            for j in 0..3 {
                m[i][j] += w * d[i] * d[j];
            }
        }
        all += w;
    }
    let mut v = Mat3::IDENTITY.to_cols_array_2d();
    for _ in 0..12 {
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if m[p][q].abs() < 1e-20 {
                continue;
            }
            let angle = 0.5 * (2. * m[p][q]).atan2(m[q][q] - m[p][p]);
            let (s, c) = angle.sin_cos();
            for row in &mut m {
                let (a, b) = (row[p], row[q]);
                (row[p], row[q]) = (c * a - s * b, s * a + c * b);
            }
            for k in 0..3 {
                let (a, b) = (m[p][k], m[q][k]);
                (m[p][k], m[q][k]) = (c * a - s * b, s * a + c * b);
            }
            for k in 0..3 {
                let (a, b) = (v[p][k], v[q][k]);
                (v[p][k], v[q][k]) = (c * a - s * b, s * a + c * b);
            }
        }
    }
    let mut out = [0, 1, 2].map(|i| (Vec3::from(v[i]).normalize_or(Vec3::Z), m[i][i] / all));
    out.sort_by(|a, b| b.1.total_cmp(&a.1));
    out
}
fn mean(points: &[(Vec3, f32)]) -> Vec3 {
    let (sum, all) = (points.iter()).fold((Vec3::ZERO, 0.), |s, p| (s.0 + p.0 * p.1, s.1 + p.1));
    sum / all.max(1e-20)
}
/// The middle and half the thickness of a stretch of a tool, and how flat it is.
fn slice(
    points: &[(Vec3, f32)],
    from: Vec3,
    axis: Vec3,
    lo: f32,
    hi: f32,
) -> Option<(Vec3, f32, f32)> {
    let (u, v) = across(axis);
    let mut span = [(f32::INFINITY, f32::NEG_INFINITY); 8];
    let ways: [Vec3; 8] = std::array::from_fn(|k| {
        let (s, c) = (k as f32 * std::f32::consts::PI / 8.).sin_cos();
        u * c + v * s
    });
    let mut any = false;
    for (p, _) in points {
        let d = *p - from;
        if (lo..=hi).contains(&d.dot(axis)) {
            any = true;
            for (s, w) in span.iter_mut().zip(&ways) {
                let x = d.dot(*w);
                *s = (s.0.min(x), s.1.max(x));
            }
        }
    }
    let half = span.map(|s| (s.1 - s.0) / 2.);
    let (thin, wide) = half
        .iter()
        .fold((f32::INFINITY, 0f32), |a, h| (a.0.min(*h), a.1.max(*h)));
    let mid = |k: usize| (span[k].0 + span[k].1) / 2.;
    any.then(|| {
        (
            from + axis * ((lo + hi) / 2.) + u * mid(0) + v * mid(4),
            wide,
            thin / wide.max(1e-9),
        )
    })
}
fn handle(all: &[Draw], grip: &[Draw], at: Option<f32>, width: f32) -> Res<Handle> {
    let size = |d: &[Draw]| {
        let b = d.iter().filter_map(Draw::world_bounds);
        b.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
            .map_or(0., |b| (b.1 - b.0).length())
    };
    let whole = cloud(all, |_| true, (size(all) / 80.).max(1e-5));
    let points = cloud(grip, |_| true, (size(grip) / 80.).max(1e-5));
    if points.is_empty() || whole.is_empty() {
        return Err("hold: nothing to take hold of".into());
    }
    let mut center = mean(&points);
    let mut axis = spread(&points, center)[0].0;
    let ends = |axis: Vec3, center: Vec3| {
        (points.iter().map(|p| (p.0 - center).dot(axis)))
            .fold((f32::INFINITY, f32::NEG_INFINITY), |s, x| {
                (s.0.min(x), s.1.max(x))
            })
    };
    let heart = mean(&whole);
    let mut found = None;
    // The line of a handle is not the line of a hammer: look, then look again
    // along the piece that was found.
    for _ in 0..3 {
        // Up is where the weight is, or where it was modeled.
        let (lo, hi) = ends(axis, center);
        let lean = (heart - center).dot(axis) - (lo + hi) / 2.;
        let up = if lean.abs() > 0.04 * (hi - lo) {
            lean
        } else if axis.z.abs() > 0.2 {
            axis.z
        } else {
            -axis.y
        };
        if up < 0. {
            axis = -axis;
        }
        let (lo, hi) = ends(axis, center);
        let long = hi - lo;
        let take = width.min(long);
        let best = if let Some(at) = at {
            let mid = (lo + at * long).clamp(lo + take / 2., hi - take / 2.);
            slice(&points, center, axis, mid - take / 2., mid + take / 2.).map(|s| (mid, s))
        } else {
            // A thin round piece, away from the ends, low on a tool and in the
            // middle of a pole.
            let want = lo + long * if long > 7. * width { 0.45 } else { 0.22 };
            let n = (((long - take) / (0.2 * width)).ceil() as usize).clamp(1, 200);
            (0..=n)
                .filter_map(|i| {
                    let mid = lo + take / 2. + (long - take) * i as f32 / n as f32;
                    let s = slice(&points, center, axis, mid - take / 2., mid + take / 2.)?;
                    let cost = s.1 * (1.8 - 0.8 * s.2) * (1. + 0.35 * (mid - want).abs() / long);
                    Some((cost, mid, s))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|b| (b.1, b.2))
        };
        let (mid, (at, thick, _)) =
            best.ok_or("hold: no place to take hold of, name one with grip=PART")?;
        // Tilt the line to the piece itself.
        let half = (take / 2.).max(0.02 * long);
        let near: Vec<_> = (points.iter().copied())
            .filter(|p| ((p.0 - center).dot(axis) - mid).abs() < half)
            .filter(|p| (p.0 - at).reject_from_normalized(axis).length() < 1.2 * thick)
            .collect();
        let line = [mid - half * 0.7, mid + half * 0.7]
            .map(|m| slice(&near, center, axis, m - half * 0.3, m + half * 0.3).map(|s| s.0));
        if let [Some(a), Some(b)] = line {
            let to = (b - a).normalize_or(axis);
            if to.dot(axis) > 0.8 {
                axis = to;
            }
        }
        center = at;
        found = Some(thick);
    }
    let radius = found.unwrap_or(0.);
    // A barrel or an axe head points away from the wrist, and so do edges.
    let off = (heart - center).reject_from_normalized(axis);
    let long = spread(&whole, heart)[0].1.sqrt();
    let front = if off.length() > (0.12 * long).max(0.3 * radius) {
        off.normalize()
    } else {
        let flat: Vec<_> = (whole.iter())
            .map(|p| ((p.0 - center).reject_from_normalized(axis), p.1))
            .collect();
        let s = spread(&flat, mean(&flat));
        let (w, _) = s[0];
        let w = w.reject_from_normalized(axis).normalize_or(across(axis).0);
        if w.y > 0. || w.y == 0. && w.x < 0. {
            -w
        } else {
            w
        }
    };
    Ok(Handle {
        center,
        axis,
        front,
        radius,
    })
}
/// The hand joint of a side, whoever made the skeleton.
pub(super) fn joint(s: &Scene, left: bool) -> Option<String> {
    let ends = if left { "_L" } else { "_R" };
    let starts = if left { "Left" } else { "Right" };
    let own = (s.autorig.plan.iter())
        .flat_map(|p| &p.arms)
        .filter_map(|a| s.autorig.names.get(a[2]))
        .find(|n| n.ends_with(ends) || n.starts_with(starts));
    let l = &ends[1..];
    let known = [
        format!("Hand_{l}"),
        format!("{starts}Hand"),
        format!("Hand{l}"),
        format!("hand_{}", l.to_lowercase()),
        format!("hand.{l}"),
    ];
    (own.into_iter().chain(&known))
        .find(|n| s.rig.deform_joint(n).is_ok())
        .cloned()
}
pub(super) fn hold(s: &mut Scene, fields: &[&str]) -> Res<()> {
    let [body, side, parts, rest @ ..] = fields else {
        return Err(FORM.into());
    };
    let left = match side.to_ascii_lowercase().as_str() {
        "l" | "left" => true,
        "r" | "right" => false,
        _ => return Err(FORM.into()),
    };
    let mut o = crate::parse::Options::parse(rest, &["grip", "at", "turn", "flip"])?;
    let at = o.number("at", 0., 1.)?;
    let turn = o.number("turn", -360., 360.)?.unwrap_or(0.);
    let flip = o.toggle("flip")?.unwrap_or(false);
    let items = s.selected(parts)?;
    let figure: Vec<Draw> = (s.selected(body)?.into_iter())
        .filter(|(id, _)| items.iter().all(|i| i.0 != *id))
        .map(|(_, d)| d)
        .collect();
    let grips: Vec<Draw> = if let Some(g) = o.take("grip") {
        s.selected(g)?.into_iter().map(|i| i.1).collect()
    } else {
        // A part that says it is the handle is.
        const NAMES: [&str; 9] = [
            "grip", "handle", "hilt", "haft", "shaft", "stick", "pole", "staff", "wrap",
        ];
        let named = |id: &str| {
            let last = id.rsplit('.').next().unwrap_or(id).to_lowercase();
            NAMES.iter().position(|n| last.contains(n))
        };
        let best = items.iter().filter_map(|i| named(&i.0)).min();
        (items.iter())
            .filter(|i| best.is_none() || named(&i.0) == best)
            .map(|i| i.1.clone())
            .collect()
    };
    let bone = joint(s, left);
    let wrist = (bone.as_ref())
        .and_then(|b| s.rig.deform_joint(b).ok())
        .and_then(|j| s.rig.layout().0.get(j).copied());
    let who = if left { "left" } else { "right" };
    let fist = fist(&figure, left, wrist).ok_or_else(|| {
        format!("hold: the {who} hand of {body} is open. Make the person with hands=grip")
    })?;
    let all: Vec<Draw> = items.iter().map(|i| i.1.clone()).collect();
    let tool = handle(&all, &grips, at, fist.width)?;
    let frame = |axis: Vec3, front: Vec3| Mat3::from_cols(axis.cross(front), axis, front);
    let up = if flip { -fist.axis } else { fist.axis };
    let spin = Quat::from_axis_angle(up, turn.to_radians());
    let turned =
        spin * Quat::from_mat3(&(frame(up, fist.out) * frame(tool.axis, tool.front).transpose()));
    for (id, _) in &items {
        if s.attachments.contains_key(id) {
            return Err(format!("unsnap {id} before it goes into a hand"));
        }
    }
    let objects = Arc::make_mut(&mut s.objects);
    for (id, _) in &items {
        let o = objects.get_mut(id).unwrap();
        o.position = fist.center + turned * (o.position - tool.center);
        o.rotation = (turned * o.rotation).normalize();
    }
    let ids: Vec<String> = items.into_iter().map(|i| i.0).collect();
    let state = Arc::make_mut(&mut s.autorig);
    state.held.retain(|h| !ids.contains(&h.0));
    state.fists[usize::from(left)] = Some((fist.center, up));
    state.held.extend(ids.iter().map(|id| (id.clone(), left)));
    let mut note = format!("hold: {parts} in the {who} hand");
    if let Some(bone) = &bone {
        for id in &ids {
            s.rig.edit(&["bind", id, bone], &ids)?;
        }
        note += &format!(", bound to {bone}");
    } else {
        note += ", autorig binds it there";
    }
    let mm = |r: f32| (r * 2000.).round();
    if tool.radius > 1.25 * fist.radius || tool.radius < 0.55 * fist.radius {
        note += &format!(
            ". The handle is {} mm thick and the grip {} mm wide: body .. handle={:.3} fits",
            mm(tool.radius),
            mm(fist.radius),
            tool.radius
        );
    }
    say(note);
    Ok(())
}

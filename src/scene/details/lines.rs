//! Work in widths relative to the first socket. The two end tangents
//! come from the fittings. Only intermediate points are free in space.
use super::*;

struct End {
    p: Vec3,
    tangent: Vec3,
}
fn fitting(b: &mut Part, pos: Vec3, n: Vec3, toward: Vec3, hose: bool, elbow: f32) -> Res<End> {
    let across = (toward - n * toward.dot(n)).normalize_or(n.any_orthonormal_vector());
    let (sin, cos) = elbow.to_radians().sin_cos();
    let tangent = n * cos + across * sin;
    let q = Quat::from_rotation_arc(Vec3::Z, n);
    let sides = b.quality(7, 5);
    if !hose {
        b.at(pos, q, |b| {
            b.disc(Metal, O, 0.95, 0.55, 6);
            let mut profile = vec![(0.78, 0.51), (0.78, 0.95), (0.68, 1.03)];
            if !b.low {
                profile.extend([(0.732, 1.19), (0.633, 1.32), (0.701, 1.44), (0.597, 1.58)])
            }
            profile.extend([(0.621, 1.94), (0.515, 2.20)]);
            b.spin(Dark, sides, &profile);
        });
        return Ok(End {
            p: pos + n * 1.94,
            tangent: n,
        });
    }
    b.at(pos, q, |b| {
        b.disc(Metal, O, 0.75, 0.45, 6);
        b.at(z(0.42), rz(15.), |b| b.disc(Metal, O, 0.693, 0.78, 6));
    });
    let neck = pos + n * 1.31;
    let base = if elbow == 0. {
        b.rod(Metal, pos + n * 1.17, neck + n * 0.1, 0.561, sides);
        neck
    } else {
        let knee = neck + n * 0.82;
        let end = knee + tangent * 0.94;
        b.tube(
            Metal,
            0.55,
            sides,
            &[pos + n * 1.14, neck + n * 0.54, knee + tangent * 0.36, end],
        )?;
        end - tangent * 0.09
    };
    b.at(base, Quat::from_rotation_arc(Vec3::Z, tangent), |b| {
        let mut p = vec![(0.549, 0.042), (0.65, 0.111)];
        if !b.low {
            p.extend([
                (0.65, 0.536),
                (0.603, 0.608),
                (0.65, 0.674),
                (0.65, 1.025),
                (0.602, 1.09),
                (0.65, 1.157),
            ])
        }
        p.extend([(0.65, 1.418), (0.521, 1.49)]);
        b.spin(Metal, sides, &p);
    });
    Ok(End {
        p: base + tangent * 1.25,
        tangent,
    })
}

pub(super) fn build(b: &mut Part, kind: &str, o: &mut Options, places: &snap::Places) -> Res<()> {
    let hose = kind == "hose";
    let (style, slot, boots, elbow, armor) = if hose {
        (
            choice(o, "style", "rubber|braided")?,
            Dark,
            "both",
            choice(o, "elbow", "0|45|90")?.parse().unwrap(),
            flag(o, "armor", false)?,
        )
    } else {
        let slot = if choice(o, "color", "dark|accent")? == "dark" {
            Dark
        } else {
            Accent
        };
        (
            choice(o, "style", "smooth|ribbed|coiled")?,
            slot,
            choice(o, "boots", "both|start|none|eye")?,
            0.,
            false,
        )
    };
    let origin = places.mounts[0].p;
    let span = (places.mounts[1].p - origin) / b.w;
    let length = span.length();
    if length < 2.1 || !length.is_finite() {
        return Err("separate the two ends by at least 2.1 widths or use a smaller w=".into());
    }
    if elbow == 90. && length < 6. {
        return Err(
            "two right-angle fittings need at least six widths, reduce w= or use elbow=0".into(),
        );
    }
    let mut ends = vec![];
    for (i, m) in places.mounts.iter().enumerate() {
        let p = (m.p - origin) / b.w;
        let n = m.frame.z_axis;
        let toward = if i == 0 { span } else { -span };
        let end = if boots == "eye" {
            let guide = if i == 0 {
                places.vias.first()
            } else {
                places.vias.last()
            };
            let dir = guide.map_or(toward, |q| (*q - m.p) / b.w);
            let p = fittings::anchor(b, m, p, dir);
            End {
                p,
                tangent: (dir - n * dir.dot(n)).normalize_or(m.frame.y_axis),
            }
        } else if boots == "both" || (boots == "start" && i == 0) {
            fitting(b, p, n, toward, hose, elbow)?
        } else {
            End { p, tangent: n }
        };
        ends.push(end);
    }
    let mut knots = vec![ends[0].p];
    knots.extend(places.vias.iter().map(|p| (*p - origin) / b.w));
    knots.push(ends[1].p);
    if knots.windows(2).any(|p| {
        p[0].distance(p[1]) < 1. || !p[1].is_finite() || p[1].abs().max_element() * b.w > 1e5
    }) {
        return Err(
            "keep via points and fitting tips at least one width apart and near the model".into(),
        );
    }
    // A pair of elbows can take up most of a short run. Only the free
    // section can droop, so base the default on the fitting tips.
    let free = ends[0].p.distance(ends[1].p);
    let sag = o
        .number("sag", 0., 1e4)?
        .map_or(if hose { 0.14 } else { 0.18 } * free, |m| m / b.w);
    let route = Route {
        span,
        ends,
        boots,
        hose,
        sag,
        places,
    };
    let last = knots.len() - 1;
    let per = if style == "coiled" {
        ((length * 1.6) as usize).clamp(10, 36).min(480 / last)
    } else {
        b.quality(10, 7)
    };
    let path = route.bend(&knots, per, style == "coiled");
    let sides = b.quality(8, if hose { 6 } else { 5 });
    b.tube(slot, 0.5, sides, &path)?;
    if armor {
        wrap(b, &path, 0.068, 1.)?;
    }
    if style == "braided" {
        wrap(b, &path, 0.04, 1.)?;
        wrap(b, &path, 0.04, -1.)?;
    }
    if style == "ribbed" {
        for trio in path.windows(3) {
            let axis = (trio[2] - trio[0]).normalize_or(Vec3::Z);
            b.rod(
                slot,
                trio[1] - 0.079 * axis,
                trio[1] + 0.079 * axis,
                0.545,
                b.quality(7, 5),
            );
        }
    }
    Ok(())
}

struct Route<'a> {
    span: Vec3,
    ends: Vec<End>,
    boots: &'a str,
    hose: bool,
    sag: f32,
    places: &'a snap::Places,
}
impl Route<'_> {
    fn bend(&self, knots: &[Vec3], per: usize, coil: bool) -> Vec<Vec3> {
        let Self {
            span,
            ref ends,
            boots,
            hose,
            sag,
            places,
        } = *self;
        let last = knots.len() - 1;
        let tangent = |i: usize| {
            if i == 0 {
                ends[0].tangent
            } else if i == last {
                -ends[1].tangent
            } else {
                (knots[i + 1] - knots[i - 1]).normalize_or_zero()
            }
        };
        let mut path = vec![];
        for i in 0..last {
            let (a, c) = (knots[i], knots[i + 1]);
            let d = a.distance(c);
            let arm = if tangent(i).dot(tangent(i + 1)) > 0.95 {
                d / 3.
            } else {
                (d * if hose { 0.28 } else { 0.22 }).max(2.).min(0.6 * d)
            };
            let turns = (d / 5.).floor().clamp(1., 4.);
            let exit = (3. * arm / per as f32).min(1.);
            for j in 0..per {
                let t = j as f32 / per as f32;
                let u = 1. - t;
                let mut p = a.lerp(c, t * t * (3. - 2. * t))
                    + 3. * arm * t * u * (u * tangent(i) - t * tangent(i + 1))
                    - z(16. * sag * t * t * u * u / last as f32);
                let at = (i as f32 + t) / last as f32;
                if coil {
                    let axis = (c - a).normalize();
                    let x = axis.any_orthonormal_vector();
                    let (sin, cos) = (t * TAU * turns).sin_cos();
                    p += (d * 0.079).min(1.3)
                        * (PI * t).sin().powi(2)
                        * (cos * x + sin * axis.cross(x));
                }
                // Project gravity out of the panel at a top connection. Guard
                // both exits, and the whole span on the same plane.
                for (k, m) in places.mounts.iter().enumerate() {
                    let n = m.frame.z_axis;
                    let base = if k == 0 { O } else { span };
                    let dist = if k == 0 { at } else { 1. - at };
                    let coplanar =
                        n.dot(places.mounts[1 - k].frame.z_axis) > 0.99 && span.dot(n).abs() < 0.1;
                    if coplanar || dist < 0.225 {
                        let clearance = (at.min(1. - at) * arm * 2.).min(0.65);
                        p += n * (clearance - (p - base).dot(n)).max(0.);
                    }
                }
                // A bare cable has no gland to hide the end cap. Keep that
                // cross section exactly parallel to the mounting face.
                if i == 0 && j == 1 && boots == "none" {
                    p = a + tangent(i) * exit;
                }
                if i + 1 == last && j + 1 == per && boots != "both" {
                    p = c - tangent(last) * exit;
                }
                path.push(p);
            }
        }
        path.push(ends[1].p);
        path
    }
}

/// Parallel transport a wire around the hose. Tuck the ends under the ferrules.
fn wrap(b: &mut Part, path: &[Vec3], r: f32, hand: f32) -> Res<()> {
    let segments = path.len() - 1;
    let samples = b.quality(6, 4).min(500 / segments).max(1);
    let mut points = vec![];
    let mut axis = (path[1] - path[0]).normalize();
    let mut across = axis.any_orthonormal_vector();
    let mut phase = if hand < 0. { PI * 0.5 } else { 0. };
    for (i, pair) in path.windows(2).enumerate() {
        let next = (pair[1] - pair[0]).normalize();
        let rotated = Quat::from_rotation_arc(axis, next) * across;
        for j in 0..samples {
            let t = j as f32 / samples as f32;
            let center = pair[0].lerp(pair[1], t);
            let (sin, cos) = phase.sin_cos();
            let x = across.lerp(rotated, t).normalize_or(rotated);
            let radial = cos * x + sin * axis.lerp(next, t).cross(x);
            let tuck = if i == 0 && j == 0 { 0.36 } else { 0.495 };
            points.push(center + tuck * radial);
            phase += hand * TAU / samples as f32;
        }
        across = rotated;
        axis = next;
    }
    points.push(path[segments] + 0.36 * across);
    b.tube(Metal, r, 3, &points)
}

//! Runs use widths relative to the first anchor. Local Z follows the
//! shaft, Y points toward the viewer, X runs across a ladder rung.
use super::*;

pub(super) fn is_run(kind: &str) -> bool {
    matches!(
        kind,
        "piston" | "spring" | "strut" | "pipe" | "chain" | "rope" | "ladder" | "railing" | "track"
    )
}
fn along(axis: Vec3, face: Vec3) -> Quat {
    let right = face
        .cross(axis)
        .try_normalize()
        .unwrap_or_else(|| axis.any_orthonormal_vector());
    Quat::from_mat3(&Mat3::from_cols(right, axis.cross(right), axis))
}
pub(super) fn build(
    b: &mut Part,
    kind: &str,
    o: &mut Options,
    places: &snap::Places,
    seed: u32,
) -> Res<()> {
    let start = &places.mounts[0];
    let span = (places.mounts[1].p - start.p) / b.w;
    let length = span.length();
    let face = start.frame.z_axis;
    let mut path = vec![O];
    path.extend(places.vias.iter().map(|p| (*p - start.p) / b.w));
    path.push(span);
    if path.iter().any(|p| !p.is_finite() || p.length() > 1e5) {
        return Err("keep the run near the model or increase w=".into());
    }
    if kind == "track" {
        return track(b, o, &path, face);
    }
    if path.len() > 2 && !matches!(kind, "pipe" | "rope") {
        return Err(format!("{kind} needs just two points, use at=start/end"));
    }
    let min = match kind {
        "ladder" => 0.55,
        "piston" => 3.5,
        "chain" => 2.5,
        _ => 1.5,
    };
    if path.windows(2).any(|p| p[0].distance(p[1]) < min) || length < min {
        return Err(format!(
            "separate the points by at least {min} widths or reduce w="
        ));
    }
    let phase = mix32(seed) as f32 / u32::MAX as f32;
    if kind == "pipe" {
        return pipe(b, o, &path, face, phase);
    }
    if kind == "railing" {
        return railing(b, o, span);
    }
    if kind == "rope" && flag(o, "eyes", false)? {
        if flag(o, "loops", false)? {
            return Err("choose eyes or loops".into());
        }
        let last = path.len() - 1;
        for (i, j, k) in [(0, 1, 0), (last, last - 1, 1)] {
            path[i] = fittings::anchor(b, &places.mounts[k], path[i], path[j] - path[i]);
        }
        if path.windows(2).any(|p| p[0].distance(p[1]) < min) {
            return Err("move the eyes farther from the guides".into());
        }
    }
    if kind == "chain" || kind == "rope" {
        let sag = o.number("sag", 0., 1e4)?.map(|d| d / b.w);
        let mut route = vec![path[0]];
        for edge in path.windows(2) {
            let [a, c] = [edge[0], edge[1]];
            let d = a.distance(c);
            let drop = sag.map_or(0.13 * d, |s| s / (path.len() - 1) as f32);
            // A vertical span hangs straight. Fade out sag near the poles.
            let horizontal = (c - a).truncate().length() / d;
            let n = if kind == "chain" {
                64
            } else {
                b.quality(10, 5)
            };
            for i in 1..=n {
                let t = i as f32 / n as f32;
                route.push(a.lerp(c, t) - z(4. * drop * horizontal * t * (1. - t)));
            }
        }
        return if kind == "rope" {
            rope(b, o, &route, phase)
        } else {
            chain(b, &route, face)
        };
    }
    b.at(O, along(span / length, face), |b| match kind {
        "piston" => {
            piston(b, length, phase);
            Ok(())
        }
        "spring" => spring(b, o, length, phase),
        "strut" => strut(b, o, length),
        _ => ladder(b, o, length),
    })
}
fn piston(b: &mut Part, l: f32, phase: f32) {
    let n = b.quality(12, 6);
    let end = 0.59 * l;
    b.spin(
        Main,
        n,
        &[(0.38, 0.38), (0.5, 0.56), (0.5, end - 0.23), (0.455, end)],
    );
    b.spin(
        Metal,
        n,
        &[(0.52, end - 0.24), (0.52, end + 0.02), (0.43, end + 0.10)],
    );
    b.disc(Dark, z(end + 0.09), 0.32, 0.075, n);
    b.disc(Metal, z(end + 0.14), 0.226, l - end - 0.55, n);
    for (p, q) in [(O, Quat::IDENTITY), (z(l), rx(180.))] {
        b.at(p, q, |b| {
            // Forged eye and a shouldered through-pin with hex keeper.
            b.at(O, rx(-90.), |b| {
                b.disc(Main, z(-0.29), 0.446, 0.58, n);
                b.disc(Metal, z(-0.35), 0.25, 0.70, n);
                if !b.low {
                    b.disc(Dark, z(0.34), 0.214, 0.042, 10);
                    b.at(z(0.377), rz(phase * 60.), |b| {
                        b.disc(Metal, O, 0.149, 0.087, 6)
                    });
                }
            });
            b.spin(
                Main,
                b.quality(9, 5),
                &[(0.32, 0.23), (0.31, 0.46), (0.25, 0.59)],
            );
        });
    }
    if !b.low {
        b.disc(Metal, z(0.63), 0.509, 0.095, n);
        b.disc(Accent, z(end - 0.48), 0.506, 0.116, n);
        b.disc(Dark, z(l - 0.67), 0.263, 0.105, 8);
    }
    for h in [0.91, end - 0.65] {
        b.at(z(h), rz(phase * 32. - 16.) * ry(90.), |b| {
            b.disc(Main, z(0.43), 0.17, 0.18, b.quality(8, 5));
            b.disc(Metal, z(0.59), 0.139, 0.14, 6);
            if !b.low {
                b.disc(Dark, z(0.72), 0.079, 0.033, 6);
            }
        });
    }
}
fn spring(b: &mut Part, o: &mut Options, l: f32, phase: f32) -> Res<()> {
    let turns = o.count("coils", 3, 12)?.unwrap_or(6);
    let shock = flag(o, "shock", false)?;
    let cage = flag(o, "cage", false)?;
    let thick = 0.098_f32.min(0.42 * (l - 0.34) / turns as f32);
    let sides = b.quality(if turns > 9 { 7 } else { 8 }, 5);
    let steps = b.quality((1080 / (turns * sides)).clamp(12, 20), 9);
    let total = turns * steps;
    let travel = l - 0.30 - 0.20 * thick;
    // Ease into the working pitch over the first and last turns. Grind
    // their undersides flat against the seats.
    let pitch = (travel - 3.6 * thick) / (turns as f32 - 1.8);
    let wire = circle(sides, thick);
    let mut rings = Vec::new();
    for i in 0..=total {
        let t = i as f32 / steps as f32;
        let u = t.min(turns as f32 - t);
        let active = (u - 0.58).max(0.);
        let ramp = (active / 0.64).min(1.);
        let slope = 2. * thick + (pitch - 2. * thick) * ramp;
        let rise = 2. * thick * u + (pitch - 2. * thick) * ramp * (active - 0.32 * ramp);
        let h = 0.15 + 0.1 * thick + rise;
        let h = if i * 2 <= total { h } else { l - h };
        let radial = Vec2::from_angle(TAU * (phase + t)).extend(0.);
        let r = 0.5 - thick;
        let tangent = Vec3::Z.cross(radial) * (TAU * r) + z(slope);
        let cross = tangent.normalize().cross(radial);
        rings.push(
            wire.iter()
                .map(|p| {
                    let mut q = radial * (r + p.x) + z(h) + cross * p.y;
                    q.z = q.z.clamp(0.15, l - 0.15);
                    q
                })
                .collect(),
        );
    }
    machine::loft(b, Accent, &rings);
    let n = b.quality(16, 8);
    for (p, q) in [(O, Quat::IDENTITY), (z(l), rx(180.))] {
        b.at(p, q, |b| {
            let r = if cage { 0.682 } else { 0.543 };
            b.spin(Dark, n, &[(0.34, 0.), (r, 0.062), (r, 0.154)]);
            if cage {
                b.disc(Metal, z(0.055), r + 0.008, 0.038, n);
            }
        });
    }
    if cage {
        for p in circle(3, 0.585) {
            b.disc(Metal, p.extend(0.139), 0.048, l - 0.278, b.quality(8, 5));
            if !b.low {
                for h in [0.144, l - 0.21] {
                    b.disc(Dark, p.extend(h), 0.074, 0.066, 6);
                }
            }
        }
    }
    if shock {
        b.disc(Main, z(0.11), 0.218, 0.55 * l, n);
        b.disc(Metal, z(0.53 * l), 0.105, 0.47 * l - 0.11, n);
        if !b.low {
            b.disc(Metal, z(0.55 * l), 0.243, 0.124, n);
        }
    }
    Ok(())
}
fn strut(b: &mut Part, o: &mut Options, l: f32) -> Res<()> {
    let profile = choice(o, "profile", "round|square|I")?;
    let holes = flag(o, "holes", profile == "I")?;
    if profile == "round" && holes {
        return Err("use profile=I or square for holes=1".into());
    }
    for (p, q) in [(O, Quat::IDENTITY), (z(l), rx(180.))] {
        b.at(p, q, |b| {
            b.block(Metal, z(0.07), v(1.54, 1.15, 0.14), 0.115);
            if !b.low {
                for side in [-1., 1.] {
                    b.disc(Dark, v(0.627 * side, 0., 0.13), 0.092, 0.102, 6);
                    b.at(v(0., 0.22 * side, 0.), rx(90.), |b| {
                        let x = side * 0.46;
                        let mut brace =
                            [vec2(x, 0.10), vec2(x + side * 0.219, 0.10), vec2(x, 0.486)];
                        if side < 0. {
                            brace.reverse();
                        }
                        b.plate(Metal, &brace, &[], -0.047, 0.047);
                    });
                }
            }
        });
    }
    if profile == "round" {
        b.disc(Main, z(0.12), 0.5, l - 0.24, b.quality(14, 7));
        if !b.low {
            for h in [0.133, l - 0.368] {
                b.disc(Metal, z(h), 0.528, 0.235, 12);
            }
        }
    } else {
        let beam = profile == "I";
        let thick = if beam { 0.115 } else { 1. };
        let w = if beam { 0.8 } else { 1. };
        if beam {
            for x in [-0.44, 0.44] {
                b.block(Main, v(x, 0., l * 0.5), v(0.12, 0.78, l - 0.212), 0.015);
            }
        }
        let n = if holes {
            (((l - 0.36) / 0.81).floor() as usize).clamp(1, 32)
        } else {
            0
        };
        let holes: Vec<_> = (0..n)
            .map(|i| {
                let y = (l - 0.36) * ((i as f32 + 0.5) / n as f32 - 0.5);
                circle(b.quality(10, 5), 0.247)
                    .into_iter()
                    .map(|p| p + vec2(0., y))
                    .collect()
            })
            .collect();
        b.at(z(0.5 * l), rx(90.), |b| {
            b.perforate(
                Main,
                &rect(w, l - 0.24, 0.),
                &holes,
                -thick * 0.5,
                thick * 0.5,
            )
        })?;
    }
    Ok(())
}
fn ladder(b: &mut Part, o: &mut Options, l: f32) -> Res<()> {
    let pitch = o
        .number("spacing", 0.16 * b.w, 5. * b.w)?
        .map_or(0.62, |p| p / b.w);
    let n = ((l / pitch).round() as usize).clamp(1, 128);
    for x in [-0.46, 0.46] {
        b.block(Main, v(x, 0., 0.5 * l), v(0.08, 0.15, l), 0.012);
        for h in [0.06, l - 0.06] {
            b.block(Dark, v(x, 0., h), v(0.093, 0.163, 0.12), 0.014);
            if !b.low {
                b.block(
                    Accent,
                    v(x, 0., if h < 0.1 { 0.153 } else { l - 0.153 }),
                    v(0.084, 0.155, 0.042),
                    0.,
                );
            }
        }
    }
    for i in 0..n {
        let h = (i as f32 + 0.5) * l / n as f32;
        b.rod(
            Metal,
            v(-0.45, 0., h),
            v(0.45, 0., h),
            0.042,
            b.quality(8, 4),
        );
        if !b.low {
            b.rod(Dark, v(-0.287, 0., h), v(0.287, 0., h), 0.051, 8);
            for x in [-0.46, 0.46] {
                b.rod(Metal, v(x - 0.045, 0., h), v(x + 0.045, 0., h), 0.031, 6);
            }
        }
    }
    Ok(())
}
fn railing(b: &mut Part, o: &mut Options, span: Vec3) -> Res<()> {
    let l = span.truncate().length();
    if l < 1.5 {
        return Err("separate the railing feet horizontally by at least 1.5 widths".into());
    }
    let h = b.height(o, 21., 3., 100.)?;
    let pitch = o
        .number("spacing", 2. * b.w, 100. * b.w)?
        .map_or(23., |p| p / b.w);
    let n = ((l / pitch).ceil() as usize).clamp(1, 96);
    for i in 0..=n {
        let pos = span * (i as f32 / n as f32);
        b.at(pos, Quat::IDENTITY, |b| {
            b.spin(
                Metal,
                b.quality(9, 5),
                &[(1.27, 0.), (1.27, 0.24), (0.61, 0.51)],
            );
            b.disc(Main, z(0.44), 0.47, h - 0.45, b.quality(8, 5));
            if !b.low {
                b.disc(Dark, z(0.49), 0.55, 0.28, 8);
                b.disc(Main, z(h - 0.74), 0.54, 0.66, 8);
                for p in circle(3, 0.96) {
                    b.disc(Dark, p.extend(0.21), 0.133, 0.22, 6);
                }
            }
        });
    }
    let extra = span.normalize() * 0.48;
    for level in [h * 0.5, h] {
        let r = if level == h { 0.54 } else { 0.34 };
        b.rod(
            Main,
            z(level) - extra,
            z(level) + span + extra,
            r,
            b.quality(10, 6),
        );
    }
    Ok(())
}
// Cut the straight portions back to tangency. Keep one unbroken sweep
// through every circular bend, with flanges square to the end segments.
fn pipe(b: &mut Part, o: &mut Options, path: &[Vec3], face: Vec3, phase: f32) -> Res<()> {
    let copper = choice(o, "style", "steel|copper-like")? == "copper-like";
    let valve = flag(o, "valve", false)?;
    let body = if copper { Accent } else { Main };
    let mut sweep = vec![O];
    let mut longest = (O, O);
    let mut straight = O;
    for triple in path.windows(3) {
        let [a, p, c] = [triple[0], triple[1], triple[2]];
        let (u, v) = ((p - a).normalize(), (c - p).normalize());
        let angle = u.angle_between(v);
        if angle < 0.01 {
            continue;
        }
        let tan = (0.5 * angle).tan();
        let radius = 1.56_f32.min(0.43 * p.distance(a).min(c.distance(p)) / tan);
        if angle > 3.12 || radius < 0.58 {
            return Err("pipe bend too tight, spread the via points or reduce w=".into());
        }
        let axis = u.cross(v).normalize();
        let incoming = p - u * (radius * tan);
        let center = incoming + axis.cross(u) * radius;
        if incoming.distance(straight) > longest.0.distance(longest.1) {
            longest = (straight, incoming);
        }
        let steps = (angle * b.quality(2.9, 1.6)).ceil() as usize;
        for i in 0..=steps {
            sweep.push(
                center
                    + Quat::from_axis_angle(axis, angle * i as f32 / steps as f32)
                        * (incoming - center),
            );
        }
        straight = *sweep.last().unwrap();
    }
    let end = *path.last().unwrap();
    if end.distance(straight) > longest.0.distance(longest.1) {
        longest = (straight, end);
    }
    sweep.push(end);
    let n = b.quality(10, 6);
    // Leave the exposed face to the flange. The pipe cap sits behind
    // the dark recess, clear of the mounting plane.
    let last = sweep.len() - 1;
    sweep[0] = sweep[1].normalize() * 0.28;
    sweep[last] = end + (sweep[last - 1] - end).normalize() * 0.28;
    b.tube(body, 0.5, n, &sweep)?;
    for (a, c) in [(O, sweep[1]), (end, sweep[sweep.len() - 2])] {
        b.at(a, along((c - a).normalize(), face), |b| {
            b.spin(
                Metal,
                n,
                &[
                    (0.96, 0.),
                    (0.96, 0.21),
                    (0.52, 0.45),
                    (0.39, 0.45),
                    (0.39, 0.),
                    (0.96, 0.),
                ],
            );
            if !b.low {
                b.disc(Dark, z(0.203), 0.435, 0.097, 8);
                for p in circle(4, 0.779) {
                    b.at(p.extend(0.262), rz(phase * 60.), |b| {
                        b.disc(Dark, O, 0.106, 0.158, 6)
                    });
                }
            }
        });
    }
    if valve {
        let (a, c) = longest;
        if c.distance(a) < 2.6 {
            return Err("leave a straight pipe section of 2.6 widths for valve=1".into());
        }
        b.at((a + c) * 0.5, along((c - a).normalize(), face), |b| {
            b.spin(
                Metal,
                n,
                &[(0.60, -0.82), (0.82, -0.37), (0.82, 0.37), (0.60, 0.82)],
            );
            b.at(O, rx(-90.), |b| {
                b.disc(Metal, z(0.62), 0.49, 0.48, 6);
                b.disc(Dark, z(1.08), 0.17, 0.85, 6);
                machine::handwheel(b, 1.81, 1.23, phase * 60.);
            });
        });
    }
    Ok(())
}

// Sample the hanging line by distance, so the low point of a deep chain
// has the same pitch as its ends.
struct Curve<'a> {
    points: &'a [Vec3],
    lengths: Vec<f32>,
    length: f32,
}
impl<'a> Curve<'a> {
    fn new(points: &'a [Vec3]) -> Self {
        let mut lengths = vec![0.];
        let mut length = 0.;
        for pair in points.windows(2) {
            length += pair[0].distance(pair[1]);
            lengths.push(length);
        }
        Self {
            points,
            lengths,
            length,
        }
    }
    fn at(&self, t: f32) -> Vec3 {
        let d = t * self.length;
        let j = self
            .lengths
            .partition_point(|&p| p < d)
            .clamp(1, self.points.len() - 1);
        self.points[j - 1].lerp(
            self.points[j],
            (d - self.lengths[j - 1]) / (self.lengths[j] - self.lengths[j - 1]),
        )
    }
}
fn chain(b: &mut Part, points: &[Vec3], face: Vec3) -> Res<()> {
    let curve = Curve::new(points);
    let count = (curve.length / 1.23).round().max(2.);
    if count > 512. {
        return Err("use at most 512 links, shorten the chain or increase w=".into());
    }
    let pitch = curve.length / count;
    let mut link = vec![];
    let n = b.quality(4, 3);
    for sign in [1., -1.] {
        for i in 0..=n {
            let a = PI * i as f32 / n as f32;
            link.push(v(0.37 * a.cos(), 0., 0.5 * pitch - 0.19 + 0.37 * a.sin()) * sign);
        }
    }
    link.push(link[0]);
    let mut normal = face;
    for i in 0..count as usize {
        let a = curve.at(i as f32 / count);
        let c = curve.at((i + 1) as f32 / count);
        let q = along((c - a).normalize(), normal);
        normal = q * Vec3::Y;
        b.at((a + c) * 0.5, q * rz(18. + 90. * (i % 2) as f32), |b| {
            b.tube(Metal, 0.13, b.quality(6, 3), &link)
        })?;
    }
    Ok(())
}
fn rope(b: &mut Part, o: &mut Options, path: &[Vec3], phase: f32) -> Res<()> {
    let wire = choice(o, "style", "rope|wire")? == "wire";
    let loops = flag(o, "loops", false)?;
    let slot = if wire { Metal } else { Main };
    if b.low {
        b.tube(slot, 0.5, 6, path)?;
    } else {
        // Parallel transport three strands while accumulating twist by
        // distance. Preserve guide knots even on very unequal spans.
        let curve = Curve::new(path);
        let mut strands = [vec![], vec![], vec![]];
        let mut axis = (path[1] - path[0]).normalize();
        let mut right = axis.any_orthonormal_vector();
        let pitch = if wire { 8. } else { 5.5 };
        let steps = (curve.length * 1.46).clamp(12., 160.);
        let turns = (curve.length / pitch).min(steps / 7.);
        for i in 0..path.len() {
            let next = if i + 1 == path.len() {
                axis
            } else {
                (path[i + 1] - path[i]).normalize()
            };
            if axis.dot(next) < -0.96 {
                return Err("rope turns back on itself, spread the via points".into());
            }
            right = Quat::from_rotation_arc(axis, next) * right;
            let d = curve.lengths[i];
            let len = curve.lengths.get(i + 1).copied().unwrap_or(d) - d;
            let n = (steps * len / curve.length).ceil().max(1.) as usize;
            for j in 0..n {
                let t = j as f32 / n as f32;
                let center = path[i] + next * (t * len);
                for (k, strand) in strands.iter_mut().enumerate() {
                    let a = TAU * (phase + k as f32 / 3. + turns * (d + len * t) / curve.length);
                    strand.push(center + 0.249 * (right * a.cos() + next.cross(right) * a.sin()));
                }
            }
            axis = next;
        }
        for strand in strands {
            b.tube(slot, 0.253, 5, &strand)?;
        }
    }
    if loops {
        let last = path.len() - 1;
        for (a, c) in [(path[0], path[1]), (path[last], path[last - 1])] {
            b.at(a, along((a - c).normalize(), Vec3::NEG_Y), |b| {
                b.disc(
                    if wire { Metal } else { Dark },
                    z(-0.81),
                    0.562,
                    0.98,
                    b.quality(9, 5),
                );
                let n = b.quality(12, 7);
                let mut ring: Vec<_> = (0..n)
                    .map(|i| {
                        let a = TAU * i as f32 / n as f32;
                        v(0.87 * a.sin(), 0., 1.25 - 1.32 * a.cos())
                    })
                    .collect();
                ring.push(ring[0]);
                b.tube(slot, 0.344, b.quality(6, 4), &ring)
            })?;
        }
    }
    Ok(())
}

// Taut belt around equal radii: the convex hull of the axle centers,
// offset by r. Each straight tangent alternates with an exact circular arc.
fn track(b: &mut Part, o: &mut Options, points: &[Vec3], normal: Vec3) -> Res<()> {
    let radius = o
        .number("r", 0.32 * b.w, 20. * b.w)?
        .map_or(0.92, |m| m / b.w);
    if points.iter().any(|p| p.dot(normal).abs() > 0.001) {
        return Err("put track centers in one plane perpendicular to face=".into());
    }
    let u = normal.any_orthonormal_vector();
    let v_axis = normal.cross(u);
    let mut pts: Vec<_> = points
        .iter()
        .map(|p| vec2(p.dot(u), p.dot(v_axis)))
        .collect();
    pts.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    pts.dedup();
    if pts.len() < 2 {
        return Err("give at least two distinct wheel centers".into());
    }
    let mut hull: Vec<Vec2> = vec![];
    for _ in 0..2 {
        let start = hull.len();
        for &p in &pts {
            while hull.len() > start + 1 {
                let a = hull[hull.len() - 2];
                let c = hull[hull.len() - 1];
                if (c - a).perp_dot(p - a) > 0. {
                    break;
                }
                hull.pop();
            }
            hull.push(p);
        }
        hull.pop();
        pts.reverse();
    }
    let mut route = vec![];
    let n = hull.len();
    for i in 0..n {
        let p = hull[i];
        let from = (p - hull[(i + n - 1) % n]).normalize();
        let to = (hull[(i + 1) % n] - p).normalize();
        let angle = from.dot(to).clamp(-1., 1.).acos();
        let steps = (angle * 10.).ceil().max(1.) as usize;
        for j in 0..=steps {
            let radial = Vec2::from_angle(angle * j as f32 / steps as f32).rotate(-from.perp());
            let pt = p + radial * (radius + 0.089);
            route.push(u * pt.x + v_axis * pt.y);
        }
    }
    route.push(route[0]);
    let curve = Curve::new(&route);
    let count = (curve.length / 0.425).round();
    if count > 512. {
        return Err("use at most 512 shoes, shorten the track or increase w=".into());
    }
    for i in 0..count as usize {
        let a = curve.at(i as f32 / count);
        let c = curve.at((i + 1) as f32 / count);
        let x = (c - a).normalize();
        let q = Quat::from_mat3(&Mat3::from_cols(x, normal, x.cross(normal)));
        let length = a.distance(c);
        b.at((a + c) * 0.5, q, |b| {
            b.block(Main, O, v(0.94 * length, 1., 0.115), 0.);
            if !b.low {
                b.block(Dark, z(0.079), v(0.68 * length, 0.79, 0.078), 0.);
                b.rod(
                    Metal,
                    v(-0.5 * length, -0.531, 0.),
                    v(-0.5 * length, 0.531, 0.),
                    0.057,
                    4,
                );
                b.block(Metal, z(-0.103), v(0.15, 0.106, 0.14), 0.);
            }
        });
    }
    Ok(())
}

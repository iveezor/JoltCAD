//! Wire wheels: rim, tire with tread, hub, laced spokes, brake disc.
use super::shape::*;
use super::*;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Tread {
    /// Blocks for mud.
    Knobby,
    /// Low close blocks.
    Gravel,
    Slick,
    /// Grooves around and cuts across, for the street.
    Street,
}
#[derive(Clone, Copy)]
pub(super) struct Wheel<'a> {
    pub name: &'a str,
    pub at: Vec3,
    /// Outer radius and half the width of the tire.
    pub r: f32,
    pub half: f32,
    /// Radius of the outer edge of the rim, and its depth.
    pub rim: f32,
    pub deep: f32,
    pub tread: Tread,
    pub spokes: usize,
    /// Half the width between the forks, radius of the hub flange.
    pub hub: f32,
    pub flange: f32,
    /// Where the two rows of spokes start, left and right.
    pub rows: [f32; 2],
    /// Degrees from hub to rim, 0 is straight out.
    pub lace: f32,
    /// Thickness of a spoke, radius.
    pub wire: f32,
    pub valve: f32,
    pub skin: &'a str,
    pub metal: &'a str,
}

/// Outline of half a tire from the bead to the middle of the tread.
fn casing(w: &Wheel) -> Vec<(f32, f32)> {
    let b = w.r - w.rim;
    [
        (-0.02, 0.55),
        (0.12, 0.76),
        (0.34, 0.96),
        (0.56, 1.),
        (0.76, 0.9),
        (0.9, 0.66),
        (0.975, 0.34),
        (1., 0.),
    ]
    .iter()
    .map(|&(h, x)| (w.rim + b * h, x * w.half))
    .collect()
}
pub(super) fn wheel(pen: &mut Pen, w: &Wheel) {
    let part = |n: &str| format!("{}.{n}", w.name);
    let motor = w.wire > 0.0015;
    // Rim with hooked edges.
    let (o, i, e) = (
        w.rim,
        w.rim - w.deep,
        w.half * if motor { 0.68 } else { 0.58 },
    );
    let wall = (0.05 * w.half).max(0.0011);
    let rim = [
        (i, -e * 0.42),
        (i + w.deep * 0.18, -e * 0.78),
        (o - w.deep * 0.2, -e * 0.97),
        (o + 0.005, -e),
        (o + 0.005, -e + wall),
        (o - 0.003, -e + 1.6 * wall),
        (o - 0.005, -e * 0.45),
        (o - 0.005, e * 0.45),
        (o - 0.003, e - 1.6 * wall),
        (o + 0.005, e - wall),
        (o + 0.005, e),
        (o - w.deep * 0.2, e * 0.97),
        (i + w.deep * 0.18, e * 0.78),
        (i, e * 0.42),
    ];
    let around = if motor { 84 } else { 96 };
    pen.lathe(
        &part("rim"),
        around,
        &rim,
        w.at,
        SIDE,
        if motor { "chrome" } else { "rim" },
    );
    let half = casing(w);
    let both = |p: &[(f32, f32)]| -> Vec<(f32, f32)> {
        let left = p.iter().map(|&(r, x)| (r, -x));
        left.chain(p.iter().rev().skip(1).copied()).collect()
    };
    if w.tread == Tread::Street {
        street(pen, w, &half);
    } else {
        pen.lathe(&part("tire"), around, &both(&half), w.at, SIDE, w.skin);
        // The tread is a skin of its own over the crown.
        let up = 0.0016 + 0.02 * w.half;
        let from = if w.tread == Tread::Slick { 4 } else { 3 };
        let mut cap = vec![(half[from].0 - 0.002, half[from].1 * 0.9)];
        cap.extend(half[from..].iter().map(|&(r, x)| (r + up * 0.9, x * 1.012)));
        let mut p = both(&cap);
        p.push((half[from].0 + 0.001, 0.));
        pen.lathe(&part("tread"), around, &p, w.at, SIDE, "rubber");
        knobs(pen, w, &half, up);
    }
    hub(pen, w);
    spokes(pen, w);
    let a = w.valve.to_radians();
    let long = if motor { 0.034 } else { 0.036 + w.deep * 0.2 };
    let r = if motor { 0.0042 } else { 0.003 };
    let d = ray(a);
    pen.rod(
        &part("valve"),
        w.at + d * (i + 0.002),
        w.at + d * (i - long),
        r,
        "brass",
        10,
    );
    pen.rod(
        &part("cap"),
        w.at + d * (i - long + 0.002),
        w.at + d * (i - long - 0.011),
        r * 1.3,
        "black",
        10,
    );
}
fn knobs(pen: &mut Pen, w: &Wheel, half: &[(f32, f32)], up: f32) {
    if w.tread == Tread::Slick || pen.low() && w.tread == Tread::Gravel {
        return;
    }
    let (h, step) = match w.tread {
        Tread::Knobby => (0.12 * w.half + 0.0012, 0.0345),
        _ => (0.0017, 0.021),
    };
    let step = step * if pen.fine() { 1. } else { 1.5 } * if pen.low() { 1.5 } else { 1. };
    let k = (TAU * w.r / step / 2.).round() as usize * 2;
    let long = step * 0.42;
    let mut s = Shells::default();
    // Height and lean of the tire at a share of its half width.
    let crown = |x: f32| {
        let p = half
            .windows(2)
            .find(|p| x.abs() * w.half >= p[1].1)
            .unwrap_or(&half[6..]);
        let t = ((p[0].1 - x.abs() * w.half) / (p[0].1 - p[1].1)).clamp(0., 1.);
        let r = p[0].0 + (p[1].0 - p[0].0) * t;
        let lean = ((p[1].0 - p[0].0) / (p[0].1 - p[1].1)).atan();
        (r + up * 0.75, lean * x.signum())
    };
    let mut knob = |a: f32, x: f32, wide: f32, l: f32| {
        let (r, lean) = crown(x);
        let (rad, tan) = (ray(a), v(0., -a.sin(), a.cos()));
        let out = (rad * lean.cos() + X * lean.sin()).normalize();
        let across = tan.cross(out);
        let o = w.at + rad * r + X * (x * w.half);
        s.block(o, across, tan, v(wide * w.half, l, h));
    };
    let q = TAU / k as f32;
    for i in 0..k {
        let (a, odd) = (q * i as f32, i % 2 == 1);
        if odd {
            knob(a, 0., 0.45, long * 0.85);
        } else {
            [-0.215, 0.215].iter().for_each(|&x| knob(a, x, 0.27, long));
        }
        for x in [-1., 1.] {
            knob(
                a + q * 0.5,
                x * 0.535,
                0.27,
                long * if odd { 0.85 } else { 1.05 },
            );
            let shift = if odd { 0. } else { 0.12 };
            knob(
                a + q * shift,
                x * 0.83,
                0.3,
                long * if odd { 1. } else { 0.72 },
            );
        }
    }
    pen.mesh(&format!("{}.knobs", w.name), s, "rubber");
}
/// Rubber in one piece with grooves around it and cuts across.
fn street(pen: &mut Pen, w: &Wheel, half: &[(f32, f32)]) {
    let drop = |x: f32| w.r - 0.030 * (w.half / 0.06) * x.abs().powf(2.3);
    let mut left: Vec<(f32, f32)> = half[..5].iter().map(|&(r, x)| (r, -x)).collect();
    if pen.low() {
        left.extend([-0.7, -0.35, 0., 0.35, 0.7].map(|x| (drop(x), x * w.half)));
    } else {
        let g = [
            (-0.72, 0.),
            (-0.42, 0.),
            (-0.40, 1.),
            (-0.37, 1.),
            (-0.35, 0.),
            (-0.14, 0.),
            (-0.12, 1.),
            (-0.09, 1.),
            (-0.07, 0.),
            (0.07, 0.),
            (0.09, 1.),
            (0.12, 1.),
            (0.14, 0.),
            (0.35, 0.),
            (0.37, 1.),
            (0.40, 1.),
            (0.42, 0.),
            (0.72, 0.),
        ];
        left.extend(g.map(|(x, d)| (drop(x) - 0.0035 * d, x * w.half)));
    }
    left.extend(half[..5].iter().rev().copied());
    pen.lathe(&format!("{}.tire", w.name), 96, &left, w.at, SIDE, w.skin);
    if pen.low() {
        return;
    }
    let mut s = Shells::default();
    let k = if pen.fine() { 54 } else { 36 };
    for i in 0..k {
        for side in [-1., 1.] {
            let a = TAU * (i as f32 + if side > 0. { 0.5 } else { 0. }) / k as f32;
            for (x0, x1, turn) in [(0.17, 0.33, 0.035), (0.46, 0.8, 0.055)] {
                let at = |x: f32, q: f32| {
                    w.at + X * (x * side * w.half) + ray(a + q) * (drop(x) + 0.0002)
                };
                let (p, q) = (at(x0, 0.), at(x1, turn));
                let u = (q - p).normalize();
                let t = ray(a + turn / 2.).cross(u).normalize();
                let l = p.distance(q) / 2.;
                let cut = [
                    vec2(-l, -0.0008),
                    vec2(l, -0.0013),
                    vec2(l, 0.0013),
                    vec2(-l, 0.0008),
                ];
                s.star(&cut, Frame((p + q) / 2., u, t, u.cross(t)), 0.0012);
            }
        }
    }
    pen.mesh(&format!("{}.sipes", w.name), s, "dial");
}
fn hub(pen: &mut Pen, w: &Wheel) {
    let (f, [l, r], h) = (w.flange, w.rows, w.hub - 0.006);
    let t = if w.wire > 0.0015 { 0.0035 } else { 0.0022 };
    let core = (f * 0.5).min(0.03);
    let bore = core * 0.45;
    let p = [
        (bore, -h),
        (core * 0.94, -h),
        (core, r - 0.006),
        (f + 0.003, r - t),
        (f + 0.0035, r),
        (f + 0.003, r + t),
        (core * 1.15, r + 0.008),
        (core, (l + r) / 2.),
        (core * 1.15, l - 0.008),
        (f + 0.003, l - t),
        (f + 0.0035, l),
        (f + 0.003, l + t),
        (core * 1.15, l + 0.006),
        (core * 0.94, h),
        (bore, h),
    ];
    pen.lathe(&format!("{}.hub", w.name), 40, &p, w.at, SIDE, w.metal);
}
/// Every second one leaves the other way, so neighbours cross.
fn spokes(pen: &mut Pen, w: &Wheel) {
    let n = if pen.low() { w.spokes / 2 } else { w.spokes };
    let (mut wires, mut ends) = (Shells::default(), Shells::default());
    let inner = w.rim - w.deep;
    let sides = if pen.fine() { 5 } else { 3 };
    let thick = if pen.low() { 1.5 } else { 1. };
    for i in 0..n {
        let left = i % 2 == 1;
        let way = if i / 2 % 2 == 1 { 1. } else { -1. };
        let a = TAU * (i as f32 + 0.5) / n as f32;
        let row = if left { w.rows[0] } else { w.rows[1] };
        let x = row + way * 2. * w.wire;
        let from = w.at + X * x + ray(a + way * w.lace.to_radians()) * w.flange;
        let side = w.half * if left { 0.11 } else { -0.11 };
        let to = w.at + X * side + ray(a) * (inner + 0.001);
        let d = (to - from).normalize();
        wires.rod(from, to, w.wire * thick, sides);
        if pen.lod > Lod::Low {
            ends.rod(to - d * 0.0135, to + d * 0.002, w.wire * 1.85, 6);
        }
        if pen.fine() {
            ends.rod(
                from - X * (way * 1.4 * w.wire),
                from + X * (way * w.wire),
                w.wire * 2.2,
                6,
            );
        }
    }
    pen.mesh(&format!("{}.spokes", w.name), wires, "steel");
    pen.mesh(&format!("{}.nipples", w.name), ends, "brass");
}

/// Slotted brake disc with a wavy edge and curved arms, for bicycles.
pub(super) fn rotor(pen: &mut Pen, name: &str, o: Vec3, r: f32) {
    let k = if pen.fine() { 96 } else { 48 };
    let wave = |r: f32, amp: f32| -> Vec<Vec2> {
        (0..k)
            .map(|i| TAU * i as f32 / k as f32)
            .map(|a| Vec2::from_angle(a) * (r + amp * (12. * a).cos()))
            .collect()
    };
    let mut s = Shells::default();
    if pen.low() {
        s.ring(&circle(r, 24), &circle(r * 0.82, 24), flat(o), 0.0018);
    } else {
        s.ring(&wave(r, 0.0007), &wave(r * 0.941, 0.0005), flat(o), 0.0018);
        s.ring(
            &wave(r * 0.869, 0.0005),
            &wave(r * 0.814, 0.0007),
            flat(o),
            0.0018,
        );
        for i in 0..36 {
            let a = TAU * i as f32 / 36.;
            let (p, q) = (ray(a) * r * 0.862, ray(a + 0.075) * r * 0.949);
            let u = (q - p).normalize();
            let bar = [
                vec2(-0.0052, -0.0021),
                vec2(0.0052, -0.0021),
                vec2(0.0052, 0.0021),
                vec2(-0.0052, 0.0021),
            ];
            s.star(&bar, Frame(o + (p + q) / 2., u, X.cross(u), X), 0.0017);
        }
    }
    pen.mesh(name, s, "steel");
    let mut s = Shells::default();
    let path = [
        (0.26, 0.),
        (0.366, 0.04),
        (0.476, 0.10),
        (0.576, 0.18),
        (0.665, 0.27),
        (0.753, 0.37),
        (0.833, 0.46),
    ];
    for i in 0..6 {
        let a = TAU * i as f32 / 6.;
        let p: Vec<_> = path.iter().map(|&(t, q)| o + ray(a + q) * r * t).collect();
        for p in p.windows(2) {
            let (u, l) = ((p[1] - p[0]).normalize(), p[0].distance(p[1]) / 2. + 0.0006);
            let bar = [
                vec2(-l, -0.003),
                vec2(l, -0.003),
                vec2(l, 0.003),
                vec2(-l, 0.003),
            ];
            s.star(&bar, Frame((p[0] + p[1]) / 2., u, X.cross(u), X), 0.0022);
        }
    }
    pen.mesh(&format!("{name}.arms"), s, "dark");
    let lock = [
        (0.009, -0.003),
        (0.0265, -0.003),
        (0.0275, -0.0015),
        (0.0275, 0.0015),
        (0.022, 0.0035),
        (0.009, 0.0035),
    ];
    pen.lathe(
        &format!("{name}.lock"),
        36,
        &lock,
        o + X * 0.0008,
        SIDE,
        "black",
    );
}
/// Drilled disc on a carrier with floating bolts, for motorcycles. `ri` is
/// the bore of the carrier.
pub(super) fn disc(pen: &mut Pen, name: &str, o: Vec3, r: f32, ri: f32) {
    let r0 = r * 0.747;
    let k = if pen.fine() { 108 } else { 48 };
    let mut s = Shells::default();
    let mut band = |a: f32, b: f32| s.ring(&circle(a, k), &circle(b, k), flat(o), 0.0045);
    if pen.low() {
        band(r, r0);
    } else {
        band(r, r - 0.006);
        band(r0 + 0.006, r0);
        let mid = (r + r0) / 2.;
        band(mid + 0.0035, mid - 0.0035);
        for i in 0..54 {
            let a = TAU * i as f32 / 54.;
            for (from, to, q) in [
                (r0 + 0.004, mid - 0.002, 0.),
                (mid + 0.002, r - 0.004, 0.035),
            ] {
                let (u, l) = (ray(a + q), (to - from) / 2.);
                let bar = [
                    vec2(-l, -0.0042),
                    vec2(l, -0.0042),
                    vec2(l, 0.0042),
                    vec2(-l, 0.0042),
                ];
                s.star(
                    &bar,
                    Frame(o + u * (from + to) / 2., u, X.cross(u), X),
                    0.0044,
                );
            }
        }
    }
    pen.mesh(name, s, "steel");
    let (mut s, mut bolts) = (Shells::default(), Shells::default());
    s.ring(
        &circle(ri + 0.012, 48),
        &circle(ri, 48),
        flat(o - X * 0.001 * o.x.signum()),
        0.006,
    );
    for i in 0..10 {
        let a = TAU * i as f32 / 10.;
        for q in [-0.13, 0.13] {
            let (p, e) = (ray(a) * (ri + 0.008), ray(a + q) * (r0 + 0.003));
            let (u, l) = ((e - p).normalize(), p.distance(e) / 2.);
            let arm = [
                vec2(-l, -0.0055),
                vec2(l, -0.004),
                vec2(l, 0.004),
                vec2(-l, 0.0055),
            ];
            s.star(&arm, Frame(o + (p + e) / 2., u, X.cross(u), X), 0.005);
        }
        let p = o + ray(a + 0.314) * (r0 + 0.001);
        bolts.rod(p - X * 0.0045, p + X * 0.0045, 0.006, 10);
        if i < 6 {
            let p = o + ray(TAU * i as f32 / 6.) * (ri + 0.006);
            bolts.rod(p - X * 0.007, p + X * 0.007, 0.0042, 6);
        }
    }
    pen.mesh(&format!("{name}.arms"), s, "satin");
    if !pen.low() {
        pen.mesh(&format!("{name}.bolts"), bolts, "brass");
    }
}

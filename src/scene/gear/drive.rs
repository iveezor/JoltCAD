//! Roller chains and the wheels they run on.
use super::shape::*;
use super::*;

/// A chain of plates and pins, `w` wide with plates `h` high. Wheels are
/// (y, z, teeth, turn) in the plane x.
pub(super) fn chain(
    pen: &mut Pen,
    name: &str,
    wheels: &[(f32, f32, f32, f32)],
    x: f32,
    [pitch, w, h]: [f32; 3],
) {
    let round: Vec<_> = wheels
        .iter()
        .map(|&(y, z, t, turn)| (vec2(y, z), pitch_radius(t, pitch), turn))
        .collect();
    let step = pitch * if pen.low() { 3. } else { 1. };
    let p = loop_around(&round, step);
    let (mut plates, mut pins) = (Shells::default(), Shells::default());
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        let d = v(0., b.x - a.x, b.y - a.y);
        let (l, u) = (d.length() / 2., d.normalize());
        let c = v(x, (a.x + b.x) / 2., (a.y + b.y) / 2.);
        let r = h / 2.;
        if pen.low() {
            let bar = [vec2(-l, -r), vec2(l, -r), vec2(l, r), vec2(-l, r)];
            plates.star(&bar, Frame(c, u, X.cross(u), X), w);
            continue;
        }
        // Two eyes with a waist between them, inner and outer plates in turn.
        let mut plate = vec![];
        for s in [1., -1.] {
            plate.extend([
                vec2(0., -s * r * 0.62),
                vec2(s * (l - r * 0.3), -s * r),
                vec2(s * (l + r * 0.6), -s * r * 0.8),
                vec2(s * (l + r * 0.9), 0.),
                vec2(s * (l + r * 0.6), s * r * 0.8),
                vec2(s * (l - r * 0.3), s * r),
            ]);
        }
        let off = if i % 2 == 1 { w / 2. } else { w * 0.33 };
        for s in [-off, off] {
            plates.star(&plate, Frame(c + X * s, u, X.cross(u), X), w * 0.15);
        }
        let q = v(x, a.x, a.y);
        let n = if pen.fine() { 8 } else { 5 };
        pins.rod(q - X * w * 0.56, q + X * w * 0.56, h * 0.24, n);
        if pen.fine() {
            pins.rod(q - X * w * 0.3, q + X * w * 0.3, h * 0.42, 8);
        }
    }
    pen.mesh(name, plates, "steel");
    pen.mesh(&format!("{name}.pins"), pins, "dark");
}
/// A toothed ring with an open middle. `bore` is the radius of the opening.
pub(super) fn sprocket(s: &mut Shells, o: Vec3, teeth: usize, pitch: f32, bore: f32, d: f32) {
    let r = pitch_radius(teeth as f32, pitch);
    let p = gear(teeth, r + 0.29 * pitch, 0.55 * pitch, 0.35, 0.14);
    let hole: Vec<_> = p.iter().map(|q| q.normalize() * bore).collect();
    s.ring(&p, &hole, flat(o), d);
}
/// The stack of cogs on a rear hub, from the inside out.
pub(super) fn cassette(pen: &mut Pen, name: &str, o: Vec3, cogs: &[usize], step: f32) {
    let mut s = Shells::default();
    for (i, &t) in cogs.iter().enumerate() {
        if pen.low() && i % 2 == 1 {
            continue;
        }
        let c = o - X * (step * i as f32);
        let r = pitch_radius(t as f32, 0.0127);
        let bore = (r - 0.021).max(0.0165).min(r - 0.0065);
        sprocket(&mut s, c, t, 0.0127, bore, 0.0018);
        if bore > 0.02 && !pen.low() {
            for j in 0..6 {
                let a = TAU * j as f32 / 6. + i as f32 * 0.2;
                let l = (bore - 0.0145) / 2.;
                let arm = [
                    vec2(-l, -0.003),
                    vec2(l, -0.0045),
                    vec2(l, 0.0045),
                    vec2(-l, 0.003),
                ];
                let u = ray(a);
                s.star(
                    &arm,
                    Frame(c + u * (0.0165 + bore) / 2., u, X.cross(u), X),
                    0.0022,
                );
            }
        }
    }
    pen.shaded(name, s, "cass", 28);
}

//! The recess goes through the head to a separate dark seat.
use super::*;
pub(super) fn build(b: &mut Part, kind: &str, o: &mut Options) -> Res<()> {
    match kind {
        "screw" => screw(b, o),
        "rivet" => rivet(b, o),
        "lock" => lock(b, o),
        _ => bolt(b, o, kind == "washer-stack"),
    }
}
fn drive(style: &str) -> Vec<Vec2> {
    match style {
        "cross" => {
            let (a, d) = (0.065, 0.275);
            vec![
                vec2(-a, -d),
                vec2(a, -d),
                vec2(a, -a),
                vec2(d, -a),
                vec2(d, a),
                vec2(a, a),
                vec2(a, d),
                vec2(-a, d),
                vec2(-a, a),
                vec2(-d, a),
                vec2(-d, -a),
                vec2(-a, -a),
            ]
        }
        "hex" => circle(6, 0.23),
        _ => rect(0.74, 0.125, 0.),
    }
}
fn screw(b: &mut Part, o: &mut Options) -> Res<()> {
    let style = choice(o, "style", "cross|slot|hex|dome")?;
    let s = if choice(o, "finish", "metal|dark")? == "dark" {
        Dark
    } else {
        Metal
    };
    let recess = flag(o, "recess", true)?;
    if style == "dome" || !recess || b.low {
        b.spin(
            s,
            b.quality(10, 6),
            &[(0.5, 0.), (0.49, 0.16), (0.32, 0.30)],
        );
        if b.low && style == "cross" {
            b.block(Dark, z(0.286), v(0.54, 0.125, 0.036), 0.);
            b.block(Dark, z(0.284), v(0.125, 0.54, 0.036), 0.);
        } else if style != "dome" {
            b.plate(Dark, &drive(style), &[], 0.27, 0.303);
        }
    } else {
        let hole = drive(style);
        let n = if style == "cross" { 8 } else { 12 };
        let rim = if style == "slot" { 0.426 } else { 0.35 };
        b.rim(s, &circle(n, 0.5), &circle(n, rim), &hole, [0., 0.17, 0.30]);
        let size = if style == "slot" {
            v(0.8, 0.19, 0.12)
        } else {
            v(0.59, 0.59, 0.12)
        };
        b.block(Dark, z(0.07), size, 0.);
    }
    Ok(())
}
fn rivet(b: &mut Part, o: &mut Options) -> Res<()> {
    let style = choice(o, "style", "blind|solid|flush")?;
    let s = if flag(o, "paint", false)? {
        Main
    } else {
        Metal
    };
    let n = b.quality(8, 5);
    match style {
        "blind" => {
            b.spin(s, n, &[(0.5, 0.), (0.45, 0.12), (0.15, 0.23), (0.13, 0.11)]);
            b.disc(Dark, z(0.10), 0.11, 0.074, b.quality(5, 4));
        }
        "solid" => b.spin(s, n, &[(0.5, 0.), (0.48, 0.09), (0.31, 0.21), (0.12, 0.24)]),
        _ => b.spin(
            s,
            n,
            &[(0.5, 0.), (0.43, 0.055), (0.14, 0.055), (0.12, 0.025)],
        ),
    }
    Ok(())
}
fn bolt(b: &mut Part, o: &mut Options, stack: bool) -> Res<()> {
    let s = match choice(o, "finish", if stack { "metal|dark" } else { "metal|main" })? {
        "dark" => Dark,
        "main" => Main,
        _ => Metal,
    };
    let style = if stack {
        "hex"
    } else {
        choice(o, "style", "hex|flange|socket")?
    };
    let nut = flag(o, "nut", false)?;
    let mut h = if stack { 0.1 } else { 0.04 };
    if stack {
        b.spin(s, b.quality(10, 6), &[(0.5, 0.), (0.5, 0.075), (0.47, 0.1)]);
        if flag(o, "split", false)? {
            let mut split = vec![];
            for r in [0.46, 0.26] {
                for i in 0..9 {
                    let k = if r > 0.3 { i } else { 8 - i };
                    split.push(Vec2::from_angle(0.1 + (TAU - 0.2) * k as f32 / 8.) * r);
                }
            }
            b.plate(s, &split, &[], 0.095, 0.185);
            h += 0.085;
        }
        b.disc(Dark, z(h - 0.009), 0.397, 0.026, b.quality(10, 5));
        h += 0.012;
    } else if !b.low || style == "flange" {
        b.disc(
            s,
            O,
            if style == "flange" { 0.67 } else { 0.515 },
            0.046,
            if nut { 8 } else { 12 },
        );
    } else {
        h = 0.
    }
    let r = if stack { 0.469 } else { 0.577 };
    let top = h + if stack { 0.33 } else { 0.37 };
    if style == "socket" {
        b.plate(
            s,
            &circle(b.quality(12, 8), 0.49),
            &[circle(6, 0.245)],
            h,
            top,
        );
        b.disc(Dark, z(h), 0.28, 0.15, 6)
    } else if b.low && stack {
        b.disc(s, z(h), r, top - h, 6)
    } else {
        b.spin(s, 6, &[(r, h), (r, top - 0.054), (0.81 * r, top)])
    }
    if nut {
        b.disc(Dark, z(top - 0.015), 0.49 * r, 0.18, 6)
    }
    Ok(())
}
fn lock(b: &mut Part, o: &mut Options) -> Res<()> {
    let s = if choice(o, "finish", "metal|dark")? == "dark" {
        Dark
    } else {
        Metal
    };
    let style = choice(o, "style", "pin|tubular|quarterturn")?;
    if flag(o, "escutcheon", false)? {
        b.block(s, z(0.025), v(1.24, 1.54, 0.05), 0.18);
        for y in [-0.62, 0.62] {
            b.disc(Dark, v(0., y, 0.045), 0.06, 0.025, 6)
        }
    }
    let n = b.quality(10, 6);
    b.spin(
        s,
        n,
        &[
            (0.5, 0.),
            (0.5, 0.12),
            (0.45, 0.20),
            (0.35, 0.20),
            (0.35, 0.),
            (0.5, 0.),
        ],
    );
    b.disc(Dark, z(0.005), 0.395, 0.154, b.quality(10, 6));
    let key = match style {
        "pin" => vec![
            vec2(-0.055, -0.22),
            vec2(0.055, -0.22),
            vec2(0.055, -0.04),
            vec2(0.104, -0.04),
            vec2(0.104, 0.095),
            vec2(0.055, 0.095),
            vec2(0.055, 0.22),
            vec2(-0.055, 0.22),
        ],
        "tubular" => circle(n, 0.16),
        _ => rect(0.092, 0.501, 0.),
    };
    b.plate(s, &circle(n, 0.32), &[key], 0.125, 0.23);
    if style == "tubular" {
        b.disc(s, z(0.14), 0.098, 0.078, 8)
    }
    Ok(())
}

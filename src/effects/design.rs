//! Small layered effects. The result consists entirely of editable Studio layers.
use super::{Effect, Kind, Res, color, id, number, selected, vec3};
use glam::Vec3;
use std::f32::consts::TAU;

pub const DESIGN: &str="fx ID gate|beacon|fountain|halo x y z [scale=1 [RRGGBB]]
Ground center in meters. Scale .1..4. Gate faces -Y and fits kit portal. Beacon height 6. Fountain radius 1.55. Halo floats at 1.65.
Each creates ordinary ID.* layers. effects lists IDs. effects ID.layer returns a replayable edit.
fxedit ID.* move dx dy dz | speed factor | tint RRGGBB
unfx ID.* removes the group. Use a fresh ID. For custom layers see help beam or help wave.";

fn highlight(c: [u8; 3]) -> [u8; 3] {
    c.map(|v| v + (255 - v) / 4)
}

pub(super) fn layers(args: &[&str]) -> Res<Vec<(String, Effect)>> {
    let [name, kind, x, y, z, opts @ ..] = args else {
        return Err(DESIGN.lines().next().unwrap().into());
    };
    id(name)?;
    if name.len() > 48 || opts.len() > 2 {
        return Err("use an fx ID up to 48 characters and optional scale then RRGGBB".into());
    }
    let origin = vec3(&[x, y, z])?;
    let s = number(opts.first().unwrap_or(&"1"), "scale", 0.1, 4.)?;
    if origin.abs().max_element() + s * 6. > 1e6 {
        return Err("fx too close to coordinate limit".into());
    }
    // (hex, light_z, wave_r, period, contact_n, contact_r, contact_z, contact_spd, motes_z, motes_spd)
    let (hex, height, radius, period, contacts, cr, cz, cspeed, mz, mspeed) = match *kind {
        "gate" => ("47E7FF", 1.55, 1.73, 1.95, 2, 1.22, 0.1, 3.15, 0.14, 2.78),
        "beacon" => ("FF9159", 0.64, 2.1, 1.65, 0, 0., 0., 0., 0.14, 2.78),
        "fountain" => ("57BCFF", 0.26, 1.7, 1.43, 4, 1.55, 0.08, 1.52, 0.14, 2.78),
        "halo" => ("DC8BFF", 1.64, 1.22, 2.25, 4, 1.13, 1.65, 1.52, 1.44, 0.74),
        _ => return Err("expected gate, beacon, fountain or halo".into()),
    };
    let hue = color(opts.get(1).copied().unwrap_or(hex))?;
    let hot = highlight(hue);
    let mut out = vec![];
    let p = |x, y, z| origin + Vec3::new(x, y, z) * s;
    let radial = |i: usize, n: usize, r: f32, z| {
        let (y, x) = (i as f32 * TAU / n as f32).sin_cos();
        p(r * x, r * y, z)
    };
    let mut beam = |label: String, from, to, w: f32, end: f32, bend: f32, speed, opacity| {
        out.push((
            format!("{name}.{label}"),
            Effect::Beam {
                from,
                to,
                width: w * s,
                end_width: end * s,
                bend: bend * s,
                color: hot,
                end_color: hue,
                speed,
                opacity,
            },
        ));
    };
    match *kind {
        "gate" => {
            for (i, sign) in [-1., 1.].into_iter().enumerate() {
                for &(tag, fx, fz, tx, tz, w, end, bend, speed, opacity) in &[
                    ("rim", 1.3, 0.07, 0., 3.29, 0.12, 0.045, 0.76, 0.7, 0.97),
                    ("veil", 1.3, 0.07, 0., 3.29, 0.38, 0.16, 0.76, 0.7, 0.26),
                    (
                        "curl", 1.06, 0.08, -0.47, 2.14, 0.073, 0.006, 0.96, 0.55, 0.84,
                    ),
                    (
                        "filament", 0.75, 0.08, -0.79, 1.72, 0.047, 0., -0.42, 0.85, 0.78,
                    ),
                ] {
                    beam(
                        format!("{tag}{i}"),
                        p(sign * fx, 0., fz),
                        p(sign * tx, 0., tz),
                        w,
                        end,
                        bend,
                        speed,
                        opacity,
                    );
                }
            }
        }
        "beacon" => {
            let base = p(0., 0., 0.03);
            beam("core".into(), base, p(0., 0., 6.), 0.14, 0.01, 0., 0.74, 1.);
            beam(
                "glow".into(),
                base,
                p(0., 0., 5.74),
                0.45,
                0.,
                0.,
                0.74,
                0.26,
            );
            for i in 0..6 {
                beam(
                    format!("ray{i}"),
                    radial(i, 6, 0.5, 0.08),
                    p(0., 0., 3.4 + (i % 2) as f32 * 0.86),
                    0.045,
                    0.,
                    -0.7,
                    0.68,
                    0.75,
                );
            }
        }
        "fountain" => {
            for i in 0..8 {
                let high = i % 2 == 0;
                let (r, b, spd) = if high {
                    (1.55, 1.89, 0.88)
                } else {
                    (1.15, 1.18, 1.16)
                };
                beam(
                    format!("jet{i}"),
                    radial(i, 8, 0.055, 0.23),
                    radial(i, 8, r, 0.045),
                    0.088,
                    0.025,
                    b,
                    spd,
                    0.9,
                );
            }
        }
        "halo" => {
            for i in 0..12 {
                let (j, step) = (i / 3 * 4 + i % 3, i as f32 % 3. * 0.02);
                beam(
                    format!("arc{i}"),
                    radial(j, 16, 1.13, 1.65),
                    radial(j + 1, 16, 1.13, 1.65),
                    0.076 - step,
                    0.056 - step,
                    0.,
                    0.,
                    0.96,
                );
                if i % 3 == 0 {
                    beam(
                        format!("rise{}", i / 3),
                        radial(j, 16, 1.13, 1.65),
                        radial(j, 16, 1.13, 2.21),
                        0.075,
                        0.,
                        0.,
                        0.94,
                        0.86,
                    );
                }
            }
        }
        _ => unreachable!(),
    }
    let sparks = |label: String, position, rate, lifetime, speed, size, color| {
        (
            format!("{name}.{label}"),
            Effect::Particles {
                position,
                kind: Kind::Sparks,
                rate,
                lifetime,
                speed: speed * s,
                size: size * s,
                color,
                sprite: None,
            },
        )
    };
    for i in 0..contacts {
        out.push(sparks(
            format!("spray{i}"),
            radial(i, contacts, cr, cz),
            18.,
            0.67,
            cspeed,
            0.057,
            hue,
        ));
    }
    for (label, r, w, delay, opacity) in [
        ("ripple", 1., 0.105, 0., 0.94),
        ("echo", 0.91, 0.04, 0.18, 0.76),
    ] {
        out.push((
            format!("{name}.{label}"),
            Effect::Wave {
                position: p(0., 0., 0.045),
                radius: r * radius * s,
                width: w * s,
                duration: period * 0.8,
                delay,
                period,
                color: if delay == 0. { hue } else { hot },
                opacity,
            },
        ));
    }
    out.push(sparks(
        "motes".into(),
        p(0., 0., mz),
        34.,
        0.92,
        mspeed,
        0.078,
        hot,
    ));
    out.push((
        format!("{name}.light"),
        Effect::Light {
            position: p(0., 0., height),
            color: hue,
            range: 3.74 * s,
            brightness: 1.64,
        },
    ));
    Ok(out)
}

fn check(ok: bool, msg: &str) -> Res<()> {
    ok.then_some(()).ok_or_else(|| msg.into())
}

enum Change {
    Move(Vec3),
    Tint([u8; 3]),
    Speed(f32),
}
impl super::Effects {
    pub(super) fn adjust(&mut self, selector: &str, args: &[&str]) -> Res<()> {
        let change = match args {
            ["move", xyz @ ..] => Change::Move(vec3(xyz)?),
            ["tint", c] => Change::Tint(color(c)?),
            ["speed", k] => Change::Speed(number(k, "speed factor", 0.1, 10.)?),
            _ => return Err("fxedit id|prefix* move dx dy dz | speed factor | tint RRGGBB".into()),
        };
        let mut edits = Vec::new();
        for (name, layer) in &self.items {
            if !selected(name, selector) {
                continue;
            }
            let mut fx = layer.clone();
            match (&mut fx, &change) {
                (
                    Effect::Wave { position, .. }
                    | Effect::Particles { position, .. }
                    | Effect::Light { position, .. }
                    | Effect::Hologram { position, .. },
                    Change::Move(v),
                ) => {
                    *position += *v;
                    check(
                        position.is_finite() && position.abs().max_element() <= 1e6,
                        "effect coordinate exceeds ±1e6 m",
                    )?;
                }
                (Effect::Beam { from, to, .. }, Change::Move(v)) => {
                    *from += *v;
                    *to += *v;
                    check(
                        from.is_finite()
                            && to.is_finite()
                            && from.abs().max_element().max(to.abs().max_element()) <= 1e6,
                        "effect coordinate exceeds ±1e6 m",
                    )?;
                }
                (
                    Effect::Wave { color, .. }
                    | Effect::Particles { color, .. }
                    | Effect::Light { color, .. }
                    | Effect::Hologram { color, .. },
                    Change::Tint(c),
                ) => *color = *c,
                (
                    Effect::Beam {
                        color, end_color, ..
                    },
                    Change::Tint(c),
                ) => {
                    *color = highlight(*c);
                    *end_color = *c;
                }
                (
                    Effect::Wave {
                        period,
                        delay,
                        duration,
                        ..
                    },
                    Change::Speed(k),
                ) => {
                    (*period, *delay, *duration) = (*period / k, *delay / k, *duration / k);
                    check(
                        (0.05..=60.).contains(duration)
                            && (0.0..=600.).contains(delay)
                            && (0.0..=600.).contains(period),
                        "wave timing out of range",
                    )?;
                }
                (
                    Effect::Particles {
                        rate,
                        lifetime,
                        speed,
                        ..
                    },
                    Change::Speed(k),
                ) => {
                    (*speed, *rate, *lifetime) = (*speed * k, *rate * k, *lifetime / k);
                    check(
                        (1.0..=400.).contains(rate)
                            && (0.01..=20.).contains(lifetime)
                            && (0.0..=100.).contains(speed),
                        "particle speed edit out of range",
                    )?;
                }
                (Effect::Beam { speed, .. }, Change::Speed(k)) if *speed != 0. => {
                    *speed *= k;
                    check((-10.0..=10.).contains(speed), "beam speed must be -10..10")?;
                }
                (
                    Effect::Hologram { sheet, .. } | Effect::Panel { sheet, .. },
                    Change::Speed(k),
                ) if sheet.fps > 0. => {
                    sheet.fps *= k;
                    check(
                        (0.01..=60.).contains(&sheet.fps),
                        "sheet fps must be 0.01..60",
                    )?;
                }
                _ => continue,
            }
            edits.push((name.clone(), fx));
        }
        if edits.is_empty() {
            return Err("no adjustable effects matched".into());
        }
        for (name, fx) in edits {
            self.insert(&name, fx)?;
        }
        Ok(())
    }
}

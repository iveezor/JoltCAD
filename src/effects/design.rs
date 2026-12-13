//! Small layered effects. The result consists entirely of editable Studio layers.
use super::{Effect, Kind, Res, color, id, number, vec3};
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
    let default = match *kind {
        "gate" => "47E7FF",
        "beacon" => "FF9159",
        "fountain" => "57BCFF",
        "halo" => "DC8BFF",
        _ => return Err("expected gate, beacon, fountain or halo".into()),
    };
    let hue = color(opts.get(1).copied().unwrap_or(default))?;
    let hot = highlight(hue);
    let mut out = vec![];
    let p = |x, y, z| origin + Vec3::new(x, y, z) * s;
    let radial = |i: usize, n: usize, r: f32, z| {
        let (y, x) = (i as f32 * TAU / n as f32).sin_cos();
        p(r * x, r * y, z)
    };
    let mut beam = |label: &str, from, to, w: f32, end: f32, bend: f32, speed, opacity| {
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
    // Stagger the fine rim and broad base, then leave a pause after the decay.
    let (height, radius, period) = match *kind {
        "gate" => {
            for (i, sign) in [-1., 1.].into_iter().enumerate() {
                let foot = p(sign * 1.3, 0., 0.07);
                let crown = p(0., 0., 3.29);
                beam(
                    &format!("rim{i}"),
                    foot,
                    crown,
                    0.12,
                    0.045,
                    0.76,
                    0.7,
                    0.97,
                );
                beam(
                    &format!("veil{i}"),
                    foot,
                    crown,
                    0.38,
                    0.16,
                    0.76,
                    0.7,
                    0.26,
                );
                beam(
                    &format!("curl{i}"),
                    p(sign * 1.06, 0., 0.08),
                    p(-sign * 0.47, 0., 2.14),
                    0.073,
                    0.006,
                    0.96,
                    0.55,
                    0.84,
                );
                beam(
                    &format!("filament{i}"),
                    p(sign * 0.75, 0., 0.08),
                    p(-sign * 0.79, 0., 1.72),
                    0.047,
                    0.,
                    -0.42,
                    0.85,
                    0.78,
                );
            }
            (1.55, 1.73, 1.95)
        }
        "beacon" => {
            let base = p(0., 0., 0.03);
            beam("core", base, p(0., 0., 6.), 0.14, 0.01, 0., 0.74, 1.);
            beam("glow", base, p(0., 0., 5.74), 0.45, 0., 0., 0.74, 0.26);
            for i in 0..6 {
                beam(
                    &format!("ray{i}"),
                    radial(i, 6, 0.5, 0.08),
                    p(0., 0., 3.4 + (i % 2) as f32 * 0.86),
                    0.045,
                    0.,
                    -0.7,
                    0.68,
                    0.75,
                );
            }
            (0.64, 2.1, 1.65)
        }
        "fountain" => {
            for i in 0..8 {
                let high = i % 2 == 0;
                beam(
                    &format!("jet{i}"),
                    radial(i, 8, 0.055, 0.23),
                    radial(i, 8, if high { 1.55 } else { 1.15 }, 0.045),
                    0.088,
                    0.025,
                    if high { 1.89 } else { 1.18 },
                    if high { 0.88 } else { 1.16 },
                    0.9,
                );
            }
            (0.26, 1.7, 1.43)
        }
        "halo" => {
            for i in 0..12 {
                let j = i / 3 * 4 + i % 3;
                beam(
                    &format!("arc{i}"),
                    radial(j, 16, 1.13, 1.65),
                    radial(j + 1, 16, 1.13, 1.65),
                    0.076 - i as f32 % 3. * 0.02,
                    0.056 - i as f32 % 3. * 0.02,
                    0.,
                    0.,
                    0.96,
                );
                if i % 3 == 0 {
                    beam(
                        &format!("rise{}", i / 3),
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
            (1.64, 1.22, 2.25)
        }
        _ => unreachable!(),
    };
    // Contact sparks carry motion to the edges instead of concentrating
    // everything at the center. Keep them smaller than the foreground motes.
    let contacts = match *kind {
        "gate" => 2,
        "fountain" | "halo" => 4,
        _ => 0,
    };
    for i in 0..contacts {
        let position = match *kind {
            "gate" => radial(i, 2, 1.22, 0.1),
            "halo" => radial(i, 4, 1.13, 1.65),
            _ => radial(i, 4, 1.55, 0.08),
        };
        out.push((
            format!("{name}.spray{i}"),
            Effect::Particles {
                position,
                kind: Kind::Sparks,
                rate: 18.,
                lifetime: 0.67,
                speed: if *kind == "gate" { 3.15 } else { 1.52 } * s,
                size: 0.057 * s,
                color: hue,
                sprite: None,
            },
        ));
    }
    for (label, r, w, delay, alpha) in [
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
                opacity: alpha,
            },
        ));
    }
    out.push((
        format!("{name}.motes"),
        Effect::Particles {
            position: p(0., 0., if *kind == "halo" { 1.44 } else { 0.14 }),
            kind: Kind::Sparks,
            rate: 34.,
            lifetime: 0.92,
            speed: if *kind == "halo" { 0.74 } else { 2.78 } * s,
            size: 0.078 * s,
            color: hot,
            sprite: None,
        },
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

enum Change {
    Move(Vec3),
    Tint([u8; 3]),
    Speed(f32),
}
impl super::Effects {
    pub(super) fn adjust(
        &mut self,
        selector: &str,
        args: &[&str],
        dir: &std::path::Path,
    ) -> Res<()> {
        let change = match args {
            ["move", xyz @ ..] => Change::Move(vec3(xyz)?),
            ["tint", c] => Change::Tint(color(c)?),
            ["speed", k] => Change::Speed(number(k, "speed factor", 0.1, 10.)?),
            _ => return Err("fxedit id|prefix* move dx dy dz | speed factor | tint RRGGBB".into()),
        };
        let mut edits = Vec::new();
        for (name, layer) in &self.items {
            if !selector
                .strip_suffix('*')
                .map_or(name == selector, |pre| name.starts_with(pre))
            {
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
                ) => *position += *v,
                (Effect::Beam { from, to, .. }, Change::Move(v)) => {
                    *from += *v;
                    *to += *v;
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
                    *period /= k;
                    *delay /= k;
                    *duration /= k;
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
                    *speed *= k;
                    *rate *= k;
                    *lifetime /= k;
                }
                (Effect::Beam { speed, .. }, Change::Speed(k)) if *speed != 0. => *speed *= k,
                (
                    Effect::Hologram { sheet, .. } | Effect::Panel { sheet, .. },
                    Change::Speed(k),
                ) if sheet.fps > 0. => sheet.fps *= k,
                _ => continue,
            }
            edits.push(fx.command(name));
        }
        if edits.is_empty() {
            return Err("no adjustable effects matched".into());
        }
        // Reuse the same per-layer validation, asset cache and aggregate limits as hand edits.
        for cmd in edits {
            self.edit(&cmd.split_whitespace().collect::<Vec<_>>(), dir, |_| true)?;
        }
        Ok(())
    }
}

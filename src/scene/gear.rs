//! Wheels, chains and the parts around them, for anything that rolls or is
//! driven: carts, bikes, cars, presses, clocks. A recipe writes ordinary
//! commands, so every part can be edited afterwards.
use super::*;
use crate::parse::Options;
use glam::{Vec2, vec2};
use std::f32::consts::{PI, TAU};
use std::fmt::Write as _;

mod drive;
mod shape;
mod wheel;
use shape::{Lod, Pen};

pub(super) const HELP: &str = "gear ID wheel|sprocket|chain|disc|cassette [options] [lod=high|mid|low] [at=x,y,z] (axle along X, parts ID.*. wheel r=.35 width=.05 tread=slick|gravel|knobby|street spokes=32 hub=.055 wire=.0011 tint=RRGGBB. chain wheels=y,z,teeth/y,z,teeth[,-1] x=0 pitch=.0127. sprocket teeth=32 pitch=.0127 thick=.003 bore=.05. disc r=.09 style=bicycle|motor. cassette cogs=51,45,39 step=.0036)";

pub(super) const GUIDE: &str = "\
Moving parts for a machine of your own. The axle runs along X, front is -Y, everything in meters.
  gear w wheel at=x,y,z r=.35 width=.05 tread=knobby|gravel|slick|street spokes=32 hub=.055 (half the width between the forks) wire=.0011 (radius) tint=RRGGBB (side wall)
  gear c chain wheels=y,z,teeth/y,z,teeth[/y,z,teeth,-1] x=-.045 pitch=.0127 (in running order. -1 is pushed on from outside, a tensioner. Belts and motorcycles: pitch=.015875 width=.0125)
  gear s sprocket at=x,y,z teeth=32 pitch=.0127 thick=.003 bore=.05
  gear g cassette at=x,y,z cogs=51,45,39,33,28,24,21,18 step=.0036 (toward -X)
  gear d disc at=x,y,z r=.09 style=bicycle|motor
Sprockets of one chain share its pitch, and the chain finds its way around them by itself.
What makes a vehicle look right, in this order: 1 the side view with wheels of the true size and distance. 2 the angles of steering head, windows and pillars. 3 thin things thin, spokes 2 mm, tubes 25-50 mm. 4 everything held by something: axles in dropouts, calipers on bolts over their disc, hoses with one soft bend. 5 one paint, one support in black, one small accent.
Joints: root, body, one for each axle, bound by prefix. One turn is track Ride front 0,0,0,0 .25,90,0,0 .5,180,0,0 .75,270,0,0 1,360,0,0.
Model at full detail, then budget * 5000 brings the whole machine to its limit. Spokes and chains become flat pictures by themselves.";

pub(super) fn edit(s: &mut Scene, fields: &[&str], dir: &Path) -> Res<bool> {
    let [_, name, kind, opts @ ..] = fields else {
        return Err(HELP.lines().next().unwrap_or_default().into());
    };
    id(name)?;
    if name.len() > 32 {
        return Err("a gear ID has up to 32 characters".into());
    }
    let mut o = Options::parse(opts, &[])?;
    let at = match o.take("at") {
        Some(p) => vec3(&p.split(',').collect::<Vec<_>>())?,
        None => Vec3::ZERO,
    };
    let lod = match o.take("lod") {
        None | Some("high") => Lod::High,
        Some("mid") => Lod::Mid,
        Some("low") => Lod::Low,
        _ => return Err("lod=high|mid|low".into()),
    };
    let mut pen = Pen {
        id: name,
        at,
        lod,
        out: vec![],
    };
    let prefix = format!("{name}.");
    if s.objects.keys().any(|k| k.starts_with(&prefix)) {
        return Err(format!(
            "parts {prefix}* are there already, delete {prefix}* first"
        ));
    }
    part(&mut pen, kind, &mut o)?;
    o.finish()?;
    for line in std::mem::take(&mut pen.out) {
        let fields: Vec<_> = line.split_whitespace().collect();
        s.edit(&fields, dir)
            .map_err(|e| format!("{}: {e}", fields[..fields.len().min(2)].join(" ")))?;
    }
    Ok(true)
}
/// The colors a single part needs, unless they are there.
fn part(pen: &mut Pen, kind: &str, o: &mut Options) -> Res<()> {
    let at = Vec3::ZERO;
    let tint = o.take("tint").unwrap_or("8a6a48").to_owned();
    for (m, color, rest) in [
        ("rubber", "191919", "0 .85"),
        ("skin", &*tint, "0 .82"),
        ("rim", "202224", ".6 .42"),
        ("chrome", "d6d8db", "1 .09"),
        ("steel", "a8abb0", "1 .3"),
        ("cass", "8b8e93", "1 .34"),
        ("dark", "35373b", "1 .36"),
        ("satin", "232427", ".6 .42"),
        ("black", "17181a", "0 .45"),
        ("brass", "cfae70", "1 .28"),
        ("dial", "101113", "0 .4"),
    ] {
        pen.mat(m, color, rest);
    }
    match kind {
        "wheel" => {
            let r = o.number("r", 0.05, 2.)?.unwrap_or(0.35);
            let half = o.number("width", 0.01, 1.)?.unwrap_or(0.05) / 2.;
            let motor = half > 0.04;
            let hub = o.number("hub", 0.02, 1.)?.unwrap_or(0.055 + 0.1 * half);
            let tread = match o.take("tread") {
                None if motor => wheel::Tread::Street,
                None | Some("slick") => wheel::Tread::Slick,
                Some("knobby") => wheel::Tread::Knobby,
                Some("gravel") => wheel::Tread::Gravel,
                Some("street") => wheel::Tread::Street,
                _ => return Err("tread=knobby|gravel|slick|street".into()),
            };
            let spokes = o.count("spokes", 8, 80)?.unwrap_or(32) / 4 * 4;
            let wire = o.number("wire", 0.0005, 0.02)?;
            wheel::wheel(
                pen,
                &wheel::Wheel {
                    name: "w",
                    at,
                    r,
                    half,
                    rim: r - 1.5 * half.min(r * 0.3) - 0.004,
                    deep: if motor { 0.03 } else { 0.026 },
                    tread,
                    spokes,
                    hub,
                    flange: if motor { 0.046 } else { 0.0285 },
                    rows: [hub * 0.55, -hub * 0.55],
                    lace: 62.,
                    wire: wire.unwrap_or(if motor { 0.0018 } else { 0.00115 }),
                    valve: 70.,
                    skin: if motor { "rubber" } else { "skin" },
                    metal: "dark",
                },
            );
        }
        "sprocket" => {
            let teeth = o.count("teeth", 6, 120)?.unwrap_or(32);
            let pitch = o.number("pitch", 0.002, 0.2)?.unwrap_or(0.0127);
            let thick = o.number("thick", 0.0005, 0.1)?.unwrap_or(0.0032);
            let r = shape::pitch_radius(teeth as f32, pitch);
            let bore = o.number("bore", 0.001, r - 0.4 * pitch)?.unwrap_or(r * 0.3);
            let mut s = shape::Shells::default();
            drive::sprocket(&mut s, at, teeth, pitch, bore, thick);
            pen.mesh("ring", s, "steel");
        }
        "cassette" => {
            let cogs = o
                .take("cogs")
                .unwrap_or("51,45,39,33,28,24,21,18,16,14,12,10");
            let cogs: Vec<usize> = (cogs.split(','))
                .map(|c| crate::parse::count(c, 9, 60, "cogs"))
                .collect::<Res<_>>()?;
            let step = o.number("step", 0.001, 0.02)?.unwrap_or(0.0036);
            drive::cassette(pen, "cogs", at, &cogs, step);
        }
        "disc" => {
            let motor = match o.take("style") {
                None => None,
                Some("bicycle") => Some(false),
                Some("motor") => Some(true),
                _ => return Err("style=bicycle|motor".into()),
            };
            let r = o.number("r", 0.03, 0.5)?.unwrap_or(0.09);
            if motor.unwrap_or(r > 0.12) {
                wheel::disc(pen, "disc", at, r, r * 0.21);
            } else {
                wheel::rotor(pen, "disc", at, r);
            }
        }
        "chain" => {
            let form = "wheels=y,z,teeth/y,z,teeth[,-1]/..";
            let list = o.take("wheels").ok_or(form)?;
            let mut wheels = vec![];
            for w in list.split('/') {
                let n: Vec<f32> = (w.split(',').map(|n| n.parse::<f32>()))
                    .collect::<Result<_, _>>()
                    .map_err(|_| form)?;
                match n[..] {
                    [y, z, t] => wheels.push((y, z, t, 1.)),
                    [y, z, t, turn] if turn.abs() == 1. => wheels.push((y, z, t, turn)),
                    _ => return Err(form.into()),
                }
            }
            let ok = |w: &(f32, f32, f32, f32)| {
                w.0.abs() < 1e3 && w.1.abs() < 1e3 && (4. ..200.).contains(&w.2)
            };
            if !(2..=12).contains(&wheels.len()) || !wheels.iter().all(ok) {
                return Err("a chain runs around 2 to 12 wheels of 4 to 200 teeth".into());
            }
            let x = o.number("x", -1e3, 1e3)?.unwrap_or(0.);
            let pitch = o.number("pitch", 0.003, 0.2)?.unwrap_or(0.0127);
            for (i, a) in wheels.iter().enumerate() {
                let b = wheels[(i + 1) % wheels.len()];
                let far = (a.0 - b.0).hypot(a.1 - b.1);
                let (ra, rb) = (
                    shape::pitch_radius(a.2, pitch),
                    shape::pitch_radius(b.2, pitch),
                );
                if far < (a.3 * ra - b.3 * rb).abs() + 0.2 * pitch {
                    return Err(format!("wheels {} and the next one overlap", i + 1));
                }
                if far / pitch > 2000. {
                    return Err("that chain is too long for its pitch".into());
                }
            }
            let width = o.number("width", 0.001, 0.2)?.unwrap_or(pitch * 0.46);
            drive::chain(pen, "links", &wheels, x, [pitch, width, pitch * 0.66]);
        }
        _ => return Err("gear ID wheel|sprocket|chain|disc|cassette".into()),
    }
    Ok(())
}

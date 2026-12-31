//! Use print on the unturned prototype. That gives all copies the same
//! sharp legends, at the same texel density, even on opposite walls.
use super::*;

pub(super) struct Art {
    slots: Vec<Slot>,
    height: f32,
    svg: String,
    lit: bool,
}
pub(super) fn apply(
    s: &mut Scene,
    meshes: &mut [Mesh; 5],
    mats: &mut [String; 5],
    art: Art,
) -> Res<()> {
    let mut local = Scene {
        materials: s.materials.clone(),
        ..Default::default()
    };
    let mut svg = art.svg;
    for &slot in &art.slots {
        let i = slot as usize;
        let color = Vec3::from(s.materials[&mats[i]].color);
        let ink = if crate::media::luma(color) < 0.31 {
            "#fff6df"
        } else {
            "#121823"
        };
        svg = svg.replace(&format!("fill='{}'", NAMES[i]), &format!("fill='{ink}'"));
        local.insert(
            NAMES[i],
            object(std::mem::take(&mut meshes[i]), mats[i].clone(), O),
        )?;
    }
    let size = format!("size=1,{}", art.height);
    let glow = if art.lit { "glow=1.4" } else { "glow=0" };
    // print snaps its anchor too. For an even row count the center falls
    // between two keys. Cancel that sideways displacement in the artwork.
    let draws: Vec<_> = local.selected("*")?.into_iter().map(|d| d.1).collect();
    let offset = crate::rays::Tree::new(&draws)?
        .nearest(O, None, f32::INFINITY)
        .unwrap()
        .point;
    let source = format!(
        "<svg viewBox='0 0 1000 {}'><g transform='translate({} {})'>{svg}</g></svg>",
        art.height * 1000.,
        -1000. * offset.x,
        1000. * offset.y
    );
    // Keep the command reply in real dimensions. The prototype is a
    // normalized width and its internal print report would be misleading.
    let notes = NOTES.with_borrow(Vec::len);
    coat::edit(
        &mut local,
        &[
            "print", "*", "from=top", "at=0,0,0", &size, glow, "res=768", "metal=0", &source,
        ],
        Path::new("."),
    )?;
    NOTES.with_borrow_mut(|n| n.truncate(notes));
    let printed = local.selected("*")?[0].1.mat.clone();
    let key = s.alloc_generated("legends", printed)?;
    for slot in art.slots {
        let i = slot as usize;
        meshes[i] = Arc::unwrap_or_clone(local.objects[NAMES[i]].mesh.clone());
        mats[i] = key.clone();
    }
    Ok(())
}

fn labels(o: &mut Options, defaults: Vec<String>) -> Res<Vec<String>> {
    let Some(raw) = o.take("labels") else {
        return Ok(defaults);
    };
    let names: Vec<_> = raw.split([',', '/']).collect();
    if names.len() != defaults.len()
        || names.iter().any(|v| {
            v.is_empty() || v.chars().count() > 8 || v.contains(['<', '>', '&', '\'', '"'])
        })
    {
        return Err(format!(
            "give labels= with {} comma-separated labels of 1..8 plain characters",
            defaults.len()
        ));
    }
    Ok(names.into_iter().map(String::from).collect())
}
fn text(svg: &mut String, p: Vec2, height: f32, name: &str, color: &str, turn: f32) {
    let (x, y) = (p.x, p.y);
    let base = y + 0.36 * height;
    write!(svg,"<text x='{x}' y='{base}' text-anchor='middle' font-size='{height}' font-weight='800' fill='{color}' transform='rotate({turn} {x} {y})'>{name}</text>").unwrap();
}
pub(super) fn keypad(b: &mut Part, o: &mut Options, h: f32, rows: usize, cols: usize) -> Res<()> {
    let mut names = vec![];
    for r in 0..rows {
        for c in 0..cols {
            let name = if rows == 4 && (cols == 3 || cols == 4) {
                if c == 3 {
                    ["A", "B", "C", "D"][r].into()
                } else if r == 3 {
                    ["CLR", "0", "ENT"][c].into()
                } else {
                    (r * 3 + c + 1).to_string()
                }
            } else {
                ((r * cols + c + 1) % 10).to_string()
            };
            names.push(name);
        }
    }
    let names = labels(o, names)?;
    let (px, py) = (0.82 / cols as f32, (h - 0.18) / rows as f32);
    let (x, y) = (px * 0.78, py * 0.78);
    let lit = flag(o, "lit", false)?;
    let mut svg = String::new();
    for (i, name) in names.iter().enumerate() {
        let (r, c) = (i / cols, i % cols);
        let p = vec2(
            (c as f32 + 0.5) * px - 0.41,
            (h - 0.18) * 0.5 - (r as f32 + 0.5) * py,
        );
        let slot = if r == rows - 1 && (c == 0 || c == 2.min(cols - 1)) {
            Accent
        } else {
            Main
        };
        b.block(Dark, p.extend(0.129), v(x, y, 0.087), 0.);
        b.block(slot, p.extend(0.174), v(0.86 * x, 0.86 * y, 0.031), 0.016);
        if name == "5" && !b.low {
            b.disc(
                Metal,
                (p - vec2(0., 0.32 * y)).extend(0.187),
                0.009,
                0.009,
                6,
            )
        }
        let height = (0.58 * y).min(x * 0.91 / name.chars().count() as f32) * 1000.;
        let ink = if lit { "#ffac47" } else { NAMES[slot as usize] };
        text(
            &mut svg,
            vec2(0.5 + p.x, h * 0.5 - p.y) * 1000.,
            height,
            name,
            ink,
            0.,
        );
    }
    b.art = Some(Art {
        slots: vec![Main, Accent],
        height: h,
        svg,
        lit,
    });
    Ok(())
}
pub(super) fn scale(b: &mut Part, o: &mut Options, gauge: bool, angle: f32) -> Res<()> {
    let mut svg = String::new();
    let (steps, arc, unit) = if gauge {
        (10, 270., choice(o, "unit", "BAR|PSI|TEMP")?)
    } else {
        let n = choice(o, "steps", "10|12|24")?.parse().unwrap();
        let span = choice(o, "arc", "270|360")?.parse().unwrap();
        (n, span, "")
    };
    let count = if arc == 360. { steps } else { steps + 1 };
    let mul = match unit {
        "PSI" => 15,
        "TEMP" => 10,
        _ => 1,
    };
    let names = labels(o, (0..count).map(|i| (i * mul).to_string()).collect())?;
    if gauge {
        svg.push_str("<circle cx='500' cy='500' r='422' fill='#faf3dd'/>");
        // Last fifth of the 270 degree scale, from 81 to 135 degrees.
        svg.push_str("<path d='M887 439 A392 392 0 0 1 777 777' stroke='#cf291f' stroke-width='10' fill='none'/>");
        text(&mut svg, vec2(500., 662.), 63., unit, "#25303b", 0.);
    }
    let subdivisions = if gauge { 5 } else { 3 };
    for k in 0..=steps * subdivisions {
        if arc == 360. && k == steps * subdivisions {
            break;
        }
        let t = k as f32 / (subdivisions * steps) as f32;
        let a = (t - 0.5) * arc - angle;
        let ray = Vec2::from_angle((a - 90.).to_radians());
        let point = |r| Vec2::splat(500.) + ray * r;
        let major = k % subdivisions == 0;
        let (r0, r1) = if gauge {
            (if major { 318. } else { 346. }, 378.)
        } else {
            (332., if major { 376. } else { 351. })
        };
        let color = if gauge && t >= 0.8 {
            "#cf291f"
        } else {
            "#161c23"
        };
        let thick = if major { 12 } else { 6 };
        let (p, q) = (point(r0), point(r1));
        write!(
            svg,
            "<line x1='{}' y1='{}' x2='{}' y2='{}' stroke='{color}' stroke-width='{thick}'/>",
            p.x, p.y, q.x, q.y
        )
        .unwrap();
        if major {
            let name = &names[k / subdivisions];
            let height = if gauge {
                84_f32.min(164. / name.len() as f32)
            } else {
                61_f32.min(112. / name.len() as f32)
            };
            text(
                &mut svg,
                point(if gauge { 252. } else { 413. }),
                height,
                name,
                color,
                if gauge { 0. } else { a },
            );
        }
    }
    b.art = Some(Art {
        slots: vec![if gauge { Main } else { Metal }],
        height: 1.,
        svg,
        lit: gauge && flag(o, "lit", false)?,
    });
    Ok(())
}

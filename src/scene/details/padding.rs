//! Upholstery: a padded panel whose creases run along edges of its mesh, so
//! that tufts stay sharp with few triangles.
use super::*;
use props::Colors;

/// Steps from one button to the next in its row.
const STEPS: usize = 6;

pub(super) fn build(b: &mut Part, o: &mut Options) -> Res<Colors> {
    let style = choice(o, "style", "tufted|channels|quilted|plain")?;
    let h = b.height(o, 1., 0.08, 12.)?;
    let d = o.number("d", 1e-5, 1e3)?.map_or(0.16, |d| d / b.w);
    let d = d.clamp(0.02, 0.6 * h.min(1.));
    let n = o.count("tufts", 1, 24)?.unwrap_or(match style {
        "channels" => 7,
        "quilted" => 8,
        _ => 4,
    });
    let piping = flag(o, "piping", style != "quilted")?;
    let steps = b.quality(STEPS, 4);
    let px = 1. / n as f32;
    // Whole rows, close to a diamond a little higher than wide.
    let rows = match style {
        "channels" | "plain" => 1,
        _ => ((h / (0.62 * px)).round() as usize).max(1),
    };
    let py = h / rows as f32;
    let soft = d.min(0.22 * h.min(1.));
    // Lattice lines and a few more where the edge turns down.
    let axis = |size: f32, count: usize| {
        let mut all: Vec<f32> = (0..=count).map(|i| i as f32 / count as f32 - 0.5).collect();
        for k in [0.04, 0.17, 0.45] {
            let e = 0.5 - k * soft / size;
            all.extend([-e, e]);
        }
        // The outline itself stays when a line comes close to it.
        all.retain(|a| a.abs() > 0.4999 || (0.5 - a.abs()) * size > 0.02 * soft);
        all.sort_by(f32::total_cmp);
        all.dedup_by(|a, b| (*a - *b).abs() * size < 0.02 * soft);
        all.iter().map(|a| a * size).collect::<Vec<_>>()
    };
    let tall = match style {
        "channels" | "plain" => b.quality(6, 3),
        _ => rows * steps / 2,
    };
    let (xs, ys) = (axis(1., n * steps), axis(h, tall.max(4)));
    // Buttons sit on every other crossing of the lattice.
    let ab = |x: f32, y: f32| {
        let (u, v) = ((x + 0.5) / px, (y + 0.5 * h) / (2. * py));
        (u - 0.5 + v, u - 0.5 - v)
    };
    let near = |a: f32| (a - a.round()).abs();
    let up = |x: f32, y: f32| {
        let t = (0.5 - x.abs()).min(0.5 * h - y.abs()).max(0.) / soft;
        let edge = (1. - (1. - t.min(1.)).powi(2)).max(0.).sqrt();
        let (a, c) = ab(x, y);
        // One for the crown of a tuft, falling to zero in its creases.
        let crown = |a: f32, k: f32| (near(a) / 0.5).min(1.).powf(k);
        let dent = match style {
            "tufted" => {
                let r = vec2(near(a), near(c)).length();
                0.15 * (1. - crown(a, 0.4) * crown(c, 0.4)) + 0.4 * (-(r / 0.17).powi(2)).exp()
            }
            "quilted" => 0.26 * (1. - crown(a, 0.3) * crown(c, 0.3)),
            "channels" => 0.34 * (1. - (near((x + 0.5) / px) / 0.5).min(1.).powf(0.45)),
            // The seat of a cushion sinks a little toward its rim.
            _ => 0.1 * (x.abs().max(y.abs() / h) * 2.).powi(3),
        };
        // Creases run out where the cover is pulled over the edge.
        d * edge * (1. - dent * (0.35 + 0.65 * t.min(1.)))
    };
    // Square corners of the lattice become round ones of the cover.
    let plan = |x: f32, y: f32| {
        let full = vec2(0.5, 0.5 * h);
        let p = vec2(x, y);
        let q = (p.abs() - full + soft).max(Vec2::ZERO);
        if q.min_element() <= 0. {
            return p;
        }
        let q = q * (q.max_element() / q.length());
        (full - soft + q) * p.signum()
    };
    let top = |x: f32, y: f32| plan(x, y).extend(0.12 * d + 0.88 * up(x, y));
    for (i, x) in xs.windows(2).enumerate() {
        for (j, y) in ys.windows(2).enumerate() {
            let p = [(0, 0), (1, 0), (1, 1), (0, 1)].map(|(a, b)| top(x[a], y[b]));
            let (a, c) = ab(0.5 * (x[0] + x[1]), 0.5 * (y[0] + y[1]));
            // Along the crease that crosses this field.
            if near(a) < near(c) || near(a) == near(c) && (i + j) % 2 == 0 {
                b.tri(Main, p[0], p[1], p[3]);
                b.tri(Main, p[1], p[2], p[3]);
            } else {
                b.tri(Main, p[0], p[1], p[2]);
                b.tri(Main, p[0], p[2], p[3]);
            }
        }
    }
    // Sides and the flat back.
    let mut rim: Vec<Vec2> = xs.iter().map(|&x| vec2(x, -0.5 * h)).collect();
    rim.extend(ys[1..].iter().map(|&y| vec2(0.5, y)));
    rim.extend(xs.iter().rev().skip(1).map(|&x| vec2(x, 0.5 * h)));
    let left = ys.iter().rev().skip(1).take(ys.len() - 2);
    rim.extend(left.map(|&y| vec2(-0.5, y)));
    for p in &mut rim {
        *p = plan(p.x, p.y);
    }
    for i in 0..rim.len() {
        let (a, c) = (rim[i], rim[(i + 1) % rim.len()]);
        let (lo, hi) = (0., 0.12 * d);
        b.tri(Main, a.extend(lo), c.extend(lo), c.extend(hi));
        b.tri(Main, a.extend(lo), c.extend(hi), a.extend(hi));
        b.tri(Main, c.extend(0.), a.extend(0.), v(0., 0., 0.));
    }
    if style == "tufted" {
        let r = (0.1 * px).max(0.012);
        for i in 0..=2 * n {
            for j in 0..=2 * rows {
                let (x, y) = (0.5 * i as f32 * px - 0.5, 0.5 * j as f32 * py - 0.5 * h);
                let (a, c) = ab(x, y);
                let inside = x.abs() < 0.5 - 0.6 * soft && y.abs() < 0.5 * (h - 1.2 * soft);
                if near(a).max(near(c)) < 1e-3 && inside {
                    let sides = b.quality(6, 4);
                    let base = top(x, y).z;
                    b.at(v(x, y, base + 0.1 * r), Quat::IDENTITY, |b| {
                        b.spin(
                            Main,
                            sides,
                            &[(r, 0.), (0.92 * r, 0.5 * r), (0.4 * r, 0.78 * r)],
                        );
                    });
                }
            }
        }
    }
    if piping {
        let r = (0.075 * d).clamp(0.004, 0.02);
        let (x, y, c) = (0.5 - 0.3 * r, 0.5 * h - 0.3 * r, soft);
        let mut path = vec![];
        for (sx, sy, from) in [
            (1., -1., -90.),
            (1., 1., 0.),
            (-1., 1., 90.),
            (-1., -1., 180.),
        ] {
            for k in 0..=3 {
                let a = (from + 30. * k as f32).to_radians();
                path.push(v(
                    sx * (x - c) + c * a.cos(),
                    sy * (y - c) + c * a.sin(),
                    0.2 * d,
                ));
            }
        }
        path.push(path[0]);
        b.tube(Accent, r, b.quality(5, 4), &path)?;
    }
    Ok(["7A2430", "C9CDD2", "3A1A1E", "5E1B25"])
}

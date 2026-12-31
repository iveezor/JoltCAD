//! Hems, braid and piping along the open edges of cloth: capes, sleeves,
//! sails, rugs. A band folded over the edge that follows the cloth, with its
//! pattern worked in thread.
use super::fur::Hold;
use super::*;
use crate::rays::Tree;
use std::f32::consts::{PI, TAU};

const STYLES: [&str; 10] = [
    "braid", "plain", "cord", "stars", "diamonds", "zigzag", "waves", "greek", "leaves", "dots",
];
/// Pixels kept free between the rows of the picture.
const GUARD: f32 = 4.;

/// One stretch of an edge, in order, with the cloth on the inner side.
struct Edge {
    p: Vec<Vec3>,
    /// Into the cloth, across the edge. Longer at corners.
    inner: Vec<Vec3>,
    up: Vec<Vec3>,
    closed: bool,
}

/// The open edges of a cloth: where a skin without thickness ends, or where
/// the front of a thin solid turns to its rim.
fn edges(d: &Draw, tree: &Tree) -> Res<(Vec<Edge>, f32)> {
    let flip = d.matrix.determinant() < 0.;
    let count = d.mesh.indices.len() / 3;
    let (lo, hi) = d.world_bounds().ok_or("nothing to hem")?;
    let extent = (hi - lo).length().max(1e-6);
    // Points that meet are one point.
    let grid = extent * 2e-5;
    let mut names: HashMap<glam::IVec3, usize> = HashMap::new();
    let mut place: Vec<Vec3> = vec![];
    let mut faces: Vec<([usize; 3], Vec3, f32)> = vec![];
    for f in 0..count {
        let mut t = d.tri_world(f);
        if flip {
            t.swap(1, 2);
        }
        let ids = t.map(|p| {
            let key = (p / grid).round().as_ivec3();
            for x in -1..=1 {
                for y in -1..=1 {
                    for z in -1..=1 {
                        if let Some(&i) = names.get(&(key + glam::ivec3(x, y, z)))
                            && place[i].distance(p) <= grid
                        {
                            return i;
                        }
                    }
                }
            }
            place.push(p);
            names.insert(key, place.len() - 1);
            place.len() - 1
        });
        if ids[0] == ids[1] || ids[1] == ids[2] || ids[2] == ids[0] {
            continue;
        }
        let n = (t[1] - t[0]).cross(t[2] - t[0]);
        faces.push((ids, n.normalize_or(Vec3::Z), n.length() * 0.5));
    }
    let mut sides: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    for (f, (ids, ..)) in faces.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (ids[k], ids[(k + 1) % 3]);
            sides.entry((a.min(b), a.max(b))).or_default().push(f);
        }
    }
    let open = sides.values().filter(|l| l.len() == 1).count();
    let mut keep = vec![true; faces.len()];
    let mut thick = 0.;
    if open == 0 {
        // Pieces of the surface between sharp edges.
        let mut up: Vec<usize> = (0..faces.len()).collect();
        let root = |up: &mut Vec<usize>, mut i: usize| {
            while up[i] != i {
                up[i] = up[up[i]];
                i = up[i];
            }
            i
        };
        for l in sides.values() {
            if let [a, b] = l[..]
                && faces[a].1.dot(faces[b].1) > 0.5
            {
                let (a, b) = (root(&mut up, a), root(&mut up, b));
                up[a] = b;
            }
        }
        let own: Vec<usize> = (0..faces.len()).map(|i| root(&mut up, i)).collect();
        let mut area = vec![0f32; faces.len()];
        let mut around = vec![0f32; faces.len()];
        for (f, x) in faces.iter().enumerate() {
            area[own[f]] += x.2;
        }
        for ((a, b), l) in &sides {
            for f in l {
                if l.iter().any(|g| own[*g] != own[*f]) || l.len() != 2 {
                    around[own[*f]] += place[*a].distance(place[*b]);
                }
            }
        }
        let largest = (0..faces.len()).max_by(|a, b| area[*a].total_cmp(&area[*b]));
        let largest = largest.ok_or("nothing to hem")?;
        // How thick the cloth is, seen from the middle of its faces.
        let one = std::slice::from_ref(d);
        let through = |f: usize| {
            let (ids, n, _) = faces[f];
            let c = ids.iter().map(|i| place[*i]).sum::<Vec3>() / 3.;
            tree.cast(one, c - n * extent * 1e-5, -n, extent)
        };
        let main: Vec<usize> = (0..faces.len()).filter(|f| own[*f] == largest).collect();
        let step = (main.len() / 300).max(1);
        let mut deep: Vec<f32> = (main.iter().step_by(step))
            .filter_map(|f| through(*f).map(|h| h.distance))
            .collect();
        deep.sort_by(f32::total_cmp);
        thick = *deep.get(deep.len() / 2).ok_or("inside out, see mistakes")?;
        if thick > 0.12 * area[largest].sqrt() {
            return Err("too thick for a hem, it goes on cloth: a sheet or an open skin".into());
        }
        let rim = |r: usize| 2. * area[r] / around[r].max(1e-9) < 2.5 * thick;
        let mut order: Vec<usize> = (0..faces.len())
            .filter(|r| own[*r] == *r && !rim(*r))
            .collect();
        order.sort_by(|a, b| area[*b].total_cmp(&area[*a]).then(a.cmp(b)));
        // The back lies behind the front.
        let mut back = std::collections::HashSet::new();
        let mut front = std::collections::HashSet::new();
        for r in order {
            if back.contains(&r) {
                continue;
            }
            front.insert(r);
            let list: Vec<usize> = (0..faces.len()).filter(|f| own[*f] == r).collect();
            let step = (list.len() / 200).max(1);
            for f in list.iter().step_by(step) {
                let (ids, n, _) = faces[*f];
                let c = ids.iter().map(|i| place[*i]).sum::<Vec3>() / 3.;
                if let Some(t) = tree.nearest(c - n * thick, Some(-n), 0.6 * thick) {
                    // Which of the welded faces was met.
                    let near = |g: &usize| {
                        let (ids, m, _) = faces[*g];
                        let c = ids.iter().map(|i| place[*i]).sum::<Vec3>() / 3.;
                        if m.dot(t.flat) > 0.99 {
                            c.distance(t.point)
                        } else {
                            f32::MAX
                        }
                    };
                    let met = (0..faces.len()).min_by(|a, b| near(a).total_cmp(&near(b)));
                    let met = own[met.unwrap()];
                    if met != r && !front.contains(&met) && !rim(met) {
                        back.insert(met);
                    }
                }
            }
        }
        keep = (0..faces.len()).map(|f| front.contains(&own[f])).collect();
    }
    // Edges with cloth on one side only, in the direction of its faces.
    let mut next: HashMap<usize, Vec<(usize, Vec3, Vec3)>> = HashMap::new();
    let mut starts = vec![];
    for (f, (ids, n, _)) in faces.iter().enumerate() {
        if !keep[f] {
            continue;
        }
        for k in 0..3 {
            let (a, b) = (ids[k], ids[(k + 1) % 3]);
            let l = &sides[&(a.min(b), a.max(b))];
            if l.iter().filter(|f| keep[**f]).count() != 1 {
                continue;
            }
            let along = (place[b] - place[a]).normalize_or_zero();
            next.entry(a).or_default().push((b, n.cross(along), *n));
            starts.push(a);
        }
    }
    let mut out = vec![];
    let has_before: std::collections::HashSet<usize> =
        next.values().flatten().map(|e| e.0).collect();
    // Open runs first, or a run would start in its middle.
    starts.sort_by_key(|a| has_before.contains(a));
    for start in starts {
        let (mut ids, mut inner, mut ups) = (vec![start], vec![], vec![]);
        let mut at = start;
        while let Some(l) = next.get_mut(&at)
            && let Some((b, i, n)) = l.pop()
        {
            ids.push(b);
            inner.push(i);
            ups.push(n);
            at = b;
            if b == start {
                break;
            }
        }
        let many = inner.len();
        if many == 0 {
            continue;
        }
        let closed = ids[0] == ids[many];
        let mut e = Edge {
            p: vec![],
            inner: vec![],
            up: vec![],
            closed,
        };
        for (k, id) in ids.iter().enumerate() {
            let after = if k < many {
                k
            } else {
                [many - 1, 0][closed as usize]
            };
            let before = if k > 0 {
                k - 1
            } else {
                [0, many - 1][closed as usize]
            };
            let d = (inner[before] + inner[after]).normalize_or(inner[after]);
            e.p.push(place[*id]);
            e.inner.push(d / d.dot(inner[after]).max(0.5));
            e.up.push((ups[before] + ups[after]).normalize_or(ups[after]));
        }
        if closed {
            (e.p[many], e.inner[many], e.up[many]) = (e.p[0], e.inner[0], e.up[0]);
        }
        out.push(e);
    }
    Ok((out, thick))
}
/// Only the parts of an edge on the sides asked for.
fn choose(list: Vec<Edge>, which: &str, least: f32) -> Vec<Edge> {
    let fits = |d: Vec3| match which {
        "bottom" => d.z > 0.4,
        "top" => d.z < -0.4,
        "sides" => d.z.abs() <= 0.4,
        _ => true,
    };
    let mut out = vec![];
    for e in list {
        if which == "all" {
            out.push(e);
            continue;
        }
        let many = e.p.len();
        let spans = many - 1;
        // Between two points, or corners would count for both sides.
        let good: Vec<bool> = (0..spans)
            .map(|i| {
                let along = (e.p[i + 1] - e.p[i]).normalize_or_zero();
                let n = (e.up[i] + e.up[i + 1]).normalize_or(e.up[i]);
                fits(n.cross(along))
            })
            .collect();
        if good.iter().all(|g| *g) {
            out.push(e);
            continue;
        }
        let first = if e.closed {
            (0..spans).find(|&i| good[i] && !good[(i + spans - 1) % spans])
        } else {
            Some(0)
        };
        let Some(first) = first else { continue };
        let mut run: Vec<usize> = vec![];
        for k in 0..=spans {
            let i = (first + k) % spans;
            let on = k < spans && good[i];
            if on {
                if run.is_empty() {
                    run.push(i);
                }
                run.push(if e.closed { (i + 1) % spans } else { i + 1 });
            }
            if (!on || (!e.closed && i + 1 == spans)) && !run.is_empty() {
                let long: f32 = run.windows(2).map(|w| e.p[w[0]].distance(e.p[w[1]])).sum();
                if long > least {
                    // Ends lie square to the edge, not on a corner's diagonal.
                    let square = |i: usize, j: usize| {
                        let along = (e.p[j] - e.p[i]).normalize_or_zero();
                        e.up[i].cross(along).normalize_or(e.inner[i])
                    };
                    let mut inner: Vec<Vec3> = run.iter().map(|i| e.inner[*i]).collect();
                    let n = run.len();
                    inner[0] = square(run[0], run[1]);
                    inner[n - 1] = -square(run[n - 1], run[n - 2]);
                    out.push(Edge {
                        p: run.iter().map(|i| e.p[*i]).collect(),
                        inner,
                        up: run.iter().map(|i| e.up[*i]).collect(),
                        closed: false,
                    });
                }
                run.clear();
            }
        }
    }
    out
}

/// A cross-section of the band: place, and how far around it in meters.
type Ring = Vec<(Vec3, f32)>;
struct Shape {
    width: f32,
    /// Height over the cloth.
    rise: f32,
    thick: f32,
    cord: bool,
    /// Steps across the front.
    across: usize,
}
impl Shape {
    fn around(&self) -> f32 {
        if self.cord {
            PI * self.width
        } else {
            2. * self.width + self.thick + 2. * self.rise
        }
    }
    fn ring(&self, tree: &Tree, p: Vec3, inner: Vec3, up: Vec3) -> Ring {
        let middle = p - up * 0.5 * self.thick;
        if self.cord {
            let r = 0.5 * self.width;
            let side = inner.normalize_or(Vec3::X);
            return (0..=8)
                .map(|k| {
                    let a = k as f32 / 8. * TAU;
                    let at = middle + (up * a.sin() + side * a.cos()) * r;
                    (at, a * r)
                })
                .collect();
        }
        // Walk over the cloth, so that the band lies on its folds.
        let walk = |from: Vec3, up: Vec3| {
            let step = self.width / self.across as f32;
            let (mut at, mut way) = (from, inner);
            let mut out = vec![(from, up)];
            for _ in 0..self.across {
                let to = at + way * step;
                let (q, n) = match tree.nearest(to, Some(up), 0.7 * step + self.thick) {
                    Some(t) => (t.point, t.flat),
                    None => (to, up),
                };
                way = (way - n * way.dot(n)).normalize_or(way) * way.length();
                at = q;
                out.push((q, n));
            }
            out
        };
        let (w, e) = (self.width, self.rise);
        let mut out: Ring = vec![];
        let front = walk(p, up);
        let (q, n) = front[self.across];
        out.push((q - n * 0.3 * e, 0.));
        for (k, (q, n)) in front.iter().enumerate().rev() {
            let v = 1. - k as f32 / self.across as f32;
            let at = if k == self.across { 0.04 } else { v };
            let back = if k == self.across {
                -inner * 0.04 * w
            } else {
                Vec3::ZERO
            };
            out.push((*q + back + n * e, at * w));
        }
        out.push((middle - inner * e, w + e + 0.5 * self.thick));
        let around = self.around();
        for (k, (q, n)) in walk(p - up * self.thick, -up).iter().enumerate() {
            let v = k as f32 / self.across as f32;
            let last = k == self.across;
            let back = if last { -inner * 0.04 * w } else { Vec3::ZERO };
            out.push((*q + back + n * e, around - w + v.min(0.96) * w));
            if last {
                out.push((*q - n * 0.3 * e, around));
            }
        }
        // Shut through the cloth, where nobody sees it.
        out.push((out[0].0, around + 0.02 * w));
        out
    }
}

/// How much thread lies here: x along in widths, y from -1 inside to 1 at the
/// edge of the cloth. Two along are one repeat.
fn motif(style: &str, x: f32, y: f32) -> f32 {
    // Distance to a line, given half its width.
    let line = |d: f32, w: f32| w - d.abs();
    let c = (x.rem_euclid(2.) - 1.) * 1.3;
    let seg = |a: Vec2, b: Vec2| {
        let (p, d) = (vec2(c, y) - a, b - a);
        (p - d * (p.dot(d) / d.length_squared()).clamp(0., 1.)).length()
    };
    match style {
        "stars" => {
            let star = 0.86 - (c.abs().sqrt() + y.abs().sqrt()).powi(2) * 0.95;
            let dot = 0.17 - vec2(1.3 - c.abs(), y).length();
            star.max(dot)
        }
        "diamonds" => {
            let d = c.abs() * 0.85 + y.abs();
            line(d - 0.72, 0.15).max(0.3 - d)
        }
        "zigzag" => line((y - (1.3 - 2. * c.abs()) * 0.5) * 0.7, 0.17),
        "waves" => {
            let s = (c / 1.3 * PI).sin();
            line((y - 0.5 * s) * 0.8, 0.15)
                .max(0.15 - vec2(c.abs() - 0.65, y + 0.45 * s.signum()).length())
        }
        "greek" => {
            let p = [
                vec2(-1.3, 0.62),
                vec2(0.75, 0.62),
                vec2(0.75, -0.5),
                vec2(-0.35, -0.5),
                vec2(-0.35, 0.1),
                vec2(0.2, 0.1),
            ];
            let d = p.windows(2).map(|w| seg(w[0], w[1])).fold(9., f32::min);
            let post = seg(vec2(1.3, -0.62), vec2(1.3, 0.62))
                .min(seg(vec2(-1.3, -0.62), vec2(-1.3, 0.62)));
            0.13 - d.min(post)
        }
        "leaves" => {
            let s = 0.22 * (c / 1.3 * PI).sin();
            let leaf = |at: Vec2, turn: f32| {
                let p = Vec2::from_angle(-turn).rotate(vec2(c, y) - at);
                0.2 - 0.62 * (p.x * p.x * 0.35 + p.y * p.y * 2.6).sqrt()
            };
            let one = leaf(vec2(-0.55, 0.4), 0.7).max(leaf(vec2(0.65, -0.4), -0.7));
            line(y - s, 0.07).max(one)
        }
        "dots" => 0.42 - vec2(c, y).length(),
        _ => -1.,
    }
}

pub(super) fn run(s: &mut Scene, selector: &str, rest: &[&str]) -> Res<()> {
    let mut o = Options::parse(rest, &["width", "style", "tint", "under", "edges", "res"])?;
    let style = o.take("style").unwrap_or("braid");
    if !STYLES.contains(&style) {
        return Err(format!("style={}", STYLES.join("|")));
    }
    let which = o.take("edges").unwrap_or("all");
    if !["all", "bottom", "top", "sides"].contains(&which) {
        return Err("edges=all|bottom|top|sides".into());
    }
    // A hem has no hem of its own.
    let items: Vec<(String, Draw)> = s.selected(selector)?;
    let items: Vec<(String, Draw)> = (items.into_iter())
        .filter(|i| !i.0.ends_with(".hem"))
        .collect();
    if items.is_empty() {
        return Err(format!("{selector} is no cloth"));
    }
    let extent = items
        .iter()
        .filter_map(|i| i.1.world_bounds())
        .map(|(lo, hi)| (hi - lo).length())
        .fold(0., f32::max);
    let cord = style == "cord";
    let patterned = !matches!(style, "braid" | "plain" | "cord");
    let usual = extent * if patterned { 0.035 } else { 0.014 };
    let width = o.number("width", 1e-4, 10.)?.unwrap_or(usual);
    let color = tint(&mut o)?.unwrap_or(vec3(0.72, 0.42, 0.1));
    let under = o
        .take("under")
        .map(|v| crate::parse::hex_linear(v).map(Vec3::from))
        .transpose()?;
    let res = (o.count("res", 128, 2048)?).map_or(1024, |r| r.next_power_of_two());
    crate::operation::stage("hem");

    struct Strip {
        item: usize,
        rings: Vec<Ring>,
        /// Way along the edge in meters.
        along: Vec<f32>,
        /// Length of one repeat of the pattern.
        unit: f32,
    }
    let hold = Hold::new(s, &items);
    let mut strips: Vec<Strip> = vec![];
    let mut around = 0f32;
    let mut skipped = vec![];
    for (item, (id, d)) in items.iter().enumerate() {
        let tree = Tree::new(std::slice::from_ref(d))?;
        let (list, thick) = match edges(d, &tree) {
            Ok(v) => v,
            Err(e) if items.len() > 1 => {
                skipped.push(format!("{id}: {e}"));
                continue;
            }
            Err(e) => return Err(format!("{id}: {e}")),
        };
        // Holes smaller than the band stay as they are.
        let long = |e: &Edge| e.p.windows(2).map(|w| w[0].distance(w[1])).sum::<f32>();
        let list = list.into_iter().filter(|e| long(e) > 4. * width).collect();
        let list = choose(list, which, 1.5 * width);
        if list.is_empty() {
            skipped.push(format!("{id}: no open edge there"));
            continue;
        }
        let span = list.iter().map(|e| long(e) / e.p.len() as f32);
        let span = span.fold(f32::MAX, f32::min);
        let shape = Shape {
            width: if cord { width.max(1.3 * thick) } else { width },
            rise: (0.09 * width).clamp(0.2 * thick, 0.03 * extent),
            thick,
            cord,
            across: ((width / span.max(1e-6)).round() as usize).clamp(1, 5),
        };
        around = around.max(shape.around());
        for e in list {
            // Straight stretches need no points of their own.
            let all: Vec<Ring> = (0..e.p.len())
                .map(|i| shape.ring(&tree, e.p[i], e.inner[i], e.up[i]))
                .collect();
            let slack = 0.12 * shape.rise.max(0.05 * width);
            let straight = |a: usize, b: usize| {
                let t = |i: usize| {
                    let long: f32 = (a..b).map(|k| e.p[k].distance(e.p[k + 1])).sum();
                    let part: f32 = (a..i).map(|k| e.p[k].distance(e.p[k + 1])).sum();
                    part / long.max(1e-9)
                };
                (a + 1..b).all(|i| {
                    (0..all[a].len())
                        .all(|k| all[a][k].0.lerp(all[b][k].0, t(i)).distance(all[i][k].0) < slack)
                })
            };
            let mut kept = vec![0];
            let last = e.p.len() - 1;
            while *kept.last().unwrap() < last {
                let a = *kept.last().unwrap();
                let mut b = a + 1;
                while b < last && b - a < 24 && straight(a, b + 1) {
                    b += 1;
                }
                kept.push(b);
            }
            // Points on top of each other make no step.
            let far =
                |a: usize, b: usize| -> f32 { (a..b).map(|k| e.p[k].distance(e.p[k + 1])).sum() };
            let mut at = 0;
            kept.retain(|&k| {
                let good = k == 0 || far(at, k) > 0.05 * width;
                if good {
                    at = k;
                }
                good
            });
            if *kept.last().unwrap() != last {
                if kept.len() > 2 {
                    kept.pop();
                }
                kept.push(last);
            }
            let mut along = vec![0f32];
            for w in kept.windows(2) {
                along.push(along.last().unwrap() + e.p[w[0]].distance(e.p[w[1]]));
            }
            let total = *along.last().unwrap();
            // Whole repeats, so that a closed edge shows no seam.
            let want = if cord { 2.2 * width } else { 1.5 * width };
            let unit = total / (total / want).round().max(1.);
            let rings = kept.iter().map(|i| all[*i].clone()).collect();
            strips.push(Strip {
                item,
                rings,
                along,
                unit,
            });
        }
    }
    if strips.is_empty() {
        return Err(format!("no edge to hem. {}", skipped.join(", ")));
    }

    // All bands in rows of one picture, at the largest size that fits.
    let side = s.sheet_side(res);
    let total: f32 = strips.iter().map(|s| s.along.last().unwrap()).sum();
    let mut px = (side * side) as f32 / (total * around);
    px = px.sqrt().min(0.25 * side as f32 / around);
    /// One stretch of one strip in the picture.
    struct Row {
        strip: usize,
        from: f32,
        x: f32,
        end: f32,
    }
    let mut rows: Vec<Vec<Row>>;
    // Where each step of each strip lies: row and x of its start.
    let mut spots: Vec<Vec<(usize, f32)>>;
    loop {
        let high = around * px + GUARD;
        rows = vec![vec![]];
        spots = vec![];
        let mut x = 0f32;
        let mut wide = 0f32;
        for (k, t) in strips.iter().enumerate() {
            let mut list = vec![];
            for (i, w) in t.along.windows(2).enumerate() {
                let l = (w[1] - w[0]) * px;
                wide = wide.max(l);
                let new = x + l > side as f32 - 1.;
                if new {
                    rows.push(vec![]);
                    x = 0.;
                }
                if new || i == 0 {
                    x += if x > 0. { GUARD } else { 1. };
                    rows.last_mut().unwrap().push(Row {
                        strip: k,
                        from: w[0],
                        x,
                        end: x,
                    });
                }
                list.push((rows.len() - 1, x));
                x += l;
                rows.last_mut().unwrap().last_mut().unwrap().end = x;
            }
            spots.push(list);
        }
        if rows.len() as f32 * high <= side as f32 && wide + 2. * GUARD < side as f32 {
            break;
        }
        px *= 0.96;
        if px * around < 2. {
            return Err("too long for one picture, use a larger width or hem fewer parts".into());
        }
    }
    let high = around * px + GUARD;

    // Meshes, one for each cloth, bound like it.
    let flat = s.flat_style();
    let cloth = items[strips[0].item].1.mat.clone();
    let below = under.unwrap_or_else(|| {
        // The cloth itself, a shade darker.
        let d = &items[strips[0].item].1;
        let many = d.mesh.indices.len() / 3;
        let mean: Vec3 = (0..12)
            .map(|k| crate::atlas::albedo(d, k * many / 12, Vec3::splat(1. / 3.)))
            .sum();
        mean / 12. * 0.55
    });
    let material = if flat {
        Material {
            color: color.into(),
            roughness: cloth.roughness.max(0.6),
            ..Default::default()
        }
    } else {
        let front = width / around;
        picture(side, side as f32 / px, |x, y| {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let row = ((fy / high) as usize).min(rows.len() - 1);
            let list = &rows[row];
            let r = (list.iter().rev())
                .find(|r| fx >= r.x - 0.5 * GUARD)
                .or(list.first());
            let Some(r) = r else { return (color, 0., 0.8) };
            let along = r.from + (fx.clamp(r.x, r.end.max(r.x)) - r.x) / px;
            let v = ((fy - row as f32 * high) / (px * around)).clamp(0., 1.);
            let u = along / strips[r.strip].unit;
            thread(style, u, v, front, width, px, color, below)
        })
    };
    let mat = s.alloc_generated("hem", material)?;
    let mut faces = 0;
    let mut made = vec![];
    let mut k = 0;
    while k < strips.len() {
        let item = strips[k].item;
        let (id, d) = &items[item];
        let name = format!("{id}.hem");
        let mut b = Build::default();
        let mut pins = vec![];
        let tree = Tree::new(std::slice::from_ref(d))?;
        while k < strips.len() && strips[k].item == item {
            band(
                &mut b,
                &strips[k].rings,
                &strips[k].along,
                &spots[k],
                |row, x, a| vec2(x, row as f32 * high + a * px + 0.25 * GUARD) / side as f32,
                px,
            );
            k += 1;
        }
        for p in &b.0.positions {
            let near = tree.nearest(Vec3::from(*p), None, extent);
            pins.push(
                near.and_then(|t| {
                    hold.at(item, d.mesh.indices.as_chunks::<3>().0[t.face], t.weights)
                }),
            );
        }
        let (lo, hi) = (b.0.positions.iter())
            .fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(l, h), p| {
                (l.min((*p).into()), h.max((*p).into()))
            });
        let origin = (lo + hi) * 0.5;
        for p in &mut b.0.positions {
            *p = (Vec3::from(*p) - origin).into();
        }
        faces += b.faces();
        // A second hem takes the place of the first.
        if s.objects.contains_key(&name) {
            s.remove(&name)?;
        }
        s.insert(
            &name,
            Object {
                sockets: Default::default(),
                mesh: b.finish()?,
                mat: mat.clone(),
                position: origin,
                rotation: Quat::IDENTITY,
                scale: Vec3::ONE,
            },
        )?;
        if let Some(pins) = pins.into_iter().collect::<Option<Vec<_>>>() {
            let d = s.get(&name)?.draw(s);
            s.rig.set_surface_weights(&name, &d, &pins)?;
        }
        made.push(name);
    }
    s.prune_generated()?;
    s.texture_budget()?;
    say(format!(
        "hem {}: {style}, {:.1} mm wide, {total:.2} m, {faces} triangles{}{}",
        made.join(","),
        width * 1e3,
        if skipped.is_empty() {
            ""
        } else {
            ". Left out "
        },
        skipped.join(", ")
    ));
    Ok(())
}

/// Faces between the rings, with smooth normals.
fn band(
    b: &mut Build,
    rings: &[Ring],
    along: &[f32],
    spots: &[(usize, f32)],
    uv: impl Fn(usize, f32, f32) -> Vec2,
    px: f32,
) {
    let wide = rings[0].len();
    let mut normals = vec![Vec3::ZERO; rings.len() * wide];
    for i in 0..rings.len() - 1 {
        for k in 0..wide - 1 {
            let q = [(i, k), (i + 1, k), (i + 1, k + 1), (i, k + 1)];
            let p = q.map(|(i, k)| rings[i][k].0);
            // From the middle outward, whatever way the edge runs.
            let n = (p[3] - p[1]).cross(p[2] - p[0]);
            for (i, k) in q {
                normals[i * wide + k] += n;
            }
        }
    }
    // The ends of a closed band, or the back of a cord, are one line.
    let last = rings.len() - 1;
    if rings[0][0].0.distance(rings[last][0].0) < 1e-6 {
        for k in 0..wide {
            let n = normals[k] + normals[last * wide + k];
            (normals[k], normals[last * wide + k]) = (n, n);
        }
    }
    if rings[0][0].0.distance(rings[0][wide - 1].0) < 1e-6 {
        for i in 0..rings.len() {
            let n = normals[i * wide] + normals[i * wide + wide - 1];
            (normals[i * wide], normals[i * wide + wide - 1]) = (n, n);
        }
    }
    // At a corner the inner border lies further along than the outer one. The
    // picture follows, or the pattern would lean there.
    let ahead = |i: usize, way: Vec3| -> Vec<f32> {
        let from = rings[i][wide / 2 - 1].0;
        let all: Vec<f32> = rings[i].iter().map(|r| (r.0 - from).dot(way)).collect();
        let most = all.iter().fold(0f32, |m, v| m.max(v.abs()));
        if most > 0.2 * rings[i][wide / 2 - 1].1 {
            all
        } else {
            vec![0.; wide]
        }
    };
    type Line = (usize, f32, Vec<f32>, Vec<u32>);
    let mut before: Option<Line> = None;
    for (i, (row, x)) in spots.iter().enumerate() {
        let outer = |i: usize| rings[i][wide / 2 - 1].0;
        let way = (outer(i + 1) - outer(i)).normalize_or_zero();
        let mut line = |i: usize, x: f32, shift: &[f32]| -> Vec<u32> {
            (0..wide)
                .map(|k| {
                    let (p, a) = rings[i][k];
                    b.point(p, normals[i * wide + k], uv(*row, x + shift[k] * px, a))
                })
                .collect()
        };
        let shift = ahead(i, way);
        let start = match before.take() {
            Some((r, at, old, ids)) if r == *row && (at - x).abs() < 0.01 && old == shift => ids,
            _ => line(i, *x, &shift),
        };
        let to = x + (along[i + 1] - along[i]) * px;
        let shift = ahead(i + 1, way);
        let end = line(i + 1, to, &shift);
        for k in 0..wide - 1 {
            let q = [start[k], end[k], end[k + 1], start[k + 1]];
            b.face(q[0], q[2], q[1]);
            b.face(q[0], q[3], q[2]);
        }
        before = Some((*row, to, shift, end));
    }
    // Close the ends of an open cord or band.
    if rings[0][0].0.distance(rings[last][0].0) >= 1e-6 {
        for (i, (row, x)) in [(0, spots[0]), (last, spots[spots.len() - 1])] {
            let ring = &rings[i];
            let c = ring.iter().map(|r| r.0).sum::<Vec3>() / wide as f32;
            let to = &rings[if i == 0 { 1 } else { last - 1 }];
            let n = c - to.iter().map(|r| r.0).sum::<Vec3>() / wide as f32;
            let x = if i == 0 {
                x
            } else {
                x + (along[last] - along[last - 1]) * px
            };
            let within = if i == 0 { x + 2. } else { x - 2. };
            let at = b.point(c, n, uv(row, within, ring[wide / 2].1));
            let ids: Vec<u32> = (ring.iter())
                .map(|(p, a)| b.point(*p, n, uv(row, x, *a)))
                .collect();
            for k in 0..wide - 1 {
                if i == 0 {
                    b.face(at, ids[k + 1], ids[k]);
                } else {
                    b.face(at, ids[k], ids[k + 1]);
                }
            }
        }
    }
}

/// Color, height and roughness of the band. u counts repeats along it, v goes
/// once around it, the front of the cloth first.
#[allow(clippy::too_many_arguments)]
fn thread(
    style: &str,
    u: f32,
    v: f32,
    front: f32,
    width: f32,
    px: f32,
    color: Vec3,
    below: Vec3,
) -> (Vec3, f32, f32) {
    let noise = crate::scene::coat::noise::noise;
    if style == "cord" {
        // Three strands laid around each other.
        let t = (u * 1.5 + v * 1.).rem_euclid(1.);
        let round = (t * PI).sin();
        let hair = (0.5 + 0.5 * ((u * 1.5 - v * 2.) * TAU * 6.).sin()) * 0.12;
        let shade = 0.42 + 0.62 * round.powf(0.7) - hair;
        return (color * shade, 0.16 * width * round, 0.75);
    }
    // 0 at the inner border, 1 at the edge of the cloth, the same on the back.
    let y = if v < front {
        v / front
    } else if v > 1. - front {
        (1. - v) / front
    } else {
        1.
    };
    let texel = 1. / (px * width);
    let soft = |d: f32| smooth(-0.8, 0.8, d / texel.max(1e-6));
    // Threads as fine as the picture can show.
    let fine = (width / 26.).max(2.6 / px);
    let grain = 1. + 0.07 * noise(vec3(u * 9., y * 5., 3.), 5);
    if style == "plain" {
        let seam = soft(0.02 - (y - 0.22).abs()).max(soft(0.02 - (y - 0.84).abs()));
        let dash = smooth(0.18, 0.3, 0.5 - ((u * 5.).rem_euclid(1.) - 0.5).abs());
        let weave = (u * TAU * (width * 1.5 / fine)).sin() * (y * TAU * width / fine).sin();
        let c =
            color * grain * (1. - 0.45 * seam * (1. - dash) - 0.12 * seam) * (1. + 0.05 * weave);
        return (c, width * (0.004 * weave - 0.02 * seam * (1. - dash)), 0.85);
    }
    if style == "braid" {
        // A plait: strands that lean one way in the middle and the other beside.
        let lane = (y * 3.).min(2.999);
        let lean = if lane as usize == 1 { -1. } else { 1. };
        let t = (u * 3. + lean * (lane.fract() - 0.5) * 0.9 + lane.floor() * 0.33).rem_euclid(1.);
        let round = (t * PI).sin() * (lane.fract() * PI).sin().max(0.).powf(0.4);
        let c = color * grain * (0.45 + 0.62 * round);
        return (c, 0.05 * width * round, 0.7);
    }
    // Borders of thread with the pattern between them.
    let edge = (0.1 - y).max(y - 0.84);
    let inside = (y - 0.47) / 0.33;
    let shape = motif(style, u * 2., inside) * 0.33;
    let k = soft(edge).max(soft(shape) * soft(0.36 - (y - 0.47).abs()));
    let satin = if edge > shape {
        u * 1.5 * width / fine
    } else {
        (u * 1.5 + y) * 0.7 * width / fine
    };
    let satin = 0.5 + 0.5 * (satin * TAU).sin();
    let weave = (u * TAU * 1.5 * width / fine).sin() * (y * TAU * width / fine).sin();
    let gold = color * grain * (0.82 + 0.22 * satin);
    let ground = below * (1. + 0.06 * weave);
    // A dark line where the thread goes into the cloth.
    let sunk = 1. - 0.3 * soft(shape.max(edge) + 2.5 * texel) * (1. - k);
    let height = width * (k * (0.03 + 0.006 * satin) + (1. - k) * 0.003 * weave);
    ((ground * sunk).lerp(gold, k), height, 0.9 - 0.32 * k)
}

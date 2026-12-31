//! Read a body plan from the filled cells: feet on the ground, a trunk, a
//! head, then every limb that is left. Ratios come from approved hand rigs,
//! positions from the middle of the real limbs.
use super::body::{Body, Branch};
use super::*;

pub(super) struct Foot {
    pub center: Vec3,
    /// Front end of the paw.
    toe: Vec3,
    area: usize,
}
pub(super) struct Bone {
    pub name: String,
    pub parent: usize,
    pub at: Vec3,
    /// End of a limb without another joint.
    pub tip: Option<Vec3>,
}
pub(super) struct Fitted {
    pub plan: Plan,
    pub bones: Vec<Bone>,
    pub notes: Vec<String>,
}

struct Found {
    limbs: Vec<(Side, Branch)>,
    ears: Vec<(Side, Branch)>,
}

fn side_name(s: Side) -> &'static str {
    match s {
        Side::Left => "_L",
        Side::Right => "_R",
    }
}
const SIDES: [Side; 2] = [Side::Left, Side::Right];
fn mirror(p: Vec3, cx: f32) -> Vec3 {
    Vec3::new(2. * cx - p.x, p.y, p.z)
}

/// Spots where the body meets the ground.
fn feet(b: &Body, cx: f32) -> Vec<Foot> {
    let [nx, ny, _] = b.n;
    let top = b.lo.z + 0.07 * (b.hi.z - b.lo.z);
    let mut low = vec![0u32; nx * ny];
    for (i, _) in b.inside.iter().enumerate().filter(|v| *v.1) {
        if b.at(i).z <= top.max(b.lo.z + 1.5 * b.cell) {
            low[i % (nx * ny)] += 1;
        }
    }
    let mut seen = vec![false; low.len()];
    let mut out = vec![];
    for s in 0..low.len() {
        if low[s] == 0 || seen[s] {
            continue;
        }
        seen[s] = true;
        let mut group = vec![s];
        let mut k = 0;
        while k < group.len() {
            let (x, y) = ((group[k] % nx) as i32, (group[k] / nx) as i32);
            k += 1;
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let (a, c) = (x + dx, y + dy);
                    if a >= 0 && c >= 0 && a < nx as i32 && c < ny as i32 {
                        let j = a as usize + nx * c as usize;
                        if low[j] > 0 && !seen[j] {
                            seen[j] = true;
                            group.push(j);
                        }
                    }
                }
            }
        }
        // Feet that touch each other are cut apart in the middle.
        let xs: Vec<f32> = group.iter().map(|&g| b.at(g).x - cx).collect();
        let (lo, hi) = xs
            .iter()
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(l, h), &x| {
                (l.min(x), h.max(x))
            });
        let both = lo < 0. && hi > 0. && -lo > 0.25 * (hi - lo) && hi > 0.25 * (hi - lo);
        let parts: Vec<Vec<usize>> = if both {
            let (l, r) = group.iter().partition(|&&g| b.at(g).x > cx);
            vec![l, r]
        } else {
            vec![group]
        };
        for g in parts.into_iter().filter(|g| !g.is_empty()) {
            let n = g.len() as f32;
            let mut c = g.iter().map(|&i| b.at(i)).sum::<Vec3>() / n;
            c.z = b.lo.z;
            let front = g.iter().map(|&i| b.at(i).y).fold(f32::INFINITY, f32::min);
            out.push(Foot {
                center: c,
                toe: Vec3::new(c.x, front, b.lo.z),
                area: g.len(),
            });
        }
    }
    let most = out.iter().map(|f| f.area).max().unwrap_or(0);
    out.retain(|f| f.area * 5 >= most);
    out
}

/// Matching feet left and right, front pair first.
fn pairs(mut all: Vec<Foot>, cx: f32, reach: f32) -> Vec<[Foot; 2]> {
    let mut left: Vec<Foot> = vec![];
    let mut right: Vec<Foot> = vec![];
    for f in all.drain(..) {
        if f.center.x > cx {
            left.push(f)
        } else {
            right.push(f)
        }
    }
    let mut out = vec![];
    while !left.is_empty() && !right.is_empty() {
        let mut best = (f32::INFINITY, 0, 0);
        for (i, l) in left.iter().enumerate() {
            for (j, r) in right.iter().enumerate() {
                let d = l.center.distance(mirror(r.center, cx));
                if d < best.0 {
                    best = (d, i, j);
                }
            }
        }
        if best.0 > reach {
            break;
        }
        out.push([left.swap_remove(best.1), right.swap_remove(best.2)]);
    }
    out.sort_by_key(|p| std::cmp::Reverse(p[0].area + p[1].area));
    out.truncate(2);
    out.sort_by(|a, b| a[0].center.y.total_cmp(&b[0].center.y));
    out
}

/// Head end and neck on the way from the tip of the head to the hips. The
/// neck is the narrowest place with something thick on both sides.
fn neck(way: &Branch) -> Option<(usize, usize)> {
    let d = &way.depth;
    let n = d.len();
    let mut after = d.clone();
    for i in (0..n - 1).rev() {
        after[i] = after[i].max(after[i + 1]);
    }
    let mut best = (0., 0, 0);
    let mut top = 0;
    for i in 1..n - 1 {
        if d[i] > d[top] {
            top = i;
        }
        let less = d[top].min(after[i]);
        let gain = less - d[i];
        if gain > best.0 {
            best = (gain, i, top);
        }
    }
    (best.0 > 0.1 * d[best.2] && best.1 > 0).then_some((best.2, best.1))
}

/// The line from the head to the hips that everything else hangs on.
struct Trunk<'a> {
    way: &'a Branch,
    along: Vec<f32>,
    skull: Vec3,
    skull_r: f32,
    throat: f32,
    /// Meters from the tip of the head to the base of the neck.
    base: f32,
}
impl Trunk<'_> {
    /// Meters along the trunk next to a point.
    fn beside(&self, p: Vec3) -> f32 {
        let near = |i: &usize| self.way.path[*i].distance_squared(p);
        let i = (0..self.way.path.len()).min_by(|a, b| near(a).total_cmp(&near(b)));
        self.along[i.unwrap_or(0)]
    }
    /// The place where a way leaves the trunk.
    fn joins(&self, w: &Branch) -> f32 {
        self.beside(w.at(root_of(w, |p| self.gap(p))).0)
    }
    /// Below zero inside the trunk.
    fn gap(&self, p: Vec3) -> f32 {
        let (mut best, mut r) = (f32::INFINITY, 0.);
        for (q, d) in self.way.path.iter().zip(&self.way.depth) {
            let l = q.distance(p);
            if l < best {
                (best, r) = (l, *d);
            }
        }
        best - 0.62 * r
    }
}

fn limbs(
    b: &Body,
    branches: &[Branch],
    tree: &[u32],
    (cx, floor): (f32, f32),
    trunk: &Trunk,
    used: &[Branch],
    four: bool,
) -> Found {
    let tall = (b.hi - b.lo).max_element();
    let mut out = Found {
        limbs: vec![],
        ears: vec![],
    };
    let total = trunk.way.length;
    for t in branches {
        let tip = t.tip();
        let taken = |u: &Branch| u.path.iter().any(|p| p.distance(tip) < 0.06 * tall);
        if tip.z < floor || (tip.x - cx).abs() < 0.03 * tall || used.iter().any(taken) {
            continue;
        }
        let side = if tip.x > cx { Side::Left } else { Side::Right };
        let way = b.way(tree, tip);
        let joins = trunk.joins(&way);
        let limit = if four {
            trunk.base
        } else {
            0.5 * (trunk.throat + trunk.base)
        };
        // An arm under a cape may seem to leave the body at the neck.
        let arm = !four
            && tip.z < trunk.way.at(trunk.throat).0.z - 0.04 * tall
            && way.length > 0.25 * tall;
        if joins < limit && !arm {
            let free = tip.distance(trunk.skull) - trunk.skull_r;
            if free > 0.4 * trunk.skull_r && free > 0.05 * tall {
                out.ears.push((side, way));
            }
        } else if t.length > 0.1 * tall && joins < trunk.base + 0.7 * (total - trunk.base) {
            out.limbs.push((side, way));
        }
    }
    let far = |w: &Branch| (w.tip().x - cx).abs() + 0.5 * w.length;
    for list in [&mut out.limbs, &mut out.ears] {
        list.sort_by(|a, b| far(&b.1).total_cmp(&far(&a.1)));
        let mut keep: Vec<(Side, Branch)> = vec![];
        for (s, w) in list.drain(..) {
            if !keep.iter().any(|k| k.0 == s) {
                keep.push((s, w));
            }
        }
        // A limb seen on one side only gets its twin when the body has one.
        if let [(s, w)] = &keep[..] {
            let m = mirror(w.tip(), cx);
            let j = b.nearest(m);
            if b.at(j).distance(m) < 0.05 * tall {
                let twin = if *s == Side::Left {
                    Side::Right
                } else {
                    Side::Left
                };
                let way = b.way(tree, b.at(j));
                keep.push((twin, way));
            } else {
                keep.clear();
            }
        }
        *list = keep;
    }
    out
}

/// Where a limb leaves the trunk: it grows clearly thicker there.
fn root_of(w: &Branch, trunk: impl Fn(Vec3) -> f32) -> f32 {
    let along = w.along();
    let end = along
        .iter()
        .zip(&w.path)
        .find(|(_, p)| trunk(**p) < 0.)
        .map_or(w.length, |(a, _)| *a);
    let mut mid: Vec<f32> = along
        .iter()
        .zip(&w.depth)
        .filter(|(a, _)| (0.25 * end..0.7 * end).contains(*a))
        .map(|(_, d)| *d)
        .collect();
    mid.sort_by(f32::total_cmp);
    let usual = mid.get(mid.len() / 2).copied().unwrap_or(0.);
    along
        .iter()
        .zip(&w.depth)
        .find(|(a, d)| **a > 0.55 * end && **d > 1.5 * usual)
        .map_or(end, |(a, _)| a.min(end))
}

pub(super) fn fit(b: &Body, kind: Kind) -> Res<Fitted> {
    let size = b.hi - b.lo;
    let (tall, ground) = (size.z, b.lo.z);
    let cx = (b.lo.x + b.hi.x) * 0.5;
    let c = b.cell;
    let mut notes = vec![];
    let found = feet(b, cx);
    let mut legs = pairs(found, cx, 0.3 * size.max_element());
    match kind {
        Kind::Human | Kind::Bird => {
            // The pair under the middle carries the body.
            if legs.len() == 2 {
                let keep = usize::from(
                    legs[1][0].area + legs[1][1].area > legs[0][0].area + legs[0][1].area,
                );
                legs = vec![legs.swap_remove(keep)];
            }
        }
        Kind::Quadruped if legs.len() != 2 => {
            return Err(format!(
                "found {} pairs of feet, a quadruped needs four feet apart on the ground. Check that it stands and faces -y",
                legs.len()
            ));
        }
        _ => (),
    }
    if legs.is_empty() {
        return Err("no pair of feet found on the ground, the model must stand on z upward and face -y. Turn it on import, or place joints by hand".into());
    }
    let four = legs.len() == 2;
    let cx = {
        let l = legs.last().unwrap();
        (l[0].center.x + l[1].center.x) * 0.5
    };
    let foot_y = |p: &[Foot; 2]| (p[0].center.y + p[1].center.y) * 0.5;
    let yb = foot_y(legs.last().unwrap());
    let yf = if four { foot_y(&legs[0]) } else { yb };
    let span = if four { yb - yf } else { 0.5 * tall };
    // Underside of the trunk between two legs.
    let under = |y: f32| {
        let mut lows: Vec<f32> = vec![];
        let r = 0.06 * span;
        let mut at = y - r;
        while at <= y + r {
            let mut z = ground + 0.5 * c;
            while z < b.hi.z && !b.inside[b.spot(Vec3::new(cx, at, z))] {
                z += c;
            }
            lows.push(z);
            at += c;
        }
        lows.sort_by(f32::total_cmp);
        lows[lows.len() / 2]
    };
    let near_x = (0.5 * (legs[0][0].center.x - legs[0][1].center.x).abs()).max(2. * c);
    let mut belly = under(yb);
    if four {
        belly = belly.min(under(yf));
    }
    let raw = belly;
    belly = belly.clamp(
        ground + 0.08 * tall,
        ground + if four { 0.8 } else { 0.56 } * tall,
    );
    if raw < ground + 0.03 * tall {
        // Closed legs keep their width going up, a ball or a rock swells.
        let slice = |t: f32| {
            let z = ground + t * tall;
            let on = |i: &usize| b.inside[*i] && (b.at(*i).z - z).abs() <= 0.5 * c;
            (0..b.inside.len()).filter(on).count()
        };
        if slice(0.2) as f32 > 1.7 * slice(0.03) as f32 {
            return Err("the body rests on the ground without legs. autorig needs feet to stand on, place joints by hand".into());
        }
        notes.push("the legs touch each other, their inner sides may drag along".into());
    }
    if raw > belly + 0.1 * tall {
        notes.push("legs join the body very high".to_owned());
    }
    let (hips, hips_r) = b
        .deepest(|p| {
            (p.x - cx).abs() <= 0.5 * near_x + c
                && (p.y - yb).abs() <= if four { 0.12 * span } else { 0.35 * tall }
                && p.z >= belly
                && (four || p.z <= belly + 0.16 * tall)
        })
        .ok_or("no trunk found above the feet")?;
    let tree = b.tree(hips);
    let branches = b.branches(hips, &tree, 0.05 * size.max_element());

    // Head.
    let tip = if four {
        let mut front = f32::INFINITY;
        for (i, _) in b.inside.iter().enumerate().filter(|v| *v.1) {
            let p = b.at(i);
            if (p.x - cx).abs() <= 2. * c && p.z > belly {
                front = front.min(p.y);
            }
        }
        let list: Vec<Vec3> = b
            .inside
            .iter()
            .enumerate()
            .filter(|v| *v.1)
            .map(|(i, _)| b.at(i))
            .filter(|p| (p.x - cx).abs() <= 2. * c && p.z > belly && p.y < front + 2.5 * c)
            .collect();
        list.iter().sum::<Vec3>() / list.len() as f32
    } else {
        let mut best = (f32::NEG_INFINITY, hips);
        for (i, _) in b.inside.iter().enumerate().filter(|v| *v.1) {
            let p = b.at(i);
            let score = p.z - 0.8 * (p.y - yb).max(0.);
            if (p.x - cx).abs() <= 2. * c && score > best.0 {
                best = (score, p);
            }
        }
        best.1
    };
    let mut way = b.way(&tree, b.at(b.nearest(tip)));
    for p in &mut way.path {
        p.x = cx;
    }
    let way = Branch::new(way.path.clone(), way.depth.clone());
    let along = way.along();
    let total = way.length;
    let mut guessed = false;
    let (skull, skull_r, throat) = match neck(&way) {
        Some((h, n)) if along[n] < 0.85 * total => (way.path[h], way.depth[h], along[n]),
        _ => {
            guessed = true;
            let at = if four {
                let reach = |y: f32| {
                    along
                        .iter()
                        .zip(&way.path)
                        .find(|(_, p)| p.y > y)
                        .map(|(a, _)| *a)
                };
                let snout = reach(tip.y + 0.38 * span).unwrap_or(0.4 * total);
                // A long flat head ends where it is nearly as thick as the neck.
                let chest = reach(yf - 0.065 * span).unwrap_or(0.5 * total);
                let most = along
                    .iter()
                    .zip(&way.depth)
                    .filter(|(a, _)| **a <= chest)
                    .fold(0f32, |m, (_, d)| m.max(*d));
                let full = along
                    .iter()
                    .zip(&way.depth)
                    .find(|(_, d)| **d > 0.8 * most)
                    .map_or(snout, |(a, _)| *a);
                snout.max(full.min(0.6 * chest))
            } else {
                0.42 * total
            };
            let (p, r) = way.at(0.5 * at);
            (p, r, at)
        }
    };

    // Trunk joints between the hips and the base of the neck.
    let trunk_r = hips_r;
    let base = if four {
        let y = yf - 0.065 * span;
        let first = along
            .iter()
            .zip(&way.path)
            .find(|(a, p)| **a > throat && p.y > y)
            .map_or(total, |(a, _)| *a);
        // A head held above the front legs leaves little neck.
        first.min(throat + 0.45 * (total - throat)).max(throat)
    } else {
        throat + 0.18 * (total - throat)
    };
    let throat = if base - throat < 0.03 * tall {
        (throat - 0.3 * skull_r).max(0.3 * base)
    } else {
        throat
    };
    let on = |a: f32| way.at(a).0;
    let mut bones: Vec<Bone> = vec![];
    let add = |bones: &mut Vec<Bone>, name: &str, parent: usize, at: Vec3| {
        bones.push(Bone {
            name: name.to_owned(),
            parent,
            at,
            tip: None,
        });
        bones.len() - 1
    };
    let root = add(
        &mut bones,
        "Root",
        0,
        Vec3::new(cx, if four { (yf + yb) * 0.5 } else { yb }, ground),
    );
    let hip_at = if four {
        Vec3::new(cx, yb + 0.07 * span, hips.z)
    } else {
        Vec3::new(cx, hips.y, hips.z)
    };
    let h = add(&mut bones, "Hips", root, hip_at);
    let run = total - base;
    let s = add(&mut bones, "Spine", h, on(base + 0.68 * run));
    let ch = add(&mut bones, "Chest", s, on(base + 0.32 * run));
    let nk = add(&mut bones, "Neck", ch, on(base));
    let hd = add(&mut bones, "Head", nk, on(throat));
    // The far end of the head, not the end of a crest.
    bones[hd].tip = Some(if four {
        tip
    } else {
        skull + (skull - on(throat)).normalize_or(Vec3::Z) * skull_r * 0.9
    });
    let mut plan = Plan {
        kind,
        hips: h,
        spine: s,
        chest: ch,
        neck: nk,
        head: hd,
        tall,
        ..Plan::default()
    };

    // Legs.
    let leg_top = if four {
        belly + 0.77 * (hips.z - belly)
    } else {
        belly + (0.8 * hips_r).min(0.09 * tall).max(0.02 * tall)
    };
    let u = leg_top - ground;
    for (k, pair) in legs.iter().enumerate() {
        let front = four && k == 0;
        let ways = [0, 1].map(|i| {
            let mut p = pair[i].center;
            p.z = ground + 0.05 * u;
            b.way(&tree, b.at(b.nearest(p)))
        });
        for (i, side) in SIDES.into_iter().enumerate() {
            let foot = &pair[i];
            let mut line = vec![];
            for t in [0.98, 0.5, 0.13] {
                let z = ground + t * u;
                let p = ways[i]
                    .path
                    .iter()
                    .min_by(|a, b| (a.z - z).abs().total_cmp(&(b.z - z).abs()))
                    .copied()
                    .unwrap_or(foot.center);
                line.push(Vec3::new(p.x, p.y, z));
            }
            let out = |p: Vec3| (p.x - cx).abs();
            // Inside the thigh, never past the middle of the body.
            let x = out(line[1]).max(0.5 * near_x);
            let top_x = if four {
                0.85 * x
            } else {
                x.min(out(foot.center)).max(0.6 * x)
            };
            let sign = if side == Side::Left { 1. } else { -1. };
            let y0 = if four {
                if front {
                    foot.center.y
                } else {
                    foot.center.y + 0.017 * span
                }
            } else {
                hips.y
            };
            let mut hip = Vec3::new(cx + sign * top_x, y0, leg_top);
            if !four {
                hip.y = 0.5 * (hips.y + line[0].y);
            }
            let (up, lo, paw) = match (four, front) {
                (true, true) => ("FrontUpper", "FrontLower", "FrontPaw"),
                (true, false) => ("BackUpper", "BackLower", "BackPaw"),
                _ => ("UpperLeg", "LowerLeg", "Foot"),
            };
            let n = |s: &str| format!("{s}{}", side_name(side));
            let parent = if front { ch } else { h };
            let a = add(&mut bones, &n(up), parent, hip);
            let k = add(&mut bones, &n(lo), a, line[1]);
            let f = add(&mut bones, &n(paw), k, line[2]);
            let toe = Vec3::new(foot.toe.x, foot.toe.y, ground + 0.03 * u);
            bones[f].tip = Some(toe);
            plan.legs.push(Leg {
                bones: [a, k, f],
                front,
                side,
                toe,
            });
        }
    }

    // Tail: the longest thing that leaves the trunk backward.
    let floor = ground + 0.12 * tall;
    let mut used: Vec<Branch> = vec![];
    // A tail curled over the back has its tip in front of its root.
    let back = |w: &Branch| {
        let behind = w.path.iter().map(|p| p.y).fold(w.tip().y, f32::max) - yb;
        if four { behind } else { w.tip().y - yb }
    };
    let trunk = Trunk {
        way: &way,
        along: along.clone(),
        skull,
        skull_r,
        throat,
        base,
    };
    // The heel of a wide boot is none.
    let heel = |p: Vec3| {
        !four
            && plan.legs.iter().any(|l| {
                let [_, knee, foot] = l.bones.map(|j| bones[j].at);
                [(knee, foot), (foot, l.toe)].iter().any(|(a, b)| {
                    let t = (p - *a).dot(*b - *a) / a.distance_squared(*b).max(1e-12);
                    a.lerp(*b, t.clamp(0., 1.)).distance(p) < 0.09 * tall
                })
            })
    };
    // Neither is a cape, which is wide or has a second corner on the other side.
    let cape = |p: Vec3| {
        let has = |x: f32| {
            let q = Vec3::new(x, p.y, p.z);
            b.at(b.nearest(q)).distance(q) < 0.025 * tall
        };
        let d = 0.06 * tall;
        let off = (p.x - cx).abs() > 0.05 * tall;
        !four && (has(p.x - d) && has(p.x + d) || off && has(2. * cx - p.x))
    };
    let tail = branches
        .iter()
        .filter(|w| !heel(w.tip()) && !cape(w.tip()))
        .filter(|w| {
            back(w) > 0.12 * span.max(0.4 * tall)
                && (w.tip().x - cx).abs() < back(w)
                && w.length > 0.1 * tall
        })
        .map(|w| b.way(&tree, w.tip()))
        .filter(|w| trunk.joins(w) > total - 0.3 * (total - base))
        .max_by(|a, b| (a.length + back(a)).total_cmp(&(b.length + back(b))));
    if let Some(w) = tail {
        let along = w.along();
        let start = along
            .iter()
            .zip(&w.path)
            .find(|(_, p)| p.distance(hips) < 1.1 * trunk_r + 0.02 * span)
            .map_or(w.length, |(a, _)| *a);
        if start > 0.08 * tall {
            let n = (2.6 + 1.6 * start / span).round().clamp(2., 5.) as usize;
            let mut parent = h;
            for k in 0..n {
                let mut p = w.at(start * (1. - k as f32 / n as f32)).0;
                if (w.tip().x - cx).abs() < 0.05 * tall {
                    p.x = cx;
                }
                parent = add(&mut bones, &format!("Tail{}", k + 1), parent, p);
                plan.tail.push(parent);
            }
            bones[parent].tip = Some(w.tip());
            used.push(w);
        }
    }

    // Arms, wings and ears.
    let found = limbs(b, &branches, &tree, (cx, floor), &trunk, &used, four);
    let inside_trunk = |p: Vec3| trunk.gap(p);
    let mut wings = matches!(kind, Kind::Bird) || four;
    if kind == Kind::Auto
        && !four
        && let Some((_, w)) = found.limbs.first()
    {
        // A wing is a wide sheet around its path, an arm is a rod.
        let start = root_of(w, inside_trunk);
        wings = b.flatness(&tree, w.tip(), 0.85 * start) > 1.9;
    }
    // On four legs a short pair is the shoulders and no wings.
    let longest = (found.limbs.iter())
        .map(|(_, w)| root_of(w, inside_trunk))
        .fold(0., f32::max);
    let shoulders = four && longest < 0.28 * tall.min(1.3 * (b.hi.z - b.lo.z));
    for (side, w) in &found.limbs {
        let start = root_of(w, inside_trunk);
        if start < 0.1 * tall || shoulders {
            continue;
        }
        let n = |s: &str| format!("{s}{}", side_name(*side));
        let (names, cuts) = if wings {
            (["WingA", "WingB", "WingC"], [0., 0.38, 0.7])
        } else {
            (["UpperArm", "LowerArm", "Hand"], [0., 0.42, 0.78])
        };
        let mut parent = ch;
        let mut ids = [0; 3];
        for k in 0..3 {
            parent = add(
                &mut bones,
                &n(names[k]),
                parent,
                w.at(start * (1. - cuts[k])).0,
            );
            ids[k] = parent;
        }
        bones[parent].tip = Some(w.tip());
        if wings {
            plan.wings.push(ids);
        } else {
            plan.arms.push(ids);
        }
    }
    if kind == Kind::Human && plan.arms.len() < 2 {
        notes.push(
            "no free arms found, they need air between them and the body. Use an A or T pose"
                .into(),
        );
    }
    if found.ears.len() == 2 {
        for (side, w) in &found.ears {
            let along = w.along();
            let start = along
                .iter()
                .zip(&w.path)
                .find(|(_, p)| p.distance(skull) < 0.92 * skull_r)
                .map_or(w.length, |(a, _)| *a)
                .min(root_of(w, inside_trunk));
            // A crest splits in the middle, ears stand apart.
            if (w.at(start).0.x - cx).abs() < 0.3 * skull_r {
                break;
            }
            let e = add(
                &mut bones,
                &format!("Ear{}", side_name(*side)),
                hd,
                w.at(start).0,
            );
            bones[e].tip = Some(w.tip());
            plan.ears.push(e);
        }
        // Ears show where the skull ends better than a proportion does.
        if guessed && let [a, z] = plan.ears[..] {
            let ear = (bones[a].at + bones[z].at) * 0.5;
            let limit = throat + 0.75 * (base - throat);
            if let Some((_, p)) = along
                .iter()
                .zip(&way.path)
                .filter(|(a, _)| **a > throat && **a <= limit)
                .take_while(|(_, p)| p.y < ear.y + 0.25 * skull_r)
                .last()
            {
                bones[hd].at = *p;
            }
            // A skull hangs on its spine near the top.
            let lift = (ear.z - bones[hd].at.z).max(0.) * 0.3;
            bones[hd].at.z += lift;
            guessed = false;
        }
    }
    if guessed {
        notes.push("no clear neck, Head and Neck are placed by proportion".into());
    }
    even(&mut bones, cx, 0.07 * tall);
    plan.girth = trunk_r;
    // Arms that stick out sideways hang down in the clips, as close as the
    // body lets them.
    if let Some(a) = plan.arms.first() {
        let [s, e, h] = a.map(|j| bones[j].at);
        let dir = (e - s).normalize_or_zero();
        if dir.x.abs() > 0.42 {
            let long = s.distance(e) + e.distance(h) + 0.12 * tall;
            let mut wide = 0f32;
            let mut z = s.z - long;
            while z < s.z - 0.25 * long {
                let mut x = 0.;
                while b.inside[b.spot(Vec3::new(cx + x, s.y, z.max(ground)))] {
                    x += c;
                }
                // The other arm or a leg does not count as the trunk.
                wide = wide.max((x - (s.x - cx).abs()) / (s.z - z).max(c));
                z += c;
            }
            let r = b.depth[b.nearest(e)];
            plan.hang = (wide.atan() + (r / long).atan())
                .to_degrees()
                .clamp(6., 48.)
                + 4.;
        }
    }
    plan.leg = plan
        .legs
        .iter()
        .map(|l| bones[l.bones[0]].at.z - bones[l.bones[2]].at.z)
        .fold(f32::INFINITY, f32::min);
    let thick = plan
        .legs
        .iter()
        .map(|l| b.depth[b.nearest(bones[l.bones[1]].at)])
        .fold(f32::INFINITY, f32::min);
    let t = ((thick / plan.leg.max(1e-9) - 0.07) / 0.065).clamp(0., 1.);
    plan.heft = t * t * (3. - 2. * t);
    plan.kind = if four {
        Kind::Quadruped
    } else if !plan.wings.is_empty() {
        Kind::Bird
    } else {
        Kind::Human
    };
    if four && tip.y > yf && skull.z < hips.z {
        notes.push("the head may be at +y, import with turn=180 if so".into());
    }
    Ok(Fitted { plan, bones, notes })
}

/// Left and right that nearly match become exact mirrors.
fn even(bones: &mut [Bone], cx: f32, near: f32) {
    for i in 0..bones.len() {
        let Some(stem) = bones[i].name.strip_suffix("_L") else {
            continue;
        };
        let twin = format!("{stem}_R");
        let Some(j) = bones.iter().position(|b| b.name == twin) else {
            continue;
        };
        let mid = |a: Vec3, b: Vec3| {
            let m = mirror(b, cx);
            (a.distance(m) < near).then(|| (a + m) * 0.5)
        };
        if let Some(p) = mid(bones[i].at, bones[j].at) {
            bones[i].at = p;
            bones[j].at = mirror(p, cx);
        }
        if let (Some(a), Some(b)) = (bones[i].tip, bones[j].tip)
            && let Some(p) = mid(a, b)
        {
            bones[i].tip = Some(p);
            bones[j].tip = Some(mirror(p, cx));
        }
    }
}

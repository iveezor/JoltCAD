//! Editable section planes. Matching is done between labeled landmarks,
//! keeping every original break and inserting only missing support points.
use super::*;

#[derive(Clone, Debug)]
struct Corner {
    source: usize,
    uv: Vec2,
    label: Option<String>,
}
#[derive(Clone, Debug)]
pub(super) struct Section {
    origin: Vec3,
    x: Vec3,
    y: Vec3,
    loops: Vec<Vec<Corner>>,
}
fn local_uv(s: &str) -> Res<Vec2> {
    let (x, y) = s
        .split_once(',')
        .ok_or("expected x,y in the section frame")?;
    Ok(Vec2::new(scalar(x)?, scalar(y)?))
}
fn inside(p: Vec2, r: &[Corner]) -> bool {
    point_in_edges(p, (0..r.len()).map(|i| (r[i].uv, r[(i + 1) % r.len()].uv)))
}
impl Section {
    fn parse(args: &[&str]) -> Res<Self> {
        let (fields, o) = options(args)?;
        o.check(&["origin", "normal", "axis"])?;
        if !(3..=512).contains(&fields.len()) {
            return Err("section needs 3..512 fields".into());
        }
        let mut labels = BTreeSet::new();
        let mut loops = vec![Vec::<Corner>::new()];
        let mut raw = vec![];
        let world = fields[0].split(':').next().unwrap().matches(',').count() == 2;
        for token in fields {
            if *token == "/" {
                if loops.len() >= 16 {
                    return Err("at most 15 holes".into());
                }
                loops.push(vec![]);
                continue;
            }
            let (v, label) = match token.split_once(':') {
                None => (*token, None),
                Some((v, label)) => {
                    id(label)?;
                    if !labels.insert(label) {
                        return Err(format!("duplicate landmark {label}"));
                    }
                    (v, Some(label.to_owned()))
                }
            };
            let uv = if world {
                raw.push(point(v)?);
                Vec2::ZERO
            } else {
                local_uv(v)?
            };
            let ring = loops.last_mut().unwrap();
            ring.push(Corner {
                source: ring.len(),
                uv,
                label,
            });
        }
        if loops.iter().any(|r| r.len() < 3) {
            return Err("each section contour needs three corners".into());
        }
        let (origin, x, y) = if world {
            if !o.is_empty() {
                return Err("use XYZ points or a local frame, not both".into());
            }
            let n = ring_normal(&raw[..loops[0].len()])?;
            let x = project_axis(raw[1] - raw[0], n)?;
            let y = n.cross(x);
            let size = raw.iter().map(|p| p.distance(raw[0])).fold(0_f32, f32::max);
            for (p, c) in raw.iter().zip(loops.iter_mut().flatten()) {
                let d = *p - raw[0];
                if d.dot(n).abs() > size * 2e-5 {
                    return Err("section is not planar".into());
                }
                c.uv = Vec2::new(d.dot(x), d.dot(y));
            }
            (raw[0], x, y)
        } else {
            let n = o
                .vector("normal", Vec3::Z)?
                .try_normalize()
                .ok_or("zero section normal")?;
            let x = project_axis(
                o.vector("axis", if n.x.abs() > 0.95 { Vec3::Y } else { Vec3::X })?,
                n,
            )?;
            (o.vector("origin", Vec3::ZERO)?, x, n.cross(x))
        };
        let mut result = Self {
            origin,
            x,
            y,
            loops,
        };
        result.validate()?;
        Ok(result)
    }
    fn validate(&mut self) -> Res<()> {
        let mut uv = vec![];
        let mut edges = vec![];
        for (i, ring) in self.loops.iter_mut().enumerate() {
            let area: f64 = (0..ring.len())
                .map(|j| {
                    ring[j]
                        .uv
                        .as_dvec2()
                        .perp_dot(ring[(j + 1) % ring.len()].uv.as_dvec2())
                })
                .sum();
            if area == 0. {
                return Err("section has zero area".into());
            }
            if (area > 0.) != (i == 0) {
                ring[1..].reverse();
            }
            let base = uv.len();
            for (j, p) in ring.iter().enumerate() {
                edges.push([base + j, base + (j + 1) % ring.len()]);
                uv.push(p.uv);
            }
        }
        triangulate(&uv, &edges, &[])?;
        for i in 1..self.loops.len() {
            let p = self.loops[i][0].uv;
            if !inside(p, &self.loops[0])
                || (1..self.loops.len()).any(|j| i != j && inside(p, &self.loops[j]))
            {
                return Err("section holes must be inside the outline and disjoint".into());
            }
        }
        Ok(())
    }
    fn world(&self, p: Vec2) -> Vec3 {
        self.origin + self.x * p.x + self.y * p.y
    }
    fn center(&self) -> Vec3 {
        // Polygon area centroid is invariant to extra collinear supports.
        let r = &self.loops[0];
        let origin = r[0].uv.as_dvec2();
        let mut moment = glam::DVec2::ZERO;
        let mut mass = 0.;
        for pair in r[1..].windows(2) {
            let a = pair[0].uv.as_dvec2() - origin;
            let b = pair[1].uv.as_dvec2() - origin;
            let area = a.perp_dot(b);
            mass += area;
            moment += (a + b) * area;
        }
        self.world((origin + moment / (3. * mass)).as_vec2())
    }
    fn normal(&self) -> Vec3 {
        self.x.cross(self.y)
    }
}
pub(super) fn section<'a>(s: &'a Scene, k: &str) -> Res<&'a Section> {
    lookup(&s.paths.sections, k, "section")
}
pub(super) fn change(s: &mut Scene, fields: &[&str]) -> Res<()> {
    let [op, k, rest @ ..] = fields else {
        return Err("missing section id".into());
    };
    let result = if *op == "section3d" {
        fresh_source(s, k)?;
        Section::parse(rest)?
    } else {
        let [contour, i, p] = rest else {
            return Err("sectionpt id loop_index point_index x,y".into());
        };
        let mut result = section(s, k)?.clone();
        let n = integer(contour, 0, result.loops.len() - 1)?;
        let i = integer(i, 0, result.loops[n].len() - 1)?;
        result.loops[n]
            .iter_mut()
            .find(|c| c.source == i)
            .ok_or("missing source point")?
            .uv = local_uv(p)?;
        result.validate()?;
        result
    };
    let state = Arc::make_mut(&mut s.paths);
    if *op == "section3d" {
        state.section_points += result.loops.iter().map(Vec::len).sum::<usize>();
        if state.section_points > 65536 {
            return Err("section point limit".into());
        }
    }
    state.sections.insert(k.to_string(), Arc::new(result));
    Ok(())
}
pub(super) fn info(s: &Scene, k: &str, rest: &[&str]) -> Res<String> {
    let r = section(s, k)?;
    if let ["point", contour, i] = rest {
        let n = integer(contour, 0, r.loops.len() - 1)?;
        let i = integer(i, 0, r.loops[n].len() - 1)?;
        let c = r.loops[n]
            .iter()
            .find(|c| c.source == i)
            .ok_or("missing source point")?;
        return Ok(format!(
            "{k} contour={n} point={i} label={} xy={:?} xyz={:?}",
            c.label.as_deref().unwrap_or("-"),
            c.uv.to_array(),
            r.world(c.uv).to_array()
        ));
    }
    if !rest.is_empty() {
        return Err("sectioninfo id [point contour index]".into());
    }
    let labels = r
        .loops
        .iter()
        .flat_map(|ring| {
            let mut authored = ring.iter().collect::<Vec<_>>();
            authored.sort_unstable_by_key(|c| c.source);
            authored
        })
        .filter_map(|p| p.label.as_deref())
        .collect::<Vec<_>>()
        .join(",");
    Ok(format!(
        "{k} contours={} points={:?} origin={:?} normal={:?} axis={:?} landmarks={labels}",
        r.loops.len(),
        r.loops.iter().map(Vec::len).collect::<Vec<_>>(),
        r.origin.to_array(),
        r.normal().to_array(),
        r.x.to_array()
    ))
}

pub(super) struct Matched {
    pub rows: Vec<Vec<Vec2>>,
    pub labels: BTreeMap<String, usize>,
}
/// Align cyclic origins before unioning the breakpoints between labels.
pub(super) fn matched(sections: &[&Section], l: usize, reverse: &[bool]) -> Res<Matched> {
    let mut rings = vec![];
    let mut labels = None;
    let mut first_dir = Vec2::ZERO;
    for (i, s) in sections.iter().enumerate() {
        let mut r = s.loops[l].clone();
        if reverse[i] {
            r[1..].reverse();
        }
        if let Some((index, _)) = r
            .iter()
            .enumerate()
            .filter_map(|(i, p)| p.label.as_deref().map(|k| (i, k)))
            .min_by_key(|p| p.1)
        {
            r.rotate_left(index);
        } else {
            let c = r.iter().map(|p| p.uv).sum::<Vec2>() / r.len() as f32;
            if i == 0 {
                first_dir = (r[0].uv - c).normalize_or_zero();
            } else {
                let dir = |c0: &Corner| (c0.uv - c).normalize_or_zero().dot(first_dir);
                let best = (0..r.len())
                    .max_by(|&a, &b| dir(&r[a]).total_cmp(&dir(&r[b])))
                    .unwrap();
                r.rotate_left(best);
            }
        }
        let signature = r.iter().filter_map(|p| p.label.clone()).collect::<Vec<_>>();
        if labels.as_ref().is_some_and(|old| *old != signature) {
            return Err("mismatched or reversed landmark order across sections".into());
        }
        labels = Some(signature);
        rings.push(r);
    }
    let labels = labels.unwrap();
    let marks = rings
        .iter()
        .map(|r| {
            let mut indices = r
                .iter()
                .enumerate()
                .filter_map(|(i, c)| c.label.as_ref().map(|_| i))
                .collect::<Vec<_>>();
            if indices.is_empty() {
                indices.push(0);
            }
            indices.push(r.len());
            indices
        })
        .collect::<Vec<_>>();
    let mut result = Matched {
        rows: vec![vec![]; sections.len()],
        labels: BTreeMap::new(),
    };
    for interval in 0..marks[0].len() - 1 {
        if let Some(label) = labels.get(interval) {
            result.labels.insert(label.clone(), result.rows[0].len());
        }
        let mut starts = vec![];
        let mut distances = vec![];
        let mut merged = vec![];
        for (r, idx) in rings.iter().zip(&marks) {
            let (a, b) = (idx[interval], idx[interval + 1]);
            starts.push(a);
            let mut dist = vec![0.];
            let mut length = 0.;
            for j in a..b {
                length += r[j]
                    .uv
                    .as_dvec2()
                    .distance(r[(j + 1) % r.len()].uv.as_dvec2());
                dist.push(length);
            }
            for x in &mut dist {
                *x /= length;
            }
            merged.extend_from_slice(&dist[..dist.len() - 1]);
            distances.push(dist);
        }
        let exact = distances.iter().all(|d| d.len() == distances[0].len());
        merged.sort_by(f64::total_cmp);
        merged.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        // Drop entries within dedup tolerance of the interval end so they cannot
        // snap onto the next landmark vertex.
        merged.retain(|&t| 1. - t >= 1e-6);
        let n = if exact {
            distances[0].len() - 1
        } else {
            merged.len()
        };
        if result.rows[0].len() + n > 2048 {
            return Err("over 2048 matched columns, add landmarks".into());
        }
        for i in 0..sections.len() {
            let r = &rings[i];
            let p = |j: usize| r[(starts[i] + j) % r.len()].uv;
            if exact {
                result.rows[i].extend((0..n).map(p));
                continue;
            }
            let d = &distances[i];
            for &t in &merged {
                let (a, b, u) = bracket_by(d, t, |&x| x);
                // Snap tolerance < 0.5 * dedup tolerance guarantees at most one
                // merged entry can snap to any corner.
                let v = if (t - d[a]).abs() < 4e-7 {
                    p(a)
                } else if (t - d[b]).abs() < 4e-7 {
                    p(b)
                } else {
                    p(a).lerp(p(b), u as f32)
                };
                result.rows[i].push(v);
            }
        }
    }
    Ok(result)
}
pub(super) fn profile(sections: &[&Section]) -> Res<Matched> {
    if sections.iter().any(|s| s.loops.len() != 1) {
        return Err("rail profiles need one contour; use skinloft for holes".into());
    }
    matched(sections, 0, &vec![false; sections.len()])
}

pub(super) fn loft(s: &Scene, spec: &Spec, q: Quality, inputs: &mut Inputs) -> Res<Built> {
    spec.check(&["guide", "rails", "start", "end", "tension", "steps"])?;
    let o = &spec.opts;
    if !(2..=64).contains(&spec.args.len()) {
        return Err("skinloft needs 2..64 section IDs".into());
    }
    let sections = spec
        .args
        .iter()
        .map(|k| inputs.section(s, k))
        .collect::<Res<Vec<_>>>()?;
    let n = sections.len();
    let contours = sections[0].loops.len();
    if sections.iter().any(|r| r.loops.len() != contours) {
        return Err("all sections need matching hole counts".into());
    }
    let guide = o.get("guide").map(|k| inputs.curve(s, k)).transpose()?;
    let tension = o.number("tension", 1., 0., 2.)?;
    let start = o
        .get("start")
        .map(|v| {
            point(v)?
                .try_normalize()
                .ok_or_else(|| String::from("zero start tangent"))
        })
        .transpose()?;
    let end = o
        .get("end")
        .map(|v| {
            point(v)?
                .try_normalize()
                .ok_or_else(|| String::from("zero end tangent"))
        })
        .transpose()?;
    let steps = o.count("steps", 1, 1, 128)?;
    let centers = sections.iter().map(|r| r.center()).collect::<Vec<_>>();
    let mut stops = vec![0.];
    let mut length = 0_f64;
    for w in centers.windows(2) {
        let d = w[0].as_dvec3().distance(w[1].as_dvec3());
        if d < 1e-7 {
            return Err("coincident loft stations".into());
        }
        length += d;
        stops.push(length);
    }
    for t in &mut stops {
        *t /= length;
    }
    let mut reverse = vec![];
    for i in 0..n {
        let dir = (centers[(i + 1).min(n - 1)] - centers[i.saturating_sub(1)]).normalize_or_zero();
        let dot = dir.dot(sections[i].normal());
        if dot.abs() < 1e-4 {
            return Err(format!(
                "section {} lies along the loft, rotate its plane",
                spec.args[i]
            ));
        }
        reverse.push(dot < 0.);
    }
    let mut all = vec![Vec::<Vec3>::new(); n];
    let mut bounds = vec![0];
    let mut rails = vec![];
    for l in 0..contours {
        let m = matched(&sections, l, &reverse)?;
        if l == 0
            && let Some(v) = o.get("rails")
        {
            for token in v.split(',') {
                let (label, k) = token.split_once(':').ok_or("rails=landmark:path,...")?;
                let j = *m
                    .labels
                    .get(label)
                    .ok_or_else(|| format!("unknown outer landmark {label:.64}"))?;
                if rails.len() >= 16 || rails.iter().any(|(i, _)| *i == j) {
                    return Err("expected at most 16 unique support rails".into());
                }
                rails.push((j, inputs.curve(s, k)?));
            }
            rails.sort_by_key(|x| x.0);
        }
        for (i, row) in m.rows.iter().enumerate() {
            all[i].extend(row.iter().map(|&p| sections[i].world(p)));
        }
        bounds.push(all[0].len());
    }
    let columns = all[0].len();
    if columns * n > MAX_FACES / 2 {
        return Err("too many input sections and columns".into());
    }
    let rail_weights = (0..bounds[1])
        .map(|j| {
            if rails.len() <= 1 {
                return (0, 0, 0.);
            }
            let b = rails.partition_point(|&(i, _)| i <= j) % rails.len();
            let a = (b + rails.len() - 1) % rails.len();
            let width = (rails[b].0 + bounds[1] - rails[a].0) % bounds[1];
            let d = (j + bounds[1] - rails[a].0) % bounds[1];
            (a, b, d as f32 / width.max(1) as f32)
        })
        .collect::<Vec<_>>();
    // Hoist fixed guide/rail station endpoints outside the adaptive probe loop.
    let guide_stops = guide.map(|g| stops.iter().map(|&s| g.at(s)).collect::<Vec<_>>());
    let rail_stops: Vec<Vec<Vec3>> = rails
        .iter()
        .map(|(_, g)| stops.iter().map(|&s| g.at(s)).collect())
        .collect();
    let eval = |t: f64| -> Res<Vec<Vec3>> {
        let (a, b, f64_u) = bracket_by(&stops, t, |&x| x);
        let dt = stops[b] - stops[a];
        let f = f64_u as f32;
        if f == 0. {
            return Ok(all[a].clone());
        }
        if f == 1. {
            return Ok(all[b].clone());
        }
        // Guides supply residual curvature relative to their chord. The
        // authored section coordinates remain interpolation constraints.
        // Fade the residual to zero derivative at constrained ends.
        let fade = (if a == 0 && start.is_some() {
            f * (2. - f)
        } else {
            1.
        }) * (if b == n - 1 && end.is_some() {
            1. - f * f
        } else {
            1.
        });
        let offset = match (guide, guide_stops.as_deref()) {
            (Some(g), Some(gs)) => (g.at(t) - gs[a].lerp(gs[b], f)) * fade,
            _ => Vec3::ZERO,
        };
        let corrections: Vec<Vec3> = rails
            .iter()
            .zip(&rail_stops)
            .map(|((_, g), rs)| (g.at(t) - rs[a].lerp(rs[b], f)) * fade)
            .collect();
        // Carry inner hole contours with the mean rail correction so hollow
        // lofts follow curved rails instead of shearing through the outer wall.
        let hole_correction = if corrections.is_empty() {
            Vec3::ZERO
        } else {
            corrections.iter().copied().sum::<Vec3>() / corrections.len() as f32
        };
        let tangent = |i: usize, j: usize| {
            if i == 0
                && let Some(dir) = start
            {
                return dir * (length * dt) as f32;
            }
            if i == n - 1
                && let Some(dir) = end
            {
                return dir * (length * dt) as f32;
            }
            let (prev, next) = (i.saturating_sub(1), (i + 1).min(n - 1));
            (all[next][j] - all[prev][j]) * (dt / (stops[next] - stops[prev])) as f32
        };
        let h = f * f * (3. - 2. * f);
        let mut row = Vec::with_capacity(columns);
        for j in 0..columns {
            let (p, r) = (all[a][j], all[b][j]);
            let chord = r - p;
            let incoming = if a == 0 && start.is_some() {
                tangent(a, j)
            } else {
                chord.lerp(tangent(a, j), tension)
            };
            let outgoing = if b == n - 1 && end.is_some() {
                tangent(b, j)
            } else {
                chord.lerp(tangent(b, j), tension)
            };
            let mut pt = p.lerp(r, h) + incoming * (f * (1. - f).powi(2))
                - outgoing * (f * f * (1. - f))
                + offset;
            if !corrections.is_empty() {
                pt += if j < bounds[1] {
                    let (u, v, w) = rail_weights[j];
                    corrections[u].lerp(corrections[v], w)
                } else {
                    hole_correction
                };
            }
            row.push(pt);
        }
        Ok(row)
    };
    let mut initial = stops.clone();
    for pair in stops.windows(2) {
        for j in 1..steps {
            initial.push(pair[0] + (pair[1] - pair[0]) * j as f64 / steps as f64);
        }
    }
    for g in guide.into_iter().chain(rails.iter().map(|(_, g)| *g)) {
        initial.extend_from_slice(&g.stops);
    }
    let (samples, evaluated) = adaptive_eval(initial, q, eval)?;
    if columns * samples.len() > MAX_FACES / 2 {
        return Err("adaptive loft exceeds triangle budget".into());
    }
    let mut build = Builder::new(spec.repeat()?);
    for (i, sign) in [(0, -1.), (n - 1, 1.)] {
        let rings = bounds
            .windows(2)
            .map(|w| &all[i][w[0]..w[1]])
            .collect::<Vec<_>>();
        build.cap(&rings, ring_normal(rings[0])? * sign, 0)?;
    }
    let mut previous: Option<Vec<Ring>> = None;
    let mut prev_center = None;
    let mut dist = 0.;
    for pts in &evaluated {
        let center = pts[..bounds[1]].iter().copied().sum::<Vec3>() / bounds[1] as f32;
        if let Some(p) = prev_center {
            dist += center.distance(p);
        }
        prev_center = Some(center);
        let rows = bounds
            .windows(2)
            .map(|w| Ring::new(pts[w[0]..w[1]].to_vec(), dist))
            .collect::<Vec<_>>();
        if let Some(last) = previous {
            for (i, (a, b)) in last.iter().zip(&rows).enumerate() {
                if ring_normal(&a.p)?.dot(ring_normal(&b.p)?) < 0. {
                    return Err(format!("loft flips contour {i}, add a section"));
                }
                build.band(a, b, &[0])?;
            }
        }
        previous = Some(rows);
    }
    let mut out = build.finish(spec.crease(40.)?)?;
    out.report = format!(
        "sections={n} columns={columns} holes={} stations={} rails={} length_m={dist:.8}",
        contours - 1,
        samples.len(),
        rails.len()
    );
    Ok(out)
}

impl Section {
    pub(super) fn contours(&self) -> Vec<Vec<Vec3>> {
        self.loops
            .iter()
            .map(|r| r.iter().map(|p| self.world(p.uv)).collect())
            .collect()
    }
    pub(super) fn panel(&self) -> Res<Vec<[Vec3; 3]>> {
        let mut uv = vec![];
        let mut edges = vec![];
        for ring in &self.loops {
            let start = uv.len();
            for (i, c) in ring.iter().enumerate() {
                uv.push(c.uv);
                edges.push([start + i, start + (i + 1) % ring.len()]);
            }
        }
        Ok(triangulate(&uv, &edges, &[])?
            .iter()
            .map(|f| f.map(|i| self.world(uv[i])))
            .collect())
    }
}

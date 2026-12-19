use super::*;
use crate::surface::key;

fn weight_of(w: &Weights, joint: u8) -> f32 {
    w.ids
        .iter()
        .zip(w.values)
        .find_map(|(&id, v)| (v > 0. && id == joint).then_some(v))
        .unwrap_or(0.)
}
fn weights_agree(a: &Weights, b: &Weights) -> bool {
    let check = |u: &Weights, v: &Weights| {
        u.ids
            .iter()
            .zip(u.values)
            .all(|(&id, val)| val == 0. || (weight_of(v, id) - val).abs() <= 1e-5)
    };
    check(a, b) && check(b, a)
}

impl Rig {
    pub(crate) fn surface_weights(&self, id: &str, d: &Draw) -> Option<Vec<([u8; 4], [f32; 4])>> {
        match self.bindings.get(id)? {
            Binding::Rigid(j) => Some(vec![
                ([*j as u8, 0, 0, 0], [1., 0., 0., 0.]);
                d.mesh.positions.len()
            ]),
            b @ Binding::Smooth { .. } => {
                Some(self.paint(d, b).iter().map(|w| (w.ids, w.values)).collect())
            }
        }
    }
    pub(crate) fn set_surface_weights(
        &mut self,
        id: &str,
        d: &Draw,
        weights: &[([u8; 4], [f32; 4])],
    ) -> Res<()> {
        if weights.is_empty() || weights.len() != d.mesh.positions.len() {
            return Err("expected one nonempty skin assignment per vertex".into());
        }
        let mut pins = BTreeMap::<[u32; 3], Weights>::new();
        let mut joints = BTreeSet::new();
        for (&p, &(ids, values)) in d.mesh.positions.iter().zip(weights) {
            if !Vec3::from(p).is_finite() {
                return Err("invalid skin point".into());
            }
            let mut pairs = [(0u8, 0f64); 4];
            let mut len = 0;
            for (id, v) in ids.into_iter().zip(values) {
                if !v.is_finite() || v < 0. {
                    return Err("invalid weight, use finite nonnegative values".into());
                }
                if v == 0. {
                    continue;
                }
                if id == 0 || self.joints.get(id as usize).is_none_or(|j| j.control) {
                    return Err("unknown or non-deforming joint in skin assignment".into());
                }
                if let Some(slot) = pairs[..len].iter_mut().find(|x| x.0 == id) {
                    slot.1 += v as f64;
                } else {
                    pairs[len] = (id, v as f64);
                    len += 1;
                }
                joints.insert(id as usize);
            }
            let w = Weights::from_pairs(&mut pairs[..len], true, "zero total weight")?;
            if let Some(prev) = pins.insert(key(p), w)
                && !weights_agree(&prev, &w)
            {
                return Err(format!("conflicting split skin weights on {id} at {p:?}"));
            }
        }
        let b = if joints.len() == 1 && !self.kin.deforms.contains_key(id) {
            Binding::Rigid(*joints.first().unwrap())
        } else {
            Binding::Smooth {
                radius: 1.,
                joints: joints.into_iter().collect::<Vec<_>>().into(),
                cache: Arc::default(),
                pins: Arc::new(pins),
            }
        };
        self.bindings.insert(id.to_owned(), b);
        Ok(())
    }
}
impl Weights {
    pub(in crate::rig) fn validate(&self, joints: &[Joint]) -> Res<f32> {
        let mut sum = 0.;
        let mut end = false;
        for (i, (&id, &v)) in self.ids.iter().zip(&self.values).enumerate() {
            if !v.is_finite() || v < 0. || id as usize >= joints.len() {
                return Err("invalid weight or missing joint".into());
            }
            if v > 0. {
                if end || id == 0 || joints[id as usize].control || self.ids[..i].contains(&id) {
                    return Err("invalid, repeated or non-deforming joint in skin".into());
                }
                sum += v;
            } else {
                end = true
            }
        }
        let err = (sum - 1.).abs();
        if err > 1e-5 {
            return Err("skin weights must sum to one".into());
        }
        Ok(err)
    }
}
impl Rig {
    pub(crate) fn skin_check(&self, items: &Items) -> Res<String> {
        let mut vertices = 0;
        let mut max_error = 0f32;
        let mut controls = BTreeSet::new();
        for (id, d) in items {
            let Some(b) = self.bindings.get(id) else {
                return Err(format!("{id} is unbound"));
            };
            let mesh = world_mesh(d)?;
            check_rest_faces(&mesh.indices, &mesh.positions).map_err(|e| format!("{id}: {e}"))?;
            vertices += mesh.positions.len();
            match b {
                Binding::Rigid(j) => {
                    controls.insert(*j);
                }
                Binding::Smooth { .. } => {
                    for (i, w) in self.paint(d, b).iter().enumerate() {
                        max_error = max_error.max(
                            w.validate(&self.joints)
                                .map_err(|e| format!("{id} vertex {i}: {e}"))?,
                        );
                        for (&j, &v) in w.ids.iter().zip(&w.values) {
                            if v > 0. {
                                controls.insert(j as usize);
                            }
                        }
                    }
                }
            }
        }
        let names = controls
            .into_iter()
            .map(|j| self.joints[j].name.as_str())
            .collect::<Vec<_>>()
            .join(",");
        Ok(format!(
            "objects={} vertices={vertices} max_sum_error={max_error:.8} influences={names}",
            items.len()
        ))
    }
}

use crate::region::Region;
use std::collections::{BinaryHeap, HashMap};

type Position = [u32; 3];
type Regions = BTreeMap<String, Region>;

/// Weld only geometric seam copies. Distances and brush radii are in world
/// meters, pins remain in the source mesh's local coordinates.
struct Graph {
    points: Vec<Vec3>,
    positions: Vec<Position>,
    first: Vec<usize>,
    corner: Vec<usize>,
    neighbors: Vec<Vec<usize>>,
}
impl Graph {
    fn welded(d: &Draw) -> Res<Self> {
        if d.mesh.positions.len() > 1_000_000 {
            return Err("weight editing supports up to one million render corners".into());
        }
        let mut map = HashMap::new();
        let mut points = vec![];
        let mut positions = vec![];
        let mut first = vec![];
        let mut corner = Vec::with_capacity(d.mesh.positions.len());
        for (i, &p) in d.mesh.positions.iter().enumerate() {
            let k = key(p);
            corner.push(*map.entry(k).or_insert_with(|| {
                first.push(i);
                positions.push(k);
                points.push(d.matrix.transform_point3(p.into()));
                points.len() - 1
            }));
        }
        Ok(Self {
            points,
            positions,
            first,
            corner,
            neighbors: Vec::new(),
        })
    }
    fn with_neighbors(d: &Draw) -> Res<Self> {
        let mut g = Self::welded(d)?;
        let mut neighbors = vec![vec![]; g.points.len()];
        for face in d.mesh.indices.as_chunks::<3>().0 {
            for i in 0..3 {
                let (a, b) = (
                    g.corner[face[i] as usize],
                    g.corner[face[(i + 1) % 3] as usize],
                );
                if a != b {
                    neighbors[a].push(b);
                    neighbors[b].push(a)
                }
            }
        }
        for n in &mut neighbors {
            n.sort_unstable();
            n.dedup();
        }
        g.neighbors = neighbors;
        Ok(g)
    }
    fn mask(&self, id: &str, regions: &Regions, name: &str) -> Res<Vec<bool>> {
        let region = regions
            .get(name)
            .filter(|r| r.object == id)
            .ok_or_else(|| format!("expected region of {id}, got {name:.60}"))?;
        let mut mask = vec![false; self.points.len()];
        for &i in region.corners.iter() {
            mask[*self.corner.get(i).ok_or("stale region")?] = true;
        }
        Ok(mask)
    }
    fn distances(&self, source: &[bool], barrier: &[bool], work: &mut usize) -> Res<Vec<f64>> {
        let mut best = vec![f64::INFINITY; self.points.len()];
        // All distances are nonnegative. Ordered IEEE bits give a stable
        // priority including point index without a float ordering dependency.
        let mut heap = BinaryHeap::new();
        for (i, &seed) in source.iter().enumerate() {
            if seed && !barrier[i] {
                best[i] = 0.;
                heap.push(std::cmp::Reverse((0u64, i)))
            }
        }
        if heap.is_empty() {
            return Err("all geodesic seeds lie on a barrier".into());
        }
        while let Some(std::cmp::Reverse((bits, i))) = heap.pop() {
            let d = f64::from_bits(bits);
            if d > best[i] {
                continue;
            }
            spend(work, self.neighbors[i].len() + 1)?;
            for &j in &self.neighbors[i] {
                if barrier[j] {
                    continue;
                }
                let candidate = d + self.points[i]
                    .as_dvec3()
                    .distance(self.points[j].as_dvec3());
                if candidate < best[j] {
                    best[j] = candidate;
                    heap.push(std::cmp::Reverse((candidate.to_bits(), j)))
                }
            }
        }
        Ok(best)
    }
}
struct WeightAccum {
    inline: [(u8, f64); 16],
    len: usize,
    overflow: Vec<(u8, f64)>,
}
impl WeightAccum {
    fn new() -> Self {
        Self {
            inline: [(0, 0.); 16],
            len: 0,
            overflow: Vec::new(),
        }
    }
    fn clear(&mut self) {
        self.len = 0;
        self.overflow.clear();
    }
    fn add(&mut self, id: u8, weight: f64) {
        if weight == 0. {
            return;
        }
        if self.overflow.is_empty() {
            for entry in &mut self.inline[..self.len] {
                if entry.0 == id {
                    entry.1 += weight;
                    return;
                }
            }
            if self.len < 16 {
                self.inline[self.len] = (id, weight);
                self.len += 1;
                return;
            }
            self.overflow.extend_from_slice(&self.inline);
        }
        if let Some(entry) = self.overflow.iter_mut().find(|e| e.0 == id) {
            entry.1 += weight;
        } else {
            self.overflow.push((id, weight));
        }
    }
    fn add_weights(&mut self, w: Weights, scale: f64) {
        if scale == 0. {
            return;
        }
        for (id, value) in w.ids.into_iter().zip(w.values) {
            if value > 0. {
                self.add(id, value as f64 * scale);
            }
        }
    }
    fn scale_joint(&mut self, id: u8, factor: f64) {
        let slice = self.as_mut_slice();
        if let Some(entry) = slice.iter_mut().find(|e| e.0 == id) {
            entry.1 *= factor;
        }
    }
    fn as_mut_slice(&mut self) -> &mut [(u8, f64)] {
        if self.overflow.is_empty() {
            &mut self.inline[..self.len]
        } else {
            &mut self.overflow
        }
    }
    fn finish(&mut self) -> Res<Weights> {
        Weights::from_pairs(
            self.as_mut_slice(),
            false,
            "editing removed every influence on a point",
        )
    }
}
fn normalized(w: Weights, cutoff: f64) -> Res<Weights> {
    let mut pairs = [(0u8, 0f64); 4];
    let mut len = 0;
    for (id, value) in w.ids.into_iter().zip(w.values) {
        if value <= 0. {
            continue;
        }
        if let Some(slot) = pairs[..len].iter_mut().find(|e| e.0 == id) {
            slot.1 += value as f64;
        } else {
            pairs[len] = (id, value as f64);
            len += 1;
        }
    }
    for entry in &mut pairs[..len] {
        if entry.1 < cutoff {
            entry.1 = 0.;
        }
    }
    Weights::from_pairs(
        &mut pairs[..len],
        false,
        "editing removed every influence on a point",
    )
}
fn split_options<'a>(args: &'a [&'a str], names: &[&str]) -> (&'a [&'a str], &'a [&'a str]) {
    let n = args
        .iter()
        .position(|v| v.split_once('=').is_some_and(|(k, _)| names.contains(&k)))
        .unwrap_or(args.len());
    args.split_at(n)
}

impl Rig {
    pub(crate) fn edit_weights(
        &mut self,
        id: &str,
        d: &Draw,
        regions: &Regions,
        op: &str,
        args: &[&str],
    ) -> Res<()> {
        let Some(binding @ Binding::Smooth { .. }) = self.bindings.get(id) else {
            return Err("skin the object before editing its weights".into());
        };
        let (params, opts) = split_options(args, &["mask", "barrier"]);
        let needs_neighbors =
            op == "geoskin" || (op == "weightedit" && params.first() == Some(&"smooth"));
        let g = if needs_neighbors {
            Graph::with_neighbors(d)?
        } else {
            Graph::welded(d)?
        };
        let n = g.points.len();
        let all = self.paint(d, binding);
        let mut values: Vec<Weights> = g.first.iter().map(|&i| all[i]).collect();
        let mut mask = vec![true; n];
        let mut barrier = vec![false; n];
        let mut seen = BTreeSet::new();
        for arg in opts {
            match option(arg, &mut seen, &["barrier"])? {
                ("mask", r) => mask = g.mask(id, regions, r)?,
                ("barrier", r) if needs_neighbors => {
                    let b = g.mask(id, regions, r)?;
                    for i in 0..n {
                        barrier[i] |= b[i];
                    }
                }
                _ => {
                    return Err(
                        "expected mask=region and optional geodesic or smooth barrier=region"
                            .into(),
                    );
                }
            }
        }
        for i in 0..n {
            mask[i] &= !barrier[i];
        }
        match (op, params) {
            ("geoskin", [radius, seeds @ ..]) if !seeds.is_empty() && seeds.len() <= 255 => {
                let sigma = positive(radius)?;
                if sigma < 1e-6 || n.saturating_mul(seeds.len()) > 8_000_000 {
                    return Err("geoskin radius >=1e-6 and at most 8M point-source pairs".into());
                }
                let mut ids = vec![];
                let mut work = 64_000_000;
                let mut distances = vec![];
                for pair in seeds {
                    let (joint, region) =
                        pair.split_once('=').ok_or("expected joint=region seeds")?;
                    let j = self.deform_joint(joint)? as u8;
                    if ids.contains(&j) {
                        return Err("use distinct geodesic joint seeds".into());
                    }
                    ids.push(j);
                    let seed = g.mask(id, regions, region)?;
                    distances.push(g.distances(&seed, &barrier, &mut work)?);
                }
                let mut blend = Vec::with_capacity(ids.len());
                for i in 0..n {
                    if !mask[i] {
                        continue;
                    }
                    let best = distances.iter().map(|x| x[i]).fold(f64::INFINITY, f64::min);
                    if !best.is_finite() {
                        return Err(format!(
                            "unseeded component at vertex {}, add a seed or mask",
                            g.first[i]
                        ));
                    }
                    blend.clear();
                    for (&j, d) in ids.iter().zip(&distances) {
                        if !d[i].is_finite() || (best == 0. && d[i] != 0.) {
                            continue;
                        }
                        blend.push((
                            j,
                            ((best * best - d[i] * d[i]) / (2. * sigma * sigma)).exp(),
                        ));
                    }
                    values[i] = Weights::from_pairs(
                        &mut blend,
                        false,
                        "editing removed every influence on a point",
                    )?;
                }
            }
            ("weightedit", ["normalize"]) | ("weightedit", ["prune", _]) => {
                let eps = if params.len() == 2 {
                    real(params[1])?
                } else {
                    0.
                };
                if !(0.0..=1.).contains(&eps) {
                    return Err("prune threshold 0..1".into());
                }
                for i in 0..n {
                    if mask[i] {
                        values[i] = normalized(values[i], eps)?
                    }
                }
            }
            ("weightedit", ["smooth", passes, strength]) => {
                let steps = count(passes, 1, 128)?;
                let alpha = real(strength)?;
                if !(0.0..=1.).contains(&alpha) || steps * n > 8_000_000 {
                    return Err("smoothing amount 0..1 and at most 8M updates".into());
                }
                let mut before = vec![Weights::default(); n];
                let mut accum = WeightAccum::new();
                for _ in 0..steps {
                    crate::operation::checkpoint()?;
                    before.copy_from_slice(&values);
                    for i in 0..n {
                        if !mask[i] {
                            continue;
                        }
                        let len = g.neighbors[i].iter().filter(|&&j| !barrier[j]).count();
                        if len == 0 {
                            continue;
                        }
                        accum.clear();
                        accum.add_weights(before[i], 1. - alpha);
                        let share = alpha / len as f64;
                        for &j in &g.neighbors[i] {
                            if !barrier[j] {
                                accum.add_weights(before[j], share);
                            }
                        }
                        values[i] = accum.finish()?;
                    }
                }
            }
            ("weightbrush", [joint, pos, radius, strength]) => {
                let j = self.deform_joint(joint)? as u8;
                let center = vec(pos)?.as_dvec3();
                let radius = positive(radius)?;
                let strength = real(strength)?;
                if !(-1.0..=1.).contains(&strength) {
                    return Err("brush strength -1..1".into());
                }
                let mut accum = WeightAccum::new();
                for i in 0..n {
                    let u = 1. - g.points[i].as_dvec3().distance(center) / radius;
                    mask[i] &= u > 0.;
                    if !mask[i] {
                        continue;
                    }
                    let alpha = strength * smoothstep(u);
                    accum.clear();
                    accum.add_weights(values[i], 1. - alpha.max(0.));
                    if alpha >= 0. {
                        accum.add(j, alpha);
                    } else {
                        accum.scale_joint(j, 1. + alpha);
                    }
                    values[i] = accum.finish()?;
                }
            }
            _ => return Err("invalid weight operation or options".into()),
        }
        self.paint_mask(id, &g, &values, &mask)
    }
    fn paint_mask(&mut self, id: &str, g: &Graph, values: &[Weights], mask: &[bool]) -> Res<()> {
        if !mask.contains(&true) {
            return Err("weight edit selected no points".into());
        }
        let Some(Binding::Smooth { pins, cache, .. }) = self.bindings.get_mut(id) else {
            return Err("expected a smooth skin".into());
        };
        let pins = Arc::make_mut(pins);
        for (i, &include) in mask.iter().enumerate() {
            if include {
                let w = values[i];
                w.validate(&self.joints)?;
                pins.insert(g.positions[i], w);
            }
        }
        *cache = Arc::default();
        Ok(())
    }
    pub(crate) fn transfer_weights(
        &mut self,
        source: (&str, &Draw),
        target: (&str, &Draw),
        regions: &Regions,
        args: &[&str],
    ) -> Res<()> {
        let (id, d) = target;
        if !matches!(self.bindings.get(id), Some(Binding::Smooth { .. })) {
            return Err("expected a smooth skin".into());
        }
        let mut mirror = Vec3::ONE;
        let mut max = f64::INFINITY;
        let mut remap = BTreeMap::new();
        let mut seen = BTreeSet::new();
        let g = Graph::welded(d)?;
        let mut mask = vec![true; g.points.len()];
        for arg in args {
            match option(arg, &mut seen, &["map"])? {
                ("mirror", v) => mirror = reflection(v)?,
                ("limit", v) => max = positive(v)? / 1000.,
                ("mask", v) => mask = g.mask(id, regions, v)?,
                ("map", v) => {
                    let (a, b) = v.split_once(',').ok_or("expected map=source,destination")?;
                    if remap
                        .insert(self.deform_joint(a)? as u8, self.deform_joint(b)? as u8)
                        .is_some()
                    {
                        return Err("duplicate joint map".into());
                    }
                }
                _ => return Err("unknown weighttransfer option".into()),
            }
        }
        let src = self
            .surface_weights(source.0, source.1)
            .ok_or("source is unbound")?;
        let original = Graph::welded(source.1)?;
        let mut points: Vec<_> = original
            .points
            .iter()
            .enumerate()
            .map(|(i, &p)| ((p * mirror).as_dvec3(), original.first[i]))
            .collect();
        fn tree(p: &mut [(DVec3, usize)], axis: usize) {
            if p.is_empty() {
                return;
            }
            let n = p.len() / 2;
            let (a, _, b) = p.select_nth_unstable_by(n, |x, y| {
                x.0[axis].total_cmp(&y.0[axis]).then(x.1.cmp(&y.1))
            });
            tree(a, (axis + 1) % 3);
            tree(b, (axis + 1) % 3);
        }
        fn nearest(
            p: &[(DVec3, usize)],
            axis: usize,
            q: DVec3,
            best: &mut (f64, usize),
            work: &mut usize,
        ) -> Res<()> {
            if p.is_empty() {
                return Ok(());
            }
            spend(work, 1)?;
            let n = p.len() / 2;
            let (point, index) = p[n];
            let score = (point.distance_squared(q), index);
            if score < *best {
                *best = score
            }
            let delta = q[axis] - point[axis];
            let (a, b) = p.split_at(n);
            let (a, b) = if delta < 0. {
                (a, &b[1..])
            } else {
                (&b[1..], a)
            };
            nearest(a, (axis + 1) % 3, q, best, work)?;
            if delta * delta <= best.0 {
                nearest(b, (axis + 1) % 3, q, best, work)?;
            }
            Ok(())
        }
        tree(&mut points, 0);
        let mut work = 32_000_000;
        let mut values = vec![Weights::default(); g.points.len()];
        for (i, &p) in g.points.iter().enumerate() {
            if !mask[i] {
                continue;
            }
            let mut best = (f64::INFINITY, usize::MAX);
            nearest(&points, 0, p.as_dvec3(), &mut best, &mut work)?;
            if !best.0.is_finite() || best.0.sqrt() > max {
                return Err(format!(
                    "transfer distance exceeded at vertex {}",
                    g.first[i]
                ));
            }
            let (ids, ws) = src[best.1];
            values[i] = normalized(
                Weights {
                    ids: ids.map(|j| *remap.get(&j).unwrap_or(&j)),
                    values: ws,
                },
                0.,
            )?;
        }
        self.paint_mask(id, &g, &values, &mask)
    }
}

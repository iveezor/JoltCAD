//! Weights that travel through the body. A leg never pulls on the other leg
//! next to it, however close they stand.
use super::body::Body;
use super::fit::Bone;
use super::*;
use rayon::prelude::*;

/// Joint shares for every cell near the skin.
pub(super) struct Shares {
    cells: Vec<Vec<(u16, f32)>>,
}

/// Bones as lines of cells: joint, then every joint or tip it leads to.
fn lines(bones: &[Bone]) -> Vec<(usize, Vec3, Vec3)> {
    let mut out = vec![];
    for (i, b) in bones.iter().enumerate().skip(1) {
        if let Some(t) = b.tip {
            out.push((i, b.at, t));
        }
        let kids: Vec<usize> = (1..bones.len())
            .filter(|&k| bones[k].parent == i && k != i)
            .collect();
        for k in kids {
            // Side limbs hang on the trunk and do not steer it.
            let name = &bones[k].name;
            let side = name.starts_with("Ear")
                || name.starts_with("WingA")
                || name.starts_with("UpperArm")
                || name.starts_with("UpperLeg")
                || name.starts_with("FrontUpper")
                || name.starts_with("BackUpper")
                || name == "Tail1";
            if !side {
                out.push((i, b.at, bones[k].at));
            }
        }
        if out.last().is_none_or(|l| l.0 != i) {
            out.push((i, b.at, b.at));
        }
    }
    out
}

pub(super) fn shares(b: &Body, bones: &[Bone], soft: f32) -> Shares {
    let mut sources = vec![];
    let mut owner = vec![];
    let mut radius = vec![];
    for (j, p, q) in lines(bones) {
        let n = (p.distance(q) / b.cell).ceil() as usize + 1;
        for k in 0..=n {
            let i = b.nearest(p.lerp(q, k as f32 / n as f32));
            sources.push((i, 0.));
            owner.push(j as u32);
            // Thin places still reach their skin in one unit.
            radius.push(1. / b.depth[i].max(0.8 * b.cell));
        }
    }
    let (nearest, _, _) = b.flood(&sources, |_, s| radius[s as usize], |_, _| true);
    let joints: Vec<usize> = (1..bones.len()).collect();
    let fields: Vec<Vec<(u32, f32)>> = joints
        .par_iter()
        .map(|&j| {
            let (own, r): (Vec<_>, Vec<f32>) = sources
                .iter()
                .zip(&owner)
                .zip(&radius)
                .filter(|((_, o), _)| **o == j as u32)
                .map(|((s, _), r)| (*s, *r))
                .unzip();
            let (d, _, _) = b.flood(&own, |_, s| r[s as usize], |i, d| d < nearest[i] + soft);
            d.iter()
                .zip(&nearest)
                .enumerate()
                .filter(|(_, (d, n))| **d < **n + soft)
                .map(|(i, (d, n))| {
                    let t = 1. - (d - n) / soft;
                    (i as u32, t * t)
                })
                .collect()
        })
        .collect();
    let mut cells = vec![Vec::new(); b.inside.len()];
    for (j, list) in joints.iter().zip(fields) {
        for (i, w) in list {
            cells[i as usize].push((*j as u16, w));
        }
    }
    // All toes of a wide foot go with it, though some lie nearer to the shin.
    for (f, foot) in bones.iter().enumerate() {
        let Some(tip) = foot.tip else { continue };
        if !foot.name.contains("Paw") && !foot.name.contains("Foot") {
            continue;
        }
        let down = (foot.at - bones[foot.parent].at).normalize_or(-Vec3::Z);
        let n = (down + (tip - foot.at).normalize_or(down)).normalize_or(down);
        let wide = 0.8 * b.depth[b.nearest(foot.at)].max(b.cell);
        for (i, list) in cells.iter_mut().enumerate() {
            let Some(k) = list.iter().position(|w| w.0 == foot.parent as u16) else {
                continue;
            };
            let t = ((b.at(i) - foot.at).dot(n) / wide + 0.5).clamp(0., 1.);
            let moved = list[k].1 * t * t * (3. - 2. * t);
            list[k].1 -= moved;
            match list.iter_mut().find(|w| w.0 == f as u16) {
                Some(w) => w.1 += moved,
                None => list.push((f as u16, moved)),
            }
        }
    }
    Shares { cells }
}

impl Shares {
    /// Mix of the cells around a point.
    fn at(&self, b: &Body, p: Vec3, out: &mut Vec<(u16, f32)>) {
        out.clear();
        let q = (p - b.start) / b.cell;
        let f = q.floor();
        let t = q - f;
        for c in 0..8 {
            let o = [c & 1, c >> 1 & 1, c >> 2];
            let id = [0, 1, 2].map(|k| f[k] as i64 + o[k] as i64);
            if (0..3).any(|k| id[k] < 0 || id[k] >= b.n[k] as i64) {
                continue;
            }
            let i = id[0] as usize + b.n[0] * (id[1] as usize + b.n[1] * id[2] as usize);
            let mut w: f32 = (0..3)
                .map(|k| if o[k] == 1 { t[k] } else { 1. - t[k] })
                .product();
            // Flesh counts more than the air next to it.
            if !b.inside[i] {
                w *= 0.02;
            }
            w += 1e-6;
            let total: f32 = self.cells[i].iter().map(|c| c.1).sum();
            if total <= 0. {
                continue;
            }
            for &(j, v) in &self.cells[i] {
                match out.iter_mut().find(|o| o.0 == j) {
                    Some(o) => o.1 += v / total * w,
                    None => out.push((j, v / total * w)),
                }
            }
        }
    }
    /// Every tuft and lock goes whole with the skin it grows from, so a mane
    /// does not tear and a tail does not cling to the legs next to it.
    pub fn root(&self, b: &Body, d: &Draw) -> Painted {
        let shells = crate::scene::intake::shell::inspect(&d.mesh);
        let mut first: HashMap<u32, u32> = HashMap::new();
        let mut of = vec![0; d.mesh.positions.len()];
        for (t, &shell) in d.mesh.indices.as_chunks::<3>().0.iter().zip(&shells.of) {
            for &i in t {
                of[i as usize] = shell;
                let f = first.entry(shell).or_insert(i);
                *f = (*f).min(i);
            }
        }
        let held: HashMap<u32, ([u8; 4], [f32; 4])> = first
            .into_par_iter()
            .map(|(shell, i)| {
                let p = d
                    .matrix
                    .transform_point3(d.mesh.positions[i as usize].into());
                let mut w = vec![];
                self.at(b, p, &mut w);
                if w.is_empty() {
                    self.at(b, b.at(b.nearest(p)), &mut w);
                }
                (shell, four(w).unwrap_or(([1, 0, 0, 0], [1., 0., 0., 0.])))
            })
            .collect();
        Painted::Soft(
            of.iter()
                .map(|s| {
                    held.get(s)
                        .copied()
                        .unwrap_or(([1, 0, 0, 0], [1., 0., 0., 0.]))
                })
                .collect(),
        )
    }
    /// Weights for the points of one part. Stiff parts follow one joint.
    pub fn paint(
        &self,
        b: &Body,
        (id, d): (&str, &Draw),
        stiff: Option<bool>,
        limbs: &[Limb],
        hem: Option<&super::cloth::Hem>,
    ) -> Painted {
        let points: Vec<Vec3> = d
            .mesh
            .positions
            .iter()
            .map(|&p| d.matrix.transform_point3(p.into()))
            .collect();
        let small = d
            .world_bounds()
            .is_some_and(|(lo, hi)| (hi - lo).max_element() < 0.1 * (b.hi - b.lo).max_element());
        // Buttons and flaps ride on the cloth in one piece.
        if let Some(hem) = hem.filter(|h| small && !h.own(id)) {
            let mid = points.iter().sum::<Vec3>() / points.len().max(1) as f32;
            if let (k, w) = hem.share(mid)
                && k > 0.5
                && let Some(w) = four(w.to_vec())
            {
                return Painted::Soft(vec![w; points.len()]);
            }
        }
        let mut raw: Vec<Vec<(u16, f32)>> = points
            .par_iter()
            .map(|&p| {
                let mut out = vec![];
                self.at(b, p, &mut out);
                if out.is_empty() {
                    let i = b.nearest(p);
                    self.at(b, b.at(i), &mut out);
                }
                let total: f32 = out.iter().map(|o| o.1).sum();
                out.iter_mut().for_each(|o| o.1 /= total.max(1e-20));
                if let Some(hem) = hem {
                    let (k, own) = hem.share(p);
                    out.iter_mut().for_each(|o| o.1 *= 1. - k);
                    for (j, w) in own.into_iter().filter(|w| k * w.1 > 0.) {
                        match out.iter_mut().find(|o| o.0 == j) {
                            Some(o) => o.1 += k * w,
                            None => out.push((j, k * w)),
                        }
                    }
                }
                out
            })
            .collect();
        // Even out steps between cells along the surface.
        let r = crate::scene::intake::shell::inspect(&d.mesh);
        let mut near = vec![Vec::<u32>::new(); r.points.len()];
        for t in d.mesh.indices.as_chunks::<3>().0 {
            let t = t.map(|i| r.weld[i as usize]);
            for k in 0..3 {
                near[t[k] as usize].extend([t[(k + 1) % 3], t[(k + 2) % 3]]);
            }
        }
        let hands: Vec<u16> = limbs.iter().filter_map(|l| l.hand).collect();
        if !hands.is_empty() && hem.is_none() {
            fingers(b, &points, &r.weld, &near, &hands, &mut raw);
        }
        // The hem of a wide sleeve may hang nearer to the hip than to the arm.
        if hem.is_none() {
            for l in limbs {
                l.gather(&points, &mut raw);
            }
        }
        // One joint for the whole part?
        let mut sum = std::collections::BTreeMap::<u16, f32>::new();
        for (j, w) in raw.iter().flatten() {
            *sum.entry(*j).or_default() += w;
        }
        let (top, most) = sum
            .iter()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map(|(j, w)| (*j, *w / raw.len().max(1) as f32))
            .unwrap_or((1, 1.));
        // Hooves, claws, eyes and buckles are hard, whatever lies near them.
        if stiff.unwrap_or(most > if small { 0.4 } else { 0.9 }) {
            return Painted::Stiff(top as usize);
        }
        let mut now = vec![Vec::new(); r.points.len()];
        for (i, w) in raw.into_iter().enumerate() {
            now[r.weld[i] as usize] = w;
        }
        // Fine meshes need more rounds to blend over the same width.
        let (mut sum, mut n) = (0f32, 0f32);
        for (i, ring) in near.iter().enumerate() {
            for &k in ring {
                sum += r.points[i].distance(r.points[k as usize]);
                n += 1.;
            }
        }
        let edge = sum / n.max(1.)
            * d.matrix
                .to_scale_rotation_translation()
                .0
                .abs()
                .max_element();
        let wide = 0.03 * (b.hi - b.lo).max_element() / edge.max(1e-9);
        for _ in 0..(wide * wide).round().clamp(2., 24.) as usize {
            now = near
                .par_iter()
                .enumerate()
                .map(|(i, ring)| {
                    let mut out: Vec<(u16, f32)> =
                        now[i].iter().map(|&(j, w)| (j, 0.5 * w)).collect();
                    if ring.is_empty() {
                        return now[i].clone();
                    }
                    let k = 0.5 / ring.len() as f32;
                    for &n in ring {
                        for &(j, w) in &now[n as usize] {
                            match out.iter_mut().find(|o| o.0 == j) {
                                Some(o) => o.1 += w * k,
                                None => out.push((j, w * k)),
                            }
                        }
                    }
                    out
                })
                .collect();
        }
        let four: Vec<([u8; 4], [f32; 4])> = now
            .into_iter()
            .map(|w| four(w).unwrap_or(([top as u8, 0, 0, 0], [1., 0., 0., 0.])))
            .collect();
        Painted::Soft(r.weld.iter().map(|&w| four[w as usize]).collect())
    }
}

/// An arm or a leg: its joints with the lines they run along, and the trunk
/// joint they hang on.
pub(super) struct Limb {
    joints: Vec<(u16, Vec3, Vec3)>,
    root: u16,
    hand: Option<u16>,
}
impl Limb {
    pub fn new(bones: &[Bone], ids: [usize; 3], arm: bool) -> Self {
        let end = |k: usize| match ids.get(k + 1) {
            Some(&n) => bones[n].at,
            None => bones[ids[k]].tip.unwrap_or(bones[ids[k]].at),
        };
        Self {
            joints: (0..3)
                .map(|k| (ids[k] as u16, bones[ids[k]].at, end(k)))
                .collect(),
            root: bones[ids[0]].parent as u16,
            hand: arm.then_some(ids[2] as u16),
        }
    }
    fn has(&self, j: u16) -> bool {
        j == self.root || self.joints.iter().any(|o| o.0 == j)
    }
    /// A sleeve or a boot belongs to its limb alone.
    fn gather(&self, points: &[Vec3], raw: &mut [Vec<(u16, f32)>]) {
        let own: f32 = (raw.iter().flatten())
            .filter(|w| w.0 != self.root && self.has(w.0))
            .map(|w| w.1)
            .sum();
        if own < 0.6 * raw.len() as f32 {
            return;
        }
        for (p, list) in points.iter().zip(raw) {
            let all: f32 = list.iter().map(|w| w.1).sum();
            list.retain(|w| self.has(w.0));
            let left: f32 = list.iter().map(|w| w.1).sum();
            if left > 0.3 * all {
                list.iter_mut().for_each(|w| w.1 *= all / left);
                continue;
            }
            let away = |(_, a, b): &(u16, Vec3, Vec3)| {
                let t = (*p - *a).dot(*b - *a) / a.distance_squared(*b).max(1e-12);
                a.lerp(*b, t.clamp(0., 1.)).distance(*p)
            };
            let near = self
                .joints
                .iter()
                .min_by(|a, b| away(a).total_cmp(&away(b)));
            *list = near.map(|j| (j.0, 1.)).into_iter().collect();
        }
    }
}

/// Fingers are finer than the cells, and the hip may lie nearer to their tips
/// than the palm. They go with the hand they grow from.
fn fingers(
    b: &Body,
    points: &[Vec3],
    weld: &[u32],
    near: &[Vec<u32>],
    hands: &[u16],
    raw: &mut [Vec<(u16, f32)>],
) {
    let mut own = vec![usize::MAX; near.len()];
    let mut place = vec![Vec3::ZERO; near.len()];
    for (i, w) in weld.iter().enumerate() {
        own[*w as usize] = i;
        place[*w as usize] = points[i];
    }
    let mut from: Vec<Option<u32>> = (0..near.len())
        .map(|i| b.inside[b.spot(place[i])].then_some(i as u32))
        .collect();
    let mut front: Vec<u32> = from.iter().flatten().copied().collect();
    if front.is_empty() || front.len() == near.len() {
        return;
    }
    while !front.is_empty() {
        let mut next = vec![];
        for i in front {
            for &k in &near[i as usize] {
                if from[k as usize].is_none() {
                    from[k as usize] = from[i as usize];
                    next.push(k);
                }
            }
        }
        front = next;
    }
    let top = |w: &[(u16, f32)]| w.iter().max_by(|a, b| a.1.total_cmp(&b.1)).map(|w| w.0);
    let given: Vec<Option<Vec<(u16, f32)>>> = weld
        .iter()
        .map(|w| {
            let root = from[*w as usize]?;
            let w = (root != *w).then(|| raw[own[root as usize]].clone())?;
            top(&w).is_some_and(|j| hands.contains(&j)).then_some(w)
        })
        .collect();
    for (w, given) in raw.iter_mut().zip(given) {
        if let Some(given) = given {
            *w = given;
        }
    }
}
/// The four strongest joints.
fn four(mut w: Vec<(u16, f32)>) -> Option<([u8; 4], [f32; 4])> {
    w.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    w.truncate(4);
    let all: f32 = w.iter().map(|v| v.1).sum();
    w.retain(|v| v.1 > 0.01 * all);
    let total: f32 = w.iter().map(|v| v.1).sum();
    let (mut ids, mut v) = ([0u8; 4], [0f32; 4]);
    for (k, (j, x)) in w.into_iter().enumerate() {
        ids[k] = j as u8;
        v[k] = x / total;
    }
    (total > 0.).then_some((ids, v))
}
pub(super) enum Painted {
    Stiff(usize),
    Soft(Vec<([u8; 4], [f32; 4])>),
}

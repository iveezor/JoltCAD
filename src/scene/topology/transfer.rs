//! Correspondence for positional constraints, skin painting and split normals.
use super::*;
use glam::Mat3;

type Influence = ([u8; 4], [f32; 4]);
#[derive(Clone, Debug)]
pub(super) struct SkinBase {
    mesh: Arc<Mesh>,
    weights: Vec<Influence>,
}
impl SkinBase {
    pub fn capture(s: &Scene, id: &str) -> Res<Option<Arc<Self>>> {
        let d = s.get(id)?.draw(s);
        Ok(s.rig.surface_weights(id, &d).map(|weights| {
            Arc::new(Self {
                mesh: d.mesh,
                weights,
            })
        }))
    }
    // The nearest triangle provides barycentrics even on a newly exposed
    // wall. Exact surviving positions take their original weights directly.
    pub fn transfer(&self, next: &Mesh) -> Res<Vec<Influence>> {
        let mut exact = HashMap::new();
        for (&p, &w) in self.mesh.positions.iter().zip(&self.weights) {
            exact.insert(surface::key(p), w);
        }
        let mut query = vec![];
        let mut seen = HashSet::new();
        for &p in &next.positions {
            let k = surface::key(p);
            if !exact.contains_key(&k) && seen.insert(k) {
                query.push(Vec3::from(p));
            }
        }
        if !query.is_empty() {
            let hits = organics::closest_samples(&self.mesh, &query)?;
            for (p, (tri, bary, _)) in query.iter().zip(hits) {
                let mut combined = BTreeMap::<u8, f32>::new();
                for (i, w) in tri.into_iter().zip(bary.to_array()) {
                    let (joints, values) = self.weights[i as usize];
                    for (j, v) in joints.into_iter().zip(values) {
                        if w > 0. && v > 0. {
                            *combined.entry(j).or_default() += v * w;
                        }
                    }
                }
                let mut candidates: Vec<_> = combined.into_iter().collect();
                candidates.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
                let mut skin = ([0; 4], [0.; 4]);
                for (k, (id, value)) in candidates.into_iter().take(4).enumerate() {
                    skin.0[k] = id;
                    skin.1[k] = value;
                }
                let total = skin.1.iter().sum::<f32>();
                if !total.is_finite() || total <= 0. {
                    return Err("invalid transferred skin weight".into());
                }
                for v in &mut skin.1 {
                    *v /= total;
                }
                exact.insert(surface::key(p.to_array()), skin);
            }
        }
        Ok(next
            .positions
            .iter()
            .map(|&p| exact[&surface::key(p)])
            .collect())
    }
}

pub(super) fn regions(s: &mut Scene, name: &str, next: &Mesh) -> Res<()> {
    if s.regions.is_empty() {
        return Ok(());
    }
    let prev = s.get(name)?.mesh.clone();
    let mut work = 0;
    for (key, r) in &mut s.regions {
        if r.object != name {
            continue;
        }
        work += next.positions.len() + next.indices.len();
        if work > 24_000_000 {
            return Err("too many simultaneous region reindexes".into());
        }
        let points: HashSet<_> = r
            .corners
            .iter()
            .map(|&i| surface::key(prev.positions[i]))
            .collect();
        let mut present = HashSet::new();
        let mut corners = Vec::new();
        let mut member = vec![false; next.positions.len()];
        for (i, &p) in next.positions.iter().enumerate() {
            let k = surface::key(p);
            if points.contains(&k) {
                corners.push(i);
                present.insert(k);
                member[i] = true;
            }
        }
        if present.len() != points.len() {
            return Err(format!(
                "would remove coordinates of region {key} on {name}, unregion first"
            ));
        }
        r.points = present.len();
        r.corners = corners.into();
        r.faces = next
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .filter(|t| t.iter().any(|&i| member[i as usize]))
            .count();
    }
    if s.regions.values().map(|r| r.corners.len()).sum::<usize>() > 6_000_000 {
        return Err("region vertex limit".into());
    }
    Ok(())
}

impl Model {
    pub fn transfer_normals(&mut self, s: &Scene, name: &str, args: &[&str]) -> Res<()> {
        let [src, opts @ ..] = args else {
            return Err("normal_transfer id source [maxDistance [faces]]".into());
        };
        if opts.len() > 2 {
            return Err("expected maximum distance and optional face selection".into());
        }
        let max = scalar(opts.first().unwrap_or(&"1000000"))?;
        if max < 0. {
            return Err("expected nonnegative normal-transfer distance".into());
        }
        let target = s.get(name)?;
        let target_matrix = target.draw(s).matrix;
        let normal = Mat3::from_mat4(target_matrix).transpose();
        let source = s.get(src)?.draw(s);
        let source_normal = Mat3::from_mat4(source.matrix).inverse().transpose();
        let mut world = (*source.mesh).clone();
        for p in &mut world.positions {
            *p = source.matrix.transform_point3((*p).into()).into();
        }
        let Selection::Faces(fs) = self.base.selection(
            &self.selections,
            authored_slot(s, name)?,
            "face",
            opts.get(1).unwrap_or(&"all"),
        )?
        else {
            unreachable!()
        };
        let mut points = Vec::new();
        for k in &fs {
            let face = &self.base.faces[k];
            let center = face.corners().map(|c| self.base.p[c.v]).sum::<Vec3>()
                / face.corners().count() as f32;
            // Bias seam ties into this face, leaving an exact-distance
            // request on the original point.
            for c in face.corners() {
                let p = self.base.p[c.v].lerp(center, if max > 0. { 1e-6 } else { 0. });
                points.push(target_matrix.transform_point3(p));
            }
        }
        let mut hits = organics::closest_samples(&world, &points)?.into_iter();
        let c = Arc::make_mut(&mut self.base);
        for k in fs {
            let f = c.faces.get_mut(&k).unwrap();
            for corner in f.loops.iter_mut().flatten() {
                let (tri, weights, d) = hits.next().ok_or("incomplete transfer")?;
                if d > max {
                    return Err(format!(
                        "f{k} v{} is {d} m from {src}, above {max}",
                        corner.v
                    ));
                }
                let n = tri
                    .into_iter()
                    .zip(weights.to_array())
                    .map(|(i, w)| Vec3::from(world.normals[i as usize]) * w)
                    .sum::<Vec3>();
                corner.normal = (normal * source_normal * n)
                    .try_normalize()
                    .ok_or("ambiguous transferred normal")?;
                corner.custom = true;
            }
        }
        Ok(())
    }
}

impl SkinBase {
    pub(super) fn history_cost(&self) -> usize {
        self.mesh.storage() + self.weights.capacity() * size_of::<Influence>()
    }
}

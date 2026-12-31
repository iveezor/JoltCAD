//! One world-space search tree for a whole row, including mirrored hosts.
use super::*;
use crate::rays::Tree;

pub(super) struct Mount {
    pub p: Vec3,
    pub frame: Mat3,
    host: Option<usize>,
}
pub(super) struct Places {
    pub mounts: Vec<Mount>,
    pub vias: Vec<Vec3>,
    pub mat: String,
    tree: Option<Tree>,
    draws: Vec<Draw>,
}
impl Places {
    pub fn surface(&self, p: Vec3, n: Vec3, reach: f32) -> Option<f32> {
        let hit = self
            .tree
            .as_ref()?
            .cast(&self.draws, p + n * reach, -n, 2. * reach)?;
        (hit.normal.dot(n) > 0.).then_some(reach - hit.distance)
    }

    pub fn edge(&self, w: f32) -> Res<(Quat, f32)> {
        let a = &self.mounts[0];
        let span = (self.mounts[1].p - a.p) / w;
        let length = span.length();
        if !self.vias.is_empty() || !(0.5..=128.).contains(&length) {
            return Err("use exactly two ends from 0.5 to 128 widths apart".into());
        }
        let x = span / length;
        let out = a.frame.z_axis;
        let y = if out.z.abs() > 0.99 {
            out - x * x.dot(out)
        } else {
            out.cross(x)
        };
        let mut y = y.try_normalize().ok_or("run along the mounting face")?;
        if y.z < 0. {
            y = -y;
        }
        Ok((Quat::from_mat3(&Mat3::from_cols(x, y, x.cross(y))), length))
    }

    pub fn drape(&self, m: &Mount, offset: Vec3, w: f32) -> Vec3 {
        let n = m.frame.z_axis;
        let flat = offset - n * offset.dot(n);
        let top = 0.155 * w;
        if let Some(tree) = &self.tree {
            if let Some(hit) = tree.cast(&self.draws, m.p + flat + n * top, -n, top * 1.58) {
                let mut seam = (1. - hit.normal.dot(n).abs()).min(1.);
                for axis in [
                    m.frame.x_axis,
                    m.frame.y_axis,
                    -m.frame.x_axis,
                    -m.frame.y_axis,
                ] {
                    if let Some(q) = tree.cast(
                        &self.draws,
                        m.p + flat + n * top + axis * (0.046 * w),
                        -n,
                        top * 1.58,
                    ) {
                        seam = seam.max(((hit.distance - q.distance) / (0.053 * w)).clamp(0., 1.));
                    }
                }
                return n * (top - hit.distance + seam * offset.dot(n) * 0.79);
            }
            if let Some(q) = tree.nearest(m.p + flat, None, w) {
                let delta = q.point - m.p - flat;
                let gap = delta.length();
                let drop = (gap * 0.39).min(0.033 * w);
                return delta * 0.88 - n * drop;
            }
        }
        O
    }
    pub fn attached(&self) -> bool {
        self.mounts.iter().any(|m| m.host.is_some())
    }
    // Sample the skin below the whole opening, including raised folds.
    pub fn skin(&self, m: &Mount, offset: Vec3, w: f32) -> (Vec3, Vec3) {
        let n = m.frame.z_axis;
        let flat = offset - n * offset.dot(n);
        let reach = 0.65 * w;
        if let Some(tree) = &self.tree
            && let Some(hit) = tree.cast(&self.draws, m.p + flat + n * reach, -n, 2. * reach)
            && Some(hit.object) == m.host
        {
            return (n * (reach - hit.distance), hit.normal);
        }
        (Vec3::ZERO, n)
    }
    /// Let a part wear the picture of its host: every corner takes the place
    /// in it that the skin below has. `at` turns mesh points into world points.
    pub fn wear(&self, mesh: &mut Mesh, at: Vec3) {
        let Some(tree) = &self.tree else { return };
        let spot = |near: &crate::rays::Near| {
            let m = &self.draws[near.object].mesh;
            let ids = &m.indices[near.face * 3..][..3];
            (0..3).fold(Vec2::ZERO, |uv, i| {
                uv + Vec2::from(m.uvs[ids[i] as usize]) * near.weights[i]
            })
        };
        // How far a meter reaches in the picture around this place.
        let dense = |near: &crate::rays::Near| {
            let d = &self.draws[near.object];
            let ids: [usize; 3] =
                std::array::from_fn(|i| d.mesh.indices[near.face * 3 + i] as usize);
            let p = ids.map(|i| d.matrix.transform_point3(d.mesh.positions[i].into()));
            let q = ids.map(|i| Vec2::from(d.mesh.uvs[i]));
            let world = (p[1] - p[0]).cross(p[2] - p[0]).length();
            ((q[1] - q[0]).perp_dot(q[2] - q[0]).abs() / world.max(1e-12)).sqrt()
        };
        let mut out = Mesh::default();
        let mut name = HashMap::new();
        for t in mesh.indices.as_chunks::<3>().0 {
            let p = t.map(|i| at + Vec3::from(mesh.positions[i as usize]));
            let mid = (p[0] + p[1] + p[2]) / 3.;
            let Some(home) = tree.nearest(mid, None, f32::INFINITY) else {
                return;
            };
            let (center, reach) = (spot(&home), 3. * dense(&home));
            let uv = p.map(|p| match tree.nearest(p, None, f32::INFINITY) {
                // Across a seam the picture goes on somewhere else.
                Some(near)
                    if near.object == home.object
                        && spot(&near).distance(center) <= reach * p.distance(mid) =>
                {
                    spot(&near)
                }
                _ => center,
            });
            for (&i, uv) in t.iter().zip(uv) {
                let next = out.positions.len() as u32;
                let id = *name
                    .entry((i, uv.to_array().map(f32::to_bits)))
                    .or_insert(next);
                if id == next {
                    out.positions.push(mesh.positions[i as usize]);
                    out.normals.push(mesh.normals[i as usize]);
                    out.uvs.push(uv.to_array());
                }
                out.indices.push(id);
            }
        }
        *mesh = out;
    }
    /// The color the host has around these places.
    pub fn tone(&self, w: f32) -> Option<Vec3> {
        let tree = self.tree.as_ref()?;
        let (mut sum, mut n) = (Vec3::ZERO, 0.);
        for m in self.mounts.iter().filter(|m| m.host.is_some()) {
            for i in 0..25 {
                let (x, y) = ((i % 5) as f32 / 2. - 1., (i / 5) as f32 / 2. - 1.);
                let p = m.p + (m.frame.x_axis * x + m.frame.y_axis * y) * (0.5 * w);
                let near = tree.nearest(p, None, f32::INFINITY)?;
                let d = &self.draws[near.object];
                let ids = &d.mesh.indices[near.face * 3..][..3];
                let uv = (0..3).fold(Vec2::ZERO, |uv, i| {
                    uv + Vec2::from(d.mesh.uvs[ids[i] as usize]) * near.weights[i]
                });
                let color = d.mat.texture.as_ref();
                let color = color.map_or(Vec3::ONE, |t| crate::view::sample_map(t, uv, true));
                sum += Vec3::from(d.mat.color) * color;
                n += 1.;
            }
        }
        (n > 0.).then(|| sum / n)
    }
    /// Extend the undersides of feet and flanges to meet a convex shell.
    pub fn seat(&self, m: &Mount, offset: Vec3, w: f32) -> Vec3 {
        let n = m.frame.z_axis;
        let reach = 0.32 * w;
        if let Some(tree) = &self.tree
            && let Some(hit) = tree.cast(&self.draws, m.p + offset + n * reach, -n, 2. * reach)
            && Some(hit.object) == m.host
            && hit.normal.dot(n) > 0.45
            && hit.distance - reach > w * 0.0001
        {
            return n * (reach - hit.distance);
        }
        Vec3::ZERO
    }
}
fn reach(draws: &[Draw]) -> (Vec3, Vec3) {
    let ends = draws.iter().filter_map(|d| d.mesh.bounds(Some(d.matrix)));
    ends.fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(lo, hi), (a, b)| {
        (lo.min(a), hi.max(b))
    })
}
fn frame(n: Vec3) -> Mat3 {
    let up = if n.z.abs() > 0.999 { Vec3::Y } else { Vec3::Z };
    let right = up.cross(n).normalize();
    Mat3::from_cols(right, n.cross(right), n)
}
fn face(raw: &str) -> Res<Vec3> {
    Ok(match raw {
        "front" => Vec3::NEG_Y,
        "back" => Vec3::Y,
        "left" => Vec3::X,
        "right" => Vec3::NEG_X,
        "top" => Vec3::Z,
        "bottom" => Vec3::NEG_Z,
        _ => parse::split::<3>(raw, "face")
            .ok()
            .and_then(|a| Vec3::from(a).try_normalize())
            .ok_or("use face=front|back|left|right|top|bottom or a nonzero x,y,z")?,
    })
}
pub(super) fn places(
    s: &Scene,
    o: &mut Options,
    w: f32,
    run: bool,
    kind: &str,
    default: Option<Vec3>,
) -> Res<Places> {
    let corners = if run { None } else { o.take("corners") };
    // Four of them around at=, as far apart as these two numbers say.
    let apart = corners.and_then(|c| parse::split::<2>(c, "corners").ok());
    let corners = corners.filter(|_| apart.is_none());
    let selection = o.take("on");
    // These stand on their own when nothing is close by.
    let alone = runs::is_run(kind) || kind == "beam" || default == Some(Vec3::Z);
    let automatic = alone && selection.is_none() && corners.is_none();
    let free = flag(
        o,
        "free",
        matches!(kind, "wheel" | "track") && selection.is_none() && corners.is_none(),
    )?;
    if free && (selection.is_some() || corners.is_some()) {
        return Err("omit on= and corners= for free=1".into());
    }
    let on = match (corners, selection) {
        (Some(_), Some(_)) => return Err("corners=S already picks a surface, omit on=".into()),
        (Some(s), _) | (_, Some(s)) => s,
        _ => "*",
    };
    let dir = o
        .take("face")
        .map(face)
        .transpose()?
        .or(default)
        .or(corners.map(|_| Vec3::NEG_Y));
    if !free && !automatic && s.objects.is_empty() {
        return Err("add a surface first, e.g. box wall 1 0.1 1".into());
    }
    let (ids, draws): (Vec<_>, Vec<_>) = if free || s.objects.is_empty() {
        (vec![], vec![])
    } else {
        s.selected(on)?.into_iter().unzip()
    };
    let tree = (!draws.is_empty()).then(|| Tree::new(&draws)).transpose()?;
    let mut points = if corners.is_some() {
        let inset = o.number("inset", 0., 1e4)?.unwrap_or(2. * w);
        let f = frame(dir.unwrap());
        let mut lo = Vec3::INFINITY;
        let mut hi = -lo;
        for d in &draws {
            for &p in &d.mesh.positions {
                let q = f.transpose() * d.matrix.transform_point3(p.into());
                lo = lo.min(q);
                hi = hi.max(q);
            }
        }
        if (hi - lo).truncate().min_element() <= 2. * inset {
            return Err("use inset= smaller than half the face width and height".into());
        }
        let mut pts = vec![];
        for x in [lo.x + inset, hi.x - inset] {
            for y in [lo.y + inset, hi.y - inset] {
                pts.push(f * v(x, y, hi.z))
            }
        }
        pts
    } else {
        let raw = o.take("at").ok_or("give at=x,y,z on a surface")?;
        let mut pts = raw
            .split('/')
            .map(|p| parse::split::<3>(p, "at").map(Vec3::from))
            .collect::<Res<Vec<_>>>()?;
        if !run
            && !(kind == "fire" && pts.len() == 1)
            && let Some(n) = o.count("n", 2, 512)?
        {
            let [a, b] = pts[..] else {
                return Err("a row needs at=x,y,z/x,y,z n=N".into());
            };
            pts = (0..n)
                .map(|i| a.lerp(b, i as f32 / (n - 1) as f32))
                .collect()
        }
        if let Some([w, h]) = apart {
            let f = frame(dir.unwrap_or(Vec3::NEG_Y));
            let to = [(-1., -1.), (1., -1.), (-1., 1.), (1., 1.)];
            let four = |p: Vec3| to.map(|(x, y)| p + f * v(0.5 * w * x, 0.5 * h * y, 0.));
            pts = pts.into_iter().flat_map(four).collect();
        }
        pts
    };
    if points.len() > 512 || (run && !(2..=34).contains(&points.len())) {
        return Err(if run {
            "use at=start/end with optional /via points (up to 32)"
        } else {
            "use up to 512 positions per detail"
        }
        .into());
    }
    let vias = if run && kind != "strap" {
        points.split_off(2)
    } else {
        vec![]
    };
    let mut mounts = vec![];
    for p in points {
        let nearest = tree
            .as_ref()
            .and_then(|tree| tree.nearest(p, dir, f32::INFINITY));
        if free || (automatic && nearest.is_none_or(|hit| hit.distance > (0.25 * w).min(0.05))) {
            mounts.push(Mount {
                p,
                frame: frame(dir.unwrap_or(Vec3::NEG_Y)),
                host: None,
            });
            continue;
        }
        let hit = nearest.ok_or("no matching face, move at= nearer the model or omit face=")?;
        if hit.distance > (2. * w).max(0.05) {
            let [x, y, z] = hit.point.to_array();
            let (lo, hi) = reach(&draws);
            if hit.distance > (0.3 * (hi - lo).max_element()).max(4. * w) {
                return Err(format!(
                    "too far from {on:.64}, nearest point is at={x:.5},{y:.5},{z:.5}"
                ));
            }
            say(format!(
                "at={},{},{} is {:.3} m off the surface, moved to {x:.4},{y:.4},{z:.4}",
                p.x, p.y, p.z, hit.distance
            ));
        }
        let d = &draws[hit.object];
        let n = dir.unwrap_or_else(|| {
            let ids = &d.mesh.indices[hit.face * 3..][..3];
            let smooth = (0..3)
                .map(|i| Vec3::from(d.mesh.normals[ids[i] as usize]) * hit.weights[i])
                .sum::<Vec3>();
            let smooth = (d.normal_matrix() * smooth).normalize_or(hit.flat);
            if smooth.dot(hit.flat) > 0.8 {
                smooth
            } else {
                hit.flat
            }
        });
        mounts.push(Mount {
            p: hit.point,
            frame: frame(n),
            host: Some(hit.object),
        });
    }
    let mat = mounts
        .iter()
        .find_map(|m| m.host)
        .map_or_else(|| "default".into(), |i| s.objects[&ids[i]].mat.clone());
    Ok(Places {
        mounts,
        vias,
        mat,
        tree,
        draws,
    })
}

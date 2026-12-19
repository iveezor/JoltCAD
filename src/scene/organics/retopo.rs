//! Surface-constrained quad strips. Keep ordered authoring loops and cap
//! poles; the scene format triangulates each quad only at publication time.
use super::*;
use glam::Vec2;

#[derive(Debug)]
struct Strip {
    host: String,
    guides: Vec<String>,
    sides: usize,
    bands: usize,
    poles: Option<[Anchor; 2]>,
    mirror: Option<usize>,
    cage: f32,
    transfer_uv: bool,
}

fn wants_source(o: &Options) -> Res<bool> {
    match o.get("uv") {
        Some("keep") => Ok(false),
        Some("source") | None => Ok(true),
        _ => Err("uv needs source or keep".into()),
    }
}

impl State {
    pub(super) fn strip(&mut self, s: &mut Scene, name: &str, args: &[&str]) -> Res<()> {
        let [host, n, rest @ ..] = args else {
            return Err("use help retopostrip".into());
        };
        let (guides, rest) = terms(rest);
        let o = Options::new(rest, &["bands", "poles", "mirror", "cage", "uv", "mat"])?;
        let cage = o.num("cage", 1e6, 1e-6, 1e6)?;
        let poles = o
            .get("poles")
            .map(|p| -> Res<_> {
                let (a, b) = p.split_once('/').ok_or("use poles=x,y,z/x,y,z")?;
                let m = world_source(s, host)?;
                let tree = Tree::new(&m)?;
                let snap = |p| -> Res<Anchor> {
                    let hit = tree.nearest(xyz(p)?)?;
                    if hit.distance > cage {
                        return Err("pole misses wrap cage".into());
                    }
                    Ok(hit.anchor)
                };
                Ok([snap(a)?, snap(b)?])
            })
            .transpose()?;
        let mirror = o.axis("mirror")?;
        let sides = count(n, 4, 128)?;
        if mirror.is_some() && !sides.is_multiple_of(2) {
            return Err("mirrored strip needs an even side count".into());
        }
        let g = Strip {
            host: host.to_string(),
            sides,
            guides: names(guides, 2, 64)?,
            bands: o.int("bands", 1, 1, 12)?,
            poles,
            mirror,
            cage,
            transfer_uv: wants_source(&o)?,
        };
        let mat = s.get(host)?.mat.clone();
        let selected = o
            .get("mat")
            .or_else(|| (!s.objects.contains_key(name)).then_some(mat.as_str()));
        self.register(s, name, g, selected)
    }
    pub(super) fn wrap(&mut self, s: &mut Scene, name: &str, args: &[&str]) -> Res<()> {
        let [dense, cage, opts @ ..] = args else {
            return Err("use help wrapskin".into());
        };
        #[cfg(feature = "sculpt")]
        let sculpted = self.sculpts.contains_key(name);
        #[cfg(not(feature = "sculpt"))]
        let sculpted = false;
        if name == *dense || self.nodes.contains_key(name) || sculpted {
            return Err("wrapskin needs a free, separate low mesh".into());
        }
        let o = Options::new(opts, &["uv", "normal", "weights"])?;
        let uv = wants_source(&o)?;
        let normals = o.flag("normal", true)?;
        let weights = o.flag("weights", true)?;
        let m = world_source(s, name)?;
        let h = world_source(s, dense)?;
        let t = Tree::new(&h)?;
        let hi = if weights { skin(s, dense)? } else { None };
        let low = skin(s, name)?;
        let mut wrapped = wrap_mesh(
            &m,
            &t,
            length(cage)?,
            uv,
            normals,
            hi.as_deref(),
            low.as_deref(),
        )?;
        let mat = if uv {
            Some(s.get(dense)?.mat.clone())
        } else {
            None
        };
        let matrix = s.get(name)?.draw(s).matrix;
        transform_mesh(&mut wrapped.mesh, matrix.inverse(), "wrapped normal")?;
        let masks = s
            .rig
            .corrective_masks(name, &s.get(name)?.draw(s))
            .map(|old| {
                wrapped
                    .source_index
                    .iter()
                    .map(|&i| old[i])
                    .collect::<Vec<_>>()
            });
        publish(
            s,
            name,
            wrapped.mesh,
            wrapped.weights,
            mat.as_deref(),
            masks.as_deref(),
        )?;
        self.wraps.insert(
            name.into(),
            (
                Arc::downgrade(&s.get(name)?.mesh),
                format!("source={dense} {}", wrapped.report),
            ),
        );
        self.rebuild(s, vec![name.into()], false)
    }
}

fn orient(row: &mut [Vec3], axis: Vec3) -> Res<()> {
    let sign = unit(ring_normal(row), "flow ring")?.dot(unit(axis, "flow axis")?);
    if sign.abs() < 0.05 {
        return Err("guide ring is parallel to the flow axis".into());
    }
    if sign < 0. {
        row[1..].reverse();
    }
    Ok(())
}

impl Generator for Strip {
    fn inputs(&self) -> Vec<String> {
        std::iter::once(self.host.clone())
            .chain(self.guides.iter().map(|x| format!("%{x}")))
            .collect()
    }
    fn build(&self, s: &Scene, st: &State, _name: &str) -> Res<Product> {
        // Sample in the scaled host frame. A rigid move or turn must not
        // change which face wins an equidistant projection at a meridian.
        let host = source(s, &self.host)?;
        let mut draw = host.draw(s);
        let transform = Mat4::from_scale(host.scale);
        draw.matrix = transform;
        let frame = Mat4::from_rotation_translation(host.rotation, host.position);
        let to_host = frame.inverse();
        let m = world(&draw)?;
        let t = Tree::new(&m)?;
        let weights = skin(s, &self.host)?;
        let attached = |a: Anchor| a.in_frame(to_host).reproject(&t)?.point(&m);
        let reflected = |p: Vec3, k: usize| {
            let mut q = transform.inverse().transform_point3(p);
            q[k] = -q[k];
            transform.transform_point3(q)
        };
        // A nearest point from inside a symmetric solid can choose either
        // face beside the symmetry seam. Constrain those samples to the actual
        // plane/triangle intersection instead of projecting and flattening.
        let mut seam = Vec::new();
        if let Some(axis) = self.mirror {
            let inv = transform.inverse();
            for &tri in m.indices.as_chunks::<3>().0 {
                let p = points(&m, tri);
                let d = p.map(|q| inv.transform_point3(q)[axis]);
                let mut cuts = vec![];
                for k in 0..3 {
                    let j = (k + 1) % 3;
                    if d[k].abs() < 1e-7 {
                        cuts.push(p[k]);
                    } else if d[k].is_sign_positive() != d[j].is_sign_positive()
                        && d[j].abs() >= 1e-7
                    {
                        cuts.push(p[k].lerp(p[j], d[k] / (d[k] - d[j])));
                    }
                }
                if cuts.len() == 2 && cuts[0] != cuts[1] {
                    seam.push((cuts[0], cuts[1]));
                }
            }
            if seam.is_empty()
                || seam
                    .len()
                    .saturating_mul(self.bands)
                    .saturating_mul(self.guides.len())
                    .saturating_mul(self.sides)
                    > 24_000_000
            {
                return Err("empty or over-budget mirror cross section".into());
            }
        }
        let nearest_seam = |p: Vec3| -> Res<Vec3> {
            seam.iter()
                .map(|&(a, b)| {
                    let v = b - a;
                    a + v * ((p - a).dot(v) / v.length_squared()).clamp(0., 1.)
                })
                .min_by(|a, b| a.distance_squared(p).total_cmp(&b.distance_squared(p)))
                .ok_or_else(|| "mirror misses source".into())
        };
        let project = |p: Vec3, on_seam: bool| -> Res<Vec3> {
            if on_seam && self.mirror.is_some() {
                let q = nearest_seam(p)?;
                if q.distance(p) > self.cage {
                    return Err("mirror seam misses wrap cage".into());
                }
                return Ok(q);
            }
            let h = t.nearest(p)?;
            if h.distance > self.cage {
                return Err(format!(
                    "guide misses wrap cage by {:.6} m",
                    h.distance - self.cage
                ));
            }
            Ok(h.point)
        };
        let n = self.sides;
        let mut loops = vec![];
        for id in &self.guides {
            let g = st.guide(id, &self.host)?;
            let path = g
                .anchors
                .iter()
                .copied()
                .map(attached)
                .collect::<Res<Vec<_>>>()?;
            let row = if let Some(k) = self.mirror {
                if g.ring {
                    return Err("mirror needs half-ring path guides".into());
                }
                let rail = Polyline::new(&path, false)?;
                let mut row = Vec::with_capacity(n);
                for i in 0..=n / 2 {
                    let p = rail.sample(2. * i as f32 / n as f32).0;
                    let on_seam = i == 0 || i == n / 2;
                    if on_seam && p.distance(reflected(p, k)) > 1e-4 {
                        return Err("half-ring endpoints must lie on the local mirror plane".into());
                    }
                    row.push(project(p, on_seam)?);
                }
                for i in (1..n / 2).rev() {
                    row.push(project(reflected(row[i], k), false)?);
                }
                row
            } else {
                if !g.ring {
                    return Err(
                        "retopostrip needs loop guides or mirror with half-ring paths".into(),
                    );
                }
                let rail = Polyline::new(&path, true)?;
                (0..n)
                    .map(|i| project(rail.sample(i as f32 / n as f32).0, false))
                    .collect::<Res<Vec<_>>>()?
            };
            loops.push(row);
        }
        let centers = loops.iter().map(|r| ring_center(r)).collect::<Vec<_>>();
        for j in 0..loops.len() {
            let axis = centers[(j + 1).min(loops.len() - 1)] - centers[j.saturating_sub(1)];
            if j > 0 && self.mirror.is_some() {
                let half = n / 2;
                let direct = loops[j][0].distance_squared(loops[j - 1][0])
                    + loops[j][half].distance_squared(loops[j - 1][half]);
                let flipped = loops[j][0].distance_squared(loops[j - 1][half])
                    + loops[j][half].distance_squared(loops[j - 1][0]);
                if flipped < direct {
                    loops[j].rotate_left(half);
                }
            }
            orient(&mut loops[j], axis)?;
            if j > 0 && self.mirror.is_none() {
                let turn = align_ring_rotation(&loops[j - 1], &loops[j]);
                loops[j].rotate_left(turn);
            }
        }
        let mut rows = vec![loops[0].clone()];
        for pair in loops.windows(2) {
            for k in 1..self.bands {
                let u = k as f32 / self.bands as f32;
                rows.push(
                    (0..n)
                        .map(|i| {
                            let on_seam = self.mirror.is_some() && (i == 0 || i == n / 2);
                            project(pair[0][i].lerp(pair[1][i], u), on_seam)
                        })
                        .collect::<Res<Vec<_>>>()?,
                );
            }
            rows.push(pair[1].clone());
        }
        if let Some(k) = self.mirror {
            for row in &mut rows {
                for i in 1..n / 2 {
                    let p = reflected(row[i], k);
                    let q = project(p, false)?;
                    if p.distance(q) > 1e-4 {
                        return Err("source is asymmetric along the requested mirror".into());
                    }
                    row[n - i] = q;
                }
            }
        }
        let ends = rows.len() - 1;
        let poles = if let Some([a, b]) = self.poles {
            let ends = [attached(a)?, attached(b)?];
            if let Some(k) = self.mirror
                && ends.iter().any(|&p| p.distance(reflected(p, k)) > 1e-4)
            {
                return Err("mirrored poles must lie on the mirror plane".into());
            }
            ends
        } else {
            // Extrapolate along the two end tangents. Nearest radial projection
            // from the center alone can choose an arbitrary side of a tube.
            let (a, b) = bounds(&m);
            let length = a.distance(b);
            let pole = |i: usize, j: usize| -> Res<Vec3> {
                let c = ring_center(&rows[i]);
                let d = unit(c - ring_center(&rows[j]), "end tangent")?;
                let probe = c + d * length;
                if self.mirror.is_some() {
                    nearest_seam(probe)
                } else {
                    Ok(t.nearest(probe)?.point)
                }
            };
            [pole(0, 1)?, pole(ends, ends - 1)?]
        };
        let low = loft(&rows, Some(poles))?;
        let mut wrapped = wrap_mesh(
            &low,
            &t,
            self.cage,
            self.transfer_uv,
            true,
            weights.as_deref(),
            None,
        )?;
        transform_mesh(&mut wrapped.mesh, frame, "retopo normal")?;
        let report = format!(
            "retopo host={} loops={} quads={} sides={} poles=2 mirror={} {}",
            self.host,
            rows.len(),
            n * ends,
            n,
            self.mirror.is_some(),
            wrapped.report
        );
        Ok(Product::solid(wrapped.mesh, wrapped.weights, report))
    }
}

struct Wrapped {
    source_index: Vec<usize>,
    mesh: Mesh,
    weights: Option<Weights>,
    report: String,
}
fn wrap_mesh(
    m: &Mesh,
    t: &Tree,
    cage: f32,
    uv: bool,
    normals: bool,
    high: Option<&[Skin]>,
    low: Option<&[Skin]>,
) -> Res<Wrapped> {
    let query = m
        .positions
        .iter()
        .copied()
        .map(Vec3::from)
        .collect::<Vec<_>>();
    let hits = t.nearest_batch(&query)?;
    let mut max = 0f32;
    for (i, hit) in hits.iter().enumerate() {
        max = max.max(hit.distance);
        if hit.distance > cage {
            return Err(format!(
                "wrap misses cage at vertex {i}, distance {:.6} m",
                hit.distance
            ));
        }
    }
    // Preserve the original render indices unless an incident chart
    // actually needs another UV or normal at that point.
    let mut out = Mesh {
        positions: hits.iter().map(|h| h.point.into()).collect(),
        normals: m.normals.clone(),
        uvs: m.uvs.clone(),
        indices: Vec::with_capacity(m.indices.len()),
    };
    let mut w = high
        .map(|skin| {
            hits.iter()
                .map(|h| h.anchor.skin(skin))
                .collect::<Weights>()
        })
        .or_else(|| low.map(<[Skin]>::to_vec));
    let mut fallback = 0;
    let mut source_index = (0..m.positions.len()).collect::<Vec<_>>();
    let mut used = vec![false; m.positions.len()];
    let mut cache = HashMap::new();
    let uv_area = |ch: [[f32; 2]; 3]| {
        let [a, b, c] = ch.map(Vec2::from);
        (b - a).perp_dot(c - a).abs()
    };
    let u_span = |ch: [[f32; 2]; 3]| {
        let lo = ch[0][0].min(ch[1][0]).min(ch[2][0]);
        let hi = ch[0][0].max(ch[1][0]).max(ch[2][0]);
        hi - lo
    };
    for (i, &tri) in m.indices.as_chunks::<3>().0.iter().enumerate() {
        let p = tri.map(|j| hits[j as usize].point);
        let new = area(p);
        let old = area(points(m, tri));
        if old.as_dvec3().dot(new.as_dvec3()) <= 0. {
            return Err(format!("projection collapses or flips quad triangle {i}"));
        }
        let original = tri.map(|i| m.uvs[i as usize]);
        let mut corners = tri.map(|i| hits[i as usize].anchor);
        if uv || normals {
            let center = (p[0] + p[1] + p[2]) / 3.;
            for k in 0..3 {
                corners[k] = t.corner(hits[tri[k] as usize], center)?;
            }
        }
        let mut chart = original;
        if uv {
            chart = corners.map(|a| a.uv(t.mesh));
            // Adjacent smooth triangles interpolate the same value within
            // floating point error. A translated host must not gain an
            // extra seam just because its incident face changed at a tie.
            for k in 0..3 {
                let primary = hits[tri[k] as usize].anchor.uv(t.mesh);
                if Vec2::from(primary).abs_diff_eq(chart[k].into(), 1e-6) {
                    chart[k] = primary;
                }
            }
            // Match the repeat at a meridian (including exact 0.0/1.0 seam
            // corners) without collapsing full-width [0, 1] box faces.
            if corners[0].tri != corners[1].tri || corners[1].tri != corners[2].tri {
                let mut wrapped = chart;
                let mut changed = false;
                for k in 1..3 {
                    let du = wrapped[k][0] - wrapped[0][0];
                    if du.abs() > 0.5 {
                        wrapped[k][0] -= du.round();
                        changed = true;
                    }
                }
                if changed
                    && u_span(wrapped) > 1e-5
                    && u_span(wrapped) < 0.5
                    && u_span(wrapped) < u_span(chart)
                    && uv_area(wrapped) >= 1e-12
                {
                    chart = wrapped;
                }
            }
            if uv_area(chart) < 1e-12 {
                chart = original;
                fallback += 1;
            }
        }
        for k in 0..3 {
            let j = tri[k] as usize;
            let normal = if normals {
                let n = corners[k].normal(t.mesh)?;
                let primary = hits[j].anchor.normal(t.mesh)?;
                if n.abs_diff_eq(primary, 1e-5) {
                    primary.into()
                } else {
                    n.into()
                }
            } else {
                m.normals[j]
            };
            let key = (j, chart[k].map(crate::parse::f32_key), surface::key(normal));
            let idx = if let Some(&id) = cache.get(&key) {
                id
            } else {
                let id = if !used[j] {
                    used[j] = true;
                    out.uvs[j] = chart[k];
                    j as u32
                } else {
                    if let Some(weights) = &mut w {
                        weights.push(weights[j])
                    }
                    source_index.push(j);
                    vertex(&mut out, p[k], chart[k][0], chart[k][1])
                };
                out.normals[id as usize] = normal;
                cache.insert(key, id);
                id
            };
            out.indices.push(idx);
        }
    }
    if !normals {
        // Average area normals across UV seams (both original and newly split)
        // by original smoothing group (position, normal) while keeping hard edges sharp.
        let group = |idx: usize| {
            let src = source_index[idx];
            (surface::key(m.positions[src]), surface::key(m.normals[src]))
        };
        let mut sums = HashMap::<(Point, Point), Vec3>::with_capacity(m.positions.len());
        for &t in out.indices.as_chunks::<3>().0 {
            let a = area(points(&out, t));
            for i in t {
                *sums.entry(group(i as usize)).or_default() += a;
            }
        }
        for (i, n) in out.normals.iter_mut().enumerate() {
            *n = unit(sums[&group(i)], "surface normal")?.into();
        }
    }
    let report = format!(
        "max_snap_m={max:.7} misses=0 uv_source={uv} uv_fallback={fallback} seam_splits={} normal_source={normals} weight_source={}",
        source_index.len() - m.positions.len(),
        high.is_some()
    );
    Ok(Wrapped {
        source_index,
        mesh: out,
        weights: w,
        report,
    })
}

pub(super) fn frames_for(s: &Scene, args: &[&str], cost: usize) -> Res<Vec<Option<(String, f32)>>> {
    match args {
        [] => Ok(vec![None]),
        [clip, steps] => {
            let n = count(steps, 1, 240)?;
            let duration = s.rig.duration(clip)?;
            if cost * (n + 1) > MAX_SAMPLE_WORK {
                return Err("motion sampling budget, reduce steps or simplify the geometry".into());
            }
            Ok((0..=n)
                .map(|i| Some((clip.to_string(), i as f32 / n as f32 * duration)))
                .collect())
        }
        _ => Err("expected [clip intervals]".into()),
    }
}
pub(super) fn sample(s: &Scene, names: &[&str], pose: &Option<(String, f32)>) -> Res<Vec<Draw>> {
    crate::operation::checkpoint()?;
    let draws = names
        .iter()
        .map(|&name| Ok((name.to_string(), source(s, name)?.draw(s))))
        .collect::<Res<Vec<_>>>()?;
    let result = match pose {
        Some((clip, t)) => s.rig.pose_exact(&draws, clip, *t)?,
        None => draws,
    };
    Ok(result.into_iter().map(|(_, d)| d).collect())
}

#[derive(Default)]
struct Fold {
    compression: f32,
    point: Vec3,
}
fn fold(rest: &Mesh, posed: &Mesh) -> Fold {
    let mut best = Fold::default();
    for &t in rest.indices.as_chunks::<3>().0 {
        for k in 0..3 {
            let [i, j] = [t[k], t[(k + 1) % 3]].map(|i| i as usize);
            let p = |m: &Mesh, i: usize| Vec3::from(m.positions[i]);
            let base = p(rest, i).distance(p(rest, j));
            let compression = 1. - p(posed, i).distance(p(posed, j)) / base;
            if compression > best.compression {
                best.compression = compression;
                best.point = (p(posed, i) + p(posed, j)) * 0.5;
            }
        }
    }
    best
}
pub(super) fn silhouette(m: &Mesh, h: &Mesh) -> f32 {
    let mut max = 0f32;
    // Support distances around three orthogonal orthographic silhouettes.
    for axis in 0..3 {
        for k in 0..24 {
            let (s, c) = (TAU * k as f32 / 24.).sin_cos();
            let support = |mesh: &Mesh| {
                mesh.positions
                    .iter()
                    .map(|p| p[axis] * c + p[(axis + 1) % 3] * s)
                    .fold(f32::NEG_INFINITY, f32::max)
            };
            max = max.max((support(m) - support(h)).abs());
        }
    }
    max
}
fn distance(src: &Mesh, dst: &Mesh) -> Res<f32> {
    let tree = Tree::new(dst)?;
    let mut seen = std::collections::HashSet::with_capacity(src.positions.len());
    let mut queries = Vec::with_capacity(src.positions.len() + src.indices.len() / 3);
    for &p in &src.positions {
        if seen.insert(surface::key(p)) {
            queries.push(Vec3::from(p));
        }
    }
    for &tri in src.indices.as_chunks::<3>().0 {
        queries.push(points(src, tri).into_iter().sum::<Vec3>() / 3.);
    }
    tree.max_distance(&queries)
}

pub(super) fn compare(s: &Scene, low: &str, high: &str, opts: &[&str]) -> Res<String> {
    if low == high {
        return Err("compare two distinct meshes".into());
    }
    let a = world_source(s, low)?;
    let b = world_source(s, high)?;
    let cost = [&a, &b]
        .iter()
        .map(|m| m.positions.len() + m.indices.len() / 3)
        .sum::<usize>();
    let frames = frames_for(s, opts, cost * 3)?;
    let (va, vb) = (signed_volume(&a), signed_volume(&b));
    if va <= 0. || vb <= 0. || surface::audit(&a)[0] != 0 || surface::audit(&b)[0] != 0 {
        return Err("deformation comparison needs closed outward meshes".into());
    }
    let (mut sil, mut dev, mut delta, mut loss, mut dense_loss) = (0f32, 0f32, 0f64, 0f64, 0f64);
    let mut worst = (0f32, 0f32, Fold::default(), Fold::default());
    for pose in &frames {
        let d = sample(s, &[low, high], pose)?;
        let (l, h) = (world(&d[0])?, world(&d[1])?);
        let (vl, vh) = (signed_volume(&l), signed_volume(&h));
        if vl <= 0. || vh <= 0. {
            return Err("folded whole mesh or zero posed volume".into());
        }
        loss = loss.max((va - vl) / va);
        dense_loss = dense_loss.max((vb - vh) / vb);
        delta = delta.max((vl - vh).abs() / vh);
        sil = sil.max(silhouette(&l, &h));
        dev = dev.max(distance(&l, &h)?).max(distance(&h, &l)?);
        let (fa, fb) = (fold(&a, &l), fold(&b, &h));
        let f = fa.compression.max(fb.compression);
        if f > worst.0 {
            worst = (f, pose.as_ref().map_or(0., |(_, t)| *t), fa, fb);
        }
    }
    let (_, time, fa, fb) = worst;
    Ok(format!(
        "{low} dense={high} samples={} silhouette_m={sil:.7} surface_m={dev:.7} volume_error_pct={:.5} loss_pct={:.5} dense_loss_pct={:.5} fold_t={time:.6} fold={:?} dense_fold={:?} fold_offset_m={:.7} compression_pct={:.5} dense_compression_pct={:.5}",
        frames.len(),
        delta * 100.,
        loss * 100.,
        dense_loss * 100.,
        fa.point.to_array(),
        fb.point.to_array(),
        fa.point.distance(fb.point),
        fa.compression * 100.,
        fb.compression * 100.
    ))
}

//! Spatial domains for repeat rules. Closed intervals deliberately exclude
//! the duplicate endpoint. Area samples are selected by cumulative world area.
use super::*;
use glam::Mat3;

#[derive(Clone, Copy)]
pub(super) struct Pose {
    pub p: Vec3,
    pub rotation: Quat,
}
pub(super) enum Domain<'a> {
    Path(&'a Curve),
    Boundary(Vec<(f64, Vec3)>, Vec3),
    Radial {
        center: Vec3,
        axis: Vec3,
        x: Vec3,
        r: f32,
        arc: f32,
        start: f32,
    },
    Area {
        triangles: Vec<(f64, [Vec3; 3], Vec3)>,
        edges: Vec<[Vec3; 2]>,
        edge_bvh: Bvh,
    },
}
fn basis(x: Vec3, z: Vec3) -> Quat {
    Quat::from_mat3(&Mat3::from_cols(x, z.cross(x), z)).normalize()
}
fn van_der_corput(mut i: u32, base: u32) -> f64 {
    let mut x = 0.;
    let mut f = 1.;
    while i != 0 {
        f /= base as f64;
        x += (i % base) as f64 * f;
        i /= base;
    }
    x
}
fn contour_edges(r: &[Vec3]) -> impl Iterator<Item = [Vec3; 2]> + '_ {
    (0..r.len()).map(|i| [r[i], r[(i + 1) % r.len()]])
}
impl<'a> Domain<'a> {
    pub fn read(s: &'a Scene, mode: &str, target: &str, o: &Opts) -> Res<Self> {
        match mode {
            "path" => Ok(Self::Path(source(s, target)?)),
            "boundary" => {
                let rings = sections::section(s, target)?.contours();
                let r = &rings[o.count("loop", 0, 0, rings.len() - 1)?];
                let mut d = 0.;
                let mut points = vec![(0., r[0])];
                for [a, b] in contour_edges(r) {
                    d += a.as_dvec3().distance(b.as_dvec3());
                    points.push((d, b));
                }
                Ok(Self::Boundary(points, ring_normal(r)?))
            }
            "radial" => {
                let center = o.vector("center", Vec3::ZERO)?;
                let axis = o
                    .vector("axis", Vec3::Z)?
                    .try_normalize()
                    .ok_or("zero radial axis")?;
                let x = project_axis(
                    o.vector("up", if axis.x.abs() < 0.9 { Vec3::X } else { Vec3::Y })?,
                    axis,
                )?;
                let r = o.number("radius", 1., 1e-6, 1e6)?;
                let arc = o.number("arc", 360., -360., 360.)?.to_radians();
                if arc.abs() < 1e-5 {
                    return Err("zero radial arc".into());
                }
                let start = o.number("start", 0., -360., 360.)?.to_radians();
                Ok(Self::Radial {
                    center,
                    axis,
                    x,
                    r,
                    arc,
                    start,
                })
            }
            "panel" => {
                let section = sections::section(s, target)?;
                let mut edges = vec![];
                for r in section.contours() {
                    edges.extend(contour_edges(&r));
                }
                Self::area(section.panel()?, edges)
            }
            "surface" => {
                let obj = s.get(target)?;
                if obj.tris() > 100_000 {
                    return Err("surface exceeds 100000 faces".into());
                }
                let matrix = object_matrix(obj);
                let flip = matrix.determinant() < 0.;
                let filter = o
                    .opt_vec("normal")?
                    .map(|v| v.try_normalize().ok_or("zero surface direction"))
                    .transpose()?;
                let dot = o.number("cone", 75., 0., 180.)?.to_radians().cos();
                let mut edges = HashMap::new();
                let mut triangles = vec![];
                let avoid =
                    o.number("margin", 0., 0., 1e6)? + o.number("footprint", 0., 0., 1e6)? > 0.;
                for face in obj.mesh.indices.as_chunks::<3>().0 {
                    let mut xyz = face.map(|i| {
                        matrix.transform_point3(Vec3::from(obj.mesh.positions[i as usize]))
                    });
                    if flip {
                        xyz.swap(1, 2);
                    }
                    let [a, b, c] = xyz;
                    let n = (b - a)
                        .cross(c - a)
                        .try_normalize()
                        .ok_or("surface contains a collapsed triangle")?;
                    if filter.is_some_and(|v| v.dot(n) < dot) {
                        continue;
                    }
                    if avoid {
                        for [a, b] in contour_edges(&xyz) {
                            let (i, j) = (surface::key(a.into()), surface::key(b.into()));
                            let key = (i.min(j), i.max(j));
                            let slot = edges.entry(key).or_insert((0, [a, b], n));
                            slot.0 += 1;
                            if slot.2.dot(n) < 0.7 {
                                slot.0 += 1;
                            }
                        }
                    }
                    triangles.push(xyz);
                }
                let edges = edges
                    .into_values()
                    .filter_map(|(n, p, _)| (n != 2).then_some(p))
                    .collect();
                Self::area(triangles, edges)
            }
            _ => Err("expected path, boundary, radial, panel or surface".into()),
        }
    }
    fn area(tris: Vec<[Vec3; 3]>, edges: Vec<[Vec3; 2]>) -> Res<Self> {
        let mut area = 0.;
        let mut triangles = vec![];
        for tri in tris {
            let [a, b, c] = tri.map(|p| p.as_dvec3());
            let n = (b - a).cross(c - a);
            area += 0.5 * n.length();
            triangles.push((area, tri, n.normalize().as_vec3()));
        }
        if area <= 0. || !area.is_finite() {
            return Err("selection has no usable surface area".into());
        }
        let edge_bvh = Bvh::build(edges.len(), |i| {
            (edges[i][0].min(edges[i][1]), edges[i][0].max(edges[i][1]))
        });
        Ok(Self::Area {
            triangles,
            edges,
            edge_bvh,
        })
    }
    pub fn extent(&self) -> (f64, bool) {
        match self {
            Self::Path(c) => (c.length, c.closed),
            Self::Boundary(p, _) => (p.last().unwrap().0, true),
            Self::Radial { arc, r, .. } => (
                (arc.abs() * *r) as f64,
                arc.abs() >= std::f32::consts::TAU - 1e-6,
            ),
            Self::Area { triangles, .. } => (triangles.last().unwrap().0, false),
        }
    }
    pub fn scatter(&self) -> bool {
        matches!(self, Self::Area { .. })
    }
    pub fn path_poses(&self, count: usize, margin: f32, up: Option<Vec3>) -> Res<Vec<Pose>> {
        let (extent, closed) = self.extent();
        let gap = margin as f64 / extent;
        if gap >= 0.5 {
            return Err("margins consume the pattern".into());
        }
        let cycle = closed && gap == 0.;
        let stops = (0..count)
            .map(|i| {
                if count == 1 && !cycle {
                    0.5
                } else {
                    gap + (1. - 2. * gap) * i as f64 / if cycle { count } else { count - 1 } as f64
                }
            })
            .collect::<Vec<_>>();
        match self {
            Self::Path(c) => {
                // Even two opposite placements on a smooth circle need the
                // intervening turn. Transport on the path, independent of
                // the requested number of instances, then read exact stops.
                let q = Quality {
                    chord: (c.length * 0.001).max(1e-8) as f32,
                    angle: 12_f32.to_radians(),
                    level: 1,
                    ppm: 0.,
                };
                let mut all = adaptive(c.stops.clone(), q, |t| Ok(vec![c.at(t)]))?;
                all.extend_from_slice(&stops);
                all.sort_by(f64::total_cmp);
                all.dedup();
                let mut points = Vec::with_capacity(all.len());
                let mut tangents = Vec::with_capacity(all.len());
                for &t in &all {
                    let (p, tan) = c.at_and_tangent(t)?;
                    points.push(p);
                    tangents.push(tan);
                }
                let normals = frames(&tangents, &all, up, closed)?;
                Ok(stops
                    .iter()
                    .map(|&t| {
                        let i = all.partition_point(|&x| x < t);
                        Pose {
                            p: points[i],
                            rotation: basis(tangents[i], normals[i]),
                        }
                    })
                    .collect())
            }
            Self::Boundary(p, n) => Ok(stops
                .iter()
                .map(|&t| {
                    let d = t * extent;
                    let j = p.partition_point(|&(s, _)| s <= d).clamp(1, p.len() - 1);
                    let ((a, v), (b, w)) = (p[j - 1], p[j]);
                    let x = (w - v).normalize();
                    Pose {
                        p: v.lerp(w, ((d - a) / (b - a)) as f32),
                        rotation: basis(x, *n),
                    }
                })
                .collect()),
            Self::Radial {
                center,
                axis,
                x,
                r,
                arc,
                start,
            } => Ok(stops
                .iter()
                .map(|&t| {
                    let dir = Quat::from_axis_angle(*axis, *start + t as f32 * *arc) * *x;
                    Pose {
                        p: *center + dir * *r,
                        rotation: basis(dir, *axis),
                    }
                })
                .collect()),
            Self::Area { .. } => Err("expected a line domain".into()),
        }
    }
    pub fn area_pose(
        &self,
        i: u32,
        up: Option<Vec3>,
        padding: f32,
        work: &mut usize,
    ) -> Res<Option<Pose>> {
        let Self::Area {
            triangles,
            edges,
            edge_bvh,
        } = self
        else {
            return Err("expected surface or panel".into());
        };
        let distance = van_der_corput(i, 2) * triangles.last().unwrap().0;
        let j = triangles
            .partition_point(|tri| tri.0 < distance)
            .min(triangles.len() - 1);
        let (_, [a, b, c], n) = triangles[j];
        let u = van_der_corput(i, 3).sqrt() as f32;
        let v = van_der_corput(i, 5) as f32;
        let p = a * (1. - u) + b * (u * (1. - v)) + c * (u * v);
        if padding > 0. {
            if *work > 12_000_000 {
                return Err("surface margin work limit, narrow the face selection".into());
            }
            let r_sq = padding * padding;
            let mut hit = false;
            edge_bvh.visit_near(p, r_sq, |leaf, _| {
                *work += leaf.len() + 1;
                if leaf
                    .iter()
                    .any(|&ei| seg_dist_sq_3d(p, edges[ei][0], edges[ei][1]) < r_sq)
                {
                    hit = true;
                    return false;
                }
                true
            });
            if hit {
                return Ok(None);
            }
        }
        let x = project_axis(
            up.unwrap_or(if n.x.abs() < 0.9 { Vec3::X } else { Vec3::Y }),
            n,
        )?;
        Ok(Some(Pose {
            p,
            rotation: basis(x, n),
        }))
    }
}

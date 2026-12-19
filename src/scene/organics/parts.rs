//! Parent-local hinges, attachments on deforming triangles, ellipsoid lids,
//! and elastic skin between two independently weighted attachment rings.
use super::*;

#[derive(Clone, Debug)]
enum Socket {
    Frame {
        offset: Vec3,
        pivot: Vec3,
        axis: Vec3,
        angle: f32,
    },
    Patch {
        anchor: Anchor,
        lift: f32,
    },
}
#[derive(Clone, Debug)]
struct Mount {
    parent: String,
    socket: Socket,
    rotation: Quat,
    inherit: bool,
}
#[derive(Clone, Debug)]
struct Lid {
    eye: String,
    upper: bool,
    open: f32,
    blink: f32,
    thickness: f32,
    gap: f32,
    sides: usize,
    bands: usize,
}
#[derive(Debug)]
struct Sleeve {
    guides: [String; 2],
    hosts: [String; 2],
    thickness: f32,
    steps: usize,
    bulge: f32,
}
type Pose = Option<(String, f32)>;

fn uniform(s: &Scene, name: &str) -> Res<Option<Skin>> {
    uniform_skin(
        s,
        name,
        &format!("{name} uses varying skin weights, use patchlink or ring guides"),
    )
}
fn object_delta(s: &Scene, name: &str, pose: &Pose) -> Res<Mat4> {
    let Some((clip, t)) = pose else {
        return Ok(Mat4::IDENTITY);
    };
    if !s.rig.is_bound(name) {
        return Ok(Mat4::IDENTITY);
    }
    let d = source(s, name)?.draw(s);
    // Evaluate the real terminal frame even on looping clips. A nonuniform
    // corrective cannot be represented by a single assembly transform.
    let transforms = s.rig.surface_matrices(name, &d, clip, *t)?;
    let first = *transforms.first().ok_or("empty linked mesh")?;
    if transforms.iter().any(|&x| x != first) {
        return Err(format!(
            "{name} deforms nonuniformly, use patchlink or ring guides"
        ));
    }
    let m = first * d.matrix.inverse();
    if !m.is_finite() || !m.inverse().is_finite() {
        return Err("singular attachment pose".into());
    }
    Ok(m)
}
fn rotation(m: Mat4) -> Res<Quat> {
    let x = unit(m.transform_vector3(Vec3::X), "frame X")?;
    let y = m.transform_vector3(Vec3::Y);
    let z = unit(x.cross(y), "frame Z")?;
    Ok(Quat::from_mat3(&Mat3::from_cols(x, z.cross(x), z)).normalize())
}

impl State {
    pub(super) fn mount(&mut self, s: &mut Scene, name: &str, args: &[&str], op: &str) -> Res<()> {
        source(s, name)?;
        if op == "organhinge" {
            let [degrees] = args else {
                return Err("use help organhinge".into());
            };
            let mut m = self.get::<Mount>(name)?.clone();
            let Socket::Frame { angle, .. } = &mut m.socket else {
                return Err("patchlink has no hinge".into());
            };
            *angle = crate::parse::number(degrees, "number")?.to_radians();
            return self.register(s, name, m, None);
        }
        let [parent, p, opts @ ..] = args else {
            return Err(format!("use help {op}"));
        };
        let (socket, o) = if op == "patchlink" {
            let o = Options::new(opts, &["lift", "rot", "inherit"])?;
            let mesh = world_source(s, parent)?;
            let anchor = Tree::new(&mesh)?.nearest(xyz(p)?)?.anchor;
            (
                Socket::Patch {
                    anchor,
                    lift: o.num("lift", 0., -1e6, 1e6)?,
                },
                o,
            )
        } else {
            let o = Options::new(opts, &["rot", "pivot", "axis", "angle", "inherit"])?;
            if let Some(mark) = parent.strip_prefix('@') {
                self.frame(mark)?;
            } else {
                source(s, parent)?;
            }
            let offset = xyz(p)?;
            let pivot = o.vector("pivot", offset)?;
            let axis = unit(o.vector("axis", Vec3::X)?, "hinge axis")?;
            (
                Socket::Frame {
                    offset,
                    pivot,
                    axis,
                    angle: o.num("angle", 0., -1e6, 1e6)?.to_radians(),
                },
                o,
            )
        };
        let g = Mount {
            parent: parent.to_string(),
            socket,
            rotation: euler(o.vector("rot", Vec3::ZERO)?),
            inherit: o.flag("inherit", true)?,
        };
        self.register(s, name, g, None)
    }
    pub(super) fn lid(&mut self, s: &mut Scene, name: &str, args: &[&str]) -> Res<()> {
        let [eye, which, open, thickness, opts @ ..] = args else {
            return Err("use help eyelid".into());
        };
        let o = Options::new(opts, &["gap", "blink", "sides", "bands", "mat"])?;
        let upper = match *which {
            "upper" => true,
            "lower" => false,
            _ => return Err("expected upper or lower eyelid".into()),
        };
        let g = Lid {
            eye: eye.to_string(),
            upper,
            open: range(open, 0., 75.)?.to_radians(),
            blink: o.num("blink", 0., 0., 1.)?,
            thickness: length(thickness)?,
            gap: o.num("gap", 0.0005, 0., 1e6)?,
            sides: o.int("sides", 24, 6, 96)?,
            bands: o.int("bands", 8, 2, 48)?,
        };
        self.register(s, name, g, o.get("mat"))
    }
    pub(super) fn blink(&mut self, s: &mut Scene, eye: &str, args: &[&str]) -> Res<()> {
        let [amount] = args else {
            return Err("use help eyeblink".into());
        };
        let blink = range(amount, 0., 1.)?;
        let mut changed = vec![];
        for (name, n) in &mut self.nodes {
            if let Some(g) = (&*n.generator as &dyn Any).downcast_ref::<Lid>()
                && g.eye == eye
            {
                n.generator = Arc::new(Lid { blink, ..g.clone() });
                changed.push(name.clone());
            }
        }
        if changed.is_empty() {
            return Err("no eyelids on this eye".into());
        }
        self.rebuild(s, changed, true)
    }
    pub(super) fn sleeve(&mut self, s: &mut Scene, name: &str, args: &[&str]) -> Res<()> {
        let [a, b, thickness, opts @ ..] = args else {
            return Err("use help skinbridge".into());
        };
        let o = Options::new(opts, &["steps", "bulge", "mat"])?;
        let owner = |id: &str| {
            self.guides
                .get(id)
                .filter(|g| g.ring)
                .map(|g| g.host.clone())
                .ok_or("expected a loop guide")
        };
        let g = Sleeve {
            guides: [a.to_string(), b.to_string()],
            hosts: [owner(a)?, owner(b)?],
            thickness: length(thickness)?,
            steps: o.int("steps", 4, 1, 64)?,
            bulge: o.num("bulge", 0., -1e6, 1e6)?,
        };
        self.register(s, name, g, o.get("mat"))
    }
    pub(super) fn fit(&self, s: &Scene, name: &str, args: &[&str]) -> Res<String> {
        self.current(s, name)?;
        let (clip, opts) = terms(args);
        let o = Options::new(opts, &["gap", "angle", "strict"])?;
        let threshold = o.num("gap", 0.0001, 0., 1e6)?;
        let angle = o.num("angle", 0.1, 0., 180.)?;
        let mut gap = 0f32;
        let mut degrees = 0f32;
        let child = source(s, name)?;
        let mut cost = child.tris();
        let mount = self.get::<Mount>(name).ok();
        let sleeve = self.get::<Sleeve>(name).ok();
        if let Some(m) = mount
            && !m.parent.starts_with('@')
        {
            cost += source(s, &m.parent)?.tris();
        }
        if let Some(g) = sleeve {
            for id in &g.hosts {
                cost += source(s, id)?.tris();
            }
        }
        let frames = retopo::frames_for(s, clip, cost)?;
        if let Some(m) = mount {
            for pose in &frames {
                let (expected, q, _) = m.solve(s, self, pose)?;
                let delta = object_delta(s, name, pose)?;
                let actual = delta.transform_point3(child.position);
                gap = gap.max(actual.distance(expected));
                let a = unit(
                    delta.transform_vector3(child.rotation * Vec3::NEG_Y),
                    "pupil direction",
                )?;
                let b = q * Vec3::NEG_Y;
                degrees = degrees.max(a.cross(b).length().atan2(a.dot(b)).to_degrees());
            }
        } else if let Some(g) = sleeve {
            let ordered = g.rings(s, self)?;
            let cols = ordered[0].len() + 1;
            let ids = [name, g.hosts[0].as_str(), g.hosts[1].as_str()];
            for pose in &frames {
                let d = retopo::sample(s, &ids, pose)?;
                let mesh = world(&d[0])?;
                for k in 0..2 {
                    let source = world(&d[k + 1])?;
                    for (j, anchor) in ordered[k].iter().enumerate() {
                        let idx = k * g.steps * cols + j;
                        let p = mesh.positions.get(idx).ok_or("changed sleeve topology")?;
                        gap = gap.max(Vec3::from(*p).distance(anchor.point(&source)?));
                    }
                }
            }
        } else {
            return Err("organfit expects a linked part or skinbridge".into());
        }
        let answer = format!(
            "{name} samples={} max_gap_m={gap:.8} axis_error_deg={degrees:.6} attached={}",
            frames.len(),
            gap <= threshold && degrees <= angle
        );
        if o.flag("strict", false)? && (gap > threshold || degrees > angle) {
            return Err(answer);
        }
        Ok(answer)
    }
}
impl Mount {
    fn solve(&self, s: &Scene, st: &State, pose: &Pose) -> Res<(Vec3, Quat, Option<Skin>)> {
        let (p, q, w) = match self.socket {
            Socket::Frame {
                offset,
                pivot,
                axis,
                angle,
            } => {
                let h = Quat::from_axis_angle(axis, angle);
                let p = pivot + h * (offset - pivot);
                if let Some(mark) = self.parent.strip_prefix('@') {
                    let (origin, q) = st.frame(mark)?;
                    (origin + q * p, q * h, None)
                } else {
                    let parent = source(s, &self.parent)?;
                    let delta = object_delta(s, &self.parent, pose)?;
                    let world = delta * parent.draw(s).matrix;
                    let w = if self.inherit {
                        uniform(s, &self.parent)?
                    } else {
                        None
                    };
                    (
                        world.transform_point3(p),
                        rotation(delta)? * parent.rotation * h,
                        w,
                    )
                }
            }
            Socket::Patch { anchor, lift } => {
                let d = retopo::sample(s, &[&self.parent], pose)?;
                let m = world(&d[0])?;
                let anchor = anchor.resolve(&m, &mut None)?;
                let center = anchor.point(&m)?;
                let z = anchor.normal(&m)?;
                let [a, b, _] = points(&m, anchor.tri);
                let x = unit(b - a - z * z.dot(b - a), "patch frame")?;
                let q = Quat::from_mat3(&Mat3::from_cols(x, z.cross(x), z)).normalize();
                let w = if self.inherit {
                    skin(s, &self.parent)?.map(|w| anchor.skin(&w))
                } else {
                    None
                };
                (center + z * lift, q, w)
            }
        };
        Ok((p, (q * self.rotation).normalize(), w))
    }
}
impl Generator for Mount {
    fn inputs(&self) -> Vec<String> {
        vec![self.parent.clone()]
    }
    fn mounted(&self) -> bool {
        true
    }
    fn build(&self, s: &Scene, st: &State, name: &str) -> Res<Product> {
        let (p, q, w) = self.solve(s, st, &None)?;
        let mode = match self.socket {
            Socket::Frame { angle, .. } => format!("hinge_deg={:.5}", angle.to_degrees()),
            Socket::Patch { anchor, .. } => {
                format!("patch={:?} bary={:?}", anchor.tri, anchor.bary.to_array())
            }
        };
        let report = format!(
            "attachment parent={} {mode} pivot={:?} forward={:?}",
            self.parent,
            p.to_array(),
            (q * Vec3::NEG_Y).to_array()
        );
        let count = s.get(name)?.mesh.positions.len();
        Ok(Product {
            mesh: None,
            weights: w.map(|v| vec![v; count]),
            frame: Some((p, q)),
            report,
            roots: None,
        })
    }
}
impl Generator for Lid {
    fn inputs(&self) -> Vec<String> {
        vec![self.eye.clone()]
    }
    fn build(&self, s: &Scene, _st: &State, _name: &str) -> Res<Product> {
        let eye = source(s, &self.eye)?;
        let (lo, hi) = bounds(&eye.mesh);
        let center = eye.draw(s).matrix.transform_point3((lo + hi) * 0.5);
        let radii = (hi - lo) * 0.5 * eye.scale.abs();
        if radii.min_element() < 1e-6 {
            return Err("eyelid needs a round or ellipsoidal eye".into());
        }
        let rim = self.open * (1. - self.blink);
        let top = 85f32.to_radians();
        // Inscribe the inner triangles outside the analytical ellipsoid,
        // accounting for chord sag in both parameter directions.
        let chord = 1.
            / ((PI * 0.5 / self.sides as f32).cos()
                * ((top - rim) * 0.5 / self.bands as f32).cos());
        let mut a = vec![];
        let mut b = vec![];
        for j in 0..=self.bands {
            let t = if self.upper { j } else { self.bands - j } as f32 / self.bands as f32;
            let lat = (rim + (top - rim) * t) * if self.upper { 1. } else { -1. };
            for i in 0..=self.sides {
                let u = (i as f32 / self.sides as f32 - 0.5) * PI;
                let r = Vec3::new(u.sin() * lat.cos(), -u.cos() * lat.cos(), lat.sin());
                let n = unit(r / radii, "eyelid normal")?;
                let p = center + eye.rotation * (r * radii * chord + n * self.gap);
                a.push(p + eye.rotation * n * self.thickness);
                b.push(p);
            }
        }
        let mut m = Mesh::default();
        shell(&mut m, self.sides, self.bands, &a, &b)?;
        set_normals(&mut m)?;
        let weights = uniform(s, &self.eye)?.map(|w| vec![w; m.positions.len()]);
        let report = format!(
            "lid eye={} upper={} blink={} opening_deg={:.5} gap_m={} thickness_m={}",
            self.eye,
            self.upper,
            self.blink,
            rim.to_degrees(),
            self.gap,
            self.thickness
        );
        Ok(Product::solid(m, weights, report))
    }
}

impl Sleeve {
    fn rings(&self, s: &Scene, st: &State) -> Res<[Vec<Anchor>; 2]> {
        let mut rings = [vec![], vec![]];
        let mut positions = [vec![], vec![]];
        for i in 0..2 {
            let g = st.guide(&self.guides[i], &self.hosts[i])?;
            if !g.ring {
                return Err("skinbridge needs closed ring guides".into());
            }
            let m = world_source(s, &self.hosts[i])?;
            rings[i] = g.resolved(&m)?;
            positions[i] = rings[i].iter().map(|a| a.point(&m)).collect::<Res<_>>()?;
        }
        let n = rings[0].len();
        if n != rings[1].len() {
            return Err("skinbridge needs equal sample counts".into());
        }
        let centers = [0, 1].map(|i| ring_center(&positions[i]));
        let axis = unit(centers[1] - centers[0], "joint length")?;
        for i in 0..2 {
            if unit(ring_normal(&positions[i]), "attachment ring")?.dot(axis) < 0. {
                rings[i].reverse();
                positions[i].reverse();
            }
        }
        let turn = align_ring_rotation(&positions[0], &positions[1]);
        rings[1].rotate_left(turn);
        Ok(rings)
    }
}
impl Generator for Sleeve {
    fn inputs(&self) -> Vec<String> {
        self.hosts
            .iter()
            .cloned()
            .chain(self.guides.iter().map(|g| format!("%{g}")))
            .collect()
    }
    fn build(&self, s: &Scene, st: &State, _name: &str) -> Res<Product> {
        let rings = self.rings(s, st)?;
        let n = rings[0].len();
        let sources = [
            world_source(s, &self.hosts[0])?,
            world_source(s, &self.hosts[1])?,
        ];
        let weights = [skin(s, &self.hosts[0])?, skin(s, &self.hosts[1])?];
        if weights[0].is_some() != weights[1].is_some() {
            return Err("bind both ends of the bridge or neither".into());
        }
        let mut rows = [Vec::with_capacity(n), Vec::with_capacity(n)];
        for i in 0..2 {
            for a in &rings[i] {
                rows[i].push(a.point(&sources[i])?);
            }
        }
        let centers = [0, 1].map(|i| rows[i].iter().sum::<Vec3>() / n as f32);
        let mut m = Mesh::default();
        let mut skin = weights[0].as_ref().map(|_| vec![]);
        let bands = 2 * (self.steps + 1);
        for j in 0..=bands {
            let k = j % bands;
            let inner = k > self.steps;
            let station = if inner { bands - 1 - k } else { k };
            let u = station as f32 / self.steps as f32;
            let c = centers[0].lerp(centers[1], u);
            let bulge = if station == 0 || station == self.steps {
                0.
            } else {
                self.bulge * (PI * u).sin()
            };
            for i in 0..=n {
                let col = i % n;
                let p = rows[0][col].lerp(rows[1][col], u);
                let offset = bulge - if inner { self.thickness } else { 0. };
                if p.distance(c) + offset <= 1e-6 {
                    return Err("skinbridge wall crosses its center".into());
                }
                let v = vertex(
                    &mut m,
                    p + unit(p - c, "ring radius")? * offset,
                    i as f32 / n as f32,
                    1. - j as f32 / bands as f32,
                );
                if let Some(w) = &mut skin {
                    w.push(mix_skin([0, 1].map(|k| {
                        (
                            rings[k][col].skin(weights[k].as_ref().unwrap()),
                            if k == 0 { 1. - u } else { u },
                        )
                    })));
                }
                if j > 0 && i > 0 {
                    let stride = n as u32 + 1;
                    quad(&mut m, [v - stride - 1, v - stride, v, v - 1]);
                }
            }
        }
        set_normals(&mut m)?;
        let cols = n + 1;
        for j in 0..=bands {
            let a = j * cols;
            let seam = unit(
                Vec3::from(m.normals[a]) + Vec3::from(m.normals[a + n]),
                "skinbridge seam",
            )?
            .into();
            m.normals[a] = seam;
            m.normals[a + n] = seam;
        }
        for i in 0..=n {
            let b = bands * cols + i;
            let seam = unit(
                Vec3::from(m.normals[i]) + Vec3::from(m.normals[b]),
                "skinbridge seam",
            )?
            .into();
            m.normals[i] = seam;
            m.normals[b] = seam;
        }
        if signed_volume(&m) <= 0. {
            return Err("inverted joint sleeve".into());
        }
        Ok(Product::solid(
            m,
            skin,
            format!(
                "skinbridge rings={}/{} sides={n} bands={} thickness_m={}",
                self.guides[0], self.guides[1], self.steps, self.thickness
            ),
        ))
    }
}

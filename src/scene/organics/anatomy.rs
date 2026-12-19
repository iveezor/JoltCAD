//! Local bone frames, transported muscle cross-sections and support loops.
use super::*;

#[derive(Clone, Debug)]
pub(super) struct Mark {
    parent: Option<String>,
    offset: Vec3,
    rotation: Quat,
}
#[derive(Clone, Debug)]
pub(super) struct Section {
    pub mark: String,
    rx: f32,
    ry: f32,
    roll: f32,
    support: f32,
}
#[derive(Debug)]
struct Muscle {
    rings: Vec<String>,
    sides: usize,
    volume: Option<f32>,
}
impl State {
    pub(super) fn frame(&self, mark: &str) -> Res<(Vec3, Quat)> {
        let mut current = Some(mark);
        let mut seen = 0;
        let (mut p, mut q) = (Vec3::ZERO, Quat::IDENTITY);
        while let Some(id) = current {
            if seen >= 128 {
                return Err("cycle or more than 128 linked landmarks".into());
            }
            let m = self
                .landmarks
                .get(id)
                .ok_or_else(|| format!("unknown landmark {id:.64}"))?;
            p = m.offset + m.rotation * p;
            q = (m.rotation * q).normalize();
            current = m.parent.as_deref();
            seen += 1;
        }
        if !valid(p) {
            return Err("landmark out of range".into());
        }
        Ok((p, q))
    }
    pub(super) fn set_mark(
        &mut self,
        name: &str,
        parent: &str,
        p: Vec3,
        r: Vec3,
    ) -> Res<Vec<String>> {
        if name == "-" || self.rings.contains_key(name) {
            return Err("use a unique landmark ID other than -".into());
        }
        if parent != "-" {
            self.frame(parent)?;
        }
        self.landmarks.insert(
            name.into(),
            Mark {
                parent: (parent != "-").then(|| parent.into()),
                offset: p,
                rotation: euler(r),
            },
        );
        self.frame(name)?;
        let mut children: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (id, mark) in &self.landmarks {
            if let Some(parent) = mark.parent.as_deref() {
                children.entry(parent).or_default().push(id);
            }
        }
        let mut changed = BTreeSet::new();
        let mut stack = vec![name];
        while let Some(mark) = stack.pop() {
            self.frame(mark)?;
            changed.insert(mark);
            if let Some(kids) = children.get(mark) {
                stack.extend(kids);
            }
        }
        let mut controls = changed.iter().map(|m| format!("@{m}")).collect::<Vec<_>>();
        for (id, r) in &self.rings {
            if changed.contains(r.mark.as_str()) {
                controls.push(format!("#{id}"));
            }
        }
        Ok(controls)
    }
    pub(super) fn set_ring(
        &mut self,
        name: &str,
        mark: &str,
        x: &str,
        y: &str,
        rest: &[&str],
    ) -> Res<()> {
        if self.landmarks.contains_key(name) {
            return Err("a landmark already uses this ring ID".into());
        }
        self.frame(mark)?;
        let o = Options::new(rest, &["roll", "support"])?;
        self.rings.insert(
            name.into(),
            Section {
                mark: mark.into(),
                rx: length(x)?,
                ry: length(y)?,
                roll: o.num("roll", 0., -3600., 3600.)?.to_radians(),
                support: o.num("support", 0., 0., 1e6)?,
            },
        );
        Ok(())
    }
    pub(super) fn anatomy(&self, name: &str) -> Res<String> {
        if let Some(r) = self.rings.get(name) {
            let (p, _) = self.frame(&r.mark)?;
            return Ok(format!(
                "{name} landmark={} center={:?} radii={},{} roll={} support_m={}",
                r.mark,
                p.to_array(),
                r.rx,
                r.ry,
                r.roll.to_degrees(),
                r.support
            ));
        }
        let (p, q) = self.frame(name)?;
        let m = &self.landmarks[name];
        Ok(format!(
            "{name} parent={} offset={:?} world={:?} forward={:?} up={:?}",
            m.parent.as_deref().unwrap_or("-"),
            m.offset.to_array(),
            p.to_array(),
            (q * Vec3::NEG_Y).to_array(),
            (q * Vec3::Z).to_array()
        ))
    }
    pub(super) fn muscle(&mut self, s: &mut Scene, name: &str, n: &str, args: &[&str]) -> Res<()> {
        let (rings, rest) = terms(args);
        let o = Options::new(rest, &["volume", "mat"])?;
        let g = Muscle {
            rings: names(rings, 2, 128)?,
            sides: count(n, 4, 128)?,
            volume: o.get("volume").map(length).transpose()?,
        };
        self.register(s, name, g, o.get("mat"))
    }
}

impl Generator for Muscle {
    fn inputs(&self) -> Vec<String> {
        self.rings.iter().map(|r| format!("#{r}")).collect()
    }
    fn build(&self, _s: &Scene, st: &State, _name: &str) -> Res<Product> {
        let sections = self
            .rings
            .iter()
            .map(|name| {
                st.rings
                    .get(name)
                    .ok_or_else(|| format!("missing bodyring {name}"))
            })
            .collect::<Res<Vec<_>>>()?;
        let centers = sections
            .iter()
            .map(|r| Ok(st.frame(&r.mark)?.0))
            .collect::<Res<Vec<_>>>()?;
        let (_, first) = st.frame(&sections[0].mark)?;
        let basis = frames(&centers, first * Vec3::X)?;
        let mut stations = vec![];
        for (i, (&r, &p)) in sections.iter().zip(&centers).enumerate() {
            if i > 0 && r.support + sections[i - 1].support >= p.distance(centers[i - 1]) * 0.96 {
                return Err("joint support loops overlap".into());
            }
            let [x, y, z] = basis[i];
            let (s, c) = r.roll.sin_cos();
            let u = (x * c + y * s) * r.rx;
            let v = (y * c - x * s) * r.ry;
            if r.support > 0. && i > 0 {
                stations.push((p - z * r.support, u, v))
            }
            stations.push((p, u, v));
            if r.support > 0. && i + 1 < sections.len() {
                stations.push((p + z * r.support, u, v))
            }
        }
        let build = |scale: f32| -> Res<Mesh> {
            let rows = stations
                .iter()
                .map(|&(p, u, v)| {
                    (0..self.sides)
                        .map(|i| {
                            let (s, c) = (TAU * i as f32 / self.sides as f32).sin_cos();
                            p + (u * c + v * s) * scale
                        })
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>();
            for j in 1..rows.len() {
                let axis = stations[j].0 - stations[j - 1].0;
                for i in 0..self.sides {
                    let step = rows[j][i] - rows[j - 1][i];
                    if step.dot(axis) <= 0. {
                        return Err(format!(
                            "mass folds at ring {j}, widen the bend or reduce radius"
                        ));
                    }
                }
            }
            loft(&rows, None)
        };
        let mut scale = 1.;
        let mut m = build(scale)?;
        let raw = signed_volume(&m);
        let target = self.volume.map_or(raw, f64::from);
        for _ in 0..10 {
            let ratio = target / signed_volume(&m);
            if (ratio - 1.).abs() < 1e-5 {
                break;
            }
            scale *= ratio.sqrt() as f32;
            if !(1e-4..=1e4).contains(&scale) {
                return Err("volume target outside feasible scale".into());
            }
            m = build(scale)?;
        }
        let volume = signed_volume(&m);
        let error = (volume - target).abs() / target;
        if !error.is_finite() || error > 1e-4 {
            return Err("volume target does not converge".into());
        }
        Ok(Product::solid(
            m,
            None,
            format!(
                "muscle sections={} joint_loops={} sides={} volume_m3={volume:.8} target_m3={target:.8} error_pct={:.6} radius_scale={scale:.6}",
                sections.len(),
                stations.len() - sections.len(),
                self.sides,
                error * 100.
            ),
        ))
    }
}

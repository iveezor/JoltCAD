//! Shared surface coordinates for scales and groom roots. A control point
//! remains the same barycentric point until its guide is explicitly redrawn.
use super::*;

/// Linear guide-coordinate field. A scalar applies over the whole guide.
#[derive(Clone, Copy, Debug)]
pub(super) struct Ramp(pub f32, pub f32);
impl Ramp {
    pub fn at(self, t: f32) -> f32 {
        self.0 * (1. - t) + self.1 * t
    }
}
impl Options<'_> {
    pub(super) fn ramp(&self, key: &str, default: f32, min: f32, max: f32) -> Res<Ramp> {
        let Some(s) = self.get(key) else {
            return Ok(Ramp(default, default));
        };
        let (a, b) = s.split_once(',').unwrap_or((s, s));
        let unit = if key == "spacing" {
            ", counted in widths"
        } else {
            ""
        };
        let end = |x| range(x, min, max).map_err(|e| format!("{key}: {e}{unit}"));
        Ok(Ramp(end(a)?, end(b)?))
    }
}

#[derive(Clone, Debug)]
pub(super) struct Layout {
    pub host: String,
    pub guide: String,
    pub count: usize,
    pub rows: usize,
    pub width: f32,
    pub end: f32,
    pub spacing: Ramp,
    pub curve: f32,
    pub avoid: Vec<String>,
    pub seed: u32,
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Root {
    seed: Anchor,
    pub anchor: Anchor,
    pub p: Vec3,
    pub n: Vec3,
    pub tangent: Vec3,
    pub f: f32,
    pub size: f32,
    pub curvature: f32,
    pub weight: Option<Skin>,
    pub index: usize,
    pub active: bool,
}
#[derive(Clone, Debug)]
pub(super) struct Roots {
    pub guide: String,
    control: Arc<[Anchor]>,
    pub samples: Vec<Root>,
    pub count: usize,
}

#[derive(Debug)]
struct Plates {
    layout: Layout,
    overlap: Ramp,
    direction: Ramp,
    height: f32,
    scale: bool,
}
pub(super) fn random(index: usize, seed: u32) -> f32 {
    (crate::parse::mix32((index as u32).wrapping_add(seed.wrapping_mul(1013904223))) >> 8) as f32
        / 16777216.
}

impl Layout {
    pub fn parse(host: &str, guide: &str, n: &str, width: &str, o: &Options) -> Res<Self> {
        let count = count(n, 2, 512)?;
        let rows = o.int("rows", 1, 1, 32)?;
        let width = length(width)?;
        let end = o.num("end", width, 1e-6, 1e6)?;
        if count * rows > 2048 {
            return Err("growth limit is 2048 roots".into());
        }
        id(host)?;
        id(guide)?;
        Ok(Self {
            host: host.into(),
            guide: guide.into(),
            count,
            rows,
            width,
            end,
            spacing: o.ramp("spacing", 1., 0.05, 10.)?,
            curve: o.num("curve", 0.6, 0., 10.)?,
            avoid: o.list("avoid")?,
            seed: o.int("seed", 1, 0, u32::MAX as usize)? as u32,
        })
    }
    pub fn inputs(&self) -> Vec<String> {
        [self.host.clone(), format!("%{}", self.guide)]
            .into_iter()
            .chain(self.avoid.iter().map(|id| format!("~{id}")))
            .collect()
    }
    pub fn roots(
        &self,
        s: &Scene,
        st: &State,
        name: &str,
        reach: impl Fn(f32) -> f32,
        stagger: bool,
    ) -> Res<Roots> {
        let guide = st.guide(&self.guide, &self.host)?;
        let m = world_source(s, &self.host)?;
        let path = guide.path(&m)?;
        let rail = Polyline::new(&path, guide.ring)?;
        let tree = Tree::new(&m)?;
        let weights = skin(s, &self.host)?;
        let masks = st.zones(&self.avoid, &self.host, &m)?;
        let prior = st
            .nodes
            .get(name)
            .and_then(|n| n.roots.as_deref())
            .filter(|r| {
                Arc::ptr_eq(&r.control, &guide.anchors) && r.samples.len() == self.rows * self.count
            });
        let mut samples = Vec::with_capacity(self.rows * self.count);
        // The requested count fixes both ends. Integrate width times spacing
        // to allocate arclength to the intervening samples. The integrand is
        // quadratic, so Simpson's rule is exact up to floating point rounding.
        let width = Ramp(self.width, self.end);
        let step = |u| width.at(u) * self.spacing.at(u);
        let integrated = |u: f32| u * (step(0.) + 4. * step(u * 0.5) + step(u));
        let total = integrated(1.);
        for row in 0..self.rows {
            let mut last = None;
            for col in 0..self.count {
                let index = row * self.count + col;
                let offset = if stagger && row % 2 == 1 { 0.5 } else { 0. };
                let f = if guide.ring {
                    (col as f32 + offset) / self.count as f32
                } else {
                    (col as f32 + offset) / (self.count as f32 - 1. + 2. * offset)
                };
                let t = integrated(f) / total;
                let (point, dir) = rail.sample(t);
                let diameter = width.at(f);
                let seed = if let Some(old) = prior {
                    old.samples[index].seed
                } else {
                    let center = tree.nearest(point)?;
                    let normal = center.anchor.normal(&m)?;
                    let side = unit(normal.cross(dir), "guide cross direction")?;
                    let band = row as f32 - 0.5 * (self.rows - 1) as f32;
                    tree.nearest(center.point + side * (band * diameter * self.spacing.at(f)))?
                        .anchor
                };
                let anchor = seed.reproject(&tree)?;
                let p = anchor.point(&m)?;
                let n = anchor.normal(&m)?;
                if last.is_some_and(|q: Vec3| p.distance(q) < 1e-7) {
                    return Err("growth roots coincide, reduce rows or count".into());
                }
                last = Some(p);
                let tangent = unit(dir - n * n.dot(dir), "guide tangent")?;
                let tri = points(&m, anchor.tri);
                let normals = anchor.tri.map(|i| Vec3::from(m.normals[i as usize]));
                let mut curvature = 0.;
                for i in 0..3 {
                    let j = (i + 1) % 3;
                    curvature +=
                        normals[i].distance(normals[j]) / tri[i].distance(tri[j]).max(1e-7);
                }
                curvature /= 3.;
                let size = diameter / (1. + self.curve * curvature * diameter).min(3.);
                let active = true;
                samples.push(Root {
                    seed,
                    anchor,
                    p,
                    n,
                    tangent,
                    f,
                    size,
                    curvature,
                    weight: weights.as_ref().map(|w| anchor.skin(w)),
                    index,
                    active,
                });
            }
        }
        // Triangle-to-triangle curvature can jump at a support loop. Smooth
        // the size field along each row and retain the requested taper sign.
        for row in samples.chunks_exact_mut(self.count) {
            let raw = row.iter().map(|r| r.size).collect::<Vec<_>>();
            let mut previous = None;
            for (i, r) in row.iter_mut().enumerate() {
                let at =
                    |k: isize| raw[(i as isize + k).clamp(0, self.count as isize - 1) as usize];
                let diameter = width.at(r.f);
                let mut size = ((at(-1) + 2. * at(0) + at(1)) * 0.25).min(diameter);
                if let Some((prev, nominal)) = previous {
                    let limit = prev * f32::powf(diameter / nominal, 0.2);
                    if self.end < self.width {
                        size = size.min(limit);
                    }
                    if self.end > self.width {
                        size = size.max(limit);
                    }
                }
                r.size = size;
                r.active = !masks
                    .iter()
                    .any(|mask| mask.excludes(r.p, size * reach(r.f)));
                previous = Some((size, diameter));
            }
        }
        Ok(Roots {
            guide: self.guide.clone(),
            control: guide.anchors.clone(),
            samples,
            count: self.count,
        })
    }
}
impl State {
    pub(super) fn plates(&mut self, s: &mut Scene, name: &str, args: &[&str]) -> Res<()> {
        let [host, guide, n, width, rest @ ..] = args else {
            return Err("use help plating".into());
        };
        let o = Options::new(
            rest,
            &[
                "rows",
                "end",
                "spacing",
                "curve",
                "avoid",
                "overlap",
                "direction",
                "height",
                "shape",
                "mat",
            ],
        )?;
        let g = Plates {
            layout: Layout::parse(host, guide, n, width, &o)?,
            overlap: o.ramp("overlap", 0.15, 0., 0.75)?,
            direction: o.ramp("direction", 0., -360., 360.)?,
            height: o.num("height", 0.12, 0.01, 0.6)?,
            scale: match o.get("shape") {
                None | Some("plate") => false,
                Some("scale") => true,
                _ => return Err("shape needs scale or plate".into()),
            },
        };
        self.register(s, name, g, o.get("mat"))
    }
    pub(super) fn root_info(&self, s: &Scene, name: &str, i: &str) -> Res<String> {
        let r = self
            .current(s, name)?
            .roots
            .as_ref()
            .ok_or("no growth roots")?;
        let i = count(i, 0, r.samples.len() - 1)?;
        let a = r.samples[i];
        let extra = if let Ok(g) = self.get::<Plates>(name) {
            format!(
                "spacing={} direction_deg={} overlap={}",
                g.layout.spacing.at(a.f),
                g.direction.at(a.f),
                g.overlap.at(a.f)
            )
        } else {
            self.groom_fields(name, &a)?
        };
        Ok(format!(
            "{name} guide={} root={i} row={} active={} xyz={:?} tangent={:?} normal={:?} vertices={:?} bary={:?} size_m={:.7} curvature={:.6} weighted={} {extra}",
            r.guide,
            i / r.count,
            a.active,
            a.p.to_array(),
            a.tangent.to_array(),
            a.n.to_array(),
            a.anchor.tri,
            a.anchor.bary.to_array(),
            a.size,
            a.curvature,
            a.weight.is_some()
        ))
    }
}

impl Generator for Plates {
    fn inputs(&self) -> Vec<String> {
        self.layout.inputs()
    }
    fn build(&self, s: &Scene, st: &State, name: &str) -> Res<Product> {
        let reach = |f| {
            let overlap = self.overlap.at(f);
            let ratio = 1. / (1. - overlap);
            let height = self.height * (1. + overlap);
            (0.8 * ratio).max((0.25 * ratio * ratio + 0.335 + height * height).sqrt())
        };
        let roots = self.layout.roots(s, st, name, reach, true)?;
        let mut m = Mesh::default();
        let mut weights = roots.samples[0].weight.map(|_| vec![]);
        let mut active = 0;
        let mut min = f32::INFINITY;
        let mut max = 0f32;
        for r in roots.samples.iter().filter(|r| r.active) {
            let overlap = self.overlap.at(r.f);
            let x = Quat::from_axis_angle(r.n, self.direction.at(r.f).to_radians()) * r.tangent;
            let y = r.n.cross(x);
            let mut front = Vec::with_capacity(25);
            let mut back = Vec::with_capacity(25);
            let width = r.size;
            let length = width / (1. - overlap);
            let height = width * self.height;
            for j in 0..=4 {
                let v = j as f32 * 0.5 - 1.;
                for i in 0..=4 {
                    let u = i as f32 * 0.5 - 1.;
                    let profile = if self.scale {
                        (1. - 0.92 * u * u).sqrt() * (1. - 0.15 * u)
                    } else {
                        1. - 0.78 * u.max(0.) - 0.22 * (-u).max(0.)
                    };
                    let offset = x * (u * length * 0.5) + y * (v * profile * width * 0.5);
                    let lift = height * overlap * u;
                    let base = r.p + offset + r.n * lift;
                    // The central underside point touches the exact skin anchor.
                    let crown = if self.scale {
                        (1. - v * v) * (1. - u * u)
                    } else {
                        (1. - v.abs()) * (1. - u * u * 0.55)
                    };
                    back.push(base);
                    front.push(base + r.n * (height * (0.28 + 0.72 * crown)));
                }
            }
            let mapping = shell(&mut m, 4, 4, &front, &back)?;
            if let Some(w) = &mut weights {
                w.extend(std::iter::repeat_n(r.weight.unwrap(), mapping.len()));
            }
            min = min.min(width);
            max = max.max(width);
            active += 1;
        }
        if active == 0 {
            return Err("every plate is excluded by a mask".into());
        }
        set_normals(&mut m)?;
        let report = format!(
            "{} guide={} roots={} active={active} excluded={} min_size_m={min:.7} max_size_m={max:.7} overlap={} end_overlap={} rows={}",
            if self.scale { "scales" } else { "plates" },
            self.layout.guide,
            roots.samples.len(),
            roots.samples.len() - active,
            self.overlap.0,
            self.overlap.1,
            self.layout.rows
        );
        Ok(Product::solid(m, weights, report).with_roots(roots))
    }
}

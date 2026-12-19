//! Webs are thick, continuous grids across multiple finger spars. A shared
//! column has exactly its spar's influence; only free spans blend influences.
use super::*;

const SIDES: usize = 8;
#[derive(Debug)]
struct Spar {
    marks: Vec<String>,
    radius: f32,
    joint: Option<String>,
}
#[derive(Debug)]
struct Web {
    spars: Vec<String>,
    along: usize,
    across: usize,
    thickness: f32,
    pretension: f32,
    camber: f32,
    scallop: f32,
    fold: f32,
    ribs: usize,
    rib: f32,
    vein: f32,
    veins: usize,
}

impl State {
    pub(super) fn spar(&mut self, s: &mut Scene, name: &str, args: &[&str]) -> Res<()> {
        let [radius, args @ ..] = args else {
            return Err("use help webspar".into());
        };
        let (marks, opts) = terms(args);
        let o = Options::new(opts, &["joint", "mat"])?;
        let g = Spar {
            marks: names(marks, 2, 64)?,
            radius: length(radius)?,
            joint: o.get("joint").map(str::to_string),
        };
        self.register(s, name, g, o.get("mat"))
    }
    pub(super) fn web(&mut self, s: &mut Scene, name: &str, args: &[&str]) -> Res<()> {
        let [an, ac, thickness, args @ ..] = args else {
            return Err("use help wingweb".into());
        };
        let (spars, opts) = terms(args);
        let o = Options::new(
            opts,
            &[
                "pretension",
                "camber",
                "scallop",
                "fold",
                "ribs",
                "rib",
                "vein",
                "veins",
                "mat",
            ],
        )?;
        let across = count(ac, 3, 96)?;
        let along = count(an, 2, 128)?;
        let thickness = length(thickness)?;
        let ribs = o.int("ribs", 0, 0, across / 2)?;
        let veins = o.int("veins", 3.min(along / 2), 1, along / 2)?;
        if ribs == 0 && o.get("rib").is_some() {
            return Err("choose ribs before setting rib height".into());
        }
        let g = Web {
            spars: names(spars, 2, 16)?,
            along,
            across,
            thickness,
            pretension: o.num("pretension", 0., 0., 10.)?,
            camber: o.num("camber", 0., -1e6, 1e6)?,
            scallop: o.num("scallop", 0., 0., 0.75)?,
            fold: o.num("fold", 0., -1e6, 1e6)?,
            ribs,
            rib: o.num("rib", thickness * 0.45, 0., 1e6)?,
            vein: o.num("vein", 0., 0., 1e6)?,
            veins,
        };
        self.register(s, name, g, o.get("mat"))
    }
    pub(super) fn web_check(&self, s: &Scene, name: &str, args: &[&str]) -> Res<String> {
        self.current(s, name)?;
        let web = self.get::<Web>(name)?;
        let (clip, opts) = terms(args);
        let o = Options::new(opts, &["limit", "strict", "gap"])?;
        let limit = o.num("limit", 20., 0., 1e6)? / 100.;
        let gap_limit = o.num("gap", 0.0001, 0., 1e6)?;
        let rest = world_source(s, name)?;
        let mut ids = vec![name];
        ids.extend(web.spars.iter().map(String::as_str));
        let mut cost = 0;
        for id in &ids {
            cost += source(s, id)?.tris();
        }
        let frames = retopo::frames_for(s, clip, cost)?;
        let width = web.across * (web.spars.len() - 1) + 1;
        let size = width * (web.along + 1);
        let mut peak = 0f32;
        let mut worst = [0; 2];
        let mut time = 0.;
        let mut gap = 0f32;
        let (mut flips, mut high) = (0usize, 0usize);
        let mut first_flip = None;
        let mut widest = None;
        let welded = weld_indices(&rest);
        let mut edges = BTreeSet::new();
        for &t in rest.indices.as_chunks::<3>().0 {
            for k in 0..3 {
                let (i, j) = (welded[t[k] as usize], welded[t[(k + 1) % 3] as usize]);
                edges.insert([i.min(j), i.max(j)]);
            }
        }
        let mut peaks = edges
            .into_iter()
            .map(|edge| {
                let rest_len = Vec3::from(rest.positions[edge[0]])
                    .distance(Vec3::from(rest.positions[edge[1]]));
                (edge, rest_len, 0f32, 0f32)
            })
            .collect::<Vec<_>>();
        for pose in &frames {
            let seconds = pose.as_ref().map_or(0., |p| p.1);
            let draws = retopo::sample(s, &ids, pose)?;
            let m = world(&draws[0])?;
            if m.positions.len() < 2 * size {
                return Err("web topology no longer matches its control grid".into());
            }
            for (j, spar) in web.spars.iter().enumerate() {
                let path = self.get::<Spar>(spar)?.centers(&draws[j + 1])?;
                let rail = Polyline::new(&path, false)?;
                for k in 0..=web.along {
                    let i = k * width + j * web.across;
                    let center =
                        (Vec3::from(m.positions[i]) + Vec3::from(m.positions[i + size])) * 0.5;
                    let target = rail.sample(k as f32 / web.along as f32).0;
                    let separation = center.distance(target);
                    if separation > gap {
                        gap = separation;
                        widest = Some((spar, k, seconds));
                    }
                }
            }
            for (face, &t) in rest.indices.as_chunks::<3>().0.iter().enumerate() {
                // Test against the transported shading frame so a rigid
                // 180-degree wing beat is not mistaken for a face reversal.
                let signed = |a: &Mesh| {
                    let n = t
                        .iter()
                        .map(|&i| Vec3::from(a.normals[i as usize]))
                        .sum::<Vec3>();
                    area(points(a, t)).as_dvec3().dot(n.as_dvec3())
                };
                if signed(&rest) * signed(&m) <= 0. {
                    first_flip.get_or_insert((face, seconds));
                    flips += 1;
                }
            }
            for (edge, rest_len, max_strain, at) in &mut peaks {
                let [i, j] = *edge;
                let cur_len = Vec3::from(m.positions[i]).distance(Vec3::from(m.positions[j]));
                let signed = cur_len / *rest_len - 1.;
                if !signed.is_finite() {
                    return Err("invalid web edge length".into());
                }
                high += usize::from(signed.abs() > limit);
                if signed.abs() > max_strain.abs() {
                    *max_strain = signed;
                    *at = seconds;
                }
                if signed.abs() > peak.abs() {
                    peak = signed;
                    worst = [i, j];
                    time = seconds;
                }
            }
        }
        let mut report = format!(
            "{name} samples={} max_gap_m={gap:.8} inverted={flips} high_edges={high} limit_pct={:.3} peak_pct={:.5} signed_pct={:.5} edge={},{} time={time:.6}",
            frames.len(),
            limit * 100.,
            peak.abs() * 100.,
            peak * 100.,
            worst[0],
            worst[1]
        );
        if let Some((spar, row, t)) = widest {
            report.push_str(&format!(" gap_at={spar},{row},{t:.6}"));
        }
        if let Some((face, t)) = first_flip {
            report.push_str(&format!(" first_inversion={face},{t:.6}"));
        }
        peaks.retain(|(_, _, v, _)| v.abs() > limit);
        peaks.sort_unstable_by(|a, b| b.2.abs().total_cmp(&a.2.abs()).then(a.0.cmp(&b.0)));
        report.push_str(&format!(" unique_high={}", peaks.len()));
        for ([i, j], _, value, t) in peaks.iter().take(8) {
            report.push_str(&format!(
                "\nedge={i},{j} signed_pct={:.5} time={t:.6}",
                value * 100.
            ));
        }
        if o.flag("strict", false)? && (gap > gap_limit || flips > 0 || high > 0) {
            return Err(report);
        }
        Ok(report)
    }
}

impl Spar {
    fn centers(&self, d: &Draw) -> Res<Vec<Vec3>> {
        let n = self.marks.len();
        if d.mesh.positions.len() < n * (SIDES + 1) {
            return Err("spar topology changed".into());
        }
        (0..n)
            .map(|j| {
                let offset = j * (SIDES + 1);
                let p = d.mesh.positions[offset..offset + SIDES]
                    .iter()
                    .map(|&p| d.matrix.transform_point3(p.into()))
                    .sum::<Vec3>()
                    / SIDES as f32;
                if !valid(p) {
                    return Err("spar out of range".into());
                }
                Ok(p)
            })
            .collect()
    }
}
impl Generator for Spar {
    fn inputs(&self) -> Vec<String> {
        self.marks.iter().map(|id| format!("@{id}")).collect()
    }
    fn build(&self, s: &Scene, st: &State, _name: &str) -> Res<Product> {
        let path = self
            .marks
            .iter()
            .map(|id| Ok(st.frame(id)?.0))
            .collect::<Res<Vec<_>>>()?;
        let basis = frames(&path, Vec3::X)?;
        let rows = path
            .iter()
            .zip(basis)
            .map(|(&p, [x, y, _])| ring_section(p, x * self.radius, y * self.radius, SIDES))
            .collect::<Vec<_>>();
        for j in 1..rows.len() {
            let axis = path[j] - path[j - 1];
            for i in 0..SIDES {
                if (rows[j][i] - rows[j - 1][i]).dot(axis) <= 0. {
                    return Err(format!(
                        "spar folds at station {j}, widen the bend or reduce radius"
                    ));
                }
            }
        }
        let m = loft(&rows, None)?;
        let w = self
            .joint
            .as_ref()
            .map(|id| skin_for_joint(s, id).map(|v| vec![v; m.positions.len()]))
            .transpose()?;
        let report = format!(
            "spar stations={} radius_m={} joint={}",
            path.len(),
            self.radius,
            self.joint.as_deref().unwrap_or("-")
        );
        Ok(Product::solid(m, w, report))
    }
}

impl Generator for Web {
    fn inputs(&self) -> Vec<String> {
        self.spars.clone()
    }
    fn build(&self, s: &Scene, st: &State, _name: &str) -> Res<Product> {
        let nx = (self.spars.len() - 1) * self.across;
        let ny = self.along;
        if 4 * (nx * ny + nx + ny) > MAX_SURFACE {
            return Err("web grid exceeds triangle limit".into());
        }
        let mut rails = Vec::with_capacity(self.spars.len());
        let mut influences = vec![];
        for id in &self.spars {
            st.current(s, id)?;
            let spar = st.get::<Spar>(id)?;
            let object = s.get(id)?;
            if spar.radius * object.scale.abs().min_element() < self.thickness * 0.5 {
                return Err(format!("web is thicker than finger {id}"));
            }
            rails.push(Polyline::new(&spar.centers(&object.draw(s))?, false)?);
            if let Some(w) = uniform_skin(s, id, "each spar needs one uniform binding")? {
                influences.push(w);
            }
        }
        if !influences.is_empty() && influences.len() != rails.len() {
            return Err("bind all spars or none".into());
        }
        let width = nx + 1;
        let size = width * (ny + 1);
        let mut mid = Vec::with_capacity(size);
        let mut half = Vec::with_capacity(size);
        let mut normals = Vec::with_capacity(size);
        let mut weights = Vec::with_capacity(size);
        for j in 0..=ny {
            let v = j as f32 / ny as f32;
            for i in 0..=nx {
                let bay = (i / self.across).min(rails.len() - 2);
                let u = (i - bay * self.across) as f32 / self.across as f32;
                let envelope = if u == 0. || u == 1. {
                    0.
                } else {
                    (PI * u).sin()
                };
                let station = v * (1. - self.scallop * envelope);
                let (p, a) = rails[bay].sample(station);
                let (q, b) = rails[bay + 1].sample(station);
                let normal = unit((q - p).cross(a.lerp(b, u)), "crossed web spars")?;
                let fold = self.fold * (TAU * (self.ribs + 1) as f32 * u).sin() * (PI * v).sin();
                let sag =
                    envelope * (self.camber * (PI * 0.5 * v).sin() + fold) / (1. + self.pretension);
                let rib = if self.ribs == 0 {
                    0.
                } else {
                    let t = u * (self.ribs + 1) as f32;
                    let d = (t - t.round().clamp(1., self.ribs as f32)).abs();
                    self.rib * (-16. * d * d).exp() * envelope
                };
                let vein =
                    (PI * (v * self.veins as f32 + 0.38 * u)).cos().powi(12) * self.vein * envelope;
                mid.push(p.lerp(q, u) + normal * (sag + 0.5 * (vein + rib)));
                half.push(0.5 * (self.thickness + vein + rib));
                normals.push(normal);
                if !influences.is_empty() {
                    weights.push(mix_skin([
                        (influences[bay], 1. - u),
                        (influences[bay + 1], u),
                    ]));
                }
            }
        }
        let mut front = Vec::with_capacity(size);
        let mut back = Vec::with_capacity(size);
        for j in 0..=ny {
            for i in 0..=nx {
                let k = j * width + i;
                let x = mid[j * width + (i + 1).min(nx)] - mid[j * width + i.saturating_sub(1)];
                let y = mid[(j + 1).min(ny) * width + i] - mid[j.saturating_sub(1) * width + i];
                let n = unit(x.cross(y), "web tangent")?;
                if n.dot(normals[k]) <= 0. {
                    return Err(format!("crossed or folded span near column {i}, row {j}"));
                }
                front.push(mid[k] + n * half[k]);
                back.push(mid[k] - n * half[k]);
            }
        }
        for j in 0..ny {
            for i in 0..nx {
                let k = j * width + i;
                for layer in [&front, &back] {
                    for [a, b, c] in [[k, k + 1, k + width + 1], [k, k + width + 1, k + width]] {
                        let normal = area([layer[a], layer[b], layer[c]]);
                        if normal.dot(normals[k]) <= 0. {
                            return Err(format!(
                                "web inversion at {i},{j}, reduce thickness, camber or fold"
                            ));
                        }
                    }
                }
            }
        }
        let mut m = Mesh::default();
        let mapping = shell(&mut m, nx, ny, &front, &back)?;
        set_normals(&mut m)?;
        let skin = (!influences.is_empty()).then(|| mapping.iter().map(|&k| weights[k]).collect());
        let report = format!(
            "wingweb spars={} ribs={} veins={} grid={nx}x{ny} thickness_m={} camber_m={} pretension={} scallop={} fold_m={} bound={}",
            rails.len(),
            self.ribs * (rails.len() - 1),
            self.veins * (rails.len() - 1),
            self.thickness,
            self.camber,
            self.pretension,
            self.scallop,
            self.fold,
            !influences.is_empty()
        );
        Ok(Product::solid(m, skin, report))
    }
}

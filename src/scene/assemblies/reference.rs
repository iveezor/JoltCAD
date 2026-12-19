//! Locked photogrammetry guides. Image observations and physical rulers have
//! separate fitting populations, residuals and units. A projected coordinate
//! follows the saved-camera convention: the first pixel center is (0,0).
use super::*;
use glam::DVec2 as Pixel;
use ring::digest::{Context, SHA256};

#[derive(Clone, Debug)]
struct Marker {
    owner: Option<String>,
    p: V,
}
#[derive(Clone, Copy, Debug)]
struct Observation {
    uv: Pixel,
    sigma: f64,
    fit: bool,
}
#[derive(Clone, Debug)]
struct Ruler {
    a: String,
    b: String,
    target: f64,
    sigma: f64,
    fit: bool,
}
#[derive(Clone, Copy, Debug)]
struct Camera {
    eye: V,
    // World to right/down/forward (a proper rotation).
    q: DQuat,
    focal: f64,
    k1: f64,
    sensor: f64,
    size: Pixel,
}
impl Camera {
    fn saved(s: &Scene, name: &str) -> Res<Self> {
        let src = s.cameras.get(name).ok_or("unknown saved camera")?;
        let data: serde_json::Value =
            serde_json::from_str(&src.json()).map_err(|_| "invalid saved camera")?;
        let field = |k: &str| data[k].as_f64().ok_or("missing camera attribute");
        let vec = |k: &str| {
            serde_json::from_value::<[f64; 3]>(data[k].clone())
                .map(V::from_array)
                .map_err(|_| "bad camera frame")
        };
        let eye = vec("eye")?;
        let f = (vec("target")? - eye)
            .try_normalize()
            .ok_or("empty camera direction")?;
        let r = f.cross(V::Z).normalize_or(V::X);
        let q = DQuat::from_mat3(&DMat3::from_cols(r, f.cross(r), f).transpose()).normalize();
        let size = Pixel::new(field("width")?, field("height")?);
        let sensor = field("sensor")?;
        Ok(Self {
            eye,
            q,
            focal: size.x * field("lens")? / sensor,
            k1: 0.,
            sensor,
            size,
        })
    }
    fn project(&self, world: V) -> Res<Pixel> {
        let p = self.q * (world - self.eye);
        if p.z <= 1e-8 {
            return Err("reference landmark is behind the camera".into());
        }
        let t = p.truncate() / p.z;
        let r = self.k1 * t.length_squared();
        let uv = (self.size - 1.) * 0.5 + t * (self.focal * (1. + r));
        if !uv.is_finite() || 1. + 3. * r <= 1e-5 {
            return Err("radial model folds or projects out of range".into());
        }
        Ok(uv)
    }
    fn update(self, d: [f64; 8]) -> Res<Self> {
        let q = (DQuat::from_scaled_axis(V::new(d[3], d[4], d[5])) * self.q).normalize();
        let eye = checked(self.eye - q.inverse() * V::new(d[0], d[1], d[2]))?;
        let focal = self.focal * d[6].exp();
        let k1 = self.k1 + d[7];
        if !(1.0..=1000.).contains(&(focal * self.sensor / self.size.x))
            || k1.abs() > 5.
            || !k1.is_finite()
        {
            return Err("camera fit outside lens or distortion limits".into());
        }
        Ok(Self {
            q,
            eye,
            focal,
            k1,
            ..self
        })
    }
}
#[derive(Clone, Debug)]
struct Guide {
    kind: String,
    camera: Camera,
    image: String,
    mask_name: String,
    mask: Arc<[u8]>,
    digest: String,
    locked: bool,
    observations: BTreeMap<String, Observation>,
}
impl Guide {
    fn accepts(&self, p: Pixel) -> bool {
        if p.min_element() < 0. || !p.cmple(self.camera.size - 1.).all() {
            return false;
        }
        if self.mask.is_empty() {
            return true;
        }
        let i = p.y.round() as usize * self.camera.size.x as usize + p.x.round() as usize;
        self.mask[i / 8] & (1 << (i % 8)) != 0
    }
    fn editable(&self) -> Res<()> {
        if self.locked {
            Err("reference guide is sealed".into())
        } else {
            Ok(())
        }
    }
    fn read(s: &Scene, dir: &Path, kind: &str, camera: &str, files: &[&str]) -> Res<Self> {
        if !matches!(kind, "front" | "side" | "rear" | "threequarter") {
            return Err("expected front, side, rear or threequarter".into());
        }
        let camera = Camera::saved(s, camera)?;
        let image = files.first().copied().unwrap_or("-");
        let mask_name = files.get(1).copied().unwrap_or("-");
        let mut mask = vec![];
        let mut hash = Context::new(&SHA256);
        for (i, file) in [image, mask_name].into_iter().enumerate() {
            hash.update(&[i as u8]);
            if file == "-" {
                continue;
            }
            let tex = surface::read_texture(dir, file)?;
            if camera.size != Pixel::new(tex.width as f64, tex.height as f64) {
                return Err("reference size must match the saved camera".into());
            }
            hash.update(&tex.width.to_le_bytes());
            hash.update(&tex.height.to_le_bytes());
            hash.update(&tex.rgb);
            if i == 1 {
                mask.resize((tex.rgb.len() / 3).div_ceil(8), 0u8);
                for (pixel, c) in tex.rgb.as_chunks::<3>().0.iter().enumerate() {
                    if c.iter().map(|&v| v as u16).sum::<u16>() >= 384 {
                        mask[pixel / 8] |= 1 << (pixel % 8);
                    }
                }
                if mask.iter().all(|&w| w == 0) {
                    return Err("reference mask excludes all pixels".into());
                }
            }
        }
        let digest = hash
            .finish()
            .as_ref()
            .iter()
            .map(|x| format!("{x:02x}"))
            .collect();
        Ok(Self {
            kind: kind.into(),
            camera,
            image: image.into(),
            mask_name: mask_name.into(),
            mask: mask.into(),
            digest,
            locked: false,
            observations: BTreeMap::new(),
        })
    }
}

#[derive(Clone, Debug)]
pub(super) struct References {
    guides: BTreeMap<String, Arc<Guide>>,
    points: BTreeMap<String, Marker>,
    rulers: BTreeMap<String, Ruler>,
    scale: f64,
    attached: BTreeSet<String>,
}

impl Default for References {
    fn default() -> Self {
        Self {
            guides: BTreeMap::new(),
            points: BTreeMap::new(),
            rulers: BTreeMap::new(),
            scale: 1.,
            attached: BTreeSet::new(),
        }
    }
}
impl References {
    pub fn active(&self) -> bool {
        !self.attached.is_empty()
    }
    pub fn refresh(&self, s: &Scene, f: &[&str]) -> Res<()> {
        let f = f.strip_prefix(&["sized"]).unwrap_or(f);
        if let ["origin" | "pivotref", name, ..] = f
            && self.attached.contains(*name)
        {
            return Err(format!(
                "changing the origin of {name} would move a reference point"
            ));
        }
        if let Some(owner) = self
            .attached
            .iter()
            .find(|owner| !s.objects.contains_key(*owner))
        {
            return Err(format!(
                "cannot remove {owner} while a reference point uses it"
            ));
        }
        Ok(())
    }
    pub fn digest(&self, hash: &mut Context) {
        for (name, g) in &self.guides {
            if g.image != "-" || g.mask_name != "-" {
                hash.update(name.as_bytes());
                hash.update(g.digest.as_bytes());
            }
        }
    }
    fn guide(&self, name: &str) -> Res<&Guide> {
        self.guides
            .get(name)
            .map(Arc::as_ref)
            .ok_or_else(|| format!("unknown photoguide {name:.64}"))
    }
    fn pos(&self, s: &Scene, key: &str) -> Res<V> {
        let m = self
            .points
            .get(key)
            .ok_or_else(|| format!("unknown reference point {key:.64}"))?;
        if let Some(owner) = &m.owner {
            checked(world(s.get(owner)?, m.p))
        } else {
            Ok(m.p)
        }
    }
    fn project(&self, s: &Scene, g: &Guide, key: &str) -> Res<Pixel> {
        g.camera
            .project(self.pos(s, key)? * self.scale)
            .map_err(|e| format!("{key:.64}: {e}"))
    }
    fn distance(&self, s: &Scene, r: &Ruler) -> Res<f64> {
        Ok(self.pos(s, &r.a)?.distance(self.pos(s, &r.b)?))
    }
    fn fit_scale(&self, s: &Scene) -> Res<f64> {
        if self.guides.values().any(|g| g.locked) {
            return Err("a sealed guide uses this scale".into());
        }
        let (mut num, mut den) = (0., 0.);
        for r in self.rulers.values().filter(|r| r.fit) {
            let x = self.distance(s, r)? / r.sigma;
            num += x * r.target / r.sigma;
            den += x * x;
        }
        let scale = num / den;
        if !(0.000001..=1e6).contains(&scale) {
            return Err("need a nonzero fit ruler and a scale within 1e-6..1e6".into());
        }
        Ok(scale)
    }
}

fn role(v: &str) -> Res<bool> {
    match v {
        "fit" => Ok(true),
        "test" => Ok(false),
        _ => Err("expected fit or test".into()),
    }
}
fn guide_mut<'a>(s: &'a mut Scene, name: &str) -> Res<&'a mut Guide> {
    state(s)
        .reference
        .guides
        .get_mut(name)
        .map(Arc::make_mut)
        .ok_or_else(|| "unknown photoguide".into())
}

pub(super) fn edit(s: &mut Scene, f: &[&str], dir: &Path) -> Res<bool> {
    let r = &s.assemblies.reference;
    match f {
        ["photoguide", name, kind, camera, files @ ..] if files.len() <= 2 => {
            unique(&r.guides, name, 64)?;
            let g = Guide::read(s, dir, kind, camera, files)?;
            let bytes = r.guides.values().map(|g| g.mask.len()).sum::<usize>() + g.mask.len();
            if bytes > 16 << 20 {
                return Err("16 MiB reference mask budget".into());
            }
            state(s)
                .reference
                .guides
                .insert(name.to_string(), Arc::new(g));
        }
        ["refpoint", name, owner, p] => {
            unique(&r.points, name, 4096)?;
            let owner = if *owner == "-" {
                None
            } else {
                s.get(owner)?;
                Some(owner.to_string())
            };
            let p = point(s, p)?;
            let refs = &mut state(s).reference;
            if let Some(k) = &owner {
                refs.attached.insert(k.clone());
            }
            refs.points.insert(name.to_string(), Marker { owner, p });
        }
        ["correspond", guide, name, x, y, sigma, pop] => {
            let g = r.guide(guide)?;
            g.editable()?;
            unique(&g.observations, name, 512)?;
            r.pos(s, name)?;
            let uv = Pixel::new(number(x)?, number(y)?);
            if !g.accepts(uv) {
                return Err("pixel outside guide or mask".into());
            }
            let obs = Observation {
                uv,
                sigma: range(sigma, 1e-5, 1e6)?,
                fit: role(pop)?,
            };
            guide_mut(s, guide)?
                .observations
                .insert(name.to_string(), obs);
        }
        ["rulerref", name, a, b, nominal, uncertainty, pop] => {
            unique(&r.rulers, name, 1024)?;
            let sigma = positive(s, uncertainty)?;
            if sigma < 1e-12 || r.pos(s, a)?.distance(r.pos(s, b)?) < 1e-12 {
                return Err("need distinct landmarks and measurable uncertainty".into());
            }
            let target = positive(s, nominal)?;
            let ruler = Ruler {
                a: a.to_string(),
                b: b.to_string(),
                target,
                sigma,
                fit: role(pop)?,
            };
            state(s).reference.rulers.insert(name.to_string(), ruler);
        }
        ["refscale", "fit"] => {
            let scale = r.fit_scale(s)?;
            state(s).reference.scale = scale;
        }
        ["calibview", name, mode] => {
            let guide = r.guide(name)?;
            guide.editable()?;
            let data = guide
                .observations
                .iter()
                .filter(|(_, obs)| obs.fit)
                .map(|(k, &obs)| Ok((r.pos(s, k)? * r.scale, obs)))
                .collect::<Res<Vec<_>>>()?;
            let camera = calibrate(guide.camera, &data, mode)?;
            guide_mut(s, name)?.camera = camera;
        }
        ["sealguide", name, rest @ ..] if rest.len() <= 1 => {
            let g = r.guide(name)?;
            g.editable()?;
            if rest.first().is_some_and(|&v| v != g.digest) {
                return Err("reference image or mask digest mismatch".into());
            }
            if rest.is_empty() && (g.image != "-" || g.mask_name != "-") {
                return Err("supply the sha256 from photoinfo to lock image pixels".into());
            }
            guide_mut(s, name)?.locked = true;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

pub(super) fn query(s: &Scene, f: &[&str]) -> Res<Option<String>> {
    let r = &s.assemblies.reference;
    Ok(Some(match f {
        ["photoinfo", name] => {
            let g = r.guide(name)?;
            let c = g.camera;
            format!(
                "guide={name} view={} locked={} image={} mask={} sha256={} size={}x{} eye_m={} forward={} up={} focal_px={:.9} lens_mm={:.9} k1={:.10} scale={:.10} observations={}",
                g.kind,
                g.locked,
                g.image,
                g.mask_name,
                g.digest,
                c.size.x,
                c.size.y,
                xyz(c.eye),
                xyz(c.q.inverse() * V::Z),
                xyz(c.q.inverse() * -V::Y),
                c.focal,
                c.focal * c.sensor / c.size.x,
                c.k1,
                r.scale,
                g.observations.len()
            )
        }
        ["markpixel", guide, name] => {
            let g = r.guide(guide)?;
            let p = r.project(s, g, name)?;
            format!(
                "point={name} x_px={:.8} y_px={:.8} inside={}",
                p.x,
                p.y,
                g.accepts(p)
            )
        }
        ["metricerror", name] => {
            let m = r.rulers.get(*name).ok_or("unknown reference ruler")?;
            let raw = r.distance(s, m)?;
            let residual = raw * r.scale - m.target;
            format!(
                "ruler={name} role={} scale={:.12} raw_mm={:.8} calibrated_mm={:.8} target_mm={:.8} error_mm={:.8} sigma_mm={:.8} error_sigma={:.6}",
                if m.fit { "fit" } else { "test" },
                r.scale,
                raw * 1000.,
                raw * r.scale * 1000.,
                m.target * 1000.,
                residual * 1000.,
                m.sigma * 1000.,
                residual / m.sigma
            )
        }
        ["reproject", guide, opts @ ..] if opts.len() <= 2 => {
            let g = r.guide(guide)?;
            let group = opts.first().copied().unwrap_or("test");
            let subset = if group == "all" {
                None
            } else {
                Some(role(group)?)
            };
            let start = count(opts.get(1).copied().unwrap_or("0"), 0, 511)?;
            let mut detail = String::new();
            let (mut n, mut outside, mut sq, mut norm, mut max) = (0usize, 0usize, 0., 0., 0.0f64);
            for (key, obs) in &g.observations {
                if subset.is_some_and(|b| b != obs.fit) {
                    continue;
                }
                let uv = r.project(s, g, key)?;
                let d = uv - obs.uv;
                let err = d.length();
                let inside = g.accepts(uv);
                if !inside {
                    outside += 1;
                }
                if (start..start + 96).contains(&n) {
                    let _ = write!(
                        detail,
                        "\n{key} {} x={:.6} y={:.6} dx={:.6} dy={:.6} error_px={err:.6} sigma_px={:.5} inside={inside}",
                        if obs.fit { "fit" } else { "test" },
                        uv.x,
                        uv.y,
                        d.x,
                        d.y,
                        obs.sigma
                    );
                }
                sq += err * err;
                norm += (err / obs.sigma).powi(2);
                max = max.max(err);
                n += 1;
            }
            if start >= n {
                return Err(format!("no {group} observations at offset {start}"));
            }
            format!(
                "guide={guide} role={group} count={n} rms_px={:.8} max_px={max:.8} rms_sigma={:.8} outside={outside} offset={start} more={}{detail}",
                (sq / n as f64).sqrt(),
                (norm / n as f64).sqrt(),
                n > start + 96
            )
        }
        _ => return Ok(None),
    }))
}

// Incremental camera-space translation, infinitesimal rotation, log focal
// length and first radial distortion coefficient. Different parameter scales
// are normalized before rank testing and Levenberg damping.
fn jacobian(c: Camera, p: V) -> [[f64; 8]; 2] {
    let d = c.q * (p - c.eye);
    let (x, y) = (d.x / d.z, d.y / d.z);
    let r2 = x * x + y * y;
    let h = 1. + c.k1 * r2;
    let row = |a: f64, b: f64, t: f64| {
        let v = V::new(a, b, -a * x - b * y) * (c.focal / d.z);
        let w = d.cross(v);
        [
            v.x,
            v.y,
            v.z,
            w.x,
            w.y,
            w.z,
            t * c.focal * h,
            t * c.focal * r2,
        ]
    };
    let xy = 2. * c.k1 * x * y;
    [
        row(h + 2. * c.k1 * x * x, xy, x),
        row(xy, h + 2. * c.k1 * y * y, y),
    ]
}

fn step(c: Camera, data: &[(V, Observation)], params: &[usize], lambda: f64) -> Res<[f64; 8]> {
    let n = params.len();
    let mut a = [[0.; 9]; 8];
    for &(p, obs) in data {
        let diff = obs.uv - c.project(p)?;
        for (k, row) in jacobian(c, p).iter().enumerate() {
            for (i, &u) in params.iter().enumerate() {
                let g = row[u] / (obs.sigma * obs.sigma);
                for (j, &v) in params.iter().enumerate() {
                    a[i][j] += g * row[v];
                }
                a[i][n] += g * diff[k];
            }
        }
    }
    let mut scale = [0.; 8];
    let rank = "underconstrained calibration, spread fit landmarks in width, height and depth";
    for i in 0..n {
        scale[i] = a[i][i].sqrt();
        if scale[i] < 1e-12 || !scale[i].is_finite() {
            return Err(rank.into());
        }
    }
    for i in 0..n {
        a[i][n] /= scale[i];
        for j in 0..n {
            a[i][j] /= scale[i] * scale[j];
        }
        a[i][i] += lambda;
    }
    for i in 0..n {
        let pivot = (i..n)
            .max_by(|&r, &s| a[r][i].abs().total_cmp(&a[s][i].abs()))
            .unwrap();
        if a[pivot][i].abs() < 1e-10 {
            return Err(rank.into());
        }
        a.swap(i, pivot);
        let div = a[i][i];
        for v in &mut a[i][i..=n] {
            *v /= div;
        }
        for r in 0..n {
            if r == i {
                continue;
            }
            let fac = a[r][i];
            for j in i..=n {
                a[r][j] -= fac * a[i][j];
            }
        }
    }
    let mut result = [0.; 8];
    for (i, &k) in params.iter().enumerate() {
        result[k] = a[i][n] / scale[i];
    }
    Ok(result)
}

fn calibrate(mut c: Camera, data: &[(V, Observation)], mode: &str) -> Res<Camera> {
    let (params, minimum): (&[usize], usize) = match mode {
        "lens" => (&[6], 1),
        "radial" => (&[6, 7], 2),
        "pose" => (&[0, 1, 2, 3, 4, 5], 4),
        "full" => (&[0, 1, 2, 3, 4, 5, 6, 7], 6),
        _ => return Err("expected pose, lens, radial or full".into()),
    };
    if data.len() < minimum {
        return Err(format!("need at least {minimum} fit landmarks"));
    }
    let cost = |camera: Camera| -> Res<f64> {
        let mut sum = 0.;
        for &(p, obs) in data {
            sum += camera.project(p)?.distance_squared(obs.uv) / obs.sigma.powi(2);
        }
        if !sum.is_finite() {
            return Err("nonfinite calibration objective".into());
        }
        Ok(sum)
    };
    let mut current = cost(c)?;
    let mut lambda = 0.0001f64;
    // Damping can hide singular columns. Test before and after optimizing.
    step(c, data, params, 0.)?;
    let mut converged = false;
    for _ in 0..72 {
        crate::operation::checkpoint()?;
        if current < 1e-18 {
            converged = true;
            break;
        }
        let d = step(c, data, params, lambda)?;
        if d.iter().all(|v| v.abs() < 1e-12) && lambda < 1. {
            converged = true;
            break;
        }
        if let Ok(trial) = c.update(d)
            && let Ok(error) = cost(trial)
            && error < current
        {
            c = trial;
            let gain = current - error;
            current = error;
            if gain < 1e-13 * (1. + current) {
                converged = true;
                break;
            }
            lambda = (lambda * 0.2).max(1e-12);
        } else {
            lambda *= 8.;
            if lambda > 1e10 {
                break;
            }
        }
    }
    if !converged {
        return Err(
            "camera did not converge, improve the initial camera or constrain fewer parameters"
                .into(),
        );
    }
    step(c, data, params, 0.)?;
    Ok(c)
}

impl References {
    pub fn history_cost(&self, other: &Self) -> usize {
        let mut total = self.points.len() * 256
            + self.rulers.len() * 288
            + self.attached.len() * 128
            + self.guides.len() * 128;
        for (key, g) in &self.guides {
            let next = other.guides.get(key);
            if !next.is_some_and(|n| Arc::ptr_eq(g, n)) {
                total += 1024 + g.observations.len() * 160;
                if !next.is_some_and(|n| Arc::ptr_eq(&g.mask, &n.mask)) {
                    total += g.mask.len();
                }
            }
        }
        total
    }
}

/// Sample the original saved camera, with pixel centers and sensor scaling
/// identical to the correspondence solver.
pub(super) fn camera_rays(s: &Scene, name: &str, n: usize) -> Res<(Vec3, Vec<Vec3>)> {
    let c = Camera::saved(s, name)?;
    let (w, h) = if c.size.x >= c.size.y {
        (
            n,
            ((n as f64 * c.size.y / c.size.x).round() as usize).max(1),
        )
    } else {
        (
            ((n as f64 * c.size.x / c.size.y).round() as usize).max(1),
            n,
        )
    };
    let mut rays = Vec::with_capacity(w * h);
    for j in 0..h {
        for i in 0..w {
            let xy = (Pixel::new((i as f64 + 0.5) / w as f64, (j as f64 + 0.5) / h as f64) - 0.5)
                * c.size
                / c.focal;
            rays.push((c.q.inverse() * xy.extend(1.).normalize()).as_vec3());
        }
    }
    Ok((c.eye.as_vec3(), rays))
}

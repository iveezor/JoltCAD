//! Physical dimensions, car-body patches, measured references and rigid assemblies.
//!
//! Keep design data out of the render mesh. Ordinary objects carry the evaluated
//! pose and tessellation, so exports and existing queries use exactly that pose.
use super::*;
use glam::{DMat3, DQuat, DVec3 as V};
use std::collections::BTreeSet;
use std::fmt::Write as _;

mod contact;
mod dimensions;
mod fittings;
mod mechanism;
mod panels;
mod reference;
mod review;
mod sheet;
mod skin;
pub(super) use sheet::write;

#[derive(Clone, Debug, Default)]
pub(super) struct State {
    dims: dimensions::Dimensions,
    motion: mechanism::Mechanisms,
    reference: reference::References,
    bodies: panels::Bodies,
}

pub(super) const HELP: &str =
    "units [m|mm|cm|in] (physical commands only, bare legacy lengths stay in meters)
unitvalue length m|mm|cm|in
allowance name length tolerance (use $name as a length)
sized box|cylinder|sphere|cone|torus|move|at|rotate|origin id args... (unit-aware)
partsize S [unit [frame]]
datum name originXYZ xAxisXYZ normalXYZ
onframe id datum localXYZ [rx,ry,rz]
turnabout S datum angleDeg
pointread point|local|vertex|edge|face|nearest|curve|path|boundary|planes|pierce args...
snappoint id point|local|vertex|edge|face|nearest|curve|path|boundary|planes|pierce args...
pivotref id point|local|vertex|edge|face|nearest|curve|path|boundary|planes|pierce args...
hardpoint name object|- localXYZ xAxisXYZ axisXYZ
hardpointinfo name
unport name
mechanism id fixed|hinge|slider childPort parentPort [min max [initial=0]]
unmount id
gearlink follower driver ratio [offset=0]
ungear follower
drivejoint id value
explodejoint id parentLocalXYZ
jointstate id
partclear S T [minimum=0]
sweepjoint id from to intervals movingS obstacleS [minimum=0]
photoguide id front|side|rear|threequarter camera [image.png|- [mask.png|-]]
refpoint name object|- xyz
correspond guide point x_px y_px sigma_px fit|test
rulerref id pointA pointB length sigma fit|test
refscale fit
calibview guide lens|radial|pose|full
sealguide guide [sha256]
photoinfo guide
metricerror ruler
markpixel guide point
reproject guide [test|fit|all [offset=0]]
bodypatch id nu nv thickness xyz... (4, 9 or 16 controls, U fast) [:mat]
bodypoint id index xyz
bodyfill id nu nv thickness u0 u1 v0 v1 (body:edge or @path) [:mat]
scanbody id hostS datum width height reach nu nv thickness [:mat]
bodyblend id body:edge body:edge steps thickness g1|g2 [:mat]
panelround id body:edge body:edge startRadius endRadius steps thickness [:mat]
panelfit follower:edge master:edge g0|g1|g2 [allowance]
paneltrim id u0|u1|v0|v1 width [endWidth]
joinreport body:edge body:edge [stations=50 [az=32 el=25]]
panelgap body:edge body:edge allowance [stations=50 [strict]]
panelat id u v
bodyinfo id
bodyrelease S
flange id body:edge width angleDeg thickness [:mat]
offsetskin id body offset thickness [:mat]
cutwindow body u0 v0 u1 v1 [rebateLip depth] (grid indices)
windowfit id body allowance thickness [seatGap=0] [:mat]
gasket id body:edge body:edge radius sides [:mat]
stitchrail id body:edge pitch stitchLength radius [:mat]
seattracks id datum length gauge width height [:mat]
bodymap S zebra|lines|curvature|sections|deviation az el [referenceS|- [range=3mm]]
bodysheet NEW_FOLDER S az el [referenceS|- [range=3mm [size=512]]] (alone)
bodydeviation S reference [tolerance=0.2mm]
bodycomb id u|v row [gain=10mm [offset=0]]
bodysection S datum [offset=0]
clipreport camera [threshold=254]
lightleak S datum width height reach nx ny [strict]
cabinfit glassS surroundS trimS backingS maxFloat
throughglass camera cabinS glassS [samples=48]";

pub(super) fn query(s: &Scene, fields: &[&str]) -> Res<Option<String>> {
    if let Some(r) = mechanism::query(s, fields)? {
        return Ok(Some(r));
    }
    if let Some(r) = reference::query(s, fields)? {
        return Ok(Some(r));
    }
    if let Some(r) = panels::query(s, fields)? {
        return Ok(Some(r));
    }
    if let ["bodymap", selector, mode, az, el, opts @ ..] = fields {
        return sheet::map(s, selector, mode, az, el, opts).map(Some);
    }
    if let Some(r) = review::query(s, fields)? {
        return Ok(Some(r));
    }
    dimensions::query(s, fields)
}

pub(super) fn edit(s: &mut Scene, fields: &[&str], dir: &Path) -> Res<bool> {
    Ok(mechanism::edit(s, fields)?
        || reference::edit(s, fields, dir)?
        || panels::edit(s, fields)?
        || dimensions::edit(s, fields, dir)?)
}

pub(super) fn active(s: &Scene) -> bool {
    s.assemblies.motion.active() || s.assemblies.reference.active() || s.assemblies.bodies.active()
}
pub(super) fn refresh(s: &mut Scene, fields: &[&str]) -> Res<()> {
    if s.assemblies.bodies.active() {
        panels::refresh(s, fields)?;
    }
    s.assemblies.reference.refresh(s, fields)?;
    if s.assemblies.motion.active() {
        mechanism::refresh(s, fields)?;
    }
    Ok(())
}
pub(super) fn artwork_digest(s: &Scene, hash: &mut ring::digest::Context) {
    s.assemblies.reference.digest(hash);
}

fn state(s: &mut Scene) -> &mut State {
    Arc::make_mut(&mut s.assemblies)
}

fn number(v: &str) -> Res<f64> {
    v.parse::<f64>()
        .ok()
        .filter(|x| x.abs() <= 1e6)
        .ok_or_else(|| format!("expected finite number within ±1e6, got {v:.32}"))
}

fn range(v: &str, min: f64, max: f64) -> Res<f64> {
    let n = number(v)?;
    if (min..=max).contains(&n) {
        Ok(n)
    } else {
        Err(format!("expected {min}..{max}"))
    }
}

fn count(v: &str, min: usize, max: usize) -> Res<usize> {
    crate::parse::count(v, min, max, "count")
        .map_err(|_| format!("expected an integer in {min}..{max}"))
}

fn triple(v: &str, parse: impl Fn(&str) -> Res<f64>) -> Res<V> {
    let mut parts = v.split(',');
    let mut next = || parse(parts.next().ok_or("expected x,y,z")?);
    let p = V::new(next()?, next()?, next()?);
    if parts.next().is_some() {
        return Err("expected x,y,z".into());
    }
    Ok(p)
}

fn checked(p: V) -> Res<V> {
    if p.is_finite() && p.abs().max_element() <= 1e6 {
        Ok(p)
    } else {
        Err("position outside ±1e6 meters".into())
    }
}

fn angle(v: &str) -> Res<f64> {
    number(v.strip_suffix("deg").unwrap_or(v))
}
fn elevation(v: &str) -> Res<f64> {
    range(v.strip_suffix("deg").unwrap_or(v), -90., 90.)
}
fn length(s: &Scene, v: &str) -> Res<f64> {
    s.assemblies.dims.length(v)
}
fn positive(s: &Scene, v: &str) -> Res<f64> {
    let m = length(s, v)?;
    if m > 0. {
        Ok(m)
    } else {
        Err("expected a positive length".into())
    }
}
fn point(s: &Scene, xyz: &str) -> Res<V> {
    triple(xyz, |v| length(s, v))
}
fn xyz(p: V) -> String {
    format!("{:.8},{:.8},{:.8}", p.x, p.y, p.z)
}

fn rot(o: &Object) -> DQuat {
    o.rotation.as_dquat().normalize()
}
fn world(o: &Object, p: V) -> V {
    o.position.as_dvec3() + rot(o) * (o.scale.as_dvec3() * p)
}
fn vertex(o: &Object, i: u32) -> V {
    world(o, Vec3::from(o.mesh.positions[i as usize]).as_dvec3())
}
fn triangle(o: &Object, t: [u32; 3]) -> [V; 3] {
    t.map(|i| vertex(o, i))
}

#[derive(Clone, Copy, Debug, Default)]
struct Frame {
    p: V,
    q: DQuat,
}

impl Frame {
    fn new(p: V, x: V, normal: V) -> Res<Self> {
        let z = normal.try_normalize().ok_or("expected a nonzero axis")?;
        let x = x.try_normalize().ok_or("expected a nonzero direction")?;
        let y = z.cross(x);
        if y.length_squared() < 1e-16 {
            return Err("frame directions are parallel".into());
        }
        let y = y.normalize();
        Ok(Self {
            p: checked(p)?,
            q: DQuat::from_mat3(&DMat3::from_cols(y.cross(z), y, z)).normalize(),
        })
    }
    fn to_world(self, v: V) -> V {
        self.p + self.q * v
    }
    fn to_local(self, v: V) -> V {
        self.q.inverse() * (v - self.p)
    }
    fn axis(self) -> V {
        self.q * V::Z
    }
}

fn frame(s: &Scene, name: &str) -> Res<Frame> {
    if name == "world" {
        return Ok(Frame::default());
    }
    s.assemblies
        .dims
        .frames
        .get(name)
        .copied()
        .ok_or_else(|| format!("unknown datum {name:.64}"))
}

fn pose(s: &mut Scene, name: &str, f: Frame) -> Res<()> {
    if s.attachments.contains_key(name) {
        return Err(format!("unsnap {name} before positioning it"));
    }
    let o = Arc::make_mut(&mut s.objects)
        .get_mut(name)
        .ok_or("unknown object")?;
    if !f.q.is_finite() || !f.q.is_normalized() {
        return Err("invalid frame rotation".into());
    }
    o.position = checked(f.p)?.as_vec3();
    o.rotation = f.q.as_quat().normalize();
    Ok(())
}

fn unique<T>(map: &BTreeMap<String, T>, name: &str, limit: usize) -> Res<()> {
    id(name)?;
    if map.contains_key(name) {
        return Err(format!("{name} already exists"));
    }
    if map.len() >= limit {
        return Err(format!("limit of {limit} records"));
    }
    Ok(())
}

// Closest point on the closed triangle. Explicit feature regions avoid
// projecting onto the infinite plane beyond a sharp edge.
fn closest(p: V, [a, b, c]: [V; 3]) -> V {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0. && d2 <= 0. {
        return a;
    }
    let (d3, d4) = (ab.dot(p - b), ac.dot(p - b));
    if d3 >= 0. && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0. && d1 >= 0. && d3 <= 0. && d1 > d3 {
        return a + ab * (d1 / (d1 - d3));
    }
    let (d5, d6) = (ab.dot(p - c), ac.dot(p - c));
    if d6 >= 0. && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0. && d2 >= 0. && d6 <= 0. && d2 > d6 {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0. && d4 >= d3 && d5 >= d6 && d4 - d3 + d5 - d6 > 0. {
        return b + (c - b) * ((d4 - d3) / (d4 - d3 + d5 - d6));
    }
    if va + vb + vc <= 0. {
        return a;
    }
    a + (ab * vb + ac * vc) / (va + vb + vc)
}

/// Polyline parameterized by world distance. Reused by snap, clearance and stitch operations.
struct Rail {
    p: Vec<V>,
    d: Vec<f64>,
}
impl Rail {
    fn new(p: Vec<V>) -> Res<Self> {
        if !(2..=16385).contains(&p.len()) {
            return Err("expected 2..16385 rail points".into());
        }
        let mut d = Vec::with_capacity(p.len());
        d.push(0.);
        for pair in p.windows(2) {
            let len = pair[0].distance(pair[1]);
            if !len.is_finite() || len < 1e-12 {
                return Err("collapsed rail segment".into());
            }
            d.push(d.last().unwrap() + len);
        }
        Ok(Self { p, d })
    }
    fn len(&self) -> f64 {
        *self.d.last().unwrap()
    }
    fn at(&self, d: f64) -> V {
        let d = d.clamp(0., self.len());
        let i = self.d.partition_point(|&x| x < d).max(1);
        self.p[i - 1].lerp(self.p[i], (d - self.d[i - 1]) / (self.d[i] - self.d[i - 1]))
    }
}

fn view_direction(az: f64, el: f64) -> V {
    let (a, e) = (az.to_radians(), el.to_radians());
    V::new(a.sin() * e.cos(), -a.cos() * e.cos(), e.sin())
}

// Charge only independent snapshots to the bounded scene undo cache. Shared
// masks and untouched patch grids can outlive many inexpensive pose edits.
pub(super) fn history_cost(old: &Scene, new: &Scene) -> usize {
    let (a, b) = (&old.assemblies, &new.assemblies);
    if Arc::ptr_eq(a, b) {
        return 0;
    }
    (a.dims.frames.len() + a.dims.allowances.len()) * 256
        + a.motion.history_cost()
        + a.bodies.history_cost(&b.bodies)
        + a.reference.history_cost(&b.reference)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phase2_assemblies_regression_fixes() {
        let dir = Path::new(".");
        // 1. bodymap deviation without reference fails fast; zero interpolated normal falls back cleanly (B12, B21).
        let mut s = Scene::default()
            .batch("box b 1 1 1", dir)
            .unwrap()
            .0
            .unwrap();
        assert!(s.batch("bodymap b deviation 30 30", dir).is_err());
        // Force opposing normals on one triangle to trigger exact cancellation at midpoint.
        let obj = Arc::make_mut(&mut s.objects).get_mut("b").unwrap();
        let mesh = Arc::make_mut(&mut obj.mesh);
        let t0 = mesh.indices[0] as usize;
        let t1 = mesh.indices[1] as usize;
        let t2 = mesh.indices[2] as usize;
        mesh.normals[t0] = [1., 0., 0.];
        mesh.normals[t1] = [-1., 0., 0.];
        mesh.normals[t2] = [0., 0., 0.];
        assert!(s.batch("bodymap b zebra 30 30", dir).is_ok());

        // 2. Shared mesh_contact rejects open-shell false penetrations and handles grazing edges (B3).
        let open_pts = vec![
            Vec3::new(0., 0., 0.),
            Vec3::new(1., 0., 0.),
            Vec3::new(0., 1., 0.),
        ];
        let open_faces = vec![[0, 1, 2]];
        let probe_pts = vec![
            Vec3::new(0.2, 0.2, 0.05),
            Vec3::new(0.3, 0.2, 0.05),
            Vec3::new(0.2, 0.3, 0.05),
        ];
        let mut work = 1_000_000;
        let (gap, depth, crossing) = Scene::mesh_contact(
            (&open_pts, &open_faces),
            (&probe_pts, &open_faces),
            &mut work,
        )
        .unwrap();
        assert!((gap - 0.05).abs() < 1e-6 && depth == 0. && !crossing);
    }
}

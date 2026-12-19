//! Replayable surface authoring. Commands store control data, never external
//! caches. Only changed descendants are rebuilt, within the Scene batch.
use super::*;
use glam::Mat3;
use std::{
    any::Any,
    collections::BTreeSet,
    f32::consts::{PI, TAU},
    sync::Weak,
};

mod anatomy;
mod contact;
mod field;
#[path = "organics/geometry.rs"]
mod geo;
mod groom;
mod growth;
mod parts;
mod project;
mod refine;
mod retopo;
#[cfg_attr(not(feature = "sculpt"), allow(dead_code))]
mod sculpt;
mod web;
use geo::*;
use project::*;

const MAX_SURFACE: usize = 250_000;
const MAX_RECORDS: usize = 4096;
const MAX_SAMPLE_WORK: usize = 6_000_000;
const MAX_ANCHORS: usize = 65_536;

#[cfg(feature = "sculpt")]
pub(super) const SCULPT:&str="sculptlayer name object [level=0]
sculptstroke layer grab|clay|smooth|flatten|inflate|crease|scrape|pinch x,y,z radius strength [dir=x,y,z] [mask=name,...] [mirror=x|y|z] [pose=clip,t]
sculptset layer on|off|amount
sculptbase object sx,sy,sz | from shape
sculptfreeze object
sculptinfo layer";
pub(super) const HELP: &str = "landmark name parent|- x,y,z [rx,ry,rz]
bodyring name landmark rx ry [roll=deg] [support=m]
muscle id sides ring ring ... [volume=m3] [:mat]
anatomycheck landmark|ring
fleshblend id cell smooth base +mass|!sharp|-socket|~carve ... [zone=x,y,z,r] [protect=mask,...] [crease=60] [relax=1] [reproject=0] [budget=250000] [:mat]
flowguide name host path|loop x,y,z x,y,z ...
guideinfo name [point]
patchmask name host x,y,z radius [strength=1] [invert=off]
dynpatch id x,y,z radius levels [edge=m] [detail=source cage=m] [color=pixels] [weights=keep|detail] [strict=on|off]
patchcheck id
retopostrip id host sides guide guide ... [bands=1] [poles=x,y,z/x,y,z] [mirror=x|y|z] [cage=m] [uv=source|keep] [:mat]
wrapskin low high cage [uv=source|keep] [normal=on] [weights=on]
wrapinfo low
flowcheck low high [clip intervals]
plating id host guide count width [end=m] [rows=1] [spacing=1|start,end] [curve=.6] [direction=deg|start,end] [overlap=.15|start,end] [height=.12] [shape=plate|scale] [avoid=mask,...] [:mat]
rootinfo id index
groom id host guide count length width [tip=m] [end=m] [rows=1] [spacing=1|start,end] [curve=.6] [comb=x,y,z] [combend=x,y,z] [clump=0|start,end] [twist=deg|start,end] [curl=0|start,end] [density=1] [fade=density] [seed=1] [avoid=mask,...] [cut=4,15] [distance=m] [:mat]
groomcomb id index x,y,z length | reset
groomlod id distance
groomcheck id [az el]
webspar id radius landmark landmark ... [joint=name] [:mat]
wingweb id along across thickness spar spar ... [pretension=0] [camber=m] [scallop=0] [fold=m] [ribs=0] [rib=m] [veins=3] [vein=m] [:mat]
webcheck id [clip intervals] [limit=20] [gap=.0001] [strict=off]
organlink child parent|@landmark x,y,z [rot=x,y,z] [pivot=x,y,z] [axis=x,y,z] [angle=deg] [inherit=on]
organhinge child degrees
patchlink child host x,y,z [lift=m] [rot=x,y,z] [inherit=on]
eyelid id eye upper|lower openingDeg thickness [gap=.0005] [blink=0] [sides=24] [bands=8] [:mat]
eyeblink eye fraction
skinbridge id loopA loopB thickness [steps=4] [bulge=m] [:mat]
organfit id [clip intervals] [gap=.0001] [angle=.1] [strict=off]
organcontact first second [clip intervals] [min=m] [max=m] [strict=off]
orginfo id
orgsync id
orgrelease id";

#[derive(Clone, Debug, Default)]
pub(super) struct State {
    landmarks: BTreeMap<String, anatomy::Mark>,
    rings: BTreeMap<String, anatomy::Section>,
    guides: BTreeMap<String, Guide>,
    masks: BTreeMap<String, Mask>,
    nodes: BTreeMap<String, Node>,
    patches: BTreeMap<String, refine::Record>,
    wraps: BTreeMap<String, (Weak<Mesh>, String)>,
    sculpts: BTreeMap<String, sculpt::Stack>,
}

#[derive(Clone, Debug)]
struct Node {
    generator: Arc<dyn Generator>,
    last: Option<Weak<Mesh>>,
    inherited_skin: Option<u64>,
    material: Option<String>,
    report: String,
    roots: Option<Arc<growth::Roots>>,
}
trait Generator: std::fmt::Debug + Any + Sync + Send {
    fn inputs(&self) -> Vec<String>;
    fn build(&self, s: &Scene, st: &State, name: &str) -> Res<Product>;
    fn mounted(&self) -> bool {
        false
    }
}

struct Product {
    mesh: Option<Mesh>,
    weights: Option<Weights>,
    frame: Option<(Vec3, Quat)>,
    report: String,
    roots: Option<Arc<growth::Roots>>,
}
impl Product {
    fn with_roots(mut self, roots: growth::Roots) -> Self {
        self.roots = Some(Arc::new(roots));
        self
    }
    fn solid(mesh: Mesh, weights: Option<Weights>, report: String) -> Self {
        Self {
            mesh: Some(mesh),
            weights,
            frame: None,
            report,
            roots: None,
        }
    }
}

fn valid(v: Vec3) -> bool {
    v.is_finite() && v.abs().max_element() <= 1e6
}
fn unit(v: Vec3, what: &str) -> Res<Vec3> {
    v.try_normalize()
        .filter(|v| v.is_normalized())
        .ok_or_else(|| format!("undefined {what}"))
}
fn falloff(t: f32) -> f32 {
    let x = (1. - t).clamp(0., 1.);
    x * x * (3. - 2. * x)
}
fn xyz(token: &str) -> Res<Vec3> {
    let [x, y, z] = tuple(token)?;
    Ok(Vec3::new(x, y, z))
}
fn tuple<const N: usize>(token: &str) -> Res<[f32; N]> {
    let mut values = token.split(',');
    let mut result = [0.; N];
    for x in &mut result {
        *x = scalar(values.next().ok_or("missing coordinate")?)?;
    }
    if values.next().is_some() {
        return Err(format!("expected {N} comma-separated numbers"));
    }
    Ok(result)
}
fn euler(v: Vec3) -> Quat {
    Quat::from_euler(
        EulerRot::XYZEx,
        v.x.to_radians(),
        v.y.to_radians(),
        v.z.to_radians(),
    )
    .normalize()
}
fn range(x: &str, min: f32, max: f32) -> Res<f32> {
    let n = scalar(x)?;
    if !(min..=max).contains(&n) {
        return Err(format!("expected {min}..{max}"));
    }
    Ok(n)
}
fn length(x: &str) -> Res<f32> {
    range(x, 1e-6, 1e6)
}
fn count(x: &str, min: usize, max: usize) -> Res<usize> {
    x.parse()
        .ok()
        .filter(|n| (min..=max).contains(n))
        .ok_or_else(|| format!("expected integer {min}..{max}"))
}
fn terms<'a>(a: &'a [&'a str]) -> (&'a [&'a str], &'a [&'a str]) {
    a.split_at(
        a.iter()
            .position(|x| x.contains('=') || x.starts_with(':'))
            .unwrap_or(a.len()),
    )
}
fn names(args: &[&str], min: usize, max: usize) -> Res<Vec<String>> {
    if !(min..=max).contains(&args.len()) {
        return Err(format!("expected {min}..{max} IDs"));
    }
    args.iter()
        .map(|x| {
            id(x)?;
            Ok(x.to_string())
        })
        .collect()
}

struct Options<'a>(BTreeMap<&'a str, &'a str>);
impl<'a> Options<'a> {
    fn new(fields: &[&'a str], allowed: &[&str]) -> Res<Self> {
        let mut map = BTreeMap::new();
        for &field in fields {
            let (key, value) = if let Some(mat) = field.strip_prefix(':') {
                ("mat", mat)
            } else {
                field.split_once('=').ok_or("expected key=value option")?
            };
            if !allowed.contains(&key) || value.is_empty() || map.insert(key, value).is_some() {
                return Err(format!("invalid or duplicate option {key:.40}"));
            }
        }
        Ok(Self(map))
    }
    fn get(&self, k: &str) -> Option<&'a str> {
        self.0.get(k).copied()
    }
    fn num(&self, k: &str, default: f32, min: f32, max: f32) -> Res<f32> {
        self.get(k).map_or(Ok(default), |x| range(x, min, max))
    }
    fn int(&self, k: &str, default: usize, min: usize, max: usize) -> Res<usize> {
        self.get(k).map_or(Ok(default), |x| count(x, min, max))
    }
    fn flag(&self, k: &str, default: bool) -> Res<bool> {
        match self.get(k) {
            None => Ok(default),
            Some("on") => Ok(true),
            Some("off") => Ok(false),
            _ => Err(format!("{k} needs on or off")),
        }
    }
    fn list(&self, k: &str) -> Res<Vec<String>> {
        let Some(v) = self.get(k) else {
            return Ok(vec![]);
        };
        names(&v.split(',').take(17).collect::<Vec<_>>(), 1, 16)
    }
    fn vector(&self, k: &str, default: Vec3) -> Res<Vec3> {
        self.get(k).map_or(Ok(default), xyz)
    }
}

fn publish(
    s: &mut Scene,
    name: &str,
    m: Mesh,
    w: Option<Weights>,
    material: Option<&str>,
    masks: Option<&[u32]>,
) -> Res<()> {
    validate(&m)?;
    let mut saved_masks = None;
    if let Some(mat) = material {
        s.mat(mat)?
    }
    if let Some(o) = s.objects.get(name) {
        s.independent(name)?;
        let different = o.mesh.indices != m.indices || o.mesh.positions.len() != m.positions.len();
        if different {
            s.no_regions(name)?;
        }
        if masks.is_none() && s.rig.deformation_flags(name).2 {
            if different {
                return Err("correctives need matching topology or explicit transfer".into());
            }
            saved_masks = s.rig.corrective_masks(name, &o.draw(s));
        }
        if s.instances(name)
            .any(|i| s.rig.has_pins(i) || s.rig.deformation_flags(i).2)
        {
            return Err("unlink pinned instances before changing a surface".into());
        }
        if w.is_none() && s.rig.has_pins(name) {
            if different {
                return Err("rebuild would invalidate pinned skin, unbind first".into());
            }
            let d = o.draw(s);
            let moved = (0..m.positions.len())
                .filter(|&i| m.positions[i] != o.mesh.positions[i])
                .collect::<Vec<_>>();
            if !moved.is_empty() {
                s.rig.offset_weights(name, &d, &m, &moved);
            }
        }
        s.update_mesh(name, Arc::new(m))?;
        if let Some(mat) = material {
            Arc::make_mut(&mut s.objects).get_mut(name).unwrap().mat = mat.into();
        }
    } else {
        s.insert(
            name,
            Object {
                sockets: Arc::default(),
                mesh: Arc::new(m),
                mat: material.unwrap_or("default").into(),
                position: Vec3::ZERO,
                rotation: Quat::IDENTITY,
                scale: Vec3::ONE,
            },
        )?;
    }
    check_world(s, name)?;
    if let Some(weights) = w {
        apply_skin(s, name, &weights)?;
    }
    if let Some(values) = masks.or(saved_masks.as_deref()) {
        let draw = s.get(name)?.draw(s);
        s.rig.set_corrective_masks(name, &draw, values)?;
    }
    Ok(())
}

fn apply_skin(s: &mut Scene, name: &str, weights: &[Skin]) -> Res<()> {
    if s.effects
        .items
        .values()
        .any(|fx| matches!(fx,effects::Effect::Panel{target,..} if target==name))
    {
        return Err("panel targets must stay unbound".into());
    }
    let draw = s.get(name)?.draw(s);
    s.rig.set_surface_weights(name, &draw, weights)
}

impl State {
    fn check_limits(&self) -> Res<()> {
        let (mut layers, mut bases, mut offsets) = (0, 0, 0);
        for stack in self.sculpts.values() {
            let (count, faces, points) = stack.cost();
            layers += count;
            bases += faces;
            offsets += points;
        }
        if bases > MAX_TRIS || offsets > MAX_TRIS {
            return Err("too many stored sculpt faces or displacements".into());
        }
        let anchors = self.guides.values().map(|g| g.anchors.len()).sum::<usize>()
            + self
                .nodes
                .values()
                .filter_map(|n| n.roots.as_deref())
                .map(|r| r.samples.len())
                .sum::<usize>();
        if anchors > MAX_ANCHORS {
            return Err("too many stored guides or growth roots".into());
        }
        if self.landmarks.len()
            + self.rings.len()
            + self.guides.len()
            + self.masks.len()
            + self.nodes.len()
            + self.patches.len()
            + self.sculpts.len()
            + self.wraps.len()
            + layers
            > MAX_RECORDS
        {
            return Err("organic controller limit".into());
        }
        Ok(())
    }

    fn get<T: Generator>(&self, name: &str) -> Res<&T> {
        self.nodes
            .get(name)
            .and_then(|n| (&*n.generator as &dyn Any).downcast_ref())
            .ok_or_else(|| format!("wrong or missing organic controller {name:.64}"))
    }
    fn current(&self, s: &Scene, name: &str) -> Res<&Node> {
        let n = self.nodes.get(name).ok_or("unknown organic output")?;
        let o = s.get(name)?;
        if !n
            .last
            .as_ref()
            .is_some_and(|last| last.ptr_eq(&Arc::downgrade(&o.mesh)))
        {
            return Err(format!(
                "{name} was edited outside its controller, orgrelease it first"
            ));
        }
        Ok(n)
    }
    fn register<T: Generator>(
        &mut self,
        s: &mut Scene,
        name: &str,
        g: T,
        material: Option<&str>,
    ) -> Res<()> {
        let mut last = None;
        let mut inherited_skin = None;
        if let Some(node) = self.nodes.get(name) {
            self.get::<T>(name)?;
            self.current(s, name)?;
            last = node.last.clone();
            inherited_skin = node.inherited_skin;
        } else if g.mounted() {
            s.get(name)?;
        } else if s.objects.contains_key(name) {
            return Err(format!("{name} exists, use a new organic output ID"));
        }
        if let Some(mat) = material {
            s.mat(mat)?;
        }
        self.nodes.insert(
            name.into(),
            Node {
                generator: Arc::new(g),
                last,
                inherited_skin,
                material: material.map(str::to_string),
                report: String::new(),
                roots: None,
            },
        );
        self.rebuild(s, vec![name.to_string()], true)
    }

    // Stable order, explicit cycle check and bounded fanout. Updating a single
    // guide must not rebuild disconnected anatomy or duplicate shared descendants.
    fn rebuild(&mut self, s: &mut Scene, roots: Vec<String>, force: bool) -> Res<()> {
        let mut dirty = roots.into_iter().collect::<BTreeSet<_>>();
        let mut ready = BTreeSet::new();
        let mut reverse = BTreeMap::<String, Vec<String>>::new();
        let mut inputs = BTreeMap::new();
        let mut degree = BTreeMap::new();
        for (name, node) in &self.nodes {
            let deps = node.generator.inputs();
            let mut n = 0;
            for d in &deps {
                if self.nodes.contains_key(d) {
                    reverse.entry(d.clone()).or_default().push(name.clone());
                    n += 1;
                }
            }
            inputs.insert(name.clone(), deps);
            if n == 0 {
                ready.insert(name.clone());
            }
            degree.insert(name.clone(), n);
        }
        let mut visited = 0;
        let mut work = 0;
        let mut sources = 0;
        while let Some(name) = ready.pop_first() {
            visited += 1;
            if force && dirty.contains(&name) || inputs[&name].iter().any(|d| dirty.contains(d)) {
                crate::operation::checkpoint()?;
                sources += inputs[&name]
                    .iter()
                    .filter_map(|d| s.objects.get(d))
                    .map(Object::tris)
                    .sum::<usize>();
                if sources > MAX_SAMPLE_WORK {
                    return Err("organic rebuild exceeds source triangle limit".into());
                }
                let node = &self.nodes[&name];
                if node.last.is_some() {
                    self.current(s, &name)?;
                }
                let product = node
                    .generator
                    .build(s, self, &name)
                    .map_err(|e| format!("{name}: {e}"))?;
                let owns_skin = product.weights.is_some();
                if let Some(old) = node.inherited_skin {
                    let current = sculpt::skin_stamp(s, &name)?;
                    if current.is_some() && current != Some(old) && owns_skin {
                        return Err(format!(
                            "{name} has edited weights, orgrelease it before rebuilding inherited skin"
                        ));
                    }
                    // A host can be unbound between authoring commands.
                    // Remove only the untouched binding we installed.
                    if !owns_skin && current == Some(old) {
                        let (_, dual, corrected) = s.rig.deformation_flags(&name);
                        if dual || corrected || self.sculpts.contains_key(&name) {
                            return Err(format!(
                                "release or bake {name} before removing inherited skin"
                            ));
                        }
                        s.rig.forget(&name);
                    }
                }
                if let Some(m) = product.mesh {
                    work += m.indices.len() / 3;
                    if work > MAX_TRIS {
                        return Err("organic rebuild exceeds triangle work limit".into());
                    }
                    if let Some(stack) = self.sculpts.get_mut(&name) {
                        stack.check(s, &name)?;
                        stack.rebase(m, product.weights)?;
                        stack.commit(s, &name, node.material.as_deref())?;
                    } else {
                        publish(s, &name, m, product.weights, node.material.as_deref(), None)?;
                    }
                } else if let Some(weights) = product.weights {
                    apply_skin(s, &name, &weights)?;
                }
                if let Some((position, rotation)) = product.frame {
                    if !valid(position)
                        || !rotation.is_normalized()
                        || s.attachments.contains_key(&name)
                    {
                        return Err(format!(
                            "invalid transform or snapped assembly child {name}"
                        ));
                    }
                    let o = Arc::make_mut(&mut s.objects)
                        .get_mut(&name)
                        .ok_or("missing assembly child")?;
                    o.position = position;
                    o.rotation = rotation;
                    check_world(s, &name)?;
                }
                let n = self.nodes.get_mut(&name).unwrap();
                n.report = product.report;
                n.inherited_skin = if owns_skin {
                    sculpt::skin_stamp(s, &name)?
                } else {
                    None
                };
                n.roots = product.roots;
                n.last = Some(Arc::downgrade(&s.get(&name)?.mesh));
                n.material = None;
                dirty.insert(name.clone());
            }
            if let Some(children) = reverse.get(&name) {
                for c in children {
                    let d = degree.get_mut(c).unwrap();
                    *d -= 1;
                    if *d == 0 {
                        ready.insert(c.clone());
                    }
                }
            }
        }
        if visited != self.nodes.len() {
            return Err("cycle in organic attachment graph".into());
        }
        Ok(())
    }
    fn control(&mut self, s: &mut Scene, name: &str, args: &[&str], op: &str) -> Res<()> {
        match (op, args) {
            ("landmark", [parent, offset, rest @ ..]) if rest.len() <= 1 => {
                let touched = self.set_mark(
                    name,
                    parent,
                    xyz(offset)?,
                    rest.first().map_or(Ok(Vec3::ZERO), |p| xyz(p))?,
                )?;
                self.rebuild(s, touched, false)
            }
            ("bodyring", [mark, x, y, rest @ ..]) => {
                self.set_ring(name, mark, x, y, rest)?;
                self.rebuild(s, vec![format!("#{name}")], false)
            }
            ("fleshblend", args) => self.blend(s, name, args),
            ("muscle", [n, rest @ ..]) => self.muscle(s, name, n, rest),
            ("flowguide", [host, kind, coords @ ..]) => {
                self.create_guide(s, name, host, kind, coords)?;
                self.rebuild(s, vec![format!("%{name}")], false)
            }
            ("patchmask", [host, p, r, rest @ ..]) => {
                self.create_mask(s, name, host, p, r, rest)?;
                self.rebuild(s, vec![format!("~{name}")], false)
            }
            ("retopostrip", args) => self.strip(s, name, args),
            ("wrapskin", args) => self.wrap(s, name, args),
            ("plating", args) => self.plates(s, name, args),
            ("groom" | "groomlod" | "groomcomb", args) => self.groom(s, name, args, op),
            ("webspar", args) => self.spar(s, name, args),
            ("wingweb", args) => self.web(s, name, args),
            ("organlink" | "organhinge" | "patchlink", args) => self.mount(s, name, args, op),
            ("eyelid", args) => self.lid(s, name, args),
            ("eyeblink", args) => self.blink(s, name, args),
            ("skinbridge", args) => self.sleeve(s, name, args),
            ("dynpatch", args) => self.refine(s, name, args),
            #[cfg(feature = "sculpt")]
            ("sculptlayer" | "sculptstroke" | "sculptset" | "sculptbase" | "sculptfreeze", _) => {
                self.sculpt_edit(s, name, args, op)
            }
            ("orgsync", []) => {
                s.get(name)?;
                self.rebuild(s, vec![name.into()], true)
            }
            ("orgrelease", []) => {
                self.nodes.remove(name).ok_or("unknown organic output")?;
                Ok(())
            }
            _ => Err(format!("invalid arguments, use help {op}")),
        }
    }
}
pub(super) fn query(s: &Scene, f: &[&str]) -> Res<Option<String>> {
    let st = &s.organics;
    let answer = match f {
        ["flowcheck", low, high, args @ ..] => retopo::compare(s, low, high, args)?,
        ["wrapinfo", name] => {
            let (last, info) = st.wraps.get(*name).ok_or("no wrap on this mesh")?;
            if !last.ptr_eq(&Arc::downgrade(&s.get(name)?.mesh)) {
                return Err("mesh changed since wrap".into());
            }
            info.clone()
        }
        ["rootinfo", name, i] => st.root_info(s, name, i)?,
        ["groomcheck", name, rest @ ..] => st.groom_cost(s, name, rest)?,
        ["webcheck", name, rest @ ..] => st.web_check(s, name, rest)?,
        ["organfit", name, rest @ ..] => st.fit(s, name, rest)?,
        ["organcontact", a, b, rest @ ..] => contact::check(s, a, b, rest)?,
        #[cfg(feature = "sculpt")]
        ["sculptinfo", name] => st.layer_info(s, name)?,
        ["patchcheck", name] => {
            let record = st.patches.get(*name).ok_or("no refinement record")?;
            if !record.last.ptr_eq(&Arc::downgrade(&s.get(name)?.mesh)) {
                return Err("refined mesh changed since patch".into());
            }
            record.report(name)
        }
        ["anatomycheck", name] => st.anatomy(name)?,
        ["orginfo", name] => {
            let n = st.current(s, name)?;
            format!(
                "{name} {} tris={} vertices={}",
                n.report,
                s.get(name)?.tris(),
                s.get(name)?.mesh.positions.len()
            )
        }
        ["guideinfo", name, opts @ ..] if opts.len() <= 1 => {
            let g = st.guides.get(*name).ok_or("unknown flow guide")?;
            let m = world_source(s, &g.host)?;
            let i = opts
                .first()
                .map_or(Ok(0), |x| count(x, 0, g.anchors.len() - 1))?;
            let a = g.anchors[i].resolve(&m, &mut None)?;
            format!(
                "{name} host={} loop={} points={} point={i} xyz={:?} vertices={:?} bary={:?}",
                g.host,
                g.ring,
                g.anchors.len(),
                a.point(&m)?.to_array(),
                a.tri,
                a.bary.to_array()
            )
        }
        _ => return Ok(None),
    };
    Ok(Some(answer))
}
pub(super) fn edit(s: &mut Scene, f: &[&str], _dir: &Path) -> Res<bool> {
    let [op, name, args @ ..] = f else {
        return Ok(false);
    };
    if !matches!(
        *op,
        "landmark"
            | "bodyring"
            | "muscle"
            | "fleshblend"
            | "flowguide"
            | "patchmask"
            | "organlink"
            | "organhinge"
            | "patchlink"
            | "eyelid"
            | "eyeblink"
            | "skinbridge"
            | "webspar"
            | "wingweb"
            | "groom"
            | "groomlod"
            | "groomcomb"
            | "plating"
            | "retopostrip"
            | "wrapskin"
            | "dynpatch"
            | "sculptlayer"
            | "sculptstroke"
            | "sculptset"
            | "sculptbase"
            | "sculptfreeze"
            | "orgsync"
            | "orgrelease"
    ) {
        return Ok(false);
    }
    id(name)?;
    let mut data = std::mem::take(&mut s.organics);
    let st = Arc::make_mut(&mut data);
    let result = st
        .control(s, name, args, op)
        .and_then(|()| st.check_limits())
        .map(|()| true);
    s.organics = data;
    result
}

/// Shared local-space surface lookup for shading, cutter attribute transfer
/// and cross-mesh correspondence. Retain render indices to disambiguate seams.
pub(super) fn closest_samples(mesh: &Mesh, points: &[Vec3]) -> Res<Vec<([u32; 3], Vec3, f32)>> {
    if points.len() > 3 * MAX_SURFACE {
        return Err("surface sample limit".into());
    }
    let tree = Tree::new(mesh)?;
    points
        .iter()
        .map(|&p| {
            let hit = tree.nearest(p)?;
            Ok((hit.anchor.tri, hit.anchor.bary, hit.distance))
        })
        .collect()
}

pub(super) fn history_cost(old: &Scene, new: &Scene) -> usize {
    let (a, b) = (&old.organics, &new.organics);
    if Arc::ptr_eq(a, b) {
        return 0;
    }
    (a.landmarks.len()
        + a.rings.len()
        + a.masks.len()
        + a.guides.len()
        + a.patches.len()
        + a.wraps.len())
        * 384
        + a.guides
            .values()
            .map(|g| std::mem::size_of_val(&*g.anchors))
            .sum::<usize>()
        + a.nodes
            .values()
            .map(|n| {
                1024 + n.report.capacity()
                    + n.roots
                        .as_ref()
                        .map_or(0, |r| std::mem::size_of_val(r.samples.as_slice()))
            })
            .sum::<usize>()
        + a.sculpts
            .values()
            .map(|layer| layer.history_cost())
            .sum::<usize>()
}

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
#[cfg(feature = "sculpt")]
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
sculptstroke layer grab|clay|smooth|flatten|inflate|crease|scrape|pinch x,y,z[/x,y,z/..] radius strength [dir=x,y,z] [mask=name,...] [mirror=x|y|z] [taper=0..1] [pose=clip,t]
sculptset layer on|off|amount
sculptbase object sx,sy,sz | from shape
sculptfreeze object
sculptbake object [size=1024] [shade=.3] (fine levels become maps of the low-poly base)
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
    #[cfg(feature = "sculpt")]
    sculpts: BTreeMap<String, sculpt::Stack>,
}

impl Scene {
    /// The part a sculpt layer lies on.
    pub(super) fn sculpted(&self, layer: &str) -> Option<String> {
        #[cfg(feature = "sculpt")]
        for (id, stack) in &self.organics.sculpts {
            if stack.has(layer) {
                return Some(id.clone());
            }
        }
        #[cfg(not(feature = "sculpt"))]
        let _ = layer;
        None
    }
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
    crate::parse::split::<N>(token, "number")
}
fn euler(v: Vec3) -> Quat {
    crate::parse::euler_xyz_deg(v).normalize()
}
fn range(x: &str, min: f32, max: f32) -> Res<f32> {
    let n = crate::parse::number(x, "number")?;
    if !(min..=max).contains(&n) {
        return Err(format!("expected {min}..{max}"));
    }
    Ok(n)
}
fn length(x: &str) -> Res<f32> {
    range(x, 1e-6, 1e6)
}
fn count(x: &str, min: usize, max: usize) -> Res<usize> {
    crate::parse::count(x, min, max, "integer")
        .map_err(|_| format!("expected integer {min}..{max}"))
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
        let named = |e| format!("{k}: {e}");
        self.get(k)
            .map_or(Ok(default), |x| range(x, min, max).map_err(named))
    }
    fn int(&self, k: &str, default: usize, min: usize, max: usize) -> Res<usize> {
        let named = |e| format!("{k}: {e}");
        self.get(k)
            .map_or(Ok(default), |x| count(x, min, max).map_err(named))
    }
    fn flag(&self, k: &str, default: bool) -> Res<bool> {
        match self.get(k) {
            None => Ok(default),
            Some("on") => Ok(true),
            Some("off") => Ok(false),
            _ => Err(format!("{k} needs on or off")),
        }
    }
    fn axis(&self, k: &str) -> Res<Option<usize>> {
        match self.get(k) {
            None => Ok(None),
            Some("x") => Ok(Some(0)),
            Some("y") => Ok(Some(1)),
            Some("z") => Ok(Some(2)),
            _ => Err(format!("{k} expects x, y or z")),
        }
    }
    fn list(&self, k: &str) -> Res<Vec<String>> {
        let Some(v) = self.get(k) else {
            return Ok(vec![]);
        };
        let list = names(&v.split(',').take(17).collect::<Vec<_>>(), 1, 16)?;
        let mut seen = BTreeSet::new();
        if list.iter().any(|x| !seen.insert(x.as_str())) {
            return Err(format!("duplicate {k} ID"));
        }
        Ok(list)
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
        #[cfg(feature = "sculpt")]
        let (sculpt_records, layers) = {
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
            (self.sculpts.len(), layers)
        };
        #[cfg(not(feature = "sculpt"))]
        let (sculpt_records, layers) = (0, 0);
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
            + sculpt_records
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
        // After its part was deleted, a name is free again.
        if !g.mounted() && !s.objects.contains_key(name) {
            self.nodes.remove(name);
        }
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
            // Its part was deleted, so there is nothing to keep up to date.
            let gone = self.nodes[&name].last.is_some() && !s.objects.contains_key(&name);
            let asked = force && dirty.contains(&name);
            if !gone && (asked || inputs[&name].iter().any(|d| dirty.contains(d))) {
                crate::operation::checkpoint()?;
                let mut seen_inputs = BTreeSet::new();
                sources += inputs[&name]
                    .iter()
                    .filter(|d| seen_inputs.insert(d.as_str()))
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
                    let current = skin_stamp(s, &name)?;
                    if current.is_some() && current != Some(old) && owns_skin {
                        return Err(format!(
                            "{name} has edited weights, orgrelease it before rebuilding inherited skin"
                        ));
                    }
                    // A host can be unbound between authoring commands.
                    // Remove only the untouched binding we installed.
                    if !owns_skin && current == Some(old) {
                        let (_, dual, corrected) = s.rig.deformation_flags(&name);
                        #[cfg(feature = "sculpt")]
                        let sculpted = self.sculpts.contains_key(&name);
                        #[cfg(not(feature = "sculpt"))]
                        let sculpted = false;
                        if dual || corrected || sculpted {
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
                    #[cfg(feature = "sculpt")]
                    if let Some(stack) = self.sculpts.get_mut(&name) {
                        stack.check(s, &name)?;
                        stack.rebase(m, product.weights)?;
                        stack.commit(s, &name, node.material.as_deref())?;
                    } else {
                        publish(s, &name, m, product.weights, node.material.as_deref(), None)?;
                    }
                    #[cfg(not(feature = "sculpt"))]
                    publish(s, &name, m, product.weights, node.material.as_deref(), None)?;
                } else if let Some(weights) = product.weights {
                    #[cfg(feature = "sculpt")]
                    if let Some(stack) = self.sculpts.get_mut(&name) {
                        stack.rebind(s, &name, weights)?;
                    } else {
                        apply_skin(s, &name, &weights)?;
                    }
                    #[cfg(not(feature = "sculpt"))]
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
                    skin_stamp(s, &name)?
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
    fn control(&mut self, s: &mut Scene, name: &str, args: &[&str], op: &str) -> Res<bool> {
        let bad = || Err(format!("invalid arguments, use help {op}"));
        let valid_id = id(name);
        match op {
            "landmark" => {
                valid_id?;
                let [parent, offset, rest @ ..] = args else {
                    return bad();
                };
                if rest.len() > 1 {
                    return bad();
                }
                let touched = self.set_mark(
                    name,
                    parent,
                    xyz(offset)?,
                    rest.first().map_or(Ok(Vec3::ZERO), |p| xyz(p))?,
                )?;
                self.rebuild(s, touched, false)?;
            }
            "bodyring" => {
                valid_id?;
                let [mark, x, y, rest @ ..] = args else {
                    return bad();
                };
                self.set_ring(name, mark, x, y, rest)?;
                self.rebuild(s, vec![format!("#{name}")], false)?;
            }
            "fleshblend" => {
                valid_id?;
                self.blend(s, name, args)?;
            }
            "muscle" => {
                valid_id?;
                let [n, rest @ ..] = args else {
                    return bad();
                };
                self.muscle(s, name, n, rest)?;
            }
            "flowguide" => {
                valid_id?;
                let [host, kind, coords @ ..] = args else {
                    return bad();
                };
                self.create_guide(s, name, host, kind, coords)?;
                self.rebuild(s, vec![format!("%{name}")], false)?;
            }
            "patchmask" => {
                valid_id?;
                let [host, p, r, rest @ ..] = args else {
                    return bad();
                };
                self.create_mask(s, name, host, p, r, rest)?;
                self.rebuild(s, vec![format!("~{name}")], false)?;
            }
            "retopostrip" => {
                valid_id?;
                self.strip(s, name, args)?;
            }
            "wrapskin" => {
                valid_id?;
                self.wrap(s, name, args)?;
            }
            "plating" => {
                valid_id?;
                self.plates(s, name, args)?;
            }
            "groom" | "groomlod" | "groomcomb" => {
                valid_id?;
                self.groom(s, name, args, op)?;
            }
            "webspar" => {
                valid_id?;
                self.spar(s, name, args)?;
            }
            "wingweb" => {
                valid_id?;
                self.web(s, name, args)?;
            }
            "organlink" | "organhinge" | "patchlink" => {
                valid_id?;
                self.mount(s, name, args, op)?;
            }
            "eyelid" => {
                valid_id?;
                self.lid(s, name, args)?;
            }
            "eyeblink" => {
                valid_id?;
                self.blink(s, name, args)?;
            }
            "skinbridge" => {
                valid_id?;
                self.sleeve(s, name, args)?;
            }
            "dynpatch" => {
                valid_id?;
                self.refine(s, name, args)?;
            }
            #[cfg(feature = "sculpt")]
            "sculptlayer" | "sculptstroke" | "sculptset" | "sculptbase" | "sculptfreeze"
            | "sculptbake" => {
                valid_id?;
                self.sculpt_edit(s, name, args, op)?;
            }
            "orgsync" => {
                valid_id?;
                if !args.is_empty() {
                    return bad();
                }
                s.get(name)?;
                self.rebuild(s, vec![name.into()], true)?;
            }
            "orgrelease" => {
                valid_id?;
                if !args.is_empty() {
                    return bad();
                }
                self.nodes.remove(name).ok_or("unknown organic output")?;
            }
            _ => return Ok(false),
        }
        Ok(true)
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
            let extra = st
                .groom_summary(s, name)?
                .map_or(String::new(), |c| format!(" {c}"));
            format!(
                "{name} {}{extra} tris={} vertices={}",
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
    let mut data = std::mem::take(&mut s.organics);
    let st = Arc::make_mut(&mut data);
    let result = match st.control(s, name, args, op) {
        Ok(true) => st.check_limits().map(|()| true),
        other => other,
    };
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
    Ok(tree
        .nearest_batch(points)?
        .into_iter()
        .map(|hit| (hit.anchor.tri, hit.anchor.bary, hit.distance))
        .collect())
}

pub(super) fn history_cost(old: &Scene, new: &Scene) -> usize {
    let (a, b) = (&old.organics, &new.organics);
    if Arc::ptr_eq(a, b) {
        return 0;
    }
    let bytes = (a.landmarks.len()
        + a.rings.len()
        + a.masks.len()
        + a.guides.len()
        + a.patches.len()
        + a.wraps.len())
        * 384
        + crate::parse::map_history_cost(
            &a.guides,
            &b.guides,
            |x, y| Arc::ptr_eq(&x.anchors, &y.anchors),
            |g| std::mem::size_of_val(&*g.anchors),
        )
        + a.nodes
            .iter()
            .map(|(id, n)| {
                let shared_roots = n.roots.as_ref().is_some_and(|r| {
                    b.nodes
                        .get(id)
                        .and_then(|other| other.roots.as_ref())
                        .is_some_and(|r2| Arc::ptr_eq(r, r2))
                });
                1024 + n.report.capacity()
                    + if shared_roots {
                        0
                    } else {
                        n.roots
                            .as_ref()
                            .map_or(0, |r| std::mem::size_of_val(r.samples.as_slice()))
                    }
            })
            .sum::<usize>();
    #[cfg(feature = "sculpt")]
    let bytes = bytes
        + a.sculpts
            .iter()
            .map(|(id, stack)| stack.history_cost(b.sculpts.get(id)))
            .sum::<usize>();
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_edit(s: &Scene, code: &str) -> Scene {
        s.batch(code, Path::new("."))
            .unwrap_or_else(|e| panic!("edit failed for `{code}`: {e}"))
            .0
            .expect("expected scene edit")
    }

    fn run_query(s: &Scene, code: &str) -> String {
        let (next, _, answer) = s
            .batch(code, Path::new("."))
            .unwrap_or_else(|e| panic!("query failed for `{code}`: {e}"));
        assert!(next.is_none());
        answer
    }

    #[test]
    fn b1_anchor_reproject_does_not_teleport_on_unrelated_topology_rebuild() {
        let base = run_edit(
            &Scene::default(),
            "sphere a 1 16 8;sphere b .5 12 6 @.7,0,0;fleshblend f .18 .2 a +b;
             flowguide g f path 0,0,1 0,0,-1;sphere pin .05;patchlink pin f 0,0,1",
        );
        let before_g = run_query(&base, "guideinfo g 0");
        let before_pin = base.objects["pin"].position;
        // Shrink cell so rebuilt mesh has strictly MORE vertices with unrelated ordering.
        let rebuilt = run_edit(&base, "fleshblend f .14 .2 a +b");
        assert!(rebuilt.objects["f"].mesh.positions.len() > base.objects["f"].mesh.positions.len());
        let after_g = run_query(&rebuilt, "guideinfo g 0");
        assert_ne!(before_g, after_g);
        let after_pin = rebuilt.objects["pin"].position;
        assert!(
            after_pin.distance(before_pin) < 0.08,
            "patchlink teleported: before={before_pin:?} after={after_pin:?}"
        );
    }

    #[test]
    fn b2_b3_contact_coincident_and_separated_dense_meshes() {
        let s = run_edit(
            &Scene::default(),
            "box a 1 1 1;box b 1 1 1;box kiss 1 1 1 @1,0,0;
             torus t1 .5 .15 16 8;torus t2 .5 .15 16 8",
        );
        assert!(run_query(&s, "organcontact a b").contains("penetrations=1"));
        assert!(
            s.batch("organcontact a b strict=on", Path::new("."))
                .is_err()
        );
        assert!(run_query(&s, "organcontact a kiss").contains("penetrations=0"));
        assert!(run_query(&s, "organcontact t1 t2").contains("penetrations=1"));

        // Two separated ~2000-triangle spheres must use dual-BVH and stay far under work budget.
        let dense = run_edit(
            &Scene::default(),
            "sphere s1 .2 32 32;sphere s2 .2 32 32 @1,0,0",
        );
        let rep = run_query(&dense, "organcontact s1 s2 min=.59 strict=on");
        assert!(
            rep.contains("penetrations=0") && rep.contains("ok=true"),
            "{rep}"
        );
    }

    #[test]
    fn b6_dynpatch_default_weights_are_consistent_across_patch() {
        let base = run_edit(
            &Scene::default(),
            "sphere low 1 12 6;sphere high 1 24 12;
             joint root - 0 0 0;joint j1 root 0 0 0;joint j2 root 0 0 0;
             bind low j1;bind high j2",
        );
        let refined = run_edit(
            &base,
            "dynpatch low 1,0,0 .45 1 detail=high cage=.15 strict=on",
        );
        let draw = refined.get("low").unwrap().draw(&refined);
        let weights = refined.rig.surface_weights("low", &draw).unwrap();
        let j2_skin = skin_for_joint(&refined, "j2").unwrap();
        let mut checked = 0;
        for (p, w) in refined.objects["low"].mesh.positions.iter().zip(&weights) {
            if Vec3::from(*p).distance(Vec3::X) < 0.44 {
                assert_eq!(*w, j2_skin, "checkerboard weight at {p:?}");
                checked += 1;
            }
        }
        assert!(checked >= 5);
    }

    #[test]
    fn b7_b18_b19_closest_degenerate_and_empty_volume() {
        assert_eq!(signed_volume(&Mesh::default()), 0.);
        let d = project::triangle_distance(Vec3::new(1., 2., 3.), [Vec3::ZERO; 3]);
        assert!(d.is_finite() && (d - Vec3::new(1., 2., 3.).length()).abs() < 1e-5);
    }

    #[test]
    fn b8_b11_wrap_normal_off_and_mirrored_retopo_auto_poles() {
        let s = run_edit(
            &Scene::default(),
            "sphere high 1 24 12;sphere low .95 12 6;wrapskin low high .15 uv=source normal=off;require",
        );
        let low = &s.objects["low"].mesh;
        // Every split render vertex sharing a geometric position on a smooth sphere
        // must keep matching normals when normal=off.
        let mut by_pos = HashMap::<Point, Vec3>::new();
        for (&p, &n) in low.positions.iter().zip(&low.normals) {
            let k = surface::key(p);
            let v = Vec3::from(n);
            if let Some(&prev) = by_pos.get(&k) {
                assert!(prev.dot(v) > 0.9999, "normal seam crack: {prev:?} vs {v:?}");
            } else {
                by_pos.insert(k, v);
            }
        }

        // Mirrored retopostrip with omitted poles and second guide drawn in reverse.
        let strip = run_edit(
            &Scene::default(),
            "sphere h 1 24 12;
             flowguide g1 h path 0,-.6,-.8 .6,0,-.8 0,.6,-.8;
             flowguide g2 h path 0,1,0 1,0,0 0,-1,0;
             flowguide g3 h path 0,-.6,.8 .6,0,.8 0,.6,.8;
             retopostrip r h 12 g1 g2 g3 bands=2 mirror=x;require",
        );
        let rm = &strip.objects["r"].mesh;
        assert!(signed_volume(rm) > 2.5);
        for &p in &rm.positions {
            let q = Vec3::new(-p[0], p[1], p[2]);
            let best = rm
                .positions
                .iter()
                .map(|&v| Vec3::from(v).distance(q))
                .fold(f32::INFINITY, f32::min);
            assert!(best < 1e-4, "asymmetric mirrored retopo point {p:?}");
        }
    }

    #[test]
    fn b10_b12_b14_creases_groom_clump_and_opposite_normal_patch() {
        // B12: heavy curl + clump stays valid across all 3 tiers and preserves leader curl.
        let g = run_edit(
            &Scene::default(),
            "sphere host 1 16 8;flowguide line host path 0,-1,0 .7,-.7,0 1,0,0;
             groom fur host line 12 .35 .08 curl=.6 clump=.6 cut=2,6;require",
        );
        let check = run_query(&g, "groomcheck fur");
        assert!(check.contains("shell tris="), "{check}");
        assert!(run_query(&g, "orginfo fur").contains("overdraw="));

        // B14: 4-sided coarse box/prism with detail projection.
        let p = run_edit(
            &Scene::default(),
            "sphere coarse 1 4 4;sphere fine 1 24 12;
             dynpatch coarse 1,0,0 .8 1 detail=fine cage=.6;require",
        );
        assert!(p.objects["coarse"].tris() > 16);
    }

    #[cfg(feature = "sculpt")]
    #[test]
    fn b4_b5_b9_b15_sculpt_fixes_and_history_cost() {
        // B4: centered stroke with mirror=x stays symmetric; off-origin host mirrors locally.
        let s = run_edit(
            &Scene::default(),
            "sphere ball 1 16 8;sculptlayer l ball;
             sculptstroke l grab 0,0,1 .6 .5 dir=.1,0,.05 mirror=x;require",
        );
        let bm = &s.objects["ball"].mesh;
        for &p in &bm.positions {
            let q = Vec3::new(-p[0], p[1], p[2]);
            let d = bm
                .positions
                .iter()
                .map(|&v| Vec3::from(v).distance(q))
                .fold(f32::INFINITY, f32::min);
            assert!(d < 1e-5, "centered mirrored stroke asymmetric at {p:?}");
        }
        let off = run_edit(
            &Scene::default(),
            "sphere head 1 16 8 @2,0,0;sculptlayer l head;
             sculptstroke l inflate 3,0,0 .55 .5 mirror=x;require",
        );
        let hm = &off.objects["head"].mesh;
        let left_x = hm
            .positions
            .iter()
            .map(|p| p[0])
            .fold(f32::INFINITY, f32::min);
        assert!(
            left_x < -1.04,
            "local mirror missed opposite side: {left_x}"
        );

        // B5: organlink + sculptlayer survives host rebind & orgsync.
        let mnt = run_edit(
            &Scene::default(),
            "sphere head .5 12 6;sphere eye .1 12 6;organlink eye head 0,0,0;
             sculptlayer l eye 1;sculptstroke l inflate .1,0,0 .05 .2;
             joint root - 0 0 0;joint j1 root 0 0 0;joint j2 root 0 0 0;
             bind head j1;orgsync head;bind head j2;orgsync head;
             sculptstroke l inflate -.1,0,0 .05 .2;require",
        );
        assert!(run_query(&mnt, "sculptinfo l").contains("strokes=2"));

        // B9: amount=2.0 flatten does not overshoot/invert, and smooth rejects negative strength.
        let amt = run_edit(
            &Scene::default(),
            "sphere b 1 16 8;sculptlayer l b;sculptset l 2;
             sculptstroke l flatten 1,0,0 .5 1;require",
        );
        assert!(run_query(&amt, "sculptinfo l").contains("strokes=1"));
        assert!(
            amt.batch("sculptstroke l smooth 1,0,0 .5 -0.3", Path::new("."))
                .is_err()
        );

        // B15: history_cost skips shared base Arc on small strokes.
        let before = run_edit(
            &Scene::default(),
            "sphere hi 1 48 24;sculptlayer l hi;sculptstroke l inflate 1,0,0 .15 .2",
        );
        let after = run_edit(&before, "sculptstroke l inflate -1,0,0 .15 .2");
        let base_bytes = before.objects["hi"].mesh.storage();
        let diff_cost = history_cost(&before, &after);
        assert!(
            diff_cost < base_bytes / 2,
            "history_cost double-charged shared base: diff={diff_cost} base={base_bytes}"
        );
    }
}

//! Recipe ownership is explicit. No nested batches: source changes and host
//! watches are resolved on the caller's staged scene in dependency order.
use super::*;
use std::sync::Weak;

#[derive(Clone, Debug)]
pub(super) struct Spec {
    pub op: String,
    pub args: Vec<String>,
    pub opts: Opts,
}
impl Spec {
    pub fn check(&self, specific: &[&str]) -> Res<()> {
        const SHARED: &[&str] = &[
            "quality",
            "chord",
            "turn",
            "importance",
            "pixels",
            "span",
            "pixel",
            "repeat",
            "crease",
        ];
        for k in self.opts.keys() {
            if !specific.contains(&k.as_str()) && !SHARED.contains(&k.as_str()) {
                return Err(format!("unknown {} option {k}", self.op));
            }
        }
        Ok(())
    }
    pub fn repeat(&self) -> Res<f32> {
        self.opts.number("repeat", 1., 1e-6, 1e6)
    }
    pub fn crease(&self, default: f32) -> Res<f32> {
        self.opts.number("crease", default, 0., 180.)
    }
    fn parse(op: &str, tokens: &[&str]) -> Res<Self> {
        let (args, opts) = options(tokens)?;
        if args.len() > 128 || args.iter().any(|x| x.len() > 16384) {
            return Err("excessive path arguments".into());
        }
        Ok(Self {
            op: op.into(),
            args: args.iter().map(|s| s.to_string()).collect(),
            opts,
        })
    }
}
#[derive(Clone, Debug)]
struct Watch {
    mesh: Weak<Mesh>,
    position: Vec3,
    rotation: Quat,
    scale: Vec3,
}
impl Watch {
    fn capture(o: &Object) -> Self {
        Self {
            mesh: Arc::downgrade(&o.mesh),
            position: o.position,
            rotation: o.rotation,
            scale: o.scale,
        }
    }
    fn same(&self, o: &Object) -> bool {
        self.mesh.as_ptr() == Arc::as_ptr(&o.mesh)
            && self.position == o.position
            && self.rotation == o.rotation
            && self.scale == o.scale
    }
}
#[derive(Clone, Debug, Default)]
pub(super) struct Inputs {
    sources: BTreeSet<String>,
    hosts: BTreeMap<String, Watch>,
    attached: Option<String>,
    pub local_frame: Option<Mat4>,
}
impl Inputs {
    pub fn curve<'a>(&mut self, s: &'a Scene, k: &str) -> Res<&'a Curve> {
        let c = source(s, k)?;
        self.sources.insert(k.to_owned());
        Ok(c)
    }
    pub fn section<'a>(&mut self, s: &'a Scene, k: &str) -> Res<&'a Section> {
        let sec = sections::section(s, k)?;
        self.sources.insert(k.to_owned());
        Ok(sec)
    }
    pub fn host<'a>(&mut self, s: &'a Scene, k: &str, attached: bool) -> Res<&'a Object> {
        let o = s.get(k)?;
        self.hosts.insert(k.to_owned(), Watch::capture(o));
        if attached {
            self.attached = Some(k.to_owned());
        }
        Ok(o)
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct Recipe {
    pub base: Option<Arc<Mesh>>,
    pub stack: Vec<Spec>,
    pub inputs: Inputs,
    output: Weak<Mesh>,
    pub report: String,
    pub features: BTreeMap<u8, Feature>,
}
impl Recipe {
    pub fn pristine(&self, s: &Scene, k: &str) -> Res<()> {
        let o = s.get(k)?;
        if self.output.as_ptr() != Arc::as_ptr(&o.mesh) {
            return Err(format!(
                "{k} was edited outside its recipe; pathdetach {k} to keep that mesh"
            ));
        }
        if s.materials[&o.mat].maps.fixed_uv {
            return Err(format!("clear fixed UV maps on {k} before regenerating"));
        }
        Ok(())
    }
    pub fn evaluate(&mut self, s: &Scene, k: &str) -> Res<Built> {
        let mut refs = Inputs::default();
        let mut product = self.base.as_ref().map(|m| Built {
            mesh: (**m).clone(),
            tags: vec![0; m.indices.len() / 3],
            ..Built::default()
        });
        for spec in &self.stack {
            crate::operation::checkpoint()?;
            if spec.op == "gemcut"
                && let Some(fallback) = spec.opts.get("fallback")
            {
                s.mat(fallback)?;
                if s.materials[fallback]
                    .finish
                    .as_ref()
                    .is_some_and(|f| f.transparent())
                {
                    return Err("gem fallback must be an opaque material".into());
                }
            }
            let q = Quality::read(&spec.opts)?;
            let built = match spec.op.as_str() {
                "railform" | "inlaywire" => rails::build(s, spec, q, &mut refs)?,
                "bladegrind" => ornament::blade(spec, q)?,
                "quillwing" => ornament::feathers(spec, q)?,
                "gemcut" => ornament::gem(spec, q)?,
                "gripwrap" => grip::grip(spec, q)?,
                "runecut" => engrave::apply(
                    s,
                    k,
                    spec,
                    q,
                    &mut refs,
                    product.take().ok_or("missing engraving host")?,
                )?,
                "cagewarp" => cage::apply(
                    s,
                    k,
                    spec,
                    &mut refs,
                    product.take().ok_or("missing deformation host")?,
                )?,
                "skinloft" => sections::loft(s, spec, q, &mut refs)?,
                _ => return Err("unknown recipe".into()),
            };
            built.validate()?;
            product = Some(built);
        }
        self.inputs = refs;
        let built = product.ok_or("empty recipe")?;
        for m in built.finishes.values() {
            s.mat(m)?;
        }
        Ok(built)
    }
}

fn acyclic(s: &Scene, name: &str, refs: &Inputs) -> Res<()> {
    let mut todo = refs.hosts.keys().map(String::as_str).collect::<Vec<_>>();
    let mut seen = BTreeSet::new();
    while let Some(k) = todo.pop() {
        let k = s.linked.get(k).map_or(k, String::as_str);
        if k == name {
            return Err(format!("cyclic path dependency on {name}"));
        }
        if !seen.insert(k) {
            continue;
        }
        if let Some(r) = s.paths.recipes.get(k) {
            todo.extend(r.inputs.hosts.keys().map(String::as_str));
        }
    }
    Ok(())
}
pub(super) fn install(s: &mut Scene, k: &str, mut r: Recipe, create: Option<&[&str]>) -> Res<()> {
    if r.stack.len() > 8 {
        return Err("at most eight recipe layers per object".into());
    }
    if s.paths.recipes.len() >= 4096 && !s.paths.recipes.contains_key(k) {
        return Err("path recipe limit".into());
    }
    if let Some(old) = s.paths.recipes.get(k) {
        old.pristine(s, k)?;
    }
    if create.is_some()
        && (s.objects.contains_key(k)
            || s.paths.curves.contains_key(k)
            || s.paths.sections.contains_key(k))
    {
        return Err(format!("{k} already exists"));
    }
    let mut b = r.evaluate(s, k)?;
    acyclic(s, k, &r.inputs)?;
    let mesh = Arc::new(std::mem::take(&mut b.mesh));
    let host = r
        .inputs
        .attached
        .as_deref()
        .map(|id| s.get(id).map(|o| (o.position, o.rotation, o.scale)))
        .transpose()?;
    if let Some(suffix) = create {
        let mut o = Object {
            sockets: Arc::default(),
            mesh,
            mat: "default".into(),
            position: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
        };
        if host.is_some() && suffix.iter().any(|v| !v.starts_with(':')) {
            return Err("mounted trim takes its transform from the host".into());
        }
        s.suffix(&mut o, suffix)?;
        s.insert(k, o)?;
    } else {
        s.replace(k, mesh)?;
    }
    if let Some((p, t, scale)) = host {
        if s.attachments.contains_key(k) {
            return Err("mounted trim cannot also use a socket".into());
        }
        let o = Arc::make_mut(&mut s.objects).get_mut(k).unwrap();
        (o.position, o.rotation, o.scale) = (p, t, scale);
    }
    if !b.finishes.is_empty() || s.has_topology() {
        let slots = b
            .tags
            .iter()
            .map(|i| b.finishes.get(i).cloned())
            .collect::<Vec<_>>();
        topology::recipe_slots(s, k, &slots)?;
    }
    r.report = b.report;
    r.features = b.features;
    r.output = Arc::downgrade(&s.get(k)?.mesh);
    Arc::make_mut(&mut s.paths)
        .recipes
        .insert(k.to_owned(), Arc::new(r));
    s.audit.take();
    Ok(())
}
pub(super) fn create(s: &mut Scene, op: &str, k: &str, args: &[&str]) -> Res<()> {
    id(k)?;
    let (fields, suffix) = split_suffix(args);
    let spec = Spec::parse(op, fields)?;
    let r = Recipe {
        stack: vec![spec],
        ..Recipe::default()
    };
    install(s, k, r, Some(suffix))
}
pub(super) fn get<'a>(s: &'a Scene, k: &str) -> Res<&'a Recipe> {
    s.paths
        .recipes
        .get(k)
        .map(Arc::as_ref)
        .ok_or_else(|| format!("no path recipe for {k:.64}"))
}
pub(super) fn layer(s: &mut Scene, op: &str, k: &str, args: &[&str]) -> Res<()> {
    let mut r = if let Some(existing) = s.paths.recipes.get(k) {
        (**existing).clone()
    } else {
        s.independent(k)?;
        let o = s.get(k)?;
        if s.has_topology() && topology::query(s, &["cage_info", k]).is_ok_and(|v| v.is_some()) {
            return Err(format!(
                "release the existing editable cage on {k} before adding a path layer"
            ));
        }
        if o.tris() > MAX_FACES || s.materials[&o.mat].maps.fixed_uv {
            return Err("modifier requires <=160000 triangles and editable UVs".into());
        }
        let total: usize = s
            .paths
            .recipes
            .values()
            .filter_map(|r| r.base.as_ref())
            .map(|m| m.indices.len() / 3)
            .sum();
        if total + o.tris() > MAX_TRIS {
            return Err("source mesh snapshot limit".into());
        }
        Recipe {
            base: Some(o.mesh.clone()),
            ..Recipe::default()
        }
    };
    r.stack.push(Spec::parse(op, args)?);
    install(s, k, r, None)
}
pub(super) fn edit(s: &mut Scene, op: &str, k: &str, args: &[&str]) -> Res<()> {
    let mut r = get(s, k)?.clone();
    match (op, args) {
        ("pathdetach", []) => {
            Arc::make_mut(&mut s.paths).recipes.remove(k);
            return Ok(());
        }
        ("pathpop", []) => {
            if r.base.is_none() && r.stack.len() == 1 {
                return Err("cannot pop the source generator; use pathdetach".into());
            }
            r.stack.pop();
            if r.stack.is_empty() {
                r.pristine(s, k)?;
                let mesh = r.base.ok_or("missing source mesh")?;
                s.replace(k, mesh)?;
                if s.has_topology() {
                    topology::recipe_slots(s, k, &vec![None; s.get(k)?.tris()])?;
                }
                Arc::make_mut(&mut s.paths).recipes.remove(k);
                return Ok(());
            }
        }
        ("pathset", fields) => {
            let (pos, changes) = options(fields)?;
            if changes.is_empty() {
                return Err("pathset needs key=value changes".into());
            }
            let i = match pos {
                [] => r.stack.len() - 1,
                [i] => integer(i, 0, r.stack.len() - 1)?,
                _ => return Err("pathset id [layer] key=value ...".into()),
            };
            for (key, v) in changes {
                if v == "-" {
                    if r.stack[i].opts.remove(&key).is_none() {
                        return Err(format!("no explicit option {key} to clear"));
                    }
                } else {
                    r.stack[i].opts.insert(key, v);
                }
            }
        }
        _ => return Err("see help pathset or pathdetach".into()),
    }
    install(s, k, r, None)
}
pub(super) fn info(s: &Scene, k: &str) -> Res<String> {
    let r = get(s, k)?;
    let ob = s.get(k)?;
    let mut text = format!(
        "{k} layers={} triangles={} current={} {}",
        r.stack.len(),
        ob.tris(),
        r.output.as_ptr() == Arc::as_ptr(&ob.mesh),
        r.report
    );
    for (i, spec) in r.stack.iter().enumerate() {
        text.push_str(&format!("\n{i} {} {}", spec.op, spec.args.join(" ")));
        for (key, value) in &spec.opts {
            text.push_str(&format!(" {key}={value}"));
        }
    }
    Ok(text)
}
pub(super) fn refresh(s: &mut Scene, fields: &[&str]) -> Res<()> {
    if s.paths.recipes.keys().any(|k| !s.objects.contains_key(k)) {
        Arc::make_mut(&mut s.paths)
            .recipes
            .retain(|k, _| s.objects.contains_key(k));
    }
    let changed = match fields {
        ["curvept" | "curveknot" | "curvejoin" | "sectionpt", k, ..] => Some(*k),
        _ => None,
    };
    let mut pending = BTreeSet::new();
    for (id, r) in &s.paths.recipes {
        if changed.is_some_and(|k| r.inputs.sources.contains(k)) {
            pending.insert(id.clone());
        }
    }
    // A recipe may depend on a recipe-built host. Recheck only its watchers
    // after writing it, with an explicit global work cap and no recursion.
    let mut count = 0;
    loop {
        for (id, r) in &s.paths.recipes {
            if let Some(matrix) = r.inputs.local_frame
                && s.get(id)?.draw(s).matrix != matrix
            {
                pending.insert(id.clone());
            }
            for (host, w) in &r.inputs.hosts {
                let o = s
                    .get(host)
                    .map_err(|_| format!("{id} depends on {host}; detach or delete {id} first"))?;
                if !w.same(o) {
                    pending.insert(id.clone());
                }
                if r.inputs.attached.as_deref() == Some(host) && w.same(o) {
                    let part = s.get(id)?;
                    if (part.position, part.rotation, part.scale)
                        != (o.position, o.rotation, o.scale)
                    {
                        return Err(format!(
                            "{id} follows {host}; move its host or pathdetach first"
                        ));
                    }
                }
            }
        }
        if pending.is_empty() {
            break;
        }
        let mut progress = false;
        for id in pending.clone() {
            let r = get(s, &id)?;
            if r.inputs
                .hosts
                .keys()
                .any(|k| pending.contains(s.linked.get(k).unwrap_or(k)))
            {
                continue;
            }
            count += 1;
            if count > 4096 {
                return Err("too many recipe updates".into());
            }
            install(s, &id, r.clone(), None).map_err(|e| format!("updating {id}: {e}"))?;
            pending.remove(&id);
            progress = true;
        }
        if !progress {
            return Err("cyclic path dependency".into());
        }
    }
    if count != 0 && !s.attachments.is_empty() {
        s.solve_sockets()?;
    }
    Ok(())
}

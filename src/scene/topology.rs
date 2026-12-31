//! Opt-in editable polygon cages and derived modifier stacks. Legacy objects
//! need neither polygon storage nor a change in their display or export path.
use super::*;
use glam::{Vec2, Vec4};
use std::collections::{BTreeSet, HashSet};
mod cage;
use cage::*;
mod selection;
use selection::*;
mod bevel;
use bevel::*;
mod intersections;
use intersections::*;
mod cuts;
use cuts::*;
mod modifiers;
use modifiers::*;
mod delivery;
mod edges;
mod faces;
mod input;
mod legacy;
mod local;
mod repair;
mod transfer;

#[derive(Clone, Debug, Default)]
pub(super) struct State {
    models: BTreeMap<String, Arc<Model>>,
    links: Arc<BTreeMap<String, String>>,
    hidden: BTreeSet<String>,
    drafts: BTreeMap<String, repair::Draft>,
}
#[derive(Clone, Debug)]
struct Model {
    base: Arc<Cage>,
    base_name: String,
    input: Option<Arc<Cage>>,
    cuts: Vec<Cut>,
    skin: Option<Arc<transfer::SkinBase>>,
    output: Arc<Output>,
    export: Option<Arc<Output>>,
    levels: [usize; 3],
    studio_bake: Option<(u32, u32)>,
    uv_scale: Vec2,
    uv_offset: Vec2,
    sculpt: bool,
    membrane: Option<Membrane>,
    weighting: Option<Weighting>,
    selections: Arc<Selections>,
    fillet: Option<Fillet>,
    stats: FilletStats,
}
impl Model {
    fn new(base: Cage) -> Res<Self> {
        base.check()?;
        let output = Arc::new(base.render()?);
        Ok(Self {
            base: Arc::new(base),
            base_name: String::new(),
            input: None,
            cuts: Vec::new(),
            skin: None,
            output,
            export: None,
            levels: [0; 3],
            studio_bake: None,
            uv_scale: Vec2::ONE,
            uv_offset: Vec2::ZERO,
            sculpt: false,
            membrane: None,
            weighting: None,
            selections: Arc::default(),
            fillet: None,
            stats: FilletStats::default(),
        })
    }
    fn surface(&self, base: &str) -> Res<(Arc<Cage>, FilletStats)> {
        self.at_level(base, self.levels[usize::from(self.sculpt)])
    }
    fn render_level(&self, base: &str, level: usize) -> Res<(Output, FilletStats)> {
        let (c, stats) = self.at_level(base, level)?;
        let output = c.render()?;
        reject_overlap(&output)?;
        Ok((output, stats))
    }
    fn checked_level(&self, base: &str, level: usize) -> Res<(Output, FilletStats)> {
        self.render_level(base, level).map_err(|err| {
            if self.fillet.is_none()
                || err.contains("limit_m=")
                || ![
                    "overlap",
                    "intersection",
                    "folded",
                    "collapsed",
                    "polygon",
                    "coincident",
                    "triangulation",
                ]
                .iter()
                .any(|w| err.contains(w))
            {
                return err;
            }
            // A nonlocal collision has no analytic local setback bound.
            // Report only sizes which pass the complete modifier sequence.
            let mut trial = self.clone();
            for _ in 0..6 {
                if crate::operation::checkpoint().is_err() {
                    return err;
                }
                let radius = {
                    let f = trial.fillet.as_mut().unwrap();
                    f.radius *= 0.5;
                    f.radius
                };
                if (level == 0 || trial.render_level(base, 0).is_ok())
                    && trial.render_level(base, level).is_ok()
                {
                    return format!("{err}. Tested safe bevel size limit_m={radius:.8}");
                }
            }
            err
        })
    }
    fn evaluate(&mut self, s: &Scene, name: &str) -> Res<()> {
        let base = authored_slot(s, name)?;
        let level = self.levels[usize::from(self.sculpt)];
        let (output, stats) = self.checked_level(base, level)?;
        self.export = if self.levels[2] == level {
            None
        } else {
            Some(Arc::new(self.checked_level(base, self.levels[2])?.0))
        };
        self.stats = stats;
        self.output = Arc::new(output);
        Ok(())
    }
}
pub(super) fn active(s: &Scene) -> bool {
    !s.topology.models.is_empty() || !s.topology.drafts.is_empty() || !s.topology.hidden.is_empty()
}

pub(super) fn has_slots(s: &Scene, name: &str) -> bool {
    model(s, name).is_some_and(|m| m.output.slots.iter().any(|(id, _)| !id.is_empty()))
}
fn model<'a>(s: &'a Scene, name: &str) -> Option<&'a Model> {
    let source = s.linked.get(name).map_or(name, String::as_str);
    s.topology.models.get(source).map(Arc::as_ref)
}
// Generated atlas and normal-bake materials carry the resolved channels.
// Keep the authored slot separately for semantic selection and interchange.
fn authored_slot<'a>(s: &'a Scene, name: &str) -> Res<&'a str> {
    let host = &s.get(name)?.mat;
    if s.atlas_mats.contains(host)
        && let Some(m) = model(s, name)
        && !m.base_name.is_empty()
    {
        return Ok(&m.base_name);
    }
    Ok(host)
}
fn object_matrix(o: &Object) -> Mat4 {
    Mat4::from_scale_rotation_translation(o.scale, o.rotation, o.position)
}
fn paginate(items: impl IntoIterator<Item = String>, skip: usize) -> String {
    items
        .into_iter()
        .skip(skip)
        .take(32)
        .collect::<Vec<_>>()
        .join("\n")
}
fn preview_commit(s: &Scene, name: &str, m: Model, fields: &[&str]) -> Res<()> {
    let mut draft = s.clone();
    commit(&mut draft, name, m)?;
    refresh(&mut draft, fields)
}
fn commit(s: &mut Scene, name: &str, mut m: Model) -> Res<()> {
    m.base_name = authored_slot(s, name)?.into();
    s.independent(name)?;
    transfer::regions(s, name, &m.output.mesh)?;
    if !s.rig.is_bound(name) {
        m.skin = None;
    }
    if !m.cuts.is_empty() && m.skin.is_none() {
        m.skin = transfer::SkinBase::capture(s, name)?;
    }
    for k in std::iter::once(name).chain(s.instances(name)) {
        let preview_ok = (m.skin.is_some() && k == name) || s.rig.pins_covered(k, &m.output.mesh);
        let export_ok = m
            .export
            .as_ref()
            .is_none_or(|e| s.rig.pins_covered(k, &e.mesh));
        if !preview_ok || !export_ok {
            return Err(format!("would remove pinned coordinates on {k}"));
        }
    }
    s.update_mesh(name, m.output.mesh.clone())?;
    if let Some(base) = &m.skin {
        let d = s.get(name)?.draw(s);
        let weights = base.transfer(&d.mesh)?;
        s.rig.set_surface_weights(name, &d, &weights)?;
        if let Some(e) = &m.export
            && !s.rig.pins_covered(name, &e.mesh)
        {
            return Err(format!("would remove pinned coordinates on {name}"));
        }
        if m.cuts.is_empty() {
            m.skin = None;
        }
    }
    s.audit.take();
    Arc::make_mut(&mut s.topology)
        .models
        .insert(name.into(), Arc::new(m));
    if !s.attachments.is_empty() {
        s.solve_sockets()?;
    }
    Ok(())
}
pub(super) fn recipe_slots(s: &mut Scene, name: &str, materials: &[Option<String>]) -> Res<()> {
    let o = s.get(name)?;
    if materials.len() != o.tris() {
        return Err(format!(
            "slot count must match {} triangles on {name}",
            o.tris()
        ));
    }
    for mat in materials.iter().flatten() {
        s.mat(mat)?;
    }
    if materials.iter().all(Option::is_none) {
        Arc::make_mut(&mut s.topology).models.remove(name);
        return Ok(());
    }
    let mut cage = Cage::from_mesh(&o.mesh, "triangles")?;
    for (f, m) in cage.faces.values_mut().zip(materials) {
        f.slot = m.clone().unwrap_or_default();
    }
    let m = Model::new(cage)?;
    commit(s, name, m)
}
pub(super) fn refresh(s: &mut Scene, fields: &[&str]) -> Res<()> {
    legacy::sync(s, fields)?;
    // Count retained control data once per allocation. A linked instance,
    // mirror or copy can share a cage and its selections across thousands
    // of parts. Export-only refinement must also respect the scene limit.
    let mut controls = HashSet::new();
    let mut sets = HashSet::new();
    let mut storage = 0usize;
    let mut overrides = 0usize;
    for m in s.topology.models.values() {
        for c in std::iter::once(&m.base).chain(m.input.iter()) {
            if controls.insert(Arc::as_ptr(c)) {
                storage += c.p.len().max(c.corner_count);
            }
        }
        if sets.insert(Arc::as_ptr(&m.selections)) {
            storage += m.selections.values().map(Selection::len).sum::<usize>();
        }
        if let Some(surface) = &m.export {
            overrides += surface.faces.len();
        }
        if storage > 3 * MAX_TRIS {
            return Err("aggregate cage and selection storage exceeds six million entries".into());
        }
        if overrides > MAX_TRIS {
            return Err("export subdivision exceeds scene triangle budget".into());
        }
    }
    Ok(())
}
pub(super) const HELP: &str = "cage_apply id
cage_release id [flatten]
normal_transfer id source [maxDistance [faces]]
repair_stage newID from source | solid|sheet vertices / polygons
diagnose id [offset]
repair_preview draft operation arguments
repair draft drop faces | loose vertices | weld vA vB | junction edge vertex | orient face | flip face | fill edge | move vertices dx dy dz
repair_back draft
repair_apply draft [@x,y,z] [^rx,ry,rz] [:mat]
repair_discard draft
face_edit id inset|extrude|recess|poke|subdivide|bridge|rip faces [values...] [region|individual] [slot=material]
edge_edit id loopcut eA-B t | split edges t | knife fN vA|eA-B:t vC|eC-D:t | bisect faces axis level | rotate eA-B | dissolve edges | fill edges [mat]
vertex_edit id move vertices dx dy dz | merge vertices distance | slide vertices +/-axis fraction | constrain vertices +/-axis level
edit_preview id face|edge|vertex operation selection [values...]
polycage id solid|sheet x,y,z ... / i,j,k[,l][|hole...] ... (or i:u:v per corner)
membrane id depth|off [inside|center|outside] [rim=material]
boundaries id [offset]
subsurf id preview sculpt export (0..5)
cage_level id preview|sculpt
subsurf_info id
corner_crease id vertices weight
normals_weighted id areaExponent angleExponent [limitDegrees=180] | off
face_strength id faces strength
cage id [planes|quads|triangles]
cage_info id [faces|edges|vertices [offset]]
cage_face id fN [offset]
pick id name face|edge|vertex predicate [or|and|minus predicate ...] [invert]
picked id name [offset]
unpick id name
slot id faces material|-
slot_bake id [size=1024 [padding=4]] | off
crease id edges weight
sharp id edges on|off
bevel_weight id edges weight
fillet id|prefix* radius|off [segments=3] [edges=angle:30] [measure=radius|width] [profile=.5] [end=flat|arc] [inner=flat|arc] [outer=arc|flat] [harden=on|off] [slot=material]
fillet_edit id [segments=N] [radius=R|width=W] [fillet options...]
fillet_info id
intersections id
cutlive id feature union|difference|intersect cutter [slot=material] [map=source|planar]
cutstack id feature up|down|remove | apply
cut_preview id feature union|difference|intersect cutter [slot=material] [map=source|planar]
cuts id
corner_attr id fN vN uv|color|mask|weights|normal values...";
fn need<'a>(s: &'a Scene, name: &str) -> Res<&'a Model> {
    model(s, name).ok_or_else(|| format!("enable cage {name:.64} first"))
}
fn obtain(s: &Scene, name: &str) -> Res<Model> {
    s.independent(name)?;
    if let Some(m) = model(s, name) {
        Ok(m.clone())
    } else {
        Model::new(Cage::from_mesh(&s.get(name)?.mesh, "planes")?)
    }
}
fn offset(opts: &[&str]) -> Res<usize> {
    match opts {
        [] => Ok(0),
        [v] => index(v),
        _ => Err("expected optional offset".into()),
    }
}
fn fraction(v: &str) -> Res<f32> {
    let v = scalar(v)?;
    if !(0.0..=1.).contains(&v) {
        return Err("expected 0..1".into());
    }
    Ok(v)
}
pub(super) fn query(s: &Scene, fields: &[&str]) -> Res<Option<String>> {
    let [op, name, args @ ..] = fields else {
        return Ok(None);
    };
    if matches!(*op, "diagnose" | "repair_preview") {
        return repair::query(s, op, name, args).map(Some);
    }
    if *op == "edit_preview" {
        return local::preview(s, name, args).map(Some);
    }
    if *op == "cut_preview" {
        let mut m = obtain(s, name)?;
        m.cut_edit(s, name, "cutlive", args)?;
        m.evaluate(s, name)?;
        let report = format!(
            "preview {} faces={} triangles={} slots={} intersections=0",
            name,
            m.base.faces.len(),
            m.output.faces.len(),
            m.output.slots.len()
        );
        preview_commit(s, name, m, fields)?;
        return Ok(Some(report));
    }
    if !matches!(
        *op,
        "boundaries"
            | "subsurf_info"
            | "cuts"
            | "cage_info"
            | "cage_face"
            | "picked"
            | "fillet_info"
            | "intersections"
    ) {
        return Ok(None);
    }
    let m = need(s, name)?;
    let c = &m.base;
    let mat = authored_slot(s, name)?;
    let info = match (*op, args) {
        ("boundaries", off) => paginate(
            c.boundaries()?.iter().enumerate().map(|(k, r)| {
                format!(
                    "loop={k} edges={} seed={}",
                    r.len(),
                    label(edge(r[0].v, r[1].v))
                )
            }),
            offset(off)?,
        ),
        ("subsurf_info", []) => format!(
            "preview={} sculpt={} export={} active={} triangles={} export_triangles={}",
            m.levels[0],
            m.levels[1],
            m.levels[2],
            if m.sculpt { "sculpt" } else { "preview" },
            m.output.faces.len(),
            m.export.as_ref().unwrap_or(&m.output).faces.len()
        ),
        ("cuts", []) => m
            .cuts
            .iter()
            .enumerate()
            .map(|(i, c)| {
                format!(
                    "{i} {} {} {} slot={}",
                    c.feature,
                    c.op,
                    c.tool,
                    c.slot.as_deref().unwrap_or("source")
                )
            })
            .collect::<Vec<_>>()
            .join("\n"),
        ("cage_info", []) => format!(
            "{} vertices={} edges={} faces={} holes={} slots={} triangles={} sheet={}",
            name,
            c.live_vertex_count(),
            c.adj.len(),
            c.faces.len(),
            c.faces.values().map(|f| f.loops.len() - 1).sum::<usize>(),
            m.output.slots.len(),
            m.output.faces.len(),
            c.sheet
        ),
        ("cage_info", ["faces", off @ ..]) => paginate(
            c.faces.iter().map(|(&k, f)| {
                format!(
                    "f{k} loops={} corners={} :{} owner={} normal={:?}",
                    f.loops.len(),
                    f.corners().count(),
                    if f.slot.is_empty() { mat } else { &f.slot },
                    f.owner,
                    f.n(&c.p).to_array()
                )
            }),
            offset(off)?,
        ),
        ("cage_info", ["edges", off @ ..]) => paginate(
            c.adj.iter().map(|(&e, h)| {
                let x = c.marks.get(&e).copied().unwrap_or_default();
                format!(
                    "{} faces={:?} crease={} sharp={} weight={}",
                    label(e),
                    h.iter().take(12).map(|x| x.f).collect::<Vec<_>>(),
                    x.crease,
                    x.sharp,
                    x.weight
                )
            }),
            offset(off)?,
        ),
        ("cage_info", ["vertices", off @ ..]) => paginate(
            c.live_vertices()
                .into_iter()
                .map(|v| format!("v{v} {:?}", c.p[v].to_array())),
            offset(off)?,
        ),
        ("cage_face", [face, off @ ..]) => {
            let k = face_id(face)?;
            let f = c.faces.get(&k).ok_or_else(|| format!("missing f{k}"))?;
            let header = format!(
                "f{k} source={:?} owner={} :{} strength={}",
                f.source,
                f.owner,
                if f.slot.is_empty() { mat } else { &f.slot },
                f.strength
            );
            let rows = paginate(
                f.loops.iter().enumerate().flat_map(|(l, r)| {
                    r.iter().map(move |x| {
                        format!(
                            "loop={l} v{} uv={:?} normal={:?} color={:?} mask={} weights={:?}",
                            x.v,
                            x.uv.to_array(),
                            x.normal.to_array(),
                            x.color.to_array(),
                            x.mask,
                            x.weights.to_array()
                        )
                    })
                }),
                offset(off)?,
            );
            if rows.is_empty() {
                header
            } else {
                format!("{header}\n{rows}")
            }
        }
        ("picked", [key, off @ ..]) => {
            let x = m.selections.get(*key).ok_or("unknown selection")?;
            x.check(c)?;
            x.ids(offset(off)?)
        }
        ("fillet_info", []) => {
            let p = m.fillet.as_ref().ok_or("no live fillet")?;
            format!(
                "{}={} segments={} selected={} concave={} junctions={} local_limit={} profile={} predicate={}",
                if p.width { "width" } else { "radius" },
                p.radius,
                p.segments,
                m.stats.selected,
                m.stats.concave,
                m.stats.junctions,
                m.stats.limit,
                p.profile,
                p.edges
            )
        }
        ("intersections", []) => {
            let hits = intersections(&m.output, 32)?;
            format!("intersections={} {:?}", hits.len(), hits)
        }
        _ => return Err(format!("invalid arguments to {op}")),
    };
    Ok(Some(info))
}
pub(super) fn edit(s: &mut Scene, fields: &[&str], _dir: &Path) -> Res<bool> {
    let [op, name, args @ ..] = fields else {
        return Ok(false);
    };
    let (op, name) = (*op, *name);
    if matches!(
        op,
        "repair" | "repair_stage" | "repair_back" | "repair_apply" | "repair_discard"
    ) {
        repair::edit(s, op, name, args)?;
        return Ok(true);
    }
    if op == "slot_bake" {
        delivery::edit_bake(s, name, args)?;
        return Ok(true);
    }
    if op == "cage_apply" {
        legacy::apply(s, name, args)?;
        return Ok(true);
    }
    if op == "cage_release" {
        legacy::release(s, name, args)?;
        return Ok(true);
    }
    if op == "polycage" {
        input::create(s, name, args)?;
        return Ok(true);
    }
    if op == "cage" {
        let mode = match args {
            [] => "planes",
            [v @ ("planes" | "quads" | "triangles")] => *v,
            _ => return Err("cage id [planes|quads|triangles]".into()),
        };
        if model(s, name).is_some() {
            return Err(format!("cage already active on {name}"));
        }
        let c = Cage::from_mesh(&s.get(name)?.mesh, mode)?;
        commit(s, name, Model::new(c)?)?;
        return Ok(true);
    }
    if !matches!(
        op,
        "normal_transfer"
            | "face_edit"
            | "edge_edit"
            | "vertex_edit"
            | "membrane"
            | "subsurf"
            | "cage_level"
            | "corner_crease"
            | "normals_weighted"
            | "face_strength"
            | "cutlive"
            | "cutstack"
            | "corner_attr"
            | "pick"
            | "unpick"
            | "slot"
            | "crease"
            | "sharp"
            | "bevel_weight"
            | "fillet"
            | "fillet_edit"
    ) {
        return Ok(false);
    }
    let mut m = obtain(s, name)?;
    let mat = authored_slot(s, name)?;
    if !m.cuts.is_empty()
        && !matches!(
            op,
            "subsurf"
                | "cage_level"
                | "normals_weighted"
                | "cutlive"
                | "cutstack"
                | "pick"
                | "unpick"
                | "fillet"
                | "fillet_edit"
        )
    {
        return Err(format!("apply cutstack {name} before editing cut geometry"));
    }
    match (op, args) {
        ("normal_transfer", args) => m.transfer_normals(s, name, args)?,
        ("face_edit" | "edge_edit" | "vertex_edit", args) => {
            m.local(s, mat, op.strip_suffix("_edit").unwrap(), args)?
        }
        (
            "membrane" | "subsurf" | "cage_level" | "corner_crease" | "normals_weighted"
            | "face_strength",
            args,
        ) => m.modifier(s, op, mat, args)?,
        ("cutlive" | "cutstack", args) => m.cut_edit(s, name, op, args)?,
        ("corner_attr", [f, v, kind, vals @ ..]) => {
            let (k, i) = (face_id(f)?, vertex_id(v)?);
            let face = Arc::make_mut(&mut m.base)
                .faces
                .get_mut(&k)
                .ok_or_else(|| format!("missing f{k}"))?;
            let corner = face
                .loops
                .iter_mut()
                .flatten()
                .find(|p| p.v == i)
                .ok_or_else(|| format!("missing f{k} v{i}"))?;
            match (*kind, vals) {
                ("uv", [u, v]) => corner.uv = Vec2::new(scalar(u)?, scalar(v)?),
                ("color", [r, g, b]) => {
                    corner.color = Vec3::new(fraction(r)?, fraction(g)?, fraction(b)?)
                }
                ("mask", [x]) => corner.mask = fraction(x)?,
                ("weights", [a, b, c, d]) => {
                    let w = Vec4::new(fraction(a)?, fraction(b)?, fraction(c)?, fraction(d)?);
                    if w.element_sum() <= 0. {
                        return Err("expected positive sum of weights".into());
                    }
                    corner.weights = w / w.element_sum();
                }
                ("normal", vals) => {
                    corner.normal = vec3(vals)?
                        .try_normalize()
                        .ok_or("expected nonzero normal")?;
                    corner.custom = true;
                }
                _ => {
                    return Err(
                        "expected uv u v, color r g b, mask a, weights a b c d, normal x y z"
                            .into(),
                    );
                }
            }
        }
        ("pick", [key, kind, terms @ ..]) => {
            id(key)?;
            let x = m.base.pick(&m.selections, mat, kind, terms)?;
            let sels = Arc::make_mut(&mut m.selections);
            sels.insert((*key).into(), x);
            if sels.len() > 512 || sels.values().map(Selection::len).sum::<usize>() > MAX_CORNERS {
                return Err("selection budget exceeded".into());
            }
        }
        ("unpick", [key]) => {
            Arc::make_mut(&mut m.selections)
                .remove(*key)
                .ok_or("unknown selection")?;
        }
        ("slot", [expr, slot]) => {
            if *slot != "-" {
                s.mat(slot)?;
            }
            let Selection::Faces(set) = m.base.selection(&m.selections, mat, "face", expr)? else {
                unreachable!()
            };
            let c = Arc::make_mut(&mut m.base);
            for k in set {
                c.faces.get_mut(&k).unwrap().slot = if *slot == "-" {
                    String::new()
                } else {
                    (*slot).into()
                };
            }
        }
        ("crease" | "sharp" | "bevel_weight", [expr, value]) => {
            let Selection::Edges(set) = m.base.selection(&m.selections, mat, "edge", expr)? else {
                unreachable!()
            };
            let c = Arc::make_mut(&mut m.base);
            for e in set {
                let mark = c.marks.entry(e).or_default();
                match op {
                    "sharp" => {
                        mark.sharp = match *value {
                            "on" => true,
                            "off" => false,
                            _ => return Err("sharp expects on or off".into()),
                        }
                    }
                    "crease" => mark.crease = fraction(value)?,
                    _ => mark.weight = fraction(value)?,
                }
                if mark.is_empty() {
                    c.marks.remove(&e);
                }
            }
        }
        ("fillet_edit", opts) if !opts.is_empty() => {
            m.fillet.as_mut().ok_or("no live fillet")?.change(s, opts)?
        }
        ("fillet", ["off"]) => {
            m.fillet.take().ok_or("no live fillet")?;
        }
        ("fillet", args) => m.fillet = Some(Fillet::parse(s, args)?),
        _ => return Err(format!("invalid arguments to {op}")),
    }
    if matches!(op, "pick" | "unpick") && m.fillet.is_none() && s.topology.models.contains_key(name)
    {
        Arc::make_mut(&mut s.topology)
            .models
            .insert(name.into(), Arc::new(m));
        return Ok(true);
    }
    m.evaluate(s, name)?;
    commit(s, name, m)?;
    Ok(true)
}
mod export;

fn cage_cost(c: &Cage) -> usize {
    c.p.capacity() * 12
        + c.faces.len() * 256
        + c.corner_count * (size_of::<Corner>() + size_of::<Half>() + 24)
        + (c.adj.len() + c.marks.len()) * 96
        + (c.corners.len() + c.loose.len()) * 48
}
fn output_cost(o: &Output) -> usize {
    o.faces.capacity() * 8
        + o.slots.len() * 96
        + o.mesh.storage()
        + o.tags
            .as_ref()
            .map_or(0, |tags| tags.capacity() * size_of::<Corner>())
        + o.display
            .get()
            .map_or(0, |runs| runs.iter().map(|(m, _)| m.storage()).sum())
}
fn arc_cost<T>(a: &Arc<T>, b: Option<&Arc<T>>, f: impl FnOnce(&T) -> usize) -> usize {
    if b.is_some_and(|n| Arc::ptr_eq(a, n)) {
        0
    } else {
        f(a)
    }
}
fn opt_arc_cost<T>(a: Option<&Arc<T>>, b: Option<&Arc<T>>, f: impl FnOnce(&T) -> usize) -> usize {
    a.map_or(0, |x| arc_cost(x, b, f))
}
pub(super) fn history_cost(old: &Scene, new: &Scene) -> usize {
    let (a, b) = (&old.topology, &new.topology);
    if Arc::ptr_eq(a, b) {
        return 0;
    }
    let mut bytes = (a.hidden.len() + a.links.len() + a.models.len()) * 192;
    for (id, m) in &a.models {
        let next = b.models.get(id);
        if next.is_some_and(|other| Arc::ptr_eq(other, m)) {
            continue;
        }
        bytes += 1024
            + m.cuts.len() * 384
            + arc_cost(&m.base, next.map(|n| &n.base), cage_cost)
            + opt_arc_cost(
                m.input.as_ref(),
                next.and_then(|n| n.input.as_ref()),
                cage_cost,
            )
            + arc_cost(&m.output, next.map(|n| &n.output), output_cost)
            + opt_arc_cost(
                m.export.as_ref(),
                next.and_then(|n| n.export.as_ref()),
                output_cost,
            )
            + opt_arc_cost(
                m.skin.as_ref(),
                next.and_then(|n| n.skin.as_ref()),
                transfer::SkinBase::history_cost,
            )
            + arc_cost(&m.selections, next.map(|n| &n.selections), |sels| {
                sels.values().map(|sel| 128 + 40 * sel.len()).sum()
            });
    }
    bytes
        + crate::parse::map_history_cost(
            &a.drafts,
            &b.drafts,
            |x, y| Arc::ptr_eq(&x.cage, &y.cage),
            repair::Draft::history_cost,
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn run(s: &Scene, code: &str) -> Scene {
        s.batch(code, Path::new("."))
            .unwrap_or_else(|e| panic!("{code}: {e}"))
            .0
            .unwrap()
    }
    fn ask(s: &Scene, code: &str) -> String {
        s.batch(code, Path::new("."))
            .unwrap_or_else(|e| panic!("{code}: {e}"))
            .2
    }
    fn fail(s: &Scene, code: &str) -> String {
        s.batch(code, Path::new("."))
            .expect_err(&format!("expected failure: {code}"))
    }

    #[test]
    fn regression_critical_and_high_topology_fixes() {
        let z = Scene::default();
        // B1: legacy deform/cagewarp split=true with moved coords must not panic and keeps marks
        let s = run(
            &z,
            "box b 2 2 2;cage b;crease b e0-1 .5;deform b twist 45;require",
        );
        assert!(ask(&s, "cage_info b edges").contains("crease=0.5"));

        // B2: tilted coplanar faces must not trigger false self-intersection
        let tilted = run(
            &z,
            "polycage p sheet 0,0,0 3,1,2 1,4,3 -2,3,1 / 0,1,2,3;face_edit p inset f0 .2;require",
        );
        assert!(ask(&tilted, "intersections p").contains("intersections=0"));

        // B3: dead append-only vertex at live coord must not break legacy sync or cutlive
        let welded = run(
            &z,
            "repair_stage w solid 0,0,0 1,0,0 0,1,0 0,0,1 1,0,0 / 0,2,1 0,4,3 4,2,3 2,0,3;repair w weld v1 v4;repair_apply w;uvflip w u;box c .4 .4 .4 @.3,.3,.3;cutlive w pocket difference c",
        );
        assert!(ask(&welded, "intersections w").contains("intersections=0"));

        // B4: export-only subsurf must not bypass pinned skin weights
        let skinned = run(
            &z,
            "box g 2 2 2;cage g;joint root - 0 0 0;joint hi root 0 0 1;skin g 1 hi;region top g z max;pin top hi=1",
        );
        assert!(fail(&skinned, "subsurf g 0 0 2").contains("pinned"));
        let sub_first = run(
            &z,
            "box g 2 2 2;cage g;subsurf g 0 0 2;joint root - 0 0 0;joint hi root 0 0 1;skin g 1 hi;region top g z max;pin top hi=1",
        );
        assert!(sub_first.export_glb(&[]).unwrap_err().contains("pinned"));
        assert!(sub_first.studio_sources().unwrap_err().contains("pinned"));

        // B5: closing a sheet clears sheet=true; rip all stays solid; closed sheet polycage fails
        assert!(
            fail(
                &z,
                "polycage bad sheet 0,0,0 1,0,0 0,1,0 0,0,1 / 0,2,1 0,1,3 1,2,3 2,0,3"
            )
            .contains("open")
        );
        let filled = run(
            &z,
            "polycage t sheet 0,0,0 1,0,0 0,1,0 0,0,1 / 0,2,1 0,1,3 1,2,3;edge_edit t fill open;cage_release t",
        );
        assert!(filled.objects.contains_key("t"));
        let ripped_all = run(&z, "box r 2 2 2;cage r;face_edit r rip all 0 0 1");
        assert!(ask(&ripped_all, "cage_info r").contains("sheet=false"));

        // B6: diagnose works on linked objects, non-orientable drafts, and extreme slivers
        let linked = run(&z, "box a 1 1 1;link a b @3,0,0");
        assert!(ask(&linked, "diagnose b").contains("issues=0"));
        let staged = run(&linked, "repair_stage d from b");
        assert!(ask(&staged, "diagnose d").contains("issues=0"));
        let bad_sliver = run(
            &z,
            "repair_stage sl sheet 0,0,0 2,0,0 0,2,0 3,0,0 5,0,0 3,0,0 / 0,1,2 3,4,5",
        );
        assert!(ask(&bad_sliver, "diagnose sl").contains("sliver f1"));

        // B7: dissolve rejects silently removing unselected interior edges
        let grid = run(
            &z,
            "polycage q sheet 0,0,0 1,0,0 2,0,0 0,1,0 1,1,0 2,1,0 0,2,0 1,2,0 2,2,0 / 0:0:0,1:1:0,4:1:1,3:0:1 1:1:0,2:2:0,5:2:1,4:1:1 3:0:1,4:1:1,7:1:2,6:0:2 4:1:1,5:2:1,8:2:2,7:1:2",
        );
        let msg = fail(&grid, "edge_edit q dissolve e1-4,e3-4,e4-5");
        assert!(msg.contains("unselected"), "{msg}");

        // B9: join_group with hole far from origin (500m) avoids f32 area cancellation
        let far = run(
            &z,
            "polycage far sheet 500,500,0 500.06,500,0 500.06,500.06,0 500,500.06,0 500.02,500.02,0 500.02,500.04,0 500.04,500.04,0 500.04,500.02,0 / 0,1,2,3|4,5,6,7",
        );
        assert!(ask(&far, "cage_info far").contains("holes=1"));

        // B12: bisect near vertex within float epsilon snaps cleanly instead of t=0/1 or coincident
        assert!(
            fail(
                &z,
                "box bx 2 2 2;cage bx;edge_edit bx bisect all z 0.99999999"
            )
            .contains("misses")
        );
        let bis = run(
            &z,
            "polycage dm sheet 0,0,-1 1,0,0.000000001 0,0,1 -1,0,0 / 0,1,2,3;edge_edit dm bisect all z 0",
        );
        assert!(ask(&bis, "cage_info dm").contains("faces=2"));

        // B13: disconnected_fans reports pinched vertex even alongside a nonmanifold edge
        let mixed = run(
            &z,
            "repair_stage mx sheet 0,0,0 1,0,0 0,1,0 -1,0,0 0,-1,0 10,0,0 11,0,0 10,1,0 10,-1,0 10,0,1 / 0,1,2 0,3,4 5,6,7 5,6,8 5,6,9",
        );
        let rep = ask(&mixed, "diagnose mx");
        assert!(
            rep.contains("nonmanifold e5-6") && rep.contains("nonmanifold_vertex v0"),
            "{rep}"
        );

        // B14 + B15 + B17: poke clears custom normal; phantom mark pruned; membrane keeps back corners
        let m = run(
            &z,
            "box pk 2 2 2;cage pk;sharp pk e0-1 on;sharp pk e0-1 off;corner_attr pk f0 v0 normal 0 0 1;face_edit pk poke f0 .1;normals_weighted pk 1 1",
        );
        assert!(!m.topology.models["pk"].base.marks.contains_key(&(0, 1)));
        assert!(
            m.topology.models["pk"].base.faces[&0]
                .corners()
                .all(|c| !c.custom)
        );
        let sh = run(
            &z,
            "polycage s sheet 0,0,0 2,0,0 2,2,0 0,2,0 / 0,1,2,3;corner_crease s v0 1;membrane s .2 outside;subsurf s 1 1 1",
        );
        assert!(ask(&sh, "intersections s").contains("intersections=0"));
    }
}

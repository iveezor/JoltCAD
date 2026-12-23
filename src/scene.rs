mod capabilities;
#[cfg(feature = "command-audit")]
pub use capabilities::observe_commands;
pub use capabilities::{capabilities, manual};
mod assemblies;
mod dress;
mod finishes;
pub(crate) mod inspection;
mod kinematics;
mod layers;
mod lighting;
mod mascot;
mod motionlod;
mod organics;
mod paintcraft;
mod paths;
mod pattern;
mod pbr;
mod profiles;
mod style;
#[cfg(any(feature = "gpu", feature = "reference"))]
pub(crate) use style::Style;
mod texturing;
mod topology;
mod validation;
pub(crate) use pbr::load_maps;
mod sockets;
use crate::{
    Draw, Material, Mesh, Texture, atlas, effects, geometry, optimize, region, rig, studio, surface,
};
use glam::{EulerRot, Mat4, Quat, Vec3};
use std::{
    borrow::Cow,
    collections::{BTreeMap, HashMap},
    path::Path,
    sync::Arc,
};

type Res<T> = Result<T, String>;
pub(crate) const MAX_TRIS: usize = 2_000_000;
pub(crate) const MAX_OBJECTS: usize = 32_768;
pub(crate) const MAX_COMMANDS: usize = 65_536;
const QUERY_LIMIT: usize = 32 << 10;
const MAX_MATERIALS: usize = 512;
pub const COMMANDS: &str = "append @x,y,z ^rx,ry,rz :mat to shapes/copy. Z up, m, XYZ degrees
pbr material|@S rough.png|- metal.png|- normal.png|-
pbrcheck S [strict]
subsurface material weight radius_m [RRGGBB=FFFFFF]
mat name RRGGBB [metal=0 [rough=.48 [oak|linen|brushed|checker|mossTeal|file.png]]]
at|move|rotate|scale id x y z (absolute except move)
camera id eyeX eyeY eyeZ targetX targetY targetZ lens_mm sensor_mm width height [EV]
cameras [id]
bake low high size cageMeters [padding=4] (project tangent normals to low UVs)
maps mat normal.png rough.png metal.png (use - to omit a channel)
wear mat seed size amount (seeded brushed wear on plain material)
paint id mat
uv id u v [du dv] (relative)
bevel id radius [segments=3] (convex solids, 1..16)
deform id bend|twist degrees (along local Z)
shade id angle_degrees (0 flat)
reshape id shape args...
copy src dst [@x,y,z] [^rx,ry,rz] [:mat]
link src dst [@x,y,z] [^rx,ry,rz] [:mat]
kit id tower|portal|bridge|plaque|door|clock|hall [key=value ...]
mascot id [restyle] [key=value ...]
viewpoint eyeX,Y,Z targetX,Y,Z fovDegrees | off
pattern src|prefix* dest line|grid|ring|path args...
links id
unlink instance
socket id name type fx fy fz (local bounds fractions 0..1)
sockets id
snap child socket parent socket
unsnap child
loops id x|y|z min|max|level
region name id x|y|z min|max|level [seedX,seedY,seedZ]
region_info [name]
offset region dx dy dz
unregion name
mirror src dst x|y|z
array src total dx dy dz (incl src, copies src.1, src.2, ...)
radial src total [arc=360] (world Z, incl src)
boolean target union|difference|intersect tool (consumes tool)
delete id
list [prefix] [offset]
inspect id
bounds [id|prefix*]
materials [name]
origin id x y z (world pivot, bake local offset)
require [triangle_budget] (abort if check flags issues)
check [triangle_budget]
stats
capabilities [group|command [offset]] (versioned JSON)
help [command] (also design/preview/run/view/workspace/workflow/shots/mcp/game/motion/atlas/optimize/effects/craft/model/acting/clarity/map/mascot/texture/trim/pbr/mossbell/camera)
unwrap S [size=1024 [padding=4]]
paintmap S texture.png [padding=4 [size]]
seamcheck S [max_delta]
trim S|@id material row rows [repeat=1 [padding=2]]
uvflip id u|v|both [island index...]
play clip
pose clip second
rest
glb_check [panels=SECONDS|panels=off] [target=glb|studio|frames|trace|static] [fx=S] [offset=N]
studio_check [limit=20000]
Session commands (alone)
workspace
project continue|new (MCP only, continue needs rev)
build NEW.forge SOURCE.jolt
trace camera NEW.png samples seed [lightRadius=.1]
lod selector NEW_FOLDER targetTris ... (static GLBs)
shots folder fps width height t,az,el,zoom[,panX,panY] ...
start batch... (MCP only, blank project + automatic require)
trial batch... (preview edits without saving)
accept token (MCP only, save last draft on its original revision)
resume token batch... (MCP only, finish the batch that failed with this token)
source [offset]
changes [@token] [offset [limit=32]]
receipt OP_ID
export name.glb [clip|@pack] [panels=SECONDS|panels=off] [fps=1..240]
studio folder [limit=20000 [clip|@pack]]
uvkit S folder [size=1024 [padding=4]]
frames clip|fx:SECONDS folder [fps=24 [width height [az el]]]
undo (rev required)
redo (session only, rev required)
clear (rev required)
Use prefix* with at/move/rotate/scale/paint/delete. Separate by ; or newline. // comment.";
pub fn help(op: Option<&str>) -> Res<String> {
    if let Some(name) = op {
        if name == "design" {
            return Ok(capabilities::design());
        }
        if !matches!(name, "photo" | "film" | "finish")
            && let Some(line) = capabilities::extension(name)
        {
            return Ok(line.into());
        }
    }
    if let Some(style) = op.and_then(style::Style::parse) {
        return Ok(style.guide());
    }
    match op {
        Some("leaf")=>return Ok("leaf id length width fold arc [steps=16]. All in metres. Grows along +Z. fold lifts the center ridge, arc bends the tip toward +Y by that distance. A 12 cm leaf: leaf a .12 .05 .006 .03. link copies for a plant.".into()),
        Some("lathe"|"tube")=>return Ok("lathe id sides radius,z radius,z ... (ascending z). A solid. For a hollow cup or vase, lathe a smaller cutter that rises above the rim, then boolean cup difference cutter.\ntube id radius sides x,y,z x,y,z ... An open path with capped ends. For a closed ring use torus.".into()),
        Some("finish")=>return Ok(finishes::GUIDE.into()),
        Some("photo"|"film")=>return Ok(crate::view::auger::GUIDE.into()),
        Some("build"|"workflow")=>return Ok("Separate project: write plain scene commands to a sibling SOURCE.jolt (up to 4 MiB), put PNGs next to the output, then call build NEW.forge SOURCE.jolt once. Runs require before atomic creation. Never replaces a file or switches the active session. CLI: joltcad build NEW.forge - reads stdin. Open via joltcad view NEW.forge or start joltcad mcp NEW.forge. For a camera sequence use help shots. Use help effects for panels and sprites. Holograms bob and scan. Use particles for soft glows. GLB includes panels as stills. Use studio for live effects.".into()),
        Some("bevel")=>return Ok("bevel id radius [segments=3]. For editable edge selections see help fillet. Convex low-poly solid, three planes per corner. 1 chamfers, 2..16 rounds. Rebuilds UVs, use before unwrap. Edit link source.".into()),
        Some("subsurface")=>return Ok("subsurface material weight radius_m [RRGGBB=FFFFFF]. 0..1, .0001..100m. 0 disables. Wrapped preview, thickness-based backlighting in trace. GLB extras only. For subdivision see help catmull.".into()),
        Some("camera")=>return Ok(r#"camera id eyeX eyeY eyeZ targetX targetY targetZ lens_mm sensor_mm width height [EV]. preview="review:id" for a comparison. MCP preview={"eye":[0,-3.45,1.5],"target":[0,2,1.9],"fov":55}. World XYZ meters, Z up. Use a distinct target off the vertical axis. Vertical field of view 5..150 degrees. Studio light for this preview only. Save a desktop camera via viewpoint 0,-3.45,1.5 0,2,1.9 55 or clear with viewpoint off. V recalls, Home exits. MCP preview="view" uses the saved viewpoint."#.into()),
        Some("mossbell")=>return Ok("mat NAME FFFFFF 0 .6 mossTeal. Built-in image textures: mossTeal mossBrass mossIvory mossWood mossPile mossKnit mossShoe mossCarpet mossTicket mossPoster mossSign mossValley. Use uv ID 3 2 on a fresh box to show a whole image per face.".into()),
        Some("craft")=>return Ok("Model: block large shapes first. Check a distinct silhouette in preview=model, refine bends before UVs. Motion: pose extremes, test strain, match a pack, joinclip, check contacts in a timing sheet. FX: one main cue, stagger support, fxcheck at impact. Map: link bays, vary wear, light the goal. Mascot: exaggerate one feature, share the rig. Texture: paint fixed UVs, check seams, reuse trim, test PBR. help model|acting|clarity|map|mascot|texture|trim|pbr.".into()),
        Some("model")=>return Ok("Block proportions with separate named masses. MCP preview=model shows front and right silhouettes over solid and saved 3/4 views. Read the gaps between limbs at small size. Fix proportions before detailing. Keep bend loops. Save a master before decimate. Finish geometry before unwrap, paintmap and skin. Use strain CLIP SECOND on extreme poses and inspect the reported edge before changing weights.".into()),
        Some("acting")=>return Ok("Block anticipation, contact and recovery. Hold planted feet. match SOURCE CUT @pack [FADE [FPS]] compares poses and movement. joinclip NEW SOURCE CUT @pack [FADE [FPS]] bakes the best transition. Check play NEW with preview=[32,20,START,END]. Inspect foot drift and root travel. Match looping endpoints before export.".into()),
        Some("clarity")=>return Ok("Give one cue the strongest shape and contrast. Lead into impact, follow with dimmer delayed waves and a short tail. Run fxcheck MAIN.* SECOND [AZ EL] at the reveal. If support overwhelms it try trial fxfocus MAIN.* SUPPORT.* .35 then fxcheck again. Review from gameplay distance. Keep signs legible.".into()),
        Some("map")=>return Ok(crate::kits::MAP_GUIDE.into()),
        Some("pbr")=>return Ok(pbr::GUIDE.into()),
        Some("mascot")=>return Ok(mascot::GUIDE.into()),
        Some("trim")=>return Ok(paintcraft::TRIM_GUIDE.into()),
        Some("texture")=>return Ok(paintcraft::PAINT_GUIDE.into()),
        Some("kit")=>return Ok(crate::kits::HELP.into()),
        Some("fx")=>return Ok(effects::DESIGN.into()),
        Some("start"|"fast"|"accept"|"trial")=>return Ok("MCP: preview=quick returns a 320x256 draft at [32,22]. start BATCH checks for a blank file and appends require. On project=ask, ask the user to continue or start fresh and wait. Example: start kit arch portal;fx aura gate 0 0 0;lighting studio 18. For a draft use trial BATCH and send accept TOKEN once satisfied. Keep the same project and revision. New trial, saved edit, done or cancel discards the token. For options use help kit or help fx.".into()),
        Some("pattern")=>return Ok("pattern src|prefix* dest LAYOUT. Layouts: line total dx dy dz | grid nx ny dx dy | ring total [arc=360 [cx,cy,cz]] | path total x,y,z ... . Original kit is placement 0. Path offsets from 0,0,0, equally spaced through final point, no rotation. Ring rotates around Z, end excluded. pattern kit.* row grid 4 2 3 5 creates row.1.part through row.7.part. Edit kit.part to update linked meshes. No copied rig, effects or snaps.".into()),
        Some("export"|"glb_check")=>return Ok("export NEW.glb [clip|@pack] [panels=SECONDS|panels=off] [fps=1..240]. Embeds PBR maps and static RGBA panels. Default panels=0, use panels=off to omit panels. Use fxmap and fxreport for opt-in ribbons, image sequences, flipbooks and KHR_lights_punctual. glb_check [target=glb|studio|frames|trace|static] [fx=S] [offset=N] reports per-effect losses. Use studio for native components.".into()),
        Some("shots")=>return Ok("shots NEW_FOLDER fps width height t,az,el,zoom[,panX,panY] ... . Example: shots Film 24 960 720 0,35,16,1 3,65,12,1.4. Stable perspective, plays the document with effects. Pan by fractions of the frame (+right,+down). Start at 0s, linear keys, repeat a time for a cut. End time exclusive, 1..600 PNGs. CLI: joltcad shots IN.forge NEW_FOLDER ...".into()),
        Some("lighting")=>return Ok(effects::HELP.lines().take(2).collect::<Vec<_>>().join("\n")),
        Some("effects")=>return Ok(effects::HELP.into()),
        Some("game")=>return Ok("Refine: help optimize. Finish UVs: help atlas. Rig: help motion. Lighting and VFX: help effects. Use studio_check for 20000 triangles per mesh. Standalone studio folder [limit [clip|@pack]] writes sealed parts in aligned GLBs. Studio: import with Meters, Merge Meshes off.".into()),
        Some("motion")=>return Ok(format!("{}\n{}\nplay clip | pose clip second | rest\nStandalone: frames clip|fx:SECONDS folder [fps [width height [az el]]]",rig::HELP,kinematics::HELP)),
        Some("optimize")=>return Ok(format!("{}\nSmooth first, then reduce. character defaults to 20000 per object. For an unchanged master, use studio instead.",optimize::HELP)),
        Some("atlas")=>return Ok("unwrap S [size=1024 [padding=4]] then standalone uvkit S folder [size [padding]]. Edit base.png using guide.png and mask.png. Save an opaque square sibling PNG. paintmap S texture.png 4 1024;seamcheck S. See help trim for horizontal bands. Use uvflip id u|v|both [island...] for reversed motifs. S=id, prefix* or *.".into()),
        Some("render"|"preview")=>return Ok("joltcad render IN.forge NEW.png [width height [azimuth elevation [seconds]]] defaults 1280 960 32 25. With no angles render uses a saved viewpoint if set. MCP preview=quick gives a 320x256 draft. preview=review:ID compares named cameras. preview=view uses that viewpoint. preview=model shows four views. preview=material shows day, dusk, roughness and metalness. [az,el] or [az,el,seconds] is 640x512. [az,el,start,end] samples four frames in a 2x2 sheet. 0,0 from -Y, 90,0 from +X, 0,90 top. Studio perspective 50 degrees vertical. Solid and Classic orthographic.".into()),
        Some("proof")=>return Ok("joltcad proof IN.forge NATIVE.png [--check]. Use studio_agent.py --native in JoltCADStage.rbxlx. 1 Studio capture, 2 local, 3 mouse wipe. --check prints meanAbsoluteRgbError without a window.".into()),
        Some("run")=>return Ok("joltcad run SCENE.forge [--rev REV [--replace]] CODE. Quote the whole batch, or pass - for stdin.".into()),
        Some("mcp")=>return Ok("joltcad mcp [SCENE.forge] serves the joltcad tool on stdio. Arguments: code, optional rev, replace, preview, op_id, deadline_ms, client_ms, metrics.".into()),
        Some("project"|"workspace")=>return Ok("MCP workspace returns the active scene, routing and project status. If project=ask, ask whether to continue or start fresh and wait. Then send project continue with rev or project new alone. CLI joltcad workspace prints the active path.".into()),
        Some("view")=>return Ok("joltcad view [SCENE.forge]. Omit path for a new project. File opens projects and the projects folder. Middle orbit, Shift+middle pan, wheel zoom, P projection, Tab controls, F fit, Space pause/resume, Home reset, 1 solid, 2 studio, 3 classic, 0 saved mode, Esc dismiss/close.".into()),
        _=>()
    };
    let all = capabilities::basic();
    match op {
        None => Ok(all),
        Some(q) => all
            .lines()
            .find(|l| {
                l.split_whitespace()
                    .next()
                    .unwrap_or("")
                    .split('|')
                    .any(|x| x == q)
            })
            .map(str::to_string)
            .ok_or_else(|| "unknown command, use help".into()),
    }
}

#[derive(Clone, Debug)]
struct Object {
    sockets: Arc<BTreeMap<String, sockets::Socket>>,
    mesh: Arc<Mesh>,
    mat: String,
    position: Vec3,
    rotation: Quat,
    scale: Vec3,
}
impl Object {
    fn draw(&self, scene: &Scene) -> Draw {
        let mut mat = scene.materials[&self.mat].clone();
        if mat.name.as_deref() != Some(self.mat.as_str()) {
            mat.name = Some(Arc::from(self.mat.as_str()));
        }
        Draw {
            mesh: self.mesh.clone(),
            mat,
            matrix: Mat4::from_scale_rotation_translation(self.scale, self.rotation, self.position),
        }
    }
    fn tris(&self) -> usize {
        self.mesh.indices.len() / 3
    }
    fn transform(&mut self, op: &str, v: Vec3) -> Res<()> {
        match op {
            "at" => self.position = v,
            "move" => self.position += v,
            "rotate" => self.rotation = crate::parse::euler_xyz_deg(v).normalize(),
            "scale" if v.abs().min_element() >= 1e-5 => self.scale = v,
            _ => return Err("each scale magnitude must be >=1e-5".into()),
        }
        if self.position.abs().max_element() > 1e6 {
            return Err("position out of range".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub struct Scene {
    topology: Arc<topology::State>,
    texturing: Arc<texturing::State>,
    paths: Arc<paths::State>,
    organics: Arc<organics::State>,
    assemblies: Arc<assemblies::State>,
    lighting: Arc<lighting::State>,
    layers: Arc<layers::State>,
    inspection: Arc<inspection::State>,

    pub(crate) cameras: Arc<BTreeMap<String, crate::view::Saved>>,
    pub effects: effects::Effects,
    pub(crate) viewpoint: Option<([f32; 3], [f32; 3], f32)>,
    pub(crate) rig: rig::Rig,
    playback: Option<(String, Option<f32>)>,
    pub(crate) style: Option<style::Style>,
    mascots: BTreeMap<String, mascot::Record>,
    atlas_mats: std::collections::BTreeSet<String>,
    objects: Arc<BTreeMap<String, Object>>,
    linked: Arc<BTreeMap<String, String>>,
    attachments: BTreeMap<String, sockets::Attachment>,
    regions: BTreeMap<String, region::Region>,
    materials: Arc<BTreeMap<String, Material>>,
    tris: usize,
    mesh_audits: Arc<validation::Audits>,
    socket_cache: Arc<sockets::Cache>,
    audit: std::sync::OnceLock<(usize, String)>,
}

impl Default for Scene {
    fn default() -> Self {
        // Unused editing tools share one immutable empty state. Edits
        // detach through Arc::make_mut. Audits and rig identities remain
        // per-document, including when two sessions open the same file.
        macro_rules! empty_tool {
            ($tool:ident) => {{
                static EMPTY: std::sync::LazyLock<Arc<$tool::State>> =
                    std::sync::LazyLock::new(Arc::default);
                Arc::clone(&EMPTY)
            }};
        }
        Self {
            topology: empty_tool!(topology),
            texturing: empty_tool!(texturing),
            paths: empty_tool!(paths),
            organics: empty_tool!(organics),
            assemblies: empty_tool!(assemblies),
            lighting: empty_tool!(lighting),
            layers: empty_tool!(layers),
            // Inspection owns a mutable cache shared by revisions of this
            // document. Its Arc must never enter the process-wide template.
            inspection: Arc::default(),
            cameras: Arc::default(),
            effects: effects::Effects::default(),
            objects: Arc::default(),
            viewpoint: None,
            linked: Arc::default(),
            attachments: BTreeMap::new(),
            regions: BTreeMap::new(),
            rig: rig::Rig::default(),
            playback: None,
            style: None,
            mascots: Default::default(),
            atlas_mats: Default::default(),
            materials: Arc::new(BTreeMap::from([(
                "default".into(),
                Material {
                    name: Some(Arc::from("default")),
                    finish: None,
                    color: [0.65, 0.65, 0.65],
                    metallic: 0.,
                    roughness: 0.48,
                    texture: None,
                    maps: Default::default(),
                    subsurface: Default::default(),
                },
            )])),
            tris: 0,
            mesh_audits: Arc::default(),
            socket_cache: Arc::default(),
            audit: Default::default(),
        }
    }
}
pub(crate) fn id(s: &str) -> Res<()> {
    if s.is_empty()
        || s.len() > 64
        || !s
            .bytes()
            .all(|v| v.is_ascii_alphanumeric() || b"._-".contains(&v))
    {
        Err("id needs 1..64 ASCII letters/digits/._-".into())
    } else {
        Ok(())
    }
}
fn scalar(v: &str) -> Res<f32> {
    v.parse::<f32>()
        .ok()
        .filter(|n| n.abs() <= 1e6)
        .ok_or_else(|| format!("expected number within ±1e6, got {v:.32}"))
}
pub(crate) fn vec3(a: &[&str]) -> Res<Vec3> {
    let [x, y, z] = a else {
        return Err("expected 3 coordinates".into());
    };
    Ok(Vec3::new(scalar(x)?, scalar(y)?, scalar(z)?))
}
fn is_shape(op: &str) -> bool {
    matches!(
        op,
        "box"
            | "sphere"
            | "cylinder"
            | "cone"
            | "torus"
            | "extrude"
            | "lathe"
            | "tube"
            | "loft"
            | "taper"
            | "leaf"
            | "mesh"
            | "text"
            | "sweep"
    )
}

// These common writes have no query form. In a generated command file they
// account for most calls, so avoid entering the query parsers for each row.
fn direct_edit(op: &str) -> bool {
    is_shape(op)
        || matches!(
            op,
            "at" | "move"
                | "rotate"
                | "scale"
                | "mat"
                | "camera"
                | "copy"
                | "link"
                | "paint"
                | "socket"
                | "snap"
                | "viewpoint"
                | "reshape"
        )
        || effects::is_edit(op)
        || rig::is_edit(op)
        || optimize::is_edit(op)
}
fn shape(op: &str, a: &[&str]) -> Res<Arc<Mesh>> {
    geometry::build(op, a).map(Arc::new)
}
fn split_suffix<'a, 's>(a: &'a [&'s str]) -> (&'a [&'s str], &'a [&'s str]) {
    a.split_at(
        a.iter()
            .position(|v| v.starts_with(['@', '^', ':']))
            .unwrap_or(a.len()),
    )
}

impl Scene {
    pub(crate) fn design_output(&self, fields: &[&str], dir: &Path) -> Res<String> {
        match fields.first().copied() {
            Some("texkit") => texturing::write(self, fields, dir),
            Some("deliver") => profiles::write(self, fields, dir),
            Some("examine") => inspection::write(self, fields, dir),
            Some("motionlod") => motionlod::write(self, fields, dir),
            #[cfg(feature = "reference")]
            Some("reference") => crate::view::reference::write(self, fields, dir),
            #[cfg(not(feature = "reference"))]
            Some("reference") => {
                Err("offline renderer omitted. Rebuild with --features reference".into())
            }
            Some("photo" | "film") => crate::view::auger::write(self, fields, dir),
            Some("bodysheet") => assemblies::write(self, fields, dir),
            _ => Err("unknown design output".into()),
        }
    }
    pub fn rig(&self) -> &rig::Rig {
        &self.rig
    }
    pub fn glb(&self, clip: Option<&str>) -> Res<Vec<u8>> {
        if self.has_topology() {
            return self.topology_glb(clip, &[]);
        }
        let draws = self.draws();
        if clip.is_none() && self.rig.is_empty() {
            return crate::exchange::glb(&draws);
        }
        let names: Vec<String> = draws.iter().map(|(id, _)| id.clone()).collect();
        self.rig.glb(&draws, &names, clip)
    }
    pub fn pose(&self, clip: &str, t: f32) -> Res<Vec<Draw>> {
        Ok(self.topology_items(
            self.rig
                .pose(&self.draws(), clip, t)?
                .into_iter()
                .map(|(_, d)| d)
                .collect(),
        ))
    }
    /// Saved player camera in world space, if explicitly set.
    pub fn viewpoint(&self) -> Option<([f32; 3], [f32; 3], f32)> {
        self.viewpoint
    }

    pub fn display(&self, t: f32) -> Res<Vec<Draw>> {
        match &self.playback {
            None => Ok(self.items()),
            Some((clip, second)) => self.pose(clip, second.unwrap_or(t)),
        }
    }
    pub fn playing_clip(&self) -> Option<&str> {
        match &self.playback {
            Some((clip, None)) => Some(clip),
            _ => None,
        }
    }
    pub fn playing(&self, t: f32) -> bool {
        if let Some((c, None)) = &self.playback {
            return self.rig.looping(c).unwrap_or(false) || t < self.rig.duration(c).unwrap_or(0.);
        }
        false
    }
    pub fn selected(&self, selector: &str) -> Res<Vec<(String, Draw)>> {
        self.select(selector)?
            .into_iter()
            .map(|id| Ok((id.clone(), self.get(&id)?.draw(self))))
            .collect()
    }
    pub(crate) fn changed_parts<'a>(&'a self, old: &'a Self) -> (Vec<&'a str>, usize) {
        let mut names = Vec::new();
        let mut reused = 0;
        let mut mark = |name: &'a str| names.push(name);
        for (name, o) in self.objects.iter() {
            let Some(prev) = old.objects.get(name) else {
                mark(name);
                continue;
            };
            if !Arc::ptr_eq(&o.mesh, &prev.mesh) {
                mark(name);
                continue;
            }
            reused += 1;
            let (a, b) = (&self.materials[&o.mat], &old.materials[&prev.mat]);
            if o.mat != prev.mat
                || o.position != prev.position
                || o.rotation != prev.rotation
                || o.scale != prev.scale
                || a.color != b.color
                || a.subsurface != b.subsurface
                || a.finish.as_ref().map(Arc::as_ptr) != b.finish.as_ref().map(Arc::as_ptr)
                || a.roughness != b.roughness
                || a.metallic != b.metallic
                || a.channels().map(|im| im.map(Arc::as_ptr))
                    != b.channels().map(|im| im.map(Arc::as_ptr))
            {
                mark(name)
            }
        }
        for name in old
            .objects
            .keys()
            .filter(|k| !self.objects.contains_key(*k))
        {
            mark(name)
        }
        (names, reused)
    }
    pub(crate) fn differences(&self, old: &Self) -> String {
        let (ids, reused) = self.changed_parts(old);
        format!(
            "changed_parts={} reused_meshes={reused} first_ids={}",
            ids.len(),
            ids[..ids.len().min(16)].join(",")
        )
    }
    // Charge the checkpoint for data exclusive to the old scene. An edit
    // that shares geometry does not scan vertices or copy any pixel buffer.
    pub(crate) fn history_cost(&self, new: &Self) -> usize {
        let mut bytes = std::mem::size_of::<Self>()
            + (self.linked.len()
                + self.regions.len()
                + self.attachments.len()
                + self.objects.len())
                * 128;
        if !Arc::ptr_eq(&self.objects, &new.objects) {
            bytes += self.objects.len() * 256
                + crate::parse::map_history_cost(
                    &self.objects,
                    &new.objects,
                    |a, b| Arc::ptr_eq(&a.mesh, &b.mesh),
                    |o| o.mesh.storage(),
                );
        }
        if !Arc::ptr_eq(&self.cameras, &new.cameras) {
            bytes += self.cameras.len() * 256;
        }
        if !Arc::ptr_eq(&self.materials, &new.materials) {
            bytes += self.materials.len() * 512;
            let mut seen = std::collections::HashSet::new();
            for (id, mat) in self.materials.iter() {
                for tex in mat.textures() {
                    if seen.insert(Arc::as_ptr(tex))
                        && !new
                            .materials
                            .get(id)
                            .is_some_and(|m| m.textures().any(|im| Arc::ptr_eq(im, tex)))
                    {
                        bytes += tex.rgb.capacity();
                    }
                }
            }
        }
        if !self.effects.images().is_empty() {
            let images = new.effects.images();
            for (name, im) in self.effects.images() {
                if !images.get(name).is_some_and(|n| std::ptr::eq(*n, im)) {
                    bytes += im.png.len() + im.width as usize * im.height as usize * 4;
                }
            }
        }
        bytes
            + self.inspection_history_cost(new)
            + assemblies::history_cost(self, new)
            + texturing::history_cost(self, new)
            + layers::history_cost(self, new)
            + topology::history_cost(self, new)
            + organics::history_cost(self, new)
            + paths::history_cost(self, new)
            + self.rig.history_cost(&new.rig)
    }
    // The source revision only covers command text. Accept must also compare
    // decoded textures and original effect PNGs with those used in the draft.
    pub(crate) fn artwork_digest(&self) -> ring::digest::Digest {
        use ring::digest::{Context, SHA256};
        let mut hash = Context::new(&SHA256);
        let mut seen = std::collections::HashSet::new();
        for (name, mat) in self.materials.iter() {
            let extras = mat.finish.iter().flat_map(|f| f.channels());
            for (channel, image) in mat.channels().into_iter().chain(extras).enumerate() {
                let Some(tex) = image else { continue };
                hash.update(&[channel as u8]);
                if !seen.insert(Arc::as_ptr(tex)) {
                    continue;
                }
                hash.update(name.as_bytes());
                hash.update(&tex.width.to_le_bytes());
                hash.update(&tex.height.to_le_bytes());
                hash.update(&tex.rgb);
            }
        }
        for tex in texturing::sources(&self.texturing).chain(layers::images(self)) {
            if seen.insert(Arc::as_ptr(tex)) {
                hash.update(&tex.width.to_le_bytes());
                hash.update(&tex.height.to_le_bytes());
                hash.update(&tex.rgb);
            }
        }
        for tex in self.inspection_textures() {
            hash.update(&tex.width.to_le_bytes());
            hash.update(&tex.height.to_le_bytes());
            hash.update(&tex.rgb);
        }
        for (file, image) in self.effects.images() {
            hash.update(file.as_bytes());
            hash.update(&image.png);
        }
        assemblies::artwork_digest(self, &mut hash);
        hash.finish()
    }
    fn texture_bytes(&self) -> usize {
        let mut seen = std::collections::HashSet::new();
        self.materials
            .values()
            .flat_map(|m| m.textures())
            .chain(texturing::sources(&self.texturing))
            .chain(self.inspection_textures())
            .chain(layers::images(self))
            .filter(|t| seen.insert(Arc::as_ptr(t)))
            .map(|t| t.rgb.len())
            .sum()
    }
    fn texture_budget(&self) -> Res<()> {
        if self.texture_bytes() > crate::resources::texture_limit() {
            return Err(format!(
                "{} MiB texture limit. Use smaller images or dress size=512",
                crate::resources::texture_limit() >> 20
            ));
        }
        if self.materials.len() > MAX_MATERIALS {
            return Err("512 material limit".into());
        }
        Ok(())
    }
    fn alloc_generated(&mut self, prefix: &str, mut mat: Material) -> Res<String> {
        let key = (1..=MAX_MATERIALS + 1)
            .map(|i| format!("{prefix}_{i}"))
            .find(|k| !self.materials.contains_key(k))
            .ok_or("512 material limit")?;
        mat.name = Some(Arc::from(key.as_str()));
        Arc::make_mut(&mut self.materials).insert(key.clone(), mat);
        self.atlas_mats.insert(key.clone());
        Ok(key)
    }
    fn apply_atlas(&mut self, items: &[(String, Draw)], texture: Texture) -> Res<()> {
        self.apply_atlas_reusing(items, texture, Default::default())
    }
    fn apply_atlas_reusing(
        &mut self,
        items: &[(String, Draw)],
        texture: Texture,
        mut reusable: std::collections::BTreeSet<String>,
    ) -> Res<()> {
        let tex = Arc::new(texture);
        let mut names = HashMap::new();
        for (id, d) in items {
            let key = (
                d.mat.metallic.to_bits(),
                d.mat.roughness.to_bits(),
                d.mat.maps.keys(),
                d.mat.maps.fixed_uv,
                d.mat.subsurface.key(),
                d.mat.finish.as_ref().map(Arc::as_ptr),
            );
            let mat = if let Some(existing) = names.get(&key) {
                String::clone(existing)
            } else {
                let mut material = Material {
                    name: None,
                    color: [1.; 3],
                    texture: Some(tex.clone()),
                    ..d.mat.clone()
                };
                let name = if let Some(old) = (!reusable.is_empty())
                    .then(|| reusable.take(&self.objects[id].mat))
                    .flatten()
                {
                    material.name = Some(Arc::from(old.as_str()));
                    Arc::make_mut(&mut self.materials).insert(old.clone(), material);
                    self.atlas_mats.insert(old.clone());
                    old
                } else {
                    self.alloc_generated("atlas", material)?
                };
                names.insert(key, name.clone());
                name
            };
            Arc::make_mut(&mut self.objects).get_mut(id).unwrap().mat = mat;
        }
        self.prune_generated()
    }
    fn prune_generated(&mut self) -> Res<()> {
        let used: std::collections::HashSet<_> = self.objects.values().map(|o| &o.mat).collect();
        self.atlas_mats.retain(|id| {
            if used.contains(id) {
                true
            } else {
                Arc::make_mut(&mut self.materials).remove(id);
                false
            }
        });
        self.texture_budget()
    }
    pub(crate) fn object_indices(&self) -> impl Iterator<Item = (&str, usize)> {
        self.objects
            .keys()
            .enumerate()
            .map(|(i, s)| (s.as_str(), i))
    }
    pub fn draws(&self) -> Vec<(String, Draw)> {
        self.objects
            .iter()
            .map(|(s, o)| (s.clone(), o.draw(self)))
            .collect()
    }
    pub fn items(&self) -> Vec<Draw> {
        self.topology_items(self.objects.values().map(|o| o.draw(self)).collect())
    }
    pub fn brief(&self) -> String {
        let mut names = self
            .objects
            .keys()
            .chain(self.effects.items.keys())
            .take(6)
            .cloned()
            .collect::<Vec<_>>();
        if self.objects.len() + self.effects.items.len() > names.len() {
            names.push("...".into())
        }
        let style = self
            .style
            .map_or(String::new(), |s| format!("style={} ", s.name()));
        format!(
            "{style}{} {} fx {}",
            self.stats(),
            self.effects.items.len(),
            names.join(" ")
        )
        .trim_end()
        .into()
    }
    pub(crate) fn craft_notes(&self) -> Vec<String> {
        let mut notes = vec![];
        if let Some((name, _)) = self.objects.iter().find(|(_, o)| o.tris() > 20000) {
            notes.push(format!(
                "{name} exceeds 20k tris. For Roblox use studio_check."
            ));
        }
        if self.style.is_none() && self.objects.len() > 2 {
            notes.push("No style set. style realistic|semi|cartoon|lowpoly|voxel|pixel|psx routes surfaces, budgets and checks.".into());
        }
        if let Some(name) = self.rig.open_seam() {
            notes.push(format!("Loop {name} has mismatched endpoints. Check keys."));
        }
        if self.effects.mode == effects::Mode::Solid && !self.effects.items.is_empty() {
            notes.push("Solid hides effects. Review with lighting studio.".into());
        }
        notes
    }
    pub fn stats(&self) -> String {
        format!(
            "{} objects {} tris {} mats",
            self.objects.len(),
            self.tris,
            self.materials.len()
        )
    }
    fn get(&self, name: &str) -> Res<&Object> {
        self.objects
            .get(name)
            .ok_or_else(|| format!("unknown object {name:.64}"))
    }
    fn mat(&self, name: &str) -> Res<()> {
        if !self.materials.contains_key(name) {
            return Err(format!("unknown material {name:.64}"));
        }
        Ok(())
    }
    fn insert(&mut self, name: &str, o: Object) -> Res<()> {
        id(name)?;
        if self.objects.len() >= MAX_OBJECTS || self.tris + o.tris() > MAX_TRIS {
            return Err("scene exceeds 32768 objects or 2M triangles".into());
        }
        if o.position.abs().max_element() > 1e6 {
            return Err("position out of range".into());
        }
        let std::collections::btree_map::Entry::Vacant(slot) =
            Arc::make_mut(&mut self.objects).entry(name.to_owned())
        else {
            return Err(format!("{name} exists, use reshape or a new id"));
        };
        self.tris += o.tris();
        slot.insert(o);
        self.audit.take();
        Ok(())
    }
    fn region(&self, name: &str) -> Res<&region::Region> {
        self.regions
            .get(name)
            .ok_or_else(|| format!("unknown region {name}"))
    }
    fn independent(&self, name: &str) -> Res<()> {
        if let Some(source) = self.linked.get(name) {
            return Err(format!(
                "{name} follows {source}, edit {source} or unlink {name} first"
            ));
        }
        Ok(())
    }
    fn no_regions(&self, name: &str) -> Res<()> {
        if let Some((id, _)) = self.regions.iter().find(|(_, r)| r.object == name) {
            return Err(format!(
                "would invalidate region {id} on {name}, unregion {id} then reselect"
            ));
        }
        Ok(())
    }
    fn instances(&self, name: &str) -> impl Iterator<Item = &str> {
        self.linked
            .iter()
            .filter(move |(_, source)| *source == name)
            .map(|(id, _)| id.as_str())
    }
    fn replace(&mut self, name: &str, m: Arc<Mesh>) -> Res<()> {
        self.no_regions(name)?;
        for k in std::iter::once(name).chain(self.instances(name)) {
            if self.rig.has_pins(k) {
                return Err(format!(
                    "would invalidate pinned weights on {k}, unpin or unbind first"
                ));
            }
        }
        self.update_mesh(name, m)
    }
    fn update_mesh(&mut self, name: &str, m: Arc<Mesh>) -> Res<()> {
        self.independent(name)?;
        let copies = self.instances(name).count() + 1;
        let count = self.tris - copies * self.get(name)?.tris() + copies * (m.indices.len() / 3);
        if count > MAX_TRIS {
            return Err("triangle limit including linked instances".into());
        }
        let objects = Arc::make_mut(&mut self.objects);
        for (child, source) in self.linked.iter() {
            if source == name {
                objects.get_mut(child).unwrap().mesh = m.clone();
            }
        }
        objects.get_mut(name).unwrap().mesh = m;
        self.tris = count;
        self.audit.take();
        Ok(())
    }
    fn suffix(&self, o: &mut Object, fields: &[&str]) -> Res<()> {
        let mut seen = String::new();
        for field in fields {
            let key = field.chars().next().unwrap();
            if seen.contains(key) || !"@^:".contains(key) {
                return Err("expected @x,y,z ^rx,ry,rz :mat once each".into());
            }
            seen.push(key);
            let value = &field[1..];
            if key == ':' {
                self.mat(value)?;
                o.mat = value.into();
            } else {
                o.transform(
                    if key == '@' { "at" } else { "rotate" },
                    vec3(&value.split(',').collect::<Vec<_>>())?,
                )?;
            }
        }
        Ok(())
    }
    fn select(&self, name: &str) -> Res<Vec<String>> {
        if let Some(prefix) = name.strip_suffix('*') {
            let keys: Vec<_> = self
                .objects
                .keys()
                .filter(|k| k.starts_with(prefix))
                .cloned()
                .collect();
            if keys.is_empty() {
                return Err("no matching objects".into());
            }
            Ok(keys)
        } else {
            self.get(name)?;
            Ok(vec![name.to_string()])
        }
    }
    fn remove(&mut self, name: &str) -> Res<()> {
        self.no_regions(name)?;
        if let Some(child) = self.instances(name).next() {
            return Err(format!(
                "{child} follows {name}, unlink or delete {child} first"
            ));
        }
        if let Some((id, _)) = self.attachments.iter().find(|(_, a)| a.parent == name) {
            return Err(format!("{id} is attached to {name}, unsnap {id} first"));
        }
        self.attachments.remove(name);
        Arc::make_mut(&mut self.linked).remove(name);
        self.rig.forget(name);
        self.effects.forget(name);
        texturing::forget(self, name);
        layers::forget(self, name);
        self.tris -= Arc::make_mut(&mut self.objects)
            .remove(name)
            .unwrap()
            .tris();
        self.audit.take();
        Ok(())
    }
    pub fn check(&self, budget: usize) -> String {
        self.report(budget).0
    }
    fn report(&self, budget: usize) -> (String, bool) {
        // Only mesh topology and UVs affect the structural audit. Recompute
        // the budget and object/material counts for each request.
        crate::operation::stage("validate");
        let (bad, detail) = self.audit.get_or_init(|| {
            let cache = self.mesh_audits.meshes(self);
            let mut bad = 0;
            let mut detail = String::new();
            for (id, o) in self.objects.iter() {
                let mut issues = cache[&(Arc::as_ptr(&o.mesh) as usize)];
                if self.has_topology() && self.topology_sheet(id) {
                    issues[0] = 0;
                }
                if issues != [0; 3] {
                    bad += 1;
                    if bad <= 8 {
                        detail += &format!(
                            "\n{id} edges={} degenerate={} uv0={}",
                            issues[0], issues[1], issues[2]
                        );
                    }
                }
            }
            (bad, detail)
        });
        crate::operation::stage("evaluate");
        (
            format!(
                "{} flagged={} over_budget={}{detail}",
                self.stats(),
                bad,
                self.tris.saturating_sub(budget)
            ),
            *bad == 0 && self.tris <= budget,
        )
    }
    pub(crate) fn enforce(&self, budget: usize) -> Res<String> {
        let (report, valid) = self.report(budget);
        if valid { Ok(report) } else { Err(report) }
    }
    fn query(&self, fields: &[&str]) -> Res<Option<String>> {
        Ok(Some(match fields {
            ["pbrcheck", selection, options @ ..] => pbr::check(self, selection, options)?,
            ["seamcheck", args @ ..] => paintcraft::seamcheck(self, args)?,
            ["capabilities", args @ ..] => capabilities(args)?,
            ["help"] => help(None)?,
            // Accept several topics in one call (help bevel fillet cavity) and
            // never let an unknown one abort an otherwise-valid batch.
            ["help", names @ ..] => names
                .iter()
                .map(|s| {
                    help(Some(s))
                        .unwrap_or_else(|_| format!("unknown: {s}, use help or capabilities"))
                })
                .collect::<Vec<_>>()
                .join("\n"),
            ["stats"] => self.stats(),
            ["cameras"] => self.cameras.keys().cloned().collect::<Vec<_>>().join(" "),
            ["cameras", name] => self
                .cameras
                .get(*name)
                .ok_or("unknown saved camera")?
                .json(),
            ["drift", from, to, opts @ ..] if opts.len() <= 2 => {
                self.rig.drift(&self.draws(), from, to, opts)?
            }
            ["sockets", name] => self.sockets(name)?,
            ["links", name] => {
                self.get(name)?;
                let source = self.linked.get(*name).map_or(*name, String::as_str);
                let ids = self.instances(source).collect::<Vec<_>>();
                format!("source={source} instances={} {}", ids.len(), ids.join(" "))
            }
            ["loops", name, axis, level] => {
                let m = &self.get(name)?.mesh;
                region::loops(m, name, axis, level)?
                    .iter()
                    .map(|r| r.summary(m))
                    .collect::<Vec<_>>()
                    .join("\n")
            }
            ["weights", name] => {
                let r = self.region(name)?;
                self.rig
                    .weight_report(r, &self.get(&r.object)?.draw(self))?
            }
            ["region_info"] if self.regions.is_empty() => "(empty)".into(),
            ["region_info"] => self.regions.keys().cloned().collect::<Vec<_>>().join(" "),
            ["region_info", name] => {
                let r = self.region(name)?;
                format!("{name} {}", r.summary(&self.get(&r.object)?.mesh))
            }

            ["strain", clip, t, opts @ ..] => self.rig.strain(&self.draws(), clip, t, opts)?,
            ["gpucheck", args @ ..] => crate::view::compute::check(self, args)?,
            ["fxcheck", primary, opts @ ..] => crate::view::fx_check(self, primary, opts)?,
            ["effects" | "assets", ..] => self.effects.query(fields)?,
            ["glb_check", args @ ..] => self.glb_check(args)?,
            ["studio_check", args @ ..] if args.len() <= 1 => studio::Prepared::new(
                self,
                args.first()
                    .copied()
                    .unwrap_or("20000")
                    .parse()
                    .map_err(|_| "expected triangle limit")?,
            )?
            .summary(),
            ["require"] => self.enforce(MAX_TRIS)?,
            ["require", b] => self.enforce(b.parse().map_err(|_| "expected triangle budget")?)?,
            ["lodcheck", ..] => motionlod::check(self, fields)?,
            ["layercheck", ..] => layers::check(self, fields)?,
            ["finish_info", id] => finishes::report(self, id)?,
            ["materials"] => self
                .materials
                .keys()
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join(" "),
            ["materials", name] => {
                self.mat(name)?;
                let m = &self.materials[*name];
                let tex = m
                    .texture
                    .as_ref()
                    .map(|t| format!("{}x{}", t.width, t.height))
                    .unwrap_or_else(|| "none".into());
                let mut report = format!(
                    "{name} linear={:?} metal={} rough={} texture={tex}",
                    m.color, m.metallic, m.roughness
                );
                if m.subsurface.weight > 0. {
                    report.push_str(&format!(
                        " subsurface={} radius_m={} tint_linear={:?}",
                        m.subsurface.weight, m.subsurface.radius, m.subsurface.tint
                    ));
                }
                for (channel, map) in [
                    ("rough", &m.maps.roughness),
                    ("metal", &m.maps.metallic),
                    ("normal", &m.maps.normal),
                ] {
                    if let Some(t) = map {
                        report.push_str(&format!(" {channel}Map={}x{}", t.width, t.height));
                    }
                }
                report
            }
            ["bounds"] | ["bounds", _] => {
                let mut lo = Vec3::splat(f32::INFINITY);
                let mut hi = -lo;
                for name in self.select(fields.get(1).copied().unwrap_or("*"))? {
                    if let Some((a, b)) = self.get(&name)?.draw(self).world_bounds() {
                        lo = lo.min(a);
                        hi = hi.max(b);
                    }
                }
                format!(
                    "min={:?} max={:?} size={:?}",
                    lo.to_array(),
                    hi.to_array(),
                    (hi - lo).to_array()
                )
            }
            ["list", rest @ ..] if rest.len() <= 2 => {
                let prefix = rest.first().copied().unwrap_or("").trim_end_matches('*');
                let offset: usize = rest
                    .get(1)
                    .map(|s| s.parse())
                    .transpose()
                    .map_err(|_| "bad list offset")?
                    .unwrap_or(0);
                let ids: Vec<_> = self
                    .objects
                    .keys()
                    .filter(|n| n.starts_with(prefix))
                    .skip(offset)
                    .take(33)
                    .map(String::as_str)
                    .collect();
                format!(
                    "{}{}",
                    ids[..ids.len().min(32)].join(" "),
                    if ids.len() > 32 {
                        " ..."
                    } else if ids.is_empty() {
                        "(empty)"
                    } else {
                        ""
                    }
                )
            }
            ["inspect", name] => {
                let o = self.get(name)?;
                let (lo, hi) = o
                    .draw(self)
                    .world_bounds()
                    .unwrap_or((Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)));
                let (x, y, z) = o.rotation.to_euler(EulerRot::XYZEx);
                format!(
                    "{name} :{} {} tris @{:?} ^{:?} scale={:?} min={:?} max={:?}",
                    o.mat,
                    o.tris(),
                    o.position.to_array(),
                    [x, y, z].map(f32::to_degrees),
                    o.scale.to_array(),
                    lo.to_array(),
                    hi.to_array()
                )
            }
            ["check"] => self.check(MAX_TRIS),
            ["check", b] => self.check(b.parse().map_err(|_| "expected triangle budget")?),
            ["match" | "rig" | "clips" | "packs" | "keys", ..] => return self.rig.query(fields),
            _ => {
                return match capabilities::handler(fields[0]) {
                    Some(h) => (h.query)(self, fields),
                    None => Ok(None),
                };
            }
        }))
    }

    fn edit(&mut self, fields: &[&str], dir: &Path) -> Res<()> {
        self.edit_prepared(fields, dir, None)
    }
    fn edit_prepared(
        &mut self,
        fields: &[&str],
        dir: &Path,
        built: Option<Res<Arc<Mesh>>>,
    ) -> Res<()> {
        // Unknown and future commands invalidate by default. Never reuse the
        // result across replacement, deletion, transforms, UV edits or a new instance.
        if !matches!(
            fields[0],
            "paint"
                | "mat"
                | "maps"
                | "pbr"
                | "subsurface"
                | "emission"
                | "finish"
                | "wear"
                | "lighting"
                | "camera"
                | "viewpoint"
                | "play"
                | "pose"
                | "rest"
        ) {
            self.audit.take();
        }
        if fields == ["rest"] {
            self.playback = None;
            return Ok(());
        }
        if let ["viewpoint", args @ ..] = fields {
            self.viewpoint = match args {
                ["off"] => None,
                [eye, target, fov] => {
                    let eye = vec3(&eye.split(',').collect::<Vec<_>>())?;
                    let target = vec3(&target.split(',').collect::<Vec<_>>())?;
                    let fov = scalar(fov)?;
                    let dir = (target - eye).try_normalize();
                    if !(5.0..=150.0).contains(&fov)
                        || dir.and_then(|d| d.cross(Vec3::Z).try_normalize()).is_none()
                    {
                        return Err("aim off the vertical axis, fov 5..150. See help camera".into());
                    }
                    Some((eye.to_array(), target.to_array(), fov))
                }
                _ => return Err("viewpoint eyeX,Y,Z targetX,Y,Z fovDegrees | off".into()),
            };
            return Ok(());
        }
        if matches!(fields[0], "finish" | "emission") {
            return finishes::apply(self, fields, dir);
        }
        if matches!(
            fields[0],
            "layer" | "layerbake" | "heightnormal" | "microdisplace"
        ) {
            return layers::edit(self, fields, dir);
        }
        if let ["pbr", args @ ..] = fields {
            return pbr::apply(self, args, dir);
        }
        if let ["mascot", args @ ..] = fields {
            return mascot::build(self, args, dir);
        }
        if let ["trim", args @ ..] = fields {
            return paintcraft::trim(self, args);
        }
        if let ["kit", args @ ..] = fields {
            let commands = crate::kits::expand(args)?;
            let prefix = format!("{}.", args[0]);
            if self
                .materials
                .keys()
                .chain(self.objects.keys())
                .any(|k| k.starts_with(&prefix))
                || (args[1] == "hall" && self.effects.items.keys().any(|k| k.starts_with(&prefix)))
            {
                return Err(format!("kit prefix {prefix} already in use"));
            }
            for part in commands.split([';', '\n']) {
                let tokens: Vec<_> = part.split_whitespace().collect();
                if tokens.is_empty() {
                    continue;
                }
                if tokens[0] == "kit" {
                    return Err("recursive kit".into());
                }
                self.edit(&tokens, dir)?;
            }
            return Ok(());
        }
        if effects::is_edit(fields[0]) {
            return self.effects.edit(fields, dir, |name| {
                self.objects.contains_key(name) && !self.rig.is_bound(name)
            });
        }
        if rig::is_edit(fields[0]) {
            let ids = if matches!(fields[0], "skin" | "bind" | "unbind") {
                self.objects.keys().cloned().collect()
            } else {
                vec![]
            };
            self.rig.edit(fields, &ids)?;
            if matches!(fields[0], "skin" | "bind") {
                for effect in self.effects.items.values() {
                    if let effects::Effect::Panel { target, .. } = effect
                        && self.rig.is_bound(target)
                    {
                        return Err(format!(
                            "panel target {target} must stay unbound, remove its panels first"
                        ));
                    }
                }
            }
            return Ok(());
        }
        let [op, name, a @ ..] = fields else {
            return Err("expected operation and id, use help".into());
        };
        let (op, name) = (*op, *name);
        match (op, a) {
            ("play", []) | ("pose", [_]) => {
                self.rig.duration(name)?;
                let t = a.first().map(|t| scalar(t)).transpose()?;
                if t.is_some_and(|v| v < 0.) {
                    return Err("expected nonnegative time".into());
                }
                self.playback = Some((name.to_string(), t));
            }
            ("unwrap", args) => {
                let items = self.selected(name)?;
                for (id, _) in &items {
                    self.independent(id)?;
                    if self.instances(id).next().is_some() {
                        return Err(format!("unlink instances of {id} before unwrapping"));
                    }
                }
                let (size, padding) = atlas_params(args)?;
                if items.iter().any(|(_, d)| d.mat.maps.fixed_uv) {
                    return Err(
                        "finish unwrap before adding surface maps. Clear with pbr @S - - - first"
                            .into(),
                    );
                }
                let meshes = atlas::unwrap(&items, size, padding)?;
                let texture = atlas::bake(&items, &meshes, size, padding)?;
                let mut items = items;
                atlas::repack_maps(&mut items, &meshes, size, padding)?;
                atlas::repack_finish(&mut items, &meshes, size, padding)?;
                for ((id, _), m) in items.iter().zip(meshes) {
                    self.replace(id, Arc::new(m))?;
                }
                // Triplanar finishes sample in world space. Keep their source
                // maps intact when only the UV layout changes.
                items.retain(|(_, d)| d.mat.finish.as_ref().is_none_or(|f| f.triplanar == 0.));
                self.apply_atlas(&items, texture)?;
            }
            ("uvflip", [axis, selected @ ..]) if matches!(*axis, "u" | "v" | "both") => {
                self.independent(name)?;
                let mut mesh = self.get(name)?.mesh.clone();
                let m = Arc::make_mut(&mut mesh);
                let (labels, n) = atlas::islands(m);
                if n == 0 {
                    return Err("mesh has no UV islands".into());
                }
                let mut enabled = vec![selected.is_empty(); n];
                for token in selected {
                    let id = token
                        .parse::<usize>()
                        .ok()
                        .filter(|&i| i < n)
                        .ok_or_else(|| format!("expected island 0..{}", n - 1))?;
                    enabled[id] = true;
                }
                let mut lo = vec![glam::Vec2::splat(f32::INFINITY); n];
                let mut hi = vec![glam::Vec2::splat(f32::NEG_INFINITY); n];
                let mut lookup = vec![None; m.uvs.len()];
                for (tri, label) in m.indices.as_chunks::<3>().0.iter().zip(labels) {
                    for &v in tri {
                        let index = v as usize;
                        let uv = glam::Vec2::from(m.uvs[index]);
                        lo[label] = lo[label].min(uv);
                        hi[label] = hi[label].max(uv);
                        lookup[index] = Some(label);
                    }
                }
                for (uv, label) in m.uvs.iter_mut().zip(lookup) {
                    if let Some(i) = label
                        && enabled[i]
                    {
                        let flip =
                            |j: usize| (lo[i][j] as f64 + hi[i][j] as f64 - uv[j] as f64) as f32;
                        let corrected = [flip(0), flip(1)];
                        if *axis != "v" {
                            uv[0] = corrected[0]
                        }
                        if *axis != "u" {
                            uv[1] = corrected[1]
                        }
                    }
                }
                self.update_mesh(name, mesh)?;
            }
            ("paintmap", [file, opts @ ..]) => {
                let slots = crate::parse::slots(opts, &["padding", "size"])
                    .map_err(|e| format!("{e}. paintmap S texture.png [padding=4 [size]]"))?;
                let items = self.selected(name)?;
                let padding = slots[0]
                    .map(|x| x.parse())
                    .transpose()
                    .map_err(|_| "expected padding")?
                    .unwrap_or(4);
                let t = surface::read_texture(dir, file)?;
                if let Some(expected) = slots[1] {
                    let n = expected
                        .parse::<u32>()
                        .map_err(|_| "expected square atlas size")?;
                    if t.width != n || t.height != n {
                        return Err(format!(
                            "paintmap needs {n}x{n}, got {}x{}",
                            t.width, t.height
                        ));
                    }
                }
                let texture = atlas::paint(&items, &t, padding)?;
                self.apply_atlas(&items, texture)?;
            }
            (op, args) if optimize::is_edit(op) => {
                let o = self.get(name)?;
                let available =
                    (MAX_TRIS - self.tris) / (self.instances(name).count() + 1) + o.tris();
                if let Cow::Owned(m) = optimize::edit_in_budget(&o.mesh, op, args, available)? {
                    self.replace(name, Arc::new(m))?;
                }
            }
            ("origin", args) => {
                if self.rig.has_pins(name) {
                    return Err("unpin or unbind before changing a pivot".into());
                }
                if self.instances(name).next().is_some() {
                    return Err("unlink instances before changing a pivot".into());
                }
                let location = vec3(args)?;
                let o = self.get(name)?;
                let offset = o.rotation.inverse() * (o.position - location) / o.scale;
                let mut mesh = o.mesh.clone();
                for p in &mut Arc::make_mut(&mut mesh).positions {
                    let q = Vec3::from(*p) + offset;
                    if !q.is_finite() || q.abs().max_element() > 1e6 {
                        return Err("local vertex outside ±1e6".into());
                    }
                    *p = q.into();
                }
                // A valid offset can still round nearby vertices together in f32.
                // Compare the actual faces, independent of any shading edits.
                for tri in mesh.indices.as_chunks::<3>().0 {
                    let area = |m: &Mesh| {
                        let [a, b, c] = tri.map(|i| Vec3::from(m.positions[i as usize]).as_dvec3());
                        (b - a).cross(c - a)
                    };
                    if area(&o.mesh).dot(area(&mesh)) <= 0. {
                        return Err(
                            "pivot would collapse or flip a triangle, move it closer".into()
                        );
                    }
                }
                self.update_mesh(name, mesh)?;
                Arc::make_mut(&mut self.objects)
                    .get_mut(name)
                    .unwrap()
                    .position = location;
            }
            ("bake", [source, size, cage, opts @ ..]) => {
                let slots = crate::parse::slots(opts, &["padding"])
                    .map_err(|e| format!("{e}. bake low high size cageMeters [padding=4]"))?;
                let low = self.get(name)?.draw(self);
                let high = self.get(source)?.draw(self);
                let texture = atlas::normals(
                    &low,
                    &high,
                    size.parse().map_err(|_| "expected size")?,
                    slots[0]
                        .unwrap_or("4")
                        .parse()
                        .map_err(|_| "expected padding")?,
                    scalar(cage)?,
                )?;
                let mut mat = low.mat;
                mat.maps.normal = Some(Arc::new(texture));
                mat.maps.fixed_uv = true;
                let key = self.alloc_generated("bake", mat)?;
                Arc::make_mut(&mut self.objects).get_mut(name).unwrap().mat = key;
                self.prune_generated()?;
            }
            ("camera", args) => {
                id(name)?;
                if self.cameras.len() >= 128 && !self.cameras.contains_key(name) {
                    return Err("128 camera limit".into());
                }
                Arc::make_mut(&mut self.cameras)
                    .insert(name.to_owned(), crate::view::Saved::parse(args)?);
            }
            ("subsurface", [w, r, opts @ ..]) if opts.len() <= 1 => {
                let weight = scalar(w)?;
                let radius = scalar(r)?;
                if !(0.0..=1.).contains(&weight) || !(0.0001..=100.).contains(&radius) {
                    return Err(
                        "subsurface requires weight 0..1 and radius .0001..100 meters".into(),
                    );
                }
                let tint = surface::material(&[opts.first().unwrap_or(&"FFFFFF")], dir)?.color;
                let m = Arc::make_mut(&mut self.materials)
                    .get_mut(name)
                    .ok_or("unknown material")?;
                m.subsurface = if weight == 0. {
                    Default::default()
                } else {
                    crate::Subsurface {
                        weight,
                        radius,
                        tint,
                    }
                };
            }
            ("maps", [normal, rough, metal]) => {
                let m = Arc::make_mut(&mut self.materials)
                    .get_mut(name)
                    .ok_or("unknown material")?;
                surface::maps(m, dir, [normal, rough, metal])?;
                self.texture_budget()?;
            }
            ("wear", [seed, size, amount]) => {
                let m = Arc::make_mut(&mut self.materials)
                    .get_mut(name)
                    .ok_or("unknown material")?;
                surface::wear(
                    m,
                    seed.parse().map_err(|_| "expected unsigned seed")?,
                    size.parse().map_err(|_| "expected size")?,
                    scalar(amount)?,
                )?;
                self.texture_budget()?;
            }
            ("mat", args) => {
                id(name)?;
                if self.materials.len() >= MAX_MATERIALS && !self.materials.contains_key(name) {
                    return Err("512 material limit".into());
                }
                let mut mat = surface::material(args, dir)?;
                mat.name = Some(Arc::from(name));
                let adds_texture = mat.texture.is_some();
                self.atlas_mats.remove(name);
                Arc::make_mut(&mut self.materials).insert(name.into(), mat);
                // A scalar replacement can only release image storage.
                if adds_texture {
                    self.texture_budget()?;
                }
            }
            ("region", [object, axis, level, seed @ ..]) if seed.len() <= 1 => {
                id(name)?;
                self.independent(object)?;
                if self.regions.contains_key(name) {
                    return Err(format!("region {name} already exists"));
                }
                let m = &self.get(object)?.mesh;
                let r = region::Region::select(m, object, axis, level, seed)?;
                if self
                    .regions
                    .values()
                    .map(|r| r.corners.len())
                    .sum::<usize>()
                    + r.corners.len()
                    > 6_000_000
                {
                    return Err("region vertex limit".into());
                }
                self.regions.insert(name.into(), r);
            }
            ("pin", [_, ..]) | ("unpin", []) => {
                let r = self.region(name)?.clone();
                self.rig.pin(&r, &self.get(&r.object)?.draw(self), a)?;
            }
            ("unregion", []) => {
                self.regions.remove(name).ok_or("unknown region")?;
            }
            ("offset", args) => {
                let r = self.region(name)?.clone();
                let m = r.offset(&self.get(&r.object)?.mesh, vec3(args)?)?;
                let family = std::iter::once(r.object.as_str())
                    .chain(self.instances(&r.object))
                    .filter(|id| self.rig.is_bound(id))
                    .map(str::to_owned)
                    .collect::<Vec<_>>();
                for id in family {
                    self.rig
                        .offset_weights(&id, &self.get(&id)?.draw(self), &m, &r.corners);
                }
                self.update_mesh(&r.object, Arc::new(m))?;
            }
            ("pattern", [dest, layout @ ..]) => self.pattern(name, dest, layout)?,
            ("copy" | "link", [dest, opts @ ..]) => {
                let mut o = self.get(name)?.clone();
                self.suffix(&mut o, opts)?;
                self.insert(dest, o)?;
                if op == "link" {
                    self.independent(name)?;
                    Arc::make_mut(&mut self.linked).insert(dest.to_string(), name.into());
                }
            }
            ("socket", [label, kind, f @ ..]) => self.socket(name, label, kind, vec3(f)?)?,
            ("snap", [socket, parent, target]) => self.snap(name, socket, parent, target)?,
            ("unsnap", []) => {
                self.attachments
                    .remove(name)
                    .ok_or("expected a snapped child")?;
            }
            ("unlink", []) => {
                Arc::make_mut(&mut self.linked)
                    .remove(name)
                    .ok_or("expected a linked instance")?;
            }
            ("at" | "move" | "rotate" | "scale", v) => {
                let v = vec3(v)?;
                let keys = self.select(name)?;
                if matches!(op, "at" | "move") {
                    for k in &keys {
                        if self.attachments.contains_key(k) {
                            return Err(format!("unsnap {k} before translating it"));
                        }
                    }
                }
                let objects = Arc::make_mut(&mut self.objects);
                for k in keys {
                    objects.get_mut(&k).unwrap().transform(op, v)?;
                }
            }
            ("paint", [mat]) => {
                self.mat(mat)?;
                let keys = self.select(name)?;
                let objects = Arc::make_mut(&mut self.objects);
                for k in keys {
                    objects.get_mut(&k).unwrap().mat = mat.to_string();
                }
                if !self.atlas_mats.is_empty() {
                    self.prune_generated()?;
                }
            }
            ("delete", []) => {
                let mut keys = self.select(name)?;
                for k in &keys {
                    self.attachments.remove(k);
                }
                keys.sort_by_key(|k| !self.linked.contains_key(k));
                for k in keys {
                    self.remove(&k)?;
                }
                if !self.atlas_mats.is_empty() {
                    self.prune_generated()?;
                }
            }
            ("mirror", [dest, axis]) => {
                let mut o = self.get(name)?.clone();
                let axis = match *axis {
                    "x" => 0,
                    "y" => 1,
                    "z" => 2,
                    _ => return Err("expected x/y/z".into()),
                };
                o.position[axis] *= -1.;
                o.scale[axis] *= -1.;
                let mut q = o.rotation.to_array();
                for (i, x) in q[..3].iter_mut().enumerate() {
                    if i != axis {
                        *x = -*x
                    }
                }
                o.rotation = Quat::from_array(q);
                self.insert(dest, o)?;
            }
            ("array" | "radial", [count, more @ ..]) => {
                let o = self.get(name)?.clone();
                let count = count
                    .parse::<usize>()
                    .ok()
                    .filter(|n| (2..=MAX_OBJECTS).contains(n))
                    .ok_or("total must be 2..32768")?;
                let (step, angle) = match (op, more) {
                    ("array", v) => (vec3(v)?, 0.),
                    ("radial", rest) => {
                        let slots = crate::parse::slots(rest, &["arc"])
                            .map_err(|e| format!("{e}. radial id total [arc=360]"))?;
                        (Vec3::ZERO, scalar(slots[0].unwrap_or("360"))?)
                    }
                    _ => return Err("radial id total [arc]".into()),
                };
                for i in 1..count {
                    let mut next = o.clone();
                    let r = Quat::from_rotation_z(angle.to_radians() * i as f32 / count as f32);
                    next.position = r * o.position + step * i as f32;
                    next.rotation = (r * o.rotation).normalize();
                    self.insert(&format!("{name}.{i}"), next)?;
                }
            }
            ("reshape", [kind, args @ ..]) => {
                self.get(name)?;
                self.replace(name, shape(kind, args)?)?;
            }
            ("boolean", [kind, tool]) if name != *tool => {
                let m = surface::csg(
                    &self.get(name)?.draw(self),
                    &self.get(tool)?.draw(self),
                    kind,
                )?;
                self.remove(tool)?;
                self.replace(name, Arc::new(m))?;
            }
            ("uv", v) if v.len() == 2 || v.len() == 4 => {
                let mut m = self.get(name)?.mesh.clone();
                let values: Vec<_> = v.iter().map(|x| scalar(x)).collect::<Res<_>>()?;
                for uv in &mut Arc::make_mut(&mut m).uvs {
                    for i in 0..2 {
                        uv[i] = uv[i] * values[i] + values.get(i + 2).copied().unwrap_or(0.);
                        if !uv[i].is_finite() || uv[i].abs() > 1e8 {
                            return Err("UV exceeds ±1e8".into());
                        }
                    }
                }
                self.update_mesh(name, m)?;
            }
            ("bevel", [radius, opts @ ..]) => {
                self.independent(name)?;
                let slots = crate::parse::slots(opts, &["segments"])
                    .map_err(|e| format!("{e}. bevel id radius [segments=3]"))?;
                let steps = slots[0]
                    .unwrap_or("3")
                    .parse()
                    .map_err(|_| "expected bevel segments")?;
                let m = geometry::bevel(&self.get(name)?.mesh, scalar(radius)?, steps)?;
                self.replace(name, Arc::new(m))?;
            }
            ("deform", [kind, angle]) => {
                let mut m = (*self.get(name)?.mesh).clone();
                geometry::deform(&mut m, kind, scalar(angle)?)?;
                self.update_mesh(name, Arc::new(m))?;
            }
            ("shade", [deg]) => {
                let angle = scalar(deg)?;
                if !(0.0..=180.).contains(&angle) {
                    return Err("expected 0..180 degrees".into());
                }
                let m = surface::shade(&self.get(name)?.mesh, angle)?;
                self.replace(name, Arc::new(m))?;
            }
            (op, args) if is_shape(op) => {
                let (args, opts) = split_suffix(args);
                let mut o = Object {
                    sockets: Arc::default(),
                    mesh: built.unwrap_or_else(|| shape(op, args))?,
                    mat: "default".into(),
                    position: Vec3::ZERO,
                    rotation: Quat::IDENTITY,
                    scale: Vec3::ONE,
                };
                self.suffix(&mut o, opts)?;
                self.insert(name, o)?;
            }
            _ => {
                if let Some(h) = capabilities::handler(op)
                    && (h.edit)(self, fields, dir)?
                {
                    if !self.attachments.is_empty() {
                        self.solve_sockets()?;
                    }
                    return Ok(());
                }
                return Err(format!(
                    "unknown command or arguments for {op:.40}, use help"
                ));
            }
        }
        if !self.attachments.is_empty()
            && (matches!(
                op,
                "snap"
                    | "offset"
                    | "bevel"
                    | "deform"
                    | "reshape"
                    | "boolean"
                    | "origin"
                    | "at"
                    | "move"
                    | "rotate"
                    | "scale"
            ) || optimize::is_edit(op))
        {
            self.solve_sockets()?;
        }
        Ok(())
    }

    /// Stage edits on a cheap copy. Queries see earlier edits. Nothing is applied on failure.
    pub fn batch(&self, code: &str, dir: &Path) -> Res<(Option<Self>, String, String)> {
        self.evaluate_batch(code, dir, true)
    }

    pub(crate) fn replay(code: &str, dir: &Path) -> Res<Self> {
        let scene = Self::default();
        let (next, _, _) = scene.evaluate_batch(code, dir, false)?;
        Ok(next.unwrap_or(scene))
    }

    fn evaluate_batch(
        &self,
        code: &str,
        dir: &Path,
        record: bool,
    ) -> Res<(Option<Self>, String, String)> {
        let mut next = None;
        let mut log = String::with_capacity(if record { code.len().min(4 << 20) } else { 0 });
        let mut primitives = validation::Primitives::default();
        let mut fields = Vec::with_capacity(12);
        let mut result = String::new();
        let mut count = 0;
        crate::operation::checkpoint()?;
        let mut generated = validation::prepare(code);
        for line in code.lines() {
            for cmd in line
                .split("//")
                .next()
                .unwrap()
                .split(';')
                .map(str::trim)
                .filter(|c| !c.is_empty())
            {
                count += 1;
                if count % 32 == 1 {
                    crate::operation::checkpoint()?;
                }
                if count > MAX_COMMANDS {
                    return Err("too many commands".into());
                }
                if count == 1 {
                    crate::operation::stage("parse");
                }
                fields.clear();
                fields.extend(cmd.split_whitespace());
                if count == 1 {
                    crate::operation::stage("evaluate");
                }
                let error = |s: String| format!("command {count} ({cmd:.70}): {s:.256}");
                if !direct_edit(fields[0])
                    && let Some(s) = next
                        .as_ref()
                        .unwrap_or(self)
                        .query(&fields)
                        .map_err(error)?
                {
                    if !result.is_empty() {
                        result.push('\n')
                    }
                    result += &s;
                    if result.len() > QUERY_LIMIT {
                        return Err("query output exceeds 32 KiB, narrow your query".into());
                    }
                } else {
                    let working = next.get_or_insert_with(|| self.clone());
                    let prepared = generated
                        .remove(&count)
                        .or_else(|| primitives.build(&fields));
                    working
                        .edit_prepared(&fields, dir, prepared)
                        .map_err(error)?;
                    let before_refresh = Arc::as_ptr(&working.objects);
                    if assemblies::active(working) {
                        assemblies::refresh(working, &fields).map_err(error)?;
                    }
                    if paths::active(working) {
                        paths::refresh(working, &fields).map_err(error)?;
                    }
                    if texturing::active(working) {
                        texturing::refresh(working, &fields).map_err(error)?;
                    }
                    if topology::active(working) {
                        topology::refresh(working, &fields).map_err(error)?;
                    }
                    if lighting::active(working) {
                        lighting::refresh(working, &fields).map_err(error)?;
                    }
                    if !std::ptr::eq(before_refresh, Arc::as_ptr(&working.objects)) {
                        working.audit.take();
                    }
                    if record
                        && fields[0] == "style"
                        && let Some(s) = working.style
                    {
                        result += if result.is_empty() { "" } else { "\n" };
                        result += &s.guide();
                    }
                    if record {
                        if !log.is_empty() {
                            log.push(';')
                        }
                        log += cmd;
                    }
                }
            }
        }
        // Detach only changed bind inputs. The old checkpoint retains its
        // warm weights even after exporting or posing a replacement mesh.
        if let Some(s) = &mut next
            && !Arc::ptr_eq(&s.objects, &self.objects)
        {
            s.rig.detach_changed(&self.rig, |id| {
                match (self.objects.get(id), s.objects.get(id)) {
                    (Some(a), Some(b)) => {
                        !Arc::ptr_eq(&a.mesh, &b.mesh)
                            || a.position != b.position
                            || a.scale != b.scale
                            || a.rotation != b.rotation
                    }
                    _ => true,
                }
            });
        }
        #[cfg(feature = "command-audit")]
        observe_commands(code);
        Ok((next, log, result))
    }
}

pub(crate) fn atlas_params(a: &[&str]) -> Res<(u32, u32)> {
    let slots = crate::parse::slots(a, &["size", "padding"])
        .map_err(|e| format!("{e}. expected [size=1024 [padding=4]]"))?;
    Ok((
        slots[0]
            .unwrap_or("1024")
            .parse()
            .map_err(|_| "expected pixel size")?,
        slots[1]
            .unwrap_or("4")
            .parse()
            .map_err(|_| "expected padding")?,
    ))
}

//! The same signature tables feed human help and the machine index. Keep
//! examples tiny and execute every enabled group's example in CI.
use super::*;
use serde_json::{Value, json};

#[derive(Clone, Copy)]
pub(super) struct Handler {
    pub query: fn(&Scene, &[&str]) -> Res<Option<String>>,
    pub edit: fn(&mut Scene, &[&str], &Path) -> Res<bool>,
}

pub(super) struct Group {
    handler: Option<Handler>,
    pub(super) id: &'static str,
    help: &'static str,
    smoke: &'static [&'static str],
}
impl Group {
    pub(super) fn commands(&self) -> impl Iterator<Item = &'static str> {
        self.help.lines().filter(|s| {
            !s.is_empty()
                && !s.starts_with("append @")
                && !s.starts_with("Session commands")
                && !s.starts_with("Use prefix")
        })
    }
}
macro_rules! group {
    ($id:literal,$help:expr,$($step:literal),+ $(,)?) => {
        Group {id:$id, help:$help, smoke:&[$($step),+], handler:None}
    }
}
macro_rules! routed {
    ($id:literal,$module:ident::$help:ident,$($step:literal),+ $(,)?) => {
        Group {
            handler: Some(Handler { query: $module::query, edit: $module::edit }),
            ..group!($id, $module::$help,$($step),+)
        }
    }
}
const CORE: &[Group] = &[
    group!("geometry", geometry::HELP, "box sample 2 1 .2 .025;require"),
    group!(
        "optimization",
        optimize::HELP,
        "box sample 1 1 1;catmull sample 1;require"
    ),
    group!(
        "animation",
        rig::HELP,
        "joint base - 0 0 0;clip nod 1;track nod base 0,0,0,0 1,5,0,0;keys nod base"
    ),
    group!(
        "scene-fx",
        effects::HELP,
        "lighting studio 14;fx aura gate 0 0 0;effects"
    ),
    group!(
        "document",
        COMMANDS,
        "box sample 1 1 1;move sample .1 0 0;check",
        "undo",
        "redo",
        "changes"
    ),
];
const EXTENSIONS: &[Group] = &[
    group!(
        "script",
        script::HELP,
        "let n=3,tones=[oak,walnut];mat oak 8a6a42;mat walnut 5a4030;def plank(i,h=.1) { box p.{i} .3 {h} {1+rnd(.05)} @{i*.32},0,.5 :{tones[i]} };seed 4;for i in 0..n { if i==1 { plank(i,.12) } else { plank(i) } }"
    ),
    routed!(
        "style",
        style::HELP,
        "style realistic;box crate .6 .4 .4 .01 3;dress crate planks size=64;stylecheck"
    ),
    routed!(
        "dress",
        dress::HELP,
        "box crate .6 .4 .4 .01 3;dress crate planks size=64;dress recipes"
    ),
    routed!(
        "intake",
        intake::HELP,
        "box body .4 .3 .3;box head .25 .25 .25 @0,-.2,.2;remesh * 800 name=pet texture=128;shells pet"
    ),
    routed!(
        "autorig",
        autorig::HELP,
        "box body .3 .7 .3 @0,0,.6;box head .24 .3 .24 @0,-.45,.8;box a .08 .1 .5 @.1,-.25,.25;box b .08 .1 .5 @-.1,-.25,.25;box c .08 .1 .5 @.1,.25,.25;box d .08 .1 .5 @-.1,.25,.25;autorig * quadruped"
    ),
    routed!(
        "coat",
        coat::HELP,
        "box a .4 .4 .4;coat a worn-paint res=128;etch a rivets ring=z:.1 width=.03 res=128;coat looks",
        "shader a t=brick(uv,.2,.1) m=step(.01,t.x) color=mix(#888880,#a5553a*(1+.2*fbm(p*40)),m) rough=.9 height=.004*m res=128",
        "print a wear=.3 <svg viewBox='0 0 100 100'><circle cx='50' cy='50' r='45' fill='#f2c21a'/><text x='50' y='60' text-anchor='middle' font-size='28' font-weight='900'>A1</text></svg>"
    ),
    routed!(
        "nature",
        nature::HELP,
        "terrain land hills size=8 detail=24 res=128;plant reed reeds on=land count=2;tree oak oak height=2 tris=300;rock stone boulder size=.5 res=64;scatter oak,stone wood on=land count=4 gap=.5;grass turf on=land count=40;litter fall on=land near=stone count=60;drop oak on=land",
        "sheet rag .01 0,0,5/1,0,5 0,0,4/1,0,4;hem rag style=stars res=128;sphere pup .3 20 12 @0,0,3;fur pup fuzz tris=200 res=128;hair tail root=0,.3,3 tris=100 res=128"
    ),
    routed!(
        "critic",
        critic::HELP,
        "box a 1 1 1 @0,0,.5;box b .4 .4 .4 @0,0,1.25;mistakes"
    ),
    routed!(
        "topology",
        topology::HELP,
        "box plate 2 1 .2;cage plate;pick plate rim edge z:max;picked plate rim"
    ),
    routed!(
        "texturing",
        texturing::HELP,
        "box plate 2 1 .2;unwrap plate 128;uvcheck plate size=128"
    ),
    routed!(
        "kinematics",
        kinematics::HELP,
        "joint base - 0 0 0;jointaxes base"
    ),
    routed!(
        "profiles",
        profiles::HELP,
        "box panel 2 1 .1;export_cost playback"
    ),
    routed!("ship", ship::HELP, "box crate 1 1 1;box lid 1 1 .1 @0,0,.6"),
    routed!(
        "paths",
        paths::HELP,
        "curve3d guide line 0,0,0 1,0,0;curveinfo guide"
    ),
    routed!(
        "organics",
        organics::HELP,
        "landmark hip - 0,0,1;anatomycheck hip"
    ),
    #[cfg(feature = "sculpt")]
    routed!(
        "sculpt",
        organics::SCULPT,
        "sphere head 1 16 8;sculptlayer brow head;sculptinfo brow"
    ),
    routed!(
        "assemblies",
        assemblies::HELP,
        "units mm;allowance gap 2mm .1mm;unitvalue $gap m"
    ),
    routed!("light-fx", lighting::HELP, "fxlens 1 on;fxreport glb"),
    routed!(
        "inspection",
        inspection::HELP,
        "lookdev paint strip;viewlooks paint"
    ),
    group!(
        "finishes",
        finishes::HELP,
        "mat steel 808890 .9 .22;finish steel coat=.4;finish_info steel"
    ),
    group!(
        "layers",
        layers::HELP,
        "mat a 556677;mat b DDBBAA;box p 2 1 .1 :a;unwrap p 128;layer worn a b edge=1;layercheck worn p 128"
    ),
    group!(
        "motion-lod",
        motionlod::HELP,
        "sphere body .2 16 8;lodcheck body 150 rest error_mm=80"
    ),
    group!(
        "compute",
        crate::view::compute::HELP,
        "box p 1 1 1;camera c 0 -3 1 0 0 0 45 36 64 48;gpucheck c backend=cpu runs=1"
    ),
    #[cfg(any(feature = "gpu", feature = "reference"))]
    group!(
        "photo",
        crate::view::auger::HELP,
        "box p 1 1 1;camera c 0 -3 1 0 0 0 45 36 64 48",
        "photo c proof.png samples=2 size=64x48",
        "icon p icon.png samples=2 size=32 outline=2",
        "film c,c Proof .1 fps=20 samples=2"
    ),
    #[cfg(feature = "reference")]
    group!(
        "offline",
        crate::view::reference::HELP,
        "sphere ball .5 12 8;camera c 0 -3 1 0 0 0 45 36 48 36",
        "reference c proof 1 17"
    ),
    routed!(
        "details",
        details::HELP,
        "box wall .4 .1 .4;detail k knob at=0,-.05,0;require"
    ),
    routed!(
        "budget",
        budget::HELP,
        "sphere a .3 32 16;box b .1 .1 .1 @.3,0,0;budget * 200;sphere c .1 8 6 @1,0,0;card c"
    ),
    group!(
        "gears",
        gear::HELP,
        "gear w wheel r=.3 spokes=24;gear c chain wheels=0,.3,32/.4,.35,16"
    ),
];
// Build the extension index only when the first extension is used.
// Core geometry, transforms and plain material edits never construct it.
// Aliases and reduced builds follow the same signatures as discovery.
pub(super) fn handler(name: &str) -> Option<Handler> {
    static ROUTES: std::sync::LazyLock<HashMap<&str, Handler>> = std::sync::LazyLock::new(|| {
        let mut routes = HashMap::new();
        for group in EXTENSIONS {
            let Some(handler) = group.handler else {
                continue;
            };
            for line in group.commands() {
                for word in line.split_whitespace().next().unwrap().split('|') {
                    routes.insert(word, handler);
                }
            }
        }
        routes
    });
    ROUTES.get(name).copied()
}
fn joined(groups: &[Group]) -> String {
    groups.iter().map(|g| g.help).collect::<Vec<_>>().join("\n")
}
pub(super) fn design() -> String {
    joined(EXTENSIONS)
}
pub(super) fn basic() -> String {
    joined(CORE)
}
pub(super) fn matches(line: &str, name: &str) -> bool {
    line.split_whitespace()
        .next()
        .is_some_and(|verbs| verbs.split('|').any(|v| v == name))
}
pub(super) fn extension(name: &str) -> Option<&'static str> {
    EXTENSIONS
        .iter()
        .flat_map(Group::commands)
        .find(|line| matches(line, name))
}

/// How a command is written, for the reply to a wrong one.
pub(super) fn signature(name: &str) -> Option<&'static str> {
    groups()
        .flat_map(Group::commands)
        .find(|line| matches(line, name))
}
/// An answer for a word that is no command: the ready part of that name, or
/// the commands that mention it.
pub(super) fn topic(name: &str) -> String {
    if let Some(line) = super::details::kind(name) {
        return line;
    }
    let word = name.to_ascii_lowercase();
    // Words people use for a job.
    let usual = match word.as_str() {
        "creature" | "animal" | "animals" | "person" | "people" | "character" | "horse" | "dog"
        | "cat" | "human" | "quadruped" => "body limb remesh autorig moves fur",
        "animation" | "animate" | "walk" => "moves clip key swing pulse",
        "rigging" | "rig" | "skeleton" => "autorig joint bind",
        "script" | "loop" | "variables" => "let for if def",
        "material" | "materials" | "color" => "mat dress shader coat",
        "bool" | "cut" | "subtract" => "boolean",
        "engrave" | "text" | "lettering" | "decal" => "print detail",
        "nature" => "tree rock terrain plant grass scatter",
        "polycount" | "triangles" | "polygons" | "limit" | "billboard" => {
            "budget card decimate lod"
        }
        "bike" | "bicycle" | "motorcycle" | "tire" => "gear detail tube budget",
        _ => "",
    };
    if !usual.is_empty() {
        return format!("for {name}: {usual}");
    }
    let said = |line: &str| {
        line.to_ascii_lowercase()
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '-')
            .any(|w| w == word || w.strip_suffix('s') == Some(&word))
    };
    let mut found: Vec<&str> = groups()
        .flat_map(Group::commands)
        .filter(|line| word.len() > 2 && said(line))
        .filter_map(|line| line.split_whitespace().next())
        .collect();
    found.dedup();
    found.truncate(8);
    if found.is_empty() {
        return format!("unknown: {name}, use help or capabilities");
    }
    format!("{name} is no command. Mentioned by: {}", found.join(" "))
}
pub(super) fn groups() -> impl Iterator<Item = &'static Group> {
    CORE.iter().chain(EXTENSIONS)
}
fn worker(name: &str) -> Value {
    json!({"id":name,"installed":crate::resources::worker(name).is_ok(),
        "runtime":"Python 3.11+ and worker-specific extras, not probed",
        "transport":"cli","smoke":format!("joltcad {name} --help")})
}

/// A read-only query, also usable from the CLI without opening a document.
/// No hardware initialization, process launch or network access.
pub fn capabilities(args: &[&str]) -> Res<String> {
    const PAGE: usize = 16;
    let mut result = json!({"schema":1,"engine":env!("CARGO_PKG_VERSION")});
    match args {
        [] => {
            result["groups"] = Value::Array(
                groups()
                    .map(|g| {
                        json!({
                            "id":g.id, "signatures":g.commands().count()
                        })
                    })
                    .collect(),
            );
            result["limits"] = json!({"source_bytes":crate::session::MAX,"commands":MAX_COMMANDS,
                "triangles":MAX_TRIS,"objects":MAX_OBJECTS,"materials":MAX_MATERIALS,
                "reply_bytes":QUERY_LIMIT,"texture_bytes":crate::resources::texture_limit(),"history_cache_bytes":crate::resources::history_limit(),"rpc_code_bytes":65536,"page_size":PAGE,"draft_pixels":1048576,
                "studio_default_triangles_per_mesh":20000});
            result["targets"] = json!({
                "glb":"Mesh, PBR, rigs and clips. Panels become snapshots. Use glb_check and fxreport glb for other effects.",
                "studio":"Separate parts and native effects. See studio_check and fxreport studio before import.",
                "frames":"Rendered PNGs, no editable geometry or rig.",
                "trace":"Offline still with approximate scattering. No interactive timeline."
            });
            result["compiled"] = json!({"sculpt":cfg!(feature="sculpt"),"reference":cfg!(feature="reference"),
                "gpu":cfg!(feature="gpu"),"embedded_art":cfg!(feature="embedded-art")});
            result["fallbacks"] = json!({
                "gpu":"CPU for missing or failed adapters. gpucheck backend=gpu requires hardware. draft simplifies shading and omits effects.",
                "reference":"If omitted, use trace for a single PNG without progressive passes, HDR or denoising.",
                "sculpt":"If omitted, use cage edits or dynpatch. Sculpt journals require a sculpt-enabled build.",
                "art":"With embedded_art off, Mossbell textures require the installed assets directory."
            });
            result["workers"] = Value::Array(
                ["precision", "interchange", "designflow", "evaluation"]
                    .map(worker)
                    .into(),
            );
        }
        [name] | [name, _] if name.len() <= 96 && name.is_ascii() => {
            let offset: usize = args
                .get(1)
                .copied()
                .unwrap_or("0")
                .parse()
                .map_err(|_| "expected a signature offset")?;
            let group = groups()
                .find(|g| g.id == *name)
                .or_else(|| groups().find(|g| g.commands().any(|line| matches(line, name))));
            result["available"] = json!(group.is_some());
            if let Some(g) = group {
                let signatures: Vec<_> = g
                    .commands()
                    .filter(|l| g.id == *name || matches(l, name))
                    .collect();
                if offset > signatures.len() {
                    return Err("signature offset exceeds total".into());
                }
                let end = (offset + PAGE).min(signatures.len());
                result["group"] = json!(g.id);
                result["signatures"] = json!(&signatures[offset..end]);
                result["total"] = json!(signatures.len());
                result["next"] = json!((end < signatures.len()).then_some(end));
                result["group_smoke"] = json!(g.smoke);
            } else {
                result["reason"] = json!(match *name {
                    "offline" | "reference" => "enable the reference feature or use trace",
                    s if s.starts_with("sculpt") => "enable the sculpt feature for layer editing",
                    "precision" | "interchange" | "designflow" | "evaluation" => {
                        result["worker"] = worker(name);
                        "CLI worker only, unavailable in a scene or MCP batch"
                    }
                    _ => "no registered command or group in this build",
                });
            }
        }
        _ => return Err("capabilities [group|command [offset]]".into()),
    }
    Ok(result.to_string())
}

/// Test build only. Record names after the whole batch has succeeded. The
/// catalog whitelist excludes arguments, object identifiers and free text.
#[cfg(feature = "command-audit")]
#[doc(hidden)]
pub fn observe_commands(code: &str) {
    use std::{
        collections::BTreeSet,
        sync::{Mutex, OnceLock},
    };
    static SEEN: OnceLock<Mutex<BTreeSet<&'static str>>> = OnceLock::new();
    static ENABLED: OnceLock<bool> = OnceLock::new();
    if !*ENABLED.get_or_init(|| std::env::var_os("JOLTCAD_COMMAND_AUDIT").is_some_and(|v| v == "1"))
    {
        return;
    }
    let mut seen = SEEN
        .get_or_init(|| Mutex::new(BTreeSet::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    for word in code
        .lines()
        .flat_map(|l| l.split("//").next().unwrap().split(';'))
        .filter_map(|s| s.split_whitespace().next())
    {
        if !seen.contains(word)
            && let Some(verb) = groups()
                .flat_map(Group::commands)
                .flat_map(|l| l.split_whitespace().next().unwrap().split('|'))
                .find(|&v| v == word)
        {
            seen.insert(verb);
            eprintln!("JOLT-COMMAND {verb}");
        }
    }
}

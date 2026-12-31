//! Surface-mounted hardware. Build a prototype in widths, print it once,
//! then place all copies with one pivot and one object per finish.
use super::*;
use crate::parse::{self, Options, mix32};
use glam::{Mat3, Vec2, vec2, vec3 as v};
use std::f32::consts::{PI, TAU};
use std::fmt::Write;

mod body;
mod bread;
mod carving;
mod clutter;
mod controls;
mod crag;
mod drape;
mod fire;
mod fittings;
mod gear;
mod hardware;
mod house;
mod ice;
mod iron;
mod lines;
mod machine;
mod mesh;
mod optics;
mod padding;
mod panels;
mod print;
mod props;
mod runs;
mod snap;
mod thread;
mod workshop;

use Slot::*;
use mesh::*;

#[derive(Clone, Copy, PartialEq)]
enum Slot {
    Main,
    Metal,
    Dark,
    Accent,
    Glass,
}
const SLOTS: [Slot; 5] = [Main, Metal, Dark, Accent, Glass];
const NAMES: [&str; 5] = ["main", "metal", "dark", "accent", "glass"];

macro_rules! signature {
    () => {
        "detail ID KIND at=x,y,z[/..] [w=m face=front|back|left|right|top|bottom|x,y,z turn=deg on=S seed=1 lod=low :main,metal,dark,accent] (row n=N between two points or corners=S inset=m. ends+=ends/vias, strap in order. free=1 skips snap. Flags 0|1 labels=A,B,.. Widths mm)"
    };
}
macro_rules! options {
    ("") => {
        ""
    };
    ($text:literal) => {
        concat!(" ", $text)
    };
}
macro_rules! catalogue {
    ($($kind:literal $mm:literal $options:tt),+ $(,)?) => {
        pub(super) const HELP: &str = concat!(
            signature!(),
            $("; ",$kind," ",stringify!($mm),options!($options)),+
        );
        const KINDS: &[(&str,f32,&str)] = &[$(($kind,$mm as f32 / 1000.,$options)),+];
    }
}
catalogue! {
    "screw" 12 "style=cross|slot|hex|dome angle recess finish=metal|dark",
    "bolt" 13 "style=hex|flange|socket angle nut finish=metal|main",
    "rivet" 9.5 "style=blind|solid|flush paint",
    "washer-stack" 16 "split nut angle finish=metal|dark",
    "knob" 28 "angle ribs=16|12|0 style=skirted|drum|chickenhead cap=metal|dark",
    "dial" 44 "angle steps=10|12|24 arc=270|360 style=bevel|flat labels",
    "button" 30 "style=flush|projecting|guarded|estop shape=round|square lit pressed",
    "keypad" 72 "h rows=2..6 cols=2..5 lit style=bezel|flush labels",
    "switch" 12 "state=up|mid|down style=bat|flat|paddle guard boot",
    "lever" 32 "h angle style=ball|tbar|paddle gate=slot|boot|bare",
    "handle" 120 "d style=round|flat|recessed grip flange",
    "t-handle" 120 "h open lock style=dish|surface",
    "latch" 28 "h open style=wire|blade|rubber padlock",
    "hinge" 60 "h knuckles=5|3|7 angle style=butt|strap|weld",
    "lock" 22 "style=pin|tubular|quarterturn escutcheon finish=metal|dark",
    "vent" 150 "h slats=3..12 angle dir=down|up frame=flange|flush",
    "grille" 160 "h style=slots|holes|mesh count shape=rect|round frame=bezel|flush",
    "fan" 120 "blades=7|5|9 guard=wire|stamped|none spin shape=square|round",
    "gauge" 68 "value=0..1 unit=BAR|PSI|TEMP mount=panel|bottom lit labels",
    "lamp" 146 "lit style=round|rect|beacon hood guard",
    "port" 20 "pins=4|3|7 flange=square|round cap style=gx16|bnc|usb",
    "cable" 12 "sag boots=both|start|none|eye style=smooth|ribbed|coiled color=dark|accent",
    "hose" 20 "sag elbow=0|45|90 armor style=rubber|braided",
    "clamp" 20 "style=saddle|pclip|twin liner bolts=hex|screw standoff",
    "buckle" 33 "style=siderelease|roller|cam strap open finish=dark|metal",
    "foot" 50 "h tilt style=pad|bumper|boltdown|bare|bird pad=dark|metal",
    "caster" 75 "swivel brake style=swivel|fixed|twin mount=plate|stem",
    "plug" 32 "style=nema|eu|uk|iec plugged angle=straight|90 color=dark|accent",
    "panel" 400 "h style=raised|inset|armor insert=none|louver|label",
    "hatch" 600 "h shape=rect|round handle=wheel|recessed window lit",
    "piston" 80 "ends",
    "spring" 90 "ends coils=3..12 shock cage",
    "strut" 100 "ends profile=round|square|I holes",
    "pipe" 60 "ends+ style=steel|copper-like valve",
    "chain" 32 "ends sag",
    "rope" 20 "ends+ sag style=rope|wire loops eyes",
    "ladder" 450 "ends spacing",
    "railing" 50 "ends h spacing",
    "wheel" 650 "center h style=car|truck|tractor|cart|scooter|wagon|roller",
    "track" 350 "centers r",
    "gear" 180 "teeth=8..40",
    "exhaust" 120 "h style=slant|flap",
    "propeller" 600 "blades=3|4|5 style=ship|air",
    "engine" 700 "style=v|inline",
    "thruster" 450 "lit",
    "antenna" 100 "style=whip|dish|array",
    "cannon" 180 "h",
    "grab" 80 "style=ring|eye|hook",
    "window" 1000 "h style=cottage|shop|arched|gothic|round lit shutters",
    "door" 1100 "h style=plank|panel|arched|shop window lit",
    "shingles" 3000 "h style=wood|slate|clay|thatch rows cols ridge edge",
    "stones" 900 "h style=quoin|arch|patch",
    "beam" 160 "ends",
    "chimney" 700 "h style=brick|stone pots=1..3",
    "awning" 2400 "d",
    "sign" 850 "style=board|shield|round",
    "lantern" 270 "style=wall|hanging|standing lit",
    "flowerbox" 900 "",
    "column" 650 "h style=doric|ionic|broken",
    "finial" 200 "style=spire|ball|cross|crocket",
    "fence" 120 "ends h style=picket|rail|iron",
    "stairs" 1200 "ends style=stone|wood steps",
    "ornament" 240 "style=rosette|scroll|crest|lionhead|border(ends)",
    "barrel" 600 "",
    "crate" 650 "",
    "sack" 420 "",
    "basket" 400 "",
    "pot" 300 "",
    "jar" 180 "",
    "bottle" 92 "",
    "candle" 70 "lit",
    "fire" 750 "style=hearth|campfire|torch|brazier|candle n logs",
    "logs" 800 "rows",
    "crag" 4000 "h d facets snow",
    "peak" 8000 "h d facets snow",
    "cliff" 4000 "h d facets snow",
    "icicles" 1200 "h count",
    "waterfall" 2000 "h d style=water|frozen",
    "bread" 390 "style=braid|loaf|baguette|croissant|bun|pretzel seeds",
    "shoe" 180 "profile=square|round",
    "eyebolt" 60 "",
    "books" 290 "style=stack|row",
    "produce" 420 "style=bread|apples|vegetables",
    "bucket" 330 "",
    "cushion" 460 "",
    "padding" 500 "style=tufted|channels|quilted|plain h d tufts piping",
    "scroll" 350 "",
    "skull" 155 "",
    "bone" 300 "",
    "eye" 25 "style=round|cat|goat|toon|robot|animal pupil=round|slit|bar lids=0..1 look=x,y mirror",
    "horn" 76 "style=curved|ram|antler|unicorn|bull mirror",
    "claw" 16 "",
    "claws" 82 "count=3..5",
    "hoof" 116 "",
    "paw" 92 "",
    "tooth" 11 "",
    "fangs" 68 "upper",
    "teeth" 72 "upper count=6..12",
    "beak" 64 "style=hook|duck|songbird open",
    "nose" 44 "style=dog|cat|human",
    "ear" 48 "style=pointed|round|human|long mirror",
    "hand" 100 "style=human|cartoon|robot|claw pose=open|fist|grip|point side=left|right",
    "fin" 240 "style=dorsal|fluke",
    "wing" 780 "style=feather|bat folded=0..1 mirror",
    "helmet" 245 "style=knight|viking|roman|space",
    "crown" 220 "",
    "hat" 430 "style=wizard|straw|top|cowboy|cap",
    "boot" 120 "style=leather|armor|sneaker",
    "gauntlet" 100 "pose side",
    "belt" 388 "pouch",
    "pouch" 146 "",
    "backpack" 380 "",
    "sword" 200 "style=long|short|katana|sabre",
    "axe" 200 "",
    "hammer" 200 "",
    "spear" 200 "",
    "staff" 200 "style=gem|gnarled",
    "bow" 200 "",
    "shield" 590 "style=round|kite|heater",
    "quiver" 150 "",
    "potion" 87 "",
    "scarf" 246 "",
    "pauldron" 235 "",
    "gem" 28 "style=round|emerald|heart|crystal",
    "key" 33 "",
    "coin" 32 "",
    "moss" 460 "h",
    "porthole" 420 "lit",
    "dome" 950 "h",
    "lens" 72 "h",
    "mirror" 300 "h",
    "clutter" 1200 "theme=garage|kitchen|study|lab|shop|tavern|kids|camp|office|medieval way=shelf|hang|strew h d fill",
    "drawer" 660 "theme h d",
    "shelf" 1100 "theme h d",
    "cabinet" 980 "theme h d",
    "box" 480 "theme h d",
    "carving" 300 "style=acanthus|scroll|rosette|sunburst|lyre|knot|glyph|dentil|egg h pediment",
    "tassel" 40 "style=tassel|fringe(ends) h cap",
    "cresting" 300 "ends style=fleur|spear|scroll|ring",
    "fleur" 110 "",
    "bracket" 280 "style=scroll|plain|gothic",
    "laces" 50 "ends",
    "tool" 320 "style=tongs|hammer|chisel|file|pliers|wrench|shears|saw|brush|scissors",
    "spool" 40 "",
    "bolt-of-cloth" 140 "",
    "sewing" 440 "",
    "strap" 46 "style=strap|belt|cable buckle stitch",
}
/// Who needs which parts of the catalogue: each entry counts from its kind on
/// to the next one.
const FOR: &[(&str, &str)] = &[
    ("screw", "machine vehicle prop weapon building room"),
    ("window", "building room land"),
    ("barrel", "prop building room land machine vehicle weapon"),
    ("skull", "animal person"),
    ("helmet", "person weapon"),
    ("gem", ""),
    ("moss", "machine vehicle prop weapon building room land"),
    ("clutter", "building room"),
    ("carving", "weapon building room prop machine"),
    ("spool", "room prop"),
    ("strap", ""),
];
/// The signature with the options of the parts that are wanted. The others
/// are named.
pub(super) fn written(wanted: impl Fn(&str) -> bool) -> String {
    let mut rows = HELP.split("; ");
    let mut out = rows.next().unwrap_or_default().to_owned();
    let mut away = vec![];
    let mut group = "";
    for row in rows {
        let kind = row.split(' ').next().unwrap_or_default();
        group = FOR.iter().find(|f| f.0 == kind).map_or(group, |f| f.1);
        if wanted(group) {
            out += "; ";
            out += row;
        } else {
            away.push(kind);
        }
    }
    if !away.is_empty() {
        out += &format!("; also, help KIND writes it out: {}", away.join(" "));
    }
    out
}
/// How one kind is written, for `help hand`.
pub(super) fn kind(name: &str) -> Option<String> {
    let (kind, size, options) = KINDS.iter().find(|k| k.0 == name)?;
    Some(format!(
        "detail ID {kind} at=x,y,z[/..] [w={size}] {options} (a finished part of w metres. Placing and colors: detail in the manual)"
    ))
}

pub(super) fn query(_: &Scene, fields: &[&str]) -> Res<Option<String>> {
    Ok((fields == ["detail", "kinds"]).then(|| HELP.to_owned()))
}

pub(super) fn edit(s: &mut Scene, fields: &[&str], _: &Path) -> Res<bool> {
    let ["detail", name, kind, rest @ ..] = fields else {
        return Err("use detail ID KIND at=x,y,z or detail kinds".into());
    };
    id(name)?;
    let &(_, default, keys) = KINDS
        .iter()
        .find(|k| k.0 == *kind)
        .ok_or_else(|| format!("unknown detail {kind:.32}, see detail kinds"))?;
    let mut palette = [""; 5];
    let mut args = rest;
    if let [options @ .., last] = rest
        && let Some(raw) = last.strip_prefix(':')
    {
        args = options;
        for (i, mat) in raw.split(',').enumerate() {
            if i >= 4 {
                return Err("use :main,metal,dark,accent".into());
            }
            if !mat.is_empty() {
                s.mat(mat)?;
            }
            palette[i] = mat;
        }
    }
    // A bare word is a flag: lit is lit=1.
    let (flags, args): (Vec<&str>, Vec<&str>) =
        (args.iter()).partition(|a| a.chars().all(|c| c.is_ascii_lowercase()));
    let mut o = Options::parse(&args, &[])?;
    o.0.extend(flags.into_iter().map(|f| (f, "1")));
    if o.get("w").is_none()
        && let Some(size) = ["size", "width"].iter().find_map(|k| o.take(k))
    {
        o.0.insert("w", size);
    }
    let low = match o.take("lod") {
        None => false,
        Some("low") => true,
        _ => return Err("use lod=low or omit lod".into()),
    };
    let foot = *kind == "foot" && matches!(o.get("style"), Some("bare" | "bird"));
    let default = if foot { 0.1 } else { default };
    let w = o.number("w", 0.0001, 10000.)?.unwrap_or(default);
    let seed = o.count("seed", 0, 1 << 30)?.unwrap_or(1) as u32;
    let copper = *kind == "pipe" && o.get("style") == Some("copper-like");
    let style = o.get("style").unwrap_or("");
    let span =
        matches!(*kind, "beam" | "fence" | "stairs") || (*kind == "ornament" && style == "border");
    let line = matches!(*kind, "cable" | "hose");
    let band =
        matches!(*kind, "carving" | "clutter") && o.get("at").is_some_and(|a| a.contains('/'));
    let fringe = *kind == "tassel" && style == "fringe";
    let run = fringe
        || matches!(*kind, "cresting" | "laces")
        || line
        || span
        || band
        || *kind == "strap"
        || runs::is_run(kind);
    let recipe = stuff(kind, style);
    let animal = *kind == "eye" && style == "animal";
    let upright = gear::upright(kind)
        || foot
        || matches!(
            *kind,
            "spool"
                | "bolt-of-cloth"
                | "sewing"
                | "paw"
                | "hoof"
                | "fire"
                | "logs"
                | "bread"
                | "crag"
                | "peak"
                | "cliff"
                | "icicles"
                | "waterfall"
                | "shoe"
                | "eyebolt"
        );
    let dir = if upright
        || matches!(*kind, "box" | "cabinet" | "drawer" | "shelf")
        || *kind == "clutter" && o.get("way") != Some("hang")
    {
        Some(Vec3::Z)
    } else {
        house::direction(kind, style)
    };
    if matches!(
        *kind,
        "tassel"
            | "laces"
            | "cresting"
            | "fleur"
            | "bracket"
            | "tool"
            | "carving"
            | "porthole"
            | "dome"
            | "lens"
            | "mirror"
            | "moss"
            | "clutter"
    ) && s.objects.is_empty()
        && o.get("on").is_none()
        && o.get("free").is_none()
    {
        o.0.insert("free", "1");
    }
    let places = snap::places(s, &mut o, w, run, kind, dir)?;
    let mirror = if matches!(*kind, "eye" | "horn" | "ear" | "wing") {
        let pair = matches!(&places.mounts[..], [a, b] if a.p.x * b.p.x < 0.
            && (a.p * v(-1., 1., 1.) - b.p).length() < 0.01 * w);
        flag(&mut o, "mirror", pair)?
    } else {
        false
    };
    let mut colors = None;
    let mut part = Part::new(low, w);
    let mut turn = if run {
        0.
    } else {
        o.number("turn", -3600., 3600.)?.unwrap_or(0.)
    };
    let varied = matches!(*kind, "screw" | "bolt" | "washer-stack");
    let random = varied && o.get("angle").is_none();
    if varied {
        turn += angle(&mut o, 0.)?
    }
    let rolls = matches!(*kind, "spool" | "bolt-of-cloth");
    // Wound rolls alternate finishes within a row. Their mounts are
    // already baked into the mesh, just like the ends of a run.
    let run = run || rolls;
    if rolls {
        colors = Some(workshop::rolls(
            &mut part,
            *kind == "bolt-of-cloth",
            &places,
            turn,
            seed,
        ));
    } else if matches!(*kind, "clutter" | "shelf" | "drawer" | "box" | "cabinet") {
        colors = Some(clutter::build(
            &mut part, kind, &mut o, &places, seed, band,
        )?);
    } else if *kind == "carving" {
        colors = Some(carving::build(&mut part, &mut o, &places, seed, band)?);
    } else if *kind == "strap" {
        colors = Some(drape::strap(&mut part, &mut o, &places, s, seed)?);
    } else if matches!(*kind, "tassel" | "laces") {
        colors = Some(thread::build(&mut part, kind, &mut o, &places, seed)?);
    } else if matches!(*kind, "cresting" | "fleur" | "bracket") {
        colors = Some(iron::build(&mut part, kind, &mut o, &places)?);
    } else if *kind == "tool" {
        colors = Some(workshop::tool(&mut part, &mut o)?);
    } else if *kind == "sewing" {
        colors = Some(workshop::sewing(&mut part));
    } else if span {
        colors = Some(house::span(&mut part, kind, &mut o, &places, seed)?);
    } else if line {
        lines::build(&mut part, kind, &mut o, &places)?;
    } else if run {
        runs::build(&mut part, kind, &mut o, &places, seed)?;
    } else {
        match *kind {
            "screw" | "bolt" | "rivet" | "washer-stack" | "lock" => {
                hardware::build(&mut part, kind, &mut o)?
            }
            "knob" | "dial" | "button" | "keypad" | "switch" | "lever" | "gauge" => {
                controls::build(&mut part, kind, &mut o)?
            }
            "lamp" | "port" | "vent" | "grille" | "fan" => panels::build(&mut part, kind, &mut o)?,
            "panel" | "hatch" | "wheel" | "gear" | "exhaust" | "propeller" | "engine"
            | "thruster" | "antenna" | "cannon" | "grab" => {
                machine::build(&mut part, kind, &mut o, seed)?
            }
            "moss" => colors = Some(drape::moss(&mut part, &mut o, seed)?),
            "porthole" | "dome" | "lens" | "mirror" => {
                colors = Some(optics::build(&mut part, kind, &mut o, seed)?)
            }
            "padding" => colors = Some(padding::build(&mut part, &mut o)?),
            "bread" => colors = Some(bread::build(&mut part, &mut o, seed)?),
            "fire" | "logs" => colors = Some(fire::build(&mut part, kind, &mut o, seed)?),
            "crag" | "peak" | "cliff" => colors = Some(crag::build(&mut part, kind, &mut o, seed)?),
            "icicles" | "waterfall" => colors = Some(ice::build(&mut part, kind, &mut o, seed)?),
            _ if props::standing(kind) => {
                colors = Some(props::build(&mut part, kind, &mut o, seed)?)
            }
            "window" | "door" | "shingles" | "stones" | "chimney" | "awning" | "sign"
            | "lantern" | "flowerbox" | "column" | "finial" | "ornament" => {
                colors = Some(house::build(&mut part, kind, &mut o, seed)?)
            }
            "eye" | "horn" | "claw" | "claws" | "hoof" | "paw" | "tooth" | "fangs" | "teeth"
            | "beak" | "nose" | "ear" | "hand" | "fin" | "wing" | "gauntlet" => {
                colors = Some(body::build(&mut part, kind, &mut o, seed)?)
            }
            _ if foot => colors = Some(body::build(&mut part, kind, &mut o, seed)?),
            _ if gear::upright(kind)
                || matches!(
                    *kind,
                    "shield" | "pouch" | "backpack" | "gem" | "coin" | "key"
                ) =>
            {
                colors = Some(gear::build(&mut part, kind, &mut o, seed)?)
            }
            _ => fittings::build(&mut part, kind, &mut o)?,
        }
    }
    o.finish().map_err(|e| {
        if keys.is_empty() {
            e
        } else {
            format!("{e}, {kind} takes {keys}")
        }
    })?;
    let count = if run { 1 } else { places.mounts.len() };
    let before = s.tris;
    let triangles: usize = part.meshes.iter().map(|m| m.indices.len() / 3).sum();
    if triangles * count > MAX_TRIS - before {
        return Err("scene exceeds 2M triangles, use fewer details or lod=low".into());
    }
    // On a painted surface a part takes the color right there.
    let brushed = ["coat_", "shader_", "etch_", "print_"];
    let host = match places.tone(w) {
        Some(color) if brushed.iter().any(|b| places.mat.starts_with(b)) => {
            let [r, g, b] = atlas::srgb(color);
            let name = format!("enamel_{r:02x}{g:02x}{b:02x}");
            Arc::make_mut(&mut s.materials)
                .entry(name.clone())
                .or_insert_with(|| Material {
                    name: Some(Arc::from(name.as_str())),
                    color: color.into(),
                    ..Default::default()
                });
            name
        }
        _ => places.mat.clone(),
    };
    // Rock has its stone first and its snow second, whatever the slots say.
    let shades: [String; 2];
    if matches!(*kind, "crag" | "peak" | "cliff") && !palette[0].is_empty() && palette[2].is_empty()
    {
        if palette[3].is_empty() {
            palette[3] = palette[1];
            palette[1] = "";
        }
        shades = [("light", 1.45), ("dark", 0.55)].map(|(name, k)| {
            let of = &s.materials[palette[0]];
            if of.textures().next().is_some() {
                return palette[0].to_owned();
            }
            let key = format!("{:.50}_{name}", palette[0]);
            let mut m = of.clone();
            m.color = m.color.map(|c| (c * k).min(0.9));
            m.name = Some(Arc::from(key.as_str()));
            Arc::make_mut(&mut s.materials)
                .entry(key.clone())
                .or_insert(m);
            key
        });
        if palette[1].is_empty() {
            palette[1] = &shades[0];
        }
        palette[2] = &shades[1];
    }
    let mut mats: [String; 5] = Default::default();
    for slot in SLOTS {
        let i = slot as usize;
        let mesh = &mut part.meshes[i];
        if mesh.indices.is_empty() {
            continue;
        }
        mats[i] = if *kind == "bread" && slot == Main && palette[i].is_empty() {
            bread::baked(s)
        } else if matches!(*kind, "fire" | "candle") && slot == Accent && palette[i].is_empty() {
            fire::heat(s)?
        } else if *kind == "mirror" && slot == Glass {
            optics::mirror(s)
        } else if slot == Glass && clutter::storage(kind) {
            props::finish(s, ["EADAB1"; 4], Main, &[""; 5], "default", false)?
        } else if slot == Glass
            && matches!(
                *kind,
                "window"
                    | "porthole"
                    | "door"
                    | "hatch"
                    | "lamp"
                    | "lantern"
                    | "dome"
                    | "jar"
                    | "lens"
                    | "gauge"
                    | "potion"
            )
        {
            optics::glass(s, kind, part.light)
        } else if animal && slot == Accent {
            let given = s.materials.get(palette[i]).map(|m| Vec3::from(m.color));
            let own = colors.map(|c| parse::hex_linear(c[3]).map(Vec3::from));
            let color = given.or(own.transpose()?).unwrap_or(Vec3::ONE);
            props::iris(s, color)
        } else if animal && slot == Main && palette[i].is_empty() && places.attached() {
            places.mat.clone()
        } else if *kind == "eye" && slot == Glass {
            let clear = animal && palette[i].is_empty();
            if clear {
                props::cornea(s)
            } else {
                material(s, Glass, "", &places.mat, false, false)?
            }
        } else if let Some(colors) = colors {
            props::finish(s, colors, slot, &palette, &host, part.light)?
        } else {
            material(s, slot, palette[i], &host, part.light, copper)?
        };
        *mesh = surface::shade(
            mesh,
            match *kind {
                _ if colors.is_some() && s.style == Some(style::Style::LowPoly) => 0.,
                "bread" => 85.,
                "dome" | "mirror" | "lens" | "jar" if slot == Glass => 72.,
                "moss" | "carving" => 67.,
                "waterfall" | "icicles" => 73.,
                "crag" | "peak" | "cliff" => 26.,
                "fire" | "candle" if slot == Accent => 70.,
                "gem" if slot == Main => 0.,
                "eye" | "ear" | "paw" | "hoof" | "beak" | "nose" | "hand" | "gauntlet" => 68.,
                _ if foot => 68.,
                "knob" | "dial" | "panel" | "hatch" => 32.,
                "rope" | "chain" | "spring" | "bracket" | "cresting" | "laces" => 78.,
                "boot" if matches!(style, "" | "leather") => 76.,
                "pouch" | "tassel" | "sewing" => 68.,
                "bolt" | "washer-stack" => 26.,
                _ => 52.,
            },
        )?;
    }
    if let Some(art) = part.art {
        print::apply(s, &mut part.meshes, &mut mats, art)?;
    }
    let origin = places.mounts[0].p;
    let rotations: Vec<_> = places
        .mounts
        .iter()
        .take(count)
        .enumerate()
        .map(|(j, m)| {
            let a = if random {
                mix32(seed.wrapping_add(j as u32)) as f32 / u32::MAX as f32 * 90.
            } else {
                0.
            };
            if run {
                Mat3::IDENTITY
            } else {
                let mut frame = m.frame;
                if mirror && (count == 1 || j % 2 == 1) {
                    frame.x_axis = -frame.x_axis;
                }
                frame * Mat3::from_rotation_z((turn + a).to_radians())
            }
        })
        .collect();
    let grain = match *kind {
        "beam" => places.mounts[1].p - places.mounts[0].p,
        "fence" => Vec3::Z,
        "stairs" => (places.mounts[1].p - places.mounts[0].p).cross(Vec3::Z),
        "barrel" | "bucket" | "basket" | "crate" => rotations[0].z_axis,
        "flowerbox" | "sign" => rotations[0].x_axis,
        _ => rotations[0].y_axis,
    };
    let upright = Quat::from_rotation_arc(grain.normalize_or(Vec3::Z), Vec3::Z);
    for (i, src) in part.meshes.into_iter().enumerate() {
        if src.indices.is_empty() {
            continue;
        }
        let mut mesh = Mesh::default();
        let mut skin = vec![];
        for (m, &rot) in places.mounts.iter().zip(&rotations) {
            let base = mesh.positions.len() as u32;
            for &pos in &src.positions {
                let offset = rot * Vec3::from(pos) * w;
                let mut p = (m.p - origin) + offset;
                if *kind == "moss" {
                    p += places.drape(m, offset, w);
                } else if animal {
                    let (projection, normal) = places.skin(m, offset, w);
                    p += projection;
                    if i == Main as usize {
                        skin.push((normal, ((0.052 - pos[2]) / 0.03).clamp(0., 1.)));
                    }
                } else if !run && pos[2].abs() < 1e-6 {
                    p += places.seat(m, offset, w);
                }
                mesh.positions.push(p.into());
            }
            mesh.normals.extend(
                src.normals
                    .iter()
                    .map(|&n| (rot * Vec3::from(n)).to_array()),
            );
            mesh.uvs.extend_from_slice(&src.uvs);
            if rot.determinant() < 0. {
                for &[a, b, c] in src.indices.as_chunks::<3>().0 {
                    mesh.indices.extend([base + a, base + c, base + b]);
                }
            } else {
                mesh.indices.extend(src.indices.iter().map(|k| base + k));
            }
        }
        if (animal || *kind == "moss") && places.attached() {
            // Preserve vertex order across mirrored copies. Shading reads
            // the reversed winding and emits one normal per index.
            let shaded = surface::shade(
                &mesh,
                if s.style == Some(style::Style::LowPoly) {
                    0.
                } else {
                    68.
                },
            )?;
            for (&index, n) in mesh.indices.iter().zip(shaded.normals) {
                let j = index as usize;
                let mut normal = Vec3::from(n);
                if let Some(&(host, weight)) = skin.get(j)
                    && normal.dot(host) > 0.55
                {
                    normal = normal.lerp(host, weight).normalize();
                }
                mesh.normals[j] = normal.into();
            }
        }
        if surface::audit(&mesh) != [0; 3] {
            return Err(format!(
                "{kind} has coincident edges or collapsed faces in {}, separate the points or increase w",
                NAMES[i]
            ));
        }
        let dressed = s.materials[&mats[i]].texture.is_some() && mats[i] == places.mat;
        if animal && i == Main as usize && dressed && places.attached() {
            places.wear(&mut mesh, origin);
        }
        let id = format!("{name}.{}", NAMES[i]);
        s.insert(&id, object(mesh, mats[i].clone(), origin))?;
        let plain = recipe.is_empty()
            || i == Glass as usize
            || i == Accent as usize && part.light
            || i != Main as usize && matches!(*kind, "flowerbox" | "ornament" | "cushion")
            || s.materials[&mats[i]].metallic > 0.5;
        intake::fit(
            s,
            &id,
            (!plain).then_some(intake::Stuff { recipe, upright }),
        );
    }
    s.texture_budget()?;
    let count = if rolls { places.mounts.len() } else { count };
    say(format!(
        "{name} {count} {kind}, {} triangles",
        s.tris - before
    ));
    Ok(true)
}

/// The surface a coat works into a part of the kit.
fn stuff(kind: &str, style: &str) -> &'static str {
    match (kind, style) {
        ("fence", "iron") => "",
        ("window" | "door" | "beam" | "sign" | "fence" | "flowerbox", _)
        | ("crate" | "barrel" | "bucket" | "basket", _)
        | ("stairs", "wood") => "oak",
        ("shingles", "clay") => "concrete",
        ("shingles", "slate") => "rock",
        ("shingles", _) => "oak",
        ("stones" | "chimney" | "column" | "finial" | "ornament" | "stairs" | "pot", _) => {
            "concrete"
        }
        ("staff" | "bow", _) => "oak",
        ("boot", "sneaker" | "armor") => "",
        ("strap" | "boot" | "belt" | "pouch" | "backpack" | "quiver" | "padding", _)
        | ("hat", "cowboy") => "leather",
        ("hat", "straw") => "",
        ("tassel" | "bolt-of-cloth" | "awning" | "sack" | "cushion" | "hat" | "scarf", _) => {
            "fabric"
        }
        _ => "",
    }
}

fn object(mesh: Mesh, mat: String, position: Vec3) -> Object {
    Object {
        mesh: Arc::new(mesh),
        mat,
        position,
        rotation: Quat::IDENTITY,
        scale: Vec3::ONE,
        sockets: Default::default(),
    }
}
fn material(
    s: &mut Scene,
    slot: Slot,
    given: &str,
    host: &str,
    light: bool,
    copper: bool,
) -> Res<String> {
    if !given.is_empty() && !(slot == Accent && light) {
        return Ok(given.into());
    }
    let (name, mut m) = if slot == Main {
        let host_mat = &s.materials[host];
        if host_mat.textures().next().is_none() {
            return Ok(host.into());
        }
        let mut color = Vec3::from(host_mat.color);
        if let Some(t) = &host_mat.texture {
            let sum = t
                .rgb
                .as_chunks::<3>()
                .0
                .iter()
                .map(|p| {
                    let rgb = p.map(crate::media::srgb_to_linear_u8);
                    Vec3::from(rgb).as_dvec3()
                })
                .sum::<glam::DVec3>();
            color *= (sum / (t.width * t.height) as f64).as_vec3();
        }
        let [r, g, b] = atlas::srgb(color);
        (
            format!("enamel_{r:02x}{g:02x}{b:02x}"),
            Material {
                color: color.into(),
                ..Default::default()
            },
        )
    } else {
        let (name, hex, metal, rough) = match slot {
            Metal => ("brightSteel", "C7CFD5", 0.84, 0.26),
            Dark => ("rubber", "242831", 0., 0.53),
            Accent if copper => ("copper", "C9794E", 0.88, 0.32),
            Accent => ("amber", "FF862D", 0.08, 0.26),
            Glass => ("clearGlass", "F8FCFF", 0., 0.08),
            _ => unreachable!(),
        };
        (
            name.to_owned(),
            Material {
                color: parse::hex_linear(hex)?,
                metallic: metal,
                roughness: rough,
                ..Default::default()
            },
        )
    };
    let name = if slot == Accent && light {
        let base = if given.is_empty() { &name } else { given };
        if let Some(mat) = s.materials.get(base) {
            m = mat.clone()
        }
        let f = Arc::make_mut(m.finish.get_or_insert_with(Default::default));
        f.emission = m.color;
        f.strength = 2.;
        format!("lit_{base:.60}")
    } else {
        name
    };
    if slot == Glass {
        m.finish = Some(Arc::new(crate::Finish {
            transmission: 0.96,
            ior: 1.48,
            thickness: 0.002,
            ..Default::default()
        }));
    }
    m.name = Some(Arc::from(name.as_str()));
    Arc::make_mut(&mut s.materials)
        .entry(name.clone())
        .or_insert(m);
    Ok(name)
}

fn choice<'a>(o: &mut Options<'a>, key: &str, list: &'static str) -> Res<&'a str> {
    let mut values = list.split('|');
    let value = o.take(key).unwrap_or_else(|| values.next().unwrap());
    if list.split('|').any(|s| s == value) {
        Ok(value)
    } else {
        Err(format!("use {key}={list}"))
    }
}
fn flag(o: &mut Options, key: &str, default: bool) -> Res<bool> {
    Ok(o.toggle(key)?.unwrap_or(default))
}
fn angle(o: &mut Options, default: f32) -> Res<f32> {
    Ok(o.number("angle", -3600., 3600.)?.unwrap_or(default))
}

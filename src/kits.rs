//! Procedural architecture lowered to native scene edits. No special runtime objects.
//! A kit reuses meshes only inside its own namespace and never addresses wildcards.
mod hall;
use std::{
    collections::{BTreeSet, HashMap},
    fmt::{self, Write},
};

pub(crate) const MAP_GUIDE: &str = r#"OUTDOOR MAP: terrain size=100..250 with path= and pond= (a ground this large is laid out in tiles, sharp at the feet of a player), one building of each kind, scatter ID.*,.. homes on=LAND along=WAY count=N lines the road, a landmark with building/kit and settle, then trees and rocks with scatter and gap=, plant shore=on at the water. scatter keeps off water, road, houses and each other by itself. Leave a square of open ground where players meet and close the rim with cliffs. 200 m = 714 studs = 45 s of walking.
Look from a player: camera at 1.5 m, then one from the air. ship NAME engine=roblox stores every house, tree and rock once and writes a .rbxmx that places all copies with collision, an invisible spawn, edge walls, water, lamps and doors that open.
INDOOR KIT: Link bays. Keep props off the playable route. Light one landmark against dark recesses.
kit ID hall [bays=3] [wear=0|1|2] [theme=plain|play] [lights=on|off] + kit options. 6m wide, 1..8 bays of 2.4m along +Y. play adds Mossbell station and 2.4m of platform.
kit lobby hall theme=play wear=2;lighting studio 19
preview={"eye":[0,-3.45,1.5],"target":[0,2,1.9],"fov":55}. Clean a bay with delete lobby.b0.left.wear.*"#;

pub const HELP: &str = "kit ID tower|portal|bridge|plaque|door|clock|hall [at=x,y,z] [yaw=degrees] [scale=1] [palette=dawn|jade|dusk] [accent=RRGGBB] [tiers=N|radius=R|spans=N|bays=N]
hall bays=3 (1..8) wear=0|1|2 theme=plain|play lights=on|off. See help map. Play includes Mossbell textures and a platform at +Y.
tower tiers=2 (1..4). Base center, radius 2.5. First floor at .6, each tier 2.4 high.
portal radius=1.5 (1..5). Ground center, faces -Y. Opening width 2R, spring at 2, apex at 2+R.
bridge spans=2 (1..6). Deck center, runs along X. Deck length 5 per span, width 2.6. Piers project .525 beyond each end and descend 2.4.
plaque has editable ID.title and ID.subtitle, clock hands use hour=1..12, door includes closer, hinges and lever.
Local meters. Scale .05..100 then yaw around Z then translate. Defaults at=0,0,0 yaw=0 palette=dawn.
Use a fresh ID up to 32 characters. List parts with list ID. Linked parts share geometry.
Materials are ID.stone, ID.shadow, ID.roof, ID.metal, ID.accent.
kit west tower tiers=3 palette=jade; kit east tower at=9.1,0,0; kit way bridge spans=1 at=4.55,0,.62";

const TOWER_BASE: &str = "\
foot|shadow|0.09|cylinder 2.5 .18 48
step|stone|0.27|cylinder 2.38 .18 48
tread|roof|0.48|cylinder 2.26 .24 48
rim|metal|0.51|torus 2.25 .038 48 6
dial|metal|0.6|torus 1.44 .033 48 6";

const TOWER_CORE: &str = "\
slab|shadow|2.13|lathe 32 2.13,0 2.31,.13 2.31,.27
lip|metal|2.31|cylinder 2.33 .07 32
bearing|metal|0|lathe 12 .53,0 .53,.12 .34,.18 .19,.45 .34,.52
sun|accent|1.14|sphere .47 18 12";

const TOWER_BAY: &str = "\
base|shadow|0|lathe 8 .24,0 .24,.15 .16,.23
shaft|stone|0.22|lathe 12 .15,0 .11,1.1 .13,1.28
band|metal|0.29|cylinder .17 .09 12
capital|metal|1.42|lathe 8 .15,0 .23,.12 .23,.19";

const TOWER_TOP: &str = "\
cornice|roof|0|lathe 48 2.39,0 2.39,.08 2.12,.26 2.12,.36
drum|metal|0|lathe 48 2.13,.25 2.15,.33 2.15,.45
dome|roof|0|lathe 48 2.13,.44 2.06,.8 1.88,1.14 1.56,1.48 1.08,1.78 .44,2 .2,2.14
spire|metal|0|lathe 12 .41,2 .41,2.12 .22,2.24 .15,2.62 0,3.39";

const TOWER_ARCH: &str = "stone|extrude .28 -.745,0 -.57,0 -.48,.18 -.3,.32 0,.45 .3,.32 .48,.18 .57,0 .745,0 .745,.54 -.745,.54";
const TOWER_RIB: &str =
    "metal|tube .032 6 2.13,0,.44 2.06,0,.8 1.88,0,1.14 1.56,0,1.48 1.08,0,1.78 .44,0,2";

const PORTAL_POST: &str = "\
plinth|shadow|0.47,0,0.12|box .94 1.21 .24 .04 1
step|stone|0.43,0,0.24|taper 0,.86,1.1 .15,.62,.79
pillar|roof|0.28,0,1.11|box .54 .75 1.45 .044 1
band|metal|0.315,0,0.43|box .63 .88 .09 .02 1
cap|stone|0.405,0,1.915|box .81 1 .17 .036 1
sill|metal|0.34,0,1.79|box .68 .9 .08 .02 1
flute0|metal|0.28,-0.39,1.11|cylinder .085 1.3 8
flute1|metal|0.28,0.39,1.11|cylinder .085 1.3 8";

const PORTAL_CROWN: &str = "\
crown|metal|0,0,0.49^0,45,0|box .68 .88 .68 .024 1
jewel|accent|0,0,0.49^0,45,0|box .45 .94 .45 .024 1";

const BRIDGE_PIER: &str = "\
foot|shadow|-2.255|box 1.05 2.9 .29 .05 1
step|stone|-2.11|taper 0,.97,2.8 .24,.7,2.48
waist|metal|-1.84|box .75 2.54 .12 .02 1
support|shadow|-1.78|taper 0,.64,2.43 1.3,.54,2.35
cap|stone|-0.55|box .83 2.66 .18 .036 1";

const BRIDGE_LANTERN: &str = "\
base|shadow|0.085|box .4 .4 .17 .035 1
post|stone|0.17|taper 0,.26,.26 .62,.22,.22
lid|metal|0.83|box .34 .34 .11 .02 1
lamp|accent|0.88|lathe 8 .1,0 .17,.1 .115,.33
cap|roof|1.28|cone .2 .045 .14 8
tip|metal|1.36|sphere .056 8 5";

const BRIDGE_DECK: &str = "\
deck|stone|-0.09|box 5 2.6 .18
rim|metal|-0.22|box 5 2.69 .08
beam|roof|-0.37|box 5 2.48 .22";

const BRIDGE_ARCH: &str = "stone|extrude .35 -2.32,-1.78 -2.1,-1.78 -1.9,-1.42 -1.55,-1.09 -1.1,-.85 -.59,-.69 0,-.63 .59,-.69 1.1,-.85 1.55,-1.09 1.9,-1.42 2.1,-1.78 2.32,-1.78 2.32,-.47 -2.32,-.47";

const PLAQUE_PARTS: &str = "\
plate|stone|0,0,0^90,0,0|extrude .012 -.32,-.15 .32,-.15 .32,.15 .13,.15 .112,.205 .065,.245 0,.255 -.065,.245 -.112,.205 -.13,.15 -.32,.15
title|shadow|0,-0.008,0.055^90,0,0|text .49 .073 .004 EMPLOYEES
subtitle|shadow|0,-0.008,-0.054^90,0,0|text .49 .073 .004 ONLY
badge|roof|0,-0.0075,0.162^90,0,0|cylinder .071 .003 48
bolt0|metal|-0.291,-0.008,-0.12^90,0,0|cylinder .011 .005 12
bolt1|metal|0.291,-0.008,-0.12^90,0,0|cylinder .011 .005 12
bolt2|metal|-0.291,-0.008,0.12^90,0,0|cylinder .011 .005 12
bolt3|metal|0.291,-0.008,0.12^90,0,0|cylinder .011 .005 12";

const DOOR_PARTS: &str = "\
slab|roof|0,0,1.05|box 1 .055 2.1 .003
kick|metal|0,-0.03,0.16|box .965 .006 .28 .001
left|shadow|-0.538,0,1.055|box .065 .14 2.11 .005
right|shadow|0.538,0,1.055|box .065 .14 2.11 .005
top|shadow|0,0,2.1425|box 1.141 .14 .065 .005
closer|metal|-0.29,-0.06,2.03|box .22 .06 .054 .006
arm|shadow|0,0,0|tube .007 12 -.29,-.06,2.03 -.29,-.06,2.08 -.15,-.14,2.08 -.06,-.07,2.14
handle|metal|0,0,0|tube .013 16 .43,-.027,1 .43,-.1,1 .29,-.1,1";

pub fn expand(args: &[&str]) -> Result<String, String> {
    let [name, kind, opts @ ..] = args else {
        return Err(HELP.lines().next().unwrap().to_string());
    };
    crate::scene::id(name)?;
    if name.len() > 32 {
        return Err("kit ID exceeds 32 characters".into());
    }
    let (key, default, max) = match *kind {
        "tower" => ("tiers", 2., 4.),
        "portal" => ("radius", 1.5, 5.),
        "bridge" => ("spans", 2., 6.),
        "hall" => ("bays", 3., 8.),
        "plaque" | "door" => ("detail", 1., 1.),
        "clock" => ("hour", 10., 12.),
        _ => {
            return Err(
                "expected kit type tower, portal, bridge, plaque, door, clock or hall".into(),
            );
        }
    };
    let (mut size, mut at, mut yaw, mut scale) = (default, [0.; 3], 0., 1.);
    let (mut palette, mut accent, mut wear, mut play, mut lights) = ("dawn", None, 0, false, true);
    let mut seen = BTreeSet::new();
    for opt in opts {
        let (k, v) = opt.split_once('=').ok_or("kit expects key=value")?;
        if !seen.insert(k) {
            return Err(format!("duplicate kit option {k:.32}"));
        }
        match k {
            "at" => {
                let mut coords = v.split(',');
                for x in &mut at {
                    *x = number(k, coords.next().ok_or("expected at=x,y,z")?, -1e6, 1e6)?;
                }
                if coords.next().is_some() {
                    return Err("expected at=x,y,z".into());
                }
            }
            "yaw" => yaw = number(k, v, -1e6, 1e6)? % 360.,
            "scale" => scale = number(k, v, 0.05, 100.)?,
            "palette" => palette = v,
            "accent" if v.len() == 6 && v.bytes().all(|b| b.is_ascii_hexdigit()) => {
                accent = Some(v)
            }
            "accent" => return Err("expected accent=RRGGBB".into()),
            "wear" if *kind == "hall" => {
                wear = match v {
                    "0" => 0,
                    "1" => 1,
                    "2" => 2,
                    _ => return Err("expected wear=0|1|2".into()),
                }
            }
            "theme" if *kind == "hall" => {
                play = match v {
                    "plain" => false,
                    "play" => true,
                    _ => return Err("expected theme=plain|play".into()),
                }
            }
            "lights" if *kind == "hall" => {
                lights = match v {
                    "on" => true,
                    "off" => false,
                    _ => return Err("expected lights=on|off".into()),
                }
            }
            _ if k == key => {
                size = number(k, v, 1., max)?;
                if key != "radius" && size.fract() != 0. {
                    return Err(format!("expected integer {key}"));
                }
            }
            _ if *kind == "hall" => {
                return Err(format!("unknown hall option {k:.32}, use help map"));
            }
            _ => {
                return Err(format!(
                    "unknown {kind} option {k:.32}, use {key}, at, yaw, scale, palette or accent"
                ));
            }
        }
    }
    let [stone, shadow, roof, metal, jewel] = match palette {
        "dawn" => ["FFE2BB", "452939", "AD3935", "EBA553", "FFF493"],
        "jade" => ["FFEFD7", "192B3A", "14756A", "E6A352", "6FFFE3"],
        "dusk" => ["D8D6F5", "221F43", "4C468C", "DC9455", "FF7293"],
        _ => return Err("expected palette=dawn|jade|dusk".into()),
    };
    let cap = match *kind {
        "hall" if play => 32_768 + size as usize * 15_000,
        "hall" | "tower" => 4_096 + size as usize * 4_500,
        "bridge" => 3_072 + size as usize * 3_200,
        "portal" => 8_192,
        _ => 2_048,
    };
    let mut kit = Kit {
        name,
        at,
        yaw,
        scale,
        commands: String::with_capacity(cap),
        meshes: HashMap::new(),
        key_buf: String::with_capacity(96),
    };
    for (id, rgb, pbr) in [
        ("stone", stone, "0 .65"),
        ("shadow", shadow, ".12 .48"),
        ("roof", roof, ".19 .34"),
        ("metal", metal, ".62 .28"),
        ("accent", accent.unwrap_or(jewel), "0 .28"),
    ] {
        kit.push(format_args!("mat {name}.{id} {rgb} {pbr}"));
    }
    match *kind {
        "plaque" => kit.group("").table([0.; 3], [1.; 3], PLAQUE_PARTS),
        "clock" => kit.clock(size),
        "door" => {
            let mut g = kit.group("");
            g.table([0.; 3], [1.; 3], DOOR_PARTS);
            for i in 0..3 {
                let p = [-0.502, -0.036, 0.2 + 0.85 * i as f32];
                g.put(&format!("pin{i}"), "metal|cylinder .013 .11 16", p);
            }
        }
        "hall" => kit.hall(size as usize, wear, play, lights, accent.unwrap_or(jewel)),
        "tower" => kit.tower(size as usize),
        "portal" => kit.portal(size),
        "bridge" => kit.bridge(size as usize),
        _ => unreachable!(),
    }
    Ok(kit.commands)
}

fn number(key: &str, value: &str, min: f32, max: f32) -> Result<f32, String> {
    value
        .parse::<f32>()
        .ok()
        .filter(|v| (min..=max).contains(v))
        .ok_or_else(|| format!("expected {key} in {min}..{max}"))
}

fn parse_vec(s: &str) -> [f32; 3] {
    let mut it = s.split(',').map(|n| n.parse::<f32>().unwrap());
    let a = it.next().unwrap();
    match (it.next(), it.next()) {
        (Some(b), Some(c)) => [a, b, c],
        _ => [0., 0., a],
    }
}

pub(super) fn arch_extrude(
    depth: f32,
    steps: usize,
    first: (f32, f32),
    second: (f32, f32),
    prec: usize,
    use_deg: bool,
) -> String {
    let mut shape = String::with_capacity(16 + (steps + 1) * 40);
    write!(&mut shape, "extrude {depth}").unwrap();
    let mut ring = |(rx, rz): (f32, f32), rev: bool| {
        for k in 0..=steps {
            let i = if rev { steps - k } else { k };
            let a = if use_deg {
                (180. * i as f32 / steps as f32).to_radians()
            } else {
                std::f32::consts::PI * i as f32 / steps as f32
            };
            let (s, c) = a.sin_cos();
            write!(&mut shape, " {:.prec$},{:.prec$}", rx * c, rz * s).unwrap();
        }
    };
    ring(first, false);
    ring(second, true);
    shape
}

struct Kit<'a> {
    name: &'a str,
    at: [f32; 3],
    yaw: f32,
    scale: f32,
    commands: String,
    meshes: HashMap<String, String>,
    key_buf: String,
}

pub(super) struct Group<'a, 'b> {
    kit: &'a mut Kit<'b>,
    prefix: &'a str,
}

impl Group<'_, '_> {
    pub(super) fn put(&mut self, id: &str, spec: &str, pos: [f32; 3]) {
        self.rot(id, spec, pos, [0.; 3]);
    }
    pub(super) fn rot(&mut self, id: &str, spec: &str, pos: [f32; 3], rot: [f32; 3]) {
        let (mat, shape) = spec.split_once('|').unwrap();
        self.kit.emit(self.prefix, id, shape, mat, pos, rot);
    }
    pub(super) fn put_s(&mut self, id: &str, mat: &str, shape: &str, pos: [f32; 3]) {
        self.kit.emit(self.prefix, id, shape, mat, pos, [0.; 3]);
    }
    pub(super) fn rot_s(&mut self, id: &str, mat: &str, shape: &str, pos: [f32; 3], rot: [f32; 3]) {
        self.kit.emit(self.prefix, id, shape, mat, pos, rot);
    }
    pub(super) fn table(&mut self, origin: [f32; 3], scale: [f32; 3], table: &str) {
        self.rtable(origin, scale, [0.; 3], table);
    }
    pub(super) fn rtable(&mut self, o: [f32; 3], s: [f32; 3], default_rot: [f32; 3], table: &str) {
        for line in table.lines() {
            let mut c = line.splitn(4, '|');
            let (id, mat) = (c.next().unwrap(), c.next().unwrap());
            let pr = c.next().unwrap();
            let (p_str, rot) = match pr.split_once('^') {
                Some((ps, rs)) => (ps, parse_vec(rs)),
                None => (pr, default_rot),
            };
            let p = parse_vec(p_str);
            let shape = c.next().unwrap();
            let pos = [o[0] + s[0] * p[0], o[1] + s[1] * p[1], o[2] + s[2] * p[2]];
            self.kit.emit(self.prefix, id, shape, mat, pos, rot);
        }
    }
}

fn radial(degrees: f32, radius: f32, z: f32) -> [f32; 3] {
    let (s, c) = degrees.to_radians().sin_cos();
    [radius * c, radius * s, z]
}

impl<'b> Kit<'b> {
    fn group<'a>(&'a mut self, prefix: &'a str) -> Group<'a, 'b> {
        Group { kit: self, prefix }
    }
    fn push(&mut self, args: fmt::Arguments<'_>) {
        if !self.commands.is_empty() {
            self.commands.push(';');
        }
        self.commands.write_fmt(args).unwrap();
    }
    fn mat(&mut self, id: &str, finish: &str) {
        let name = self.name;
        self.push(format_args!("mat {name}.{id} {finish}"));
    }
    fn world(&self, [x, y, z]: [f32; 3]) -> [f32; 3] {
        let (s, c) = self.yaw.to_radians().sin_cos();
        let k = self.scale;
        let [a, b, h] = self.at;
        [a + k * (x * c - y * s), b + k * (x * s + y * c), h + k * z]
    }
    fn emit(&mut self, pfx: &str, id: &str, shape: &str, mat: &str, pos: [f32; 3], r: [f32; 3]) {
        let name = self.name;
        let dot = if pfx.is_empty() { "" } else { "." };
        let [x, y, z] = self.world(pos);
        let [rx, ry, rz] = [r[0], r[1], r[2] + self.yaw];
        if !self.commands.is_empty() {
            self.commands.push(';');
        }
        self.key_buf.clear();
        self.key_buf.push_str(mat);
        self.key_buf.push(' ');
        self.key_buf.push_str(shape);
        // Window panes share an image but sample different areas of it.
        if mat != "valley"
            && let Some(src) = self.meshes.get(&self.key_buf)
        {
            write!(
                &mut self.commands,
                "link {src} {name}.{pfx}{dot}{id} @{x},{y},{z} ^{rx},{ry},{rz} :{name}.{mat}"
            )
            .unwrap();
        } else {
            let (op, args) = shape.split_once(' ').unwrap();
            write!(
                &mut self.commands,
                "{op} {name}.{pfx}{dot}{id} {args} @{x},{y},{z} ^{rx},{ry},{rz} :{name}.{mat}"
            )
            .unwrap();
            let dest = format!("{name}.{pfx}{dot}{id}");
            if shape.starts_with("box ") && matches!(mat, "sign" | "poster" | "ticket" | "carpet") {
                // A sharp box uses a 3 × 2 atlas. Map one illustration onto
                // each face before linking subsequent bays to the source.
                write!(&mut self.commands, ";uv {dest} 3 2").unwrap();
            }
            if self.scale != 1. {
                let k = self.scale;
                write!(&mut self.commands, ";scale {dest} {k} {k} {k}").unwrap();
            }
            self.meshes.insert(self.key_buf.clone(), dest);
        }
    }

    fn clock_face(&mut self, pfx: &str, cfg: ClockCfg<'_>) {
        let mut g = self.group(pfx);
        for j in 0..12 {
            let deg = j as f32 * 30.;
            let (s, c) = deg.to_radians().sin_cos();
            let spec = if j % 3 == 0 { cfg.major } else { cfg.minor };
            let p = [cfg.cx + s * cfg.tr, cfg.ty, cfg.cz + c * cfg.tr];
            g.rot(&format!("tick{j}"), spec, p, [0., deg, 0.]);
        }
        for (id, spec, angle, r, y) in cfg.hands {
            let (s, c) = angle.to_radians().sin_cos();
            g.rot(
                id,
                spec,
                [cfg.cx + s * r, y, cfg.cz + c * r],
                [0., angle, 0.],
            );
        }
    }

    fn tower(&mut self, tiers: usize) {
        self.group("").table([0.; 3], [1.; 3], TOWER_BASE);
        for tier in 0..tiers {
            let z = 0.6 + 2.4 * tier as f32;
            let level = format!("floor{tier}");
            let mut g = self.group(&level);
            g.table([0., 0., z], [1.; 3], TOWER_CORE);
            for i in 0..3 {
                let r = [60., 0., 120. * i as f32 + tier as f32 * 15.];
                g.rot(
                    &format!("orbit{i}"),
                    "metal|torus .82 .041 32 6",
                    [0., 0., z + 1.14],
                    r,
                );
            }
            for i in 0..8 {
                let a = i as f32 * 45. + 22.5;
                let bay = format!("{level}.bay{i}");
                let mut bg = self.group(&bay);
                for line in TOWER_BAY.lines() {
                    let mut c = line.splitn(4, '|');
                    let (id, mat) = (c.next().unwrap(), c.next().unwrap());
                    let dz: f32 = c.next().unwrap().parse().unwrap();
                    let p = radial(a, 1.94, z + dz);
                    bg.rot_s(id, mat, c.next().unwrap(), p, [0., 0., a]);
                }
                // Chord length between two supports is 2 * 1.94 * sin(22.5°).
                let b = a + 22.5;
                let (pa, ps) = (radial(b, 1.792, z + 1.6), radial(a, 2.03, z + 1.89));
                bg.rot("arch", TOWER_ARCH, pa, [90., 0., b + 90.]);
                bg.rot(
                    "star",
                    "roof|box .145 .08 .145 .012 1",
                    ps,
                    [0., 45., a + 90.],
                );
            }
        }
        let z = 0.6 + 2.4 * tiers as f32;
        let mut g = self.group("");
        g.table([0., 0., z], [1.; 3], TOWER_TOP);
        for i in 0..12 {
            g.rot(
                &format!("rib{i}"),
                TOWER_RIB,
                [0., 0., z],
                [0., 0., i as f32 * 30.],
            );
        }
        g.put("crown", "accent|sphere .25 12 8", [0., 0., z + 2.51]);
    }

    fn portal(&mut self, r: f32) {
        for (i, side) in [-1., 1.].into_iter().enumerate() {
            // Keep the full opening clear even at the wider bases and capitals.
            let post = format!("post{i}");
            self.group(&post)
                .table([side * r, 0., 0.], [side, 1., 1.], PORTAL_POST);
        }
        // Concentric archivolts share a spring line, with the face stones cut
        // from a single wedge. Repeating a rotated wedge preserves the joints.
        let mut g = self.group("");
        for (id, inner, outer, depth, mat) in [
            ("arch", r, r + 0.56, 0.66, "shadow"),
            ("inner", r + 0.02, r + 0.08, 0.81, "accent"),
            ("outer", r + 0.49, r + 0.57, 0.81, "metal"),
        ] {
            let s = arch_extrude(depth, 32, (outer, outer), (inner, inner), 6, true);
            g.rot_s(id, mat, &s, [0., 0., 2.], [90., 0., 0.]);
        }
        let count = 2 * (r * 4.).ceil() as usize + 5;
        let angle = 180. / count as f32;
        let mut wedge = String::from("extrude .76");
        for (radius, side) in [
            (r + 0.1, -1.),
            (r + 0.47, -1.),
            (r + 0.47, 1.),
            (r + 0.1, 1.),
        ] {
            let [z, x, _] = radial(angle * side * 0.465, radius, 0.);
            write!(&mut wedge, " {x},{z}").unwrap();
        }
        for i in 0..count {
            let tilt = (i as f32 - (count / 2) as f32) * angle;
            let mat = if i % 2 == 0 { "stone" } else { "roof" };
            g.rot_s(
                &format!("voussoir{i}"),
                mat,
                &wedge,
                [0., 0., 2.],
                [90., tilt, 0.],
            );
        }
        g.table([0., 0., 2. + r], [1.; 3], PORTAL_CROWN);
        for i in -3..=3 {
            let t = i as f32 * 16.;
            let [z, x, _] = radial(t, r + 0.55, 0.);
            let ray = if i == 0 {
                "metal|cone .18 0 .98 6"
            } else {
                "metal|cone .105 0 .43 6"
            };
            let [dz, dx, _] = radial(t, if i == 0 { 0.49 } else { 0.215 }, 0.);
            g.rot(
                &format!("ray{}", i + 3),
                ray,
                [x + dx, 0., 2. + z + dz],
                [0., t, 0.],
            );
        }
    }

    fn bridge(&mut self, spans: usize) {
        let start = -2.5 * spans as f32;
        for i in 0..=spans {
            let x = start + 5. * i as f32;
            let pier = format!("pier{i}");
            self.group(&pier).table([x, 0., 0.], [1.; 3], BRIDGE_PIER);
            for (j, side) in [-1., 1.].into_iter().enumerate() {
                let id = format!("{pier}.lantern{j}");
                self.group(&id)
                    .table([x, side * 1.16, 0.], [1.; 3], BRIDGE_LANTERN);
            }
        }
        for i in 0..spans {
            let bay = format!("span{i}");
            let x = start + 2.5 + 5. * i as f32;
            let mut g = self.group(&bay);
            g.table([x, 0., 0.], [1.; 3], BRIDGE_DECK);
            for (j, side) in [-1., 1.].into_iter().enumerate() {
                let y = side * 1.16;
                g.rot(
                    &format!("arch{j}"),
                    BRIDGE_ARCH,
                    [x, side, 0.],
                    [90., 0., 0.],
                );
                g.put(
                    &format!("rail{j}"),
                    "roof|box 4.81 .13 .11 .022 1",
                    [x, y, 0.73],
                );
                g.put(
                    &format!("runner{j}"),
                    "metal|box 4.81 .09 .08 .012 1",
                    [x, y, 0.27],
                );
                let bal = "shadow|taper 0,.13,.13 .38,.07,.07 .69,.12,.12";
                for p in 1..=7 {
                    g.put(
                        &format!("baluster{j}.{p}"),
                        bal,
                        [x - 2.5 + 0.625 * p as f32, y, 0.],
                    );
                }
                let pk = [x, side * 1.15, -0.49];
                g.rot(
                    &format!("keystone{j}"),
                    "metal|box .31 .26 .31 .021 1",
                    pk,
                    [0., 45., 0.],
                );
            }
        }
    }

    fn clock(&mut self, hour: f32) {
        let mut g = self.group("");
        g.put("case", "shadow|box .33 .14 .46 .018", [0.; 3]);
        g.rot(
            "dial",
            "stone|cylinder .135 .01 64",
            [0., -0.074, 0.044],
            [90., 0., 0.],
        );
        let hands = [
            (
                "hour",
                "roof|box .009 .003 0.074",
                hour * 30.,
                0.037,
                -0.083,
            ),
            ("minute", "roof|box .009 .003 0.102", 0., 0.051, -0.087),
        ];
        self.clock_face(
            "",
            ClockCfg {
                cx: 0.,
                cz: 0.044,
                tr: 0.115,
                ty: -0.08,
                major: "shadow|box .006 .002 .019",
                minor: "shadow|box .006 .002 .019",
                hands,
            },
        );
        let mut g = self.group("");
        g.put("slot", "metal|box .26 .033 .014 .003", [0., -0.08, -0.155]);
        g.put("card", "stone|box .18 .002 .09", [0., -0.075, -0.112]);
    }
}

pub(super) struct ClockCfg<'a> {
    pub cx: f32,
    pub cz: f32,
    pub tr: f32,
    pub ty: f32,
    pub major: &'a str,
    pub minor: &'a str,
    pub hands: [(&'a str, &'a str, f32, f32, f32); 2],
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn golden_kit_expansions() {
        let cases = "\
a tower|11195|102d6b8dbcaecf4c38280c07aa16cac2566c7ae1cea9fc05877b70415deeb255
b tower tiers=4 at=1,2,3 yaw=-45 scale=0.5 palette=dusk accent=112233|21362|2d7909f836eac42bb5403daaa9f600ab86ba2dc2bb1bb66efc829ad4cf68727e
c portal|6708|7d51a54d2b3ca21c3ddc3356e89dcfc6a7818ca696cd4bed5f980011b864a893
d portal radius=3.5 at=-2,4,1 yaw=30 scale=1.2 palette=jade|8533|9eb3f93b70b328ab643e1d4f94809c7032027b1dd99a83f8a389fde181a2e31e
e bridge|7588|6177f27f3636f07b8b35f2b36974b3fd203be17ab1a7e848d350327f8c061de4
f bridge spans=4 at=3,4,5 yaw=90 scale=2 accent=FF0000|15275|ef706e0d34808114135eb60c7c433aa871f9122e194e70ca21a36f06bf5a01e3
g plaque at=1,0,2 yaw=15 scale=1.5 palette=dusk|933|ce6f5cd44368e8a8b2a8a050de9b7af5747dbf755b62df949a01af1e3725f42a
h door at=-1,2,0 yaw=-90 scale=0.8 palette=jade|1093|f1ef0108da905b57adc9d9e1c693b874de0fc36cb076e9333a2629b79c72cc05
i clock hour=7 at=0,1,2 yaw=45 scale=1.1|1604|d94bfcca0b9744569fe9a16f37eed03d27c1332891058259f066230906b676e9
j hall|12300|7cd5a0cbcd75ad56d504987ee2b35fa8be31502f425737834947dc4b87d05380
k hall bays=5 wear=1 lights=off palette=jade|20745|2fbcb3e10a3d626e98cef44a194f5af4edfca7f2d75f53e4343d2fb944ae2ffc
l hall bays=4 wear=2 at=1,2,3 yaw=90 scale=2 accent=FF0000|21600|0e2d613674f357d6ba30566717b6c8315c4cca6648e32ba17cc1f027bd366f61
m hall theme=play bays=1 wear=0 lights=on|46344|a4edad8d44c35c9762ff06dd76ac121c202a8bc8125392ecd6d0d51e7a846c24
n hall theme=play bays=3 wear=2 palette=jade at=-1,2,0.5 yaw=30 scale=1.5|90290|36d5e228a4b5e7ff2825b456d0f8796e5a2d7cf6b7e897d9a2199db829cbc370
o hall theme=play bays=8 wear=2 lights=off|149350|2bc28689b06bc48ec997d29193e6c6f9b31062c3537222aaa5a70115be3ddfc2";
        for line in cases.lines() {
            let mut p = line.split('|');
            let (c, len, hash) = (
                p.next().unwrap(),
                p.next().unwrap().parse::<usize>().unwrap(),
                p.next().unwrap(),
            );
            let args: Vec<&str> = c.split_whitespace().collect();
            let out = expand(&args).unwrap();
            assert!(
                !out.is_empty() && !out.contains("NaN"),
                "invalid expansion for {c}"
            );
            assert!(
                out.len().abs_diff(len) <= 64,
                "len drift for {c}: got {}, expected ~{len}",
                out.len()
            );
            assert_eq!(hash.len(), 64);
            // Exact byte-for-byte SHA-256 matches Linux/glibc libm trig rounding;
            // Windows (ucrt) and macOS (libSystem) can differ by 1 ULP on boundary floats.
            #[cfg(target_os = "linux")]
            {
                assert_eq!(out.len(), len, "len mismatch for {c}");
                assert_eq!(
                    crate::parse::sha256_bytes_hex(out.as_bytes()),
                    hash,
                    "hash mismatch for {c}"
                );
            }
        }
    }
}

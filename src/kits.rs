//! Procedural architecture lowered to native scene edits. No special runtime objects.
//! A kit reuses meshes only inside its own namespace and never addresses wildcards.
mod hall;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) const MAP_GUIDE: &str = r#"Link bays. Keep props off the playable route. Light one landmark against dark recesses.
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
    let mut size = default;
    let mut at = [0.; 3];
    let mut yaw = 0.;
    let mut scale = 1.;
    let mut palette = "dawn";
    let mut accent = None;
    let mut wear = 0;
    let mut play = false;
    let mut lights = true;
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
    let mut kit = Kit {
        name,
        at,
        yaw,
        scale,
        commands: Vec::new(),
        meshes: BTreeMap::new(),
    };
    for (id, rgb, pbr) in [
        ("stone", stone, "0 .65"),
        ("shadow", shadow, ".12 .48"),
        ("roof", roof, ".19 .34"),
        ("metal", metal, ".62 .28"),
        ("accent", accent.unwrap_or(jewel), "0 .28"),
    ] {
        kit.commands.push(format!("mat {name}.{id} {rgb} {pbr}"));
    }
    match *kind {
        "plaque" => kit.plaque(),
        "clock" => kit.clock(size),
        "door" => kit.door(),
        "hall" => kit.hall(size as usize, wear, play, lights, accent.unwrap_or(jewel)),
        "tower" => kit.tower(size as usize),
        "portal" => kit.portal(size),
        "bridge" => kit.bridge(size as usize),
        _ => unreachable!(),
    }
    Ok(kit.commands.join(";"))
}

fn number(key: &str, value: &str, min: f32, max: f32) -> Result<f32, String> {
    value
        .parse::<f32>()
        .ok()
        .filter(|v| (min..=max).contains(v))
        .ok_or_else(|| format!("expected {key} in {min}..{max}"))
}

struct Kit<'a> {
    name: &'a str,
    at: [f32; 3],
    yaw: f32,
    scale: f32,
    commands: Vec<String>,
    meshes: BTreeMap<String, String>,
}

fn radial(degrees: f32, radius: f32, z: f32) -> [f32; 3] {
    let (s, c) = degrees.to_radians().sin_cos();
    [radius * c, radius * s, z]
}

impl Kit<'_> {
    fn world(&self, [x, y, z]: [f32; 3]) -> [f32; 3] {
        let (s, c) = self.yaw.to_radians().sin_cos();
        let k = self.scale;
        let [a, b, h] = self.at;
        [a + k * (x * c - y * s), b + k * (x * s + y * c), h + k * z]
    }

    fn put(&mut self, id: &str, shape: &str, mat: &str, pos: [f32; 3]) {
        self.part(id, shape, mat, pos, [0.; 3]);
    }

    fn part(
        &mut self,
        id: &str,
        shape: &str,
        mat: &str,
        [x, y, z]: [f32; 3],
        [rx, ry, rz]: [f32; 3],
    ) {
        let name = self.name;
        let dest = format!("{name}.{id}");
        let k = self.scale;
        let [x, y, z] = self.world([x, y, z]);
        let rz = rz + self.yaw;
        let key = format!("{mat} {shape}");
        // Window panes share an image but sample different areas of it.
        let source = self.meshes.get(&key).filter(|_| mat != "valley");
        let cmd = if let Some(src) = source {
            format!("link {src} {dest}")
        } else {
            let (op, args) = shape.split_once(' ').unwrap();
            format!("{op} {dest} {args}")
        };
        self.commands
            .push(format!("{cmd} @{x},{y},{z} ^{rx},{ry},{rz} :{name}.{mat}"));
        if source.is_none() {
            self.meshes.insert(key, dest.clone());
            if shape.starts_with("box ") && matches!(mat, "sign" | "poster" | "ticket" | "carpet") {
                // A sharp box uses a 3 × 2 atlas. Map one illustration onto
                // each face before linking subsequent bays to the source.
                self.commands.push(format!("uv {dest} 3 2"));
            }
            if k != 1. {
                self.commands.push(format!("scale {dest} {k} {k} {k}"));
            }
        }
    }

    fn tower(&mut self, tiers: usize) {
        for (id, shape, mat, z) in [
            ("foot", "cylinder 2.5 .18 48", "shadow", 0.09),
            ("step", "cylinder 2.38 .18 48", "stone", 0.27),
            ("tread", "cylinder 2.26 .24 48", "roof", 0.48),
            ("rim", "torus 2.25 .038 48 6", "metal", 0.51),
            ("dial", "torus 1.44 .033 48 6", "metal", 0.6),
        ] {
            self.put(id, shape, mat, [0., 0., z]);
        }
        for tier in 0..tiers {
            let z = 0.6 + 2.4 * tier as f32;
            let level = format!("floor{tier}");
            for (id, shape, mat, dz) in [
                ("slab", "lathe 32 2.13,0 2.31,.13 2.31,.27", "shadow", 2.13),
                ("lip", "cylinder 2.33 .07 32", "metal", 2.31),
                (
                    "bearing",
                    "lathe 12 .53,0 .53,.12 .34,.18 .19,.45 .34,.52",
                    "metal",
                    0.,
                ),
                ("sun", "sphere .47 18 12", "accent", 1.14),
            ] {
                self.put(&format!("{level}.{id}"), shape, mat, [0., 0., z + dz]);
            }
            for i in 0..3 {
                self.part(
                    &format!("{level}.orbit{i}"),
                    "torus .82 .041 32 6",
                    "metal",
                    [0., 0., z + 1.14],
                    [60., 0., 120. * i as f32 + tier as f32 * 15.],
                );
            }
            for i in 0..8 {
                let a = i as f32 * 45. + 22.5;
                let bay = format!("{level}.bay{i}");
                for (id, shape, mat, dz) in [
                    ("base", "lathe 8 .24,0 .24,.15 .16,.23", "shadow", 0.),
                    ("shaft", "lathe 12 .15,0 .11,1.1 .13,1.28", "stone", 0.22),
                    ("band", "cylinder .17 .09 12", "metal", 0.29),
                    ("capital", "lathe 8 .15,0 .23,.12 .23,.19", "metal", 1.42),
                ] {
                    self.part(
                        &format!("{bay}.{id}"),
                        shape,
                        mat,
                        radial(a, 1.94, z + dz),
                        [0., 0., a],
                    );
                }
                // Chord length between two supports is 2 * 1.94 * sin(22.5°).
                let b = a + 22.5;
                self.part(&format!("{bay}.arch"),
                    "extrude .28 -.745,0 -.57,0 -.48,.18 -.3,.32 0,.45 .3,.32 .48,.18 .57,0 .745,0 .745,.54 -.745,.54",
                    "stone", radial(b,1.792,z+1.6), [90.,0.,b+90.]);
                self.part(
                    &format!("{bay}.star"),
                    "box .145 .08 .145 .012 1",
                    "roof",
                    radial(a, 2.03, z + 1.89),
                    [0., 45., a + 90.],
                );
            }
        }
        let z = 0.6 + 2.4 * tiers as f32;
        for (id, shape, mat) in [
            (
                "cornice",
                "lathe 48 2.39,0 2.39,.08 2.12,.26 2.12,.36",
                "roof",
            ),
            ("drum", "lathe 48 2.13,.25 2.15,.33 2.15,.45", "metal"),
            (
                "dome",
                "lathe 48 2.13,.44 2.06,.8 1.88,1.14 1.56,1.48 1.08,1.78 .44,2 .2,2.14",
                "roof",
            ),
            (
                "spire",
                "lathe 12 .41,2 .41,2.12 .22,2.24 .15,2.62 0,3.39",
                "metal",
            ),
        ] {
            self.put(id, shape, mat, [0., 0., z]);
        }
        for i in 0..12 {
            self.part(
                &format!("rib{i}"),
                "tube .032 6 2.13,0,.44 2.06,0,.8 1.88,0,1.14 1.56,0,1.48 1.08,0,1.78 .44,0,2",
                "metal",
                [0., 0., z],
                [0., 0., i as f32 * 30.],
            );
        }
        self.put("crown", "sphere .25 12 8", "accent", [0., 0., z + 2.51]);
    }

    fn portal(&mut self, r: f32) {
        for (i, side) in [-1., 1.].into_iter().enumerate() {
            // Keep the full opening clear even at the wider bases and capitals.
            for (id, shape, mat, inset, z) in [
                ("plinth", "box .94 1.21 .24 .04 1", "shadow", 0.47, 0.12),
                ("step", "taper 0,.86,1.1 .15,.62,.79", "stone", 0.43, 0.24),
                ("pillar", "box .54 .75 1.45 .044 1", "roof", 0.28, 1.11),
                ("band", "box .63 .88 .09 .02 1", "metal", 0.315, 0.43),
                ("cap", "box .81 1 .17 .036 1", "stone", 0.405, 1.915),
                ("sill", "box .68 .9 .08 .02 1", "metal", 0.34, 1.79),
            ] {
                self.put(
                    &format!("post{i}.{id}"),
                    shape,
                    mat,
                    [side * (r + inset), 0., z],
                );
            }
            let x = side * (r + 0.28);
            for (j, front) in [-1., 1.].into_iter().enumerate() {
                self.put(
                    &format!("post{i}.flute{j}"),
                    "cylinder .085 1.3 8",
                    "metal",
                    [x, front * 0.39, 1.11],
                );
            }
        }
        // Concentric archivolts share a spring line, with the face stones cut
        // from a single wedge. Repeating a rotated wedge preserves the joints.
        for (id, inner, outer, depth, mat) in [
            ("arch", r, r + 0.56, 0.66, "shadow"),
            ("inner", r + 0.02, r + 0.08, 0.81, "accent"),
            ("outer", r + 0.49, r + 0.57, 0.81, "metal"),
        ] {
            let mut shape = format!("extrude {depth}");
            for i in 0..=32 {
                let [x, z, _] = radial(180. * i as f32 / 32., outer, 0.);
                shape += &format!(" {x:.6},{z:.6}");
            }
            for i in (0..=32).rev() {
                let [x, z, _] = radial(180. * i as f32 / 32., inner, 0.);
                shape += &format!(" {x:.6},{z:.6}");
            }
            self.part(id, &shape, mat, [0., 0., 2.], [90., 0., 0.]);
        }
        let count = 2 * (r * 4.).ceil() as usize + 5;
        let angle = 180. / count as f32;
        let mut wedge = "extrude .76".to_string();
        for (radius, side) in [
            (r + 0.1, -1.),
            (r + 0.47, -1.),
            (r + 0.47, 1.),
            (r + 0.1, 1.),
        ] {
            let [z, x, _] = radial(angle * side * 0.465, radius, 0.);
            wedge += &format!(" {x},{z}");
        }
        for i in 0..count {
            let tilt = (i as f32 - (count / 2) as f32) * angle;
            let stone = if i % 2 == 0 { "stone" } else { "roof" };
            self.part(
                &format!("voussoir{i}"),
                &wedge,
                stone,
                [0., 0., 2.],
                [90., tilt, 0.],
            );
        }
        let top = 2. + r;
        for (name, shape, mat, dz) in [
            ("crown", "box .68 .88 .68 .024 1", "metal", 0.49),
            ("jewel", "box .45 .94 .45 .024 1", "accent", 0.49),
        ] {
            self.part(name, shape, mat, [0., 0., top + dz], [0., 45., 0.]);
        }
        for i in -3..=3 {
            let t = i as f32 * 16.;
            let [z, x, _] = radial(t, r + 0.55, 0.);
            let ray = if i == 0 {
                "cone .18 0 .98 6"
            } else {
                "cone .105 0 .43 6"
            };
            let [dz, dx, _] = radial(t, if i == 0 { 0.49 } else { 0.215 }, 0.);
            self.part(
                &format!("ray{}", i + 3),
                ray,
                "metal",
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
            for (id, shape, mat, z) in [
                ("foot", "box 1.05 2.9 .29 .05 1", "shadow", -2.255),
                ("step", "taper 0,.97,2.8 .24,.7,2.48", "stone", -2.11),
                ("waist", "box .75 2.54 .12 .02 1", "metal", -1.84),
                ("support", "taper 0,.64,2.43 1.3,.54,2.35", "shadow", -1.78),
                ("cap", "box .83 2.66 .18 .036 1", "stone", -0.55),
            ] {
                self.put(&format!("{pier}.{id}"), shape, mat, [x, 0., z]);
            }
            for (j, side) in [-1., 1.].into_iter().enumerate() {
                for (id, shape, mat, z) in [
                    ("base", "box .4 .4 .17 .035 1", "shadow", 0.085),
                    ("post", "taper 0,.26,.26 .62,.22,.22", "stone", 0.17),
                    ("lid", "box .34 .34 .11 .02 1", "metal", 0.83),
                    ("lamp", "lathe 8 .1,0 .17,.1 .115,.33", "accent", 0.88),
                    ("cap", "cone .2 .045 .14 8", "roof", 1.28),
                    ("tip", "sphere .056 8 5", "metal", 1.36),
                ] {
                    self.put(
                        &format!("{pier}.lantern{j}.{id}"),
                        shape,
                        mat,
                        [x, side * 1.16, z],
                    );
                }
            }
        }
        for i in 0..spans {
            let bay = format!("span{i}");
            let x = start + 2.5 + 5. * i as f32;
            self.put(
                &format!("{bay}.deck"),
                "box 5 2.6 .18",
                "stone",
                [x, 0., -0.09],
            );
            self.put(
                &format!("{bay}.rim"),
                "box 5 2.69 .08",
                "metal",
                [x, 0., -0.22],
            );
            self.put(
                &format!("{bay}.beam"),
                "box 5 2.48 .22",
                "roof",
                [x, 0., -0.37],
            );
            for (j, side) in [-1., 1.].into_iter().enumerate() {
                let arch = "extrude .35 -2.32,-1.78 -2.1,-1.78 -1.9,-1.42 -1.55,-1.09 -1.1,-.85 -.59,-.69 0,-.63 .59,-.69 1.1,-.85 1.55,-1.09 1.9,-1.42 2.1,-1.78 2.32,-1.78 2.32,-.47 -2.32,-.47";
                self.part(
                    &format!("{bay}.arch{j}"),
                    arch,
                    "stone",
                    [x, side, 0.],
                    [90., 0., 0.],
                );
                for (id, shape, mat, z) in [
                    ("rail", "box 4.81 .13 .11 .022 1", "roof", 0.73),
                    ("runner", "box 4.81 .09 .08 .012 1", "metal", 0.27),
                ] {
                    self.put(&format!("{bay}.{id}{j}"), shape, mat, [x, side * 1.16, z]);
                }
                for p in 1..=7 {
                    self.put(
                        &format!("{bay}.baluster{j}.{p}"),
                        "taper 0,.13,.13 .38,.07,.07 .69,.12,.12",
                        "shadow",
                        [x - 2.5 + 0.625 * p as f32, side * 1.16, 0.],
                    );
                }
                self.part(
                    &format!("{bay}.keystone{j}"),
                    "box .31 .26 .31 .021 1",
                    "metal",
                    [x, side * 1.15, -0.49],
                    [0., 45., 0.],
                );
            }
        }
    }
}

impl Kit<'_> {
    fn plaque(&mut self) {
        self.part("plate","extrude .012 -.32,-.15 .32,-.15 .32,.15 .13,.15 .112,.205 .065,.245 0,.255 -.065,.245 -.112,.205 -.13,.15 -.32,.15","stone",[0.;3],[90.,0.,0.]);
        for (id, word, z) in [("title", "EMPLOYEES", 0.055), ("subtitle", "ONLY", -0.054)] {
            self.part(
                id,
                &format!("text .49 .073 .004 {word}"),
                "shadow",
                [0., -0.008, z],
                [90., 0., 0.],
            );
        }
        self.part(
            "badge",
            "cylinder .071 .003 48",
            "roof",
            [0., -0.0075, 0.162],
            [90., 0., 0.],
        );
        for i in 0..4 {
            self.part(
                &format!("bolt{i}"),
                "cylinder .011 .005 12",
                "metal",
                [
                    if i % 2 == 0 { -0.291 } else { 0.291 },
                    -0.008,
                    if i < 2 { -0.12 } else { 0.12 },
                ],
                [90., 0., 0.],
            );
        }
    }
    fn door(&mut self) {
        self.put("slab", "box 1 .055 2.1 .003", "roof", [0., 0., 1.05]);
        self.put("kick", "box .965 .006 .28 .001", "metal", [0., -0.03, 0.16]);
        self.put(
            "left",
            "box .065 .14 2.11 .005",
            "shadow",
            [-0.538, 0., 1.055],
        );
        self.put(
            "right",
            "box .065 .14 2.11 .005",
            "shadow",
            [0.538, 0., 1.055],
        );
        self.put("top", "box 1.141 .14 .065 .005", "shadow", [0., 0., 2.1425]);
        self.put(
            "closer",
            "box .22 .06 .054 .006",
            "metal",
            [-0.29, -0.06, 2.03],
        );
        self.put(
            "arm",
            "tube .007 12 -.29,-.06,2.03 -.29,-.06,2.08 -.15,-.14,2.08 -.06,-.07,2.14",
            "shadow",
            [0.; 3],
        );
        self.put(
            "handle",
            "tube .013 16 .43,-.027,1 .43,-.1,1 .29,-.1,1",
            "metal",
            [0.; 3],
        );
        for i in 0..3 {
            self.put(
                &format!("pin{i}"),
                "cylinder .013 .11 16",
                "metal",
                [-0.502, -0.036, 0.2 + 0.85 * i as f32],
            );
        }
    }
    fn clock(&mut self, hour: f32) {
        self.put("case", "box .33 .14 .46 .018", "shadow", [0.; 3]);
        self.part(
            "dial",
            "cylinder .135 .01 64",
            "stone",
            [0., -0.074, 0.044],
            [90., 0., 0.],
        );
        for i in 0..12 {
            let a = i as f32 * 30.;
            let (s, c) = a.to_radians().sin_cos();
            self.part(
                &format!("tick{i}"),
                "box .006 .002 .019",
                "shadow",
                [s * 0.115, -0.08, 0.044 + c * 0.115],
                [0., a, 0.],
            );
        }
        for (id, len, angle, y) in [
            ("hour", 0.074, hour * 30., -0.083),
            ("minute", 0.102, 0., -0.087),
        ] {
            let (s, c) = angle.to_radians().sin_cos();
            self.part(
                id,
                &format!("box .009 .003 {len}"),
                "roof",
                [s * len / 2., y, 0.044 + c * len / 2.],
                [0., angle, 0.],
            );
        }
        self.put(
            "slot",
            "box .26 .033 .014 .003",
            "metal",
            [0., -0.08, -0.155],
        );
        self.put("card", "box .18 .002 .09", "stone", [0., -0.075, -0.112]);
    }
}

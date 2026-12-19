//! Linked ticket-hall bays. All dimensions are local meters. The entrance at
//! negative Y and the open goal at positive Y both reserve a clear center lane.
use super::Kit;
use std::fmt::Write;

impl Kit<'_> {
    pub(super) fn hall(&mut self, bays: usize, wear: u8, play: bool, lights: bool, accent: &str) {
        self.commands
            .push(format!("mat {}.ink 101820 .13 .58", self.name));
        if wear > 0 {
            self.commands
                .push(format!("mat {}.rust 834936 .16 .88", self.name));
        }
        if play {
            return self.station(bays, wear, lights, accent);
        }
        let end = bays as f32 * 1.2;
        for i in 0..bays {
            let y = -end + (i as f32 + 0.5) * 2.4;
            let bay = format!("b{i}");
            self.floor(&bay, y);
            for (side, sign) in [("left", -1.), ("right", 1.)] {
                let wall = format!("{bay}.{side}");
                self.wall(&wall, sign, y);
                let damaged = i % 3 != 1 && i.is_multiple_of(2) == (sign < 0.);
                if damaged && wear > 0 {
                    // Link scraps only inside this cluster so a local cleanup
                    // never orphans links elsewhere in the hall.
                    let shared = std::mem::take(&mut self.meshes);
                    self.damage(&wall, sign, y, wear, false);
                    self.meshes = shared;
                }
            }
        }
        self.exit(end);
        if lights {
            let [x, y, z] = self.world([0., end - 1.32, 3.21]);
            let range = (4.5 * self.scale).min(16.8);
            self.commands.push(format!(
                "light {}.goal {x} {y} {z} FFC484 {range} 3.6",
                self.name
            ));
            let [x, y, z] = self.world([-1.5, 0.93 - end, 2.45]);
            let range = (3.6 * self.scale).min(16.8);
            self.commands.push(format!(
                "light {}.entry {x} {y} {z} {accent} {range} .95",
                self.name
            ));
        }
    }

    fn floor(&mut self, bay: &str, y: f32) {
        self.put(
            &format!("{bay}.floor"),
            "box 6 2.4 .18",
            "shadow",
            [0., y, -0.09],
        );
        // Flush walking surfaces with contrasting inlaid stripes.
        self.put(
            &format!("{bay}.runner"),
            "box 2.2 2.4 .016",
            "roof",
            [0., y, 0.008],
        );
        for (side, sign) in [("left", -1.), ("right", 1.)] {
            self.put(
                &format!("{bay}.{side}.stripe"),
                "box .08 2.4 .016",
                "metal",
                [sign * 1.14, y, 0.008],
            );
            for j in 0..3 {
                let mat = if j == 1 { "shadow" } else { "stone" };
                self.put(
                    &format!("{bay}.{side}.tile{j}"),
                    "box 1.53 .792 .016",
                    mat,
                    [sign * 1.955, y + (j as f32 - 1.) * 0.8, 0.008],
                );
            }
        }
        self.put(
            &format!("{bay}.arrow"),
            "extrude .003 -.32,-.14 0,.05 .32,-.14 .32,0 0,.19 -.32,0",
            "accent",
            [0., y, 0.0175],
        );
    }

    fn wall(&mut self, wall: &str, sign: f32, y: f32) {
        for (id, shape, mat, x, z) in [
            ("shell", "box .16 2.4 3.5", "stone", 2.86, 1.75),
            ("skirt", "box .08 2.4 1.05", "roof", 2.96, 0.525),
            ("belt", "box .08 2.4 .11", "metal", 2.96, 1.105),
            ("vent", "box .06 1.69 .53 .023 1", "shadow", 2.954, 2.83),
            ("plinth", "box .15 2.39 .18 .016 1", "ink", 2.705, 0.09),
            ("panel", "box .11 2.27 .96 .022 1", "roof", 2.745, 0.62),
            ("rail", "box .21 2.4 .1 .016 1", "metal", 2.675, 1.11),
            ("frame", "box .09 1.94 1.57 .04 1", "shadow", 2.741, 2.14),
            ("glass", "box .04 1.76 1.4", "ink", 2.69, 2.14),
            ("bar", "box .07 .073 1.42", "roof", 2.66, 2.14),
            ("sill", "box .16 2.02 .082 .01 1", "stone", 2.635, 1.385),
            ("fascia", "box .13 2.4 .39", "roof", 2.72, 3.255),
            ("cap", "box .34 2.4 .16 .02 1", "shadow", 2.83, 3.52),
            ("lamp", "box .056 .72 .115 .022 1", "accent", 2.634, 3.255),
        ] {
            self.put(&format!("{wall}.{id}"), shape, mat, [sign * x, y, z]);
        }
        for (j, z) in [2.7, 2.83, 2.96].into_iter().enumerate() {
            self.put(
                &format!("{wall}.slat{j}"),
                "box .024 1.51 .046",
                "metal",
                [sign * 2.987, y, z],
            );
        }
        for (j, d) in [-1.14, 1.14].into_iter().enumerate() {
            self.put(
                &format!("{wall}.post{j}"),
                "box .22 .12 3.41 .014 1",
                "shadow",
                [sign * 2.69, y + d, 1.74],
            );
        }
    }

    fn damage(&mut self, wall: &str, sign: f32, y: f32, wear: u8, play: bool) {
        let id = format!("{wall}.wear");
        // The paint scars and scraps sit on one bay only. Local +Z
        // of the extruded polygon faces the center of the corridor.
        for (j, (dy, z)) in [(-0.78, 0.77), (0.06, 0.98)].into_iter().enumerate() {
            self.part(&format!("{id}.chip{j}"),
                "extrude .009 -.16,0 -.11,-.13 -.08,-.06 .01,-.2 .082,-.035 .22,0 .09,.042 .07,.08 -.14,.053",
                "rust",[sign*2.688,y+dy,z],[90.,0.,-90.*sign]);
        }
        let scraps = if play {
            // Scatter the dropped stubs between the rolling stock and the
            // runner, with one torn half-ticket on the tile ahead of them.
            [
                (1.296, -0.45, 26.),
                (1.339, -0.78, -12.),
                (1.157, -0.21, -24.),
            ]
        } else {
            [(2.24, -0.12, 26.), (1.88, 0.1, -12.), (2.32, 0.48, -24.)]
        };
        for (j, (dx, dy, rz)) in scraps.into_iter().enumerate() {
            self.part(
                &format!("{id}.scrap{j}"),
                if play {
                    "box .236 .118 .006"
                } else {
                    "box .21 .29 .008"
                },
                if play { "ticket" } else { "stone" },
                [sign * dx, y + dy, 0.021],
                [0., 0., rz],
            );
        }
        if play {
            self.part(&format!("{id}.torn"),
                "extrude .005 -.067,-.062 .067,-.062 .067,.061 -.059,.061 -.071,.037 -.055,.029 -.068,-.007 -.054,-.033",
                "tile", [sign * 1.166,y-0.71,0.019], [0.,0.,-33.]);
        }
        if wear == 2 {
            for (j, (z, tilt)) in [(1.89, 15.), (2.38, -12.)].into_iter().enumerate() {
                self.part(
                    &format!("{id}.board{j}"),
                    "box .07 2.1 .235 .015 1",
                    if play { "cherry" } else { "rust" },
                    [sign * (2.57 - 0.075 * j as f32), y, z],
                    [tilt, 0., 0.],
                );
            }
            self.put(
                &format!("{id}.wire"),
                "tube .024 6 0,-1,0 0,-.52,-.43 0,0,-.56 0,.65,-.48 0,1,0",
                "ink",
                [sign * 2.42, y, 3.33],
            );
            self.part(
                &format!("{id}.fallen"),
                if play {
                    "box .088 .911 .072 .01 1"
                } else {
                    "box .095 1.21 .086 .01 1"
                },
                "rust",
                if play {
                    [sign * 2.286, y - 0.456, 0.052]
                } else {
                    [sign * 1.78, y - 0.48, 0.062]
                },
                [0., 0., if play { -11. * sign } else { -20. * sign }],
            );
        }
    }

    fn exit(&mut self, end: f32) {
        // The threshold is open. All goal geometry above the center is > 2.5 m.
        for (side, sign) in [("left", -1.), ("right", 1.)] {
            self.part(
                &format!("exit.{side}.corner"),
                "extrude .24 0,0 0,.26 .25,.26",
                "metal",
                [1.11 * sign, end - 0.381, 2.55],
                [90., 0., if sign > 0. { 180. } else { 0. }],
            );
            for (id, shape, mat, x, y, z) in [
                ("pier", "box 1.6 .26 3.6", "shadow", 1.98, 0.13, 1.8),
                (
                    "front",
                    "box 1.33 .105 3.03 .033 1",
                    "roof",
                    1.98,
                    0.298,
                    1.645,
                ),
                ("foot", "box 1.53 .19 .27 .032 1", "ink", 1.98, 0.355, 0.135),
                (
                    "trim",
                    "box .21 .31 2.81 .029 1",
                    "metal",
                    1.215,
                    0.381,
                    1.405,
                ),
                (
                    "glow",
                    "box .061 .07 2 .023 1",
                    "accent",
                    1.215,
                    0.551,
                    1.61,
                ),
                ("badge", "box .46 .12 .46 .036 1", "metal", 2.02, 0.368, 2.1),
                (
                    "pin",
                    "box .188 .045 .188 .015 1",
                    "accent",
                    2.02,
                    0.442,
                    2.1,
                ),
                ("band", "box 1.22 .085 .08", "metal", 1.96, 0.371, 0.87),
            ] {
                self.part(
                    &format!("exit.{side}.{id}"),
                    shape,
                    mat,
                    [x * sign, end - y, z],
                    [
                        0.,
                        if matches!(id, "badge" | "pin") {
                            45.
                        } else {
                            0.
                        },
                        0.,
                    ],
                );
            }
        }
        for (id, shape, mat, y, z) in [
            ("lintel", "box 2.36 .26 .8", "shadow", 0.13, 3.2),
            ("awning", "box 3.24 .61 .4 .041 1", "roof", 0.335, 2.965),
            ("signal", "box 2.13 .07 .105 .018 1", "accent", 0.666, 2.952),
            ("crown", "box 5.53 .43 .14 .03 1", "metal", 0.23, 3.55),
        ] {
            self.put(&format!("exit.{id}"), shape, mat, [0., end - y, z]);
        }
    }
}

// A closed, elliptical band in the XZ plane after a 90 degree pitch.
// The spring position is the origin, so concentric mouldings share a datum.
fn arch(radius: f32, rise: f32, trim: f32, depth: f32) -> String {
    let mut shape = format!("extrude {depth}");
    for i in 0..=16 {
        let (s, c) = (std::f32::consts::PI * i as f32 / 16.).sin_cos();
        write!(&mut shape, " {:.5},{:.5}", radius * c, rise * s).unwrap();
    }
    for i in (0..=16).rev() {
        let (s, c) = (std::f32::consts::PI * i as f32 / 16.).sin_cos();
        write!(
            &mut shape,
            " {:.5},{:.5}",
            (radius + trim) * c,
            (rise + trim) * s
        )
        .unwrap();
    }
    shape
}

const SIDES: [(&str, f32); 2] = [("left", -1.), ("right", 1.)];
const FRONT: [f32; 3] = [90., 0., 0.];
const STAR: &str =
    "extrude .009 0,.11 .021,.027 .077,0 .021,-.027 0,-.11 -.021,-.027 -.077,0 -.021,.027";

impl Kit<'_> {
    fn station(&mut self, bays: usize, wear: u8, lights: bool, accent: &str) {
        for (name, finish) in [
            ("enamel", "FFFFFF .07 .56 mossTeal"),
            ("brass", "FFFFFF .41 .34 mossBrass"),
            ("tile", "FFFFFF .06 .38 mossIvory"),
            ("cherry", "FFFFFF 0 .53 mossWood"),
            ("carpet", "FFFFFF 0 .88 mossCarpet"),
            ("sign", "FFFFFF .05 .43 mossSign"),
            ("poster", "FFFFFF 0 .74 mossPoster"),
            ("ticket", "FFFFFF 0 .77 mossTicket"),
            ("valley", "FFFFFF 0 .45 mossValley"),
            ("patina", "2B5352 .18 .51"),
            ("auburn", "762B21 .08 .43"),
            ("pin", "F3C675 .29 .33"),
            ("opal", "FFF0B2 0 .22"),
            ("night", "0D111A 0 .93"),
            ("glass", "254553 .08 .48"),
            ("verdigris", "466269 .36 .47"),
        ] {
            self.commands
                .push(format!("mat {}.{name} {finish}", self.name));
        }
        let end = bays as f32 * 1.2;
        let mut flute = "extrude 2.47".to_string();
        for j in 0..32 {
            let r = if j % 2 == 0 { 0.137 } else { 0.119 };
            let a = j as f32 * std::f32::consts::TAU / 32.;
            write!(&mut flute, " {:.5},{:.5}", r * a.cos(), r * a.sin()).unwrap();
        }
        for i in 0..bays {
            let y = -end + (i as f32 + 0.5) * 2.4;
            let bay = format!("b{i}");
            self.inlaid_floor(&bay, y);
            self.vault(&bay, y);
            for (side, sign) in SIDES {
                let wall = format!("{bay}.{side}");
                self.station_wall(&wall, sign, y);
                // The left wall uses the +X face (upper UV row). Progress
                // through the valley from opposite ends as each bay turns.
                // Only one pane catches the crescent above the mountains.
                let u = [0.03, 0.23, 0.46][if sign < 0. { i % 3 } else { 2 - i % 3 }];
                let v = if sign < 0. {
                    0.26
                } else if i == 1 {
                    -0.37
                } else {
                    -0.17
                };
                self.commands
                    .push(format!("uv {}.{wall}.glass 1.5 .84 {u} {v}", self.name));
                self.exterior(&wall, sign, y);
                self.column(&wall, sign * 2.49, y - 0.99, &flute);
                self.pendant(&wall, sign * 1.863, y);
                if wear > 0 && i % 3 != 1 && i.is_multiple_of(2) == (sign < 0.) {
                    let shared = std::mem::take(&mut self.meshes);
                    self.damage(&wall, sign, y, wear, true);
                    self.meshes = shared;
                }
            }
        }
        self.marquee(end);
        self.booth(end);
        self.concourse(end);
        self.luggage(end);
        self.locomotive(end);
        if lights {
            self.pool("goal", [0., end - 1.45, 3.73], "FFCA86", 2.83, 2.75);
            self.pool("entry", [-1.42, 0.93 - end, 2.54], accent, 3.6, 0.98);
            self.pool("window", [-1.88, end - 1.03, 2.26], "FFB55E", 1.89, 2.55);
            self.pool("art", [1.93, end - 1.12, 2.25], "FFCD87", 2.11, 2.1);
            self.pool("beyond", [0.4, end + 1.28, 1.72], "68BCDF", 2.52, 1.43);
            for i in 0..bays {
                let side = if i % 2 == 0 { 1. } else { -1. };
                self.pool(
                    &format!("globe{i}"),
                    [1.41 * side, -end + 1.2 + 2.4 * i as f32, 2.96],
                    "FFCE98",
                    3.89,
                    1.93,
                );
            }
        }
    }

    fn pool(&mut self, id: &str, pos: [f32; 3], color: &str, range: f32, power: f32) {
        let [x, y, z] = self.world(pos);
        let range = (self.scale * range).min(16.8);
        self.commands.push(format!(
            "light {}.{id} {x} {y} {z} {color} {range} {power}",
            self.name
        ));
    }

    fn inlaid_floor(&mut self, bay: &str, y: f32) {
        self.put(
            &format!("{bay}.floor"),
            "box 6 2.4 .18",
            "ink",
            [0., y, -0.09],
        );
        self.put(
            &format!("{bay}.runner"),
            "box 2.24 2.4 .016",
            "carpet",
            [0., y, 0.008],
        );
        for (side, s) in SIDES {
            let id = format!("{bay}.{side}");
            for (item, shape, mat, x) in [
                ("selvedge", "box .04 2.4 .017", "pin", 1.14),
                ("border", "box .096 2.4 .016", "cherry", 1.208),
                ("pipe", "box .023 2.4 .018", "brass", 1.268),
            ] {
                self.put(&format!("{id}.{item}"), shape, mat, [s * x, y, 0.008]);
            }
            for row in 0..3 {
                let yy = y + (row as f32 - 1.) * 0.8;
                for col in 0..2 {
                    self.put(
                        &format!("{id}.tile{row}{col}"),
                        "box .752 .792 .016",
                        "tile",
                        [s * (1.66 + col as f32 * 0.76), yy, 0.008],
                    );
                }
                if row == 2 {
                    continue;
                }
                self.part(
                    &format!("{id}.inlay{row}"),
                    "box .145 .145 .006",
                    "patina",
                    [s * 2.04, yy + 0.40, 0.019],
                    [0., 0., 45.],
                );
            }
            self.put(&format!("{id}.key"), STAR, "pin", [s * 1.205, y, 0.019]);
        }
    }

    fn vault(&mut self, bay: &str, y: f32) {
        for (id, rise, r, trim, depth, dy, mat) in [
            ("vault", 1.62, 2.65, 0.11, 2.4, 0., "enamel"),
            ("hoop", 1.716, 2.746, 0.078, 0.161, -0.99, "cherry"),
            ("hoopLip", 1.786, 2.816, 0.027, 0.061, -0.99, "brass"),
            ("batten", 1.718, 2.748, 0.039, 0.063, 0.18, "brass"),
            ("rib", 1.46, 2.49, 0.17, 0.195, -0.99, "cherry"),
            ("cap", 1.43, 2.46, 0.177, 0.047, -1.096, "brass"),
            ("bead", 1.438, 2.468, 0.055, 0.046, -0.884, "pin"),
            ("rosette", 1.582, 2.612, 0.066, 0.04, 0.18, "brass"),
        ] {
            self.part(
                &format!("{bay}.{id}"),
                &arch(r, rise, trim, depth),
                mat,
                [0., y + dy, 3.25],
                FRONT,
            );
        }
        for (i, x) in [-2.29f32, -1.67, -0.61, 0.61, 1.67, 2.29]
            .into_iter()
            .enumerate()
        {
            let z = 3.25 + 1.62 * (1. - (x / 2.65).powi(2)).sqrt() - 0.023;
            self.part(
                &format!("{bay}.stringer{i}"),
                "box .065 2.4 .071",
                "brass",
                [x, y, z],
                [0., (x * 0.27).to_degrees(), 0.],
            );
        }
        self.put(
            &format!("{bay}.ridge"),
            "box .319 2.4 .094",
            "cherry",
            [0., y, 4.978],
        );
        self.put(
            &format!("{bay}.ridgeCap"),
            "box .181 2.4 .046",
            "brass",
            [0., y, 5.04],
        );
        self.put(
            &format!("{bay}.spine"),
            "box .195 2.4 .072",
            "cherry",
            [0., y, 4.814],
        );
        self.put(
            &format!("{bay}.spineGold"),
            "box .029 2.4 .016",
            "pin",
            [0., y, 4.771],
        );
    }

    fn column(&mut self, wall: &str, x: f32, y: f32, flute: &str) {
        for (id, shape, mat, z) in [
            (
                "base",
                "lathe 10 .201,0 .201,.12 .176,.145 .17,.333 .145,.43",
                "cherry",
                0.014,
            ),
            (
                "shoe",
                "lathe 10 .184,0 .198,.042 .184,.085 .15,.128",
                "brass",
                0.32,
            ),
            ("fluted", flute, "enamel", 1.66),
            ("foot", "cylinder .148 .046 12", "pin", 0.5),
            ("ring", "cylinder .148 .046 12", "pin", 2.79),
            (
                "capital",
                "lathe 10 .152,0 .152,.091 .201,.19 .209,.259",
                "brass",
                2.84,
            ),
            ("head", "box .437 .375 .164 .016 1", "cherry", 3.17),
            ("crown", "box .45 .392 .046", "pin", 3.257),
        ] {
            self.put(&format!("{wall}.{id}"), shape, mat, [x, y, z]);
        }
        for (j, dx) in [-0.088, 0., 0.088].into_iter().enumerate() {
            self.put(
                &format!("{wall}.reed{j}"),
                "cylinder .009 2.31 4",
                "brass",
                [x + dx, y - if j == 1 { 0.134 } else { 0.098 }, 1.646],
            );
        }
    }

    fn pendant(&mut self, wall: &str, x: f32, y: f32) {
        for (id, shape, mat, z) in [
            ("cable", "cylinder .019 .458 6", "brass", 3.876),
            (
                "socket",
                "lathe 10 .163,0 .148,.08 .062,.122 .062,.214",
                "cherry",
                3.541,
            ),
            (
                "shade",
                "lathe 12 .269,0 .227,.032 .17,.094 .159,.129",
                "brass",
                3.441,
            ),
            (
                "glass",
                "lathe 12 .058,0 .125,.043 .174,.147 .173,.2 .133,.263",
                "opal",
                3.217,
            ),
            ("band", "cylinder .18 .022 12", "brass", 3.386),
            ("finial", "lathe 8 0,0 .065,.09 .073,.13", "brass", 3.105),
        ] {
            self.put(&format!("{wall}.lamp.{id}"), shape, mat, [x, y, z + 0.224]);
        }
    }

    // Exterior light wells and flashing sit inside the 6 m bay footprint.
    fn exterior(&mut self, wall: &str, s: f32, y: f32) {
        let id = format!("{wall}.outer");
        for (name, shape, mat, x, z) in [
            ("foot", "box .084 2.4 .229", "cherry", 2.948, 0.115),
            ("skirt", "box .062 2.4 .819", "patina", 2.923, 0.641),
            ("rail", "box .093 2.4 .068", "brass", 2.949, 1.05),
            ("sill", "box .086 1.886 .084", "cherry", 2.953, 1.241),
            ("head", "box .287 2.4 .186", "cherry", 2.85, 3.253),
            ("lip", "box .266 2.4 .051", "brass", 2.865, 3.381),
            ("cross", "box .025 1.748 .052", "cherry", 2.983, 2.336),
            ("sash", "box .024 1.689 .039", "cherry", 2.977, 1.911),
        ] {
            self.put(&format!("{id}.{name}"), shape, mat, [s * x, y, z]);
        }
        let turn = [90., 0., s * 90.];
        self.part(
            &format!("{id}.fan"),
            &arch(0.805, 0.51, 0.082, 0.043),
            "brass",
            [s * 2.964, y, 2.339],
            turn,
        );
        self.part(&format!("{id}.pane"),
          "extrude .022 -.811,-1.073 .811,-1.073 .811,0 .746,.198 .573,.363 .31,.473 0,.512 -.31,.473 -.573,.363 -.746,.198 -.811,0",
          "opal",[s*2.948,y,2.339],turn);
        for (j, dy) in [-0.832, -0.406, 0., 0.406, 0.832].into_iter().enumerate() {
            let h = match j {
                0 | 4 => 1.092,
                2 => 1.589,
                _ => 1.521,
            };
            self.put(
                &format!("{id}.bar{j}"),
                &format!("box .033 .052 {h}"),
                "cherry",
                [s * 2.968, y + dy, 1.265 + h / 2.],
            );
        }
        for (j, dy) in [-1.128, 1.128].into_iter().enumerate() {
            self.put(
                &format!("{id}.pilaster{j}"),
                "box .077 .107 2.982",
                "brass",
                [s * 2.948, y + dy, 1.709],
            );
        }
        self.part(
            &format!("{id}.badge"),
            STAR,
            "brass",
            [s * 2.96, y, 0.617],
            turn,
        );
    }

    fn station_wall(&mut self, wall: &str, s: f32, y: f32) {
        for (id, shape, mat, x, z) in [
            ("shell", "box .16 2.4 3.32", "enamel", 2.86, 1.66),
            ("plinth", "box .21 2.4 .178", "cherry", 2.705, 0.089),
            ("toe", "box .23 2.4 .036", "brass", 2.695, 0.195),
            ("panel", "box .11 2.27 .96 .022 1", "enamel", 2.745, 0.62),
            ("rail", "box .25 2.4 .09 .012 1", "cherry", 2.68, 1.085),
            ("lip", "box .25 2.4 .034", "pin", 2.67, 1.153),
            ("frame", "box .13 1.86 1.19", "cherry", 2.744, 1.811),
            ("glass", "box .036 1.63 1.047", "valley", 2.67, 1.807),
            ("sill", "box .26 1.889 .074 .012 1", "brass", 2.669, 1.247),
            ("fascia", "box .28 2.4 .207", "cherry", 2.687, 3.153),
            ("line", "box .294 2.4 .038", "brass", 2.665, 3.06),
            ("over", "box .299 2.4 .031", "pin", 2.661, 3.273),
        ] {
            self.put(&format!("{wall}.{id}"), shape, mat, [s * x, y, z]);
        }
        let turn = [90., 0., -s * 90.];
        for (id, shape, mat, x) in [
            ("fan", &arch(0.814, 0.519, 0.114, 0.16), "cherry", 2.714),
            ("ringTop", &arch(0.805, 0.51, 0.035, 0.047), "brass", 2.613),
        ] {
            self.part(&format!("{wall}.{id}"), shape, mat, [s * x, y, 2.339], turn);
        }
        self.part(&format!("{wall}.lune"),"extrude .092 .817,0 .791,.14 .709,.258 .578,.371 .411,.451 .209,.508 0,.522 -.209,.508 -.411,.451 -.578,.371 -.709,.258 -.791,.14 -.817,0",
            "night",[s*2.7,y,2.339],turn);
        for (j, dy) in [-0.81, -0.41, 0., 0.41, 0.81].into_iter().enumerate() {
            self.put(
                &format!("{wall}.mullion{j}"),
                "box .066 .039 1.075",
                "brass",
                [s * 2.635, y + dy, 1.81],
            );
        }
        for (j, dz) in [1.91, 2.346].into_iter().enumerate() {
            self.put(
                &format!("{wall}.bar{j}"),
                "box .074 1.72 .047",
                "brass",
                [s * 2.616, y, dz],
            );
        }
        for (j, dy) in [-0.67, -0.37, 0., 0.37, 0.67].into_iter().enumerate() {
            let dz = 0.51 * (1. - (dy / 0.81f32).powi(2)).sqrt();
            self.put(
                &format!("{wall}.ray{j}"),
                &format!("tube .014 4 0,0,0 0,{dy},{dz}"),
                "brass",
                [s * 2.62, y, 2.34],
            );
        }
        self.part(
            &format!("{wall}.boss"),
            "cylinder .104 .071 12",
            "pin",
            [s * 2.574, y, 2.354],
            turn,
        );
        for (j, dy) in [-0.79, -0.262, 0.262, 0.79].into_iter().enumerate() {
            self.put(
                &format!("{wall}.reveal{j}"),
                "box .056 .042 .863",
                "cherry",
                [s * 2.669, y + dy, 0.638],
            );
        }
        self.part(
            &format!("{wall}.star"),
            STAR,
            "brass",
            [s * 2.661, y, 0.635],
            turn,
        );
    }
    fn marquee(&mut self, end: f32) {
        // An unbroken arch opening, capped by stepped wings under the roof.
        self.part("exit.spandrel",
            "extrude .33 -2.79,0 -1.08,0 -1.059,.111 -.998,.218 -.898,.317 -.764,.403 -.6,.474 -.414,.527 -.211,.559 0,.57 .211,.559 .414,.527 .6,.474 .764,.403 .898,.317 .998,.218 1.059,.111 1.08,0 2.79,0 2.79,.83 2.55,1.24 2.19,1.65 1.68,1.96 1.10,2.18 .58,2.29 0,2.34 -.58,2.29 -1.10,2.18 -1.68,1.96 -2.19,1.65 -2.55,1.24 -2.79,.83",
            "enamel",[0.,end-0.165,2.54],FRONT);
        for (id, r, d, t, mat) in [
            ("lining", 1.061, 0.29, 0.065, "pin"),
            ("arch", 1.115, 0.352, 0.18, "auburn"),
            ("casing", 1.29, 0.403, 0.055, "brass"),
        ] {
            self.part(
                &format!("exit.{id}"),
                &arch(r, 0.57 + r - 1.08, t, 0.35),
                mat,
                [0., end - d, 2.54],
                FRONT,
            );
        }
        for i in 0..17 {
            let (sin, cos) = (std::f32::consts::PI * i as f32 / 16.).sin_cos();
            self.put(
                &format!("exit.bulb{i}"),
                "sphere .045 8 5",
                "opal",
                [1.202 * cos, end - 0.536, 2.54 + 0.692 * sin],
            );
        }
        for (side, s) in SIDES {
            for (id, shape, mat, x, y, z) in [
                ("pier", "box 1.71 .33 2.54", "enamel", 1.935, 0.165, 1.27),
                (
                    "foot",
                    "box 1.613 .24 .212 .015 1",
                    "cherry",
                    1.935,
                    0.381,
                    0.106,
                ),
                ("lining", "box .065 .35 2.54", "pin", 1.0935, 0.29, 1.27),
                ("rail", "box .177 .35 2.54", "auburn", 1.203, 0.352, 1.27),
                ("casing", "box .055 .35 2.54", "brass", 1.3175, 0.403, 1.27),
                (
                    "boss",
                    "box .338 .405 .13 .014 1",
                    "brass",
                    1.202,
                    0.382,
                    2.45,
                ),
                (
                    "shoe",
                    "box .34 .45 .26 .022 1",
                    "cherry",
                    1.202,
                    0.382,
                    0.13,
                ),
                ("edge", "box .344 .454 .052", "brass", 1.202, 0.382, 0.282),
                ("inset", "box .019 .016 1.938", "pin", 1.201, 0.535, 1.323),
                ("wing0", "box 1.323 .18 .063", "brass", 1.806, 0.452, 3.72),
                ("wing1", "box 1.11 .18 .065", "brass", 1.70, 0.452, 3.876),
                ("wing2", "box .828 .18 .083", "brass", 1.558, 0.452, 4.032),
            ] {
                self.put(
                    &format!("exit.{side}.{id}"),
                    shape,
                    mat,
                    [x * s, end - y, z],
                );
            }
            for (j, z) in [0.52, 1.326, 2.126].into_iter().enumerate() {
                self.part(
                    &format!("exit.{side}.spark{j}"),
                    STAR,
                    "pin",
                    [1.201 * s, end - 0.549, z],
                    FRONT,
                );
            }
        }
        for (id, shape, mat, x, y, z) in [
            (
                "canopy",
                "box 2.69 .34 1.159 .087 2",
                "cherry",
                0.,
                0.479,
                3.934,
            ),
            (
                "trim",
                "box 2.591 .15 1.047 .052 1",
                "brass",
                0.,
                0.605,
                3.934,
            ),
            ("sign", "box 2.477 .031 .943", "sign", 0., 0.687, 3.934),
            (
                "board",
                "box 1.13 .14 1.94 .027 1",
                "cherry",
                1.946,
                0.396,
                1.897,
            ),
            ("gilt", "box 1.064 .094 1.787", "brass", 1.946, 0.439, 1.897),
            (
                "poster",
                "box .981 .017 1.657",
                "poster",
                1.946,
                0.493,
                1.897,
            ),
            (
                "hood",
                "box 1.177 .356 .085 .014 1",
                "brass",
                1.946,
                0.511,
                2.873,
            ),
            ("batten", "box 1.002 .077 .046", "opal", 1.946, 0.613, 2.818),
            (
                "under",
                "box 1.186 .088 .513",
                "cherry",
                1.946,
                0.374,
                0.603,
            ),
            (
                "underPanel",
                "box 1.108 .06 .429",
                "enamel",
                1.946,
                0.401,
                0.603,
            ),
        ] {
            self.put(&format!("exit.{id}"), shape, mat, [x, end - y, z]);
        }
        for (row, z) in [3.392, 4.481].into_iter().enumerate() {
            for i in 0..15 {
                self.put(
                    &format!("exit.row{row}.lamp{i}"),
                    "sphere .041 8 5",
                    "opal",
                    [(i as f32 - 7.) * 0.17, end - 0.662, z],
                );
            }
        }
        self.part(
            "exit.medal",
            STAR,
            "brass",
            [1.946, end - 0.438, 0.603],
            FRONT,
        );
    }

    fn booth(&mut self, end: f32) {
        let x = -1.978;
        for (id, shape, mat, y, z) in [
            (
                "case",
                "box 1.166 .238 1.685 .025 1",
                "cherry",
                0.412,
                1.758,
            ),
            ("opening", "box 1.022 .078 1.374", "night", 0.523, 1.744),
            (
                "counter",
                "box 1.275 .613 .104 .022 1",
                "cherry",
                0.631,
                0.997,
            ),
            ("lip", "box 1.289 .613 .024", "brass", 0.645, 0.968),
            ("shelf", "box 1.127 .185 .788 .027 1", "brass", 0.423, 0.589),
            ("panel", "box 1.03 .067 .633", "enamel", 0.493, 0.589),
            (
                "lintel",
                "box 1.251 .362 .118 .021 1",
                "brass",
                0.518,
                2.519,
            ),
            ("shade", "box 1.189 .439 .074", "cherry", 0.556, 2.619),
            ("light", "box .815 .074 .041", "opal", 0.632, 2.451),
            ("grilleTop", "box 1.084 .056 .048", "brass", 0.59, 2.205),
            ("grilleBase", "box 1.084 .056 .061", "brass", 0.59, 1.469),
        ] {
            self.put(&format!("booth.{id}"), shape, mat, [x, end - y, z]);
        }
        for j in 0..7 {
            self.put(
                &format!("booth.slim{j}"),
                "box .036 .021 .613",
                "cherry",
                [x + (j as f32 - 3.) * 0.14, end - 0.539, 0.589],
            );
        }
        for j in 0..11 {
            let offset = (j as f32 - 5.) * 0.101;
            self.put(
                &format!("booth.bar{j}"),
                "cylinder .014 .974 6",
                "brass",
                [x + offset, end - 0.589, 1.957],
            );
            if j % 2 == 0 {
                self.put(
                    &format!("booth.boss{j}"),
                    "sphere .029 8 4",
                    "pin",
                    [x + offset, end - 0.603, 2.208],
                );
            }
            if j < 9 {
                for (side, s) in SIDES {
                    self.part(
                        &format!("booth.{side}.wire{j}"),
                        "cylinder .006 .749 5",
                        "pin",
                        [x + offset + 0.101, end - 0.594, 1.838],
                        [0., s * 15.9, 0.],
                    );
                }
            }
        }
        for (side, s) in SIDES {
            self.put(
                &format!("booth.{side}.post"),
                "lathe 10 .052,0 .052,.142 .039,.18 .039,1.2 .061,1.25 .061,1.394",
                "brass",
                [x + s * 0.532, end - 0.597, 1.047],
            );
            self.put(
                &format!("booth.{side}.slot"),
                "box .32 .051 .391",
                "brass",
                [x + s * 0.368, end - 0.58, 1.248],
            );
        }
        self.part(
            "booth.admit",
            "box .328 .164 .009",
            "ticket",
            [x - 0.19, end - 0.83, 1.055],
            [0., 0., -12.],
        );
        self.put(
            "booth.bell",
            "lathe 16 .093,0 .093,.026 .079,.069 .035,.091 .011,.098 .011,.135 .025,.141",
            "brass",
            [x + 0.29, end - 0.741, 1.048],
        );
        for (id, shape, mat, y) in [
            ("case", "cylinder .408 .296 40", "cherry", 0.522),
            ("rim", "cylinder .375 .069 40", "brass", 0.679),
            ("face", "cylinder .328 .023 40", "tile", 0.719),
            ("bead", "torus .321 .012 40 6", "pin", 0.728),
            ("pivot", "cylinder .039 .038 12", "auburn", 0.79),
        ] {
            self.part(
                &format!("clock.{id}"),
                shape,
                mat,
                [x, end - y, 3.024],
                FRONT,
            );
        }
        for j in 0..12 {
            let deg = j as f32 * 30.;
            let (s, c) = deg.to_radians().sin_cos();
            self.part(
                &format!("clock.tick{j}"),
                if j % 3 == 0 {
                    "box .038 .011 .068"
                } else {
                    "box .021 .011 .042"
                },
                "ink",
                [x + s * 0.264, end - 0.736, 3.024 + c * 0.264],
                [0., deg, 0.],
            );
        }
        for (id, shape, angle, r, y) in [
            ("hour", "box .036 .021 .187", -54f32, 0.084, 0.75),
            ("minute", "box .021 .015 .245", 47., 0.111, 0.768),
        ] {
            let (s, c) = angle.to_radians().sin_cos();
            self.part(
                &format!("clock.{id}"),
                shape,
                "night",
                [x + s * r, end - y, 3.024 + c * r],
                [0., angle, 0.],
            );
        }
    }

    fn concourse(&mut self, end: f32) {
        // Continue the path around the corner. The back wall blocks sky leaks
        // in the front shot, with two open cross-platform exits behind the arch.
        self.put(
            "beyond.platform",
            "box 5.8 2.4 .18",
            "patina",
            [0., end + 1.2, -0.09],
        );
        self.put(
            "beyond.ceiling",
            "box 5.8 2.4 .17",
            "night",
            [0., end + 1.2, 3.25],
        );
        self.put(
            "beyond.end",
            "box 5.8 .14 3.26",
            "night",
            [0., end + 2.33, 1.63],
        );
        self.put(
            "beyond.inset",
            "box 2.48 .16 2.44",
            "ink",
            [0., end + 2.198, 1.22],
        );
        self.put(
            "beyond.shadow",
            "box 2.152 .082 2.315",
            "night",
            [0., end + 2.086, 1.1575],
        );
        self.put(
            "beyond.tread",
            "box 2.101 2.16 .016",
            "ink",
            [0., end + 1.08, 0.008],
        );
        for (side, s) in SIDES {
            self.put(
                &format!("beyond.{side}.reveal"),
                "box .124 .209 2.538",
                "ink",
                [s * 1.116, end + 0.102, 1.269],
            );
            self.put(
                &format!("beyond.{side}.column"),
                "lathe 10 .204,0 .204,.31 .155,.41 .155,2.49 .219,2.62 .219,3.17",
                "patina",
                [s * 1.38, end + 1.86, 0.],
            );
            self.put(
                &format!("beyond.{side}.strip"),
                "box .052 2.097 .011",
                "brass",
                [s * 0.934, end + 1.048, 0.0135],
            );
            self.put(
                &format!("beyond.{side}.lamp"),
                "lathe 8 .066,0 .105,.072 .105,.31 .054,.34",
                "accent",
                [s * 1.207, end + 1.862, 1.972],
            );
        }
        // A carriage waits across the platform. Cool glass and dim brass
        // pull the eye beyond the brightly lit foreground arch.
        for (side, s) in SIDES {
            let id = format!("beyond.{side}");
            for (item, shape, mat, x, y, z) in [
                (
                    "door",
                    "box .942 .056 2.174 .024 1",
                    "ink",
                    0.481,
                    2.026,
                    1.087,
                ),
                (
                    "window",
                    "box .698 .058 .883 .022 1",
                    "verdigris",
                    0.481,
                    1.987,
                    1.535,
                ),
                (
                    "pane",
                    "box .637 .03 .81 .012 1",
                    "glass",
                    0.481,
                    1.961,
                    1.535,
                ),
                ("kick", "box .698 .053 .635", "patina", 0.481, 1.987, 0.55),
                ("insert", "box .623 .03 .557", "night", 0.481, 1.961, 0.55),
                (
                    "handrail",
                    "tube .023 8 0,.08,-.216 0,0,-.198 0,0,.198 0,.08,.216",
                    "verdigris",
                    0.098,
                    1.928,
                    1.084,
                ),
                ("sash", "box .658 .017 .03", "ink", 0.481, 1.937, 1.699),
                (
                    "lampTop",
                    "cylinder .115 .057 10",
                    "ink",
                    1.207,
                    1.862,
                    2.268,
                ),
                (
                    "lampBase",
                    "cylinder .115 .051 10",
                    "ink",
                    1.207,
                    1.862,
                    2.012,
                ),
            ] {
                self.put(&format!("{id}.{item}"), shape, mat, [s * x, end + y, z]);
            }
            for j in 0..3 {
                self.put(
                    &format!("{id}.rod{j}"),
                    "box .012 .019 .559",
                    "patina",
                    [s * 0.481 + (j as f32 - 1.) * 0.141, end + 1.937, 1.411],
                );
            }
        }
        self.part(
            "beyond.transom",
            &arch(0.942, 0.246, 0.042, 0.076),
            "verdigris",
            [0., end + 1.986, 2.172],
            FRONT,
        );
        self.part(
            "beyond.crest",
            STAR,
            "patina",
            [0., end + 2.033, 2.291],
            FRONT,
        );
        self.part(
            "beyond.arch",
            &arch(1.188, 0.531, 0.154, 0.19),
            "patina",
            [0., end + 1.84, 2.54],
            FRONT,
        );
    }
    fn luggage(&mut self, end: f32) {
        for (i, (x, y, z, angle, mat)) in [
            (1.777, end - 1.45, 0.201, -11f32, "cherry"),
            (1.838, end - 1.453, 0.568, 8f32, "auburn"),
        ]
        .into_iter()
        .enumerate()
        {
            let (s, c) = angle.to_radians().sin_cos();
            let mut place = |id: &str, shape: &str, material: &str, dx: f32, dy: f32, dz: f32| {
                self.part(
                    &format!("luggage.bag{i}.{id}"),
                    shape,
                    material,
                    [x + c * dx - s * dy, y + s * dx + c * dy, z + dz],
                    [0., 0., angle],
                );
            };
            place("case", "box .975 .545 .365 .048 2", mat, 0., 0., 0.);
            place("welt", "box .991 .551 .024 .01 1", "brass", 0., 0., 0.024);
            place(
                "handle",
                "tube .017 6 -.118,0,0 -.104,-.062,0 .104,-.062,0 .118,0,0",
                "cherry",
                0.,
                -0.271,
                -0.041,
            );
            for (side, sign) in SIDES {
                place(
                    &format!("{side}.strap"),
                    "box .064 .56 .38 .023 1",
                    "ink",
                    sign * 0.29,
                    0.,
                    0.,
                );
                place(
                    &format!("{side}.lock"),
                    "box .098 .032 .106 .013 1",
                    "brass",
                    sign * 0.29,
                    -0.287,
                    0.023,
                );
                place(
                    &format!("{side}.pin"),
                    "box .051 .021 .054",
                    "pin",
                    sign * 0.29,
                    -0.311,
                    0.028,
                );
            }
        }
        self.part(
            "luggage.claim",
            "box .214 .107 .006",
            "ticket",
            [1.721, end - 1.508, 0.755],
            [0., 0., 19.],
        );
    }

    fn locomotive(&mut self, end: f32) {
        // A rolling souvenir of the locomotive in the poster, on the floor
        // below the cashier's ledge. Even a single bay has room for it.
        let x = -1.713;
        let y = end - 1.72;
        for (id, shape, mat, dy, z) in [
            ("base", "box .478 .957 .091 .021 1", "cherry", 0., 0.224),
            ("fender", "box .519 .989 .034", "brass", 0., 0.276),
            ("cab", "box .41 .318 .338 .019 1", "auburn", 0.247, 0.452),
            ("window", "box .348 .321 .156", "night", 0.247, 0.497),
            ("roof", "box .526 .418 .061 .019 1", "enamel", 0.244, 0.654),
            (
                "stack",
                "lathe 12 .064,0 .042,.055 .043,.15 .089,.231 .089,.263",
                "ink",
                -0.275,
                0.512,
            ),
            ("rim", "cylinder .094 .026 12", "brass", -0.275, 0.767),
            (
                "whistle",
                "lathe 8 .049,0 .065,.033 .064,.089 .025,.109",
                "brass",
                -0.02,
                0.512,
            ),
        ] {
            self.put(&format!("train.{id}"), shape, mat, [x, y + dy, z]);
        }
        for (id, shape, mat, dy) in [
            ("engine", "cylinder .151 .528 20", "auburn", -0.159),
            ("collar", "cylinder .159 .033 20", "brass", -0.328),
            ("band", "cylinder .159 .033 20", "brass", -0.114),
            ("door", "cylinder .151 .046 20", "ink", -0.445),
            ("rimFront", "torus .125 .013 20 6", "brass", -0.467),
            ("light", "cylinder .067 .052 12", "opal", -0.475),
        ] {
            self.part(
                &format!("train.{id}"),
                shape,
                mat,
                [x, y + dy, 0.409],
                FRONT,
            );
        }
        for (side, s) in SIDES {
            for i in 0..3 {
                let yy = y + 0.279 * (i as f32 - 1.);
                for (id, shape, mat, offset) in [
                    ("tyre", "cylinder .127 .054 16", "ink", 0.224),
                    ("wheel", "cylinder .101 .019 16", "auburn", 0.26),
                    ("hub", "cylinder .032 .038 10", "brass", 0.272),
                ] {
                    self.part(
                        &format!("train.{side}.{id}{i}"),
                        shape,
                        mat,
                        [x + s * offset, yy, 0.143],
                        [0., 90., 0.],
                    );
                }
            }
            self.put(
                &format!("train.{side}.rod"),
                "box .018 .588 .021",
                "pin",
                [x + s * 0.293, y, 0.15],
            );
            self.put(
                &format!("train.{side}.pillar"),
                "box .035 .031 .149",
                "brass",
                [x + s * 0.103, y + 0.08, 0.497],
            );
        }
        for i in 0..7 {
            self.part(
                &format!("train.guard{i}"),
                "box .026 .025 .145",
                "auburn",
                [x + (i as f32 - 3.) * 0.059, y - 0.499, 0.138],
                [-27., 0., 0.],
            );
        }
    }
}

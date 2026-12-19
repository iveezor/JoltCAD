//! Linked ticket-hall bays. All dimensions are local meters. The entrance at
//! negative Y and the open goal at positive Y both reserve a clear center lane.
use super::{ClockCfg, Kit, arch_extrude};
use std::fmt::Write;

const SIDES: [(&str, f32); 2] = [("left", -1.), ("right", 1.)];
const FRONT: [f32; 3] = [90., 0., 0.];
const STAR: &str =
    "extrude .009 0,.11 .021,.027 .077,0 .021,-.027 0,-.11 -.021,-.027 -.077,0 -.021,.027";
const CHIP: &str = "rust|extrude .009 -.16,0 -.11,-.13 -.08,-.06 .01,-.2 .082,-.035 .22,0 .09,.042 .07,.08 -.14,.053";
const TORN: &str = "tile|extrude .005 -.067,-.062 .067,-.062 .067,.061 -.059,.061 -.071,.037 -.055,.029 -.068,-.007 -.054,-.033";
const PANE: &str = "opal|extrude .022 -.811,-1.073 .811,-1.073 .811,0 .746,.198 .573,.363 .31,.473 0,.512 -.31,.473 -.573,.363 -.746,.198 -.811,0";
const LUNE: &str = "night|extrude .092 .817,0 .791,.14 .709,.258 .578,.371 .411,.451 .209,.508 0,.522 -.209,.508 -.411,.451 -.578,.371 -.709,.258 -.791,.14 -.817,0";
const SPANDREL: &str = "enamel|extrude .33 -2.79,0 -1.08,0 -1.059,.111 -.998,.218 -.898,.317 -.764,.403 -.6,.474 -.414,.527 -.211,.559 0,.57 .211,.559 .414,.527 .6,.474 .764,.403 .898,.317 .998,.218 1.059,.111 1.08,0 2.79,0 2.79,.83 2.55,1.24 2.19,1.65 1.68,1.96 1.10,2.18 .58,2.29 0,2.34 -.58,2.29 -1.10,2.18 -1.68,1.96 -2.19,1.65 -2.55,1.24 -2.79,.83";

const PLAIN_FLOOR_SIDE: &str = "\
stripe|metal|1.14,0,0.008|box .08 2.4 .016
tile0|stone|1.955,-0.8,0.008|box 1.53 .792 .016
tile1|shadow|1.955,0,0.008|box 1.53 .792 .016
tile2|stone|1.955,0.8,0.008|box 1.53 .792 .016";

const PLAIN_WALL: &str = "\
shell|stone|2.86,0,1.75|box .16 2.4 3.5
skirt|roof|2.96,0,0.525|box .08 2.4 1.05
belt|metal|2.96,0,1.105|box .08 2.4 .11
vent|shadow|2.954,0,2.83|box .06 1.69 .53 .023 1
plinth|ink|2.705,0,0.09|box .15 2.39 .18 .016 1
panel|roof|2.745,0,0.62|box .11 2.27 .96 .022 1
rail|metal|2.675,0,1.11|box .21 2.4 .1 .016 1
frame|shadow|2.741,0,2.14|box .09 1.94 1.57 .04 1
glass|ink|2.69,0,2.14|box .04 1.76 1.4
bar|roof|2.66,0,2.14|box .07 .073 1.42
sill|stone|2.635,0,1.385|box .16 2.02 .082 .01 1
fascia|roof|2.72,0,3.255|box .13 2.4 .39
cap|shadow|2.83,0,3.52|box .34 2.4 .16 .02 1
lamp|accent|2.634,0,3.255|box .056 .72 .115 .022 1
slat0|metal|2.987,0,2.7|box .024 1.51 .046
slat1|metal|2.987,0,2.83|box .024 1.51 .046
slat2|metal|2.987,0,2.96|box .024 1.51 .046
post0|shadow|2.69,-1.14,1.74|box .22 .12 3.41 .014 1
post1|shadow|2.69,1.14,1.74|box .22 .12 3.41 .014 1";

const EXIT_SIDE: &str = "\
pier|shadow|1.98,0.13,1.8|box 1.6 .26 3.6
front|roof|1.98,0.298,1.645|box 1.33 .105 3.03 .033 1
foot|ink|1.98,0.355,0.135|box 1.53 .19 .27 .032 1
trim|metal|1.215,0.381,1.405|box .21 .31 2.81 .029 1
glow|accent|1.215,0.551,1.61|box .061 .07 2 .023 1
badge|metal|2.02,0.368,2.1^0,45,0|box .46 .12 .46 .036 1
pin|accent|2.02,0.442,2.1^0,45,0|box .188 .045 .188 .015 1
band|metal|1.96,0.371,0.87|box 1.22 .085 .08";

const EXIT_TOP: &str = "\
lintel|shadow|0,0.13,3.2|box 2.36 .26 .8
awning|roof|0,0.335,2.965|box 3.24 .61 .4 .041 1
signal|accent|0,0.666,2.952|box 2.13 .07 .105 .018 1
crown|metal|0,0.23,3.55|box 5.53 .43 .14 .03 1";

const STATION_MATS: &str = "\
enamel|FFFFFF .07 .56 mossTeal
brass|FFFFFF .41 .34 mossBrass
tile|FFFFFF .06 .38 mossIvory
cherry|FFFFFF 0 .53 mossWood
carpet|FFFFFF 0 .88 mossCarpet
sign|FFFFFF .05 .43 mossSign
poster|FFFFFF 0 .74 mossPoster
ticket|FFFFFF 0 .77 mossTicket
valley|FFFFFF 0 .45 mossValley
patina|2B5352 .18 .51
auburn|762B21 .08 .43
pin|F3C675 .29 .33
opal|FFF0B2 0 .22
night|0D111A 0 .93
glass|254553 .08 .48
verdigris|466269 .36 .47";

const INLAID_STRIP: &str = "\
selvedge|pin|1.14,0,0.008|box .04 2.4 .017
border|cherry|1.208,0,0.008|box .096 2.4 .016
pipe|brass|1.268,0,0.008|box .023 2.4 .018";

const VAULT_ARCHES: &[(&str, f32, f32, f32, f32, f32, &str)] = &[
    ("vault", 1.62, 2.65, 0.11, 2.4, 0., "enamel"),
    ("hoop", 1.716, 2.746, 0.078, 0.161, -0.99, "cherry"),
    ("hoopLip", 1.786, 2.816, 0.027, 0.061, -0.99, "brass"),
    ("batten", 1.718, 2.748, 0.039, 0.063, 0.18, "brass"),
    ("rib", 1.46, 2.49, 0.17, 0.195, -0.99, "cherry"),
    ("cap", 1.43, 2.46, 0.177, 0.047, -1.096, "brass"),
    ("bead", 1.438, 2.468, 0.055, 0.046, -0.884, "pin"),
    ("rosette", 1.582, 2.612, 0.066, 0.04, 0.18, "brass"),
];

const VAULT_RIDGE: &str = "\
ridge|cherry|4.978|box .319 2.4 .094
ridgeCap|brass|5.04|box .181 2.4 .046
spine|cherry|4.814|box .195 2.4 .072
spineGold|pin|4.771|box .029 2.4 .016";

const COL_BOT: &str = "\
base|cherry|0.014|lathe 10 .201,0 .201,.12 .176,.145 .17,.333 .145,.43
shoe|brass|0.32|lathe 10 .184,0 .198,.042 .184,.085 .15,.128";

const COL_TOP: &str = "\
foot|pin|0.5|cylinder .148 .046 12
ring|pin|2.79|cylinder .148 .046 12
capital|brass|2.84|lathe 10 .152,0 .152,.091 .201,.19 .209,.259
head|cherry|3.17|box .437 .375 .164 .016 1
crown|pin|3.257|box .45 .392 .046
reed0|brass|-0.088,-0.098,1.646|cylinder .009 2.31 4
reed1|brass|0,-0.134,1.646|cylinder .009 2.31 4
reed2|brass|0.088,-0.098,1.646|cylinder .009 2.31 4";

const PENDANT: &str = "\
cable|brass|3.876|cylinder .019 .458 6
socket|cherry|3.541|lathe 10 .163,0 .148,.08 .062,.122 .062,.214
shade|brass|3.441|lathe 12 .269,0 .227,.032 .17,.094 .159,.129
glass|opal|3.217|lathe 12 .058,0 .125,.043 .174,.147 .173,.2 .133,.263
band|brass|3.386|cylinder .18 .022 12
finial|brass|3.105|lathe 8 0,0 .065,.09 .073,.13";

const EXTERIOR_A: &str = "\
foot|cherry|2.948,0,0.115|box .084 2.4 .229
skirt|patina|2.923,0,0.641|box .062 2.4 .819
rail|brass|2.949,0,1.05|box .093 2.4 .068
sill|cherry|2.953,0,1.241|box .086 1.886 .084
head|cherry|2.85,0,3.253|box .287 2.4 .186
lip|brass|2.865,0,3.381|box .266 2.4 .051
cross|cherry|2.983,0,2.336|box .025 1.748 .052
sash|cherry|2.977,0,1.911|box .024 1.689 .039";

const EXTERIOR_B: &str = "\
pilaster0|brass|2.948,-1.128,1.709|box .077 .107 2.982
pilaster1|brass|2.948,1.128,1.709|box .077 .107 2.982";

const STATION_WALL_A: &str = "\
shell|enamel|2.86,0,1.66|box .16 2.4 3.32
plinth|cherry|2.705,0,0.089|box .21 2.4 .178
toe|brass|2.695,0,0.195|box .23 2.4 .036
panel|enamel|2.745,0,0.62|box .11 2.27 .96 .022 1
rail|cherry|2.68,0,1.085|box .25 2.4 .09 .012 1
lip|pin|2.67,0,1.153|box .25 2.4 .034
frame|cherry|2.744,0,1.811|box .13 1.86 1.19
glass|valley|2.67,0,1.807|box .036 1.63 1.047
sill|brass|2.669,0,1.247|box .26 1.889 .074 .012 1
fascia|cherry|2.687,0,3.153|box .28 2.4 .207
line|brass|2.665,0,3.06|box .294 2.4 .038
over|pin|2.661,0,3.273|box .299 2.4 .031";

const STATION_WALL_B: &str = "\
mullion0|brass|2.635,-0.81,1.81|box .066 .039 1.075
mullion1|brass|2.635,-0.41,1.81|box .066 .039 1.075
mullion2|brass|2.635,0,1.81|box .066 .039 1.075
mullion3|brass|2.635,0.41,1.81|box .066 .039 1.075
mullion4|brass|2.635,0.81,1.81|box .066 .039 1.075
bar0|brass|2.616,0,1.91|box .074 1.72 .047
bar1|brass|2.616,0,2.346|box .074 1.72 .047";

const STATION_REVEALS: &str = "\
reveal0|cherry|2.669,-0.79,0.638|box .056 .042 .863
reveal1|cherry|2.669,-0.262,0.638|box .056 .042 .863
reveal2|cherry|2.669,0.262,0.638|box .056 .042 .863
reveal3|cherry|2.669,0.79,0.638|box .056 .042 .863";

const MARQUEE_SIDE: &str = "\
pier|enamel|1.935,0.165,1.27|box 1.71 .33 2.54
foot|cherry|1.935,0.381,0.106|box 1.613 .24 .212 .015 1
lining|pin|1.0935,0.29,1.27|box .065 .35 2.54
rail|auburn|1.203,0.352,1.27|box .177 .35 2.54
casing|brass|1.3175,0.403,1.27|box .055 .35 2.54
boss|brass|1.202,0.382,2.45|box .338 .405 .13 .014 1
shoe|cherry|1.202,0.382,0.13|box .34 .45 .26 .022 1
edge|brass|1.202,0.382,0.282|box .344 .454 .052
inset|pin|1.201,0.535,1.323|box .019 .016 1.938
wing0|brass|1.806,0.452,3.72|box 1.323 .18 .063
wing1|brass|1.70,0.452,3.876|box 1.11 .18 .065
wing2|brass|1.558,0.452,4.032|box .828 .18 .083
spark0|pin|1.201,0.549,0.52^90,0,0|extrude .009 0,.11 .021,.027 .077,0 .021,-.027 0,-.11 -.021,-.027 -.077,0 -.021,.027
spark1|pin|1.201,0.549,1.326^90,0,0|extrude .009 0,.11 .021,.027 .077,0 .021,-.027 0,-.11 -.021,-.027 -.077,0 -.021,.027
spark2|pin|1.201,0.549,2.126^90,0,0|extrude .009 0,.11 .021,.027 .077,0 .021,-.027 0,-.11 -.021,-.027 -.077,0 -.021,.027";

const MARQUEE_TOP: &str = "\
canopy|cherry|0,0.479,3.934|box 2.69 .34 1.159 .087 2
trim|brass|0,0.605,3.934|box 2.591 .15 1.047 .052 1
sign|sign|0,0.687,3.934|box 2.477 .031 .943
board|cherry|1.946,0.396,1.897|box 1.13 .14 1.94 .027 1
gilt|brass|1.946,0.439,1.897|box 1.064 .094 1.787
poster|poster|1.946,0.493,1.897|box .981 .017 1.657
hood|brass|1.946,0.511,2.873|box 1.177 .356 .085 .014 1
batten|opal|1.946,0.613,2.818|box 1.002 .077 .046
under|cherry|1.946,0.374,0.603|box 1.186 .088 .513
underPanel|enamel|1.946,0.401,0.603|box 1.108 .06 .429";

const BOOTH: &str = "\
case|cherry|0,0.412,1.758|box 1.166 .238 1.685 .025 1
opening|night|0,0.523,1.744|box 1.022 .078 1.374
counter|cherry|0,0.631,0.997|box 1.275 .613 .104 .022 1
lip|brass|0,0.645,0.968|box 1.289 .613 .024
shelf|brass|0,0.423,0.589|box 1.127 .185 .788 .027 1
panel|enamel|0,0.493,0.589|box 1.03 .067 .633
lintel|brass|0,0.518,2.519|box 1.251 .362 .118 .021 1
shade|cherry|0,0.556,2.619|box 1.189 .439 .074
light|opal|0,0.632,2.451|box .815 .074 .041
grilleTop|brass|0,0.59,2.205|box 1.084 .056 .048
grilleBase|brass|0,0.59,1.469|box 1.084 .056 .061";

const BOOTH_SIDE: &str = "\
post|brass|0.532,0.597,1.047|lathe 10 .052,0 .052,.142 .039,.18 .039,1.2 .061,1.25 .061,1.394
slot|brass|0.368,0.58,1.248|box .32 .051 .391";

const BOOTH_DESK: &str = "\
admit|ticket|-0.19,0.83,1.055^0,0,-12|box .328 .164 .009
bell|brass|0.29,0.741,1.048|lathe 16 .093,0 .093,.026 .079,.069 .035,.091 .011,.098 .011,.135 .025,.141";

const CLOCK_RING: &str = "\
case|cherry|0,0.522,0|cylinder .408 .296 40
rim|brass|0,0.679,0|cylinder .375 .069 40
face|tile|0,0.719,0|cylinder .328 .023 40
bead|pin|0,0.728,0|torus .321 .012 40 6
pivot|auburn|0,0.79,0|cylinder .039 .038 12";

const CONCOURSE_BASE: &str = "\
platform|patina|0,1.2,-0.09|box 5.8 2.4 .18
ceiling|night|0,1.2,3.25|box 5.8 2.4 .17
end|night|0,2.33,1.63|box 5.8 .14 3.26
inset|ink|0,2.198,1.22|box 2.48 .16 2.44
shadow|night|0,2.086,1.1575|box 2.152 .082 2.315
tread|ink|0,1.08,0.008|box 2.101 2.16 .016";

const CONCOURSE_SIDE: &str = "\
reveal|ink|1.116,0.102,1.269|box .124 .209 2.538
column|patina|1.38,1.86,0|lathe 10 .204,0 .204,.31 .155,.41 .155,2.49 .219,2.62 .219,3.17
strip|brass|0.934,1.048,0.0135|box .052 2.097 .011
lamp|accent|1.207,1.862,1.972|lathe 8 .066,0 .105,.072 .105,.31 .054,.34";

const CARRIAGE_SIDE: &str = "\
door|ink|0.481,2.026,1.087|box .942 .056 2.174 .024 1
window|verdigris|0.481,1.987,1.535|box .698 .058 .883 .022 1
pane|glass|0.481,1.961,1.535|box .637 .03 .81 .012 1
kick|patina|0.481,1.987,0.55|box .698 .053 .635
insert|night|0.481,1.961,0.55|box .623 .03 .557
handrail|verdigris|0.098,1.928,1.084|tube .023 8 0,.08,-.216 0,0,-.198 0,0,.198 0,.08,.216
sash|ink|0.481,1.937,1.699|box .658 .017 .03
lampTop|ink|1.207,1.862,2.268|cylinder .115 .057 10
lampBase|ink|1.207,1.862,2.012|cylinder .115 .051 10";

const TRAIN_BASE: &str = "\
base|cherry|0,0,0.224|box .478 .957 .091 .021 1
fender|brass|0,0,0.276|box .519 .989 .034
cab|auburn|0,0.247,0.452|box .41 .318 .338 .019 1
window|night|0,0.247,0.497|box .348 .321 .156
roof|enamel|0,0.244,0.654|box .526 .418 .061 .019 1
stack|ink|0,-0.275,0.512|lathe 12 .064,0 .042,.055 .043,.15 .089,.231 .089,.263
rim|brass|0,-0.275,0.767|cylinder .094 .026 12
whistle|brass|0,-0.02,0.512|lathe 8 .049,0 .065,.033 .064,.089 .025,.109";

const TRAIN_FRONT: &str = "\
engine|auburn|0,-0.159,0|cylinder .151 .528 20
collar|brass|0,-0.328,0|cylinder .159 .033 20
band|brass|0,-0.114,0|cylinder .159 .033 20
door|ink|0,-0.445,0|cylinder .151 .046 20
rimFront|brass|0,-0.467,0|torus .125 .013 20 6
light|opal|0,-0.475,0|cylinder .067 .052 12";

const TRAIN_SIDE: &str = "\
rod|pin|0.293,0,0.15|box .018 .588 .021
pillar|brass|0.103,0.08,0.497|box .035 .031 .149";

// A closed, elliptical band in the XZ plane after a 90 degree pitch.
// The spring position is the origin, so concentric mouldings share a datum.
fn arch(radius: f32, rise: f32, trim: f32, depth: f32) -> String {
    arch_extrude(
        depth,
        16,
        (radius, rise),
        (radius + trim, rise + trim),
        5,
        false,
    )
}

impl Kit<'_> {
    pub(super) fn hall(&mut self, bays: usize, wear: u8, play: bool, lights: bool, accent: &str) {
        self.mat("ink", "101820 .13 .58");
        if wear > 0 {
            self.mat("rust", "834936 .16 .88");
        }
        if play {
            return self.station(bays, wear, lights, accent);
        }
        let end = bays as f32 * 1.2;
        for i in 0..bays {
            let y = -end + (i as f32 + 0.5) * 2.4;
            let bay = format!("b{i}");
            self.floor(&bay, y);
            for (side, sign) in SIDES {
                let wall = format!("{bay}.{side}");
                self.group(&wall)
                    .table([0., y, 0.], [sign, 1., 1.], PLAIN_WALL);
                if wear > 0 && i % 3 != 1 && i.is_multiple_of(2) == (sign < 0.) {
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
            self.pool("goal", [0., end - 1.32, 3.21], "FFC484", 4.5, 3.6);
            let [x, y, z] = self.world([-1.5, 0.93 - end, 2.45]);
            let (range, name) = ((3.6 * self.scale).min(16.8), self.name);
            self.push(format_args!(
                "light {name}.entry {x} {y} {z} {accent} {range} .95"
            ));
        }
    }

    fn floor(&mut self, bay: &str, y: f32) {
        let mut g = self.group(bay);
        g.put("floor", "shadow|box 6 2.4 .18", [0., y, -0.09]);
        // Flush walking surfaces with contrasting inlaid stripes.
        g.put("runner", "roof|box 2.2 2.4 .016", [0., y, 0.008]);
        for (side, sign) in SIDES {
            let pfx = format!("{bay}.{side}");
            self.group(&pfx)
                .table([0., y, 0.], [sign, 1., 1.], PLAIN_FLOOR_SIDE);
        }
        let arrow = "accent|extrude .003 -.32,-.14 0,.05 .32,-.14 .32,0 0,.19 -.32,0";
        self.group(bay).put("arrow", arrow, [0., y, 0.0175]);
    }

    fn damage(&mut self, wall: &str, sign: f32, y: f32, wear: u8, play: bool) {
        let id = format!("{wall}.wear");
        let mut g = self.group(&id);
        // The paint scars and scraps sit on one bay only. Local +Z
        // of the extruded polygon faces the center of the corridor.
        for (j, (dy, z)) in [(-0.78, 0.77), (0.06, 0.98)].into_iter().enumerate() {
            g.rot(
                &format!("chip{j}"),
                CHIP,
                [sign * 2.688, y + dy, z],
                [90., 0., -90. * sign],
            );
        }
        let scraps = if play {
            [
                (1.296, -0.45, 26.),
                (1.339, -0.78, -12.),
                (1.157, -0.21, -24.),
            ]
        } else {
            [(2.24, -0.12, 26.), (1.88, 0.1, -12.), (2.32, 0.48, -24.)]
        };
        let spec = if play {
            "ticket|box .236 .118 .006"
        } else {
            "stone|box .21 .29 .008"
        };
        for (j, (dx, dy, rz)) in scraps.into_iter().enumerate() {
            g.rot(
                &format!("scrap{j}"),
                spec,
                [sign * dx, y + dy, 0.021],
                [0., 0., rz],
            );
        }
        if play {
            g.rot(
                "torn",
                TORN,
                [sign * 1.166, y - 0.71, 0.019],
                [0., 0., -33.],
            );
        }
        if wear == 2 {
            let bspec = if play {
                "cherry|box .07 2.1 .235 .015 1"
            } else {
                "rust|box .07 2.1 .235 .015 1"
            };
            for (j, (z, tilt)) in [(1.89, 15.), (2.38, -12.)].into_iter().enumerate() {
                g.rot(
                    &format!("board{j}"),
                    bspec,
                    [sign * (2.57 - 0.075 * j as f32), y, z],
                    [tilt, 0., 0.],
                );
            }
            let wire = "ink|tube .024 6 0,-1,0 0,-.52,-.43 0,0,-.56 0,.65,-.48 0,1,0";
            g.put("wire", wire, [sign * 2.42, y, 3.33]);
            let (fspec, fpos, frot) = if play {
                (
                    "rust|box .088 .911 .072 .01 1",
                    [sign * 2.286, y - 0.456, 0.052],
                    -11. * sign,
                )
            } else {
                (
                    "rust|box .095 1.21 .086 .01 1",
                    [sign * 1.78, y - 0.48, 0.062],
                    -20. * sign,
                )
            };
            g.rot("fallen", fspec, fpos, [0., 0., frot]);
        }
    }

    fn exit(&mut self, end: f32) {
        // The threshold is open. All goal geometry above the center is > 2.5 m.
        for (side, sign) in SIDES {
            let pfx = format!("exit.{side}");
            let mut g = self.group(&pfx);
            let rz = if sign > 0. { 180. } else { 0. };
            g.rot(
                "corner",
                "metal|extrude .24 0,0 0,.26 .25,.26",
                [1.11 * sign, end - 0.381, 2.55],
                [90., 0., rz],
            );
            g.table([0., end, 0.], [sign, -1., 1.], EXIT_SIDE);
        }
        self.group("exit")
            .table([0., end, 0.], [1., -1., 1.], EXIT_TOP);
    }

    fn station(&mut self, bays: usize, wear: u8, lights: bool, accent: &str) {
        for line in STATION_MATS.lines() {
            let (id, finish) = line.split_once('|').unwrap();
            self.mat(id, finish);
        }
        let end = bays as f32 * 1.2;
        let mut flute = String::from("extrude 2.47");
        for j in 0..32 {
            let r = if j % 2 == 0 { 0.137 } else { 0.119 };
            let a = j as f32 * std::f32::consts::TAU / 32.;
            write!(&mut flute, " {:.5},{:.5}", r * a.cos(), r * a.sin()).unwrap();
        }
        // Precompute bay-shared arch extrusions once rather than per bay/side.
        let vault_shapes: Vec<String> = VAULT_ARCHES
            .iter()
            .map(|&(_, rise, r, trim, depth, _, _)| arch(r, rise, trim, depth))
            .collect();
        let ext_fan = arch(0.805, 0.51, 0.082, 0.043);
        let wall_fan = arch(0.814, 0.519, 0.114, 0.16);
        let wall_ring = arch(0.805, 0.51, 0.035, 0.047);
        for i in 0..bays {
            let y = -end + (i as f32 + 0.5) * 2.4;
            let bay = format!("b{i}");
            self.inlaid_floor(&bay, y);
            self.vault(&bay, y, &vault_shapes);
            for (side, sign) in SIDES {
                let wall = format!("{bay}.{side}");
                self.station_wall(&wall, sign, y, &wall_fan, &wall_ring);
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
                let name = self.name;
                self.push(format_args!("uv {name}.{wall}.glass 1.5 .84 {u} {v}"));
                self.exterior(&wall, sign, y, &ext_fan);
                let (cx, cy) = (sign * 2.49, y - 0.99);
                let mut cg = self.group(&wall);
                cg.table([cx, cy, 0.], [1.; 3], COL_BOT);
                cg.put_s("fluted", "enamel", &flute, [cx, cy, 1.66]);
                cg.table([cx, cy, 0.], [1.; 3], COL_TOP);
                let lp = format!("{wall}.lamp");
                self.group(&lp)
                    .table([sign * 1.863, y, 0.224], [1.; 3], PENDANT);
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
            for (id, pos, color, range, power) in [
                ("goal", [0., end - 1.45, 3.73], "FFCA86", 2.83, 2.75),
                ("entry", [-1.42, 0.93 - end, 2.54], accent, 3.6, 0.98),
                ("window", [-1.88, end - 1.03, 2.26], "FFB55E", 1.89, 2.55),
                ("art", [1.93, end - 1.12, 2.25], "FFCD87", 2.11, 2.1),
                ("beyond", [0.4, end + 1.28, 1.72], "68BCDF", 2.52, 1.43),
            ] {
                self.pool(id, pos, color, range, power);
            }
            for i in 0..bays {
                let side = if i % 2 == 0 { 1. } else { -1. };
                let p = [1.41 * side, -end + 1.2 + 2.4 * i as f32, 2.96];
                self.pool(&format!("globe{i}"), p, "FFCE98", 3.89, 1.93);
            }
        }
    }

    fn pool(&mut self, id: &str, pos: [f32; 3], color: &str, range: f32, power: f32) {
        let [x, y, z] = self.world(pos);
        let (range, name) = ((self.scale * range).min(16.8), self.name);
        self.push(format_args!(
            "light {name}.{id} {x} {y} {z} {color} {range} {power}"
        ));
    }

    fn inlaid_floor(&mut self, bay: &str, y: f32) {
        let mut g = self.group(bay);
        g.put("floor", "ink|box 6 2.4 .18", [0., y, -0.09]);
        g.put("runner", "carpet|box 2.24 2.4 .016", [0., y, 0.008]);
        for (side, s) in SIDES {
            let id = format!("{bay}.{side}");
            let mut sg = self.group(&id);
            sg.table([0., y, 0.], [s, 1., 1.], INLAID_STRIP);
            for row in 0..3 {
                let yy = y + (row as f32 - 1.) * 0.8;
                for col in 0..2 {
                    let p = [s * (1.66 + col as f32 * 0.76), yy, 0.008];
                    sg.put(&format!("tile{row}{col}"), "tile|box .752 .792 .016", p);
                }
                if row < 2 {
                    let p = [s * 2.04, yy + 0.40, 0.019];
                    sg.rot(
                        &format!("inlay{row}"),
                        "patina|box .145 .145 .006",
                        p,
                        [0., 0., 45.],
                    );
                }
            }
            sg.put_s("key", "pin", STAR, [s * 1.205, y, 0.019]);
        }
    }

    fn vault(&mut self, bay: &str, y: f32, shapes: &[String]) {
        let mut g = self.group(bay);
        for (&(id, _, _, _, _, dy, mat), shape) in VAULT_ARCHES.iter().zip(shapes) {
            g.rot_s(id, mat, shape, [0., y + dy, 3.25], FRONT);
        }
        for (i, x) in [-2.29f32, -1.67, -0.61, 0.61, 1.67, 2.29]
            .into_iter()
            .enumerate()
        {
            let z = 3.25 + 1.62 * (1. - (x / 2.65).powi(2)).sqrt() - 0.023;
            let r = [0., (x * 0.27).to_degrees(), 0.];
            g.rot(
                &format!("stringer{i}"),
                "brass|box .065 2.4 .071",
                [x, y, z],
                r,
            );
        }
        g.table([0., y, 0.], [1.; 3], VAULT_RIDGE);
    }

    // Exterior light wells and flashing sit inside the 6 m bay footprint.
    fn exterior(&mut self, wall: &str, s: f32, y: f32, fan: &str) {
        let id = format!("{wall}.outer");
        let mut g = self.group(&id);
        g.table([0., y, 0.], [s, 1., 1.], EXTERIOR_A);
        let turn = [90., 0., s * 90.];
        g.rot_s("fan", "brass", fan, [s * 2.964, y, 2.339], turn);
        g.rot("pane", PANE, [s * 2.948, y, 2.339], turn);
        for (j, (dy, h)) in [
            (-0.832, 1.092),
            (-0.406, 1.521),
            (0., 1.589),
            (0.406, 1.521),
            (0.832, 1.092),
        ]
        .into_iter()
        .enumerate()
        {
            let p = [s * 2.968, y + dy, 1.265 + h / 2.];
            g.put_s(
                &format!("bar{j}"),
                "cherry",
                &format!("box .033 .052 {h}"),
                p,
            );
        }
        g.table([0., y, 0.], [s, 1., 1.], EXTERIOR_B);
        g.rot_s("badge", "brass", STAR, [s * 2.96, y, 0.617], turn);
    }

    fn station_wall(&mut self, wall: &str, s: f32, y: f32, fan: &str, ring: &str) {
        let mut g = self.group(wall);
        g.table([0., y, 0.], [s, 1., 1.], STATION_WALL_A);
        let turn = [90., 0., -s * 90.];
        g.rot_s("fan", "cherry", fan, [s * 2.714, y, 2.339], turn);
        g.rot_s("ringTop", "brass", ring, [s * 2.613, y, 2.339], turn);
        g.rot("lune", LUNE, [s * 2.7, y, 2.339], turn);
        g.table([0., y, 0.], [s, 1., 1.], STATION_WALL_B);
        for (j, dy) in [-0.67, -0.37, 0., 0.37, 0.67].into_iter().enumerate() {
            let dz = 0.51 * (1. - (dy / 0.81f32).powi(2)).sqrt();
            let shape = format!("tube .014 4 0,0,0 0,{dy},{dz}");
            g.put_s(&format!("ray{j}"), "brass", &shape, [s * 2.62, y, 2.34]);
        }
        g.rot(
            "boss",
            "pin|cylinder .104 .071 12",
            [s * 2.574, y, 2.354],
            turn,
        );
        g.table([0., y, 0.], [s, 1., 1.], STATION_REVEALS);
        g.rot_s("star", "brass", STAR, [s * 2.661, y, 0.635], turn);
    }

    fn marquee(&mut self, end: f32) {
        // An unbroken arch opening, capped by stepped wings under the roof.
        let mut g = self.group("exit");
        g.rot("spandrel", SPANDREL, [0., end - 0.165, 2.54], FRONT);
        for (id, r, d, t, mat) in [
            ("lining", 1.061, 0.29, 0.065, "pin"),
            ("arch", 1.115, 0.352, 0.18, "auburn"),
            ("casing", 1.29, 0.403, 0.055, "brass"),
        ] {
            let a = arch(r, 0.57 + r - 1.08, t, 0.35);
            g.rot_s(id, mat, &a, [0., end - d, 2.54], FRONT);
        }
        for i in 0..17 {
            let (sin, cos) = (std::f32::consts::PI * i as f32 / 16.).sin_cos();
            let p = [1.202 * cos, end - 0.536, 2.54 + 0.692 * sin];
            g.put(&format!("bulb{i}"), "opal|sphere .045 8 5", p);
        }
        for (side, s) in SIDES {
            self.group(&format!("exit.{side}"))
                .table([0., end, 0.], [s, -1., 1.], MARQUEE_SIDE);
        }
        let mut g = self.group("exit");
        g.table([0., end, 0.], [1., -1., 1.], MARQUEE_TOP);
        for (row, z) in [3.392, 4.481].into_iter().enumerate() {
            for i in 0..15 {
                let p = [(i as f32 - 7.) * 0.17, end - 0.662, z];
                g.put(&format!("row{row}.lamp{i}"), "opal|sphere .041 8 5", p);
            }
        }
        g.rot_s("medal", "brass", STAR, [1.946, end - 0.438, 0.603], FRONT);
    }

    fn booth(&mut self, end: f32) {
        let x = -1.978;
        let mut g = self.group("booth");
        g.table([x, end, 0.], [1., -1., 1.], BOOTH);
        for j in 0..7 {
            let p = [x + (j as f32 - 3.) * 0.14, end - 0.539, 0.589];
            g.put(&format!("slim{j}"), "cherry|box .036 .021 .613", p);
        }
        for j in 0..11 {
            let off = (j as f32 - 5.) * 0.101;
            let pb = [x + off, end - 0.589, 1.957];
            g.put(&format!("bar{j}"), "brass|cylinder .014 .974 6", pb);
            if j % 2 == 0 {
                let po = [x + off, end - 0.603, 2.208];
                g.put(&format!("boss{j}"), "pin|sphere .029 8 4", po);
            }
            if j < 9 {
                for (side, s) in SIDES {
                    let pw = [x + off + 0.101, end - 0.594, 1.838];
                    let id = format!("{side}.wire{j}");
                    g.rot(&id, "pin|cylinder .006 .749 5", pw, [0., s * 15.9, 0.]);
                }
            }
        }
        for (side, s) in SIDES {
            self.group(&format!("booth.{side}"))
                .table([x, end, 0.], [s, -1., 1.], BOOTH_SIDE);
        }
        self.group("booth")
            .table([x, end, 0.], [1., -1., 1.], BOOTH_DESK);
        self.group("clock")
            .rtable([x, end, 3.024], [1., -1., 1.], FRONT, CLOCK_RING);
        let hands = [
            ("hour", "night|box .036 .021 .187", -54., 0.084, end - 0.75),
            (
                "minute",
                "night|box .021 .015 .245",
                47.,
                0.111,
                end - 0.768,
            ),
        ];
        self.clock_face(
            "clock",
            ClockCfg {
                cx: x,
                cz: 3.024,
                tr: 0.264,
                ty: end - 0.736,
                major: "ink|box .038 .011 .068",
                minor: "ink|box .021 .011 .042",
                hands,
            },
        );
    }

    fn concourse(&mut self, end: f32) {
        // Continue the path around the corner. The back wall blocks sky leaks
        // in the front shot, with two open cross-platform exits behind the arch.
        self.group("beyond")
            .table([0., end, 0.], [1.; 3], CONCOURSE_BASE);
        for (side, s) in SIDES {
            self.group(&format!("beyond.{side}"))
                .table([0., end, 0.], [s, 1., 1.], CONCOURSE_SIDE);
        }
        // A carriage waits across the platform. Cool glass and dim brass
        // pull the eye beyond the brightly lit foreground arch.
        for (side, s) in SIDES {
            let id = format!("beyond.{side}");
            let mut g = self.group(&id);
            g.table([0., end, 0.], [s, 1., 1.], CARRIAGE_SIDE);
            for j in 0..3 {
                let p = [s * 0.481 + (j as f32 - 1.) * 0.141, end + 1.937, 1.411];
                g.put(&format!("rod{j}"), "patina|box .012 .019 .559", p);
            }
        }
        let mut g = self.group("beyond");
        let t = arch(0.942, 0.246, 0.042, 0.076);
        let a = arch(1.188, 0.531, 0.154, 0.19);
        g.rot_s("transom", "verdigris", &t, [0., end + 1.986, 2.172], FRONT);
        g.rot_s("crest", "patina", STAR, [0., end + 2.033, 2.291], FRONT);
        g.rot_s("arch", "patina", &a, [0., end + 1.84, 2.54], FRONT);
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
            let pfx = format!("luggage.bag{i}");
            let mut g = self.group(&pfx);
            g.rot_s(
                "case",
                mat,
                "box .975 .545 .365 .048 2",
                [x, y, z],
                [0., 0., angle],
            );
            let mut place = |id: &str, spec: &str, dx: f32, dy: f32, dz: f32| {
                let p = [x + c * dx - s * dy, y + s * dx + c * dy, z + dz];
                g.rot(id, spec, p, [0., 0., angle]);
            };
            place("welt", "brass|box .991 .551 .024 .01 1", 0., 0., 0.024);
            let handle = "cherry|tube .017 6 -.118,0,0 -.104,-.062,0 .104,-.062,0 .118,0,0";
            place("handle", handle, 0., -0.271, -0.041);
            for (side, sign) in SIDES {
                let dx = sign * 0.29;
                place(
                    &format!("{side}.strap"),
                    "ink|box .064 .56 .38 .023 1",
                    dx,
                    0.,
                    0.,
                );
                place(
                    &format!("{side}.lock"),
                    "brass|box .098 .032 .106 .013 1",
                    dx,
                    -0.287,
                    0.023,
                );
                place(
                    &format!("{side}.pin"),
                    "pin|box .051 .021 .054",
                    dx,
                    -0.311,
                    0.028,
                );
            }
        }
        let p = [1.721, end - 1.508, 0.755];
        self.group("luggage")
            .rot("claim", "ticket|box .214 .107 .006", p, [0., 0., 19.]);
    }

    fn locomotive(&mut self, end: f32) {
        // A rolling souvenir of the locomotive in the poster, on the floor
        // below the cashier's ledge. Even a single bay has room for it.
        let (x, y) = (-1.713, end - 1.72);
        let mut g = self.group("train");
        g.table([x, y, 0.], [1.; 3], TRAIN_BASE);
        g.rtable([x, y, 0.409], [1.; 3], FRONT, TRAIN_FRONT);
        for (side, s) in SIDES {
            let pfx = format!("train.{side}");
            let mut sg = self.group(&pfx);
            for i in 0..3 {
                let yy = y + 0.279 * (i as f32 - 1.);
                for (id, spec, off) in [
                    ("tyre", "ink|cylinder .127 .054 16", 0.224),
                    ("wheel", "auburn|cylinder .101 .019 16", 0.26),
                    ("hub", "brass|cylinder .032 .038 10", 0.272),
                ] {
                    let p = [x + s * off, yy, 0.143];
                    sg.rot(&format!("{id}{i}"), spec, p, [0., 90., 0.]);
                }
            }
            sg.table([x, y, 0.], [s, 1., 1.], TRAIN_SIDE);
        }
        let mut g = self.group("train");
        for i in 0..7 {
            let p = [x + (i as f32 - 3.) * 0.059, y - 0.499, 0.138];
            g.rot(
                &format!("guard{i}"),
                "auburn|box .026 .025 .145",
                p,
                [-27., 0., 0.],
            );
        }
    }
}

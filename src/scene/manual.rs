//! The manual that opens a session: every command and the craft guides, cut
//! down to one job when the client says what it is about to make.
use super::capabilities::{groups, matches};
use super::{coat, details, dress, script, style};

/// What `workspace WORDS` may name, with everyday words for each.
const SUBJECTS: &[(&str, &str)] = &[
    (
        "person",
        "people human humanoid man woman girl boy character hero figure soldier knight wizard guard villager npc",
    ),
    (
        "animal",
        "creature monster beast pet mount bird insect fish reptile bug",
    ),
    (
        "land",
        "landscape nature outdoor outdoors terrain plant tree forest diorama island garden beach environment map world level village town city street lobby desert jungle",
    ),
    (
        "vehicle",
        "car truck ship boat plane aircraft spaceship tank train bike",
    ),
    ("machine", "device gadget electronics instrument mech robot"),
    ("weapon", "gun sword bow axe armor armour shield"),
    ("prop", "object item furniture tool toy food hardware"),
    ("building", "house tower castle architecture bridge ruin"),
    ("room", "interior indoor shop kitchen"),
    ("clip", "animation animated moving rig rigged motion"),
];
/// Commands that only some jobs need.
const ONLY: &[(&str, &str)] = &[
    (
        "person animal",
        "body autorig moves hold reach fur hair sculptlayer sculptstroke",
    ),
    (
        "person animal clip",
        "joint bind skin unbind clip key track strain pack rig clips keys play pose rest swing pulse",
    ),
    ("clip machine vehicle", "datum turnabout"),
    (
        "land",
        "tree rock terrain plant grass litter drop ground mist",
    ),
    ("land building room", "building"),
    ("land building", "scatter settle"),
    ("person building room land vehicle", "hem"),
    ("", "import ship photo array sweep"),
];

/// The job behind the words after `workspace`. A manual for everything has no
/// subjects: nothing said, or nothing known in it.
#[derive(Default)]
struct Job<'a> {
    subjects: Vec<&'static str>,
    style: Option<style::Style>,
    bodies: Vec<&'a str>,
}
impl<'a> Job<'a> {
    fn new(words: &'a str) -> Self {
        let mut job = Self::default();
        for word in words.split([' ', ',', '|']).filter(|w| !w.is_empty()) {
            let one = word.strip_suffix('s').unwrap_or(word);
            let known = |w: &str| w == word || w == one;
            let subject = SUBJECTS
                .iter()
                .find(|s| known(s.0) || s.1.split(' ').any(known));
            if let Some((name, _)) = subject {
                job.subjects.push(name);
            }
            if let Some(kind) = script::body_kind(word).or(script::body_kind(one)) {
                job.bodies.push(kind);
                job.subjects
                    .push(if kind == "human" { "person" } else { "animal" });
            } else if subject.is_none() && job.style.is_none() {
                job.style = style::Style::parse(word);
            }
        }
        job
    }
    fn whole(&self) -> bool {
        self.subjects.is_empty()
    }
    fn wants(&self, tags: &str) -> bool {
        self.whole() || tags.split(' ').any(|t| self.subjects.contains(&t))
    }
    fn left_out(&self, line: &str) -> bool {
        if self.whole() {
            return false;
        }
        let verb = |verbs: &str| verbs.split(' ').any(|v| matches(line, v));
        if matches(line, "facets") {
            return self.style != Some(style::Style::LowPoly);
        }
        ONLY.iter()
            .any(|(tags, verbs)| verb(verbs) && !self.wants(tags))
    }
}

/// Worked lines for the jobs that raise the most questions: who needs them,
/// the job, the commands. A test runs them.
const EXAMPLES: &[(&str, &str, &str)] = &[
    (
        "",
        "many parts, no two alike",
        "mat oak 8A6A42 0 .7;mat ash A08058 0 .7;def plank(i) { let h=1.5-.006*(i-5)**2+rnd(.02);box wall.{i} {.156+rnd(.001)} {.03+rnd(.004)} {h} .004 2 @{i*.154},0,{h/2} ^0,{rnd(.2)},0 :{pick(oak,ash)} };for i in 0..11 { plank(i) };for j,z in [[0,.35],[1,1.05]] { box rail.{j} 1.66 .04 .1 .005 @.77,.03,{z} :ash }",
    ),
    (
        "animal person",
        "furry animal from a finished body",
        "body rex dog h=.55 build=.9 main=8a4a24 ear_drop=1;autorig rex,rex.* quadruped;moves Idle,Walk",
    ),
    (
        "prop machine vehicle weapon",
        "painted case with chips and a label",
        "box case .8 .3 .9 .03 3 @0,0,.45;coat case worn-paint tint=2F5D50;shader case mask=step(abs(o.z-.28),.05)*(1-chips(.35)) color=#e8dcc0;print case from=front at=0,-.15,.42 size=.5,.25 wear=.3 <svg viewBox='0 0 200 100'><rect x='2' y='2' width='196' height='96' rx='10' fill='#e8dcc0' stroke='#1d1a16' stroke-width='4'/><path d='M14 70L44 22L74 70Z' fill='#c8371f'/><text x='84' y='50' font-size='30' font-weight='900'>PEAK</text><text x='84' y='72' font-size='15' letter-spacing='2'>COFFEE CO.</text></svg>",
    ),
    (
        "land building",
        "a whole map with a street, then ship Town engine=roblox",
        "terrain land hills size=140 height=7 pond=8,34,9 path=-65,-12/0,-4/65,-14:5;building a cottage;building b timber tint=d8c9a8;scatter a.*,b.* homes on=land count=9 along=-65,-12/0,-4/65,-14:5 gap=4;tree oak oak height=7;rock stone boulder size=1.5;scatter oak trees on=land count=40 gap=3;scatter stone stones on=land count=25",
    ),
    (
        "building room",
        "house from kit parts",
        "mat wall D9C7A3 0 .85;mat oak 6E4526 0 .7;extrude house 2.4 -1.5,0 1.5,0 1.5,1.9 0,3.4 -1.5,1.9 @0,0,0 ^90,0,0 :wall;detail r1 shingles at=.86,0,2.54 face=1,0,1 w=2.8 h=2.5 free=1;detail r2 shingles at=-.86,0,2.54 face=-1,0,1 w=2.8 h=2.5 free=1 seed=2;detail d door style=arched at=0,-1.2,1 w=.95 :oak;detail win window at=-.95,-1.2,1.1/.95,-1.2,1.1 w=.55 lit=1 :oak;detail b beam at=-1.45,-1.2,1.95/1.45,-1.2,1.95 w=.13 :oak;detail lamp lantern at=.62,-1.2,1.6 w=.16;coat * keep wear=.35 grime=.3 moss=.25",
    ),
    (
        "vehicle machine",
        "vehicle on kit wheels",
        "mat red B5402B 0 .4;loft hood smooth .75:.42,-1.6:.42,.1:-.42,.1:-.42,-1.6 1.2:.4,-1.58:.4,.1:-.4,.1:-.4,-1.58 1.38:.3,-1.5:.3,.1:-.3,.1:-.3,-1.5 :red;box chassis .65 1 .22 .04 @0,.42,.79 :red;cylinder axle .115 1.7 12 @0,.75,.8 ^0,90,0;detail back wheel at=.85,.75,.8/-.85,.75,.8 face=left w=1.6 h=.5 style=tractor :red;detail ex exhaust at=.2,-.9,1.38 w=.12 h=.9;detail eyes lamp at=.25,-1.6,1.15/-.25,-1.6,1.15 w=.16 lit=1;detail gr grille at=0,-1.6,.92 w=.5 h=.22 on=hood;coat hood worn-paint tint=B5402B",
    ),
    (
        "person building room land vehicle",
        "cloth, wing or panel",
        "sheet flag .01 0,0,2/.5,.08,2/1,0,2 0,.03,1.6/.5,.12,1.6/1,.05,1.6 0,0,1.2/.5,.06,1.2/1,-.04,1.2;dress flag fabric tint=A03040;hem flag style=leaves tint=E6C46A",
    ),
    (
        "",
        "hollow round, glass, lacquer",
        "lathe cup 32 0,0 .05,0 .05,.1 .045,.1 .045,.005 0,.005;mat glass E8F4FF 0 .05;finish glass transmission=1 ior=1.45 thickness=.004;paint cup glass;mat lacquer A01818 0 .3;finish lacquer coat=1 coat_rough=.05",
    ),
    (
        "",
        "row of linked copies, a hole, letters",
        "cylinder post .04 1 16 @0,0,.5;pattern post row line 5 .4 0 0;box wall 1 .1 1 .01 @0,1,.5;cylinder hole .2 .3 32 @0,1,.5 ^90,0,0;boolean wall difference hole;text sign .6 .12 .02 OPEN @0,.94,.9 ^90,0,0",
    ),
];

/// Groups for special jobs. The manual names their verbs and writes out the
/// ones most builds can use. A wrong call answers with the signature.
const SPECIAL: &[&str] = &[
    "topology",
    "texturing",
    "kinematics",
    "profiles",
    "paths",
    "organics",
    "sculpt",
    "assemblies",
    "light-fx",
    "inspection",
    "layers",
    "motion-lod",
    "compute",
    "offline",
];
const WRITTEN: &[&str] = &[
    "fillet",
    "swing",
    "pulse",
    "sculptlayer",
    "sculptstroke",
    "datum",
    "turnabout",
];

/// Commands of other groups that builds hardly ever need: named only.
const RARE: &[&str] = &[
    "gear",
    "card",
    "subdivide",
    "character",
    "weights",
    "pin",
    "unpin",
    "unkey",
    "reduce",
    "drift",
    "match",
    "joinclip",
    "packs",
    "lighting",
    "panel",
    "hologram",
    "particles",
    "beam",
    "wave",
    "fx",
    "fxcheck",
    "fxfocus",
    "fxedit",
    "asset",
    "unfx",
    "effects",
    "assets",
    "pbr",
    "pbrcheck",
    "subsurface",
    "cameras",
    "bake",
    "maps",
    "wear",
    "uv",
    "deform",
    "kit",
    "mascot",
    "viewpoint",
    "links",
    "unlink",
    "socket",
    "sockets",
    "snap",
    "unsnap",
    "loops",
    "region",
    "region_info",
    "offset",
    "unregion",
    "capabilities",
    "paintmap",
    "seamcheck",
    "trim",
    "uvflip",
    "glb_check",
    "studio_check",
    "build",
    "trace",
    "lod",
    "shots",
    "accept",
    "source",
    "changes",
    "receipt",
    "studio",
    "uvkit",
    "frames",
    "redo",
    "clear",
    "shells",
    "viewpaint",
    "viewkit",
    "finish_info",
    "icon",
    "film",
];

const START: &str = "Everything needed to build is in this reply: each command line is the whole signature and the guides are written out, so build next instead of calling help. A new build fits one batch: start style NAME;every shape;every surface;wear;stylecheck with preview=photo. Look, then send only corrections. Every call sends the whole conversation again, so put the fixes for one look and the next preview into the same call and ask nothing the last reply holds: 6 to 12 calls make a finished asset. Finish in one call: export NAME.glb;done. Its reply is read back from the written file, nothing else needs checking. Known mistakes are mended and named in the reply. mesh takes x,y,z without uv.\n";
const LAYOUT: &str = "One command does it: body for an animal or person, tree rock terrain grass plant scatter for nature, building for a walk-in house (scatter along= lines a street with them), autorig then moves for a character with clips, swing and pulse for other rigs, coat for finished materials, shader for formula patterns, carve for bark, rock and cliffs, print for SVG artwork, fur and hair, detail for hardware, machinery, buildings, props, eyes, horns, hands, weapons and armor, ship for engine files (engine=roblox: a whole map with collision and spawn), budget last for any triangle limit.\nMany commands take part lists: a,b*,*.leg. pattern layouts: line total dx dy dz | grid nx ny dx dy [dz] | ring total [arc [cx,cy,cz]] | path total x,y,z ... ; copies are dest.1, dest.2; the source is the first.\n";

/// Every command, most with their whole signature, in one block. AI clients
/// commonly spend a dozen or more calls paging through `capabilities GROUP`
/// before building anything; sending this once with the first workspace reply
/// removes that round trip entirely without touching the scene. Words such as
/// `realistic vehicle` leave out what that job does not need.
pub fn manual(words: &str) -> String {
    let job = Job::new(words);
    let mut out = String::with_capacity(40 << 10);
    out.push_str(START);
    out.push_str(LAYOUT);
    out.push_str(&format!(
        "dress recipes: {}\ncoat looks: {}\n",
        dress::names(),
        coat::looks()
    ));
    out.push_str("craft: ");
    out.push_str(&style::craft(|tags| tags.is_empty() || job.wants(tags)));
    out.push_str("\nstyle guides (style NAME sends the same text):\n");
    match job.style {
        Some(one) => out.push_str(&style::guide_line(one)),
        None => out.push_str(style::guides()),
    }
    out.push_str("examples:\n");
    for (tags, name, code) in EXAMPLES {
        if tags.is_empty() || job.wants(tags) {
            out.push_str(&format!("  {name}: {code}\n"));
        }
    }
    let mut index = String::new();
    let mut left = vec![];
    for g in groups() {
        let special = SPECIAL.contains(&g.id);
        let short = |line: &&str| {
            let among = |list: &[&str]| list.iter().any(|v| matches(line, v));
            (special && !among(WRITTEN)) || among(RARE)
        };
        let (named, whole): (Vec<_>, Vec<_>) = g.commands().partition(short);
        let verb = |line: &str| line.split_whitespace().next().unwrap().to_owned();
        if !named.is_empty() {
            let mut verbs: Vec<_> = named.iter().map(|l| verb(l)).collect();
            verbs.dedup();
            index += &format!("  {}: {}\n", g.id, verbs.join(" "));
        }
        let (away, whole): (Vec<_>, Vec<_>) = whole.into_iter().partition(|l| job.left_out(l));
        left.extend(away.into_iter().map(verb));
        if !whole.is_empty() {
            out.push_str(g.id);
            out.push_str(":\n");
        }
        for line in whole {
            out.push_str("  ");
            if matches(line, "detail") {
                out.push_str(&details::written(|tags| tags.is_empty() || job.wants(tags)));
            } else {
                out.push_str(line);
            }
            out.push('\n');
            if matches(line, "body") && !job.bodies.is_empty() {
                out.push_str("  ");
                out.push_str(&script::bodies(&job.bodies));
                out.push('\n');
            }
        }
    }
    if job.whole() {
        out.push_str("for special jobs (help VERB VERB .. in one call writes them out):\n");
        out.push_str(&index);
    } else {
        left.dedup();
        out.push_str(&format!(
            "left out, not usual for this job (help VERB VERB .. in one call writes them out): {}\nmore by group: capabilities {}\n",
            left.join(" "),
            SPECIAL.join("|")
        ));
    }
    out.push_str("\nhelp TOPIC only for jobs that need it: shader (surfaces to adapt) print (artwork to adapt) fur photo voxel pixel psx acting clarity map mascot texture trim pbr camera kit fx game motion atlas optimize effects shots build finish.");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Scene;
    use std::path::Path;
    #[test]
    fn manual_examples_run_and_look_sound() {
        for (_, job, code) in EXAMPLES {
            let (scene, _, reply) = Scene::default()
                .batch(&format!("{code};mistakes;require"), Path::new("."))
                .unwrap_or_else(|e| panic!("{job}: {e}"));
            assert!(scene.is_some(), "{job}: {reply}");
            assert!(!reply.contains("mended"), "{job}: {reply}");
            assert!(reply.contains("mistakes=0 "), "{job}: {reply}");
        }
        let all = manual("").len();
        assert!(all < 42_000, "{all} bytes");
    }
    #[test]
    fn a_job_gets_a_shorter_manual() {
        let all = manual("");
        assert_eq!(all, manual("something nobody knows"));
        for (words, has, not) in [
            ("realistic vehicle", "  detail ID KIND", "\n  tree ID"),
            ("cartoon land", "\n  tree ID", "\n  autorig id"),
            ("semi tiger clip", "mane=1", "\n  terrain ID"),
            ("lowpoly soldiers", "wear=trench", "Vehicle: a door"),
            ("lowpoly prop", "\n  facets S", "  realistic: "),
        ] {
            let text = manual(words);
            assert!(text.contains(has), "{words}: {has}");
            assert!(!text.contains(not), "{words}: {not}");
            assert!(text.len() < all.len() * 4 / 5, "{words}: {}", text.len());
        }
        // Whatever is left out is named.
        let short = manual("realistic prop");
        for g in groups() {
            for line in g.commands() {
                let verb = line.split_whitespace().next().unwrap();
                let named = |t: &str| t.split_whitespace().any(|w| w == verb);
                assert!(
                    named(&short)
                        || !named(&all)
                        || SPECIAL.contains(&g.id)
                        || RARE.contains(&verb),
                    "{verb}"
                );
            }
        }
        // A reduced build has no commands for brushes and photos.
        let full = cfg!(all(
            feature = "sculpt",
            any(feature = "gpu", feature = "reference")
        ));
        for (_, verbs) in ONLY.iter().filter(|_| full) {
            for v in verbs.split(' ') {
                assert!(
                    groups().flat_map(|g| g.commands()).any(|l| matches(l, v)),
                    "{v}"
                );
            }
        }
    }
}

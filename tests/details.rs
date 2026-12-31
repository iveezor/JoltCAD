//! Exercise the journal, including the same structural audit as require.
use glam::{DVec3, Vec3};
use joltcad::{Draw, Scene};
use std::{collections::HashMap, path::Path, time::Instant};

const KINDS: [(&str, usize, usize); 28] = [
    ("screw", 60, 110),
    ("bolt", 50, 90),
    ("rivet", 45, 80),
    ("washer-stack", 85, 140),
    ("knob", 260, 420),
    ("dial", 280, 460),
    ("button", 150, 260),
    ("keypad", 380, 760),
    ("switch", 140, 240),
    ("lever", 220, 360),
    ("handle", 180, 320),
    ("t-handle", 260, 440),
    ("latch", 260, 440),
    ("hinge", 220, 380),
    ("lock", 140, 240),
    ("vent", 180, 340),
    ("grille", 220, 550),
    ("fan", 520, 860),
    ("gauge", 260, 420),
    ("lamp", 460, 780),
    ("port", 220, 380),
    ("cable", 280, 480),
    ("hose", 340, 580),
    ("clamp", 160, 280),
    ("buckle", 240, 420),
    ("foot", 180, 280),
    ("caster", 420, 680),
    ("plug", 180, 320),
];
const WALL: &str = "box wall 1 .1 1 @0,.05,0";
fn build(code: &str) -> Scene {
    Scene::default()
        .batch(code, Path::new("."))
        .unwrap_or_else(|e| panic!("{code}: {e}"))
        .0
        .unwrap()
}
fn parts(s: &Scene) -> Vec<(String, Draw)> {
    s.selected("d.*").unwrap()
}
fn detail(kind: &str, args: &str) -> String {
    let at = if matches!(kind, "cable" | "hose") {
        "-.2,-.004,0/.2,.003,0"
    } else {
        "0,-.003,0"
    };
    format!("{WALL};detail d {kind} at={at} {args};require")
}
fn faces(s: &Scene) -> usize {
    parts(s).iter().map(|d| d.1.mesh.indices.len() / 3).sum()
}
fn points(d: &Draw) -> impl Iterator<Item = Vec3> + '_ {
    d.mesh
        .positions
        .iter()
        .map(|&p| d.matrix.transform_point3(Vec3::from(p)))
}

/// Check each disconnected shell, including small pins inside a larger case.
/// A single volume over the whole object could hide an inverted component.
fn outward(d: &Draw, name: &str) {
    let m = &d.mesh;
    let mut adjacent = vec![Vec::new(); m.indices.len() / 3];
    let mut edges = HashMap::<_, usize>::new();
    let mut volumes = vec![];
    for (f, t) in m.indices.as_chunks::<3>().0.iter().enumerate() {
        let p = t.map(|i| Vec3::from(m.positions[i as usize]).as_dvec3());
        let [a, b, c] = p;
        let normal = (b - a).cross(c - a);
        assert!(normal.length() > 0., "{name} degenerate");
        volumes.push(a.dot(b.cross(c)));
        for i in 0..3 {
            let key = |v: DVec3| v.to_array().map(|a| if a == 0. { 0 } else { a.to_bits() });
            let (x, y) = (key(p[i]), key(p[(i + 1) % 3]));
            if let Some(other) = edges.remove(&(y, x)) {
                adjacent[f].push(other);
                adjacent[other].push(f);
            } else {
                assert!(edges.insert((x, y), f).is_none(), "{name} repeated edge");
            }
            let n = Vec3::from(m.normals[t[i] as usize]);
            assert!(
                (n.length() - 1.).abs() < 1e-4 && n.as_dvec3().dot(normal) > 0.,
                "{name} normal {n} on {p:?}"
            );
        }
    }
    assert!(edges.is_empty(), "{name} open");
    let mut seen = vec![false; volumes.len()];
    for f in 0..seen.len() {
        if seen[f] {
            continue;
        }
        let mut todo = vec![f];
        let mut volume = 0.;
        while let Some(i) = todo.pop() {
            if std::mem::replace(&mut seen[i], true) {
                continue;
            }
            volume += volumes[i];
            todo.extend_from_slice(&adjacent[i]);
        }
        assert!(volume > 0., "{name} inverted shell {f}");
    }
}

#[test]
fn catalogue_is_closed_seated_and_repeatable() {
    let help = joltcad::help(Some("detail")).unwrap();
    assert!(help.len() < 340 + 75 * help.matches("; ").count());
    let (_, _, q) = Scene::default()
        .batch("detail kinds", Path::new("."))
        .unwrap();
    assert_eq!(q.trim(), help);
    for (kind, min, max) in KINDS {
        assert!(help.contains(kind));
        let code = detail(kind, "");
        let s = build(&code);
        let again = build(&code);
        assert!(
            s.glb(None).unwrap() == again.glb(None).unwrap(),
            "{kind} export differs"
        );
        let low = build(&detail(kind, "lod=low"));
        let (n, l) = (faces(&s), faces(&low));
        println!("{kind} {n}/{l}");
        assert!((min..=max).contains(&n), "{kind}: {n}");
        assert!(l < n && l * 10 <= n * 7, "{kind}: {l}/{n}");
        assert!(parts(&s).len() <= 5);
        for ((id, d), (id2, e)) in parts(&s).iter().zip(parts(&again)) {
            let name = format!("{kind} {id}");
            assert_eq!(*id, id2);
            assert_eq!(d.matrix, e.matrix);
            assert_eq!(d.mesh.positions, e.mesh.positions);
            assert_eq!(d.mesh.indices, e.mesh.indices);
            assert_eq!(d.mesh.normals, e.mesh.normals);
            assert_eq!(d.mesh.uvs, e.mesh.uvs);
            for (tex, other) in d.mat.textures().zip(e.mat.textures()) {
                assert_eq!(tex.rgb.len(), other.rgb.len());
                assert!(tex.rgb == other.rgb, "{name} texture changed");
            }
            outward(d, &name);
        }
        for scene in [&s, &low] {
            let drawings = parts(scene);
            let wall = drawings
                .iter()
                .flat_map(|(_, d)| points(d))
                .map(|p| p.y)
                .fold(f32::NEG_INFINITY, f32::max);
            assert!(wall.abs() < 1e-6, "{kind} y={wall}");
            if matches!(kind, "gauge" | "dial" | "keypad") {
                assert!(drawings.iter().any(|d| {
                    d.1.mat
                        .texture
                        .as_ref()
                        .is_some_and(|t| t.width >= 512 && t.rgb.iter().max() > t.rgb.iter().min())
                }));
            }
            if matches!(kind, "lamp" | "gauge") {
                assert!(
                    scene.selected("d.glass").unwrap()[0]
                        .1
                        .mat
                        .finish
                        .as_ref()
                        .unwrap()
                        .transmission
                        > 0.9
                );
            }
        }
    }
}

#[test]
fn variants() {
    for row in [
        "screw style=slot finish=dark angle=45",
        "screw style=dome",
        "screw style=hex recess=0",
        "bolt style=socket nut=1",
        "bolt style=flange finish=main angle=15",
        "rivet style=solid paint=1",
        "rivet style=flush",
        "washer-stack split=1 nut=1 finish=dark",
        "knob style=drum ribs=12 cap=dark",
        "knob style=chickenhead ribs=0 angle=72",
        "dial style=flat steps=12 arc=360 labels=A,B,C,D,E,F,G,H,I,J,K,L",
        "dial steps=24 angle=36",
        "button style=estop lit=1 pressed=1",
        "button style=guarded shape=square",
        "button style=projecting",
        "keypad cols=4 lit=1 style=flush",
        "keypad rows=2 cols=2 h=.055 labels=GO,UP,DN,OFF",
        "switch state=mid style=flat guard=1",
        "switch state=down style=paddle boot=1",
        "lever style=tbar gate=bare angle=-23",
        "lever style=paddle gate=boot h=.1",
        "handle style=flat grip=0 flange=1",
        "handle style=recessed d=.03",
        "t-handle style=surface lock=0 open=1 turn=90",
        "latch open=1 padlock=1 style=rubber",
        "latch style=blade h=.1",
        "hinge angle=90 knuckles=3 style=strap",
        "hinge angle=180 style=weld knuckles=7",
        "lock style=quarterturn escutcheon=1 turn=90",
        "lock style=tubular finish=dark",
        "vent slats=12 angle=25 dir=up frame=flush",
        "grille style=holes",
        "grille style=mesh shape=round frame=flush count=5",
        "fan blades=9 guard=stamped spin=42 shape=round",
        "fan blades=5 guard=none",
        "gauge value=.34 unit=TEMP mount=bottom lit=1",
        "gauge unit=PSI labels=0,1,2,3,4,5,6,7,8,9,10",
        "lamp lit=0 style=rect hood=1 guard=1",
        "lamp style=beacon",
        "port flange=round pins=7",
        "port style=bnc pins=3",
        "port style=usb cap=1",
        "cable style=ribbed color=accent boots=start sag=.01",
        "cable style=coiled boots=none",
        "hose elbow=45 style=braided",
        "hose elbow=90 armor=1",
        "clamp style=pclip bolts=screw standoff=.003",
        "clamp style=twin liner=0",
        "buckle style=roller strap=0 open=1",
        "buckle style=cam finish=metal",
        "foot h=.04 tilt=12 style=boltdown pad=metal",
        "foot style=bumper",
        "caster style=twin mount=stem swivel=22 brake=1",
        "caster style=fixed",
        "plug plugged=0 style=eu angle=90 color=accent",
        "plug style=uk plugged=0",
        "plug style=iec plugged=0",
    ] {
        let (kind, args) = row.split_once(' ').unwrap();
        for lod in ["", " lod=low"] {
            let s = build(&detail(kind, &format!("{args}{lod}")));
            for (_, d) in parts(&s) {
                outward(&d, row)
            }
        }
    }
}

#[test]
fn corners_rows_and_regular_edits() {
    let s = build(&format!(
        "{WALL};detail d screw corners=wall inset=.06 seed=17;require"
    ));
    assert_eq!(faces(&s), 4 * 108);
    assert_eq!(parts(&s).len(), 2);
    let h = s.selected("d.metal").unwrap().remove(0).1;
    let pts: Vec<_> = points(&h).collect();
    for side in [-0.44, 0.44] {
        for height in [-0.44, 0.44] {
            assert!(
                pts.iter()
                    .any(|p| p.distance(Vec3::new(side, 0., height)) < 0.007)
            );
        }
    }
    let step = pts.len() / 4;
    assert!((pts[step].x - pts[0].x).abs() > 1e-6);
    let s = build(WALL);
    let t = Instant::now();
    let d = s
        .batch("detail d bolt at=-.46,0,0/.46,0,0 n=40", Path::new("."))
        .unwrap()
        .0
        .unwrap();
    println!("40 bolts {:?}", t.elapsed());
    assert_eq!(faces(&d), 40 * 76);
    assert_eq!(parts(&d).len(), 1);
    let _ = build(&format!(
        "{WALL};mat gold E5AC41 .8 .22;detail d bolt at=.3,0,0 :default,gold;link d.metal more;move more 0 0 .1;mirror more mirrored x;copy more copy;paint copy default;shader copy color=#441100 res=128;coat d.metal keep res=128;require"
    ));
}

#[test]
fn mounting_and_materials() {
    let s = build(
        "mat paint 227799;box a 1 1 1 :paint;box b .4 .1 .4 @0,-.56,0;detail d vent at=0,-.51,0 on=a;detail e bolt corners=a face=top;require",
    );
    let m = |id: &str| s.selected(id).unwrap().remove(0).1;
    assert_eq!(m("d.main").mat.name.as_deref(), Some("paint"));
    assert!(points(&m("d.main")).all(|p| p.y <= -0.49999));
    assert!(points(&m("e.metal")).all(|p| p.z >= 0.49999));
    assert_eq!(m("d.metal").mat.name, m("e.metal").mat.name);
    let curved = build("cylinder a .5 1 64;detail d handle at=.305,-.4,0;require");
    let feet = curved.selected("d.metal").unwrap().remove(0).1;
    assert!(
        points(&feet)
            .filter(|p| (p.truncate().length() - 0.5).abs() < 0.001)
            .count()
            >= 24
    );
    let painted = build(
        "box wall 1 0.1 1;coat wall worn-paint res=128;detail d knob at=0,-0.05,0 style=chickenhead;detail e button at=0.1,-0.05,0 style=guarded;require",
    );
    assert!(
        painted.selected("e.main").unwrap()[0]
            .1
            .mat
            .texture
            .is_none()
    );
}

#[test]
fn runs_anchor_both_ends_and_clear_the_panel() {
    for kind in ["cable", "hose"] {
        let s = build(&format!(
            "box top 1 1 0.1;detail d {kind} at=-0.2,0,0.06/0.2,0,0.049/0,0.1,0.18 sag=0.02;require"
        ));
        let drawings = parts(&s);
        let p: Vec<_> = drawings.iter().flat_map(|d| points(&d.1)).collect();
        for x in [-0.2, 0.2] {
            assert!(
                p.iter()
                    .any(|p| (p.z - 0.05).abs() < 1e-5 && (p.x - x).abs() < 0.02)
            );
        }
        assert!(p.iter().all(|p| p.z > 0.04999));
        assert!(p.iter().any(|p| p.y > 0.095));
    }
}

#[test]
fn errors_give_a_repair() {
    let s = build(WALL);
    for (cmd, expected) in [
        ("d screw at=5,5,5", "nearest point is at="),
        ("d screw at=0,0,0 typo=1", "unknown option 'typo'"),
        ("d screw at=0,0,0 n=3", "a row needs"),
        ("d latch at=0,0,0 open=maybe", "on|off"),
        ("d lever at=0,0,0 angle=65", "out of range"),
        ("d fan at=0,0,0 blades=8", "blades="),
        ("d knob at=0,0,0 face=0,0,0", "nonzero"),
        ("d gauge at=0,0,0 labels=1,2", "11 comma-separated"),
        ("d unlisted at=0,0,0", "detail kinds"),
        ("d cable at=0,0,0", "at=start/end"),
        ("d keypad at=0,0,0 :oops", "unknown material"),
    ] {
        let err = s
            .batch(&format!("detail {cmd}"), Path::new("."))
            .err()
            .unwrap();
        assert!(
            err.contains(expected) && !err.contains('\n'),
            "{cmd}: {err}"
        );
        assert_eq!(s.selected("*").unwrap().len(), 1);
    }
}

#[test]
fn perforated_plates_keep_every_hole_closed() {
    for n in 3..=20 {
        for shape in ["rect", "round"] {
            for lod in ["", "lod=low"] {
                let s = build(&detail(
                    "grille",
                    &format!("style=holes count={n} shape={shape} {lod}"),
                ));
                if n == 7 && shape == "rect" && lod.is_empty() {
                    assert!(faces(&s) <= 550);
                }
            }
        }
    }
}

#[test]
fn bare_coils_leave_both_sockets_squarely() {
    for span in [0.12, 0.18, 0.30, 0.4] {
        let s = build(&format!(
            "{WALL};detail d cable at=0,0,0/{span},0,0 w=.016 boots=none style=coiled;require"
        ));
        let d = parts(&s).remove(0).1;
        assert!(points(&d).all(|p| p.y < 1e-6));
        for x in [0., span] {
            assert!(points(&d).any(|p| p.y.abs() < 1e-6 && (p.x - x).abs() < 0.01));
        }
    }
}

#[test]
fn short_elbows_leave_room_for_the_hose() {
    for span in [0.061, 0.07, 0.085, 0.1] {
        let s = build(&format!(
            "{WALL};detail d hose at=0,0,0/{span},0,0 w=.01 elbow=90;require"
        ));
        for (_, d) in parts(&s) {
            outward(&d, "short elbow")
        }
    }
}

#[test]
fn machinery_is_closed_repeatable_and_budgeted() {
    for (kind, at, limit) in [
        ("panel", "", 900),
        ("hatch", "", 900),
        ("piston", "/0.6,0,0", 900),
        ("spring", "/0.6,0,0", 2200),
        ("strut", "/0.6,0,0", 900),
        ("pipe", "/0.6,0,0", 900),
        ("chain", "/0.25,0,0", 900),
        ("rope", "/0.25,0,0", 900),
        ("ladder", "/0,0,1.8", 900),
        ("railing", "/2,0,0", 900),
        ("wheel", "", 2500),
        ("track", "/1.5,0,0", 1800),
        ("gear", "", 900),
        ("exhaust", "", 900),
        ("propeller", "", 900),
        ("engine", "", 4000),
        ("thruster", "", 900),
        ("antenna", "", 900),
        ("cannon", "", 900),
        ("grab", "", 900),
    ] {
        assert!(joltcad::manual("").contains(kind));
        let free = if at.is_empty() && kind != "wheel" {
            "free=1"
        } else {
            ""
        };
        let mut counts = vec![];
        for lod in ["", "lod=low"] {
            let code = format!("detail d {kind} at=0,0,0{at} {free} {lod};require");
            let scene = build(&code);
            assert!(
                scene.glb(None).unwrap() == build(&code).glb(None).unwrap(),
                "{kind} replay"
            );
            counts.push(faces(&scene));
            for (name, draw) in parts(&scene) {
                outward(&draw, &format!("{kind} {lod} {name}"));
            }
        }
        let (full, low) = (counts[0], counts[1]);
        println!("{kind} {full}/{low}");
        assert!((100..=limit).contains(&full), "{kind}: {full}");
        assert!(low * 10 <= full * 7, "{kind}: {low}/{full}");
    }
}

#[test]
fn machinery_variants_and_centered_axles() {
    for style in [
        "car", "truck", "tractor", "cart", "scooter", "wagon", "roller",
    ] {
        for lod in ["", "lod=low"] {
            let s = build(&format!(
                "box wall 1 1 1;detail d wheel at=0.51,0.1,-0.16 face=left style={style} w=0.7 h=0.16 {lod};require"
            ));
            let axle = Vec3::new(0.51, 0.1, -0.16);
            let mut min = Vec3::INFINITY;
            let mut max = -min;
            for (name, d) in parts(&s) {
                outward(&d, &format!("{style} {lod} {name}"));
                assert!(d.matrix.transform_point3(Vec3::ZERO).distance(axle) < 1e-6);
                for p in points(&d) {
                    min = min.min(p);
                    max = max.max(p);
                }
            }
            assert!(
                ((min + max) * 0.5).distance(axle) < 0.002,
                "{style} {min} {max}"
            );
            assert!(((max - min).y - 0.7).abs() < 0.008, "{style} {min} {max}");
            assert!(faces(&s) <= 2500, "{style} {}", faces(&s));
        }
    }
    for row in [
        "panel style=armor insert=louver",
        "panel style=inset insert=label",
        "hatch shape=round",
        "hatch handle=recessed",
        "gear teeth=8",
        "gear teeth=40",
        "engine style=inline face=top",
        "propeller style=air blades=4",
        "propeller blades=5",
        "exhaust style=flap",
        "antenna style=array",
        "antenna style=dish",
        "grab style=eye",
        "grab style=hook",
        "thruster lit=0",
        "ladder at=0,0,0/0,0.8,1.4 spacing=0.2",
        "railing at=0,0,0/1.2,0.1,0.65 h=0.8",
        "track at=0,0,0/1,0,0/0.22,0,0.35/0.5,0,0.1 r=0.21",
        "pipe at=0,0,0/0.6,0.1,0.4/0,0,0.4 valve=1 style=copper-like",
        "rope at=0,0,0/0.6,0.1,0.4/0,0,0.4 loops=1 style=wire",
        "spring at=0,0,0/0,0,0.7 shock=1 coils=12",
        "chain at=0,0,0/0,0,0.6 sag=0",
        "strut at=0,0,0/0,0,0.7 profile=I",
        "strut at=0,0,0/0.52,0,0.22 profile=square holes=1",
    ] {
        let at = if row.contains("at=") { "" } else { "at=0,0,0" };
        for lod in ["", "lod=low"] {
            let s = build(&format!("detail d {row} {at} free=1 {lod};require"));
            for (_, d) in parts(&s) {
                outward(&d, row);
            }
        }
    }
}

#[test]
fn free_runs_land_on_both_anchors_and_only_snap_nearby() {
    for kind in [
        "piston", "spring", "strut", "pipe", "chain", "rope", "ladder", "railing",
    ] {
        let s = build(&format!(
            "detail d {kind} at=0.1,-0.2,1/0.9,-0.2,1 w=0.09;require"
        ));
        let draws = parts(&s);
        for end in [0.1, 0.9] {
            let near = draws
                .iter()
                .flat_map(|(_, d)| points(d))
                .map(|p| p.distance(Vec3::new(end, -0.2, 1.)))
                .fold(f32::INFINITY, f32::min);
            let limit = match kind {
                "strut" | "railing" => 0.124,
                "ladder" => 0.052,
                _ => 0.044,
            };
            assert!(near < limit, "{kind} at {end}: {near}");
        }
    }
    for (flag, start) in [("", 0.), ("free=1", -0.005)] {
        let s = build(&format!(
            "{WALL};detail d spring at=0,-0.005,0/0,-0.6,0 w=0.1 {flag};require"
        ));
        let draws = parts(&s);
        let ys = || draws.iter().flat_map(|(_, d)| points(d)).map(|p| p.y);
        assert!((ys().fold(f32::NEG_INFINITY, f32::max) - start).abs() < 1e-5);
        assert!((ys().fold(f32::INFINITY, f32::min) + 0.6).abs() < 1e-5);
    }
}

#[test]
fn runs_reject_ambiguous_placements_and_impossible_bends() {
    for (cmd, expected) in [
        ("wheel free=1 at=0,0,0 on=wall", "omit on="),
        ("piston at=0,0,0/.1,0,0", "3.5 widths"),
        ("strut at=0,0,0/.6,0,0/.3,0,.1", "just two points"),
        ("pipe at=0,0,0/.3,0,0/.6,0,0", "bend too tight"),
        ("track at=0,0,0/.3,.1,0", "perpendicular"),
        ("track at=0,0,0/0,0,0", "distinct"),
    ] {
        let err = Scene::default()
            .batch(&format!("detail d {cmd}"), Path::new("."))
            .err()
            .unwrap();
        assert!(err.contains(expected), "{cmd}: {err}");
    }
}

#[test]
fn near_misses_are_put_right_and_named() {
    let (s, _, text) = Scene::default()
        .batch(
            "box wall 2 .2 2 @0,0,1;detail b bolt at=.2,-.3,1 face=front on=wall w=.05;detail v vent at=0,-.1,.5 w=.4 h=.01",
            Path::new("."),
        )
        .unwrap();
    assert!(text.contains("0.200 m off the surface"), "{text}");
    assert!(text.contains("does not suit w=0.4"), "{text}");
    let s = s.unwrap();
    let at = s.selected("b.*").unwrap()[0].1.matrix.w_axis;
    assert!((at.y + 0.1).abs() < 1e-3, "{at}");
}

#[test]
fn mountain_hearth_and_fittings() {
    for args in [
        "fire",
        "fire style=campfire",
        "fire n=12 logs=6",
        "logs rows=4",
        "crag facets=48 snow=1",
        "fire style=candle",
        "fire style=torch",
        "fire style=brazier logs=2 n=5",
        "logs",
        "crag",
        "cliff snow=.76",
        "peak snow=.73",
        "crag facets=19 snow=1 seed=503",
        "icicles",
        "waterfall",
        "waterfall style=frozen",
        "shoe",
        "shoe profile=round",
        "eyebolt",
        "bread",
        "bread style=loaf",
        "bread style=baguette",
        "bread style=bun",
        "bread style=croissant",
        "bread style=pretzel",
        "eye style=animal",
        "eye style=animal pupil=slit look=1,-1",
        "eye style=animal pupil=bar lids=.6",
        "eye style=animal lids=1",
    ] {
        let mut counts = vec![];
        for lod in ["", "lod=low"] {
            let s = build(&format!("detail d {args} free=1 at=0,0,0 {lod};require"));
            counts.push(faces(&s));
            for (id, d) in parts(&s) {
                assert_eq!(d.mesh.uvs.len(), d.mesh.positions.len());
                outward(&d, &format!("{args} {lod} {id}"));
            }
        }
        println!("{args} {counts:?}");
        assert!(
            counts[1] < counts[0] && counts[0] <= 3000,
            "{args} {counts:?}"
        );
    }
}

#[test]
fn sockets_and_runs() {
    for lod in ["", "lod=low"] {
        for args in ["cable boots=eye", "rope style=wire eyes=1"] {
            let s = build(&format!(
                "{WALL};detail d {args} at=-.24,0,0/.24,0,0 on=wall {lod};require"
            ));
            for (id, d) in parts(&s) {
                outward(&d, &format!("{args} {lod} {id}"));
            }
        }
        build(&format!(
            "detail d shoe profile=round at=0,0,0 face=1,0,1 {lod};require"
        ));
    }
}

#[test]
fn kit_options_are_checked() {
    for args in [
        "fire n=0",
        "fire logs=20",
        "fire style=gas",
        "logs rows=0",
        "crag snow=-1",
        "peak facets=4",
        "cliff d=-1",
        "icicles count=0",
        "waterfall style=mud",
        "eye style=animal pupil=triangle",
        "shoe profile=oval",
        "eyebolt h=1",
        "bread seeds=3",
        "bread style=cake",
    ] {
        assert!(
            Scene::default()
                .batch(&format!("detail d {args} at=0,0,0 free=1"), Path::new("."))
                .is_err(),
            "{args}"
        );
    }
}

#[test]
fn wall_ends_and_snow() {
    for lod in ["", "lod=low"] {
        let seam = |seed, side: f32| {
            let s = build(&format!(
                "detail d cliff at=0,0,0 free=1 w=4 h=3 d=2 seed={seed} snow=.85 {lod};require"
            ));
            let mut end = vec![];
            for (name, d) in parts(&s) {
                for p in points(&d) {
                    assert!(
                        p.x.abs() <= 2.001 && p.y.abs() <= 1.001 && p.z >= -0.001 && p.z <= 3.001,
                        "{p}"
                    );
                    if name == "d.main" && (p.x - side * 2.).abs() < 1e-5 {
                        end.push([p.y.to_bits(), p.z.to_bits()]);
                    }
                }
            }
            assert!(s.selected("d.accent").is_ok());
            end.sort_unstable();
            end.dedup();
            assert!(end.len() >= 8);
            end
        };
        assert_eq!(seam(3, 1.), seam(8, -1.));
    }
}

#[test]
fn heat_and_override() {
    let s = build("detail d fire at=0,0,0;require");
    let d = s.selected("d.accent").unwrap().remove(0).1;
    let f = d.mat.finish.as_ref().unwrap();
    assert!(f.strength > 1.);
    let map = f.emitter.as_ref().unwrap();
    assert!(map.rgb[1] > 200 && map.rgb[map.rgb.len() - 2] < 40);
    let other = build("mat blue ABCDEF;detail d fire at=0,0,0 :,,,blue;require");
    let d = other.selected("d.accent").unwrap().remove(0).1;
    assert_eq!(d.mat.name.as_deref(), Some("blue"));
}

#[test]
fn rebuilt_details_mirror_and_stay_closed_at_both_lods() {
    for args in [
        "waterfall h=1.6 d=0 style=frozen",
        "waterfall h=2.3 d=.8",
        "icicles count=36",
        "fire n=12 logs=6",
        "logs rows=3",
        "barrel",
        "bucket",
        "candle",
        "crate",
        "sack",
        "cushion",
        "books style=row",
        "belt pouch=1",
        "hat style=top",
        "shingles rows=20 cols=24 edge=1 ridge=1",
        "shingles style=clay edge=1 ridge=1",
    ] {
        for lod in ["", "lod=low"] {
            let code =
                format!("detail d {args} at=2,0,0 w=1 free=1 seed=43 {lod};mirror d.* x;require");
            let s = build(&code);
            let total = s
                .items()
                .iter()
                .map(|d| d.mesh.indices.len() / 3)
                .sum::<usize>();
            assert!(total <= 6000, "{code} {total}");
            assert!(s.items().iter().any(|d| d.matrix.w_axis.x < 0.), "{code}");
            for d in s.items() {
                outward(&d, &code)
            }
        }
    }
}

#[test]
fn dressmaking_and_ironwork() {
    let mut variants = vec![
        "tassel",
        "tassel h=.11 cap",
        "tassel style=fringe at=0,0,0/.18,0,0",
        "fleur",
        "bracket",
        "bracket style=plain",
        "bracket style=gothic",
        "laces at=0,0,0/0,0,.12",
        "spool",
        "bolt-of-cloth",
        "padding",
        "padding style=channels h=.3",
        "padding style=quilted d=.05 tufts=5",
        "padding style=plain piping=0",
        "sewing",
        "spring cage shock at=0,0,0/0,0,.36",
        "spring cage coils=12 at=0,0,0/.18,0,0",
        "spring coils=3 at=0,0,0/0,0,.14",
    ]
    .into_iter()
    .map(String::from)
    .collect::<Vec<_>>();
    for style in ["fleur", "spear", "scroll", "ring"] {
        variants.push(format!("cresting style={style} at=0,0,0/.9,0,0"));
    }
    for style in
        "tongs hammer chisel file pliers wrench shears saw brush scissors".split_whitespace()
    {
        variants.push(format!("tool style={style}"));
    }
    println!("manual {} bytes", joltcad::manual("").len());
    for kind in variants {
        let at = if kind.contains("at=") { "" } else { "at=0,0,0" };
        let [full, low] = ["", "lod=low"].map(|lod| {
            let code = format!("detail d {kind} {at} free {lod};require");
            let s = build(&code);
            for (id, d) in parts(&s) {
                assert_eq!(d.mesh.positions.len(), d.mesh.uvs.len());
                outward(&d, &format!("{code} {id}"));
            }
            faces(&s)
        });
        println!("{kind} {full}/{low}");
        let limit = if kind.starts_with("tool ") { 600 } else { 3000 };
        assert!(full <= limit && low < full, "{kind} {full}/{low}");
    }
}

#[test]
fn tailoring_options_and_colors() {
    for kind in [
        "tassel cap=maybe",
        "tassel style=ribbon",
        "tassel style=fringe",
        "cresting style=round at=0,0,0/.6,0,0",
        "fleur count=3",
        "bracket style=modern",
        "laces",
        "laces at=0,0,0/0,0,.1/0,0,.2",
        "tool style=knife",
        "spool size=0",
        "bolt-of-cloth style=velvet",
        "padding style=velvet",
        "sewing h=1",
        "spring at=0,0,0/0,0,.7 cage=3",
    ] {
        let at = if kind.contains("at=") { "" } else { "at=0,0,0" };
        assert!(
            Scene::default()
                .batch(&format!("detail d {kind} {at} free"), Path::new("."))
                .is_err(),
            "{kind}"
        );
    }
    for kind in ["spool", "bolt-of-cloth"] {
        let s = build(&format!("detail d {kind} at=0,0,0/.42,0,0 n=3;require"));
        let m = parts(&s);
        assert_eq!(m.len(), 4);
        for (i, slot) in ["main", "accent", "dark"].iter().enumerate() {
            let d = &s.selected(&format!("d.{slot}")).unwrap()[0].1;
            assert!(points(d).all(|p| (p.x - 0.21 * i as f32).abs() < 0.1));
        }
    }
    let s = build("mat jade 228855;detail d tassel at=0,0,0 free cap :jade,jade,jade,jade;require");
    assert!(
        parts(&s)
            .iter()
            .all(|(_, d)| d.mat.name.as_deref() == Some("jade"))
    );
}

#[test]
fn the_ground_coil_bears_on_both_seats() {
    for turns in 3..=12 {
        for lod in ["", "lod=low"] {
            let s = build(&format!(
                "detail d spring w=1 at=0,0,0/0,0,4 coils={turns} cage shock {lod};require 3000"
            ));
            let d = &s.selected("d.accent").unwrap()[0].1;
            for z in [0.15, 3.85] {
                let contact = points(d)
                    .filter(|p| (p.z - z).abs() < 1e-5)
                    .collect::<Vec<_>>();
                assert!(
                    contact
                        .iter()
                        .any(|a| contact.iter().any(|c| a.distance(*c) > 0.45)),
                    "{turns} {lod} at {z}"
                );
            }
        }
    }
}

#[test]
fn corners_may_say_how_far_apart_they_are() {
    let s = build("box wall 1 .1 1;detail bolt screw corners=.6,.4 at=0,-.05,.1 w=.02");
    let (_, d) = &s.selected("bolt").unwrap()[0];
    let lo = points(d).fold(Vec3::MAX, Vec3::min);
    let wide = points(d).fold(Vec3::MIN, Vec3::max) - lo;
    assert!(
        (wide.x - 0.62).abs() < 0.01 && (wide.z - 0.42).abs() < 0.01,
        "{wide}"
    );
}

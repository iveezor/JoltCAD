//! Build through the public command path so placement, shading, journal
//! replay and the same topology gate used by require are all exercised.
use glam::Vec3;
use joltcad::{Draw, Scene};
use std::{collections::HashMap, path::Path};

const PROPS: &[&str] = &[
    "barrel",
    "crate",
    "sack",
    "basket",
    "pot",
    "jar",
    "bottle",
    "candle",
    "books",
    "books.row",
    "produce",
    "produce.apples",
    "produce.vegetables",
    "bucket",
    "cushion",
    "scroll",
    "skull",
    "bone",
];
const HOUSE: &[&str] = &[
    "window",
    "window.shop",
    "window.arched",
    "window.gothic",
    "window.round",
    "door",
    "door.panel",
    "door.arched",
    "door.shop",
    "shingles",
    "shingles.clay",
    "shingles.slate",
    "shingles.thatch",
    "stones",
    "stones.arch",
    "stones.patch",
    "beam",
    "chimney",
    "chimney.stone",
    "awning",
    "sign",
    "sign.shield",
    "sign.round",
    "lantern",
    "lantern.hanging",
    "lantern.standing",
    "flowerbox",
    "column",
    "column.ionic",
    "column.broken",
    "finial",
    "finial.ball",
    "finial.cross",
    "finial.crocket",
    "fence",
    "fence.rail",
    "fence.iron",
    "stairs",
    "stairs.wood",
    "ornament",
    "ornament.scroll",
    "ornament.crest",
    "ornament.lionhead",
    "ornament.border",
];
fn build(code: &str) -> Scene {
    Scene::default()
        .batch(code, Path::new("."))
        .unwrap_or_else(|e| panic!("{code}: {e}"))
        .0
        .unwrap()
}
fn standing(label: &str) -> bool {
    PROPS.contains(&label)
        || matches!(
            label,
            "column" | "column.ionic" | "column.broken" | "lantern.standing"
        )
        || label.starts_with("finial")
        || label.starts_with("chimney")
}
fn scene(label: &str, options: &str) -> String {
    let (kind, style) = label
        .split_once('.')
        .map_or((label, String::new()), |(k, s)| (k, format!("style={s}")));
    let base = if kind == "stairs" {
        "box floor 8 8 .1 @0,0,-.05;box landing 2 2 .1 @1.4,0,1.55"
    } else if standing(label) || kind == "fence" {
        "box floor 8 8 .1 @0,0,-.05"
    } else if label == "lantern.hanging" {
        "box roof 8 8 .1 @0,0,.05"
    } else {
        "box wall 8 .1 8 @0,.05,0"
    };
    let at = match kind {
        "stairs" => "-1.4,0,0/1.4,0,1.6",
        "beam" | "fence" => "-1.28,0,0/1.28,0,0",
        _ if label == "ornament.border" => "-0.65,0,0/0.65,0,0",
        _ => "0,0,0",
    };
    format!("{base};detail d {kind} {style} at={at} {options};require")
}
fn points(d: &Draw) -> impl Iterator<Item = Vec3> + '_ {
    d.mesh
        .positions
        .iter()
        .map(|&p| d.matrix.transform_point3(Vec3::from(p)))
}
fn check(label: &str, code: &str) -> usize {
    let s = build(code);
    let parts = s.selected("d.*").unwrap();
    assert!(parts.len() <= 5);
    if standing(label) {
        let bottom = parts
            .iter()
            .flat_map(|(_, d)| points(d))
            .map(|p| p.z)
            .fold(f32::INFINITY, f32::min);
        assert!(bottom.abs() < 1e-5, "{code} bottom {bottom}");
    }
    let mut total = 0;
    for (id, d) in &parts {
        // require checks watertight edges. Measure signed volume by
        // connected component so a large shell cannot mask an inverted rivet.
        let mut volumes = Vec::new();
        let mut at = HashMap::new();
        let faces = d.mesh.indices.as_chunks::<3>().0;
        let key =
            |i: u32| d.mesh.positions[i as usize].map(|x| if x == 0. { 0 } else { x.to_bits() });
        for (index, face) in faces.iter().enumerate() {
            let [a, b, c] = face.map(|i| Vec3::from(d.mesh.positions[i as usize]));
            let normal = (b - a).cross(c - a);
            volumes.push(a.as_dvec3().dot(b.as_dvec3().cross(c.as_dvec3())));
            for &i in face {
                at.entry(key(i)).or_insert_with(Vec::new).push(index);
                assert!(
                    Vec3::from(d.mesh.normals[i as usize]).dot(normal) > 0.,
                    "{code} {id}"
                );
            }
            total += 1;
        }
        let mut seen = vec![false; faces.len()];
        for i in 0..faces.len() {
            if seen[i] {
                continue;
            }
            let mut volume = 0.;
            let mut todo = vec![i];
            while let Some(j) = todo.pop() {
                if std::mem::replace(&mut seen[j], true) {
                    continue;
                }
                volume += volumes[j];
                for k in faces[j] {
                    if let Some(next) = at.remove(&key(k)) {
                        todo.extend(next)
                    }
                }
            }
            assert!(volume > 0., "{code} {id} inverted shell at face {i}");
        }
    }
    total
}
#[test]
fn catalogue_and_budgets() {
    for &label in HOUSE.iter().chain(PROPS) {
        let n = check(label, &scene(label, ""));
        let l = check(label, &scene(label, "lod=low"));
        println!("{label} {n}/{l}");
        let budget = if matches!(
            label,
            "barrel" | "bucket" | "crate" | "sack" | "cushion" | "candle" | "books" | "books.row"
        ) {
            3000
        } else if PROPS.contains(&label) {
            900
        } else if label.starts_with("shingles") {
            2999
        } else {
            1499
        };
        assert!((100..=budget).contains(&n), "{label} {n}");
        assert!(l < n && l * 10 <= n * 7, "{label} {n}/{l}");
    }
}
#[test]
fn repeatable_and_varied() {
    for &label in HOUSE.iter().chain(PROPS) {
        let mesh = |seed| {
            build(&scene(label, &format!("seed={seed}")))
                .selected("d.*")
                .unwrap()
                .into_iter()
                .map(|(_, d)| d.mesh.positions.clone())
                .collect::<Vec<_>>()
        };
        let a = mesh(144);
        assert!(a == mesh(144), "{label} changed on replay");
        assert!(a != mesh(42), "{label} seed ignored");
    }
}
#[test]
fn both_endpoints() {
    for label in ["beam", "ornament.border", "fence", "stairs", "stairs.wood"] {
        let s = build(&scene(label, ""));
        // Snap another part to the end itself. A wide end cap can have
        // all its vertices far from its center.
        let test = |x: f32, z: f32| {
            let code = format!("detail probe bolt at={x},0,{z} on=d.*");
            let hit = s.batch(&code, Path::new(".")).unwrap().0.unwrap();
            let anchor = hit.selected("probe.metal").unwrap()[0]
                .1
                .matrix
                .transform_point3(Vec3::ZERO);
            anchor.distance(Vec3::new(x, 0., z)) < 1e-5
        };
        let x = match label {
            "beam" => 1.28,
            "ornament.border" => 0.65,
            "fence" => 1.28,
            _ => 1.4,
        };
        assert!(
            test(-x, 0.) && test(x, if label.starts_with("stairs") { 1.6 } else { 0. }),
            "{label}"
        );
    }
}
#[test]
fn extra_trim_and_stylized_materials() {
    for &label in HOUSE.iter().chain(PROPS) {
        let extra = match label.split('.').next().unwrap() {
            "window" => "lit=1 shutters=1",
            "door" => "window=1",
            "shingles" => "ridge=1 edge=1",
            "chimney" => "pots=3",
            "lantern" | "candle" => "lit=0",
            _ => "",
        };
        for style in ["lowpoly", "cartoon"] {
            let code = format!("style {style};{}", scene(label, extra));
            let total = check(label, &code);
            if label.starts_with("window") || label.starts_with("door") {
                assert!(total < 1500, "{label} {total}");
            }
            if label.starts_with("shingles") {
                assert!(total < 3000, "{label} {total}");
            }
            for (_, d) in build(&code).selected("d.*").unwrap() {
                assert!(d.mat.texture.is_none() && d.mat.metallic == 0.);
                if style == "lowpoly" {
                    for t in d.mesh.indices.as_chunks::<3>().0 {
                        let [a, b, c] = t.map(|i| d.mesh.normals[i as usize]);
                        assert!(a == b && b == c, "{label} smooth shading");
                    }
                }
            }
        }
    }
}
#[test]
fn mounting_overrides_and_glass() {
    let s = build(
        "mat cedar BA6427;mat red B52F30;box wall 4 .1 4 @0,.05,0 :cedar;detail d window at=0,0,0 lit=1 :,,,red;require",
    );
    let draw = |id: &str| s.selected(id).unwrap().remove(0).1;
    assert_eq!(draw("d.main").mat.name.as_deref(), Some("cedar"));
    assert!(draw("d.accent").mat.finish.as_ref().unwrap().strength > 0.);
    assert!(draw("d.glass").mat.finish.as_ref().unwrap().transmission > 0.9);
    let s = build(
        "box slope 6 4 .1 ^35,0,0;detail d shingles at=0,0,.05 on=slope;detail e shingles at=0,0,.05 on=slope face=0,-.57357644,.819152;require",
    );
    let a = s.selected("d.main").unwrap().remove(0).1;
    let b = s.selected("e.main").unwrap().remove(0).1;
    assert!(
        points(&a)
            .zip(points(&b))
            .all(|(a, b)| a.distance(b) < 1e-5)
    );
}

#[test]
fn high_arched_openings_have_concentric_trim() {
    for kind in ["door", "window"] {
        let scene = build(&format!(
            "detail d {kind} style=arched w=1 h=2.6 at=0,0,0 free;require"
        ));
        let d = &scene.selected("d.main").unwrap()[0].1;
        for i in 0..=24 {
            let a = std::f32::consts::PI * i as f32 / 24.;
            for r in [0.486, 0.421] {
                let q = Vec3::new(a.cos() * r, -0.115, 0.8 + a.sin() * r);
                assert!(points(d).any(|p| p.distance(q) < 1e-5), "{kind} at {q}");
            }
        }
    }
}

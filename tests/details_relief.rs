//! Exercise placement and the per-finish mesh audit through the public command.
use glam::Vec3;
use joltcad::Scene;
use std::path::Path;

fn build(code: &str) -> Scene {
    Scene::default()
        .batch(&format!("{code};require"), Path::new("."))
        .unwrap_or_else(|e| panic!("{code}: {e}"))
        .0
        .unwrap()
}

fn check(code: &str, cap: usize) {
    let mut counts = vec![];
    for lod in ["", "lod=low"] {
        let scene = build(&format!("{code} {lod}"));
        let mut total = 0;
        for (_, d) in scene.selected("d.*").unwrap() {
            assert_eq!(d.mesh.positions.len(), d.mesh.uvs.len());
            total += d.mesh.indices.len() / 3;
            for &[a, b, c] in d.mesh.indices.as_chunks::<3>().0 {
                let [p, q, r] = [a, b, c].map(|i| Vec3::from(d.mesh.positions[i as usize]));
                assert!((q - p).cross(r - p).length_squared() > 0., "{code}");
            }
        }
        counts.push(total);
    }
    println!("{code} {counts:?}");
    assert!(
        counts[0] <= cap && counts[1] <= if cap == 12000 { 4000 } else { cap },
        "{code} {counts:?}"
    );
}

#[test]
fn all_inventories() {
    for theme in "garage kitchen study lab shop tavern kids camp office medieval".split_whitespace()
    {
        for way in ["hang", "shelf", "strew"] {
            check(
                &format!("detail d clutter theme={theme} way={way} fill=1 seed=39 at=0,0,0 free=1"),
                12000,
            );
        }
        for kind in ["box", "drawer", "shelf", "cabinet"] {
            check(
                &format!("detail d {kind} theme={theme} at=0,0,0 free=1"),
                3000,
            )
        }
    }
}
#[test]
fn relief() {
    for style in "acanthus scroll rosette sunburst lyre knot glyph dentil egg".split_whitespace() {
        for spec in ["at=0,0,0", "at=0,0,0/2,0,0", "at=0,0,0 pediment=1"] {
            check(
                &format!("detail d carving style={style} {spec} free=1"),
                3000,
            )
        }
    }
    check(
        "box stone 1 .8 .5;detail d moss at=.44,0,.25 on=stone w=.8",
        3000,
    );
}
#[test]
fn panes() {
    for kind in [
        "lamp",
        "lantern",
        "door window=1",
        "hatch window=1",
        "window",
        "porthole",
        "dome",
        "mirror",
        "lens",
        "jar",
    ] {
        let code = format!("detail d {kind} at=0,0,0 free=1");
        check(&code, 3000);
        let scene = build(&code);
        let glass = scene.selected("d.glass").unwrap().remove(0).1.mat;
        assert!((0.02..=0.06).contains(&glass.roughness), "{kind}");
        if kind == "mirror" {
            assert_eq!(glass.metallic, 1.)
        } else {
            assert!(glass.finish.as_ref().unwrap().transmission > 0.9)
        }
        let lit = |s: Scene| {
            s.items().iter().any(|d| {
                d.mat
                    .finish
                    .as_ref()
                    .is_some_and(|m| m.strength > 0. && m.emission != [0.; 3])
            })
        };
        assert!(!lit(scene), "{kind}");
        if !matches!(kind, "dome" | "mirror" | "lens" | "jar") {
            assert!(lit(build(&format!("{code} lit=1"))), "{kind}");
        }
    }
}
#[test]
fn strap_clears_a_second_object() {
    for style in ["strap", "belt", "cable"] {
        let code = format!(
            "box body 1 .2 2;box belt 1 .364 .1;detail d strap on=body w=.06 style={style} at=-.3,-.1,-.85/0,-.1,-.11/.32,-.1,.84"
        );
        check(&code, 3000);
        let s = build(&code);
        let mut across = 0;
        for (_, d) in s.selected("d.*").unwrap() {
            for p in &d.mesh.positions {
                let q = d.matrix.transform_point3(Vec3::from(*p));
                if q.z.abs() < 0.05 {
                    assert!(q.y < -0.182, "{style} {q}");
                    across += 1
                }
            }
        }
        assert!(across > 0);
    }
}
#[test]
fn shelf_span_and_options() {
    let code = "detail d clutter at=0,0,0/0,2,0 free=1 theme=office";
    let make = |seed| build(&format!("{code} seed={seed}")).glb(None).unwrap();
    assert_eq!(make(2), make(2));
    assert_ne!(make(2), make(5));
    for spec in [
        "clutter fill=2",
        "clutter theme=barn",
        "clutter way=pile",
        "drawer theme=tea",
        "carving pediment=2",
        "carving style=bands",
        "strap style=loose",
        "porthole lit=9",
        "moss h=-1",
        "mirror h=nan",
    ] {
        assert!(
            Scene::default()
                .batch(&format!("detail d {spec} at=0,0,0 free=1"), Path::new("."))
                .is_err(),
            "{spec}"
        );
    }
}

#[test]
fn tilted_roof_has_a_continuous_deck() {
    for style in ["wood", "slate", "clay", "thatch"] {
        let code = format!(
            "detail d shingles style={style} w=1 h=.8 at=0,0,0 free=1 face=0,-.8,.6 edge ridge"
        );
        check(&code, 3000);
        let scene = build(&code);
        let mesh = scene.selected("d.dark").unwrap().remove(0).1.mesh;
        let normal = Vec3::new(0., -0.8, 0.6);
        let uphill = normal.cross(Vec3::X);
        let mut area = 0.;
        for &[a, b, c] in mesh.indices.as_chunks::<3>().0 {
            let [p, q, r] = [a, b, c].map(|i| Vec3::from(mesh.positions[i as usize]));
            if [p, q, r].iter().all(|p| p.dot(normal).abs() < 0.00001)
                && (p - q).length().max((p - r).length()).max((r - q).length()) > 1.2
            {
                area += (q - p).cross(r - p).dot(normal).abs() * 0.5;
                assert!(
                    [p, q, r]
                        .iter()
                        .all(|p| p.x.abs() >= 0.499 && p.dot(uphill).abs() >= 0.399)
                );
            }
        }
        assert!(area >= 0.8, "{code} {area}");
    }
}
#[test]
fn a_strap_crosses_the_curve_between_mounts() {
    let code = "cylinder torso .5 1.4 64;detail d strap at=-.4,-.3,.45/0,-.5,0/.4,-.3,-.45 w=.055 on=torso";
    let s = build(code);
    let strap = s.selected("d.main").unwrap().remove(0).1;
    for p in &strap.mesh.positions {
        let q = strap.matrix.transform_point3(Vec3::from(*p));
        assert!(q.truncate().length() > 0.498, "{q}");
    }
}

#[test]
fn a_strap_stays_on_the_selected_chest_under_a_detached_object() {
    let s = build(
        "box body 1 .2 1;box loose 1 .12 .24 @0,-.38,0;detail d strap at=0,-.1,-.4/0,-.1,.4 on=body w=.045 buckle=0",
    );
    for (_, d) in s.selected("d.main").unwrap() {
        for p in &d.mesh.positions {
            let q = d.matrix.transform_point3(Vec3::from(*p));
            assert!((-0.106..=-0.1).contains(&q.y), "{q}");
        }
    }
}

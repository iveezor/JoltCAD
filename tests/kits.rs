use joltcad::{Scene, kits};
use std::{path::Path, sync::Arc};

fn scene(code: &str) -> Scene {
    Scene::default()
        .batch(code, Path::new("."))
        .unwrap()
        .0
        .unwrap()
}

#[test]
fn kits_replay_the_same_as_their_native_expansion() {
    for args in [
        "east tower",
        "high tower tiers=4 scale=0.05 yaw=-45 palette=dusk",
        "west portal radius=1",
        "wide portal radius=5 scale=100",
        "path bridge spans=1",
        "road bridge spans=6 at=-2,4,1 yaw=90 scale=1.2 palette=jade",
    ] {
        let short = format!("kit {args}");
        let expanded = kits::expand(&args.split_whitespace().collect::<Vec<_>>()).unwrap();
        assert!(expanded.len() > 50 * short.len());
        let (next, log, _) = Scene::default().batch(&short, Path::new(".")).unwrap();
        assert_eq!(log, short);
        let generated = next.unwrap();
        let expected = scene(&expanded);
        assert!(generated.check(100_000).contains("flagged=0 over_budget=0"));
        assert_eq!(generated.glb(None).unwrap(), expected.glb(None).unwrap());
        assert_eq!(scene(&log).glb(None).unwrap(), expected.glb(None).unwrap());
        assert!(
            generated
                .items()
                .iter()
                .all(|d| d.mesh.indices.len() / 3 <= 20_000)
        );
    }
}

#[test]
fn transforms_apply_once_to_both_sources_and_links() {
    let draws = scene("kit span bridge yaw=90 scale=2 at=3,4,5 accent=FF0000").draws();
    let get = |id: &str| &draws.iter().find(|(name, _)| name == id).unwrap().1;
    let left = get("span.span0.deck");
    let right = get("span.span1.deck");
    assert!(Arc::ptr_eq(&left.mesh, &right.mesh));
    for (object, y) in [(left, -1.), (right, 9.)] {
        let matrix = object.matrix;
        assert!(
            matrix
                .w_axis
                .truncate()
                .abs_diff_eq(glam::vec3(3., y, 4.82), 1e-5)
        );
        assert!(
            matrix
                .x_axis
                .truncate()
                .abs_diff_eq(glam::vec3(0., 2., 0.), 1e-5)
        );
    }
    assert_eq!(get("span.pier0.lantern0.lamp").mat.color, [1., 0., 0.]);
}

#[test]
fn invalid_input_and_collisions_roll_back() {
    let original = scene("mat iron.stone FF0000;box old.cap 1 1 1");
    for args in [
        "",
        "kit",
        "kit.1 unknown",
        "g* tower",
        "id tower extra",
        "t tower tiers=0",
        "t tower tiers=2.5",
        "t tower tiers=5",
        "s bridge spans=7",
        "p portal radius=NaN",
        "t tower spans=1",
        "s bridge at=1,2",
        "s bridge at=1,2,3,4",
        "t tower yaw=inf",
        "t tower accent=BAD",
        "t tower palette=bad",
        "t tower scale=-1",
        "t tower scale=2 scale=3",
        "iron tower",
        "old portal",
        "new tower;kit new bridge",
        "abcdefghijklmnopqrstuvwxyz1234567 bridge",
    ] {
        let command = format!("kit {args}");
        assert!(
            original.batch(&command, Path::new(".")).is_err(),
            "{command}"
        );
    }
    assert_eq!(original.stats(), "1 objects 12 tris 2 mats");
    for injected in ["x;clear", "x//", "x\nclear"] {
        assert!(kits::expand(&[injected, "bridge"]).is_err());
        assert!(kits::expand(&["a", "portal", &format!("accent={injected}")]).is_err());
    }
}

#[test]
fn observatory_is_editable_and_bounded() {
    let s = scene(include_str!("../examples/observatory.forge"));
    assert!(s.draws().len() > 250);
    let (_, _, report) = s
        .batch("require 30000;studio_check", Path::new("."))
        .unwrap();
    assert!(!report.is_empty());
    let changed = s
        .batch(
            "reshape way.pier0.lantern0.lamp sphere .2 12 8;require",
            Path::new("."),
        )
        .unwrap()
        .0
        .unwrap();
    let lamps = changed
        .draws()
        .into_iter()
        .filter(|(id, _)| id.ends_with(".lamp"))
        .map(|(_, d)| d.mesh)
        .collect::<Vec<_>>();
    assert_eq!(lamps.len(), 6);
    assert!(lamps.iter().all(|lamp| Arc::ptr_eq(&lamps[0], lamp)));
}

#[test]
fn portal_posts_preserve_the_requested_opening() {
    let r = 2.25;
    for (name, draw) in scene("kit gateway portal radius=2.25").draws() {
        if name.starts_with("gateway.post") {
            for v in &draw.mesh.positions {
                let world = draw.matrix.transform_point3(glam::Vec3::from(*v));
                assert!(world.x.abs() >= r - 1e-5, "{name}");
            }
        }
    }
}

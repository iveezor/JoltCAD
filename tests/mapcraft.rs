use glam::Vec3;
use joltcad::{Scene, effects::Effect, kits};
use std::{path::Path, sync::Arc};

fn build(code: &str) -> Scene {
    Scene::default()
        .batch(code, Path::new("."))
        .unwrap()
        .0
        .unwrap()
}

#[test]
fn hall_preserves_linked_bays_with_local_damage_and_clear_lane() {
    let code = "kit gate hall theme=play wear=2 palette=jade;lighting studio 20";
    let scene = build(code);
    let draws = scene.draws();
    let get = |id: &str| &draws.iter().find(|(name, _)| name == id).unwrap().1;
    assert!(Arc::ptr_eq(
        &get("gate.b0.left.shell").mesh,
        &get("gate.b2.right.shell").mesh
    ));
    assert!(draws.iter().any(|(id, _)| id == "gate.b0.left.wear.wire"));
    assert!(
        !draws
            .iter()
            .any(|(id, _)| id.starts_with("gate.b0.right.wear"))
    );
    for id in [
        "gate.exit.sign",
        "gate.exit.poster",
        "gate.booth.admit",
        "gate.b0.runner",
    ] {
        let draw = get(id);
        assert!(draw.mat.texture.is_some());
        // The unmodified box atlas crops two thirds of the lettering.
        // On this sharp box the full illustration must span each face.
        let [u, v] = draw
            .mesh
            .uvs
            .iter()
            .fold([0.0_f32; 2], |[u, v], &[x, y]| [u.max(x), v.max(y)]);
        assert_eq!([u, v], [3., 2.], "{id}");
    }
    assert!(Arc::ptr_eq(
        &get("gate.b0.left.fluted").mesh,
        &get("gate.b2.right.fluted").mesh
    ));
    assert_eq!(scene.effects.items.len(), 8);
    for id in [
        "gate.b1.vault",
        "gate.b2.left.lamp.glass",
        "gate.train.engine",
        "gate.luggage.bag0.handle",
        "gate.clock.minute",
        "gate.beyond.arch",
    ] {
        get(id);
    }
    for (id, draw) in &draws {
        // Check the 2 m lane through the arch and 1.9 m across the
        // platform, up to the dark carriage at the far end.
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = Vec3::splat(f32::NEG_INFINITY);
        for &v in &draw.mesh.positions {
            let p = draw.matrix.transform_point3(v.into());
            lo = lo.min(p);
            hi = hi.max(p);
        }
        assert!(
            hi.z <= 0.02 || lo.z >= 2.52 || lo.x >= 1. || hi.x <= -1. || lo.y >= 5.5,
            "{id} blocks a player"
        );
        assert!(
            lo.x >= -3.001 && hi.x <= 3.001 && lo.y >= -3.601 && hi.y <= 6.001,
            "{id} outside footprint"
        );
    }
    let (_, _, report) = scene
        .batch(
            "fxcheck gate.goal .5 0 15;require;studio_check",
            Path::new("."),
        )
        .unwrap();
    assert!(
        report.contains("flagged=0") && !report.contains("unseen"),
        "{report}"
    );
}

#[test]
fn a_local_cleanup_keeps_the_other_clusters_and_linked_walls() {
    let (scene, _, _) = build("kit hall hall wear=2")
        .batch(
            "delete hall.b0.left.wear.*;reshape hall.b0.left.panel box .11 2 .9;require",
            Path::new("."),
        )
        .unwrap();
    let items = scene.unwrap().draws();
    assert!(items.iter().any(|(id, _)| id == "hall.b2.left.wear.wire"));
    assert!(
        items
            .iter()
            .all(|(id, _)| !id.starts_with("hall.b0.left.wear."))
    );
    assert_eq!(
        items
            .iter()
            .find(|(id, _)| id == "hall.b2.right.panel")
            .unwrap()
            .1
            .mesh
            .indices
            .len(),
        36
    );
}

#[test]
fn simple_hall_has_no_theme_or_damage_by_default_and_supports_lights_off() {
    let scene = build("kit route hall lights=off bays=1");
    assert!(scene.effects.items.is_empty());
    assert!(
        scene
            .draws()
            .iter()
            .all(|(id, _)| !id.contains("wear") && !id.contains("sun") && !id.contains("stack"))
    );
    let worn = build("kit route hall wear=1");
    assert!(worn.draws().iter().any(|(id, _)| id.contains(".wear.chip")));
    assert!(
        worn.draws()
            .iter()
            .all(|(id, _)| !id.contains(".wear.board"))
    );
}

#[test]
fn yaw_scale_and_translation_carry_the_light_and_geometry_together() {
    let s = build("kit route hall bays=2 yaw=90 at=1,2,3 scale=2 accent=FF0000");
    let Effect::Light {
        position,
        range,
        color,
        ..
    } = s.effects.items["route.entry"]
    else {
        panic!()
    };
    assert!(position.abs_diff_eq(Vec3::new(3.94, -1., 7.9), 1e-5));
    assert!((range - 7.2).abs() < 1e-5);
    assert_eq!(color, [255, 0, 0]);
    let draws = s.draws();
    let get = |id: &str| &draws.iter().find(|(name, _)| name == id).unwrap().1;
    assert!(
        get("route.b1.floor")
            .matrix
            .w_axis
            .truncate()
            .abs_diff_eq(Vec3::new(-1.4, 2., 2.82), 1e-5)
    );
    assert!(Arc::ptr_eq(
        &get("route.b0.floor").mesh,
        &get("route.b1.floor").mesh
    ));
}

#[test]
fn one_short_command_replays_including_lights_and_stays_bounded() {
    for args in [
        "a hall theme=play wear=2 bays=1 scale=.05",
        "a hall theme=play wear=2 bays=8 scale=100",
    ] {
        let cmd = format!("kit {args}");
        let expanded = kits::expand(&args.split_whitespace().collect::<Vec<_>>()).unwrap();
        let (next, log, _) = Scene::default().batch(&cmd, Path::new(".")).unwrap();
        let scene = next.unwrap();
        assert_eq!(log, cmd);
        assert!(expanded.len() > 100 * cmd.len());
        assert!(
            scene.check(60_000).contains("flagged=0 over_budget=0"),
            "{}",
            scene.check(60_000)
        );
        assert!(
            scene
                .items()
                .iter()
                .all(|d| d.mesh.indices.len() / 3 <= 20000)
        );
        let replay = build(&expanded);
        assert_eq!(scene.glb(None).unwrap(), replay.glb(None).unwrap());
        let effects = |s: &Scene| {
            s.batch("effects a.goal;effects a.entry", Path::new("."))
                .unwrap()
                .2
        };
        assert_eq!(effects(&scene), effects(&replay));
    }
}

#[test]
fn invalid_options_and_existing_names_fail_atomically() {
    let scene = build("mat old.ink ADADAD;box busy.b0 1 1 1;light used.goal 0 0 1 ABCDEF 3 2");
    let stats = scene.stats();
    for args in [
        "l hall bays=9",
        "l hall bays=1.5",
        "l hall bays=0",
        "l hall size=3",
        "l hall wear=-1",
        "l hall wear=2 wear=1",
        "l hall theme=maybe",
        "l hall lights=3",
        "l hall lights=on lights=off",
        "l bridge theme=play",
        "l tower wear=1",
        "l portal lights=on",
        "old hall",
        "busy hall",
        "used hall",
    ] {
        assert!(
            scene.batch(&format!("kit {args}"), Path::new(".")).is_err(),
            "{args}"
        );
    }
    assert_eq!(scene.stats(), stats);
    assert_eq!(scene.effects.items.len(), 1);
    assert!(
        scene
            .batch("effects used.goal", Path::new("."))
            .unwrap()
            .2
            .contains("ABCDEF")
    );
}

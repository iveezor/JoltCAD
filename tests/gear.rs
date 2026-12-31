use joltcad::Scene;
use std::path::Path;

fn run(s: &Scene, code: &str) -> Result<(Scene, String), String> {
    s.batch(code, Path::new("."))
        .map(|(next, _, text)| (next.unwrap_or_else(|| s.clone()), text))
}
fn build(code: &str) -> Scene {
    run(&Scene::default(), code).unwrap().0
}
fn faces(s: &Scene, id: &str) -> usize {
    s.selected(id)
        .unwrap()
        .iter()
        .map(|d| d.1.mesh.indices.len() / 3)
        .sum()
}
fn bounds(s: &Scene, id: &str) -> (glam::Vec3, glam::Vec3) {
    s.selected(id)
        .unwrap()
        .iter()
        .flat_map(|(_, d)| {
            let at = |p: &[f32; 3]| d.matrix.transform_point3((*p).into());
            d.mesh.positions.iter().map(at).collect::<Vec<_>>()
        })
        .fold((glam::Vec3::MAX, glam::Vec3::MIN), |a, p| {
            (a.0.min(p), a.1.max(p))
        })
}

#[test]
fn a_wheel_has_the_asked_size_and_turns_about_x() {
    for tread in ["slick", "gravel", "knobby", "street"] {
        let s = build(&format!(
            "gear w wheel at=1,2,.4 r=.35 width=.05 tread={tread} spokes=24"
        ));
        let (lo, hi) = bounds(&s, "w*");
        let mid = (lo + hi) / 2.;
        assert!(
            (mid - glam::vec3(1., 2., 0.4)).length() < 0.02,
            "{tread} {mid}"
        );
        assert!((hi.y - lo.y - 0.7).abs() < 0.03, "{tread} {}", hi.y - lo.y);
        assert!((hi.z - lo.z - 0.7).abs() < 0.03, "{tread} {}", hi.z - lo.z);
        assert!(hi.x - lo.x < 0.16, "{tread} {}", hi.x - lo.x);
    }
}

#[test]
fn fewer_details_take_fewer_triangles() {
    let count = |lod: &str| faces(&build(&format!("gear w wheel r=.35 lod={lod}")), "w*");
    let (high, mid, low) = (count("high"), count("mid"), count("low"));
    assert!(high > mid && mid > low, "{high} {mid} {low}");
}

#[test]
fn a_chain_reaches_round_its_sprockets() {
    let s = build("gear c chain wheels=0,.3,32/.43,.37,17 x=-.045");
    let (lo, hi) = bounds(&s, "c*");
    // Pitch radius of a sprocket with n teeth.
    let r = |n: f32| 0.0127 / 2. / (std::f32::consts::PI / n).sin();
    assert!((lo.y + r(32.)).abs() < 0.012, "{lo} {}", r(32.));
    assert!((hi.y - 0.43 - r(17.)).abs() < 0.012, "{hi} {}", r(17.));
    assert!(((lo.x + hi.x) / 2. + 0.045).abs() < 0.003, "{lo} {hi}");
}

#[test]
fn every_kind_builds_sound_parts() {
    for code in [
        "gear g sprocket teeth=32 bore=.05",
        "gear g disc r=.09 style=bicycle",
        "gear g disc r=.14 style=motor",
        "gear g cassette cogs=51,45,39,33 step=.0036",
        "gear g chain wheels=0,.3,32/.43,.37,17/.4,.2,11,-1",
        "gear g wheel r=.3 spokes=20",
    ] {
        run(&Scene::default(), &format!("{code};require"))
            .unwrap_or_else(|e| panic!("{code}: {e}"));
    }
}

#[test]
fn wrong_calls_say_what_is_right() {
    let no = |code: &str| run(&Scene::default(), code).err().unwrap();
    assert!(no("gear g").contains("wheel|sprocket|chain|disc|cassette"));
    assert!(no("gear g wheel lod=huge").contains("high|mid|low"));
    assert!(no("gear g disc;gear g disc").contains("delete g.*"));
    assert!(no("gear g wheel tread=round").contains("knobby"));
}

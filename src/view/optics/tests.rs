use super::*;
use std::path::Path;

fn items(code: &str) -> Vec<Draw> {
    crate::Scene::default()
        .batch(code, Path::new("."))
        .unwrap()
        .0
        .unwrap()
        .items()
}
fn top(obj: &Draw) -> Surface<'_> {
    let face = obj
        .mesh
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .position(|i| obj.mesh.normals[i[0] as usize][2] > 0.999)
        .unwrap();
    Surface::sample(obj, face, Vec2::splat(0.5), Vec3::ZERO, Vec3::Z)
}

#[test]
fn strip_light_tracks_grain_and_not_the_paint_color() {
    let draws = items(
        "mat satin 858585 .96 .31;mat grind 858585 .96 .31;mat ridge 858585 .96 .15;mat recess 858585 .96 .72;finish satin anisotropy=.9;finish grind anisotropy=.9 angle=90;box a 1 1 1 :satin;box b 1 1 1 :grind;box c 1 1 1 :ridge;box d 1 1 1 :recess",
    );
    let [a, b, ridge, recess] = std::array::from_fn(|i| top(&draws[i]));
    assert_eq!(a.base, b.base);
    assert_eq!(ridge.base, recess.base);
    let reflected = |s: &Surface<'_>, phi: f32| {
        let (y, x) = phi.sin_cos();
        s.direct(Vec3::Z, (0.48 * (a.t * x + a.b * y) + Vec3::Z).normalize())
            .x
    };
    for n in 0..72 {
        let phi = n as f32 * PI / 36.;
        let x = reflected(&a, phi);
        let y = reflected(&b, phi + PI / 2.);
        assert!((x - y).abs() < 1e-4 * (1. + x), "{n} {x} {y}");
    }
    assert!(reflected(&a, 0.) > reflected(&a, PI / 2.) * 5.);
    assert!(ridge.direct(Vec3::Z, Vec3::Z).x > recess.direct(Vec3::Z, Vec3::Z).x * 50.);
}

#[test]
fn clearcoat_highlight_moves_without_changing_the_colored_base() {
    let draws = items(
        "mat clear 20468A .52 .59;mat chip 20468A .52 .59;finish clear coat=.9 coat_rough=.21;box a 1 1 1 :clear;box b 1 1 1 :chip",
    );
    let coated = top(&draws[0]);
    let bare = top(&draws[1]);
    assert_eq!(coated.base, bare.base);
    let mut values = Vec::new();
    for n in -20..=20 {
        let (x, z) = (n as f32 * 0.012).sin_cos();
        let l = vec3(x, 0., z);
        let a = coated.direct(Vec3::Z, l);
        let b = bare.direct(Vec3::Z, l);
        assert!(a.is_finite() && b.is_finite());
        values.push((a.x, b.x));
    }
    assert!(values[20].0 > values[20].1 * 3.);
    for i in 0..20 {
        assert!(values[i].0 < values[i + 1].0);
        assert!((values[i].0 - values[40 - i].0).abs() < 1e-5);
    }
}

fn light_path(code: &str, direction: Vec3, length: f32) -> Vec3 {
    let draws = items(code);
    let tree = Tree::new(&draws).unwrap();
    shadow(&tree, &draws, vec3(0., -2., 0.), direction, length)
}

#[test]
fn cutouts_have_no_shadow_even_with_saturated_volume_absorption() {
    let color = light_path(
        "mat glass FFFFFF;finish glass alpha=mask opacity=.1 cutoff=.6 transmission=1 thickness=.2 attenuation=020406 distance=.1;box pane 3 .2 3 :glass",
        Vec3::Y,
        5.,
    );
    assert_eq!(color, Vec3::ONE);
}

#[test]
fn nested_media_restore_absorption_at_the_exit_and_stop_at_the_light() {
    let code = "mat glass FFFFFF;finish glass transmission=1 thickness=1 attenuation=80FFFF distance=1;mat water FFFFFF;finish water transmission=1 ior=1.333 thickness=.5 attenuation=FF80FF distance=1;box outer 5 1 5 :glass;box inner 4 .5 4 :water";
    let one = items(code);
    let tint = one[0].mat.finish.as_ref().unwrap().attenuation[1]
        .min(one[1].mat.finish.as_ref().unwrap().attenuation[1]);
    // First and last .25 m are glass. The middle .5 m is water.
    for angle in [0f32, 0.2, 0.47] {
        let (x, y) = angle.sin_cos();
        let color = light_path(code, vec3(x, y, 0.), 5.);
        let a = tint.powf(0.5 / y);
        assert!(color.abs_diff_eq(vec3(a, a, 1.), 3e-5), "{color} {a}");
    }
    let halfway = light_path(code, Vec3::Y, 2.);
    assert!(
        halfway.abs_diff_eq(vec3(tint.powf(0.25), tint.powf(0.25), 1.), 3e-5),
        "{halfway}"
    );
}

#[test]
fn wax_and_membranes_distinguish_wavelength_path_and_backlighting() {
    let draws = items(
        "mat wax F3CDAC 0 .7;subsurface wax .8 .01 FFFFFF;finish wax scatter=.045,.018,.009;mat wing E7ADAD 0 .6;finish wing membrane=.6;box a .4 .1 .2 :wax;box b .4 .002 .2 :wing",
    );
    let wax = top(&draws[0]);
    let thin = wax.scatter(0.003);
    let thick = wax.scatter(0.036);
    assert!(thin.cmpgt(thick).all());
    assert!(thick.x > thick.y && thick.y > thick.z);
    assert!(thick.x > thick.z * 10.);
    let wing = top(&draws[1]);
    assert!((wing.through() - 0.6).abs() < 1e-6);
    assert_eq!(wing.direct(Vec3::Z, -Vec3::Z), Vec3::ZERO);
}

#[test]
fn total_internal_reflection_and_parallel_glass_surfaces() {
    let d = vec3(0.9, -0.4358899, 0.).normalize();
    assert!(refract(d, Vec3::Y, 1.5).is_none());
    let inside = refract(d, Vec3::Y, 1. / 1.5).unwrap();
    let outside = refract(inside, Vec3::Y, 1.5).unwrap();
    assert!(outside.abs_diff_eq(d, 1e-5));
}

#[test]
fn nested_refraction_uses_the_surrounding_index_until_the_matching_exit() {
    let draws = items(
        "mat shell FFFFFF;finish shell transmission=1 ior=1.52 thickness=.1;mat liquid FFFFFF;finish liquid transmission=1 ior=1.33 thickness=.06;box a 1 1 1 :shell;box b .5 .5 .5 :liquid",
    );
    let a = top(&draws[0]);
    let b = top(&draws[1]);
    let mut path = Media::default();
    assert_eq!(path.ratio(0, &a, true), 1.52);
    path.through(0, &a, true);
    assert!((path.ratio(1, &b, true) - 1.33 / 1.52).abs() < 1e-6);
    path.through(1, &b, true);
    assert!((path.ratio(1, &b, false) - 1.33 / 1.52).abs() < 1e-6);
    path.through(1, &b, false);
    assert_eq!(path.ratio(0, &a, false), 1.52);
    path.through(0, &a, false);
    assert_eq!(path.ratio(1, &b, true), 1.33);
}

#[test]
fn retroreflection_sheen_and_distant_glass_shadow_stay_finite_and_transmissive() {
    // Non-integer sheen exponent at exact retroreflection must never produce NaN.
    let draws = items(
        "mat a 808080 0 .5;finish a sheen_rough=.3;mat b 808080 0 .5;finish b sheen=FFFFFF sheen_rough=.3;box p 1 1 1 :a;box q 1 1 1 :b",
    );
    let v = vec3(0.3, -0.4, 0.8660254).normalize();
    for d in &draws {
        let s = top(d);
        assert!(s.direct(v, v).is_finite());
        assert!(s.direct(Vec3::Z, Vec3::Z).is_finite());
    }
    // Distant clear glass pane (> 32 m from ray origin) must not self-intersect into black.
    let far = items(
        "mat glass FFFFFF;finish glass transmission=1 thickness=.1;box pane 4 .1 4 @0,100,0 :glass",
    );
    let tree = Tree::new(&far).unwrap();
    let t = shadow(&tree, &far, Vec3::ZERO, Vec3::Y, 200.);
    assert!(t.min_element() > 0.9, "distant glass turned opaque: {t}");
}

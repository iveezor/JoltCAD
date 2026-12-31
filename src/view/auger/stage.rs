//! Orbits and the set around a subject.
use super::{
    framing::{SENSOR, axes, is_ground},
    *,
};
use crate::{Material, Mesh};

/// Evenly spaced views on one circle that never lose a corner.
pub(super) fn orbit(
    (lo, hi): (Vec3, Vec3),
    elevation: f32,
    (w, h): (u32, u32),
) -> impl Fn(f32) -> Res<Saved> {
    let center = (lo + hi) * 0.5;
    let half = (hi - lo) * 0.5;
    const LENS: f32 = 60.;
    let tan_x = SENSOR / LENS * 0.5 * 0.86;
    let tan_y = tan_x * h as f32 / w as f32;
    let wide = half.truncate().length();
    let (rise, run) = (axes([0., elevation])[0].z, axes([0., elevation])[2].z);
    let far = (wide / tan_x)
        .hypot(wide)
        .max(wide * run + half.z * rise + (wide * rise + half.z * run) / tan_y)
        .max(0.002);
    move |turn| {
        let out = axes([32. + 360. * turn, elevation])[0];
        Saved::aim(center + out * far, center, LENS, SENSOR, (w, h))
    }
}

/// True when a wide, thin and low part already serves as the ground.
fn grounded(items: &[Draw], area: (Vec3, Vec3)) -> bool {
    items
        .iter()
        .filter_map(Draw::world_bounds)
        .any(|b| is_ground(b, area))
}
pub(super) fn set(
    items: &[Draw],
    area: (Vec3, Vec3),
    floor: &str,
    sky: &str,
    camera: Vec3,
) -> Res<Vec<Draw>> {
    let color = match floor {
        "off" => return Ok(Vec::new()),
        // Scenery with its own ground still needs something to stand on, but
        // a captured panorama already shows it.
        "auto" if sky == "scene" || sky.ends_with(".hdr") && grounded(items, area) => {
            return Ok(Vec::new());
        }
        "auto" | "on" if sky == "day" => [0.38, 0.355, 0.32],
        "auto" | "on" => [0.72; 3],
        hex => {
            let v = u32::from_str_radix(hex, 16)
                .ok()
                .filter(|_| hex.len() == 6)
                .ok_or("floor is auto, on, off or RRGGBB")?;
            lighting::linear(crate::media::unpack_rgb(v)).to_array()
        }
    };
    let (lo, hi) = area;
    let center = (lo + hi) * 0.5;
    let size = (hi - lo).length().max(1e-3);
    let reach = (camera - center).length();
    // Outdoors the ground runs to the horizon. A studio has a curved sweep.
    let profile: Vec<Vec2> = if sky == "day" || sky.ends_with(".hdr") {
        let far = size * 600.;
        (0..=24)
            .map(|i| vec2(far * (i as f32 / 24.).powi(4), 0.))
            .collect()
    } else {
        let flat = (reach * 2.2).max(size * 6.);
        let bend = flat * 0.35;
        let mut p: Vec<_> = (0..=8)
            .map(|i| vec2(flat * (i as f32 / 8.).powi(2), 0.))
            .collect();
        p.extend((1..=16).map(|i| {
            let (s, c) = (i as f32 / 16. * std::f32::consts::FRAC_PI_2).sin_cos();
            vec2(flat + bend * s, bend * (1. - c))
        }));
        p
    };
    const SIDES: usize = 96;
    let base = vec3(center.x, center.y, lo.z - size * 1e-5);
    let mut mesh = Mesh::default();
    for (i, q) in profile.iter().enumerate() {
        let a = profile[i.saturating_sub(1)];
        let b = profile[(i + 1).min(profile.len() - 1)];
        let t = (b - a).normalize_or(Vec2::X);
        for k in 0..SIDES {
            let (s, c) = (k as f32 / SIDES as f32 * std::f32::consts::TAU).sin_cos();
            mesh.positions
                .push((base + vec3(c * q.x, s * q.x, q.y)).to_array());
            mesh.normals.push([-t.y * c, -t.y * s, t.x]);
            mesh.uvs.push([c * q.x, s * q.x]);
        }
    }
    for i in 0..profile.len() - 1 {
        for k in 0..SIDES {
            let n = (k + 1) % SIDES;
            let at = |ring: usize, k: usize| (ring * SIDES + k) as u32;
            if i > 0 {
                mesh.indices.extend([at(i, k), at(i + 1, k), at(i, n)]);
            }
            mesh.indices.extend([at(i, n), at(i + 1, k), at(i + 1, n)]);
        }
    }
    Ok(vec![Draw {
        mesh: Arc::new(mesh),
        matrix: glam::Mat4::IDENTITY,
        mat: Material {
            color,
            roughness: if sky == "day" { 0.95 } else { 0.55 },
            ..Default::default()
        },
    }])
}

/// A white ground that shows nothing but the shadow of the subject.
pub(super) fn catcher((lo, hi): (Vec3, Vec3)) -> Draw {
    let size = (hi - lo).length().max(1e-3);
    let center = ((lo + hi) * 0.5).truncate();
    let far = size * 600.;
    let mesh = Mesh {
        positions: [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)]
            .map(|(x, y)| [center.x + x * far, center.y + y * far, lo.z - size * 1e-5])
            .to_vec(),
        normals: vec![[0., 0., 1.]; 4],
        uvs: vec![[0.; 2]; 4],
        indices: vec![0, 1, 2, 0, 2, 3],
    };
    Draw {
        mesh: Arc::new(mesh),
        matrix: glam::Mat4::IDENTITY,
        mat: Material {
            color: [0.72; 3],
            roughness: 1.,
            ..Default::default()
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Pixel rectangle covered by a part.
    fn cover(view: Saved, d: &Draw) -> (Vec2, Vec2) {
        let p = project(view);
        d.mesh
            .positions
            .iter()
            .map(|&q| p.project(d.matrix.transform_point3(q.into())).unwrap())
            .map(|q| vec2(q.x, q.y))
            .fold((Vec2::MAX, Vec2::MIN), |(a, b), q| (a.min(q), b.max(q)))
    }
    #[test]
    fn portraits_fill_the_frame_and_orbits_keep_every_corner() {
        for part in [
            "box a 1 1 1",
            "box a 12 .2 .1",
            "box a .02 .02 3",
            "sphere a .5",
        ] {
            let (scene, ..) = Scene::default().batch(part, Path::new(".")).unwrap();
            let items = scene.unwrap().items();
            for azimuth in [0., 32., 200.] {
                let view = Framing::new([azimuth, 14.], (800, 600))
                    .portrait(&items)
                    .unwrap();
                let (a, b) = cover(view, &items[0]);
                assert!(
                    a.min_element() > 40. && b.x < 760. && b.y < 560.,
                    "{part} {a} {b}"
                );
                assert!(b.x - a.x > 660. || b.y - a.y > 495., "{part} {a} {b}");
            }
            let turn = orbit(bounds(&items).unwrap(), 14., (800, 600));
            for view in (0..9).map(|i| turn(i as f32 / 9.).unwrap()) {
                let (a, b) = cover(view, &items[0]);
                assert!(
                    a.min_element() > 0. && b.x < 800. && b.y < 600.,
                    "{part} {a} {b}"
                );
            }
        }
    }
    #[test]
    fn a_house_on_a_field_frames_the_house() {
        let code = "box field 80 80 .2 @0,0,-.1;box house 4 4 3 @5,5,1.5";
        let items = Scene::default()
            .batch(code, Path::new("."))
            .unwrap()
            .0
            .unwrap()
            .items();
        let view = Framing::new([32., 14.], (800, 600))
            .portrait(&items)
            .unwrap();
        let (a, b) = cover(view, &items[1]);
        assert!(b.y - a.y > 400. || b.x - a.x > 560., "{a} {b}");
    }
    #[test]
    fn sweep_faces_up_and_skips_grounded_scenes() {
        let area = (Vec3::splat(-0.5), Vec3::splat(0.5));
        let floor = set(&[], area, "on", "studio", vec3(0., -4., 1.)).unwrap();
        for face in 0..floor[0].mesh.indices.len() / 3 {
            let n = floor[0].face_normal(face);
            assert!(n.z > -1e-3 && n.length() > 0.9, "{face} {n}");
        }
        let scene = Scene::default()
            .batch("box lawn 4 4 .1;box shed 1 1 1 @0,0,.55", Path::new("."))
            .unwrap()
            .0
            .unwrap();
        let items = scene.items();
        let area = bounds(&items).unwrap();
        assert!(
            set(&items, area, "auto", "x.hdr", Vec3::ONE)
                .unwrap()
                .is_empty()
        );
        assert_eq!(set(&items, area, "on", "day", Vec3::ONE).unwrap().len(), 1);
    }
}

//! End-to-end checks against the PNGs the CLI and the MCP server return.
use joltcad::{
    Scene,
    effects::{Effect, Face, Image, Mode, Sheet},
    view,
};
use std::{path::Path, sync::Arc};

const W: usize = 96;
fn edit(s: &Scene, code: &str) -> Scene {
    s.batch(code, Path::new(".")).unwrap().0.unwrap()
}
fn scene(code: &str) -> Scene {
    edit(&Scene::default(), code)
}
fn capture(s: &Scene, time: f32, az: f32, el: f32) -> Vec<u8> {
    let bytes = view::render_scene(s, time, W as u32, W as u32, az, el).unwrap();
    let mut decoder = png::Decoder::new(bytes.as_slice()).read_info().unwrap();
    let mut pixels = vec![0; decoder.output_buffer_size()];
    decoder.next_frame(&mut pixels).unwrap();
    pixels
}
fn front(s: &Scene, t: f32) -> Vec<u8> {
    capture(s, t, 0., 0.)
}
fn pixel(rgb: &[u8], x: usize, y: usize) -> [u8; 3] {
    let i = (y * W + x) * 3;
    rgb[i..i + 3].try_into().unwrap()
}
fn row(rgba: &[u8]) -> Arc<Image> {
    Arc::new(Image {
        file: "fixture.png".into(),
        width: (rgba.len() / 4) as u32,
        height: 1,
        rgba: rgba.to_owned(),
        png: vec![],
    })
}
fn panel(face: Face, sheet: Sheet) -> Scene {
    let mut s = scene("box wall 2 2 2");
    s.effects.items.insert(
        "banner".into(),
        Effect::Panel {
            target: "wall".into(),
            face,
            sheet,
            opacity: 1.,
        },
    );
    s
}

#[test]
fn legacy_unchanged_and_solid_ignores_materials_and_effects() {
    let legacy = scene("mat ruby D52010;box wall 1 .4 1 :ruby");
    let canonical = view::render(&legacy.items(), 96, 96, 30., 21.).unwrap();
    assert!(canonical == view::render_scene(&legacy, 0., 96, 96, 30., 21.).unwrap());
    let clay = edit(&legacy, "lighting solid");
    let mut extras = edit(
        &clay,
        "mat ruby 010CF3 1 .24;particles spark sparks 2 2 2;light sun 0 -1 0 70FF00 5 3",
    );
    assert!(front(&clay, 0.) == front(&extras, 1.));
    extras.effects.mode = Mode::Studio;
    assert!(front(&extras, 1.) != front(&clay, 1.));
}

#[test]
fn day_night_and_bounded_point_light() {
    let night = scene("box block 2 .2 2;lighting studio 22 1 181818");
    let day = edit(&night, "lighting studio 14");
    let dark = front(&night, 0.);
    let lit = front(&day, 0.);
    assert!(pixel(&lit, 48, 48)[1] > pixel(&dark, 48, 48)[1] + 40);
    let point = edit(&night, "light amber 0 -.25 0 FF0000 .6 2");
    let warm = front(&point, 0.);
    assert!(pixel(&warm, 48, 48)[0] > pixel(&dark, 48, 48)[0] + 50);
    assert_eq!(pixel(&warm, 19, 19), pixel(&dark, 19, 19));
    let back = edit(&night, "light amber 0 .25 0 FF0000 6 6");
    assert!(front(&back, 0.) == dark);
}

#[test]
fn panel_frames_clamp_without_neighbor_bleed_and_respect_occlusion() {
    let s = panel(
        Face::Front,
        Sheet {
            image: row(&[255, 0, 0, 255, 0, 255, 0, 255]),
            cols: 2,
            rows: 1,
            fps: 2.,
        },
    );
    let first = front(&s, 0.);
    let second = front(&s, 0.5);
    assert!(first == front(&s, 1.));
    for x in [10, 48, 85] {
        assert_eq!(pixel(&first, x, 48), [255, 0, 0]);
        assert_eq!(pixel(&second, x, 48), [0, 255, 0]);
    }
    let post = edit(&s, "box post .4 .5 2 @0,-1.5,0");
    let view = front(&post, 0.);
    assert_ne!(pixel(&view, 48, 48), [255, 0, 0]);
    assert_eq!(pixel(&view, 28, 48), [255, 0, 0]);
    assert!(capture(&post, 0., 180., 0.) == capture(&post, 0.5, 180., 0.));
}

#[test]
fn six_faces_project_outward_keep_text_readable_and_preserve_transparency() {
    let sheet = Sheet {
        image: row(&[255, 0, 0, 255, 0, 255, 0, 0]),
        cols: 1,
        rows: 1,
        fps: 0.,
    };
    for (face, az, el) in [
        (Face::Front, 0., 0.),
        (Face::Right, 90., 0.),
        (Face::Left, -90., 0.),
        (Face::Back, 180., 0.),
        (Face::Top, 0., 90.),
        (Face::Bottom, 0., -90.),
    ] {
        let s = panel(face, sheet.clone());
        let plain = scene("box wall 2 2 2");
        let image = capture(&s, 0., az, el);
        assert_eq!(pixel(&image, 18, 48), [255, 0, 0], "{face:?}");
        assert_eq!(
            pixel(&image, 78, 48),
            pixel(&capture(&plain, 0., az, el), 78, 48),
            "{face:?}"
        );
    }
    let mirrored = edit(&panel(Face::Front, sheet), "scale wall -1 1 1");
    assert_eq!(pixel(&front(&mirrored, 0.), 18, 48), [255, 0, 0]);
}

#[test]
fn hologram_bobs_and_cannot_shine_through_a_wall() {
    let plain = scene("box block 2 .2 2");
    let mut s = plain.clone();
    let holo = |y| Effect::Hologram {
        position: [0., y, 0.].into(),
        color: [120, 238, 255],
        width: 1.,
        height: 1.,
        sheet: Sheet {
            image: row(&[255, 255, 255, 255]),
            cols: 1,
            rows: 1,
            fps: 0.,
        },
    };
    s.effects.items.insert("emblem".into(), holo(1.));
    assert!(front(&s, 0.4) == front(&plain, 0.4));
    s.effects.items.insert("emblem".into(), holo(-1.));
    let raised = front(&s, 0.4);
    assert!(raised != front(&plain, 0.4));
    assert!(raised != front(&s, 1.4));
    assert!(raised == front(&s, 0.4));
}

#[test]
fn particles_are_time_addressable_with_or_without_a_model() {
    for kind in ["fire", "smoke", "sparks"] {
        let s = scene(&format!("particles plume {kind} 0 0 0 40 1 2 .35"));
        let first = front(&s, 0.33);
        assert!(first != front(&s, 0.69), "{kind}");
        assert!(first == front(&s, 0.33));
        let mut clear = s.clone();
        if let Effect::Particles { sprite, .. } = clear.effects.items.get_mut("plume").unwrap() {
            *sprite = Some(row(&[255, 0, 255, 0]));
        }
        let hidden = front(&clear, 0.33);
        assert!(hidden != first);
        assert!(hidden == front(&clear, 0.69));
    }
    for time in [-1., f32::INFINITY, f32::NAN] {
        assert!(view::render_scene(&Scene::default(), time, 20, 20, 0., 0.).is_err());
    }
}

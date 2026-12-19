use joltcad::{
    Scene,
    session::{Request, Session},
    view::render_camera,
};
use std::{
    fs,
    path::{Path, PathBuf},
};

struct Sandbox(PathBuf);
impl Sandbox {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "jolt-camera-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn png(&self, name: &str, color: [u8; 3]) {
        let mut enc = png::Encoder::new(fs::File::create(self.0.join(name)).unwrap(), 1, 1);
        enc.set_color(png::ColorType::Rgb);
        enc.write_header()
            .unwrap()
            .write_image_data(&color)
            .unwrap();
    }
}
impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const EYE: [f32; 3] = [0., 0., 1.];
const TARGET: [f32; 3] = [0., 1., 1.];

fn scene(code: &str) -> Scene {
    Scene::default()
        .batch(code, Path::new("."))
        .unwrap()
        .0
        .unwrap()
}
fn image(s: &Scene, fov: f32) -> Vec<u8> {
    let bytes = render_camera(s, 0., 160, 120, EYE, TARGET, fov).unwrap();
    let mut reader = png::Decoder::new(bytes.as_slice()).read_info().unwrap();
    let mut rgb = vec![0; reader.output_buffer_size()];
    reader.next_frame(&mut rgb).unwrap();
    rgb
}
fn pixel(data: &[u8], x: usize, y: usize) -> [u8; 3] {
    let i = 3 * (y * 160 + x);
    data[i..i + 3].try_into().unwrap()
}

#[test]
fn vertical_fov_is_perspective_and_independent_of_target_range() {
    let s = scene("mat red FF0000;box badge 1 .02 1 @0,2.01,1 :red;lighting studio 14");
    let png = render_camera(&s, 0., 160, 120, EYE, TARGET, 90.).unwrap();
    assert!(png == render_camera(&s, 0., 160, 120, EYE, [0., 20., 1.], 90.).unwrap());
    let image90 = image(&s, 90.);
    let image45 = image(&s, 45.);
    // At two metres a metre-wide sign subtends 30 pixels in a 120 px tall 90° view.
    let red = |[r, g, b]: [u8; 3]| r > g && r > b;
    assert!(red(pixel(&image90, 93, 60)));
    assert!(!red(pixel(&image90, 96, 60)));
    assert!(red(pixel(&image45, 96, 60)));
    assert!(!red(pixel(&image90, 80, 43)));
    assert!(red(pixel(&image90, 80, 46)));
    let night = scene("lighting studio 20");
    assert_ne!(pixel(&image90, 80, 0), pixel(&image(&night, 90.), 80, 0));
}

#[test]
fn clip_floor_beams_and_hidden_geometry_before_projection() {
    let s = scene(
        "mat red FF0000;box floor 12 12 .1 @0,0,-.05 :red;box behind 10 .1 10 @0,-1,0;box near 1 .005 1 @0,.01,1;lighting studio 14",
    );
    let frame = image(&s, 90.);
    for x in [2, 70, 80, 156] {
        let [r, g, b] = pixel(&frame, x, 113);
        assert!(r > g && r > b, "floor missing at {x}");
    }
    let [r, _, b] = pixel(&frame, 80, 25);
    assert!(r < b, "near wall obscures sky");
    let beam = scene("beam a .2 -1 1 .2 2 1 .04 FF0000;lighting studio 20");
    let [r, g, b] = pixel(&image(&beam, 90.), 130, 60);
    assert!(r > g && r > b, "clipped beam missing");
}

#[test]
fn side_panel_and_surface_maps_survive_clipping() {
    let dir = Sandbox::new();
    dir.png("sign.png", [255, 0, 255]);
    dir.png("rough.png", [30; 3]);
    let s = scene("box wall .2 8 3 @-1,0,1;lighting studio 15");
    let modified = |code: &str| s.batch(code, &dir.0).unwrap().0.unwrap();
    let posted = modified("panel sign wall right sign.png");
    let panel = image(&posted, 90.);
    for x in [1, 32, 60] {
        let [r, g, b] = pixel(&panel, x, 60);
        assert!(
            r > 200 && b > 200 && g < 15,
            "truncated panel at {x}: {r} {g} {b}"
        );
    }
    let polished = modified("pbr @wall rough.png - -");
    assert!(image(&polished, 90.) != image(&s, 90.));
}

#[test]
fn invalid_view_never_publishes_an_edit_and_valid_proof_is_640_by_512() {
    let d = Sandbox::new();
    let path = d.0.join("proof.forge");
    let mut session = Session::open(&path).unwrap();
    let request = || Request {
        code: "start kit lobby hall theme=play wear=2;lighting studio 20",
        preview: Some((640, 512, 0., 0.)),
        ..Default::default()
    };
    for (eye, target, fov) in [
        (EYE, EYE, 55.),
        (EYE, [0., 0., 2.], 55.),
        ([f32::NAN; 3], TARGET, 55.),
        (EYE, TARGET, 151.),
        (EYE, TARGET, 0.),
        (EYE, TARGET, f32::INFINITY),
    ] {
        assert!(
            session
                .apply_camera(request(), false, eye, target, fov)
                .is_err()
        );
        assert!(!path.exists());
    }
    let reply = session
        .apply_camera(request(), false, [0., -3.45, 1.5], [0., 2., 1.9], 55.)
        .unwrap();
    assert!(reply.saved);
    let png = reply.png.unwrap();
    assert_eq!(&png[16..24], &[0, 0, 2, 128, 0, 0, 2, 0]);
    assert!(!fs::read_to_string(&path).unwrap().contains("viewpoint"));
    let (_, log, _) = session
        .scene()
        .batch("viewpoint 0,-3.45,1.5 0,2,1.9 55;viewpoint off", &d.0)
        .unwrap();
    assert!(log.contains("viewpoint off"));
    for code in [
        "viewpoint 0,0,1 0,0,2 90",
        "viewpoint 0,0,1 0,0,1 50",
        "viewpoint 0,0,0 0,1,0 3",
    ] {
        assert!(session.scene().batch(code, &d.0).is_err());
    }
}

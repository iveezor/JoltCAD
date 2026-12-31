use joltcad::Scene;
use std::path::{Path, PathBuf};

struct Dir(PathBuf);
impl Dir {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!("Jolt-Intake-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&p).unwrap();
        Self(p)
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}
fn run(s: &Scene, code: &str, dir: &Path) -> Result<Scene, String> {
    s.batch(code, dir).map(|r| r.0.unwrap())
}
fn tell(s: &Scene, code: &str, dir: &Path) -> (Scene, String) {
    let (next, _, text) = s.batch(code, dir).unwrap();
    (next.unwrap(), text)
}
fn faces(s: &Scene, id: &str) -> usize {
    s.selected(id)
        .unwrap()
        .iter()
        .map(|(_, d)| d.mesh.indices.len() / 3)
        .sum()
}
fn bounds(s: &Scene, id: &str) -> (glam::Vec3, glam::Vec3) {
    let mut lo = glam::Vec3::splat(f32::INFINITY);
    let mut hi = -lo;
    for (_, d) in s.selected(id).unwrap() {
        for p in &d.mesh.positions {
            let p = d.matrix.transform_point3((*p).into());
            lo = lo.min(p);
            hi = hi.max(p);
        }
    }
    (lo, hi)
}
const TOY: &str = "mat red C03020 0 .5;mat blue 2040C0 .8 .3;box body .4 .8 .3 .03 @0,0,.5 :red;box head .3 .3 .3 .03 @0,-.45,.75 :blue;cylinder leg .06 .4 16 @.12,-.25,.2 :red;cylinder leh .06 .4 16 @-.12,-.25,.2 :red;cylinder lei .06 .4 16 @.12,.25,.2 :red;cylinder lej .06 .4 16 @-.12,.25,.2 :red";

#[test]
fn a_glb_comes_back_the_right_way_up_with_its_colors() {
    let d = Dir::new("glb");
    let toy = run(&Scene::default(), TOY, &d.0).unwrap();
    std::fs::write(d.0.join("Toy.glb"), toy.glb(None).unwrap()).unwrap();
    let (s, text) = tell(
        &Scene::default(),
        "import pet Toy.glb height=2 at=1,0,0 join=off",
        &d.0,
    );
    assert!(text.contains("6 parts"), "{text}");
    let (lo, hi) = bounds(&s, "pet*");
    assert!(lo.z.abs() < 1e-4 && (hi.z - 2.).abs() < 1e-4, "{lo} {hi}");
    // The head still looks toward -Y.
    let (a, b) = (bounds(&toy, "head"), bounds(&toy, "*"));
    let k = 2. / (b.1.z - b.0.z);
    assert!(((hi.y - lo.y) - (b.1.y - b.0.y) * k).abs() < 1e-3);
    assert!(a.0.y < b.1.y - 0.9);
    let colors: std::collections::BTreeSet<_> = s
        .draws()
        .iter()
        .map(|(_, d)| d.mat.color.map(|c| (c * 100.).round() as i32))
        .collect();
    assert_eq!(colors.len(), 2);
    // Same bytes, same scene, also when the file is read again.
    let again = run(
        &Scene::default(),
        "import pet Toy.glb height=2 at=1,0,0 join=off",
        &d.0,
    )
    .unwrap();
    assert_eq!(s.glb(None).unwrap(), again.glb(None).unwrap());
    for bad in [
        "import pet ../Toy.glb",
        "import pet None.glb",
        "import pet Toy.stl",
        "import pet Toy.glb height=0",
        "import pet Toy.glb size=1 height=1",
    ] {
        assert!(run(&Scene::default(), bad, &d.0).is_err(), "{bad}");
    }
    let bytes = toy.glb(None).unwrap();
    for cut in [3, 19, 200, bytes.len() - 9] {
        std::fs::write(d.0.join("Cut.glb"), &bytes[..cut]).unwrap();
        assert!(run(&Scene::default(), "import x Cut.glb", &d.0).is_err());
    }
}

#[test]
fn obj_polygons_negative_indices_and_materials_load() {
    let d = Dir::new("obj");
    std::fs::write(
        d.0.join("Box.obj"),
        "mtllib Box.mtl\no cube\nv 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nv 0 0 1\nv 1 0 1\nv 1 1 1\nv 0 1 1\nusemtl green\nf 4 3 2 1\nf 5 6 7 8\nf 1 2 6 5\nf -6 -5 -1 -2\nf 2 3 7 6\nf 4 1 5 8\n",
    )
    .unwrap();
    std::fs::write(d.0.join("Box.mtl"), "newmtl green\nKd 0 .5 0\n").unwrap();
    let (s, text) = tell(
        &Scene::default(),
        "import cube Box.obj size=1;require",
        &d.0,
    );
    assert!(
        text.contains("12 triangles 1 shells open_edges=0"),
        "{text}"
    );
    let c = s.draws()[0].1.mat.color;
    assert!(c[1] > 0.1 && c[0] == 0.);
}

#[test]
fn remesh_joins_parts_into_one_closed_skin_on_budget() {
    let d = Dir::new("join");
    let toy = run(&Scene::default(), TOY, &d.0).unwrap();
    let (s, text) = tell(
        &toy,
        "remesh * 1500 name=pet texture=256 detail=96;shells pet;require 1500",
        &d.0,
    );
    assert!(
        text.contains("shells=1") && text.contains("fused"),
        "{text}"
    );
    assert_eq!(s.draws().len(), 1);
    assert!(faces(&s, "pet") > 1400);
    let ((a, b), (c, e)) = (bounds(&toy, "*"), bounds(&s, "pet"));
    assert!((a - c).abs().max_element() < 0.012 && (b - e).abs().max_element() < 0.012);
    let mat = &s.draws()[0].1.mat;
    let t = mat.texture.as_ref().unwrap();
    let red = t.rgb.chunks(3).filter(|c| c[0] > 150 && c[2] < 80).count();
    let blue = t.rgb.chunks(3).filter(|c| c[2] > 150 && c[0] < 80).count();
    assert!(red > 5000 && blue > 1500, "{red} {blue}");
    assert!(mat.maps.metallic.is_some() && mat.maps.roughness.is_some());
    // The result is an ordinary part: it exports, undoes and repeats.
    let again = run(&toy, "remesh * 1500 name=pet texture=256 detail=96", &d.0).unwrap();
    assert_eq!(s.glb(None).unwrap(), again.glb(None).unwrap());
}

#[test]
fn a_closed_surface_keeps_its_corners_and_mirror() {
    let d = Dir::new("mirror");
    let s = run(&Scene::default(), "box a 1 2 .5 .1 4;catmull a 2", &d.0).unwrap();
    let (s, text) = tell(&s, "remesh a 600 texture=off;require 600", &d.0);
    assert!(text.contains("mirrored across x"), "{text}");
    let mesh = s.draws()[0].1.mesh.clone();
    let near = |p: glam::Vec3| {
        mesh.positions
            .iter()
            .map(|q| p.distance((*q).into()))
            .fold(9f32, f32::min)
    };
    let shift = s.draws()[0].1.matrix.w_axis.x;
    assert!(shift.abs() < 1e-3);
    for p in &mesh.positions {
        assert!(near(glam::Vec3::new(-p[0], p[1], p[2])) < 1e-4);
    }
    // A plain box needs new points first, then keeps its sharp size.
    let b = run(
        &Scene::default(),
        "box b 1 1 1;remesh b 700 texture=off",
        &d.0,
    )
    .unwrap();
    let (lo, hi) = bounds(&b, "b");
    assert!((hi - lo - 1.).abs().max_element() < 2e-3, "{}", hi - lo);
    assert!((600..=700).contains(&faces(&b, "b")));
}

#[test]
fn open_sheets_and_inside_out_parts_still_close() {
    let d = Dir::new("open");
    // An open bowl, an inside-out cube and a sheet, from a file.
    let mut obj = String::from("o cube\n");
    for p in [
        "0 0 0", "1 0 0", "1 1 0", "0 1 0", "0 0 1", "1 0 1", "1 1 1", "0 1 1",
    ] {
        obj += &format!("v {p}\n");
    }
    obj += "f 1 2 3 4\nf 8 7 6 5\nf 5 6 2 1\nf 7 8 4 3\nf 6 7 3 2\n";
    obj += "o sheet\nv .5 .5 .5\nv 2 .5 .5\nv 2 .5 1.5\nv .5 .5 1.5\nf 9 10 11 12\n";
    std::fs::write(d.0.join("Bad.obj"), obj).unwrap();
    let (s, _) = tell(&Scene::default(), "import m Bad.obj size=1", &d.0);
    let (s, text) = tell(&s, "remesh m 900 texture=128 detail=80;require 900", &d.0);
    assert!(text.contains("fused"), "{text}");
    let (lo, hi) = bounds(&s, "m");
    assert!(((hi - lo).max_element() - 1.).abs() < 0.03, "{lo} {hi}");
    assert!(run(&s, "remesh m 900 solid=maybe", &d.0).is_err());
    assert!(run(&s, "remesh nothing 900", &d.0).is_err());
    assert!(run(&s, "remesh m 10", &d.0).is_err());
}

#[test]
fn mirrored_parts_keep_their_colors() {
    let d = Dir::new("mirror");
    let s = run(
        &Scene::default(),
        "mat red D02018 0 .6;mat blue 1830D0 0 .6;box body .8 .5 .5 .05 @0,0,.5 :blue;box arm .4 .2 .2 .03 @.55,0,.5 :red;mirror arm brm x;remesh body,arm,brm new=skin tris=2000 res=512",
        &d.0,
    )
    .unwrap();
    let (_, part) = s.selected("skin").unwrap().remove(0);
    let t = part.mat.texture.clone().unwrap();
    let (mut red, mut all) = ([0; 2], [0; 2]);
    for f in part.mesh.indices.as_chunks::<3>().0 {
        let at = |v: &[f32]| v.iter().sum::<f32>() / 3.;
        let x = at(&[f[0], f[1], f[2]].map(|i| part.mesh.positions[i as usize][0]));
        let x = part.matrix.transform_point3(glam::vec3(x, 0., 0.)).x;
        if x.abs() < 0.5 {
            continue;
        }
        let u = at(&[f[0], f[1], f[2]].map(|i| part.mesh.uvs[i as usize][0]));
        let v = at(&[f[0], f[1], f[2]].map(|i| part.mesh.uvs[i as usize][1]));
        let k = (v * t.height as f32) as usize * t.width as usize + (u * t.width as f32) as usize;
        let side = usize::from(x < 0.);
        all[side] += 1;
        red[side] += usize::from(t.rgb[k * 3] > 2 * t.rgb[k * 3 + 2]);
    }
    assert!(all[0] > 20 && all[1] > 20, "{all:?}");
    assert!(
        red[0] * 10 > all[0] * 9 && red[1] * 10 > all[1] * 9,
        "{red:?} {all:?}"
    );
}

#[test]
fn a_picture_with_holes_survives_every_format() {
    let d = Dir::new("holes");
    let side = 32u32;
    let mut px = vec![];
    for i in 0..side * side {
        let r = glam::vec2((i % side) as f32 - 15.5, (i / side) as f32 - 15.5).length();
        px.extend([60, 160, 40, if r < 12. { 255 } else { 0 }]);
    }
    let mut enc = png::Encoder::new(
        std::fs::File::create(d.0.join("leaf.png")).unwrap(),
        side,
        side,
    );
    enc.set_color(png::ColorType::Rgba);
    enc.write_header().unwrap().write_image_data(&px).unwrap();
    let s = run(
        &Scene::default(),
        "mat leaf FFFFFF 0 .6 leaf.png;box card 1 .01 1 @0,0,.6 :leaf",
        &d.0,
    )
    .unwrap();
    let holed = |s: &Scene| {
        s.selected("*").unwrap().iter().any(|(_, d)| {
            let f = d.mat.finish.as_ref();
            f.is_some_and(|f| f.cutout.as_ref().is_some_and(|t| t.width == side))
        })
    };
    assert!(holed(&s));
    let mut open = joltcad::session::Session::open(&d.0.join("s.forge")).unwrap();
    for code in [
        "mat leaf FFFFFF 0 .6 leaf.png;box card 1 .01 1 @0,0,.6 :leaf",
        "export leaf.glb",
        "export leaf.fbx",
    ] {
        let request = joltcad::session::Request {
            code,
            ..Default::default()
        };
        open.apply(request).unwrap();
    }
    for file in ["leaf.glb", "leaf.fbx"] {
        let back = run(&Scene::default(), &format!("import m {file}"), &d.0).unwrap();
        assert!(holed(&back), "{file} lost its holes");
    }
}

#[test]
fn a_focus_gives_the_face_more_triangles() {
    let body = "sphere b.trunk .5 32 20 @0,0,.5;scale b.trunk .3 .25 .6;sphere b.head .16 28 18 @0,0,1.15;sphere b.nose .03 12 8 @0,-.16,1.15";
    let count = |options: &str| {
        let code = format!("{body};remesh b.* 3000 name=b texture=off blend=.01 {options}");
        let (s, ..) = Scene::default().batch(&code, Path::new(".")).unwrap();
        let s = s.unwrap();
        let d = &s.selected("b").unwrap()[0].1;
        let at = |i: u32| {
            d.matrix
                .transform_point3(d.mesh.positions[i as usize].into())
        };
        let all = d.mesh.indices.as_chunks::<3>().0;
        let head = all.iter().filter(|t| at(t[0]).z > 1.02).count();
        // The skin stays where it was.
        let top = (0..d.mesh.positions.len() as u32).map(|i| at(i).z);
        assert!((top.fold(0., f32::max) - 1.31).abs() < 0.006);
        (head, all.len())
    };
    let (plain, whole) = count("");
    for focus in ["focus=b.head*,b.nose:3", "focus=0,0,1.15,.17:3"] {
        let (head, all) = count(focus);
        assert!(
            head * 2 > plain * 3,
            "{focus}: {head} of {all}, before {plain} of {whole}"
        );
        assert!(all.abs_diff(whole) < 200);
    }
}

#[test]
fn carving_steps_into_the_shape() {
    let d = Dir::new("carve");
    let base = "sphere a .5 32 24 @0,0,1;box b .7 .7 .8 .05 @0,0,.5";
    let plain = run(&Scene::default(), base, &d.0).unwrap();
    let (lo, hi) = bounds(&plain, "*");
    for kind in ["bark", "roots", "rock", "strata", "stone", "hide", "folds"] {
        let code = format!("{base};carve * {kind} name=c tris=3000 texture=256 depth=.05");
        let (s, text) = tell(&Scene::default(), &code, &d.0);
        assert!(
            faces(&s, "c") <= 3000 && faces(&s, "c") > 800,
            "{kind}: {text}"
        );
        assert!(s.selected("a").is_err(), "{kind} left the old part");
        assert!(
            s.check(20_000).contains("flagged=0"),
            "{kind}: {}",
            s.check(20_000)
        );
        let (l, h) = bounds(&s, "c");
        let off = (l - lo).abs().max((h - hi).abs()).max_element();
        assert!(off < 0.12, "{kind} moved the outline by {off}");
        let part = &s.selected("c").unwrap()[0].1;
        assert!(part.mat.maps.normal.is_some(), "{kind} without relief");
    }
    // Your own height, and the same result every time.
    let code =
        format!("{base};carve * height=.5+.5*sin(p.z*40) depth=.03 name=c tris=2000 texture=256");
    let [one, two] = [0, 1].map(|_| run(&Scene::default(), &code, &d.0).unwrap());
    let mesh = |s: &Scene| s.selected("c").unwrap()[0].1.mesh.positions.clone();
    assert_eq!(mesh(&one), mesh(&two));
    let e = run(&plain, "carve * wool", &d.0).unwrap_err();
    assert!(e.contains("strata"), "{e}");
}

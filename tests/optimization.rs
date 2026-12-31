use glam::{Vec2, Vec3};
use joltcad::{Mesh, Scene, geometry::build, optimize::edit};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    time::Instant,
};

fn key(v: [f32; 3]) -> [u32; 3] {
    v.map(|x| if x == 0. { 0 } else { x.to_bits() })
}
fn validate(mesh: &Mesh, expected_euler: isize) -> f64 {
    let mut volume = 0.;
    let mut edges = HashMap::new();
    let mut vertices = HashSet::new();
    for face in mesh.indices.as_chunks::<3>().0 {
        let [a, b, c] = face.map(|i| Vec3::from(mesh.positions[i as usize]));
        let [u, v, w] = face.map(|i| Vec2::from(mesh.uvs[i as usize]));
        assert!((v - u).perp_dot(w - u) < 0.);
        let cross = (b - a).cross(c - a);
        volume += a.dot(cross) as f64 / 6.;
        let shading: Vec3 = face
            .iter()
            .map(|&i| Vec3::from(mesh.normals[i as usize]))
            .sum();
        assert!(shading.dot(cross) > 0.);
        for i in 0..3 {
            let a = key(mesh.positions[face[i] as usize]);
            let b = key(mesh.positions[face[(i + 1) % 3] as usize]);
            vertices.insert(a);
            let edge = edges.entry((a.min(b), a.max(b))).or_insert([0, 0]);
            edge[usize::from(a < b)] += 1;
        }
    }
    assert!(edges.values().all(|&v| v == [1, 1]));
    assert_eq!(
        vertices.len() as isize - edges.len() as isize + (mesh.indices.len() / 3) as isize,
        expected_euler
    );
    assert!(
        mesh.normals
            .iter()
            .all(|n| (Vec3::from(*n).length() - 1.).abs() < 1e-5)
    );
    assert!(volume > 0.);
    volume
}

#[test]
fn smooth_and_crease_subdivision() {
    let cube = build("box", &["2", "2", "2"]).unwrap();
    for levels in ["1", "2", "3"] {
        let round = edit(&cube, "subdivide", &[levels]).unwrap();
        assert_eq!(
            round.indices.len(),
            36 * 4_usize.pow(levels.parse().unwrap())
        );
        assert!(validate(&round, 2) < 8.);
        let square = edit(&cube, "subdivide", &[levels, "45"]).unwrap();
        assert!((validate(&square, 2) - 8.).abs() < 1e-5);
        assert!(
            square
                .positions
                .iter()
                .all(|&p| Vec3::from(p).abs().max_element() == 1.)
        );
    }
}
#[test]
fn decimate_sphere_with_original_uvs() {
    let dense = build("sphere", &["1", "160", "96"]).unwrap();
    let orig = validate(&dense, 2);
    let t = Instant::now();
    let mesh = edit(&dense, "character", &[]).unwrap();
    println!("sphere 30400->20000 took {:?}", t.elapsed());
    assert_eq!(mesh.indices.len(), 3 * 20000);
    let volume = validate(&mesh, 2);
    println!("volume ratio {}", volume / orig);
    assert!((volume / orig - 1.).abs() < 0.002);
    let originals: HashSet<_> = dense
        .positions
        .iter()
        .zip(&dense.uvs)
        .map(|(&p, &uv)| (key(p), uv.map(f32::to_bits)))
        .collect();
    assert!(
        mesh.positions
            .iter()
            .zip(&mesh.uvs)
            .all(|(&p, &uv)| originals.contains(&(key(p), uv.map(f32::to_bits))))
    );
    let raw = edit(&dense, "decimate", &["20001", "0"]).unwrap();
    assert_eq!(raw.positions, mesh.positions);
    assert_eq!(raw.indices, mesh.indices);
    assert_eq!(raw.uvs, mesh.uvs);
    assert_ne!(raw.normals, mesh.normals);
}

#[test]
fn preserves_genus_and_winding_after_subdivide_and_decimate() {
    let src = build("torus", &["1", ".25", "48", "24"]).unwrap();
    let src = edit(&src, "subdivide", &["2"]).unwrap();
    let vol = validate(&src, 0);
    let t = Instant::now();
    let low = edit(&src, "decimate", &["5000"]).unwrap();
    println!("torus 36864->5000 took {:?}", t.elapsed());
    assert_eq!(low.indices.len(), 5000 * 3);
    assert!((validate(&low, 0) / vol - 1.).abs() < 0.015);
}

#[test]
fn rounded_and_hard_surfaces() {
    let src = build("box", &["2", "3", "1", ".15", "25"]).unwrap();
    let original = validate(&src, 2);
    let low = edit(&src, "decimate", &["1000"]).unwrap();
    assert_eq!(low.indices.len(), 3000);
    assert!((validate(&low, 2) / original - 1.).abs() < 0.01);
    let src = build("cylinder", &["1", "2", "96"]).unwrap();
    let low = edit(&src, "decimate", &["128"]).unwrap();
    assert_eq!(low.indices.len(), 384);
    assert!((validate(&low, 2) / validate(&src, 2) - 1.).abs() < 0.025);
}
#[test]
fn a_sliver_without_texture_area_does_not_block_reduction() {
    let whole = build("sphere", &["1", "48", "24"]).unwrap();
    let spoil = |faces: usize| {
        let mut m = whole.clone();
        for f in 0..faces {
            let uv = m.uvs[m.indices[3 * f] as usize];
            for k in 3 * f..3 * f + 3 {
                let i = m.indices[k] as usize;
                m.indices[k] = m.positions.len() as u32;
                m.positions.push(m.positions[i]);
                m.normals.push(m.normals[i]);
                m.uvs.push(uv);
            }
        }
        m
    };
    let small = edit(&spoil(3), "decimate", &["900"]).unwrap();
    assert!(small.indices.len() / 3 <= 900);
    validate(&small, 2);
    // A page that is flat in many places is still an error.
    assert!(edit(&spoil(400), "decimate", &["900"]).is_err());
}

#[test]
fn fail_closed_on_invalid_requests() {
    let src = build("box", &["2", "2", "2"]).unwrap();
    assert!(edit(&src, "decimate", &["4"]).is_err());
    assert!(edit(&src, "decimate", &[]).is_err());
    assert!(edit(&src, "decimate", &["4", "2"]).is_err());
    assert!(edit(&src, "decimate", &["3"]).is_err());
    assert!(edit(&src, "subdivide", &["0"]).is_err());
    assert!(edit(&src, "subdivide", &["2", "NaN"]).is_err());
    assert!(edit(&src, "subdivide", &["7"]).is_err());
    let dense = build("sphere", &["1", "96", "96"]).unwrap();
    assert!(edit(&dense, "subdivide", &["4"]).is_err());
    let mut bad = src.clone();
    bad.indices.truncate(33);
    assert!(edit(&bad, "subdivide", &[]).is_err());
    assert!(edit(&bad, "decimate", &["4"]).is_err());
}

#[test]
fn subdivision_covers_generator_families() {
    for (op, args, angle, genus) in [
        ("cone", vec!["1", ".2", "1", "32"], "30", 2),
        ("box", vec!["2", "3", "1", ".15", "8"], "45", 2),
        ("cylinder", vec!["1", "1", "48"], "20", 2),
        ("torus", vec!["1", ".2", "48", "16"], "180", 0),
        ("tube", vec![".1", "16", "0,1,0", "0,0,1", "1,0,2"], "45", 2),
        (
            "loft",
            vec!["0:-2,-1:2,-1:2,1:-2,1", "3:-1,-1:1,-1:1,1:-1,1"],
            "45",
            2,
        ),
        (
            "extrude",
            vec![".5", "0,0", "1,0", "1,1", ".5,.5", "0,1"],
            "30",
            2,
        ),
        (
            "lathe",
            vec!["24", ".2,0", ".3,.1", ".4,1", ".2,1.2"],
            "25",
            2,
        ),
        ("sphere", vec!["1", "48", "24"], "180", 2),
    ] {
        let mesh = build(op, &args).unwrap();
        let next = edit(&mesh, "subdivide", &["1", angle]).unwrap_or_else(|e| panic!("{op}: {e}"));
        assert_eq!(next.indices.len(), mesh.indices.len() * 4);
        validate(&next, genus);
    }
}

#[test]
fn high_detail_asset() {
    let dense = build("sphere", &["1", "512", "256"]).unwrap();
    let now = Instant::now();
    let mesh = edit(&dense, "character", &[]).unwrap();
    println!("sphere 261120->20000 took {:?}", now.elapsed());
    let vol = validate(&mesh, 2);
    println!("sphere volume {vol}");
    assert_eq!(mesh.indices.len(), 60000);
    assert!((vol / (4. * std::f64::consts::PI / 3.) - 1.).abs() < 0.005)
}

#[test]
fn documented_character_workflow_through_studio() {
    let source = include_str!("../docs/optimize.md")
        .split("```text\n")
        .nth(1)
        .unwrap()
        .split("\n```")
        .next()
        .unwrap();
    let (s, _, report) = joltcad::Scene::default()
        .batch(source, std::path::Path::new("."))
        .unwrap();
    let s = s.unwrap();
    assert!(report.contains("20000 tris") && report.contains("flagged=0"));
    let prepared = joltcad::studio::Prepared::new(&s, 20_000).unwrap();
    assert_eq!(prepared.before, 20000);
    assert_eq!(prepared.after, 20000);
    assert_eq!(prepared.draws.len(), 1);
    assert!(prepared.draws[0].1.mat.texture.is_some());
    assert_eq!(&prepared.glb(&s, None).unwrap()[..4], b"glTF");
}

#[test]
fn catmull_recovers_symmetric_quads() {
    let cube = build("box", &["2", "2", "2"]).unwrap();
    let mesh = edit(&cube, "catmull", &["1"]).unwrap();
    assert_eq!(mesh.indices.len(), 48 * 3);
    let counts = mesh
        .positions
        .iter()
        .map(|p| p.map(|x| x.abs()))
        .collect::<Vec<_>>();
    for p in &counts {
        if p[0] > 0. && p[1] != 0. && p[2] != 0. {
            for v in p {
                assert!((v - 5. / 9.).abs() < 1e-6)
            }
        }
    }
    assert!(counts.contains(&[1., 0., 0.]));
    assert!(counts.contains(&[0.75, 0.75, 0.]));
    let smooth = edit(&cube, "catmull", &["3"]).unwrap();
    assert_eq!(smooth.indices.len(), 12 * 64 * 3);
    validate(&smooth, 2);
    let sharp = edit(&cube, "catmull", &["2", "30"]).unwrap();
    assert!((validate(&sharp, 2) - 8.).abs() < 1e-5);
}

#[test]
fn catmull_clark_triangles_and_quad_budgets() {
    let sphere = build("sphere", &["1", "24", "16"]).unwrap();
    let once = edit(&sphere, "catmull", &["1"]).unwrap();
    validate(&once, 2);
    let twice = edit(&sphere, "catmull", &["2"]).unwrap();
    assert_eq!(twice.indices.len(), 4 * once.indices.len());
    validate(&twice, 2);
    let tube = build("tube", &[".11", "24", "0,0,0", "1,0,0", "1,1,0"]).unwrap();
    let protected = edit(&tube, "catmull", &["2", "32"]).unwrap();
    validate(&protected, 2);
    let large = build("sphere", &["1", "192", "120"]).unwrap();
    assert!(edit(&large, "catmull", &["3"]).is_err());
}

/// Edges of one side of a skin that go through the other side.
fn poking(m: &Mesh) -> usize {
    let p = |i: u32| Vec3::from(m.positions[i as usize]);
    let faces = m.indices.as_chunks::<3>().0;
    let through = |a: Vec3, b: Vec3, t: &[u32; 3]| {
        let [u, v, w] = t.map(p);
        let n = (v - u).cross(w - u).normalize();
        let (d, e) = ((a - u).dot(n), (b - u).dot(n));
        if d * e >= 0. || d.abs().min(e.abs()) < 1e-5 {
            return false;
        }
        let x = a + (b - a) * (d / (d - e));
        let side = |a: Vec3, b: Vec3| (b - a).cross(x - a).dot(n) > 1e-7;
        side(u, v) && side(v, w) && side(w, u)
    };
    let edges = faces
        .iter()
        .flat_map(|t| [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]]);
    edges
        .filter(|[a, b]| faces.iter().any(|t| through(p(*a), p(*b), t)))
        .count()
}

#[test]
fn thin_cloth_keeps_its_sides_apart() {
    let rows: Vec<String> = (0..5)
        .map(|j| {
            let z = 1. - j as f32 * 0.25;
            let deep = 0.02 + 0.03 * j as f32;
            let point = |i: usize| {
                let y = if i.is_multiple_of(2) { deep } else { -deep };
                format!("{},{y},{z}", i as f32 * 0.09)
            };
            (0..12).map(point).collect::<Vec<_>>().join("/")
        })
        .collect();
    let code = format!("sheet cape .004 {}", rows.join(" "));
    let s = Scene::default()
        .batch(&code, Path::new("."))
        .unwrap()
        .0
        .unwrap();
    let whole = s.draws()[0].1.mesh.clone();
    let half = (whole.indices.len() / 6).to_string();
    let apart = |code: &str| {
        let s = s.batch(code, Path::new(".")).unwrap().0.unwrap();
        s.draws()[0].1.mesh.clone()
    };
    let loose = edit(&whole, "decimate", &[&half]).unwrap();
    assert!(poking(&loose) > 0, "this cloth is no test");
    for code in [
        "decimate cape 50%",
        &format!("decimate cape {half}"),
        "decimate cape 25%",
    ] {
        let m = apart(code);
        assert!(
            m.indices.len() < whole.indices.len() * 6 / 10,
            "{code} {}",
            m.indices.len()
        );
        assert_eq!(poking(&m), 0, "{code}");
    }
}

#[test]
fn a_number_for_several_parts_is_their_total() {
    let run = |code: &str| {
        let (s, _, _) = joltcad::Scene::default()
            .batch(code, std::path::Path::new("."))
            .unwrap();
        s.unwrap()
    };
    let count = |s: &joltcad::Scene, id: &str| -> usize {
        let all = s.selected(id).unwrap();
        all.iter().map(|(_, d)| d.mesh.indices.len() / 3).sum()
    };
    let s = run("sphere a .5 64 32;sphere b .5 32 16 @2,0,0;decimate a,b 1200");
    assert!(
        (1100..=1200).contains(&count(&s, "a,b")),
        "{}",
        count(&s, "a,b")
    );
    assert!(count(&s, "a") > 3 * count(&s, "b"));
    // A pattern without a match is no mistake beside others.
    let s = run("sphere a .5 64 32;decimate a,horn.* 500;delete a,none.*");
    assert!(s.selected("*").is_err());
}

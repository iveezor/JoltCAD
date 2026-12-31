use joltcad::Scene;
use std::path::Path;

fn run(s: &Scene, code: &str) -> Result<(Scene, String), String> {
    s.batch(code, Path::new("."))
        .map(|(next, _, text)| (next.unwrap_or_else(|| s.clone()), text))
}
fn build(code: &str) -> (Scene, String) {
    run(&Scene::default(), code).unwrap()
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
fn place(s: &Scene, id: &str) -> glam::Vec3 {
    s.selected(id).unwrap()[0].1.matrix.w_axis.truncate()
}
fn names(s: &Scene) -> Vec<String> {
    s.selected("*").unwrap().into_iter().map(|d| d.0).collect()
}
/// Height of the ground below a point.
fn ground(s: &Scene, id: &str, p: glam::Vec3) -> f32 {
    let d = &s.selected(id).unwrap()[0].1;
    let hit = d.mesh.indices.as_chunks::<3>().0.iter().find_map(|t| {
        let [a, b, c] = [t[0], t[1], t[2]].map(|i| {
            d.matrix
                .transform_point3(d.mesh.positions[i as usize].into())
        });
        let (u, v, w) = ((b - a).truncate(), (c - a).truncate(), (p - a).truncate());
        let area = u.perp_dot(v);
        let (x, y) = (w.perp_dot(v) / area, u.perp_dot(w) / area);
        (x >= -1e-4 && y >= -1e-4 && x + y <= 1.0001)
            .then_some(a.z + x * (b.z - a.z) + y * (c.z - a.z))
    });
    hit.expect("over the ground")
}

#[test]
fn trees_keep_their_height_and_their_budget() {
    for kind in [
        "oak", "birch", "pine", "palm", "willow", "cherry", "cypress", "bush", "dead",
    ] {
        for form in ["leafy", "puffy", "facet", "voxel"] {
            let (s, _) = build(&format!("tree t {kind} height=5 tris=1200 form={form}"));
            let (lo, hi) = bounds(&s, "t");
            assert!(lo.z.abs() < 0.6, "{kind} {form} starts at {}", lo.z);
            // A bush counts its reach, all others the tip of their crown.
            let fits = kind == "bush" && hi.z > 2. && hi.z < 7. || (hi.z - 5.).abs() < 0.05;
            assert!(fits, "{kind} {form} is {} high", hi.z);
            let n = faces(&s, "t");
            assert!(n > 40, "{kind} {form}: {n}");
            if form == "leafy" {
                assert!(n <= 1200, "{kind}: {n}");
            }
            // A cypress wears its moss as a part of its own.
            assert_eq!(names(&s).len(), 1 + usize::from(kind == "cypress"));
        }
    }
    let same = |code: &str| {
        build(code).0.selected("t").unwrap()[0]
            .1
            .mesh
            .positions
            .clone()
    };
    assert_eq!(same("tree t oak seed=4"), same("tree t oak seed=4"));
    assert_ne!(same("tree t oak seed=4"), same("tree t oak seed=5"));
    // The chosen style picks the shape of the leaves.
    let (cube, _) = build("style voxel;tree t oak");
    let d = &cube.selected("t").unwrap()[0].1;
    assert!(d.mesh.normals.iter().all(|n| {
        let n = glam::Vec3::from(*n).abs();
        n.max_element() > 0.999
    }));
    assert!(
        run(&Scene::default(), "tree t cactus")
            .unwrap_err()
            .contains("willow")
    );
}

#[test]
fn rocks_rest_on_the_ground_at_the_size_asked() {
    for kind in ["boulder", "slab", "cliff", "pillar", "pebbles", "crystal"] {
        let (s, told) = build(&format!("rock r {kind} size=2,1.6,1.2 res=256 at=3,0,1"));
        let (lo, hi) = bounds(&s, "r");
        assert!((lo.z - 1.).abs() < 0.1, "{kind} stands at {}", lo.z);
        let size = hi - lo;
        assert!(size.x > 0.7 && size.x < 2.9, "{kind} {size}");
        assert!(faces(&s, "r") <= 600, "{told}");
    }
    let (s, _) = build("rock r boulder tris=150 res=64");
    assert!(faces(&s, "r") <= 150);
}

#[test]
fn terrain_has_paths_level_ground_and_water() {
    for kind in ["hills", "mountains", "dunes", "island", "canyon", "plain"] {
        let (s, told) = build(&format!("terrain land {kind} size=20 detail=32 res=64"));
        let (lo, hi) = bounds(&s, "land");
        // Ledges of rock step back or stand out a little at the rim.
        let near = if ["mountains", "island", "canyon"].contains(&kind) {
            0.8
        } else {
            0.01
        };
        assert!(
            (hi - lo).truncate().distance(glam::vec2(20., 20.)) < near,
            "{told}"
        );
        assert_eq!(
            names(&s).iter().any(|n| n == "land.water"),
            kind == "island"
        );
    }
    let (s, _) = build("terrain land hills size=20 height=4 detail=64 res=64 flat=4,4,3");
    let at = |x: f32, y: f32| ground(&s, "land", glam::vec3(x, y, 0.));
    let mid = at(4., 4.);
    for (x, y) in [(5.5, 4.), (2.5, 4.), (4., 5.5), (4., 2.5)] {
        assert!((at(x, y) - mid).abs() < 0.06, "{} next to {mid}", at(x, y));
    }
}

#[test]
fn things_are_spread_on_the_ground_and_off_the_path() {
    let path = "path=-10,0/10,0:2";
    let (s, told) = build(&format!(
        "terrain land hills size=20 detail=48 res=64 {path};tree oak oak height=2 tris=200;rock stone boulder size=.5 res=64;\
         scatter oak,stone wood on=land count=30 gap=1 {path} seed=3;grass turf on=land count=500 {path}"
    ));
    assert!(
        told.contains("30 on land, 2 of them the source itself"),
        "{told}"
    );
    let picked: Vec<_> = names(&s)
        .into_iter()
        .filter(|id| id.starts_with("wood.") || ["oak", "stone"].contains(&id.as_str()))
        .map(|id| (id.clone(), place(&s, &id)))
        .collect();
    assert_eq!(picked.len(), 30);
    for (i, (id, p)) in picked.iter().enumerate() {
        assert!(p.y.abs() > 1., "{id} stands on the path at {p}");
        let floor = ground(&s, "land", *p);
        assert!((p.z - floor).abs() < 0.3, "{id} at {p}, ground {floor}");
        for (other, q) in &picked[..i] {
            assert!(p.distance(*q) > 0.8, "{id} and {other} touch");
        }
    }
    // Copies share the mesh of their source.
    let mesh = |id: &str| s.selected(id).unwrap()[0].1.mesh.clone();
    let own = [mesh("oak"), mesh("stone")];
    assert!(picked.iter().all(|(id, _)| {
        let m = mesh(id);
        own.iter().any(|o| std::sync::Arc::ptr_eq(o, &m))
    }));
    // A used source stays where it is.
    let old = place(&s, "oak");
    let (more, told) = run(&s, "scatter oak more on=land count=5").unwrap();
    assert!(!told.contains("source itself"), "{told}");
    assert_eq!(place(&more, "oak"), old);

    let (s, _) = run(&s, "box crate 1 1 1 @4,5,9;drop crate on=land").unwrap();
    let (lo, _) = bounds(&s, "crate");
    assert!((lo.z - ground(&s, "land", glam::vec3(4., 5., 0.))).abs() < 0.01);
    let e = run(&s, "scatter crate c on=land count=4 height=90,99").unwrap_err();
    assert!(e.contains("no place on land fits"), "{e}");
}

#[test]
fn leaves_and_grass_are_no_mistakes() {
    let (s, _) = build(
        "style semi;terrain land plain size=6 res=256;tree t oak at=0,0,0;tree b bush at=2,1,0;grass g on=land count=60",
    );
    let (_, text) = run(&s, "mistakes").unwrap();
    assert!(
        !text.contains("dark faces") && !text.contains("stretched"),
        "{text}"
    );
    assert!(s.check(60_000).contains("flagged=0"), "{}", s.check(60_000));
    let leaves = &s.selected("t").unwrap()[0].1;
    assert!(
        leaves
            .mat
            .finish
            .as_ref()
            .is_some_and(|f| f.cutout.is_some())
    );
    // Two trees of a kind and color share their picture.
    let (s, _) = run(&s, "tree u oak seed=5 at=0,4,0").unwrap();
    let mat = |id: &str| s.selected(id).unwrap()[0].1.mat.name.clone();
    assert_eq!(mat("t"), mat("u"));
}

#[test]
fn land_stands_on_a_solid_block() {
    // Closed where it can be seen: the rim of the ground is the rim of the block.
    for (edge, area) in [("square", 100.), ("round", 25. * std::f32::consts::PI)] {
        for (base, deep) in [("1.5", 1.5), ("4:rock", 4.)] {
            let land = format!(
                "terrain land hills size=10 height=1 detail=32 res=64 base={base} edge={edge}"
            );
            // Carved from one piece, unless the style asks for plain faces.
            let (s, told) = build(&land);
            assert!(told.contains("one piece with its block"), "{told}");
            assert!(s.selected("land.base").is_err());
            let (lo, hi) = bounds(&s, "land");
            assert!(
                (lo.x + 5.).abs() < 0.3 && (hi.x - 5.).abs() < 0.3,
                "{lo} {hi}"
            );
            assert!(lo.z < -0.6 * deep, "{base}: {}", lo.z);
            assert!(faces(&s, "land") <= 19_900, "{told}");
            assert!(s.check(60_000).contains("flagged=0"), "{}", s.check(60_000));
            let (s, told) = build(&format!("style psx;{land}"));
            assert!(told.contains("land.base below it"), "{told}");
            let (land, block) = (bounds(&s, "land"), bounds(&s, "land.base"));
            assert!((block.0.x - land.0.x).abs() < 0.02 && (block.1.x - land.1.x).abs() < 0.02);
            assert!(block.0.z < land.0.z - 0.7 * deep, "{base}: {}", block.0.z);
            assert!(block.1.z <= land.1.z + 1e-3);
            let d = &s.selected("land").unwrap()[0].1.mesh;
            let flat: f32 = d
                .indices
                .as_chunks::<3>()
                .0
                .iter()
                .map(|t| {
                    let [a, b, c] = t.map(|i| glam::Vec3::from(d.positions[i as usize]).truncate());
                    (b - a).perp_dot(c - a) / 2.
                })
                .sum();
            assert!((flat - area).abs() < 0.02 * area, "{edge}: {flat}");
            assert!(s.check(60_000).contains("flagged=0"), "{}", s.check(60_000));
        }
    }
    // An uneven outline stays inside the size asked, and no cell folds over.
    for seed in 1..9 {
        let (s, _) = build(&format!(
            "style lowpoly;terrain wild plain size=10 seed={seed} detail=48 res=64 base=1 edge=natural"
        ));
        let d = &s.selected("wild").unwrap()[0].1.mesh;
        let at = |i: u32| glam::Vec3::from(d.positions[i as usize]).truncate();
        for t in d.indices.as_chunks::<3>().0 {
            let [a, b, c] = t.map(at);
            assert!((b - a).perp_dot(c - a) > 0., "seed {seed}: {a} {b} {c}");
        }
        let far = d.positions.iter().map(|p| p[0].hypot(p[1]));
        assert!(far.fold(0., f32::max) <= 5.001);
        assert!(s.check(60_000).contains("flagged=0"), "{}", s.check(60_000));
    }
    // Water in a block has sides, down to the bed or the block.
    let (s, _) = build("terrain sea island size=10 detail=32 res=64 base=1 edge=round");
    let (lo, hi) = bounds(&s, "sea.water");
    assert!(hi.z - lo.z > 0.02, "{lo} {hi}");
    let e = run(&Scene::default(), "terrain a hills base=2:sand").unwrap_err();
    assert!(e.contains("base=METRES:rock"), "{e}");
}

#[test]
fn places_can_be_written_as_for_shapes() {
    let (a, _) = build("tree t pine height=3 tris=400 @1,2,.5");
    let (b, _) = build("tree t pine height=3 tris=400 at=1,2,.5");
    assert_eq!(place(&a, "t"), glam::vec3(1., 2., 0.5));
    assert_eq!(bounds(&a, "t"), bounds(&b, "t"));
}

#[test]
fn linked_plants_and_tiny_stones_pass() {
    let (s, _) = build(
        "terrain land plain size=10 detail=16 res=64;tree bush bush height=1 tris=200;\
         copy bush hedge @2,0,0;scatter bush more on=land count=4;require 60000",
    );
    assert!(s.check(60_000).contains("flagged=0"), "{}", s.check(60_000));
    for seed in 1..12 {
        let (s, told) = build(&format!(
            "rock r pebbles size=.2 tris=60 res=128 seed={seed}"
        ));
        assert!(faces(&s, "r") <= 400, "{told}");
    }
}

/// A renderer turns the normal of a face that is seen from behind, so a leaf
/// has to face the way it is lit.
#[test]
fn leaves_face_the_light() {
    for kind in ["oak", "pine", "bush", "willow"] {
        let (s, _) = build(&format!("tree t {kind} height=4 tris=1500"));
        let d = &s.selected("t").unwrap()[0].1.mesh;
        let wrong = d
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .filter(|t| {
                let [a, b, c] = t.map(|i| glam::Vec3::from(d.positions[i as usize]));
                let n: glam::Vec3 = t
                    .iter()
                    .map(|i| glam::Vec3::from(d.normals[*i as usize]))
                    .sum();
                (b - a).cross(c - a).dot(n) < 0.
            })
            .count();
        assert!(
            wrong * 25 < d.indices.len() / 3,
            "{kind}: {wrong} of {}",
            d.indices.len() / 3
        );
    }
}

#[test]
fn fur_covers_a_body_in_its_own_colors() {
    let body = "sphere body .4 32 20 @0,0,.6;limb leg 12 .3,0,.6,.06 .7,0,.5,.05 .8,0,.05,.03;shader body,leg color=mix(#101010,#f0f0f0,step(.6,p.z)) res=256";
    for kind in ["fur", "wool", "spikes", "feathers"] {
        let (s, text) = build(&format!(
            "{body};fur body,leg coat kind={kind} tris=3000 res=256"
        ));
        let n = faces(&s, "coat");
        assert!(n > 400 && n <= 3000, "{kind} {n} {text}");
        let (lo, hi) = bounds(&s, "coat");
        assert!(
            lo.z > -0.08 && hi.z < 1.2 && lo.x < -0.4,
            "{kind} {lo} {hi}"
        );
        assert!(s.selected("coat").unwrap()[0].1.mat.texture.is_some());
    }
    // It keeps to the part asked for and away from the eyes.
    let (s, _) = build(&format!(
        "{body};sphere eye .05 12 8 @0,-.4,.6;fur body coat side=top clear=eye tris=1500 res=128 length=.05"
    ));
    let (lo, _) = bounds(&s, "coat");
    assert!(lo.z > 0.55, "{lo}");
    let e = run(&s, "fur body more height=5,6").err().unwrap();
    assert!(e.contains("no place"), "{e}");
}

#[test]
fn locks_hang_from_their_roots() {
    let (s, _) = build(
        "hair tail root=0,0,1.4 fall=0,.4,-1 length=1 droop=.8 res=128 tris=600;hair plume root=2,0,.7 fall=0,.2,1 length=.8 kind=plume res=128 tris=600",
    );
    let (lo, hi) = bounds(&s, "tail");
    assert!(lo.z < 0.75 && lo.z > 0.3 && hi.z < 1.5, "{lo} {hi}");
    let (lo, hi) = bounds(&s, "plume");
    assert!(lo.z > 0.5 && hi.z > 1.2, "{lo} {hi}");
    let e = run(&s, "hair beard length=.2").err().unwrap();
    assert!(e.contains("root="), "{e}");
}

#[test]
fn feather_rows_take_paint_and_follow_a_joint() {
    let (s, text) = build(
        "sphere body .5 48 24;shader body color=mix(#bf2408,#1254cb,step(0,p.z)) res=256;joint Root - 0 0 0;joint Chest Root 0 0 0;bind body Chest;fur body coat kind=feathers length=.15 res=512 tris=4300;skincheck coat",
    );
    assert!(text.contains("influences=Chest"), "{text}");
    let d = &s.selected("coat").unwrap()[0].1;
    let finish = d.mat.finish.as_ref().unwrap();
    assert_eq!(finish.alpha, joltcad::Alpha::Mask);
    let mask = &finish.cutout.as_ref().unwrap().rgb;
    assert!(mask.contains(&0) && mask.contains(&255));
    let tex = d.mat.texture.as_ref().unwrap();
    let mut halves = [0; 2];
    for (p, uv) in d
        .mesh
        .positions
        .as_chunks::<9>()
        .0
        .iter()
        .zip(d.mesh.uvs.as_chunks::<9>().0)
    {
        let mid = d.matrix.transform_point3(p[4].into());
        if mid.z.abs() < 0.06 {
            continue;
        }
        let [x, y] = uv[4];
        let w = tex.width as f32;
        let off = 3 * ((x * w) as usize + tex.width as usize * (y * w) as usize);
        let red = tex.rgb[off];
        let blue = tex.rgb[off + 2];
        assert_eq!(
            blue > red,
            mid.z > 0.,
            "{mid} rgb {:?}",
            &tex.rgb[off..off + 3]
        );
        halves[usize::from(mid.z > 0.)] += 1;
    }
    assert!(halves.into_iter().all(|n| n > 90), "{text}");
    assert!(faces(&s, "coat") <= 4300);
    assert!(
        d.mesh
            .positions
            .iter()
            .all(|p| d.matrix.transform_point3((*p).into()).length() < 0.56)
    );
}

#[test]
fn palms_have_separate_leaflets_within_budget() {
    for style in ["lowpoly", "cartoon", "realistic"] {
        for budget in [60, 350, 700, 1500, 7000] {
            let (s, text) = build(&format!("style {style};tree t palm height=5 tris={budget}"));
            assert!(faces(&s, "t") <= budget, "{text}");
            assert!(bounds(&s, "t").0.z >= -1e-5);
            let d = &s.selected("t").unwrap()[0].1;
            assert!(d.mat.finish.as_ref().unwrap().cutout.is_some());
            if budget >= 700 {
                let leaves = d
                    .mesh
                    .uvs
                    .iter()
                    .filter(|v| v[0] > 0.5 && v[1] < 0.75)
                    .count();
                assert!(leaves > 400, "{text} {leaves}");
            }
        }
    }
}

#[test]
fn pond_has_a_closed_base_and_shallow_rim() {
    for (kind, edge) in [
        ("dunes", "natural"),
        ("hills", "square"),
        ("plain", "round"),
        ("island", "round"),
    ] {
        let (s, text) = build(&format!(
            "style lowpoly;terrain land {kind} size=12 detail=16 res=128 height=1.3 pond=.3,-1,2.4,.8 base=.12 edge={edge} @3,4,5"
        ));
        let center = glam::vec3(3.3, 3., 0.);
        let z = ground(&s, "land.water", center);
        let bed = ground(&s, "land", center);
        assert!((z - bed - 0.8).abs() < 0.04, "{text} {z} {bed}");
        assert!(bounds(&s, "land.base").0.z < bed);
        let mut edges = std::collections::HashMap::new();
        for (_, d) in s.selected("land,land.base").unwrap() {
            for t in d.mesh.indices.as_chunks::<3>().0 {
                for i in 0..3 {
                    let pt = |k: usize| d.mesh.positions[t[k] as usize].map(f32::to_bits);
                    let mut pair = [pt(i), pt((i + 1) % 3)];
                    pair.sort();
                    *edges.entry(pair).or_insert(0) += 1;
                }
            }
        }
        assert!(edges.values().all(|&n| n == 2), "{kind} {edge}");
        let water = &s.selected("land.water").unwrap()[0].1;
        let tex = water.mat.texture.as_ref().unwrap();
        let w = tex.width as usize;
        let green = |x: usize| tex.rgb[3 * (x + w * (w / 2)) + 1];
        assert!(green(w / 2) + 30 < green(w * 9 / 10));
        assert!(s.check(60_000).contains("flagged=0"), "{text}");
    }
    for opt in [
        "pond=0,0,0",
        "pond=0,0,3,-1",
        "pond=0,0,3 water=1",
        "pond=10,0,1",
    ] {
        assert!(
            run(
                &Scene::default(),
                &format!("terrain land hills size=12 res=64 {opt}")
            )
            .is_err()
        );
    }
}

#[test]
fn dunes_keep_ripples_at_low_detail() {
    let (s, _) = build("style semi;terrain land dunes size=12 height=1 detail=16 res=256");
    let d = &s.selected("land").unwrap()[0].1;
    assert_eq!(faces(&s, "land"), 512);
    let n = d.mat.maps.normal.as_ref().unwrap();
    assert!(
        n.rgb
            .as_chunks::<3>()
            .0
            .iter()
            .any(|v| v[0].abs_diff(128) > 6)
    );
    for row in d.mesh.positions.as_chunks::<17>().0 {
        let peaks = row
            .windows(3)
            .filter(|p| p[1][2] > p[0][2] && p[1][2] > p[2][2])
            .count();
        assert!(peaks <= 3, "{peaks}");
    }
}

#[test]
fn pond_plants_share_a_sheet_and_stand_on_the_bank() {
    for style in ["lowpoly", "cartoon", "realistic"] {
        let code = format!(
            "style {style};terrain land dunes size=12 base=.8 edge=natural pond=0,0,2 res=128 detail=36;plant p reeds,cattails,grass,fern,agave,flowers,mushroom count=14 on=land shore=on gap=.18;plant pad lily on=land.water"
        );
        let (s, text) = build(&code);
        let plants = s.selected("p*").unwrap();
        assert_eq!(plants.len(), 15, "{text}");
        let mat = plants[0].1.mat.texture.as_ref().unwrap();
        for (id, d) in &plants {
            assert!(faces(&s, id) <= 520);
            assert!(std::sync::Arc::ptr_eq(mat, d.mat.texture.as_ref().unwrap()));
            let p = place(&s, id);
            let on = if id == "pad" { "land.water" } else { "land" };
            assert!((ground(&s, on, p) - p.z).abs() < 1e-4);
            if on == "land" {
                assert!((1.0..3.0).contains(&p.truncate().length()), "{id} at {p}");
                assert!(
                    d.mesh.positions.iter().all(|v| {
                        let q = d.matrix.transform_point3((*v).into());
                        q.z >= ground(&s, on, q) - 1e-4
                    }),
                    "{id} below ground"
                );
            }
        }
        assert!(s.check(60000).contains("flagged=0"), "{text}");
    }
}

#[test]
fn plants_find_the_water_and_low_poly_sand_has_flat_faces() {
    let (s, _) = build(
        "style lowpoly;terrain land dunes size=12 base=.6 pond=0,0,2 res=256;plant r reeds,fern count=6 shore=on;plant l lily count=3",
    );
    assert_eq!(s.selected("r*").unwrap().len(), 6);
    let low = |d: &joltcad::Draw| {
        let z = |p: &[f32; 3]| d.matrix.transform_point3((*p).into()).z;
        d.mesh.positions.iter().map(z).fold(f32::MAX, f32::min)
    };
    let level = low(&s.selected("land.water").unwrap()[0].1);
    let all = s.selected("l*").unwrap();
    for (id, d) in all.iter().filter(|p| !p.0.starts_with("land")) {
        let low = low(d);
        assert!((low - level).abs() < 0.05, "{id} {low} {level}");
    }
    let land = &s.selected("land").unwrap()[0].1;
    assert!(land.mat.maps.normal.is_none());
    for t in land.mesh.indices.as_chunks::<3>().0.iter().take(200) {
        let n = t.map(|i| land.mesh.normals[i as usize]);
        assert!(n[0] == n[1] && n[1] == n[2]);
    }
}

#[test]
fn feathers_and_leaves_share_one_picture() {
    let (s, _) = build(
        "style semi;leaf a .3 .1 .02 .05;leaf b .2 .1 .02 .05;link a c;dress a,b feather tint=C9A36A;leaf d .3 .1 .02 .05;dress d foliage",
    );
    let of = |id: &str| s.selected(id).unwrap()[0].1.mat.clone();
    let (a, b, c) = (of("a"), of("b"), of("c"));
    let picture = |m: &joltcad::Material| std::sync::Arc::as_ptr(m.texture.as_ref().unwrap());
    assert!(picture(&a) == picture(&b) && picture(&a) == picture(&c));
    assert!(picture(&a) != picture(&of("d")));
    let m = &s.selected("a").unwrap()[0].1.mesh;
    for (p, uv) in m.positions.iter().zip(&m.uvs) {
        assert!((uv[1] - (0.99 - 0.98 * p[2] / 0.3)).abs() < 0.01);
    }
}

#[test]
fn seeded_nature_replays_and_rejects_bad_sites() {
    let code = "style lowpoly;terrain hill dunes size=10 pond=0,0,2 base=2:rock detail=28 res=128 seed=4;plant p fern,reeds on=hill count=5 shore=on seed=9";
    let (s, _) = build(code);
    let (t, _) = build(code);
    for ((id, a), (_, b)) in s
        .selected("*")
        .unwrap()
        .iter()
        .zip(t.selected("*").unwrap())
    {
        assert_eq!(a.matrix, b.matrix, "{id}");
        assert_eq!(a.mesh.positions, b.mesh.positions, "{id}");
        assert_eq!(a.mesh.indices, b.mesh.indices, "{id}");
        assert_eq!(
            a.mat.texture.as_ref().unwrap().rgb,
            b.mat.texture.as_ref().unwrap().rgb
        );
    }
    for bad in [
        "plant v fern on=hill at=0,0,0",
        "plant v algae",
        "plant v fern count=4",
        "terrain g hills size=10 edge=round pond=4.8,4.8,.4 res=64",
    ] {
        assert!(run(&s, bad).is_err(), "{bad}");
    }
}

#[test]
fn feather_neighbors_are_staggered_and_overlap() {
    let (s, _) = build(
        "box wall 1 .2 1;fur wall vanes kind=feathers side=front flow=down even=on length=.18 width=.11 vary=0 res=256",
    );
    let d = &s.selected("vanes").unwrap()[0].1;
    let centers: Vec<_> = d
        .mesh
        .positions
        .as_chunks::<9>()
        .0
        .iter()
        .map(|p| d.matrix.transform_point3(p[4].into()))
        .collect();
    let pitch = 0.11 * 0.65;
    let row = 0.18 * 0.44;
    let mut pairs = 0;
    for p in &centers {
        let near = |x: f32, z: f32| {
            centers
                .iter()
                .any(|q| (q.x - p.x - x).abs() < 0.001 && (q.z - p.z - z).abs() < 0.001)
        };
        if near(pitch, 0.) && near(pitch * 0.5, -row) {
            pairs += 1;
        }
    }
    assert!(
        pairs > centers.len() / 2,
        "{pairs} staggered triples for {} feathers",
        centers.len()
    );
}

#[test]
fn plants_at_an_origin_stay_above_their_feet() {
    for kind in [
        "cattails", "reeds", "fern", "agave", "grass", "flowers", "mushroom", "lily",
    ] {
        let (s, _) = build(&format!("plant p {kind} size=1 @0,0,1"));
        assert!(bounds(&s, "p").0.z >= 1., "{kind}");
    }
}

#[test]
fn snow_is_part_of_the_winter_tree_only() {
    for style in ["lowpoly", "cartoon", "semi"] {
        let (s, _) = build(&format!(
            "style {style};tree summer pine;tree pine pine season=winter at=4,0,0;tree oak oak season=winter at=9,0,0;tree next pine seed=88 at=16,0,0"
        ));
        assert_eq!(names(&s).len(), 4);
        for id in ["summer", "pine", "oak", "next"] {
            let d = &s.selected(id).unwrap()[0].1;
            let texture = d.mat.texture.as_ref().unwrap();
            let mut snow = 0;
            for [u, v] in &d.mesh.uvs {
                if *u < 0.52 || !(0. ..1.).contains(v) {
                    continue;
                }
                let x = (u * texture.width as f32) as usize;
                let y = (v * texture.height as f32) as usize;
                let i = 3 * (x + y * texture.width as usize);
                if texture.rgb[i..i + 3].iter().all(|c| *c > 180) {
                    snow += 1
                }
            }
            assert_eq!(
                snow > 10,
                matches!(id, "pine" | "oak"),
                "{style} {id} {snow}"
            );
        }
    }
}

#[test]
fn a_hem_follows_the_open_edges_of_cloth() {
    let cape = "sheet cape .006 -.2,-.1,1.4/-.2,.15,1.4/.2,.15,1.4/.2,-.1,1.4 -.3,-.15,.9/-.3,.25,.9/.3,.25,.9/.3,-.15,.9 -.35,-.2,.5/-.35,.3,.5/.35,.3,.5/.35,-.2,.5";
    let (s, text) = build(&format!("{cape};hem cape style=stars width=.03 res=256"));
    assert!(text.contains("hem cape.hem: stars"), "{text}");
    // Solid, facing out, close around the cloth on every side.
    assert!(!run(&s, "mistakes").unwrap().1.contains("inside out"));
    assert!(run(&s, "require 20000").is_ok());
    let (a, b) = (bounds(&s, "cape"), bounds(&s, "cape.hem"));
    assert!((a.0 - b.0).abs().max_element() < 0.01, "{a:?} {b:?}");
    assert!((a.1 - b.1).abs().max_element() < 0.01, "{a:?} {b:?}");
    let whole = faces(&s, "cape.hem");
    // Only the lower edge, in place of the first one.
    let (s, _) = run(&s, "hem cape edges=bottom res=256").unwrap();
    let (lo, hi) = bounds(&s, "cape.hem");
    assert!(lo.z < 0.51 && hi.z < 0.6, "{lo} {hi}");
    assert!(faces(&s, "cape.hem") < whole);
    // It still finds the edges once the cloth has a painted surface.
    let (s, _) = run(
        &s,
        "shader cape color=#a03020 rough=.9 res=128;hem cape style=cord res=256",
    )
    .unwrap();
    assert!(faces(&s, "cape.hem") > 100);
    let e = run(&s, "box a 1 1 1;hem a").err().unwrap();
    assert!(e.contains("too thick"), "{e}");
}

#[test]
fn a_hem_moves_with_its_cloth() {
    let (s, text) = build(
        "sheet flag .004 0,0,1/1,0,1 0,0,0/1,0,0;joint Root - 0 0 0;joint A Root 0 0 .5;joint B A .9 0 0;skin flag .2 A B;hem flag width=.03 res=128;skincheck flag.hem",
    );
    assert!(text.contains("influences=A,B"), "{text}");
    assert!(s.selected("flag.hem").is_ok());
}

#[test]
fn fur_leaves_a_face_alone_without_being_told() {
    let body = "sphere body .4 32 20 @0,0,.6;sphere eye.main .05 12 8 @0,-.4,.6;sphere eye.dark .03 12 8 @0,-.43,.6;shader body color=mix(#40220c,#907050,step(.5,fbm(p*30))) res=256";
    let closest = |s: &Scene| {
        let d = &s.selected("coat").unwrap()[0].1;
        let eye = glam::vec3(0., -0.4, 0.6);
        let at = |p: &[f32; 3]| d.matrix.transform_point3((*p).into()).distance(eye);
        d.mesh.positions.iter().map(at).fold(f32::MAX, f32::min)
    };
    let fur = "fur body coat length=.03 tris=6000 res=256";
    let (s, _) = build(&format!("{body};{fur}"));
    let (bare, _) = build(&format!("{body};{fur} clear=off"));
    assert!(closest(&s) > closest(&bare) + 0.01);
    // A name also stands for the parts below it.
    let (named, _) = build(&format!("{body};{fur} clear=eye"));
    assert_eq!(closest(&named), closest(&s));
    assert!(run(&s, "color ey 102030").is_err());
}

#[test]
fn litter_lies_on_the_ground_and_gathers_at_things() {
    let (s, told) = build(
        "style lowpoly;terrain land hills size=12 detail=32 res=64;rock stone boulder size=1.4 at=2,1,0;drop stone on=land;\
         litter fall on=land near=stone count=500 seed=4",
    );
    assert!(faces(&s, "fall") >= 1000, "{told}");
    let d = s.selected("fall").unwrap().remove(0).1;
    let at = |p: &[f32; 3]| d.matrix.transform_point3((*p).into());
    let all: Vec<glam::Vec3> = d.mesh.positions.iter().map(at).collect();
    let middle = place(&s, "stone").truncate();
    let near = |r: f32| {
        let n = all
            .iter()
            .filter(|p| p.truncate().distance(middle) < r)
            .count();
        n as f32 / (r * r)
    };
    assert!(near(1.6) > 2. * near(5.), "{} {}", near(1.6), near(5.));
    for p in all.iter().step_by(97) {
        if p.truncate().abs().max_element() < 5.8 {
            let over = p.z - ground(&s, "land", *p);
            assert!((-0.1..0.6).contains(&over), "{p} is {over} over the ground");
        }
    }
    for kind in ["petals", "needles", "straw", "scraps", "chips"] {
        let code = format!("box floor 4 4 .2;litter a on=floor kind={kind} count=50");
        assert!(faces(&build(&code).0, "a") >= 100, "{kind}");
    }
    assert!(run(&s, "litter b on=land kind=glitter").is_err());
}

#[test]
fn fruit_hangs_in_the_crown_and_goes_where_the_tree_goes() {
    for style in ["lowpoly", "realistic"] {
        let (s, _) = build(&format!(
            "style {style};terrain land hills size=12 detail=32 res=64;tree apple oak height=4 fruit=c02018,9 seed=3 at=2,1,0"
        ));
        let (lo, hi) = bounds(&s, "apple");
        let (a, b) = bounds(&s, "apple.fruit");
        assert!(
            a.cmpgt(lo - 0.25).all() && b.cmplt(hi + 0.25).all(),
            "{style}"
        );
        assert!(a.z > lo.z + 0.8, "{style}: fruit on the ground");
        let old = place(&s, "apple.fruit") - place(&s, "apple");
        let (s, _) = run(&s, "drop apple on=land").unwrap();
        let new = place(&s, "apple.fruit") - place(&s, "apple");
        assert!(old.distance(new) < 1e-3, "{style} {old} {new}");
    }
}

#[test]
fn low_poly_crowns_have_many_hues_and_stay_in_budget() {
    for kind in ["oak", "birch", "pine", "cherry", "willow", "bush"] {
        let (s, told) = build(&format!(
            "style lowpoly;tree a {kind} height=3 season=autumn"
        ));
        let n = faces(&s, "a");
        assert!((150..=2600).contains(&n), "{kind} {n} {told}");
        let (s, _) = build(&format!(
            "style lowpoly;tree a {kind} height=3 season=autumn tris=900"
        ));
        let n = faces(&s, "a");
        assert!((150..=900).contains(&n), "{kind} {n}");
    }
}

#[test]
fn a_hillside_climbs_to_the_back() {
    let (s, _) = build("terrain land hills size=20 height=.5 slope=10 detail=32 res=64");
    let at = |y: f32| ground(&s, "land", glam::vec3(0., y, 0.));
    let climb = (at(8.) - at(-8.)) / 16.;
    assert!((climb - 10f32.to_radians().tan()).abs() < 0.05, "{climb}");
}

#[test]
fn leaves_are_thinned_card_by_card() {
    let (s, _) = build(
        "style realistic;tree b bush height=.9 tris=3000;tree c bush height=.8 tris=3000 seed=3 at=2,0,0",
    );
    let old = faces(&s, "b");
    let (s, _) = run(&s, "decimate b,c 40%").unwrap();
    let new = faces(&s, "b");
    assert!(new < old / 2 && new > old / 4, "{old} {new}");
}

#[test]
fn a_swamp_tree_bends_on_broad_roots_under_moss() {
    let (s, told) = build("tree a cypress height=8 tris=3000;tree b oak height=8 tris=3000");
    assert!(told.contains("strands of moss in a.moss"), "{told}");
    assert!(faces(&s, "a,a.moss") <= 3000);
    assert!(!names(&s).contains(&"b.moss".into()));
    // Strands hang free: below the branches and above the ground.
    let (lo, hi) = bounds(&s, "a.moss");
    assert!(lo.z > 0.5 && hi.z < 8., "{lo} {hi}");
    // How far the foot reaches out, and how far the stem strays on its way up.
    let foot = |s: &Scene, id: &str| {
        let d = &s.selected(id).unwrap()[0].1;
        let low = d.mesh.positions.iter().filter(|p| p[2] < 0.05);
        low.map(|p| p[0].hypot(p[1])).fold(0f32, f32::max)
    };
    let (s, _) = build("tree a oak roots=0 form=facet;tree b oak roots=1 form=facet");
    assert!(foot(&s, "b") > 1.5 * foot(&s, "a"));
    let (s, told) = build("tree a birch;tree b birch bend=1 moss=.3:556b2f");
    assert!(told.contains("b.moss"), "{told}");
    let shape = |id: &str| s.selected(id).unwrap()[0].1.mesh.positions.clone();
    assert!(shape("a") != shape("b"));
}

#[test]
fn mist_fades_out_and_is_no_mistake() {
    let (s, told) = build(
        "box floor 12 8 .1;mist fog size=10,6,.5 at=0,0,.1;mist top kind=smoke size=2 at=3,0,.1;mist lamp kind=glow at=0,0,2;mistakes",
    );
    assert!(told.contains("mistakes=0"), "{told}");
    let (lo, hi) = bounds(&s, "fog");
    assert!(hi.z - lo.z < 1. && hi.x - lo.x < 11., "{lo} {hi}");
    let (lo, hi) = bounds(&s, "top");
    assert!(hi.z > 1.9 && hi.z < 3.2 && lo.z > -0.3, "{lo} {hi}");
    for id in ["fog", "top", "lamp"] {
        let finish = s.selected(id).unwrap()[0].1.mat.finish.clone().unwrap();
        let mask = finish.cutout.as_ref().unwrap();
        let n = mask.width as usize;
        // Every cloud ends before its cell does.
        for i in 0..n {
            for edge in [0, n / 2 - 1, n / 2, n - 1] {
                assert_eq!(mask.rgb[edge * n + i], 0);
                assert_eq!(mask.rgb[i * n + edge], 0);
            }
        }
        assert!(mask.rgb.iter().any(|v| *v > 90), "{id}");
    }
    assert!(run(&s, "mist x kind=wool").is_err());
}

#[test]
fn copies_of_reshaped_leaves_stay_open_sheets() {
    build(
        "tree A cypress height=9 seed=8 roots=1 moss=1 form=facet tris=2300;shade A.moss 0;mirror A.moss A.m x;pattern A.moss A.more line 2 .2 .1 0;mist fog ground size=4;require 9000",
    );
}

#[test]
fn rocks_are_carved_unless_the_style_is_flat() {
    let (real, _) = build("rock r cliff size=2,1.4,1.8 res=128 tris=2000");
    let d = &real.selected("r").unwrap()[0].1;
    assert!(d.mat.maps.normal.is_some(), "a cliff without relief");
    assert!(
        real.check(60_000).contains("flagged=0"),
        "{}",
        real.check(60_000)
    );
    let (again, _) = build("rock r cliff size=2,1.4,1.8 res=128 tris=2000");
    assert_eq!(
        d.mesh.positions,
        again.selected("r").unwrap()[0].1.mesh.positions
    );
    let (flat, _) = build("style lowpoly;rock r cliff size=2,1.4,1.8 tris=300");
    let d = &flat.selected("r").unwrap()[0].1;
    assert!(d.mat.maps.normal.is_none(), "relief in a flat style");
}

#[test]
fn bark_closes_around_the_trunk() {
    // The first and the last column of a stem share their place in space, and
    // the picture has to look the same on both sides of it.
    let (s, _) = build("tree t dead height=4");
    let d = &s.selected("t").unwrap()[0].1;
    let picture = d.mat.texture.as_ref().unwrap();
    let (w, h) = (picture.width as usize, picture.height as usize);
    let column = |u: f32| -> Vec<f32> {
        let x = (u * w as f32) as usize;
        let at = |y: usize| f32::from(picture.rgb[(y * w + x) * 3]);
        (0..h).map(at).collect()
    };
    let far = |a: &[f32], b: &[f32]| {
        a.iter().zip(b).map(|(a, b)| (a - b).abs()).sum::<f32>() / a.len() as f32
    };
    let (first, last, other) = (column(0.012), column(0.488), column(0.25));
    assert!(
        far(&first, &last) < 0.5 * far(&first, &other),
        "{} at the seam, {} elsewhere",
        far(&first, &last),
        far(&first, &other)
    );
}

#[test]
fn a_flat_strip_faces_where_it_is_told() {
    let build = |code: &str| {
        let (s, _, _) = Scene::default().batch(code, Path::new(".")).unwrap();
        s.unwrap()
    };
    // A band over the crown of a head, from the brow to the nape.
    let band = "limb band 12 0,-.1,1.7,.03,.004 0,0,1.8,.03,.004 0,.1,1.7,.03,.004";
    let strap = "limb band 12 -.1,0,1.7,.03,.004 0,0,1.8,.03,.004 .1,0,1.7,.03,.004";
    for (code, wide) in [
        (format!("{band} from=0,0,1.68"), 0),
        (format!("{strap} from=0,0,1.68"), 1),
        (format!("{band} up=1,0,0"), 2),
    ] {
        let s = build(&code);
        let mesh = s.selected("band").unwrap().remove(0).1.mesh;
        let all = || mesh.positions.iter().map(|p| glam::Vec3::from(*p));
        let size = all().reduce(|a, b| a.max(b)).unwrap() - all().reduce(|a, b| a.min(b)).unwrap();
        match wide {
            0 => assert!((size.x - 0.06).abs() < 0.004, "{size}"),
            1 => assert!((size.y - 0.06).abs() < 0.004, "{size}"),
            _ => assert!((size.x - 0.008).abs() < 0.004, "{size}"),
        }
    }
    let e = Scene::default().batch("limb a 8 0,0,0,1 0,0,1,1 up=1,2", Path::new("."));
    assert!(e.err().unwrap().contains("up=x,y,z"));
}

#[test]
fn low_poly_rock_keeps_facets_and_takes_its_layers() {
    let (s, _) = build(
        "style lowpoly;extrude a 2 -3,0 3,0 3,1.5 2,1.6 2,3 -2,3 -2,1.6 -3,1.5 ^90,0,0;\
         carve a strata depth=.3 size=.7;coat a strata tint=B4512C res=256;\
         rock b cliff size=2 at=6,0,0 look=strata res=256;rock c cliff size=2 at=9,0,0",
    );
    let part = |id: &str| s.selected(id).unwrap()[0].1.clone();
    let a = part("a");
    assert!((900..3000).contains(&(a.mesh.indices.len() / 3)));
    // Every corner points the way its own face does.
    for t in a.mesh.indices.as_chunks::<3>().0 {
        let [n, m, _] = t.map(|i| glam::Vec3::from(a.mesh.normals[i as usize]));
        assert!(n.dot(m) > 0.999);
    }
    assert!(part("a").mat.texture.is_some());
    assert!(part("b").mat.texture.is_some(), "a named look is painted");
    assert!(
        part("c").mat.texture.is_none(),
        "without one it has a plain color"
    );
}

/// The ground of a map stays sharp at the feet of a player.
#[test]
fn a_map_is_laid_out_in_tiles() {
    let (s, text) =
        build("terrain land hills size=120 height=5 path=-55,0/0,6/55,0:5 pond=20,-25,9");
    let fine: f32 = text
        .split(" cm per pixel")
        .next()
        .unwrap()
        .rsplit(' ')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    assert!(fine < 1.5, "{text}");
    assert!(faces(&s, "land") < 20_000);
    let all = s.selected("land").unwrap();
    let d = &all[0].1;
    let t = d.mat.texture.as_ref().unwrap();
    assert!(t.width <= 4096 && d.mat.maps.normal.is_some());
    // The same way again, and no step anywhere on the road.
    let (again, _) =
        build("terrain land hills size=120 height=5 path=-55,0/0,6/55,0:5 pond=20,-25,9");
    assert_eq!(
        all[0].1.mesh.positions,
        again.selected("land").unwrap()[0].1.mesh.positions
    );
    let level = |x: f32| ground(&s, "land", glam::vec3(x, 0., 0.));
    assert!((-50..50).all(|x| (level(x as f32) - level(x as f32 + 1.)).abs() < 0.6));
}

const STREET: &str = "terrain land hills size=120 height=5 path=-50,-10/0,-4/50,-12:5 pond=10,28,9;mat w c9b28c;box hut.wall 6 5 3 @0,0,1.5 :w;box hut.door 1 .2 2 @0,-2.55,1 :w;tree palm palm height=6 tris=900;scatter hut.* homes on=land count=8 along=-50,-10/0,-4/50,-12:5 gap=3;scatter palm trees on=land count=30 gap=2";

/// Houses line the road, stand level, face it, and nothing grows in them.
#[test]
fn houses_line_a_road_and_trees_keep_off() {
    let (s, _) = build(STREET);
    let boxes: Vec<(glam::Vec3, glam::Vec3)> = names(&s)
        .iter()
        .filter(|n| n.ends_with(".wall"))
        .map(|n| bounds(&s, n))
        .collect();
    assert_eq!(boxes.len(), 8);
    let mid = |b: &(glam::Vec3, glam::Vec3)| 0.5 * (b.0 + b.1);
    let mut sides = [0, 0];
    for (i, b) in boxes.iter().enumerate() {
        let c = mid(b);
        // The road runs near y=-4..-12, houses keep off its five meters.
        let road = if c.x < 0. {
            -10. + (c.x + 50.) * 0.12
        } else {
            -4. - c.x * 0.16
        };
        assert!((c.y - road).abs() > 4.5, "{c} on the road");
        sides[usize::from(c.y > road)] += 1;
        for q in &boxes[i + 1..] {
            assert!(
                (mid(q) - c).truncate().length() > 6.5,
                "two houses in one place"
            );
        }
        let under: Vec<f32> = [(-2., -2.), (2., -2.), (2., 2.), (-2., 2.), (0., 0.)]
            .iter()
            .map(|(x, y)| ground(&s, "land", c + glam::vec3(*x, *y, 0.)))
            .collect();
        assert!(
            under.iter().all(|z| (z - b.0.z).abs() < 0.12),
            "{under:?} under {}",
            b.0.z
        );
        for n in names(&s)
            .iter()
            .filter(|n| *n == "palm" || n.starts_with("trees."))
        {
            let p = place(&s, n);
            assert!((p - c).truncate().length() > 2.6, "{n} grows in a house");
            assert!(
                (p.truncate() - glam::vec2(10., 28.)).length() > 7.,
                "{n} stands in the pond"
            );
        }
    }
    assert!(sides[0] > 1 && sides[1] > 1, "{sides:?}");
    for n in names(&s).iter().filter(|n| n.ends_with(".door")) {
        let wall = mid(&bounds(&s, &n.replace("door", "wall")));
        let door = mid(&bounds(&s, n));
        let road = if wall.x < 0. {
            -10. + (wall.x + 50.) * 0.12
        } else {
            -4. - wall.x * 0.16
        };
        assert!(
            (door.y - wall.y) * (road - wall.y) > 0.,
            "{n} looks away from the road"
        );
    }
}

#[test]
fn a_group_settles_as_one() {
    let base = "terrain land hills size=80 height=8;mat w c9b28c;box hut.wall 6 5 3 @0,0,1.5 :w;box hut.roof 7 6 .3 @0,0,3.2 :w";
    let (s, _) = build(&format!("{base};settle hut.* on=land at=14,-9 turn=30"));
    let (wall, roof) = (place(&s, "hut.wall"), place(&s, "hut.roof"));
    assert!((roof - wall - glam::vec3(0., 0., 1.7)).length() < 1e-3);
    assert!(
        (wall.truncate() - glam::vec2(14., -9.)).length() < 0.05,
        "{wall}"
    );
    let z = ground(&s, "land", wall);
    assert!((wall.z - 1.5 - z).abs() < 0.1, "{} on {z}", wall.z - 1.5);
}
#[test]
fn ground_tells_the_height_of_places() {
    let (land, _) = build("box slab 4 4 1 @0,0,.5");
    let (_, reply) = run(&land, "ground slab 1,-1 0,.5").unwrap();
    assert!(
        reply.contains("1,-1,1") && reply.contains("0,0.5,1"),
        "{reply}"
    );
}

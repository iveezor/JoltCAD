use glam::Vec3;
use joltcad::{Draw, Mesh, Scene};
use std::path::Path;

fn edit(s: &Scene, code: &str) -> Scene {
    s.batch(code, Path::new("."))
        .unwrap_or_else(|e| panic!("{e}"))
        .0
        .expect("expected edit")
}
fn query(s: &Scene, code: &str) -> String {
    let (next, log, answer) = s
        .batch(code, Path::new("."))
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(next.is_none() && log.is_empty());
    answer
}
fn reject(s: &Scene, code: &str, why: &str) {
    let err = s
        .batch(code, Path::new("."))
        .expect_err("expected transactional rejection");
    assert!(err.contains(why), "{code} failed unexpectedly: {err}");
}
fn draw(s: &Scene, name: &str) -> Draw {
    s.selected(name).unwrap().pop().unwrap().1
}
fn metric(answer: &str, key: &str) -> f64 {
    answer
        .split_whitespace()
        .find_map(|x| x.strip_prefix(&format!("{key}=")))
        .unwrap_or_else(|| panic!("missing {key} in {answer}"))
        .parse()
        .unwrap()
}
fn volume(m: &Mesh) -> f64 {
    m.indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|i| Vec3::from(m.positions[i as usize]).as_dvec3());
            a.dot(b.cross(c)) / 6.
        })
        .sum()
}
const BODY: &str = "landmark pelvis - 0,0,0;landmark neck pelvis 0,0,1;landmark skull neck 0,0,1;
    bodyring base pelvis .35 .27;bodyring hinge neck .25 .18 support=.08;bodyring top skull .2 .2;
    muscle body 16 base hinge top volume=.4";
#[test]
fn linked_sections_keep_volume_and_support_loops() {
    let s = edit(&Scene::default(), BODY);
    let before = draw(&s, "body");
    assert!((volume(&before.mesh) - 0.4).abs() < 1e-5);
    assert!(query(&s, "orginfo body").contains("joint_loops=2"));
    let changed = edit(
        &s,
        "landmark neck pelvis 0,0,1.7;bodyring base pelvis .45 .3;require",
    );
    assert!(query(&changed, "anatomycheck skull").contains("world=[0.0, 0.0, 2.7]"));
    let after = draw(&changed, "body");
    assert_eq!(before.mesh.indices, after.mesh.indices);
    assert!((volume(&after.mesh) - 0.4).abs() < 1e-5);
    assert_ne!(before.mesh.positions, after.mesh.positions);
    reject(&s, "landmark pelvis skull 0,0,1", "cycle");
    reject(&s, "bodyring hinge neck .25 .2 support=2", "overlap");
    reject(&s, "bodyring hinge neck NaN .2", "number");
    assert_eq!(
        s.glb(None).unwrap(),
        edit(&Scene::default(), BODY).glb(None).unwrap()
    );
}
#[test]
fn guide_projection_and_external_edits_fail_safely() {
    let s = edit(
        &Scene::default(),
        &format!(
            "{BODY};flowguide path body path .4,0,0 .2,0,1 .2,0,2;patchmask seam body .2,0,1 .2"
        ),
    );
    let g = query(&s, "guideinfo path 2");
    let changed = edit(&s, "landmark skull neck 0,0,1.5");
    assert_ne!(query(&changed, "guideinfo path 2"), g);
    reject(
        &s,
        "reshape body sphere 1;landmark skull neck 0,0,2",
        "outside",
    );
    reject(&s, "flowguide q body path 0,0,2 0,0,2", "same position");
    reject(&s, "patchmask m body 0,0,0 .1 invert=maybe", "on or off");
    let plate = edit(&s, "orgrelease body;reshape body sphere 1;require");
    assert_eq!(draw(&plate, "body").mesh.indices.len(), 32 * 15 * 2 * 3);
}

fn nearest(m: &Mesh, p: Vec3) -> Vec3 {
    m.positions
        .iter()
        .copied()
        .map(Vec3::from)
        .min_by(|a, b| a.distance_squared(p).total_cmp(&b.distance_squared(p)))
        .unwrap()
}
#[cfg(feature = "sculpt")]
#[test]
fn every_brush_is_reversible_on_split_uvs() {
    let plain = edit(
        &Scene::default(),
        "sphere skull 1 24 12;sculptlayer skin skull 0",
    );
    let bytes = plain.glb(None).unwrap();
    for kind in [
        "grab", "clay", "smooth", "flatten", "inflate", "crease", "scrape", "pinch",
    ] {
        let dir = if kind == "grab" { " dir=.12,0,0" } else { "" };
        let sculpt = edit(
            &plain,
            &format!("sculptstroke skin {kind} 1,0,0 .65 .5{dir};require"),
        );
        assert_ne!(bytes, sculpt.glb(None).unwrap(), "{kind}");
        let muted = edit(&sculpt, "sculptset skin off;require");
        assert_eq!(bytes, muted.glb(None).unwrap(), "{kind}");
        assert_eq!(
            sculpt.glb(None).unwrap(),
            edit(&muted, "sculptset skin on").glb(None).unwrap()
        );
    }
    reject(
        &plain,
        "sculptstroke skin grab 1,0,0 .2 1 dir=-3,0,0",
        "reverse",
    );
    reject(&plain, "sculptstroke skin inflate 3,0,0 .2 .5", "missed");
}
#[cfg(feature = "sculpt")]
#[test]
fn multires_symmetry_mask_and_rebase_keep_detail() {
    let base = edit(
        &Scene::default(),
        "sphere skull 1 16 8;sculptlayer skin skull 1;patchmask eye skull -1,0,0 .4",
    );
    let sculpt = edit(
        &base,
        "sculptstroke skin inflate 1,0,0 .55 .5 mirror=x mask=eye;require",
    );
    let m = draw(&sculpt, "skull").mesh;
    assert_eq!(m.indices.len(), 4 * draw(&base, "skull").mesh.indices.len());
    assert!(nearest(&m, Vec3::X).x > 1.05);
    assert_eq!(nearest(&m, -Vec3::X).x, -1.);
    let plain = edit(&base, "sculptbase skull 1.2,.8,1");
    let new = edit(&sculpt, "sculptbase skull 1.2,.8,1;require");
    assert!(nearest(&draw(&new, "skull").mesh, Vec3::X * 1.2).x > 1.25);
    assert_eq!(
        plain.glb(None).unwrap(),
        edit(&new, "sculptset skin off").glb(None).unwrap()
    );
    let pair = edit(
        &base,
        "sculptstroke skin grab 1,0,0 .5 .4 dir=.2,0,0 mirror=x",
    );
    assert!(nearest(&draw(&pair, "skull").mesh, -Vec3::X).x < -1.07);
    let anatomy = edit(
        &Scene::default(),
        &format!(
            "{BODY};sculptlayer rib body;sculptstroke rib inflate .25,0,1 .3 .2;landmark neck pelvis 0,0,1.3;require"
        ),
    );
    assert!(query(&anatomy, "sculptinfo rib").contains("strokes=1"));
    let expected = edit(
        &Scene::default(),
        &format!("{BODY};landmark neck pelvis 0,0,1.3"),
    );
    assert_eq!(
        expected.glb(None).unwrap(),
        edit(&anatomy, "sculptset rib off").glb(None).unwrap()
    );
}

#[cfg(feature = "sculpt")]
#[test]
fn posed_grab_inverts_the_rig_point_transform() {
    let original = edit(
        &Scene::default(),
        "sphere skull 1 16 8;joint root - 0 0 0;joint head root 0 0 0;bind skull head;clip turn 1;key turn head 1 0 0 90;sculptlayer fold skull",
    );
    let sculpt = edit(
        &original,
        "sculptstroke fold grab 0,1,0 .5 1 dir=0,.1,0 pose=turn,1;require",
    );
    let p = nearest(&draw(&sculpt, "skull").mesh, Vec3::X);
    assert!(p.abs_diff_eq(Vec3::X * 1.1, 1e-5), "{p:?}");
    assert_eq!(
        original.glb(None).unwrap(),
        edit(&sculpt, "sculptset fold off").glb(None).unwrap()
    );
    reject(
        &original,
        "sculptstroke fold inflate 1,0,0 .5 .3 pose=turn,2",
        "expected 0..1",
    );
}

#[test]
fn local_refinement_preserves_uvs_distant_faces_and_skin() {
    let original=edit(&Scene::default(),"mat scales 807060 .3 .5 checker;sphere snout 1 24 12 :scales;sphere detail 1 48 24;
        joint root - 0 0 0;joint head root 0 0 0;joint nose head 1 0 0;skin snout .2 head nose;clip bend 1;key bend nose 1 0 0 30");
    let before = draw(&original, "snout");
    let refined = edit(
        &original,
        "dynpatch snout 1,0,0 .3 2 edge=.09 detail=detail cage=.07 strict=on;require",
    );
    let after = draw(&refined, "snout");
    let report = query(&refined, "patchcheck snout");
    eprintln!("O04 {report}");
    assert_eq!(metric(&report, "misses"), 0.);
    assert!(
        metric(&report, "projected") > 10. && metric(&report, "transition") > 0.,
        "{report}"
    );
    assert!(
        metric(&report, "added") > 0. && metric(&report, "added") < metric(&report, "before") * 2.
    );
    assert!(report.contains("weights=true"));
    assert_eq!(
        before.mesh.positions,
        after.mesh.positions[..before.mesh.positions.len()]
    );
    assert_eq!(before.mesh.uvs, after.mesh.uvs[..before.mesh.uvs.len()]);
    assert_eq!(
        before.mat.texture.unwrap().rgb,
        after.mat.texture.unwrap().rgb
    );
    let distant = |m: &Mesh| {
        m.indices
            .as_chunks::<3>()
            .0
            .iter()
            .filter(|t| t.iter().all(|&i| m.positions[i as usize][0] < 0.))
            .copied()
            .collect::<Vec<_>>()
    };
    assert_eq!(distant(&before.mesh), distant(&after.mesh));
    assert!(!refined.glb(Some("bend")).unwrap().is_empty());
    assert!(refined.pose("bend", 1.).is_ok());
    let misses = edit(
        &original,
        "dynpatch snout 1,0,0 .3 1 detail=detail cage=.000001;require",
    );
    assert!(metric(&query(&misses, "patchcheck snout"), "misses") > 0.);
    reject(
        &original,
        "dynpatch snout 1,0,0 .3 1 detail=detail cage=.000001 strict=on",
        "misses",
    );
    reject(&original, "dynpatch snout 5,0,0 .2 1", "missed");
}

const FIELD_INPUT: &str = "sphere torso 1 16 8;sphere shoulder .64 12 6 @.8,0,.15;
    sphere socket .28 12 6 @0,-.9,.33;cone horn .22 .08 .65 12 @0,0,1.07;
    flowguide spine torso path 0,0,1 1,0,0;patchmask eye torso 0,-.9,.33 .35";
#[test]
fn local_implicit_union_keeps_cutters_and_accounts_for_volume() {
    let src = edit(&Scene::default(), FIELD_INPUT);
    let code = "fleshblend flesh .135 .38 torso +shoulder -socket !horn zone=.85,0,.15,1.2 protect=eye crease=55 budget=30000;require";
    let organic = edit(&src, code);
    let report = query(&organic, "orginfo flesh");
    eprintln!("O02 {report}");
    assert!(report.contains("protected=1"), "{report}");
    assert!(
        metric(&report, "volume_delta_pct") > 0. && metric(&report, "volume_delta_pct") < 15.,
        "{report}"
    );
    assert!(metric(&report, "relaxed") > 0.);
    assert!(metric(&report, "tris") > 1000. && metric(&report, "tris") < 30000.);
    let m = draw(&organic, "flesh").mesh;
    assert!((metric(&report, "volume_m3") - volume(&m)).abs() < 1e-5);
    let highest = m
        .positions
        .iter()
        .map(|p| p[2])
        .fold(f32::NEG_INFINITY, f32::max);
    assert!(highest > 1.23, "horn was lost: {highest}");
    let socket = Vec3::new(0., -0.9, 0.33);
    assert!(
        nearest(&m, socket).distance(socket) > 0.19,
        "socket was filled in"
    );
    assert_eq!(
        query(&organic, "guideinfo spine"),
        query(&src, "guideinfo spine")
    );
    for name in ["torso", "shoulder", "socket", "horn"] {
        assert!(std::sync::Arc::ptr_eq(
            &draw(&src, name).mesh,
            &draw(&organic, name).mesh
        ));
    }
    reject(
        &src,
        "fleshblend flesh .15 .35 torso +shoulder budget=16",
        "budget",
    );
    reject(&src, "fleshblend flesh .00003 .2 torso +shoulder", "grid");
    reject(&src, "fleshblend torso .1 .2 torso +shoulder", "exists");
    reject(
        &src,
        "fleshblend wrong .1 .2 torso +shoulder zone=0,0,0,-1",
        "positive",
    );
}

const DENSE:&str="mat skin B8A070 .1 .6 checker;sphere high 1 24 12 :skin;
    joint root - 0 0 0;joint upper root 0 0 -1;joint lower upper 0 0 0;joint tip lower 0 0 1;skin high .34 upper lower;
    clip elbow 1;track elbow lower 0,0,0,0 .5,68,0,0 1,0,0,0;
    clip jaw 1;track jaw lower 0,0,0,0 .5,0,-42,0 1,0,0,0;
    clip wing 1;track wing lower 0,0,0,0 .5,10,25,50 1,0,0,0";
const HALF_GUIDES: &str = "flowguide a high path 0,-.6,-.8 .6,0,-.8 0,.6,-.8;
    flowguide b high path 0,-1,0 1,0,0 0,1,0;
    flowguide c high path 0,-.6,.8 .6,0,.8 0,.6,.8";

#[test]
fn guided_mirrored_strips_project_uv_normals_and_joint_weights() {
    let code = format!(
        "{DENSE};{HALF_GUIDES};retopostrip low high 12 a b c bands=3 mirror=x poles=0,0,-1/0,0,1;require"
    );
    let s = edit(&Scene::default(), &code);
    let info = query(&s, "orginfo low");
    assert!(
        info.contains("loops=7 quads=72 sides=12 poles=2 mirror=true")
            && info.contains("weight_source=true"),
        "{info}"
    );
    let low = draw(&s, "low");
    assert_eq!(low.mesh.indices.len(), 3 * (72 * 2 + 24));
    assert!(low.mat.texture.is_some());
    for (&p, &n) in low.mesh.positions.iter().zip(&low.mesh.normals) {
        let p = Vec3::from(p);
        assert!(p.normalize().dot(Vec3::from(n)) > 0.98, "{p:?} {n:?}");
        let reflected = p * Vec3::new(-1., 1., 1.);
        assert!(
            nearest(&low.mesh, reflected).distance(reflected) < 1e-4,
            "point={p:?} reflected nearest={:?}",
            nearest(&low.mesh, reflected)
        );
    }
    for clip in ["elbow", "jaw", "wing"] {
        let summary = query(&s, &format!("flowcheck low high {clip} 6"));
        eprintln!("O05 {clip} {summary}");
        assert_eq!(metric(&summary, "samples"), 7.);
        assert!(metric(&summary, "silhouette_m") < 0.2, "{summary}");
        assert!(metric(&summary, "surface_m") < 0.25, "{summary}");
        assert!(metric(&summary, "volume_error_pct") < 25., "{summary}");
        assert!(
            metric(&summary, "compression_pct") > 0.
                && metric(&summary, "dense_compression_pct") > 0.,
            "{summary}"
        );
        assert!(metric(&summary, "fold_offset_m").is_finite());
        assert!(!s.glb(Some(clip)).unwrap().is_empty());
    }
    let altered = edit(&s, "flowguide b high path 0,-1,.1 1,0,.1 0,1,.1;require");
    assert_ne!(low.mesh.positions, draw(&altered, "low").mesh.positions);
    assert_eq!(
        s.glb(None).unwrap(),
        edit(&Scene::default(), &code).glb(None).unwrap()
    );
    reject(&s, "retopostrip q high 11 a b c mirror=x", "even");
    reject(&s, "retopostrip q high 12 a b c", "loop");
}

#[test]
fn wrapping_an_existing_cage_rejects_misses_and_copies_material_and_skin() {
    let s = edit(&Scene::default(), &format!("{DENSE};sphere low .94 12 6"));
    let r = edit(&s, "wrapskin low high .15;require");
    assert!(query(&r, "wrapinfo low").contains("uv_source=true"));
    assert!(query(&r, "wrapinfo low").contains("weight_source=true"));
    assert!(draw(&r, "low").mat.texture.is_some());
    assert!(volume(&draw(&r, "low").mesh) > volume(&draw(&s, "low").mesh));
    assert!(metric(&query(&r, "flowcheck low high elbow 3"), "silhouette_m") < 0.25);
    reject(&s, "wrapskin low high .001", "misses cage");
    reject(&s, "wrapskin low high 1 uv=unknown", "uv needs");
    reject(&s, "flowcheck low low", "distinct");
}

fn triple(report: &str, label: &str) -> Vec3 {
    let values = report
        .split_once(&format!("{label}=["))
        .unwrap()
        .1
        .split_once(']')
        .unwrap()
        .0
        .split(',')
        .map(|x| x.trim().parse::<f32>().unwrap())
        .collect::<Vec<_>>();
    Vec3::from_slice(&values)
}
#[test]
fn flank_plates_stay_on_their_anchors_and_out_of_joint_masks() {
    let code=format!("{BODY};flowguide flank body path .4,0,.2 .35,0,1 .3,0,1.8;
        patchmask joint body .35,0,1 .14;patchmask eye body .3,0,1.8 .04;
        plating armor body flank 13 .14 end=.056 spacing=1.05 curve=.5 rows=2 overlap=.2 direction=7 shape=scale avoid=joint,eye;require");
    let s = edit(&Scene::default(), &code);
    let summary = query(&s, "orginfo armor");
    eprintln!("O06 {summary}");
    assert!(
        metric(&summary, "active") > 10. && metric(&summary, "excluded") >= 3.,
        "{summary}"
    );
    let change = edit(
        &s,
        "landmark neck pelvis 0,0,1.4;bodyring base pelvis .46 .36;require",
    );
    let plate = draw(&change, "armor");
    assert_ne!(draw(&s, "armor").mesh.positions, plate.mesh.positions);
    let mask = triple(&query(&change, "guideinfo flank 1"), "xyz");
    let mut previous = 1.;
    let mut visible = 0;
    for i in 0..26 {
        let old = query(&s, &format!("rootinfo armor {i}"));
        let new = query(&change, &format!("rootinfo armor {i}"));
        assert_eq!(triple(&old, "bary"), triple(&new, "bary"));
        assert_eq!(triple(&old, "vertices"), triple(&new, "vertices"));
        let center = triple(&new, "xyz");
        let size = metric(&new, "size_m") as f32;
        if i < 13 {
            assert!(size < previous, "size did not taper, {new}");
            previous = size;
        }
        if new.contains("active=true") {
            visible += 1;
            assert!(center.distance(mask) > 0.14 + size * 0.98, "{new}");
            assert!(nearest(&plate.mesh, center).abs_diff_eq(center, 1e-6));
        }
    }
    assert_eq!(plate.mesh.indices.len() / 3, visible * 96);
    assert_eq!(
        s.glb(None).unwrap(),
        edit(&Scene::default(), &code).glb(None).unwrap()
    );
    reject(&s, "plating exploded body flank 512 .1 rows=32", "2048");
    reject(&s, "patchmask joint body .35,0,1 4", "excluded");
}
#[test]
fn mane_distance_tiers_keep_the_outline_and_report_real_draw_cost() {
    let code=format!("{DENSE};flowguide mane high path 0,-1,0 .7,-.7,0 1,0,0;
        groom fur high mane 22 .4 .085 tip=.2 comb=0,0,.2 clump=.2 curl=.15 twist=35 cut=3,9;require");
    let s = edit(&Scene::default(), &code);
    let report = query(&s, "groomcheck fur 32 25");
    eprintln!("O09 {report}");
    let tiers = report.lines().skip(1).collect::<Vec<_>>();
    assert_eq!(tiers.len(), 3);
    for key in ["tris", "mesh_bytes", "skin_influences"] {
        let a = metric(tiers[0], key);
        let b = metric(tiers[1], key);
        let c = metric(tiers[2], key);
        assert!(a > b && b > c && c > 0., "{key}: {report}");
    }
    for tier in &tiers {
        assert!(metric(tier, "silhouette_m") < 0.09, "{report}");
        assert!(metric(tier, "overdraw") >= 1.);
    }
    let mid = edit(&s, "groomlod fur 5;require");
    let far = edit(&s, "groomlod fur 30;require");
    assert!(query(&mid, "orginfo fur").contains("tier=cards"));
    assert!(query(&far, "orginfo fur").contains("tier=shell"));
    assert_eq!(query(&s, "rootinfo fur 4"), query(&far, "rootinfo fur 4"));
    for (sc, tier) in [(&s, tiers[0]), (&mid, tiers[1]), (&far, tiers[2])] {
        assert_eq!(
            draw(sc, "fur").mesh.indices.len() / 3,
            metric(tier, "tris") as usize
        );
        assert!(!sc.glb(Some("wing")).unwrap().is_empty());
        assert!(sc.pose("wing", 0.5).is_ok());
    }
    let edited = edit(&s, "groomcomb fur 4 0,0,.4 .62;require");
    assert_ne!(
        draw(&edited, "fur").mesh.positions,
        draw(&s, "fur").mesh.positions
    );
    assert_eq!(
        edit(&edited, "groomcomb fur 4 reset").glb(None).unwrap(),
        s.glb(None).unwrap()
    );
    assert_eq!(
        edit(&far, "groomlod fur 0").glb(None).unwrap(),
        s.glb(None).unwrap()
    );
    reject(&s, "groomlod fur NaN", "number");
    // A deleted part gives its name back.
    let gone = edit(&s, "delete fur");
    edit(
        &gone,
        "patchmask spot high 0,0,.5 .1;groom beard high mane 9 .2 .05 avoid=spot;patchmask spot high 0,0,.5 .2",
    );
    let again = edit(&gone, "groom fur high mane 9 .2 .05;require");
    assert_ne!(
        draw(&again, "fur").mesh.indices,
        draw(&s, "fur").mesh.indices
    );
    reject(
        &gone,
        "groom fur high mane 9 .2 .05 spacing=.01",
        "spacing: expected 0.05..10, counted in widths",
    );
    reject(&s, "groomcomb fur 22 0,0,1 .5", "integer");
    reject(
        &s,
        "groom empty high mane 12 .2 .1 density=0",
        "active groom",
    );
}

const WING:&str="landmark wrist - 0,0,0;
    landmark a wrist -.7,0,0;landmark atip a -.3,2,0;
    landmark b wrist 0,0,0;landmark btip b 0,2.1,0;
    landmark c wrist .7,0,0;landmark ctip c .3,2,0;
    joint root - 0 0 0;joint beat root 0 0 0;
    joint l beat -.7 0 0;joint m beat 0 0 0;joint r beat .7 0 0;
    webspar left .035 a atip joint=l;webspar middle .035 b btip joint=m;webspar right .035 c ctip joint=r;
    wingweb web 14 12 .014 left middle right camber=.11 pretension=.5 scallop=.09 fold=.018 ribs=2 rib=.009 veins=4 vein=.006;
    clip flap 1 loop;track flap beat 0,0,-95,0 .5,0,95,0 1,0,-95,0;
    track flap m 0,0,0,0 .25,6,0,2 .75,-4,0,-3 1,0,0,0;require";
#[test]
fn web_samples_real_finger_attachments_strain_and_face_orientation() {
    let s = edit(&Scene::default(), WING);
    let report = query(&s, "webcheck web flap 32 limit=1");
    eprintln!("O07 {report}");
    assert_eq!(metric(&report, "samples"), 33.);
    assert!(metric(&report, "max_gap_m") < 0.000002, "{report}");
    assert_eq!(metric(&report, "inverted"), 0., "{report}");
    assert!(
        metric(&report, "peak_pct") > 5. && metric(&report, "high_edges") > 0.,
        "{report}"
    );
    assert!(report.contains("edge=") && report.contains("time="));
    reject(&s, "webcheck web flap 32 limit=1 strict=on", "high_edges");
    assert!(query(&s, "webcheck web flap 16 limit=100 strict=on").contains("inverted=0"));
    let changed = edit(&s, "landmark btip b 0,2.2,.16;require");
    assert_ne!(
        draw(&s, "web").mesh.positions,
        draw(&changed, "web").mesh.positions
    );
    assert!(metric(&query(&changed, "webcheck web flap 12"), "max_gap_m") < 0.000002);
    let tight = edit(
        &s,
        "wingweb web 14 12 .014 left middle right camber=.11 pretension=5 scallop=.09 fold=.018 ribs=2 rib=.009 veins=4 vein=.006;require",
    );
    assert_ne!(
        draw(&s, "web").mesh.positions,
        draw(&tight, "web").mesh.positions
    );
    assert_eq!(
        draw(&s, "middle").mesh.positions,
        draw(&tight, "middle").mesh.positions
    );
    assert!(!s.glb(Some("flap")).unwrap().is_empty());
    reject(&s, "wingweb web 4 5 .4 left middle right", "thicker");
    reject(&s, "wingweb t 4 5 .02 left left", "crossed");
    reject(
        &s,
        "wingweb bad 128 96 .02 left middle right ribs=90",
        "integer",
    );
    reject(&s, "webcheck web flap 500", "integer");
}

const HEAD:&str="landmark neck - 0,0,1;landmark skull neck 0,0,.5;
    joint root - 0 0 0;joint turn root 0 0 1.5;joint jaw turn 0 -.04 1.35;
    sphere cranium .4 16 8;bind cranium turn;organlink cranium @skull 0,0,0;
    sphere eye .08 16 8;organlink eye cranium .16,-.34,.1;sphere pupil .018 12 6;organlink pupil eye 0,-.078,0;
    eyelid upper eye upper 32 .002 gap=.0015 sides=16 bands=6;
    eyelid lower eye lower 22 .002 gap=.0015 sides=16 bands=6;
    box mandible .45 .36 .06;bind mandible jaw;organlink mandible cranium 0,-.3,-.15 pivot=0,-.04,-.15 axis=1,0,0 inherit=off;
    box gum .24 .08 .04;organlink gum mandible 0,-.1,.05;
    cone tooth .018 .008 .1 10;organlink tooth gum 0,0,.04;
    cone canine .008 .018 .1 10;organlink canine cranium 0,-.4,.065;
    sphere tongue .05 12 6;organlink tongue mandible 0,-.01,.05;
    clip close 1;track close turn 0,0,0,-40 .5,0,0,0 1,0,0,65;
    track close jaw 0,30,0,0 .5,0,0,0 1,30,0,0;require";
#[test]
fn articulated_head_retains_pupil_direction_and_tooth_clearance_while_blinking() {
    let s = edit(&Scene::default(), HEAD);
    let closed = edit(&s, "eyeblink eye 1;require");
    assert_eq!(metric(&query(&closed, "orginfo upper"), "opening_deg"), 0.);
    assert_eq!(metric(&query(&closed, "orginfo lower"), "opening_deg"), 0.);
    assert_ne!(
        draw(&s, "upper").mesh.positions,
        draw(&closed, "upper").mesh.positions
    );
    assert_eq!(
        s.glb(None).unwrap(),
        edit(&closed, "eyeblink eye 0").glb(None).unwrap()
    );
    for part in ["pupil", "eye", "tooth", "tongue", "gum"] {
        let fit = query(&closed, &format!("organfit {part} close 12 strict=on"));
        assert!(metric(&fit, "max_gap_m") < 1e-5, "{fit}");
        assert!(metric(&fit, "axis_error_deg") < 0.001, "{fit}");
    }
    let report = query(
        &closed,
        "organcontact tooth canine close 16 min=.02 max=.4 strict=on",
    );
    assert_eq!(metric(&report, "penetrations"), 0.);
    assert!(
        (metric(&report, "min_gap_m") - 0.025).abs() < 1e-4,
        "{report}"
    );
    let eye_gap = query(&closed, "organcontact eye upper min=.0005 strict=on");
    eprintln!("O08 {report}\nO08 {eye_gap}");
    assert!(metric(&eye_gap, "min_gap_m") > 0.0005, "{eye_gap}");
    let posed = edit(
        &closed,
        "organhinge mandible 28;landmark neck - 0,0,1.3 0,0,35;require",
    );
    assert!(query(&posed, "organfit tooth strict=on").contains("attached=true"));
    assert!(metric(&query(&posed, "organcontact tooth canine"), "min_gap_m") > 0.14);
    assert!(metric(&query(&posed, "organfit pupil"), "axis_error_deg") < 1e-4);
    assert_eq!(
        s.glb(None).unwrap(),
        edit(&Scene::default(), HEAD).glb(None).unwrap()
    );
    reject(&s, "eyeblink eye 1.1", "expected 0..1");
    reject(&s, "organlink cranium tooth 0,0,0", "cycle");
    reject(
        &s,
        "organhinge mandible 18;organcontact tooth canine max=.03 strict=on",
        "ok=false",
    );
}
#[test]
fn limb_surface_patch_and_digit_descendants_move_with_pelvis() {
    let s=edit(&Scene::default(),&format!("{BODY};sphere foot .11;patchlink foot body .4,0,.18 lift=.05;
        sphere digit .05;organlink digit foot 0,0,.09;cone claw .025 .005 .08 8;organlink claw digit 0,0,.065;require"));
    let b = edit(
        &s,
        "bodyring base pelvis .55 .32;landmark pelvis - 0,0,.2;require",
    );
    for name in ["foot", "digit", "claw"] {
        let a = draw(&s, name).matrix.transform_point3(Vec3::ZERO);
        let p = draw(&b, name).matrix.transform_point3(Vec3::ZERO);
        assert!(p.distance(a) > 0.12);
        assert!(query(&b, &format!("organfit {name} strict=on")).contains("attached=true"));
    }
    reject(&s, "organhinge foot 20", "no hinge");
}
#[test]
fn ring_bridge_tracks_two_different_joint_skins() {
    let s=edit(&Scene::default(),"cylinder a .25 .9 16 @0,0,-.6;cylinder b .25 .9 16 @0,0,.6;
        joint root - 0 0 0;joint arm root 0 0 -.6;joint elbow arm 0 0 0;bind a arm;bind b elbow;
        flowguide r1 a loop .25,0,-.15 0,.25,-.15 -.25,0,-.15 0,-.25,-.15;
        flowguide r2 b loop .25,0,.15 0,.25,.15 -.25,0,.15 0,-.25,.15;
        skinbridge joint r1 r2 .02 steps=6 bulge=.025;clip fold 1;track fold elbow 0,0,0,0 .5,30,0,0 1,0,0,0;require");
    let result = query(&s, "organfit joint fold 8 strict=on");
    assert!(metric(&result, "max_gap_m") < 1e-5, "{result}");
    assert!(volume(&draw(&s, "joint").mesh) > 0.);
    reject(&s, "skinbridge joint r1 r2 .5", "crosses");
}
#[test]
fn contact_detects_crossed_edges_and_full_containment() {
    let s = edit(
        &Scene::default(),
        "box horizontal 3 .1 .1;box vertical .1 3 .1;box inside .01 .01 .01;box apart .3 .3 .3 @0,0,.5",
    );
    assert!(query(&s, "organcontact horizontal vertical").contains("penetrations=1"));
    assert!(query(&s, "organcontact horizontal inside").contains("penetrations=1"));
    reject(&s, "organcontact horizontal vertical strict=on", "ok=false");
    assert!(
        (metric(
            &query(&s, "organcontact horizontal apart min=.29 strict=on"),
            "min_gap_m"
        ) - 0.3)
            .abs()
            < 1e-5
    );
    reject(
        &s,
        "organcontact horizontal apart min=.9 strict=on",
        "ok=false",
    );
}

#[cfg(feature = "sculpt")]
#[test]
fn muting_a_multilevel_stack_restores_smooth_skin_and_pose_exactly() {
    let plain = edit(
        &Scene::default(),
        &format!("{DENSE};sculptlayer coarse high;sculptlayer detail high 1"),
    );
    let sculpt = edit(
        &plain,
        "sculptstroke coarse grab 1,0,0 .7 .5 dir=.12,.02,0;sculptstroke detail inflate 1,0,0 .4 .3;require",
    );
    let low = edit(&sculpt, "sculptset detail off");
    let check = edit(&plain, "sculptstroke coarse grab 1,0,0 .7 .5 dir=.12,.02,0");
    assert!(low.glb(Some("elbow")).unwrap() == check.glb(Some("elbow")).unwrap());
    let disabled = edit(&low, "sculptset coarse off");
    assert_eq!(
        draw(&disabled, "high").mesh.positions,
        draw(&plain, "high").mesh.positions
    );
    assert!(
        disabled.glb(Some("elbow")).unwrap() == plain.glb(Some("elbow")).unwrap(),
        "muting all layers must retain the original skin bytes"
    );
    assert_eq!(
        disabled.pose("elbow", 0.5).unwrap()[0].mesh.positions,
        plain.pose("elbow", 0.5).unwrap()[0].mesh.positions
    );
}

#[test]
fn patch_can_reproject_dense_albedo_and_populate_a_new_skin() {
    let base = edit(
        &Scene::default(),
        "mat red FF0000;mat blue 0000FF;sphere low 1 16 8 :blue;sphere fine 1 32 16 :red;
        joint root - 0 0 0;joint head root 0 0 0;bind fine head;clip nod 1;key nod head 1 10 0 0",
    );
    let command =
        "dynpatch low 0,-1,0 .4 1 detail=fine cage=.12 color=128 weights=detail strict=on;require";
    let edited = edit(&base, command);
    let report = query(&edited, "patchcheck low");
    assert!(
        metric(&report, "color_pixels") > 20. && metric(&report, "weight_samples") > 100.,
        "{report}"
    );
    assert_eq!(metric(&report, "color_misses"), 0.);
    let colors = draw(&edited, "low").mat.texture.unwrap();
    let pixel = |u: usize, v: usize| &colors.rgb[3 * (128 * v + u)..3 * (128 * v + u + 1)];
    assert_eq!(pixel(96, 64), [255, 0, 0]);
    assert_eq!(pixel(32, 64), [0, 0, 255]);
    assert!(query(&edited, "rig head").contains("low"));
    assert_eq!(
        edited.glb(None).unwrap(),
        edit(&base, command).glb(None).unwrap()
    );
    assert!(draw(&base, "low").mat.texture.is_none());
    reject(&base, "dynpatch low 0,-1,0 .4 1 color=128", "needs detail");
    reject(
        &base,
        "dynpatch low 0,-1,0 .4 1 detail=fine cage=.02 color=9999999",
        "integer",
    );
}

#[cfg(feature = "sculpt")]
#[test]
fn pose_space_strokes_use_dual_quaternions_and_corrective_regions() {
    let base=edit(&Scene::default(),"box Sleeve .2 .2 1; joint Root - 0 0 0;joint Neck Root 0 0 0;joint Wrist Root 0 0 0;
        skin Sleeve .5 Neck Wrist;region upper Sleeve z max;clip Twist 1;
        track Twist Wrist 0,0,0,0 1,0,0,160;track Twist Root 0,0,0,0 1,0,0,0,.3,0,0;
        skinmode Sleeve dual;corrective upper Wrist z 30 120 0,0,.04;unregion upper;sculptlayer ridge Sleeve 1");
    let original = base.pose("Twist", 1.).unwrap().remove(0);
    let (i, &[x, y, z]) = original
        .mesh
        .positions
        .iter()
        .enumerate()
        .find(|(_, v)| v[2] > 0.5)
        .unwrap();
    let command =
        format!("sculptstroke ridge grab {x},{y},{z} .028 1 dir=.002,.003,.006 pose=Twist,1");
    let after = edit(&base, &command);
    let moved = after.pose("Twist", 1.).unwrap().remove(0);
    let expected = Vec3::new(x + 0.002, y + 0.003, z + 0.006);
    let p = Vec3::from(moved.mesh.positions[i]);
    assert!(p.abs_diff_eq(expected, 1e-6), "{p:?} vs {expected:?}");
    let muted = edit(&after, "sculptset ridge off");
    assert_eq!(
        muted.pose("Twist", 1.).unwrap()[0].mesh.positions,
        original.mesh.positions
    );
}

#[cfg(feature = "sculpt")]
#[test]
fn changed_bindings_are_never_overwritten_by_a_saved_sculpt_stack() {
    let original = edit(
        &Scene::default(),
        &format!("{DENSE};sculptlayer cheek high"),
    );
    reject(
        &original,
        "region side high z 0;pin side upper=1;sculptset cheek off",
        "binding changed",
    );
    reject(
        &original,
        "bind high upper;sculptset cheek off",
        "binding changed",
    );
    let released = edit(&original, "bind high upper;sculptfreeze high;require");
    assert!(query(&released, "rig upper").contains("high"));
}

#[cfg(feature = "sculpt")]
#[test]
fn attached_roots_reproject_to_displaced_faces_and_restore_exactly() {
    let original = edit(
        &Scene::default(),
        "sphere skull 1 16 8;
        flowguide crest skull path .7,-.7,0 1,0,0 .7,.7,0;
        plating scales skull crest 9 .09;sculptlayer wrinkles skull 2",
    );
    let root = query(&original, "rootinfo scales 5");
    let old = triple(&root, "xyz");
    let command = format!(
        "sculptstroke wrinkles inflate {},{},{} .25 .7;require",
        old.x, old.y, old.z
    );
    let changed = edit(&original, &command);
    let current = query(&changed, "rootinfo scales 5");
    let current_pos = triple(&current, "xyz");
    assert!(current_pos.distance(old) > 0.01, "{root} vs {current}");
    let tri = triple(&current, "vertices").to_array().map(|v| v as u32);
    let m = draw(&changed, "skull").mesh;
    assert!(
        m.indices.as_chunks::<3>().0.contains(&tri),
        "anchor must be a real triangle on the active level"
    );
    let bary = triple(&current, "bary");
    let projected = (0..3)
        .map(|j| Vec3::from(m.positions[tri[j] as usize]) * bary[j])
        .sum::<Vec3>();
    assert!(projected.abs_diff_eq(current_pos, 1e-6));
    let muted = edit(&changed, "sculptset wrinkles off;require");
    assert_eq!(root, query(&muted, "rootinfo scales 5"));
    assert_eq!(original.glb(None).unwrap(), muted.glb(None).unwrap());
}

#[cfg(feature = "sculpt")]
struct Scratch(std::path::PathBuf);
#[cfg(feature = "sculpt")]
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
#[cfg(feature = "sculpt")]
fn scratch(parent: &Path) -> Scratch {
    // Clocks can be too coarse to tell two tests apart.
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let path = parent.join(format!(
        "joltcad-org-{}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&path).unwrap();
    Scratch(path)
}

#[cfg(feature = "sculpt")]
#[test]
fn journal_reopens_controllers_and_rejected_batches_leave_the_file_unchanged() {
    use joltcad::session::{Request, Session};
    let scratch = scratch(&std::env::temp_dir());
    let path = scratch.0.join("test.forge");
    std::fs::write(&path,format!("{BODY};flowguide flank body path .4,0,.2 .35,0,1 .3,0,1.8;
        plating armor body flank 10 .1;sculptlayer ribs body 1;sculptstroke ribs inflate .23,0,1 .5 .12\n")).unwrap();
    let mut live = Session::open(&path).unwrap();
    let initial = live.scene().glb(None).unwrap();
    let rev = live.revision().to_owned();
    assert!(
        live.apply(Request {
            code: "landmark neck pelvis 0,0,1.35;require",
            revision: Some(&rev),
            ..Default::default()
        })
        .unwrap()
        .saved
    );
    let edited = live.scene().glb(None).unwrap();
    assert_ne!(initial, edited);
    let mut opened = Session::open(&path).unwrap();
    assert_eq!(edited, opened.scene().glb(None).unwrap());
    assert_eq!(
        query(live.scene(), "rootinfo armor 4"),
        query(opened.scene(), "rootinfo armor 4")
    );
    let bytes = std::fs::read(&path).unwrap();
    let rev = opened.revision().to_owned();
    assert!(
        opened
            .apply(Request {
                code: "sculptset ribs off;landmark pelvis skull 0,0,0",
                revision: Some(&rev),
                ..Default::default()
            })
            .is_err()
    );
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    assert_eq!(opened.revision(), rev);
    assert_eq!(opened.scene().glb(None).unwrap(), edited);
    assert!(
        opened
            .apply(Request {
                code: "sculptset ribs off;require",
                revision: Some(&rev),
                ..Default::default()
            })
            .unwrap()
            .saved
    );
    assert_eq!(
        opened.scene().glb(None).unwrap(),
        Session::open(&path).unwrap().scene().glb(None).unwrap()
    );
}

#[test]
fn growth_fields_vary_spacing_orientation_and_styling_along_one_guide() {
    let s=edit(&Scene::default(),"sphere skin 1 24 12;flowguide row skin path .7,-.7,0 1,0,0 .7,.7,0;
        plating armor skin row 9 .15 direction=0,90 overlap=0,.4 spacing=.5,1.5;
        groom mane skin row 9 .3 .1 tip=.5 comb=0,0,0 combend=0,0,.4 clump=.1,.3 curl=0,.25 twist=15,60 density=1 fade=.9;require");
    let root = |name: &str, i: usize| query(&s, &format!("rootinfo {name} {i}"));
    let start = root("armor", 0);
    let mid = root("armor", 4);
    let end = root("armor", 8);
    assert_eq!(metric(&mid, "direction_deg"), 45.);
    assert!((metric(&mid, "overlap") - 0.2).abs() < 1e-6);
    let p = triple(&mid, "xyz");
    assert!(p.distance(triple(&start, "xyz")) < p.distance(triple(&end, "xyz")));
    assert_eq!(metric(&end, "spacing"), 1.5);
    let middle = root("mane", 4);
    for (key, value) in [
        ("length_m", 0.4),
        ("curl", 0.125),
        ("clump", 0.2),
        ("twist_deg", 37.5),
        ("density", 0.95),
    ] {
        assert!((metric(&middle, key) - value).abs() < 1e-5);
    }
    assert!(triple(&middle, "comb").abs_diff_eq(Vec3::Z * 0.2, 1e-6));
    reject(&s, "plating bad skin row 9 .1 overlap=.2,.95", "0.75");
    reject(&s, "groom bad skin row 9 .3 .1 twist=.2,nan", "number");
}

#[test]
fn wrap_selects_the_incident_face_normal_and_uv_on_every_sharp_corner() {
    let s = edit(
        &Scene::default(),
        "box high 2 2 2;box low 2 2 2;flowguide seam low path 1,-1,-1 1,-1,1",
    );
    let expected = draw(&s, "high");
    let r = edit(&s, "wrapskin low high .02;require");
    let wrapped = draw(&r, "low");
    assert_eq!(wrapped.mesh.normals, expected.mesh.normals);
    assert_eq!(wrapped.mesh.indices, expected.mesh.indices);
    assert_eq!(wrapped.mesh.uvs, expected.mesh.uvs);
    assert_eq!(query(&r, "guideinfo seam"), query(&s, "guideinfo seam"));
    let info = query(&r, "wrapinfo low");
    assert_eq!(metric(&info, "uv_fallback"), 0.);
    assert_eq!(metric(&info, "seam_splits"), 0.);
}

#[test]
fn field_resamples_only_the_unprotected_requested_patch() {
    let src = edit(&Scene::default(), FIELD_INPUT);
    let base = "fleshblend flesh .145 .31 torso +shoulder -socket !horn zone=.85,0,.15,1.2 protect=eye crease=55 budget=30000";
    let coarse = edit(&src, base);
    let fine = edit(&src, &format!("{base} reproject=2;require"));
    let a = draw(&coarse, "flesh").mesh;
    let b = draw(&fine, "flesh").mesh;
    let report = query(&fine, "orginfo flesh");
    assert!(metric(&report, "reprojected") > 100., "{report}");
    assert_eq!(a.indices.len(), b.indices.len());
    let vertices = b
        .positions
        .iter()
        .map(|v| v.map(f32::to_bits))
        .collect::<std::collections::HashSet<_>>();
    let center = Vec3::new(0.85, 0., 0.15);
    let mut moved = 0;
    let mut fixed = 0;
    for &p in &a.positions {
        if !vertices.contains(&p.map(f32::to_bits)) {
            moved += 1;
            assert!(Vec3::from(p).distance(center) <= 1.2);
        } else if Vec3::from(p).distance(center) > 1.2 {
            fixed += 1;
        }
    }
    assert!(moved > 100 && fixed > 100);
    reject(
        &src,
        "fleshblend flesh .145 .31 torso +shoulder reproject=2",
        "needs zone",
    );
}

#[test]
fn orgsync_refreshes_external_hosts_and_protects_repainted_children() {
    let s=edit(&Scene::default(),"sphere back 1 16 8;joint root - 0 0 0;joint shoulder root 0 0 0;joint tail root 0 0 -1;
        bind back shoulder;flowguide ridge back path 1,0,0 .7,.7,0 0,1,0;plating shell back ridge 7 .12");
    let before = triple(&query(&s, "rootinfo shell 3"), "xyz");
    let free = edit(&s, "move back .1 .2 .3;unbind back;orgsync back;require");
    let after = query(&free, "rootinfo shell 3");
    assert!(after.contains("weighted=false"));
    assert!(triple(&after, "xyz").abs_diff_eq(before + Vec3::new(0.1, 0.2, 0.3), 1e-5));
    assert!(!query(&free, "rig shoulder").contains("shell"));
    let changed = edit(&free, "bind back tail;orgsync back;require");
    assert!(query(&changed, "rig tail").contains("shell"));
    reject(
        &changed,
        "bind shell shoulder;orgsync back",
        "edited weights",
    );
    assert!(
        !edit(
            &changed,
            "orgrelease shell;bind shell shoulder;orgsync back;require"
        )
        .glb(None)
        .unwrap()
        .is_empty()
    );
}

#[test]
fn manual_examples_replay_and_all_signatures_are_discoverable() {
    let doc = include_str!("../docs/organics.md");
    let mut count = 0;
    for block in doc.split("```text\n").skip(1) {
        let code = block.split_once("```").unwrap().0;
        if !cfg!(feature = "sculpt") && code.contains("sculptlayer ") {
            assert!(Scene::default().batch(code, Path::new(".")).is_err());
            continue;
        }
        let (built, journal, report) = Scene::default()
            .batch(code, Path::new("."))
            .unwrap_or_else(|e| panic!("organic example {}: {e}", count + 1));
        let scene = built.unwrap();
        eprintln!("Organic example {}\n{report}", count + 1);
        let bytes = scene.glb(None).unwrap();
        assert_eq!(&bytes[..4], b"glTF");
        let replayed = edit(&Scene::default(), &journal);
        assert!(
            bytes == replayed.glb(None).unwrap(),
            "organic example {} replay diverged",
            count + 1
        );
        count += 1;
    }
    assert_eq!(count, if cfg!(feature = "sculpt") { 9 } else { 8 });
    let design = joltcad::help(Some("design")).unwrap();
    let verbs = "landmark bodyring muscle anatomycheck fleshblend flowguide guideinfo patchmask sculptlayer sculptstroke sculptset sculptbase sculptfreeze sculptinfo dynpatch patchcheck retopostrip wrapskin wrapinfo flowcheck plating rootinfo groom groomcomb groomlod groomcheck webspar wingweb webcheck organlink organhinge patchlink eyelid eyeblink skinbridge organfit organcontact orginfo orgsync orgrelease";
    for name in verbs.split_ascii_whitespace() {
        if !cfg!(feature = "sculpt") && name.starts_with("sculpt") {
            assert!(joltcad::help(Some(name)).is_err());
            assert!(
                !design
                    .lines()
                    .any(|l| l.split_whitespace().next() == Some(name))
            );
            continue;
        }
        let line = joltcad::help(Some(name)).unwrap();
        assert_eq!(line.split_ascii_whitespace().next(), Some(name));
        assert_eq!(
            design
                .lines()
                .filter(|l| l.split_ascii_whitespace().next() == Some(name))
                .count(),
            1,
            "duplicate {name}"
        );
        assert!(doc.contains(name), "manual omits {name}");
    }
}

#[test]
fn full_guide_loops_align_reversed_samples_on_a_transformed_host() {
    let source = edit(
        &Scene::default(),
        "sphere high 1 32 16 @2,3,1;
        flowguide bottom high loop 2.8,3,.4 2,3.8,.4 1.2,3,.4 2,2.2,.4;
        flowguide mid high loop 2,2,1 1,3,1 2,4,1 3,3,1;
        flowguide top high loop 2,3.8,1.6 1.2,3,1.6 2,2.2,1.6 2.8,3,1.6",
    );
    let s = edit(
        &source,
        "retopostrip cage high 15 bottom mid top bands=3 uv=keep;require",
    );
    assert!(query(&s, "orginfo cage").contains("loops=7 quads=90 sides=15 poles=2 mirror=false"));
    let before = draw(&s, "cage").mesh;
    assert!(volume(&before) > 3.);
    let moved = edit(&s, "move high .3 -.2 .1;orgsync high;require");
    let changed = draw(&moved, "cage").mesh;
    assert_eq!(before.indices, changed.indices);
    for (&a, &b) in before.positions.iter().zip(&changed.positions) {
        assert!(
            (Vec3::from(a) + Vec3::new(0.3, -0.2, 0.1)).abs_diff_eq(Vec3::from(b), 1e-4),
            "{a:?} {b:?}"
        );
    }
    reject(
        &source,
        "retopostrip short high 15 bottom mid top bands=3 cage=.001",
        "misses",
    );
}

#[test]
fn oversized_or_ambiguous_edits_fail_before_publication() {
    let s = edit(
        &Scene::default(),
        "sphere skin 1 32 16;flowguide line skin path 1,0,0 0,1,0;
        patchmask eye skin 1,0,0 .15",
    );
    #[cfg(feature = "sculpt")]
    let s = edit(&s, "sculptlayer clay skin level=0");
    let before = s.glb(None).unwrap();
    for (code, why) in [
        ("plating detail skin line 6 .1 rows=3 rows=4", "duplicate"),
        ("plating detail skin line 6 .1 spacing=-1", "0.05"),
        ("groom bad skin line 9 1 .2 cut=6,4", "increasing"),
        ("sculptlayer ultra skin 4", "integer"),
        ("sculptstroke clay grab 1,0,0 .4 1 dir=inf,0,0", "number"),
        (
            "sculptstroke clay grab 1,0,0 .4 1 dir=.1,0,0 mirror=w",
            "mirror",
        ),
        (
            "sculptstroke clay grab 1,0,0 .4 1 dir=.1,0,0 mask=other",
            "mask",
        ),
        ("sculptbase skin 1,2,-1", "positive"),
        ("sculptfreeze skin;dynpatch skin 0,0,0 3 5", "triangles"),
        (
            "sculptfreeze skin;dynpatch skin 1,0,0 .1 1 cage=.3",
            "paired",
        ),
        ("flowguide empty skin loop 0,0,1 0,0,-1", "points"),
        ("organlink skin skin 0,0,0", "cycle"),
    ] {
        if !cfg!(feature = "sculpt") && code.starts_with("sculpt") {
            assert!(s.batch(code, Path::new(".")).is_err());
            if let Some(rest) = code.strip_prefix("sculptfreeze skin;") {
                reject(&s, rest, why);
            }
        } else {
            reject(&s, code, why);
        }
    }
    assert_eq!(before, s.glb(None).unwrap());
    #[cfg(feature = "sculpt")]
    assert!(query(&s, "sculptinfo clay").contains("strokes=0"));
}

// Independently evaluate the exported skins. The reader may reorder split
// corners, so compare each set in both directions as well as counting faces.
#[cfg(feature = "sculpt")]
#[test]
#[ignore = "optional headless Blender GLB importer"]
fn blender_imports_and_poses_the_nine_manual_examples() {
    use serde_json::json;
    let parent = std::env::current_dir().unwrap().join("target");
    std::fs::create_dir_all(&parent).unwrap();
    let root = scratch(&parent);
    std::fs::create_dir(root.0.join("sparse")).unwrap();
    std::fs::create_dir(root.0.join("sampled")).unwrap();
    for (i, block) in include_str!("../docs/organics.md")
        .split("```text\n")
        .skip(1)
        .enumerate()
    {
        let code = block.split_once("```").unwrap().0;
        let s = edit(&Scene::default(), code);
        let clip = code
            .lines()
            .find_map(|line| line.strip_prefix("clip "))
            .and_then(|rest| rest.split_ascii_whitespace().next());
        let path = root.0.join(format!("example-{}", i + 1));
        if let Some(action) = clip {
            std::fs::write(
                root.0
                    .join("sampled")
                    .join(format!("example-{}.glb", i + 1)),
                s.export_glb(&[action, "fps=60"]).unwrap(),
            )
            .unwrap();
            std::fs::write(
                root.0.join("sparse").join(format!("example-{}.glb", i + 1)),
                s.glb(clip).unwrap(),
            )
            .unwrap();
        }
        // Check the documented delivery track against the original source
        // poses, including subframes between the 60 Hz export samples.
        std::fs::write(
            path.with_extension("glb"),
            s.glb(clip.map(|_| "delivery")).unwrap(),
        )
        .unwrap();
        let draws = s.draws();
        let mut frames = Vec::new();
        let n = if clip.is_some() { 32 } else { 0 };
        for sample in 0..=n {
            let t = sample as f32 / 32.;
            let items = if let Some(clip) = clip {
                s.pose(clip, t).unwrap()
            } else {
                s.items()
            };
            let mut meshes = Vec::new();
            for ((name, _), d) in draws.iter().zip(items) {
                let points = d
                    .mesh
                    .positions
                    .iter()
                    .map(|&p| d.matrix.transform_point3(p.into()).to_array())
                    .collect::<Vec<_>>();
                meshes.push(
                    json!({"name": name, "triangles":d.mesh.indices.len()/3, "points":points}),
                );
            }
            frames.push(json!({"time": t, "meshes":meshes}));
        }
        std::fs::write(
            path.with_extension("json"),
            serde_json::to_vec(&frames).unwrap(),
        )
        .unwrap();
    }
    let python = r#"
import bpy,json,sys
from pathlib import Path
from mathutils.kdtree import KDTree

def deviation(src, dst):
    tree = KDTree(len(dst))
    for i, p in enumerate(dst):
        tree.insert(p, i)
    tree.balance()
    return max(tree.find(p)[2] for p in src)

def inspect(path,entries):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    assert 'FINISHED' in bpy.ops.import_scene.gltf(filepath=str(path),bone_heuristic='BLENDER',merge_vertices=False)
    sc=bpy.context.scene
    start=min((a.frame_range[0] for a in bpy.data.actions),default=0)
    peak=0.0
    checks=0
    for frame in entries:
        t=start+frame["time"]*sc.render.fps/sc.render.fps_base
        sc.frame_set(int(t),subframe=t-int(t))
        graph=bpy.context.evaluated_depsgraph_get()
        for expected in frame["meshes"]:
            name=expected["name"]
            obj=bpy.data.objects[name].evaluated_get(graph)
            assert len(obj.data.polygons)==expected["triangles"],(path.name,name,len(obj.data.polygons),expected["triangles"])
            assert obj.data.uv_layers.active is not None,(path.name,name)
            actual=[obj.matrix_world@v.co for v in obj.data.vertices]
            reference=expected["points"]
            error=max(deviation(actual,reference),deviation(reference,actual))
            peak=max(error,peak)
            checks+=len(reference)
            if frame["time"] in (0,1):
                assert error<.0001,(path.name,name,t,error)
    return peak, checks

files=sorted(Path(sys.argv[-1]).glob("*.glb"))
assert len(files)==9
print("RESULT Blender",bpy.app.version_string)
for path in files:
    entries=json.loads(path.with_suffix('.json').read_text())
    sparse=path.parent/'sparse'/path.name
    raw_error=inspect(sparse,entries)[0] if sparse.exists() else 0
    sampled=path.parent/'sampled'/path.name
    if sampled.exists():
        gap=inspect(sampled,entries)[0]
        assert gap<.0001,(path.name,gap)
        print("RESULT sampled",path.name,"peak_mm",gap*1000)
    peak, checks=inspect(path,entries)
    print("RESULT",path.name,"frames",len(entries),"points",checks,"sparse_mm",raw_error*1000,"peak_mm",peak*1000)
    assert peak<.0001,(path.name,peak)
"#;
    let out = std::process::Command::new("blender")
        .args([
            "--background",
            "--factory-startup",
            "--threads",
            "4",
            "--python-exit-code",
            "1",
            "--python-expr",
            python,
            "--",
        ])
        .arg(&root.0)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    for line in stdout.lines().filter(|x| x.starts_with("RESULT")) {
        println!("{line}");
    }
    assert!(
        out.status.success(),
        "{stdout}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn web_reports_inverted_faces_separated_spars_and_individual_strained_edges() {
    let s = edit(
        &Scene::default(),
        &format!("{WING};clip collapse 1;track collapse r 0,0,0,0 1,0,0,68"),
    );
    let report = query(&s, "webcheck web collapse 8 limit=1");
    assert!(
        metric(&report, "inverted") > 0. && report.contains("first_inversion="),
        "{report}"
    );
    assert!(
        metric(&report, "unique_high") >= 8. && report.lines().count() == 9,
        "{report}"
    );
    reject(
        &s,
        "webcheck web collapse 8 limit=100000 strict=on",
        "first_inversion",
    );
    let broken = edit(&s, "move middle .05 0 0");
    let gap = query(&broken, "webcheck web");
    assert!(
        (metric(&gap, "max_gap_m") - 0.05).abs() < 1e-5 && gap.contains("gap_at=middle"),
        "{gap}"
    );
    reject(&broken, "webcheck web strict=on", "max_gap_m");
    let fixed = edit(&broken, "orgsync middle;require");
    assert!(metric(&query(&fixed, "webcheck web strict=on"), "max_gap_m") < 1e-5);
}

#[test]
fn lower_density_wing_is_compared_against_the_actual_skinned_membrane() {
    let s=edit(&Scene::default(),&format!("{WING};
        wingweb low 10 9 .014 left middle right camber=.11 pretension=.5 scallop=.09 fold=.018 ribs=2 rib=.009 veins=4 vein=.006;require"));
    let low = draw(&s, "low").mesh;
    let high = draw(&s, "web").mesh;
    assert!(low.indices.len() < high.indices.len());
    let report = query(&s, "flowcheck low web flap 16");
    eprintln!("O05 membrane {report}");
    assert_eq!(metric(&report, "samples"), 17.);
    assert!(metric(&report, "silhouette_m") < 0.08, "{report}");
    assert!(metric(&report, "surface_m") < 0.1, "{report}");
    assert!(metric(&report, "volume_error_pct") < 10., "{report}");
    assert!(metric(&report, "compression_pct") > 0., "{report}");
    assert!(metric(&report, "dense_compression_pct") > 0., "{report}");
}

#[cfg(feature = "sculpt")]
#[test]
fn sculpting_goes_on_after_a_cut_or_a_new_part_of_that_name() {
    let code = "sphere a .5 32 20;sculptlayer l a;sculptstroke l inflate 0,-.5,0 .2 .05;box c 2 2 .5 @0,0,-.6;boolean a difference c;sculptstroke l inflate 0,-.5,0 .2 .05;delete a;sphere a .5 32 20;sculptlayer l a;sculptstroke l inflate 0,-.5,0 .2 .05;sculptinfo l";
    let (_, _, text) = Scene::default().batch(code, Path::new(".")).unwrap();
    assert!(text.contains("start over"), "{text}");
    assert!(text.contains("strokes=1"), "{text}");
}

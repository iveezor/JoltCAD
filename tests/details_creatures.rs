use glam::Vec3;
use joltcad::Scene;
use std::{collections::HashMap, path::Path};

fn build(code: &str) -> Scene {
    Scene::default()
        .batch(code, Path::new("."))
        .unwrap_or_else(|e| panic!("{code}: {e}"))
        .0
        .unwrap()
}
fn inspect(kind: &str, extra: &str) -> usize {
    let code = format!("detail d {kind} at=0,0,0 free=1 {extra};require");
    let s = build(&code);
    let mut count = 0;
    for (id, d) in s.selected("d.*").unwrap() {
        let m = &d.mesh;
        let mut edges = HashMap::<_, usize>::new();
        let mut volumes = vec![];
        let mut neighbors = vec![vec![]; m.indices.len() / 3];
        assert_eq!(m.positions.len(), m.uvs.len());
        for (i, f) in m.indices.as_chunks::<3>().0.iter().enumerate() {
            let [a, b, c] = f.map(|j| Vec3::from(m.positions[j as usize]).as_dvec3());
            let n = (b - a).cross(c - a);
            for j in 0..3 {
                assert!(
                    Vec3::from(m.normals[f[j] as usize]).as_dvec3().dot(n) > 0.,
                    "{code} {id} normal {i}"
                );
                let key = |k: usize| {
                    m.positions[f[k] as usize].map(|x| if x == 0. { 0 } else { x.to_bits() })
                };
                let edge = (key(j), key((j + 1) % 3));
                if let Some(other) = edges.remove(&(edge.1, edge.0)) {
                    neighbors[i].push(other);
                    neighbors[other].push(i);
                } else {
                    assert!(edges.insert(edge, i).is_none());
                }
            }
            volumes.push(a.dot(b.cross(c)));
            count += 1;
        }
        assert!(edges.is_empty());
        let mut seen = vec![false; volumes.len()];
        for i in 0..volumes.len() {
            if seen[i] {
                continue;
            }
            let mut stack = vec![i];
            let mut volume = 0.;
            while let Some(j) = stack.pop() {
                if !std::mem::replace(&mut seen[j], true) {
                    volume += volumes[j];
                    stack.extend(&neighbors[j])
                }
            }
            assert!(volume > 0., "{code} {id} inverted shell {i}");
        }
    }
    count
}

#[test]
fn catalogue() {
    for kind in [
        "eye",
        "eye style=cat",
        "eye style=toon",
        "eye style=goat",
        "eye style=robot",
        "eye lids=.48 look=.4,.25",
        "eye lids=1",
        "eye style=robot lids=.8 look=-1,1",
        "eye style=toon lids=.3 look=1,-1",
        "claws count=5",
        "teeth count=12 upper=0",
        "beak open=75",
        "beak",
        "belt",
        "gauntlet",
        "wing style=bat folded=1",
        "wing folded=1",
        "horn",
        "horn style=ram",
        "horn style=bull",
        "horn style=antler",
        "horn style=unicorn",
        "claw",
        "claws",
        "hoof",
        "paw",
        "teeth",
        "tooth",
        "fangs",
        "beak open=17",
        "beak style=duck open=12",
        "beak style=songbird",
        "nose",
        "nose style=cat",
        "nose style=human",
        "ear",
        "ear style=human",
        "ear style=round",
        "ear style=long",
        "hand",
        "hand pose=grip",
        "hand pose=fist",
        "hand pose=point",
        "hand style=claw",
        "hand style=cartoon",
        "hand style=robot",
        "gauntlet pose=grip",
        "foot style=bare",
        "foot style=bird",
        "fin",
        "fin style=fluke",
        "wing",
        "wing style=bat",
        "wing folded=.84",
        "helmet",
        "helmet style=viking",
        "helmet style=roman",
        "helmet style=space",
        "crown",
        "hat",
        "hat style=straw",
        "hat style=top",
        "hat style=cowboy",
        "hat style=cap",
        "boot",
        "boot style=armor",
        "boot style=sneaker",
        "belt pouch=1",
        "pouch",
        "backpack",
        "sword",
        "sword style=short",
        "sword style=katana",
        "sword style=sabre",
        "axe",
        "hammer",
        "spear",
        "staff",
        "staff style=gnarled",
        "bow",
        "shield",
        "shield style=kite",
        "shield style=heater",
        "quiver",
        "potion",
        "scarf",
        "pauldron",
        "gem",
        "gem style=emerald",
        "gem style=heart",
        "gem style=crystal",
        "key",
        "coin",
    ] {
        let full = inspect(kind, "");
        let low = inspect(kind, "lod=low");
        println!("{kind} {full}/{low}");
        let limit = match kind.split_whitespace().next().unwrap() {
            "hand" | "gauntlet" | "wing" | "helmet" => 2500,
            "boot" if kind == "boot" => 2800,
            "hat" | "belt" => 3000,
            _ => 1200,
        };
        assert!((150..=limit).contains(&full), "{kind} {full}");
        assert!(low * 10 <= full * 7, "{kind} {low}/{full}");
    }
}

#[test]
fn mirrored_gaze_and_lids() {
    let s = build(
        "box head 1 .25 1;detail d eye at=.16,-.125,0/-.16,-.125,0 w=.21 n=2 on=head look=.5,-.25 lids=.4 turn=8;require",
    );
    for (_, d) in s.selected("d.*").unwrap() {
        let p = &d.mesh.positions;
        let (l, r) = p.split_at(p.len() / 2);
        let world = |p| d.matrix.transform_point3(Vec3::from(p));
        for (&a, &b) in l.iter().zip(r) {
            assert!((world(a) * Vec3::new(-1., 1., 1.) - world(b)).length() < 1e-6);
        }
    }
}

#[test]
fn grip_clearance() {
    for side in ["left", "right"] {
        for lod in ["", "lod=low"] {
            let s = build(&format!(
                "cylinder grip .015 .2 32;detail d hand free=1 at=0,0,0 pose=grip side={side} {lod};require"
            ));
            let mut close = [false; 4];
            for (_, d) in s.selected("d.*").unwrap() {
                for t in d.mesh.indices.as_chunks::<3>().0 {
                    let [a, b, c] = t.map(|i| Vec3::from(d.mesh.positions[i as usize]).truncate());
                    for (p, q) in [(a, b), (b, c), (c, a)] {
                        let axis = q - p;
                        let nearest = p.lerp(
                            q,
                            (-p.dot(axis) / axis.length_squared().max(1e-15)).clamp(0., 1.),
                        );
                        assert!(nearest.length() >= 0.01495, "{side} {lod} {nearest}");
                        if nearest.length() < 0.019 {
                            close[usize::from(nearest.x > 0.) + 2 * usize::from(nearest.y > 0.)] =
                                true;
                        }
                    }
                }
            }
            assert!(close.into_iter().all(|b| b), "{side} {lod} {close:?}");
        }
    }
}
#[test]
fn reject_bad_options() {
    for args in [
        "eye look=2,0",
        "eye look=1",
        "eye lids=-.1",
        "eye mirror=2",
        "wing folded=2",
        "beak open=90",
        "hand side=both",
        "hand pose=flat",
        "claws count=6",
        "helmet style=paper",
        "sword style=broom",
        "belt pouch=maybe",
        "teeth count=5",
        "gem sides=8",
    ] {
        assert!(
            Scene::default()
                .batch(&format!("detail d {args} free=1 at=0,0,0"), Path::new("."))
                .is_err(),
            "{args}"
        );
    }
}

#[test]
fn mounted_eye_finishes_and_gear_pivots() {
    let s = build(
        "mat skin AF6C47;mat white FFFFFF;mat ink 101320;mat iris 65BEBC;\
         sphere face .27 @0,0,1.6 :skin;\
         detail gaze eye at=.105,-.25,1.61/-.105,-.25,1.61 n=2 on=face face=front w=.09 lids=.32 look=-.25,.1 :skin,white,ink,iris;\
         detail antlers horn style=antler at=.13,0,1.84/-.13,0,1.84 on=face w=.052;\
         detail fist hand pose=grip side=right at=.42,-.19,1 free=1;\
         detail blade sword at=.42,-.19,1 free=1;require",
    );
    for (slot, name) in [
        ("main", "skin"),
        ("metal", "white"),
        ("dark", "ink"),
        ("accent", "iris"),
    ] {
        let d = s.selected(&format!("gaze.{slot}")).unwrap().remove(0).1;
        assert_eq!(d.mat.name.as_deref(), Some(name));
    }
    let glass = s.selected("gaze.glass").unwrap().remove(0).1;
    assert!(glass.mat.finish.as_ref().unwrap().transmission > 0.9);
    for id in ["fist.*", "blade.*"] {
        for (_, d) in s.selected(id).unwrap() {
            let p = d.matrix.transform_point3(Vec3::ZERO);
            assert!(p.distance(Vec3::new(0.42, -0.19, 1.)) < 1e-6);
        }
    }
}

#[test]
fn animal_lids_follow_the_host_and_mirror() {
    for lod in ["", "lod=low"] {
        let s = build(&format!(
            "mat ash 767678; sphere head .8 64 32 :ash;detail d eye style=animal at=.32,-.73,.02/-.32,-.73,.02 w=.22 on=head turn=8 {lod};require"
        ));
        for (id, d) in s.selected("d.*").unwrap() {
            if id == "d.main" {
                assert_eq!(d.mat.name.as_deref(), Some("ash"));
            }
            let p = &d.mesh.positions;
            let (left, right) = p.split_at(p.len() / 2);
            let world = |p| d.matrix.transform_point3(Vec3::from(p));
            for (&a, &b) in left.iter().zip(right) {
                let eye = world(a);
                assert!(
                    (eye * Vec3::new(-1., 1., 1.) - world(b)).length() < 1e-5,
                    "{id} {eye} {:?}",
                    world(b)
                );
                assert!(eye.length() < 0.84, "{id} {eye}");
            }
        }
    }
}

#[test]
fn parts_on_painted_skin_look_like_it() {
    // The lower half is red, the upper one green.
    let s = build(
        "style semi;sphere head .8 64 32;shader head color=mix(#c02010,#10a020,step(0,p.z));detail d eye style=animal at=.2,-.76,.25 size=.22 on=head;detail h hatch at=.2,-.76,-.25 w=.2 on=head",
    );
    let lid = s.selected("d.main").unwrap().remove(0).1;
    let map = lid.mat.texture.as_ref().expect("the skin of the host");
    let mut seen = 0;
    for t in lid.mesh.indices.as_chunks::<3>().0 {
        let uv = t.map(|i| lid.mesh.uvs[i as usize]);
        let at = |k: usize| (uv[0][k] + uv[1][k] + uv[2][k]) / 3.;
        let x = (at(0) * map.width as f32) as usize;
        let y = (at(1) * map.height as f32) as usize;
        let i = 3 * (y * map.width as usize + x);
        seen += usize::from(map.rgb[i + 1] > map.rgb[i]);
    }
    let all = lid.mesh.indices.len() / 3;
    assert!(seen == all, "{seen} of {all} faces are green");
    let hatch = s.selected("h.main").unwrap().remove(0).1;
    assert!(hatch.mat.texture.is_none());
    assert!(
        hatch.mat.color[0] > 4. * hatch.mat.color[1],
        "{:?}",
        hatch.mat.color
    );
}

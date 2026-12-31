use joltcad::Scene;
use std::path::Path;

fn run(s: &Scene, code: &str) -> Result<(Scene, String), String> {
    s.batch(code, Path::new("."))
        .map(|(next, _, text)| (next.unwrap_or_else(|| s.clone()), text))
}
fn build(code: &str) -> (Scene, String) {
    run(&Scene::default(), code).unwrap()
}
/// Mean color of the points of a texture that pass, as 0..255.
fn mean(s: &Scene, id: &str, pick: impl Fn(glam::Vec3, glam::Vec3) -> bool) -> [f32; 3] {
    sample(s, id, |m| m.texture.clone().unwrap(), pick)
}
fn sample(
    s: &Scene,
    id: &str,
    of: impl Fn(&joltcad::Material) -> std::sync::Arc<joltcad::Texture>,
    pick: impl Fn(glam::Vec3, glam::Vec3) -> bool,
) -> [f32; 3] {
    let (mut sum, mut n) = ([0f32; 3], 0f32);
    for (_, d) in s.selected(id).unwrap() {
        let t = of(&d.mat);
        for tri in d.mesh.indices.as_chunks::<3>().0 {
            let ids = [tri[0], tri[1], tri[2]].map(|i| i as usize);
            let uv = ids.map(|i| glam::Vec2::from(d.mesh.uvs[i]));
            let p = ids.map(|i| d.matrix.transform_point3(d.mesh.positions[i].into()));
            let normal = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
            for k in 0..20 * 20 {
                let (a, b) = ((k % 20) as f32 / 20. + 0.025, (k / 20) as f32 / 20. + 0.025);
                if a + b >= 0.98 {
                    continue;
                }
                let w = [a, b, 1. - a - b];
                let at = p[0] * w[0] + p[1] * w[1] + p[2] * w[2];
                if !pick(at, normal) {
                    continue;
                }
                let uv = uv[0] * w[0] + uv[1] * w[1] + uv[2] * w[2];
                let x = ((uv.x * t.width as f32) as usize).min(t.width as usize - 1);
                let y = ((uv.y * t.height as f32) as usize).min(t.height as usize - 1);
                let i = (y * t.width as usize + x) * 3;
                (0..3).for_each(|k| sum[k] += f32::from(t.rgb[i + k]));
                n += 1.;
            }
        }
    }
    assert!(n > 0., "nothing picked");
    sum.map(|v| v / n)
}

#[test]
fn every_look_and_every_mark_works() {
    let (_, looks) = run(&Scene::default(), "coat looks").unwrap();
    let looks: Vec<&str> = looks.trim().split('|').collect();
    assert!(looks.len() > 18, "{looks:?}");
    for look in looks {
        let name = look.split_whitespace().last().unwrap();
        let (s, text) = build(&format!(
            "box a .6 .4 .4 .03;sphere b .2 16 12 @0,0,.3;coat * {name} res=128"
        ));
        assert!(text.contains(&format!("coat {name}, 2 parts")), "{text}");
        let d = s.selected("*").unwrap();
        // Both parts share one set of maps.
        assert!(std::ptr::eq(
            &*d[0].1.mat.texture.clone().unwrap(),
            &*d[1].1.mat.texture.clone().unwrap()
        ));
    }
    let (_, marks) = run(&Scene::default(), "etch kinds").unwrap();
    let lines = "groove ridge crease seam stitches rivets scar weld";
    for kind in marks.trim().split('|') {
        let kind = kind.split_whitespace().last().unwrap();
        let place = if lines.contains(kind) {
            "ring=z:.05 width=.05"
        } else {
            "size=.15"
        };
        let (s, text) = build(&format!("box a .6 .4 .4 .03;etch a {kind} {place} res=256"));
        assert!(text.contains(&format!("etch {kind}")), "{text}");
        let d = &s.selected("a").unwrap()[0].1;
        // Patches are markings of color until a depth is asked for.
        assert!(
            d.mat.maps.normal.is_some() || ["patches", "rosettes", "stripes"].contains(&kind),
            "{kind} left no relief"
        );
        assert_eq!(d.mesh.indices.len() / 3, {
            let (plain, _) = build("box a .6 .4 .4 .03");
            plain.selected("a").unwrap()[0].1.mesh.indices.len() / 3
        });
    }
}

#[test]
fn markings_follow_the_body() {
    let body = "mat w F0F0F0 0 .8;limb a.trunk 16 -.6,0,1,.2 0,0,1,.24 .6,0,1,.2 :w;\
                limb a.leg 12 -.4,0,.9,.07 -.4,0,0,.06 :w;remesh a.* 6000 name=a texture=off";
    // Dark and pale along a row of places on the skin.
    let turns =
        |s: &Scene, inside: &dyn Fn(glam::Vec3) -> bool, along: &dyn Fn(glam::Vec3) -> f32| {
            let mut row = [(0., 0.); 48];
            let d = &s.selected("a").unwrap()[0].1;
            let image = d.mat.texture.as_ref().unwrap();
            for (p, uv) in d.mesh.positions.iter().zip(&d.mesh.uvs) {
                let p = d.matrix.transform_point3((*p).into());
                if inside(p) {
                    let k = (along(p) * 48.).clamp(0., 47.) as usize;
                    let x = ((uv[0] * image.width as f32) as usize).min(image.width as usize - 1);
                    let y = ((uv[1] * image.height as f32) as usize).min(image.height as usize - 1);
                    let c = f32::from(image.rgb[(y * image.width as usize + x) * 3]);
                    row[k] = (row[k].0 + c, row[k].1 + 1.);
                }
            }
            let row: Vec<bool> = (row.iter().filter(|r| r.1 > 0.))
                .map(|r| r.0 / r.1 > 130.)
                .collect();
            row.windows(2).filter(|w| w[0] != w[1]).count()
        };
    let (s, _) = build(&format!(
        "{body};etch a stripes size=.2 tint=101010 res=512"
    ));
    let trunk = turns(&s, &|p| p.z > 1.1, &|p| (p.x + 0.8) / 1.6);
    let leg = turns(&s, &|p| p.z < 0.7, &|p| p.z / 0.7);
    assert!(
        (6..20).contains(&trunk),
        "stripes across the trunk: {trunk}"
    );
    assert!((3..14).contains(&leg), "rings on the leg: {leg}");
    // Small fields on the thin leg, large ones on the trunk.
    let (s, _) = build(&format!(
        "{body};etch a patches size=.4:.08 tint=101010 res=512"
    ));
    let trunk = turns(&s, &|p| p.z > 1.1, &|p| (p.x + 0.8) / 1.6);
    let leg = turns(&s, &|p| p.z < 0.7, &|p| p.z / 0.7);
    assert!(
        leg as f32 / 0.7 > trunk as f32 / 1.6,
        "{leg} on the leg, {trunk} on the trunk"
    );
    let wrong = run(&Scene::default(), "box a 1 1 1;etch a patches size=.4:x");
    assert!(wrong.unwrap_err().contains("size"));
}

#[test]
fn weather_lands_where_it_belongs() {
    let base = "box a 1 .6 .6 .02 @0,0,.3;mat m 804020 0 .5;paint a m";
    let (s, _) = build(&format!("{base};coat a keep snow=.8 res=256"));
    let top = mean(&s, "a", |_, n| n.z > 0.9);
    let side = mean(&s, "a", |_, n| n.z.abs() < 0.1);
    assert!(top[2] > side[2] + 90., "snow lies on top: {top:?} {side:?}");
    // Dirt gathers where two parts meet, and not in the open.
    let (s, _) = build(&format!(
        "{base};box b .3 .3 .5 @0,0,.85;paint b m;coat * keep grime=1 res=512"
    ));
    let foot = mean(&s, "b", |p, n| n.z.abs() < 0.1 && p.z < 0.64);
    let open = mean(&s, "b", |_, n| n.z > 0.9);
    assert!(foot[0] < open[0] - 8., "{foot:?} {open:?}");
    // An area limits the change.
    let (s, _) = build(&format!("{base};coat a keep snow=1 side=front res=128"));
    let back = mean(&s, "a", |_, n| n.y > 0.9);
    assert!(back[2] < 60., "{back:?}");
}

#[test]
fn a_model_keeps_its_layout_and_its_rig() {
    let (s, _) = build(
        "box a .4 .4 1 .05 @0,0,.5;coat a leather res=256;joint root - 0 0 0;joint bone root 0 0 .2;bind a bone",
    );
    let before = s.selected("a").unwrap()[0].1.mesh.clone();
    let (s, text) = run(&s, "etch a scales size=.08 res=256").unwrap();
    assert!(text.contains("etch scales"), "{text}");
    let after = s.selected("a").unwrap()[0].1.mesh.clone();
    assert_eq!(before.uvs, after.uvs);
    // Same words, same picture.
    let (again, _) = run(&s, "etch a cracks seed=4 res=256").unwrap();
    let (twice, _) = run(&s, "etch a cracks seed=4 res=256").unwrap();
    let rgb = |s: &Scene| s.selected("a").unwrap()[0].1.mat.texture.clone().unwrap();
    assert!(rgb(&again).rgb == rgb(&twice).rgb);
}

#[test]
fn wrong_words_get_a_useful_answer() {
    let base = "box a .4 .4 .4";
    for (code, says) in [
        ("coat a shiny", "worn-paint"),
        ("etch a dots", "scales"),
        ("etch a rivets", "ring=z"),
        ("etch a seam ring=z:4", "it reaches"),
        ("coat a keep wear=3", "wear"),
    ] {
        let e = run(&Scene::default(), &format!("{base};{code}"))
            .err()
            .unwrap();
        assert!(e.contains(says), "{code}: {e}");
    }
    // Marks finer than the picture come out as fine as it holds.
    let (_, text) = run(
        &Scene::default(),
        &format!("{base};etch a pores size=.0004 res=64"),
    )
    .unwrap();
    assert!(text.contains("no finer marks"), "{text}");
}

#[cfg(feature = "sculpt")]
#[test]
fn a_stroke_follows_its_points_and_bakes_into_maps() {
    let start = "sphere a .5 32 20;sculptlayer l a level=2";
    let (s, _) = build(&format!(
        "{start};sculptstroke l clay -.3,-.45,0/0,-.55,.05/.3,-.45,0 .08 1"
    ));
    let front = |s: &Scene, x: f32| {
        s.selected("a").unwrap()[0]
            .1
            .mesh
            .positions
            .iter()
            .filter(|p| (p[0] - x).abs() < 0.03 && p[2].abs() < 0.06 && p[1] < 0.)
            .map(|p| glam::Vec3::from(*p).length())
            .fold(0f32, f32::max)
    };
    // The whole path rises, not only its points.
    for x in [-0.25, -0.12, 0., 0.12, 0.25] {
        assert!(front(&s, x) > 0.505, "{x} {}", front(&s, x));
    }
    let many = s.selected("a").unwrap()[0].1.mesh.indices.len();
    let (s, text) = run(&s, "sculptbake a size=256").unwrap();
    let d = s.selected("a").unwrap()[0].1.clone();
    assert_eq!(d.mesh.indices.len() * 16, many);
    assert!(d.mat.maps.normal.is_some() && text.contains("sculptbake a"));
    let e = run(&s, "sculptbake a").err().unwrap();
    assert!(e.contains("no sculpt layers"), "{e}");
    let e = run(&build(start).0, "sculptstroke l clay 0,-2,0 .1 1")
        .err()
        .unwrap();
    assert!(e.contains("m away at"), "{e}");
}

struct Dir(std::path::PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}
#[test]
fn a_sheet_of_views_paints_the_model_it_shows() {
    use joltcad::session::{Request, Session};
    let dir = Dir(std::env::temp_dir().join(format!("Jolt-Views-{}", std::process::id())));
    std::fs::create_dir_all(&dir.0).unwrap();
    let parts = "box a .6 .4 .5 .04 @0,0,.25;sphere b .2 24 16 @0,-.1,.65";
    let look = "mat red C02818 0 .6;mat blue 1830C0 0 .6;paint a red;paint b blue";
    let mut s = Session::open(&dir.0.join("m.forge")).unwrap();
    let mut ask = |code: &str| {
        let rev = s.revision().to_string();
        let req = Request {
            code,
            revision: Some(&rev),
            replace: false,
            preview: None,
        };
        s.apply_preview(req, 0., true, None).map(|r| r.text)
    };
    ask(&format!("{parts};{look}")).unwrap();
    let text = ask("viewkit * Kit tile=256").unwrap();
    assert!(text.contains("views.png 768x512"), "{text}");
    let prompt = std::fs::read_to_string(dir.0.join("Kit/prompt.txt")).unwrap();
    assert!(prompt.contains("front, left side, back, right side, top, below"));
    std::fs::copy(dir.0.join("Kit/views.png"), dir.0.join("done.png")).unwrap();
    // The same shape without its colors gets them back from the sheet.
    let (s, _, text) = Scene::default()
        .batch(&format!("{parts};viewpaint * done.png res=256"), &dir.0)
        .unwrap();
    let s = s.unwrap();
    assert!(text.contains("of the surface seen"), "{text}");
    let a = mean(&s, "a", |_, n| n.z.abs() < 0.2);
    let b = mean(&s, "b", |p, _| p.z > 0.6);
    assert!(a[0] > 2.5 * a[2] && a[0] > 110., "{a:?}");
    assert!(b[2] > 2.5 * b[0] && b[2] > 110., "{b:?}");
    // A picture that is no sheet says what to do.
    let e = Scene::default()
        .batch(&format!("{parts};viewpaint * done.png views=4"), &dir.0)
        .err()
        .unwrap();
    assert!(e.contains("view=auto"), "{e}");
}

#[test]
fn parts_with_their_own_pictures_keep_them_under_a_coat() {
    let (s, _) = build("rock a boulder res=128;rock b boulder seed=3 res=128 at=2,0,0");
    let (_, text) = run(&s, "coat * keep res=256").unwrap();
    assert!(text.contains("2 parts on 2 pictures (2x256)"), "{text}");
    // A sharp label stays as sharp as it was.
    let code = "box body 1 1 2 .02 2 @0,0,1;box tag .2 .01 .1 @0,-.51,1;\
        print tag from=front res=1024 <svg viewBox='0 0 200 100'><text x='100' y='60' font-size='40' text-anchor='middle'>OPEN</text></svg>";
    let (s, _) = build(code);
    let (s, text) = run(&s, "coat * keep wear=.3").unwrap();
    assert!(
        text.contains("pictures (") && text.contains("1x1024"),
        "{text}"
    );
    let side = |id: &str| s.selected(id).unwrap()[0].1.mat.texture.clone().unwrap();
    assert_eq!(side("tag").width, 1024);
    assert!(!std::sync::Arc::ptr_eq(&side("tag"), &side("body")));
}

#[test]
fn a_large_model_gets_as_many_pictures_as_it_needs() {
    let boxes: String = (0..24)
        .map(|i| {
            format!(
                "box p{i} .9 .9 .9 .01 1 @{},0,{};",
                i % 6,
                0.45 + (i / 6) as f32
            )
        })
        .collect();
    let (_, text) = build(&(boxes + "coat * keep"));
    let count = text
        .split(" on ")
        .nth(1)
        .unwrap()
        .split(' ')
        .next()
        .unwrap();
    assert!(count.parse::<usize>().unwrap() > 1, "{text}");
}

#[test]
fn paint_comes_off_at_the_edges() {
    let (s, _) = build(
        "mat red C02018 0 .5;box a 1 1 1 .01 2 @0,0,.5 :red;coat a keep under=steel wear=.6 chips=.4 res=1024",
    );
    let edge = |p: glam::Vec3| {
        let far = [p.x.abs(), p.y.abs(), (p.z - 0.5).abs()].map(|v| f32::from(v > 0.485));
        far.iter().sum::<f32>() > 1.
    };
    let red = |c: [f32; 3]| c[0] - c[1];
    let rim = mean(&s, "a", |p, _| edge(p));
    let side = mean(&s, "a", |p, _| {
        p.x.abs().min(p.y.abs()) < 0.3 && (p.z - 0.5).abs() < 0.3
    });
    // The rim shows metal, the open field stays painted.
    assert!(red(rim) < 0.75 * red(side), "{rim:?} {side:?}");
    assert!(red(side) > 120., "{side:?}");
}

#[test]
fn a_formula_wears_like_a_coat() {
    let (s, text) = build(
        "box a 1 1 1 .01 2 @0,0,.5;shader a k=wear(.6) color=mix(#c02018,#8a8c90,k) metal=k res=512;shader a color=mix(color,#ffffff,scratches(.5)) rough=.4+.2*chips(.3)",
    );
    assert!(text.contains("metalness"), "{text}");
    assert!(s.selected("a").unwrap()[0].1.mat.maps.metallic.is_some());
}

#[test]
fn every_scale_has_its_own_color() {
    let spread = |vary: &str| {
        let (s, _) = build(&format!(
            "mat m 2E9C7E 0 .5;sphere a .5 40 24 :m;etch a scales size=.09 shade=0 res=512 {vary}"
        ));
        let part = &s.selected("a").unwrap()[0].1;
        let t = part.mat.texture.clone().unwrap();
        let green: Vec<f32> = t
            .rgb
            .as_chunks::<3>()
            .0
            .iter()
            .map(|c| f32::from(c[1]))
            .collect();
        let green: Vec<f32> = green.into_iter().filter(|g| *g > 20.).collect();
        let mean = green.iter().sum::<f32>() / green.len() as f32;
        (green.iter().map(|g| (g - mean).powi(2)).sum::<f32>() / green.len() as f32).sqrt()
    };
    let (none, usual) = (spread("vary=0"), spread(""));
    assert!(usual > none + 5., "{none} {usual}");
}

#[test]
fn facets_shade_flat_faces_one_by_one() {
    let (s, text) = build(
        "style lowpoly;mat g 6BAA45 0 .9;mat w 80C0FF 0 .1;finish w transmission=1;sphere a .5 8 5 :g;box b 1 1 1 @2,0,0 :g;box c 1 1 1 @4,0,0 :w;shade a 0;facets *",
    );
    assert!(
        text.contains("on 2 parts") && text.contains("1 with a texture, glass"),
        "{text}"
    );
    let shades = |id: &str| {
        let d = s.selected(id).unwrap().remove(0).1;
        let side = d.mat.texture.as_ref().map_or(1., |t| t.width as f32);
        let list: std::collections::BTreeSet<[i32; 2]> = d
            .mesh
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| {
                let mid = t.iter().fold([0f32; 2], |a, &i| {
                    let uv = d.mesh.uvs[i as usize];
                    [a[0] + uv[0] / 3., a[1] + uv[1] / 3.]
                });
                mid.map(|v| (v * side / 4.) as i32)
            })
            .collect();
        list.len()
    };
    // Both halves of a box side look the same.
    assert!(shades("a") > 8 && (2..=6).contains(&shades("b")));
    // The recipe itself asks for them, so the check does not complain.
    let (_, check) = run(&s, "stylecheck;mistakes").unwrap();
    assert!(
        !check.contains("texture or surface map") && !check.contains("stretched"),
        "{check}"
    );
}

#[test]
fn a_formula_paints_color_gloss_and_relief() {
    let base = "box a .6 .4 .4 .02 2 @0,0,.3;mat blue 2040C0 0 .3;paint a blue";
    let (s, text) = build(&format!(
        "{base};shader a half=step(0,o.x) color=mix(#ff0000,#00ff00,half) rough=mix(.2,.9,half) metal=half height=.004*sin(p.z*60) res=256"
    ));
    assert!(
        text.contains("height -") && text.contains("4.00..3.99") || text.contains("..4."),
        "{text}"
    );
    let left = mean(&s, "a", |p, _| p.x < -0.05);
    let right = mean(&s, "a", |p, _| p.x > 0.05);
    assert!(left[0] > 240. && left[1] < 15., "{left:?}");
    assert!(right[1] > 240. && right[0] < 15., "{right:?}");
    let d = &s.selected("a").unwrap()[0].1;
    assert!(d.mat.maps.normal.is_some() && d.mat.maps.metallic.is_some());
    // Only the masked part changes, the rest keeps what it had.
    let (s, _) = run(&s, "shader a color=#ffffff mask=step(.4,p.z)").unwrap();
    assert!(mean(&s, "a", |p, _| p.z > 0.42)[2] > 240.);
    assert!(mean(&s, "a", |p, _| p.z < 0.38 && p.x < -0.05)[2] < 15.);
    // Written over several lines, with types and functions, as in GLSL.
    let (s, _) = build(&format!(
        "{base}\nshader a\n  float ring(vec3 v, float r) = abs(length(v.xz) - r);\n  float k = smoothstep(.02, .01, ring(o, .12));\n  color = mix(vec3(0.), vec3(1.), k)\ncoat a keep"
    ));
    assert!(
        mean(&s, "a", |p, n| n.y < -0.9
            && (glam::vec2(p.x, p.z - 0.3).length() - 0.12).abs() < 0.005)[0]
            > 180.
    );
}

#[test]
fn formulas_and_drawings_survive_saving() {
    use joltcad::session::{Request, Session};
    let dir = Dir(std::env::temp_dir().join(format!("jolt coat {}", std::process::id())));
    std::fs::create_dir(&dir.0).unwrap();
    let file = dir.0.join("a.forge");
    let code = "box a 1 .1 .5 @0,0,.5
shader a
  float k = fbm(p * 9);  // clouds
  color = mix(#203040, #a0b0c0, k * .5 + .5)
print a size=.4 at=0,-.05,.5 <svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 100 50\">
  <text style=\"font-size:20px;fill:#fff\" x=\"50\" y=\"30\" text-anchor=\"middle\">A &amp; B</text>
</svg>
move a 0 0 1";
    let mut session = Session::open(&file).unwrap();
    session
        .apply(Request {
            code,
            ..Default::default()
        })
        .unwrap();
    let rev = session.revision().to_owned();
    let look = |s: &Session| {
        let d = s.scene().selected("a").unwrap()[0].1.clone();
        (
            d.mat.texture.clone().unwrap().rgb.to_vec(),
            d.matrix.w_axis.z,
        )
    };
    let before = look(&session);
    assert_eq!(before.1, 1.5);
    drop(session);
    let again = Session::open(&file).unwrap();
    assert_eq!(again.revision(), rev);
    assert!(look(&again) == before);
}

#[test]
fn a_formula_says_what_is_wrong() {
    let base = "box a .4 .4 .4";
    for (code, says) in [
        ("shader a k=fbm(p*4)", "color="),
        ("shader a color=mix(#fff,#000)", "mix"),
        ("shader a color=#fff*wobble(p)", "wobble"),
        ("shader a color=#fff*on(b)", "on(b)"),
        ("shader a color=vec3(line)", "path="),
        ("shader a color=mix(p.xy,p,.5)", "vec"),
        ("style voxel;shader a color=#fff", "flat colors"),
        ("print a", "svg"),
        ("print a missing.svg", "missing.svg"),
        (
            "print a <svg viewBox='0 0 9 9'><rect width='9'</svg>",
            "never closed",
        ),
        (
            "print a at=5,0,0 size=.1 <svg viewBox='0 0 9 9'><rect width='9' height='9'/></svg>",
            "beside",
        ),
    ] {
        let e = run(&Scene::default(), &format!("{base};{code}"))
            .err()
            .unwrap_or_else(|| panic!("{code} passed"));
        assert!(e.contains(says), "{code}: {e}");
    }
}

#[test]
fn a_drawing_lands_on_its_side_and_stays_upright() {
    let art = "<svg viewBox='0 0 100 50'><rect width='100' height='50' fill='#fff'/><rect width='50' height='25' fill='#f00'/><rect x='50' y='25' width='50' height='25' fill='#00f'/></svg>";
    let (s, text) = build(&format!(
        "box a 1 .2 .5 @0,0,.5;print a from=front,back {art}"
    ));
    assert!(
        !text.contains("stretched") && !text.contains("cut at"),
        "{text}"
    );
    for y in [-1f32, 1.] {
        // The upper left corner as seen from outside.
        let at = |right: bool, top: bool| {
            mean(&s, "a", |p, n| {
                n.y * y > 0.9
                    && (p.x * -y > 0.02) == right
                    && (p.x.abs() > 0.02)
                    && (p.z > 0.52) == top
                    && (p.z - 0.5).abs() > 0.02
            })
        };
        let red = at(false, true);
        assert!(red[0] > 200. && red[2] < 60., "{y} {red:?}");
        let blue = at(true, false);
        assert!(blue[2] > 200. && blue[0] < 60., "{y} {blue:?}");
    }
    // The ends of the box are untouched and see-through places too.
    let (s, _) = build(
        "mat green 00C000 0 .5;box a 1 .2 .5 @0,0,.5 :green;print a from=front glow=3 <svg viewBox='0 0 100 50'><circle cx='50' cy='25' r='10' fill='#f00'/></svg>",
    );
    let far = mean(&s, "a", |p, n| n.y < -0.9 && p.x > 0.3);
    assert!(far[1] > 150. && far[0] < 40., "{far:?}");
    assert!(
        s.selected("a").unwrap()[0]
            .1
            .mat
            .finish
            .as_ref()
            .unwrap()
            .emitter
            .is_some()
    );
}

#[test]
fn text_that_does_not_fit_is_named() {
    let (_, text) = build(
        "box a 1 .1 .5 @0,0,.5;print a <svg viewBox='0 0 100 50'><text x='50' y='30' font-size='30' text-anchor='middle'>FAR TOO LONG</text></svg>",
    );
    assert!(text.contains("cut at the border: 'FAR TOO LONG'"), "{text}");
    let (s, text) = build(
        "box a 1 .1 .5 @0,0,.5;print a <svg viewBox='0 0 100 50'><style>.big{font-size:20px;fill:#ffffff}</style><rect width='100' height='50'/><text class='big' x='50' y='30' text-anchor='middle' textLength='80'>A &amp; B</text><text x='5' y='45' font-family='pixel' font-size='8' fill='#ff0'>SCORE 10</text></svg>",
    );
    assert!(!text.contains("cut at"), "{text}");
    assert!(
        mean(&s, "a", |p, n| n.y < -0.9
            && p.z > 0.45
            && p.z < 0.6
            && p.x.abs() < 0.4)[0]
            > 20.
    );
}

#[test]
fn a_shared_picture_keeps_the_other_parts() {
    let (s, _) = build(
        "mat r C01010 0 .5;mat g 10A010 0 .5;box a .4 .4 .4 :r;box b .4 .4 .4 @1,0,0 :g;coat * keep res=512;shader a color=#0000ff",
    );
    assert!(mean(&s, "a", |_, _| true)[2] > 240.);
    let b = mean(&s, "b", |_, _| true);
    assert!(b[1] > b[0] * 1.5 && b[1] > b[2] * 1.5, "{b:?}");
}

/// The mean light of a print that glows, over places on the front.
fn light(s: &Scene, hit: impl Fn(glam::Vec3) -> bool) -> f32 {
    let lamp = |m: &joltcad::Material| m.finish.as_ref().unwrap().emitter.clone().unwrap();
    sample(s, "a", lamp, |p, n| n.y < -0.9 && hit(p))[2]
}

#[test]
fn light_out_of_a_carving_wells_up_in_dark_cracks() {
    // Dark grooves every 5 cm in a pale wall, one glowing line across them.
    let wall = "mat pale 9A8A78 0 .8;box a 1 .2 .5 @0,0,.5 :pale;shader a g=step(fract(p.x*20),.3) color=mix(#9a8a78,#1c1712,g) res=512;";
    let line = "from=front glow=4 halo=1 <svg viewBox='0 0 100 50'><path d='M10 25H90' stroke='#40ff90' stroke-width='5'/></svg>";
    let part = |s: &Scene| {
        let groove = |p: glam::Vec3| (p.x * 20.).rem_euclid(1.) < 0.3;
        let near = |p: glam::Vec3| p.x.abs() < 0.3 && (0.05..0.09).contains(&(p.z - 0.5).abs());
        [true, false].map(|dark| light(s, |p| near(p) && groove(p) == dark))
    };
    let (s, _) = build(&format!("{wall}print a relief=-.01 {line}"));
    let [cut, flat] = part(&s);
    assert!(cut > flat * 1.35, "{cut} {flat}");
    let (s, _) = build(&format!("{wall}print a {line}"));
    let [cut, flat] = part(&s);
    assert!(
        (cut - flat).abs() < 0.25 * flat,
        "a sign lights all alike: {cut} {flat}"
    );
}

#[test]
fn glowing_lines_light_the_wall_around_them() {
    let line = "<svg viewBox='0 0 100 100'><path d='M50 10V90' stroke='#5ce9ff' stroke-width='4' fill='none'/></svg>";
    let base = "box a 1 .1 1 @0,0,.5;";
    let beside = |p: glam::Vec3| (0.03..0.05).contains(&p.x.abs()) && (0.3..0.7).contains(&p.z);
    let far = |p: glam::Vec3| p.x.abs() > 0.3;
    let (s, _) = build(&format!("{base}print a glow=5 {line}"));
    assert!(light(&s, beside) > 8.);
    assert!(light(&s, far) < 2.);
    let (s, _) = build(&format!("{base}print a glow=5 halo=0 {line}"));
    assert!(light(&s, beside) < 2.);
}

#[test]
fn a_drawing_beside_the_part_or_under_another_is_named() {
    let art = "<svg viewBox='0 0 100 100'><rect width='100' height='100' fill='#c02020'/></svg>";
    let (_, text) = build(&format!(
        "box a 1 .1 1 @0,0,.5;print a from=front at=.3,-.05,.5 size=1,1 {art}"
    ));
    assert!(text.contains("falls beside the part"), "{text}");
    let (_, text) = build(&format!(
        "box a 1 .1 1 @0,0,.5;box seat 1 .1 .3 @0,-.1,.15;print a from=front {art}"
    ));
    assert!(text.contains("lies under seat"), "{text}");
    let (_, text) = build(&format!("box a 1 .1 1 @0,0,.5;print a from=front {art}"));
    assert!(
        !text.contains("lies under") && !text.contains("beside"),
        "{text}"
    );
}

#[test]
fn paint_goes_at_the_edges_first() {
    for radius in [0.003, 0.02] {
        let (s, _) = build(&format!(
            "style realistic;box a 1.2 .5 .6 {radius} 3 @0,0,.3;coat a worn-paint tint=2F6B52 rust=0 drips=0 grime=0 dust=0"
        ));
        let green = |c: [f32; 3]| c[1] - c[0];
        let edge = mean(&s, "a", |p, _| p.y < -0.243 && p.z > 0.593);
        let face = mean(&s, "a", |p, n| {
            n.y < -0.99 && (0.12..0.48).contains(&p.z) && p.x.abs() < 0.5
        });
        assert!(
            green(face) > 1.3 * green(edge),
            "{radius} {edge:?} {face:?}"
        );
    }
}

#[test]
fn rows_of_like_parts_vary_and_moss_takes_a_color() {
    let row = "style semi;mat r 9A4A32 0 .8;box t .3 .1 .4 .01 2 :r;array t 8 .35 0 0;";
    let spread = |more: &str| {
        let (s, _) = build(&format!("{row}coat t* keep wear=0 grime=0 fade=0 {more}"));
        let red: Vec<f32> = (1..8)
            .map(|i| mean(&s, &format!("t.{i}"), |_, n| n.y < -0.9)[0])
            .collect();
        red.iter().copied().fold(0f32, f32::max) - red.iter().copied().fold(255f32, f32::min)
    };
    assert!(spread("") > 12.);
    assert!(spread("vary=0") < 8.);
    let (s, _) = build(
        "style semi;mat r 9A9C98 0 .8;box t 1 1 .2 .01 2 :r;coat t keep moss=1:2040E0 grime=0 wear=0",
    );
    let top = mean(&s, "t", |_, n| n.z > 0.9);
    assert!(top[2] > top[0] + 30., "{top:?}");
}

#[test]
fn painted_ground_keeps_its_open_edges() {
    let (_, text) = build(
        "style semi;terrain ground plain size=3 height=.05 detail=20 edge=natural base=.12;coat g* keep wear=.2;require",
    );
    assert!(text.contains("flagged=0"), "{text}");
}

#[test]
fn a_coat_works_grain_into_kit_parts() {
    let kit = "style realistic;detail r shingles at=0,0,1 face=front w=2 h=1 free=1";
    let (s, _) = build(kit);
    let (_, d) = &s.selected("r.main").unwrap()[0];
    let flat = d.mat.color;
    assert!(d.mat.texture.is_none());
    let (s, text) = build(&format!("{kit};coat * keep wear=0 grime=0 fade=0;require"));
    assert!(text.contains("flagged=0"), "{text}");
    let (_, d) = &s.selected("r.main").unwrap()[0];
    let t = d.mat.texture.as_ref().unwrap();
    let mut reds: Vec<u8> = d
        .mesh
        .uvs
        .iter()
        .map(|uv| {
            let at = |v: f32, n: u32| ((v * n as f32) as usize).min(n as usize - 1);
            t.rgb[(at(uv[1], t.height) * t.width as usize + at(uv[0], t.width)) * 3]
        })
        .collect();
    reds.sort_unstable();
    let (low, high) = (reds[reds.len() / 10], reds[reds.len() * 9 / 10]);
    assert!(high - low > 12, "{low}..{high}");
    assert!(d.mat.maps.normal.is_some());
    let mean = reds.iter().map(|&v| f32::from(v)).sum::<f32>() / reds.len() as f32;
    let was = 255. * (1.055 * flat[0].powf(1. / 2.4) - 0.055);
    assert!((mean - was).abs() < 35., "{mean} {was}");
}

/// Paint more than the budget holds. The largest pictures shrink, nothing
/// fails, and the document opens again the same way.
#[test]
fn a_full_budget_shrinks_pictures() {
    let dir = std::env::temp_dir().join(format!("jolt budget {}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let doc = dir.join("scene.forge");
    let run = |code: &str| {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_joltcad"))
            .args(["run", doc.to_str().unwrap(), code])
            .env("JOLTCAD_TEXTURE_MIB", "14")
            .output()
            .unwrap();
        let text = [out.stdout, out.stderr].map(|b| String::from_utf8_lossy(&b).into_owned());
        (out.status.success(), text.concat())
    };
    let mut told = String::new();
    for k in 0..4 {
        let (ok, text) = run(&format!(
            "box p{k} 1 1 1 @{k}.5,0,.5;coat p{k} keep wear=.5 grime=.5 res=1024"
        ));
        assert!(ok, "{text}");
        told += &text;
    }
    assert!(told.contains("half the size now"), "{told}");
    let (ok, text) = run("dress p0 oak");
    assert!(ok, "{text}");
    let (ok, text) = run("list");
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(ok && text.contains("p3"), "{text}");
}

#[test]
fn varnish_shines_and_low_poly_takes_painted_stone() {
    let mat = |code: &str| build(code).0.selected("a").unwrap()[0].1.mat.clone();
    let m = mat("box a .4 .3 .4 .02 2;coat a enamel tint=101014 res=128");
    assert!(m.finish.expect("no clear coat").coat > 0.9);
    let m = mat("style lowpoly;box a .4 .3 .4;coat a mossy-stone res=128");
    assert!(m.texture.is_some());
}

#[test]
fn a_place_can_be_left_out_and_cards_keep_their_gaps() {
    let ball = "sphere a .5 32 24;coat a cloth tint=808080 res=256;";
    let (s, _) = build(&format!(
        "{ball}etch a studs size=.05 tint=FF0000 off=0,-.5,0,.4 res=256"
    ));
    let red = |front: f32| {
        let c = mean(&s, "a", |p, _| p.y * front > 0.44);
        c[0] - c[1]
    };
    assert!(red(-1.) < 6. && red(1.) > 12., "{} {}", red(-1.), red(1.));
    let (s, _) = build("sphere a .5 32 24;fur a hair length=.05 tris=400 res=128");
    for paint in ["shader hair color=#ff0000", "coat hair leather"] {
        let e = run(&s, paint).err().unwrap();
        assert!(e.contains("tint=RRGGBB"), "{e}");
    }
    // Small parts get the picture they need.
    let (_, told) = build(
        "for i in 0..40 { cylinder c.{i} .03 .3 24 @{i%8*.1},{i//8*.1},0 };shader c.* res=64 color=#884422",
    );
    assert!(told.contains("on one"), "{told}");
}

#[test]
fn a_drawing_can_look_made_by_hand() {
    let art = "<svg viewBox='0 0 100 100'><rect width='100' height='100' fill='#e8d8b0'/>\
        <path d='M10 50 L90 50' stroke='#201008' stroke-width='3'/><circle cx='50' cy='30' r='14' fill='#a03020'/></svg>";
    let shown = |more: &str| {
        let (s, _) = build(&format!(
            "box a 1 .1 1;print a from=front res=256 {more} {art}"
        ));
        s.selected("a").unwrap()[0].1.mat.clone()
    };
    let (plain, ink, oil) = (shown(""), shown("ink=.8"), shown("oil=.8"));
    let rgb = |m: &joltcad::Material| m.texture.clone().unwrap().rgb.clone();
    let far = |a: &[u8], b: &[u8]| {
        a.iter()
            .zip(b)
            .map(|(a, b)| f64::from(a.abs_diff(*b)))
            .sum::<f64>()
            / a.len() as f64
    };
    for m in [&ink, &oil] {
        let d = far(&rgb(&plain), &rgb(m));
        // Redrawn, yet still the same picture.
        assert!(d > 0.3 && d < 30., "{d}");
    }
    assert_eq!(rgb(&ink), rgb(&shown("ink=.8")));
    // Strokes stand on the canvas.
    assert!(plain.maps.normal.is_none() && oil.maps.normal.is_some());
}

#[test]
fn ornament_is_drawn_from_one_word() {
    for mark in [
        "<scroll x='5' y='30' width='90' height='40' fill='#000'/>",
        "<key x='5' y='30' width='90' height='40' fill='#000'/>",
        "<rosette cx='50' cy='50' r='40' fill='#000'/>",
        "<compass cx='50' cy='50' r='40' fill='#000' light='#fff'/>",
    ] {
        let (s, _) = build(&format!(
            "mat white FFFFFF 0 .8;box a 1 .1 1 :white;print a from=front res=256 <svg viewBox='0 0 100 100'>{mark}</svg>"
        ));
        let front = mean(&s, "a", |_, n| n.y < -0.9);
        let back = mean(&s, "a", |_, n| n.y > 0.9);
        assert!(back[0] > 240., "{mark} on the back: {back:?}");
        assert!(front[0] < 235. && front[0] > 60., "{mark}: {front:?}");
    }
}

#[test]
fn ragged_outlines_wander_and_still_meet() {
    let art = |inside: &str| {
        let (s, _) = build(&format!(
            "mat white FFFFFF 0 .8;box a 1 .1 1 :white;print a from=front res=256 <svg viewBox='0 0 100 100'>{inside}</svg>"
        ));
        let m = &s.selected("a").unwrap()[0].1.mat;
        (m.texture.clone().unwrap(), mean(&s, "a", |_, n| n.y < -0.9))
    };
    let two = "<rect x='20' y='20' width='30' height='60' fill='#f00'/>\
               <polygon points='50,20 80,20 80,80 50,80' fill='#f00'/>";
    let (plain, a) = art(two);
    let (torn, b) = art(&format!("<g ragged='4'>{two}</g>"));
    assert_ne!(plain.rgb, torn.rgb);
    assert!(
        (a[1] - b[1]).abs() < 14.,
        "about as much paint: {a:?} {b:?}"
    );
    // Nothing shows between two shapes with a common border.
    let (_, seam) = art(&format!(
        "<rect width='100' height='100' fill='#f00'/><g ragged='4'>{two}</g>"
    ));
    let (_, whole) = art("<rect width='100' height='100' fill='#f00'/>");
    assert!((seam[1] - whole[1]).abs() < 1., "{seam:?} {whole:?}");
}

#[test]
fn grain_runs_along_a_part() {
    // Lines across the grain show as the part's own length.
    let (s, _) = build(
        "box a 2 .2 .2;box b .2 .2 2 @0,1,0;shader a,b color=mix(vec3(0),vec3(1),step(0,grain.z)) res=256",
    );
    let one = mean(&s, "a", |p, n| p.x > 0.1 && n.x.abs() < 0.5);
    let two = mean(&s, "a", |p, n| p.x < -0.1 && n.x.abs() < 0.5);
    assert!((one[0] - two[0]).abs() > 200., "{one:?} {two:?}");
    let up = mean(&s, "b", |p, n| p.z > 0.1 && n.z.abs() < 0.5);
    let low = mean(&s, "b", |p, n| p.z < -0.1 && n.z.abs() < 0.5);
    assert!((up[0] - low[0]).abs() > 200., "{up:?} {low:?}");
}

/// Bevels, cuts and new shapes on a finished part keep its place in the
/// picture it shares, or all of the picture would lie on every face.
#[test]
fn paint_stays_on_a_part_that_is_cut_and_reshaped() {
    let base = "style semi;mat red C02018;mat blue 2030C0;box a 1 1 1 :red;box b .5 .5 .5 @1.5,0,0 :blue;coat a,b keep wear=0 grime=0 res=512";
    let color = |s: &Scene| mean(s, "b", |_, _| true);
    let was = color(&build(base).0);
    for edit in [
        "bevel b .05 2",
        "box t .2 .2 2 @1.5,0,0;boolean b difference t",
        "reshape b cylinder .25 .6 24",
    ] {
        let now = color(&build(&format!("{base};{edit};require 99999")).0);
        let off = (0..3).map(|k| (now[k] - was[k]).abs()).fold(0., f32::max);
        assert!(off < 14., "{edit}: {was:?} {now:?}");
    }
}

/// Boards lie level or upright on every side of a part, never slanted.
#[test]
fn planks_run_square_to_a_part() {
    let (s, _) = build("style semi;box a .8 .8 .8 @1.2,0,0;coat a planks res=512 wear=0 grime=0");
    let d = s.selected("a").unwrap().remove(0).1;
    let picture = d.mat.texture.clone().unwrap();
    let front: Vec<_> = (d.mesh.indices.as_chunks::<3>().0.iter())
        .map(|t| t.map(|i| (d.mesh.positions[i as usize], d.mesh.uvs[i as usize])))
        .filter(|t| t.iter().all(|(p, _)| p[1] < -0.39))
        .collect();
    let at = |x: f32, z: f32| {
        let here = glam::vec2(x, z);
        front.iter().find_map(|t| {
            let [a, b, c] = t.map(|(p, _)| glam::vec2(p[0], p[2]));
            let area = (b - a).perp_dot(c - a);
            let v = (here - a).perp_dot(c - a) / area;
            let w = (b - a).perp_dot(here - a) / area;
            let [i, j, k] = t.map(|(_, uv)| glam::Vec2::from(uv));
            let uv = i + (j - i) * v + (k - i) * w;
            let (x, y) = (uv.x * picture.width as f32, uv.y * picture.height as f32);
            let at = (y as usize * picture.width as usize + x as usize) * 3;
            (v >= 0. && w >= 0. && v + w <= 1.).then(|| f32::from(picture.rgb[at]))
        })
    };
    let row = |z: f32| {
        let all = (0..60).filter_map(|k| at(-0.38 + 0.76 * k as f32 / 59., z));
        all.sum::<f32>() / 60.
    };
    let rows: Vec<_> = (0..250)
        .map(|k| row(-0.38 + 0.76 * k as f32 / 249.))
        .collect();
    let (lo, hi) = rows
        .iter()
        .fold((f32::MAX, 0f32), |a, v| (a.0.min(*v), a.1.max(*v)));
    // The joints between level boards make some rows much darker.
    assert!(hi - lo > 45., "{rows:?}");
}

#[test]
fn a_painted_leaf_passes_the_checks() {
    build("leaf a .16 .1 .02 .03 4;dress a foliage tint=E0A020 tip=C8641A;require 9999");
}

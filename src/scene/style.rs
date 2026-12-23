//! One word routes a whole job. A style picks the modeling order, detail
//! budget, surface treatment, picture defaults and the checks that catch the
//! usual misses for that look.
use super::*;
use serde_json::json;
use std::collections::{BTreeMap, HashSet};

pub(super) const HELP: &str =
    "style realistic|semi|cartoon|lowpoly|voxel|pixel|psx | off (or say it: photoreal, anime, minecraft, ps1...)
stylecheck [S]";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Style {
    Realistic,
    Semi,
    Cartoon,
    LowPoly,
    Voxel,
    Pixel,
    Psx,
}
use Style::*;
struct Facts {
    name: &'static str,
    /// Everyday words, matched after removing spaces, dashes and case.
    words: &'static str,
    /// Triangles for one hero prop, one character and a whole scene.
    triangles: [usize; 3],
    guide: &'static str,
}
const ALL: [Style; 7] = [Realistic, Semi, Cartoon, LowPoly, Voxel, Pixel, Psx];

impl Style {
    fn facts(self) -> Facts {
        match self {
            Realistic => Facts {
                name: "realistic",
                words: "real photoreal photorealistic hyperreal hyperrealistic lifelike cinematic product archviz",
                triangles: [60_000, 80_000, 1_500_000],
                guide: "Real dimensions in metres. 1 Block 5-9 masses, preview=quick. 2 Add what the real thing has: panel gaps, fasteners, seams, supports, thickness. Round every edge: bevel ID .002-.02 3 (box takes a radius). 3 Texture everything in one line each: dress S oak|brick|steel|leather... wear=.35 (dress recipes). Glass: finish M transmission=1 thickness=.004. 4 Break repeats: 1-3 degree turns, uneven gaps, one leaning or missing part. 5 stylecheck and run its fixes. 6 preview=photo, then photo auto NEW.png quality=final fstop=2.8. sky=day for outdoors. Contact with the ground and a scale reference sell realism.",
            },
            Semi => Facts {
                name: "semi",
                words: "semirealistic stylizedrealism stylized stylised stylizedpbr handpainted painterly fortnite overwatch sims adventure",
                triangles: [15_000, 25_000, 500_000],
                guide: "Real structure, pushed shapes. 1 Exaggerate one proportion 15-30% and taper straight parts. 2 Chunky bevels: bevel ID .02-.06 3. Few medium details grouped in clusters, large calm areas between. 3 dress S recipe tint=RRGGBB (this style already paints broader and richer). Shift shadows cool and lights warm through tint. 4 stylecheck. 5 preview=photo.",
            },
            Cartoon => Facts {
                name: "cartoon",
                words: "cartoonish cartoony toon anime pixar disney cute chibi kawaii kids casual bubbly simulator",
                triangles: [8_000, 15_000, 250_000],
                guide: "Silhouette first, check preview=model at small size. 1 Two or three big soft masses. Oversize the feature that tells the story (head, hands, wheels). No straight parallel sides: taper, bulge, lean. 2 Fat round edges: box radius 15-30% of the thin side, capsules and spheres joined with overlap. 3 At most 6 flat saturated colors: mat NAME RRGGBB 0 .55, one dark accent, one near-white. No grime, no small text. 4 Faces: big eyes low on the head, wide apart, white highlight. 5 stylecheck then preview=photo.",
            },
            LowPoly => Facts {
                name: "lowpoly",
                words: "poly flat flatshaded faceted lowpolygon polygonal minimalist papercraft",
                triangles: [800, 1_500, 60_000],
                guide: "Facets are the detail. 1 Build from cylinders and cones with 5-8 sides, spheres 8 5, tapers and boxes. No bevels. 2 shade S 0 on every part for flat faces. 3 One flat color per part, 5-8 related hues, darker toward the ground: mat NAME RRGGBB 0 .9. No textures. 4 Vary: turn and scale copies, 3 tree or rock shapes are enough. link copies. 5 stylecheck then preview=photo.",
            },
            Voxel => Facts {
                name: "voxel",
                words: "voxels blocky block blocks minecraft lego studs cubes cubic magicavoxel crossyroad",
                triangles: [3_000, 3_000, 250_000],
                guide: "One grid for everything. 1 Pick the unit (1 m blocks, or .1 for props) and keep every size and position a multiple of it. 2 box parts only: no radius, no rotation except 90 degree turns. Merge runs into one long box instead of many cubes. 3 Flat color per box, 2-3 shades per material placed by hand, or dress S recipe texels=16 for block textures. 4 array and pattern for repeats. 5 stylecheck then preview=photo.",
            },
            Pixel => Facts {
                name: "pixel",
                words: "pixelated pixelart pixels 8bit 16bit 3dpixel hd2d octopath terraria stardew",
                triangles: [1_200, 1_500, 80_000],
                guide: "Same texel size everywhere. 1 Simple boxes, tapers and cards. Few sides, hard edges. 2 dress S recipe tint=RRGGBB texels=16 for rooms and terrain, 32-64 for hand props. Colors come from a 16 step ramp. 3 Sprites and signs: paint a tiny PNG and enlarge whole pixels. 4 A tight palette: about 24 colors in the scene. 5 stylecheck. photo renders at low resolution and enlarges whole pixels.",
            },
            Psx => Facts {
                name: "psx",
                words: "ps1 playstation playstation1 retro3d n64 dreamcast 90s silenthill residentevil analoghorror lofi retro",
                triangles: [300, 700, 6_000],
                guide: "Spend triangles on the outline only. 1 Boxes, tapers and 5-8 sided cylinders. No bevels, no modeled bolts or trim: textures carry detail. Characters 400-700 triangles from separate limbs. 2 dress S recipe texels=48 wear=.6 gives 16 color dithered tiles. Dark, desaturated, brown-green-grey tints. 3 No metal, glass, coat or normal maps. Fake light with darker tints near floors and corners. 4 Small rooms, short sight lines, one warm lamp: lighting studio 21. 5 stylecheck. photo renders 320x240 with 15 bit dithering.",
            },
        }
    }
    pub(crate) fn name(self) -> &'static str {
        self.facts().name
    }
    /// Accept how people talk: "PS1-style", "low poly", "Cartoonish".
    pub(super) fn parse(raw: &str) -> Option<Self> {
        let clean: String = raw
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .map(|c| c.to_ascii_lowercase())
            .collect();
        let clean = clean.strip_suffix("style").unwrap_or(&clean);
        ALL.into_iter().find(|s| {
            let f = s.facts();
            f.name == clean || f.words.split(' ').any(|w| w == clean)
        })
    }
    pub(super) fn surface(self) -> dress::Finish {
        use dress::Finish::*;
        match self {
            Realistic => Full,
            Semi => Painted(0.6),
            Cartoon => Painted(0.25),
            LowPoly | Voxel => Flat,
            Pixel => Texels {
                per_metre: 16.,
                colors: 16,
                dither: false,
            },
            Psx => Texels {
                per_metre: 48.,
                colors: 16,
                dither: true,
            },
        }
    }
    pub(super) fn guide(self) -> String {
        let f = self.facts();
        let [prop, character, scene] = f.triangles;
        format!(
            "style={} budget: prop {prop}, character {character}, scene {scene} triangles.\n{}",
            f.name, f.guide
        )
    }
}

pub(super) fn query(s: &Scene, fields: &[&str]) -> Res<Option<String>> {
    Ok(match fields {
        ["style"] => Some(
            s.style
                .map_or_else(|| HELP.lines().next().unwrap().to_string(), Style::guide),
        ),
        ["stylecheck", rest @ ..] if rest.len() <= 1 => {
            Some(check(s, rest.first().copied().unwrap_or("*"))?)
        }
        _ => None,
    })
}
pub(super) fn edit(s: &mut Scene, fields: &[&str], _: &Path) -> Res<bool> {
    let ["style", words @ ..] = fields else {
        return Ok(false);
    };
    s.style = match words {
        ["off"] => None,
        _ => Some(Style::parse(&words.concat()).ok_or_else(|| {
            format!(
                "style is {}, or off",
                ALL.map(|s| s.facts().name).join(", ")
            )
        })?),
    };
    Ok(true)
}

/// Measurements shared by every style.
struct Part<'a> {
    id: &'a str,
    draw: Draw,
    area: f32,
    size: Vec3,
    /// Share of area that meets a neighbor at a hard convex angle.
    sharp: bool,
    flat: bool,
}
fn sheen_free(m: &Material) -> bool {
    m.texture.is_none() && !m.maps.active()
}
impl<'a> Part<'a> {
    fn new(id: &'a str, draw: Draw) -> Option<Self> {
        let (lo, hi) = draw.world_bounds()?;
        let count = draw.mesh.indices.len() / 3;
        let step = (count / 20_000).max(1);
        let mut area = 0.;
        let mut flat = 0usize;
        let mut sampled = 0usize;
        for i in (0..count).step_by(step) {
            let [a, b, c] = draw.tri_world(i);
            area += (b - a).cross(c - a).length() * 0.5 * step as f32;
            let n = [0, 1, 2]
                .map(|k| Vec3::from(draw.mesh.normals[draw.mesh.indices[3 * i + k] as usize]));
            flat += usize::from(n[0].dot(n[1]) > 0.9999 && n[0].dot(n[2]) > 0.9999);
            sampled += 1;
        }
        Some(Self {
            id,
            size: hi - lo,
            area,
            sharp: count <= 5_000 && hard_edges(&draw.mesh),
            flat: flat * 10 >= sampled * 9,
            draw,
        })
    }
}
/// Any convex edge near a right angle with no rounding faces on it.
fn hard_edges(m: &Mesh) -> bool {
    let mut edges: HashMap<[[u32; 3]; 2], Vec3> = HashMap::new();
    let at = |i: u32| Vec3::from(m.positions[i as usize]);
    let mut hard = 0f32;
    let mut all = 0f32;
    for f in m.indices.as_chunks::<3>().0 {
        let p = f.map(at);
        let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
        for k in 0..3 {
            let (a, b) = (p[k], p[(k + 1) % 3]);
            let mut key = [surface::key(a.into()), surface::key(b.into())];
            key.sort_unstable();
            match edges.get(&key) {
                None => {
                    edges.insert(key, n);
                }
                Some(o) => {
                    let length = a.distance(b);
                    all += length;
                    if o.dot(n) < 0.35 {
                        hard += length;
                    }
                }
            }
        }
    }
    hard > all * 0.25
}

/// Problems worth fixing now, worst first, each with a command that helps.
fn check(s: &Scene, selector: &str) -> Res<String> {
    let style = s
        .style
        .ok_or("set a style first. style realistic|semi|cartoon|lowpoly|voxel|pixel|psx")?;
    let items = s.selected(selector)?;
    let parts: Vec<Part> = items
        .iter()
        .filter_map(|(id, d)| Part::new(id, d.clone()))
        .collect();
    let area = parts.iter().map(|p| p.area).sum::<f32>().max(1e-9);
    let mut fixes: Vec<(f32, String)> = Vec::new();
    // Largest offenders by area, as names an edit can address.
    let mut flag = |weight: f32, why: &str, fix: &str, hit: &dyn Fn(&Part) -> bool| {
        let mut bad: Vec<_> = parts.iter().filter(|p| hit(p)).collect();
        if bad.is_empty() {
            return;
        }
        bad.sort_by(|a, b| b.area.total_cmp(&a.area));
        let share = bad.iter().map(|p| p.area).sum::<f32>() / area;
        let names: Vec<_> = bad.iter().take(4).map(|p| p.id).collect();
        let more = bad.len().saturating_sub(4);
        let more = if more > 0 {
            format!(" +{more}")
        } else {
            String::new()
        };
        fixes.push((
            weight * (0.25 + share),
            format!("{why}: {}{more}. {fix}", names.join(" ")),
        ));
    };
    let mat = |p: &Part| p.draw.mat.clone();
    let finish = |p: &Part| p.draw.mat.finish.clone();
    let clear = |p: &Part| finish(p).is_some_and(|f| f.transmission > 0.3);
    let glowing = |p: &Part| finish(p).is_some_and(|f| f.strength > 0.);
    let tris = |p: &Part| p.draw.mesh.indices.len() / 3;
    let [prop, _, scene] = style.facts().triangles;
    flag(
        0.8,
        &format!("over {prop} triangles"),
        "lod or decimate, or rebuild with fewer sides",
        &|p| tris(p) > prop,
    );
    let thin = |p: &Part| p.size.min_element() < 0.004;
    match style {
        Realistic | Semi => {
            flag(1., "flat untextured surface", "dress S recipe", &|p| {
                sheen_free(&p.draw.mat) && !clear(p) && !glowing(p) && p.area > area * 0.004
            });
            flag(
                0.8,
                "razor-sharp edges",
                "bevel ID radius 3, or rebuild the box with a radius",
                &|p| p.sharp && !thin(p) && p.size.max_element() > 0.03,
            );
            flag(
                0.5,
                "metalness between paint and metal",
                "use 0 or 1",
                &|p| {
                    p.draw.mat.maps.metallic.is_none()
                        && (0.15..0.85).contains(&p.draw.mat.metallic)
                },
            );
            flag(
                0.6,
                "color too pure or too dark for a real material",
                "keep each channel between 0A and F0",
                &|p| {
                    let c = Vec3::from(mat(p).color);
                    p.draw.mat.texture.is_none()
                        && !glowing(p)
                        && !clear(p)
                        && (c.max_element() < 0.003
                            || c.min_element() > 0.93
                            || c.max_element() > 0.6 && c.min_element() < 0.002)
                },
            );
        }
        Cartoon => {
            flag(
                1.,
                "hard edges",
                "give boxes a radius near 20% of the thin side, or bevel",
                &|p| p.sharp && !thin(p),
            );
            let whole = parts
                .iter()
                .map(|p| p.size.max_element())
                .fold(0., f32::max);
            flag(
                0.6,
                "detail too small to read",
                "enlarge it or delete it",
                &|p| p.size.max_element() < whole * 0.02,
            );
            flag(
                0.7,
                "metal or mirror finish",
                "mat NAME RRGGBB 0 .55",
                &|p| p.draw.mat.metallic > 0.5 || p.draw.mat.roughness < 0.15 && !clear(p),
            );
        }
        LowPoly => {
            flag(1., "smooth shading", "shade S 0", &|p| !p.flat);
            flag(
                0.8,
                "texture or surface map",
                "use a flat mat color",
                &|p| !sheen_free(&p.draw.mat),
            );
        }
        Voxel => {
            flag(
                1.,
                "not axis-aligned blocks",
                "rebuild from box with 90 degree turns",
                &|p| (0..tris(p)).any(|i| p.draw.face_normal(i).abs().max_element() < 0.999),
            );
            if let Some(unit) = grid(&parts) {
                flag(
                    0.9,
                    &format!("off the {unit} m grid"),
                    "snap sizes and positions to the unit",
                    &|p| !on_grid(p, unit),
                );
            }
        }
        Pixel | Psx => {
            flag(1., "no pixel texture", "dress S recipe", &|p| {
                p.draw.mat.texture.is_none() && !glowing(p) && p.area > area * 0.01
            });
            flag(
                0.9,
                "modern surface response",
                "pbr M - - -, metal 0, finish M off",
                &|p| {
                    p.draw.mat.maps.active()
                        || p.draw.mat.metallic > 0.
                        || finish(p).is_some_and(|f| f.coat > 0. || f.transmission > 0.)
                },
            );
            flag(
                0.8,
                "texture too detailed for this look",
                "dress S recipe texels=48, or shrink and enlarge the image by whole pixels",
                &|p| p.draw.mat.texture.as_ref().is_some_and(|t| fine_texture(t)),
            );
        }
    }
    if s.tris > scene {
        fixes.push((
            0.9,
            format!(
                "scene has {} triangles, budget {scene}. link copies and remove hidden parts",
                s.tris
            ),
        ));
    }
    let hues: HashSet<_> = parts
        .iter()
        .filter(|p| p.draw.mat.texture.is_none())
        .map(|p| {
            p.draw
                .mat
                .color
                .map(|c| crate::media::linear_to_srgb_u8(c) / 12)
        })
        .collect();
    let limit = match style {
        Cartoon => 8,
        LowPoly => 14,
        Voxel | Pixel | Psx => 24,
        _ => usize::MAX,
    };
    if hues.len() > limit {
        fixes.push((
            0.5,
            format!(
                "{} flat colors, aim for {limit} or fewer. Merge near matches",
                hues.len()
            ),
        ));
    }
    fixes.sort_by(|a, b| b.0.total_cmp(&a.0));
    let lost: f32 = fixes.iter().map(|f| f.0).sum();
    let fixes: Vec<_> = fixes.into_iter().map(|f| f.1).collect();
    Ok(json!({
        "style": style.name(),
        "match": (100. * (-0.7 * lost).exp()).round(),
        "fix": fixes,
        "next": if fixes.is_empty() { "preview=photo" } else { "apply the first fixes, then stylecheck" },
    })
    .to_string())
}
/// Whole blocks of equal texels mean the art was enlarged on purpose.
fn fine_texture(t: &Texture) -> bool {
    let (w, h) = (t.width as usize, t.height as usize);
    if w.max(h) <= 128 {
        return false;
    }
    let step = t.rgb.len() / (w * h);
    let equal = (0..h.min(64))
        .flat_map(|y| (0..w / 2).map(move |x| (y * h / h.min(64)) * w + 2 * x))
        .filter(|&i| t.rgb[i * step..][..step] == t.rgb[(i + 1) * step..][..step])
        .count();
    equal * 10 < h.min(64) * (w / 2) * 7
}
fn on_grid(p: &Part, unit: f32) -> bool {
    p.draw
        .world_bounds()
        .is_some_and(|(lo, hi)| [lo, hi].iter().all(|v| fits(*v, unit)))
}
fn fits(v: Vec3, unit: f32) -> bool {
    let q = v / unit;
    (q - q.round()).abs().max_element() < 0.02
}
/// The coarsest common unit that most parts already follow.
fn grid(parts: &[Part]) -> Option<f32> {
    let mut score = BTreeMap::new();
    for unit in [
        1., 0.5, 0.25, 0.2, 0.125, 0.1, 0.0625, 0.05, 0.025, 0.02, 0.01,
    ] {
        let good = parts.iter().filter(|p| on_grid(p, unit)).count();
        if good * 10 >= parts.len() * 7 {
            return Some(unit);
        }
        score.insert((unit * 1e4) as u32, good);
    }
    score
        .into_iter()
        .max_by_key(|&(_, n)| n)
        .map(|(u, _)| u as f32 / 1e4)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn run(code: &str) -> (Option<Scene>, String) {
        let (scene, _, text) = Scene::default().batch(code, Path::new(".")).unwrap();
        (scene, text)
    }
    #[test]
    fn everyday_words_find_a_style() {
        for (say, want) in [
            ("PS1-style", Psx),
            ("low poly", LowPoly),
            ("Cartoonish", Cartoon),
            ("semi-realistic", Semi),
            ("Hyper Realistic", Realistic),
            ("pixelated", Pixel),
            ("Minecraft", Voxel),
        ] {
            assert_eq!(Style::parse(say), Some(want), "{say}");
        }
        assert_eq!(Style::parse("sideways"), None);
        // A style word must not hide the help page of a command or topic.
        for topic in [
            "craft", "map", "mascot", "texture", "render", "studio", "game", "view",
        ] {
            assert_eq!(Style::parse(topic), None, "{topic}");
        }
        // No word may point at two styles.
        let mut seen = HashSet::new();
        for s in ALL {
            let f = s.facts();
            for w in f.words.split(' ').chain([f.name]) {
                assert!(seen.insert(w), "{w} is ambiguous");
            }
        }
    }
    #[test]
    fn choosing_a_style_returns_its_recipe() {
        let (scene, text) = run("style playstation 1;box a 1 1 1");
        assert!(text.contains("style=psx") && text.contains("dress"));
        assert_eq!(scene.unwrap().style, Some(Psx));
        assert!(
            Scene::default()
                .batch("style nonsense", Path::new("."))
                .is_err()
        );
        assert!(
            Scene::default()
                .batch("stylecheck", Path::new("."))
                .is_err()
        );
    }
    #[test]
    fn dressing_follows_the_style() {
        let mat = |style: &str| {
            let (s, _) = run(&format!("{style};box a 1 1 1;dress a brick size=64"));
            s.unwrap().draws()[0].1.mat.clone()
        };
        let real = mat("style realistic");
        assert!(real.maps.normal.is_some() && real.maps.roughness.is_some());
        assert!(mat("style lowpoly").texture.is_none());
        let psx = mat("style psx");
        assert!(!psx.maps.active() && !fine_texture(psx.texture.as_ref().unwrap()));
        let colors: HashSet<_> = psx
            .texture
            .as_ref()
            .unwrap()
            .rgb
            .as_chunks::<3>()
            .0
            .iter()
            .collect();
        assert!(colors.len() <= 16);
    }
    #[test]
    fn checks_name_the_miss_and_clear_after_the_fix() {
        let (_, bad) = run("style realistic;box a 1 1 1;stylecheck");
        assert!(
            bad.contains("untextured") && bad.contains("razor-sharp"),
            "{bad}"
        );
        let (_, good) = run("style realistic;box a 1 1 1 .02 3;dress a oak size=64;stylecheck");
        assert!(
            good.contains("\"fix\":[]") && good.contains("100"),
            "{good}"
        );
        let (_, voxel) = run(
            "style voxel;box a 1 1 1;box b 1 1 1 @2,0,0;box c 1 1 1 @4,0,0;box d 1 1 1 @6.13,0,0;stylecheck",
        );
        assert!(voxel.contains("grid: d"), "{voxel}");
    }
    #[test]
    fn metric_uvs_keep_one_scale_on_every_part() {
        let (s, _) = run("box a 2 1 .5;box b .2 .1 .3;dress * concrete size=64");
        for (id, d) in s.unwrap().draws() {
            for i in 0..d.mesh.indices.len() / 3 {
                let [a, b, c] = d.tri_world(i);
                let [p, q, r] = d.tri_uvs(i);
                let world = (b - a).cross(c - a).length();
                let map = (q - p).perp_dot(r - p);
                // V runs down, so an unmirrored chart has negative area.
                assert!((map * 4. / world + 1.).abs() < 1e-3, "{id} {map} {world}");
            }
        }
    }
}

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

/// What separates a finished asset from blocked shapes, for every style: who
/// needs it (nobody named is everybody) and the words.
const CRAFT: &[(&str, &str)] = &[
    (
        "",
        "1 Outline first: no plain boxes or cylinders as final masses. Use loft, lathe and extrude with smooth (one curve through a few points), limb, sheet and taper, and let parts lean, bulge or narrow the way the real thing does. Write round things with few sides, refine * rounds every ring, arch, wire and outline at the end. Windows, openings and screens sit in the body with a rim around them. Old and fantasy things are never ruler-straight: a roof sags 2-5%, posts and stones tilt 2-4 degrees. Thrones, towers and heroes are tall, 1 to 1.6 or more. 2 Three sizes of detail, 70 / 20 / 10: big masses, then frames, trims, rims, straps and inset panels on every large face, then small groups of bolts, stitches, dents, chips. Hardware, machine parts, building parts and props come finished from detail ID KIND at=: wheel, engine, panel, hatch, piston, window, door, shingles, stones, barrel, books, eye, hand, horn, claws, hat, belt, sword. Two points and n= make a row, corners=S four at once. Anything there are many of (planks, bricks, bolts, scales, books, tools) comes from for i in 0..n { .. } with rnd, pick and a def, each one different. Controls sit together in one bezel, bolts in even rows 2 widths from the edge, hinges and latches across the seam, vent, port, plug and cable at the back, feet below. Model what sticks out: petals, planks, scales of a roof each as a part. A large face with nothing on it reads as unfinished, and so does a bare back. 3 Everything is held by something and you see how: a collar, bracket, binding, socket, hinge, eave or root at every joint. Struts and limbs narrow toward the joint. Sink joints a little so nothing floats. Every cable, hose, pipe and strap starts and ends inside a fitting, wraps around what it holds and hangs with its weight. Rocks and ruins sink 25-45% into the ground. 4 Tell its story: signs of use, one thing leaning, spilled or missing, something small beside it. Shelves and benches hold crowded groups with turned handles, never one row at even gaps. Soft goods have body: padded straps, seats from detail padding, pockets with side walls and a seam, cloth that sags. 5 Color: one main hue, one support, one small bright accent, light tops and darker bottoms, never one flat tone over a big area. 6 Roughness tells materials apart, keep neighbors .1 or more apart: glass, water, eyes .02-.08, polished metal .15-.3 and paler than you think (gold EBC87A, brass CFAE70, copper D99A7C), leather, wet and glossy things .25-.42, paint and worn wood .45-.68, stone, hide, cloth, feathers .7-.95 (fine relief under .5 looks like wet rubber). Glass, water, lenses, velvet, wax, chrome: dress S glass, never a flat tinted color (pale see-through paint looks like milk), with something real behind the glass: a reflector and bulb, a liquid with its surface, products, an interior. Behind glass it is dark: paint what is inside in light colors and give it glow=color*.35 in a shader. 7 Surfaces decide whether it looks finished. Real stuff takes its finished look in one line, sharp up close and cheap to write: coat S NAME tint=RRGGBB, names under coat looks. A shader on top is for a pattern of its own: markings, stripes, food, a glaze (mask=k color=#.. or color=mix(color,#..,k) keeps the coat below). Metal, paint and cloth keep one color and vary in roughness, cloudy blotches look fake. Every sign, screen, dial, label or side panel is a print with a full drawing, never empty or plain text, letters large enough to read, never the same label twice. Maps and old paper: coat S parchment, print ink=.6. Paintings: oil=.6. Carved, engraved or inlaid ornament: <scroll> with relief=. Hulls, armor, machines: etch S panels draws plate seams with screws in one line. ",
    ),
    (
        "person animal",
        "8 Creatures start from body ID KIND, made to size and recolored with its options: a moose from deer, a bug from beetle, a hamster from rat. People hold things: hands=grip, hold ID r sword.*, and after moves reach l PART for the second hand. Anything else is one closed body from remesh with chest, belly, thighs and joints that swell and narrow, brow, eyelids, toes and claws, then its skin: folds and markings follow the body, never an even net of lines: etch stripes|rosettes|patches|scales run over trunk and limbs by themselves, then a shader for the darker back and paler belly, fur kind=feathers for birds, fur or hair. Single feathers, face discs, crests, leaves: leaf parts, dress S feather|foliage tint= tip=. People: long legs, a neck, brows, lids and fingers. Clothes hang in folds from sheet and limb parts, trimmed by hem S style=stars|braid|cord, with collar, lapels, pocket flaps, cuffs and seams. ",
    ),
    (
        "person animal clip",
        "9 Clips move the whole body and read from across a room: a wing beats 45 degrees up and down with the forearm 25 later, a leg swings 25, a paw lifts and hangs, an idle shifts its weight and turns the head 20. Spine, head and tail come later than the chest, eyes blink. moves does it for a body from autorig, swing and pulse write each layer in one line. ",
    ),
    (
        "",
        "10 Look like a strict art director: after preview=photo name the five things that look cheapest and the three parts that a portfolio piece of this would have and yours lacks. Do all eight in one batch, then preview=near:PART,PART on the parts that carry the picture. The usual ones: parts that float, poke through or miss their fitting, bare stretches, flat cutouts, doll eyes, corners on round things, blotchy surfaces, cut or tiny text. ",
    ),
    ("", "11 What juries mark down, by subject. "),
    (
        "vehicle",
        "Vehicle: a door or hatch standing open on a lit interior, with track, hinge and handle; one dark glass tint on every pane, thin frames that wrap round the nose; fan faces close behind the intake; a second body color in a band; a hull that stays full down to the waterline. ",
    ),
    (
        "weapon",
        "Weapon: guards and scrolls round in section and nowhere wire-thin, wood mid-brown (6B4426, darker hides the grain and carving), ornament large enough to fill lock, guard, butt and bands; tassels of many thin tapering strands. ",
    ),
    (
        "machine prop",
        "Machine or prop: rims and rings of 48 sides, lids and guards that fold round what they cover, soot, oil and heat stains where it works, molded grips, turned legs in one sweep, coasts and torn edges with ragged=. ",
    ),
    (
        "animal",
        "Creature: small eyes deep in sockets, a heavy brow and lids across them, runes cut in by print relief=-.012 glow=5 halo=.7, bent limbs, plates and bark that break the outline. ",
    ),
    (
        "animal",
        "Animal: slim lower legs, narrow muzzle, withers above a sloping rump. ",
    ),
    (
        "person",
        "Person: lids over the eyes, collar close round the neck, coat fronts that overlap, broad palms. ",
    ),
    (
        "building",
        "Building: sagging ridge, tight tile joints, chips at the edges of stones and not across them, signs out past the corner, panes set deep, flowers with petals. ",
    ),
    (
        "land",
        "Outdoors: real height, cliffs with uneven beds, no two masses alike, bent trunks, crowns of leaf clumps and not balls, the way through left open. ",
    ),
    (
        "room",
        "Room: work in progress with groups that overlap, spills round the feet, every picture different, light from the window, furniture pulled off the wall.",
    ),
];
/// The craft guide for those who are wanted.
pub(super) fn craft(wanted: impl Fn(&str) -> bool) -> String {
    let text = CRAFT.iter().filter(|c| wanted(c.0)).map(|c| c.1);
    text.collect::<String>().trim_end().to_owned()
}

/// The four most used guides, for the manual that opens a session.
pub(super) fn guides() -> &'static str {
    static TEXT: std::sync::LazyLock<String> =
        std::sync::LazyLock::new(|| [Realistic, Semi, Cartoon, LowPoly].map(guide_line).concat());
    &TEXT
}
pub(super) fn guide_line(s: Style) -> String {
    format!("  {}: {}\n", s.facts().name, s.facts().guide)
}
/// A reply without the style guides that `told` holds already.
pub fn untold(mut reply: String, told: &str) -> String {
    for s in ALL {
        let guide = s.facts().guide;
        if told.contains(guide) && reply.contains(guide) {
            reply = reply.replace(&format!("\n{guide}"), "");
        }
    }
    reply
}

impl Scene {
    /// Flat faces and plain colors: carving and rocks keep their facets.
    pub(super) fn flat_style(&self) -> bool {
        let finish = self
            .style
            .map_or(dress::Finish::Full, |s: Style| s.surface());
        !matches!(finish, dress::Finish::Full | dress::Finish::Painted(_))
    }
}
impl Style {
    fn facts(self) -> Facts {
        match self {
            Realistic => Facts {
                name: "realistic",
                words: "real photoreal photorealistic hyperreal hyperrealistic lifelike cinematic product archviz",
                triangles: [60_000, 80_000, 1_500_000],
                guide: "Real dimensions in metres. 1 Block 5-9 masses, preview=quick. 2 Add what the real thing has: panel gaps, fasteners, seams, supports, thickness. Round every edge: bevel ID .002-.02 3 (box takes a radius). 3 Every surface starts as a coat: coat S fine-wood tint=5A3621 is a finished material with figure, stains, relief and use, richer than a formula of yours, so write no wood, metal, leather, stone or paint shaders. A pattern of its own goes on top: shader S mask=.. color=... Bark, rock, cliffs, roots, hide, drapery: carve the shape, then coat it. Prints for every sign, label, dial, map and picture. Glass, chrome, velvet, water: dress S glass tint=. 4 Break repeats: 1-3 degree turns, uneven gaps, one leaning or missing part. 5 Parts without a coat get their use: coat S keep wear=.35 grime=.3, painted metal with under=steel chips=.35. Leave res away. New or polished things: skip it. 6 refine *, stylecheck and run its fixes. 7 preview=photo, fix, look again with near:PART,PART. Outdoors photo:auto:sky=day. Contact with the ground and a scale reference sell realism.",
            },
            Semi => Facts {
                name: "semi",
                words: "semirealistic stylizedrealism stylized stylised stylizedpbr handpainted painterly fortnite overwatch sims adventure",
                triangles: [15_000, 25_000, 500_000],
                guide: "Real structure, pushed shapes. 1 Exaggerate one proportion 15-30% and taper straight parts. 2 Chunky bevels: bevel ID .02-.06 3. Few medium details grouped in clusters, large calm areas between. 3 Main parts: shader with 3-5 hues in a ramp, big soft patterns, height for spots or scales, wood and leather on w=oak(p), leather(p). Others: coat S fine-wood|leather|cloth|bronze or dress S recipe, tint=RRGGBB. Shadows cool, lights warm. Signs and emblems: print. 4 Last, coat * keep: painted light edges and dark seams over everything. This makes it look hand painted. Skip it on clean vehicles and gadgets. Worn painted metal: coat S worn-paint tint=. Ground: terrain edge=natural base=.3 with grass, plant, rocks and flowers, no bare disc. Water: terrain pond=x,y,r, plant ID reeds shore=on. 5 refine *, stylecheck. 6 preview=photo, fix, near:PART,PART.",
            },
            Cartoon => Facts {
                name: "cartoon",
                words: "cartoonish cartoony toon anime pixar disney cute chibi kawaii kids casual bubbly simulator",
                triangles: [8_000, 15_000, 250_000],
                guide: "Silhouette first, check preview=model at small size. 1 Two or three big soft masses. Oversize the feature that tells the story (head, hands, wheels). No straight parallel sides: taper, bulge, lean. 2 Fat round edges: box radius 15-30% of the thin side, capsules and spheres joined with overlap. 3 At most 6 flat saturated colors: mat NAME RRGGBB 0 .55, one dark accent, one near-white. No grime, no small text. 4 Faces: big eyes low on the head, wide apart, white highlight. 5 refine *, stylecheck then preview=photo.",
            },
            LowPoly => Facts {
                name: "lowpoly",
                words: "poly flat flatshaded faceted lowpolygon polygonal minimalist papercraft",
                triangles: [800, 1_500, 60_000],
                guide: "Facets are the detail. 1 Build from cylinders and cones with 5-8 sides, spheres 8 5, tapers and boxes. No bevels. 2 shade S 0 on every part for flat faces. 3 New, clean and toy-like things: one flat color per part, 5-8 related hues, darker toward the ground: mat NAME RRGGBB 0 .9, last facets * for a shade per face. Old, weathered or natural things (ruins, rocks, old wood, castles): coat S mossy-stone|old-stone|raw-rock|old-wood|planks tint=.. moss= grime= over the flat faces, soft painted color, and etch or detail carving for glyphs. Never bare beige stone. Cliffs, canyons, mesas, arches: extrude the outline in steps, boolean the holes, carve S strata|rock depth=.3 size=.7 tris=2000 keeps its facets, then coat S strata|raw-rock tint= scale=1.6. No stacked discs. 4 Vary: every stone and plank its own size, turn and chip (for + rnd). Scenes are a stage: tall things in a half circle at the back, the landmark in the open, nothing high in front. Ground: terrain base=.5 is a cut block of earth, base=1:rock a floating island. Palms: tree ID palm. Water: terrain pond=x,y,r or dress S water. Break big flat areas into uneven facets. 5 stylecheck then preview=photo.",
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
    /// How coat, shader and print paint. Old stone and wood in low poly keep
    /// their flat faces and get soft hand painted color.
    pub(super) fn painted(self) -> dress::Finish {
        match self {
            LowPoly => dress::Finish::Painted(0.5),
            _ => self.surface(),
        }
    }
    pub(super) fn guide(self) -> String {
        let f = self.facts();
        let [prop, character, scene] = f.triangles;
        format!(
            "style={} budget: prop {prop}, character {character}, scene {scene} triangles. A budget in the request counts instead: use 60-90% of it, or model more and end with budget * LIMIT, which always fits. Masses first, then a second batch of small things that tell its story, or it looks unfinished.\n{}",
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
        .filter(|(_, d)| !intake::fitted(s, d))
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
    let clear = |p: &Part| {
        finish(p).is_some_and(|f| f.transmission > 0.3 || f.transparent() && f.opacity < 0.7)
    };
    let glowing = |p: &Part| finish(p).is_some_and(|f| f.strength > 0.);
    let tris = |p: &Part| p.draw.mesh.indices.len() / 3;
    let [prop, _, scene] = style.facts().triangles;
    flag(
        0.8,
        &format!("over {prop} triangles"),
        "budget NAME LIMIT, or rebuild with fewer sides",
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
                0.9,
                "pale see-through paint looks like milk",
                "dress it glass, or color 18221F with opacity .16",
                &|p| {
                    let m = &p.draw.mat;
                    m.texture.is_none()
                        && m.roughness < 0.3
                        && finish(p).is_some_and(|f| {
                            f.transparent() && f.transmission < 0.3 && f.opacity < 0.5
                        })
                        && crate::media::luma(Vec3::from(m.color)) > 0.12
                },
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
                &|p| {
                    let name = p.draw.mat.name.as_deref().unwrap_or("");
                    let ours = ["facets", "coat", "shader", "print", "etch", "legends"];
                    !sheen_free(&p.draw.mat)
                        && !ours.iter().any(|k| name.starts_with(k))
                        && !intake::exempt(s, p.id)[1]
                },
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
    if style != Psx {
        let mut dark: Vec<_> = parts
            .iter()
            .filter(|p| !clear(p) && !glowing(p))
            .filter_map(|p| Some((p, gloom(&p.draw)?)))
            .collect();
        dark.sort_by(|a, b| b.0.area.total_cmp(&a.0.area));
        let share = dark.iter().map(|d| d.0.area).sum::<f32>() / area;
        if share > 0.2 {
            let list: Vec<_> = dark
                .iter()
                .take(4)
                .map(|d| format!("{} {}", d.0.id, d.1))
                .collect();
            fixes.push((
                0.4 + share,
                format!(
                    "{:.0}% of the surface is nearly black, its grain and ornament are lost: {}. Lift it with tint= or color=color*1.8 in a shader: walnut 6B4426, blued steel 46566B, bark 6A5138, black leather 3A3430",
                    share * 100.,
                    list.join(", ")
                ),
            ));
        }
    }
    // The last step of the recipe, and the one most often left out.
    let of = |kind: &str| {
        let hit = parts.iter().filter(|p| {
            s.objects[p.id]
                .mat
                .trim_start_matches('_')
                .starts_with(kind)
        });
        hit.map(|p| p.area).sum::<f32>() / area
    };
    if style == Realistic && of("shader") > 0.3 && of("coat") == 0. {
        fixes.push((
            0.3,
            "nothing shows use. Last, coat S keep wear=.35 grime=.3, painted metal also under=steel chips=.35. Skip it on new things".into(),
        ));
    }
    if matches!(style, Realistic | Semi | Cartoon) {
        let (lo, hi) = items
            .iter()
            .filter_map(|i| i.1.world_bounds())
            .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
            .unwrap_or_default();
        let list = critic::refine::cornered(s, &items, (hi - lo).max_element());
        if !list.is_empty() {
            let more = match list.len().saturating_sub(4) {
                0 => String::new(),
                n => format!(" +{n}"),
            };
            fixes.push((
                0.6,
                format!(
                    "corners show on curves: {}{more}. refine {selector}",
                    list[..list.len().min(4)].join(" ")
                ),
            ));
        }
    }
    if matches!(style, Realistic | Semi)
        && let Some(faces) = critic::bare::faces(s, &items)?
    {
        fixes.push((
            0.35,
            format!(
                "bare faces: {faces}. Put on what the real thing has there: detail KIND at=.. on=S, a print, seams or trim. Plain on purpose is fine"
            ),
        ));
    }
    if s.tris > scene {
        fixes.push((
            0.9,
            format!(
                "scene has {} triangles, budget {scene}. link copies, remove hidden parts, or bring parts down with budget NAME LIMIT",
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
    fixes.extend(stiff(s)?.into_iter().map(|text| (0.7, text)));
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
/// Clips in which the body hardly moves look frozen in a game.
fn stiff(s: &Scene) -> Res<Vec<String>> {
    const TIMES: usize = 8;
    let mut out = vec![];
    for clip in s.rig.selection(None)? {
        let seconds = s.rig.duration(&clip)?;
        let (mut lo, mut hi) = (Vec::<Vec3>::new(), Vec::<Vec3>::new());
        for i in 0..TIMES {
            // Uneven steps, so a swing is not always met at the same height.
            let t = seconds * (i as f32 + 0.37 * (i % 2) as f32) / TIMES as f32;
            let mut at = 0;
            for d in s.pose(&clip, t)? {
                let v = &d.mesh.positions;
                for &p in v.iter().step_by(v.len() / 24 + 1) {
                    let p = d.matrix.transform_point3(p.into());
                    if i == 0 {
                        lo.push(p);
                        hi.push(p);
                    } else if at < lo.len() {
                        lo[at] = lo[at].min(p);
                        hi[at] = hi[at].max(p);
                    }
                    at += 1;
                }
            }
        }
        let bounds = |v: &[Vec3], k: fn(Vec3, Vec3) -> Vec3| v.iter().copied().reduce(k);
        let (Some(a), Some(b)) = (bounds(&lo, Vec3::min), bounds(&hi, Vec3::max)) else {
            continue;
        };
        let size = (b - a).max_element().max(1e-6);
        let moved = lo.iter().zip(&hi).map(|(a, b)| a.distance(*b)).sum::<f32>();
        let share = moved / lo.len() as f32 / size * 100.;
        let lower = clip.to_ascii_lowercase();
        if share < 9.
            && ["fly", "flight", "flap", "wing"]
                .iter()
                .any(|w| lower.contains(w))
        {
            out.push(format!(
                "{clip}: the wings barely beat. swing {clip} SHOULDER 0,45,0 mirror=x stroke=.4 and the forearm 0,25,0 phase=.15"
            ));
        } else if share < 1.2 {
            out.push(format!(
                "{clip} looks frozen, parts move {share:.1}% of the size on average. Layer it: swing {clip} CHEST 3,0,0 0,0,.01 cycles=2;swing {clip} SPINE,HEAD 0,0,4;pulse {clip} LID 70,0,0 at=1,3.4 mirror=x"
            ));
        }
    }
    Ok(out)
}
/// Whole blocks of equal texels mean the art was enlarged on purpose.
/// The usual color of a part, when it is so dark that nothing on it can be seen.
fn gloom(d: &Draw) -> Option<String> {
    let mesh = &d.mesh;
    let count = mesh.indices.len() / 3;
    let own = Vec3::from(d.mat.color);
    let picture = d.mat.texture.as_ref().filter(|t| !t.is_grayscale());
    let look = |i: usize| {
        let (Some(t), false) = (picture, mesh.uvs.is_empty()) else {
            return own;
        };
        let f = &mesh.indices[i * 3..][..3];
        let uv: glam::Vec2 = f
            .iter()
            .map(|&k| glam::Vec2::from(mesh.uvs[k as usize]))
            .sum();
        let uv = (uv / 3.).fract_gl();
        let x = ((uv.x * t.width as f32) as usize).min(t.width as usize - 1);
        let y = ((uv.y * t.height as f32) as usize).min(t.height as usize - 1);
        let c = &t.rgb[(y * t.width as usize + x) * 3..][..3];
        own * Vec3::from([0, 1, 2].map(|k| crate::media::srgb_to_linear_u8(c[k])))
    };
    let mut seen: Vec<_> = (0..count)
        .step_by(count / 400 + 1)
        .map(|i| {
            let [a, b, c] = d.tri_world(i);
            (look(i), (b - a).cross(c - a).length())
        })
        .collect();
    seen.sort_by(|a, b| crate::media::luma(a.0).total_cmp(&crate::media::luma(b.0)));
    let half = seen.iter().map(|s| s.1).sum::<f32>() * 0.5;
    let mut sum = 0.;
    let usual = seen.iter().find(|s| {
        sum += s.1;
        sum >= half
    })?;
    let [r, g, b] = usual.0.to_array().map(crate::media::linear_to_srgb_u8);
    // Black rubber and plastic are black on purpose, wood and steel are not.
    let tinted = usual.0.min_element() < 0.7 * usual.0.max_element();
    (tinted && crate::media::luma(usual.0) < 0.016).then(|| format!("{r:02X}{g:02X}{b:02X}"))
}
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

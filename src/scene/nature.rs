//! Growing things and ground: trees, rocks, terrain, grass, and the tools that
//! spread them over a surface. Every result is an ordinary editable object.
use super::*;
use crate::parse::{Options, mix32};
use glam::{Vec2, vec2, vec3};
use rayon::prelude::*;
use std::f32::consts::{PI, TAU};

mod base;
pub(super) mod blade;
mod canopy;
mod cliff;
mod foliage;
pub(super) mod fur;
mod ground;
mod hem;
mod land;
mod litter;
mod mist;
mod pond;
mod rock;
mod scatter;
mod site;
mod terrain;
mod tree;

pub(super) const HELP: &str = "tree ID oak|birch|pine|palm|willow|cherry|cypress|bush|dead [height=m] [seed=1] [season=summer|spring|autumn|winter] [leaves=0..2] [spread=1] [bend=0..1] [roots=0..1] [moss=0..1[:RRGGBB]] [form=leafy|puffy|facet|voxel] [tint=RRGGBB] [fruit=RRGGBB[,18]] [tris=7000] [at=x,y,z] (height with crown. plus ID.fruit, ID.moss hanging down. roots: buttresses)
rock ID boulder|slab|cliff|pillar|pebbles|crystal [size=m|x,y,z] [seed=1] [look=raw-rock|mossy-stone|snowy-rock|..] [tint=RRGGBB] [sharp=.5] [tris=600] [res=auto] [at=x,y,z]
terrain ID hills|mountains|dunes|island|canyon|plain [size=40|x,y] [height=m] [slope=deg] [seed=1] [detail=96] [path=x,y/x,y/..:width] [flat=x,y,radius/..] [water=z|pond=x,y,r[,depth]] [theme=grass|desert|snow|rock|moss] [base=m|m:rock] [edge=square|round|natural] [res=auto] [at=x,y,z] (base: block of soil or hanging rock in one piece with the land, cliffs carved in layers, pond adds ID.water)
plant ID reeds|cattails|fern|grass|agave|lily|flowers|mushroom[,..] [on=SURFACE] [shore=on] [count=1] [size=m] [gap=m] [at=x,y,z] [radius=m] [seed=1]
grass ID on=SURFACE [count=2000] [height=.3] [flowers=0..1] [tint=RRGGBB] [at=x,y,z/..] [radius=m] [slope=35] [clear=ID,..] [seed=1]
fur S NAME [kind=fur|wool|spikes|feathers] [length=m] [width=m] [lift=0..1] [vary=0..1] [flow=x|y|down|x,y,z] [tint=RRGGBB] [tip=RRGGBB] [curl=0..1] [tris=14000] [side=top] [height=z0,z1] [at=x,y,z/..] [radius=m] [clear=PARTS|off] [even=on] [ground=on|off] [res=1024] [seed=1] (rigged coat in body colors. Birds: overlapping quilled feathers. Hair: short on thin parts, painted undercoat unless ground=off)
hair ID root=x,y,z/x,y,z/.. [fall=x,y,z/..] [length=m/..] [kind=hair|feather|plume|brush] [on=BODY] [width=m] [count=] [thick=m] [spread=0..1] [droop=0..2] [wave=0..1] [tint=RRGGBB] [tip=RRGGBB] [tris=3000] [seed=1] (mane, tail, beard, crest, plume: locks from a point or along a line, on= lays them on the body)
hem S [width=m] [style=braid|plain|cord|stars|diamonds|zigzag|waves|greek|leaves|dots] [tint=RRGGBB] [under=RRGGBB] [edges=all|bottom|top|sides] [res=1024] (trim along the open edges of cloth: a sheet or open skin becomes S.hem too. Broad with a pattern, narrow as braid or cord)
scatter SRC|prefix.*[,SRC2,..] NAME on=SURFACE count=N [scale=.8,1.2] [gap=m] [slope=35] [tilt=0..1] [sink=m] [at=x,y/..] [radius=m] [height=z0,z1] [path=x,y/x,y/..:width] [along=x,y/x,y/..:width] [side=both|left|right] [set=m] [face=path|x,y] [clear=ID,..|off] [level=on|off] [keep=on] [seed=1] (linked copies that keep off water, houses, trunks and each other. path= stays clear of a way, along= lines both sides of it. Houses stand level, the ground is cut and filled under them, and face the way. A source not used before becomes the first one, unless keep=on)
litter ID on=SURFACE [kind=leaves|petals|needles|straw|scraps|chips] [near=PARTS] [count=1400] [size=m] [heap=.5] [tint=RRGGBB,..] [slope= clear= path= .. as scatter] (one mesh, drifts against and under near=: trees, rocks, walls)
mist ID [kind=ground|smoke|steam|glow] [size=m|x,y|x,y,z] [thick=0..1] [tint=RRGGBB] [wind=x,y] [count=] [at=x,y,z] [seed=1] (soft see-through banks over water, a plume, or the halo of a lamp)
settle S [on=LAND] [at=x,y] [turn=deg] [level=on|off] [sink=m] (put a whole group down as one thing, the ground made level under it: hut.*, a stall, a statue)
drop S on=SURFACE [sink=m] [tilt=0..1] (put parts down on a surface)
ground S x,y ... (heights of a surface at these places)";

pub(super) const FUR_GUIDE: &str = "\
fur grows a coat of cards over a finished body. Order: body (remesh one skin), its colors with shader or etch, fur, then autorig body,coat,eye* and moves, the coat follows the skin.
The colors come from the body, so paint stripes, a pale belly and dark paws first, on the body. tint= sets one color instead, tip= the color of the ends.
length: .03 short hair on a 1 m animal, .08 fluffy, .15 shaggy. lift=.2 lies flat, .8 stands up. flow= the way it runs: y to the tail (the default for a body), down for legs and wool, or x,y,z.
Leave width, vary and tris alone, wide or uneven locks look like leaves. Eyes, nose, claws, hooves, teeth and beak stay free by themselves when named so, clear=PARTS chooses others. side=top or height= makes a crest or moss. It is shorter by itself where the body is thin: legs, ears, muzzle. even=on keeps one length.
The skin under the coat gets painted hair too, so gaps never show bare skin. ground=off leaves the skin as it is. For a short coat, a cow or a horse, etch S fur alone is enough: hair along flow=, markings that end in strands, no triangles.
kind=feathers for birds: staggered rows with quills, barbs and lifted tips. Defaults to flow=down on upright birds. Short on head and chest, long on wing and tail. Use even=on for one size.
  fur body,head,wing* plumage kind=feathers length=.06 flow=down clear=eye*,beak tris=8000
kind=spikes for hedgehogs, spiders and monsters, kind=wool for sheep.
hair places locks. A line of roots makes a mane, a crest or a fringe, one root a tail, beard or plume. fall= the direction each lock leaves in, one for all or one per root, on=BODY lays it on the skin.
  mane: hair mane root=0,-1.08,2.06/0,-.8,1.84/0,-.42,1.6 fall=1,0,-.5 length=.3/.42/.3 on=body droop=.9 tint=17110E tip=3a2418
  horse tail: hair tail root=0,.82,1.38 fall=0,.5,-1 length=1 width=.11 thick=.05 spread=.12 droop=.9 tint=17110E
  helmet crest: hair crest root=0,-.35,1/0,-.1,1.3/0,.2,1.3/0,.45,.95 fall=0,-.7,.7/0,0,1/0,.6,.7/0,1,-.1 length=.35 kind=brush tint=a01818
  hat plume: hair plume root=0,0,.7 fall=0,.25,1 length=.9 kind=plume count=9 spread=.35 droop=1.1 tint=e8e2d4
  quill: hair quill root=0,0,.6 fall=0,.2,1 length=.8 kind=feather count=1 tint=2b4f7a tip=101820
Budget: tris=14000 covers a body in narrow locks, 3000 a mane, 1500 a tail.";

/// Even numbers from a seed, the same on every machine.
#[derive(Clone)]
struct Dice(u32);
impl Dice {
    fn new(seed: u32, salt: u32) -> Self {
        Self(mix32(seed.wrapping_mul(0x9e37_79b9) ^ salt))
    }
    fn next(&mut self) -> f32 {
        self.0 = mix32(self.0.wrapping_add(0x6d2b_79f5));
        (self.0 >> 8) as f32 / 16_777_216.
    }
    fn span(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.next()
    }
    fn ball(&mut self) -> Vec3 {
        loop {
            let p = vec3(self.span(-1., 1.), self.span(-1., 1.), self.span(-1., 1.));
            if p.length_squared() <= 1. {
                return p;
            }
        }
    }
}

/// A mesh in the making.
#[derive(Default)]
struct Build(Mesh);
impl Build {
    fn point(&mut self, p: Vec3, n: Vec3, uv: Vec2) -> u32 {
        self.0.positions.push(p.into());
        self.0.normals.push(n.normalize_or(Vec3::Z).into());
        self.0.uvs.push(uv.into());
        self.0.positions.len() as u32 - 1
    }
    fn face(&mut self, a: u32, b: u32, c: u32) {
        self.0.indices.extend([a, b, c]);
    }
    fn faces(&self) -> usize {
        self.0.indices.len() / 3
    }
    /// Own corners and a flat normal for every face.
    fn facet(&mut self) {
        self.flat(0.02);
    }
    fn flat(&mut self, uv_scale: f32) {
        let old = std::mem::take(&mut self.0);
        for t in old.indices.as_chunks::<3>().0 {
            let ids = t.map(|i| i as usize);
            let p = ids.map(|i| Vec3::from(old.positions[i]));
            let n = (p[1] - p[0]).cross(p[2] - p[0]);
            // Small UV footprints pick one color near the face center.
            let uv = ids.map(|i| Vec2::from(old.uvs[i]));
            let middle = (uv[0] + uv[1] + uv[2]) / 3.;
            let k = [0, 1, 2].map(|c| {
                let near = middle + (uv[c] - middle) * uv_scale;
                self.point(old.positions[ids[c]].into(), n, near)
            });
            self.face(k[0], k[1], k[2]);
        }
    }
    fn finish(self) -> Res<Arc<Mesh>> {
        let m = self.0;
        let kept: Vec<u32> = m
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .filter(|t| {
                let [a, b, c] = t.map(|i| Vec3::from(m.positions[i as usize]));
                (b - a).cross(c - a).length_squared() > 1e-20
            })
            .flatten()
            .copied()
            .collect();
        if kept.is_empty() {
            return Err("nothing was built, use a larger size".into());
        }
        Ok(Arc::new(Mesh { indices: kept, ..m }))
    }
}
/// Points and faces of a ball from a divided icosahedron.
fn ball(divide: u32) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let g = 0.5 + 1.25f32.sqrt();
    let mut p: Vec<Vec3> = [
        (-1., g, 0.),
        (1., g, 0.),
        (-1., -g, 0.),
        (1., -g, 0.),
        (0., -1., g),
        (0., 1., g),
        (0., -1., -g),
        (0., 1., -g),
        (g, 0., -1.),
        (g, 0., 1.),
        (-g, 0., -1.),
        (-g, 0., 1.),
    ]
    .map(|(x, y, z)| vec3(x, y, z).normalize())
    .to_vec();
    let mut f: Vec<[u32; 3]> = vec![
        [0, 11, 5],
        [0, 5, 1],
        [0, 1, 7],
        [0, 7, 10],
        [0, 10, 11],
        [1, 5, 9],
        [5, 11, 4],
        [11, 10, 2],
        [10, 7, 6],
        [7, 1, 8],
        [3, 9, 4],
        [3, 4, 2],
        [3, 2, 6],
        [3, 6, 8],
        [3, 8, 9],
        [4, 9, 5],
        [2, 4, 11],
        [6, 2, 10],
        [8, 6, 7],
        [9, 8, 1],
    ];
    for _ in 0..divide {
        let mut mid: HashMap<(u32, u32), u32> = HashMap::new();
        let mut half = |a: u32, b: u32| {
            *mid.entry((a.min(b), a.max(b))).or_insert_with(|| {
                p.push(((p[a as usize] + p[b as usize]) * 0.5).normalize());
                p.len() as u32 - 1
            })
        };
        f = f
            .iter()
            .flat_map(|&[a, b, c]| {
                let (x, y, z) = (half(a, b), half(b, c), half(c, a));
                [[a, x, z], [b, y, x], [c, z, y], [x, y, z]]
            })
            .collect();
    }
    (p, f)
}

fn place(s: &mut Scene, name: &str, mesh: Arc<Mesh>, mat: String, at: Vec3) -> Res<()> {
    s.insert(
        name,
        Object {
            sockets: Default::default(),
            mesh: mesh.clone(),
            mat,
            position: at,
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
        },
    )?;
    intake::grown(s, name, &mesh);
    Ok(())
}
fn at(o: &mut Options) -> Res<Vec3> {
    o.take("at").map_or(Ok(Vec3::ZERO), |v| {
        crate::parse::split::<3>(v, "at").map(Vec3::from)
    })
}
fn tint(o: &mut Options) -> Res<Option<Vec3>> {
    o.take("tint")
        .map(|v| crate::parse::hex_linear(v).map(Vec3::from))
        .transpose()
}
fn smooth(lo: f32, hi: f32, x: f32) -> f32 {
    let t = ((x - lo) / (hi - lo)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
/// Color, height and roughness over a square picture as finished maps.
fn picture(
    side: usize,
    meters: f32,
    texel: impl Fn(usize, usize) -> (Vec3, f32, f32) + Sync,
) -> Material {
    let all: Vec<(Vec3, f32, f32)> = (0..side * side)
        .into_par_iter()
        .map(|i| texel(i % side, i / side))
        .collect();
    let mut color = crate::atlas::empty(side as u32);
    let mut normal = crate::atlas::empty(side as u32);
    let mut rough = crate::atlas::empty(side as u32);
    let step = 2. * meters / side as f32;
    let row = side * 3;
    color
        .rgb
        .par_chunks_mut(row)
        .zip(normal.rgb.par_chunks_mut(row))
        .zip(rough.rgb.par_chunks_mut(row))
        .enumerate()
        .for_each(|(y, ((c, n), r))| {
            for x in 0..side {
                let at = |x: usize, y: usize| all[y % side * side + x % side];
                let (col, _, ro) = at(x, y);
                let dx = at(x + 1, y).1 - at(x + side - 1, y).1;
                let dy = at(x, y + side - 1).1 - at(x, y + 1).1;
                let v = vec3(-dx / step, -dy / step, 1.).normalize();
                c[x * 3..x * 3 + 3]
                    .copy_from_slice(&crate::atlas::srgb(col.clamp(Vec3::ZERO, Vec3::ONE)));
                n[x * 3..x * 3 + 3]
                    .copy_from_slice(&v.to_array().map(|v| ((v * 0.5 + 0.5) * 255.).round() as u8));
                r[x * 3..x * 3 + 3].fill((ro.clamp(0., 1.) * 255.) as u8);
            }
        });
    rough.compact_red();
    Material {
        color: [1.; 3],
        roughness: 1.,
        texture: Some(Arc::new(color)),
        maps: crate::SurfaceMaps {
            normal: Some(Arc::new(normal)),
            roughness: Some(Arc::new(rough)),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Where players start on a piece of ground, and the way they look: on its
/// road if there is one, with room around, near the middle.
pub(super) fn start(s: &Scene, id: &str, at: Option<Vec2>) -> Option<(Vec3, Vec2)> {
    let ground = s.objects.get(id)?.draw(s);
    let (lo, hi) = ground.world_bounds()?;
    let mid = (0.5 * (lo + hi)).truncate();
    let items = [ground];
    let site = site::Site::new(s, &items, &|other| other == id).ok()?;
    let height = |p: Vec2| {
        let half = Vec2::splat(0.4);
        let foot = site::Foot {
            center: p,
            half,
            turn: Vec2::X,
        };
        site.under(&foot)
    };
    let ahead = |p: Vec2, way: Option<Vec2>| {
        let to = (mid - p).normalize_or(Vec2::Y);
        way.map_or(to, |w| if w.dot(to) < 0. { -w } else { w })
    };
    if let Some(p) = at {
        return Some((p.extend(height(p)?[2]), ahead(p, None)));
    }
    let mut spots: Vec<(Vec2, Option<Vec2>)> = vec![];
    if let Some((road, by)) = intake::way_of(s, id)
        && let Ok(way) = terrain::Way::read(road, 3.)
    {
        let way = way.shifted(by.truncate());
        let n = (way.long() / 1.5) as usize;
        spots.extend((0..=n).map(|k| {
            let (p, d) = way.point(k as f32 * 1.5);
            (p, Some(d))
        }));
    }
    for room in [2.5, 1.2] {
        let good = |p: Vec2| {
            site.allows(p, room)
                && height(p).is_some_and(|h| h[1] - h[0] < 0.3)
                && (p - lo.truncate()).min_element() > 5.
                && (hi.truncate() - p).min_element() > 5.
        };
        let near = |list: &mut dyn Iterator<Item = (Vec2, Option<Vec2>)>| {
            list.filter(|(p, _)| good(*p))
                .min_by(|a, b| a.0.distance(mid).total_cmp(&b.0.distance(mid)))
        };
        let grid = (0..1600).map(|k| {
            let q = vec2((k % 40) as f32 + 0.5, (k / 40) as f32 + 0.5) / 40.;
            (lo.truncate() + (hi - lo).truncate() * q, None)
        });
        let found = near(&mut spots.iter().copied()).or_else(|| near(&mut { grid }));
        if let Some((p, way)) = found {
            return Some((p.extend(height(p)?[2]), ahead(p, way)));
        }
    }
    None
}
pub(super) fn query(s: &Scene, fields: &[&str]) -> Res<Option<String>> {
    match fields {
        ["ground", on, spots @ ..] if !spots.is_empty() => scatter::heights(s, on, spots).map(Some),
        _ => Ok(None),
    }
}
pub(super) fn edit(s: &mut Scene, fields: &[&str], _: &Path) -> Res<bool> {
    // The place may be written as it is for shapes.
    let same = |f: &&str| f.strip_prefix('@').map(|p| format!("at={p}"));
    let placed: Vec<Option<String>> = fields.iter().map(same).collect();
    let fields: Vec<&str> = fields
        .iter()
        .zip(&placed)
        .map(|(f, p)| p.as_deref().unwrap_or(f))
        .collect();
    match &fields[..] {
        ["tree", name, kind, rest @ ..] => tree::run(s, name, kind, rest)?,
        ["rock", name, kind, rest @ ..] => rock::run(s, name, kind, rest)?,
        ["terrain", name, kind, rest @ ..] => terrain::run(s, name, kind, rest)?,
        ["plant", name, kind, rest @ ..] => scatter::plant::run(s, name, kind, rest)?,
        ["grass", name, rest @ ..] => scatter::grass(s, name, rest)?,
        ["fur", selector, name, rest @ ..] if !name.contains('=') => {
            fur::fur(s, selector, name, rest)?
        }
        ["hair", name, rest @ ..] if !name.contains('=') => fur::hair(s, name, rest)?,
        ["hem", selector, rest @ ..] => hem::run(s, selector, rest)?,
        ["litter", name, rest @ ..] => litter::run(s, name, rest)?,
        ["mist", name, rest @ ..] => mist::run(s, name, rest)?,
        ["scatter", source, name, rest @ ..] => scatter::run(s, source, name, rest)?,
        ["settle", selector, rest @ ..] => scatter::settle(s, selector, rest)?,
        ["drop", selector, rest @ ..] => scatter::drop(s, selector, rest)?,
        _ => return Ok(false),
    }
    Ok(true)
}

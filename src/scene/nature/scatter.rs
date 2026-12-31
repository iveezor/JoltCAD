//! Many of something over a surface: linked copies, grass as one mesh, and
//! parts put down on the ground.
pub(super) mod plant;
use super::site::{self, Foot, Site};
use super::terrain::Way;
use super::*;
use crate::rays::Tree;
use crate::scene::coat::noise::Cells;

pub(super) struct Ground {
    pub items: Vec<Draw>,
    /// Running area of all faces with object and face.
    faces: Vec<(f32, u32, u32)>,
}
pub(super) struct Spot {
    pub p: Vec3,
    pub n: Vec3,
}
impl Ground {
    pub fn new(s: &Scene, selector: &str) -> Res<Self> {
        let items: Vec<Draw> = s.selected(selector)?.into_iter().map(|d| d.1).collect();
        let mut faces = vec![];
        let mut run = 0.;
        for (k, d) in items.iter().enumerate() {
            for f in 0..d.mesh.indices.len() / 3 {
                let [a, b, c] = d.tri_world(f);
                run += (b - a).cross(c - a).length() * 0.5;
                faces.push((run, k as u32, f as u32));
            }
        }
        if run <= 0. {
            return Err(format!("{selector} has no surface"));
        }
        Ok(Self { items, faces })
    }
    fn area(&self) -> f32 {
        self.faces.last().unwrap().0
    }
    pub fn pick(&self, dice: &mut Dice) -> Spot {
        let x = dice.next() * self.area();
        let i = self
            .faces
            .partition_point(|f| f.0 < x)
            .min(self.faces.len() - 1);
        let (_, k, f) = self.faces[i];
        let d = &self.items[k as usize];
        let (a, b) = (dice.next().sqrt(), dice.next());
        let w = [1. - a, a * (1. - b), a * b];
        let t = d.tri_world(f as usize);
        let ids = d.mesh.indices.as_chunks::<3>().0[f as usize];
        let n: Vec3 = (0..3)
            .map(|c| Vec3::from(d.mesh.normals[ids[c] as usize]) * w[c])
            .sum();
        Spot {
            p: t[0] * w[0] + t[1] * w[1] + t[2] * w[2],
            n: (d.normal_matrix() * n).normalize_or(Vec3::Z),
        }
    }
}
/// Which places may be used.
pub(super) struct Rule {
    /// Middle, and whether height counts.
    balls: Vec<(Vec3, bool)>,
    radius: f32,
    height: Option<[f32; 2]>,
    steep: f32,
    clear: Vec<(Vec3, Vec3)>,
    pub path: Option<Way>,
    /// Look out for everything that stands there already.
    pub careful: bool,
}
pub(super) const RULES: [&str; 6] = ["at", "radius", "height", "slope", "clear", "path"];
impl Rule {
    /// `on` is the ground, whose own road stays free.
    pub fn read(s: &Scene, o: &mut Options, on: &str) -> Res<Self> {
        let balls = o.take("at").map_or(Ok(vec![]), |v| {
            v.split('/')
                .map(|p| match crate::parse::split::<2>(p, "at") {
                    Ok(p) => Ok((Vec2::from(p).extend(0.), false)),
                    Err(_) => crate::parse::split::<3>(p, "at").map(|p| (p.into(), p[2] != 0.)),
                })
                .collect::<Res<_>>()
        })?;
        let radius = o.number("radius", 1e-3, 1e5)?;
        if radius.is_some() && balls.is_empty() {
            return Err("radius needs at=x,y,z".into());
        }
        let mut clear = vec![];
        let given = o.take("clear");
        let careful = given != Some("off");
        for id in given
            .filter(|_| careful)
            .into_iter()
            .flat_map(|v| v.split(','))
        {
            clear.extend(s.selected(id)?.iter().filter_map(|(_, d)| d.world_bounds()));
        }
        Ok(Self {
            balls,
            radius: radius.unwrap_or(5.),
            height: o
                .take("height")
                .map(|v| crate::parse::split::<2>(v, "height"))
                .transpose()?,
            steep: o
                .number("slope", 0., 180.)?
                .unwrap_or(35.)
                .to_radians()
                .cos(),
            clear,
            path: match (o.take("path"), intake::way_of(s, on)) {
                (Some(v), _) => Some(Way::read(v, 2.)?),
                (None, Some((v, at))) if careful => Some(Way::read(v, 2.)?.shifted(at.truncate())),
                _ => None,
            },
            careful,
        })
    }
    pub fn allows(&self, t: &Spot, r: f32) -> bool {
        t.n.z >= self.steep
            && (self.balls.is_empty()
                || self.balls.iter().any(|(c, high)| {
                    let d = t.p - c;
                    let d = if *high { d } else { d.with_z(0.) };
                    d.length() < self.radius
                }))
            && self.height.is_none_or(|[a, b]| t.p.z >= a && t.p.z <= b)
            && self
                .path
                .as_ref()
                .is_none_or(|w| w.near(t.p.truncate()).0 > w.half + r)
            && self.clear.iter().all(|(a, b)| {
                let d = (*a - t.p).max(t.p - *b).truncate();
                d.max_element() > r
            })
    }
}
/// What stands on this ground, apart from what is about to be placed.
fn site(s: &Scene, ground: &Ground, on: &str, own: &[String]) -> Res<Site> {
    let carries: Vec<String> = s.selected(on)?.into_iter().map(|d| d.0).collect();
    Site::new(s, &ground.items, &|id| {
        carries.iter().chain(own).any(|c| c == id)
    })
}
/// Free places at least `gap` apart.
fn spread(
    ground: &Ground,
    rule: &Rule,
    site: Option<&Site>,
    count: usize,
    [gap, r, room]: [f32; 3],
    dice: &mut Dice,
) -> Vec<Spot> {
    let mut out: Vec<Spot> = vec![];
    let mut grid: Cells<Vec<usize>> = Cells::default();
    let key = |p: Vec3| (p / gap.max(1e-6)).floor().as_ivec3();
    for _ in 0..count * 40 {
        if out.len() >= count {
            break;
        }
        let t = ground.pick(dice);
        if !rule.allows(&t, r) || site.is_some_and(|s| !s.allows(t.p.truncate(), room)) {
            continue;
        }
        if gap > 0. {
            let k = key(t.p);
            let busy = (0..27).any(|i| {
                let c = k + glam::ivec3(i % 3 - 1, i / 3 % 3 - 1, i / 9 - 1);
                grid.get(&c)
                    .is_some_and(|l| l.iter().any(|&j| out[j].p.distance(t.p) < gap))
            });
            if busy {
                continue;
            }
            grid.entry(k).or_default().push(out.len());
        }
        out.push(t);
    }
    out
}

pub(super) fn run(s: &mut Scene, source: &str, name: &str, rest: &[&str]) -> Res<()> {
    id(name)?;
    let mut keys = vec![
        "on", "count", "scale", "gap", "tilt", "sink", "seed", "keep", "level", "face", "along",
        "side", "set",
    ];
    keys.extend(RULES);
    let mut o = Options::parse(rest, &keys)?;
    let on = o.take("on").ok_or("scatter needs on=SURFACE")?;
    let count = o
        .count("count", 1, 20_000)?
        .ok_or("scatter needs count=N")?;
    let scale = o.take("scale");
    let [mut small, mut big] = match scale {
        None => [0.85, 1.2],
        Some(v) if v.contains(',') => crate::parse::split::<2>(v, "scale")?,
        Some(v) => [crate::parse::number(v, "scale")?; 2],
    };
    if !(small > 1e-3 && big >= small && big < 1e3) {
        return Err("scale=SMALL,LARGE".into());
    }
    let tilt = o.number("tilt", 0., 1.)?;
    let sink = o.number("sink", -100., 100.)?.unwrap_or(0.);
    let seed = o.count("seed", 0, 1 << 30)?.unwrap_or(1) as u32;
    let level = o.toggle("level")?;
    let face = o.take("face");
    let along = o.take("along");
    // A rim of cliffs or trees closes a map.
    let rim = along == Some("edge");
    let along = match along {
        Some("edge") => {
            let (lo, hi) = (s.selected(on)?.iter())
                .filter_map(|d| d.1.world_bounds())
                .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
                .ok_or("scatter needs a ground")?;
            Some(Way::ring(lo.truncate(), hi.truncate()))
        }
        along => along.map(|v| Way::read(v, 4.)).transpose()?,
    };
    let side = o.take("side").unwrap_or("both");
    if !["both", "left", "right"].contains(&side) {
        return Err("side=both|left|right".into());
    }
    let set = o
        .number("set", -100., 1e3)?
        .unwrap_or(if rim { 0. } else { 1.2 });
    let sloped = o.get("slope").is_some();
    let keep = o.toggle("keep")?.unwrap_or(false);
    let mut rule = Rule::read(s, &mut o, on)?;
    // Each source is a list of parts around one foot.
    struct Source {
        parts: Vec<(String, String, Object)>,
        foot: Vec3,
        wide: f32,
        half: Vec2,
        /// Stands on a level floor.
        house: bool,
        /// The outline of what touches the ground, seen from the foot.
        base: Vec<Vec3>,
        tall: f32,
        /// Parts to put down themselves, before any copy.
        own: Vec<String>,
    }
    let mut sources = vec![];
    for id in source.split(',') {
        let draws = s.selected(id)?;
        let (lo, hi) = draws
            .iter()
            .filter_map(|(_, d)| d.world_bounds())
            .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
            .ok_or("scatter needs geometry")?;
        let stem = id.trim_end_matches('*').trim_end_matches('.');
        let parts: Vec<_> = draws
            .iter()
            .map(|(part, _)| {
                let root = s.linked.get(part).unwrap_or(part).clone();
                let tail = part.strip_prefix(stem).unwrap_or(part);
                (
                    root,
                    tail.trim_start_matches('.').to_owned(),
                    s.objects[part].clone(),
                )
            })
            .collect();
        if parts.iter().any(|p| s.rig.has_pins(&p.0)) {
            return Err(format!("{id} is bound to a skeleton, scatter plain parts"));
        }
        let house = level.unwrap_or_else(|| site::level_base(&draws, lo, hi));
        let mid = match &parts[..] {
            [one] if !house => one.2.position,
            _ => (lo + hi) * 0.5,
        };
        let used = |id: &String| {
            s.linked.contains_key(id)
                || s.linked.values().any(|root| root == id)
                || s.attachments.contains_key(id)
        };
        let foot = mid.with_z(lo.z);
        let base = if house {
            vec![]
        } else {
            base(&draws, foot, hi.z - lo.z)
        };
        let own: Vec<String> = draws.into_iter().map(|d| d.0).collect();
        let own = if keep || own.iter().any(used) {
            vec![]
        } else {
            own
        };
        sources.push(Source {
            own,
            parts,
            foot,
            base,
            tall: hi.z - lo.z,
            wide: (hi - lo).truncate().max_element(),
            half: 0.5 * (hi - lo).truncate(),
            house,
        });
    }
    let houses = sources.iter().any(|s| s.house);
    if houses && scale.is_none() {
        (small, big) = (1., 1.);
    }
    if houses && !sloped {
        rule.steep = 24f32.to_radians().cos();
    }
    let tilt = tilt.unwrap_or(if houses { 0. } else { 0.15 });
    let wide = sources.iter().map(|s| s.wide).fold(0., f32::max);
    let round = sources.iter().map(|s| s.half.length()).fold(0., f32::max) * big;
    let given = o.number("gap", 0., 1e4)?;
    let gap = given.unwrap_or(if houses {
        2. * round + 1.
    } else {
        0.55 * wide * big
    });
    let ground = Ground::new(s, on)?;
    let mut dice = Dice::new(seed, 1213);
    let own: Vec<String> = sources.iter().flat_map(|s| s.own.clone()).collect();
    let site = match rule.careful || houses {
        true => Some(site(s, &ground, on, &own)?),
        false => None,
    };
    let aim = match face {
        None => None,
        Some("path") => Some(None),
        Some(v) => Some(Some(Vec2::from(crate::parse::split::<2>(v, "face")?))),
    };
    // Where to stand, which source, and the way its front looks.
    let mut spots: Vec<(Spot, usize, Option<Vec2>)> = vec![];
    if let Some(way) = &along {
        let sides: &[f32] = match side {
            _ if rim => &[1.],
            "left" => &[1.],
            "right" => &[-1.],
            _ => &[1., -1.],
        };
        let tree = Tree::new(&ground.items)?;
        let top = ground.items.iter().filter_map(Draw::world_bounds);
        let top = top.map(|b| b.1.z).fold(f32::MIN, f32::max) + 1.;
        // A short row stands in the middle of its way.
        let step = |src: &Source| {
            let usual = match src.house {
                // Shoulder to shoulder, whatever size each one gets.
                _ if rim => src.half.x * (0.7 * (small + big) - 2. * big),
                true => 2.5,
                false => src.wide,
            };
            (2. * src.half.x * big + given.unwrap_or(usual)).max(0.1 * src.wide)
        };
        let usual = sources.iter().map(&step).sum::<f32>() / sources.len() as f32;
        let needs = count.div_ceil(sides.len()) as f32 * usual;
        let start = match rim {
            true => 0.,
            false => (0.5 * (way.long() - needs)).max(0.),
        };
        let mut runs = vec![start; sides.len()];
        let mut last = usize::MAX;
        while spots.len() < count {
            let i = usize::from(runs.len() > 1 && runs[1] < runs[0]);
            let (hand, run) = (sides[i], runs[i]);
            if run >= way.long() {
                break;
            }
            // Not the same house next door.
            let mut k = (dice.next() * sources.len() as f32) as usize % sources.len();
            if k == last && sources.len() > 1 {
                k = (k + 1) % sources.len();
            }
            let src = &sources[k];
            let half = src.half * big;
            let (p, dir) = way.point(run + half.x);
            let out = dir.perp() * hand;
            let p = p + out * (way.half + set + half.y);
            let foot = Foot {
                center: p,
                half,
                turn: out.perp() * -1.,
            };
            let hit = tree.cast(&ground.items, p.extend(top), Vec3::NEG_Z, f32::INFINITY);
            let spot = hit.map(|h| Spot {
                p: p.extend(top - h.distance),
                n: h.normal,
            });
            let fits = spot.as_ref().is_some_and(|t| {
                if rim {
                    // The road leaves the map through a gap.
                    let road = rule
                        .path
                        .as_ref()
                        .map_or(f32::MAX, |w| w.near(p).0 - w.half);
                    let taken = |s: &Site| !s.allows(p, 0.2 * src.wide);
                    return road > 1.1 * half.x && !site.as_ref().is_some_and(taken);
                }
                t.n.z >= rule.steep
                    && site.as_ref().is_none_or(|s| {
                        if src.house {
                            s.holds(&foot, 0.3)
                        } else {
                            s.allows(p, 0.3 * src.wide)
                        }
                    })
                    // The inside of a bend has less room.
                    && spots.iter().all(|o| {
                        let far = o.0.p.truncate().distance(p);
                        far > 0.9 * (half.x + sources[o.1].half.x * big)
                    })
            });
            match spot.filter(|_| fits) {
                Some(t) => {
                    spots.push((t, k, Some(if rim { out } else { -out })));
                    last = k;
                    runs[i] += step(src);
                }
                None => runs[i] += 1f32.max(0.1 * step(src)),
            }
        }
    } else {
        let room = if houses { 0.8 * round } else { 0.35 * wide };
        let list = spread(
            &ground,
            &rule,
            site.as_ref().filter(|_| rule.careful),
            count,
            [gap, 0.35 * wide, room],
            &mut dice,
        );
        let first: Vec<usize> = (0..sources.len())
            .filter(|&k| !sources[k].own.is_empty())
            .collect();
        for (i, t) in list.into_iter().enumerate() {
            let k = first
                .get(i)
                .copied()
                .unwrap_or_else(|| (dice.next() * sources.len() as f32) as usize % sources.len());
            spots.push((t, k, None));
        }
    }
    if spots.is_empty() {
        return Err(format!(
            "no place on {on} fits. Loosen slope=, gap= ({gap:.2} m), height=, clear= or path="
        ));
    }
    let mut tris = 0;
    let mut waiting: Vec<bool> = sources.iter().map(|s| !s.own.is_empty()).collect();
    let mut placed = vec![];
    let mut pads = vec![];
    for (mut t, k, look) in spots {
        let src = &sources[k];
        let first = std::mem::take(&mut waiting[k]);
        let size = if first { 1. } else { dice.span(small, big) };
        let q = t.p.truncate();
        let toward = |p: Vec2| (p - q).normalize_or_zero();
        let look = match (&aim, look) {
            (Some(Some(p)), _) => Some(toward(*p)),
            (_, Some(d)) => Some(d),
            (Some(None), _) | (None, None)
                if rule.path.is_some() && (src.house || aim.is_some()) =>
            {
                Some(toward(rule.path.as_ref().unwrap().near(q).1))
            }
            (None, None) if src.house => match &rule.balls[..] {
                [(c, _)] => Some(toward(c.truncate())),
                _ => Some(Vec2::NEG_Y),
            },
            _ => None,
        };
        // The front of a part looks along -Y.
        let angle = match look.filter(|d| *d != Vec2::ZERO) {
            Some(d) => {
                d.perp().to_angle()
                    + if along.is_some() {
                        0.
                    } else {
                        dice.span(-0.1, 0.1)
                    }
            }
            None if first => 0.,
            None => dice.span(0., TAU),
        };
        if src.house {
            let foot = Foot {
                center: q,
                half: src.half * size,
                turn: Vec2::from_angle(angle),
            };
            let Some([_, _, z]) = site.as_ref().and_then(|s| s.under(&foot)) else {
                waiting[k] |= first;
                continue;
            };
            t.p.z = z;
            pads.push((foot, z));
        }
        placed.push((t, k, size, angle, first));
    }
    if placed.is_empty() {
        return Err(format!("{on} is too small or too steep for {source}"));
    }
    if level != Some(false) && !pads.is_empty() {
        let ids: Vec<String> = s.selected(on)?.into_iter().map(|d| d.0).collect();
        site::level(s, &ids, &pads)?;
    }
    let made = placed.len();
    let mut own = 0;
    let tree = Tree::new(&ground.items)?;
    let top = ground.items.iter().filter_map(Draw::world_bounds);
    let top = top.map(|b| b.1.z).fold(f32::MIN, f32::max) + 1.;
    for (i, (t, k, size, angle, first)) in placed.into_iter().enumerate() {
        let src = &sources[k];
        let up = Vec3::Z.lerp(t.n, tilt).normalize_or(Vec3::Z);
        let turn = Quat::from_rotation_arc(Vec3::Z, up) * Quat::from_rotation_z(angle);
        // On a slope it goes in until its lower side touches as well.
        let gap = (src.base.iter())
            .filter_map(|b| {
                let p = t.p + turn * (*b * size);
                let hit = tree.cast(&ground.items, p.with_z(top), Vec3::NEG_Z, f32::INFINITY)?;
                Some(p.z - (top - hit.distance))
            })
            .fold(0., f32::max);
        let sink = sink + gap.min(0.3 * src.tall * size);
        let set = |o: &mut Object| {
            o.position = t.p - up * sink + turn * ((o.position - src.foot) * size);
            o.rotation = turn * o.rotation;
            o.scale *= size;
        };
        if first {
            own += 1;
            for id in &src.own {
                let o = Arc::make_mut(&mut s.objects).get_mut(id).unwrap();
                set(o);
                tris += o.tris();
            }
            continue;
        }
        for (root, tail, o) in &src.parts {
            let label = match tail.as_str() {
                "" => format!("{name}.{}", i + 1),
                tail => format!("{name}.{}.{tail}", i + 1),
            };
            let mut o = o.clone();
            o.sockets = Default::default();
            set(&mut o);
            tris += o.tris();
            s.insert(&label, o)?;
            Arc::make_mut(&mut s.linked).insert(label, root.clone());
        }
    }
    let short = if made < count {
        format!(" ({count} asked, no more room with gap={gap:.2})")
    } else {
        String::new()
    };
    s.audit.take();
    let with = if own > 0 {
        format!(", {own} of them the source itself")
    } else {
        String::new()
    };
    say(format!(
        "scatter {name}: {made}{short} on {on}{with}, {tris} triangles"
    ));
    Ok(())
}

pub(super) fn grass(s: &mut Scene, name: &str, rest: &[&str]) -> Res<()> {
    let mut keys = vec!["on", "count", "tint", "seed", "flowers"];
    keys.extend(RULES);
    // Here height is the length of a blade.
    let mut o = Options::parse(rest, &keys)?;
    let on = o.take("on").ok_or("grass needs on=SURFACE")?;
    let ground = Ground::new(s, on)?;
    let count = o.count("count", 1, 60_000)?.unwrap_or(2000);
    let tall = o.number("height", 1e-3, 50.)?.unwrap_or(0.3);
    let seed = o.count("seed", 0, 1 << 30)?.unwrap_or(1) as u32;
    let color = tint(&mut o)?.unwrap_or(vec3(0.12, 0.22, 0.035));
    let flowers = o.number("flowers", 0., 1.)?.unwrap_or(0.04);
    let rule = Rule::read(s, &mut o, on)?;
    let mut dice = Dice::new(seed, 4241);
    let site = rule
        .careful
        .then(|| site(s, &ground, on, &[]))
        .transpose()?;
    let room = [0., 0.3 * tall, 0.3 * tall];
    let mut spots = spread(&ground, &rule, site.as_ref(), count, room, &mut dice);
    // Drawn looks keep blades with a clean outline.
    let drawn = matches!(
        s.style,
        Some(
            style::Style::Cartoon
                | style::Style::LowPoly
                | style::Style::Psx
                | style::Style::Voxel
                | style::Style::Pixel
        )
    );
    if spots.is_empty() {
        return Err(format!(
            "no place on {on} fits. Loosen slope=, clear= or path="
        ));
    }
    let made = spots.len();
    let fine = made * 9 <= 20_000;
    let each = match (drawn, fine) {
        (true, true) => 9,
        (true, false) => 3,
        (false, true) => 8,
        (false, false) => 4,
    };
    // One mesh per 20 000 triangles, cut along the longer side.
    let chunks = (made * each).div_ceil(20_000);
    let (lo, hi) = spots
        .iter()
        .fold((Vec3::MAX, Vec3::MIN), |a, t| (a.0.min(t.p), a.1.max(t.p)));
    let axis = usize::from((hi - lo).y > (hi - lo).x);
    spots.sort_by(|a, b| a.p[axis].total_cmp(&b.p[axis]));
    let key = color.to_array().map(f32::to_bits).into_iter();
    let key = key.fold(u32::from(drawn), |a, b| mix32(a ^ b));
    let mat = foliage::shared(s, format!("grass_{key:08x}"), || {
        if drawn { blades(color) } else { tufts(color) }
    });
    for (k, part) in spots.chunks(made.div_ceil(chunks)).enumerate() {
        let origin = part.iter().map(|t| t.p).sum::<Vec3>() / part.len() as f32;
        let mut b = Build::default();
        for t in part {
            let size = tall * dice.span(0.6, 1.25);
            let turn = dice.span(0., TAU);
            if !drawn {
                let bloom = dice.next() < flowers;
                let kind = if bloom {
                    3
                } else {
                    dice.span(0., 2.99) as usize
                };
                let cell = vec2((kind % 2) as f32, (kind / 2) as f32) * 0.5;
                for i in 0..each / 4 {
                    let a = turn + i as f32 * 1.4;
                    let n = vec3(a.cos(), a.sin(), 0.);
                    let up = (t.n * 0.6 + Vec3::Z + dice.ball() * 0.18).normalize_or(Vec3::Z);
                    let uv = [cell + 0.008, cell + 0.492];
                    let size = vec2(1.15, 1.) * size * if bloom { 1.25 } else { 1. };
                    let foot = t.p - origin - up * 0.03 * size.y;
                    foliage::card(&mut b, foot, up, n, size, uv, t.n * 1.5);
                }
                continue;
            }
            for i in 0..3 {
                let a = turn + i as f32 * 2.1 + dice.span(-0.4, 0.4);
                let out = vec3(a.cos(), a.sin(), 0.);
                let side = vec3(-a.sin(), a.cos(), 0.);
                let foot = t.p - origin + out * 0.08 * size;
                let w = 0.075 * size.max(0.4 * tall);
                let lean = dice.span(0.15, 0.55);
                let u = (dice.next() * 4.).floor() * 0.25 + 0.125;
                let n = |s: f32| t.n + side * s * 0.4 + out * 0.15;
                let mut row = |h: f32, w: f32, v: f32| {
                    let p = foot + (Vec3::Z * h + out * lean * h * h) * size;
                    [-1f32, 1.].map(|s| b.point(p + side * s * w, n(s), vec2(u, 1. - v)))
                };
                let a = row(0., w, 0.03);
                let mid = fine.then(|| row(0.55, 0.75 * w, 0.55));
                let tip = b.point(foot + (Vec3::Z + out * lean) * size, n(0.), vec2(u, 0.03));
                match mid {
                    Some(m) => {
                        b.face(a[0], a[1], m[1]);
                        b.face(a[0], m[1], m[0]);
                        b.face(m[0], m[1], tip);
                    }
                    None => b.face(a[0], a[1], tip),
                }
            }
        }
        let label = if chunks == 1 {
            name.to_owned()
        } else {
            format!("{name}.{}", k + 1)
        };
        place(s, &label, b.finish()?, mat.clone(), origin)?;
    }
    say(format!(
        "grass {name}: {made} tufts, {} triangles in {chunks} mesh{}",
        made * each,
        if chunks == 1 { "" } else { "es" }
    ));
    Ok(())
}

/// Four tones of plain blades.
fn blades(color: Vec3) -> Material {
    let m = picture(64, 1., |x, y| {
        let t = 1. - y as f32 / 63.;
        let hue = [
            vec3(1., 1., 1.),
            vec3(1.25, 1.08, 0.8),
            vec3(0.8, 0.95, 1.),
            vec3(1.5, 1.25, 0.7),
        ][x / 16];
        (color * hue * (0.32 + 1.05 * t), 0., 0.8)
    });
    Material {
        maps: Default::default(),
        roughness: 0.8,
        ..m
    }
}
/// Three tufts and one in flower on a sheet with holes.
fn tufts(color: Vec3) -> Material {
    let (side, half) = (512, 256);
    let cells = [(0, 1.), (0, 0.85), (0, 1.15), (3, 1.)];
    let cells: Vec<_> = cells
        .iter()
        .zip(20..)
        .map(|(&(flowers, tone), seed)| {
            let kind = foliage::Twig::Tuft(flowers);
            let leaves = foliage::twig(kind, color * 1.25 * tone, color, true, seed);
            foliage::Sprig::paint((half - 8, half - 4), &leaves, seed)
        })
        .collect();
    foliage::sheet(side, 0.6, |x, y| {
        let (cell, x, y) = (x / half + y / half * 2, x % half, y % half);
        if !(4..half - 4).contains(&x) || y < 4 {
            return (color, 0., 0.7, 0.);
        }
        let (c, h, there) = cells[cell].at(x - 4, y - 4);
        // Blades are darker near the ground.
        let up = 1. - y as f32 / half as f32;
        (c * (0.5 + 0.7 * up), 0.1 * h, 0.65, there)
    })
}

/// How high a surface is at places seen from above.
pub(super) fn heights(s: &Scene, on: &str, spots: &[&str]) -> Res<String> {
    let items: Vec<Draw> = s.selected(on)?.into_iter().map(|d| d.1).collect();
    let tree = Tree::new(&items)?;
    let bounds = items.iter().filter_map(Draw::world_bounds);
    let top = bounds.map(|b| b.1.z).fold(f32::MIN, f32::max) + 1.;
    let mut out = vec![];
    for spot in spots {
        let mut v = spot.split(',').map(|v| v.parse::<f32>());
        let (Some(Ok(x)), Some(Ok(y))) = (v.next(), v.next()) else {
            return Err("ground S x,y x,y ...".into());
        };
        out.push(
            match tree.cast(&items, vec3(x, y, top), Vec3::NEG_Z, f32::INFINITY) {
                Some(hit) => format!("{x},{y},{:.3}", top - hit.distance),
                None => format!("{x},{y} is beside it"),
            },
        );
    }
    Ok(out.join(" "))
}
pub(super) fn drop(s: &mut Scene, selector: &str, rest: &[&str]) -> Res<()> {
    let mut o = Options::parse(rest, &["on", "sink", "tilt"])?;
    let on = o.take("on").ok_or("drop needs on=SURFACE")?;
    let sink = o.number("sink", -100., 100.)?.unwrap_or(0.);
    let tilt = o.number("tilt", 0., 1.)?.unwrap_or(0.);
    let grounds: Vec<(String, Draw)> = s.selected(on)?;
    let mut picked = s.selected(selector)?;
    // Fruit stays on its tree.
    let ids: Vec<String> = picked.iter().map(|p| p.0.clone()).collect();
    picked.retain(|(id, _)| {
        let tree = id.strip_suffix(".fruit");
        tree.is_none_or(|t| !ids.iter().any(|i| i == t))
    });
    let items: Vec<Draw> = grounds
        .iter()
        .filter(|(id, _)| picked.iter().all(|p| p.0 != *id))
        .map(|d| d.1.clone())
        .collect();
    if items.is_empty() {
        return Err("on= must name another object".into());
    }
    let tree = Tree::new(&items)?;
    let top = items
        .iter()
        .filter_map(Draw::world_bounds)
        .map(|b| b.1.z)
        .fold(f32::MIN, f32::max);
    let (mut moved, mut missed) = (0, vec![]);
    for (id, d) in &picked {
        let Some((lo, hi)) = d.world_bounds() else {
            continue;
        };
        if s.attachments.contains_key(id) {
            return Err(format!("unsnap {id} before dropping it"));
        }
        let mid = (lo + hi) * 0.5;
        let from = mid.with_z(top.max(hi.z) + 1.);
        let Some(hit) = tree.cast(&items, from, Vec3::NEG_Z, f32::INFINITY) else {
            missed.push(id.as_str());
            continue;
        };
        let floor = from.z - hit.distance;
        let turn = Quat::from_rotation_arc(
            Vec3::Z,
            Vec3::Z.lerp(hit.normal, tilt).normalize_or(Vec3::Z),
        );
        let foot = mid.with_z(lo.z);
        let objects = Arc::make_mut(&mut s.objects);
        for id in [id.clone(), format!("{id}.fruit")] {
            if let Some(o) = objects.get_mut(&id) {
                o.position = mid.with_z(floor - sink) + turn * (o.position - foot);
                o.rotation = turn * o.rotation;
            }
        }
        moved += 1;
    }
    s.audit.take();
    if moved == 0 {
        return Err(format!("{on} is not below {selector}"));
    }
    let rest = if missed.is_empty() {
        String::new()
    } else {
        format!(". Not above it: {}", missed.join(" "))
    };
    say(format!("drop: {moved} parts on {on}{rest}"));
    Ok(())
}

/// A group set down as one thing: a house, a stall, a statue on its base.
/// The outermost points of the lowest slice of a thing, seen from its foot.
fn base(draws: &[(String, Draw)], foot: Vec3, tall: f32) -> Vec<Vec3> {
    let mut far = [(f32::MIN, Vec3::ZERO); 12];
    for (_, d) in draws {
        for p in &d.mesh.positions {
            let p = d.matrix.transform_point3((*p).into()) - foot;
            if p.z > 0.04 * tall {
                continue;
            }
            for (i, f) in far.iter_mut().enumerate() {
                let out = p.truncate().dot(Vec2::from_angle(i as f32 * TAU / 12.));
                if out > f.0 {
                    *f = (out, p);
                }
            }
        }
    }
    far.into_iter()
        .filter(|f| f.0 > f32::MIN)
        .map(|f| f.1)
        .collect()
}
pub(super) fn settle(s: &mut Scene, selector: &str, rest: &[&str]) -> Res<()> {
    let mut o = Options::parse(rest, &["on", "at", "turn", "level", "sink"])?;
    let picked = s.selected(selector)?;
    let ids: Vec<String> = picked.iter().map(|p| p.0.clone()).collect();
    if let Some(id) = ids.iter().find(|id| s.attachments.contains_key(*id)) {
        return Err(format!("unsnap {id} before settling it"));
    }
    let bounds = picked.iter().filter_map(|(_, d)| d.world_bounds());
    let (lo, hi) = bounds
        .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
        .ok_or("settle needs geometry")?;
    let foot = ((lo + hi) * 0.5).with_z(lo.z);
    let turn = o.number("turn", -3600., 3600.)?.unwrap_or(0.).to_radians();
    let sink = o.number("sink", -100., 100.)?.unwrap_or(0.);
    let level = o.toggle("level")?.unwrap_or(true);
    let mut to = foot;
    if let Some(v) = o.take("at") {
        to = match crate::parse::split::<2>(v, "at") {
            Ok(p) => Vec2::from(p).extend(foot.z),
            Err(_) => crate::parse::split::<3>(v, "at")?.into(),
        };
    }
    let mut told = String::new();
    if let Some(on) = o.take("on") {
        let carries: Vec<String> = s.selected(on)?.into_iter().map(|d| d.0).collect();
        if carries.iter().any(|id| ids.contains(id)) {
            return Err("on= must name another object".into());
        }
        let ground = Ground::new(s, on)?;
        let site = Site::new(s, &ground.items, &|_| true)?;
        let pad = Foot {
            center: to.truncate(),
            half: 0.5 * (hi - lo).truncate(),
            turn: Vec2::from_angle(turn),
        };
        let [low, high, z] = site
            .under(&pad)
            .ok_or_else(|| format!("{selector} would stick out over the edge of {on}"))?;
        to.z = z;
        if level {
            site::level(s, &carries, &[(pad, z)])?;
            told = format!(", {on} leveled below it ({:.2} m of slope)", high - low);
        }
    }
    let turn = Quat::from_rotation_z(turn);
    let objects = Arc::make_mut(&mut s.objects);
    for id in &ids {
        let o = objects.get_mut(id).unwrap();
        o.position = to - Vec3::Z * sink + turn * (o.position - foot);
        o.rotation = turn * o.rotation;
    }
    s.audit.take();
    say(format!(
        "settle: {} parts at {:.2},{:.2},{:.2}{told}",
        ids.len(),
        to.x,
        to.y,
        to.z
    ));
    Ok(())
}

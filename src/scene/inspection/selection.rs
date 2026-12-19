//! Store actual hit triangles and barycentric coordinates. Never resolve a
//! saved mark by repicking its old pixel from a possibly different camera.
use super::*;

const MAX_FACES: usize = 65_536;
const MAX_OBJECTS_PER_MARK: usize = 256;

#[derive(Debug, Clone)]
pub(crate) struct Anchor {
    pub object: String,
    pub face: u32,
    pub b: f32,
    pub c: f32,
    pub signature: String,
}
/// Display slots can split at material boundaries. Smooth skinning on a
/// mirrored object also reverses triangle winding. Store the source winding
/// and convert to the actual draw only when evaluating or sampling a pin.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Attachment {
    slot: usize,
    face: u32,
    indices: [u32; 3],
    bias: u32,
}
impl Attachment {
    fn reversed(&self, items: &[Draw]) -> Res<bool> {
        let d = items.get(self.slot).ok_or("stale draw index")?;
        let v = d
            .mesh
            .indices
            .as_chunks::<3>()
            .0
            .get(self.face as usize)
            .ok_or("surface is hidden or posed topology changed")?
            .map(|v| v + self.bias);
        if v == self.indices {
            return Ok(false);
        }
        let [a, b, c] = self.indices;
        if v == [a, c, b] {
            return Ok(true);
        }
        Err("posed triangle no longer maps to its source".into())
    }
    fn vertices(&self, items: &[Draw]) -> Res<[Vec3; 3]> {
        self.reversed(items)?;
        Ok(self
            .indices
            .map(|i| vertex(&items[self.slot], i - self.bias)))
    }
}
impl Anchor {
    pub(super) fn from_hit(s: &Scene, world: &World, hit: Sample) -> Res<Self> {
        let slot = hit.slot as usize;
        let name = &world.names[slot];
        let mesh = &s.get(name)?.mesh;
        let (_, first, bias) = world.ranges[slot];
        let face = first + hit.face as usize;
        let indices = *mesh
            .indices
            .as_chunks::<3>()
            .0
            .get(face)
            .ok_or("surface has no source triangle")?;
        let at = Attachment {
            slot,
            face: hit.face,
            indices,
            bias: bias as u32,
        };
        let (b, c) = if at.reversed(&world.items)? {
            (hit.c, hit.b)
        } else {
            (hit.b, hit.c)
        };
        let b = b.clamp(0., 1.);
        let c = c.clamp(0., 1. - b);
        Ok(Self {
            object: name.to_owned(),
            face: face as u32,
            b,
            c,
            signature: geometry_key(mesh),
        })
    }
    fn sample(&self, at: Attachment, items: &[Draw]) -> Res<Sample> {
        let (b, c) = if at.reversed(items)? {
            (self.c, self.b)
        } else {
            (self.b, self.c)
        };
        Ok(Sample {
            slot: at.slot as u32,
            face: at.face,
            b,
            c,
            distance: 0.,
        })
    }
    pub(super) fn locate(&self, s: &Scene, ranges: &[(usize, usize, usize)]) -> Res<Attachment> {
        let source = slot(s, &self.object)?;
        let mesh = &s.get(&self.object)?.mesh;
        let Some(&indices) = mesh.indices.as_chunks::<3>().0.get(self.face as usize) else {
            return Err("triangle missing from source".into());
        };
        let (slot, &(_, first, bias)) = ranges
            .iter()
            .enumerate()
            .filter(|(_, r)| r.0 == source && r.1 <= self.face as usize)
            .max_by_key(|(_, r)| r.1)
            .ok_or("missing source draw")?;
        Ok(Attachment {
            slot,
            face: self.face - first as u32,
            indices,
            bias: bias as u32,
        })
    }
    pub fn slot(&self, s: &Scene) -> Res<Attachment> {
        if geometry_key(&s.get(&self.object)?.mesh) != self.signature {
            return Err(format!(
                "stale reference on {}, repick after geometry changed",
                self.object
            ));
        }
        self.locate(s, &s.topology_draw_ranges())
    }
    pub fn position(&self, s: &Scene, items: &[Draw]) -> Res<Vec3> {
        self.evaluated(self.slot(s)?, items)
    }
    pub fn evaluated(&self, at: Attachment, items: &[Draw]) -> Res<Vec3> {
        Ok(self.sample(at, items)?.pos(&items[at.slot]))
    }
    pub fn json(&self) -> Value {
        json!({"object":self.object,"face":self.face,
            "barycentric":[1.-self.b-self.c,self.b,self.c],"geometry":self.signature})
    }
}
fn slot(s: &Scene, id: &str) -> Res<usize> {
    s.objects
        .keys()
        .position(|name| name == id)
        .ok_or_else(|| format!("stale reference, missing {id}"))
}

#[derive(Debug, Clone)]
struct Part {
    signature: String,
    faces: Vec<u32>,
}

#[derive(Debug, Clone)]
pub(super) struct Mark {
    pub anchor: Anchor,
    pub kind: String,
    pub note: String,
    parts: BTreeMap<String, Part>,
    edge: Option<usize>,
}
impl Mark {
    pub fn point(a: Anchor, note: &str) -> Self {
        let part = Part {
            signature: a.signature.clone(),
            faces: vec![a.face],
        };
        let parts = BTreeMap::from([(a.object.clone(), part)]);
        Self {
            anchor: a,
            kind: "point".into(),
            note: note.into(),
            parts,
            edge: None,
        }
    }
    pub fn count(&self) -> usize {
        self.parts.values().map(|p| p.faces.len()).sum()
    }
    pub fn surface(&self, s: &Scene, world: &World) -> Res<(Sample, Vec2, bool)> {
        self.validate(s)?;
        let at = self.anchor.locate(s, &world.ranges)?;
        let hit = self.anchor.sample(at, &world.items)?;
        let point = hit.pos(&world.items[at.slot]);
        if !world.active[at.slot] || !world.keeps(point) {
            return Err("mark is outside the inspection section".into());
        }
        let xy = world
            .projection
            .project(point)
            .ok_or("mark is behind this camera")?
            .truncate();
        Ok((hit, xy, visible(world, at.slot, point)))
    }
    pub fn references(&self) -> usize {
        self.parts.len()
    }
    pub fn memory(&self) -> usize {
        self.count() * 4 + self.references() * 256 + 512
    }
    pub fn validate(&self, s: &Scene) -> Res<()> {
        for (name, part) in &self.parts {
            let mesh = &s.get(name)?.mesh;
            if geometry_key(mesh) != part.signature {
                return Err(format!(
                    "stale reference on {name}, repick after geometry changed"
                ));
            }
        }
        Ok(())
    }
    pub fn info(&self, s: &Scene, items: &[Draw], p: Option<Projection>) -> Res<Value> {
        self.validate(s)?;
        let at = self.anchor.locate(s, &s.topology_draw_ranges())?;
        let point = self.anchor.evaluated(at, items)?;
        let draw = &items[at.slot];
        let indices = at.indices;
        let edge = self.edge.map(|i| [indices[i], indices[(i + 1) % 3]]);
        Ok(
            json!({"status":"valid","kind":self.kind,"note":self.note,"anchor":self.anchor.json(),
            "world_m":point.to_array(),"pixel":p.and_then(|p|p.project(point)).map(|q|[q.x,q.y]),
            "uv":self.anchor.sample(at,items)?.uv(draw).to_array(),"vertices":indices,"edge":edge,
            "features":features(s,&self.anchor.object,draw)?,
            "face_count":self.count(),"objects":self.parts.keys().collect::<Vec<_>>()}),
        )
    }
    pub fn page(&self, offset: usize) -> Value {
        let entries: Vec<_> = self
            .parts
            .iter()
            .flat_map(|(id, p)| p.faces.iter().map(move |f| json!([id, f])))
            .skip(offset)
            .take(128)
            .collect();
        json!({"offset":offset,"total":self.count(),"faces":entries})
    }
    pub fn measure(&self, s: &Scene, items: &[Draw], other: Option<&Mark>) -> Res<Value> {
        self.validate(s)?;
        let ranges = s.topology_draw_ranges();
        let at = self.anchor.locate(s, &ranges)?;
        let point = self.anchor.evaluated(at, items)?;
        let mut area = 0f64;
        let mut measured = 0;
        let names = s.objects.keys().collect::<Vec<_>>();
        for ((slot, first, _), draw) in ranges.iter().copied().zip(items) {
            let Some(part) = self.parts.get(names[slot]) else {
                continue;
            };
            let begin = part.faces.partition_point(|&i| (i as usize) < first);
            for &face in &part.faces[begin..] {
                let local = face as usize - first;
                if local >= draw.mesh.indices.len() / 3 {
                    break;
                }
                let [a, b, c] = vertices(draw, local);
                area += 0.5 * (b - a).as_dvec3().cross((c - a).as_dvec3()).length();
                measured += 1;
            }
        }
        if measured != self.count() {
            return Err("selected surface is hidden or its topology changed".into());
        }
        let v = at.vertices(items)?;
        let edge = self.edge.map(|e| v[e].distance(v[(e + 1) % 3]));
        if let Some(mark) = other {
            mark.validate(s)?;
        }
        let target = other.map(|m| m.anchor.position(s, items)).transpose()?;
        Ok(
            json!({"point_m":point.to_array(),"other_m":target.map(|v|v.to_array()),
            "distance_m":target.map(|p|point.distance(p)),"delta_m":target.map(|v|(v-point).to_array()),
            "edge_m":edge,"face_count":self.count(),"selected_triangle_area_m2":area}),
        )
    }

    pub fn mask(&self, s: &Scene, world: &World, hits: &[Sample]) -> Res<Vec<u32>> {
        self.validate(s)?;
        let p = world.projection;
        let at = self.anchor.locate(s, &world.ranges)?;
        let source = world.ranges[at.slot].0;
        let a = self.anchor.evaluated(at, &world.items)?;
        let point = (self.kind == "point" && visible(world, at.slot, a))
            .then(|| p.project(a))
            .flatten()
            .map(|v| v.truncate());
        let vertices = at.vertices(&world.items)?;
        let segment = self.edge.and_then(|e| {
            let (a, b) = (vertices[e], vertices[(e + 1) % 3]);
            Some((a, b, p.project(a)?.truncate(), p.project(b)?.truncate()))
        });
        let parts = world
            .names
            .iter()
            .map(|id| self.parts.get(id))
            .collect::<Vec<_>>();
        Ok(hits
            .iter()
            .enumerate()
            .map(|(i, hit)| {
                if !hit.present() {
                    return 0;
                }
                let pixel = p.pixel(i);
                let slot = hit.slot as usize;
                let (object, first, _) = world.ranges[slot];
                let is_marked = if self.kind == "point" {
                    object == source && point.is_some_and(|v| v.distance_squared(pixel) <= 16.)
                } else if self.kind == "edge" {
                    object == source
                        && segment.is_some_and(|(a, b, x, y)| {
                            let xy = y - x;
                            let closest = x + xy
                                * ((pixel - x).dot(xy) / xy.length_squared().max(1e-10))
                                    .clamp(0., 1.);
                            if pixel.distance_squared(closest) > 2.25 {
                                return false;
                            }
                            // Intersect the closest projected edge point with the
                            // actual 3D line before testing occlusion on this object.
                            let (eye, dir) = p.ray(closest);
                            let cross = (b - a).cross(dir);
                            let t =
                                (eye - a).cross(dir).dot(cross) / cross.length_squared().max(1e-16);
                            visible(world, at.slot, a.lerp(b, t.clamp(0., 1.)))
                        })
                } else {
                    parts[slot].is_some_and(|part| {
                        part.faces.binary_search(&(hit.face + first as u32)).is_ok()
                    })
                };
                if is_marked { 0xffffff } else { 0 }
            })
            .collect())
    }
}

fn visible(world: &World, slot: usize, point: Vec3) -> bool {
    let p = world.projection;
    let Some(q) = p.project(point) else {
        return false;
    };
    if !world.active[slot]
        || !world.keeps(point)
        || q.x < -0.5
        || q.y < -0.5
        || q.x >= p.size.0 as f32 - 0.5
        || q.y >= p.size.1 as f32 - 0.5
    {
        return false;
    }
    let (eye, dir) = p.ray(q.truncate());
    let depth = (point - eye).dot(dir);
    let tolerance = epsilon(point) * 8. + depth.abs() * 8. * f32::EPSILON;
    depth > 0. && world.cast(eye, dir, depth - tolerance).is_none()
}

pub(super) fn features(s: &Scene, name: &str, draw: &Draw) -> Res<Value> {
    let o = s.get(name)?;
    Ok(
        json!({"object":name,"source":s.linked.get(name).map_or(name,String::as_str),
        "material":o.mat,"display_material":draw.mat.name.as_deref().unwrap_or(&o.mat),"rig_bound":s.rig.is_bound(name),"triangles":o.tris()}),
    )
}

pub(super) fn mark<'a>(s: &'a Scene, key: &str) -> Res<&'a Mark> {
    s.inspection
        .marks
        .get(key)
        .map(Arc::as_ref)
        .ok_or_else(|| format!("unknown markup {key:.64}"))
}

pub(super) fn save(s: &mut Scene, key: &str, m: Mark) -> Res<()> {
    id(key)?;
    let marks = &s.inspection.marks;
    if marks.contains_key(key) {
        return Err("markup exists, choose another name or unmarkview".into());
    }
    if marks.len() >= 128
        || marks.values().map(|m| m.count()).sum::<usize>() + m.count() > 262_144
        || marks.values().map(|m| m.references()).sum::<usize>() + m.references() > 4096
    {
        return Err("markup limit (128 marks, 4096 objects, 262144 faces)".into());
    }
    Arc::make_mut(&mut s.inspection)
        .marks
        .insert(key.to_owned(), Arc::new(m));
    Ok(())
}

pub(super) fn note(value: &str) -> Res<&str> {
    if value.len() > 160 || value.chars().any(char::is_control) {
        return Err("note up to 160 bytes".into());
    }
    Ok(value)
}

pub(super) fn pin(s: &mut Scene, key: &str, args: &[&str]) -> Res<()> {
    let [object, face, b, c, signature, rest @ ..] = args else {
        return Err("pinview id object face b c geometry [note]".into());
    };
    if rest.len() > 1 {
        return Err("one note per pin".into());
    }
    let b = number(b, 0., 1.)?;
    let c = number(c, 0., 1.)?;
    if b + c > 1. {
        return Err("barycentric weights must sum to at most one".into());
    }
    if signature.len() != 64 {
        return Err("pin needs the source geometry fingerprint".into());
    }
    let a = Anchor {
        object: (*object).into(),
        face: count(face, 0, MAX_TRIS - 1)? as u32,
        b,
        c,
        signature: (*signature).into(),
    };
    a.slot(s)?;
    save(
        s,
        key,
        Mark::point(a, note(rest.first().copied().unwrap_or(""))?),
    )
}

pub(super) fn pixel(input: &str, size: (usize, usize)) -> Res<Vec2> {
    let [x, y] = split(input, ',')?;
    Ok(vec2(
        number(x, 0., (size.0 - 1) as f32)?,
        number(y, 0., (size.1 - 1) as f32)?,
    ))
}

fn inside(poly: &[Vec2], p: Vec2) -> bool {
    let mut inside = false;
    let mut a = poly[poly.len() - 1];
    for &b in poly {
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y) {
            inside = !inside;
        }
        a = b;
    }
    inside
}

pub(super) fn pick(s: &Scene, lock: &Lock, kind: &str, args: &[&str]) -> Res<(Mark, World)> {
    let n = args
        .iter()
        .position(|s| s.contains('=') || *s == "through")
        .unwrap_or(args.len());
    let area = match kind {
        "point" | "edge" | "face" if n == 1 => false,
        "region" if n == 2 => true,
        "lasso" if (3..=64).contains(&n) => true,
        _ => {
            return Err(
                "point|edge|face x,y or region x,y x,y or lasso with 3..64 vertices".into(),
            );
        }
    };
    let points = args[..n]
        .iter()
        .map(|v| pixel(v, lock.size()))
        .collect::<Res<Vec<_>>>()?;
    let through = args[n..].iter().filter(|&&v| v == "through").count();
    let tokens = args[n..]
        .iter()
        .copied()
        .filter(|&v| v != "through")
        .collect::<Vec<_>>();
    let opts = options(&tokens, &["layer", "note", "frame"])?;
    if through > 1 || (through == 1 && (!area || opts.contains_key("layer"))) {
        return Err("through applies once to region or lasso with no layer".into());
    }
    let depth = count(opts.get("layer").copied().unwrap_or("0"), 0, 31)?;
    let frame = count(
        opts.get("frame").copied().unwrap_or("0"),
        0,
        lock.frames - 1,
    )?;
    let note = note(opts.get("note").copied().unwrap_or(""))?;
    let (t, phase) = lock.instant(frame);
    let world = World::at(s, lock, t, phase, true)?;
    let mut faces = BTreeMap::<u32, BTreeSet<u32>>::new();
    let mut anchor = None;
    let mut edge = None;
    if !area {
        let mut hit = world
            .pick(points[0], depth)
            .ok_or("no surface at this pixel and layer")?;
        if kind == "edge" {
            let d = &world.items[hit.slot as usize];
            let v = vertices(d, hit.face as usize);
            let p = hit.pos(d);
            let mut best = f32::INFINITY;
            for j in 0..3 {
                let k = (j + 1) % 3;
                let axis = v[k] - v[j];
                let t = ((p - v[j]).dot(axis) / axis.length_squared().max(1e-18)).clamp(0., 1.);
                let dist = p.distance_squared(v[j] + axis * t);
                if dist < best {
                    let mut weights = [0f32; 3];
                    weights[j] = 1. - t;
                    weights[k] = t;
                    hit.b = weights[1];
                    hit.c = weights[2];
                    edge = Some(j);
                    best = dist;
                }
            }
        }
        let (source, first, _) = world.ranges[hit.slot as usize];
        faces
            .entry(source as u32)
            .or_default()
            .insert(hit.face + first as u32);
        anchor = Some(hit);
    } else {
        let lo = points
            .iter()
            .copied()
            .reduce(Vec2::min)
            .unwrap()
            .ceil()
            .as_uvec2();
        let hi = points
            .iter()
            .copied()
            .reduce(Vec2::max)
            .unwrap()
            .floor()
            .as_uvec2();
        if lo.x > hi.x || lo.y > hi.y {
            return Err("empty selection rectangle".into());
        }
        let pixels = (hi.x - lo.x + 1) as usize * (hi.y - lo.y + 1) as usize;
        let rays = if through == 1 { 33 } else { depth + 1 };
        if pixels * rays > 8 * 1024 * 1024 || pixels * points.len() > 64 * 1024 * 1024 {
            return Err("selection too large, use a smaller crop".into());
        }
        let mut count = 0;
        for y in lo.y..=hi.y {
            crate::operation::checkpoint()?;
            for x in lo.x..=hi.x {
                let p = vec2(x as f32, y as f32);
                if kind == "lasso" && !inside(&points, p) {
                    continue;
                }
                let mut layer = 0;
                world.layers(p, rays, |hit| {
                    if through == 1 || layer == depth {
                        anchor.get_or_insert(hit);
                        let (source, first, _) = world.ranges[hit.slot as usize];
                        if faces
                            .entry(source as u32)
                            .or_default()
                            .insert(hit.face + first as u32)
                        {
                            count += 1;
                        }
                    }
                    layer += 1;
                });
                if layer > 32 {
                    return Err("through selection exceeded 32 surfaces, isolate a layer".into());
                }
                if count > MAX_FACES || faces.len() > MAX_OBJECTS_PER_MARK {
                    return Err("selection exceeds 65536 triangles or 256 objects".into());
                }
            }
        }
    }
    let hit = anchor.ok_or("selection misses geometry")?;
    let anchor = Anchor::from_hit(s, &world, hit)?;
    if let Some(side) = &mut edge
        && anchor.locate(s, &world.ranges)?.reversed(&world.items)?
    {
        *side = 2 - *side;
    }
    let mut parts = BTreeMap::new();
    for (slot, triangles) in faces {
        let id = &world.names[slot as usize];
        let signature = geometry_key(&s.get(id)?.mesh);
        parts.insert(
            id.clone(),
            Part {
                signature,
                faces: triangles.into_iter().collect(),
            },
        );
    }
    Ok((
        Mark {
            anchor,
            parts,
            kind: kind.into(),
            edge,
            note: note.into(),
        },
        world,
    ))
}

pub(super) fn markup_info(s: &Scene, name: &str, lock: Option<&Lock>, frame: usize) -> Res<Value> {
    let m = mark(s, name)?;
    if let Err(reason) = m.validate(s) {
        return Ok(json!({"status":"stale","mark":name,"anchor":m.anchor.json(),"reason":reason}));
    }
    let mut out = if let Some(lock) = lock {
        let (time, phase) = lock.instant(frame);
        let world = World::at(s, lock, time, phase, true)?;
        let mut info = m.info(s, &world.items, Some(world.projection))?;
        let at = m.anchor.locate(s, &world.ranges)?;
        let p = m.anchor.evaluated(at, &world.items)?;
        info["visible"] = json!(visible(&world, at.slot, p));
        info
    } else {
        m.info(s, &s.display(0.)?, None)?
    };
    out["mark"] = json!(name);
    Ok(out)
}

//! Deterministic rectangle packing. Preserve accepted placements before
//! allocating changed charts. Density is derived from world and UV area.
use super::*;
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Rect {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    page: u32,
}
impl Rect {
    fn intersects(self, r: Self) -> bool {
        self.page == r.page
            && self.x < r.x + r.w
            && r.x < self.x + self.w
            && self.y < r.y + r.h
            && r.y < self.y + self.h
    }
}
#[derive(Debug, Clone)]
struct Layout {
    size: u32,
    padding: u32,
    tiles: bool,
    placements: Vec<Rect>,
    face_charts: Arc<[usize]>,
    stacked_from: Option<String>,
}
#[derive(Debug, Clone, Default)]
pub(super) struct Packing {
    groups: BTreeMap<String, String>,
    rates: BTreeMap<String, f32>,
    locked: BTreeMap<String, BTreeSet<usize>>,
    layouts: BTreeMap<(String, u32), Layout>,
}
impl Packing {
    pub(super) fn history_cost(&self, next: &Self) -> usize {
        let mut bytes = self.groups.len() * 192
            + self.rates.len() * 128
            + self
                .locked
                .values()
                .map(|s| 128 + s.len() * 32)
                .sum::<usize>();
        for (key, layout) in &self.layouts {
            bytes += 192
                + layout.placements.capacity() * std::mem::size_of::<Rect>()
                + layout.stacked_from.as_ref().map_or(0, String::capacity);
            if !next
                .layouts
                .get(key)
                .is_some_and(|n| Arc::ptr_eq(&layout.face_charts, &n.face_charts))
            {
                bytes += std::mem::size_of_val(layout.face_charts.as_ref());
            }
        }
        bytes
    }
    pub(super) fn invalidate(&mut self, name: &str, slot: u32) {
        self.layouts.remove(&(name.to_owned(), slot));
    }
    pub(super) fn forget(&mut self, name: &str) {
        self.groups.remove(name);
        self.locked.remove(name);
        for channel in 1..=7 {
            self.layouts.remove(&(name.to_string(), channel));
        }
    }
    pub(super) fn contains(&self, name: &str) -> bool {
        self.groups.contains_key(name)
            || self.locked.contains_key(name)
            || (!self.layouts.is_empty()
                && (1..=7).any(|k| self.layouts.contains_key(&(name.to_string(), k))))
    }
}
pub(super) fn group(s: &mut Scene, selector: &str, group: &str, scale: &str) -> Res<()> {
    id(group)?;
    let multiplier = bounded(scale, "density multiplier", 0.01, 100.)?;
    let names = s.select(selector)?;
    let packing = &mut Arc::make_mut(&mut s.texturing).packing;
    packing.rates.insert(group.into(), multiplier);
    for name in names {
        packing.groups.insert(name, group.to_owned());
    }
    Ok(())
}
pub(super) fn reserve(s: &mut Scene, name: &str, island: &str, flag: &str) -> Res<()> {
    let index = island_index(s, name, island, atlas::islands(&s.get(name)?.mesh).1)?;
    let locked = Arc::make_mut(&mut s.texturing)
        .packing
        .locked
        .entry(name.into())
        .or_default();
    match flag {
        "on" => {
            locked.insert(index);
        }
        "off" => {
            locked.remove(&index);
        }
        _ => return Err("uvreserve expects on|off".into()),
    }
    Ok(())
}
#[derive(Clone)]
struct Chart {
    obj: usize,
    index: usize,
    lo: DVec2,
    hi: DVec2,
    uv_area: f64,
    world: f64,
    min_area: f64,
    factor: f64,
    w: u32,
    h: u32,
    duplicate: Option<usize>,
    place: Option<Rect>,
    key: Option<Rect>,
}
struct Settings {
    size: u32,
    pad: u32,
    density: f64,
    set: u32,
    pages: u32,
    keep: bool,
    tiles: bool,
    stack: bool,
}
impl Settings {
    fn parse(args: &[&str]) -> Res<Self> {
        let [size, rate, opts @ ..] = args else {
            return Err("uvpack S size texels_per_mm [options]".into());
        };
        let opts = Options::parse(
            opts,
            &["set", "padding", "mip", "pages", "overlap", "tiles", "keep"],
        )?;
        let size = image_size(size)?;
        let density = bounded(rate, "texels/mm", 0.00001, 1e6)? as f64;
        let mip = opts.uint("mip", 0, 0, 5)?;
        let pad = opts
            .uint("padding", 4, 0, 32)?
            .max(if mip == 0 { 0 } else { 1 << mip });
        if pad * 2 >= size {
            return Err("gutter too large for page".into());
        }
        let stack = match opts.get("overlap").unwrap_or("reject") {
            "reject" => false,
            "identical" => true,
            _ => return Err("overlap expects reject|identical".into()),
        };
        Ok(Self {
            size,
            density,
            pad,
            stack,
            set: opts.uint("set", 1, 1, 7)?,
            pages: opts.uint("pages", 1, 1, 64)?,
            keep: opts.enabled("keep", true)?,
            tiles: opts.enabled("tiles", false)?,
        })
    }
}
struct Page {
    used: Vec<Rect>,
    free: Vec<Rect>,
}
struct Allocator {
    size: u32,
    pages: Vec<Page>,
    budget: usize,
}
impl Allocator {
    fn new(cfg: &Settings) -> Self {
        let pages = (0..cfg.pages)
            .map(|page| Page {
                used: vec![],
                free: vec![Rect {
                    x: 0,
                    y: 0,
                    w: cfg.size,
                    h: cfg.size,
                    page,
                }],
            })
            .collect();
        Self {
            size: cfg.size,
            pages,
            budget: 40_000_000,
        }
    }
    fn occupy(&mut self, r: Rect) -> Res<()> {
        let page = &mut self.pages[r.page as usize];
        self.budget = self
            .budget
            .checked_sub(page.used.len() + page.free.len())
            .ok_or("packing work limit, reduce chart count")?;
        if r.x + r.w > self.size
            || r.y + r.h > self.size
            || page.used.iter().any(|q| q.intersects(r))
        {
            return Err("conflicting reserved placements".into());
        }
        page.used.push(r);
        let mut next = Vec::new();
        for q in page.free.drain(..) {
            if !r.intersects(q) {
                next.push(q);
                continue;
            }
            // Disjoint guillotine fragments around an existing placement.
            if r.y > q.y {
                next.push(Rect { h: r.y - q.y, ..q })
            }
            if r.y + r.h < q.y + q.h {
                next.push(Rect {
                    y: r.y + r.h,
                    h: q.y + q.h - r.y - r.h,
                    ..q
                })
            }
            let y = q.y.max(r.y);
            let h = (q.y + q.h).min(r.y + r.h) - y;
            if r.x > q.x {
                next.push(Rect {
                    y,
                    h,
                    w: r.x - q.x,
                    ..q
                })
            }
            if r.x + r.w < q.x + q.w {
                next.push(Rect {
                    x: r.x + r.w,
                    y,
                    h,
                    w: q.x + q.w - r.x - r.w,
                    ..q
                })
            }
        }
        page.free = next;
        Ok(())
    }
    fn allocate(&mut self, w: u32, h: u32) -> Res<Rect> {
        for page in &self.pages {
            self.budget = self
                .budget
                .checked_sub(page.free.len())
                .ok_or("packing work limit, reduce chart count")?;
            if let Some(&q) = page
                .free
                .iter()
                .filter(|q| q.w >= w && q.h >= h)
                .min_by_key(|q| (q.w * q.h, q.y, q.x))
            {
                let result = Rect { w, h, ..q };
                self.occupy(result)?;
                return Ok(result);
            }
        }
        Err(format!(
            "{w}x{h} chart exceeds remaining capacity, raise pages or size, lower density or disable keep"
        ))
    }
}

struct Plan {
    cfg: Settings,
    names: Vec<String>,
    labels: Vec<Vec<usize>>,
    charts: Vec<Chart>,
    report: String,
}
fn plan(s: &Scene, selector: &str, args: &[&str]) -> Res<Plan> {
    let cfg = Settings::parse(args)?;
    let names = s.select(selector)?;
    let mut all = Vec::<Chart>::new();
    let mut labels = Vec::new();
    let mut instances = HashMap::new();
    let mut groups = BTreeSet::new();
    let mut count = 0;
    for (k, name) in names.iter().enumerate() {
        crate::operation::checkpoint()?;
        let o = &s.objects[name];
        let m = &o.mesh;
        count += o.tris();
        if count > 262144 {
            return Err("UV packing exceeds 262144 faces".into());
        }
        let scale = o.scale.abs().as_dvec3();
        let group = s.texturing.packing.groups.get(name);
        let density = cfg.density
            * group.map_or(1., |g| {
                groups.insert(g);
                s.texturing.packing.rates[g] as f64
            });
        let (ids, n) = atlas::islands(m);
        if n + all.len() > 16384 {
            return Err("UV pack exceeds 16384 islands".into());
        }
        let mut charts = (0..n)
            .map(|index| Chart {
                obj: k,
                index,
                lo: DVec2::INFINITY,
                hi: DVec2::NEG_INFINITY,
                uv_area: 0.,
                world: 0.,
                min_area: f64::INFINITY,
                factor: 0.,
                w: 0,
                h: 0,
                duplicate: None,
                place: None,
                key: None,
            })
            .collect::<Vec<_>>();
        for (t, &chart) in m.indices.as_chunks::<3>().0.iter().zip(&ids) {
            let c = &mut charts[chart];
            let [a, b, d] = t.map(|v| Vec2::from(m.uvs[v as usize]).as_dvec2());
            c.lo = c.lo.min(a).min(b).min(d);
            c.hi = c.hi.max(a).max(b).max(d);
            let uv_area = (b - a).perp_dot(d - a).abs() * 0.5;
            if uv_area == 0. {
                return Err(format!("{name}: collapsed UV, unwrap first"));
            }
            c.uv_area += uv_area;
            c.min_area = c.min_area.min(uv_area);
            let [a, b, d] = t.map(|v| Vec3::from(m.positions[v as usize]).as_dvec3() * scale);
            c.world += (b - a).cross(d - a).length() * 0.5;
        }
        let previous = s
            .texturing
            .packing
            .layouts
            .get(&(name.clone(), cfg.set))
            .filter(|p| {
                p.size == cfg.size
                    && p.padding == cfg.pad
                    && p.tiles == cfg.tiles
                    && p.face_charts.as_ref() == ids.as_slice()
            });
        let locked = s.texturing.packing.locked.get(name);
        let original = *instances
            .entry((
                Arc::as_ptr(m),
                o.scale.abs().to_array().map(f32::to_bits),
                &o.mat,
                density.to_bits(),
            ))
            .or_insert(all.len());
        let original = (original < all.len()).then_some(original);
        for mut c in charts {
            c.factor = (c.world / c.uv_area).sqrt() * 1000. * density;
            let span = (c.hi - c.lo) * c.factor;
            if span.max_element() > f64::from(cfg.size - cfg.pad * 2)
                || span.min_element() <= 0.
                || !span.is_finite()
            {
                return Err(format!(
                    "{} needs {:.0}x{:.0} px plus gutter, reduce density",
                    island_name(s, name, c.index),
                    span.x,
                    span.y
                ));
            }
            c.w = (span.x - 1e-6).ceil().max(1.) as u32 + 2 * cfg.pad;
            c.h = (span.y - 1e-6).ceil().max(1.) as u32 + 2 * cfg.pad;
            let prior = previous
                .and_then(|p| p.placements.get(c.index))
                .copied()
                .filter(|r| r.page < cfg.pages && r.w >= c.w && r.h >= c.h);
            if locked.is_some_and(|set| set.contains(&c.index)) && prior.is_none() {
                return Err(format!(
                    "{} reserved island needs its previous area, unlock it or restore matching settings",
                    island_name(s, name, c.index)
                ));
            }
            if cfg.stack {
                c.duplicate = original.map(|base| base + c.index)
            }
            if cfg.keep || locked.is_some_and(|set| set.contains(&c.index)) {
                c.key = prior
            }
            all.push(c);
        }
        labels.push(ids);
    }
    let mut alloc = Allocator::new(&cfg);
    let mut kept = 0;
    let mut stacked = 0;
    let mut order = Vec::new();
    for (i, c) in all.iter_mut().enumerate() {
        if c.duplicate.is_some() {
            stacked += 1;
            continue;
        }
        if let Some(r) = c.key {
            alloc.occupy(r)?;
            kept += 1;
            c.place = Some(r);
        } else {
            order.push(i)
        }
    }
    order.sort_by_key(|&i| std::cmp::Reverse((all[i].h, all[i].w)));
    for i in order {
        let c = &mut all[i];
        c.place = Some(
            alloc
                .allocate(c.w, c.h)
                .map_err(|e| format!("{}: {e}", island_name(s, &names[c.obj], c.index)))?,
        );
    }
    let mut occupied = 0.;
    let mut under = 0;
    let mut small = Vec::new();
    let mut pages = 0;
    for i in 0..all.len() {
        if let Some(old) = all[i].duplicate {
            all[i].place = all[old].place;
            continue;
        }
        let c = &all[i];
        let scale = c.factor * c.factor;
        occupied += c.uv_area * scale;
        if c.min_area * scale < 1. {
            under += 1;
            if small.len() < 8 {
                small.push(island_name(s, &names[c.obj], c.index));
            }
        }
        pages = pages.max(c.place.unwrap().page + 1);
    }
    let coverage = 100. * occupied / (pages as f64 * cfg.size as f64 * cfg.size as f64);
    let report = format!(
        "pages={pages} islands={} area_coverage={coverage:.3}% under_resolved_islands={under} first_small={small:?} gutter={} groups={} reserved_or_kept={kept} stacked={stacked} channel={} tiles={}",
        all.len(),
        cfg.pad,
        groups.len(),
        cfg.set,
        cfg.tiles
    );
    Ok(Plan {
        cfg,
        names,
        labels,
        charts: all,
        report,
    })
}

pub(super) fn budget(s: &Scene, selector: &str, args: &[&str]) -> Res<String> {
    let plan = plan(s, selector, args)?;
    let mut draft = s.clone();
    install(&mut draft, selector, plan)
}
pub(super) fn apply(s: &mut Scene, selector: &str, args: &[&str]) -> Res<()> {
    let plan = plan(s, selector, args)?;
    install(s, selector, plan).map(|_| ())
}
fn install(s: &mut Scene, selector: &str, plan: Plan) -> Res<String> {
    let Plan {
        cfg,
        names,
        labels,
        charts,
        report,
    } = plan;
    let mut start = 0;
    for (name, ids) in names.iter().zip(labels) {
        let count = ids.iter().max().unwrap() + 1;
        let selected = &charts[start..start + count];
        let mut coords = Vec::with_capacity(ids.len() * 3);
        let m = &s.objects[name].mesh;
        for (t, &index) in m.indices.as_chunks::<3>().0.iter().zip(&ids) {
            let chart = &selected[index];
            let rect = chart.place.unwrap();
            let tile = if cfg.tiles {
                DVec2::new((rect.page % 10) as f64, (rect.page / 10) as f64)
            } else {
                DVec2::ZERO
            };
            let origin = DVec2::new((rect.x + cfg.pad) as f64, (rect.y + cfg.pad) as f64);
            let limit = DVec2::new(
                (rect.x + rect.w - cfg.pad) as f64,
                (rect.y + rect.h - cfg.pad) as f64,
            );
            for &v in t {
                let uv = Vec2::from(m.uvs[v as usize]).as_dvec2();
                let pos = ((uv - chart.lo) * chart.factor + origin).clamp(origin, limit);
                coords.push((pos / cfg.size as f64 + tile).as_vec2().to_array());
            }
        }
        let info = Layout {
            size: cfg.size,
            padding: cfg.pad,
            tiles: cfg.tiles,
            placements: selected.iter().map(|c| c.place.unwrap()).collect(),
            face_charts: ids.into(),
            stacked_from: selected[0].duplicate.map(|i| names[charts[i].obj].clone()),
        };
        mapping::store(s, name, cfg.set, coords)?;
        Arc::make_mut(&mut s.texturing)
            .packing
            .layouts
            .insert((name.to_owned(), cfg.set), info);
        start += count;
    }
    let detail = pages(s, selector, cfg.set, None)?;
    Ok(format!("{report} {detail}"))
}
fn pages(
    s: &Scene,
    selector: &str,
    set: u32,
    mut output: Option<&mut delivery::Output>,
) -> Res<String> {
    let mut sources = Vec::new();
    let mut groups = BTreeMap::<u32, BTreeMap<usize, Vec<usize>>>::new();
    let mut settings = None;
    let mut total = 0usize;
    let names = s.select(selector)?;
    let mut stacked = BTreeMap::new();
    let mut face_pages = BTreeMap::new();
    for name in &names {
        if output.is_some() {
            single_material(s, name)?
        }
        let layout = s
            .texturing
            .packing
            .layouts
            .get(&(name.clone(), set))
            .ok_or_else(|| format!("{name}: pack set {set} first"))?;
        let key = (layout.size, layout.padding, layout.tiles);
        if settings.is_some_and(|prior| prior != key) {
            return Err("select matching UV page sizes, gutters and tile settings".into());
        }
        settings = Some(key);
        let coords = mapping::get(s, name, set)?;
        let d = s.get(name)?.draw(s);
        if layout.face_charts.len() != d.mesh.indices.len() / 3 {
            return Err("stale UV layout, pack again".into());
        }
        total += layout.face_charts.len();
        if total > 262144 {
            return Err("page selection exceeds 262144 faces".into());
        }
        if let Some(parent) = &layout.stacked_from {
            if names.binary_search(parent).is_err() {
                return Err(format!(
                    "{name} reuses {parent}, include its source in the page selection"
                ));
            }
            let original = s.get(parent)?;
            let target = s.get(name)?;
            if !Arc::ptr_eq(&target.mesh, &original.mesh)
                || target.mat != original.mat
                || target.scale.abs() != original.scale.abs()
                || coords != mapping::get(s, parent, set)?
            {
                return Err(format!(
                    "{name}: stacked attributes have changed since packing with {parent}, repack first"
                ));
            }
            stacked.insert(name, parent);
            continue;
        }
        if output.is_some() {
            face_pages.insert(
                name,
                layout
                    .face_charts
                    .iter()
                    .map(|&c| layout.placements[c].page)
                    .collect::<Vec<_>>(),
            );
        }
        for (f, &index) in layout.face_charts.iter().enumerate() {
            groups
                .entry(layout.placements[index].page)
                .or_default()
                .entry(sources.len())
                .or_default()
                .push(f);
        }
        sources.push((name.clone(), d, coords));
    }
    let (size, pad, tiles) = settings.ok_or("empty texture selection")?;
    if groups.is_empty() {
        return Err("select the source of stacked islands".into());
    }
    if groups.len() * size as usize * size as usize > 64_000_000 {
        return Err("page pass exceeds 64 megapixels, reduce selection".into());
    }
    let mut manifest = Vec::new();
    let mut count = 0usize;
    let num_pages = groups.last_key_value().unwrap().0 + 1;
    for (page, objects) in groups {
        crate::operation::checkpoint()?;
        let mut items = Vec::new();
        let mut targets = Vec::new();
        let mut parts = Vec::new();
        let offset = if tiles {
            DVec2::new((page % 10) as f64, (page / 10) as f64)
        } else {
            DVec2::ZERO
        };
        for (k, faces) in objects {
            let (name, d, uv) = &sources[k];
            let mut original = Mesh::default();
            let mut coords = Vec::with_capacity(faces.len() * 3);
            for f in faces {
                for j in 3 * f..3 * f + 3 {
                    let v = d.mesh.indices[j] as usize;
                    original.indices.push(original.positions.len() as u32);
                    original.positions.push(d.mesh.positions[v]);
                    original.normals.push(d.mesh.normals[v]);
                    original.uvs.push(d.mesh.uvs[v]);
                    coords.push((Vec2::from(uv[j]).as_dvec2() - offset).as_vec2().to_array());
                }
            }
            let target = mapping::with_uvs(&original, &coords)?;
            parts.push(name);
            items.push((
                name.clone(),
                Draw {
                    mesh: Arc::new(original),
                    ..d.clone()
                },
            ));
            targets.push(target);
        }
        let target_items: Vec<_> = items
            .iter()
            .zip(targets.iter())
            .map(|((name, d), mesh)| {
                (
                    name.clone(),
                    Draw {
                        mesh: Arc::new(mesh.clone()),
                        ..d.clone()
                    },
                )
            })
            .collect();
        atlas::preflight(&target_items, size, pad)?;
        let mut mask = vec![0; (size * size) as usize];
        atlas::raster(&target_items, None, size, &mut mask, |_, _, _, _, _| {})?;
        let covered = mask.iter().filter(|&&p| p != 0).count();
        count += covered;
        if let Some(out) = output.as_deref_mut() {
            let file = if tiles {
                format!("Base.{}.png", 1001 + page)
            } else {
                format!("page_{page}.png")
            };
            let base = atlas::bake(&items, &targets, size, pad)?;
            put_png(out, &file, size, &base.rgb)?;
            put_png(out, &format!("mask_{page}.png"), size, &mask)?;
            atlas::repack_page(&mut items, &targets, size, pad, true)?;
            let mut maps = BTreeMap::new();
            for (slot, tex) in ["roughness", "metallic", "normal"]
                .iter()
                .zip(&items[0].1.mat.channels()[1..])
            {
                if let Some(tex) = tex {
                    let filename = format!("{slot}_{page}.png");
                    put_png(out, &filename, size, &tex.rgb)?;
                    maps.insert(*slot, filename);
                }
            }
            manifest.push(json!({"page":page,"tile":if tiles{Some(page+1001)}else{None},"base":file,"objects":parts,"covered_pixels":covered,"maps":maps}));
        }
    }
    let coverage = 100. * count as f64 / (num_pages as f64 * size as f64 * size as f64);
    let detail = format!(
        "visible_pixels={count} coverage={coverage:.3}% waste={:.3}%",
        100. - coverage
    );
    if let Some(out) = output {
        put_json(
            out,
            "manifest.json",
            &json!({"schema":"joltcad.pages.v1","size":size,"padding":pad,"channel":set,"pages":manifest,
                "page_by_face":face_pages,"stacked_from":stacked,
                "visible_pixels":count,"coverage_percent":coverage,"waste_percent":100.-coverage}),
        )?;
        return Ok(format!("pages={num_pages} channel={set} {detail}"));
    }
    Ok(detail)
}
pub(super) fn write(
    s: &Scene,
    selector: &str,
    args: &[&str],
    out: &mut delivery::Output,
) -> Res<String> {
    let opts = Options::parse(args, &["set"])?;
    pages(s, selector, opts.uint("set", 1, 1, 7)?, Some(out))
}

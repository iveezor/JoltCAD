//! Named, replaceable local strokes. Keep only the immutable base image
//! and compact operations, never an image-sized undo buffer per stroke.
use super::*;
#[derive(Clone, Debug)]
struct Layer {
    name: String,
    args: Arc<[String]>,
    // World-projected decals are registered against the original object
    // transform. Replaying a layer after moving the part must not slide it.
    frame: glam::Mat4,
    opacity: f32,
    visible: bool,
}
#[derive(Clone, Debug)]
pub(super) struct Stack {
    pub(super) base: Original,
    size: u32,
    mesh: Weak<Mesh>,
    layers: Vec<Layer>,
}
impl Stack {
    pub(super) fn history_cost(&self, next: Option<&Self>) -> usize {
        let mut bytes = 192 + self.layers.len() * 192;
        for layer in &self.layers {
            if !next.is_some_and(|s| s.layers.iter().any(|l| Arc::ptr_eq(&layer.args, &l.args))) {
                bytes += std::mem::size_of_val(layer.args.as_ref())
                    + layer.args.iter().map(String::capacity).sum::<usize>();
            }
        }
        bytes
    }
    fn current(&self, d: &Draw) -> bool {
        self.base.matches(&d.mat) && std::ptr::eq(self.mesh.as_ptr(), Arc::as_ptr(&d.mesh))
    }
}
pub(super) fn list(s: &Scene, name: &str) -> Res<String> {
    let d = s.get(name)?.draw(s);
    let Some(stack) = s.texturing.strokes.get(name) else {
        return Ok("layers=0".into());
    };
    let mut text = format!(
        "layers={} size={} current={}",
        stack.layers.len(),
        stack.size,
        stack.current(&d)
    );
    for layer in &stack.layers {
        text += &format!(
            "\n{} kind={} opacity={:.3} visible={}",
            layer.name, layer.args[0], layer.opacity, layer.visible
        );
    }
    Ok(text)
}
fn pair(s: &str) -> Res<Vec2> {
    let [x, y] = tuple::<2>(s)?;
    Ok(Vec2::new(scalar(x)?, scalar(y)?))
}
fn color(value: &str) -> Res<Vec3> {
    crate::parse::hex_linear(value).map(Vec3::from)
}

fn path_bounds(path: &[Vec2], radius: f32) -> (Vec2, Vec2) {
    let mut lo = Vec2::INFINITY;
    let mut hi = Vec2::NEG_INFINITY;
    for &p in path {
        lo = lo.min(p);
        hi = hi.max(p);
    }
    let pad = Vec2::splat(radius + 1.0);
    (lo - pad, hi + pad)
}

fn path(points: &[&str], r: &str, size: u32) -> Res<(Vec<Vec2>, f32)> {
    if points.is_empty() || points.len() > 256 {
        return Err("path needs 1..256 points".into());
    }
    let mut p = points.iter().map(|v| pair(v)).collect::<Res<Vec<_>>>()?;
    if p.iter()
        .any(|v| v.min_element() < 0. || v.max_element() > size as f32)
    {
        return Err("path coordinates outside image".into());
    }
    if p.len() == 1 {
        p.push(p[0]);
    }
    if p.len() as u64 * u64::from(size * size) > 128_000_000 {
        return Err("path work limit, split the stroke".into());
    }
    Ok((p, bounded(r, "radius_px", 0.1, size as f32)?))
}
fn coverage(p: Vec2, path: &[Vec2], radius: f32) -> f32 {
    let mut nearest = f32::INFINITY;
    for segment in path.windows(2) {
        let a = segment[0];
        let d = segment[1] - a;
        let t = ((p - a).dot(d) / d.length_squared().max(1e-12)).clamp(0., 1.);
        nearest = nearest.min(p.distance_squared(a + t * d));
    }
    (radius + 0.5 - nearest.sqrt()).clamp(0., 1.)
}

enum Brush {
    Fill(Vec3),
    Path {
        color: Vec3,
        path: Vec<Vec2>,
        radius: f32,
        lo: Vec2,
        hi: Vec2,
    },
    Clone {
        delta: Vec2,
        path: Vec<Vec2>,
        radius: f32,
        lo: Vec2,
        hi: Vec2,
        size: u32,
        origin: [usize; 2],
        dim: [usize; 2],
        patch: Vec<[u8; 3]>,
    },
    Vertex(HashMap<u32, Vec3>),
    Project {
        tex: Texture,
        origin: Vec3,
        x: Vec3,
        y: Vec3,
        n: Vec3,
        depth: f32,
    },
}
impl Brush {
    fn parse(fields: &[&str], opts: &Options, m: &Mesh, tex: &Texture, dir: &Path) -> Res<Self> {
        if opts.get("depth").is_some() && fields.first() != Some(&"project") {
            return Err("depth is only available for projected decals".into());
        }
        Ok(match fields {
            ["fill", c] => Self::Fill(color(c)?),
            ["path", c, r, points @ ..] => {
                let (p, r) = path(points, r, tex.width)?;
                let (lo, hi) = path_bounds(&p, r);
                Self::Path {
                    color: color(c)?,
                    path: p,
                    radius: r,
                    lo,
                    hi,
                }
            }
            ["clone", delta, r, points @ ..] => {
                let (p, r) = path(points, r, tex.width)?;
                let delta = pair(delta)?;
                let (lo, hi) = path_bounds(&p, r);
                let size = tex.width as i32;
                let x0 = (lo.x + delta.x).floor().clamp(0., size as f32) as usize;
                let y0 = (lo.y + delta.y).floor().clamp(0., size as f32) as usize;
                let x1 = ((hi.x + delta.x).ceil() + 1.).clamp(0., size as f32) as usize;
                let y1 = ((hi.y + delta.y).ceil() + 1.).clamp(0., size as f32) as usize;
                let (pw, ph) = (x1.saturating_sub(x0), y1.saturating_sub(y0));
                let src = tex.rgb.as_chunks::<3>().0;
                let w = tex.width as usize;
                let mut patch = Vec::with_capacity(pw * ph);
                for y in y0..y0 + ph {
                    let row = y * w + x0;
                    patch.extend_from_slice(&src[row..row + pw]);
                }
                Self::Clone {
                    delta,
                    path: p,
                    radius: r,
                    lo,
                    hi,
                    size: tex.width,
                    origin: [x0, y0],
                    dim: [pw, ph],
                    patch,
                }
            }
            ["vertex", colors @ ..] if !colors.is_empty() && colors.len() <= 65536 => {
                let mut map = HashMap::new();
                for item in colors {
                    let [idx, rgb] = tuple::<2>(item)?;
                    let idx = integer(idx, "vertex", 0, m.positions.len() as u32 - 1)?;
                    if map.insert(idx, color(rgb)?).is_some() {
                        return Err("repeated vertex color".into());
                    }
                }
                Self::Vertex(map)
            }
            ["project", file, center, axis, up, width, height] => {
                let origin = vec3(&tuple::<3>(center)?)?;
                let n = vec3(&tuple::<3>(axis)?)?
                    .try_normalize()
                    .ok_or("expected projection direction")?;
                let up = vec3(&tuple::<3>(up)?)?;
                let x = up
                    .cross(n)
                    .try_normalize()
                    .ok_or("decal up must differ from projection normal")?;
                let y = n.cross(x);
                let w = bounded(width, "width_mm", 0.001, 1e6)? * 0.001;
                let h = bounded(height, "height_mm", 0.001, 1e6)? * 0.001;
                Self::Project {
                    tex: surface::read_texture(dir, file)?,
                    origin,
                    n,
                    x: x / w,
                    y: y / h,
                    depth: opts.number("depth", 5., 0.001, 1e6)? * 0.001,
                }
            }
            _ => return Err("expected fill, path, clone, vertex or project brush".into()),
        })
    }

    fn sample(&self, d: &Draw, f: usize, b: Vec3, p: Vec2) -> (Vec3, f32) {
        match self {
            Self::Fill(color) => (*color, 1.),
            Self::Path {
                color,
                path,
                radius,
                lo,
                hi,
            } => {
                if p.x < lo.x || p.x > hi.x || p.y < lo.y || p.y > hi.y {
                    return (*color, 0.);
                }
                (*color, coverage(p, path, *radius))
            }
            Self::Clone {
                delta,
                path,
                radius,
                lo,
                hi,
                size,
                origin,
                dim,
                patch,
            } => {
                if p.x < lo.x || p.x > hi.x || p.y < lo.y || p.y > hi.y {
                    return (Vec3::ZERO, 0.);
                }
                let q = p + *delta;
                if q.min_element() < 0. || q.max_element() >= *size as f32 {
                    return (Vec3::ZERO, 0.);
                }
                let (qx, qy) = (q.x as usize, q.y as usize);
                if qx < origin[0]
                    || qy < origin[1]
                    || qx - origin[0] >= dim[0]
                    || qy - origin[1] >= dim[1]
                {
                    return (Vec3::ZERO, 0.);
                }
                let idx = (qy - origin[1]) * dim[0] + (qx - origin[0]);
                (linear(patch[idx]), coverage(p, path, *radius))
            }
            Self::Vertex(map) => {
                let ids = d.mesh.indices.as_chunks::<3>().0[f];
                let mut alpha = 0.;
                let mut color = Vec3::ZERO;
                for j in 0..3 {
                    if let Some(&c) = map.get(&ids[j]) {
                        alpha += b[j];
                        color += b[j] * c;
                    }
                }
                (color / alpha.max(1e-8), alpha)
            }
            Self::Project {
                tex,
                origin,
                n,
                x,
                y,
                depth,
            } => {
                let tri = d.mesh.indices.as_chunks::<3>().0[f];
                let [a, v, c] = tri.map(|i| {
                    d.matrix
                        .transform_point3(d.mesh.positions[i as usize].into())
                });
                let q = a + (v - a) * b.y + (c - a) * b.z - *origin;
                let uv = Vec2::new(q.dot(*x), -q.dot(*y)) + Vec2::splat(0.5);
                if q.dot(*n).abs() > *depth
                    || uv.min_element() < 0.
                    || uv.max_element() > 1.
                    || (v - a).cross(c - a).dot(*n) * d.matrix.determinant().signum() <= 0.
                {
                    return (Vec3::ZERO, 0.);
                }
                let half = 0.5 / Vec2::new(tex.width as f32, tex.height as f32);
                (view::texture(tex, uv.clamp(half, Vec2::ONE - half)), 1.)
            }
        }
    }
}

pub(super) fn stencil(dir: &Path, file: &str, size: u32, binary: bool) -> Res<Vec<u8>> {
    let msg = if binary {
        "approval mask requires only black or white"
    } else {
        "stencil must be grayscale"
    };
    let image = surface::read_grayscale(dir, file, true, binary, msg)?;
    if image.width != size || image.height != size {
        return Err(format!("mask must be {size}x{size}"));
    }
    Ok(image.rgb)
}

fn render(
    s: &Scene,
    name: &str,
    d: &Draw,
    tex: &mut Texture,
    layer: &Layer,
    dir: &Path,
) -> Res<()> {
    let fields = layer.args.iter().map(String::as_str).collect::<Vec<_>>();
    let (params, flags) = fields.split_at(
        fields
            .iter()
            .position(|s| s.contains('='))
            .unwrap_or(fields.len()),
    );
    let opts = Options::parse(
        flags,
        &[
            "faces", "island", "blend", "opacity", "stencil", "size", "depth",
        ],
    )?;
    let size = tex.width;
    if opts.uint("size", size, 64, 4096)? != size {
        return Err("layer dimensions must match base".into());
    }
    let opacity = opts.number("opacity", 1., 0., 1.)? * layer.opacity;
    let blend = opts.get("blend").unwrap_or("normal");
    if !matches!(blend, "normal" | "multiply" | "screen" | "add") {
        return Err("blend expects normal|multiply|screen|add".into());
    }
    let stencil = opts
        .get("stencil")
        .map(|path| stencil(dir, path, size, false))
        .transpose()?;
    let mut face_mask = vec![true; d.mesh.indices.len() / 3];
    if let Some(list) = opts.get("faces") {
        face_mask.fill(false);
        for f in list.split(',') {
            let i = integer(f, "face", 0, face_mask.len() as u32 - 1)?;
            face_mask[i as usize] = true;
        }
    }
    if let Some(label) = opts.get("island") {
        let (ids, n) = atlas::islands(&d.mesh);
        let selected = island_index(s, name, label, n)?;
        for (v, i) in face_mask.iter_mut().zip(ids) {
            *v &= i == selected;
        }
    }
    let brush = Brush::parse(params, &opts, &d.mesh, tex, dir)?;
    let source = Draw {
        matrix: layer.frame,
        ..d.clone()
    };
    let mut mask = vec![0; (size * size) as usize];
    let pixels = tex.rgb.as_chunks_mut::<3>().0;
    let mut applied = 0;
    atlas::raster(
        &[(name.into(), d.clone())],
        None,
        size,
        &mut mask,
        |_, idx, f, w, _| {
            if !face_mask[f] {
                return;
            }
            let p = Vec2::new(
                (idx % size as usize) as f32 + 0.5,
                (idx / size as usize) as f32 + 0.5,
            );
            let (paint, amount) = brush.sample(&source, f, w, p);
            let alpha = amount * stencil.as_ref().map_or(1., |t| t[idx] as f32 / 255.);
            if alpha <= 0. {
                return;
            }
            applied += 1;
            if opacity == 0. {
                return;
            }
            let src = linear(pixels[idx]);
            let target = match blend {
                "multiply" => src * paint,
                "screen" => Vec3::ONE - (Vec3::ONE - src) * (Vec3::ONE - paint),
                "add" => src + paint,
                _ => paint,
            };
            pixels[idx] = atlas::srgb(src.lerp(target, (opacity * alpha).clamp(0., 1.)));
        },
    )?;
    if applied == 0 {
        return Err(format!("{}: stroke missed every allowed pixel", layer.name));
    }
    Ok(())
}
pub(super) fn apply(s: &mut Scene, name: &str, label: &str, args: &[&str], dir: &Path) -> Res<()> {
    id(label)?;
    let d = s.get(name)?.draw(s);
    if label == "flatten" && args.is_empty() {
        Arc::make_mut(&mut s.texturing)
            .strokes
            .remove(name)
            .ok_or("no stroke stack")?;
        return Ok(());
    }
    require_plain_base(s, name)?;
    let mut stack = if let Some(old) = s.texturing.strokes.get(name) {
        if !old.current(&d) {
            return Err(format!(
                "{name}: base or UVs changed, use stroke {name} flatten to retain current image"
            ));
        }
        old.clone()
    } else {
        let size = if let Some(tex) = &d.mat.texture {
            if tex.width != tex.height || tex.width < 64 {
                return Err("painting needs a square image at least 64 px, unwrap first".into());
            }
            tex.width
        } else {
            args.iter()
                .find_map(|s| s.strip_prefix("size="))
                .map(image_size)
                .transpose()?
                .unwrap_or(512)
        };
        Stack {
            base: Original::capture(&d.mat),
            size,
            mesh: Arc::downgrade(&d.mesh),
            layers: Vec::new(),
        }
    };
    let pos = stack.layers.iter().position(|l| l.name == label);
    let locate = || pos.ok_or_else(|| format!("unknown paint layer {label}"));
    match args {
        ["remove"] => {
            stack.layers.remove(locate()?);
        }
        ["hide"] | ["show"] => stack.layers[locate()?].visible = args == ["show"],
        ["opacity", amount] => {
            stack.layers[locate()?].opacity = bounded(amount, "opacity", 0., 1.)?
        }
        [] => return Err("stroke id layer brush ...".into()),
        _ => {
            if args.iter().map(|a| a.len()).sum::<usize>() > 65536 {
                return Err("stroke exceeds 64 KiB".into());
            }
            let mut settings = args.iter().map(|x| x.to_string()).collect::<Vec<_>>();
            if let Some(opt) = settings.iter_mut().find(|x| x.starts_with("island=")) {
                let index = island_index(s, name, &opt[7..], atlas::islands(&d.mesh).1)?;
                *opt = format!("island={index}");
            }
            let layer = Layer {
                name: label.to_owned(),
                args: settings.into(),
                frame: d.matrix,
                opacity: 1.,
                visible: true,
            };
            if let Some(index) = pos {
                stack.layers[index] = layer;
            } else {
                stack.layers.push(layer);
            }
        }
    }
    let size = stack.size;
    if stack.layers.len() > 64 || (size * size) as usize * stack.layers.len() > 128_000_000 {
        return Err("layer budget exceeds 64 layers or 128 megapixels, flatten first".into());
    }
    let mut mat = d.mat.clone();
    stack.base.restore(&mut mat);
    if stack.layers.is_empty() {
        Arc::make_mut(&mut s.texturing).strokes.remove(name);
        restore_material(s, name, mat)?;
        return s.prune_generated();
    }
    atlas::preflight(&[(name.into(), d.clone())], size, 0)?;
    let mut image = if let Some(tex) = &mat.texture {
        (**tex).clone()
    } else {
        let mut t = atlas::empty(size);
        t.rgb
            .as_chunks_mut::<3>()
            .0
            .fill(atlas::srgb(mat.color.into()));
        mat.color = [1.; 3];
        t
    };
    for layer in &stack.layers {
        crate::operation::checkpoint()?;
        if layer.visible {
            render(s, name, &d, &mut image, layer, dir)?;
        }
    }
    let result = Arc::new(image);
    stack.base.rendered = Arc::downgrade(&result);
    mat.texture = Some(result);
    let replaced = Arc::make_mut(&mut s.texturing)
        .strokes
        .insert(name.to_owned(), stack)
        .is_some();
    if replaced {
        // Editing an existing stack need not allocate a new finish. A copy that
        // still displays the old composite must keep that binding and its pixels.
        let key = &s.objects[name].mat;
        if s.atlas_mats.contains(key) && s.objects.iter().all(|(id, o)| id == name || &o.mat != key)
        {
            single_material(s, name)?;
            mat.name = Some(Arc::from(key.as_str()));
            Arc::make_mut(&mut s.materials).insert(key.clone(), mat);
            return s.texture_budget();
        }
    }
    assign(s, name, mat)
}

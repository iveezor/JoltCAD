//! Scale-calibrated orthographic review. The comparison is generated from
//! staged UVs only. It never modifies the authored scene or its materials.
use super::*;
use ab_glyph::{Font, FontRef, ScaleFont, point};
use std::sync::LazyLock;

struct Image {
    width: usize,
    height: usize,
    pixels: Vec<[u8; 3]>,
}
impl Image {
    fn new(width: usize, height: usize, bg: [u8; 3]) -> Self {
        Self {
            width,
            height,
            pixels: vec![bg; width * height],
        }
    }
    fn text(&mut self, x: usize, baseline: usize, label: &str, size: f32, color: [u8; 3]) {
        static FONT: LazyLock<FontRef<'static>> = LazyLock::new(|| {
            FontRef::try_from_slice(include_bytes!("../../view/assets/Inter-Medium.otf")).unwrap()
        });
        let font = FONT.as_scaled(size);
        let mut pen = x as f32;
        for c in label.chars() {
            let id = font.glyph_id(c);
            let glyph = id.with_scale_and_position(font.scale(), point(pen, baseline as f32));
            if let Some(outline) = FONT.outline_glyph(glyph) {
                let b = outline.px_bounds();
                outline.draw(|x, y, a| {
                    let x = x as i32 + b.min.x as i32;
                    let y = y as i32 + b.min.y as i32;
                    if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
                        return;
                    }
                    let px = &mut self.pixels[y as usize * self.width + x as usize];
                    for k in 0..3 {
                        px[k] = (px[k] as f32 * (1. - a) + color[k] as f32 * a).round() as u8
                    }
                });
            }
            pen += font.h_advance(id);
        }
    }
    fn paste(&mut self, x: usize, y: usize, other: &Self) {
        for (i, line) in other.pixels.chunks_exact(other.width).enumerate() {
            let start = (i + y) * self.width + x;
            self.pixels[start..start + other.width].copy_from_slice(line);
        }
    }
    fn encode(&self, ppm: u32) -> Res<Vec<u8>> {
        let mut data = Vec::new();
        {
            let mut e = png::Encoder::new(&mut data, self.width as u32, self.height as u32);
            e.set_color(png::ColorType::Rgb);
            e.set_depth(png::BitDepth::Eight);
            e.set_pixel_dims(Some(png::PixelDimensions {
                xppu: ppm,
                yppu: ppm,
                unit: png::Unit::Meter,
            }));
            let mut w = e.write_header().map_err(|e| e.to_string())?;
            w.write_image_data(self.pixels.as_flattened())
                .map_err(|e| e.to_string())?;
        }
        Ok(data)
    }
}

#[derive(Clone, Copy)]
struct Camera {
    center: Vec3,
    axis: usize,
    angle: f32,
    scale: f32,
    width: usize,
    height: usize,
}
impl Camera {
    fn basis(self) -> (Vec3, Vec3, Vec3) {
        let up = Vec3::AXES[self.axis];
        let right =
            Quat::from_axis_angle(up, self.angle.to_radians()) * Vec3::AXES[(self.axis + 1) % 3];
        (right, up, right.cross(up))
    }
}
fn bounds(items: &[Draw]) -> (Vec3, Vec3) {
    let mut lo = Vec3::INFINITY;
    let mut hi = Vec3::NEG_INFINITY;
    for d in items {
        for &p in &d.mesh.positions {
            let q = d.matrix.transform_point3(p.into());
            lo = lo.min(q);
            hi = hi.max(q);
        }
    }
    (lo, hi)
}
fn overview(draws: &[Draw], axis: usize, angle: f32, width: usize, height: usize) -> Camera {
    let mut camera = Camera {
        center: Vec3::ZERO,
        axis,
        angle,
        scale: 1.,
        width,
        height,
    };
    let (x, y, n) = camera.basis();
    let mut lo = Vec3::INFINITY;
    let mut hi = Vec3::NEG_INFINITY;
    for d in draws {
        for &p in &d.mesh.positions {
            let q = d.matrix.transform_point3(p.into());
            let uv = Vec3::new(q.dot(x), q.dot(y), q.dot(n));
            lo = lo.min(uv);
            hi = hi.max(uv);
        }
    }
    let mid = (lo + hi) * 0.5;
    camera.center = x * mid.x + y * mid.y + n * mid.z;
    let ext = hi - lo;
    camera.scale = 0.94 * (width as f32 / ext.x.max(1e-6)).min(height as f32 / ext.y.max(1e-6));
    camera
}

struct Filter {
    maps: HashMap<*const Texture, mips::Chain>,
    aniso: u32,
    budget: u64,
}
impl Filter {
    fn new(items: &[Draw], aniso: u32) -> Res<Self> {
        let mut maps = HashMap::new();
        for d in items {
            if let Some(tex) = &d.mat.texture
                && tex.width == tex.height
                && let std::collections::hash_map::Entry::Vacant(entry) =
                    maps.entry(Arc::as_ptr(tex))
            {
                let mut mat = d.mat.clone();
                mat.maps = Default::default();
                entry.insert(mips::Chain::make(&mat, None, 128)?);
            }
        }
        Ok(Self {
            maps,
            aniso,
            budget: 512_000_000,
        })
    }
    fn render(&mut self, items: &[Draw], camera: Camera, lit: bool) -> Res<Image> {
        // Two-by-two geometric sampling keeps thin engravings and edges
        // legible, independent of the material's texture footprint.
        if camera.width * camera.height > 1_048_576 {
            return self.rasterize(items, camera, lit);
        }
        let high = self.rasterize(
            items,
            Camera {
                width: camera.width * 2,
                height: camera.height * 2,
                scale: camera.scale * 2.,
                ..camera
            },
            lit,
        )?;
        let mut resolved = Image::new(camera.width, camera.height, [0; 3]);
        for (row, output) in resolved.pixels.chunks_exact_mut(camera.width).enumerate() {
            let start = 2 * row * high.width;
            for (x, pixel) in output.iter_mut().enumerate() {
                let k = start + 2 * x;
                let src = &high.pixels;
                let a = src[k];
                let b = src[k + 1];
                let c = src[k + high.width];
                let d = src[k + high.width + 1];
                *pixel = if a == b && a == c && a == d {
                    a
                } else {
                    atlas::srgb((linear(a) + linear(b) + linear(c) + linear(d)) * 0.25)
                };
            }
        }
        Ok(resolved)
    }
    fn rasterize(&mut self, items: &[Draw], camera: Camera, lit: bool) -> Res<Image> {
        let w = camera.width;
        let h = camera.height;
        let mut result = Image::new(w, h, [31, 36, 43]);
        let mut z = vec![f32::NEG_INFINITY; w * h];
        let (right, up, eye) = camera.basis();
        let key = (eye * 0.8 - right * 0.45 + up * 0.55).normalize();
        let half = Vec2::new(w as f32, h as f32) * 0.5;
        let mut faces = 0usize;
        for d in items {
            let m = &d.mesh;
            let color = Vec3::from(d.mat.color);
            let map = d
                .mat
                .texture
                .as_ref()
                .and_then(|tex| self.maps.get(&Arc::as_ptr(tex)));
            let transform = Mat3::from_mat4(d.matrix).inverse().transpose();
            let points = m
                .positions
                .iter()
                .map(|&p| {
                    let p = d.matrix.transform_point3(p.into()) - camera.center;
                    let film = half + camera.scale * Vec2::new(right.dot(p), -up.dot(p));
                    film.extend(p.dot(eye))
                })
                .collect::<Vec<_>>();
            for t in m.indices.as_chunks::<3>().0 {
                faces += 1;
                if faces.is_multiple_of(2048) {
                    crate::operation::checkpoint()?
                }
                let [a, b, c] = t.map(|i| points[i as usize]);
                let lo = a.min(b).min(c).truncate().floor().max(Vec2::ZERO);
                let hi = a.max(b).max(c).truncate().ceil().min(half * 2.);
                if lo.x >= hi.x || lo.y >= hi.y {
                    continue;
                }
                let e = b - a;
                let g = c - a;
                let det = e.truncate().perp_dot(g.truncate());
                if det.abs() < 1e-8 || !det.is_finite() {
                    continue;
                }
                self.budget = self
                    .budget
                    .checked_sub(((hi.x - lo.x) * (hi.y - lo.y)) as u64)
                    .ok_or("review triangle coverage limit, narrow scene or crop")?;
                let dx = Vec2::new(g.y, -e.y) / det;
                let dy = Vec2::new(-g.x, e.x) / det;
                let [u, v, q] = t.map(|i| Vec2::from(m.uvs[i as usize]));
                let delta = |s: Vec2| (v - u) * s.x + (q - u) * s.y;
                let footprint = map.map(|chain| chain.footprint(delta(dx), delta(dy), self.aniso));
                let [n0, n1, n2] = t.map(|j| transform * Vec3::from(m.normals[j as usize]));
                for y in lo.y as usize..hi.y as usize {
                    if y.is_multiple_of(64) && hi.y - lo.y > 64. {
                        crate::operation::checkpoint()?;
                    }
                    let row = dy * (y as f32 + 0.5 - a.y);
                    for x in lo.x as usize..hi.x as usize {
                        let b = row + dx * (x as f32 + 0.5 - a.x);
                        if b.min_element() < -1e-6 || b.element_sum() > 1.000001 {
                            continue;
                        }
                        let depth = a.z + b.x * e.z + b.y * g.z;
                        let i = y * w + x;
                        if depth <= z[i] {
                            continue;
                        }
                        z[i] = depth;
                        let uv = u + delta(b);
                        let mut base = color
                            * match (map, footprint, &d.mat.texture) {
                                (Some(chain), Some(fp), _) => chain.sample(uv, fp),
                                (_, _, Some(texture)) => view::texture(texture, uv),
                                _ => Vec3::ONE,
                            };
                        if lit {
                            let normal =
                                (n0 * (1. - b.x - b.y) + n1 * b.x + n2 * b.y).normalize_or(eye);
                            let n = normal * normal.dot(eye).signum();
                            let diffuse = 0.42 + 0.62 * n.dot(key).max(0.);
                            let spec = n
                                .dot((eye + key).normalize())
                                .max(0.)
                                .powf(8. + 48. * (1. - d.mat.roughness));
                            base = base * diffuse
                                + Vec3::splat((0.025 + 0.07 * d.mat.metallic) * spec);
                        }
                        result.pixels[i] = atlas::srgb(base);
                    }
                }
            }
        }
        Ok(result)
    }
}
pub(super) fn flat(
    s: &Scene,
    selector: &str,
    args: &[&str],
    out: &mut delivery::Output,
) -> Res<String> {
    let opts = Options::parse(args, &["size", "aniso", "axis"])?;
    let size = opts.uint("size", 768, 64, 2048)? as usize;
    let axis = metrics::axis(opts.get("axis").unwrap_or("z"))?;
    let draws = if selector == "*" {
        s.items()
    } else {
        s.selected(selector)?
            .into_iter()
            .map(|(id, d)| {
                single_material(s, &id)?;
                Ok(d)
            })
            .collect::<Res<Vec<_>>>()?
    };
    if draws.iter().all(|d| d.mesh.indices.is_empty()) {
        return Err("no visible geometry for flat review".into());
    }
    let mut filter = Filter::new(&draws, opts.uint("aniso", 8, 1, 16)?)?;
    for (tag, angle) in [
        ("front", 0.),
        ("oblique", 35.),
        ("profile", 90.),
        ("back", 180.),
    ] {
        let camera = overview(&draws, axis, angle, size, size);
        out.put(
            &format!("{tag}.png"),
            &filter
                .render(&draws, camera, false)?
                .encode(camera.scale.round().max(1.) as u32)?,
        )?;
    }
    Ok(format!("4 unlit views {size}x{size}"))
}

pub(super) fn write(
    s: &Scene,
    selector: &str,
    args: &[&str],
    out: &mut delivery::Output,
) -> Res<String> {
    let opts = Options::parse(
        args,
        &[
            "anchor", "angle", "axis", "seam", "grain", "scale", "band", "normal", "center", "ppi",
            "aniso", "shade", "frame", "equal", "offset",
        ],
    )?;
    let names = s.select(selector)?;
    let axis = metrics::axis(opts.get("axis").unwrap_or("z"))?;
    let ppi = opts.number("ppi", 96., 24., 1200.)?;
    let ppm = (ppi / 0.0254).round();
    let aniso = opts.uint("aniso", 8, 1, 16)?;
    let lit = match opts.get("shade").unwrap_or("lit") {
        "lit" => true,
        "flat" => false,
        _ => return Err("shade expects lit|flat".into()),
    };
    let frame = opts.get("frame").unwrap_or("strip");
    if !matches!(frame, "strip" | "surface") {
        return Err("frame expects strip|surface".into());
    }
    let grain = match opts.get("grain").unwrap_or("equal") {
        "equal" => 1.,
        value => {
            let [a, b] = tuple::<2>(value)?;
            let factor = bounded(b, "grain", 1., 1e6)?.sqrt();
            match a {
                "u" => factor,
                "v" => 1. / factor,
                _ => return Err("grain expects u,ratio or v,ratio".into()),
            }
        }
    };
    let metric_flags = args
        .iter()
        .copied()
        .filter(|arg| {
            matches!(
                arg.split_once('=').map(|p| p.0),
                Some("band" | "normal" | "grain")
            )
        })
        .collect::<Vec<_>>();
    let mut base_flags = metric_flags.clone();
    let scale = format!("scale={}", opts.number("scale", 1., 1e-6, 1e6)?);
    base_flags.push(&scale);
    let measured = metrics::analyze(s, selector, &base_flags)?;
    let equal = opts.number("equal", measured.density as f32, 1e-5, 1e6)?;
    if !equal.is_finite() || equal <= 0. {
        return Err("cannot infer density from collapsed UVs, supply equal=texels_per_mm".into());
    }
    let selected = s
        .selected(selector)?
        .into_iter()
        .map(|(_, d)| d)
        .collect::<Vec<_>>();
    let (lo, hi) = bounds(&selected);
    let center = match opts.get("center") {
        Some(v) => vec3(&tuple::<3>(v)?)?,
        None => (lo + hi) * 0.5,
    };
    let items = s.items();
    let mut filter = Filter::new(&items, aniso)?;
    let mut sheet = Image::new(1584, 1216, [242, 241, 237]);
    let ink = [29, 38, 46];
    let gray = [79, 89, 100];
    let color = [133, 72, 41];
    sheet.text(28, 45, "Material scale", 40., ink);
    sheet.text(
        280,
        44,
        &format!("{}   /   {} parts", selector, names.len()),
        23.,
        gray,
    );
    sheet.text(
        1150,
        44,
        &format!("{ppi:.0} ppi    ·    {:.2} mm per 100 px", 100000. / ppm),
        21.,
        gray,
    );
    sheet.text(28, 91, "Full assembly", 23., ink);
    sheet.text(28, 115, "Source mapping", 17., gray);
    let overview = overview(&items, axis, 0., 340, 1014);
    let full = filter.render(&items, overview, lit)?;
    sheet.paste(28, 137, &full);
    out.put(
        "assembly.png",
        &full.encode(overview.scale.round().max(1.) as u32)?,
    )?;
    let mut tip = center;
    tip[axis] = hi[axis] - 0.38 * 218. / ppm;
    let mut variants = Vec::new();
    let mut stats = Vec::new();
    for (column, rate) in [equal, 8., 16.].into_iter().enumerate() {
        let mut draft = s.clone();
        let mut periods = Vec::new();
        for name in &names {
            let obj = &s.objects[name];
            let texture = s.materials[&obj.mat]
                .texture
                .as_ref()
                .ok_or_else(|| format!("{name}: review needs a tileable texture"))?;
            if texture.width != texture.height {
                return Err("review uses square tiles".into());
            }
            let mm = texture.width as f32 / rate;
            let period = format!("{},{}", mm / grain, mm * grain);
            let mut flags = vec![period.as_str()];
            flags.extend(args.iter().copied().filter(|v| {
                v.starts_with("angle=")
                    || v.starts_with("offset=")
                    || frame == "strip"
                        && (v.starts_with("seam=")
                            || v.starts_with("axis=")
                            || v.starts_with("anchor="))
            }));
            if frame == "surface" {
                flags.push("frame=surface")
            }
            // Review is read-only. Existing PBR data can be inspected on a
            // staged mapping without weakening the normal editing guard.
            std::sync::Arc::make_mut(&mut draft.materials)
                .get_mut(&obj.mat)
                .unwrap()
                .maps
                .fixed_uv = false;
            mapping::apply(
                &mut draft,
                if frame == "strip" {
                    "stripmap"
                } else {
                    "tilemap"
                },
                name,
                &flags,
            )?;
            periods.push(json!({"id":name,"u_mm":mm/grain,"v_mm":mm*grain}));
        }
        let report = metrics::analyze(&draft, selector, &metric_flags)?;
        let x = 388 + column * 396;
        sheet.text(
            x,
            91,
            &format!(
                "{}   /   {rate:.2} texels/mm",
                if column == 0 {
                    "Equal density"
                } else if column == 1 {
                    "Medium"
                } else {
                    "Fine"
                }
            ),
            22.,
            ink,
        );
        sheet.text(
            x,
            115,
            &format!(
                "Measured {:.3}    ·    p95 stretch {:.3}",
                report.density, report.p95
            ),
            17.,
            gray,
        );
        let draws = draft.items();
        let mut views = Vec::new();
        let mut crop = String::new();
        for (row, (tag, label, angle, origin)) in [
            ("front", "Front", 0., center),
            ("grazing", "Grazing", 72., center),
            ("back", "Reverse", 180., center),
            ("tip", "Tip", 0., tip),
        ]
        .into_iter()
        .enumerate()
        {
            let camera = Camera {
                center: origin,
                axis,
                angle,
                scale: ppm,
                width: 376,
                height: 218,
            };
            let img = filter.render(&draws, camera, lit)?;
            let y = 137 + row * 260;
            sheet.paste(x, y, &img);
            sheet.text(x, y + 23 + img.height, label, 18., gray);
            let name = format!("{}_{}.png", ["equal", "medium", "fine"][column], tag);
            out.put(&name, &img.encode(ppm as u32)?)?;
            if row == 0 {
                crop = name.clone()
            }
            views.push(json!({"file":name,"azimuth":angle,"center":origin.to_array()}));
        }
        stats.push(format!("{:.5}", report.density));
        variants.push(json!({"target_texels_mm":rate,"measured_texels_mm":report.density,"p95":report.p95,"periods":periods,"crop":crop,"views":views}));
    }
    let ruler = (0.01 * ppm).round() as usize;
    for y in 1172..1176 {
        sheet.pixels[y * 1584 + 28..y * 1584 + 28 + ruler].fill(color);
    }
    sheet.text(28, 1198, "10 mm at 100% print size", 17., gray);
    sheet.text(
        1100,
        1198,
        "Orthographic crops   /   physical pixel scale",
        17.,
        gray,
    );
    out.put("review.png", &sheet.encode(ppm as u32)?)?;
    put_json(
        out,
        "manifest.json",
        &json!({"schema":"joltcad.scale.v1","source":measured.text,"pixels_per_meter":ppm,
        "crop_size_mm":[376000./ppm,218000./ppm],"max_anisotropy":aniso,"variants":variants}),
    )?;
    Ok(format!(
        "3 densities texels/mm={} ppi={ppi} review.png",
        stats.join(",")
    ))
}

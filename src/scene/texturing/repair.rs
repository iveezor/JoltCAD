//! Registration is tested against original pixels before applying the mask.
//! Normalized cross-correlation tolerates a brightness or contrast change.
//! A flat patch cannot prove registration and is rejected explicitly.
use super::*;
type Landmark = [i32; 3];
const SEARCH: i32 = 8;
fn input(s: &Scene, name: &str) -> Res<(Draw, Arc<Texture>)> {
    let d = s.get(name)?.draw(s);
    single_material(s, name)?;
    require_plain_base(s, name)?;
    let image = d
        .mat
        .texture
        .clone()
        .ok_or("repair needs a base texture, unwrap or paint first")?;
    if image.width != image.height || !(64..=4096).contains(&image.width) {
        return Err("repair needs a square 64..4096 image".into());
    }
    atlas::preflight(&[(name.into(), d.clone())], image.width, 0)?;
    Ok((d, image))
}
fn sample(image: &Texture, x: i32, y: i32) -> f64 {
    let i = (y as usize * image.width as usize + x as usize) * 3;
    0.2126 * image.rgb[i] as f64
        + 0.7152 * image.rgb[i + 1] as f64
        + 0.0722 * image.rgb[i + 2] as f64
}
fn landmarks(base: &Texture, value: Option<&str>) -> Res<Vec<Landmark>> {
    let n = base.width as i32;
    let mut marks = Vec::new();
    if let Some(value) = value.filter(|&v| v != "auto") {
        for token in value.split('|') {
            let [x, y, r] = tuple::<3>(token)?;
            let r = integer(r, "landmark radius", 2, 16)? as i32;
            let bound = (SEARCH + r) as u32;
            let x = integer(x, "landmark x", bound, base.width - bound - 1)? as i32;
            let y = integer(y, "landmark y", bound, base.width - bound - 1)? as i32;
            marks.push([x, y, r]);
            if marks.len() > 16 {
                return Err("up to 16 landmarks".into());
            }
        }
    } else {
        // Distribute high-contrast points across the image, keeping complete
        // search windows. Never allocate one candidate per image pixel.
        let mut scores = [0.; 9];
        let mut points = [[0; 3]; 9];
        for y in (14..n - 14).step_by(2) {
            if y % 64 == 14 {
                crate::operation::checkpoint()?
            }
            for x in (14..n - 14).step_by(2) {
                let k = ((3 * y / n) * 3 + 3 * x / n) as usize;
                let contrast = (sample(base, x + 1, y) - sample(base, x - 1, y)).abs()
                    + (sample(base, x, y + 1) - sample(base, x, y - 1)).abs();
                if contrast > scores[k] {
                    scores[k] = contrast;
                    points[k] = [x, y, 5];
                }
            }
        }
        for (point, score) in points.into_iter().zip(scores) {
            if score >= 15. {
                marks.push(point)
            }
        }
    }
    if marks.is_empty() {
        return Err(
            "no high-contrast landmarks, choose landmarks=x,y,r on a visible feature".into(),
        );
    }
    Ok(marks)
}
fn registration(base: &Texture, edited: &Texture, points: &[Landmark], allowed: u32) -> Res<()> {
    for &[x, y, r] in points {
        crate::operation::checkpoint()?;
        let count = ((2 * r + 1) * (2 * r + 1)) as f64;
        let mut means = 0.;
        let mut reference = Vec::new();
        for j in -r..=r {
            for i in -r..=r {
                let v = sample(base, x + i, y + j);
                means += v;
                reference.push((x + i, y + j, v));
            }
        }
        let avg = means / count;
        let mut energy = 0.;
        for (_, _, v) in &mut reference {
            *v -= avg;
            energy += *v * *v;
        }
        if energy / count < 4. {
            return Err(format!("landmark {x},{y} too flat to verify"));
        }
        let mut best = (-2f64, 0i32, 0i32);
        for dy in -SEARCH..=SEARCH {
            for dx in -SEARCH..=SEARCH {
                let mut sum = 0.;
                let mut squares = 0.;
                let mut cross = 0.;
                for &(i, j, refval) in &reference {
                    let z = sample(edited, i + dx, j + dy);
                    sum += z;
                    squares += z * z;
                    cross += refval * z;
                }
                let variance = squares - sum * sum / count;
                if variance <= 1e-6 {
                    continue;
                }
                let score = cross / (variance * energy).sqrt();
                if score > best.0 + 1e-7
                    || ((score - best.0).abs() <= 1e-7
                        && dx * dx + dy * dy < best.1 * best.1 + best.2 * best.2)
                {
                    best = (score, dx, dy)
                }
            }
        }
        if best.0 < 0.65 || best.1 * best.1 + best.2 * best.2 > (allowed * allowed) as i32 {
            return Err(format!(
                "landmark {x},{y} shifted or lost dx={} dy={} correlation={:.3} allowed_px={allowed}, align before repair",
                best.1, best.2, best.0
            ));
        }
    }
    Ok(())
}
pub(super) fn apply(
    s: &mut Scene,
    name: &str,
    file: &str,
    mask: &str,
    args: &[&str],
    dir: &Path,
) -> Res<()> {
    let (d, base) = input(s, name)?;
    let opts = Options::parse(args, &["landmarks", "shift", "seam"])?;
    let edited = surface::read_texture(dir, file)?;
    let size = base.width;
    if edited.width != size || edited.height != size {
        return Err(format!("repair requires exact {size}x{size} registration"));
    }
    let marks = landmarks(&base, opts.get("landmarks"))?;
    registration(&base, &edited, &marks, opts.uint("shift", 0, 0, 7)?)?;
    let allow = paint::stencil(dir, mask, size, true)?;
    let mut result = (*base).clone();
    let mut covered = vec![0; (size * size) as usize];
    let pixels = result.rgb.as_chunks_mut::<3>().0;
    let source = edited.rgb.as_chunks::<3>().0;
    let mut changed = 0;
    atlas::raster(
        &[(name.into(), d.clone())],
        None,
        size,
        &mut covered,
        |_, i, _, _, _| {
            if allow[i] == 255 && pixels[i] != source[i] {
                pixels[i] = source[i];
                changed += 1
            }
        },
    )?;
    if changed == 0 {
        return Err("no repaired pixels inside approved UV mask".into());
    }
    let mut mat = d.mat;
    mat.texture = Some(Arc::new(result));
    assign(s, name, mat)?;
    if let Some(limit) = opts.get("seam") {
        super::super::paintcraft::seamcheck(s, &[name, limit])?;
    }
    Ok(())
}

fn verify_flat(base: &Texture, points: &[Landmark]) -> Res<()> {
    for &[x, y, r] in points {
        let count = ((2 * r + 1) * (2 * r + 1)) as f64;
        let mut sum = 0.;
        let mut sq = 0.;
        for j in -r..=r {
            for i in -r..=r {
                let v = sample(base, x + i, y + j);
                sum += v;
                sq += v * v;
            }
        }
        if (sq - sum * sum / count) / count < 4. {
            return Err(format!("landmark {x},{y} too flat to verify"));
        }
    }
    Ok(())
}
pub(super) fn write(
    s: &Scene,
    name: &str,
    args: &[&str],
    dir: &Path,
    out: &mut delivery::Output,
) -> Res<String> {
    let (draw, base) = input(s, name)?;
    let opts = Options::parse(args, &["allow", "rect", "landmarks"])?;
    let size = base.width;
    let marks = landmarks(&base, opts.get("landmarks"))?;
    verify_flat(&base, &marks)?;
    let mut allowed = match (opts.get("allow"), opts.get("rect")) {
        (Some(file), None) => paint::stencil(dir, file, size, true)?,
        (None, Some(rect)) => {
            let [x, y, w, h] = tuple::<4>(rect)?;
            let x = integer(x, "rect x", 0, size - 1)?;
            let y = integer(y, "rect y", 0, size - 1)?;
            let w = integer(w, "rect width", 1, size - x)?;
            let h = integer(h, "rect height", 1, size - y)?;
            let mut mask = vec![0; (size * size) as usize];
            for row in y..y + h {
                let i = (row * size + x) as usize;
                mask[i..i + w as usize].fill(255)
            }
            mask
        }
        _ => return Err("repair kit needs rect=x,y,w,h or allow=mask.png".into()),
    };
    let items = [(name.into(), draw.clone())];
    let mut doc = serde_json::Value::Null;
    for (file, bytes) in atlas::kit(&items, size, 0)? {
        match file.as_str() {
            "manifest.json" => doc = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?,
            "normals.png" | "parts.png" | "guide.png" => out.put(&file, &bytes)?,
            _ => (),
        }
    }
    let mut low = f32::INFINITY;
    let mut high = f32::NEG_INFINITY;
    for &p in &draw.mesh.positions {
        let depth = draw.matrix.transform_point3(p.into()).y;
        low = low.min(depth);
        high = high.max(depth);
    }
    let mut uv = atlas::empty(size);
    let mut depth = vec![0; (size * size) as usize];
    let mut coverage = depth.clone();
    atlas::raster(&items, None, size, &mut coverage, |_, i, f, w, _| {
        let [a, b, c] = draw.mesh.indices.as_chunks::<3>().0[f].map(|v| {
            draw.matrix
                .transform_point3(draw.mesh.positions[v as usize].into())
                .y
        });
        let y = a * w.x + b * w.y + c * w.z;
        depth[i] = ((y - low) / (high - low).max(1e-12) * 255.).round() as u8;
        uv.rgb.as_chunks_mut::<3>().0[i] = [
            (((i % size as usize) as f32 + 0.5) * 255. / size as f32).round() as u8,
            (((i / size as usize) as f32 + 0.5) * 255. / size as f32).round() as u8,
            255,
        ];
    })?;
    for (a, &v) in allowed.iter_mut().zip(&coverage) {
        *a &= v
    }
    let count = allowed.iter().filter(|&&x| x == 255).count();
    if count == 0 || count == allowed.len() {
        return Err("repair must include painted and protected pixels".into());
    }
    put_png(out, "base.png", size, &base.rgb)?;
    put_png(out, "uv.png", size, &uv.rgb)?;
    put_png(out, "depth.png", size, &depth)?;
    put_png(out, "allowed.png", size, &allowed)?;
    put_png(out, "coverage.png", size, &coverage)?;
    for v in &mut allowed {
        *v = 255 - *v
    }
    put_png(out, "protected.png", size, &allowed)?;
    for (label, az, el) in [
        ("front", 0., 0.),
        ("profile", 90., 0.),
        ("oblique", 32., 22.),
    ] {
        out.put(
            &format!("{label}.png"),
            &view::render(std::slice::from_ref(&draw), 384, 320, az, el)?,
        )?;
    }
    doc["schema"] = json!("joltcad.repair.v1");
    doc["landmarks"] = json!(marks);
    doc["depth_world_y_m"] = json!([low, high]);
    doc["editable_pixels"] = json!(count);
    doc["material_tint_linear"] = json!(draw.mat.color);
    put_json(out, "manifest.json", &doc)?;
    out.put("prompt.txt",b"Keep base.png at exactly the same size and registration. Repaint only white regions of allowed.png. Preserve landmarks, seams, protected pixels and UV islands. Return opaque RGB sRGB PNG. Reference views show the material tint, which is applied separately. Do not add light, borders or labels.")?;
    Ok(format!(
        "repair {name} size={size} landmarks={} editable={count} protected={}",
        marks.len(),
        allowed.len() - count
    ))
}

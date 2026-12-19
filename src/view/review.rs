use super::{Camera, Frame, Mode, Scene, encode_png, frame, frame_with_bounds, raster};

// Coverage alone avoids cast shadows, guide lines, highlights and material detail.
pub(crate) fn model_sheet(scene: &Scene) -> Result<Vec<u8>, String> {
    let items = scene.display(0.)?;
    let timed = scene.fx_frame(0., None)?;
    let scene = timed.as_ref();
    if items.is_empty() {
        return Err("model preview needs geometry".into());
    }
    let (w, h) = (320, 256);
    let mut sheet = vec![0; 4 * w * h];
    let mut pixels = Vec::new();
    for (i, (azimuth, elevation)) in [(0., 0.), (90., 0.), (32., 22.), (32., 22.)]
        .into_iter()
        .enumerate()
    {
        let camera = Camera {
            azimuth,
            elevation,
            ..Camera::default()
        };
        if i < 2 {
            let f = Frame::fit(&items, w * 2, h * 2, camera, None, Mode::Solid);
            let mut mask = vec![0u32; w * h * 4];
            raster(
                &items,
                w * 2,
                &mut mask,
                f.inv_focal(),
                |p| f.project(p),
                |hit, _, _, _, _, _| *hit = 1,
            );
            pixels.clear();
            for rows in mask.chunks_exact(w * 4) {
                for x in 0..w {
                    let k = x * 2;
                    let coverage = rows[k] + rows[k + 1] + rows[k + 2 * w] + rows[k + 2 * w + 1];
                    pixels.push((240 - coverage * 54) * 0x010101);
                }
            }
        } else {
            let mode = if i == 2 {
                Mode::Solid
            } else {
                scene.effects.mode
            };
            frame(&items, (w, h), camera, None, &[], Some(scene), mode).compose(0., &mut pixels);
        }
        for (y, row) in pixels.chunks_exact(w).enumerate() {
            let offset = (i / 2 * h + y) * 2 * w + i % 2 * w;
            sheet[offset..offset + w].copy_from_slice(row);
        }
    }
    encode_png(sheet, (w * 2) as u32, (h * 2) as u32)
}

// Difference against the same shot with just one group disabled. The original
// bounds and emitter IDs are essential: zoom or random-seed changes are noise.
pub(crate) fn fx_check(scene: &Scene, focus: &str, args: &[&str]) -> Result<String, String> {
    let parse = |v: &&str| {
        v.parse::<f32>()
            .ok()
            .filter(|n| n.is_finite())
            .ok_or("expected finite seconds and angles")
    };
    let mut camera = Camera::default();
    let t = match args {
        [] => 0.,
        [time] => parse(time)?,
        [time, az, el] => {
            camera.azimuth = parse(az)?;
            camera.elevation = parse(el)?;
            parse(time)?
        }
        _ => return Err("fxcheck id|prefix* [time [az el]]".into()),
    };
    if t < 0. || !(-90.0..=90.).contains(&camera.elevation) {
        return Err("need time >= 0 and elevation -90..90".into());
    }
    if scene.effects.mode == Mode::Solid {
        return Err("solid hides effects, choose lighting studio or classic".into());
    }
    scene.effects.check_focus(focus)?;
    let items = scene.display(t)?;
    let timed = scene.fx_frame(t, None)?;
    let scene = timed.as_ref();
    let render = |s: &Scene| {
        let mut pixels = Vec::new();
        frame_with_bounds(
            &items,
            (224, 144),
            camera,
            None,
            (&[], Some(&scene.effects)),
            Some(s),
            s.effects.mode,
        )
        .compose(t, &mut pixels);
        pixels
    };
    let full = render(scene);
    let difference = |primary: bool| {
        let mut subset = scene.clone();
        subset
            .effects
            .items
            .retain(|id, _| crate::effects::selected(id, focus) != primary);
        let mut pixels = 0;
        let mut contrast = 0u64;
        for (a, b) in full.iter().zip(render(&subset)) {
            let delta = a
                .to_be_bytes()
                .into_iter()
                .zip(b.to_be_bytes())
                .map(|(x, y)| x.abs_diff(y) as u64)
                .sum::<u64>();
            if delta >= 24 {
                pixels += 1;
                contrast += delta;
            }
        }
        (pixels, contrast)
    };
    let (main, m) = difference(true);
    let (other, o) = difference(false);
    let note = if m == 0 {
        "unseen"
    } else if o > m {
        "support-dominates"
    } else {
        "primary-leads"
    };
    Ok(format!(
        "focus={focus} t={t} primary_px={main} support_px={other} primary_delta={m} support_delta={o} {note}"
    ))
}

/// The four views keep the same camera and pose. The top row isolates sky
/// lighting from scene effects. The lower row is raw data, never gamma-corrected.
pub(crate) fn material_sheet(scene: &Scene) -> Result<Vec<u8>, String> {
    let items = scene.display(0.)?;
    if items.is_empty() {
        return Err("material preview needs geometry".into());
    }
    let (w, h) = (320, 256);
    let mut pixels = vec![];
    let center = Camera {
        azimuth: 32.,
        elevation: 22.,
        ..Camera::default()
    };
    let mut out = vec![0; 4 * w * h];
    let mut environment = Scene::default();
    environment.effects.mode = Mode::Studio;
    for (i, hour) in [13., 18.5].into_iter().enumerate() {
        environment.effects.clock = hour;
        frame(
            &items,
            (w, h),
            center,
            None,
            &[],
            Some(&environment),
            Mode::Studio,
        )
        .compose(0., &mut pixels);
        for (y, row) in pixels.chunks_exact(w).enumerate() {
            let offset = (2 * y + i) * w;
            out[offset..offset + w].copy_from_slice(row);
        }
    }
    let f = Frame::fit(
        &items,
        w * 2,
        h * 2,
        center,
        Some(&environment.effects),
        Mode::Studio,
    );
    let mut surface = vec![(f32::NEG_INFINITY, 0x202331, 0x202331); 4 * w * h];
    raster(
        &items,
        w * 2,
        &mut surface,
        f.inv_focal(),
        |v| f.project(v),
        |pixel, id, first, z, b, c| {
            if z <= pixel.0 {
                return;
            }
            let draw = &items[id];
            let mat = &draw.mat;
            let uv =
                |i: usize| glam::Vec2::from(draw.mesh.uvs[draw.mesh.indices[first + i] as usize]);
            let pos = uv(0) * (1. - b - c) + uv(1) * b + uv(2) * c;
            let gray = |t: &Option<std::sync::Arc<crate::Texture>>, fallback: f32| {
                let value = t
                    .as_ref()
                    .map_or(fallback, |t| super::linear_data(t, pos).x);
                (value * 255.).round() as u32 * 0x010101
            };
            *pixel = (
                z,
                gray(&mat.maps.roughness, mat.roughness),
                gray(&mat.maps.metallic, mat.metallic),
            );
        },
    );
    for y in 0..h {
        for x in 0..w {
            let k = 4 * w * y + 2 * x;
            let samples = [
                surface[k],
                surface[k + 1],
                surface[k + 2 * w],
                surface[k + 2 * w + 1],
            ];
            let average = |colors: [u32; 4]| {
                let sum =
                    |shift: u32| (colors.map(|c| (c >> shift) & 255).iter().sum::<u32>() + 2) / 4;
                (sum(16) << 16) | (sum(8) << 8) | sum(0)
            };
            out[(y + h) * 2 * w + x] = average(samples.map(|p| p.1));
            out[(y + h) * 2 * w + x + w] = average(samples.map(|p| p.2));
        }
    }
    encode_png(out, (w * 2) as u32, (h * 2) as u32)
}

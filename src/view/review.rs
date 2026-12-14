use super::{Camera, Frame, Mode, Scene, encode_png, frame, frame_with_bounds, raster};

// Coverage alone avoids cast shadows, guide lines, highlights and material detail.
pub(crate) fn model_sheet(scene: &Scene) -> Result<Vec<u8>, String> {
    let items = scene.display(0.)?;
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

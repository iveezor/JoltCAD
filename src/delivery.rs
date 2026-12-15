//! Folder exports share one implementation between MCP, CLI and Rust callers.
use crate::{Scene, atlas, studio, view};
use std::{fs, io::Write, path::Path};
type Res<T> = Result<T, String>;
fn err(e: std::io::Error) -> String {
    e.to_string()
}

pub fn safe(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('.')
        && s.len() <= 128
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}
struct Output<'a> {
    path: &'a Path,
    bytes: usize,
}
impl Output<'_> {
    fn put(&mut self, name: &str, data: &[u8]) -> Res<()> {
        if !safe(name) {
            return Err("invalid output name".into());
        }
        self.bytes += data.len();
        if self.bytes > 1024 * 1024 * 1024 {
            return Err("bundle exceeds 1 GiB, select fewer clips or smaller frames".into());
        }
        let mut f = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(self.path.join(name))
            .map_err(err)?;
        f.write_all(data).and_then(|_| f.sync_all()).map_err(err)
    }
}
fn bundle(dir: &Path, build: impl FnOnce(&mut Output) -> Res<String>) -> Res<String> {
    if dir.try_exists().map_err(err)? || dir.file_name().is_none() {
        return Err("choose an unused folder".into());
    }
    let stage = dir.with_file_name(format!(
        ".forge-bundle-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    fs::create_dir(&stage).map_err(err)?;
    let mut output = Output {
        path: &stage,
        bytes: 0,
    };
    let result = build(&mut output).and_then(|report| {
        if dir.try_exists().map_err(err)? {
            return Err("folder created concurrently".into());
        }
        fs::rename(&stage, dir).map_err(err)?;
        Ok(format!(
            "{} {report}, {} bytes",
            dir.display(),
            output.bytes
        ))
    });
    if result.is_err() {
        let _ = fs::remove_dir_all(&stage);
    }
    result
}
/// Single-file, offline Roblox Studio plugin. No source is read from a model.
pub const STUDIO_PLUGIN: &str = concat!(
    crate::studio_bridge::studio_effects_source!(),
    "\n",
    include_str!("../scripts/StudioPreview.luau"),
    "\n",
    include_str!("../scripts/StudioPlugin.luau"),
);

pub fn studio_bundle(scene: &Scene, dir: &Path, opts: &[&str]) -> Res<String> {
    let (limit, selector) = match opts {
        [] => (studio::LIMIT, None),
        [n, rest @ ..] if rest.len() < 2 => (
            n.parse().map_err(|_| "expected limit")?,
            rest.first().copied(),
        ),
        _ => return Err("studio folder [limit [clip|@pack]]".into()),
    };
    let names = scene.rig.selection(selector)?;
    let plan = studio::Prepared::new(scene, limit)?;
    bundle(dir, |out| {
        let mut files = vec![];
        if names.is_empty() {
            out.put("Model.glb", &plan.glb(scene, None)?)?;
            files.push("Model.glb".to_owned());
        } else {
            for (index, name) in names.iter().enumerate() {
                let filename = format!("{:02}_{name}.glb", index + 1);
                out.put(&filename, &plan.glb(scene, Some(name))?)?;
                files.push(filename)
            }
        }
        // Separate lossless copies make material repair possible even if a
        // Studio importer version fails to attach the embedded images.
        for (i, tex) in plan.textures().iter().enumerate() {
            let mut data = Vec::new();
            {
                let mut encoder = png::Encoder::new(&mut data, tex.width, tex.height);
                encoder.set_color(png::ColorType::Rgb);
                encoder.set_depth(png::BitDepth::Eight);
                encoder.set_compression(png::Compression::Fast);
                let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
                writer
                    .write_image_data(&tex.rgb)
                    .map_err(|e| e.to_string())?;
                writer.finish().map_err(|e| e.to_string())?;
            }
            out.put(&format!("Texture{:03}.png", i + 1), &data)?;
            if let Some((rough, metal)) = plan.packed(tex) {
                for (suffix, channel, factor) in [("R", 1, rough), ("M", 2, metal)] {
                    let gray: Vec<_> = tex
                        .rgb
                        .as_chunks::<3>()
                        .0
                        .iter()
                        .map(|c| (c[channel] as f32 * factor).round() as u8)
                        .collect();
                    let mut bytes = Vec::new();
                    {
                        let mut enc = png::Encoder::new(&mut bytes, tex.width, tex.height);
                        enc.set_color(png::ColorType::Grayscale);
                        let mut writer = enc.write_header().map_err(|e| e.to_string())?;
                        writer.write_image_data(&gray).map_err(|e| e.to_string())?;
                        writer.finish().map_err(|e| e.to_string())?;
                    }
                    out.put(&format!("Texture{:03}{suffix}.png", i + 1), &bytes)?;
                }
            }
        }
        out.put("manifest.json", &plan.manifest(&files)?)?;
        let extras = crate::studio_bridge::files(scene, &plan)?;
        let mut note = String::new();
        if !extras.is_empty() {
            let missing = scene
                .effects
                .images()
                .into_iter()
                .filter(|(name, _)| !scene.effects.assets.contains_key(*name))
                .count();
            note = format!(
                ", Effects.json ({} FX, {missing} unmapped PNGs)",
                scene.effects.items.len()
            );
        }
        for (name, bytes) in extras {
            out.put(&name, &bytes)?;
        }
        out.put("JoltCAD.lua", STUDIO_PLUGIN.as_bytes())?;
        out.put("Import.txt", include_bytes!("../docs/studio-import.txt"))?;
        if scene.rig.is_empty() {
            out.put(
                "WeldStatic.luau",
                include_bytes!("../scripts/WeldStatic.luau"),
            )?
        }
        Ok(format!("{} GLB, {}{note}", files.len(), plan.summary()))
    })
}
pub fn uvkit(scene: &Scene, selector: &str, dir: &Path, opts: &[&str]) -> Res<String> {
    let (size, padding) = crate::scene::atlas_params(opts)?;
    let items = scene.selected(selector)?;
    bundle(dir, |out| {
        let files = atlas::kit(&items, size, padding)?;
        let mut coverage = String::new();
        for (name, bytes) in &files {
            if name == "manifest.json" {
                let doc: serde_json::Value =
                    serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
                coverage = format!(
                    ", {} islands ({} unsampled)",
                    doc["island_count"], doc["unsampled_islands"]
                );
            }
            out.put(name, bytes)?
        }
        Ok(format!(
            "{} objects, {}x{}, {} files{coverage}",
            items.len(),
            size,
            size,
            files.len()
        ))
    })
}
pub fn frames(scene: &Scene, clip: &str, dir: &Path, opts: &[&str]) -> Res<String> {
    if !matches!(opts.len(), 0 | 1 | 3 | 5) {
        return Err("frames clip folder [fps [width height [az el]]]".into());
    }
    let fx = clip.strip_prefix("fx:");
    let duration = if let Some(seconds) = fx {
        seconds
            .parse::<f32>()
            .ok()
            .filter(|n| n.is_finite() && *n > 0. && *n <= 600.)
            .ok_or("expected fx:SECONDS in (0,600]")?
    } else {
        scene.rig.duration(clip)?
    };
    let integer = |i: usize, default: u32| {
        opts.get(i)
            .map(|v| v.parse())
            .transpose()
            .map(|v| v.unwrap_or(default))
            .map_err(|_| "expected whole number")
    };
    let angle = |i: usize, default: f32| {
        opts.get(i)
            .map(|v| v.parse())
            .transpose()
            .map(|v| v.unwrap_or(default))
            .map_err(|_| "expected degrees")
    };
    let (fps, w, h, az, el) = (
        integer(0, 24)?,
        integer(1, 640)?,
        integer(2, 640)?,
        angle(3, 32.)?,
        angle(4, 18.)?,
    );
    let count = (duration * fps as f32).ceil() as u32;
    if !(1..=60).contains(&fps) || count > 600 || w as u64 * h as u64 > 2_097_152 {
        return Err("frames needs 1..60 fps, <=600 frames, <=2,097,152 pixels per frame".into());
    }
    let reference = if fx.is_some() {
        match scene.playing_clip() {
            Some(name) => view::motion_bounds(scene, name)?,
            None => scene.display(0.)?,
        }
    } else {
        view::motion_bounds(scene, clip)?
    };
    bundle(dir, |out| {
        for i in 0..count {
            let t = i as f32 / fps as f32;
            let draws = if fx.is_some() {
                scene.display(t)?
            } else {
                scene.pose(clip, t)?
            };
            let png = view::render_pose(scene, &draws, t, (w, h), (az, el), &reference)?;
            out.put(&format!("{i:04}.png"), &png)?;
        }
        Ok(format!("{count} frames at {fps} fps"))
    })
}

/// A single camera track uses the saved playback, including animated effects.
/// The reference bounds are computed just once for the whole sequence.
pub fn shots(scene: &Scene, dir: &Path, opts: &[&str]) -> Res<String> {
    let [fps, w, h, keys @ ..] = opts else {
        return Err("expected fps width height and camera keys".into());
    };
    let integer = |s: &str| s.parse::<u32>().map_err(|_| "expected whole number");
    let (fps, w, h) = (integer(fps)?, integer(w)?, integer(h)?);
    if !(1..=60).contains(&fps)
        || !(1..=4096).contains(&w)
        || !(1..=4096).contains(&h)
        || w * h > 2_097_152
    {
        return Err("shots needs 1..60 fps, sides 1..4096 and <=2,097,152 pixels".into());
    }
    let path = view::Track::parse(keys)?;
    let count = path.count(fps)?;
    let reference = match scene.playing_clip() {
        Some(clip) => view::motion_bounds(scene, clip)?,
        None => scene.display(0.)?,
    };
    bundle(dir, |out| {
        for i in 0..count {
            let t = i as f32 / fps as f32;
            let png = path.render(scene, t, (w, h), &reference)?;
            out.put(&format!("{i:04}.png"), &png)?;
        }
        Ok(format!("{count} frames at {fps} fps"))
    })
}

pub fn session(scene: &Scene, dir: &Path, words: &[&str]) -> Res<String> {
    let child = |name: &str| {
        if safe(name) {
            Ok(dir.join(name))
        } else {
            Err("use a sibling name (no paths), ASCII letters digits . _ -")
        }
    };
    match words {
        ["build", dest, src] => crate::session::build_file(&child(dest)?, &child(src)?),
        ["trace", camera, file, samples, seed, opts @ ..]
            if opts.len() <= 1 && file.ends_with(".png") =>
        {
            let path = child(file)?;
            let bytes = view::trace::render(
                scene,
                camera,
                samples.parse().map_err(|_| "expected sample count")?,
                seed.parse().map_err(|_| "expected unsigned seed")?,
                opts.first()
                    .unwrap_or(&".1")
                    .parse()
                    .map_err(|_| "expected light radius")?,
            )?;
            crate::session::write_atomic(&path, &bytes, false)?;
            Ok(format!("{file} {} bytes", bytes.len()))
        }
        ["lod", selector, dest, targets @ ..] if (1..=6).contains(&targets.len()) => {
            let items = scene.selected(selector)?;
            if items.iter().any(|(name, _)| scene.rig.is_bound(name))
                || !scene.effects.items.is_empty()
            {
                return Err("lod requires static meshes without effects".into());
            }
            bundle(&child(dest)?, |out| {
                let mut report = Vec::new();
                for (i, target) in targets.iter().enumerate() {
                    let mut level = items.clone();
                    let mut cache = std::collections::HashMap::new();
                    let mut triangles = 0;
                    for (id, d) in &mut level {
                        let key = std::sync::Arc::as_ptr(&d.mesh);
                        if let std::collections::hash_map::Entry::Vacant(slot) = cache.entry(key) {
                            let mesh = crate::optimize::edit(&d.mesh, "decimate", &[target])
                                .map_err(|e| format!("{id}: {e}"))?;
                            if mesh.indices.len() / 3
                                > target.parse().map_err(|_| "invalid triangle count")?
                                || crate::surface::audit(&mesh) != [0; 3]
                            {
                                return Err(format!("{id}: cannot meet LOD budget safely"));
                            }
                            slot.insert(std::sync::Arc::new(mesh));
                        }
                        d.mesh = cache[&key].clone();
                        triangles += d.mesh.indices.len() / 3;
                    }
                    let file = format!("Level{i}.glb");
                    out.put(&file, &crate::exchange::glb(&level)?)?;
                    report.push(format!("{file} {triangles} tris"));
                }
                Ok(report.join(", "))
            })
        }
        ["shots", dest, opts @ ..] => shots(scene, &child(dest)?, opts),
        ["studio", dest, opts @ ..] => studio_bundle(scene, &child(dest)?, opts),
        ["uvkit", id, dest, opts @ ..] => uvkit(scene, id, &child(dest)?, opts),
        ["frames", clip, dest, opts @ ..] => frames(scene, clip, &child(dest)?, opts),
        ["export", filename, opts @ ..] if filename.ends_with(".glb") => {
            let path = child(filename)?;
            let bytes = scene.export_glb(opts)?;
            crate::session::write_atomic(&path, &bytes, false)?;
            Ok(format!("{filename} {} bytes", bytes.len()))
        }
        _ => Err("invalid output arguments, use help".into()),
    }
}

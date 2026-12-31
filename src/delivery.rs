//! Folder exports share one implementation between MCP, CLI and Rust callers.
use crate::{Scene, atlas, studio, view};
use std::{fs, io::Write, path::Path};
type Res<T> = Result<T, String>;
fn err(e: std::io::Error) -> String {
    e.to_string()
}

pub fn safe(s: &str) -> bool {
    if s.is_empty()
        || s.starts_with('.')
        || s.ends_with('.')
        || s.len() > 128
        || !s
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    {
        return false;
    }
    let stem = s.split('.').next().unwrap_or("");
    if matches!(stem.len(), 3 | 4) {
        let mut up = [0u8; 4];
        for (dst, &src) in up.iter_mut().zip(stem.as_bytes()) {
            *dst = src.to_ascii_uppercase();
        }
        if matches!(
            &up[..stem.len()],
            b"CON"
                | b"PRN"
                | b"AUX"
                | b"NUL"
                | b"COM1"
                | b"COM2"
                | b"COM3"
                | b"COM4"
                | b"COM5"
                | b"COM6"
                | b"COM7"
                | b"COM8"
                | b"COM9"
                | b"LPT1"
                | b"LPT2"
                | b"LPT3"
                | b"LPT4"
                | b"LPT5"
                | b"LPT6"
                | b"LPT7"
                | b"LPT8"
                | b"LPT9"
        ) {
            return false;
        }
    }
    true
}
pub(crate) struct Output<'a> {
    path: &'a Path,
    bytes: usize,
}
impl Output<'_> {
    pub(crate) fn put(&mut self, name: &str, data: &[u8]) -> Res<()> {
        crate::operation::checkpoint()?;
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
        f.write_all(data).map_err(err)
    }
}
pub(crate) fn bundle(dir: &Path, build: impl FnOnce(&mut Output) -> Res<String>) -> Res<String> {
    if dir.try_exists().map_err(err)? || dir.file_name().is_none() {
        return Err("choose an unused folder".into());
    }
    let parent = dir
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let stage = {
        let mut attempt = 0;
        loop {
            let candidate = crate::parse::temp_path(parent, ".forge-bundle", "");
            match fs::create_dir(&candidate) {
                Ok(()) => break candidate,
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && attempt < 8 => {
                    attempt += 1;
                }
                Err(e) => return Err(err(e)),
            }
        }
    };
    let mut output = Output {
        path: &stage,
        bytes: 0,
    };
    let result = build(&mut output).and_then(|report| {
        if dir.try_exists().map_err(err)? {
            return Err("folder created concurrently".into());
        }
        crate::operation::stage("publish");
        crate::operation::checkpoint()?;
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
pub fn studio_plugin() -> String {
    format!(
        "{}\n{}\n{}",
        crate::studio_bridge::effects_source(),
        include_str!("../scripts/StudioPreview.luau"),
        include_str!("../scripts/StudioPlugin.luau"),
    )
}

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
            let data = if let Some(cut) = plan.cutout(tex) {
                let (w, h, rgba) = crate::finish::with_alpha(Some(tex), cut)?;
                crate::media::encode_rgba_png(w, h, &rgba, true)?
            } else if tex.is_grayscale() {
                crate::media::encode_gray_png(tex.width, tex.height, &tex.rgb, true)?
            } else {
                crate::media::encode_rgb_png(tex.width, tex.height, &tex.rgb, true)?
            };
            out.put(&format!("Texture{:03}.png", i + 1), &data)?;
        }
        out.put("manifest.json", &plan.manifest(&files)?)?;
        let extras = crate::studio_bridge::files(scene, &plan)?;
        let mut note = String::new();
        if !extras.is_empty() {
            let (count, missing) = scene.fx_studio_stats();
            note = format!(", Effects.json ({count} FX, {missing} unmapped PNGs)");
        }
        for (name, bytes) in extras {
            out.put(&name, &bytes)?;
        }
        out.put("JoltCAD.lua", studio_plugin().as_bytes())?;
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
    let mapped = scene.fx_frames();
    let scene = mapped.as_ref();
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
    if !(1..=60).contains(&fps)
        || !(1..=600).contains(&count)
        || !(1..=4096).contains(&w)
        || !(1..=4096).contains(&h)
        || w as u64 * h as u64 > 2_097_152
    {
        return Err(
            "frames needs 1..60 fps, 1..600 frames, sides 1..4096 and <=2,097,152 pixels per frame"
                .into(),
        );
    }
    if !az.is_finite() || !el.is_finite() || !(-90.0..=90.0).contains(&el) {
        return Err("finite azimuth and elevation -90..90 required".into());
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
            let timed = scene.fx_frame(t, fx.is_none().then_some(clip))?;
            let png = view::render_pose(timed.as_ref(), &draws, t, (w, h), (az, el), &reference)?;
            out.put(&format!("{i:04}.png"), &png)?;
        }
        Ok(format!("{count} frames at {fps} fps"))
    })
}

/// One model file, by its ending: FBX or GLB.
pub fn model(scene: &Scene, file: &str, opts: &[&str]) -> Result<Vec<u8>, String> {
    let glb = scene.export_glb(opts)?;
    if file.ends_with(".fbx") {
        use crate::exchange::fbx;
        return fbx::from_glb(&glb, fbx::Pictures::Inside);
    }
    Ok(glb)
}

/// What a written GLB holds, taken from the file itself.
fn contents(glb: &[u8]) -> Option<String> {
    let word = |at: usize| Some(u32::from_le_bytes(glb.get(at..at + 4)?.try_into().ok()?));
    if glb.get(..4)? != b"glTF" || word(8)? as usize != glb.len() {
        return None;
    }
    let v: serde_json::Value =
        serde_json::from_slice(glb.get(20..20 + word(12)? as usize)?).ok()?;
    let list = |k: &str| v[k].as_array().map_or(&[][..], Vec::as_slice);
    let number = |v: &serde_json::Value| v.as_u64().map(|n| n as usize);
    let triangles = |mesh: &serde_json::Value| -> usize {
        let parts = mesh["primitives"].as_array().map_or(&[][..], Vec::as_slice);
        let count = |p: &serde_json::Value| {
            let at = number(&p["indices"]).or_else(|| number(&p["attributes"]["POSITION"]))?;
            number(&list("accessors").get(at)?["count"])
        };
        parts.iter().filter_map(count).sum::<usize>() / 3
    };
    let meshes = list("nodes").iter().filter_map(|n| number(&n["mesh"]));
    let (mut parts, mut tris) = (0, 0);
    for m in meshes {
        parts += 1;
        tris += triangles(list("meshes").get(m)?);
    }
    let mut out = format!(
        "{parts} parts, {tris} tris, {} materials, {} pictures",
        list("materials").len(),
        list("images").len()
    );
    if let Some(skin) = list("skins").first() {
        let bones = skin["joints"].as_array().map_or(0, Vec::len);
        out += &format!(", {bones} bones");
    }
    for clip in list("animations") {
        let end = clip["samplers"]
            .as_array()?
            .iter()
            .filter_map(|s| list("accessors").get(number(&s["input"])?)?["max"][0].as_f64())
            .fold(0., f64::max);
        let name = clip["name"].as_str().unwrap_or("clip");
        out += &format!(", clip {name} {} s", (end * 100.).round() / 100.);
    }
    Some(out)
}

/// A single camera track uses the saved playback, including animated effects.
/// The reference bounds are computed just once for the whole sequence.
pub fn shots(scene: &Scene, dir: &Path, opts: &[&str]) -> Res<String> {
    let mapped = scene.fx_frames();
    let scene = mapped.as_ref();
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
            crate::session::publish(&path, &bytes)?;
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
        ["export", filename, opts @ ..]
            if filename.ends_with(".glb") || filename.ends_with(".fbx") =>
        {
            let path = child(filename)?;
            let bytes = model(scene, filename, opts)?;
            crate::session::publish(&path, &bytes)?;
            let size = bytes.len();
            drop(bytes);
            let written = std::fs::read(&path).map_err(|e| format!("{filename}: {e}"))?;
            if written.len() != size {
                return Err(format!("{filename} is incomplete on disk"));
            }
            let holds = contents(&written).map_or(String::new(), |c| format!(", read back: {c}"));
            Ok(format!("{filename} {size} bytes{holds}"))
        }
        _ => Err("invalid output arguments, use help".into()),
    }
}

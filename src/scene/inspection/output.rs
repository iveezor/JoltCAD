use super::*;
use crate::{delivery, operation};
use render::Pass;
use ring::digest::{SHA256, digest};
use sheet::Sheet;

fn parse(s: &Scene, words: &str) -> Res<Vec<Pass>> {
    let mut passes = Vec::new();
    let mut names = HashSet::new();
    for token in words.split(',') {
        if passes.len() >= 24 {
            return Err("at most 24 inspection passes".into());
        }
        let pass = Pass::parse(s, token)?;
        if !names.insert(file_stem(&pass).to_ascii_lowercase()) {
            return Err("duplicate or colliding inspection pass".into());
        }
        passes.push(pass);
    }
    Ok(passes)
}

fn file_stem(pass: &Pass) -> String {
    pass.name().replace('*', "_all")
}

fn reference(dir: &Path, name: &str, size: (usize, usize)) -> Res<Vec<u32>> {
    let image = surface::read_texture(dir, name)?;
    if size != (image.width as usize, image.height as usize) {
        return Err("reference dimensions must match the locked output exactly".into());
    }
    Ok(image
        .rgb
        .as_chunks::<3>()
        .0
        .iter()
        .map(|&[r, g, b]| u32::from_be_bytes([0, r, g, b]))
        .collect())
}

fn difference(before: &[u32], after: &[u32]) -> Vec<u32> {
    before
        .iter()
        .zip(after)
        .map(|(&a, &b)| {
            let diff = |shift: u32| {
                ((a >> shift) & 255u32)
                    .abs_diff((b >> shift) & 255)
                    .saturating_mul(4)
                    .min(255)
            };
            diff(16) << 16 | diff(8) << 8 | diff(0)
        })
        .collect()
}

struct Check {
    setup: Lock,
    passes: Vec<Pass>,
}
fn checks(s: &Scene, lock: &Lock, frames: usize, passes: &[Pass], verify: bool) -> Res<Vec<Check>> {
    let mut work = render::Work::default();
    work.reserve(s, lock, passes, frames, 0)?;
    let mut plan = Vec::new();
    if !verify {
        return Ok(plan);
    }
    // Color, ID and normal pixels must agree with a fresh, uncropped
    // image. Local legends, normalized depth, visibility of a mark and
    // highlight neighbours deliberately depend on the output window.
    let (full, local): (Vec<_>, Vec<_>) = passes.iter().cloned().partition(|p| {
        lock.size() == lock.film
            || matches!(
                p,
                Pass::Quick
                    | Pass::Trace
                    | Pass::Native
                    | Pass::Fx
                    | Pass::Normal
                    | Pass::Ids
                    | Pass::Object(_)
            )
    });
    let retained = lock.size().0 * lock.size().1 * passes.len();
    for (wide, passes) in [(true, full), (false, local)] {
        if passes.is_empty() {
            continue;
        }
        let mut setup = lock.clone();
        if wide {
            setup.crop = [0, 0, lock.film.0, lock.film.1];
        }
        work.reserve(s, &setup, &passes, frames, retained)?;
        plan.push(Check { setup, passes });
    }
    Ok(plan)
}

pub(super) fn examine(s: &Scene, fields: &[&str], dir: &Path) -> Res<String> {
    let ["examine", folder, name, args @ ..] = fields else {
        return Err("examine NEW_FOLDER lock [passes=quick,trace,...] [frame=N] [cache=on|off] [verify=on|off] [reference=file.png]".into());
    };
    if !delivery::safe(folder) {
        return Err("expected an unused sibling folder".into());
    }
    let lock = lock(s, name)?;
    let opts = options(args, &["passes", "frame", "cache", "verify", "reference"])?;
    let passes = parse(s, opts.get("passes").copied().unwrap_or("quick"))?;
    let cache = toggle(opts.get("cache").copied().unwrap_or("on"))?;
    let verify = toggle(opts.get("verify").copied().unwrap_or("off"))?;
    if !cache && verify {
        return Err("verify compares cache=on with a forced fresh render".into());
    }
    let indices = if let Some(word) = opts.get("frame") {
        vec![count(word, 0, lock.frames - 1)?]
    } else {
        (0..lock.frames).collect::<Vec<_>>()
    };
    let prepared = lock.apply(s)?;
    let checks = checks(&prepared, lock, indices.len(), &passes, verify)?;
    let reference = if let Some(file) = opts.get("reference") {
        if indices.len() != 1 {
            return Err("reference comparison needs a single frame".into());
        }
        let index = [Pass::Trace, Pass::Native, Pass::Quick]
            .iter()
            .find_map(|v| passes.iter().position(|p| v == p))
            .ok_or("reference comparison needs a color pass")?;
        Some((index, *file, reference(dir, file, lock.size())?))
    } else {
        None
    };
    delivery::bundle(&dir.join(folder), |out| {
        operation::checkpoint()?;
        let diagnostics = passes.iter().any(|p| matches!(p, Pass::Diagnostic(_)));
        let mut sheet = Sheet::new(lock, &indices, passes.len(), diagnostics);
        let mut info = json!({
            "format":"joltcad-inspection-1","setup":lock.json(),"changes":lock.changes(s,None),
            "timeline":timecheck(s,lock)?,"indices":indices,"sheet_frames":sheet.frames,"cache":cache,
            "verified_against_fresh":verify,"pixel_origin":"top left, integer centers, relative to crop",
            "verified_full_film":checks.iter().filter(|c|c.setup.size()==lock.film)
                .flat_map(|c|c.passes.iter().map(Pass::name)).collect::<Vec<_>>(),
            "passes":passes.iter().map(Pass::name).collect::<Vec<_>>(),
        });
        if passes.contains(&Pass::Ids) {
            info["object_ids"] = json!(
                s.object_indices()
                    .map(|(id, i)| json!([i + 1, id]))
                    .collect::<Vec<_>>()
            );
        }
        if lock.look.chart {
            let (png, patches) = beauty::chart(&lock.look)?;
            out.put("chart.png", &png)?;
            info["chart"] = patches;
        }
        let mut frames = Vec::with_capacity(indices.len());
        let mut first_pixels = Vec::new();
        let mut report_size = 0usize;
        let mut reused = 0;
        for &i in &indices {
            let result = render::frame(&prepared, lock, &passes, i, cache)?;
            if indices.len() > 1 {
                let fingerprint = |image: &Vec<u32>| digest(&SHA256, bytemuck::cast_slice(image));
                if i == indices[0] {
                    first_pixels = result.images.iter().map(fingerprint).collect();
                } else if Some(&i) == indices.last() {
                    for ((pass, first), last) in
                        passes.iter().zip(&first_pixels).zip(&result.images)
                    {
                        info["first_last_equal"][pass.name()] =
                            json!(first.as_ref() == fingerprint(last).as_ref());
                    }
                }
            }
            for check in &checks {
                let reference = render::frame(&prepared, &check.setup, &check.passes, i, false)?;
                for (pass, fresh) in check.passes.iter().zip(reference.images) {
                    let position = passes
                        .iter()
                        .position(|p| p == pass)
                        .expect("verified pass is in request");
                    let expected = if check.setup.size() == lock.size() {
                        fresh
                    } else {
                        lock.projection(0.).window(&fresh, lock.film.0)
                    };
                    if result.images[position] != expected {
                        return Err(format!(
                            "cached {} differs from fresh render at frame {i}",
                            pass.name()
                        ));
                    }
                }
            }
            let mut report = result.report;
            if report["static_tree_reused"] == true {
                reused += 1;
            }
            if let Some((index, file, before)) = &reference {
                let after = &result.images[*index];
                let delta = difference(before, after);
                out.put("difference.png", &view::png(delta, lock.size())?)?;
                let mut comparison = rgb_delta(before, after);
                comparison["reference"] = json!(file);
                comparison["pass"] = json!(passes[*index].name());
                for (p, mask) in passes.iter().zip(&result.images) {
                    if matches!(p, Pass::Mask(_) | Pass::Object(_)) {
                        let mut inside = 0;
                        let mut outside = 0;
                        for ((a, b), m) in before.iter().zip(after).zip(mask) {
                            if a != b {
                                if *m == 0 {
                                    outside += 1;
                                } else {
                                    inside += 1;
                                }
                            }
                        }
                        comparison["masks"][p.name()] =
                            json!({"changed_inside":inside,"changed_outside":outside});
                    }
                }
                info["comparison"] = comparison;
            }
            operation::stage("inspection_encode");
            let mut files = Vec::new();
            for (pass, image) in passes.iter().zip(result.images) {
                operation::checkpoint()?;
                let stem = file_stem(pass);
                let filename = if indices.len() == 1 {
                    format!("{stem}.png")
                } else {
                    format!("{stem}_{i:04}.png")
                };
                let stats = match pass {
                    Pass::Quick => &report["quick_highlights"],
                    Pass::Trace | Pass::Highlights => &report["trace_highlights"],
                    _ => &report["passes"][pass.name()],
                };
                sheet.add(lock, i, &pass.name(), &image, stats);
                out.put(&filename, &view::png(image, lock.size())?)?;
                files.push(filename);
            }
            report["files"] = json!(files);
            report_size += serde_json::to_vec(&report)
                .map_err(|e| e.to_string())?
                .len();
            if report_size > 16 << 20 {
                return Err("review reports exceed 16 MiB, reduce the frame count".into());
            }
            frames.push(report);
        }
        info["frames"] = Value::Array(frames);
        out.put("sheet.png", &sheet.png()?)?;
        let bytes = serde_json::to_vec(&info).map_err(|e| e.to_string())?;
        out.put("manifest.json", &bytes)?;
        operation::checkpoint()?;
        Ok(format!(
            "inspection={name} frames={} passes={} reused_static={reused} verified={verify} sheet.png manifest.json",
            indices.len(),
            passes.len()
        ))
    })
}

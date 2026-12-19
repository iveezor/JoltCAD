//! Quantitative checks on the evaluated geometry and saved review image.
use super::*;
use crate::{operation::checkpoint, rays::Tree};
use contact::{Budget, Pairs, Solid, SolidCache};
use rayon::prelude::*;
use std::collections::HashSet;

fn deviation(s: &Scene, selector: &str, target: &str, tolerance: f64) -> Res<String> {
    let ids = s.select(selector)?;
    if ids.iter().any(|v| v == target) {
        return Err("select distinct test and reference objects".into());
    }
    let solid = Solid::new(s.get(target)?)?;
    let mut budget = Budget::default();
    let mut stack = Vec::with_capacity(64);
    let mut max = (0., String::new(), 0, V::ZERO, V::ZERO);
    let (mut n, mut outside, mut sum) = (0usize, 0, 0.);
    for name in &ids {
        let o = s.get(name)?;
        if o.tris() > 250_000 {
            return Err("deviation limit of 250k triangles per object".into());
        }
        let mut seen = HashSet::with_capacity(o.mesh.positions.len());
        for (i, &p) in o.mesh.positions.iter().enumerate() {
            if i.is_multiple_of(1024) {
                checkpoint()?;
            }
            if !seen.insert(surface::key(p)) {
                continue;
            }
            let v = checked(world(o, Vec3::from(p).as_dvec3()))?;
            let (d2, q) = solid.nearest_with_stack(v, &mut stack, &mut budget)?;
            let d = d2.sqrt();
            if n == 0 || d > max.0 {
                max = (d, name.clone(), i, v, q);
            }
            n += 1;
            sum += d2;
            if d > tolerance + 1e-10 {
                outside += 1;
            }
        }
    }
    if n == 0 {
        return Err("no measured vertices".into());
    }
    let view = (max.3 - max.4).normalize_or(V::Z);
    let (az, el) = angles(view);
    Ok(format!(
        "reference={target} vertices={n} max_mm={:.7} rms_mm={:.7} outside={outside} pass={} part={} vertex={} at_m={} closest_m={} az={az:.4} el={el:.4}",
        max.0 * 1000.,
        (sum / n as f64).sqrt() * 1000.,
        outside == 0,
        max.1,
        max.2,
        xyz(max.3),
        xyz(max.4)
    ))
}

fn angles(view: V) -> (f64, f64) {
    if view.truncate().length() < 1e-10 {
        return (0., view.z.signum() * 90.);
    }
    (
        view.x.atan2(-view.y).to_degrees(),
        view.z.clamp(-1., 1.).asin().to_degrees(),
    )
}

fn clip(s: &Scene, name: &str, v: &str) -> Res<String> {
    let threshold = count(v, 1, 255)? as u8;
    checkpoint()?;
    let bytes = crate::view::render_saved(s, name)?;
    let (width, height, color_type, rgb) = crate::media::decode_png(&bytes, 4096, 16_777_216)?;
    let channels = match color_type {
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        _ => return Err("unexpected saved image channels".into()),
    };
    let n = (width * height) as usize;
    let (mut any, mut all, mut peak, mut first) = (0usize, 0usize, 0u8, None);
    for (i, c) in rgb.chunks_exact(channels).enumerate() {
        if i.is_multiple_of(65536) {
            checkpoint()?;
        }
        peak = peak.max(*c[..3].iter().max().unwrap());
        if c[..3].iter().any(|&x| x >= threshold) {
            any += 1;
            first.get_or_insert_with(|| format!("{},{}", i % width as usize, i / width as usize));
        }
        if c[..3].iter().all(|&x| x >= threshold) {
            all += 1;
        }
    }
    Ok(format!(
        "camera={name} threshold={threshold} pixels={n} peak={peak} any_channel={any} all_channels={all} fraction={:.9} first_xy={}",
        any as f64 / n as f64,
        first.as_deref().unwrap_or("-")
    ))
}

pub(super) fn prepare(items: &[Draw], samples: usize, limit: usize, err: &str) -> Res<Tree> {
    let tris = items
        .iter()
        .map(|d| d.mesh.indices.len() / 3)
        .sum::<usize>();
    if tris > 250_000 || samples > limit / tris.max(1) {
        return Err(err.into());
    }
    checkpoint()?;
    Tree::new(items)
}

fn leaks(s: &Scene, sel: &str, plane: &str, args: &[&str]) -> Res<String> {
    let [w, h, limit, nx, ny, opts @ ..] = args else {
        return Err("lightleak S datum width height reach nx ny [strict]".into());
    };
    let strict = match opts {
        [] => false,
        ["strict"] => true,
        _ => return Err("expected strict".into()),
    };
    let (width, height, reach) = (positive(s, w)?, positive(s, h)?, positive(s, limit)?);
    let frame = frame(s, plane)?;
    let (nx, ny) = (count(nx, 1, 256)?, count(ny, 1, 256)?);
    let items = s
        .selected(sel)?
        .into_iter()
        .map(|(_, d)| d)
        .collect::<Vec<_>>();
    let tree = prepare(
        &items,
        nx * ny,
        320_000_000,
        "ray budget exceeded, reduce the sampling grid or selection",
    )?;
    let d = -frame.axis().as_vec3();
    let rows: Res<Vec<Vec<(usize, usize, V)>>> = (0..ny)
        .into_par_iter()
        .map(|j| {
            checkpoint()?;
            let mut row = Vec::new();
            for i in 0..nx {
                let p = checked(frame.to_world(V::new(
                    width * ((i as f64 + 0.5) / nx as f64 - 0.5),
                    height * ((j as f64 + 0.5) / ny as f64 - 0.5),
                    0.,
                )))?;
                if tree.cast(&items, p.as_vec3(), d, reach as f32).is_none() {
                    row.push((i, j, p));
                }
            }
            Ok(row)
        })
        .collect();
    let (mut misses, mut first, mut cell, mut centroid) = (0usize, V::ZERO, (0, 0), V::ZERO);
    for (i, j, p) in rows?.into_iter().flatten() {
        if misses == 0 {
            first = p;
            cell = (i, j);
        }
        misses += 1;
        centroid += p;
    }
    let (az, el) = angles(frame.axis());
    let mut report = format!(
        "selector={sel} datum={plane} rays={} hits={} misses={misses} open_area_mm2={:.5} az={az:.4} el={el:.4} direction={}",
        nx * ny,
        nx * ny - misses,
        width * height * 1e6 * misses as f64 / (nx * ny) as f64,
        xyz(d.as_dvec3())
    );
    if misses > 0 {
        let _ = write!(
            report,
            " first_cell={},{} first_m={} mean_origin_m={}",
            cell.0,
            cell.1,
            xyz(first),
            xyz(centroid / misses as f64)
        );
        if strict {
            return Err(report);
        }
    }
    Ok(report)
}

/// Count samples where a ray first encounters glazing and its next opaque
/// surface belongs to the cabin. Everything outside the glass set occludes.
fn through(s: &Scene, camera: &str, interior: &str, glass: &str, size: &str) -> Res<String> {
    let cabin = s.select(interior)?.into_iter().collect::<BTreeSet<_>>();
    let windows = s.select(glass)?.into_iter().collect::<BTreeSet<_>>();
    if !cabin.is_disjoint(&windows) {
        return Err("glazing and cabin selections overlap".into());
    }
    let (eye, rays) = reference::camera_rays(s, camera, count(size, 8, 256)?)?;
    let (mut pane, mut opaque, mut names) = (vec![], vec![], vec![]);
    for (name, o) in s.objects.iter() {
        if windows.contains(name) {
            pane.push(o.draw(s));
        } else {
            opaque.push(o.draw(s));
            names.push(name.as_str());
        }
    }
    let opaque_glazing = pane
        .iter()
        .filter(|o| {
            !o.mat
                .finish
                .as_deref()
                .is_some_and(crate::Finish::transparent)
        })
        .count();
    let err = "ray budget exceeded, reduce the sampling grid or selection";
    let glazing = prepare(&pane, rays.len(), 320_000_000, err)?;
    let solid = prepare(&opaque, rays.len(), 320_000_000, err)?;
    let hits: Res<Vec<Option<usize>>> = rays
        .par_iter()
        .enumerate()
        .map(|(i, &dir)| {
            if i.is_multiple_of(128) {
                checkpoint()?;
            }
            if let Some(front) = glazing.cast(&pane, eye, dir, f32::INFINITY)
                && let Some(hit) = solid.cast(&opaque, eye, dir, f32::INFINITY)
                && hit.distance > front.distance
            {
                return Ok(Some(hit.object));
            }
            Ok(None)
        })
        .collect();
    let mut pixels = 0;
    let mut visible = BTreeSet::new();
    let mut n = 0;
    for obj in hits?.into_iter().flatten() {
        n += 1;
        let id = names[obj];
        if cabin.contains(id) {
            pixels += 1;
            visible.insert(id);
        }
    }
    let ids = visible
        .iter()
        .take(32)
        .copied()
        .collect::<Vec<_>>()
        .join(",");
    Ok(format!(
        "camera={camera} rays={} method=sightlines opaque_glazing={opaque_glazing} glass_with_backing={n} through_pixels={pixels} cabin_parts={} first_ids={ids}",
        rays.len(),
        visible.len()
    ))
}

fn cabin(
    s: &Scene,
    glass: &str,
    surround: &str,
    trim: &str,
    backing: &str,
    limit: &str,
) -> Res<String> {
    let threshold = length(s, limit)?;
    if threshold < 0. {
        return Err("expected nonnegative trim float tolerance".into());
    }
    let mut work = Budget::default();
    let mut cache = SolidCache::default();
    let glazing = Pairs::new(s, glass, surround, 1)?.nearest_cached(s, &mut cache, &mut work)?;
    let pieces = s.select(trim)?;
    if pieces.len() > 128 {
        return Err("select at most 128 trim components".into());
    }
    let backing_ids = s.select(backing)?;
    let mut highest = (0., String::new(), V::ZERO);
    let mut floating = 0;
    for part in &pieces {
        checkpoint()?;
        let gap = Pairs::from_lists(s, vec![part.clone()], backing_ids.clone(), pieces.len())?
            .nearest_cached(s, &mut cache, &mut work)?;
        if gap.gap() > threshold + 1e-10 {
            floating += 1;
        }
        if gap.gap() > highest.0 || highest.1.is_empty() {
            highest = (gap.gap(), part.clone(), gap.pa);
        }
    }
    Ok(format!(
        "glass_contact={} glass_pair={},{} glass_at_m={} glass_gap_mm={:.6} trim_count={} floating={floating} worst_trim={} float_mm={:.6} trim_at_m={}",
        glazing.contact(),
        glazing.a,
        glazing.b,
        xyz(glazing.pa),
        glazing.gap() * 1000.,
        pieces.len(),
        highest.1,
        highest.0 * 1000.,
        xyz(highest.2)
    ))
}

// Use a canonical endpoint order to intersect a shared edge identically from
// both faces, even where the mesh splits UV and normal vertices.
fn section(s: &Scene, selector: &str, datum: &str, offset: &str) -> Res<String> {
    let f = frame(s, datum)?;
    let first = count(offset, 0, 250_000)?;
    let key = |p: V| p.to_array().map(|x| (x * 1e8).round() as i64);
    let mut coords = BTreeMap::new();
    let mut edges = BTreeSet::new();
    let mut coplanar = 0;
    let mut work = 0;
    for id in s.select(selector)? {
        let o = s.get(&id)?;
        work += o.tris();
        if work > 250_000 {
            return Err("section selection exceeds 250k triangles".into());
        }
        for (i, tri) in o.mesh.indices.as_chunks::<3>().0.iter().enumerate() {
            if i.is_multiple_of(2048) {
                checkpoint()?;
            }
            let p = triangle(o, *tri);
            let d = p.map(|p| {
                let x = (p - f.p).dot(f.axis());
                if x.abs() < 1e-10 { 0. } else { x }
            });
            if d == [0.; 3] {
                coplanar += 1;
                continue;
            }
            let mut points = BTreeSet::new();
            for a in 0..3 {
                let b = (a + 1) % 3;
                let (sa, sb) = (d[a] >= 0., d[b] >= 0.);
                if sa == sb {
                    continue;
                }
                let q = if d[a] == 0. {
                    p[a]
                } else if d[b] == 0. {
                    p[b]
                } else {
                    let (i, j) = if d[a] < 0. { (a, b) } else { (b, a) };
                    p[i].lerp(p[j], d[i] / (d[i] - d[j]))
                };
                let k = key(checked(q)?);
                coords.entry(k).or_insert(q);
                points.insert(k);
            }
            if points.len() == 2 {
                edges.insert((*points.first().unwrap(), *points.last().unwrap()));
            }
        }
    }
    if first > edges.len() {
        return Err("section offset past end".into());
    }
    let mut valence = BTreeMap::new();
    let mut distance = 0.;
    let mut detail = String::new();
    for (i, &(a, b)) in edges.iter().enumerate() {
        *valence.entry(a).or_insert(0usize) += 1;
        *valence.entry(b).or_insert(0usize) += 1;
        let (a, b) = (coords[&a], coords[&b]);
        distance += a.distance(b);
        if (first..first + 96).contains(&i) {
            let _ = write!(detail, "\n{i} {} {}", xyz(a), xyz(b));
        }
    }
    Ok(format!(
        "section={datum} segments={} length_m={distance:.10} open_ends={} branches={} coplanar_faces={coplanar} offset={first} more={}{detail}",
        edges.len(),
        valence.values().filter(|&&n| n == 1).count(),
        valence.values().filter(|&&n| n > 2).count(),
        edges.len() > first + 96
    ))
}

pub(super) fn query(s: &Scene, f: &[&str]) -> Res<Option<String>> {
    Ok(Some(match f {
        ["bodydeviation", sel, target, opts @ ..] if opts.len() <= 1 => deviation(
            s,
            sel,
            target,
            positive(s, opts.first().copied().unwrap_or("0.2mm"))?,
        )?,
        ["clipreport", camera, opts @ ..] if opts.len() <= 1 => {
            clip(s, camera, opts.first().copied().unwrap_or("254"))?
        }
        ["lightleak", sel, datum, args @ ..] => leaks(s, sel, datum, args)?,
        ["throughglass", camera, cabin, glass, opts @ ..] if opts.len() <= 1 => through(
            s,
            camera,
            cabin,
            glass,
            opts.first().copied().unwrap_or("48"),
        )?,
        ["cabinfit", glass, surround, trim, host, tol] => {
            cabin(s, glass, surround, trim, host, tol)?
        }
        ["bodysection", sel, datum, opts @ ..] if opts.len() <= 1 => {
            section(s, sel, datum, opts.first().copied().unwrap_or("0"))?
        }
        ["bodycomb", name, axis, row, opts @ ..] if opts.len() <= 2 => panels::curvature_comb(
            s,
            name,
            axis,
            row,
            opts.first().copied().unwrap_or("10mm"),
            opts.get(1).copied().unwrap_or("0"),
        )?,
        _ => return Ok(None),
    }))
}

//! Eye-level Studio proofs. Only the visibility pass uses clipped triangles.
use super::{
    Backdrop, Draw, Frame, MAX_AREA, Mode, Pass, Scene, SkyCache, check_size, encode_png,
    shade_frame, studio_bounds,
};
use crate::Mesh;
use glam::{Vec2, Vec3, vec2};
use rayon::prelude::*;
use std::sync::Arc;

const NEAR: f32 = 0.03;

/// Frame a Studio PNG from a fixed position in world meters. The target sets
/// only the direction. FOV is vertical in degrees and world +Z stays up.
pub fn render_camera(
    scene: &Scene,
    time: f32,
    width: u32,
    height: u32,
    eye: [f32; 3],
    target: [f32; 3],
    fov: f32,
) -> Result<Vec<u8>, String> {
    check_size(width, height)?;
    if !time.is_finite() || time < 0. {
        return Err("preview time must be finite and nonnegative".into());
    }
    let timed = scene.fx_frame(time, None)?;
    let result = interior(
        timed.as_ref(),
        &scene.display(time)?,
        &[],
        (width as usize, height as usize),
        (eye, target, fov),
        None,
        Mode::Studio,
    )?;
    encode_png(result.flatten(time), width, height)
}

pub(super) fn interior(
    scene: &Scene,
    items: &[Draw],
    reference: &[Draw],
    (width, height): (usize, usize),
    (eye, target, fov): ([f32; 3], [f32; 3], f32),
    motion: Option<&mut SkyCache>,
    mode: Mode,
) -> Result<Backdrop, String> {
    if !(5.0..=150.0).contains(&fov) {
        return Err("camera fov must be 5..150 vertical degrees".into());
    }
    let position = Vec3::from(eye);
    let target = Vec3::from(target);
    if [position, target]
        .iter()
        .any(|p| !p.is_finite() || p.abs().max_element() > 1e6)
    {
        return Err("camera eye and target must be finite within ±1e6 meters".into());
    }
    let eye = (position - target)
        .try_normalize()
        .ok_or("camera eye and target must be different")?;
    let right = Vec3::Z
        .cross(eye)
        .try_normalize()
        .ok_or("camera cannot look straight along Z")?;
    let (lo, hi) = studio_bounds(
        if reference.is_empty() {
            items
        } else {
            reference
        },
        Some(&scene.effects),
    );
    let extent = (hi - lo).length().max(1e-6);
    // Fix the reference plane independently of target distance. This keeps
    // the ambient occlusion radius stable when aiming along the same ray.
    let distance = (extent * 0.5).clamp(0.25, 100.);
    let ss = if motion.is_none() && width * height <= MAX_AREA / 4 {
        2
    } else {
        1
    };
    let viewport = vec2(width as f32, height as f32) * ss as f32;
    let f = Frame {
        center: position - eye * distance,
        eye,
        right,
        up: eye.cross(right),
        origin: viewport * 0.5 - 0.5,
        scale: viewport.y / (2. * (fov.to_radians() * 0.5).tan() * distance),
        inv_distance: distance.recip(),
        near: NEAR / distance,
        extent,
        floor: lo.z,
    };
    let clipped: Vec<_> = items
        .par_iter()
        .map(|item| clip(item, position, eye))
        .collect();
    Ok(shade_frame(
        items,
        (width, height, ss),
        f,
        motion,
        Pass::Interior {
            clipped: &clipped,
            shadow_center: (lo + hi) * 0.5,
        },
        Some(scene),
        mode,
    ))
}

// Clip in mesh space, before the perspective divide. Keep every draw slot
// aligned with the original scene for panel IDs and depth testing.
fn clip(item: &Draw, position: Vec3, eye: Vec3) -> Draw {
    let mesh = &item.mesh;
    // Most draws are wholly in front of the camera. Reuse those meshes
    // without allocating a depth list for every instance in a map.
    let distance =
        |p: &[f32; 3]| (position - item.matrix.transform_point3(Vec3::from(*p))).dot(eye) - NEAR;
    let mut sides = mesh.positions.iter().map(|p| distance(p) >= 0.);
    let front = sides.next().unwrap_or(true);
    let crosses = sides.any(|side| side != front);
    if !crosses && front {
        return item.clone();
    }
    let mut result = Mesh::default();
    if crosses {
        let depths: Vec<_> = mesh.positions.iter().map(distance).collect();
        result.positions.clone_from(&mesh.positions);
        result.normals.clone_from(&mesh.normals);
        result.uvs.clone_from(&mesh.uvs);
        for face in mesh.indices.as_chunks::<3>().0 {
            let mut polygon = [0; 4];
            let mut count = 0;
            let mut previous = face[2];
            for &current in face {
                let (a, b) = (previous as usize, current as usize);
                if (depths[a] > 0. && depths[b] < 0.) || (depths[a] < 0. && depths[b] > 0.) {
                    // Always start at the front endpoint, so adjacent faces
                    // agree on the exact intersection along shared edges.
                    let (i, j) = if depths[a] >= 0. { (a, b) } else { (b, a) };
                    let t = depths[i] / (depths[i] - depths[j]);
                    let mix = |values: &[[f32; 3]]| {
                        Vec3::from(values[i]).lerp(values[j].into(), t).to_array()
                    };
                    polygon[count] = result.positions.len() as u32;
                    result.positions.push(mix(&mesh.positions));
                    result.normals.push(mix(&mesh.normals));
                    result.uvs.push(
                        Vec2::from(mesh.uvs[i])
                            .lerp(mesh.uvs[j].into(), t)
                            .to_array(),
                    );
                    count += 1;
                }
                if depths[b] >= 0. {
                    polygon[count] = current;
                    count += 1;
                }
                previous = current;
            }
            if count >= 3 {
                result.indices.extend_from_slice(&polygon[..3]);
                if count == 4 {
                    result
                        .indices
                        .extend_from_slice(&[polygon[0], polygon[2], polygon[3]]);
                }
            }
        }
    }
    Draw {
        mesh: Arc::new(result),
        ..item.clone()
    }
}

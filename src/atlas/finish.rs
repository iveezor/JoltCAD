//! Transfer optical maps using the same chart correspondence as albedo.
//! A directed brush lives in a tangent frame. Treating it as RGB would
//! rotate the grind whenever the packer rotates an island.
use super::*;
use crate::Finish;
use std::{collections::HashMap, sync::Arc};

fn active(f: &Finish, slot: usize) -> bool {
    f.triplanar == 0. && (f.channels()[slot].is_some() || slot == 2 && f.anisotropy > 0.)
}
pub(crate) fn repack_finish(
    items: &mut Items,
    meshes: &[Mesh],
    size: u32,
    padding: u32,
) -> Result<()> {
    for slot in 0..6 {
        if !items
            .iter()
            .any(|(_, d)| d.mat.finish.as_ref().is_some_and(|f| active(f, slot)))
        {
            continue;
        }
        crate::operation::checkpoint()?;
        let mut tex = empty(size);
        let px = pixels(&mut tex.rgb);
        let mut mask = vec![0; px.len()];
        raster(items, Some(meshes), size, &mut mask, |k, i, face, b, _| {
            let d = &items[k].1;
            let Some(f) = d.mat.finish.as_ref().filter(|f| active(f, slot)) else {
                return;
            };
            let m = &d.mesh;
            let ids = m.indices.as_chunks::<3>().0[face].map(|v| v as usize);
            let [a0, a1, a2] = ids.map(|v| Vec2::from(m.uvs[v]));
            let uv = a0 * b.x + a1 * b.y + a2 * b.z;
            let mut v = f.channels()[slot].map_or(Vec3::new(1., 0.5, 1.), |t| {
                crate::view::sample_map(t, uv, slot == 0)
            });
            if slot == 0 {
                px[i] = srgb(v);
                return;
            }
            if matches!(slot, 2 | 4) {
                let [n0, n1, n2] = ids.map(|v| Vec3::from(m.normals[v]));
                let n = (n0 * b.x + n1 * b.y + n2 * b.z).normalize_or(Vec3::Z);
                let basis = |mesh: &Mesh| crate::view::tangent_frame(mesh, face, n, Mat3::IDENTITY);
                let transform = basis(&meshes[k]).transpose() * basis(m);
                if slot == 2 {
                    let direction = (v.truncate() * 2. - 1.).normalize_or(Vec2::X);
                    let from = Vec2::from_angle(f.angle).rotate(direction);
                    let to = (transform * from.extend(0.))
                        .truncate()
                        .normalize_or(direction);
                    let out = Vec2::from_angle(-f.angle).rotate(to);
                    v = (out * 0.5 + 0.5).extend(v.z);
                } else {
                    v = (transform * (2. * v - 1.)).normalize_or(Vec3::Z) * 0.5 + 0.5;
                }
            }
            px[i] = v.to_array().map(|x| (x * 255.).round() as u8);
        })?;
        bleed(&mut tex, mask, padding);
        let page = Arc::new(tex);
        let mut next = HashMap::new();
        for (_, d) in items.iter_mut() {
            let Some(f) = d.mat.finish.as_ref().filter(|f| active(f, slot)) else {
                continue;
            };
            let new = next.entry(Arc::as_ptr(f)).or_insert_with(|| {
                let mut copy = (**f).clone();
                let dest = match slot {
                    0 => &mut copy.emitter,
                    1 => &mut copy.thickness_map,
                    2 => &mut copy.brush,
                    3 => &mut copy.polish,
                    4 => &mut copy.coat_normal,
                    _ => &mut copy.coat_map,
                };
                *dest = Some(page.clone());
                Arc::new(copy)
            });
            d.mat.finish = Some(new.clone());
        }
    }
    Ok(())
}

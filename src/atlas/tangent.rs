//! Tangent generation uses +U and -V (glTF UV rows point down). Normal
//! projection and the viewer use this frame. UV seams remain separate even at coincident
//! positions. glTF's node matrix carries reflecting instance transforms.
use super::*;

pub(crate) fn frame(mesh: &Mesh, face: usize, n: Vec3, transform: Mat3) -> Mat3 {
    let [a, b, c] = mesh.indices.as_chunks::<3>().0[face].map(|i| i as usize);
    let p = |i: usize| Vec3::from(mesh.positions[i]);
    let uv = |i: usize| Vec2::from(mesh.uvs[i]);
    let (p, q) = (transform * (p(b) - p(a)), transform * (p(c) - p(a)));
    let (u, v) = (uv(b) - uv(a), uv(c) - uv(a));
    let det = u.perp_dot(v);
    let (t, b) = if det.abs() > 1e-12 {
        (
            (p * v.y - q * u.y) * det.signum(),
            (p * v.x - q * u.x) * det.signum(),
        )
    } else {
        (Vec3::ZERO, Vec3::ZERO)
    };
    let tangent = (t - n * t.dot(n))
        .try_normalize()
        .unwrap_or_else(|| n.any_orthonormal_vector());
    let cross = n.cross(tangent);
    Mat3::from_cols(tangent, cross * cross.dot(b).signum(), n)
}

pub(crate) fn handed(mesh: &Mesh, face: usize) -> bool {
    let t = mesh.indices.as_chunks::<3>().0[face];
    let n = Vec3::from(mesh.normals[t[0] as usize]).normalize_or(Vec3::Z);
    frame(mesh, face, n, Mat3::IDENTITY).determinant() < 0.
}
/// Split only those indices shared across a change of tangent orientation.
/// Shared positions, smooth normals and all face-corner data are preserved.
pub(crate) fn split(mesh: &Mesh) -> Mesh {
    let mut seen = vec![None; mesh.positions.len()];
    let mut duplicates = std::collections::HashMap::new();
    let mut out = mesh.clone();
    for (face, t) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
        let neg = handed(mesh, face);
        for (j, &v) in t.iter().enumerate() {
            let i = v as usize;
            if *seen[i].get_or_insert(neg) != neg {
                out.indices[3 * face + j] = *duplicates.entry(i).or_insert_with(|| {
                    out.positions.push(mesh.positions[i]);
                    out.normals.push(mesh.normals[i]);
                    out.uvs.push(mesh.uvs[i]);
                    (out.positions.len() - 1) as u32
                });
            }
        }
    }
    out
}

/// Return object-space unit XYZ tangent plus exact -1/+1 handedness. Corner
/// angles weight adjacent triangles equally under coplanar subdivision.
pub fn tangents(mesh: &Mesh) -> Result<Vec<[f32; 4]>> {
    if mesh.indices.is_empty()
        || mesh.uvs.len() != mesh.positions.len()
        || mesh.normals.len() != mesh.positions.len()
        || mesh.positions.iter().flatten().any(|v| !v.is_finite())
        || mesh.uvs.iter().flatten().any(|v| !v.is_finite())
        || !mesh.indices.len().is_multiple_of(3)
        || mesh
            .indices
            .iter()
            .any(|&i| i as usize >= mesh.positions.len())
    {
        return Err("invalid tangent geometry".into());
    }
    let mut output = vec![[0.; 4]; mesh.positions.len()];
    for (face, t) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
        if face.is_multiple_of(2048) {
            crate::operation::checkpoint()?;
        }
        let pos = t.map(|v| Vec3::from(mesh.positions[v as usize]));
        for j in 0..3 {
            let i = t[j] as usize;
            let n = Vec3::from(mesh.normals[i])
                .try_normalize()
                .ok_or("invalid tangent normal")?;
            let basis = frame(mesh, face, n, Mat3::IDENTITY);
            let x = pos[(j + 1) % 3] - pos[j];
            let y = pos[(j + 2) % 3] - pos[j];
            let angle = x.cross(y).length().atan2(x.dot(y));
            let sign = basis.determinant().signum();
            // A mixed-handed vertex must be split to preserve both sides.
            // Keep a finite fallback for legacy files with folded UVs.
            let sum = &mut output[i];
            if sum[3] != 0. && sum[3] != sign {
                continue;
            }
            sum[3] = sign;
            for k in 0..3 {
                sum[k] += angle * basis.x_axis[k]
            }
        }
    }
    for (row, normal) in output.iter_mut().zip(&mesh.normals) {
        let n = Vec3::from(*normal)
            .try_normalize()
            .ok_or("invalid tangent normal")?;
        let t = Vec3::new(row[0], row[1], row[2]);
        let t = (t - n * t.dot(n))
            .try_normalize()
            .unwrap_or_else(|| n.any_orthonormal_vector());
        *row = [t.x, t.y, t.z, row[3].signum()];
    }
    Ok(output)
}

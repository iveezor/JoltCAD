use super::*;

pub(super) fn indexed(a: &[&str]) -> Result<Mesh, String> {
    let split = a
        .iter()
        .position(|s| *s == "/")
        .ok_or("mesh needs vertices / faces")?;
    if split < 4 || a.len() < split + 5 || a.len() > 65536 {
        return Err("mesh needs 4+ vertices and faces, <=65536 fields".into());
    }
    let mut m = Mesh::default();
    for v in &a[..split] {
        if v.split(',').count() == 3 {
            // Without texture positions the faces are projected below.
            m.positions.push(tuple(v)?);
            m.uvs.push([0.; 2]);
            continue;
        }
        let [x, y, z, u, v] = tuple(v)?;
        m.positions.push([x, y, z]);
        m.uvs.push([u, v]);
    }
    for (i, t) in a[split + 1..].iter().enumerate() {
        let mut face = t.split(',');
        for _ in 0..3 {
            let k = face
                .next()
                .and_then(|s| s.parse::<usize>().ok())
                .filter(|k| *k < split)
                .ok_or_else(|| format!("face {i}: expected three zero-based vertex indices"))?;
            m.indices.push(k as u32);
        }
        if face.next().is_some() {
            return Err(format!("face {i}: triangulate before import"));
        }
    }
    let mut found = crate::surface::audit(&m);
    if found[..2] == [0; 2] && found[2] > 0 {
        m = crate::surface::project(&m);
        found = crate::surface::audit(&m);
    }
    let [edges, bad, uv] = found;
    if [edges, bad, uv] != [0; 3] {
        return Err(format!(
            "expected closed mesh, edges={edges} degenerate={bad} collapsed_uv={uv}"
        ));
    }
    crate::surface::shade(&m, 0.)
}

// A folded blade with a real back and rim. Profiles narrow but never collapse.
pub(super) fn leaf(length: f32, width: f32, fold: f32, arc: f32, n: usize) -> Result<Mesh, String> {
    let mut rings = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let t = i as f32 / n as f32;
        let w = width * 0.5 * (0.035 + 0.965 * (PI * t).sin().max(0.).sqrt());
        let y = arc * t * t;
        let h = fold * w / width;
        let d = width * 0.009;
        rings.push((
            length * t,
            vec![
                vec2(-w, y),
                vec2(0., y - h),
                vec2(w, y),
                vec2(w, y + d),
                vec2(0., y - h + d),
                vec2(-w, y + d),
            ],
        ));
    }
    loft_sections(rings)
}

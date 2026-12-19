use super::*;
pub(super) fn check(s: &Scene, selector: &str, strict: bool) -> Res<String> {
    let mut mixed = 0;
    let mut collapsed = 0;
    let mut negative = 0;
    let mut vertices = 0;
    for (_, d) in s.selected(selector)? {
        let mesh = &d.mesh;
        let split = atlas::tangent::split(mesh);
        mixed += split.positions.len() - mesh.positions.len();
        let tangents = atlas::tangents(mesh)?;
        negative += tangents
            .iter()
            .filter(|v| v[3] * d.matrix.determinant() < 0.)
            .count();
        vertices += tangents.len();
        for t in mesh.indices.as_chunks::<3>().0 {
            let [u, v, w] = t.map(|i| Vec2::from(mesh.uvs[i as usize]));
            if (v - u).perp_dot(w - u).abs() <= 1e-12 {
                collapsed += 1
            }
        }
    }
    let msg = format!(
        "tangents={vertices} negative_world={negative} mixed_handed_vertices={mixed} collapsed={collapsed}"
    );
    if strict && (mixed > 0 || collapsed > 0) {
        return Err(format!(
            "{msg}, split with tangentfix and repair collapsed UVs"
        ));
    }
    Ok(msg)
}
pub(super) fn split(s: &mut Scene, selector: &str) -> Res<()> {
    for name in s.select(selector)? {
        let original = &s.objects[&name].mesh;
        let mesh = atlas::tangent::split(original);
        if mesh.positions.len() != original.positions.len() {
            mapping::update(s, &name, mesh)?
        }
    }
    Ok(())
}
pub(super) fn flip(s: &mut Scene, selector: &str) -> Res<()> {
    let mut changed = HashMap::new();
    for name in s.select(selector)? {
        single_material(s, &name)?;
        let key = s.objects[&name].mat.clone();
        if let Some(target) = changed.get(&key) {
            Arc::make_mut(&mut s.objects).get_mut(&name).unwrap().mat = String::clone(target);
            continue;
        }
        let mut mat = s.materials[&key].clone();
        let map = mat
            .maps
            .normal
            .as_mut()
            .ok_or_else(|| format!("{name}: no normal map"))?;
        for px in Arc::make_mut(map).rgb.as_chunks_mut::<3>().0 {
            px[1] = 255 - px[1]
        }
        assign(s, &name, mat)?;
        changed.insert(key, s.objects[&name].mat.clone());
    }
    s.prune_generated()
}

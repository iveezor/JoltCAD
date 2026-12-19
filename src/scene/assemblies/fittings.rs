//! Arc-length details built as ordinary closed meshes, with independent IDs.
use super::skin::{Grid, Side, nearest_on_hint};
use super::*;

fn tube(points: &[V], radius: f64, sides: usize) -> Res<Mesh> {
    let mut args = vec![radius.to_string(), sides.to_string()];
    for p in points {
        checked(*p)?;
        args.push(format!("{},{},{}", p.x, p.y, p.z));
    }
    geometry::build("tube", &args.iter().map(String::as_str).collect::<Vec<_>>())
}

pub(super) fn seal(a: &Grid, sa: Side, b: &Grid, sb: Side, radius: f64, sides: usize) -> Res<Mesh> {
    let (ra, rb) = (sa.rail(a)?, sb.rail(b)?);
    let n = ra.p.len().max(rb.p.len());
    let mut p = Vec::with_capacity(n);
    let (mut ha, mut hb) = (0usize, 0usize);
    for i in 0..n {
        let a = ra.at(ra.len() * i as f64 / (n - 1) as f64);
        let (width, b) = nearest_on_hint(&rb, a, &mut hb);
        if width <= radius * 2. {
            return Err(format!("gasket will not fit at station {i}"));
        }
        let mid = a.lerp(b, 0.5);
        if nearest_on_hint(&ra, mid, &mut ha).0 < radius
            || nearest_on_hint(&rb, mid, &mut hb).0 < radius
        {
            return Err(format!("gasket crosses folded boundary at station {i}"));
        }
        p.push(mid);
    }
    let m = tube(&p, radius, sides)?;
    skin::validate(&m)?;
    Ok(m)
}

pub(super) fn stitch(g: &Grid, edge: Side, pitch: f64, len: f64, radius: f64) -> Res<Mesh> {
    if len >= pitch || radius * 2. >= len || len + radius * 2. > pitch {
        return Err("stitch length and diameter must fit within pitch".into());
    }
    let rail = edge.rail(g)?;
    let count = (rail.len() / pitch).floor() as usize;
    if !(1..=2048).contains(&count) {
        return Err("expected 1..2048 stitches".into());
    }
    let mut m = Mesh::default();
    for i in 0..count {
        if i.is_multiple_of(32) {
            crate::operation::checkpoint()?;
        }
        let center = 0.5 * rail.len() + (i as f64 - (count - 1) as f64 * 0.5) * pitch;
        let from = center - len * 0.5;
        let to = center + len * 0.5;
        let mut points = vec![rail.at(from)];
        for (&p, &d) in rail.p.iter().zip(&rail.d) {
            if d > from + radius && d < to - radius {
                points.push(p);
            }
        }
        points.push(rail.at(to));
        let part = tube(&points, radius, 6)?;
        let base = m.positions.len() as u32;
        m.indices.extend(part.indices.into_iter().map(|v| v + base));
        m.positions.extend(part.positions);
        m.uvs.extend(part.uvs);
        m.normals.extend(part.normals);
    }
    skin::validate(&m)?;
    Ok(m)
}

pub(super) fn tracks(
    s: &mut Scene,
    name: &str,
    datum: Frame,
    [length, gauge, width, height]: [f64; 4],
    mat: &str,
) -> Res<()> {
    id(name)?;
    if gauge <= width || length <= width {
        return Err("seat rail width exceeds gauge or length".into());
    }
    let dims = [width, length, height].map(|x| x.to_string());
    let mesh = shape("box", &dims.iter().map(String::as_str).collect::<Vec<_>>())?;
    for (suffix, sign) in [("left", -1.), ("right", 1.)] {
        let key = format!("{name}.{suffix}");
        let position = checked(datum.to_world(V::X * (sign * gauge * 0.5)))?.as_vec3();
        let part = Object {
            mesh: mesh.clone(),
            mat: mat.into(),
            position,
            rotation: datum.q.as_quat().normalize(),
            scale: Vec3::ONE,
            sockets: Arc::default(),
        };
        s.insert(&key, part)?;
        let port = format!("{key}.slide");
        mechanism::edit(s, &["hardpoint", &port, &key, "0,0,0", "1,0,0", "0,1,0"])?;
    }
    Ok(())
}

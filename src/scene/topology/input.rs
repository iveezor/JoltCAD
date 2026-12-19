//! Native polygon input. Vertex coordinates and explicit corner UVs are
//! independent, so an artist need not duplicate a vertex to draw a seam.
use super::*;
pub(super) fn parse(args: &[&str], sheet: bool) -> Res<Cage> {
    let slash = args
        .iter()
        .position(|&x| x == "/")
        .ok_or("vertices / polygons")?;
    if slash < 3 || slash + 1 == args.len() || args.len() > 65_536 {
        return Err(
            "expected 3+ points and one or more polygon loops, at most 65536 fields".into(),
        );
    }
    let mut c = Cage {
        sheet,
        ..Cage::default()
    };
    for t in &args[..slash] {
        let v = t.split(',').take(4).collect::<Vec<_>>();
        c.vertex(vec3(&v)?);
    }
    c.loose = (0..c.p.len()).collect();
    let mut total = 0;
    for token in &args[slash + 1..] {
        let mut f = Face {
            strength: 1.,
            ..Face::default()
        };
        let mut mapped = None;
        for row in token.split('|') {
            let mut r = vec![];
            for t in row.split(',') {
                total += 1;
                if total > MAX_CORNERS || r.len() >= MAX_LOOP {
                    return Err("polygon input exceeds corner budget".into());
                }
                let vals = t.split(':').take(4).collect::<Vec<_>>();
                let mut point = Corner::new(vertex_id(vals[0])?);
                if point.v >= c.p.len() {
                    return Err(format!("f{} missing v{}", c.next, point.v));
                }
                let uv = match vals.as_slice() {
                    [_] => false,
                    [_, u, v] => {
                        point.uv = Vec2::new(scalar(u)?, scalar(v)?);
                        true
                    }
                    _ => return Err("expected i or i:u:v".into()),
                };
                if mapped.replace(uv).is_some_and(|x| x != uv) {
                    return Err(format!("supply UVs for every corner on f{}", c.next));
                }
                c.loose.remove(&point.v);
                r.push(point)
            }
            if r.len() < 3 {
                return Err(format!("f{} loop needs 3+ points", c.next));
            }
            f.loops.push(r);
        }
        if mapped != Some(true) {
            f.project(&c.p);
        }
        c.add(f);
    }
    c.rebuild()?;
    Ok(c)
}
pub(super) fn insert(s: &mut Scene, name: &str, c: Cage, suffix: &[&str]) -> Res<()> {
    if let Some(v) = c.loose.first() {
        return Err(format!("loose vertex v{v}"));
    }
    if c.sheet {
        if c.boundaries()?.is_empty() {
            return Err("sheet requires at least one open boundary".into());
        }
    } else {
        repair::volume_check(&c)?;
    }
    let m = Model::new(c)?;
    reject_overlap(&m.output)?;
    let mut o = Object {
        sockets: Arc::default(),
        mesh: m.output.mesh.clone(),
        mat: "default".into(),
        position: Vec3::ZERO,
        rotation: Quat::IDENTITY,
        scale: Vec3::ONE,
    };
    s.suffix(&mut o, suffix)?;
    s.insert(name, o)?;
    commit(s, name, m)
}
pub(super) fn create(s: &mut Scene, name: &str, args: &[&str]) -> Res<()> {
    let [kind, rest @ ..] = args else {
        return Err("polycage id solid|sheet vertices / faces".into());
    };
    let sheet = match *kind {
        "sheet" => true,
        "solid" => false,
        _ => return Err("expected sheet or solid".into()),
    };
    let (args, suffix) = split_suffix(rest);
    let c = parse(args, sheet)?;
    insert(s, name, c, suffix)
}

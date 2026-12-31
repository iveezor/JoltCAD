//! What a surface is made of: connected shells, holes and shared edges.
use super::*;

pub(crate) struct Shells {
    /// Welded point of every render vertex.
    pub weld: Vec<u32>,
    pub points: Vec<Vec3>,
    /// Shell of every triangle.
    pub of: Vec<u32>,
    pub shells: usize,
    pub open: usize,
    /// Edges used more than once in one direction.
    pub tangled: usize,
}

pub(crate) fn find(parent: &mut [u32], mut i: u32) -> u32 {
    while parent[i as usize] != i {
        parent[i as usize] = parent[parent[i as usize] as usize];
        i = parent[i as usize];
    }
    i
}

pub(crate) fn inspect(m: &Mesh) -> Shells {
    let mut slots = HashMap::with_capacity(m.positions.len());
    let mut points = Vec::with_capacity(m.positions.len());
    let weld: Vec<u32> = m
        .positions
        .iter()
        .map(|&p| {
            *slots.entry(surface::key(p)).or_insert_with(|| {
                points.push(Vec3::from(p));
                points.len() as u32 - 1
            })
        })
        .collect();
    let mut parent: Vec<u32> = (0..points.len() as u32).collect();
    let mut edges = HashMap::<(u32, u32), [u8; 2]>::with_capacity(m.indices.len() / 2);
    let faces = m.indices.as_chunks::<3>().0;
    for t in faces {
        let v = t.map(|i| weld[i as usize]);
        for k in 0..3 {
            let (a, b) = (v[k], v[(k + 1) % 3]);
            let n = &mut edges.entry((a.min(b), a.max(b))).or_default()[usize::from(a < b)];
            *n = n.saturating_add(1);
            let (a, b) = (find(&mut parent, a), find(&mut parent, b));
            parent[a.max(b) as usize] = a.min(b);
        }
    }
    let mut names = HashMap::new();
    let of = faces
        .iter()
        .map(|t| {
            let root = find(&mut parent, weld[t[0] as usize]);
            let next = names.len() as u32;
            *names.entry(root).or_insert(next)
        })
        .collect();
    Shells {
        weld,
        points,
        of,
        shells: names.len(),
        open: edges.values().filter(|n| n[0] + n[1] == 1).count(),
        tangled: edges.values().filter(|n| n[0] > 1 || n[1] > 1).count(),
    }
}

pub(super) fn report(s: &Scene, selector: &str) -> Res<String> {
    let mut rows = vec![];
    for name in s.select(selector)? {
        let o = s.get(&name)?;
        let r = inspect(&o.mesh);
        let mut size = vec![0usize; r.shells];
        for &k in &r.of {
            size[k as usize] += 1;
        }
        size.sort_unstable_by(|a, b| b.cmp(a));
        let largest: Vec<_> = size.iter().take(6).map(usize::to_string).collect();
        rows.push(format!(
            "{name} triangles={} shells={} largest={} open_edges={} tangled_edges={}",
            o.tris(),
            r.shells,
            largest.join(","),
            r.open,
            r.tangled
        ));
        if rows.len() == 64 {
            break;
        }
    }
    Ok(rows.join("\n"))
}

//! Vertex equality is byte-for-byte equality across *all* ordinary and morph
//! streams. A record references the original columns instead of allocating a
//! concatenated byte vector for each input vertex.
use super::*;
use std::hash::{Hash, Hasher};

#[derive(Clone, Copy)]
struct Record<'a> {
    fields: &'a [Stream<'a>],
    row: usize,
}
impl PartialEq for Record<'_> {
    fn eq(&self, rhs: &Self) -> bool {
        std::ptr::eq(self.fields, rhs.fields)
            && self
                .fields
                .iter()
                .all(|f| f.row(self.row) == f.row(rhs.row))
    }
}
impl Eq for Record<'_> {}
impl Hash for Record<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        for f in self.fields {
            state.write(f.row(self.row));
        }
    }
}

#[derive(Default, Clone, Copy)]
pub(super) struct Counts {
    pub raw: usize,
    pub positions: usize,
    pub vertices: usize,
    pub distinct: usize,
    pub after: usize,
    pub misses_in: usize,
    pub misses_out: usize,
}
pub(super) struct Packed {
    pub rows: Vec<u32>,
    pub indices: Vec<u32>,
    pub permutation: Option<Vec<u32>>,
    pub counts: Counts,
}

// A bounded FIFO model. Scan at most one unprocessed adjacent face per
// resident vertex. Each adjacency is discarded at most once, including
// high-valence fans. Winding within a face is never changed.
const CACHE: usize = 16;
#[derive(Default)]
struct Fifo {
    queue: [u32; CACHE],
    inserted: usize,
}
impl Fifo {
    fn live(&self) -> &[u32] {
        &self.queue[..self.inserted.min(CACHE)]
    }
    fn visit(&mut self, face: &[u32; 3]) {
        for &i in face {
            if !self.live().contains(&i) {
                self.queue[self.inserted % CACHE] = i;
                self.inserted += 1;
            }
        }
    }
}
fn misses(indices: &[u32]) -> usize {
    let mut fifo = Fifo::default();
    for tri in indices.as_chunks::<3>().0 {
        fifo.visit(tri);
    }
    fifo.inserted
}
fn optimize(
    indices: &mut Vec<u32>,
    vertices: usize,
    before: usize,
) -> Res<Option<(Vec<u32>, usize)>> {
    let faces = indices.as_chunks::<3>().0;
    if faces.len() < 2 || vertices <= CACHE || before <= vertices {
        return Ok(None);
    }
    let mut head = vec![u32::MAX; vertices];
    let mut next = vec![u32::MAX; indices.len()];
    for (i, &v) in indices.iter().enumerate().rev() {
        next[i] = std::mem::replace(&mut head[v as usize], i as u32);
    }
    let mut done = vec![false; faces.len()];
    let mut order = Vec::with_capacity(faces.len());
    let mut seed = 0;
    let mut cache = Fifo::default();
    while order.len() < faces.len() {
        if order.len().is_multiple_of(8192) {
            operation::checkpoint()?;
        }
        while done[seed] {
            seed += 1;
        }
        let mut chosen = seed;
        let mut best = 0;
        for &vertex in cache.live() {
            let i = &mut head[vertex as usize];
            while *i != u32::MAX && done[*i as usize / 3] {
                *i = next[*i as usize];
            }
            if *i == u32::MAX {
                continue;
            }
            let tri = *i as usize / 3;
            let score = faces[tri]
                .iter()
                .filter(|v| cache.live().contains(v))
                .count();
            if score > best || score == best && tri < chosen {
                chosen = tri;
                best = score;
            }
        }
        done[chosen] = true;
        order.push(chosen as u32);
        cache.visit(&faces[chosen]);
    }
    if cache.inserted >= before {
        return Ok(None);
    }
    let mut out = Vec::with_capacity(indices.len());
    for &i in &order {
        out.extend_from_slice(&faces[i as usize]);
    }
    *indices = out;
    Ok(Some((order, cache.inserted)))
}

fn fetch_order(indices: &mut [u32], rows: &mut Vec<u32>) {
    let mut remap = vec![u32::MAX; rows.len()];
    let mut sorted = Vec::with_capacity(rows.len());
    for v in indices {
        let i = *v as usize;
        if remap[i] == u32::MAX {
            remap[i] = sorted.len() as u32;
            sorted.push(rows[i]);
        }
        *v = remap[i];
    }
    // Keep unique but unreferenced entries and their original bounds too.
    for (i, r) in remap.iter().enumerate() {
        if *r == u32::MAX {
            sorted.push(rows[i]);
        }
    }
    *rows = sorted;
}

pub(super) fn pack(doc: &Doc<'_>, p: &Primitive, opts: &Options, allow_cache: bool) -> Res<Packed> {
    operation::checkpoint()?;
    let fields: Vec<_> = p.columns.iter().map(|c| doc.acc[c.id]).collect();
    let pos = doc.acc[p.position];
    let idx = doc.acc[p.indices];
    let mut indices: Vec<_> = (0..idx.count).map(|i| idx.unsigned(i, 0)).collect();
    let mut rows = Vec::<u32>::new();
    if opts.weld {
        let mut seen = HashMap::new();
        let mut remap = Vec::with_capacity(pos.count);
        for row in 0..pos.count {
            if row.is_multiple_of(8192) {
                operation::checkpoint()?;
            }
            let key = Record {
                fields: &fields,
                row,
            };
            let id = seen.entry(key).or_insert_with(|| {
                rows.push(row as u32);
                rows.len() as u32 - 1
            });
            remap.push(*id);
        }
        for v in &mut indices {
            *v = remap[*v as usize];
        }
    } else {
        rows.extend(0..pos.count as u32);
    }
    let misses_in = misses(&indices);
    let (permutation, misses_out) = if opts.cache
        && allow_cache
        && let Some((map, after)) = optimize(&mut indices, rows.len(), misses_in)?
    {
        (Some(map), after)
    } else {
        (None, misses_in)
    };
    if opts.weld {
        fetch_order(&mut indices, &mut rows);
    }
    let positions = rows
        .iter()
        .map(|&i| pos.row(i as usize))
        .collect::<HashSet<_>>()
        .len();
    let distinct = if opts.weld {
        rows.len()
    } else {
        (0..pos.count)
            .map(|row| Record {
                fields: &fields,
                row,
            })
            .collect::<HashSet<_>>()
            .len()
    };
    let counts = Counts {
        raw: pos.count,
        positions,
        vertices: rows.len(),
        distinct,
        after: 0,
        misses_in,
        misses_out,
    };
    Ok(Packed {
        rows,
        indices,
        permutation,
        counts,
    })
}

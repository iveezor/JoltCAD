//! Crowns, hedges, fur and scales: fewer pieces, each larger, spread evenly.
use super::*;
use crate::{scene::ship::level, view};

/// One loose piece of a mesh.
struct Piece {
    faces: Vec<usize>,
    mid: Vec3,
    size: f32,
    /// Its picture has no gaps: a dark mass behind the leaves.
    mass: bool,
}
pub(super) struct Crown<'a> {
    draw: &'a Draw,
    solid: Mesh,
    /// In the order in which they are worth keeping.
    pieces: Vec<Piece>,
    space: (Vec3, Vec3),
}
impl<'a> Crown<'a> {
    pub(super) fn new(draw: &'a Draw) -> Self {
        let m = &*draw.mesh;
        let shells = level::Shells::new(m);
        let faces = m.indices.as_chunks::<3>().0;
        let cutout = draw.mat.finish.as_ref().and_then(|f| f.cutout.clone());
        let mut of: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
        for f in (0..faces.len()).filter(|&f| shells.small(f)) {
            of.entry(shells.shell(f)).or_default().push(f);
        }
        let mut pieces: Vec<Piece> = (of.into_values())
            .map(|own| {
                let corners = || own.iter().flat_map(|&f| faces[f]);
                let at = |c: u32| Vec3::from(m.positions[c as usize]);
                let mid = corners().map(at).sum::<Vec3>() / (3 * own.len()) as f32;
                let size = corners().map(|c| at(c).distance(mid)).fold(0., f32::max);
                let mass = cutout.as_ref().is_some_and(|t| {
                    let clear = own.iter().flat_map(|&f| {
                        let uv = faces[f].map(|c| Vec2::from(m.uvs[c as usize]));
                        (0..15).map(move |i| {
                            let (a, b) = ((i % 5) as f32 * 0.25, (i / 5) as f32 * 0.5);
                            uv[0] + (uv[1] - uv[0]) * a * (1. - b) + (uv[2] - uv[0]) * b
                        })
                    });
                    let seen: Vec<f32> = clear.map(|uv| view::sample_map(t, uv, false).x).collect();
                    let open = seen.iter().filter(|&&a| a < 0.5).count();
                    open * 25 < seen.len()
                });
                Piece {
                    faces: own,
                    mid,
                    size,
                    mass,
                }
            })
            .collect();
        let none = (Vec3::MAX, Vec3::MIN);
        let space = (pieces.iter()).fold(none, |s, p| (s.0.min(p.mid), s.1.max(p.mid)));
        // The next piece is always the one farthest from all before it.
        let count = pieces.len();
        let mut far = vec![f32::MAX; count];
        let mut order = Vec::with_capacity(count);
        let most = count.min(6000);
        let mut next = (0..count).max_by(|&a, &b| {
            let k = |i: usize| pieces[i].mid.z + pieces[i].size - 1e3 * f32::from(pieces[i].mass);
            k(a).total_cmp(&k(b))
        });
        while let Some(i) = next.filter(|_| order.len() < most) {
            order.push(i);
            far[i] = -1.;
            let mid = pieces[i].mid;
            for (f, p) in far.iter_mut().zip(&pieces).filter(|(f, _)| **f >= 0.) {
                *f = f.min(p.mid.distance_squared(mid));
            }
            next = (0..count).filter(|&i| far[i] >= 0.).max_by(|&a, &b| {
                let k = |i: usize| far[i] * if pieces[i].mass { 0.1 } else { 1. };
                k(a).total_cmp(&k(b)).then(b.cmp(&a))
            });
        }
        order.extend((0..count).filter(|&i| far[i] >= 0.));
        let mut all: Vec<Option<Piece>> = pieces.drain(..).map(Some).collect();
        let pieces = order.into_iter().filter_map(|i| all[i].take()).collect();
        Self {
            draw,
            solid: shells.part(m, false),
            pieces,
            space,
        }
    }
    /// At most this many triangles.
    pub(super) fn at(&self, goal: usize) -> Mesh {
        let m = &*self.draw.mesh;
        let faces = m.indices.as_chunks::<3>().0;
        let share = goal as f32 / faces.len() as f32;
        let solid = self.solid.indices.len() / 3;
        let mut trunk = Mesh::default();
        if solid > 0 {
            let part = (share * solid as f32).max((goal as f32 * 0.12).min(40.));
            trunk = match crate::optimize::thinned(&self.solid, (part as usize).max(6), false) {
                Ok(m) if m.indices.len() / 3 <= goal / 2 => m,
                _ => {
                    let whole = Draw {
                        mesh: Arc::new(self.solid.clone()),
                        ..self.draw.clone()
                    };
                    (level::coarser(&whole.mesh, part / solid as f32).as_ref()).clone()
                }
            };
        }
        let mut left = goal.saturating_sub(trunk.indices.len() / 3);
        // Large leaves hide what is behind them by themselves.
        let bare = share < 0.3;
        let mut kept = vec![];
        let (mut had, mut has) = (0f32, 0f32);
        for p in self.pieces.iter().filter(|p| !p.mass) {
            had += p.size * p.size;
        }
        for p in self.pieces.iter().filter(|p| !(bare && p.mass)) {
            if p.faces.len() <= left {
                left -= p.faces.len();
                has += if p.mass { 0. } else { p.size * p.size };
                kept.push(p);
            }
        }
        let grow = (had / has.max(1e-20)).sqrt().clamp(1., 3.4);
        let (lo, hi) = self.space;
        let wide = (hi - lo).truncate().max_element() / 2.;
        let mut out = trunk;
        for p in kept {
            let k = if p.mass { 1. } else { grow };
            // Larger pieces move in, so that the outline stays.
            let mut core = (lo + hi) / 2.;
            core.z = p
                .mid
                .z
                .clamp((lo.z + wide).min(core.z), (hi.z - wide).max(core.z));
            let to = core - p.mid;
            let step = (0.5 * p.size * (k - 1.)).min(0.8 * to.length());
            let mid = p.mid + to.normalize_or_zero() * step;
            let mut one = level::pick(m, p.faces.iter().flat_map(|&f| faces[f]));
            for q in &mut one.positions {
                *q = (mid + (Vec3::from(*q) - p.mid) * k).into();
            }
            out = level::join(out, one);
        }
        out
    }
}

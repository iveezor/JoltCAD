//! Flat faces with nothing on them, as seen from the front, the back, the
//! sides and above. They are what makes a finished model look like a blockout.
use super::*;

const CELLS: usize = 72;
/// Share of the outline a square has to fill to be worth a word.
const SHARE: f32 = 0.085;

#[derive(Clone, Copy)]
struct Cell {
    object: usize,
    normal: Vec3,
    /// Close to what the eye tells apart.
    color: Vec3,
    at: Vec3,
}
impl Cell {
    fn like(&self, o: &Self, step: f32) -> bool {
        self.object == o.object
            && self.normal.dot(o.normal) > 0.9998
            && (self.at - o.at).dot(self.normal).abs() < 0.05 * step
            && (self.color - o.color).abs().max_element() < 0.045
    }
}
struct Face {
    share: f32,
    side: &'static str,
    object: usize,
    size: f32,
    at: Vec3,
}

/// The largest empty square of one side.
fn largest(
    items: &[Draw],
    tree: &Tree,
    side: &'static str,
    out: Vec3,
    plain: &[bool],
) -> Option<Face> {
    let up = if out.z > 0.5 { Vec3::Y } else { Vec3::Z };
    let right = up.cross(out);
    let (mut lo, mut hi) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    for d in items {
        let (a, b) = d.world_bounds()?;
        for i in 0..8 {
            let p = Vec3::from_array(std::array::from_fn(|k| {
                if i >> k & 1 == 0 { a[k] } else { b[k] }
            }));
            let q = Vec3::new(p.dot(right), p.dot(up), p.dot(out));
            (lo, hi) = (lo.min(q), hi.max(q));
        }
    }
    let size = hi - lo;
    let step = size.x.max(size.y) / CELLS as f32;
    if step <= 0. {
        return None;
    }
    let (w, h) = (
        (size.x / step).ceil().max(1.) as usize,
        (size.y / step).ceil().max(1.) as usize,
    );
    let far = size.z + step;
    let cells: Vec<Option<Cell>> = (0..w * h)
        .into_par_iter()
        .map(|i| {
            let mut found: Option<Cell> = None;
            for (a, b) in [
                (0.5, 0.5),
                (0.15, 0.3),
                (0.7, 0.15),
                (0.85, 0.7),
                (0.3, 0.85),
            ] {
                let x = lo.x + ((i % w) as f32 + a) * step;
                let y = lo.y + ((i / w) as f32 + b) * step;
                let from = right * x + up * y + out * (hi.z + 0.5 * step);
                let hit = tree.cast(items, from, -out, far)?;
                let d = &items[hit.object];
                let color = Vec3::from(
                    crate::atlas::srgb(crate::atlas::albedo(d, hit.face, hit.weights))
                        .map(|c| f32::from(c) / 255.),
                );
                match &mut found {
                    None => {
                        found = Some(Cell {
                            object: hit.object,
                            normal: d.face_normal(hit.face),
                            color,
                            at: from - out * hit.distance,
                        });
                    }
                    Some(c) if c.object == hit.object => c.color += color,
                    // Something ends inside this cell.
                    _ => return None,
                }
            }
            found.map(|c| Cell {
                color: c.color / 5.,
                ..c
            })
        })
        .collect();
    // An outline cell counts even when its rays disagree.
    let full = cells.iter().flatten().count().max(1);
    let mut run = vec![0u32; w * h];
    let mut best = (0u32, 0usize);
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let Some(c) = cells[i].filter(|c| plain[c.object]) else {
                continue;
            };
            let with = |j: usize| cells[j].is_some_and(|o| c.like(&o, step));
            run[i] = if x > 0 && y > 0 && with(i - 1) && with(i - w) && with(i - w - 1) {
                1 + run[i - 1].min(run[i - w]).min(run[i - w - 1])
            } else {
                1
            };
            if run[i] > best.0 {
                best = (run[i], i);
            }
        }
    }
    let (n, i) = best;
    if n == 0 {
        // Nothing on this side is plain.
        return None;
    }
    let half = (n as usize - 1) / 2;
    let middle = cells[i - half * w - half]?;
    Some(Face {
        share: (n * n) as f32 / full as f32,
        side,
        object: middle.object,
        size: n as f32 * step,
        at: middle.at,
    })
}

/// One line that names the emptiest faces with a place for the first part.
pub(in crate::scene) fn faces(s: &Scene, items: &[(String, Draw)]) -> Res<Option<String>> {
    if items.is_empty() || items.len() > MAX_PARTS {
        return Ok(None);
    }
    let draws: Vec<Draw> = items.iter().map(|i| unmirrored(&i.1)).collect();
    let tree = Tree::new(&draws)?;
    let plain: Vec<bool> = items
        .iter()
        .map(|(id, d)| {
            !intake::exempt(s, id)[1]
                && d.mat
                    .finish
                    .as_ref()
                    .is_none_or(|f| !f.transparent() && f.transmission < 0.3 && f.strength <= 0.)
        })
        .collect();
    let mut found = vec![];
    for (side, out) in [
        ("front", Vec3::NEG_Y),
        ("back", Vec3::Y),
        ("left", Vec3::X),
        ("right", Vec3::NEG_X),
        ("top", Vec3::Z),
    ] {
        crate::operation::checkpoint()?;
        found.extend(largest(&draws, &tree, side, out, &plain).filter(|f| f.share > SHARE));
    }
    // Both sides of a mirrored model need the same thing.
    let twin = |f: &Face, side: &str| {
        found.iter().any(|o: &Face| {
            o.side == side && (o.at - f.at * Vec3::new(-1., 1., 1.)).length() < 0.3 * f.size
        })
    };
    let mut lines: Vec<(f32, String)> = found
        .iter()
        .filter(|f| f.side != "right" || !twin(f, "left"))
        .map(|f| {
            let both = f.side == "left" && twin(f, "right");
            let [x, y, z] = f.at.to_array().map(|v| (v * 1e3).round() / 1e3 + 0.);
            let text = format!(
                "{} of {}{} {} wide at={x},{y},{z}",
                f.side,
                items[f.object].0,
                if both { " and right" } else { "" },
                mm(f.size)
            );
            (f.share, text)
        })
        .collect();
    lines.sort_by(|a, b| b.0.total_cmp(&a.0));
    let lines: Vec<_> = lines.into_iter().take(3).map(|l| l.1).collect();
    Ok((!lines.is_empty()).then(|| lines.join(", ")))
}

//! `print`: posters, labels, screens and side art, drawn as layers and laid
//! onto the surface like a sticker, with the wear of one.
use super::canvas::Spot;
use super::hand::{self, blur};
use super::noise::{fbm, noise, scratched, smooth};
use super::svg::{self, Art};
use super::*;
use crate::scene::intake;
use glam::vec2;

/// How the drawing lies on the model.
struct Sheet {
    /// Toward the viewer, to the viewer's right, up.
    out: Vec3,
    right: Vec3,
    up: Vec3,
    mid: Vec3,
    half: glam::Vec2,
    /// Around this axis instead of flat.
    round: Option<(usize, f32)>,
}
impl Sheet {
    fn facing(out: Vec3, turn: f32) -> Self {
        let up = if out.z.abs() > 0.95 {
            Vec3::Y * out.z.signum()
        } else {
            Vec3::Z
        };
        let up = (up - out * up.dot(out)).normalize();
        let right = up.cross(out);
        let (s, c) = turn.to_radians().sin_cos();
        Self {
            out,
            right: right * c + up * s,
            up: up * c - right * s,
            mid: Vec3::ZERO,
            half: vec2(1., 1.),
            round: None,
        }
    }
    /// Place on the drawing, 0..1 from its upper left corner, and how much
    /// the surface faces it.
    fn at(&self, p: Vec3, n: Vec3) -> Option<(f32, f32, f32)> {
        let (u, v, face) = self.place(p, n);
        (u.abs() <= 1.002 && v.abs() <= 1.002).then_some((u * 0.5 + 0.5, 0.5 - v * 0.5, face))
    }
    /// Whether some of a triangle can lie under the drawing.
    fn meets(&self, t: &[Vec3; 3], n: Vec3) -> bool {
        let at = t.map(|p| self.place(p, n));
        let over = |v: [f32; 3]| {
            v.iter().copied().fold(f32::INFINITY, f32::min) <= 1.
                && v.iter().copied().fold(f32::NEG_INFINITY, f32::max) >= -1.
        };
        // Around a can the far side meets itself, so only the height counts.
        at.iter().any(|a| a.2 > 0.05)
            && over(at.map(|a| a.1))
            && (self.round.is_some() || over(at.map(|a| a.0)))
    }
    /// Place across and up, -1..1 on the drawing.
    fn place(&self, p: Vec3, n: Vec3) -> (f32, f32, f32) {
        let d = p - self.mid;
        let (x, y, face) = match self.round {
            Some((k, r)) => {
                let (a, b) = ((k + 1) % 3, (k + 2) % 3);
                let angle = |v: Vec3| v[b].atan2(v[a]);
                let mut turn = angle(d) - angle(self.out);
                let whole = std::f32::consts::TAU;
                turn -= (turn / whole).round() * whole;
                let side = Vec3::from(std::array::from_fn(|i| if i == k { 0. } else { d[i] }));
                // Seen from outside the drawing runs to the right.
                let hand = if self.up[k] < 0. { -1. } else { 1. };
                (
                    turn * r * hand,
                    d[k] * hand,
                    n.dot(side.normalize_or_zero()),
                )
            }
            None => (d.dot(self.right), d.dot(self.up), n.dot(self.out)),
        };
        (x / self.half.x, y / self.half.y, face)
    }
}
/// The light that glowing lines throw on the surface around them.
struct Halo {
    wide: usize,
    high: usize,
    light: Vec<glam::Vec4>,
    /// Width of the usual line in meters.
    line: f32,
}
impl Halo {
    /// `far` widens the reach of the light.
    fn new(art: &Art, w: f32, h: f32, far: f32) -> Self {
        const SIDE: f32 = 384.;
        let k = SIDE / w.max(h);
        let [wide, high] = [w, h].map(|m| ((m * k) as usize).max(8));
        let mut light: Vec<glam::Vec4> = (0..wide * high)
            .into_par_iter()
            .map(|i| {
                let at = vec2((i % wide) as f32, (i / wide) as f32);
                let mut sum = glam::Vec4::ZERO;
                for (a, b) in [(0.3, 0.1), (0.9, 0.3), (0.1, 0.7), (0.7, 0.9)] {
                    let c = art.at((at.x + a) / wide as f32, (at.y + b) / high as f32);
                    sum += (c.truncate() * c.w).extend(c.w);
                }
                sum * 0.25
            })
            .collect();
        // Twice the area over the outline is the width of the usual line.
        let (mut area, mut rim) = (0., 0.);
        for y in 0..high - 1 {
            for x in 0..wide - 1 {
                let i = y * wide + x;
                let a = light[i].w;
                area += a;
                rim += (a - light[i + 1].w).abs() + (a - light[i + wide].w).abs();
            }
        }
        let line = 2.5 * area / rim.max(1.);
        let reach = (1.1 * line * far).clamp(1., 0.06 * SIDE) as usize;
        for _ in 0..3 {
            light = blur(&light, wide, reach);
            light = blur(&light, high, reach);
        }
        Self {
            wide,
            high,
            light,
            line: line / k,
        }
    }
    fn at(&self, x: f32, y: f32) -> glam::Vec4 {
        let a = self;
        let (x, y) = (x * a.wide as f32 - 0.5, y * a.high as f32 - 0.5);
        let (i, j) = (x.floor(), y.floor());
        let of = |i: f32, j: f32| {
            let x = i.clamp(0., a.wide as f32 - 1.) as usize;
            let y = j.clamp(0., a.high as f32 - 1.) as usize;
            a.light[y * a.wide + x]
        };
        let row = |j: f32| of(i, j).lerp(of(i + 1., j), x - i);
        row(j).lerp(row(j + 1.), y - j)
    }
}
/// How much of the drawing falls beside the parts, and how much of it lies
/// behind something close in front, with the names of that.
fn lost(
    s: &Scene,
    sheet: &Sheet,
    art: &Art,
    parts: &[(String, Draw)],
    tree: &crate::rays::Tree,
) -> Res<String> {
    const N: usize = 72;
    let draws: Vec<Draw> = parts.iter().map(|p| p.1.clone()).collect();
    let others: Vec<(String, Draw)> = s
        .draws()
        .into_iter()
        .filter(|(id, d)| {
            !parts.iter().any(|p| p.0 == *id)
                && d.mat.finish.as_ref().is_none_or(|f| !f.transparent())
        })
        .collect();
    let front: Vec<Draw> = others.iter().map(|p| p.1.clone()).collect();
    let cover = (!front.is_empty())
        .then(|| crate::rays::Tree::new(&front))
        .transpose()?;
    let near = 0.3 * sheet.half.max_element();
    let (mut all, mut off, mut under) = (0, 0, 0);
    let mut names: Vec<&str> = vec![];
    for i in 0..N * N {
        let (x, y) = ((i % N) as f32 + 0.5, (i / N) as f32 + 0.5);
        let (x, y) = (x / N as f32, y / N as f32);
        if art.at(x, y).w < 0.4 {
            continue;
        }
        all += 1;
        let far = 4. * sheet.half.max_element() + 1.;
        let p = sheet.mid
            + sheet.right * ((2. * x - 1.) * sheet.half.x)
            + sheet.up * ((1. - 2. * y) * sheet.half.y)
            + sheet.out * far;
        let Some(hit) = tree.cast(&draws, p, -sheet.out, 2. * far) else {
            off += 1;
            continue;
        };
        let q = p - sheet.out * hit.distance;
        if let Some(h) = cover
            .as_ref()
            .and_then(|c| c.cast(&front, q - sheet.out * 0.002 * near, sheet.out, near))
        {
            under += 1;
            let name = others[h.object].0.as_str();
            if names.len() < 3 && !names.contains(&name) {
                names.push(name);
            }
        }
    }
    let mut told = String::new();
    let share = |n: usize| 100 * n / all.max(1);
    if share(off) >= 4 {
        told += &format!(
            " ({}% of it falls beside the part, use a smaller size= or move the marks inward)",
            share(off)
        );
    }
    if share(under) >= 4 {
        told += &format!(" ({}% of it lies under {})", share(under), names.join(", "));
    }
    Ok(told)
}
const MISSED: &str = "the drawing lands beside the parts or is empty, check at= size= from=";
fn side(v: &str) -> Option<Vec3> {
    Some(match v {
        "front" => Vec3::NEG_Y,
        "back" => Vec3::Y,
        "left" => Vec3::X,
        "right" => Vec3::NEG_X,
        "top" => Vec3::Z,
        "bottom" => Vec3::NEG_Z,
        v => Vec3::from(crate::parse::split::<3>(v, "from").ok()?).try_normalize()?,
    })
}

const KEYS: [&str; 19] = [
    "from", "at", "size", "turn", "view", "wear", "fade", "glow", "rough", "metal", "relief",
    "amount", "curve", "seed", "res", "own", "halo", "ink", "oil",
];

pub(super) fn run(s: &mut Scene, selector: &str, rest: &[&str], dir: &Path) -> Res<String> {
    if s.style.is_some_and(|s| {
        !matches!(
            s.painted(),
            crate::scene::dress::Finish::Full | crate::scene::dress::Finish::Painted(_)
        )
    }) {
        return Err("this style uses flat colors or pixels. Build the artwork from parts".into());
    }
    let from = rest
        .iter()
        .position(|t| t.starts_with('<'))
        .unwrap_or(rest.len());
    // Options may stand behind the drawing too.
    let last = rest.iter().rposition(|t| t.contains('>'));
    let to = last.map_or(from, |i| i + 1).max(from);
    let mut file = None;
    let mut options = vec![];
    for t in rest[..from].iter().chain(&rest[to..]) {
        if t.contains('=') {
            options.push(*t);
        } else if file.replace(*t).is_some() {
            return Err(format!("{t:.40} is no option of print"));
        }
    }
    let mut o = crate::parse::Options::parse(&options, &KEYS)
        .map_err(|e| format!("{e}. print takes {}", KEYS.join(" ")))?;
    let source = rest[from..to].join(" ");
    let mut picture = None;
    let source = match file {
        None if source.is_empty() => {
            return Err(
                "print S <svg viewBox=\"0 0 600 800\">..</svg> or a FILE.svg or FILE.png next to the document"
                    .into(),
            );
        }
        None => source,
        Some(_) if !source.is_empty() => return Err("give a drawing or a file, not both".into()),
        Some(f) if f.ends_with(".svg") => {
            String::from_utf8(intake::load(dir, f)?).map_err(|_| format!("{f} is no text file"))?
        }
        Some(f) => {
            let p = intake::image::decode(&intake::load(dir, f)?)?;
            let alpha = p.alpha.iter().copied().chain(std::iter::repeat(255));
            let rgba = (p.rgb.as_chunks::<3>().0.iter())
                .zip(alpha)
                .flat_map(|(c, a)| {
                    let k = |c: u8| (u32::from(c) * u32::from(a) / 255) as u8;
                    [k(c[0]), k(c[1]), k(c[2]), a]
                })
                .collect();
            picture = Some(Art {
                width: p.width as u32,
                height: p.height as u32,
                rgba,
            });
            String::new()
        }
    };
    let aspect = match &picture {
        Some(p) => Some(p.width as f32 / p.height as f32),
        None => svg::shape(&source),
    };
    let wear = o.number("wear", 0., 1.)?.unwrap_or(0.);
    let fade = o.number("fade", 0., 1.)?.unwrap_or(0.);
    let glow = o.number("glow", 0., 50.)?.unwrap_or(0.);
    let halo = o.number("halo", 0., 1.)?.unwrap_or(0.4);
    let rough = o.number("rough", 0., 1.)?;
    let metal = o.number("metal", 0., 1.)?;
    let relief = o.number("relief", -1., 1.)?.unwrap_or(0.);
    let cut = relief < 0. && glow > 0.;
    let pen = o.number("ink", 0., 1.)?.unwrap_or(0.);
    let oil = o.number("oil", 0., 1.)?.unwrap_or(0.);
    let amount = o.number("amount", 0., 1.)?.unwrap_or(1.);
    let turn = o.number("turn", -360., 360.)?.unwrap_or(0.);
    let seed = o.count("seed", 0, 1 << 30)?.unwrap_or(1) as u32;
    let res = o.count("res", 64, 4096)?;
    let own = o.toggle("own")?;
    let view = o
        .take("view")
        .map(|v| crate::parse::split::<2>(v, "view"))
        .transpose()?;
    let size = o
        .take("size")
        .map(|v| -> Res<(f32, Option<f32>)> {
            let one = |v: &str| crate::parse::bounded(v, 1e-4, 1e4, "size");
            Ok(match v.split_once(',') {
                Some((w, h)) => (one(w)?, Some(one(h)?)),
                None => (one(v)?, None),
            })
        })
        .transpose()?;
    let at = o
        .take("at")
        .map(|v| crate::parse::split::<3>(v, "at").map(Vec3::from))
        .transpose()?;
    let round = o.take("curve").map(|v| match v {
        "x" => Ok(0),
        "y" => Ok(1),
        "z" => Ok(2),
        _ => Err("curve=x|y|z, the axis of the can or pipe to wrap"),
    });
    let round = round.transpose()?;
    let views: Vec<Option<Vec3>> = match o.take("from") {
        None => vec![None],
        Some(v) => match side(v) {
            Some(d) => vec![Some(d)],
            None => v
                .split(',')
                .map(|v| {
                    side(v).map(Some).ok_or(
                        "from=front|back|left|right|top|bottom, several with commas, or x,y,z",
                    )
                })
                .collect::<Result<_, _>>()?,
        },
    };
    // Where it lies, worked out on the parts as they are.
    let parts = Canvas::solid(s, selector)?;
    let draws: Vec<Draw> = parts.iter().map(|p| p.1.clone()).collect();
    let tree = crate::rays::Tree::new(&draws)?;
    let faces: Vec<([Vec3; 3], Vec3)> = draws
        .iter()
        .flat_map(|d| (0..d.mesh.indices.len() / 3).map(move |i| d.tri_world(i)))
        .map(|t| (t, (t[1] - t[0]).cross(t[2] - t[0])))
        .collect();
    let mut sheets = vec![];
    for look in views {
        let touch = at.and_then(|p| tree.nearest(p, None, f32::INFINITY));
        let out = look.unwrap_or_else(|| match (&touch, at) {
            _ if round.is_some() => {
                let ways = [Vec3::NEG_Y, Vec3::X];
                ways[usize::from(round == Some(1))]
            }
            (Some(t), Some(_)) => t.flat.normalize_or(Vec3::NEG_Y),
            // The widest side, the front one of two alike.
            _ => {
                let mut best = (0., Vec3::NEG_Y);
                let ways = faces.iter().map(|f| f.1.normalize_or_zero());
                let mut tried: Vec<Vec3> = vec![];
                for w in ways {
                    if tried.len() > 64 || tried.iter().any(|t| t.dot(w) > 0.97) {
                        continue;
                    }
                    tried.push(w);
                    let area: f32 = faces
                        .iter()
                        .filter(|f| f.1.normalize_or_zero().dot(w) > 0.9)
                        .map(|f| f.1.length())
                        .sum();
                    let area = area * (1. + 0.02 * w.dot(vec3(0.1, -1., 0.3)));
                    if area > best.0 {
                        best = (area, w);
                    }
                }
                best.1
            }
        });
        let mut sheet = Sheet::facing(out, turn);
        if let Some(k) = round {
            let mut up = Vec3::ZERO;
            up[k] = 1.;
            if out.dot(up).abs() > 0.9 {
                return Err("from= must look at the side of the axis of curve=".into());
            }
            sheet.up = up;
        }
        // The extent of what faces the drawing.
        let (mut lo, mut hi) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
        for (t, n) in &faces {
            let n = n.normalize_or_zero();
            let hit = match round {
                Some(k) => n[k].abs() < 0.5,
                None => n.dot(sheet.out) > 0.6,
            };
            if hit {
                for p in t {
                    let place = match round {
                        Some(_) => *p,
                        None => vec3(p.dot(sheet.right), p.dot(sheet.up), p.dot(sheet.out)),
                    };
                    lo = lo.min(place);
                    hi = hi.max(place);
                }
            }
        }
        if !lo.is_finite() {
            return Err(format!("nothing of {selector} faces that way"));
        }
        let (mid, whole) = ((lo + hi) * 0.5, hi - lo);
        let room = if let Some(k) = round {
            let r = 0.25 * (whole[(k + 1) % 3] + whole[(k + 2) % 3]);
            sheet.round = Some((k, r));
            sheet.mid = mid;
            if let Some(p) = at {
                sheet.mid[k] = p[k];
                let mut toward = p - mid;
                toward[k] = 0.;
                if look.is_none() {
                    sheet.out = toward.normalize_or(sheet.out);
                }
            }
            vec2(std::f32::consts::TAU * r, whole[k])
        } else {
            sheet.mid = match &touch {
                Some(t) => t.point,
                None => sheet.right * mid.x + sheet.up * mid.y + sheet.out * hi.z,
            };
            vec2(whole.x, whole.y)
        };
        let ratio = aspect.or(view.map(|v| v[0] / v[1]));
        let (w, h) = match size {
            Some((w, Some(h))) => (w, h),
            Some((w, None)) => (w, w / ratio.unwrap_or(room.x / room.y)),
            None if at.is_some() => {
                return Err("size=WIDTH or size=WIDTH,HEIGHT in meters belongs to at=".into());
            }
            None => (room.x, room.y),
        };
        if let (Some(p), Some(t)) = (at, &touch)
            && round.is_none()
            && t.point.distance(p) > w.max(h)
        {
            let [x, y, z] = t.point.to_array();
            return Err(format!(
                "at= lies {:.2} m beside {selector}, the nearest place on it is {x:.3},{y:.3},{z:.3}",
                t.point.distance(p)
            ));
        }
        sheet.half = vec2(w, h) * 0.5;
        sheets.push(sheet);
    }
    let (w, h) = (sheets[0].half.x * 2., sheets[0].half.y * 2.);
    // Only the parts under the drawing, so the others keep their pictures.
    let under: Vec<String> = parts
        .iter()
        .filter(|(_, d)| {
            (0..d.mesh.indices.len() / 3).any(|i| {
                let t = d.tri_world(i);
                let n = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero();
                sheets.iter().any(|sheet| sheet.meets(&t, n))
            })
        })
        .map(|p| p.0.clone())
        .collect();
    if under.is_empty() {
        return Err(MISSED.into());
    }
    let extent = w.max(h);
    let view = view.unwrap_or(if w >= h {
        [100. * w / h, 100.]
    } else {
        [100., 100. * h / w]
    });
    // Drawn as large as the sharpest picture asks for.
    let by_hand = |mut art: Art| {
        let mut paint = None;
        if oil > 0. {
            let done = hand::oil(&art, oil, seed);
            (art, paint) = (done.0, Some(done.1));
        }
        if pen > 0. {
            art = hand::ink(&art, pen, seed);
        }
        (art, paint)
    };
    let mut art = picture.map(|p| ([0; 2], by_hand(p)));
    // Raised work throws a soft shade on the ground beside it.
    let (mut light, mut shade) = (None, None);
    let (mut wide, mut finest) = (vec![], f32::INFINITY);
    let kept = canvas::book(s, &under.join(","), res, |s, mut canvas| {
        // On a picture shared with the whole model a drawing turns to mush. It
        // gets one of its own when too few pixels are left for it.
        let bound = canvas.parts().iter().any(|(id, _)| s.rig.has_pins(id));
        let few = extent / canvas.texel < 420.;
        if own.unwrap_or(few && canvas.shared() && !bound) {
            let ids: Vec<&str> = canvas.parts().iter().map(|p| p.0.as_str()).collect();
            canvas = Canvas::apart_for(s, &ids.join(","), extent)?;
        }
        let texel = canvas.texel;
        let most = match (oil > 0., pen > 0.) {
            (true, _) => 1600.,
            (_, true) => 2200.,
            _ => 3072.,
        };
        let fine = (1.5 / texel).min(most / extent);
        let pixels = [w, h].map(|m| ((m * fine) as u32).max(32));
        if art.as_ref().is_none_or(|(n, _)| n[0] > 0 && *n != pixels) {
            crate::operation::stage("drawing");
            let drawn = svg::draw(&source, view, pixels[0], pixels[1])?;
            wide = drawn.1;
            art = Some((pixels, by_hand(drawn.0)));
        }
        let (art, paint) = &art.as_ref().unwrap().1;
        let paint = paint.as_ref();
        if light.is_none() && glow > 0. && halo > 0. {
            light = Some(Halo::new(art, w, h, if cut { 2.2 } else { 1. }));
        }
        if shade.is_none() && relief != 0. {
            shade = Some(Halo::new(art, w, h, 1.));
        }
        let (light, shade) = (light.as_ref(), shade.as_ref());
        let bend = 0.75 * texel;
        let most = canvas.shine(glow);
        // Light out of a carving wells up in the cracks around it.
        let usual = if cut {
            let step = canvas.spots.len() / 4000 + 1;
            let some = canvas.spots.iter().step_by(step);
            let sum: f32 = some.clone().map(|t| crate::media::luma(t.color)).sum();
            (sum / some.count().max(1) as f32).max(1e-3)
        } else {
            1.
        };
        let hit = std::sync::atomic::AtomicBool::new(false);
        canvas.paint(|_, t: &mut Spot| {
            let found = sheets.iter().find_map(|sheet| {
                let (x, y, face) = sheet.at(t.p, t.n)?;
                (face > 0.12).then_some((sheet, x, y, face))
            });
            let Some((sheet, x, y, face)) = found else {
                return;
            };
            // Only what the viewer of the drawing can see.
            if sheet.round.is_none() {
                let start = t.p + t.n * (0.5 * texel) + sheet.out * (0.5 * texel);
                if tree.cast(&draws, start, sheet.out, f32::INFINITY).is_some() {
                    return;
                }
            }
            let u = t.n.any_orthonormal_vector();
            let v = t.n.cross(u);
            // Nobody cuts bark or stone along a ruler.
            let slip = shade.filter(|_| cut).map_or(Vec3::ZERO, |s| {
                let at = |k: u32| {
                    let by = |f: f32| fbm(t.p / (f * s.line), 2, seed ^ k);
                    by(2.6) + 0.5 * by(0.7)
                };
                (u * at(31) + v * at(37)) * (0.55 * s.line)
            });
            let look = |by: Vec3| {
                sheet
                    .at(t.p + by + slip, t.n)
                    .map_or(glam::Vec4::ZERO, |(x, y, _)| art.at(x, y))
            };
            // Four looks in one texel keep thin lines whole.
            let mut sum = glam::Vec4::ZERO;
            for (a, b) in [(0.25, 0.1), (-0.1, 0.25), (-0.25, -0.1), (0.1, -0.25)] {
                let c = look((u * a + v * b) * texel);
                sum += (c.truncate() * c.w).extend(c.w);
            }
            let cover = sum.w * 0.25;
            let mut shine = light.map_or(Vec3::ZERO, |l| {
                l.at(x, y).truncate() * (0.3 * halo * smooth(0.12, 0.35, face) * (1. - cover))
            });
            if cut {
                let groove = 1. - smooth(0.3, 0.95, crate::media::luma(t.color) / usual);
                let rim = (x.min(1. - x) * w).min(y.min(1. - y) * h) / w.min(h);
                shine *= (0.3 + 3. * groove) * smooth(0., 0.16, rim);
            }
            t.glow += shine * (glow / most);
            let under = shade.map_or(0., |s| {
                smooth(0.03, 0.5, s.at(x, y).w) * (1. - cover) * smooth(0.12, 0.35, face)
            });
            let under = if relief > 0. { under } else { 0. };
            t.color *= 1. - 0.5 * amount * under;
            if cover < 0.004 {
                return;
            }
            hit.store(true, std::sync::atomic::Ordering::Relaxed);
            let mut ink = sum.truncate() / sum.w;
            let mut k = cover * amount * smooth(0.12, 0.35, face);
            let q = t.p / extent;
            let broad = fbm(q * 5., 3, seed ^ 3);
            if fade > 0. {
                // Sun takes the strong colors first.
                let gray = Vec3::splat(crate::media::luma(ink));
                let f = fade * (0.75 + 0.35 * broad);
                ink = ink.lerp(
                    gray.lerp(vec3(0.62, 0.58, 0.5), 0.35),
                    (0.6 * f).clamp(0., 1.),
                );
            }
            if wear > 0. {
                let rim = (x.min(1. - x) * w).min(y.min(1. - y) * h) / extent;
                let edge = 1. - smooth(0., 0.05, rim);
                let chip = looks::chip(extent, texel).0;
                // Large flakes would make small print look like a mistake.
                let flakes = wear * smooth(0.35, 0.9, wear);
                k *= 1. - super::noise::worn(t.p / chip, 0.8 * edge, wear, flakes, seed);
                let thin = scratched(t.p / chip, t.n, [texel / chip, 1.], 0.6 * wear, seed ^ 7);
                k *= 1. - 0.7 * thin;
                let scuff = smooth(
                    0.1,
                    0.9,
                    noise(q * vec3(90., 90., 14.), seed ^ 5) + 0.6 * broad,
                );
                ink = ink.lerp(ink * 0.72 + 0.05, wear * 0.7 * scuff);
            }
            if relief != 0. {
                // Round like carved work, not flat like a cut-out.
                let h = |by: Vec3| {
                    let place = sheet.at(t.p + by * bend + slip, t.n);
                    place.map_or(0., |(x, y, _)| {
                        let deep = shade.map_or(1., |s| s.at(x, y).w);
                        art.at(x, y).w * (0.35 + 0.9 * deep * deep)
                    })
                };
                let grad = (u * (h(u) - h(-u)) + v * (h(v) - h(-v))) * (relief / (2. * bend));
                t.bump = (t.bump - grad.clamp_length_max(2.)).normalize_or(t.bump);
            }
            if let Some(paint) = paint {
                let h = |by: Vec3| {
                    let place = sheet.at(t.p + by * bend, t.n);
                    place.map_or(0., |(x, y, _)| paint.at(x, y).w)
                };
                let thick = (0.0022 * extent).min(0.0014) * oil.sqrt();
                let grad = (u * (h(u) - h(-u)) + v * (h(v) - h(-v))) * (thick / (2. * bend));
                t.bump = (t.bump - grad.clamp_length_max(1.)).normalize_or(t.bump);
            }
            t.color = t.color.lerp(ink, k);
            if glow > 0. {
                // Brightest in the depth of a carving, dim along its walls.
                let deep = match shade {
                    Some(s) if cut => {
                        let d = s.at(x, y).w;
                        (0.1 + 1.3 * d * d * d) * (1. + 0.6 * broad)
                    }
                    _ => 1.,
                };
                t.glow = t.glow.lerp(ink * (glow * deep / most), k);
            }
            if let Some(r) = rough {
                t.rough += (r - t.rough) * k;
            }
            if let Some(m) = metal {
                t.metal += (m - t.metal) * k;
            }
        })?;
        if !hit.into_inner() {
            return Ok(None);
        }
        finest = finest.min(texel);
        canvas.store(s, "print").map(Some)
    })?;
    if kept.is_empty() {
        return Err(MISSED.into());
    }
    let mut told = format!("print {w:.3} x {h:.3} m");
    if let Some(a) = aspect.filter(|a| (a / (w / h) - 1.).abs() > 0.06) {
        told += &format!(
            " (stretched: the drawing is {a:.2} to 1, the place {:.2} to 1)",
            w / h
        );
    }
    if let Some(first) = wide.first() {
        told += &format!(
            " (cut at the border: '{first:.24}'{}, make the text smaller or the viewBox larger)",
            if wide.len() > 1 {
                format!(" and {} more", wide.len() - 1)
            } else {
                String::new()
            }
        );
    }
    if let (Some((_, (art, _))), [sheet]) = (&art, sheets.as_slice())
        && round.is_none()
    {
        told += &lost(s, sheet, art, &parts, &tree)?;
    }
    let dense = 1. / finest;
    if dense * w.max(h) < 220. {
        told += &format!(
            " (only {:.0} pixels long, print it on a thin part of its own)",
            dense * w.max(h)
        );
    }
    Ok(format!("{told}, {kept}"))
}

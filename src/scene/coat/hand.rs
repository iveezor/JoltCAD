//! Drawings as if made by hand: ink that wanders and pools on paper, and oil
//! paint laid on in strokes. Both redraw the finished picture.
use super::noise::{fbm, noise, smooth};
use super::svg::Art;
use super::*;
use glam::{Vec4, vec2};

/// Means over a row, with rows turned to columns, so twice blurs both ways.
pub(super) fn blur(from: &[Vec4], wide: usize, reach: usize) -> Vec<Vec4> {
    let high = from.len() / wide;
    let mut out = vec![Vec4::ZERO; from.len()];
    let share = 1. / (2 * reach + 1) as f32;
    for y in 0..high {
        let row = &from[y * wide..(y + 1) * wide];
        let mut sum: Vec4 = row.iter().take(reach).sum();
        for x in 0..wide {
            if let Some(v) = row.get(x + reach) {
                sum += *v;
            }
            out[x * high + y] = sum * share;
            if x >= reach {
                sum -= row[x - reach];
            }
        }
    }
    out
}
fn soft(from: &[Vec4], wide: usize, reach: usize) -> Vec<Vec4> {
    let high = from.len() / wide;
    let mut v = blur(&blur(from, wide, reach), high, reach);
    v = blur(&blur(&v, wide, reach), high, reach);
    v
}
/// Premultiplied linear light of every pixel.
fn light(art: &Art) -> Vec<Vec4> {
    let one = |p: &[u8; 4]| {
        let a = f32::from(p[3]) / 255.;
        let full = |c: u8| {
            let c = (u32::from(c) * 255 / u32::from(p[3].max(1))).min(255);
            crate::media::srgb_to_linear_u8(c as u8) * a
        };
        glam::vec4(full(p[0]), full(p[1]), full(p[2]), a)
    };
    art.rgba.as_chunks::<4>().0.par_iter().map(one).collect()
}
fn picture(art: &Art, light: &[Vec4]) -> Art {
    let one = |v: &Vec4| {
        let a = v.w.clamp(0., 1.);
        let c = v.truncate() / v.w.max(1e-4);
        let c = show(c.clamp(Vec3::ZERO, Vec3::ONE)) * a * 255.;
        let [r, g, b] = c.to_array().map(|c| (c + 0.5) as u8);
        [r, g, b, (a * 255. + 0.5) as u8]
    };
    Art {
        width: art.width,
        height: art.height,
        rgba: light.par_iter().map(one).collect::<Vec<_>>().concat(),
    }
}
fn show(c: Vec3) -> Vec3 {
    Vec3::from(c.to_array().map(super::shader::display))
}
fn luma(v: Vec4) -> f32 {
    crate::media::luma(v.truncate() / v.w.max(0.05))
}
/// Lines wander, washes pool at their rims and thin out, and the pen skips
/// where the paper is rough.
pub(super) fn ink(art: &Art, amount: f32, seed: u32) -> Art {
    let (w, h) = (art.width as usize, art.height as usize);
    let long = w.max(h) as f32;
    let from = light(art);
    let near = soft(&from, w, (0.0022 * long) as usize + 1);
    let read = |set: &[Vec4], x: f32, y: f32| {
        let (i, j) = (x.floor(), y.floor());
        let of = |i: f32, j: f32| {
            let (x, y) = (i.clamp(0., w as f32 - 1.), j.clamp(0., h as f32 - 1.));
            set[y as usize * w + x as usize]
        };
        let row = |j: f32| of(i, j).lerp(of(i + 1., j), x - i);
        row(j).lerp(row(j + 1.), y - j)
    };
    let out: Vec<Vec4> = (0..w * h)
        .into_par_iter()
        .map(|i| {
            let at = vec2((i % w) as f32, (i / w) as f32);
            let q = (at / long).extend(0.37);
            let stray = |z: f32| {
                fbm(q * 11. + Vec3::Z * z, 5, seed ^ 11) + 0.35 * noise(q * 150. + z, seed ^ 12)
            };
            let go = vec2(stray(0.), stray(7.3)) * (0.0062 * amount * long);
            let v = read(&from, at.x + go.x, at.y + go.y);
            if v.w < 0.003 {
                return Vec4::ZERO;
            }
            let about = read(&near, at.x + go.x, at.y + go.y);
            let mut c = v.truncate() / v.w;
            // Color gathers where a wash ends.
            let rim = (luma(about) - luma(v)).max(v.w - about.w).max(0.);
            c *= 1. - amount * (1.6 * rim).min(0.42);
            let wash = fbm(q * 7., 4, seed ^ 13);
            let tone = 0.5 * amount * wash;
            c *= vec3(1. + 0.8 * tone, 1. + tone, 1. + 1.25 * tone);
            let fine = noise(q * 420., seed ^ 14) + 0.5 * noise(q * 190., seed ^ 15);
            let skip = 0.5 * smooth(0.1, 0.75, fine) + 0.28 * smooth(-0.1, 0.6, wash);
            (c.extend(1.)) * (v.w * (1. - amount * skip))
        })
        .collect();
    picture(art, &out)
}
/// The same picture in brush strokes, broad ones first, and how high the
/// paint stands, in the alpha of the second picture.
pub(super) fn oil(art: &Art, amount: f32, seed: u32) -> (Art, Art) {
    let (w, h) = (art.width as usize, art.height as usize);
    let long = w.max(h) as f32;
    let from = light(art);
    let mut out = soft(&from, w, (0.01 * long) as usize + 1);
    for v in &mut out {
        *v = (v.truncate() / v.w.max(0.05)).extend(1.);
    }
    let mut high = vec![0.35f32; w * h];
    let dice = |i: u32, k: u32| {
        super::noise::unit(crate::parse::mix32(i ^ seed.rotate_left(9) ^ (k << 27)))
    };
    let broad = long * (0.022 + 0.03 * amount);
    for (pass, width) in [broad, broad * 0.45, broad * 0.2].into_iter().enumerate() {
        let width = width.max(3.);
        let aim = soft(&from, w, (0.2 * width) as usize + 1);
        let tone = |x: f32, y: f32| {
            let (x, y) = (x.clamp(0., w as f32 - 1.), y.clamp(0., h as f32 - 1.));
            aim[y as usize * w + x as usize]
        };
        let step = 0.72 * width;
        let (across, down) = ((w as f32 / step) as u32 + 2, (h as f32 / step) as u32 + 2);
        // Not row after row: the order of the strokes must not show.
        let count = across * down;
        let mut order: Vec<u32> = (0..count).collect();
        order.sort_by_key(|i| crate::parse::mix32(i ^ seed ^ pass as u32));
        for i in order {
            let k = i + ((pass as u32) << 22);
            let mid = vec2(
                ((i % across) as f32 + dice(k, 1) - 0.5) * step,
                ((i / across) as f32 + dice(k, 2) - 0.5) * step,
            );
            let v = tone(mid.x, mid.y);
            if v.w < 0.4 {
                continue;
            }
            let color = v.truncate() / v.w;
            let place = |p: glam::Vec2| {
                let (x, y) = (p.x.clamp(0., w as f32 - 1.), p.y.clamp(0., h as f32 - 1.));
                y as usize * w + x as usize
            };
            let far = |a: Vec3, b: Vec3| {
                let d = show(a) - show(b);
                d.abs().element_sum()
            };
            if pass > 0 && far(out[place(mid)].truncate(), color) < 0.075 {
                continue;
            }
            // Along the shapes, and in loose sweeps where there are none.
            let g = 0.6 * width;
            let of = |x: f32, y: f32| luma(tone(mid.x + x, mid.y + y)).sqrt();
            let grad = vec2(of(g, 0.) - of(-g, 0.), of(0., g) - of(0., -g));
            let q = (mid / long).extend(0.7);
            let free = 0.5 + 2.6 * fbm(q * 2.6, 2, seed ^ 21) + 0.5 * (dice(k, 3) - 0.5);
            let free = glam::Vec2::from_angle(free);
            let along = if grad.length() > 0.035 {
                let a = grad.perp().normalize();
                (if a.dot(free) < 0. { -a } else { a } + 0.25 * free).normalize()
            } else {
                free
            };
            let side = along.perp();
            // It ends where another color begins.
            let reach = |way: f32| {
                let most = width * (1.3 + 1.5 * dice(k, 4));
                let mut l = 0.4 * width;
                while l < most {
                    let v = tone(mid.x + along.x * way * l, mid.y + along.y * way * l);
                    if v.w < 0.4 || far(v.truncate() / v.w, color) > 0.2 {
                        break;
                    }
                    l += 0.3 * width;
                }
                l
            };
            let (fore, aft) = (reach(1.), reach(-1.));
            let half = 0.5 * width * (0.85 + 0.4 * dice(k, 5));
            let tint = 1. + (0.2 + 0.12 * amount) * (dice(k, 6) - 0.5);
            let warm = 1. + 0.12 * (dice(k, 7) - 0.5);
            let color = color * tint * vec3(warm, 1., 2. - warm);
            let span = along.abs() * fore.max(aft) + side.abs() * half + 1.;
            let lo = (mid - span).max(glam::Vec2::ZERO).as_uvec2();
            let hi = (mid + span).min(vec2(w as f32 - 1., h as f32 - 1.));
            if hi.x < 0. || hi.y < 0. {
                continue;
            }
            let hi = hi.as_uvec2();
            let shift = dice(k, 8) * 90.;
            for y in lo.y..=hi.y {
                for x in lo.x..=hi.x {
                    let d = vec2(x as f32, y as f32) - mid;
                    let (t, v) = (d.dot(along), d.dot(side) / half);
                    let t = if t > 0. { t / fore } else { t / aft };
                    if t.abs() > 1. || v.abs() > 1. {
                        continue;
                    }
                    let hair = noise(vec3(v * 4.5 + shift, t * 0.8, shift), seed ^ 22);
                    let cover = smooth(1., 0.82, v.abs() + 0.12 * hair)
                        * smooth(1., 0.72, t.abs() + 0.45 * hair.max(0.) * t.max(0.));
                    if cover <= 0. {
                        continue;
                    }
                    let i = y as usize * w + x as usize;
                    let c = color * (1. + 0.22 * hair);
                    out[i] = out[i].lerp(c.extend(1.), 0.94 * cover);
                    // Paint piles up along the rims of a stroke.
                    let ridge = 0.45 + 0.4 * hair + 0.3 * smooth(0.55, 0.9, v.abs());
                    high[i] += (ridge - high[i]) * cover;
                }
            }
        }
    }
    for (v, from) in out.iter_mut().zip(&from) {
        let mean = v
            .truncate()
            .lerp(from.truncate() / from.w.max(0.05), 0.15 * (1. - amount));
        *v = mean.extend(1.) * from.w;
    }
    let rgba = high.iter().zip(&from);
    let rgba = rgba.flat_map(|(v, f)| [0, 0, 0, (v * f.w * 255.) as u8]);
    let paint = Art {
        width: art.width,
        height: art.height,
        rgba: rgba.collect(),
    };
    (picture(art, &out), paint)
}

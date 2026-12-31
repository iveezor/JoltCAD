//! Ornament that no one wants to write point by point: vines with spirals and
//! leaves, rosettes, a key band, a wind rose. Each is one outline to fill.
use glam::{Vec2, vec2};
use std::f32::consts::{PI, TAU};
use std::fmt::Write;

fn close(d: &mut String, points: impl IntoIterator<Item = Vec2>) {
    for (i, p) in points.into_iter().enumerate() {
        let _ = write!(d, "{}{:.2} {:.2}", if i == 0 { 'M' } else { 'L' }, p.x, p.y);
    }
    d.push('Z');
}
/// A line that swells and thins: places with half its width there.
fn stem(d: &mut String, line: &[(Vec2, f32)]) {
    let side = |i: usize| {
        let (a, b) = (
            line[i.saturating_sub(1)].0,
            line[(i + 1).min(line.len() - 1)].0,
        );
        (b - a).normalize_or(Vec2::X).perp() * line[i].1
    };
    let up = (0..line.len()).map(|i| line[i].0 + side(i));
    let down = (0..line.len()).rev().map(|i| line[i].0 - side(i));
    close(d, up.chain(down));
}
/// A leaf from its foot along `way`, bent to one side, with a pointed tip.
fn leaf(d: &mut String, foot: Vec2, way: Vec2, wide: f32, bend: f32) {
    let side = way.perp();
    let spine = |t: f32| foot + way * t + side * bend * t * t;
    let line: Vec<_> = (0..=10)
        .map(|i| {
            let t = i as f32 / 10.;
            let w = wide * way.length() * (PI * t.powf(0.72)).sin().max(0.) * (1. - 0.25 * t);
            (spine(t), w + 0.004 * way.length())
        })
        .collect();
    stem(d, &line);
}
fn dot(d: &mut String, at: Vec2, r: f32) {
    let _ = write!(
        d,
        "M{:.2} {:.2}a{r:.2} {r:.2} 0 1 0 {:.2} 0a{r:.2} {r:.2} 0 1 0 -{:.2} 0Z",
        at.x - r,
        at.y,
        2. * r,
        2. * r
    );
}
/// A vine in waves. Every wave sends a branch into its hollow, which coils up
/// around a berry and carries leaves.
pub(super) fn scroll(x: f32, y: f32, w: f32, h: f32, turns: Option<usize>) -> String {
    let mut d = String::new();
    let n = turns
        .unwrap_or(((w / h / 1.02).round() as usize).max(1))
        .clamp(1, 60);
    let step = w / n as f32;
    let (rx, ry) = (0.46 * step, 0.4 * h);
    let mid = y + 0.5 * h;
    let r = rx.min(ry);
    let (rx, thick) = (rx.min(1.25 * r), 0.055 * r + 0.018 * h);
    // The stem.
    let wave = |t: f32| {
        let k = t * n as f32;
        vec2(x + w * t, mid - (0.4 * h - thick) * (PI * k).sin())
    };
    let many = 24 * n;
    let line: Vec<_> = (0..=many)
        .map(|i| {
            let t = i as f32 / many as f32;
            let end = (t.min(1. - t) * n as f32 * 2.5).min(1.);
            (wave(t), thick * (0.35 + 0.65 * end))
        })
        .collect();
    stem(&mut d, &line);
    for k in 0..n {
        let up = if k % 2 == 0 { 1. } else { -1. };
        let mid = vec2(x + (k as f32 + 0.5) * step, mid + 0.04 * h * up);
        // Around the hollow and inward, from where the stem comes down.
        let place = |t: f32| {
            let a = -0.35 + t * TAU * 1.36;
            let far = (1. - t).powf(0.8) * 0.82 + 0.16;
            mid + vec2(a.cos() * rx, a.sin() * ry * up) * far
        };
        let line: Vec<_> = (0..=56)
            .map(|i| {
                let t = i as f32 / 56.;
                (place(t), thick * (0.9 - 0.5 * t))
            })
            .collect();
        stem(&mut d, &line);
        // A flower at the heart of it.
        for i in 0..6 {
            let way = Vec2::from_angle(i as f32 / 6. * TAU + 0.4) * 0.21 * r;
            leaf(&mut d, mid + way * 0.35, way, 0.3, 0.);
        }
        dot(&mut d, mid, 0.06 * r);
        // Leaves into the open turn, in pairs from one foot, and tips outside.
        for (t, long, lean, bend) in [
            (0.05, 0.4, 0.5, 0.45),
            (0.05, 0.3, 1.1, 0.3),
            (0.22, 0.42, 0.45, 0.45),
            (0.22, 0.3, 1.05, 0.3),
            (0.39, 0.36, 0.45, 0.45),
            (0.39, 0.26, 1.05, 0.3),
            (0.56, 0.26, 0.5, 0.4),
            (0.12, 0.34, -0.55, -0.4),
            (0.3, 0.36, -0.55, -0.4),
            (0.48, 0.3, -0.6, -0.4),
            (0.66, 0.2, -0.6, -0.4),
        ] {
            let ahead = (place(t + 0.01) - place(t)).normalize_or(Vec2::X);
            let inward = (mid - place(t)).normalize_or(Vec2::Y);
            let inward = (inward - ahead * inward.dot(ahead)).normalize_or(Vec2::Y);
            let way = (ahead * f32::cos(lean) + inward * f32::sin(lean)) * long * 1.4 * r;
            let hand = if way.perp().dot(inward) > 0. { 1. } else { -1. };
            leaf(&mut d, place(t), way, 0.24, 0.6 * bend * hand);
        }
        // Three leaves in the corner that the wave leaves free.
        let foot = wave((k as f32 + 0.98) / n as f32);
        let ahead = (wave((k as f32 + 1.) / n as f32) - wave((k as f32 + 0.96) / n as f32))
            .normalize_or(Vec2::X);
        if k + 1 < n {
            let away = vec2(ahead.y, -ahead.x) * up;
            for (a, long) in [(0.15, 0.62), (0.75, 0.5), (1.35, 0.36)] {
                let way = (ahead * f32::cos(a) + away * f32::sin(a)) * long * r;
                leaf(&mut d, foot, way, 0.22, 0.3 * up);
            }
        }
    }
    d
}
/// Two rings of petals around a button.
pub(super) fn rosette(at: Vec2, r: f32, petals: usize) -> String {
    let mut d = String::new();
    let n = petals.clamp(3, 48);
    let ring = |d: &mut String, from: f32, to: f32, turn: f32, wide: f32| {
        for k in 0..n {
            let a = (k as f32 + turn) / n as f32 * TAU - PI / 2.;
            let way = Vec2::from_angle(a);
            let line: Vec<_> = (0..=12)
                .map(|i| {
                    let t = i as f32 / 12.;
                    let half = (PI * (0.12 + 0.88 * t).powf(1.5)).sin().max(0.) * wide;
                    (at + way * r * (from + (to - from) * t), half * r)
                })
                .collect();
            stem(d, &line);
        }
    };
    let room = PI / n as f32;
    ring(&mut d, 0.42, 0.98, 0., 0.62 * room);
    ring(&mut d, 0.2, 0.46, 0.5, 0.27 * room);
    dot(&mut d, at, 0.15 * r);
    d
}
/// Greek key hooks between two rails.
pub(super) fn key(x: f32, y: f32, w: f32, h: f32) -> String {
    let mut d = String::new();
    let n = (w / (0.92 * h)).round().max(1.);
    let (a, b) = (w / n / 6., h / 9.);
    let mut bar = |x0: f32, y0: f32, x1: f32, y1: f32| {
        let (x0, x1) = (x + x0 * a, x + x1 * a);
        let (y0, y1) = (y + y0 * b, y + y1 * b);
        let _ = write!(d, "M{x0:.2} {y0:.2}H{x1:.2}V{y1:.2}H{x0:.2}Z");
    };
    bar(0., 0., 6. * n, 0.8);
    bar(0., 8.2, 6. * n, 9.);
    for k in 0..n as usize {
        let o = 6. * k as f32;
        bar(o + 0.5, 1.8, o + 1.5, 8.2);
        bar(o + 1.5, 1.8, o + 5.5, 2.8);
        bar(o + 4.5, 2.8, o + 5.5, 6.9);
        bar(o + 2.5, 5.9, o + 4.5, 6.9);
        bar(o + 2.5, 4., o + 3.5, 5.9);
    }
    d
}
/// The dark halves and the light halves of the points of a wind rose, and its
/// rings with their marks.
pub(super) fn compass(at: Vec2, r: f32) -> [String; 2] {
    let (mut dark, mut pale) = (String::new(), String::new());
    let point = |k: f32, of: f32, long: f32, wide: f32, dark: &mut String, pale: &mut String| {
        let a = k / of * TAU - PI / 2.;
        let way = Vec2::from_angle(a);
        let neck = way * r * wide + way.perp() * r * wide * (PI / of.min(8.)).tan();
        let other = way * r * wide - way.perp() * r * wide * (PI / of.min(8.)).tan();
        let tip = at + way * r * long;
        close(dark, [at, at + neck, tip]);
        close(pale, [at, tip, at + other]);
        // A thin line keeps the light half apart from the paper.
        stem(dark, &[(at + other, 0.004 * r), (tip, 0.003 * r)]);
    };
    for k in 0..8 {
        point(k as f32 + 0.5, 8., 0.44, 0.17, &mut dark, &mut pale);
    }
    for k in 0..4 {
        point(k as f32 + 0.5, 4., 0.58, 0.16, &mut dark, &mut pale);
    }
    for k in 0..4 {
        point(k as f32, 4., 0.8, 0.13, &mut dark, &mut pale);
    }
    let mut ring = |r0: f32, half: f32| {
        let arc = |k: usize| at + Vec2::from_angle(k as f32 / 72. * TAU) * r * r0;
        let line: Vec<_> = (0..=72).map(|k| (arc(k), half * r)).collect();
        stem(&mut dark, &line);
    };
    ring(0.6, 0.006);
    ring(0.66, 0.012);
    for k in 0..32 {
        let way = Vec2::from_angle(k as f32 / 32. * TAU);
        let to = if k % 4 == 0 { 0.655 } else { 0.635 };
        stem(
            &mut dark,
            &[
                (at + way * r * 0.6, 0.007 * r),
                (at + way * r * to, 0.007 * r),
            ],
        );
    }
    [dark, pale]
}

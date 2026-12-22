use super::Rect;
use ab_glyph::{Font, ScaleFont, point};
use glam::{Vec2, vec2};
use std::{cell::RefCell, collections::HashMap};
pub const WHITE: u32 = 0xf6f6f9;
pub const DIM: u32 = 0xb6bac6;
pub const LIME: u32 = 0xb3ff50;
pub const HOVER: u32 = 0x2c2e38;

struct CachedGlyph {
    ox: i32,
    oy: i32,
    w: usize,
    cov: Vec<u8>,
}

thread_local! {
    static GLYPHS: RefCell<HashMap<(u16, u32, u8), Option<CachedGlyph>>> =
        RefCell::new(HashMap::new());
}

pub fn width(s: &str, size: f32) -> f32 {
    let f = crate::media::inter_font().as_scaled(size);
    s.chars().map(|c| f.h_advance(f.glyph_id(c))).sum()
}

pub struct Paint<'a> {
    pub pixels: &'a mut [u32],
    pub w: usize,
    pub h: usize,
    pub scale: f32,
    pub opacity: f32,
}
impl Paint<'_> {
    pub(super) fn blend(&mut self, x: i32, y: i32, col: u32, a: f32) {
        let a = a * self.opacity;
        if x < 0 || y < 0 || x as usize >= self.w || y as usize >= self.h || a <= 0. {
            return;
        }
        let v = &mut self.pixels[y as usize * self.w + x as usize];
        if a >= 1. {
            *v = col;
            return;
        }
        let alpha = (a * 256.) as u32;
        let mix = |mask| (((*v & mask) * (256 - alpha) + (col & mask) * alpha) >> 8) & mask;
        *v = mix(0xff00ff) | mix(0xff00);
    }
    pub(super) fn bounds(&self, r: Rect, pad: f32) -> (std::ops::Range<i32>, std::ops::Range<i32>) {
        let range = |v: f32, size: f32, limit: usize| {
            let start = ((v - pad) * self.scale).floor() as i32;
            let end = ((v + size + pad) * self.scale).ceil() as i32;
            start.clamp(0, limit as i32)..end.clamp(0, limit as i32)
        };
        (range(r.0, r.2, self.w), range(r.1, r.3, self.h))
    }
    pub(super) fn restore(&mut self, base: &[u32], rect: Rect, pad: f32) {
        let (xs, ys) = self.bounds(rect, pad);
        for y in ys {
            let start = y as usize * self.w;
            let range = start + xs.start as usize..start + xs.end as usize;
            self.pixels[range.clone()].copy_from_slice(&base[range]);
        }
    }
    pub(super) fn shape(&mut self, r: Rect, pad: f32, color: u32, opacity: impl Fn(Vec2) -> f32) {
        let s = self.scale;
        let (xs, ys) = self.bounds(r, pad);
        for y in ys {
            for x in xs.clone() {
                self.blend(x, y, color, opacity((vec2(x as f32, y as f32) + 0.5) / s));
            }
        }
    }
    pub fn rect(&mut self, r: Rect, radius: f32, color: u32) {
        let s = self.scale;
        self.shape(r, 1., color, |p| 0.5 - r.distance(p, radius) * s)
    }
    pub fn panel(&mut self, r: Rect, radius: f32) {
        self.shape(r, 14., 0x090a11, |p| {
            0.36 * (1. - r.distance(p - vec2(0., 4.), radius).max(0.) / 13.)
                .max(0.)
                .powi(2)
        });
        self.rect(r, radius, 0x40414c);
        self.rect(r.inset(1.), radius - 1., 0x18191f)
    }
    pub fn text(&mut self, txt: &str, x: f32, center: f32, size: f32, color: u32) {
        let s = self.scale;
        let font = crate::media::inter_font();
        let scaled = size * s;
        let f = font.as_scaled(scaled);
        let base = ((center * s) + (f.descent() + f.ascent()) / 2.).round() as i32;
        let mut cursor = x * s;
        let size_key = scaled.to_bits();
        GLYPHS.with_borrow_mut(|cache| {
            if cache.len() > 2048 {
                cache.clear();
            }
            for ch in txt.chars() {
                let id = f.glyph_id(ch);
                let floor = cursor.floor();
                let sub = ((cursor - floor) * 4.).round() as i32;
                let (cell_x, sub_q) = if sub >= 4 {
                    (floor as i32 + 1, 0u8)
                } else {
                    (floor as i32, sub as u8)
                };
                let entry = cache.entry((id.0, size_key, sub_q)).or_insert_with(|| {
                    let g = id.with_scale_and_position(f.scale(), point(sub_q as f32 * 0.25, 0.));
                    let outline = font.outline_glyph(g)?;
                    let b = outline.px_bounds();
                    let w = (b.max.x - b.min.x).ceil().max(0.) as usize;
                    let h = (b.max.y - b.min.y).ceil().max(0.) as usize;
                    let mut cov = vec![0u8; w * h];
                    outline.draw(|gx, gy, a| {
                        let (gx, gy) = (gx as usize, gy as usize);
                        if gx < w && gy < h {
                            cov[gy * w + gx] = (a.clamp(0., 1.) * 255.).round() as u8;
                        }
                    });
                    Some(CachedGlyph {
                        ox: b.min.x.floor() as i32,
                        oy: b.min.y.floor() as i32,
                        w,
                        cov,
                    })
                });
                if let Some(glyph) = entry {
                    for (i, &c) in glyph.cov.iter().enumerate() {
                        if c != 0 {
                            self.blend(
                                cell_x + glyph.ox + (i % glyph.w) as i32,
                                base + glyph.oy + (i / glyph.w) as i32,
                                color,
                                c as f32 / 255.,
                            );
                        }
                    }
                }
                cursor += f.h_advance(id);
            }
        });
    }
    pub fn path(&mut self, x: f32, y: f32, points: &[(f32, f32)], color: u32) {
        let s = self.scale;
        for seg in points.windows(2) {
            let a = vec2(x + seg[0].0, y + seg[0].1);
            let b = vec2(x + seg[1].0, y + seg[1].1);
            let d = b - a;
            let start = a.min(b);
            self.shape(
                Rect(start.x, start.y, d.x.abs(), d.y.abs()),
                2.,
                color,
                |p| {
                    let u = ((p - a).dot(d) / d.length_squared().max(0.001)).clamp(0., 1.);
                    0.5 + (0.78 - p.distance(a + d * u)) * s
                },
            )
        }
    }
    pub fn logo(&mut self, x: f32, y: f32) {
        // The three paths of the project's J mark, normalized to the control.
        let paths: &[&[(f32, f32)]] = &[
            &[(118., 48.), (223., 48.), (208., 78.), (103., 78.)],
            &[
                (115., 91.),
                (202., 91.),
                (163., 174.),
                (145., 195.),
                (121., 206.),
                (89., 206.),
                (66., 194.),
                (52., 174.),
                (50., 149.),
                (93., 149.),
                (97., 159.),
                (110., 163.),
                (123., 157.),
                (140., 123.),
                (100., 123.),
            ],
            &[(48., 91.), (99., 91.), (84., 123.), (33., 123.)],
        ];
        self.silhouette(x, y, paths, LIME);
    }
    // Paths use the same 256-unit artboard as the J mark.
    fn silhouette(&mut self, x: f32, y: f32, paths: &[&[(f32, f32)]], color: u32) {
        let s = self.scale;
        self.shape(Rect(x - 13., y - 12., 26., 24.), 1., color, |p| {
            let mut inside = 0;
            for dy in [-0.25, 0.25] {
                for dx in [-0.25, 0.25] {
                    let pt = (p - vec2(x, y) + vec2(dx, dy) / s) * 8. + 128.;
                    for path in paths {
                        let mut hit = false;
                        let mut a = path.last().unwrap();
                        for b in *path {
                            if (a.1 > pt.y) != (b.1 > pt.y)
                                && pt.x < (b.0 - a.0) * (pt.y - a.1) / (b.1 - a.1) + a.0
                            {
                                hit = !hit
                            }
                            a = b;
                        }
                        if hit {
                            inside += 1
                        }
                    }
                }
            }
            inside as f32 / 4.
        });
    }
    pub fn icon(&mut self, name: &str, x: f32, y: f32, color: u32) {
        let mut line = |p: &[(f32, f32)]| self.path(x - 10., y - 10., p, color);
        match name {
            "star" => line(&[
                (10., 1.),
                (12.8, 6.8),
                (19., 7.7),
                (14.5, 12.1),
                (15.6, 18.4),
                (10., 15.4),
                (4.4, 18.4),
                (5.5, 12.1),
                (1., 7.7),
                (7.2, 6.8),
                (10., 1.),
            ]),
            "external" => {
                line(&[(5., 15.), (15., 5.)]);
                line(&[(5., 5.), (15., 5.), (15., 15.)]);
            }
            "new" => {
                line(&[(3., 10.), (17., 10.)]);
                line(&[(10., 3.), (10., 17.)])
            }
            "folder" => {
                line(&[
                    (2., 16.),
                    (2., 4.),
                    (8., 4.),
                    (10., 6.),
                    (18., 6.),
                    (18., 16.),
                    (2., 16.),
                ]);
                line(&[(2., 9.), (18., 9.)])
            }
            "open" => {
                line(&[
                    (2., 15.),
                    (2., 4.),
                    (8., 4.),
                    (10., 6.),
                    (17., 6.),
                    (17., 8.),
                ]);
                line(&[(2., 16.), (5., 9.), (19., 9.), (16., 16.), (2., 16.)])
            }
            "demo" => {
                line(&[
                    (2., 6.),
                    (10., 2.),
                    (18., 6.),
                    (18., 14.),
                    (10., 18.),
                    (2., 14.),
                    (2., 6.),
                    (10., 10.),
                    (18., 6.),
                ]);
                line(&[(10., 10.), (10., 18.)])
            }
            "update" => {
                line(&[
                    (2., 8.),
                    (4., 5.),
                    (7., 3.),
                    (12., 3.),
                    (15., 5.),
                    (17., 8.),
                ]);
                line(&[(17., 3.), (17., 8.), (12., 8.)]);
                line(&[
                    (18., 12.),
                    (16., 15.),
                    (13., 17.),
                    (8., 17.),
                    (5., 15.),
                    (3., 12.),
                ]);
                line(&[(3., 17.), (3., 12.), (8., 12.)])
            }
            "hide" => {
                line(&[(2., 2.), (18., 18.)]);
                line(&[(4., 6.), (1., 10.), (4., 14.), (8., 16.), (12., 16.)]);
                line(&[(8., 4.), (12., 4.), (16., 6.), (19., 10.), (16., 14.)]);
                line(&[(7., 8.), (7., 11.), (9., 13.), (12., 13.)])
            }
            "bolt" => self.silhouette(
                x,
                y,
                &[&[
                    (209., 33.),
                    (143., 112.),
                    (191., 118.),
                    (46., 223.),
                    (112., 142.),
                    (65., 136.),
                ]],
                color,
            ),
            "connected" => {
                line(&[
                    (8., 6.5),
                    (11.3, 3.2),
                    (13., 2.1),
                    (15., 2.),
                    (16.8, 2.9),
                    (17.9, 4.7),
                    (17.9, 6.5),
                    (17., 8.2),
                    (13.5, 11.7),
                ]);
                line(&[
                    (12., 13.5),
                    (8.7, 16.8),
                    (7., 17.9),
                    (5., 18.),
                    (3.2, 17.1),
                    (2.1, 15.3),
                    (2.1, 13.5),
                    (3., 11.8),
                    (6.5, 8.3),
                ]);
                line(&[(6.6, 13.4), (13.4, 6.6)])
            }
            "link" => {
                line(&[
                    (7., 8.),
                    (4., 11.),
                    (3., 13.),
                    (3., 15.),
                    (5., 17.),
                    (7., 17.),
                    (9., 16.),
                    (12., 13.),
                ]);
                line(&[
                    (13., 12.),
                    (16., 9.),
                    (17., 7.),
                    (17., 5.),
                    (15., 3.),
                    (13., 3.),
                    (11., 4.),
                    (8., 7.),
                ]);
                line(&[(7., 13.), (13., 7.)])
            }
            "arrow" => {
                line(&[(3., 10.), (17., 10.)]);
                line(&[(11., 4.), (17., 10.), (11., 16.)])
            }
            "close" => {
                line(&[(5., 5.), (15., 15.)]);
                line(&[(5., 15.), (15., 5.)])
            }
            _ => line(&[(6., 8.), (10., 12.), (14., 8.)]),
        }
    }
}

//! A contact sheet is a separate deliverable. Original-resolution files
//! contain only the requested pass, without labels, UI marks or legends.
use super::*;
use ab_glyph::{Font, FontRef, ScaleFont, point};
use std::sync::LazyLock;

const PAPER: u32 = 0x202329;
const WHITE: u32 = 0xf0f2f5;
const SECONDARY: u32 = 0xb4bdc6;
const ACCENT: u32 = 0xb3ff50;
const MARGIN: usize = 20;
const HEADER: usize = 80;
const FOOTER: usize = 48;
static FONT: LazyLock<FontRef<'static>> = LazyLock::new(|| {
    FontRef::try_from_slice(include_bytes!("../../view/assets/Inter-Medium.otf"))
        .expect("bundled UI font")
});

pub(super) struct Sheet {
    width: usize,
    height: usize,
    pixels: Vec<u32>,
    cell: (usize, usize),
    columns: usize,
    count: usize,
    pub frames: Vec<usize>,
}

impl Sheet {
    pub fn new(lock: &Lock, indices: &[usize], passes: usize, diagnostics: bool) -> Self {
        let step = (24 / passes).max(1).min(indices.len());
        let frames = (0..step)
            .map(|k| indices[k * (indices.len() - 1) / (step - 1).max(1)])
            .collect::<Vec<_>>();
        let count = frames.len() * passes;
        let columns = match count {
            _ if matches!(passes, 3 | 6 | 9 | 12) && frames.len() > 1 => 3,
            1..=3 => count,
            4 => 2,
            5..=9 => 3,
            _ => 4,
        };
        let (w, h) = lock.size();
        let cw = match columns {
            1 => 680,
            2 => 480,
            3 => 400,
            _ => 320,
        };
        let ch = (cw * h / w).clamp(cw / 2, cw * 5 / 4);
        let width = columns * (cw + MARGIN) + MARGIN;
        let height = HEADER + count.div_ceil(columns) * (ch + 60) + FOOTER;
        let mut sheet = Self {
            width,
            height,
            pixels: vec![PAPER; width * height],
            cell: (cw, ch),
            columns,
            count: 0,
            frames,
        };
        sheet.label(
            (MARGIN, 25),
            width - MARGIN * 2,
            24.,
            WHITE,
            &format!("{}    /    {}", lock.name, lock.kind),
        );
        sheet.label(
            (MARGIN, 54),
            width - MARGIN * 2,
            16.,
            SECONDARY,
            &format!(
                "{}    ·    {} × {}    ·    {}    ·    {:+.2} EV    ·    {}",
                lock.camera_name,
                w,
                h,
                lock.look_name,
                lock.look.ev,
                lock.look.transform.name()
            ),
        );
        sheet.pixels[width * (HEADER - 8) + MARGIN..width * (HEADER - 8) + MARGIN + 44]
            .fill(ACCENT);
        if diagnostics {
            for (index, color) in [0x1f4c84, 0x319daa, 0xefc953, 0xe96637, 0xa3173a]
                .into_iter()
                .enumerate()
            {
                let x = MARGIN + index * 19;
                for y in height - 30..height - 20 {
                    sheet.pixels[y * width + x..y * width + x + 19].fill(color);
                }
            }
            sheet.label(
                (MARGIN + 109, height - 25),
                width - MARGIN * 2 - 110,
                15.,
                SECONDARY,
                "Low to high severity     ·     Purple indicates an unresolved measurement",
            );
        } else {
            sheet.label((MARGIN,height-25),width-MARGIN*2,15.,SECONDARY,
                &format!("{} of {} frames shown    ·    {} samples per traced pixel    ·    {} time samples",
                    step,indices.len(),lock.samples,lock.temporal));
        }
        sheet
    }

    fn label(&mut self, (x, y): (usize, usize), width: usize, size: f32, color: u32, text: &str) {
        let f = FONT.as_scaled(size);
        let mut cursor = x as f32;
        let baseline = (y as f32 + (f.descent() + f.ascent()) * 0.5).round();
        let fg = Vec3::from([
            ((color >> 16) & 255) as f32,
            ((color >> 8) & 255) as f32,
            (color & 255) as f32,
        ]);
        for ch in text.chars() {
            let glyph = f.glyph_id(ch);
            if cursor + f.h_advance(glyph) > (x + width) as f32 {
                break;
            }
            let g = glyph.with_scale_and_position(f.scale(), point(cursor, baseline));
            if let Some(shape) = FONT.outline_glyph(g) {
                let bounds = shape.px_bounds();
                shape.draw(|i, j, a| {
                    let u = (bounds.min.x as i32 + i as i32) as usize;
                    let v = (bounds.min.y as i32 + j as i32) as usize;
                    if u >= self.width || v >= self.height {
                        return;
                    }
                    let px = &mut self.pixels[v * self.width + u];
                    let bg = vec3(
                        ((*px >> 16) & 255) as f32,
                        ((*px >> 8) & 255) as f32,
                        (*px & 255) as f32,
                    );
                    let [r, g, b] = bg.lerp(fg, a).to_array().map(|c| c.round() as u8);
                    *px = u32::from_be_bytes([0, r, g, b]);
                });
            }
            cursor += f.h_advance(glyph);
        }
    }

    pub fn add(&mut self, lock: &Lock, index: usize, pass: &str, pixels: &[u32], stats: &Value) {
        if !self.frames.contains(&index) {
            return;
        }
        let (cw, ch) = self.cell;
        let col = self.count % self.columns;
        let row = self.count / self.columns;
        let x = MARGIN + col * (cw + MARGIN);
        let y = HEADER + row * (ch + 60);
        self.count += 1;
        let (w, h) = lock.size();
        let scale = (cw as f32 / w as f32).min(ch as f32 / h as f32);
        let sw = ((w as f32 * scale).round() as usize).clamp(1, cw);
        let sh = ((h as f32 * scale).round() as usize).clamp(1, ch);
        let x0 = x + (cw - sw) / 2;
        let y0 = y + (ch - sh) / 2;
        for j in y..y + ch {
            self.pixels[j * self.width + x..j * self.width + x + cw].fill(0x15181d);
        }
        for dy in 0..sh {
            let sy = dy * h / sh;
            let ey = ((dy + 1) * h / sh).max(sy + 1);
            for dx in 0..sw {
                let sx = dx * w / sw;
                let ex = ((dx + 1) * w / sw).max(sx + 1);
                let mut rgb = [0usize; 3];
                for py in sy..ey {
                    for &c in &pixels[py * w + sx..py * w + ex] {
                        // Raw IDs are small integers and would look black.
                        // Keep them lossless in the PNG and false-color only
                        // the contact sheet for visual identification.
                        let c = if pass == "ids" && c != 0 {
                            (c.wrapping_mul(0x9e3779b9) >> 8) | 0x202020
                        } else {
                            c
                        };
                        rgb[0] += ((c >> 16) & 255) as usize;
                        rgb[1] += ((c >> 8) & 255) as usize;
                        rgb[2] += (c & 255) as usize;
                    }
                }
                let n = (ex - sx) * (ey - sy);
                let [r, g, b] = rgb.map(|v| ((v + n / 2) / n) as u8);
                self.pixels[(y0 + dy) * self.width + x0 + dx] = u32::from_be_bytes([0, r, g, b]);
            }
        }
        self.label((x, y + ch + 17), cw - 105, 18., WHITE, pass);
        self.label(
            (x + cw - 100, y + ch + 17),
            100,
            15.,
            SECONDARY,
            &format!("#{:03}   {:.3} s", index, lock.instant(index).0),
        );
        let message = if pass == "ids" {
            "Preview colors    ·    Original PNG stores exact IDs".into()
        } else if let Some(v) = stats["clipped_pixels"].as_u64() {
            format!(
                "{v} clipped    ·    {} possible gaps",
                stats["broken_highlight_candidates"]
            )
        } else if let Some(v) = stats["flagged_pixels"].as_u64() {
            let unit = stats["unit"].as_str().unwrap_or("").replace('_', " ");
            if let Some(xy) = stats["probe_pixel"].as_array() {
                format!("{v} flagged   ·   Probe {},{}   ·   {unit}", xy[0], xy[1])
            } else {
                format!("No flagged pixels    ·    {unit}")
            }
        } else if let Some(note) = stats["note"].as_str() {
            note.replace('_', " ")
        } else {
            String::new()
        };
        self.label((x, y + ch + 38), cw, 14., SECONDARY, &message);
    }
    pub fn png(self) -> Res<Vec<u8>> {
        view::png(self.pixels, (self.width, self.height))
    }
}

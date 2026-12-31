//! Shared internal media helpers: single embedded font, PNG I/O, sRGB/color math, and Base64.
use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use glam::Vec3;
use std::sync::LazyLock;

type Res<T> = Result<T, String>;

const INTER_BYTES: &[u8] = include_bytes!("view/assets/Inter-Medium.otf");
static INTER_FONT: LazyLock<FontRef<'static>> =
    LazyLock::new(|| FontRef::try_from_slice(INTER_BYTES).expect("embedded Inter font"));

pub fn inter_font() -> &'static FontRef<'static> {
    &INTER_FONT
}

fn draw_text_with(
    (w, h): (usize, usize),
    (x, y): (f32, f32),
    size: f32,
    text: &str,
    mut plot: impl FnMut(usize, f32),
) {
    let font = inter_font();
    let scale = PxScale::from(size);
    let scaled = font.as_scaled(scale);
    let mut pen = x;
    let mut prev = None;
    for ch in text.chars() {
        let id = font.glyph_id(ch);
        if let Some(p) = prev {
            pen += scaled.kern(p, id);
        }
        prev = Some(id);
        let glyph = id.with_scale_and_position(scale, ab_glyph::point(pen, y));
        if let Some(outlined) = font.outline_glyph(glyph) {
            let bb = outlined.px_bounds();
            let ox = bb.min.x.floor() as i32;
            let oy = bb.min.y.floor() as i32;
            outlined.draw(|gx, gy, cov| {
                let a = cov.clamp(0., 1.);
                if a <= 0. {
                    return;
                }
                let px = ox + gx as i32;
                let py = oy + gy as i32;
                if px >= 0 && py >= 0 && (px as usize) < w && (py as usize) < h {
                    plot(py as usize * w + px as usize, a);
                }
            });
        }
        pen += scaled.h_advance(id);
    }
}

/// Draw UTF-8 text into a packed `0x00RRGGBB` framebuffer (top-left baseline origin).
pub fn draw_text_u32(
    pixels: &mut [u32],
    dims: (usize, usize),
    pos: (f32, f32),
    size: f32,
    color: u32,
    text: &str,
) {
    let fg = unpack_rgb(color);
    draw_text_with(dims, pos, size, text, |i, a| {
        let bg = unpack_rgb(pixels[i]);
        let blend =
            |b: u8, f: u8| (b as f32 * (1. - a) + f as f32 * a).round().clamp(0., 255.) as u8;
        pixels[i] = pack_rgb(
            blend(bg[0], fg[0]),
            blend(bg[1], fg[1]),
            blend(bg[2], fg[2]),
        );
    });
}

/// Draw UTF-8 text into an interleaved RGB24 buffer (`3 * w * h`).
pub fn draw_text_rgb(
    pixels: &mut [u8],
    dims: (usize, usize),
    pos: (f32, f32),
    size: f32,
    fg: [u8; 3],
    text: &str,
) {
    draw_text_with(dims, pos, size, text, |idx, a| {
        let i = idx * 3;
        for c in 0..3 {
            pixels[i + c] = (pixels[i + c] as f32 * (1. - a) + fg[c] as f32 * a)
                .round()
                .clamp(0., 255.) as u8;
        }
    });
}

pub fn encode_png(w: u32, h: u32, color: png::ColorType, data: &[u8], fast: bool) -> Res<Vec<u8>> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, w, h);
    enc.set_color(color);
    enc.set_depth(png::BitDepth::Eight);
    if fast {
        enc.set_compression(png::Compression::Fast);
    }
    let mut writer = enc.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(data).map_err(|e| e.to_string())?;
    drop(writer);
    Ok(out)
}

pub fn encode_rgb_png(w: u32, h: u32, rgb: &[u8], fast: bool) -> Res<Vec<u8>> {
    encode_png(w, h, png::ColorType::Rgb, rgb, fast)
}

pub fn encode_rgba_png(w: u32, h: u32, rgba: &[u8], fast: bool) -> Res<Vec<u8>> {
    encode_png(w, h, png::ColorType::Rgba, rgba, fast)
}

pub fn encode_gray_png(w: u32, h: u32, gray: &[u8], fast: bool) -> Res<Vec<u8>> {
    encode_png(w, h, png::ColorType::Grayscale, gray, fast)
}

pub fn encode_u32_png(w: u32, h: u32, pixels: &[u32], fast: bool) -> Res<Vec<u8>> {
    let mut rgb = Vec::with_capacity(pixels.len() * 3);
    for &p in pixels {
        rgb.extend_from_slice(&unpack_rgb(p));
    }
    encode_rgb_png(w, h, &rgb, fast)
}

pub fn decode_png(
    bytes: &[u8],
    max_side: u32,
    max_pixels: u64,
) -> Res<(u32, u32, png::ColorType, Vec<u8>)> {
    let mut dec = png::Decoder::new(bytes);
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().map_err(|e| e.to_string())?;
    let info = reader.info();
    if info.frame_control().is_some() {
        return Err("animated PNG not supported".into());
    }
    let (w, h) = (info.width, info.height);
    if w == 0 || h == 0 || w > max_side || h > max_side || w as u64 * h as u64 > max_pixels {
        return Err("PNG dimensions out of range".into());
    }
    let (color, depth) = reader.output_color_type();
    if depth != png::BitDepth::Eight {
        return Err("unsupported PNG bit depth".into());
    }
    let mut buf = vec![0; reader.output_buffer_size()];
    let out = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
    buf.truncate(out.buffer_size());
    Ok((w, h, color, buf))
}

/// A written picture, made small enough to look at in a reply.
pub fn glance(path: &std::path::Path, side: u32) -> Option<Vec<u8>> {
    let bytes = std::fs::read(path).ok()?;
    let (w, h, color, data) = decode_png(&bytes, 16384, 1 << 28).ok()?;
    let step = w.max(h).div_ceil(side);
    if step <= 1 {
        return Some(bytes);
    }
    let n = color.samples();
    let (small, tall) = (w / step, h / step);
    let mut out = Vec::with_capacity((small * tall) as usize * n);
    for y in 0..tall {
        for x in 0..small {
            for c in 0..n {
                let mut sum = 0u32;
                for v in y * step..(y + 1) * step {
                    for u in x * step..(x + 1) * step {
                        sum += u32::from(data[(v * w + u) as usize * n + c]);
                    }
                }
                out.push((sum / (step * step)) as u8);
            }
        }
    }
    encode_png(small, tall, color, &out, true).ok()
}

static SRGB_LUT: LazyLock<[f32; 256]> = LazyLock::new(|| {
    std::array::from_fn(|i| {
        let x = i as f32 / 255.;
        if x <= 0.04045 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    })
});

#[inline]
pub fn srgb_to_linear_u8(c: u8) -> f32 {
    SRGB_LUT[c as usize]
}

#[inline]
pub fn linear_to_srgb_u8(c: f32) -> u8 {
    // The first value of every code, and the code each 4096th starts with. A
    // power for every texel would take longer than most of the painting.
    static STEPS: std::sync::LazyLock<([f32; 257], [u8; 4097])> = std::sync::LazyLock::new(|| {
        let mut first = [f32::INFINITY; 257];
        first[0] = 0.;
        for (code, x) in first.iter_mut().enumerate().take(256).skip(1) {
            let (mut lo, mut hi) = (0u32, 1f32.to_bits());
            while hi - lo > 1 {
                let mid = lo.midpoint(hi);
                if usize::from(srgb_code(f32::from_bits(mid))) >= code {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            *x = f32::from_bits(hi);
        }
        (first, std::array::from_fn(|i| srgb_code(i as f32 / 4096.)))
    });
    let x = c.clamp(0., 1.);
    let (first, near) = &*STEPS;
    let mut code = near[(x * 4096.) as usize];
    while x >= first[usize::from(code) + 1] {
        code += 1;
    }
    code
}
fn srgb_code(x: f32) -> u8 {
    let s = if x <= 0.0031308 {
        x * 12.92
    } else {
        1.055 * x.powf(1. / 2.4) - 0.055
    };
    (s * 255.).round().clamp(0., 255.) as u8
}

#[inline]
pub fn luma(c: Vec3) -> f32 {
    c.dot(Vec3::new(0.2126, 0.7152, 0.0722))
}

#[inline]
pub fn pack_rgb(r: u8, g: u8, b: u8) -> u32 {
    ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

#[inline]
pub fn unpack_rgb(p: u32) -> [u8; 3] {
    [
        ((p >> 16) & 255) as u8,
        ((p >> 8) & 255) as u8,
        (p & 255) as u8,
    ]
}

const B64_ENC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let a = chunk[0] as u32;
        let b = chunk.get(1).copied().unwrap_or(0) as u32;
        let c = chunk.get(2).copied().unwrap_or(0) as u32;
        let n = (a << 16) | (b << 8) | c;
        out.push(B64_ENC[((n >> 18) & 63) as usize] as char);
        out.push(B64_ENC[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            B64_ENC[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            B64_ENC[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

pub fn base64_decode(text: &str) -> Res<Vec<u8>> {
    let raw: Vec<u8> = text.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if !raw.len().is_multiple_of(4) {
        return Err("invalid base64 length".into());
    }
    let val = |b: u8| -> Res<u32> {
        match b {
            b'A'..=b'Z' => Ok((b - b'A') as u32),
            b'a'..=b'z' => Ok((b - b'a' + 26) as u32),
            b'0'..=b'9' => Ok((b - b'0' + 52) as u32),
            b'+' => Ok(62),
            b'/' => Ok(63),
            _ => Err("invalid base64 byte".into()),
        }
    };
    let mut out = Vec::with_capacity(raw.len() / 4 * 3);
    let (chunks, _) = raw.as_chunks::<4>();
    for (i, chunk) in chunks.iter().enumerate() {
        let last = i + 1 == raw.len() / 4;
        let pad = chunk.iter().rev().take_while(|&&b| b == b'=').count();
        if pad > 2 || (pad > 0 && !last) {
            return Err("invalid base64 padding".into());
        }
        let a = val(chunk[0])?;
        let b = val(chunk[1])?;
        let c = if pad >= 2 { 0 } else { val(chunk[2])? };
        let d = if pad >= 1 { 0 } else { val(chunk[3])? };
        let n = (a << 18) | (b << 12) | (c << 6) | d;
        out.push(((n >> 16) & 255) as u8);
        if pad < 2 {
            out.push(((n >> 8) & 255) as u8);
        }
        if pad == 0 {
            out.push((n & 255) as u8);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_picture_is_made_small_for_a_reply() {
        let dir = std::env::temp_dir().join(format!("joltcad-glance-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.png");
        let data: Vec<u8> = (0..64 * 40 * 3).map(|i| (i % 3 * 80) as u8).collect();
        std::fs::write(
            &file,
            encode_png(64, 40, png::ColorType::Rgb, &data, true).unwrap(),
        )
        .unwrap();
        let size = |side| {
            let small = glance(&file, side).unwrap();
            let (w, h, _, data) = decode_png(&small, 16384, 1 << 20).unwrap();
            assert_eq!(data[..3], [0, 80, 160]);
            (w, h)
        };
        assert_eq!((size(64), size(20)), ((64, 40), (16, 10)));
        assert!(glance(&dir.join("none.png"), 20).is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn stepped_srgb_codes_match_the_curve() {
        for i in 0..=1 << 20 {
            let x = i as f32 / (1 << 20) as f32;
            assert_eq!(linear_to_srgb_u8(x), srgb_code(x), "{x}");
        }
        // Dark codes are close together, so walk every float around them.
        for bits in (0..0.01f32.to_bits()).step_by(97) {
            let x = f32::from_bits(bits);
            assert_eq!(linear_to_srgb_u8(x), srgb_code(x), "{x}");
        }
        assert_eq!([-1., 2., f32::NAN].map(linear_to_srgb_u8), [0, 255, 0]);
    }
}

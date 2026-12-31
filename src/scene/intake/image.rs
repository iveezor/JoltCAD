//! PNG and JPEG pictures inside an imported model, brought to a game size.
use super::Res;
use crate::Texture;

const MAX_SIDE: usize = 8192;

pub(crate) struct Picture {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<u8>,
    /// Empty for pictures without it.
    pub alpha: Vec<u8>,
}

/// A picture next to the document, seen but never stored.
pub(crate) fn open(dir: &std::path::Path, name: &str) -> Res<Picture> {
    let plain = |c: u8| c.is_ascii_alphanumeric() || b"._-".contains(&c);
    if name.is_empty() || name.starts_with('.') || name.len() > 128 || !name.bytes().all(plain) {
        return Err("expected the name of a PNG or JPEG next to the document".into());
    }
    let path = dir.join(name);
    let meta = path
        .symlink_metadata()
        .map_err(|e| format!("{name}: {e}"))?;
    if !meta.is_file() || meta.len() > 64 << 20 {
        return Err(format!("{name} must be a regular picture up to 64 MiB"));
    }
    decode(&std::fs::read(path).map_err(|e| format!("{name}: {e}"))?)
}

pub(crate) fn decode(bytes: &[u8]) -> Res<Picture> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        png(bytes)
    } else if bytes.starts_with(&[0xff, 0xd8]) {
        jpeg(bytes)
    } else if bytes.len() > 12 && &bytes[8..12] == b"WEBP" {
        Err("WebP pictures are not read, export with PNG or JPEG textures".into())
    } else {
        Err("unknown picture format in model, use PNG or JPEG".into())
    }
}

fn split(width: usize, height: usize, channels: usize, data: &[u8]) -> Res<Picture> {
    let n = width * height;
    if data.len() < n * channels || !(1..=4).contains(&channels) {
        return Err("short picture data in model".into());
    }
    let mut rgb = Vec::with_capacity(n * 3);
    let mut alpha = Vec::new();
    for px in data.chunks_exact(channels).take(n) {
        match channels {
            1 | 2 => rgb.extend([px[0]; 3]),
            _ => rgb.extend(&px[..3]),
        }
        if matches!(channels, 2 | 4) {
            alpha.push(px[channels - 1]);
        }
    }
    Ok(Picture {
        width,
        height,
        rgb,
        alpha,
    })
}

fn limits(w: usize, h: usize) -> Res<()> {
    if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE {
        return Err(format!("picture {w}x{h} in model, expected 1..{MAX_SIDE}"));
    }
    Ok(())
}

fn png(bytes: &[u8]) -> Res<Picture> {
    let mut d = png::Decoder::new(std::io::Cursor::new(bytes));
    d.set_ignore_text_chunk(true);
    d.set_ignore_iccp_chunk(true);
    d.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut r = d.read_info().map_err(|e| format!("model PNG: {e}"))?;
    limits(r.info().width as usize, r.info().height as usize)?;
    let mut data = vec![0; r.output_buffer_size()];
    let f = r
        .next_frame(&mut data)
        .map_err(|e| format!("model PNG: {e}"))?;
    split(
        f.width as usize,
        f.height as usize,
        f.color_type.samples(),
        &data,
    )
}

fn jpeg(bytes: &[u8]) -> Res<Picture> {
    use zune_jpeg::{JpegDecoder, zune_core};
    let options = zune_core::options::DecoderOptions::default()
        .set_max_width(MAX_SIDE)
        .set_max_height(MAX_SIDE)
        .jpeg_set_out_colorspace(zune_core::colorspace::ColorSpace::RGB);
    let mut d = JpegDecoder::new_with_options(zune_core::bytestream::ZCursor::new(bytes), options);
    let data = d.decode().map_err(|e| format!("model JPEG: {e:?}"))?;
    let (w, h) = d.dimensions().ok_or("model JPEG without a size")?;
    limits(w, h)?;
    split(w, h, 3, &data)
}

/// Average whole source areas, so fine texture gets softer instead of noisy.
/// Color is averaged in linear light.
pub(super) fn fit(p: &Picture, side: usize, color: bool) -> Texture {
    let scale = (side as f32 / p.width.max(p.height) as f32).min(1.);
    let (w, h) = (
        ((p.width as f32 * scale).round() as usize).max(1),
        ((p.height as f32 * scale).round() as usize).max(1),
    );
    if (w, h) == (p.width, p.height) {
        return Texture {
            width: w as u32,
            height: h as u32,
            rgb: p.rgb.clone(),
        };
    }
    use rayon::prelude::*;
    let mut rgb = vec![0; w * h * 3];
    rgb.par_chunks_mut(w * 3).enumerate().for_each(|(y, row)| {
        let (y0, y1) = (y * p.height / h, ((y + 1) * p.height).div_ceil(h));
        for x in 0..w {
            let (x0, x1) = (x * p.width / w, ((x + 1) * p.width).div_ceil(w));
            let mut sum = [0f32; 3];
            for v in y0..y1 {
                for u in x0..x1 {
                    let i = (v * p.width + u) * 3;
                    for c in 0..3 {
                        sum[c] += if color {
                            crate::media::srgb_to_linear_u8(p.rgb[i + c])
                        } else {
                            p.rgb[i + c] as f32
                        };
                    }
                }
            }
            let n = ((y1 - y0) * (x1 - x0)) as f32;
            for c in 0..3 {
                row[x * 3 + c] = if color {
                    crate::media::linear_to_srgb_u8(sum[c] / n)
                } else {
                    (sum[c] / n).round() as u8
                };
            }
        }
    });
    Texture {
        width: w as u32,
        height: h as u32,
        rgb,
    }
}

/// One data channel times its factor, at the same size as `t`.
pub(super) fn channel(t: &Texture, c: usize, factor: f32) -> Texture {
    Texture {
        width: t.width,
        height: t.height,
        rgb: t
            .rgb
            .as_chunks::<3>()
            .0
            .iter()
            .map(|p| (p[c] as f32 * factor).round().clamp(0., 255.) as u8)
            .collect(),
    }
}

/// The holes of a picture, none if it has no real ones. A picture of its own
/// may say them in gray.
pub(super) fn cutout(p: &Picture, side: usize, own: bool) -> Option<Texture> {
    let rgb: Vec<u8> = if p.alpha.is_empty() {
        if !own {
            return None;
        }
        p.rgb.clone()
    } else {
        p.alpha.iter().flat_map(|&a| [a; 3]).collect()
    };
    if rgb.iter().all(|&a| a > 247) {
        return None;
    }
    let whole = Picture {
        width: p.width,
        height: p.height,
        rgb,
        alpha: vec![],
    };
    let mut t = fit(&whole, side, false);
    t.compact_red();
    Some(t)
}

//! Recover the exact capture pose from a Studio frame. Always keep the
//! captured and software images separate. Never grade or resample a reference.
use joltcad::{effects::Mode, session::Session, view};
use minifb::{Key, KeyRepeat, MouseMode, ScaleMode, Window, WindowOptions};
use serde_json::json;
use std::{
    fs::File,
    io::{Cursor, Read},
    path::Path,
};

struct Picture {
    size: (u32, u32),
    pose: Option<[f32; 3]>,
    rgb: Vec<u8>,
}

fn decode(input: impl Read) -> Result<Picture, String> {
    let mut reader = png::Decoder::new(input)
        .read_info()
        .map_err(|e| e.to_string())?;
    let info = reader.info();
    let (w, h) = (info.width, info.height);
    if w == 0
        || h == 0
        || w > 4096
        || h > 4096
        || w * h > 8_388_608
        || info.bit_depth != png::BitDepth::Eight
        || info.color_type != png::ColorType::Rgb
        || info.animation_control.is_some()
    {
        return Err("expected a still 8-bit RGB Studio frame up to 8 MP and 4096 per side".into());
    }
    let pose = info
        .uncompressed_latin1_text
        .iter()
        .find(|t| t.keyword == "JoltCAD")
        .map(|t| serde_json::from_str(&t.text).map_err(|_| "invalid Studio camera data"))
        .transpose()?;
    let mut rgb = vec![0; reader.output_buffer_size()];
    reader.next_frame(&mut rgb).map_err(|e| e.to_string())?;
    Ok(Picture {
        size: (w, h),
        pose,
        rgb,
    })
}

fn pixels(rgb: &[u8]) -> Vec<u32> {
    rgb.as_chunks::<3>()
        .0
        .iter()
        .map(|v| u32::from_be_bytes([0, v[0], v[1], v[2]]))
        .collect()
}

pub fn run(scene: &Path, reference: &Path, check: bool) -> Result<(), String> {
    if !scene.is_file() || !reference.is_file() {
        return Err("proof requires a scene and an existing native Studio PNG".into());
    }
    let source = Session::open(scene)?;
    if source.scene().effects.mode != Mode::Studio {
        return Err("save lighting studio before comparing with Studio".into());
    }
    let file = File::open(reference).map_err(|e| e.to_string())?;
    let captured = decode(std::io::BufReader::new(file.take(40 * 1024 * 1024)))?;
    let [az, el, time] = captured
        .pose
        .ok_or("missing camera data. Use studio_agent.py --native to get a new frame")?;
    let (w, h) = captured.size;
    let local = decode(Cursor::new(view::render_scene(
        source.scene(),
        time,
        w,
        h,
        az,
        el,
    )?))?;
    let error: u64 = captured
        .rgb
        .iter()
        .zip(&local.rgb)
        .map(|(a, b)| u64::from(a.abs_diff(*b)))
        .sum();
    println!(
        "{}",
        json!({"pixels":[w,h],"view":[az,el,time],"meanAbsoluteRgbError":error as f64/captured.rgb.len() as f64})
    );
    if check {
        return Ok(());
    }
    compare(
        pixels(&captured.rgb),
        pixels(&local.rgb),
        w as usize,
        h as usize,
    )
}

fn compare(native: Vec<u32>, local: Vec<u32>, w: usize, h: usize) -> Result<(), String> {
    let mut window = Window::new(
        "JoltCAD | Roblox Studio",
        w,
        h,
        WindowOptions {
            resize: true,
            scale_mode: ScaleMode::AspectRatioStretch,
            ..WindowOptions::default()
        },
    )
    .map_err(|e| {
        format!("Could not open comparison window ({e}). Use --check for headless comparison.")
    })?;
    view::identify(&mut window);
    window.set_target_fps(30);
    let mut wipe = native.clone();
    let mut mode = Key::Key1;
    let mut edge = w / 2;
    while window.is_open() && !window.is_key_down(Key::Escape) {
        for (key, title) in [
            (Key::Key1, "JoltCAD | Roblox Studio"),
            (Key::Key2, "JoltCAD | Local"),
            (Key::Key3, "JoltCAD | Roblox Studio / Local"),
        ] {
            if window.is_key_pressed(key, KeyRepeat::No) {
                mode = key;
                window.set_title(title);
            }
        }
        let frame = match mode {
            Key::Key2 => &local,
            Key::Key3 => {
                if let Some((x, _)) = window.get_unscaled_mouse_pos(MouseMode::Clamp) {
                    let (ww, hh) = window.get_size();
                    let scale = (ww as f32 / w as f32).min(hh as f32 / h as f32);
                    if scale > 0. {
                        let dx = (x - ww as f32 * 0.5) / scale;
                        edge = ((dx + w as f32 * 0.5).round() as usize).min(w);
                    }
                }
                for (i, row) in wipe.chunks_exact_mut(w).enumerate() {
                    row[..edge].copy_from_slice(&native[i * w..i * w + edge]);
                    row[edge..].copy_from_slice(&local[i * w + edge..(i + 1) * w]);
                }
                &wipe
            }
            _ => &native,
        };
        window
            .update_with_buffer(frame, w, h)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn capture_pixels_and_camera_survive_decoding() {
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, 2, 1);
        encoder.set_color(png::ColorType::Rgb);
        encoder
            .add_text_chunk("JoltCAD".into(), "[20,16,0.5]".into())
            .unwrap();
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&[6, 73, 255, 229, 12, 0])
            .unwrap();
        let got = decode(&bytes[..]).unwrap();
        assert_eq!(got.pose, Some([20., 16., 0.5]));
        assert_eq!(pixels(&got.rgb), [0x0649ff, 0xe50c00]);
        assert!(decode(&bytes[..40]).is_err());
    }
}

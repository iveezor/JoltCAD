//! Stable Z-up, horizontal film gate. No orbit fitting or implicit crop.
use super::*;
use crate::scene::vec3;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Saved {
    eye: Vec3,
    target: Vec3,
    lens: f32,
    sensor: f32,
    width: u32,
    height: u32,
    pub(super) ev: f32,
}
impl Saved {
    pub(super) fn size(self) -> (usize, usize) {
        (self.width as usize, self.height as usize)
    }
    pub(crate) fn parse(args: &[&str]) -> Result<Self, String> {
        let [ex, ey, ez, tx, ty, tz, l, s, w, h, rest @ ..] = args else {
            return Err(
                "camera ID eyeX eyeY eyeZ targetX targetY targetZ lens sensor width height [EV]"
                    .into(),
            );
        };
        let eye = vec3(&[ex, ey, ez])?;
        let target = vec3(&[tx, ty, tz])?;
        let lens = l.parse().map_err(|_| "lens in mm")?;
        let sensor = s.parse().map_err(|_| "horizontal sensor in mm")?;
        let width = w.parse().map_err(|_| "width")?;
        let height = h.parse().map_err(|_| "height")?;
        let ev = rest.first().unwrap_or(&"0").parse().map_err(|_| "EV")?;
        if rest.len() > 1
            || !(-12.0..=12.).contains(&ev)
            || !(1.0..=1000.).contains(&lens)
            || !(1.0..=200.).contains(&sensor)
            || !(1..=4096).contains(&width)
            || !(1..=4096).contains(&height)
            || width * height > MAX_AREA as u32
            || (eye - target).length() < 0.001
        {
            return Err("camera needs distinct eye/target, 1..1000 mm lens, 1..200 mm sensor, 1..4096 pixels per side up to 8 MP, EV ±12".into());
        }
        Ok(Self {
            eye,
            target,
            lens,
            sensor,
            width,
            height,
            ev,
        })
    }
    pub(super) fn same_framing(self, other: Self) -> bool {
        self.eye == other.eye
            && self.target == other.target
            && self.lens == other.lens
            && self.sensor == other.sensor
            && self.width == other.width
            && self.height == other.height
    }
    pub(crate) fn json(self) -> String {
        serde_json::json!({"eye":self.eye.to_array(),"target":self.target.to_array(),"lens":self.lens,"sensor":self.sensor,"width":self.width,"height":self.height,"ev":self.ev}).to_string()
    }
    pub(super) fn frame(self, w: usize, h: usize) -> Frame {
        let distance = self.eye.distance(self.target);
        let eye = (self.eye - self.target) / distance;
        let right = Vec3::Z.cross(eye).normalize_or(Vec3::X);
        let extent = distance * self.sensor / self.lens;
        Frame {
            eye,
            right,
            up: eye.cross(right),
            center: self.target,
            origin: vec2(w as f32, h as f32) * 0.5 - 0.5,
            scale: w as f32 / extent,
            inv_distance: distance.recip(),
            extent,
            near: 0.,
            floor: 0.,
        }
    }
    fn pixels(self, scene: &Scene, w: usize, h: usize) -> Result<Vec<u32>, String> {
        let items = scene.display(0.)?;
        let timed = scene.fx_frame(0., None)?;
        let camera = Camera {
            saved: Some(self),
            ..Camera::default()
        };
        Ok(frame(
            &items,
            (w, h),
            camera,
            None,
            &[],
            Some(timed.as_ref()),
            scene.effects.mode,
        )
        .flatten(0.))
    }
}

pub fn render_saved(scene: &Scene, name: &str) -> Result<Vec<u8>, String> {
    let c = scene.cameras.get(name).ok_or("unknown saved camera")?;
    encode_png(
        c.pixels(scene, c.width as usize, c.height as usize)?,
        c.width,
        c.height,
    )
}

/// Full rerender avoids invalidating only a crop when shadows move outside it.
pub(crate) fn comparison(
    old: &Scene,
    new: &Scene,
    name: &str,
    reference: Option<&Texture>,
    cache: &mut Option<(String, Vec<u32>)>,
) -> Result<(Vec<u8>, String), String> {
    let start = Instant::now();
    let c = new.cameras.get(name).ok_or("unknown saved camera")?;
    let factor = 512. / c.width.max(c.height).max(512) as f32;
    let (w, h) = (
        ((c.width as f32 * factor).round() as usize).max(1),
        ((c.height as f32 * factor).round() as usize).max(1),
    );
    let key = c.json();
    let cached = reference.is_none() && cache.as_ref().is_some_and(|(id, _)| id == &key);
    let before = if let Some(t) = reference {
        if u64::from(t.width) * u64::from(c.height) != u64::from(t.height) * u64::from(c.width) {
            return Err("reference PNG aspect must match saved view".into());
        }
        let gray = t.is_grayscale();
        (0..w * h)
            .map(|i| {
                let idx = (i / w * t.height as usize / h) * t.width as usize
                    + i % w * t.width as usize / w;
                if gray {
                    let v = t.rgb[idx];
                    crate::media::pack_rgb(v, v, v)
                } else {
                    let k = idx * 3;
                    crate::media::pack_rgb(t.rgb[k], t.rgb[k + 1], t.rgb[k + 2])
                }
            })
            .collect()
    } else {
        if !cached {
            *cache = Some((key, c.pixels(old, w, h)?));
        }
        cache.as_ref().unwrap().1.clone()
    };
    let after = c.pixels(new, w, h)?;
    let mut pixels = vec![0; 3 * w * h];
    let mut changed = 0;
    let mut total = 0u64;
    for (i, (&a, &b)) in before.iter().zip(&after).enumerate() {
        let j = (i / w) * 3 * w + i % w;
        pixels[j] = a;
        pixels[j + w] = b;
        let mut max = 0;
        for shift in [0, 8, 16] {
            let d = ((a >> shift) & 255).abs_diff((b >> shift) & 255);
            max = max.max(d);
            total += d as u64;
            pixels[j + w * 2] |= (d * 4).min(255) << shift;
        }
        changed += usize::from(max > 8);
    }
    let png = encode_png(pixels, 3 * w as u32, h as u32)?;
    Ok((
        png,
        format!(
            "view={name} baseline={} cached_baseline={cached} changed_pixels={changed}/{} mean_rgb_error={:.3} review_ms={}",
            if reference.is_some() {
                "reference"
            } else {
                "accepted"
            },
            w * h,
            total as f64 / (w * h * 3) as f64,
            start.elapsed().as_millis()
        ),
    ))
}

//! Cameras that fit themselves to a subject.
use super::*;

const LENS: f32 = 60.;
pub(super) const SENSOR: f32 = 36.;

pub(super) fn bounds(items: &[Draw]) -> Result<(Vec3, Vec3), String> {
    items
        .iter()
        .filter_map(Draw::world_bounds)
        .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
        .ok_or("nothing visible to frame".into())
}
/// Directions from the subject to the camera, to its right and up.
pub(super) fn axes([azimuth, elevation]: [f32; 2]) -> [Vec3; 3] {
    let elevation = elevation.to_radians();
    let (s, c) = azimuth.to_radians().sin_cos();
    let out = vec3(s * elevation.cos(), -c * elevation.cos(), elevation.sin());
    let right = Vec3::Z.cross(out).normalize();
    [out, right, out.cross(right)]
}
/// Azimuth and elevation in degrees, or a common view by name.
pub(super) fn angles(view: &str) -> Result<[f32; 2], String> {
    Ok(match view {
        "hero" => [32., 20.],
        "front" => [0., 0.],
        "back" => [180., 0.],
        "right" => [90., 0.],
        "left" => [-90., 0.],
        // A camera needs to know which way is up.
        "top" => [0., 89.9],
        "bottom" => [0., -89.9],
        "iso" => [45., 35.264],
        "low" => [32., -8.],
        _ => view
            .split_once(',')
            .and_then(|(a, e)| Some([a.parse().ok()?, e.parse().ok()?]))
            .filter(|[a, e]: &[f32; 2]| a.abs() <= 3600. && e.abs() < 90.)
            .ok_or("view is hero, front, back, left, right, top, bottom, iso, low or AZIMUTH,ELEVATION")?,
    })
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Framing {
    pub angles: [f32; 2],
    pub size: (u32, u32),
    pub lens: Option<f32>,
    /// Share of the smaller side to leave free on every side.
    pub pad: Option<f32>,
    /// Pixels to leave free on top of that.
    pub trim: f32,
}
/// A subject measured against the view pyramid.
pub(super) struct Fit {
    framing: Framing,
    origin: Vec3,
    reach: [f32; 6],
    tan: [f32; 2],
}
impl Framing {
    pub fn new(angles: [f32; 2], size: (u32, u32)) -> Self {
        Self {
            angles,
            size,
            lens: None,
            pad: None,
            trim: 0.,
        }
    }
    /// The closest view that keeps every vertex inside the frame. Wide ground
    /// is left to run out of the picture when something stands on it.
    pub fn portrait(self, items: &[Draw]) -> Result<Saved, String> {
        let fit = self.fit(items)?;
        fit.view(fit.back())
    }
    pub fn fit(self, items: &[Draw]) -> Result<Fit, String> {
        let area = bounds(items)?;
        let ground = |d: &&Draw| d.world_bounds().is_some_and(|b| is_ground(b, area));
        let mut kept: Vec<&Draw> = items.iter().filter(|d| !ground(d)).collect();
        let mut margin = 0.86;
        if kept.iter().all(|d| d.world_bounds().is_none()) {
            kept = items.iter().collect();
        } else if kept.len() < items.len() {
            margin = 0.78;
        }
        let side = self.size.0.min(self.size.1) as f32;
        let [mx, my] = [self.size.0, self.size.1].map(|n| {
            let free = self.pad.map_or((1. - margin) * n as f32, |p| p * 2. * side);
            (1. - (free + self.trim * 2.) / n as f32).max(0.1)
        });
        let [out, right, up] = axes(self.angles);
        let half = SENSOR / self.lens.unwrap_or(LENS) * 0.5;
        let tan = [
            half * mx,
            half * my * self.size.1 as f32 / self.size.0 as f32,
        ];
        // How far each side of the view pyramid must move to clear the
        // subject, then the nearest and farthest depth.
        const NONE: [f32; 6] = [f32::MIN; 6];
        let join = |a: [f32; 6], b: [f32; 6]| std::array::from_fn(|i| a[i].max(b[i]));
        let origin = (area.0 + area.1) * 0.5;
        let reach = kept
            .par_iter()
            .map(|d| {
                d.mesh
                    .positions
                    .par_iter()
                    .with_min_len(4096)
                    .fold(
                        || NONE,
                        |most, p| {
                            let p = d.matrix.transform_point3((*p).into()) - origin;
                            let z = p.dot(out);
                            let (x, y) = (p.dot(right) / tan[0], p.dot(up) / tan[1]);
                            join(most, [z + x, z - x, z + y, z - y, z, -z])
                        },
                    )
                    .reduce(|| NONE, join)
            })
            .reduce(|| NONE, join);
        Ok(Fit {
            framing: self,
            origin,
            reach,
            tan,
        })
    }
}
impl Fit {
    /// Distance from the subject that just fits it.
    pub fn back(&self) -> f32 {
        let r = self.reach;
        ((r[0] + r[1]).max(r[2] + r[3]) * 0.5).max(r[4] + 0.002)
    }
    /// The camera at some distance, centered on the subject.
    pub fn view(&self, back: f32) -> Result<Saved, String> {
        let [out, right, up] = axes(self.framing.angles);
        let r = self.reach;
        let eye = self.origin
            + right * (self.tan[0] * (r[0] - r[1]) * 0.5)
            + up * (self.tan[1] * (r[2] - r[3]) * 0.5)
            + out * back;
        // Focus on the front third of the subject.
        let depth = back - (r[4] * 0.67 - r[5] * 0.33);
        Saved::aim(
            eye,
            eye - out * depth.max(0.001),
            self.framing.lens.unwrap_or(LENS),
            SENSOR,
            self.framing.size,
        )
    }
}
/// True for a wide, thin and low part that serves as the ground.
pub(super) fn is_ground((a, b): (Vec3, Vec3), (lo, hi): (Vec3, Vec3)) -> bool {
    let (s, span) = (b - a, hi - lo);
    s.x * s.y >= 0.55 * span.x * span.y
        && s.z <= 0.12 * s.x.min(s.y)
        && a.z <= lo.z + 0.25 * span.z.max(1e-6)
}
/// WIDTHxHEIGHT, or one number for a square.
pub(super) fn size(v: &str) -> Result<(u32, u32), String> {
    let (w, h) = v.split_once('x').unwrap_or((v, v));
    w.parse()
        .ok()
        .zip(h.parse().ok())
        .filter(|&(w, h): &(u32, u32)| {
            (16..=4096).contains(&w) && (16..=4096).contains(&h) && (w * h) as usize <= MAX_AREA
        })
        .ok_or("size is WIDTHxHEIGHT, 16..4096 per side up to 8 MP".into())
}
impl Saved {
    /// `camera ID auto|PART[*] [view= lens= size= pad= ev=]`.
    pub(crate) fn frame_part(scene: &Scene, args: &[&str]) -> Result<Self, String> {
        let (part, options) = match args {
            ["auto", part, options @ ..] if !part.contains('=') => (*part, options),
            [part, options @ ..] => (*part, options),
            [] => return Err(CAMERA.into()),
        };
        let items = match part {
            "auto" | "*" => scene.items(),
            part => scene.isolate(&[part])?.items(),
        };
        let mut f = Framing::new([32., 14.], (1600, 1200));
        let mut ev = 0.;
        for option in options {
            let (k, v) = option.split_once('=').ok_or(CAMERA)?;
            let number = |lo: f32, hi: f32| {
                v.parse::<f32>()
                    .ok()
                    .filter(|x| (lo..=hi).contains(x))
                    .ok_or(format!("{k} must be {lo}..{hi}"))
            };
            match k {
                "view" => f.angles = angles(v)?,
                "size" => f.size = size(v)?,
                "lens" => f.lens = Some(number(1., 1000.)?),
                "pad" => f.pad = Some(number(0., 0.45)?),
                "ev" => ev = number(-12., 12.)?,
                _ => return Err(CAMERA.into()),
            }
        }
        let mut view = f.portrait(&items)?;
        view.ev = ev;
        Ok(view)
    }
}
pub(super) const CAMERA: &str = "camera ID eyeX eyeY eyeZ targetX targetY targetZ lens sensor width height [EV], or camera ID auto|PART[*] [view=hero lens=60 size=1600x1200 pad=.07 ev=0]";

//! Adapter for the renderer's film gate, light model and depth-tested FX pass.
//! Inspection data never enters the ordinary render, GLB or Studio paths.
use super::*;

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Projection {
    frame: Frame,
    pub size: (usize, usize),
    pub film: (usize, usize),
    pub offset: (usize, usize),
}

impl Projection {
    pub fn camera(
        saved: Saved,
        film: (usize, usize),
        [x, y, width, height]: [usize; 4],
        degrees: f32,
        focus: Option<Vec3>,
        zoom: f32,
    ) -> Self {
        let mut frame = saved.frame(film.0, film.1);
        if let Some(center) = focus {
            frame.center = center;
        }
        if degrees != 0. {
            let rotation = Mat3::from_rotation_z(degrees.to_radians());
            frame.eye = rotation * frame.eye;
            frame.right = rotation * frame.right;
            frame.up = rotation * frame.up;
        }
        frame.origin -= vec2(x as f32, y as f32);
        frame.scale *= zoom;
        Self {
            frame,
            film,
            size: (width, height),
            offset: (x, y),
        }
    }

    pub fn ray(self, pixel: Vec2) -> (Vec3, Vec3) {
        let f = self.frame;
        let plane = f.image_plane(pixel);
        if f.inv_distance == 0. {
            return (f.center + plane / f.scale + f.eye * (f.extent + 1.), -f.eye);
        }
        let d = -f.toward_eye(plane);
        let origin = f.center + f.eye / f.inv_distance;
        if f.near > 0. {
            (
                origin + d * (f.near / f.inv_distance / (-d.dot(f.eye)).max(1e-8)),
                d,
            )
        } else {
            (origin, d)
        }
    }

    // Add subpixel jitter after subtracting the film origin. An identical
    // pixel then uses identical arithmetic in a crop and in the full film.
    pub fn film_ray(self, pixel: Vec2, jitter: Vec2) -> (Vec3, Vec3) {
        let f = self.frame;
        let q = (pixel - f.origin) + jitter;
        let plane = f.right * q.x - f.up * q.y;
        if f.inv_distance == 0. {
            return (f.center + plane / f.scale + f.eye * (f.extent + 1.), -f.eye);
        }
        let d = -f.toward_eye(plane);
        let origin = f.center + f.eye / f.inv_distance;
        if f.near > 0. {
            (
                origin + d * (f.near / f.inv_distance / (-d.dot(f.eye)).max(1e-8)),
                d,
            )
        } else {
            (origin, d)
        }
    }

    pub fn project(self, point: Vec3) -> Option<Vec3> {
        let f = self.frame;
        let p = f.project(point);
        (p.is_finite() && 1. - p.z * f.inv_focal() > f.near).then_some(p)
    }

    pub fn depth(self, point: Vec3) -> f32 {
        (point - self.frame.center).dot(self.frame.eye) * self.frame.scale
    }
    /// Metres in front of a perspective camera for a value from `depth`.
    #[cfg(any(feature = "gpu", feature = "reference"))]
    pub fn distance(self, depth: f32) -> f32 {
        1. / self.frame.inv_distance - depth / self.frame.scale
    }

    pub fn center(self) -> Vec3 {
        self.frame.center
    }
    pub fn extent(self) -> f32 {
        self.frame.extent
    }
    pub fn pixel(self, i: usize) -> Vec2 {
        vec2((i % self.size.0) as f32, (i / self.size.0) as f32)
    }
    pub fn full(mut self, film: (usize, usize)) -> Self {
        self.frame.origin += vec2(self.offset.0 as f32, self.offset.1 as f32);
        self.size = film;
        self.film = film;
        self.offset = (0, 0);
        self
    }
    pub fn window<T: Copy>(self, source: &[T], stride: usize) -> Vec<T> {
        let (x, y) = self.offset;
        let (w, h) = self.size;
        let mut crop = Vec::with_capacity(w * h);
        for row in y..y + h {
            crop.extend_from_slice(&source[row * stride + x..row * stride + x + w]);
        }
        crop
    }
    pub fn expand(self, pixels: &[u32]) -> Vec<u32> {
        let (x, y) = self.offset;
        let mut film = vec![0; self.film.0 * self.film.1];
        for (row, image) in pixels.chunks_exact(self.size.0).enumerate() {
            let start = (row + y) * self.film.0 + x;
            film[start..start + image.len()].copy_from_slice(image);
        }
        film
    }
    pub fn proxy(mut self, limit: usize) -> Self {
        let (w, h) = self.size;
        let ratio = (limit as f32 / w.max(h) as f32).min(1.);
        self.size = (
            ((w as f32 * ratio).round() as usize).max(1),
            ((h as f32 * ratio).round() as usize).max(1),
        );
        self.film = self.size;
        self.offset = (0, 0);
        self.frame.origin = (self.frame.origin + 0.5) * ratio - 0.5;
        self.frame.scale *= ratio;
        self
    }

    pub fn sky(self, effects: &Effects) -> Sky {
        Sky(Lights::new(&self.frame, Mode::Studio, Some(effects)))
    }

    /// The legacy screen-space AO and edge filters read outside a crop.
    /// Render a complete native frame and window it only at the end.
    pub fn native(
        self,
        scene: &Scene,
        items: &[Draw],
        mut camera: Saved,
        ev: f32,
        time: f32,
        overlays: bool,
    ) -> Vec<u32> {
        let film = self.film;
        let (w, h) = film;
        let ss = if w * h <= MAX_AREA / 4 { 2 } else { 1 };
        let mut frame = self.full(film).frame;
        frame.origin = (frame.origin + 0.5) * ss as f32 - 0.5;
        frame.scale *= ss as f32;
        camera.ev = ev;
        let image = shade_frame(
            items,
            (w, h, ss),
            frame,
            None,
            Pass::Orbit {
                interactive: false,
                saved: Some(camera),
                overlays,
            },
            Some(scene),
            scene.effects.mode,
        )
        .flatten(time);
        if film == self.size {
            return image;
        }
        self.window(&image, w)
    }

    /// Use the very same particle seeds, sprite clock, panel anchors and beam
    /// clipping as the viewport. Slots remain in full scene order even when
    /// an inspection view isolates just one of the objects.
    pub fn composite(
        self,
        scene: &Scene,
        items: &[Draw],
        time: f32,
        pixels: Vec<u32>,
        depth: impl Fn(usize) -> Option<(u32, f32)>,
    ) -> Vec<u32> {
        if scene.effects.items.is_empty() {
            return pixels;
        }
        let hits = (0..pixels.len())
            .map(|i| match depth(i) {
                Some((id, z)) => Hit { id, z, ..EMPTY },
                None => EMPTY,
            })
            .collect();
        Backdrop::new(Some(scene), items, self.frame, pixels, hits, self.size, 1).flatten(time)
    }
}

pub(crate) struct Sky(Lights);

impl Sky {
    pub fn background(&self, direction: Vec3) -> Vec3 {
        self.0.background(direction)
    }
    pub fn key(&self) -> Vec3 {
        self.0.key
    }
    pub fn sun(&self) -> Vec3 {
        self.0.sun
    }
}

pub(crate) fn size(saved: Saved) -> (usize, usize) {
    saved.size()
}
pub(crate) fn exposure(saved: Saved) -> f32 {
    saved.ev
}
pub(crate) fn same_camera(a: Saved, b: Saved) -> bool {
    a.same_framing(b)
}
pub(crate) fn png(pixels: Vec<u32>, (w, h): (usize, usize)) -> Result<Vec<u8>, String> {
    if w * h != pixels.len() || w == 0 || h == 0 || w * h > MAX_AREA {
        return Err("invalid inspection image dimensions".into());
    }
    encode_png(pixels, w as u32, h as u32)
}
pub(crate) fn encode(linear: Vec3) -> u32 {
    fx::encode(linear)
}
pub(crate) fn decode(value: u32) -> Vec3 {
    lighting::linear(crate::media::unpack_rgb(value))
}
pub(crate) fn linear(color: [u8; 3]) -> Vec3 {
    lighting::linear(color)
}

pub(crate) fn mapped_normal(draw: &Draw, face: usize, normal: Vec3, uv: Vec2) -> Vec3 {
    let Some(map) = &draw.mat.maps.normal else {
        return normal;
    };
    let sample = linear_data(map, uv);
    let frame = tangent_frame(&draw.mesh, face, normal, Mat3::from_mat4(draw.matrix));
    let mut local = sample * 2. - Vec3::ONE;
    local.z = local.z.max(0.);
    (frame * local).normalize_or(normal)
}

// The desktop only consumes input after I. No project file is opened by
// this helper in an ordinary viewer session. Only Ctrl+M can write, using
// the normal session lock and the revision that was under the cursor.
use crate::scene::inspection::{Anchor, Attachment, LiveHit, Metric};
use crate::session::{Request, Session};

#[derive(Default)]
pub(super) struct Inspector {
    pub enabled: bool,
    projection: Option<Projection>,
    previous_button: bool,
    metric: usize,
    pending: Option<(LiveHit, String)>,
    click: Option<(Vec2, usize)>,
    pins: Vec<(Anchor, Attachment)>,
}

impl Inspector {
    pub fn reload(&mut self, scene: Option<&Scene>) {
        self.projection = None;
        self.pending = None;
        self.click = None;
        self.pins = if self.enabled {
            scene.map_or_else(Vec::new, Scene::inspection_pins)
        } else {
            Vec::new()
        };
    }

    // The compositor has already resolved supersampling, any motion bounds,
    // the near plane and the exact frame used to rasterize the displayed view.
    pub fn camera(&mut self, frame: Frame, size: (usize, usize)) {
        self.projection = Some(Projection {
            frame,
            size,
            film: size,
            offset: (0, 0),
        });
    }

    pub fn input(
        &mut self,
        window: &Window,
        u: &mut overlay::Overlay,
        scene: &Scene,
        ctrl: bool,
        shift: bool,
    ) -> bool {
        let down = window.get_mouse_down(MouseButton::Left);
        let pressed = down && !self.previous_button;
        self.previous_button = down;
        let key = |k| window.is_key_pressed(k, KeyRepeat::No);
        if u.consumed_key {
            return false;
        }
        if self.enabled && (key(Key::Tab) || key(Key::Escape)) {
            self.enabled = false;
            self.metric = 0;
            self.reload(None);
            return true;
        }
        if u.capture {
            return false;
        }
        if key(Key::I) {
            self.enabled = !self.enabled;
            self.metric = 0;
            self.reload(Some(scene));
            if self.enabled {
                u.note("Click to inspect · H heat · Ctrl M save · I exit");
            } else {
                u.note("Inspection off");
            }
            return true;
        }
        if !self.enabled {
            return false;
        }
        if key(Key::H) {
            let n = Metric::ALL.len() + 1;
            self.metric = (self.metric + if shift { n - 1 } else { 1 }) % n;
            u.note(
                self.current()
                    .map_or("Inspection · No heat map", Metric::name),
            );
            return true;
        }
        if ctrl && key(Key::M) {
            match self.save(&u.path) {
                Ok(key) => {
                    u.note(&format!("Saved {key} · viewmarks {key}"));
                    self.pending = None;
                }
                Err(msg) => u.note(&msg),
            }
            return true;
        }
        if pressed && let Some((x, y)) = window.get_unscaled_mouse_pos(MouseMode::Discard) {
            let (w, h) = window.get_size();
            let pixel = vec2((x + 0.5) / w.max(1) as f32, (y + 0.5) / h.max(1) as f32);
            self.click = Some((pixel, usize::from(shift)));
            return true;
        }
        false
    }

    fn save(&self, path: &Path) -> Result<String, String> {
        let (hit, revision) = self.pending.as_ref().ok_or("Click a surface first")?;
        let mut session = Session::open(path)?;
        if session.revision() != revision {
            return Err("Project changed · Pick again".into());
        }
        let (key, command) = session.scene().inspection_pin_command(hit)?;
        session.apply(Request {
            code: &command,
            revision: Some(revision),
            ..Default::default()
        })?;
        Ok(key)
    }

    fn current(&self) -> Option<Metric> {
        self.metric
            .checked_sub(1)
            .and_then(|i| Metric::ALL.get(i).copied())
    }

    fn capture(
        &mut self,
        scene: &Scene,
        items: &[Draw],
        p: Projection,
        ui: &mut overlay::Overlay,
        pixels: &mut [u32],
    ) -> Result<(), String> {
        let at = self.click.take().map(|(xy, layer)| {
            let size = vec2(p.size.0 as f32, p.size.1 as f32);
            ((xy * size - 0.5).clamp(Vec2::ZERO, size - 1.), layer)
        });
        if at.is_some() {
            self.pending = None;
        }
        let Some(hit) = scene.inspection_live(items, p, self.current(), at, pixels)? else {
            return Ok(());
        };
        let source = Session::open(&ui.path)?;
        if !scene.inspection_same_object(source.scene(), &hit.point) {
            return Err("Project changed · Pick again".into());
        }
        ui.note(&format!("{} · Ctrl M save", hit.label));
        self.pending = Some((hit, source.revision().to_owned()));
        Ok(())
    }

    pub fn draw(
        &mut self,
        scene: &Scene,
        items: &[Draw],
        ui: &mut overlay::Overlay,
        pixels: &mut [u32],
        draft: bool,
    ) {
        let Some(p) = self.projection else {
            return;
        };
        if (self.click.is_some() || (self.metric > 0 && !draft))
            && let Err(e) = self.capture(scene, items, p, ui, pixels)
        {
            ui.note(&e);
        }
        let mut draw = |point: &Anchor, slot: Attachment, selected: bool| {
            if let Ok(position) = point.evaluated(slot, items)
                && let Some(q) = p.project(position)
            {
                ring(
                    pixels,
                    p.size,
                    q.truncate(),
                    if selected { 0xff992f } else { 0xb3ff50 },
                );
            }
        };
        for (point, slot) in &self.pins {
            draw(point, *slot, false);
        }
        if let Some((hit, _)) = &self.pending {
            draw(&hit.point, hit.slot, true);
        }
    }
}

pub(crate) fn ring(pixels: &mut [u32], (w, h): (usize, usize), center: Vec2, color: u32) {
    if center.x < -10. || center.y < -10. || center.x > w as f32 + 10. || center.y > h as f32 + 10.
    {
        return;
    }
    let x = center.x.round() as i32;
    let y = center.y.round() as i32;
    for v in (y - 9).max(0)..=(y + 9).min(h as i32 - 1) {
        for u in (x - 9).max(0)..=(x + 9).min(w as i32 - 1) {
            let r = (u - x) * (u - x) + (v - y) * (v - y);
            let pixel = &mut pixels[v as usize * w + u as usize];
            match r {
                0..=3 | 26..=50 => *pixel = color,
                4..=6 | 17..=25 | 51..=68 => *pixel = 0x191919,
                _ => (),
            }
        }
    }
}

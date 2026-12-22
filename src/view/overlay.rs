//! Small non-authoring controls composited only on the live desktop window.
mod energy;
mod paint;
mod star;
mod system;

use glam::{Vec2, vec2};
use minifb::{Key, KeyRepeat, MouseButton, MouseMode, Window};
use paint::{DIM, HOVER, LIME, Paint, WHITE, width};
use std::{
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};

#[derive(Copy, Clone)]
struct Rect(f32, f32, f32, f32);
impl Rect {
    fn inset(self, d: f32) -> Self {
        Self(self.0 + d, self.1 + d, self.2 - 2. * d, self.3 - 2. * d)
    }
    fn contains(self, p: Vec2) -> bool {
        p.x >= self.0 && p.y >= self.1 && p.x < self.0 + self.2 && p.y < self.1 + self.3
    }
    fn distance(self, p: Vec2, r: f32) -> f32 {
        let half = vec2(self.2, self.3) * 0.5;
        let q = (p - vec2(self.0, self.1) - half).abs() - half + r;
        q.max(Vec2::ZERO).length() + q.max_element().min(0.) - r
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Panel {
    None,
    File,
    Connect,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Hit {
    None,
    Surface,
    File,
    Connect,
    New,
    Open,
    Folder,
    Demo,
    Update,
    Hide,
    Codex,
    Other,
    GitHub,
    Dismiss,
    NeverAsk,
    Close,
}
const ROWS: [(Hit, &str, &str); 6] = [
    (Hit::New, "new", "New project"),
    (Hit::Open, "open", "Open file…"),
    (Hit::Folder, "folder", "Open projects folder"),
    (Hit::Demo, "demo", "Open demo"),
    (Hit::Update, "update", "Check for updates"),
    (Hit::Hide, "hide", "Hide controls"),
];
struct Layout {
    bar: Rect,
    menu: Rect,
    pill: Rect,
    card: Rect,
    invitation: Rect,
    title: String,
    scale: f32,
}
fn shorten(text: &str, limit: f32) -> String {
    if width(text, 17.) <= limit {
        return text.to_owned();
    }
    let (base, suffix) = match text.strip_suffix(".forge") {
        Some(stem) => (stem, "….forge"),
        None => (text, "…"),
    };
    let suffix_w = width(suffix, 17.);
    let mut name = base.to_owned();
    while !name.is_empty() && width(&name, 17.) + suffix_w > limit {
        name.pop();
    }
    format!("{name}{suffix}")
}
impl Layout {
    fn new(w: usize, h: usize, doc: &Path) -> Self {
        let scale = ((w as f32 / 430.).min(h as f32 / 360.)).clamp(0.4, 1.)
            * (w as f32 / 1750.).clamp(1., 1.65);
        let (w, h) = (w as f32 / scale, h as f32 / scale);
        let title = shorten(
            &doc.file_name().unwrap_or_default().to_string_lossy(),
            (w - 200.).clamp(80., 260.),
        );
        let bar = Rect(24., 24., 151. + width(&title, 17.), 48.);
        let menu = Rect(69., 80., 240., 252.);
        let pill = Rect((w - 208.) / 2., h - 76., 208., 48.);
        let card = Rect((w - 382.) / 2., pill.1 - 193., 382., 181.);
        Self {
            bar,
            menu,
            pill,
            card,
            invitation: star::bounds(w, bar),
            title,
            scale,
        }
    }
    fn row(&self, n: usize) -> Rect {
        Rect(
            self.menu.0 + 6.,
            self.menu.1 + 6. + n as f32 * 38. + if n == 5 { 12. } else { 0. },
            228.,
            38.,
        )
    }
    fn copy(&self, codex: bool) -> Rect {
        Rect(
            self.card.0 + if codex { 18. } else { 183. },
            self.card.1 + 125.,
            if codex { 156. } else { 181. },
            38.,
        )
    }
    fn hit(&self, p: Vec2, panel: Panel, invitation: bool) -> Hit {
        if invitation && panel == Panel::None && self.invitation.contains(p) {
            return star::hit(self.invitation, p);
        }
        if self.bar.contains(p) {
            return Hit::File;
        }
        if self.pill.contains(p) {
            return Hit::Connect;
        }
        if panel == Panel::File && self.menu.contains(p) {
            for (n, (id, ..)) in ROWS.iter().enumerate() {
                if self.row(n).contains(p) {
                    return *id;
                }
            }
            return Hit::Surface;
        }
        if panel == Panel::Connect && self.card.contains(p) {
            if self.copy(true).contains(p) {
                return Hit::Codex;
            }
            if self.copy(false).contains(p) {
                return Hit::Other;
            }
            if p.x > self.card.0 + 338. && p.y < self.card.1 + 48. {
                return Hit::Close;
            }
            return Hit::Surface;
        }
        Hit::None
    }
}

pub(super) struct Overlay {
    pub path: PathBuf,
    registration: Option<crate::projects::Window>,
    focused: bool,
    poll_project: Instant,
    connection: energy::Connection,
    layout: Layout,
    dirty: bool,
    pub capture: bool,
    pub consumed_key: bool,
    pub close: bool,
    down: bool,
    hidden: bool,
    hover: Hit,
    panel: Panel,
    prompt: star::Prompt,
    browser: Option<std::thread::JoinHandle<bool>>,
    notification: Option<(String, Instant)>,
    status: Option<Receiver<Result<String, String>>>,
    next_check: Instant,
    manual: bool,
    size: (usize, usize),
}
impl Overlay {
    pub fn new(path: &Path) -> Self {
        let path = std::path::absolute(path).unwrap_or_else(|_| path.into());
        let layout = Layout::new(1120, 800, &path);
        Self {
            registration: crate::projects::Window::register(&path),
            focused: false,
            poll_project: Instant::now(),
            connection: energy::Connection::new(&path),
            path,
            layout,
            dirty: true,
            capture: false,
            consumed_key: false,
            close: false,
            down: false,
            hidden: false,
            hover: Hit::None,
            panel: Panel::None,
            prompt: star::Prompt::new(),
            browser: None,
            notification: None,
            status: None,
            next_check: Instant::now() + Duration::from_secs(2),
            manual: false,
            size: (0, 0),
        }
    }
    pub fn opened(&mut self, path: PathBuf) {
        self.registration = crate::projects::Window::register(&path);
        self.connection = energy::Connection::new(&path);
        self.path = path;
        self.layout = Layout::new(self.size.0, self.size.1, &self.path);
        self.panel = Panel::None;
        self.notification = None;
        self.dirty = true;
    }
    pub fn note(&mut self, s: &str) {
        self.notification = Some((s.into(), Instant::now() + Duration::from_secs(5)));
        self.dirty = true
    }
    fn update(&mut self, manual: bool) {
        self.manual |= manual;
        if manual {
            self.note("Checking for updates…")
        }
        if self.status.is_some() {
            return;
        }
        self.next_check = Instant::now() + Duration::from_secs(6 * 3600);
        let (tx, rx) = mpsc::channel();
        self.status = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(crate::update::check(false));
        });
    }
    pub fn animating(&self) -> bool {
        !self.hidden && self.connection.animating()
    }
    fn tick(&mut self) {
        self.dirty |= self.connection.tick(Instant::now());
        if self.browser.as_ref().is_some_and(|job| job.is_finished())
            && let Some(job) = self.browser.take()
            && !job.join().unwrap_or(false)
        {
            self.note(system::REPOSITORY);
        }

        if self
            .notification
            .as_ref()
            .is_some_and(|n| Instant::now() >= n.1)
        {
            self.notification = None;
            self.dirty = true;
        }
        if crate::update::enabled() && Instant::now() >= self.next_check {
            self.update(false)
        }
        if let Some(result) = self.status.as_ref().and_then(|rx| rx.try_recv().ok()) {
            match result {
                Ok(s) if self.manual || s.starts_with("Update ready") => self.note(&s),
                Err(s) if self.manual => self.note(&s),
                _ => (),
            }
            self.status = None;
            self.manual = false;
        }
    }
    fn action(&mut self, hit: Hit) -> Result<Option<PathBuf>, String> {
        let old = self.panel;
        self.panel = Panel::None;
        self.dirty = true;
        match hit {
            Hit::GitHub | Hit::Dismiss | Hit::NeverAsk => {
                self.prompt = star::Prompt::Off;
                if hit == Hit::GitHub {
                    self.browser = Some(system::open_repository());
                } else if hit == Hit::NeverAsk {
                    star::disable(&crate::update::data_dir()?)?;
                }
            }
            Hit::File if old != Panel::File => self.panel = Panel::File,
            Hit::Connect if old != Panel::Connect => self.panel = Panel::Connect,
            Hit::Hide => {
                self.hidden = !self.hidden;
                if self.hidden {
                    self.note("Press Tab to show controls")
                }
            }
            Hit::New => return crate::projects::fresh().map(Some),
            Hit::Open => return system::choose(),
            Hit::Folder => system::open_folder()?,
            Hit::Demo => return system::demo().map(Some),
            Hit::Update => self.update(true),
            Hit::Codex | Hit::Other => {
                self.panel = Panel::Connect;
                let ok = system::copy(&system::config(hit == Hit::Codex));
                self.note(if !ok {
                    "Clipboard unavailable · See docs/ai-clients.md"
                } else if hit == Hit::Codex {
                    "Copied · Merge into ~/.codex/config.toml"
                } else {
                    "Copied · Merge into your MCP settings"
                })
            }
            _ => (),
        }
        Ok(None)
    }
    pub fn input(
        &mut self,
        window: &mut Window,
        w: usize,
        h: usize,
        inspector_active: bool,
    ) -> Option<PathBuf> {
        self.consumed_key = false;
        if Instant::now() >= self.poll_project {
            self.poll_project = Instant::now() + Duration::from_millis(125);
            if let Some(path) = self.registration.as_ref().and_then(|r| r.requested()) {
                return Some(path);
            }
        }
        let focused = window.is_active();
        if focused && !self.focused {
            self.registration = crate::projects::Window::register(&self.path);
        }
        self.focused = focused;
        self.tick();
        if self.size != (w, h) {
            self.layout = Layout::new(w, h, &self.path);
            self.size = (w, h);
            self.dirty = true
        }
        let pos = window
            .get_unscaled_mouse_pos(MouseMode::Pass)
            .map(|(x, y)| vec2(x, y) / self.layout.scale);
        let down = window.get_mouse_down(MouseButton::Left);
        if !matches!(self.prompt, star::Prompt::Off) {
            let available = focused
                && !self.hidden
                && !inspector_active
                && self.panel == Panel::None
                && self.layout.invitation.0 >= 12.;
            let busy = pos.is_some_and(|p| self.layout.invitation.contains(p))
                || down
                || self.down
                || window.get_mouse_down(MouseButton::Right)
                || window.get_mouse_down(MouseButton::Middle);
            self.dirty |= self.prompt.tick(Instant::now(), available, busy);
        }
        let hit = pos.filter(|_| !self.hidden).map_or(Hit::None, |p| {
            self.layout.hit(p, self.panel, self.prompt.visible())
        });
        if hit != self.hover {
            self.dirty = true;
            self.hover = hit;
        }
        let click = down && !self.down;
        self.down = down;
        self.capture = if down && !click {
            self.capture
        } else {
            self.panel != Panel::None || hit != Hit::None
        };
        let pressed = |k| window.is_key_pressed(k, KeyRepeat::No);
        let ctrl = [
            Key::LeftCtrl,
            Key::RightCtrl,
            Key::LeftSuper,
            Key::RightSuper,
        ]
        .iter()
        .any(|k| window.is_key_down(*k));
        let command = if pressed(Key::Escape) {
            if self.panel != Panel::None {
                self.consumed_key = true;
                Hit::Close
            } else if inspector_active {
                return None;
            } else if self.prompt.visible() {
                self.consumed_key = true;
                Hit::Dismiss
            } else {
                self.close = true;
                Hit::Close
            }
        } else if pressed(Key::Tab) {
            if inspector_active && self.panel == Panel::None {
                return None;
            }
            self.consumed_key = true;
            Hit::Hide
        } else if ctrl && pressed(Key::N) {
            Hit::New
        } else if ctrl && pressed(Key::O) {
            Hit::Open
        } else if click && self.capture {
            hit
        } else {
            return None;
        };
        self.action(command).unwrap_or_else(|e| {
            self.note(&e);
            None
        })
    }
    fn painter<'a>(&self, pixels: &'a mut [u32], w: usize, h: usize) -> Paint<'a> {
        Paint {
            pixels,
            w,
            h,
            opacity: 1.,
            scale: self.layout.scale * w as f32 / self.size.0.max(1) as f32,
        }
    }
    fn pill(&self, p: &mut Paint<'_>) {
        self.connection.paint(
            p,
            self.layout.pill,
            self.hover == Hit::Connect || self.panel == Panel::Connect,
        );
    }
    pub fn compose(
        &mut self,
        pixels: &mut Vec<u32>,
        base: &[u32],
        w: usize,
        h: usize,
        content_changed: bool,
    ) {
        let cached = !content_changed && !self.dirty;
        if cached && !self.animating() {
            return;
        }
        let partial = cached && self.panel == Panel::None && self.notification.is_none();
        if !partial {
            pixels.clear();
            pixels.extend_from_slice(base);
        }
        self.dirty = false;
        let l = &self.layout;
        let mut p = self.painter(pixels, w, h);
        if partial {
            // The breathing edge overlaps the toolbar shadow and the pill.
            // Refresh just those controls and the narrow perimeter on a still model.
            p.restore(base, l.pill, 22.);
            if !self.connection.glowing() {
                self.pill(&mut p);
                return;
            }
            p.restore(base, l.bar, 19.);
            if self.prompt.visible() {
                p.restore(base, l.invitation, 19.);
            }
        }
        if !self.hidden && self.connection.glowing() {
            self.connection.paint_frame(&mut p, base);
        }
        let top = if self.panel == Panel::Connect {
            l.card.1
        } else {
            l.pill.1
        };
        if let Some((s, _)) = &self.notification {
            let text = shorten(s, 400.);
            let tw = width(&text, 17.) + 32.;
            let r = Rect(l.pill.0 + 104. - tw / 2., top - 48., tw, 36.);
            p.panel(r, 12.);
            p.text(&text, r.0 + 16., r.1 + 18., 17., WHITE);
        }
        if self.hidden {
            return;
        }
        let bar = l.bar;
        p.panel(bar, 12.);
        p.logo(bar.0 + 25., bar.1 + 24.);
        if self.panel == Panel::File || self.hover == Hit::File {
            p.rect(Rect(bar.0 + 47., bar.1 + 7., 68., 34.), 7., HOVER);
        }
        p.text("File", bar.0 + 58., bar.1 + 24., 18., WHITE);
        p.icon("down", bar.0 + 97., bar.1 + 24., DIM);
        p.rect(Rect(bar.0 + 124., bar.1 + 14., 1., 20.), 0., 0x40414c);
        p.text(&l.title, bar.0 + 138., bar.1 + 24., 17., DIM);
        self.pill(&mut p);
        if self.prompt.visible() && self.panel == Panel::None {
            star::draw(&mut p, l.invitation, self.hover);
        }
        if self.panel == Panel::File {
            p.panel(l.menu, 12.);
            for (n, (hit, icon, label)) in ROWS.iter().enumerate() {
                let r = l.row(n);
                if self.hover == *hit {
                    p.rect(r, 7., HOVER)
                }
                p.icon(
                    icon,
                    r.0 + 20.,
                    r.1 + 19.,
                    if self.hover == *hit { LIME } else { DIM },
                );
                p.text(label, r.0 + 40., r.1 + 19., 17.5, WHITE);
                if n == 1 || n == 5 {
                    let shortcut = if n == 5 {
                        "Tab"
                    } else if cfg!(target_os = "macos") {
                        "Cmd O"
                    } else {
                        "Ctrl O"
                    };
                    p.text(
                        shortcut,
                        r.0 + 216. - width(shortcut, 15.),
                        r.1 + 19.,
                        15.,
                        DIM,
                    )
                }
            }
            p.rect(Rect(l.menu.0 + 1., l.menu.1 + 201., 238., 1.), 0., 0x32343f)
        } else if self.panel == Panel::Connect {
            let c = l.card;
            p.panel(c, 15.);
            let x = c.0 + 20.;
            let connected = self.connection.connected();
            let working = self.connection.jolting();
            p.text(
                if working {
                    "Jolting..."
                } else if connected {
                    "Connected"
                } else {
                    "Connect your AI"
                },
                x,
                c.1 + 26.,
                21.,
                WHITE,
            );
            p.icon("close", c.0 + 354., c.1 + 26., DIM);
            p.text(&shorten(&l.title, 330.), x, c.1 + 51., 17., LIME);
            p.text(
                if working {
                    "Your AI is working on this file."
                } else if connected {
                    "Your AI is connected to this file."
                } else {
                    "Connect your AI to the active window."
                },
                x,
                c.1 + 81.,
                17.,
                WHITE,
            );
            p.text(
                if working {
                    "Your AI sends ‘done’ to finish the task."
                } else {
                    "Ask for an edit there. Watch it appear here."
                },
                x,
                c.1 + 103.,
                17.,
                DIM,
            );
            for (codex, id, text) in [
                (true, Hit::Codex, "Copy Codex config"),
                (false, Hit::Other, "Copy MCP JSON"),
            ] {
                let b = l.copy(codex);
                p.rect(b, 8., if self.hover == id { LIME } else { HOVER });
                p.text(
                    text,
                    b.0 + (b.2 - width(text, 16.)) / 2.,
                    b.1 + 19.,
                    16.,
                    if self.hover == id { 0x16171c } else { WHITE },
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::shorten;
    #[test]
    fn shorten_only_preserves_forge_suffix_for_forge_filenames() {
        let toast = shorten(
            "Projects · /home/user/very/long/path/to/projects/folder",
            120.,
        );
        assert!(
            toast.ends_with('…') && !toast.ends_with(".forge"),
            "{toast}"
        );
        let file = shorten("very_long_project_scene_filename_for_testing.forge", 120.);
        assert!(file.ends_with("….forge"), "{file}");
    }
}

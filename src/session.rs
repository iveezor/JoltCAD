//! Single-document session. The MCP process retains a compiled scene. Other
//! clients coordinate via an advisory lock and atomic file replacement.
use crate::{Scene, delivery, view};
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};
type Res<T> = Result<T, String>;
const MAX: usize = 4 * 1024 * 1024;
const SEPARATOR: &str = "// forge:batch\n";
const NO_EOL: &str = "// forge:no-eol\n";
#[derive(Clone, Debug, PartialEq)]
enum Sheet {
    Quick,
    Review(String),
    Model,
    Material,
    Saved,
    Camera([f32; 3], [f32; 3], f32),
    Timing(f32),
}
// Only the last successful draft lives in this connection. Keep the commands,
// not another potentially multi-million-triangle scene or a second texture set.
struct Draft {
    token: String,
    code: String,
    artwork: ring::digest::Digest,
}
#[derive(PartialEq)]
struct PreviewKey {
    frame: (u32, u32, f32, f32),
    time: f32,
    sheet: Option<Sheet>,
}
pub struct Session {
    last_preview: Option<(PreviewKey, Vec<u8>)>,
    draft: Option<Draft>,
    baseline: Option<(String, Vec<u32>)>,
    path: PathBuf,
    source: String,
    scene: Scene,
    revision: String,
    command_count: Option<usize>,
}
#[derive(Default)]
pub struct Request<'a> {
    pub code: &'a str,
    pub revision: Option<&'a str>,
    pub replace: bool,
    pub preview: Option<(u32, u32, f32, f32)>,
}
pub struct Response {
    pub saved: bool,
    pub text: String,
    pub png: Option<Vec<u8>>,
}
fn commands(source: &str) -> impl Iterator<Item = &str> {
    source
        .lines()
        .flat_map(|line| line.split("//").next().unwrap().split(';'))
        .map(str::trim)
        .filter(|cmd| !cmd.is_empty())
}

fn revision(source: &str) -> String {
    extend_revision(0xcbf29ce484222325, source)
}

fn extend_revision(prefix: u64, suffix: &str) -> String {
    let h = suffix
        .bytes()
        .fold(prefix, |a, b| (a ^ b as u64).wrapping_mul(0x100000001b3));
    format!("{h:016x}")
}
fn err(e: std::io::Error) -> String {
    e.to_string()
}
fn parent(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}
pub fn read(path: &Path) -> Res<String> {
    match path.symlink_metadata() {
        Ok(m) if m.is_file() && m.len() <= MAX as u64 => fs::read_to_string(path).map_err(err),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        _ => Err("scene must be a regular UTF-8 file <=4 MiB".into()),
    }
}
pub fn compile(path: &Path, source: &str) -> Res<Scene> {
    let (s, _, _) = Scene::default().batch(source, parent(path))?;
    Ok(s.unwrap_or_default())
}
/// Compile generator output as one new project. No commands reach the
/// connected scene. Only the replayable edit log is published.
pub fn build(path: &Path, input: impl Read) -> Res<String> {
    if path.extension().and_then(|s| s.to_str()) != Some("forge") {
        return Err("new project must end in .forge".into());
    }
    let mut code = String::new();
    input
        .take(MAX as u64 + 1)
        .read_to_string(&mut code)
        .map_err(err)?;
    if code.len() > MAX {
        return Err("project input exceeds 4 MiB".into());
    }
    let (scene, log, _) = Scene::default().batch(&code, parent(path))?;
    let scene = scene.ok_or("build needs scene edits")?;
    let report = scene.enforce(crate::scene::MAX_TRIS)?;
    write_atomic(path, log.as_bytes(), false)?;
    Ok(format!("created_rev={} {report}", revision(&log)))
}

pub fn build_file(path: &Path, source: &Path) -> Res<String> {
    if source.extension().and_then(|s| s.to_str()) != Some("jolt")
        || !source.symlink_metadata().map_err(err)?.is_file()
    {
        return Err("expected a regular .jolt source file".into());
    }
    build(path, fs::File::open(source).map_err(err)?)
}

pub fn write_atomic(path: &Path, bytes: &[u8], replace: bool) -> Res<()> {
    let temp = parent(path).join(format!(
        ".forge-{}-{}.tmp",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    if replace {
        let previous = match path.symlink_metadata() {
            Ok(m) if !m.is_file() || m.permissions().readonly() => {
                return Err("scene must be a writable regular file".into());
            }
            Ok(m) => Some(m),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(err(e)),
        };
        // Set the mode before writing any data, respecting the current umask.
        #[cfg(unix)]
        {
            use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
            options.mode(previous.map_or(0o600, |m| m.permissions().mode() & 0o777));
        }
        #[cfg(not(unix))]
        let _ = previous;
    }
    let mut file = options.open(&temp).map_err(err)?;
    let result = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        if replace {
            fs::rename(&temp, path)
        } else {
            fs::hard_link(&temp, path)
        }
    })();
    if !replace || result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result.map_err(err)
}
impl Session {
    pub fn open(path: &Path) -> Res<Self> {
        if path.extension().and_then(|v| v.to_str()) != Some("forge") {
            return Err("scene path must end .forge".into());
        }
        let source = read(path)?;
        let scene = compile(path, &source)?;
        Ok(Self {
            last_preview: None,
            draft: None,
            baseline: None,
            path: path.into(),
            revision: revision(&source),
            command_count: None,
            source,
            scene,
        })
    }
    pub fn scene(&self) -> &Scene {
        &self.scene
    }
    pub fn revision(&self) -> &str {
        &self.revision
    }
    pub fn apply(&mut self, req: Request<'_>) -> Res<Response> {
        self.apply_at(req, 0.)
    }
    /// Sample the optional PNG at a nonnegative time without changing playback.
    pub fn apply_at(&mut self, req: Request<'_>, seconds: f32) -> Res<Response> {
        self.apply_guarded(req, seconds, true)
    }
    pub fn has_work(&self) -> bool {
        !self.source.trim().is_empty()
    }
    fn ask(&self) -> String {
        format!(
            "rev={} project=ask Existing project {:?}. Ask the user whether to continue this project or start a new one. Wait for their answer. Then send project continue with rev, or project new.",
            self.revision,
            self.path.file_name().unwrap_or_default()
        )
    }
    /// Check the previous work after acquiring the same lock as the commit.
    pub fn apply_guarded(
        &mut self,
        req: Request<'_>,
        seconds: f32,
        allow_existing: bool,
    ) -> Res<Response> {
        self.apply_inner(req, seconds, allow_existing, false, None)
    }
    pub fn discard_draft(&mut self) {
        self.draft = None
    }
    pub fn apply_mcp(
        &mut self,
        req: Request<'_>,
        seconds: f32,
        allow_existing: bool,
        end: Option<f32>,
    ) -> Res<Response> {
        self.apply_inner(req, seconds, allow_existing, true, end.map(Sheet::Timing))
    }
    pub fn apply_quick(&mut self, mut req: Request<'_>, allow_existing: bool) -> Res<Response> {
        req.preview = Some((320, 256, 32., 22.));
        self.apply_inner(req, 0., allow_existing, true, Some(Sheet::Quick))
    }
    pub fn apply_review(
        &mut self,
        req: Request<'_>,
        allow_existing: bool,
        spec: &str,
    ) -> Res<Response> {
        self.apply_inner(
            req,
            0.,
            allow_existing,
            true,
            Some(Sheet::Review(spec.into())),
        )
    }
    pub fn apply_model(&mut self, req: Request<'_>, allow_existing: bool) -> Res<Response> {
        self.apply_inner(req, 0., allow_existing, true, Some(Sheet::Model))
    }
    pub fn apply_material(&mut self, req: Request<'_>, allow_existing: bool) -> Res<Response> {
        self.apply_inner(req, 0., allow_existing, true, Some(Sheet::Material))
    }
    pub fn apply_saved_view(&mut self, req: Request<'_>, allow_existing: bool) -> Res<Response> {
        self.apply_inner(req, 0., allow_existing, true, Some(Sheet::Saved))
    }
    pub fn apply_camera(
        &mut self,
        req: Request<'_>,
        allow_existing: bool,
        eye: [f32; 3],
        target: [f32; 3],
        fov: f32,
    ) -> Res<Response> {
        self.apply_inner(
            req,
            0.,
            allow_existing,
            true,
            Some(Sheet::Camera(eye, target, fov)),
        )
    }
    fn apply_inner(
        &mut self,
        req: Request<'_>,
        seconds: f32,
        allow_existing: bool,
        mcp: bool,
        sheet: Option<Sheet>,
    ) -> Res<Response> {
        let raw = req.code.trim();
        let first = raw.split_whitespace().next();
        let trial = first == Some("trial");
        if trial {
            self.discard_draft()
        }
        if !seconds.is_finite() || seconds < 0. {
            return Err("preview time must be finite and nonnegative".into());
        }
        if req.code.len() > 65536 {
            return Err("code exceeds 64 KiB".into());
        }
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.path.with_extension("forge.lock"))
            .map_err(err)?;
        lock.try_lock().map_err(|_| "document busy, retry")?;
        let source = read(&self.path)?;
        if source != self.source {
            self.discard_draft();
            self.baseline = None;
            self.last_preview = None;
            self.scene = compile(&self.path, &source)?;
            self.revision = revision(&source);
            self.source.clone_from(&source);
            self.command_count = None;
        }
        let start = mcp && first == Some("start");
        let accepting = mcp && first == Some("accept");
        let expanded;
        let code = if accepting {
            let token = raw[6..].trim();
            let draft = self.draft.as_ref().filter(|d| d.token == token).ok_or(
                "draft missing, stale or superseded. Review the current revision and retry trial",
            )?;
            if req.replace {
                return Err("accept cannot replace a project".into());
            }
            draft.code.as_str()
        } else if trial || start {
            if start && self.has_work() {
                return Err(if allow_existing {
                    format!(
                        "rev={} start needs a blank project. Use a regular batch for this confirmed project.",
                        self.revision
                    )
                } else {
                    self.ask()
                });
            }
            let body = raw[5..].trim();
            if req.replace
                || body.is_empty()
                || matches!(
                    body.split_whitespace().next(),
                    Some(
                        "undo"
                            | "clear"
                            | "source"
                            | "workspace"
                            | "studio"
                            | "uvkit"
                            | "frames"
                            | "trace"
                            | "lod"
                            | "shots"
                            | "build"
                            | "export"
                            | "start"
                            | "trial"
                            | "accept"
                    )
                )
            {
                return Err(
                    "trial or start needs a scene batch without replace or session commands".into(),
                );
            }
            if start {
                expanded = format!("{body}\nrequire");
                expanded.as_str()
            } else {
                body
            }
        } else {
            raw
        };
        if req.replace && matches!(code, "clear" | "undo") {
            return Err("do not combine replace with undo or clear".into());
        }
        let special = matches!(code, "undo" | "clear") || req.replace;
        if (special || req.revision.is_some()) && req.revision != Some(self.revision.as_str()) {
            return Err(format!(
                "need current rev={} for this edit, inspect before retrying",
                self.revision
            ));
        }
        // A geometry-only draft can reuse a cached panel, painted atlas or PBR
        // map. Replay saved PNG dependencies before checking the draft digest.
        // Keep the refreshed base for the next trial if the artwork changed.
        if accepting && self.source.contains(".png") {
            let fresh = match compile(&self.path, &self.source) {
                Ok(scene) => scene,
                Err(why) => {
                    self.discard_draft();
                    return Err(format!(
                        "draft artwork changed or missing. Restore the images and retry trial. {why}"
                    ));
                }
            };
            if fresh.artwork_digest().as_ref() != self.scene.artwork_digest().as_ref() {
                self.discard_draft();
                self.baseline = None;
                self.last_preview = None;
                self.scene = fresh;
                return Err("draft artwork changed. Retry trial to review the new images".into());
            }
        }
        let dir = parent(&self.path);
        let mut text = String::new();
        let mut update = None;
        let mut appended = None;
        if code == "undo" {
            let (pos, _) = self
                .source
                .rmatch_indices(SEPARATOR)
                .find(|&(i, _)| i == 0 || self.source.as_bytes()[i - 1] == b'\n')
                .ok_or("no appended batch to undo")?;
            let mut previous = &self.source[..pos];
            if self.source[pos + SEPARATOR.len()..].starts_with(NO_EOL) {
                previous = previous.strip_suffix('\n').unwrap_or(previous);
            }
            update = Some((compile(&self.path, previous)?, previous.to_string()));
        } else if code == "clear" {
            update = Some((Scene::default(), String::new()));
        } else if matches!(
            code.split_whitespace().next(),
            Some("studio" | "uvkit" | "frames" | "trace" | "lod" | "shots" | "build" | "export")
        ) {
            if req.replace || req.preview.is_some() {
                return Err("output command must be alone".into());
            }
            let words = code.split_whitespace().collect::<Vec<_>>();
            if let ["build", name, _] = words[..]
                && self
                    .path
                    .file_name()
                    .is_some_and(|n| n.eq_ignore_ascii_case(std::ffi::OsStr::new(name)))
            {
                return Err("build needs a different project name".into());
            }
            text = delivery::session(&self.scene, dir, &words)?;
        } else if code == "workspace" {
            if req.replace || req.preview.is_some() {
                return Err("workspace must be alone".into());
            }
            text = serde_json::json!({
                "scene": std::path::absolute(&self.path).map_err(err)?,
                "launcher": crate::update::launcher(),
                "version": env!("CARGO_PKG_VERSION"),
            })
            .to_string();
        } else if code == "source" || code.starts_with("source ") {
            if req.replace {
                return Err("source is read only".into());
            }
            let offset = code[6..].trim();
            let offset = if offset.is_empty() {
                0
            } else {
                offset
                    .parse::<usize>()
                    .map_err(|_| "expected command offset")?
            };
            let mut rows = commands(&self.source).skip(offset).peekable();
            for _ in 0..24 {
                let Some(row) = rows.next() else { break };
                if !text.is_empty() {
                    text.push(';')
                }
                text += row;
            }
            if text.is_empty() {
                text = "(empty)".into()
            }
            if rows.peek().is_some() {
                text += " ..."
            }
            if text.len() > 32768 {
                return Err("source page too large, read file locally".into());
            }
        } else {
            let empty = Scene::default();
            let base = if req.replace { &empty } else { &self.scene };
            let (s, log, answer) = base.batch(code, dir)?;
            text = answer;
            if let Some(scene) = s {
                // A normal edit appends to an unchanged prefix. Reuse the buffer
                // just read under the lock and scan only the appended commands.
                let mut new = if req.replace { String::new() } else { source };
                let previous = if req.replace {
                    0
                } else {
                    *self
                        .command_count
                        .get_or_insert_with(|| commands(&self.source).count())
                };
                let count = previous + commands(&log).count();
                new.reserve(log.len() + SEPARATOR.len() + NO_EOL.len() + 2);
                let needs_newline = !new.is_empty() && !new.ends_with('\n');
                if needs_newline {
                    new.push('\n');
                }
                new += SEPARATOR;
                if needs_newline {
                    new += NO_EOL;
                }
                new += &log;
                new.push('\n');
                if new.len() > MAX || count > crate::scene::MAX_COMMANDS {
                    return Err(
                        "scene history exceeds 4 MiB or 65536 commands, compact with replace"
                            .into(),
                    );
                }
                if !req.replace {
                    appended = Some(count);
                }
                update = Some((scene, new))
            } else if req.replace || start {
                return Err("start or replace needs edits".into());
            }
        }
        if !trial && update.is_some() && !allow_existing && self.has_work() {
            return Err(self.ask());
        }
        let saved = !trial && update.is_some();
        let scene = update.as_ref().map(|a| &a.0).unwrap_or(&self.scene);
        if accepting
            && self.draft.as_ref().unwrap().artwork.as_ref() != scene.artwork_digest().as_ref()
        {
            self.discard_draft();
            return Err("draft artwork changed. Retry trial to review the new images".into());
        }
        // Only cache a committed render. Comparison sheets also read a
        // reference file and report a delta, so always recompute those.
        let key = req
            .preview
            .filter(|_| !trial && !matches!(sheet, Some(Sheet::Review(_))))
            .map(|frame| PreviewKey {
                frame,
                time: seconds,
                sheet: sheet.clone(),
            });
        let cached = self
            .last_preview
            .as_ref()
            .filter(|(k, _)| !saved && Some(k) == key.as_ref());
        let png = if let Some((_, image)) = cached {
            Some(image.clone())
        } else {
            req.preview
                .map(|(w, h, az, el)| match sheet {
                    Some(Sheet::Review(spec)) => {
                        let (name, file) = spec
                            .split_once(':')
                            .map_or((spec.as_str(), None), |(n, f)| (n, Some(f)));
                        let reference = file
                            .map(|s| crate::surface::read_texture(dir, s))
                            .transpose()?;
                        let (png, report) = view::comparison(
                            &self.scene,
                            scene,
                            name,
                            reference.as_ref(),
                            &mut self.baseline,
                        )?;
                        text += &format!(
                            "\n{report} {} {}",
                            scene.differences(&self.scene),
                            scene.check(crate::scene::MAX_TRIS)
                        );
                        Ok(png)
                    }
                    Some(Sheet::Quick) => view::quick(scene),
                    Some(Sheet::Model) => view::model_sheet(scene),
                    Some(Sheet::Material) => view::material_sheet(scene),
                    Some(Sheet::Saved) => {
                        let (eye, target, fov) = scene
                            .viewpoint()
                            .ok_or("set viewpoint first. See help camera")?;
                        view::render_camera(scene, seconds, w, h, eye, target, fov)
                    }
                    Some(Sheet::Camera(eye, target, fov)) => {
                        view::render_camera(scene, seconds, w, h, eye, target, fov)
                    }
                    Some(Sheet::Timing(end)) => view::timing_sheet(scene, seconds, end, az, el),
                    None => view::render_scene(scene, seconds, w, h, az, el),
                })
                .transpose()?
        };
        let remember = cached.is_none();
        let notes = if mcp && update.is_some() {
            scene.craft_notes()
        } else {
            vec![]
        };
        if trial {
            let hint = if mcp && update.is_some() && (allow_existing || !self.has_work()) {
                // A previous response from the same base revision must never select a newer trial.
                use ring::rand::SecureRandom;
                let mut nonce = [0; 8];
                ring::rand::SystemRandom::new()
                    .fill(&mut nonce)
                    .map_err(|_| "could not generate a draft ID")?;
                let token = format!("{:016x}", u64::from_be_bytes(nonce));
                self.draft = Some(Draft {
                    token: token.clone(),
                    code: code.to_string(),
                    artwork: scene.artwork_digest(),
                });
                format!(" accept {token}")
            } else {
                String::new()
            };
            text = format!("trial (unsaved) {}{hint}\n{text}", scene.stats());
        } else if let Some((scene, new)) = update {
            if read(&self.path)? != self.source {
                return Err("document changed externally, retry".into());
            }
            write_atomic(&self.path, new.as_bytes(), true)?;
            self.discard_draft();
            self.command_count = appended;
            self.revision = if appended.is_some() {
                let prefix =
                    u64::from_str_radix(&self.revision, 16).expect("internal FNV revision");
                extend_revision(prefix, &new[self.source.len()..])
            } else {
                revision(&new)
            };
            self.source = new;
            self.baseline = None;
            self.last_preview = None;
            self.scene = scene;
        }
        if remember
            && let (Some(key), Some(bytes)) = (key, &png)
            && bytes.len() <= 1024 * 1024
        {
            self.last_preview = Some((key, bytes.clone()));
        }
        if text.is_empty() {
            text = self.scene.stats();
        }
        for note in notes {
            text.push_str("\nTip: ");
            text.push_str(&note);
        }
        Ok(Response {
            saved,
            text: format!("rev={} {text}", self.revision),
            png,
        })
    }
}

//! Single-document session. The MCP process retains a compiled scene. Other
//! clients coordinate via an advisory lock and atomic file replacement.
pub(crate) mod assets;
mod history;
use crate::operation as job;
use crate::scene::mend::{Mark, commands};
use crate::scene::script::{self, Script};
use crate::{Scene, delivery, view};
use assets::Assets;
use history::{History, Meta};
use std::sync::Arc;
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};
type Res<T> = Result<T, String>;
pub(crate) const MAX: usize = 4 * 1024 * 1024;
const SEPARATOR: &str = "// forge:batch\n";
const NO_EOL: &str = "// forge:no-eol\n";
#[doc(hidden)]
#[derive(Clone, Debug, PartialEq)]
pub enum Preview {
    Quick,
    Review(String),
    Inspect(String),
    Marks,
    Changed,
    Beside(String),
    Moments(String),
    Final,
    /// Front, back and close-ups in one picture.
    Photos,
    /// Close-ups of named parts.
    Near(String),
    Draft(String),
    Photo(String),
    Icon(String),
    Model,
    Material,
    Saved,
    Camera([f32; 3], [f32; 3], f32),
    Timing(f32),
}
/// Put what a picture says about itself into the reply.
fn told(text: &mut String, (png, note): (Vec<u8>, String)) -> Result<Vec<u8>, String> {
    *text += &format!("\n{note}");
    Ok(png)
}
// Only the last successful draft lives in this connection. Keep the commands,
// not another potentially multi-million-triangle scene or a second texture set.
struct Draft {
    token: String,
    code: String,
    names: script::Names,
    artwork: ring::digest::Digest,
}
// A batch that failed. The client corrects single commands by number and
// everything else is taken from here.
struct Partial {
    token: String,
    commands: Vec<String>,
    failed: usize,
    revision: String,
    // The batch began with start, so its automatic require still applies.
    start: bool,
    trial: bool,
    marks: Vec<Mark>,
}
impl Partial {
    /// `#14 CMD;CMD;#31 CMD` replaces single commands and `#40` alone drops
    /// one. Without a number, the text replaces the failed command and all
    /// that followed it. Also tells the number of the first that changed.
    fn corrected(&self, fixes: &str) -> Res<(String, usize)> {
        let mut fixes = commands(fixes).peekable();
        if !fixes.peek().is_some_and(|c| c.starts_with('#')) {
            let kept = self.commands[..self.failed - 1].iter().map(String::as_str);
            let all = kept.chain(fixes).collect::<Vec<_>>().join(";\n");
            return Ok((all, self.failed));
        }
        let mut changed: std::collections::BTreeMap<usize, Vec<&str>> = Default::default();
        let mut at = 0;
        for fix in fixes {
            let fix = if let Some(rest) = fix.strip_prefix('#') {
                let (n, cmd) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
                // #+ adds to the end, like the number after the last.
                let end = self.commands.len() + 1;
                let more = n == "+";
                at = (if more { Some(end) } else { n.parse().ok() })
                    // One past the end adds to the batch.
                    .filter(|n| (1..=end).contains(n))
                    .ok_or_else(|| {
                        format!(
                            "#{n:.12} is not a command of this batch, use 1..{}",
                            self.commands.len()
                        )
                    })?;
                if more {
                    changed.entry(at).or_default();
                } else if changed.insert(at, vec![]).is_some() {
                    return Err(format!("#{at} is corrected twice"));
                }
                cmd.trim()
            } else {
                fix
            };
            if !fix.is_empty() {
                changed.get_mut(&at).unwrap().push(fix);
            }
        }
        let first = *changed.keys().next().unwrap();
        let all = self.commands.iter().enumerate();
        let all = all.flat_map(|(i, cmd)| changed.remove(&(i + 1)).unwrap_or(vec![cmd]));
        let mut all = all.collect::<Vec<_>>();
        all.extend(changed.into_values().flatten());
        Ok((all.join(";\n"), first))
    }
}
#[derive(PartialEq)]
struct PreviewKey {
    frame: (u32, u32, f32, f32),
    time: f32,
    sheet: Option<Preview>,
}
pub struct Session {
    last_preview: Option<(PreviewKey, Vec<u8>)>,
    // A second bounded PNG, never a copy of a trial scene. Exact body and
    // camera only. Invalidate with the base scene and on external reloads.
    trial_preview: Option<(String, (PreviewKey, Vec<u8>))>,
    draft: Option<Draft>,
    // The last failed batches, newest first.
    partial: Vec<Partial>,
    // What earlier batches called by a name.
    names: script::Names,
    // Surfaces of the last failed or trial batch. Its successor needs them.
    baked: crate::scene::Surfaces,
    baseline: Option<(String, Vec<u32>)>,
    path: PathBuf,
    source: String,
    scene: Arc<Scene>,
    meta: Meta,
    history: History,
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
// Compare every byte under the document lock. Never let same-size edits or
// a coarse file timestamp fool the revision check. Avoid allocating another
// multi-megabyte String for queries and the second pre-commit check.
fn unchanged(path: &Path, expected: &str) -> Res<bool> {
    match path.symlink_metadata() {
        Ok(m) if m.is_file() && m.len() <= MAX as u64 => {
            if m.len() != expected.len() as u64 {
                return Ok(false);
            }
            let mut file = fs::File::open(path).map_err(err)?;
            let mut buf = [0u8; 8192];
            for block in expected.as_bytes().chunks(buf.len()) {
                let temp = &mut buf[..block.len()];
                if let Err(e) = file.read_exact(temp) {
                    if e.kind() == std::io::ErrorKind::UnexpectedEof {
                        return Ok(false);
                    }
                    return Err(err(e));
                }
                if block != temp {
                    return Ok(false);
                }
            }
            Ok(file.read(&mut buf[..1]).map_err(err)? == 0)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(expected.is_empty()),
        _ => Err("scene must be a regular UTF-8 file <=4 MiB".into()),
    }
}

fn committed(source: &str, prefix: &str, marker: Option<&str>) -> Res<Option<String>> {
    let Some((start, _)) = source
        .rmatch_indices(prefix)
        .find(|&(i, _)| i == 0 || source.as_bytes()[i - 1] == b'\n')
    else {
        return Ok(None);
    };
    let end = start + prefix.len() + 64 + 1;
    let Some(line) = source.get(start..end).filter(|line| {
        line.ends_with('\n')
            && line[prefix.len()..prefix.len() + 64]
                .bytes()
                .all(|b| b.is_ascii_hexdigit())
    }) else {
        return Ok(None);
    };
    if marker.is_some_and(|tag| tag != line) {
        return Err("op_id conflict with a saved operation".into());
    }
    Ok(Some(revision(&source[..end])))
}
pub fn compile(path: &Path, source: &str) -> Res<Scene> {
    Scene::replay(source, parent(path))
}
/// Compile generator output as one new project. No commands reach the
/// connected scene. Only the replayable edit log is published.
pub fn build(path: &Path, input: impl Read) -> Res<String> {
    if path.extension().and_then(|s| s.to_str()) != Some("forge") {
        return Err("new project must end in .forge".into());
    }
    let mut raw = Vec::new();
    input
        .take(MAX as u64 + 1)
        .read_to_end(&mut raw)
        .map_err(err)?;
    if raw.len() > MAX {
        return Err("project input exceeds 4 MiB".into());
    }
    let code = String::from_utf8(raw).map_err(|e| e.to_string())?;
    let code = crate::scene::mend::joined(&code);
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

fn nonce() -> Option<String> {
    use ring::rand::SecureRandom;
    let mut bytes = [0; 8];
    ring::rand::SystemRandom::new().fill(&mut bytes).ok()?;
    Some(format!("{:016x}", u64::from_be_bytes(bytes)))
}
/// Split a request that edits, writes files and finishes the task into calls
/// that run one after another. Anything else stays in one piece.
pub fn steps(code: &str) -> Vec<String> {
    let code = &*crate::scene::mend::joined(code);
    let mut out: Vec<(bool, String)> = Vec::new();
    for cmd in commands(code) {
        let op = cmd.split_whitespace().next().unwrap_or_default();
        let alone = is_output_command(op) || matches!(cmd, "done" | "cancel");
        match out.last_mut().filter(|last| !alone && !last.0) {
            Some((_, batch)) => *batch += &format!(";\n{cmd}"),
            None => out.push((alone, cmd.into())),
        }
    }
    let last = out.len().saturating_sub(1);
    let ends = |s: &str| matches!(s, "done" | "cancel");
    if out.len() < 2 || out[..last].iter().any(|s| ends(&s.1)) || out[0].1.starts_with("trial") {
        return vec![code.into()];
    }
    out.into_iter().map(|s| s.1).collect()
}
/// Whether a step only writes files or ends the task.
pub fn stands_alone(step: &str) -> bool {
    let op = step.split_whitespace().next().unwrap_or_default();
    is_output_command(op) || matches!(step, "done" | "cancel")
}
fn is_output_command(op: &str) -> bool {
    matches!(
        op,
        "deliver"
            | "texkit"
            | "examine"
            | "viewkit"
            | "ship"
            | "bodysheet"
            | "motionlod"
            | "reference"
            | "photo"
            | "film"
            | "icon"
            | "studio"
            | "uvkit"
            | "frames"
            | "trace"
            | "lod"
            | "shots"
            | "build"
            | "export"
    )
}

/// Files this process wrote, with the size and time they had then.
type Written = std::collections::HashMap<PathBuf, (u64, std::time::SystemTime)>;
static WRITTEN: std::sync::Mutex<Option<Written>> = std::sync::Mutex::new(None);

fn written(path: &Path) -> Option<(u64, std::time::SystemTime)> {
    let m = path.symlink_metadata().ok().filter(|m| m.is_file())?;
    Some((m.len(), m.modified().ok()?))
}
/// Whether an export or a picture may go here. It never replaces a file of
/// someone else, only one that this process wrote and nobody changed since.
/// Tells whether there is one.
pub fn vacant(path: &Path) -> Res<bool> {
    if path.symlink_metadata().is_err() {
        return Ok(false);
    }
    let all = WRITTEN.lock().unwrap_or_else(|e| e.into_inner());
    let known = all.as_ref().and_then(|all| all.get(path));
    if known.is_some() && known == written(path).as_ref() {
        return Ok(true);
    }
    Err(format!(
        "{} exists and is not from this session. Choose an unused name",
        path.file_name().unwrap_or_default().to_string_lossy()
    ))
}
/// Publish an export or a picture.
pub fn publish(path: &Path, bytes: &[u8]) -> Res<()> {
    write_atomic(path, bytes, vacant(path)?)?;
    if let Some(now) = written(path) {
        let mut all = WRITTEN.lock().unwrap_or_else(|e| e.into_inner());
        all.get_or_insert_default().insert(path.to_owned(), now);
    }
    Ok(())
}

pub fn write_atomic(path: &Path, bytes: &[u8], replace: bool) -> Res<()> {
    write_atomic_parts(path, &[bytes], replace)
}

fn write_atomic_parts(path: &Path, parts: &[&[u8]], replace: bool) -> Res<()> {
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
    job::checkpoint()?;
    let (temp, mut file) = {
        let mut attempt = 0;
        loop {
            let temp = crate::parse::temp_path(parent(path), ".forge", ".tmp");
            match options.open(&temp) {
                Ok(f) => break (temp, f),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && attempt < 8 => {
                    attempt += 1;
                }
                Err(e) => return Err(err(e)),
            }
        }
    };
    let result = (|| {
        for chunk in parts {
            file.write_all(chunk).map_err(err)?;
        }
        file.sync_all().map_err(err)?;
        drop(file);
        job::stage("publish");
        job::checkpoint()?;
        if replace {
            fs::rename(&temp, path).map_err(err)
        } else {
            match fs::hard_link(&temp, path) {
                Ok(()) => Ok(()),
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::Unsupported | std::io::ErrorKind::PermissionDenied
                    ) && !path.try_exists().unwrap_or(true) =>
                {
                    // Fallback for non-hardlink filesystems (FAT32, exFAT, FUSE).
                    let mut direct = OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(path)
                        .map_err(err)?;
                    let write_res = (|| {
                        for chunk in parts {
                            direct.write_all(chunk)?;
                        }
                        direct.sync_all()
                    })();
                    if let Err(we) = write_res {
                        drop(direct);
                        let _ = fs::remove_file(path);
                        return Err(err(we));
                    }
                    Ok(())
                }
                Err(e) => Err(err(e)),
            }
        }
    })();
    if !replace || result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}
impl Session {
    pub fn open(path: &Path) -> Res<Self> {
        if path.extension().and_then(|v| v.to_str()) != Some("forge") {
            return Err("scene path must end .forge".into());
        }
        let source = read(path)?;
        let (scene, assets) = Assets::compile(path, &source)?;
        let scene = Arc::new(scene);
        Ok(Self {
            last_preview: None,
            trial_preview: None,
            draft: None,
            partial: vec![],
            names: Default::default(),
            baked: Vec::new(),
            baseline: None,
            path: path.into(),
            meta: Meta {
                revision: revision(&source),
                count: None,
                assets,
            },
            history: History::default(),
            source,
            scene,
        })
    }
    pub fn scene(&self) -> &Scene {
        &self.scene
    }
    pub fn revision(&self) -> &str {
        &self.meta.revision
    }
    /// A cached receipt records a past result. Avoid claiming its project
    /// revision is current after an edit from another process.
    #[doc(hidden)]
    pub fn checked_revision(&self) -> Res<&str> {
        if !unchanged(&self.path, &self.source)? {
            return Err("document changed externally, read workspace before retrying".into());
        }
        Ok(self.revision())
    }
    pub fn apply(&mut self, req: Request<'_>) -> Res<Response> {
        self.apply_inner(req, 0., true, false, None)
    }
    pub fn has_work(&self) -> bool {
        !self.source.trim().is_empty()
    }
    fn ask(&self) -> String {
        format!(
            "rev={} project=ask Existing project {:?}. Ask the user whether to continue this project or start a new one. Wait for their answer. Then send project continue with rev, or project new.",
            self.meta.revision,
            self.path.file_name().unwrap_or_default()
        )
    }
    pub fn discard_draft(&mut self) {
        self.draft = None
    }
    #[doc(hidden)]
    pub fn apply_preview(
        &mut self,
        mut req: Request<'_>,
        seconds: f32,
        allow_existing: bool,
        sheet: Option<Preview>,
    ) -> Res<Response> {
        match &sheet {
            Some(Preview::Quick) => req.preview = Some((320, 256, 32., 22.)),
            Some(Preview::Draft(_) | Preview::Photo(_)) => req.preview = Some((640, 512, 32., 22.)),
            Some(Preview::Timing(_)) | None => {}
            Some(_) if req.preview.is_none() => req.preview = Some((640, 512, 32., 22.)),
            Some(_) => {}
        }
        self.apply_inner(req, seconds, allow_existing, true, sheet)
    }
    pub fn apply_mcp(
        &mut self,
        req: Request<'_>,
        seconds: f32,
        allow_existing: bool,
        end: Option<f32>,
    ) -> Res<Response> {
        self.apply_preview(req, seconds, allow_existing, end.map(Preview::Timing))
    }
    pub fn apply_quick(&mut self, req: Request<'_>, allow_existing: bool) -> Res<Response> {
        self.apply_preview(req, 0., allow_existing, Some(Preview::Quick))
    }
    pub fn apply_draft_view(
        &mut self,
        req: Request<'_>,
        allow_existing: bool,
        spec: &str,
    ) -> Res<Response> {
        self.apply_preview(req, 0., allow_existing, Some(Preview::Draft(spec.into())))
    }
    pub fn apply_inspection(
        &mut self,
        req: Request<'_>,
        allow_existing: bool,
        spec: &str,
    ) -> Res<Response> {
        self.apply_preview(req, 0., allow_existing, Some(Preview::Inspect(spec.into())))
    }
    pub fn apply_camera(
        &mut self,
        req: Request<'_>,
        allow_existing: bool,
        eye: [f32; 3],
        target: [f32; 3],
        fov: f32,
    ) -> Res<Response> {
        self.apply_preview(
            req,
            0.,
            allow_existing,
            Some(Preview::Camera(eye, target, fov)),
        )
    }
    /// Remember a failed batch and tell the client how to correct it. Nothing
    /// reaches the scene until all of it works.
    fn keep(
        &mut self,
        code: &str,
        failed: &[usize],
        start: bool,
        trial: bool,
        error: &str,
        marks: Vec<Mark>,
    ) -> String {
        let mut commands: Vec<_> = commands(code).map(str::to_owned).collect();
        if start {
            // Added again with the corrected batch.
            commands.pop();
        }
        let others = commands.len().saturating_sub(1);
        // A single command is as short as its correction.
        let Some(token) = (others > 0).then(nonce).flatten() else {
            return error.into();
        };
        let mut hint = crate::scene::mend::earlier(&commands, failed);
        if !hint.is_empty() {
            hint = format!("\nearlier: {hint}");
        }
        let failed = failed[0].min(commands.len());
        self.partial.truncate(3);
        // One of them at most is worth the memory.
        for old in &mut self.partial {
            old.marks = vec![];
        }
        self.partial.insert(
            0,
            Partial {
                token: token.clone(),
                commands,
                failed,
                revision: self.meta.revision.clone(),
                start,
                trial,
                marks,
            },
        );
        format!(
            "{error}{hint}\nresume={token} (nothing saved yet, the other commands are kept). Send only corrections by number: resume {token} #{failed} FIXED_COMMAND;#N ..."
        )
    }
    fn apply_inner(
        &mut self,
        req: Request<'_>,
        seconds: f32,
        allow_existing: bool,
        mcp: bool,
        sheet: Option<Preview>,
    ) -> Res<Response> {
        job::stage("parse");
        job::checkpoint()?;
        let whole = crate::scene::mend::joined(req.code.trim());
        let mut raw = &*whole;
        // Replacing everything is a start already.
        if let Some(rest) = raw.strip_prefix("start ").filter(|_| mcp && req.replace) {
            raw = rest.trim_start();
        }
        let first = raw.split_whitespace().next();
        // A trial is never saved, wherever the word stands in the batch.
        let mut trial = first == Some("trial")
            || mcp && commands(raw).any(|c| c.split_whitespace().next() == Some("trial"));
        if !seconds.is_finite() || seconds < 0. {
            return Err("preview time must be finite and nonnegative".into());
        }
        if req.code.len() > 65536 {
            return Err("code exceeds 64 KiB".into());
        }
        job::stage("revision");
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.path.with_extension("forge.lock"))
            .map_err(err)?;
        lock.try_lock().map_err(|_| "document busy, retry")?;
        if !unchanged(&self.path, &self.source)? {
            let source = read(&self.path)?;
            job::cache(false);
            self.discard_draft();
            self.baseline = None;
            self.last_preview = None;
            self.trial_preview = None;
            self.history = History::default();
            let (scene, assets) = Assets::compile(&self.path, &source)?;
            self.scene = Arc::new(scene);
            self.meta.assets = assets;
            self.meta.revision = revision(&source);
            self.source = source;
            self.meta.count = None;
        }
        let marker = job::marker();
        if let Some(tag) = marker.as_deref() {
            let prefix = tag
                .len()
                .checked_sub(65)
                .and_then(|n| tag.get(..n))
                .filter(|s| s.starts_with("// forge:operation "))
                .ok_or("invalid operation marker")?;
            if let Some(rev) = committed(&self.source, prefix, Some(tag))? {
                return Ok(Response {
                    saved: false,
                    png: None,
                    text: format!(
                        "rev={} replayed=true committed_rev={rev}",
                        self.meta.revision
                    ),
                });
            }
        }
        let mut start = mcp && first == Some("start");
        let accepting = mcp && first == Some("accept");
        let resuming = mcp && first == Some("resume");
        let mut marks = vec![];
        let mut corrected = None;
        let mut names = self.names.clone();
        let expanded;
        let code = if resuming {
            // Compare after the reload above. The document may have changed on disk.
            let rest = raw["resume".len()..].trim_start();
            let (token, tail) = rest
                .split_once(|c: char| c.is_whitespace() || c == ';')
                .unwrap_or((rest, ""));
            if req.replace || commands(tail).next().is_none() {
                return Err(
                    "resume TOKEN needs the fixed command and everything after it, without replace"
                        .into(),
                );
            }
            let partial = self
                .partial
                .iter()
                .find(|p| p.token == token.trim() && p.revision == self.meta.revision)
                .ok_or(
                    "resume token missing, already used, or the document changed. Resend the complete batch.",
                )?;
            (start, trial) = (partial.start, partial.trial);
            let (all, first) = partial.corrected(tail)?;
            expanded = all + if start { "\nrequire" } else { "" };
            corrected = Some(first);
            marks = partial.marks.clone();
            if expanded.len() > 65536 {
                return Err("code exceeds 64 KiB".into());
            }
            expanded.as_str()
        } else if accepting {
            let token = raw[6..].trim();
            let draft = self.draft.as_ref().filter(|d| d.token == token).ok_or(
                "draft missing, stale or superseded. Review the current revision and retry trial",
            )?;
            if req.replace {
                return Err("accept cannot replace a project".into());
            }
            names = draft.names.clone();
            expanded = draft.code.clone();
            expanded.as_str()
        } else if first == Some("trial") || start {
            // In a confirmed project the batch adds to what is there.
            if start && self.has_work() && !allow_existing {
                return Err(self.ask());
            }
            let body = raw[5..].trim();
            // The word stands for the commands, and some send it as well.
            let body = match body.split_once(|c: char| c.is_whitespace() || c == ';') {
                Some((word, rest)) if word.eq_ignore_ascii_case("batch") => rest.trim(),
                // Both words at once: a try from scratch is a try.
                Some(("start", rest)) if !start => rest.trim(),
                _ => body,
            };
            if req.replace
                || body.is_empty()
                || body.split_whitespace().next().is_some_and(|op| {
                    is_output_command(op)
                        || matches!(
                            op,
                            "undo"
                                | "redo"
                                | "clear"
                                | "source"
                                | "changes"
                                | "receipt"
                                | "workspace"
                                | "start"
                                | "trial"
                                | "accept"
                                | "resume"
                        )
                })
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
        if req.replace && matches!(code, "clear" | "undo" | "redo") {
            return Err("do not combine replace with undo, redo or clear".into());
        }
        let special = matches!(code, "undo" | "redo" | "clear") || req.replace;
        if (special || req.revision.is_some()) && req.revision != Some(self.meta.revision.as_str())
        {
            return Err(format!(
                "need current rev={} for this edit, inspect before retrying",
                self.meta.revision
            ));
        }
        // A geometry-only draft can reuse a cached panel, painted atlas or PBR
        // map. Replay only if sidecar bytes changed or tracking was uncertain.
        // Keep the refreshed base for the next trial if the artwork changed.
        if accepting && !self.meta.assets.valid(&self.path) {
            job::stage("replay_artwork");
            let (fresh, assets) = match Assets::compile(&self.path, &self.source) {
                Ok(scene) => scene,
                Err(why) => {
                    self.discard_draft();
                    return Err(format!(
                        "draft artwork changed or missing. Restore the images and retry trial. {why}"
                    ));
                }
            };
            self.meta.assets = assets;
            if fresh.artwork_digest().as_ref() != self.scene.artwork_digest().as_ref() {
                self.discard_draft();
                self.baseline = None;
                self.last_preview = None;
                self.trial_preview = None;
                self.scene = Arc::new(fresh);
                self.history = History::default();
                return Err("draft artwork changed. Retry trial to review the new images".into());
            }
        }
        if trial {
            self.discard_draft()
        }
        // From here on there are only plain commands.
        let written = code;
        names.see(&self.scene, req.replace);
        let script = match script::unfold(written, &mut names) {
            Ok(script) => script,
            Err(wrong) => {
                let (failed, lines): (Vec<_>, Vec<_>) = wrong.into_iter().unzip();
                let told = lines.join("\n");
                if req.replace || !mcp {
                    return Err(told);
                }
                return Err(self.keep(written, &failed, start, trial, &told, vec![]));
            }
        };
        if let Some(first) = corrected {
            // States from before the first correction still hold.
            let same = script.as_ref().map_or(first - 1, |s| s.before(first));
            marks.retain(|m: &Mark| m.done <= same);
        }
        let plain = script.as_ref().map(|s| s.code.clone());
        let code = plain.as_deref().unwrap_or(written);
        let dir = parent(&self.path);
        job::stage("evaluate");
        let mut text = String::new();
        let mut shown = None;
        let mut update = None;
        let mut appended = None;
        let mut restored = None;
        let mut assets = Assets::default();
        let mut touched_assets = false;
        let code_first = code.split_whitespace().next();
        if matches!(code, "undo" | "redo") {
            let (scene, new, meta) =
                self.history
                    .restore(&self.path, self.source.clone(), code == "redo")?;
            restored = Some(meta);
            update = Some((scene, new));
        } else if code == "clear" {
            update = Some((Arc::default(), String::new()));
        } else if code_first.is_some_and(is_output_command) {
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
            job::stage("export");
            job::checkpoint()?;
            text = if matches!(
                words[0],
                "texkit"
                    | "viewkit"
                    | "ship"
                    | "deliver"
                    | "examine"
                    | "bodysheet"
                    | "motionlod"
                    | "reference"
                    | "photo"
                    | "film"
                    | "icon"
            ) {
                let told = self.scene.design_output(&words, dir)?;
                // Send the picture along, so nobody has to open the file.
                if mcp && matches!(words[0], "photo" | "icon") {
                    let file = words.iter().find(|w| w.ends_with(".png"));
                    shown = file.and_then(|f| crate::media::glance(&dir.join(f), 960));
                }
                told
            } else {
                delivery::session(&self.scene, dir, &words)?
            };
        } else if first == Some("changes") {
            if req.preview.is_some() || req.replace {
                return Err("changes is a standalone query".into());
            }
            let mut opts = code.split_whitespace().skip(1).peekable();
            let token = opts.next_if(|s| s.starts_with('@')).map(|s| &s[1..]);
            let offset: usize = opts
                .next()
                .unwrap_or("0")
                .parse()
                .map_err(|_| "bad changes offset")?;
            let limit: usize = opts
                .next()
                .unwrap_or("32")
                .parse()
                .map_err(|_| "bad changes page size")?;
            if !(1..=128).contains(&limit) || opts.next().is_some() {
                return Err("changes [@token] [offset [limit=1..128]]".into());
            }
            // Re-evaluate only on explicit request. Never retain a full second
            // scene or scan every object just to prepare a possible diff.
            let staged;
            let (base, revision, current) = if let Some(t) = token {
                let d = self
                    .draft
                    .as_ref()
                    .filter(|d| d.token == t)
                    .ok_or("draft missing or stale")?;
                staged = self.scene.batch(&d.code, dir)?.0.ok_or("empty draft")?;
                if staged.artwork_digest().as_ref() != d.artwork.as_ref() {
                    return Err("draft artwork changed. Retry trial".into());
                }
                (self.scene.as_ref(), self.revision(), &staged)
            } else {
                let (old, rev) = self
                    .history
                    .previous()
                    .ok_or("no retained prior revision. Use changes @token for a pending trial")?;
                (old, rev, self.scene.as_ref())
            };
            let (ids, reused) = current.changed_parts(base);
            let start = offset.min(ids.len());
            let end = (start + limit).min(ids.len());
            text=serde_json::json!({"from":revision,"draft":token.is_some(),"total":ids.len(),"offset":start,
                "next":(end<ids.len()).then_some(end),"reused_meshes":reused,"ids":&ids[start..end]}).to_string();
        } else if code_first == Some("receipt") {
            let id = code["receipt".len()..].trim();
            if req.replace || req.preview.is_some() || !job::valid_id(id) {
                return Err("receipt OP_ID must be alone".into());
            }
            text = committed(&self.source, &job::prefix(id), None)?.map_or_else(
                || "outcome=unknown".to_owned(),
                |rev| format!("outcome=committed committed_rev={rev}"),
            );
        } else if code_first == Some("workspace") {
            if req.replace || req.preview.is_some() {
                return Err("workspace must be alone".into());
            }
            text = serde_json::json!({
                "scene": std::path::absolute(&self.path).map_err(err)?,
                "launcher": crate::update::launcher(),
                "version": env!("CARGO_PKG_VERSION"),
            })
            .to_string();
        } else if code_first == Some("source") {
            if req.replace {
                return Err("source is read only".into());
            }
            let offset = code["source".len()..].trim();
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
            // Queries and incremental edits need no blank scene.
            let empty = req.replace.then(Scene::default);
            let base = empty.as_ref().unwrap_or(&self.scene);
            let mut mistakes = crate::scene::mend::Mistakes {
                script,
                ..Default::default()
            };
            let run = || {
                if mcp {
                    base.lenient(code, dir, &mut mistakes, marks)
                } else {
                    base.batch(code, dir)
                }
            };
            let outcome = if trial {
                Assets::detect(run).map(|(batch, touched)| (batch, None, touched))
            } else {
                let seed = if req.replace {
                    Assets::default()
                } else {
                    self.meta.assets.clone()
                };
                seed.capture(run)
                    .map(|(batch, updated, touched)| (batch, Some(updated), touched))
            };
            let ((s, log, answer), updated, touched) = match outcome {
                Ok(done) => done,
                Err(e) if mistakes.list.is_empty() || req.replace => return Err(e),
                Err(e) => {
                    let source = |n| mistakes.script.as_ref().map_or(n, |s: &Script| s.source(n));
                    let failed: Vec<_> = mistakes.list.iter().map(|m| source(m.0)).collect();
                    self.baked = mistakes.baked;
                    let marks = mistakes.marks;
                    return Err(self.keep(written, &failed, start, trial, &e, marks));
                }
            };
            assets = updated.unwrap_or_default();
            touched_assets = touched;
            text = answer;
            if let Some(scene) = s {
                // Build only the small suffix. Commits stream self.source + suffix
                // directly without allocating another 4 MiB String copy.
                let mut new = String::new();
                let previous = if req.replace {
                    0
                } else {
                    *self
                        .meta
                        .count
                        .get_or_insert_with(|| commands(&self.source).count())
                };
                let count = previous + commands(&log).count();
                new.reserve(log.len() + SEPARATOR.len() + NO_EOL.len() + 2);
                let needs_newline =
                    !req.replace && !self.source.is_empty() && !self.source.ends_with('\n');
                if needs_newline {
                    new.push('\n');
                }
                new += SEPARATOR;
                if needs_newline {
                    new += NO_EOL;
                }
                new += &log;
                new.push('\n');
                if let Some(tag) = marker.as_deref()
                    && !trial
                {
                    new += tag;
                }
                let prefix_len = if req.replace { 0 } else { self.source.len() };
                if new.len() + prefix_len > MAX || count > crate::scene::MAX_COMMANDS {
                    return Err(
                        "scene history exceeds 4 MiB or 65536 commands, compact with replace"
                            .into(),
                    );
                }
                if !req.replace {
                    appended = Some(count);
                }
                update = Some((Arc::new(scene), new))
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
        // Review reads a reference image. A trial that read sibling images may
        // consume different bytes on every run. Never share those trial renders.
        let reusable = update.is_some()
            && !special
            && !touched_assets
            && !matches!(
                sheet,
                Some(
                    Preview::Review(_)
                        | Preview::Inspect(_)
                        | Preview::Marks
                        | Preview::Changed
                        | Preview::Beside(_)
                        | Preview::Moments(_)
                        | Preview::Final
                        | Preview::Photos
                        | Preview::Near(_)
                )
            );
        let key = req
            .preview
            .filter(|_| {
                let told = matches!(
                    sheet,
                    Some(
                        Preview::Review(_)
                            | Preview::Marks
                            | Preview::Changed
                            | Preview::Beside(_)
                            | Preview::Moments(_)
                            | Preview::Final
                            | Preview::Photos
                            | Preview::Near(_)
                    )
                );
                (!trial && !told) || reusable
            })
            .map(|frame| PreviewKey {
                frame,
                time: seconds,
                sheet: sheet.clone(),
            });
        let same_body = reusable
            && self
                .trial_preview
                .as_ref()
                .is_some_and(|(body, _)| body == code);
        let cached = if same_body {
            self.trial_preview.as_ref().map(|(_, p)| p)
        } else if !trial && !saved {
            self.last_preview.as_ref()
        } else {
            None
        }
        .filter(|(k, _)| Some(k) == key.as_ref());
        if req.preview.is_some() {
            job::stage("preview");
            job::checkpoint()?;
        }
        let listed = matches!(sheet, Some(Preview::Marks | Preview::Final));
        let png = if let Some((_, image)) = cached {
            job::preview_hit();
            Some(image.clone())
        } else {
            req.preview
                .map(|(w, h, az, el)| match sheet {
                    Some(Preview::Review(spec)) => {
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
                    Some(Preview::Draft(spec)) => view::compute::draft(scene, &spec),
                    Some(Preview::Photo(spec)) => {
                        let (png, note) = view::auger::preview(scene, dir, &spec)?;
                        text += &format!("\nphoto {note}");
                        Ok(png)
                    }
                    Some(Preview::Icon(spec)) => {
                        let (png, note) = view::auger::preview_icons(scene, dir, &spec)?;
                        text += &format!("\nicon {note}");
                        Ok(png)
                    }
                    Some(Preview::Inspect(spec)) => scene.inspection_preview(&spec),
                    Some(Preview::Marks) => told(&mut text, view::marks::mistakes(scene)?),
                    Some(Preview::Changed) => {
                        // Without an edit in this batch, the last saved one.
                        let old = if update.is_some() {
                            Some(self.scene.as_ref())
                        } else {
                            self.history.previous().map(|p| p.0)
                        };
                        told(
                            &mut text,
                            view::marks::changed(old.unwrap_or(&Scene::default()), scene)?,
                        )
                    }
                    Some(Preview::Beside(spec)) => {
                        told(&mut text, view::marks::beside(scene, dir, &spec)?)
                    }
                    Some(Preview::Moments(spec)) => {
                        told(&mut text, view::marks::moments(scene, &spec)?)
                    }
                    Some(Preview::Final) => told(&mut text, view::marks::last_look(scene, dir)?),
                    Some(Preview::Photos) => told(&mut text, view::marks::photos(scene, dir)?),
                    Some(Preview::Near(spec)) => {
                        told(&mut text, view::marks::near(scene, dir, &spec)?)
                    }
                    Some(Preview::Quick) => view::quick(scene),
                    Some(Preview::Model) => view::model_sheet(scene),
                    Some(Preview::Material) => view::material_sheet(scene),
                    Some(Preview::Saved) => {
                        let (eye, target, fov) = scene
                            .viewpoint()
                            .ok_or("set viewpoint first. See help camera")?;
                        if seconds == 0. {
                            let shot = view::marks::Shot {
                                eye: eye.into(),
                                target: target.into(),
                                fov,
                            };
                            view::marks::aimed(scene, dir, shot, (w as usize, h as usize))
                        } else {
                            view::render_camera(scene, seconds, w, h, eye, target, fov)
                        }
                    }
                    Some(Preview::Camera(eye, target, fov)) => {
                        let shot = view::marks::Shot {
                            eye: eye.into(),
                            target: target.into(),
                            fov,
                        };
                        view::marks::aimed(scene, dir, shot, (w as usize, h as usize))
                    }
                    Some(Preview::Timing(end)) => view::timing_sheet(scene, seconds, end, az, el),
                    None => view::render_scene(scene, seconds, w, h, az, el),
                })
                .transpose()?
        };
        if req.preview.is_some() || update.is_some() {
            job::checkpoint()?;
        }
        let remember = cached.is_none();
        let notes = if mcp && update.is_some() {
            let mut notes = scene.craft_notes();
            // The picture with marks lists them already.
            if !listed {
                notes.extend(scene.new_mistakes(&self.scene));
            }
            notes
        } else {
            vec![]
        };
        let trial_body = (trial && remember && key.is_some()).then(|| code.to_owned());
        if trial {
            let hint = if mcp && update.is_some() && (allow_existing || !self.has_work()) {
                // A previous response from the same base revision must never select a newer trial.
                let token = nonce().ok_or("could not generate a draft ID")?;
                self.baked = scene.surfaces();
                self.draft = Some(Draft {
                    token: token.clone(),
                    code: code.to_string(),
                    names: names.clone(),
                    artwork: scene.artwork_digest(),
                });
                format!(" accept {token}")
            } else {
                String::new()
            };
            text = format!("trial (unsaved) {}{hint}\n{text}", scene.stats());
        } else if let Some((scene, new)) = update {
            job::stage("revision");
            if !unchanged(&self.path, &self.source)? {
                return Err("document changed externally, retry".into());
            }
            job::stage("commit");
            if appended.is_some() {
                write_atomic_parts(&self.path, &[self.source.as_bytes(), new.as_bytes()], true)?;
            } else {
                write_atomic(&self.path, new.as_bytes(), true)?;
            }
            job::stage("history");
            let (meta, new_len) = if let Some(metadata) = restored {
                (metadata, new.len())
            } else if appended.is_some() {
                let prefix =
                    u64::from_str_radix(&self.meta.revision, 16).expect("internal FNV revision");
                (
                    Meta {
                        revision: extend_revision(prefix, &new),
                        count: appended,
                        assets,
                    },
                    self.source.len() + new.len(),
                )
            } else {
                (
                    Meta {
                        revision: revision(&new),
                        count: None,
                        assets,
                    },
                    new.len(),
                )
            };
            let old = std::mem::replace(&mut self.scene, scene);
            let old_meta = std::mem::replace(&mut self.meta, meta);
            if req.replace || code == "clear" {
                self.history = History::default();
            } else {
                self.history
                    .record(code, old, old_meta, &self.source, &self.scene, new_len);
            }
            self.discard_draft();
            self.partial.clear();
            self.baked.clear();
            if appended.is_some() {
                self.source.push_str(&new);
            } else {
                self.source = new;
            }
            self.baseline = None;
            self.last_preview = self
                .trial_preview
                .take()
                .filter(|_| same_body)
                .map(|(_, p)| p);
        }
        if remember
            && let (Some(key), Some(bytes)) = (key, &png)
            && bytes.len() <= 1024 * 1024
        {
            let image = (key, bytes.clone());
            if let Some(body) = trial_body {
                self.trial_preview = Some((body, image));
            } else {
                self.last_preview = Some(image);
            }
        }
        if text.is_empty() {
            text = self.scene.stats();
        }
        if mcp {
            text = folded(&text);
        }
        for note in notes {
            text.push_str("\nTip: ");
            text.push_str(&note);
        }
        if !trial {
            self.names = names;
        }
        #[cfg(feature = "command-audit")]
        crate::observe_commands(first.unwrap_or_default());
        Ok(Response {
            saved,
            text: format!("rev={} {text}", self.meta.revision),
            png: png.or(shown),
        })
    }
}
/// Many surfaces that went well take one line. What needs a look stays.
fn folded(text: &str) -> String {
    let routine = |l: &str| {
        let made = matches!(
            l.split(' ').next(),
            Some("print" | "shader" | "coat" | "etch")
        ) && l.contains(" pixels per meter");
        let placed = l.ends_with(" triangles") && l.matches(", ").count() == 1;
        let odd = [
            "beside",
            "under",
            "stretched",
            "cut at",
            "only ",
            "emoved",
            "steep",
            "hidden",
        ];
        (made || placed) && !odd.iter().any(|w| l.contains(w))
    };
    let count = text.lines().filter(|l| routine(l)).count();
    if count < 5 {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut told = false;
    for line in text.lines() {
        if !routine(line) {
            out += line;
        } else if !told {
            told = true;
            out += &format!("{count} surfaces and parts made as asked");
        } else {
            continue;
        }
        out.push('\n');
    }
    out.truncate(out.trim_end().len());
    out
}

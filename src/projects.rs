//! The most recently focused live viewport is the default MCP destination.
//! Per-window records are valid only while their owner holds a shared OS lock.
use crate::{presence, session};
use std::{
    collections::HashSet,
    fs::{self, File, OpenOptions, TryLockError},
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};
type Res<T> = Result<T, String>;
static WINDOW_SEQ: AtomicU64 = AtomicU64::new(0);
pub fn folder() -> Res<PathBuf> {
    let dir = std::env::home_dir()
        .ok_or("Cannot locate home folder")?
        .join("JoltCAD/Projects");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

pub fn fresh() -> Res<PathBuf> {
    let dir = folder()?;
    let existing: HashSet<u32> = fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name();
            let s = name.to_str()?;
            s.strip_prefix("Untitled-")?
                .strip_suffix(".forge")?
                .parse::<u32>()
                .ok()
        })
        .collect();
    for n in 1..=999999 {
        if existing.contains(&n) {
            continue;
        }
        let path = dir.join(format!("Untitled-{n:03}.forge"));
        match session::write_atomic(&path, b"", false) {
            Ok(()) => return Ok(path),
            Err(_) if path.symlink_metadata().is_ok() => continue,
            Err(e) => return Err(e),
        }
    }
    Err("Projects folder is full".into())
}

fn registry() -> Option<PathBuf> {
    Some(presence::cache_dir()?.join("windows"))
}
pub(crate) struct Window {
    record: PathBuf,
    lock: Option<File>,
}
impl Window {
    pub fn register(path: &Path) -> Option<Self> {
        let dir = registry()?;
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.recursive(true).create(&dir).ok()?;
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()?
            .as_nanos();
        let seq = WINDOW_SEQ.fetch_add(1, Ordering::Relaxed);
        let record = dir.join(format!("{nanos:032}-{}-{seq:06}.json", std::process::id()));
        let path = std::path::absolute(path).ok()?;
        let data = serde_json::to_vec(&path).ok()?;
        let temp = crate::parse::temp_path(&dir, ".win", ".tmp");
        let mut opts = OpenOptions::new();
        opts.read(true).write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut tmp_file = opts.open(&temp).ok()?;
        let _guard = presence::probe_lock(&dir);
        let lock = (|| -> std::io::Result<File> {
            tmp_file.write_all(&data)?;
            tmp_file.sync_all()?;
            // Close before renaming so Windows never hits sharing violations on open handles,
            // while holding probe_lock so active() never observes an unlocked record.
            drop(tmp_file);
            fs::rename(&temp, &record)?;
            let lock = File::open(&record)?;
            lock.lock_shared()?;
            Ok(lock)
        })();
        let Ok(lock) = lock else {
            let _ = fs::remove_file(&temp);
            let _ = fs::remove_file(&record);
            return None;
        };
        Some(Self {
            record,
            lock: Some(lock),
        })
    }
    pub fn requested(&self) -> Option<PathBuf> {
        let message = self.record.with_extension("new");
        if !message.try_exists().ok()? {
            return None;
        }
        let name = session::read(&message).ok()?;
        fs::remove_file(message).ok()?;
        // Only accept a new, empty project in the user's projects directory.
        let n = name.strip_prefix("Untitled-")?.strip_suffix(".forge")?;
        if !(3..=6).contains(&n.len()) || !n.bytes().all(|x| x.is_ascii_digit()) {
            return None;
        }
        let file = folder().ok()?.join(name);
        file.symlink_metadata()
            .ok()
            .filter(|m| m.is_file() && m.len() == 0)?;
        Some(file)
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        self.lock.take();
        let _ = fs::remove_file(&self.record);
        let _ = fs::remove_file(self.record.with_extension("new"));
    }
}

fn active() -> Option<(PathBuf, PathBuf)> {
    let dir = registry()?;
    let _guard = presence::probe_lock(&dir);
    let mut records = fs::read_dir(&dir)
        .ok()?
        .flatten()
        .map(|f| f.path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .collect::<Vec<_>>();
    records.sort_unstable();
    let mut found = None;
    for record in records.into_iter().rev() {
        let Ok(meta) = record.symlink_metadata() else {
            continue;
        };
        if !meta.is_file() || meta.len() > 65536 {
            continue;
        }
        let Ok(f) = File::options().read(true).write(true).open(&record) else {
            continue;
        };
        match f.try_lock() {
            Err(TryLockError::WouldBlock) => {
                if found.is_none()
                    && let Ok(path) = serde_json::from_reader::<_, PathBuf>(f)
                    && path.is_absolute()
                    && path.extension().is_some_and(|s| s == "forge")
                {
                    found = Some((record, path));
                }
            }
            Ok(()) => {
                // Crashed/dead viewport record: reclaim while holding the probe lock.
                drop(f);
                let _ = fs::remove_file(&record);
                let _ = fs::remove_file(record.with_extension("new"));
            }
            Err(_) => {}
        }
    }
    found
}
pub fn current() -> Res<PathBuf> {
    match active() {
        Some((_, path)) => Ok(path),
        None => Ok(folder()?.join("Headless.forge")),
    }
}
/// Tell only the targeted viewport to switch. A closed, stale or changed
/// window must never redirect an edit to another project.
pub fn new_for_view(current: &Path) -> Res<PathBuf> {
    let Some((record, path)) = active() else {
        return fresh();
    };
    if path != current {
        return Err("Active window changed. Read workspace again.".into());
    }
    let new = fresh()?;
    let request = record.with_extension("new");
    if let Err(e) =
        session::write_atomic(&request, new.file_name().unwrap().as_encoded_bytes(), false)
    {
        let _ = fs::remove_file(&new);
        return Err(e);
    }
    for _ in 0..100 {
        if let Err(e) = crate::operation::checkpoint() {
            let _ = fs::remove_file(&request);
            return Err(e);
        }
        std::thread::sleep(std::time::Duration::from_millis(40));
        if active().is_some_and(|(_, path)| path == new) {
            return Ok(new);
        }
    }
    let _ = fs::remove_file(request);
    Err(format!(
        "Created {}. Check the viewport and read workspace before editing.",
        new.display()
    ))
}

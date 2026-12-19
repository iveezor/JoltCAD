//! Local, per-document MCP presence. Separate from the short-lived scene write
//! lock. An empty file alone never counts as a connection: the OS releases the
//! lock even if the MCP process is killed without closing its session.
use std::{
    env,
    fs::{self, File, OpenOptions, TryLockError},
    path::{Path, PathBuf},
};

#[derive(Default, Debug, Clone, Copy)]
pub struct Status {
    pub connected: bool,
    pub busy: bool,
}

pub struct Channel(Option<PathBuf>);

pub struct Client {
    // Held for the entire stdio connection, independently of the task.
    connection: File,
    task: Option<File>,
    activity: PathBuf,
}

pub(crate) fn cache_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    let root = env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| env::home_dir().map(|h| h.join("AppData/Local")))?;
    #[cfg(target_os = "macos")]
    let root = env::home_dir()?.join("Library/Caches");
    #[cfg(not(any(windows, target_os = "macos")))]
    let root = env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::home_dir().map(|h| h.join(".cache")))?;
    Some(root.join("JoltCAD/presence"))
}

fn key(path: &Path) -> Option<String> {
    let path = std::path::absolute(path).ok()?;
    // The agent may connect before the first edit creates the file. Canonicalize
    // the directory so relative paths and directory aliases also match.
    let path = path.parent()?.canonicalize().ok()?.join(path.file_name()?);
    #[cfg(windows)]
    let path = PathBuf::from(path.to_string_lossy().to_lowercase());
    let hash = crate::parse::sha256_bytes_hex(path.as_os_str().as_encoded_bytes());
    Some(hash[..32].to_owned())
}

fn marker(path: &Path, create: bool) -> Option<File> {
    if let Ok(meta) = path.symlink_metadata() {
        if !meta.is_file() || meta.len() != 0 {
            return None;
        }
    } else if !create {
        return None;
    }
    let mut opts = OpenOptions::new();
    opts.read(true).write(true).create(create);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.open(path).ok()
}

fn share(path: &Path) -> Option<File> {
    let f = marker(path, true)?;
    // A viewer probing an idle marker briefly takes an exclusive lock.
    for _ in 0..10 {
        match f.try_lock_shared() {
            Ok(()) => return Some(f),
            Err(TryLockError::WouldBlock) => {
                std::thread::sleep(std::time::Duration::from_millis(1))
            }
            Err(_) => break,
        }
    }
    None
}

// Serialize concurrent status probes so two viewports polling an idle marker
// never interpret each other's exclusive probe lock as a live client.
pub(crate) fn probe_lock(dir: &Path) -> Option<File> {
    let path = dir.join(".probe.lock");
    let mut opts = OpenOptions::new();
    opts.read(true).write(true).create(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let file = opts.open(path).ok()?;
    file.lock().ok()?;
    Some(file)
}

fn held(path: &Path) -> bool {
    let Some(file) = marker(path, false) else {
        return false;
    };
    let _guard = path.parent().and_then(probe_lock);
    matches!(file.try_lock(), Err(TryLockError::WouldBlock))
}

impl Channel {
    pub fn following() -> Self {
        Self(cache_dir().map(|dir| dir.join("live-view")))
    }
    pub fn new(path: &Path) -> Self {
        Self(cache_dir().zip(key(path)).map(|(dir, id)| dir.join(id)))
    }

    pub fn connect(&self) -> Option<Client> {
        let path = self.0.as_ref()?;
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.recursive(true).create(path.parent()?).ok()?;
        Some(Client {
            connection: share(path)?,
            task: None,
            activity: path.with_extension("busy"),
        })
    }

    pub fn status(&self) -> Status {
        let Some(path) = self.0.as_ref() else {
            return Status::default();
        };
        let connected = held(path);
        Status {
            connected,
            busy: connected && held(&path.with_extension("busy")),
        }
    }
}

impl Client {
    /// One shared lock per active client, held across calls and planning gaps.
    /// Dropping the client also releases it, even if the process is killed.
    pub fn begin(&mut self) {
        if self.task.is_none() {
            self.task = share(&self.activity);
        }
    }

    pub fn finish(&mut self) {
        if let Some(task) = self.task.take() {
            let _ = task.unlock();
        }
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        // On Unix a forked child can briefly retain a copy of each descriptor.
        // Release our own locks even if that copy has not closed yet.
        self.finish();
        let _ = self.connection.unlock();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_lifetime_is_independent_of_busy_and_stale_markers() {
        let dir = env::temp_dir().join(format!("joltcad-presence-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let channel = Channel(Some(dir.join("a")));
        let other = Channel(Some(dir.join("b")));
        assert!(!channel.status().connected);
        let mut first = channel.connect().unwrap();
        let mut second = channel.connect().unwrap();
        assert!(channel.status().connected);
        assert!(!other.status().connected);
        assert!(!channel.status().busy);
        first.begin();
        first.begin();
        assert!(channel.status().busy);
        assert!(!other.status().busy);
        second.finish();
        assert!(channel.status().busy);
        second.begin();
        first.finish();
        first.finish();
        assert!(channel.status().busy);
        second.finish();
        assert!(!channel.status().busy);
        first.begin();
        assert!(channel.status().busy);
        #[cfg(unix)]
        let inherited = (
            first.connection.try_clone().unwrap(),
            first.task.as_ref().unwrap().try_clone().unwrap(),
        );
        drop(first);
        assert!(channel.status().connected);
        assert!(!channel.status().busy);
        drop(second);
        assert!(!channel.status().connected);
        #[cfg(unix)]
        drop(inherited);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn distinct_projects_and_relative_aliases() {
        let a = Path::new("example.forge");
        assert_eq!(
            key(a),
            key(&env::current_dir().unwrap().join("./example.forge"))
        );
        assert_ne!(key(a), key(Path::new("other.forge")));
    }
}

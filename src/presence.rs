//! Local, per-document MCP presence. Separate from the short-lived scene write
//! lock. An empty file alone never counts as a connection: the OS releases the
//! lock even if the MCP process is killed without closing its session.
use ring::digest::{SHA256, digest};
use std::{
    env,
    fs::{self, File, OpenOptions, TryLockError},
    path::{Path, PathBuf},
    time::SystemTime,
};

#[derive(Default, Debug, Clone, Copy)]
pub struct Status {
    pub connected: bool,
    pub busy: bool,
    pub last_edit: Option<SystemTime>,
    pub last_call: Option<SystemTime>,
}

pub struct Channel(Option<PathBuf>);

pub struct Client {
    connection: File,
    activity: PathBuf,
}

fn cache_dir() -> Option<PathBuf> {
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
    let hash = digest(&SHA256, path.as_os_str().as_encoded_bytes());
    Some(
        hash.as_ref()[..16]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect(),
    )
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
    for _ in 0..3 {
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

fn probe(path: &Path) -> (bool, Option<SystemTime>) {
    let Some(file) = marker(path, false) else {
        return (false, None);
    };
    let modified = file.metadata().and_then(|m| m.modified()).ok();
    let locked = matches!(file.try_lock(), Err(TryLockError::WouldBlock));
    (locked, modified)
}

impl Channel {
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
            activity: path.with_extension("busy"),
        })
    }

    pub fn status(&self) -> Status {
        let Some(path) = self.0.as_ref() else {
            return Status::default();
        };
        let (connected, last_edit) = probe(path);
        if !connected {
            return Status::default();
        }
        let (busy, last_call) = probe(&path.with_extension("busy"));
        Status {
            connected,
            busy,
            last_edit,
            last_call,
        }
    }
}

impl Client {
    /// Lock for the whole call. Touch the separate activity marker so even
    /// a quick preview between viewport polls is visible, including on first use.
    pub fn working(&self) -> Option<File> {
        let guard = share(&self.activity)?;
        let _ = guard.set_modified(SystemTime::now());
        Some(guard)
    }
    pub fn edited(&self) {
        let _ = self.connection.set_modified(SystemTime::now());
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
        let first = channel.connect().unwrap();
        let second = channel.connect().unwrap();
        assert!(channel.status().connected);
        assert!(!other.status().connected);
        assert!(!channel.status().busy);
        assert!(channel.status().last_call.is_none());
        let busy = first.working().unwrap();
        let other_busy = second.working().unwrap();
        assert!(channel.status().busy);
        drop(busy);
        assert!(channel.status().busy);
        drop(other_busy);
        assert!(!channel.status().busy);
        assert!(channel.status().last_call.is_some());
        drop(first);
        assert!(channel.status().connected);
        drop(second);
        assert!(!channel.status().connected);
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

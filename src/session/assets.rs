//! File dependencies for undo and draft acceptance. Hash what the image
//! decoder actually consumed, never filenames inferred from command text.
//! The scene parser reads sidecars serially before dispatching numeric work.
use super::{Res, Scene, compile, parent};
use ring::digest::{Context, SHA256, digest};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    path::Path,
    sync::Arc,
};

const MAX: u64 = 64 << 20;
type Fingerprint = [u8; 32];

#[derive(Clone, Default)]
pub(super) struct Assets {
    files: Option<Arc<BTreeMap<String, Fingerprint>>>,
    uncertain: bool,
}

struct Capture {
    assets: Option<Assets>,
    touched: bool,
}

thread_local! {
    static ACTIVE: RefCell<Option<Capture>> = const { RefCell::new(None) };
}

impl Assets {
    pub fn compile(path: &Path, text: &str) -> Res<(Scene, Self)> {
        let (scene, assets, _) = Self::default().capture(|| compile(path, text))?;
        Ok((scene, assets))
    }
    pub fn capture<T>(self, work: impl FnOnce() -> Res<T>) -> Res<(T, Self, bool)> {
        struct Reset(Option<Capture>);
        impl Drop for Reset {
            fn drop(&mut self) {
                ACTIVE.set(self.0.take());
            }
        }
        let _reset = Reset(ACTIVE.replace(Some(Capture {
            assets: Some(self),
            touched: false,
        })));
        let value = work()?;
        let cap = ACTIVE.take().expect("scoped image tracking");
        Ok((value, cap.assets.expect("captured assets"), cap.touched))
    }
    pub fn detect<T>(work: impl FnOnce() -> Res<T>) -> Res<(T, bool)> {
        struct Reset(Option<Capture>);
        impl Drop for Reset {
            fn drop(&mut self) {
                ACTIVE.set(self.0.take());
            }
        }
        let _reset = Reset(ACTIVE.replace(Some(Capture {
            assets: None,
            touched: false,
        })));
        let value = work()?;
        let cap = ACTIVE.take().expect("scoped image tracking");
        Ok((value, cap.touched))
    }
    pub fn valid(&self, path: &Path) -> bool {
        !self.uncertain
            && self.files.as_ref().is_none_or(|files| {
                files.iter().all(|(name, hash)| {
                    fingerprint(&parent(path).join(name)).as_ref() == Some(hash)
                })
            })
    }
}

fn fingerprint(path: &Path) -> Option<Fingerprint> {
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() > MAX {
        return None;
    }
    let mut input = File::open(path).ok()?.take(MAX + 1);
    let mut hash = Context::new(&SHA256);
    let mut buf = [0; 8192];
    loop {
        let n = input.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    if input.limit() == 0 {
        return None;
    }
    hash.finish().as_ref().try_into().ok()
}

fn record(name: &str, hash: Option<Fingerprint>) {
    ACTIVE.with_borrow_mut(|slot| {
        let Some(state) = slot.as_mut().and_then(|c| c.assets.as_mut()) else {
            return;
        };
        let Some(hash) = hash else {
            state.uncertain = true;
            return;
        };
        if state.uncertain {
            return;
        }
        let files = state.files.get_or_insert_default();
        if files.len() >= 512 {
            state.uncertain = true;
        } else if let Some(old) = files.get(name) {
            // A journal that consumed two versions of one file needs replay.
            state.uncertain = *old != hash;
        } else {
            Arc::make_mut(files).insert(name.to_owned(), hash);
        }
    });
}
/// Whether the running batch has read a picture so far.
pub(crate) fn touched() -> bool {
    ACTIVE.with_borrow(|slot| slot.as_ref().is_some_and(|c| c.touched))
}
pub(crate) fn effect(name: &str, bytes: &[u8]) {
    let track = ACTIVE.with_borrow_mut(|slot| {
        let Some(cap) = slot.as_mut() else {
            return false;
        };
        cap.touched = true;
        cap.assets.is_some()
    });
    if track {
        record(name, digest(&SHA256, bytes).as_ref().try_into().ok());
    }
}

// Keep the previous streaming memory bound. A decoder that seeks over input
// invalidates the fast path instead of trusting a hash of just part of a PNG.
pub(crate) struct ImageFile {
    file: File,
    pos: u64,
    hash: Option<Context>,
}
impl ImageFile {
    pub fn new(file: File) -> Self {
        let hash = ACTIVE.with_borrow_mut(|slot| {
            let cap = slot.as_mut()?;
            cap.touched = true;
            cap.assets.as_ref().map(|_| Context::new(&SHA256))
        });
        Self { file, pos: 0, hash }
    }
    pub fn finish(mut self, name: &str) -> Res<()> {
        if self.hash.is_some() {
            io::copy(&mut self, &mut io::sink()).map_err(super::err)?;
        }
        record(
            name,
            self.hash.and_then(|h| h.finish().as_ref().try_into().ok()),
        );
        Ok(())
    }
}
impl Read for ImageFile {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.file.read(buf)?;
        self.pos = self.pos.saturating_add(n as u64);
        if self.pos > MAX {
            return Err(io::Error::other("PNG grew beyond 64 MiB"));
        }
        if let Some(hash) = &mut self.hash {
            hash.update(&buf[..n]);
        }
        Ok(n)
    }
}
impl Seek for ImageFile {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        let pos = self.file.seek(from)?;
        if pos != self.pos {
            self.hash = None;
            self.pos = pos;
        }
        Ok(pos)
    }
}

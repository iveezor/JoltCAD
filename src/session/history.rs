//! A checkpoint may disappear without affecting undo. The atomic .forge log
//! remains authoritative. Only redo needs the removed suffix, never a copy of
//! the growing prefix. Re-check sibling artwork by content before cache hits.
use super::{Assets, MAX, NO_EOL, Res, SEPARATOR, Scene, revision};
use std::{collections::VecDeque, path::Path, sync::Arc};

const DEPTH: usize = 16;

#[derive(Clone)]
pub(super) struct Meta {
    pub revision: String,
    pub count: Option<usize>,
    pub assets: Assets,
}
struct Entry {
    bytes: usize,
    meta: Meta,
    suffix: String,
    scene: Option<Arc<Scene>>,
}
#[derive(Default)]
pub(super) struct History {
    past: VecDeque<Entry>,
    future: VecDeque<Entry>,
}
impl History {
    pub fn previous(&self) -> Option<(&Scene, &str)> {
        let e = self.past.back()?;
        Some((e.scene.as_deref()?, &e.meta.revision))
    }
    pub fn restore(
        &self,
        path: &Path,
        mut source: String,
        redo: bool,
    ) -> Res<(Arc<Scene>, String, Meta)> {
        let entry = if redo {
            let next = self
                .future
                .back()
                .ok_or("no batch to redo in this session")?;
            if source.len() + next.suffix.len() != next.bytes || next.bytes > MAX {
                return Err("redo no longer matches project".into());
            }
            source.push_str(&next.suffix);
            Some(next)
        } else {
            let pos = source
                .rmatch_indices(SEPARATOR)
                .find(|&(i, _)| i == 0 || source.as_bytes()[i - 1] == b'\n')
                .ok_or("no appended batch to undo")?
                .0;
            let no_eol = source[pos + SEPARATOR.len()..].starts_with(NO_EOL)
                && source[..pos].ends_with('\n');
            source.truncate(pos - usize::from(no_eol));
            self.past.back().filter(|entry| entry.bytes == source.len())
        };
        // Entries are connected only by successful, locked writes. The
        // caller checks the complete source before and after this operation.
        if let Some(e) = entry
            && let Some(scene) = &e.scene
            && e.meta.assets.valid(path)
        {
            return Ok((scene.clone(), source, e.meta.clone()));
        }
        let (scene, assets) = Assets::compile(path, &source)?;
        let scene = Arc::new(scene);
        let meta = Meta {
            revision: revision(&source),
            count: entry.and_then(|e| e.meta.count),
            assets,
        };
        Ok((scene, source, meta))
    }

    pub fn record(
        &mut self,
        op: &str,
        old: Arc<Scene>,
        meta: Meta,
        source: &str,
        new: &Scene,
        length: usize,
    ) {
        let mut entry = Entry {
            bytes: source.len(),
            meta,
            suffix: String::new(),
            scene: Some(old),
        };
        let (target, other) = match op {
            "undo" => {
                self.past.pop_back();
                entry.suffix = source[length..].into();
                (&mut self.future, &mut self.past)
            }
            "redo" => {
                self.future.pop_back();
                (&mut self.past, &mut self.future)
            }
            _ => {
                self.future.clear();
                (&mut self.past, &mut self.future)
            }
        };
        target.push_back(entry);
        if target.len() > DEPTH {
            target.pop_front();
        }
        // Retain entries closest to the current head (alternating target and
        // other outward) and recompute incremental cost against the live scene.
        let mut budget = crate::resources::history_limit();
        let (mut prev_target, mut prev_other): (Option<Arc<Scene>>, Option<Arc<Scene>>) =
            (None, None);
        let steps = target.len().max(other.len());
        for i in 0..steps {
            if let Some(idx) = target.len().checked_sub(1 + i) {
                let entry = &mut target[idx];
                if let Some(scene) = &entry.scene {
                    let cost = scene.history_cost(prev_target.as_deref().unwrap_or(new));
                    if cost > budget {
                        entry.scene = None;
                    } else {
                        budget -= cost;
                        prev_target = Some(scene.clone());
                    }
                }
            }
            if let Some(idx) = other.len().checked_sub(1 + i) {
                let entry = &mut other[idx];
                if let Some(scene) = &entry.scene {
                    let cost = scene.history_cost(prev_other.as_deref().unwrap_or(new));
                    if cost > budget {
                        entry.scene = None;
                    } else {
                        budget -= cost;
                        prev_other = Some(scene.clone());
                    }
                }
            }
        }
    }
}

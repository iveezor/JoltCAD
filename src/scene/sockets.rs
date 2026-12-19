//! Positional constraints are separate from the geometry sharing graph.
// An object may have one anchor parent and any number of children.
use super::{Object, Res, Scene, id};
use glam::Vec3;
use std::{
    collections::{BTreeSet, HashMap},
    sync::Arc,
};

#[derive(Clone, Debug)]
pub(super) struct Socket {
    kind: String,
    pub(super) fraction: Vec3,
}
#[derive(Clone, Debug)]
pub(super) struct Attachment {
    socket: String,
    pub(super) parent: String,
    target: String,
}

type Extent = (Vec3, Vec3);
type Entry = (std::sync::Weak<crate::Mesh>, Extent);
#[derive(Debug, Default)]
pub(super) struct Cache(std::sync::Mutex<HashMap<usize, Entry>>);
impl Cache {
    fn extent(&self, o: &Object) -> Extent {
        let p = Arc::as_ptr(&o.mesh) as usize;
        if let Some((_, extent)) = self.0.lock().unwrap_or_else(|e| e.into_inner()).get(&p) {
            return *extent;
        }
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = -lo;
        for pos in &o.mesh.positions {
            let v = Vec3::from(*pos);
            lo = lo.min(v);
            hi = hi.max(v);
        }
        let mut map = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if map.len() >= 2 * super::MAX_OBJECTS {
            map.retain(|_, (m, _)| m.strong_count() != 0);
            if map.len() >= 2 * super::MAX_OBJECTS {
                map.clear();
            }
        }
        map.insert(p, (Arc::downgrade(&o.mesh), (lo, hi)));
        (lo, hi)
    }
    fn offset(&self, o: &Object, name: &str) -> Res<Vec3> {
        let socket = o
            .sockets
            .get(name)
            .ok_or_else(|| format!("unknown socket {name}"))?;
        let (lo, hi) = self.extent(o);
        Ok(o.rotation * (o.scale * (lo + (hi - lo) * socket.fraction)))
    }
}
fn align(
    bounds: &Cache,
    parent: &Object,
    at: Vec3,
    child: &Object,
    id: &str,
    edge: &Attachment,
) -> Res<Vec3> {
    let target = at + bounds.offset(parent, &edge.target)?;
    let offset = bounds.offset(child, &edge.socket)?;
    let position = target - offset;
    if !position.is_finite()
        || position.abs().max_element() > 1e6
        || (position + offset).distance(target) > 0.001
    {
        return Err(format!("cannot align {id}.{} within 1 mm", edge.socket));
    }
    Ok(position)
}

impl Scene {
    pub(super) fn socket(
        &mut self,
        object: &str,
        name: &str,
        kind: &str,
        fraction: Vec3,
    ) -> Res<()> {
        self.independent(object)?;
        id(name)?;
        id(kind)?;
        if fraction.min_element() < 0. || fraction.max_element() > 1. {
            return Err("socket fractions must be in 0..1".into());
        }
        let mut sockets = self.get(object)?.sockets.clone();
        if sockets.len() >= 64 || sockets.contains_key(name) {
            return Err("expected new socket name, maximum 64 per object".into());
        }
        Arc::make_mut(&mut sockets).insert(
            name.into(),
            Socket {
                kind: kind.into(),
                fraction,
            },
        );
        Arc::make_mut(&mut self.objects)
            .get_mut(object)
            .unwrap()
            .sockets = sockets.clone();
        for (child, source) in self.linked.iter() {
            if source == object {
                Arc::make_mut(&mut self.objects)
                    .get_mut(child)
                    .unwrap()
                    .sockets = sockets.clone()
            }
        }
        Ok(())
    }

    pub(super) fn sockets(&self, name: &str) -> Res<String> {
        let object = self.get(name)?;
        let bounds = &self.socket_cache;
        let mut summary = vec![name.to_owned()];
        for (key, s) in object.sockets.iter() {
            let p = object.position + bounds.offset(object, key)?;
            summary.push(format!("{key}:{}@{:?}", s.kind, p.to_array()));
        }
        if let Some(edge) = self.attachments.get(name) {
            summary.push(format!("{}->{}.{}", edge.socket, edge.parent, edge.target));
        }
        Ok(summary.join(" "))
    }

    pub(super) fn snap(
        &mut self,
        child: &str,
        socket: &str,
        parent: &str,
        target: &str,
    ) -> Res<()> {
        let kind = |object: &str, key: &str| {
            self.get(object)?
                .sockets
                .get(key)
                .map(|s| &s.kind)
                .ok_or_else(|| format!("unknown socket {object}.{key}"))
        };
        if kind(child, socket)? != kind(parent, target)? {
            return Err("socket types differ".into());
        }
        self.attachments.insert(
            child.into(),
            Attachment {
                socket: socket.into(),
                parent: parent.into(),
                target: target.into(),
            },
        );
        Ok(())
    }

    // The graph is a forest with at most one incoming edge per object.
    // Solve each independent tree against an immutable snapshot. Apply the
    // positions once in a stable order, after checking all constraints.
    fn solve_islands(&mut self) -> Res<bool> {
        use rayon::prelude::*;
        let mut children = HashMap::<&str, Vec<&str>>::new();
        let mut roots = BTreeSet::new();
        for (id, e) in &self.attachments {
            children.entry(&e.parent).or_default().push(id);
            if !self.attachments.contains_key(&e.parent) {
                roots.insert(e.parent.as_str());
            }
        }
        if roots.len() < 2 {
            return Ok(false);
        }
        let token = crate::operation::token();
        let roots: Vec<_> = roots.into_iter().collect();
        let work = |&root: &&str| -> Res<Vec<(&str, Vec3)>> {
            let mut todo = vec![(root, self.get(root)?.position)];
            let mut done = Vec::new();
            while let Some((parent, at)) = todo.pop() {
                token.check()?;
                if let Some(ids) = children.get(parent) {
                    let obj = self.get(parent)?;
                    for &id in ids {
                        let pos = align(
                            &self.socket_cache,
                            obj,
                            at,
                            self.get(id)?,
                            id,
                            &self.attachments[id],
                        )?;
                        done.push((id, pos));
                        if children.contains_key(id) {
                            todo.push((id, pos));
                        }
                    }
                }
            }
            Ok(done)
        };
        // Small trees can cost less than an extra wake-up on busy hosts.
        let partitions = if self.attachments.len() < 1024 { 4 } else { 8 };
        let groups: Vec<_> = roots
            .par_iter()
            .with_min_len(roots.len().div_ceil(partitions))
            .map(work)
            .collect();
        let groups: Vec<_> = groups.into_iter().collect::<Res<_>>()?;
        if groups.iter().map(Vec::len).sum::<usize>() != self.attachments.len() {
            // A cycle is disconnected from every root. Let the chain solver
            // identify its first offending name in the ordinary error format.
            return Ok(false);
        }
        let objects = Arc::make_mut(&mut self.objects);
        for (id, pos) in groups.into_iter().flatten() {
            objects.get_mut(id).unwrap().position = pos;
        }
        Ok(true)
    }

    pub(super) fn solve_sockets(&mut self) -> Res<()> {
        if self.attachments.len() >= 256 && self.solve_islands()? {
            return Ok(());
        }
        let bounds = &self.socket_cache;
        let mut done = BTreeSet::new();
        let mut chain = Vec::new();
        for child in self.attachments.keys() {
            let mut current = child;
            while let Some(edge) = self.attachments.get(current) {
                if !done.insert(current) {
                    break;
                }
                chain.push(current);
                current = &edge.parent;
            }
            if chain.contains(&current) {
                return Err(format!("socket cycle through {current}"));
            }
            while let Some(id) = chain.pop() {
                let edge = &self.attachments[id];
                let parent = self.get(&edge.parent)?;
                let position = align(bounds, parent, parent.position, self.get(id)?, id, edge)?;
                Arc::make_mut(&mut self.objects)
                    .get_mut(id)
                    .unwrap()
                    .position = position;
            }
        }
        Ok(())
    }
}

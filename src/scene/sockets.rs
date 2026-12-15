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
    fraction: Vec3,
}
#[derive(Clone, Debug)]
pub(super) struct Attachment {
    socket: String,
    pub(super) parent: String,
    target: String,
}

#[derive(Default)]
struct Bounds(HashMap<*const crate::Mesh, (Vec3, Vec3)>);
impl Bounds {
    fn offset(&mut self, o: &Object, name: &str) -> Res<Vec3> {
        let s = o
            .sockets
            .get(name)
            .ok_or_else(|| format!("unknown socket {name}"))?;
        let &(lo, hi) = &*self.0.entry(Arc::as_ptr(&o.mesh)).or_insert_with(|| {
            let mut lo = Vec3::splat(f32::INFINITY);
            let mut hi = -lo;
            for p in &o.mesh.positions {
                let v = Vec3::from(*p);
                lo = lo.min(v);
                hi = hi.max(v);
            }
            (lo, hi)
        });
        Ok(o.rotation * (o.scale * (lo + (hi - lo) * s.fraction)))
    }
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
        for (child, source) in &self.linked {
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
        let mut bounds = Bounds::default();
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

    pub(super) fn solve_sockets(&mut self) -> Res<()> {
        let mut bounds = Bounds::default();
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
                let target = parent.position + bounds.offset(parent, &edge.target)?;
                let offset = bounds.offset(self.get(id)?, &edge.socket)?;
                let position = target - offset;
                if !position.is_finite()
                    || position.abs().max_element() > 1e6
                    || (position + offset).distance(target) > 0.001
                {
                    return Err(format!("cannot align {id}.{} within 1 mm", edge.socket));
                }
                Arc::make_mut(&mut self.objects)
                    .get_mut(id)
                    .unwrap()
                    .position = position;
            }
        }
        Ok(())
    }
}

//! All local edits, including previews, use the same evaluation and guards.
use super::*;
impl Model {
    pub fn local(&mut self, s: &Scene, mat: &str, kind: &str, args: &[&str]) -> Res<()> {
        if !self.cuts.is_empty() {
            return Err("apply the live cuts before a local edit".into());
        }
        let [op, rest @ ..] = args else {
            return Err("expected a local operation".into());
        };
        let c = Arc::make_mut(&mut self.base);
        match (kind, rest) {
            ("face", [expr, opts @ ..]) => {
                let Selection::Faces(fs) = c.selection(&self.selections, mat, "face", expr)? else {
                    unreachable!()
                };
                c.face_op(op, &fs, opts, s)?;
            }
            ("edge", opts) => c.edge_op(op, opts, &self.selections, mat, s)?,
            ("vertex", [expr, opts @ ..]) => {
                let Selection::Vertices(vs) = c.selection(&self.selections, mat, "vertex", expr)?
                else {
                    unreachable!()
                };
                c.vertex_op(op, &vs, opts)?;
            }
            _ => return Err("expected face, edge or vertex operation with selection".into()),
        }
        if c.sheet {
            c.boundaries()?;
        }
        Ok(())
    }
}
pub(super) fn preview(s: &Scene, name: &str, args: &[&str]) -> Res<String> {
    let [kind, rest @ ..] = args else {
        return Err("edit_preview id face|edge|vertex operation arguments".into());
    };
    let mut draft = obtain(s, name)?;
    let old = draft.base.clone();
    let count = draft.output.faces.len();
    draft.local(s, authored_slot(s, name)?, kind, rest)?;
    draft.evaluate(s, name)?;
    let new = &draft.base;
    let mut changed = FaceSet::new();
    let mut vertices = FaceSet::new();
    for (&k, f) in &old.faces {
        if new.faces.get(&k) != Some(f) || f.corners().any(|c| new.p.get(c.v) != Some(&old.p[c.v]))
        {
            changed.insert(k);
            vertices.extend(f.corners().map(|c| c.v));
        }
    }
    for (&k, f) in &new.faces {
        if changed.contains(&k) || !old.faces.contains_key(&k) {
            changed.insert(k);
            vertices.extend(f.corners().map(|c| c.v));
        }
    }
    let report = format!(
        "preview {name} triangles={count}->{} faces_affected={} vertices_affected={}",
        draft.output.faces.len(),
        Selection::Faces(changed).ids(0),
        Selection::Vertices(vertices).ids(0)
    );
    let mut copy = s.clone();
    commit(&mut copy, name, draft)?;
    refresh_cuts(&mut copy)?;
    Ok(report)
}

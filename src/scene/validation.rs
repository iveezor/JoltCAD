//! Reuse only exact immutable mesh allocations. Weak references prevent
//! address reuse, and Arc::make_mut detaches before an in-place UV edit.
use super::*;
use rayon::prelude::*;
use std::sync::{Mutex, Weak};

// Consecutive primitives often differ only in placement or paint. Keep four
// weak, batch-local templates. A detached or deleted mesh becomes a miss.
// Duplicate the arrays on a hit so only explicit links share mesh identity.
#[derive(Default)]
pub(super) struct Primitives<'a> {
    entries: [Option<Primitive<'a>>; 4],
    slot: usize,
}
struct Primitive<'a> {
    op: &'a str,
    args: [&'a str; 5],
    mesh: Weak<Mesh>,
}
impl<'a> Primitives<'a> {
    pub fn build(&mut self, fields: &[&'a str]) -> Option<Res<Arc<Mesh>>> {
        let [
            op @ ("box" | "sphere" | "cone" | "cylinder" | "torus"),
            _,
            rest @ ..,
        ] = fields
        else {
            return None;
        };
        let (values, _) = split_suffix(rest);
        if values.len() > 5 {
            return None;
        }
        // Batch tokens are nonempty. Empty strings unambiguously mark the end.
        let mut args = [""; 5];
        args[..values.len()].copy_from_slice(values);
        for p in self.entries.iter().flatten() {
            if p.op == *op
                && p.args == args
                && let Some(mesh) = p.mesh.upgrade()
            {
                return Some(Ok(Arc::new((*mesh).clone())));
            }
        }
        let result = shape(op, values);
        if let Ok(mesh) = &result {
            self.entries[self.slot] = Some(Primitive {
                op,
                args,
                mesh: Arc::downgrade(mesh),
            });
            self.slot = (self.slot + 1) % self.entries.len();
        }
        Some(result)
    }
}
type Issues = [usize; 3];
type Entry = (Weak<Mesh>, Issues);
#[derive(Debug, Default)]
pub(super) struct Audits(Mutex<HashMap<usize, Entry>>);

impl Audits {
    pub fn meshes(&self, scene: &Scene) -> HashMap<usize, Issues> {
        let mut answers = HashMap::with_capacity(scene.objects.len());
        let mut pending = Vec::new();
        let mut total = 0;
        {
            let cache = self.0.lock().unwrap_or_else(|e| e.into_inner());
            for o in scene.objects.values() {
                let ptr = Arc::as_ptr(&o.mesh) as usize;
                answers.entry(ptr).or_insert_with(|| {
                    if let Some((_, result)) = cache.get(&ptr) {
                        return *result;
                    }
                    total += o.tris();
                    pending.push(&o.mesh);
                    [0; 3]
                });
            }
        }
        if pending.is_empty() {
            return answers;
        }
        let validate = |m: &&Arc<Mesh>| surface::audit(m);
        // Avoid initializing Rayon for small scenes. Do not run hundreds
        // of large edge maps at once on high core count workstations.
        let results: Vec<Issues> = if total >= 16384 && pending.len() >= 4 {
            pending
                .par_iter()
                .with_min_len(pending.len().div_ceil(8))
                .map(validate)
                .collect()
        } else {
            pending.iter().map(validate).collect()
        };
        let mut cache = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if cache.len() + pending.len() > MAX_OBJECTS {
            cache.retain(|_, (w, _)| w.strong_count() != 0);
            if cache.len() + pending.len() > 2 * MAX_OBJECTS {
                cache.clear()
            }
        }
        for (m, issues) in pending.into_iter().zip(results) {
            let ptr = Arc::as_ptr(m) as usize;
            cache.insert(ptr, (Arc::downgrade(m), issues));
            answers.insert(ptr, issues);
        }
        answers
    }
}

// Explicit meshes have no dependencies on previous objects. Restrict the
// speculative work to linear-size input with a bounded journal. Publication,
// suffix validation, error order and generated IDs remain strictly serial.
pub(super) fn prepare(code: &str) -> HashMap<usize, Res<Arc<Mesh>>> {
    if !(64 << 10..=4 << 20).contains(&code.len()) {
        return HashMap::new();
    }
    let commands: Vec<_> = code
        .lines()
        .flat_map(|line| line.split("//").next().unwrap().split(';'))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .take(MAX_COMMANDS)
        .enumerate()
        .filter(|(_, s)| s.starts_with("mesh ") && s.len() > 160)
        .collect();
    if commands.len() < 8 {
        return HashMap::new();
    }
    let token = crate::operation::token();
    commands
        .par_iter()
        .with_min_len(commands.len().div_ceil(16))
        .filter_map(|&(i, cmd)| {
            if token.cancelled() {
                return None;
            }
            let fields: Vec<_> = cmd.split_whitespace().skip(2).collect();
            Some((i + 1, shape("mesh", split_suffix(&fields).0)))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repeated_primitives_match_independent_builds_after_edits_and_deletions() {
        let commands = [
            "mat red FA5522",
            "sphere a 1 16 8",
            "box x 1 2 3 .1 3",
            "sphere b 1 16 8 @1,2,3 :red",
            "uv a 3 4",
            "box y 1 2 3 .1 3 ^90,0,0",
            "delete x",
            "box z 1 2 3 .1 3",
            "sphere c 1 16 8",
            "sphere d 1 16 9",
            "cylinder peg 1 2 16",
            "cone cap 1 .1 2 16",
            "cylinder other 1 2 16",
            "torus ring 2 .2 32 12",
            "link b linked",
        ];
        let dir = Path::new(".");
        let mut separate = Scene::default();
        for cmd in commands {
            separate = separate.batch(cmd, dir).unwrap().0.unwrap();
        }
        let code = commands.join(";");
        let together = Scene::replay(&code, dir).unwrap();
        assert_eq!(separate.glb(None).unwrap(), together.glb(None).unwrap());
        let mesh = |name: &str| &together.objects[name].mesh;
        assert_ne!(mesh("a").uvs, mesh("c").uvs);
        assert_ne!(mesh("d").positions.len(), mesh("c").positions.len());
        assert!(!Arc::ptr_eq(mesh("b"), mesh("c")));
        assert!(Arc::ptr_eq(mesh("b"), mesh("linked")));
        let invalid = "box a 1 2 3 .1 3;box b 1 2 3 .1 3 6";
        let err = Scene::replay(invalid, dir).unwrap_err();
        assert_eq!(err, Scene::default().batch(invalid, dir).unwrap_err());
    }

    #[test]
    fn equal_counts_do_not_alias_distinct_geometry_or_split_instances() {
        let first = Scene::default()
            .batch(
                "box one 1 1 1;box two 1 1 1;link one other;require",
                Path::new("."),
            )
            .unwrap()
            .0
            .unwrap();
        let cache = &first.mesh_audits.0;
        assert_eq!(cache.lock().unwrap().len(), 2);
        let second = first
            .batch("mat blue 0088CC;paint two blue;require", Path::new("."))
            .unwrap()
            .0
            .unwrap();
        assert_eq!(cache.lock().unwrap().len(), 2);
        let third = second
            .batch("reshape one box 2 2 2;require", Path::new("."))
            .unwrap()
            .0
            .unwrap();
        assert_eq!(cache.lock().unwrap().len(), 3);
        assert_eq!(
            third.check(MAX_TRIS),
            Scene::default()
                .batch(
                    "box one 2 2 2;box two 1 1 1;link one other;mat blue 0088CC;paint two blue",
                    Path::new(".")
                )
                .unwrap()
                .0
                .unwrap()
                .check(MAX_TRIS)
        );
    }
}

#[cfg(test)]
mod reuse_tests {
    use super::*;

    #[test]
    fn unrelated_documents_share_only_unmodified_tools() {
        let first = Scene::default();
        let other = Scene::default();
        assert!(Arc::ptr_eq(&first.assemblies, &other.assemblies));
        assert!(Arc::ptr_eq(&first.topology, &other.topology));
        assert!(!Arc::ptr_eq(&first.mesh_audits, &other.mesh_audits));
        assert!(!Arc::ptr_eq(&first.socket_cache, &other.socket_cache));
        assert!(!Arc::ptr_eq(&first.inspection, &other.inspection));
        let metric = first.batch("units mm", Path::new(".")).unwrap().0.unwrap();
        assert!(!Arc::ptr_eq(&metric.assemblies, &other.assemblies));
        assert!(Arc::ptr_eq(&metric.topology, &other.topology));
        assert_eq!(
            other.batch("units", Path::new(".")).unwrap().2,
            Scene::default().batch("units", Path::new(".")).unwrap().2
        );
        assert_ne!(
            metric.batch("units", Path::new(".")).unwrap().2,
            other.batch("units", Path::new(".")).unwrap().2
        );
    }

    #[test]
    fn camera_and_material_tables_detach_only_on_edits_to_them() {
        let edit = |s: &Scene, code: &str| s.batch(code, Path::new(".")).unwrap().0.unwrap();
        let first = edit(
            &Scene::default(),
            "mat a 778899;box b 1 1 1 :a;camera hero 1 -4 1 0 0 0 40 36 120 120",
        );
        let moved = edit(&first, "move b 1 0 0;require");
        assert!(Arc::ptr_eq(&first.materials, &moved.materials));
        assert!(Arc::ptr_eq(&first.cameras, &moved.cameras));
        let coated = edit(&moved, "finish a coat=0.8");
        assert!(!Arc::ptr_eq(&coated.materials, &moved.materials));
        assert!(moved.materials["a"].finish.is_none());
        assert!(Arc::ptr_eq(&coated.cameras, &moved.cameras));
        let reframed = edit(&coated, "camera hero 1 -8 1 0 0 0 50 36 120 120");
        assert!(!Arc::ptr_eq(&coated.cameras, &reframed.cameras));
        assert!(Arc::ptr_eq(&reframed.materials, &coated.materials));
    }
    #[test]
    fn repeated_faces_cannot_overflow_audit_counts() {
        let mut mesh = crate::geometry::build("box", &["1", "1", "1"]).unwrap();
        assert_eq!(surface::audit(&mesh), [0, 0, 0]);
        let face = mesh.indices[0..3].to_vec();
        for _ in 0..256 {
            mesh.indices.extend_from_slice(&face);
        }
        assert_eq!(surface::audit(&mesh)[0], 3);
    }
}

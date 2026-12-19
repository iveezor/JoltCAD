//! Signed surface probes for a named pair, delegating to the shared flat-BVH
//! + solid-angle contact kernel in `scene::assemblies::contact`.
use super::*;

#[derive(Default, Clone, Copy)]
pub(super) struct Contact {
    pub gap: f64,
    pub depth: f64,
    pub crossing: bool,
}

pub(super) fn contact(
    a: (&[Vec3], &[[u32; 3]]),
    b: (&[Vec3], &[[u32; 3]]),
    work: &mut usize,
) -> Res<Contact> {
    let (gap, depth, crossing) = crate::Scene::mesh_contact(a, b, work)?;
    Ok(Contact {
        gap,
        depth,
        crossing,
    })
}

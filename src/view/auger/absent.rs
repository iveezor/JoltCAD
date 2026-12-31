//! Stands in for the renderer in builds without one.
use crate::Scene;
use std::path::Path;
pub(crate) const GUIDE: &str =
    "photo, icon and film need a build with the gpu or reference feature. Use render or trace.";
pub(crate) fn warm(_: &str) {}
pub(crate) fn write(_: &Scene, _: &[&str], _: &Path) -> Result<String, String> {
    Err(GUIDE.into())
}
pub(crate) fn preview(_: &Scene, _: &Path, _: &str) -> Result<(Vec<u8>, String), String> {
    Err(GUIDE.into())
}
pub(crate) fn preview_icons(
    scene: &Scene,
    dir: &Path,
    spec: &str,
) -> Result<(Vec<u8>, String), String> {
    preview(scene, dir, spec)
}
pub(crate) fn album(
    _: &Scene,
    _: &Path,
    _: &[super::marks::Shot],
    _: (usize, usize),
) -> Result<(Vec<Vec<u32>>, String), String> {
    Err(GUIDE.into())
}
pub(super) fn snapshot(
    _: &Scene,
    _: &Path,
    _: super::Saved,
    _: f32,
    _: bool,
) -> Result<String, String> {
    Err(GUIDE.into())
}

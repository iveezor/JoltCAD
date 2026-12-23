//! Stands in for the renderer in builds without one.
use crate::Scene;
use std::path::Path;
pub(crate) const GUIDE: &str =
    "photo and film need a build with the gpu or reference feature. Use render or trace.";
pub(crate) fn warm(_: &str) {}
pub(crate) fn write(_: &Scene, _: &[&str], _: &Path) -> Result<String, String> {
    Err(GUIDE.into())
}
pub(crate) fn preview(_: &Scene, _: &Path, _: &str) -> Result<(Vec<u8>, String), String> {
    Err(GUIDE.into())
}

//! Resolve only the application package. Never use a model directory or the
//! invoking process's working directory to discover executable scripts.
use std::path::{Path, PathBuf};
fn installed(exe: &Path) -> Option<&Path> {
    let parent = exe.parent()?;
    if parent.ends_with("JoltCAD.app/Contents/MacOS") {
        return exe.ancestors().nth(4);
    }
    if parent.join("JoltCAD.lua").is_file() && parent.join("API.md").is_file() {
        return Some(parent);
    }
    // Release bundles ship the engine at target/release/joltcad. Cargo also
    // uses target/<triple>/<profile> and target/<profile>/deps for tests.
    if let Some(target) = parent.ancestors().take(6).find(|p| p.ends_with("target"))
        && let Some(root) = target.parent()
        && ((root.join("Cargo.toml").is_file() && root.join("src/main.rs").is_file())
            || (parent.ends_with("target/release")
                && root.join("JoltCAD.lua").is_file()
                && root.join("API.md").is_file()))
    {
        return Some(root);
    }
    Some(parent)
}

#[doc(hidden)]
pub fn package() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let root = installed(&exe).ok_or("missing installation directory")?;
    Ok(root.to_owned())
}

/// These are trusted, explicit CLI subcommands, never scene edits or RPC
/// operations. Keep optional Python runtimes out of normal startup.
#[doc(hidden)]
pub fn worker(name: &str) -> Result<PathBuf, String> {
    let rel = match name {
        "designflow" => "scripts/designflow.py",
        "interchange" => "scripts/interchange.py",
        "precision" => "scripts/precision.py",
        "evaluation" => "benchmarks/comparison/evaluation.py",
        _ => return Err("unknown worker".into()),
    };
    let base = package()?.canonicalize().map_err(|e| e.to_string())?;
    let file = base.join(rel);
    if !file.is_file() || !file.canonicalize().is_ok_and(|p| p.starts_with(&base)) {
        return Err(format!(
            "missing {rel} in the JoltCAD installation. Extract the complete bundle"
        ));
    }
    Ok(file)
}
// Low-memory installations can lower the defaults. Read once, before the
// first allocation in each category. Values cannot raise the hard limits.
fn budget(name: &str, maximum: usize, minimum: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .map_or(maximum, |n| n.clamp(minimum, maximum))
        << 20
}
pub(crate) fn texture_limit() -> usize {
    static VALUE: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *VALUE.get_or_init(|| budget("JOLTCAD_TEXTURE_MIB", 256, 1))
}
pub(crate) fn history_limit() -> usize {
    static VALUE: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *VALUE.get_or_init(|| budget("JOLTCAD_HISTORY_MIB", 48, 0))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resources_are_relative_to_the_program() {
        assert_eq!(
            installed(Path::new("Folder/JoltCAD.app/Contents/MacOS/joltcad")),
            Some(Path::new("Folder"))
        );
        assert_eq!(
            installed(Path::new("Folder/joltcad-cli.exe")),
            Some(Path::new("Folder"))
        );
        assert!(worker("../attack").is_err());
    }
}

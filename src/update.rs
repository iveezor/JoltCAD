//! Desktop updates are installed beside each other. Never overwrite an open
//! executable or a user's project. Source builds don't participate.
use crate::{
    media::base64_decode,
    parse::{sha256_bytes_hex, sha256_finish, temp_path},
};
use ring::{digest, signature};
use serde_json::Value;
use std::{
    env, fs,
    io::{self, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const ORIGIN: &str = "https://github.com/iveezor/JoltCAD/releases";
const PUBLIC: &str = include_str!("../scripts/update-public.pem");
const RECORD: &str = "JoltCAD-update-v1";
const LIMIT: usize = 128 * 1024 * 1024;
type Result<T> = std::result::Result<T, String>;

pub fn build() -> u64 {
    option_env!("JOLTCAD_RELEASE_BUILD")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0)
}

pub fn enabled() -> bool {
    build() > 0 && env::var_os("JOLTCAD_NO_UPDATE").is_none()
}

fn platform() -> Result<&'static str> {
    match (env::consts::OS, env::consts::ARCH) {
        ("linux", "x86_64") => Ok("linux-x86_64"),
        ("macos", "aarch64") => Ok("macos-arm64"),
        ("macos", "x86_64") => Ok("macos-x86_64"),
        ("windows", "x86_64") => Ok("windows-x86_64"),
        _ => Err("Unsupported update target".into()),
    }
}

fn programs() -> &'static [&'static str] {
    if cfg!(windows) {
        &["joltcad-cli.exe", "JoltCAD.exe"]
    } else if cfg!(target_os = "macos") {
        &["JoltCAD.app/Contents/MacOS/joltcad"]
    } else {
        &["target/release/joltcad"]
    }
}

pub(crate) fn data_dir() -> Result<PathBuf> {
    let home = env::home_dir().ok_or("No home directory")?;
    let dir = if cfg!(windows) {
        env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or(home.join("AppData/Local"))
    } else if cfg!(target_os = "macos") {
        home.join("Library/Application Support")
    } else {
        env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or(home.join(".local/share"))
    };
    Ok(dir.join("JoltCAD"))
}

fn root() -> Result<PathBuf> {
    Ok(data_dir()?.join("updates").join(platform()?))
}

fn sha_file(path: &Path, limit: usize) -> Result<String> {
    let m = path.symlink_metadata().map_err(|e| e.to_string())?;
    if !m.is_file() || m.len() > limit as u64 {
        return Err("Invalid update file".into());
    }
    let mut file = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut ctx = digest::Context::new(&digest::SHA256);
    let mut buf = [0u8; 65536];
    let mut total = 0u64;
    loop {
        let n = file.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        total = total.saturating_add(n as u64);
        if total > limit as u64 {
            return Err("Invalid update file".into());
        }
        ctx.update(&buf[..n]);
    }
    Ok(sha256_finish(ctx))
}
fn read(path: &Path, limit: usize) -> Result<Vec<u8>> {
    let m = path.symlink_metadata().map_err(|e| e.to_string())?;
    if !m.is_file() || m.len() > limit as u64 {
        return Err("Invalid update file".into());
    }
    fs::read(path).map_err(|e| e.to_string())
}

struct Release {
    build: u64,
    tag: String,
    asset: String,
    hash: String,
    files: Value,
}
fn public_key() -> Result<Vec<u8>> {
    let der = base64_decode(PUBLIC.lines().nth(1).unwrap_or_default())?;
    der.get(12..44)
        .map(Vec::from)
        .ok_or("Invalid embedded key".into())
}

fn verify(data: &[u8], key: &[u8], target: &str) -> Result<Release> {
    let (sig, payload) = data.split_at_checked(64).ok_or("Truncated update record")?;
    signature::UnparsedPublicKey::new(&signature::ED25519, key)
        .verify(payload, sig)
        .map_err(|_| "Update signature rejected")?;
    let doc: Value = serde_json::from_slice(payload).map_err(|e| e.to_string())?;
    let entry = &doc["targets"][target];
    let tag = doc["tag"].as_str().ok_or("Missing release tag")?;
    let asset = entry["name"].as_str().ok_or("Missing platform package")?;
    let safe = |s: &str| {
        s.len() < 128
            && s.bytes()
                .all(|x| x.is_ascii_alphanumeric() || b"-._".contains(&x))
    };
    let build = doc["build"].as_u64().ok_or("Missing build number")?;
    if doc["format"] != "joltcad-update-v1"
        || !safe(tag)
        || !tag.starts_with('v')
        || !safe(asset)
        || !asset.starts_with("JoltCAD-")
        || !asset.contains(target)
        || build == 0
    {
        return Err("Incompatible release".into());
    }
    Ok(Release {
        build,
        tag: tag.to_owned(),
        asset: asset.to_owned(),
        hash: entry["sha256"]
            .as_str()
            .ok_or("Missing package hash")?
            .to_owned(),
        files: entry["files"].clone(),
    })
}
fn executable(dir: &Path, release: &Release, name: &str) -> Result<PathBuf> {
    let p = dir.join("JoltCAD").join(name);
    if release.files[name].as_str() != Some(&sha_file(&p, LIMIT)?) {
        return Err("Installed program did not match its signed digest".into());
    }
    Ok(p)
}
fn installed(root: &Path, key: &[u8], target: &str) -> Vec<(PathBuf, Release)> {
    let mut entries = Vec::new();
    for dir in fs::read_dir(root).into_iter().flatten().flatten() {
        let Some(number) = dir.file_name().to_str().and_then(|s| s.parse::<u64>().ok()) else {
            continue;
        };
        if number <= build() || !dir.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        if let Ok(data) = read(&dir.path().join(RECORD), 65536)
            && let Ok(release) = verify(&data, key, target)
            && release.build == number
        {
            entries.push((dir.path(), release));
        }
    }
    entries.sort_unstable_by_key(|e| std::cmp::Reverse(e.1.build));
    entries
}

/// The original launcher remains the stable MCP and desktop entry point.
pub fn forward() -> Option<i32> {
    if !enabled() || env::var_os("JOLTCAD_BOOTSTRAP").is_some() {
        return None;
    }
    let root = root().ok()?;
    let name = programs()[usize::from(cfg!(all(windows, feature = "desktop")))];
    for (dir, release) in installed(&root, &public_key().ok()?, platform().ok()?) {
        let Ok(program) = executable(&dir, &release, name) else {
            continue;
        };
        let mut cmd = Command::new(program);
        cmd.args(env::args_os().skip(1))
            .env("JOLTCAD_BOOTSTRAP", env::current_exe().ok()?);
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            let _ = cmd.exec();
        }
        #[cfg(not(unix))]
        if let Ok(status) = cmd.status() {
            return Some(status.code().unwrap_or(1));
        }
    }
    None
}

pub fn launcher() -> PathBuf {
    let exe = env::var_os("JOLTCAD_BOOTSTRAP")
        .map(PathBuf::from)
        .or_else(|| env::current_exe().ok())
        .unwrap_or_default();
    if cfg!(windows) && exe.with_file_name("joltcad-cli.exe").is_file() {
        return exe.with_file_name("joltcad-cli.exe");
    }
    exe
}

fn system(tool: &str) -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let base = PathBuf::from(env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()));
        let mut cmd = Command::new(base.join("System32").join(format!("{tool}.exe")));
        cmd.creation_flags(0x08000000);
        cmd
    }
    #[cfg(not(windows))]
    {
        for dir in ["/usr/bin", "/bin", "/usr/local/bin"] {
            let candidate = Path::new(dir).join(tool);
            if candidate.is_file() {
                return Command::new(candidate);
            }
        }
        Command::new(tool)
    }
}
fn download(url: &str, path: &Path, limit: usize) -> Result<()> {
    let result = system("curl")
        .args([
            "-q",
            "-fsSL",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--connect-timeout",
            "8",
            "--max-time",
            "120",
            "--retry",
            "1",
            "--max-filesize",
            &limit.to_string(),
            "-o",
        ])
        .arg(path)
        .arg(url)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("curl unavailable ({e})"))?;
    if !result.status.success() {
        return Err("Cannot reach GitHub releases".into());
    }
    let m = path.symlink_metadata().map_err(|e| e.to_string())?;
    if !m.is_file() || m.len() > limit as u64 {
        return Err("Invalid update file".into());
    }
    Ok(())
}
fn unpack(archive: &Path, dir: &Path) -> Result<()> {
    let mut cmd = if cfg!(target_os = "macos") {
        let mut c = system("ditto");
        c.args(["-x", "-k"]).arg(archive).arg(dir);
        c
    } else {
        let mut c = system("tar");
        c.arg(if cfg!(windows) { "-xf" } else { "-xzf" })
            .arg(archive)
            .arg("-C")
            .arg(dir);
        c
    };
    if !cmd
        .stdin(Stdio::null())
        .output()
        .is_ok_and(|o| o.status.success())
    {
        return Err("Could not extract update".into());
    }
    #[cfg(target_os = "macos")]
    if !system("codesign")
        .args(["--verify", "--deep", "--strict"])
        .arg(dir.join("JoltCAD/JoltCAD.app"))
        .output()
        .is_ok_and(|o| o.status.success())
    {
        return Err("Invalid Mac application signature".into());
    }
    Ok(())
}

struct Stage(PathBuf);
impl Drop for Stage {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn stage(
    root: &Path,
    key: &[u8],
    target: &str,
    check_only: bool,
    fetch: impl Fn(&str, &Path, usize) -> Result<()>,
) -> Result<String> {
    fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let mut nonce = [0; 12];
    use ring::rand::SecureRandom;
    ring::rand::SystemRandom::new()
        .fill(&mut nonce)
        .map_err(|_| "Cannot create staging area")?;
    let path = root.join(format!(".stage-{}", sha256_bytes_hex(&nonce)));
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&path)
            .map_err(|e| e.to_string())?;
    }
    #[cfg(not(unix))]
    fs::create_dir(&path).map_err(|e| e.to_string())?;
    let tmp = Stage(path);
    let record_path = tmp.0.join(RECORD);
    fetch(
        &format!("{ORIGIN}/latest/download/{RECORD}"),
        &record_path,
        65536,
    )?;
    let record = read(&record_path, 65536)?;
    let release = verify(&record, key, target)?;
    if release.build <= build() {
        return Ok("Up to date".into());
    }
    if installed(root, key, target).iter().any(|(dir, r)| {
        r.build >= release.build && programs().iter().all(|p| executable(dir, r, p).is_ok())
    }) {
        return Ok("Update ready · Reopen JoltCAD".into());
    }
    if check_only {
        return Ok(format!("{} available", release.tag));
    }
    let file = tmp.0.join(&release.asset);
    fetch(
        &format!("{ORIGIN}/download/{}/{}", release.tag, release.asset),
        &file,
        LIMIT,
    )?;
    if sha_file(&file, LIMIT)? != release.hash {
        return Err("Update checksum rejected".into());
    }
    unpack(&file, &tmp.0)?;
    fs::remove_file(file).map_err(|e| e.to_string())?;
    for name in programs() {
        executable(&tmp.0, &release, name)?;
    }
    let dest = root.join(release.build.to_string());
    if let Err(first) = fs::rename(&tmp.0, &dest) {
        if programs()
            .iter()
            .all(|n| executable(&dest, &release, n).is_ok())
        {
            return Ok("Update ready · Reopen JoltCAD".into());
        }
        // Remove a corrupt/partial prior install directory for this build so self-update heals.
        let corrupt = temp_path(root, ".corrupt", "");
        if dest.exists() && fs::rename(&dest, &corrupt).is_ok() {
            let _ = fs::remove_dir_all(&corrupt);
            fs::rename(&tmp.0, &dest).map_err(|e: io::Error| e.to_string())?;
        } else {
            return Err(first.to_string());
        }
    }
    Ok("Update ready · Reopen JoltCAD".into())
}

pub fn check(check_only: bool) -> Result<String> {
    if !enabled() {
        return Err(if build() == 0 {
            "Use a release download to update"
        } else {
            "Updates disabled by environment"
        }
        .into());
    }
    stage(&root()?, &public_key()?, platform()?, check_only, download)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};
    use serde_json::json;
    fn signed(pair: &Ed25519KeyPair, build: u64, chunks: &[u8], files: Value) -> Vec<u8> {
        let v = json!({"format":"joltcad-update-v1","tag":"v7.1.2","build":build,
            "targets":{"linux-x86_64":{"name":"JoltCAD-7.1.2-linux-x86_64.tar.gz","sha256":sha256_bytes_hex(chunks),"files":files}}});
        let payload = serde_json::to_vec(&v).unwrap();
        [pair.sign(&payload).as_ref(), &payload].concat()
    }
    #[test]
    fn requires_correct_signature_and_platform() {
        let pair = Ed25519KeyPair::from_seed_unchecked(&[4; 32]).unwrap();
        let key = pair.public_key().as_ref();
        let mut data = signed(&pair, 1, b"test", Value::Null);
        assert!(verify(&data, key, "linux-x86_64").is_ok());
        assert!(verify(&data, key, "macos-arm64").is_err());
        assert!(verify(&data, &public_key().unwrap(), "linux-x86_64").is_err());
        data[100] ^= 1;
        assert!(verify(&data, key, "linux-x86_64").is_err());
        assert!(verify(&data[..16], key, "linux-x86_64").is_err());
    }
    #[cfg(target_os = "linux")]
    #[test]
    fn offline_stage_rejects_damage_and_preserves_previous_installation() {
        let pair = Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
        let key = pair.public_key().as_ref();
        let base = env::temp_dir().join(format!(
            "joltcad-update-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&base).unwrap();
        let tmp = Stage(base);
        let name = programs()[0];
        let p = tmp.0.join("JoltCAD").join(name);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, b"verified").unwrap();
        let body = system("tar")
            .current_dir(&tmp.0)
            .args(["-czf", "-", "JoltCAD"])
            .output()
            .unwrap()
            .stdout;
        let version = build() + 1;
        let rec = signed(
            &pair,
            version,
            &body,
            json!({name:sha256_bytes_hex(b"verified")}),
        );
        let cache = tmp.0.join("test cache");
        let try_stage = |record: &[u8], package: &[u8], check| {
            stage(&cache, key, "linux-x86_64", check, |url, path, _| {
                let b = if url.ends_with(RECORD) {
                    record
                } else {
                    package
                };
                fs::write(path, b).unwrap();
                Ok(())
            })
        };
        assert!(try_stage(&rec, b"wrong", true).is_ok());
        assert!(try_stage(&rec, b"wrong", false).is_err());
        assert!(installed(&cache, key, "linux-x86_64").is_empty());
        try_stage(&rec, &body, false).unwrap();
        let versions = installed(&cache, key, "linux-x86_64");
        assert_eq!(versions.len(), 1);
        let (path, r) = &versions[0];
        let prog = executable(path, r, name).unwrap();
        let damaged = signed(
            &pair,
            version + 1,
            &body,
            json!({name:sha256_bytes_hex(b"tampered")}),
        );
        assert!(try_stage(&damaged, &body, false).is_err());
        assert_eq!(fs::read(&prog).unwrap(), b"verified");
        assert_eq!(fs::read_dir(&cache).unwrap().count(), 1);
        fs::write(&prog, b"replaced").unwrap();
        assert!(executable(path, r, name).is_err());
        // Re-staging the same build heals a corrupt install directory.
        try_stage(&rec, &body, false).unwrap();
        assert_eq!(fs::read(&prog).unwrap(), b"verified");
        assert_eq!(fs::read(p).unwrap(), b"verified");
    }
}

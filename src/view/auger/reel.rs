//! A video file through ffmpeg, fed with raw frames.
use super::{Res, operation};
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};

/// Encodes beside the target and only takes its name once it is complete.
pub(super) struct Reel {
    child: Child,
    staging: PathBuf,
}
impl Reel {
    pub fn open(target: &Path, (w, h): (usize, usize), fps: u32) -> Res<Self> {
        let folder = target.parent().unwrap_or(Path::new("."));
        let staging = crate::parse::temp_path(folder, ".forge-film", ".mp4");
        let mut command = Command::new("ffmpeg");
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut command, 0x08000000);
        // Players expect even sides and tagged Rec. 709 video levels.
        let child = command
            .args(["-v", "error", "-f", "rawvideo", "-pix_fmt", "rgb24"])
            .args(["-s", &format!("{w}x{h}"), "-r", &fps.to_string()])
            .args(["-i", "-", "-an", "-c:v", "libx264", "-crf", "14"])
            .args([
                "-vf",
                "pad=ceil(iw/2)*2:ceil(ih/2)*2,scale=out_color_matrix=bt709:out_range=tv",
            ])
            .args(["-pix_fmt", "yuv420p", "-colorspace", "bt709"])
            .args(["-color_primaries", "bt709", "-color_trc", "bt709"])
            .args(["-movflags", "+faststart", "-n"])
            .arg(&staging)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|_| "ffmpeg not found. Install it, or name a folder for numbered frames")?;
        Ok(Self { child, staging })
    }
    pub fn put(&mut self, rgb: &[u8]) -> Res<()> {
        let sent = self.child.stdin.as_mut().unwrap().write_all(rgb);
        sent.map_err(|_| self.complaint())
    }
    fn complaint(&mut self) -> String {
        drop(self.child.stdin.take());
        let mut text = String::new();
        if let Some(e) = self.child.stderr.as_mut() {
            let _ = e.take(4096).read_to_string(&mut text);
        }
        let line = text.lines().next().unwrap_or("stopped early");
        format!("ffmpeg: {line}")
    }
    pub fn close(mut self, target: &Path) -> Res<u64> {
        drop(self.child.stdin.take());
        if !self.child.wait().is_ok_and(|s| s.success()) {
            return Err(self.complaint());
        }
        operation::checkpoint()?;
        let error = |e: std::io::Error| e.to_string();
        if target.try_exists().map_err(error)? {
            return Err("file created concurrently".into());
        }
        let bytes = std::fs::metadata(&self.staging).map_err(error)?.len();
        std::fs::rename(&self.staging, target).map_err(error)?;
        Ok(bytes)
    }
}
impl Drop for Reel {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_file(&self.staging);
    }
}

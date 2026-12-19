//! Optional, benchmark-only resident session. Link against the library matching the CLI.
//! The driver supplies only internally generated commands in a fresh directory.
use joltcad::session::{Request, Session};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    env, fs,
    io::Write,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering::Relaxed},
    time::Instant,
};

struct Count;
static CALLS: AtomicU64 = AtomicU64::new(0);
static REQUESTED: AtomicU64 = AtomicU64::new(0);
#[global_allocator]
static ALLOC: Count = Count;

// Count allocation requests (including resize and zero fill), not live heap or RSS.
unsafe impl GlobalAlloc for Count {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        CALLS.fetch_add(1, Relaxed);
        REQUESTED.fetch_add(layout.size() as u64, Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        CALLS.fetch_add(1, Relaxed);
        REQUESTED.fetch_add(layout.size() as u64, Relaxed);
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        CALLS.fetch_add(1, Relaxed);
        REQUESTED.fetch_add(size as u64, Relaxed);
        unsafe { System.realloc(ptr, layout, size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args_os().skip(1);
    let dir = PathBuf::from(args.next().ok_or("missing directory")?);
    let edit = fs::read_to_string(args.next().ok_or("missing edit")?)?;
    let repeats: usize = args
        .next()
        .ok_or("missing count")?
        .to_string_lossy()
        .parse()?;
    let clip = args.next().is_some();
    if !(1..=100).contains(&repeats)
        || edit.len() > 4096
        || !edit.lines().all(|line| {
            matches!(
                line.split_whitespace().next(),
                Some("at" | "scale" | "require")
            )
        })
    {
        return Err("expected a bounded revision fixture".into());
    }
    let original = dir.join("original.forge");
    let before = fs::read(dir.join("original.glb"))?;
    let after = fs::read(dir.join("revised.glb"))?;
    let opts: &[&str] = if clip { &["beat"] } else { &[] };
    let mut times = Vec::new();
    for i in 0..repeats + 2 {
        let path = dir.join(format!("resident-{i}.forge"));
        fs::File::create_new(&path)?.write_all(&fs::read(&original)?)?;
        let start = Instant::now();
        let mut session = Session::open(&path)?;
        let open_ns = start.elapsed().as_nanos();
        if session.scene().export_glb(opts)? != before {
            return Err("resident library differs from the original CLI export".into());
        }
        let rev = session.revision().to_owned();
        let req = Request {
            code: &edit,
            revision: Some(&rev),
            ..Default::default()
        };
        CALLS.store(0, Relaxed);
        REQUESTED.store(0, Relaxed);
        let start = Instant::now();
        let result = session.apply(req)?;
        let commit_ns = start.elapsed().as_nanos();
        let calls = CALLS.load(Relaxed);
        let requested = REQUESTED.load(Relaxed);
        if !result.saved || rev == session.revision() {
            return Err("resident edit was not committed".into());
        }
        let output = dir.join(format!("resident-{i}.glb"));
        let start = Instant::now();
        let bytes = session.scene().export_glb(opts)?;
        fs::File::create_new(&output)?.write_all(&bytes)?;
        let export_ns = start.elapsed().as_nanos();
        if fs::read(&output)? != after || Session::open(&path)?.scene().export_glb(opts)? != after {
            return Err("resident output differs after save/reopen".into());
        }
        fs::remove_file(output)?;
        fs::remove_file(path)?;
        if i >= 2 {
            times.push(format!(
                r#"{{"reopen_ns":{open_ns},"commit_ns":{commit_ns},"export_ns":{export_ns},"allocations":{calls},"allocated_bytes":{requested}}}"#
            ));
        }
    }
    let mut out = fs::File::create_new(dir.join("resident.json"))?;
    writeln!(out, "[{}]", times.join(","))?;
    Ok(())
}

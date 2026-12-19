//! Per-request cancellation and timings. A job may be installed by a transport.
//! No global "current project" or shared cancellation bit between clients.
//! Workers copy only Token. Ordinary CLI/library callers install nothing.
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    io::{Seek, SeekFrom, Write},
    marker::PhantomData,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Default, Clone)]
pub struct Token {
    stop: Option<Arc<AtomicBool>>,
    until: Option<Instant>,
}
impl Token {
    /// Rayon can execute a nested task on the caller or another worker.
    /// Scope cancellation to this task and restore the thread's previous
    /// job on unwind. Never move callbacks or operation IDs across threads.
    pub(crate) fn on_worker<T>(&self, work: impl FnOnce() -> T) -> T {
        if self.stop.is_none() && self.until.is_none() {
            return work();
        }
        struct Restore(Option<Job>);
        impl Drop for Restore {
            fn drop(&mut self) {
                JOB.set(self.0.take());
            }
        }
        let now = Instant::now();
        let _restore = Restore(JOB.replace(Some(Job {
            token: self.clone(),
            start: now,
            last: now,
            stage: "worker",
            visits: 0,
            phases: BTreeMap::new(),
            marker: None,
            notify: None,
            cache: "none",
            preview_hit: false,
        })));
        work()
    }
    #[inline]
    pub fn cancelled(&self) -> bool {
        self.stop
            .as_ref()
            .is_some_and(|b| b.load(Ordering::Relaxed))
            || self.until.is_some_and(|t| Instant::now() >= t)
    }
    #[inline]
    pub fn check(&self) -> Result<(), String> {
        if self
            .stop
            .as_ref()
            .is_some_and(|b| b.load(Ordering::Relaxed))
        {
            return Err("cancelled before publication".into());
        }
        if self.until.is_some_and(|t| Instant::now() >= t) {
            return Err("deadline exceeded before publication".into());
        }
        Ok(())
    }
}
type Notify = Box<dyn Fn(u64, &'static str)>;
struct Job {
    token: Token,
    start: Instant,
    last: Instant,
    stage: &'static str,
    visits: u64,
    phases: BTreeMap<&'static str, Duration>,
    marker: Option<String>,
    notify: Option<Notify>,
    cache: &'static str,
    preview_hit: bool,
}
thread_local! {
    static JOB:RefCell<Option<Job>>=const{RefCell::new(None)};
}
#[must_use]
pub struct Scope(PhantomData<*const ()>);
impl Drop for Scope {
    fn drop(&mut self) {
        JOB.with_borrow_mut(Option::take);
    }
}
pub fn begin(
    start: Instant,
    stop: Arc<AtomicBool>,
    budget: Option<Duration>,
    marker: Option<String>,
    notify: Option<Notify>,
) -> Scope {
    let until = budget.and_then(|b| start.checked_add(b));
    JOB.set(Some(Job {
        token: Token {
            stop: Some(stop),
            until,
        },
        start,
        last: start,
        stage: "receive",
        phases: BTreeMap::new(),
        visits: 0,
        marker,
        notify,
        cache: "none",
        preview_hit: false,
    }));
    stage("dispatch");
    Scope(PhantomData)
}
#[inline]
pub fn token() -> Token {
    JOB.with_borrow(|j| j.as_ref().map(|j| j.token.clone()).unwrap_or_default())
}
#[inline]
pub fn checkpoint() -> Result<(), String> {
    JOB.with_borrow(|j| j.as_ref().map_or(Ok(()), |j| j.token.check()))
}
pub(crate) fn marker() -> Option<String> {
    JOB.with_borrow(|j| j.as_ref().and_then(|j| j.marker.clone()))
}
pub fn cache(warm: bool) {
    JOB.with_borrow_mut(|j| {
        if let Some(j) = j {
            j.cache = if warm { "warm" } else { "cold" };
        }
    })
}
pub(crate) fn preview_hit() {
    JOB.with_borrow_mut(|j| {
        if let Some(j) = j {
            j.preview_hit = true;
        }
    })
}
#[inline]
pub fn stage(name: &'static str) {
    JOB.with_borrow_mut(|job| {
        if let Some(j) = job {
            // A library caller can supply a static string too. Keep arbitrary
            // labels out of callbacks and the persisted phase dictionary.
            let name = match name {
                "dispatch"
                | "open"
                | "encode"
                | "parse"
                | "evaluate"
                | "commit"
                | "export"
                | "history"
                | "preview"
                | "publish"
                | "revision"
                | "replay_artwork"
                | "validate"
                | "trace"
                | "prepare"
                | "resolve"
                | "projection"
                | "profile-read"
                | "profile-pack"
                | "profile-report"
                | "mip_filter"
                | "cavity_geometry"
                | "cavity_masks"
                | "cavity_padding"
                | "inspection_encode"
                | "inspection_geometry"
                | "inspection_pass"
                | "inspection_quick"
                | "inspection_sample"
                | "inspection_trace" => name,
                _ => "other",
            };
            if name == j.stage {
                return;
            }
            let now = Instant::now();
            *j.phases.entry(j.stage).or_default() += now.saturating_duration_since(j.last);
            j.stage = name;
            j.last = now;
            j.visits += 1;
            if let Some(send) = &j.notify
                && (j.visits <= 24 || j.visits.is_multiple_of(128))
            {
                send(j.visits, name)
            }
        }
    });
}
pub fn valid_times(client: &Value) -> bool {
    client.as_object().is_some_and(|m| {
        m.iter().all(|(name, v)| {
            matches!(
                name.as_str(),
                "generation" | "transport" | "queue" | "return" | "user_to_send"
            ) && v.as_f64().is_some_and(|n| (0.0..=86_400_000.).contains(&n))
        })
    })
}
impl Scope {
    pub fn finish(self, outcome: &'static str, client_ms: &Value) -> Value {
        let mut j = JOB.take().expect("active operation");
        let now = Instant::now();
        *j.phases.entry(j.stage).or_default() += now.saturating_duration_since(j.last);
        let phases = j
            .phases
            .iter()
            .map(|(&name, d)| (name, d.as_micros() as u64))
            .collect::<BTreeMap<_, _>>();
        let client_ms = valid_times(client_ms).then_some(client_ms);
        let outcome = match outcome {
            "committed" | "trial" | "ok" | "replayed" | "cancelled" | "deadline" | "error" => {
                outcome
            }
            _ => "unknown",
        };
        let data = json!({"v":1,"event":"request","unix_ms":wall_ms(),"outcome":outcome,
          "elapsed_us":now.saturating_duration_since(j.start).as_micros() as u64,"cache":j.cache,"preview_hit":j.preview_hit,
          "phases_us":phases,"client_ms":client_ms});
        persist(&data);
        data
    }
}
fn wall_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

// Deliberately allow no command strings, document paths, user-supplied IDs,
// prompts or image data in the timing log. Logging is best effort and cannot
// turn an already committed edit into an error.
fn persist(row: &Value) {
    use std::fs::{self, OpenOptions};
    let override_path = std::env::var_os("JOLTCAD_TIMINGS");
    let custom = override_path.is_some();
    let path = match override_path {
        Some(p) if p == "off" || p == "0" || p.is_empty() => return,
        Some(p) => std::path::PathBuf::from(p),
        None => {
            let Some(dir) = crate::presence::cache_dir() else {
                return;
            };
            dir.with_file_name("timings.jsonl")
        }
    };
    if path.extension().is_none_or(|ext| ext != "jsonl") {
        return;
    }
    let Some(dir) = path.parent() else { return };
    if fs::create_dir_all(dir).is_err() || path.symlink_metadata().is_ok_and(|m| !m.is_file()) {
        return;
    }
    let mut options = OpenOptions::new();
    // Use write(true) + explicit seek(End(0)) under the exclusive lock instead
    // of append(true), so Windows set_len(0) rotation has FILE_WRITE_DATA.
    options.create(true).read(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let Ok(mut f) = options.open(&path) else {
        return;
    };
    if f.try_lock().is_err() {
        return;
    }
    let Ok(meta) = f.metadata() else {
        return;
    };
    if !meta.is_file() {
        return;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.nlink() != 1 {
            return;
        }
    }
    if meta.len() > 0 {
        use std::io::{BufRead, BufReader, Read};
        let mut header = String::new();
        if BufReader::new((&f).take(8192))
            .read_line(&mut header)
            .is_err()
        {
            return;
        }
        let Ok(first) = serde_json::from_str::<Value>(&header) else {
            return;
        };
        if first["v"] != 1
            || !first["unix_ms"].is_number()
            || !matches!(first["event"].as_str(), Some("request" | "viewer"))
        {
            return;
        }
        // Only roll the application's own bounded log. A custom destination is
        // append-only, and stops receiving events when the budget is exhausted.
        if meta.len() >= 2 << 20 && (custom || f.set_len(0).is_err()) {
            return;
        }
    }
    if f.seek(SeekFrom::End(0)).is_err() {
        return;
    }
    let mut line = row.to_string();
    line.push('\n');
    let _ = f.write_all(line.as_bytes());
}
pub(crate) fn viewer_ready(load: Instant, last_write: Option<SystemTime>) {
    let lag = last_write
        .and_then(|when| when.elapsed().ok())
        .filter(|d| d.as_secs() < 120)
        .map(|v| v.as_micros() as u64);
    persist(
        &json!({"v":1,"event":"viewer","unix_ms":wall_ms(),"reload_to_frame_us":load.elapsed().as_micros() as u64,"write_to_frame_us":lag}),
    );
}

pub fn prefix(id: &str) -> String {
    format!(
        "// forge:operation {} ",
        crate::parse::sha256_bytes_hex(id.as_bytes())
    )
}
pub fn tag(id: &str, args: &Value) -> String {
    let mut canonical = args.clone();
    for key in ["metrics", "deadline_ms", "client_ms"] {
        if let Some(map) = canonical.as_object_mut() {
            map.remove(key);
        }
    }
    format!(
        "{}{}\n",
        prefix(id),
        crate::parse::sha256_bytes_hex(canonical.to_string().as_bytes())
    )
}
pub fn valid_id(id: &str) -> bool {
    id.len() <= 64 && crate::delivery::safe(id)
}

pub fn diagnostic(error: &str) -> Value {
    let (index, command) = error
        .strip_prefix("command ")
        .and_then(|s| s.split_once(" ("))
        .map(|(i, c)| {
            (
                i.parse::<usize>().ok(),
                c.split_once("): ").map_or("", |(v, _)| v),
            )
        })
        .unwrap_or((None, ""));
    let mut words = command.split_whitespace();
    let feature = words.next();
    let item = words.next();
    let field = |key: &str| {
        error
            .split_whitespace()
            .find_map(|s| s.strip_prefix(key))
            .map(|v| v.trim_end_matches([',', ';']))
    };
    let limit = field("limit_m=").and_then(|v| v.parse::<f64>().ok());
    let (code, hint) = if error.starts_with("cancelled") {
        (
            "cancelled",
            "Use receipt with the operation ID to check the result.",
        )
    } else if error.starts_with("deadline exceeded") {
        ("deadline", "Increase deadline_ms or split the request.")
    } else if error.contains("op_id conflict") {
        (
            "conflict",
            "Use the original operation arguments or assign a new ID.",
        )
    } else if error.contains("current rev=") || error.contains("changed externally") {
        (
            "revision",
            "Read workspace and inspect the new revision before editing.",
        )
    } else if error.contains("document busy") {
        ("busy", "Retry with the same revision and operation ID.")
    } else if limit.is_some() {
        (
            "limit",
            "Use a smaller positive radius than limit_m. Keep the same object.",
        )
    } else if error.contains("limit") || error.contains("budget") || error.contains("exceed") {
        (
            "budget",
            "Check limits and reduce the selection, size or sample count.",
        )
    } else if error.contains("unknown") || error.contains("not found") {
        (
            "missing",
            "Check the exact name with list, materials or help.",
        )
    } else {
        (
            "invalid",
            "Use help with the command name and retry only the rejected batch.",
        )
    };
    let unit = match feature {
        Some("bevel" | "fillet" | "move" | "at" | "box" | "sphere" | "extrude") => Some("m"),
        Some("rotate") => Some("deg"),
        _ => None,
    };
    json!({"code":code,"feature":feature,"index":index,"item":item,"command":command,
           "items":item.into_iter().collect::<Vec<_>>(),
           "corner":field("corner="),"edge":field("edge="),"unit":unit,
           "limit_m":limit,"tolerance_m":field("tolerance_m=").and_then(|s|s.parse::<f64>().ok()),"repair":hint})
}

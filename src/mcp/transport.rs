//! Only the reader runs concurrently. Every command still executes in the
//! same serial session, with a bounded queue. Cancellation never waits for
//! the next command to start.
use super::*;
use std::{
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Instant,
};

pub(super) struct Frame {
    pub request: Value,
    pub stop: Arc<AtomicBool>,
    pub received: Instant,
}

fn write(reply: &Value) -> Result<(), String> {
    let mut out = std::io::stdout().lock();
    serde_json::to_writer(&mut out, reply).map_err(|e| e.to_string())?;
    writeln!(out)
        .and_then(|_| out.flush())
        .map_err(|e| e.to_string())
}

pub(super) fn progress(token: &Value, step: u64, stage: &str) {
    let _ = write(
        &json!({"jsonrpc":"2.0","method":"notifications/progress","params":{"progressToken":token,"progress":step,"message":stage}}),
    );
}
type Pending = Arc<Mutex<Vec<(Value, Weak<AtomicBool>)>>>;

fn receive(tx: mpsc::SyncSender<Frame>, pending: Pending) -> Result<(), String> {
    let mut input = std::io::stdin().lock();
    loop {
        let mut bytes = Vec::new();
        let n = input
            .by_ref()
            .take(1 << 20)
            .read_until(b'\n', &mut bytes)
            .map_err(|e| e.to_string())?;
        let received = Instant::now();
        if n == 0 {
            return Ok(());
        }
        if n == 1 << 20 && !bytes.ends_with(b"\n") {
            input.skip_until(b'\n').map_err(|e| e.to_string())?;
            write(&error(&Value::Null, -32600, "RPC frame exceeds 1 MiB"))?;
            continue;
        }
        let Ok(request) = serde_json::from_slice::<Value>(&bytes) else {
            write(&error(&Value::Null, -32700, "Parse error"))?;
            continue;
        };
        let stop = Arc::new(AtomicBool::new(false));
        if request["jsonrpc"] == "2.0"
            && request.get("id").is_none()
            && request["method"] == "notifications/cancelled"
        {
            let id = &request["params"]["requestId"];
            let active = pending.lock().unwrap_or_else(|e| e.into_inner());
            for (key, flag) in active.iter() {
                if key == id
                    && let Some(flag) = flag.upgrade()
                {
                    flag.store(true, Ordering::Relaxed)
                }
            }
            continue;
        }
        if request["method"] == "tools/call"
            && let Some(id) = request.get("id")
        {
            let mut active = pending.lock().unwrap_or_else(|e| e.into_inner());
            active.retain(|(_, flag)| flag.strong_count() != 0);
            active.push((id.clone(), Arc::downgrade(&stop)));
        }
        match tx.try_send(Frame {
            request,
            stop,
            received,
        }) {
            Ok(()) => {}
            Err(mpsc::TrySendError::Disconnected(_)) => return Ok(()),
            Err(mpsc::TrySendError::Full(frame)) => {
                if let Some(id) = frame.request.get("id") {
                    write(&error(id, -32000, "Request queue full, retry"))?;
                }
            }
        }
    }
}
pub(super) fn run(peer: &mut Peer) -> Result<(), String> {
    let (tx, rx) = mpsc::sync_channel(16);
    let pending = Pending::default();
    let reader = std::thread::Builder::new()
        .name("jolt-stdio".into())
        .spawn(move || receive(tx, pending))
        .map_err(|e| e.to_string())?;
    for frame in rx {
        if let Some(reply) = handle(peer, &frame) {
            write(&reply)?
        }
    }
    reader.join().map_err(|_| "stdio reader interrupted")?
}

//! Only the reader runs concurrently. Every command still executes in the
//! same serial session, with a bounded queue. Cancellation never waits for
//! the next command to start.
use super::*;
use std::{
    sync::{
        Arc, Weak,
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

fn disconnected(e: &std::io::Error) -> bool {
    e.kind() == std::io::ErrorKind::BrokenPipe || cfg!(windows) && e.raw_os_error() == Some(232)
}

fn valid_id(id: &Value) -> bool {
    id.is_i64() || id.is_u64() || id.is_string()
}

fn write(reply: &Value) -> Result<bool, String> {
    let mut buf = serde_json::to_vec(reply).map_err(|e| e.to_string())?;
    buf.push(b'\n');
    let mut out = std::io::stdout().lock();
    match out.write_all(&buf).and_then(|_| out.flush()) {
        Ok(()) => Ok(true),
        Err(e) if disconnected(&e) => Ok(false),
        Err(e) => Err(e.to_string()),
    }
}

pub(super) fn progress(token: &Value, step: u64, stage: &str) {
    let _ = write(
        &json!({"jsonrpc":"2.0","method":"notifications/progress","params":{"progressToken":token,"progress":step,"message":stage}}),
    );
}

fn receive(tx: mpsc::SyncSender<Frame>) -> Result<(), String> {
    let mut input = std::io::stdin().lock();
    let mut bytes = Vec::new();
    let mut pending: Vec<(Value, Weak<AtomicBool>)> = Vec::new();
    loop {
        bytes.clear();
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
            if !write(&error(&Value::Null, -32600, "RPC frame exceeds 1 MiB"))? {
                return Ok(());
            }
            continue;
        }
        if bytes.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let Ok(request) = serde_json::from_slice::<Value>(&bytes) else {
            if !write(&error(&Value::Null, -32700, "Parse error"))? {
                return Ok(());
            }
            continue;
        };
        let stop = Arc::new(AtomicBool::new(false));
        if request["jsonrpc"] == "2.0"
            && request.get("id").is_none()
            && request["method"] == "notifications/cancelled"
        {
            let id = &request["params"]["requestId"];
            for (key, flag) in &pending {
                if key == id
                    && let Some(flag) = flag.upgrade()
                {
                    flag.store(true, Ordering::Relaxed)
                }
            }
            continue;
        }
        if request["method"] == "tools/call"
            && let Some(id) = request.get("id").filter(|id| valid_id(id))
        {
            pending.retain(|(_, flag)| flag.strong_count() != 0);
            pending.push((id.clone(), Arc::downgrade(&stop)));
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
                    let reply = if valid_id(id) {
                        error(id, -32000, "Request queue full, retry")
                    } else {
                        error(&Value::Null, -32600, "Invalid Request")
                    };
                    if !write(&reply)? {
                        return Ok(());
                    }
                }
            }
        }
    }
}
pub(super) fn run(peer: &mut Peer) -> Result<(), String> {
    let (tx, rx) = mpsc::sync_channel(16);
    let reader = std::thread::Builder::new()
        .name("jolt-stdio".into())
        .spawn(move || receive(tx))
        .map_err(|e| e.to_string())?;
    for frame in rx {
        if let Some(reply) = handle(peer, &frame)
            && !write(&reply)?
        {
            return Ok(());
        }
    }
    reader.join().map_err(|_| "stdio reader interrupted")?
}

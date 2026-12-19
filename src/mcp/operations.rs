//! Optional request envelope. Legacy clients can continue sending just code.
use super::*;
use joltcad::operation as job;
use std::{collections::VecDeque, time::Duration};

struct Record {
    id: String,
    tag: String,
    status: &'static str,
    rev: String,
    error: Option<String>,
    retryable: bool,
}
fn is_retryable(error: &str) -> bool {
    error.starts_with("cancelled")
        || error.starts_with("deadline exceeded")
        || error.contains("document busy")
        || error.starts_with("The active project changed")
}
#[derive(Default)]
pub(super) struct Receipts(VecDeque<Record>);
impl Receipts {
    fn find(&self, id: &str) -> Option<&Record> {
        self.0.iter().rev().find(|r| r.id == id)
    }
    fn remember(&mut self, r: Record) {
        if self.0.len() >= 128 {
            self.0.pop_front();
        }
        self.0.push_back(r);
    }
}
fn text(t: String) -> Value {
    json!({"content":[{"type":"text","text":t}]})
}
fn failure(e: &str) -> Value {
    json!({"isError":true,"content":[{"type":"text","text":e}],"structuredContent":{"diagnostic":job::diagnostic(e)}})
}
struct Envelope<'a> {
    code: &'a str,
    id: Option<&'a str>,
    timeout: Option<Duration>,
}

fn parse(args: &Value) -> Result<Envelope<'_>, String> {
    let code = args["code"].as_str().ok_or("code string required")?.trim();
    let timeout = args
        .get("deadline_ms")
        .map(|v| {
            v.as_u64()
                .filter(|n| (1..=3_600_000).contains(n))
                .map(Duration::from_millis)
                .ok_or("deadline_ms must be 1..3600000")
        })
        .transpose()?;
    args.get("metrics")
        .map(|v| v.as_bool().ok_or("metrics must be boolean"))
        .transpose()?;
    let client = &args["client_ms"];
    if args.get("client_ms").is_some() && !job::valid_times(client) {
        return Err("client_ms expects local durations in milliseconds, generation, transport, queue, return or user_to_send".into());
    }
    let id = args
        .get("op_id")
        .map(|v| {
            v.as_str()
                .filter(|v| job::valid_id(v))
                .ok_or("op_id requires 1..64 safe ASCII characters")
        })
        .transpose()?;
    Ok(Envelope { code, id, timeout })
}

fn current(peer: &Peer) -> Result<&str, String> {
    peer.session
        .as_ref()
        .map_or(Ok("none"), Session::checked_revision)
}

// Install a scope even for failed envelope validation and retries. Those
// requests consume time too. Never copy rejected fields into the trace.
pub(super) fn invoke(peer: &mut Peer, frame: &transport::Frame) -> Value {
    let p = &frame.request["params"];
    let args = &p["arguments"];
    let parsed = parse(args);
    let id = parsed.as_ref().ok().and_then(|e| e.id);
    let timeout = parsed.as_ref().ok().and_then(|e| e.timeout);
    let code = parsed.as_ref().map_or("", |e| e.code);
    let tag = id.map(|id| job::tag(id, args));
    let client = &args["client_ms"];
    let notify = p["_meta"]
        .get("progressToken")
        .filter(|v| v.is_number() || v.is_string())
        .map(|t| {
            let t = t.clone();
            Box::new(move |i: u64, label: &'static str| transport::progress(&t, i, label))
                as Box<dyn Fn(u64, &'static str)>
        });
    let scope = job::begin(
        frame.received,
        frame.stop.clone(),
        timeout,
        tag.clone(),
        notify,
    );
    job::cache(peer.session.is_some());
    let mut remember = false;
    let mut replay = false;
    let receipt = code
        .strip_prefix("receipt")
        .filter(|s| s.starts_with(char::is_whitespace))
        .map(str::trim);
    let result = (|| -> Result<Value, String> {
        parsed?;
        job::checkpoint()?;
        if (id.is_some() || receipt.is_some())
            && peer.follow
            && peer.session.is_some()
            && projects::current()? != peer.path
        {
            return Err("The active project changed. Call workspace before continuing.".into());
        }
        if let Some(name) = receipt
            && args.as_object().is_some_and(|a| !has_edit_args(a))
            && let Some(r) = peer.receipts.find(name)
        {
            return Ok(text(format!(
                "rev={} outcome={} recorded_rev={}",
                current(peer)?,
                r.status,
                r.rev
            )));
        }
        if let Some(id) = id
            && let Some(r) = peer.receipts.find(id)
        {
            if tag.as_deref() != Some(&r.tag) {
                return Err("op_id conflict. A different request used this ID.".into());
            }
            if !r.retryable {
                replay = true;
                if let Some(e) = &r.error {
                    return Err(e.clone());
                }
                return Ok(text(format!(
                    "rev={} replayed=true outcome={} recorded_rev={}",
                    current(peer)?,
                    r.status,
                    r.rev
                )));
            }
        }
        remember = true;
        call(peer, args)
    })();
    let (mut answer, status, reason) = match result {
        Ok(mut v) => {
            let status = if v["_saved"] == true {
                "committed"
            } else if code.starts_with("trial ") {
                "trial"
            } else {
                "ok"
            };
            if let Some(obj) = v.as_object_mut() {
                obj.remove("_saved");
            }
            (v, status, None)
        }
        Err(e) => {
            let status = if e.starts_with("cancelled") {
                "cancelled"
            } else if e.starts_with("deadline exceeded") {
                "deadline"
            } else {
                "error"
            };
            (failure(&e), status, Some(e))
        }
    };
    let queue_abort = !remember
        && receipt.is_none()
        && matches!(status, "cancelled" | "deadline")
        && id.is_some_and(|id| !peer.receipts.find(id).is_some_and(|r| !r.retryable));
    if (remember || queue_abort)
        && let (Some(id), Some(tag)) = (id, tag)
    {
        let retryable = reason.as_deref().is_some_and(is_retryable);
        peer.receipts.remember(Record {
            id: id.into(),
            tag,
            status,
            rev: peer
                .session
                .as_ref()
                .map_or("none", Session::revision)
                .to_owned(),
            error: reason,
            retryable,
        });
    }
    let timing = scope.finish(
        if replay && status == "ok" {
            "replayed"
        } else {
            status
        },
        client,
    );
    if args["metrics"] == true {
        answer["structuredContent"]["timings"] = timing;
    }
    answer
}

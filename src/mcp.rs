use base64::{Engine, engine::general_purpose::STANDARD};
use joltcad::{
    presence::{Channel, Client},
    session::{Request, Session},
};
use serde_json::{Value, json};
use std::io::{BufRead, Read, Write};

const TASK_RULE: &str = "Each task starts automatically. After ALL calls and final checks, before reporting completion, call joltcad once with code='done' alone. Never send it between steps. Use code='cancel' alone if abandoning the task.";

fn tool() -> Value {
    json!({
        "name":"joltcad",
        "description":format!("{TASK_RULE} Edit one persistent Z-up mesh scene. Batch with ; or newlines, atomic. Prefix a batch with 'trial ' for an unsaved draft. code='workspace' for local scene and CLI paths, 'help' for grammar, 'help workflow' for large builds or separate projects, 'help shots' for camera animation. Try 'box part 2 1 .5 .04 @0,0,.25;check'. Queries: stats, inspect id, list. Game workflows: help game, atlas, motion, optimize, effects (lighting, images, particles). Standalone: source, export name.glb, studio folder, uvkit * folder, frames clip folder, undo/clear (rev)."),
        "inputSchema":{"type":"object","additionalProperties":false,"required":["code"],"properties":{
            "code":{"type":"string","maxLength":65536},
            "rev":{"type":"string","description":"Only edit this revision"},
            "replace":{"type":"boolean","description":"Rebuild from empty, needs rev"},
            "preview":{"type":"array","description":"PNG [azimuth,elevation] in degrees, optional third number for seconds","items":{"type":"number"},"minItems":2,"maxItems":3}
        }}
    })
}
fn call(session: &mut Session, peer: &mut Peer, args: &Value) -> Result<Value, String> {
    let a = args.as_object().ok_or("expected arguments object")?;
    if a.keys()
        .any(|k| !matches!(k.as_str(), "code" | "rev" | "replace" | "preview"))
    {
        return Err("unknown argument".into());
    }
    let code = args["code"].as_str().ok_or("code string required")?;
    if matches!(code.trim(), "done" | "cancel") {
        if a.len() != 1 {
            return Err("Send done or cancel alone, with no other arguments".into());
        }
        // Transport controls never read or write the scene or its undo journal.
        if let Some(client) = peer.client.as_mut() {
            client.finish();
        }
        let text = format!("rev={} task={}", session.revision(), code.trim());
        return Ok(json!({"content":[{"type":"text","text":text}]}));
    }
    let revision = a
        .get("rev")
        .map(|v| v.as_str().ok_or("expected rev string"))
        .transpose()?;
    let replace = a
        .get("replace")
        .map(|v| v.as_bool().ok_or("expected replace boolean"))
        .transpose()?
        .unwrap_or(false);
    let mut seconds = 0.;
    let preview = if let Some(p) = a.get("preview") {
        let p = p
            .as_array()
            .filter(|p| matches!(p.len(), 2 | 3))
            .ok_or("preview is [azimuth,elevation] or [azimuth,elevation,seconds]")?;
        if let Some(t) = p.get(2) {
            seconds = t.as_f64().ok_or("expected seconds")? as f32;
        }
        Some((
            640,
            512,
            p[0].as_f64().ok_or("expected azimuth")? as f32,
            p[1].as_f64().ok_or("expected elevation")? as f32,
        ))
    } else {
        None
    };
    // Some lightweight hosts go straight to tools/call. Keep this client's
    // task open across previews, retries, and gaps between model decisions.
    peer.connect();
    if let Some(client) = peer.client.as_mut() {
        client.begin();
    }
    let response = session.apply_at(
        Request {
            code,
            revision,
            replace,
            preview,
        },
        seconds,
    )?;
    let mut blocks = vec![json!({"type":"text","text":response.text})];
    if let Some(png) = response.png {
        blocks.push(json!({"type":"image","mimeType":"image/png","data":STANDARD.encode(png)}))
    }
    Ok(json!({"content":blocks}))
}
fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}
struct Peer {
    channel: Channel,
    initialized: bool,
    client: Option<Client>,
}
impl Peer {
    fn connect(&mut self) {
        if self.client.is_none() {
            self.client = self.channel.connect();
        }
    }
}
fn handle(s: &mut Session, peer: &mut Peer, r: &Value) -> Option<Value> {
    let id = &r["id"];
    if r["jsonrpc"] != "2.0"
        || !r["method"].is_string()
        || (r.get("id").is_some() && !(id.is_i64() || id.is_u64() || id.is_string()))
    {
        return Some(error(&Value::Null, -32600, "Invalid Request"));
    }
    if peer.initialized && r.get("id").is_none() && r["method"] == "notifications/initialized" {
        peer.connect();
    }
    r.get("id")?;
    let p = &r["params"];
    let result = match r["method"].as_str()? {
        "initialize" => {
            peer.initialized = true;
            let v = p["protocolVersion"]
                .as_str()
                .filter(|v| matches!(*v, "2024-11-05" | "2025-03-26" | "2025-06-18"))
                .unwrap_or("2025-11-25");
            json!({"protocolVersion":v,"instructions":TASK_RULE,"capabilities":{"tools":{}},"serverInfo":{"name":"joltcad","version":env!("CARGO_PKG_VERSION")}})
        }
        "ping" => json!({}),
        "tools/list" => {
            if peer.initialized {
                peer.connect();
            }
            json!({"tools":[tool()]})
        }
        "tools/call" if p["name"] == "joltcad" => match call(s, peer, &p["arguments"]) {
            Ok(v) => v,
            Err(e) => json!({"isError":true,"content":[{"type":"text","text":e}]}),
        },
        "tools/call" => return Some(error(id, -32602, "Unknown tool")),
        _ => return Some(error(id, -32601, "Method not found")),
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}
pub fn serve(mut session: Session, path: &std::path::Path) -> Result<(), String> {
    let mut peer = Peer {
        channel: Channel::new(path),
        initialized: false,
        client: None,
    };
    let mut input = std::io::stdin().lock();
    let mut out = std::io::stdout().lock();
    loop {
        let mut bytes = Vec::new();
        let n = input
            .by_ref()
            .take(1 << 20)
            .read_until(b'\n', &mut bytes)
            .map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        let reply = if n == 1 << 20 && !bytes.ends_with(b"\n") {
            input.skip_until(b'\n').map_err(|e| e.to_string())?;
            Some(error(&Value::Null, -32600, "RPC frame exceeds 1 MiB"))
        } else {
            match serde_json::from_slice(&bytes) {
                Ok(r) => handle(&mut session, &mut peer, &r),
                Err(_) => Some(error(&Value::Null, -32700, "Parse error")),
            }
        };
        if let Some(r) = reply {
            writeln!(out, "{r}")
                .and_then(|_| out.flush())
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

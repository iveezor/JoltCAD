use base64::{Engine, engine::general_purpose::STANDARD};
use joltcad::{
    presence::{Channel, Client},
    projects,
    session::{Request, Session},
};
use serde_json::{Value, json};
use std::io::{BufRead, Read, Write};

const ASK: &str = "Ask the user whether to continue this existing project or start a new one. Wait for their answer. Only after confirmation send project continue with the current rev, or project new.";
const TASK_RULE: &str = "First call: code='start BATCH' for a new build (blank only, auto-checks) or code='workspace'. On project=ask, ask the user to continue or start fresh and wait. Then project continue with rev or project new. After all checks send code='done' alone once, or code='cancel' if abandoning. Block silhouette before detail, test bends with strain, match poses before joinclip, reserve contrast for one cue (fxcheck). See help craft.";

fn tool() -> Value {
    json!({
        "name":"joltcad",
        "description":format!("{TASK_RULE} Z up, meters. Batch with ;. Example: start kit arch portal;fx glow gate 0 0 0;lighting studio 18. kit ID tower|bridge|portal|door|clock|plaque [at=x,y,z] [palette=dawn|jade|dusk]. fx ID gate|fountain|beacon|halo x y z [scale [RRGGBB]]. Custom: box ID 2 1 .5 .04 @0,0,.25;require. Draft: trial BATCH then accept TOKEN. Save camera ID and request preview=review:ID. See help maps, wear, bake, mesh, sweep, text, deform, lod, trace. Queries: stats, list, inspect ID, help VERB, help effects|game|workflow. Standalone: studio folder, export name.glb, undo (rev)."),
        "inputSchema":{"type":"object","additionalProperties":false,"required":["code"],"properties":{
            "code":{"type":"string","maxLength":65536},
            "rev":{"type":"string","description":"Only edit this revision"},
            "replace":{"type":"boolean","description":"Rebuild from empty, needs rev"},
            "preview":{"description":"PNG. review:CAMERA[:reference.png] compares accepted or reference, proposed and 4x difference. model = front/side silhouettes, solid and saved view. Or [az,el] degrees, add seconds for one frame or start,end for four moments.","oneOf":[{"type":"string","enum":["model"]},{"type":"string","pattern":"^review:.+"},{"type":"array","items":{"type":"number"},"minItems":2,"maxItems":4}]}
        }}
    })
}
fn call(peer: &mut Peer, args: &Value) -> Result<Value, String> {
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
        if let Some(session) = peer.session.as_mut() {
            session.discard_draft()
        }
        // Transport controls never read or write the scene or its undo journal.
        if let Some(client) = peer.client.as_mut() {
            client.finish();
        }
        if peer.follow {
            peer.client = None;
        }
        let rev = peer.session.as_ref().map_or("none", Session::revision);
        let text = format!("rev={} task={}", rev, code.trim());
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
    let mut end = None;
    let model = a.get("preview").and_then(Value::as_str) == Some("model");
    let review = a
        .get("preview")
        .and_then(Value::as_str)
        .and_then(|s| s.strip_prefix("review:"));
    let preview = if model || review.is_some() {
        Some((640, 512, 32., 22.))
    } else if let Some(p) = a.get("preview") {
        let p = p.as_array().filter(|p| matches!(p.len(), 2..=4)).ok_or(
            "preview is model or [azimuth,elevation, optional seconds, optional endSeconds]",
        )?;
        if let Some(t) = p.get(2) {
            seconds = t.as_f64().ok_or("expected seconds")? as f32;
        }
        if let Some(t) = p.get(3) {
            end = Some(t.as_f64().ok_or("expected end seconds")? as f32)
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
    peer.connect();
    let op = code.trim();
    if peer.follow {
        let path = projects::current()?;
        if path != peer.path {
            if peer.session.is_some() && op != "workspace" {
                return Err("The active project changed. Call workspace before continuing.".into());
            }
            peer.switch(path);
        }
    }
    if op == "project new" {
        if a.len() != 1 {
            return Err("Send project new alone".into());
        }
        let path = if peer.follow {
            projects::new_for_view(&peer.path)?
        } else {
            projects::fresh()?
        };
        if peer.follow && projects::current()? != path {
            // A headless session has no window to follow. Keep the new file pinned.
            peer.follow = false;
            peer.subscriber = None;
        }
        peer.switch(path);
        peer.connect();
    }
    if peer.session.is_none() {
        peer.session = Some(Session::open(&peer.path)?);
    }
    let session = peer.session.as_mut().unwrap();
    let continuing = op == "project continue";
    if continuing && (revision.is_none() || replace || preview.is_some() || !peer.asked) {
        return Err("Read workspace first. After the user confirms this file, send project continue with its rev alone.".into());
    }
    let workspace = matches!(op, "workspace" | "project new" | "project continue");
    if !workspace {
        if peer.client.is_none() {
            peer.client = Channel::new(&peer.path).connect()
        }
        if let Some(client) = peer.client.as_mut() {
            client.begin();
        }
    }
    let request = Request {
        code: if workspace { "workspace" } else { code },
        revision,
        replace,
        preview,
    };
    let result = if let Some(spec) = review {
        session.apply_review(request, peer.authorized, spec)
    } else if model {
        session.apply_model(request, peer.authorized)
    } else {
        session.apply_mcp(request, seconds, peer.authorized, end)
    };
    if !peer.authorized && session.has_work() {
        peer.asked = true;
    }
    let mut response = match result {
        Err(e) if !peer.authorized && session.has_work() => {
            if let Some(client) = peer.client.as_mut() {
                client.finish()
            }
            return Err(e);
        }
        other => other?,
    };
    peer.authorized |= response.saved || continuing;
    let asking = session.has_work() && !peer.authorized;
    if workspace {
        let (_, data) = response.text.split_once(' ').ok_or("invalid workspace")?;
        let mut data: Value = serde_json::from_str(data).map_err(|e| e.to_string())?;
        data["project"] = json!(if asking {
            "ask"
        } else if session.has_work() {
            "confirmed"
        } else {
            "blank"
        });
        data["routing"] = json!(if peer.follow { "active" } else { "pinned" });
        if session.has_work() {
            data["summary"] = json!(session.scene().brief());
        }
        if asking {
            data["instructions"] = json!(ASK)
        }
        response.text = format!("rev={} {data}", session.revision());
    } else if asking {
        response.text.push_str(&format!("\nproject=ask {ASK}"));
    }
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
    path: std::path::PathBuf,
    follow: bool,
    initialized: bool,
    client: Option<Client>,
    subscriber: Option<Client>,
    session: Option<Session>,
    authorized: bool,
    asked: bool,
}
impl Peer {
    fn switch(&mut self, path: std::path::PathBuf) {
        self.client = None;
        self.session = None;
        self.path = path;
        self.authorized = false;
        self.asked = false;
    }
    fn connect(&mut self) {
        if self.follow {
            if self.subscriber.is_none() {
                self.subscriber = Channel::following().connect();
            }
        } else if self.client.is_none() {
            self.client = Channel::new(&self.path).connect();
        }
    }
}
fn handle(peer: &mut Peer, r: &Value) -> Option<Value> {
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
            peer.connect();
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
        "tools/call" if p["name"] == "joltcad" => match call(peer, &p["arguments"]) {
            Ok(v) => v,
            Err(e) => json!({"isError":true,"content":[{"type":"text","text":e}]}),
        },
        "tools/call" => return Some(error(id, -32602, "Unknown tool")),
        _ => return Some(error(id, -32601, "Method not found")),
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}
pub fn serve(path: &std::path::Path, follow: bool) -> Result<(), String> {
    let mut peer = Peer {
        path: path.to_owned(),
        follow,
        initialized: false,
        client: None,
        subscriber: None,
        session: None,
        authorized: false,
        asked: false,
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
                Ok(r) => handle(&mut peer, &r),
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

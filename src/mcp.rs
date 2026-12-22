mod operations;
mod transport;
use joltcad::media::base64_encode;
use joltcad::{
    presence::{Channel, Client},
    projects,
    session::{Preview, Request, Session},
};
use serde_json::{Value, json};
use std::io::{BufRead, Read, Write};

const ASK: &str = "Ask the user whether to continue this existing project or start a new one. Wait for their answer. Only after confirmation send project continue with the current rev, or project new.";
// Some clients expose only tool descriptions. Keep the working rules in
// both discovery paths, with extended recipes behind topic-specific help.
const TASK_RULE: &str = "First 'workspace' or 'start BATCH' (blank): the first workspace reply this session includes manual, every command signature at once, do not call capabilities or help to discover names after that. project=ask: ask continue/new, wait, then project continue + rev or project new. End code='done' once alone or code='cancel'.";
const CRAFT: &str = "Use inspect ID for precise edits. Link bays, localize wear, light route. Horror: playful landmark, dark recess. Mascot: exaggerate silhouette, reuse rig. AI paint: mask fixed UVs, seamcheck. Swap clean/worn trim. pbrcheck roughness, metal, normals. help craft.";
fn instructions() -> String {
    format!("{TASK_RULE} {CRAFT} Test bends (strain), transitions (match), focus (fxcheck).")
}

fn tool() -> Value {
    json!({
        "name":"joltcad",
        "description":format!("{TASK_RULE} {CRAFT} A batch error names the working commands before it with resume=TOKEN: send resume TOKEN with just the fix and what follows instead of resending everything. Z up, meters. Batch with ; and preview=quick for blocking. help camera for review:ID. bevel, catmull, subsurface, maps, wear, bake, mesh, sweep, text, deform, lod, trace. kit A hall theme=play wear=2;mascot B look=eerie. trial BATCH then accept TOKEN. capabilities [group|verb] for installed commands. help fillet|cavity|wheel|deliver or map|mascot|texture|trim|pbr. studio Folder or export a.glb alone."),
        "inputSchema":{"type":"object","additionalProperties":false,"required":["code"],"properties":{
            "code":{"type":"string","maxLength":65536},
            "rev":{"type":"string","description":"Only edit this revision"},
            "op_id":{"type":"string","maxLength":64,"description":"Idempotent request ID. Use receipt ID to recover a saved edit."},
            "deadline_ms":{"type":"integer","minimum":1,"maximum":3600000},
            "metrics":{"type":"boolean","description":"Include local phase timings in structuredContent."},
            "client_ms":{"type":"object","description":"Optional client-measured generation and transport times, milliseconds."},
            "replace":{"type":"boolean","description":"Rebuild from empty, needs rev"},
            "preview":{"description":"PNG: quick (320x256), draft:CAMERA[:second], inspect:LOCK:PASS, review:CAMERA[:reference.png], model, saved view, material (day/dusk/rough/metal), [az°,el°,seconds?,end?] or {eye:[x,y,z],target:[x,y,z],fov:55}. help camera","oneOf":[
                {"type":"string","enum":["quick","model","material","view"]},
                {"type":"string","pattern":"^(review|inspect|draft):.+"},{"type":"array","items":{"type":"number"},"minItems":2,"maxItems":4},
                {"type":"object","required":["eye","target","fov"]}
            ]}
        }}
    })
}
fn has_edit_args(a: &serde_json::Map<String, Value>) -> bool {
    a.contains_key("rev") || a.contains_key("replace") || a.contains_key("preview")
}

type PreviewSpec = (Option<(u32, u32, f32, f32)>, f32, Option<Preview>);

fn parse_preview(raw: Option<&Value>) -> Result<PreviewSpec, String> {
    let Some(p) = raw else {
        return Ok((None, 0., None));
    };
    const ERR: &str = "preview is quick, model, material, view, {eye,target,fov} or [azimuth,elevation, optional seconds, optional endSeconds]";
    match p {
        Value::String(s) => {
            let (frame, sheet) = match s.as_str() {
                "quick" => ((320, 256, 32., 22.), Preview::Quick),
                "model" => ((640, 512, 32., 22.), Preview::Model),
                "material" => ((640, 512, 32., 22.), Preview::Material),
                "view" => ((640, 512, 32., 22.), Preview::Saved),
                _ => {
                    let sheet = if let Some(spec) = s.strip_prefix("review:") {
                        Preview::Review(spec.into())
                    } else if let Some(spec) = s.strip_prefix("draft:") {
                        Preview::Draft(spec.into())
                    } else if let Some(spec) = s.strip_prefix("inspect:") {
                        Preview::Inspect(spec.into())
                    } else {
                        return Err(ERR.into());
                    };
                    ((640, 512, 32., 22.), sheet)
                }
            };
            Ok((Some(frame), 0., Some(sheet)))
        }
        Value::Object(obj) => {
            const USAGE: &str = "expected preview {eye:[x,y,z], target:[x,y,z], fov:55}";
            if obj.len() != 3 {
                return Err(USAGE.into());
            }
            let point = |key: &str| {
                serde_json::from_value::<[f32; 3]>(p[key].clone()).map_err(|_| USAGE.to_string())
            };
            let cam = Preview::Camera(
                point("eye")?,
                point("target")?,
                p["fov"].as_f64().ok_or(USAGE)? as f32,
            );
            Ok((Some((640, 512, 32., 22.)), 0., Some(cam)))
        }
        Value::Array(arr) if matches!(arr.len(), 2..=4) => {
            let az = arr[0].as_f64().ok_or("expected azimuth")? as f32;
            let el = arr[1].as_f64().ok_or("expected elevation")? as f32;
            let seconds = arr
                .get(2)
                .map(|t| t.as_f64().ok_or("expected seconds").map(|v| v as f32))
                .transpose()?
                .unwrap_or(0.);
            let end = arr
                .get(3)
                .map(|t| t.as_f64().ok_or("expected end seconds").map(|v| v as f32))
                .transpose()?;
            Ok((Some((640, 512, az, el)), seconds, end.map(Preview::Timing)))
        }
        _ => Err(ERR.into()),
    }
}

fn call(peer: &mut Peer, args: &Value) -> Result<Value, String> {
    let a = args.as_object().ok_or("expected arguments object")?;
    if a.keys().any(|k| {
        !matches!(
            k.as_str(),
            "code"
                | "rev"
                | "replace"
                | "preview"
                | "op_id"
                | "deadline_ms"
                | "metrics"
                | "client_ms"
        )
    }) {
        return Err("unknown argument".into());
    }
    let code = args["code"].as_str().ok_or("code string required")?;
    if matches!(code.trim(), "done" | "cancel") {
        if has_edit_args(a) {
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
    let (preview, seconds, sheet) = parse_preview(a.get("preview"))?;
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
        if has_edit_args(a) {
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
        joltcad::operation::stage("open");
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
    let result = session.apply_preview(request, seconds, peer.authorized, sheet);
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
        if !peer.manual_sent {
            peer.manual_sent = true;
            data["manual"] = json!(joltcad::manual());
        }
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
    joltcad::operation::stage("encode");
    let mut blocks = vec![json!({"type":"text","text":response.text})];
    if let Some(png) = response.png {
        blocks.push(json!({"type":"image","mimeType":"image/png","data":base64_encode(&png)}))
    }
    let mut result = Value::Object(serde_json::Map::new());
    result["content"] = Value::Array(blocks);
    #[cfg(feature = "command-audit")]
    if continuing || op == "project new" {
        joltcad::observe_commands("project");
    }
    result["_saved"] = Value::Bool(response.saved);
    Ok(result)
}
fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}
struct Peer {
    receipts: operations::Receipts,
    path: std::path::PathBuf,
    follow: bool,
    initialized: bool,
    client: Option<Client>,
    subscriber: Option<Client>,
    session: Option<Session>,
    authorized: bool,
    asked: bool,
    // Sent once per connection. The command set is version-wide, not
    // project-specific, so a project switch never needs to resend it.
    manual_sent: bool,
}
impl Peer {
    fn switch(&mut self, path: std::path::PathBuf) {
        self.client = None;
        self.session = None;
        self.path = path;
        self.receipts = Default::default();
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
fn handle(peer: &mut Peer, frame: &transport::Frame) -> Option<Value> {
    let r = &frame.request;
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
            json!({"protocolVersion":v,"instructions":instructions(),"capabilities":{"tools":{}},"serverInfo":{"name":"joltcad","version":env!("CARGO_PKG_VERSION")}})
        }
        "ping" => json!({}),
        "tools/list" => {
            if peer.initialized {
                peer.connect();
            }
            json!({"tools":[tool()]})
        }
        "tools/call" if p["name"] == "joltcad" => operations::invoke(peer, frame),
        "tools/call" => return Some(error(id, -32602, "Unknown tool")),
        _ => return Some(error(id, -32601, "Method not found")),
    };
    let mut reply = json!({"jsonrpc":"2.0","id":id});
    reply["result"] = result;
    Some(reply)
}
pub fn serve(path: &std::path::Path, follow: bool) -> Result<(), String> {
    let mut peer = Peer {
        receipts: Default::default(),
        path: path.to_owned(),
        follow,
        initialized: false,
        client: None,
        subscriber: None,
        session: None,
        authorized: false,
        asked: false,
        manual_sent: false,
    };
    transport::run(&mut peer)
}

mod operations;
mod transport;
use joltcad::media::base64_encode;
use joltcad::{
    presence::{Channel, Client},
    projects,
    session::{Preview, Request, Session, stands_alone, steps},
};
use serde_json::{Value, json};
use std::io::{BufRead, Read, Write};

const ASK: &str = "Ask the user whether to continue this existing project or start a new one. Wait for their answer. Only after confirmation send project continue with the current rev, or project new.";
// Some clients expose only tool descriptions. Keep the working rules in
// both discovery paths, with extended recipes behind topic-specific help.
const TASK_RULE: &str = "First 'workspace LOOK SUBJECT..' (reply has the manual for that job): LOOK realistic|semi|cartoon|lowpoly|voxel|pixel|psx, SUBJECT every fitting one of person animal land vehicle machine weapon prop building room clip. Or 'start BATCH' (blank). Work fast: think briefly, no prose, one dense batch, preview=photo, fix, near:PART,PART. project=ask: ask continue/new, wait, then project continue + rev or project new. End with ;done or send code='done' or code='cancel'.";
const CRAFT: &str = "Many: for, rnd. Nature: tree, rock, terrain, scatter. Surface: coat, shader, print (SVG), etch. Fur: fur, hair. Creature: autorig, moves. Files: import, remesh. AI paint: viewpaint. Map: landmark. inspect ID. Check: marks, final. ship Folder engine=.. help craft.";
fn instructions() -> String {
    format!("{TASK_RULE} {CRAFT} Test bends (strain).")
}

fn tool() -> Value {
    json!({
        "name":"joltcad",
        "description":format!("{TASK_RULE} {CRAFT} Z up, meters. On error send only resume TOKEN #N FIXED. photo auto a.png, studio Folder, export a.glb."),
        "inputSchema":{"type":"object","additionalProperties":false,"required":["code"],"properties":{
            "code":{"type":"string","maxLength":65536},
            "rev":{"type":"string","description":"Only edit this revision"},
            "op_id":{"type":"string","maxLength":64,"description":"Idempotent request ID. Use receipt ID to recover a saved edit."},
            "deadline_ms":{"type":"integer","minimum":1,"maximum":3600000},
            "metrics":{"type":"boolean","description":"Include local phase timings in structuredContent."},
            "client_ms":{"type":"object","description":"Optional client-measured generation and transport times, milliseconds."},
            "replace":{"type":"boolean","description":"Rebuild from empty, needs rev"},
            "preview":{"description":"PNG: quick (320x256, blocking), changed (before/after of the edited parts), marks (numbered mistakes with close-ups), ref:PICTURE.png[:az,el] (measured match with a reference), clip:Walk[,Run..][:az,el] (8 moments of an animation in one picture), photo (front, back and two close-ups in one picture, path traced), near:PART,PART* (close-ups of these parts), final (three sides, three close-ups, mistakes), photo:CAMERA[:quality=draft:sky=day..], icon:PART*[:outline=8..], draft:CAMERA[:second], inspect:LOCK:PASS, review:CAMERA[:reference.png], model, saved view, material (day/dusk/rough/metal), [az°,el°,seconds?,end?] or {eye:[x,y,z],target:[x,y,z],fov:55}. help camera","oneOf":[
                {"type":"string","enum":["quick","changed","marks","final","model","material","view","photo"]},
                {"type":"string","pattern":"^(review|inspect|draft|photo|near|icon|ref|clip):.+"},{"type":"array","items":{"type":"number"},"minItems":2,"maxItems":4},
                {"type":"object","required":["eye","target","fov"]}
            ]}
        }}
    })
}
/// Edits, files and `done` may share one request. They run in order and stop
/// at the first problem.
fn call(peer: &mut Peer, args: &Value) -> Result<Value, String> {
    let mut steps = args["code"].as_str().map(steps).unwrap_or_default();
    let edits = steps.iter().any(|s| !stands_alone(s));
    let elsewhere = steps.iter().any(|s| s.starts_with("build "));
    if args.get("preview").is_some() && !edits && !elsewhere && steps.iter().any(|s| s != "done") {
        // Files are written first. The preview then shows the scene. A build
        // makes another project, which this one's picture would misrepresent.
        let end = steps.len() - usize::from(steps.last().is_some_and(|s| s == "done"));
        steps.insert(end, "stats".into());
    }
    if steps.len() < 2 || args.get("replace").is_some() || args.get("op_id").is_some() {
        return single(peer, args);
    }
    let scene = steps.iter().rposition(|s| !stands_alone(s));
    let mut texts: Vec<String> = Vec::new();
    let mut result = json!({"content":[],"_saved":false});
    for (i, step) in steps.iter().enumerate() {
        let mut one = json!({"code":step});
        if let Some(rev) = args.get("rev").filter(|_| i == 0) {
            one["rev"] = rev.clone();
        }
        if let Some(preview) = args.get("preview").filter(|_| scene == Some(i)) {
            one["preview"] = preview.clone();
        }
        match single(peer, &one) {
            Ok(mut reply) => {
                if reply["_saved"] == true {
                    result["_saved"] = json!(true);
                }
                let blocks = std::mem::take(reply["content"].as_array_mut().unwrap());
                for block in blocks {
                    if let Some(text) = block["text"].as_str() {
                        texts.push(text.into());
                    } else {
                        result["content"].as_array_mut().unwrap().push(block);
                    }
                }
            }
            Err(e) => {
                texts.push(e);
                if i > 0 {
                    texts.push(format!(
                        "Failed at: {step:.80}. The steps before it are done."
                    ));
                }
                if i + 1 < steps.len() {
                    texts.push(format!("Not run: {:.400}", steps[i + 1..].join(";")));
                }
                return Err(texts.join("\n"));
            }
        }
    }
    let text = json!({"type":"text","text":texts.join("\n")});
    result["content"].as_array_mut().unwrap().insert(0, text);
    Ok(result)
}
fn has_edit_args(a: &serde_json::Map<String, Value>) -> bool {
    a.contains_key("rev") || a.contains_key("replace") || a.contains_key("preview")
}

type PreviewSpec = (Option<(u32, u32, f32, f32)>, f32, Option<Preview>);

fn parse_preview(raw: Option<&Value>) -> Result<PreviewSpec, String> {
    let Some(p) = raw else {
        return Ok((None, 0., None));
    };
    const ERR: &str = "preview is quick, model, material, view, photo, near:PART,PART, changed, marks, final, clip:NAME, {eye,target,fov} or [azimuth,elevation, optional seconds, optional endSeconds]";
    match p {
        Value::String(s) => {
            let (frame, sheet) = match s.as_str() {
                "quick" => ((320, 256, 32., 22.), Preview::Quick),
                "model" => ((640, 512, 32., 22.), Preview::Model),
                "material" => ((640, 512, 32., 22.), Preview::Material),
                "view" => ((960, 768, 32., 22.), Preview::Saved),
                "marks" => ((640, 512, 32., 22.), Preview::Marks),
                "changed" => ((640, 512, 32., 22.), Preview::Changed),
                "final" => ((640, 512, 32., 22.), Preview::Final),
                _ => {
                    let sheet = if let Some(spec) = s.strip_prefix("review:") {
                        Preview::Review(spec.into())
                    } else if let Some(spec) = s.strip_prefix("draft:") {
                        Preview::Draft(spec.into())
                    } else if s == "photo" {
                        Preview::Photos
                    } else if let Some(spec) = s.strip_prefix("near:") {
                        Preview::Near(spec.into())
                    } else if let Some(spec) = s.strip_prefix("photo:") {
                        Preview::Photo(spec.into())
                    } else if let Some(spec) = s.strip_prefix("icon:") {
                        Preview::Icon(spec.into())
                    } else if let Some(spec) = s.strip_prefix("ref:") {
                        Preview::Beside(spec.into())
                    } else if let Some(spec) = s.strip_prefix("clip:") {
                        Preview::Moments(spec.into())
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
            Ok((Some((960, 768, 32., 22.)), 0., Some(cam)))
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

fn single(peer: &mut Peer, args: &Value) -> Result<Value, String> {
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
        if a.contains_key("replace") {
            return Err("Send done or cancel without replace".into());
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
            if peer.session.is_some() && op.split(' ').next() != Some("workspace") {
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
    let about = op.strip_prefix("workspace").filter(|rest| {
        // Words about the job, no further command.
        (rest.is_empty() || rest.starts_with(' ')) && !rest.contains([';', '\n'])
    });
    let workspace = about.is_some() || matches!(op, "project new" | "project continue");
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
    let result = match guarded(|| session.apply_preview(request, seconds, peer.authorized, sheet)) {
        Ok(done) => done,
        Err(bug) => {
            // The file is whole. Nothing else is certain after a bug.
            peer.session = None;
            peer.session = Some(Session::open(&peer.path)?);
            return Err(bug);
        }
    };
    let session = peer.session.as_mut().unwrap();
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
        if peer.manual.is_none() {
            let manual = joltcad::manual(about.unwrap_or_default());
            data["manual"] = json!(manual);
            peer.manual = Some(manual);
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
    if let Some(told) = peer.manual.as_ref().filter(|_| !workspace) {
        response.text = joltcad::untold(response.text, told);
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
/// A bug in one command must not end the connection.
fn guarded<T>(work: impl FnOnce() -> T) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).map_err(|bug| {
        let why = (bug.downcast_ref::<String>().map(String::as_str))
            .or(bug.downcast_ref::<&str>().copied())
            .unwrap_or("unknown");
        format!(
            "bug in JoltCAD: {why:.200}. Nothing of this batch was saved, the scene is as it was. Send it again in halves to find the command, then do without it"
        )
    })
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
    manual: Option<String>,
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
        manual: None,
    };
    transport::run(&mut peer)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_bug_becomes_an_answer() {
        assert_eq!(super::guarded(|| 4), Ok(4));
        let empty: Vec<u8> = vec![];
        let told = super::guarded(|| empty[1]).unwrap_err();
        assert!(told.contains("len is 0") && told.contains("Nothing of this batch"));
    }
}

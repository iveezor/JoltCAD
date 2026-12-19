//! Closed-world transformation of the in-memory GLB produced by JoltCAD.
//! No external files, decoders or model data are consulted during a build.
use super::{MAX_OBJECTS, MAX_TRIS};
use crate::operation;
use glam::{Mat4, Quat, Vec3};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
type Res<T> = Result<T, String>;

#[path = "profiles/codecs.rs"]
mod codecs;
#[path = "profiles/cost.rs"]
mod cost;
#[path = "profiles/input.rs"]
mod input;
#[path = "profiles/output.rs"]
mod output;
#[path = "profiles/plan.rs"]
mod plan;
#[path = "profiles/records.rs"]
mod records;

use input::{Doc, Primitive, Stream};
use plan::{Group, Kind, Part, Plan};
use records::Counts;

// The scene limits, plus the maximum 128 panel snapshots (two faces each).
const MAX_PARTS: usize = MAX_OBJECTS + 128;
const MAX_FACES: usize = MAX_TRIS + 256;
const MAX_BYTES: usize = 1 << 30;
const ARRAY: u32 = 34962;
const ELEMENT: u32 = 34963;
const FLOAT: u32 = 5126;
const BYTE: u32 = 5121;
const SHORT: u32 = 5123;
const UINT: u32 = 5125;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum Mode {
    Edit,
    #[default]
    Playback,
    Joint,
    Gpu,
}
impl Mode {
    fn name(self) -> &'static str {
        match self {
            Self::Edit => "edit",
            Self::Playback => "playback",
            Self::Joint => "joint",
            Self::Gpu => "gpu",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Trs {
    pub(super) translation: [f32; 3],
    pub(super) rotation: [f32; 4],
    pub(super) scale: [f32; 3],
}

#[derive(Default)]
pub(super) struct Options {
    pub(super) mode: Mode,
    pub(super) clip: Option<String>,
    pub(super) panels: Option<String>,
    pub(super) protected: HashSet<String>,
    pub(super) transforms: HashMap<String, Trs>,
    cell: Option<f32>,
    keep: Vec<String>,
    limit: usize,
    weld: bool,
    cache: bool,
    quant: bool,
    compress: bool,
    dds: bool,
    query: bool,
    objects: bool,
    offset: usize,
    filter: Option<String>,
}
fn selector(v: &str) -> Res<String> {
    let part = v.strip_suffix('*').unwrap_or(v);
    if v.is_empty()
        || part.len() > 128
        || !part
            .bytes()
            .all(|x| x.is_ascii_alphanumeric() || b"_.:-".contains(&x))
    {
        return Err("expected an object ID or a prefix ending in *".into());
    }
    Ok(v.into())
}
fn matches(name: &str, selector: &str) -> bool {
    selector
        .strip_suffix('*')
        .map_or(name == selector, |s| name.starts_with(s))
}
impl Options {
    pub(super) fn parse(args: &[&str], query: bool) -> Res<Self> {
        let (mode, args) = match args {
            ["edit", rest @ ..] => (Mode::Edit, rest),
            ["playback", rest @ ..] => (Mode::Playback, rest),
            ["joint", rest @ ..] => (Mode::Joint, rest),
            ["gpu", rest @ ..] => (Mode::Gpu, rest),
            _ if query => (Mode::Playback, args),
            _ => return Err("expected edit, playback, joint or gpu profile".into()),
        };
        let mut opts = Self {
            mode,
            query,
            weld: true,
            limit: MAX_TRIS,
            ..Self::default()
        };
        let mut seen = HashSet::new();
        for (i, &s) in args.iter().enumerate() {
            let Some((key, v)) = s.split_once('=') else {
                let id = s.strip_prefix('@').unwrap_or(s);
                if i != 0
                    || id.is_empty()
                    || id.len() > 64
                    || !id
                        .bytes()
                        .all(|x| x.is_ascii_alphanumeric() || b"_.-".contains(&x))
                {
                    return Err("expected one clip or @pack before delivery options".into());
                }
                opts.clip = Some(s.into());
                continue;
            };
            if !seen.insert(key) {
                return Err(format!("repeated option {key:.32}"));
            }
            match key {
                "panels"
                    if v == "off" || v.parse::<f32>().is_ok_and(|t| t.is_finite() && t >= 0.) =>
                {
                    opts.panels = Some(s.into())
                }
                "cell" => {
                    opts.cell = Some(
                        v.parse::<f32>()
                            .ok()
                            .filter(|n| (1e-6..=1e6).contains(n))
                            .ok_or("cell needs 0.000001 to 1000000 meters")?,
                    );
                }
                "limit" => {
                    opts.limit = v
                        .parse::<usize>()
                        .ok()
                        .filter(|n| (1..=MAX_TRIS).contains(n))
                        .ok_or("limit needs 1 to 2000000 triangles per mesh")?
                }
                "keep" => {
                    for item in v.split(',') {
                        if opts.keep.len() >= 128 {
                            return Err("keep accepts up to 128 selectors".into());
                        }
                        opts.keep.push(selector(item)?);
                    }
                }
                "weld" if matches!(v, "on" | "off") => opts.weld = v == "on",
                "cache" if matches!(v, "on" | "off") => opts.cache = v == "on",
                "quant" if matches!(v, "none" | "snorm16") => opts.quant = v == "snorm16",
                "compression" if matches!(v, "none" | "meshopt") => opts.compress = v == "meshopt",
                "textures" if matches!(v, "png" | "dds") => opts.dds = v == "dds",
                "by" if query && matches!(v, "prefix" | "object") => opts.objects = v == "object",
                "offset" if query => {
                    opts.offset = v
                        .parse()
                        .ok()
                        .filter(|n| *n <= MAX_PARTS)
                        .ok_or("invalid cost report offset")?
                }
                "filter" if query => opts.filter = Some(selector(v)?),
                _ => {
                    return Err(format!(
                        "unsupported delivery option {s:.64}, see help deliver or help export_cost"
                    ));
                }
            }
        }
        if mode != Mode::Gpu && (opts.quant || opts.compress || opts.dds) {
            return Err(
                "snorm16, meshopt and DDS need the explicit gpu profile and a compatible consumer"
                    .into(),
            );
        }
        if opts.cache && !opts.weld {
            return Err(
                "cache ordering needs weld=on, or use cache=off for original vertex IDs".into(),
            );
        }
        Ok(opts)
    }
}

pub(super) struct Delivery {
    pub(super) glb: Vec<u8>,
    pub(super) ranges: Vec<u8>,
    pub(super) manifest: Vec<u8>,
    pub(super) textures: Vec<(String, Vec<u8>)>,
    pub(super) report: String,
    pub(super) summary: String,
}

fn encode(value: &Value) -> Res<Vec<u8>> {
    serde_json::to_vec(value).map_err(|e| e.to_string())
}
pub(super) fn process(bytes: &[u8], opts: &Options) -> Res<Delivery> {
    operation::stage("profile-read");
    operation::checkpoint()?;
    let doc = Doc::read(bytes)?;
    let parts = plan::parts(&doc, opts)?;
    let plan = Plan::new(&doc, &parts, opts, opts.mode)?;
    operation::stage("profile-pack");
    operation::checkpoint()?;
    let result = output::build(&doc, &parts, &plan, opts)?;
    operation::stage("profile-report");
    operation::checkpoint()?;
    cost::finish(&doc, &parts, &plan, opts, result, bytes.len())
}

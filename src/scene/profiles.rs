//! Read-only delivery. Keep the ordinary exporter and the editable journal on
//! their existing paths. All profile decisions use the *finished* native GLB.
use super::{MAX_OBJECTS, MAX_TRIS, Path, Res, Scene};
use crate::delivery::{bundle, safe};

#[path = "../profiles.rs"]
mod glb;

pub(super) const HELP: &str = "deliver folder edit|playback|joint|gpu [clip|@pack] [panels=SECONDS|off] [cell=meters] [keep=S,...] [limit=triangles] [weld=on|off] [cache=on|off] [quant=none|snorm16] [compression=none|meshopt] [textures=png|dds]
export_cost [edit|playback|joint|gpu] [clip|@pack] [deliver options] [by=prefix|object] [filter=S] [offset=0]";

fn prepare(s: &Scene, fields: &[&str], query: bool) -> Res<(Vec<u8>, glb::Options)> {
    let mut opts = glb::Options::parse(fields, query)?;
    let mut export = Vec::new();
    if let Some(name) = &opts.clip {
        export.push(name.as_str());
    }
    if let Some(panels) = &opts.panels {
        export.push(panels.as_str());
    }
    crate::operation::checkpoint()?;
    let bytes = s.export_glb(&export)?;
    // A snapped component remains addressable even when its present transform
    // happens to coincide with a neighbouring piece.
    for (id, o) in s.objects.iter() {
        if !o.sockets.is_empty() || s.attachments.contains_key(id) {
            opts.protected.insert(id.clone());
        }
        let [x, y, z] = o.position.to_array();
        let [a, b, c, w] = o.rotation.to_array();
        let [sx, sy, sz] = o.scale.to_array();
        opts.transforms.insert(
            id.clone(),
            glb::Trs {
                translation: [x, z, -y],
                rotation: [a, c, -b, w],
                scale: [sx, sz, sy],
            },
        );
    }
    Ok((bytes, opts))
}

pub(super) fn query(s: &Scene, fields: &[&str]) -> Res<Option<String>> {
    let ["export_cost", args @ ..] = fields else {
        return Ok(None);
    };
    let (bytes, opts) = prepare(s, args, true)?;
    Ok(Some(glb::process(&bytes, &opts)?.report))
}

// All profile switches describe the derived copy. There is no mutable state
// to replay, and no edit verb that silently changes future ordinary exports.
pub(super) fn edit(_: &mut Scene, _: &[&str], _: &Path) -> Res<bool> {
    Ok(false)
}

pub(super) fn write(s: &Scene, fields: &[&str], dir: &Path) -> Res<String> {
    let ["deliver", name, args @ ..] = fields else {
        return Err("deliver needs a fresh folder and profile".into());
    };
    if !safe(name) || name.to_ascii_lowercase().ends_with(".forge") {
        return Err("choose a new simple folder name without a path or .forge suffix".into());
    }
    bundle(&dir.join(name), |out| {
        let (original, opts) = prepare(s, args, false)?;
        let built = glb::process(&original, &opts)?;
        out.put("Model.glb", &built.glb)?;
        if opts.mode == glb::Mode::Gpu {
            out.put("Fallback.glb", &original)?;
        }
        out.put("ranges.json", &built.ranges)?;
        out.put("manifest.json", &built.manifest)?;
        for (name, data) in built.textures {
            out.put(&name, &data)?;
        }
        Ok(built.summary)
    })
}

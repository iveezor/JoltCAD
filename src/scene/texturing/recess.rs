use super::*;

struct Settings {
    size: u32,
    padding: u32,
    radius: f32,
    falloff: f32,
    recess: f32,
    ridge: f32,
    composite: bool,
}
impl Settings {
    fn parse(args: &[&str], editing: bool) -> Res<Self> {
        let [size, radius, opts @ ..] = args else {
            return Err(
                "expected size radius_mm [recess=.55] [ridge=.18] [falloff=2] [padding=4]".into(),
            );
        };
        let opts = Options::parse(
            opts,
            &["padding", "recess", "ridge", "falloff", "composite"],
        )?;
        if editing && opts.get("composite").is_some() {
            return Err("for plain cavity masks use texkit cavity".into());
        }
        Ok(Self {
            size: image_size(size)?,
            padding: opts.uint("padding", 4, 0, 32)?,
            radius: bounded(radius, "radius_mm", 0.001, 1e6)?,
            falloff: opts.number("falloff", 2., 0.1, 16.)?,
            recess: opts.number("recess", 0.55, 0., 1.)?,
            ridge: opts.number("ridge", 0.18, 0., 1.)?,
            composite: opts.enabled("composite", editing)?,
        })
    }
    fn masks(&self, items: &[(String, Draw)]) -> Res<Texture> {
        atlas::cavity(items, self.size, self.padding, self.radius, self.falloff)
    }
    fn composite(&self, texture: &mut Texture, mask: &Texture) {
        for (rgb, [dark, light, _]) in texture
            .rgb
            .as_chunks_mut::<3>()
            .0
            .iter_mut()
            .zip(mask.rgb.as_chunks::<3>().0)
        {
            if *dark == 0 && *light == 0 {
                continue;
            }
            // One signed adjustment, no separate AO or screen-space occlusion.
            let t = (*light as f32 * self.ridge - *dark as f32 * self.recess) / 255.;
            let base = linear(*rgb);
            *rgb = atlas::srgb(base.lerp(if t < 0. { Vec3::ZERO } else { Vec3::ONE }, t.abs()));
        }
    }
}
fn inputs(s: &Scene, selector: &str, require_existing: bool) -> Res<Vec<(String, Draw)>> {
    let mut items = s.selected(selector)?;
    for (id, d) in &mut items {
        single_material(s, id)?;
        if let Some(source) = s
            .texturing
            .recessed
            .get(id)
            .filter(|base| base.matches(&d.mat))
        {
            source.restore(&mut d.mat);
        } else if require_existing {
            return Err(format!("{id}: no active cavity composite"));
        }
    }
    Ok(items)
}
fn albedo(items: &[(String, Draw)], cfg: &Settings) -> Res<Texture> {
    let mut tex = atlas::empty(cfg.size);
    let mut occupied = vec![0; (cfg.size * cfg.size) as usize];
    let pixels = tex.rgb.as_chunks_mut::<3>().0;
    atlas::raster(items, None, cfg.size, &mut occupied, |k, i, f, w, _| {
        let d = &items[k].1;
        pixels[i] = match &d.mat.texture {
            Some(t) if t.width == cfg.size && t.height == cfg.size && d.mat.color == [1.; 3] => {
                t.rgb.as_chunks::<3>().0[i]
            }
            _ => atlas::srgb(atlas::albedo(d, f, w)),
        }
    })?;
    atlas::bleed(&mut tex, occupied, cfg.padding);
    Ok(tex)
}

// A rebake can keep its output ID only if it replaces every user of the composite.
// A copy, a partial selection or a reassigned material must retain its own image.
fn reusable(s: &Scene, items: &[(String, Draw)]) -> BTreeSet<String> {
    if s.texturing.recessed.is_empty() {
        return BTreeSet::new();
    }
    let mut ids = BTreeSet::new();
    let mut rebaking = HashSet::new();
    for (name, _) in items {
        let key = &s.objects[name].mat;
        if let Some(source) = s.texturing.recessed.get(name)
            && s.atlas_mats.contains(key)
            && source.matches(&s.materials[key])
        {
            ids.insert(key.as_str());
            rebaking.insert(name);
        }
    }
    if !ids.is_empty() {
        for (name, object) in s.objects.iter() {
            if !rebaking.contains(name) {
                ids.remove(object.mat.as_str());
            }
        }
    }
    ids.into_iter().map(str::to_owned).collect()
}

pub(super) fn apply(s: &mut Scene, selector: &str, args: &[&str]) -> Res<()> {
    if args == ["off"] {
        let items = inputs(s, selector, true)?;
        for (name, d) in items {
            Arc::make_mut(&mut s.texturing).recessed.remove(&name);
            restore_material(s, &name, d.mat)?;
        }
        return s.prune_generated();
    }
    let cfg = Settings::parse(args, true)?;
    let items = inputs(s, selector, false)?;
    let mask = cfg.masks(&items)?;
    let mut result = albedo(&items, &cfg)?;
    cfg.composite(&mut result, &mask);
    s.apply_atlas_reusing(&items, result, reusable(s, &items))?;
    for (name, draw) in items {
        let mut source = Original::capture(&draw.mat);
        source.rendered =
            Arc::downgrade(s.materials[&s.objects[&name].mat].texture.as_ref().unwrap());
        Arc::make_mut(&mut s.texturing)
            .recessed
            .insert(name, source);
    }
    s.texture_budget()
}

pub(super) fn write(
    s: &Scene,
    selector: &str,
    args: &[&str],
    out: &mut delivery::Output,
) -> Res<String> {
    let cfg = Settings::parse(args, false)?;
    let items = inputs(s, selector, false)?;
    let mask = cfg.masks(&items)?;
    let mut base = albedo(&items, &cfg)?;
    put_png(out, "base.png", cfg.size, &base.rgb)?;
    let mut counts = [0usize; 3];
    for (channel, name) in ["recess.png", "ridge.png", "coverage.png"]
        .into_iter()
        .enumerate()
    {
        let plane: Vec<_> = mask
            .rgb
            .as_chunks::<3>()
            .0
            .iter()
            .map(|p| p[channel])
            .collect();
        counts[channel] = plane.iter().filter(|&&v| v != 0).count();
        put_png(out, name, cfg.size, &plane)?;
    }
    if cfg.composite {
        cfg.composite(&mut base, &mask);
        put_png(out, "composite.png", cfg.size, &base.rgb)?;
    }
    put_json(
        out,
        "manifest.json",
        &json!({
            "schema":"joltcad.cavity.v1","objects":items.iter().map(|(id,_)|id).collect::<Vec<_>>(),
            "radius_mm":cfg.radius,"size":cfg.size,"falloff":cfg.falloff,"padding":cfg.padding,
            "linear_masks":["recess.png","ridge.png"],"nonzero_padded_pixels":&counts[..2],"covered_pixels":counts[2],
            "recess_strength":cfg.recess,"ridge_strength":cfg.ridge,"composite":cfg.composite,
            "usage":"Use either base plus masks or composite alone. Both color images are sRGB."
        }),
    )?;
    Ok(format!(
        "{}x{} covered={} recess={} ridge={} composite={}",
        cfg.size, cfg.size, counts[2], counts[0], counts[1], cfg.composite
    ))
}

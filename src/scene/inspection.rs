//! Explicit, repeatable review views. Nothing here changes a mesh, an export
//! material, playback state, an ordinary PNG or the user's orbit camera.
use super::*;
use crate::view::inspection::{self as view, Projection};
use glam::{Mat3, Vec2, vec2, vec3};
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashSet};
mod beauty;
mod diagnostic;
mod output;
mod render;
mod selection;
mod setup;
mod sheet;
mod time;
mod world;
pub(crate) use diagnostic::Metric;
use diagnostic::*;
use selection::*;
pub(crate) use selection::{Anchor, Attachment};
use setup::*;
use time::*;
use world::*;

#[derive(Clone, Debug, Default)]
pub(super) struct State {
    locks: BTreeMap<String, Arc<Lock>>,
    marks: BTreeMap<String, Arc<Mark>>,
    looks: BTreeMap<String, Look>,
    cache: Arc<Cache>,
}

pub(super) const HELP:&str="lookdev id scene|studio|daylight|strip [rotate=deg] [ev=EV] [transform=neutral|srgb|filmic] [area|strip|card=az,el,distance,width,height,radiance,RRGGBB] [chart=on|off]
viewlooks [id]
lockview id camera full|profile|detail|turntable [look=scene|studio|daylight|strip|@id] [size=WxH] [crop=x,y,w,h] [clip=id|rest] [t=second] [frames=N] [duration=s] [samples=N] [temporal=N] [shutter=0..1] [seed=N] [ev=EV] [rotate=deg] [transform=neutral|srgb|filmic] [fx=on|off] [mat=S:material] [cut=x,level,+] [isolate=S] [focus=mark] [zoom=factor] [budget=20000] [texels=1024]
unlockview id
viewlocks [id]
viewdiff lock [otherLock]
probeview lock stretch|density|flipped|thickness|curvature|strain|overdraw|seams|aliasing|budget x,y|@mark [layer=N] [frame=N]
pickview lock point|edge|face|region|lasso x,y ... [layer=N|through] [frame=N]
markview id lock point|edge|face|region|lasso x,y ... [layer=N|through] [note=words] [frame=N]
pinview id object triangle baryB baryC geometryFingerprint [note]
remarkview id note
unmarkview id
viewmarks [id [lock [frame]]]
markfaces id [offset]
measureview id [otherID] [lock=id] [frame=N]
timecheck lock
examine NEW_FOLDER lock [passes=quick,trace,native,fx,highlights,ids,normal,depth,mask.MARK,markup.MARK,object.S,stretch,density,flipped,thickness,curvature,strain,overdraw,seams,aliasing,budget] [frame=N] [cache=on|off] [verify=on|off] [reference=file.png]";

fn lock<'a>(s: &'a Scene, name: &str) -> Res<&'a Lock> {
    s.inspection
        .locks
        .get(name)
        .map(Arc::as_ref)
        .ok_or_else(|| format!("unknown inspection lock {name:.64}"))
}

pub(super) fn query(s: &Scene, fields: &[&str]) -> Res<Option<String>> {
    let reply = match fields {
        ["viewlooks"] => name_list(&s.inspection.looks),
        ["viewlooks", name] => s
            .inspection
            .looks
            .get(*name)
            .ok_or("unknown inspection profile")?
            .json(),
        ["viewlocks"] => name_list(&s.inspection.locks),
        ["viewlocks", name] => lock(s, name)?.json(),
        ["viewdiff", name] => lock(s, name)?.changes(s, None),
        ["viewdiff", name, second] => lock(s, name)?.changes(s, Some(lock(s, second)?)),
        ["timecheck", name] => timecheck(s, lock(s, name)?)?,
        ["probeview", name, metric, xy, args @ ..] => {
            let lock = lock(s, name)?;
            let metric = Metric::parse(metric)?;
            let opts = options(args, &["layer", "frame"])?;
            let layer = count(opts.get("layer").copied().unwrap_or("0"), 0, 31)?;
            let frame = count(
                opts.get("frame").copied().unwrap_or("0"),
                0,
                lock.frames - 1,
            )?;
            let key = xy.strip_prefix('@');
            if key.is_some() && opts.contains_key("layer") {
                return Err("a saved point already has a surface".into());
            }
            let coordinate = if key.is_none() {
                Some(pixel(xy, lock.size())?)
            } else {
                None
            };
            let (t, phase) = lock.instant(frame);
            let world = World::at(s, lock, t, phase, true)?;
            let diagnostics = Diagnostics::new(s, &world, Parameters::from(lock));
            if let Some(xy) = coordinate {
                diagnostics.probe(s, metric, xy, layer)?
            } else {
                let key = key.unwrap();
                let mut out = diagnostics.probe_mark(s, metric, mark(s, key)?)?;
                out["mark"] = json!(key);
                out
            }
        }
        ["pickview", view, kind, args @ ..] => {
            let (m, world) = pick(s, lock(s, view)?, kind, args)?;
            m.info(s, &world.items, Some(world.projection))?
        }
        ["viewmarks"] => name_list(&s.inspection.marks),
        ["viewmarks", key] => markup_info(s, key, None, 0)?,
        ["viewmarks", key, view, rest @ ..] if rest.len() <= 1 => {
            let lock = lock(s, view)?;
            markup_info(
                s,
                key,
                Some(lock),
                count(rest.first().copied().unwrap_or("0"), 0, lock.frames - 1)?,
            )?
        }
        ["markfaces", key, args @ ..] if args.len() <= 1 => {
            let m = mark(s, key)?;
            m.validate(s)?;
            m.page(count(args.first().copied().unwrap_or("0"), 0, m.count())?)
        }
        ["measureview", key, args @ ..] => {
            let m = mark(s, key)?;
            let (other, settings) = match args {
                [v, rest @ ..] if !v.contains('=') => (Some(mark(s, v)?), rest),
                _ => (None, args),
            };
            let opts = options(settings, &["lock", "frame"])?;
            let items = if let Some(v) = opts.get("lock") {
                let lock = lock(s, v)?;
                let frame = count(
                    opts.get("frame").copied().unwrap_or("0"),
                    0,
                    lock.frames - 1,
                )?;
                posed(s, lock.clip.as_deref(), lock.instant(frame).0)?
            } else {
                if opts.contains_key("frame") {
                    return Err("frame requires lock=id".into());
                }
                s.display(0.)?
            };
            m.measure(s, &items, other)?
        }
        _ => return Ok(None),
    };
    Ok(Some(reply.to_string()))
}

pub(super) fn edit(s: &mut Scene, fields: &[&str], _dir: &Path) -> Res<bool> {
    match fields {
        ["lookdev", name, base, args @ ..] => {
            id(name)?;
            if !s.inspection.looks.contains_key(*name) && s.inspection.looks.len() >= 32 {
                return Err("at most 32 inspection profiles".into());
            }
            let look = Look::parse(base, args)?;
            Arc::make_mut(&mut s.inspection)
                .looks
                .insert((*name).into(), look);
        }
        ["lockview", name, camera, kind, args @ ..] => {
            if s.inspection.locks.contains_key(*name) {
                return Err("view is locked, use a new name or unlockview first".into());
            }
            if s.inspection.locks.len() >= 32 {
                return Err("at most 32 inspection locks".into());
            }
            let v = Lock::parse(s, name, camera, kind, args)?;
            Arc::make_mut(&mut s.inspection)
                .locks
                .insert((*name).into(), Arc::new(v));
            s.texture_budget()?;
        }
        ["unlockview", name] => {
            Arc::make_mut(&mut s.inspection)
                .locks
                .remove(*name)
                .ok_or("unknown inspection lock")?;
        }
        ["markview", name, view, kind, args @ ..] => {
            let (m, _) = pick(s, lock(s, view)?, kind, args)?;
            save(s, name, m)?;
        }
        ["pinview", name, args @ ..] => pin(s, name, args)?,
        ["remarkview", name, word] => {
            let text = note(word)?;
            let m = Arc::make_mut(&mut s.inspection)
                .marks
                .get_mut(*name)
                .ok_or("unknown markup")?;
            Arc::make_mut(m).note = text.to_owned();
        }
        ["unmarkview", name] => {
            Arc::make_mut(&mut s.inspection)
                .marks
                .remove(*name)
                .ok_or("unknown markup")?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

impl Scene {
    pub(crate) fn inspection_textures(&self) -> impl Iterator<Item = &Arc<Texture>> {
        let mut seen = HashSet::new();
        self.inspection
            .locks
            .values()
            .flat_map(|v| &v.overrides)
            .flat_map(|o| o.mat.textures())
            .filter(move |t| seen.insert(Arc::as_ptr(t)))
    }
    pub(crate) fn inspection_history_cost(&self, new: &Self) -> usize {
        if Arc::ptr_eq(&self.inspection, &new.inspection) {
            return 0;
        }
        let old = &self.inspection;
        let current = &new.inspection;
        let mut bytes = old.marks.len() * 128 + old.looks.len() * 1024 + old.locks.len() * 128;
        for (name, m) in &old.marks {
            if !current.marks.get(name).is_some_and(|n| Arc::ptr_eq(m, n)) {
                bytes += m.memory();
            }
        }
        for (name, l) in &old.locks {
            if !current.locks.get(name).is_some_and(|v| Arc::ptr_eq(l, v)) {
                bytes += 4096 + l.lights.items.len() * 384 + l.overrides.len() * 512;
            }
        }
        let kept: HashSet<_> = new.inspection_textures().map(Arc::as_ptr).collect();
        bytes
            + self
                .inspection_textures()
                .filter(|t| !kept.contains(&Arc::as_ptr(t)))
                .map(|t| t.rgb.capacity())
                .sum::<usize>()
    }
    pub fn inspection_preview(&self, spec: &str) -> Res<Vec<u8>> {
        render::preview(self, spec)
    }
}
pub(super) fn write(s: &Scene, fields: &[&str], dir: &Path) -> Res<String> {
    output::examine(s, fields, dir)
}

pub(crate) struct LiveHit {
    pub point: Anchor,
    pub slot: Attachment,
    pub label: String,
    pub metric: Option<Metric>,
}

impl Scene {
    pub(crate) fn inspection_pins(&self) -> Vec<(Anchor, Attachment)> {
        if self.inspection.marks.is_empty() {
            return Vec::new();
        }
        let ranges = self.topology_draw_ranges();
        let mut keys = HashMap::new();
        self.inspection
            .marks
            .values()
            .filter_map(|m| {
                let mesh = &self.objects.get(&m.anchor.object)?.mesh;
                let signature = keys
                    .entry(Arc::as_ptr(mesh))
                    .or_insert_with(|| geometry_key(mesh));
                if *signature != m.anchor.signature {
                    return None;
                }
                let slot = m.anchor.locate(self, &ranges).ok()?;
                Some((m.anchor.clone(), slot))
            })
            .collect()
    }
    pub(crate) fn inspection_same_object(&self, current: &Self, anchor: &Anchor) -> bool {
        let Some(a) = self.objects.get(&anchor.object) else {
            return false;
        };
        let Some(b) = current.objects.get(&anchor.object) else {
            return false;
        };
        a.position == b.position
            && a.rotation == b.rotation
            && a.scale == b.scale
            && a.mat == b.mat
            && anchor.slot(current).is_ok()
    }
    pub(crate) fn inspection_pin_command(&self, hit: &LiveHit) -> Res<(String, String)> {
        let a = &hit.point;
        a.slot(self)?;
        let key = (1..=128)
            .map(|i| format!("pin.{i:03}"))
            .find(|name| !self.inspection.marks.contains_key(name))
            .ok_or("markup limit reached")?;
        let note = hit.metric.map_or("desktop", Metric::name);
        let cmd = format!(
            "pinview {key} {} {} {} {} {} {note}",
            a.object, a.face, a.b, a.c, a.signature
        );
        Ok((key, cmd))
    }
    pub(crate) fn inspection_live(
        &self,
        items: &[Draw],
        projection: Projection,
        metric: Option<Metric>,
        click: Option<(Vec2, usize)>,
        pixels: &mut [u32],
    ) -> Res<Option<LiveHit>> {
        let world = World::build(self, items.to_vec(), projection, None, true)?;
        let diagnostics = Diagnostics::new(
            self,
            &world,
            Parameters {
                texels: 1024,
                thin: 0.002,
                budget: 20000,
            },
        );
        if let Some(metric) = metric {
            let (hits, _) = world.primary()?;
            let (colors, _) = diagnostics.heat(metric, &hits)?;
            pixels.copy_from_slice(&colors);
        }
        let Some((pixel, layer)) = click else {
            return Ok(None);
        };
        let hit = world.pick(pixel, layer).ok_or("No surface at this depth")?;
        let slot = hit.slot as usize;
        let name = &world.names[slot];
        let point = Anchor::from_hit(self, &world, hit)?;
        let slot = point.locate(self, &world.ranges)?;
        let label = if let Some(metric) = metric {
            let probe = diagnostics.probe(self, metric, pixel, layer)?;
            let value = probe["value"]
                .as_f64()
                .map_or_else(|| "unresolved".into(), |v| format!("{v:.4}"));
            format!("{name} · {} {value}", metric.name())
        } else {
            format!("{name} · face {}", point.face)
        };
        Ok(Some(LiveHit {
            point,
            slot,
            label,
            metric,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn run(code: &str) -> Scene {
        Scene::default()
            .batch(code, Path::new("."))
            .unwrap()
            .0
            .unwrap()
    }

    #[test]
    fn fx_off_preserves_locked_light_controllers_and_huge_panel_stays_finite() {
        let s = run(
            "box stage 1 1 1;camera c 0 -3 0 0 0 0 40 36 48 48;light lamp 0 -1 .2 FFFFFF 4 2;fxpulse lamp 7 0 0 .8 .5 1;fxglow lamp 2 5 1 12 .65 1 3;lockview v c full frames=4 duration=1 fx=off",
        );
        let locked = lock(&s, "v").unwrap();
        let prepared = locked.apply(&s).unwrap();
        let t0 = prepared.fx_frame(0.0, None).unwrap();
        let t1 = prepared.fx_frame(0.25, None).unwrap();
        let power = |sc: &Scene| match sc.effects.items.get("lamp") {
            Some(effects::Effect::Light {
                brightness, range, ..
            }) => (*brightness, *range),
            other => panic!("expected lamp light, got {other:?}"),
        };
        let (b0, r0) = power(&t0);
        let (b1, r1) = power(&t1);
        assert_eq!(r0, 3.);
        assert_eq!(r1, 3.);
        assert_ne!(b0, b1, "fx=off must preserve locked light pulse controller");

        // Close huge area panel must not blow up solid_angle to Inf/NaN.
        let close = run(
            "box panel 2 2 2;camera c 0 -4 0 0 0 0 40 36 32 32;lookdev big scene area=0,0,0.001,1000,1000,100,FFFFFF;lockview h c full look=@big samples=2 temporal=4 shutter=.5",
        );
        assert!(close.inspection_preview("h:highlights").is_ok());
        assert!(close.inspection_preview("h:trace").is_ok());
    }
}

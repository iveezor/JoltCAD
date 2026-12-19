//! An articulated railway bellhop. Costumes change the silhouettes around
//! fixed pivots. Every part is ordinary editable geometry, including in exports.
use super::{BTreeMap, Object, Path, Res, Scene, Vec3, id, scalar, shape, vec3};
use crate::{Mesh, parse};
use glam::{Quat, vec3 as v};
use std::sync::Arc;

pub(crate) const GUIDE: &str = "mascot ID [look=bright|eerie] [color=RRGGBB] [head=1] [tuft=1] [reach=1] [scale=1] [at=x,y,z]
mascot ID restyle [look=bright|eerie] [head=1] [tuft=1]
Start from a textured railway plush. Exaggerate one feature. Check front and side at game size with preview=model. head .8..1.35, tuft .35..1.65, reach .75..1.3, scale .1..10. Start with empty rig. New IDs share Root. Try mascot Moss;play Moss.idle then trial mascot Moss restyle look=eerie tuft=1.4;pose Moss.reach 1. Restyle before part edits. list Moss.Head. for details. Export @Moss for shared clips.";

#[derive(Clone, Debug)]
struct Style {
    eerie: bool,
    at: Vec3,
    scale: f32,
    head: f32,
    reach: f32,
    tuft: f32,
}
impl Default for Style {
    fn default() -> Self {
        Self {
            eerie: false,
            at: Vec3::ZERO,
            scale: 1.,
            head: 1.,
            reach: 1.,
            tuft: 1.,
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct Record {
    style: Style,
    // Small snapshots use shared primitive meshes. Detect replacements and
    // authored transforms instead of blindly rebuilding an ID prefix.
    slots: Arc<BTreeMap<String, Object>>,
}

fn range(s: &str, lo: f32, hi: f32) -> Res<f32> {
    let n = scalar(s)?;
    (lo..=hi)
        .contains(&n)
        .then_some(n)
        .ok_or_else(|| format!("expected {lo}..{hi}"))
}

#[rustfmt::skip]
const MATS: &[(&str, &str, &str, &str, &str)] = &[
    ("fur", "", "0", "0.76", "mossPile"), ("mask", "FFF1C9", "0", "0.77", "mossPile"),
    ("mint", "9FFDE2", "0", "0.78", "mossPile"), ("night", "302841", "0", "0.83", "mossPile"),
    ("scarf", "FF4D29", "0", "0.79", "mossKnit"), ("velvet", "FFF4EE", "0", "0.75", "mossCarpet"),
    ("leather", "FFF4DF", "0", "0.47", "mossShoe"), ("bell", "FFF2DB", "0.38", "0.36", "mossBrass"),
    ("paper", "FFFFFF", "0", "0.68", "mossTicket"), ("ember", "F65337", "0", "0.54", ""),
    ("piping", "FFCA66", "0.31", "0.35", ""), ("ink", "151222", "0", "0.24", ""),
    ("iris", "0F6869", "0.09", "0.22", ""), ("shine", "FFF9E1", "0", "0.17", ""),
];

pub(super) fn build(scene: &mut Scene, args: &[&str], dir: &Path) -> Res<()> {
    let [name, opts @ ..] = args else {
        return Err("mascot requires an ID".into());
    };
    let name = *name;
    id(name)?;
    if name.len() > 32 || name == "-" {
        return Err("mascot ID must be 1..32 characters, except -".into());
    }
    let (old, opts) = match opts {
        ["restyle"] => return Err("choose look, head or tuft to restyle".into()),
        ["restyle", changes @ ..] => (
            Some(scene.mascots.get(name).ok_or("unknown mascot")?.clone()),
            changes,
        ),
        _ => (None, opts),
    };
    let mut style = old.as_ref().map(|r| r.style.clone()).unwrap_or_default();
    let mut color = "278E87";
    for (k, val) in parse::Options::parse(opts, &[])?.0 {
        match k {
            "look" => {
                style.eerie = match val {
                    "bright" => false,
                    "eerie" => true,
                    _ => return Err("look=bright|eerie".into()),
                }
            }
            "head" => style.head = range(val, 0.8, 1.35)?,
            "tuft" => style.tuft = range(val, 0.35, 1.65)?,
            _ if old.is_some() => return Err("restyle changes only look, head and tuft".into()),
            "at" => style.at = vec3(&val.split(',').collect::<Vec<_>>())?,
            "reach" => style.reach = range(val, 0.75, 1.3)?,
            "scale" => style.scale = range(val, 0.1, 10.)?,
            "color" if val.len() == 6 && val.bytes().all(|c| c.is_ascii_hexdigit()) => color = val,
            _ => return Err(format!("invalid mascot option {k:.32}, use help mascot")),
        }
    }
    let mut toy = Toy {
        name,
        style: &style,
        joint: "Body".to_string(),
        restyle: old.is_some(),
        dummy: Arc::default(),
        meshes: Default::default(),
        slots: Default::default(),
    };
    toy.form()?;
    if let Some(old) = old {
        // Both styles have identical slot topology. Never delete a binding or
        // alter authored animation when swapping the look.
        for (key, o) in &mut toy.slots {
            let snapshot = old.slots.get(key).ok_or("costume slot mismatch")?;
            let live = scene.get(key)?;
            if !Arc::ptr_eq(&snapshot.mesh, &live.mesh)
                || live.position != snapshot.position
                || live.rotation != snapshot.rotation
                || live.scale != snapshot.scale
                || live.mat != snapshot.mat
                || !live.sockets.is_empty()
                || !scene.rig.is_bound(key)
            {
                return Err(format!(
                    "{key} changed, restyle before editing individual parts"
                ));
            }
            if o.position.abs().max_element() > 1e6 {
                return Err("position out of range".into());
            }
            o.mesh = live.mesh.clone();
        }
        Arc::make_mut(&mut scene.objects).extend(toy.slots.clone());
    } else {
        let prefix = format!("{name}.");
        if scene.mascots.contains_key(name)
            || scene
                .objects
                .keys()
                .chain(scene.materials.keys())
                .any(|s| s.starts_with(&prefix))
        {
            return Err("mascot prefix already used, choose a fresh ID or restyle".into());
        }
        if scene.rig.is_empty() {
            scene.edit(&["joint", "Root", "-", "0", "0", "0"], dir)?;
        } else if scene.mascots.is_empty() {
            return Err("existing rig, create the mascot in a separate file".into());
        }
        for clip in [
            format!("{name}.idle"),
            format!("{name}.reach"),
            format!("@{name}"),
        ] {
            if scene.rig.selection(Some(&clip)).is_ok() {
                return Err(format!("animation {clip} exists"));
            }
        }
        for &(label, rgb, metal, rough, map) in MATS {
            let key = format!("{name}.{label}");
            let mut args = vec![
                "mat",
                &key,
                if rgb.is_empty() { color } else { rgb },
                metal,
                rough,
            ];
            if !map.is_empty() {
                args.push(map);
            }
            scene.edit(&args, dir)?;
        }
        toy.skeleton(scene)?;
        for (key, o) in &toy.slots {
            scene.insert(key, o.clone())?;
            let (joint, _) = key.rsplit_once('.').ok_or("invalid generated part")?;
            scene
                .rig
                .edit(&["bind", key, joint], std::slice::from_ref(key))?;
        }
    }
    scene.mascots.insert(
        name.into(),
        Record {
            slots: Arc::new(toy.slots),
            style,
        },
    );
    Ok(())
}

type Spec<'a> = (&'static str, &'a str, &'a str, [f32; 3], [f32; 3], [f32; 3]);
type DynSpec<'a> = (&'static str, &'a str, &'a str, Vec3, [f32; 3], [f32; 3]);
const Z: [f32; 3] = [0., 0., 0.];
const HEAD: f32 = 1.04;
const SIDES: [(&str, f32); 2] = [("L", 1.), ("R", -1.)];

#[rustfmt::skip]
const BODY_PARTS: &[Spec<'static>] = &[
    ("head",   "coat",      "velvet",  [0., 0., 0.718],        [0.29, 0.237, 0.351],  Z),
    ("head",   "bib",       "leather", [0., -0.101, 0.712],    [0.211, 0.163, 0.29],  Z),
    ("ring",   "scarf",     "scarf",   [0., 0., 1.006],        [0.27, 0.244, 0.5],    Z),
    ("round",  "collar",    "scarf",   [0., 0., 1.012],        [0.297, 0.265, 0.109], Z),
    ("button", "knot",      "scarf",   [-0.233, -0.14, 0.965], [0.102, 0.104, 0.092], Z),
    ("button", "tail",      "scarf",   [-0.283, -0.173, 0.865],[0.063, 0.066, 0.168], [-12., 18., 15.]),
    ("button", "fold",      "scarf",   [-0.367, -0.115, 0.914],[0.062, 0.035, 0.161], [14., 57., 0.]),
    ("button", "bell",      "bell",    [0., -0.27, 0.893],     [0.086, 0.082, 0.086], Z),
    ("ring",   "band",      "bell",    [0., -0.27, 0.892],     [0.083, 0.083, 0.075], Z),
    ("bead",   "bellDot",   "ink",     [0., -0.35, 0.869],     [0.015, 0.01, 0.013],  Z),
    ("stripe", "bellSlit",  "ink",     [0., -0.349, 0.883],    [0.003, 0.005, 0.017], [-6., 0., 0.]),
    ("stripe", "flap",      "velvet",  [0., -0.255, 0.679],    [0.016, 0.012, 0.12],  Z),
    ("sole",   "keySocket", "leather", [0., 0.234, 0.703],     [0.099, 0.099, 0.026], [90., 0., 0.]),
    ("ring",   "keyRim",    "bell",    [0., 0.259, 0.703],     [0.075; 3],            [90., 0., 0.]),
    ("sole",   "keyBase",   "bell",    [0., 0.294, 0.703],     [0.043, 0.043, 0.128], [90., 0., 0.]),
];
#[rustfmt::skip]
const BOOT_PARTS: &[Spec<'static>] = &[
    ("sole",   "sole",   "ink",     [0., -0.056, 0.035], [0.139, 0.191, 0.035], Z),
    ("round",  "shoe",   "leather", [0., -0.063, 0.098], [0.145, 0.191, 0.094], Z),
    ("button", "ankle",  "leather", [0., 0.003, 0.174],  [0.126, 0.131, 0.132], Z),
    ("ring",   "cuff",   "bell",    [0., 0.003, 0.236],  [0.112; 3],            Z),
    ("bead",   "badge",  "bell",    [0., -0.179, 0.166], [0.061, 0.033, 0.018], [18., 0., 0.]),
    ("sole",   "welt",   "bell",    [0., -0.056, 0.059], [0.147, 0.199, 0.008], Z),
    ("patch",  "buckle", "night",   [0., -0.179, 0.184], [0.03, 0.014, 0.006],  [18., 0., 0.]),
    ("patch",  "strap",  "velvet",  [0., -0.137, 0.182], [0.092, 0.017, 0.019], [19., 0., 0.]),
];
#[rustfmt::skip]
const HAND_PARTS: &[Spec<'static>] = &[
    ("button", "wrist",     "leather", Z,                   [0.108, 0.107, 0.033], Z),
    ("ring",   "cuff",      "bell",    Z,                   [0.113; 3],            Z),
    ("sole",   "sleeveEnd", "leather", [0., 0., 0.032],     [0.103, 0.102, 0.027], Z),
    ("stud",   "cuffLink",  "piping",  [0., -0.101, 0.031], [0.016; 3],            Z),
];
#[rustfmt::skip]
const HAT_PARTS: &[Spec<'static>] = &[
    ("crown",  "crown",     "velvet",  Z,                     [0.203, 0.184, 0.118], Z),
    ("sole",   "hatBand",   "leather", [0., 0., -0.068],      [0.189, 0.17, 0.038],  Z),
    ("sole",   "hatCord",   "bell",    [0., 0., -0.058],      [0.193, 0.174, 0.017], Z),
    ("sole",   "hatRim",    "piping",  [0., 0., 0.092],       [0.206, 0.185, 0.007], Z),
    ("round",  "visorTrim", "bell",    [0., -0.117, -0.109],  [0.201, 0.139, 0.025], Z),
    ("round",  "visor",     "night",   [0., -0.116, -0.101],  [0.2, 0.135, 0.026],   Z),
    ("button", "gem",       "bell",    [0., -0.181, 0.018],   [0.056, 0.024, 0.064], Z),
    ("patch",  "star",      "piping",  [0., -0.217, 0.018],   [0.014, 0.004, 0.014], [0., 45., 0.]),
];

struct Toy<'a> {
    name: &'a str,
    style: &'a Style,
    joint: String,
    restyle: bool,
    dummy: Arc<Mesh>,
    meshes: BTreeMap<&'static str, Arc<Mesh>>,
    slots: BTreeMap<String, Object>,
}

fn build_primitive(name: &str) -> Res<Arc<Mesh>> {
    match name {
        "head" => shape("sphere", &["1", "28", "16"]),
        "round" => shape("sphere", &["1", "18", "10"]),
        "button" => shape("sphere", &["1", "12", "6"]),
        "bead" => shape("sphere", &["1", "8", "6"]),
        "ring" => shape("torus", &["1", "0.12", "18", "6"]),
        "sole" => shape("cylinder", &["1", "2", "20"]),
        "stripe" => shape("box", &["2", "2", "2"]),
        "patch" => shape("box", &["2", "2", "2", ".26", "1"]),
        "stud" => shape("sphere", &["1", "8", "4"]),
        "crown" => shape("lathe", &["24", ".87,-1", "1,.8", ".97,.95", ".91,1"]),
        "ticket" => {
            #[rustfmt::skip]
            const PROFILE: &[&str] = &[
                "2", "-.94,-1", ".48,-1", ".524,-.92", ".568,-1", ".94,-1", "1,-.89", "1,.89",
                ".94,1", ".568,1", ".524,.92", ".48,1", "-.94,1", "-1,.89", "-1,-.89",
            ];
            let mut ticket = shape("extrude", PROFILE)?;
            let m = Arc::make_mut(&mut ticket);
            for ((uv, n), p) in m.uvs.iter_mut().zip(&m.normals).zip(&m.positions) {
                if n[2] != 0. {
                    *uv = [0.5 + n[2] * p[0] * 0.5, 0.5 - p[1] * 0.5];
                }
            }
            Ok(ticket)
        }
        _ => Err("unknown mascot primitive".into()),
    }
}

impl Toy<'_> {
    fn pr(
        &mut self,
        kind: &'static str,
        label: &str,
        mat: &str,
        p: impl Into<Vec3>,
        radii: impl Into<Vec3>,
        angle: impl Into<Vec3>,
    ) -> Res<()> {
        let mesh = if self.restyle {
            self.dummy.clone()
        } else if let Some(m) = self.meshes.get(kind) {
            m.clone()
        } else {
            let m = build_primitive(kind)?;
            self.meshes.insert(kind, m.clone());
            m
        };
        let h = if self.joint == "Head" {
            self.style.head
        } else {
            1.
        };
        let center = v(0., 0., HEAD);
        let mut obj = Object {
            mesh,
            mat: format!("{}.{mat}", self.name),
            scale: radii.into() * h * self.style.scale,
            position: self.style.at + (center + (p.into() - center) * h) * self.style.scale,
            rotation: Quat::IDENTITY,
            sockets: Default::default(),
        };
        obj.transform("rotate", angle.into())?;
        let key = format!("{}.{}.{label}", self.name, self.joint);
        if self.slots.insert(key, obj).is_some() {
            return Err("repeated mascot part".into());
        }
        Ok(())
    }

    fn emit(&mut self, specs: &[Spec<'_>], offset: Vec3) -> Res<()> {
        for &(kind, label, mat, p, r, rot) in specs {
            self.pr(kind, label, mat, offset + Vec3::from(p), r, rot)?;
        }
        Ok(())
    }

    fn emit_side(&mut self, side: &str, specs: &[DynSpec<'_>]) -> Res<()> {
        for &(kind, label, mat, p, r, rot) in specs {
            self.pr(kind, &format!("{label}{side}"), mat, p, r, rot)?;
        }
        Ok(())
    }

    fn face(&mut self) -> Res<()> {
        self.joint = "Head".into();
        let dark = self.style.eerie;
        let (panel, fur) = (
            if dark { "ink" } else { "mask" },
            if dark { "night" } else { "fur" },
        );
        #[rustfmt::skip]
        let head_parts: &[Spec<'_>] = &[
            ("head",   "hood",      fur,                              [0., 0., 1.454],     [0.488, 0.357, 0.421], Z),
            ("head",   "face",      panel,                            [0., -0.153, 1.426], [0.425, 0.25, 0.348],  Z),
            ("round",  "smile",     if dark { "ember" } else { "night" }, [0., -0.384, 1.321],
                if dark { [0.16, 0.019, 0.067] } else { [0.096, 0.022, 0.065] }, Z),
            ("button", "muzzle",    panel,                            [0., -0.403, 1.39],  [0.101, 0.024, 0.038], Z),
            ("button", "nose",      if dark { "night" } else { "leather" }, [0., -0.427, 1.397], [0.047, 0.025, 0.027], Z),
            ("stud",   "noseLight", if dark { "ink" } else { "piping" }, [-0.012, -0.45, 1.406], [0.014, 0.005, 0.006], Z),
            ("stripe", "lip",       "night",                          [0., -0.426, 1.361], [0.004, 0.004, 0.018], [-17., 0., 0.]),
        ];
        self.emit(head_parts, Vec3::ZERO)?;
        for (side, s) in SIDES {
            self.ears(side, s, fur)?;
            self.eye(side, s)?;
        }
        let grin_m = if dark { "mask" } else { "ember" };
        for i in 0..7 {
            let x = (i - 3) as f32;
            #[rustfmt::skip]
            let (p, r) = if dark {
                ([x * 0.039, -0.398, 1.34 + 0.002 * x * x], [0.017, 0.008, if i % 2 == 0 { 0.026 } else { 0.016 }])
            } else {
                ([x * 0.016, -0.398, 1.287 + 0.0012 * x * x], [0.019, 0.007, 0.015])
            };
            self.pr("bead", &format!("grin{i}"), grin_m, p, r, Z)?;
        }
        self.stitches()?;
        self.hat()
    }

    fn ears(&mut self, side: &str, s: f32, fur: &str) -> Res<()> {
        let dark = self.style.eerie;
        let angle: f32 = if dark { 17. } else { 36. };
        let axis = v(s * angle.to_radians().sin(), 0., angle.to_radians().cos());
        let root = v(s * 0.294, 0.027, 1.708);
        let size = 0.233 * self.style.tuft * if side == "L" { 1. } else { 0.8 };
        let pt = root + axis * size;
        let rot = [0., s * angle, 0.];
        #[rustfmt::skip]
        self.emit_side(side, &[
            ("round",  "tuft",      fur,                             pt,                        [if dark { 0.087 } else { 0.137 }, 0.083, size + 0.060], rot),
            ("button", "tuftInset", if dark { "ember" } else { "mint" }, pt + v(0., -0.065, 0.), [if dark { 0.04 } else { 0.077 }, 0.029, size * 0.91], rot),
            ("button", "leaf",      fur,                             root + v(0.15 * s, 0.038, 0.021), [0.09, 0.072, 0.201], [0., s * 87., 0.]),
        ])?;
        let darn_m = if dark { "ink" } else { "fur" };
        for i in 0..3 {
            let t = 0.18 + i as f32 * 0.17;
            let p = pt + axis * (size * t) - v(0., 0.094 - t * t * 0.02, 0.);
            let r = [0.034 - 0.006 * i as f32, 0.0045, 0.005];
            self.pr(
                "stripe",
                &format!("darn{side}{i}"),
                darn_m,
                p,
                r,
                [0., s * (angle - 19.), 0.],
            )?;
        }
        Ok(())
    }

    fn eye(&mut self, side: &str, s: f32) -> Res<()> {
        let dark = self.style.eerie;
        let broken = dark && s > 0.;
        let eye = v(s * 0.169, -0.38, 1.489);
        let rot = [0., 0., s * 14.];
        let local = |x, y, z| eye + Quat::from_rotation_z(rot[2].to_radians()) * v(x, y, z);
        let gp = if dark {
            local(0.006, -0.058, 0.004)
        } else {
            local(-0.021, -0.054, 0.039)
        };
        let gr = if dark {
            [if broken { 0.009 } else { 0.022 }; 3]
        } else {
            [0.021, 0.013, 0.026]
        };
        #[rustfmt::skip]
        self.emit_side(side, &[
            ("round",  "eye",   if dark { "ember" } else { "night" }, eye,                         [0.082, 0.032, if dark { 0.123 } else { 0.108 }], rot),
            ("button", "iris",  if dark { "night" } else { "iris" },  local(0., -0.024, -0.008),   [0.07, 0.021, if dark { 0.104 } else { 0.089 }],  rot),
            ("button", "pupil", "ink",                                local(-0.003 * s, -0.036, 0.008), [0.061, 0.023, if dark { 0.096 } else { 0.078 }], rot),
            ("bead",   "glint", if dark { "piping" } else { "shine" },gp,                          gr,                                               rot),
            ("stud",   "spark", if dark { "ember" } else { "shine" }, local(0.025, -0.053, -0.025),[if dark { 0.006 } else { 0.01 }; 3],             rot),
            ("button", "blush", "ember",                              v(s * 0.267, -0.346, 1.378), [0.066, 0.019, if dark { 0.019 } else { 0.048 }], [0., 0., s * 25.]),
            ("button", "brow",  if dark { "mask" } else { "night" },  v(s * 0.157, -0.328, 1.633), [0.065, 0.021, 0.016], [0., s * if dark { -33. } else { 14. }, s * 16.]),
        ])?;
        let lash_m = if broken { "mask" } else { "night" };
        for i in 0..2 {
            let k = i as f32 * 2. - 1.;
            #[rustfmt::skip]
            let (p, r, a) = if broken {
                (local(0., -0.06, 0.), [0.01, 0.01, 0.077], k * 34.)
            } else {
                (local(s * (0.08 + k * 0.008), -0.005, 0.061 - k * 0.016), [0.011, 0.011, 0.043], s * (52. + k * 11.))
            };
            self.pr(
                "patch",
                &format!("lash{side}{i}"),
                lash_m,
                p,
                r,
                [0., a, rot[2]],
            )?;
        }
        let freck_m = if dark { "night" } else { "mask" };
        for i in 0..3 {
            let k = i as f32 - 1.;
            let p = [
                s * (0.267 + k * 0.023),
                -0.365 + k * 0.011,
                1.379 + if dark { -k * 0.016 } else { 0. },
            ];
            let r = [0.004, 0.004, if dark { 0.025 + k * 0.012 } else { 0.01 }];
            self.pr(
                "stripe",
                &format!("freckle{side}{i}"),
                freck_m,
                p,
                r,
                [0., s * 17., s * 25.],
            )?;
        }
        Ok(())
    }

    fn stitches(&mut self) -> Res<()> {
        let dark = self.style.eerie;
        let panel = |t: f32| v(0.379 * t.cos(), -0.265, 1.426 + 0.31 * t.sin());
        let (hem_m, back_m) = (
            if dark { "bell" } else { "leather" },
            if dark { "leather" } else { "night" },
        );
        for i in 0..32 {
            let t = i as f32 * std::f32::consts::TAU / 32.;
            let (a, b) = (panel(t - 0.039), panel(t + 0.039));
            let r = (b - a).x.atan2((b - a).z).to_degrees();
            self.pr(
                "stripe",
                &format!("hem{i}"),
                hem_m,
                (a + b) * 0.5,
                [0.004, 0.005, a.distance(b) * 0.5],
                [0., r, 0.],
            )?;
        }
        for i in 0..15 {
            let a = -1.12 + i as f32 * 0.16;
            let p = [0., 0.357 * a.cos(), 1.454 + 0.421 * a.sin()];
            let rot = [a.to_degrees(), if i % 2 == 0 { 12. } else { -12. }, 0.];
            self.pr(
                "stripe",
                &format!("back{i}"),
                back_m,
                p,
                [0.018, 0.005, 0.004],
                rot,
            )?;
        }
        let base = v(0.469, -0.042, 1.525);
        #[rustfmt::skip]
        let patch: &[DynSpec<'_>] = &[
            ("patch", "repair",      if dark { "leather" } else { "mint" }, base,                       [0.079, 0.012, 0.063], [0., -14., 79.]),
            ("patch", "repairCord0", "night",                               base + v(0.015, -0.003, 0.),[0.008, 0.005, 0.048], [0., 35., 79.]),
            ("patch", "repairCord1", "night",                               base + v(0.015, -0.003, 0.),[0.008, 0.005, 0.048], [0., -46., 79.]),
        ];
        self.emit_side("", patch)
    }

    fn hat(&mut self) -> Res<()> {
        let dark = self.style.eerie;
        let pivot = v(-0.037, -0.035, 1.924);
        let tilt = v(12., if dark { -31. } else { -13. }, -9.);
        let orient = parse::euler_xyz_deg(tilt);
        let at = |p: Vec3| pivot + orient * p;
        for &(kind, label, mat, p, r, extra) in HAT_PARTS {
            self.pr(kind, label, mat, at(p.into()), r, tilt + Vec3::from(extra))?;
        }
        let inlay_m = if dark { "ember" } else { "fur" };
        self.pr(
            "bead",
            "inlay",
            inlay_m,
            at(v(0., -0.201, 0.018)),
            [0.036, 0.015, 0.044],
            tilt,
        )?;
        for (side, s) in SIDES {
            let stud = at(v(s * 0.161, -0.098, -0.056));
            self.pr(
                "stud",
                &format!("hatStud{side}"),
                "piping",
                stud,
                [0.021; 3],
                tilt,
            )?;
            let wrot = tilt + v(0., -s * 10., s * 22.);
            for i in 0..2 {
                let k = i as f32;
                let p = at(v(s * (0.077 - k * 0.009), -0.168, 0.037 - k * 0.026));
                self.pr(
                    "patch",
                    &format!("wing{side}{i}"),
                    "piping",
                    p,
                    [0.045 - k * 0.008, 0.011, 0.008],
                    wrot,
                )?;
            }
        }
        Ok(())
    }

    fn form(&mut self) -> Res<()> {
        let dark = self.style.eerie;
        let (fur, lining) = (
            if dark { "night" } else { "fur" },
            if dark { "fur" } else { "mask" },
        );
        self.joint = "Body".into();
        self.emit(BODY_PARTS, Vec3::ZERO)?;
        for i in 0..2 {
            let p = [0., -0.268, 0.699 - i as f32 * 0.081];
            self.pr("stud", &format!("button{i}"), "piping", p, [0.018; 3], Z)?;
        }
        for (side, s) in SIDES {
            let lr = [-18., s * 29., s * 16.];
            #[rustfmt::skip]
            self.emit_side(side, &[
                ("patch", "lapel", "velvet", v(s * 0.129, -0.223, 0.81),  [0.051, 0.027, 0.14],  lr),
                ("patch", "seam",  "piping", v(s * 0.103, -0.259, 0.837), [0.007, 0.006, 0.129], lr),
            ])?;
            for i in 0..3 {
                let t = i as f32;
                let p = v(
                    s * (0.146 - t * 0.027),
                    -0.224 + t * t * 0.003,
                    0.679 - 0.065 * t,
                );
                self.pr(
                    "bead",
                    &format!("brass{side}{i}"),
                    "bell",
                    p,
                    [0.03, 0.02, 0.03],
                    Z,
                )?;
                let nr = [0., s * 36., 0.];
                self.pr(
                    "stud",
                    &format!("notch{side}{i}"),
                    "leather",
                    p - v(0., 0.019, 0.),
                    [0.015, 0.003, 0.003],
                    nr,
                )?;
            }
        }
        for i in 0..4 {
            let k = i as f32 - 1.5;
            let p = [-0.333 + 0.019 * k, -0.209, 0.702 - k * 0.005];
            let m = if i == 1 { "piping" } else { "scarf" };
            let r = [-10., 18. - 4. * k, 12.];
            self.pr(
                "stripe",
                &format!("fringe{i}"),
                m,
                p,
                [0.006, 0.011, 0.034],
                r,
            )?;
        }
        for (side, s) in SIDES {
            self.joint = "Body".into();
            let kp = [0.102 * s, 0.423, 0.703];
            self.pr(
                "ring",
                &format!("key{side}"),
                "bell",
                kp,
                [0.1; 3],
                [90., 0., 0.],
            )?;
            let x = s * 0.156;
            self.joint = format!("Leg{side}");
            self.pr(
                "button",
                "trouser",
                fur,
                [x, 0., 0.381],
                [0.119, 0.115, 0.187],
                Z,
            )?;
            self.joint = format!("Boot{side}");
            self.emit(BOOT_PARTS, v(x, 0., 0.))?;
            self.joint = format!("Arm{side}");
            let [shoulder, elbow, wrist] = self.arm(s);
            let center = shoulder + v(s * 0.067, 0., 0.073);
            let erot = [0., s * 27., 0.];
            let trim = Quat::from_rotation_y((27. * s).to_radians());
            self.limb(shoulder, elbow, 0.09, "velvet")?;
            #[rustfmt::skip]
            self.emit_side("", &[
                ("button", "cap",         "velvet", shoulder,                       [0.113; 3],            Z),
                ("sole",   "epaulet",     "bell",   center,                         [0.094, 0.117, 0.026], erot),
                ("bead",   "shoulderPin", "piping", center + trim * v(0., 0., 0.026),[0.044, 0.044, 0.014],erot),
            ])?;
            for i in 0..6 {
                let a = (i as f32 - 2.5) * 0.5;
                let off = v(s * 0.09 * a.cos(), 0.107 * a.sin(), -0.047);
                self.pr(
                    "patch",
                    &format!("braid{i}"),
                    "bell",
                    center + trim * off,
                    [0.012, 0.012, 0.039],
                    [0., s * 14., 0.],
                )?;
            }
            self.joint = format!("Elbow{side}");
            self.limb(elbow, wrist, 0.078, fur)?;
            self.pr("button", "hinge", fur, elbow, [0.093; 3], Z)?;
            self.joint = format!("Hand{side}");
            self.pr(
                "button",
                "palm",
                lining,
                wrist - v(0., 0., 0.082),
                [0.108, 0.11, 0.14],
                Z,
            )?;
            self.emit(HAND_PARTS, wrist)?;
            if s > 0. {
                let rot = [123., if dark { 25. } else { 10. }, 0.];
                self.pr(
                    "ticket",
                    "pass",
                    "paper",
                    wrist + v(0.158, -0.131, -0.143),
                    [0.174, 0.098, 0.003],
                    rot,
                )?;
            }
            let thumb = if s > 0. {
                v(-0.027, -0.118, -0.098)
            } else {
                v(s * -0.074, -0.062, -0.093)
            };
            self.pr(
                "bead",
                "thumb",
                lining,
                wrist + thumb,
                [0.061, 0.059, 0.075],
                [0., s * 32., 0.],
            )?;
            let fz = if dark { 0.122 } else { 0.073 };
            for i in 0..3 {
                let d = i as f32 - 1.;
                let p = wrist + v(s * d * 0.056, -0.023, -0.159 + 0.022 * d * d);
                self.pr(
                    "bead",
                    &format!("finger{i}"),
                    lining,
                    p,
                    [0.041, 0.076, fz],
                    [0., s * d * -7., 0.],
                )?;
            }
        }
        self.face()
    }

    fn arm(&self, s: f32) -> [Vec3; 3] {
        let r = self.style.reach;
        [
            v(s * 0.276, 0., 0.919),
            v(s * 0.416, 0., 0.919 - r * 0.221),
            v(s * 0.494, 0., 0.919 - r * 0.461),
        ]
    }
    fn limb(&mut self, a: Vec3, b: Vec3, width: f32, material: &str) -> Res<()> {
        let d = a - b;
        let r = [width, width, d.length() * 0.5 + 0.071];
        self.pr(
            "button",
            "sleeve",
            material,
            (a + b) * 0.5,
            r,
            [0., d.x.atan2(d.z).to_degrees(), 0.],
        )
    }
    fn skeleton(&self, scene: &mut Scene) -> Res<()> {
        let name = self.name;
        let mut joint = |bone: &str, parent: &str, p: Vec3| {
            let p = self.style.at + p * self.style.scale;
            let parent = if parent == "Root" {
                parent.to_string()
            } else {
                format!("{name}.{parent}")
            };
            scene.rig.edit(
                &[
                    "joint",
                    &format!("{name}.{bone}"),
                    &parent,
                    &p.x.to_string(),
                    &p.y.to_string(),
                    &p.z.to_string(),
                ],
                &[],
            )
        };
        joint("Body", "Root", v(0., 0., 0.482))?;
        joint("Head", "Body", v(0., 0., HEAD))?;
        for (side, s) in SIDES {
            let [shoulder, elbow, wrist] = self.arm(s);
            let (arm, fore, leg) = (
                format!("Arm{side}"),
                format!("Elbow{side}"),
                format!("Leg{side}"),
            );
            joint(&arm, "Body", shoulder)?;
            joint(&fore, &arm, elbow)?;
            joint(&format!("Hand{side}"), &fore, wrist)?;
            joint(&leg, "Root", v(s * 0.156, 0., 0.485))?;
            joint(&format!("Boot{side}"), &leg, v(s * 0.156, 0., 0.202))?;
        }
        let (idle, reach) = (format!("{name}.idle"), format!("{name}.reach"));
        scene.rig.edit(&["clip", &idle, "2.8", "loop"], &[])?;
        scene.rig.edit(&["clip", &reach, "2", "once"], &[])?;
        #[rustfmt::skip]
        let tracks = [
            (&idle, "Body", "0,0,0,0 1.4,0,2,0"),
            (&idle, "Head", "0,2,-6,5 1.1,-3,8,-8 2,0,6,-3"),
            (&idle, "ArmR", "0,0,2,0 1.55,-4,-7,0"),
            (&idle, "ArmL", "0,-1,-3,0 1.45,4,7,0"),
            (&reach, "Body", "0,0,0,0 0.47,-9,0,0 0.92,16,0,0 1.24,13,0,0 2,0,0,0"),
            (&reach, "Head", "0,0,0,0 0.41,-7,12,10 0.86,8,-7,-8 1.3,3,-5,-5 2,0,0,0"),
            (&reach, "ArmL", "0,0,0,0 0.44,24,-15,0 0.92,-82,-6,0 1.28,-79,-6,0 2,0,0,0"),
            (&reach, "ElbowL", "0,0,0,0 0.48,-33,0,0 0.9,-21,0,0 1.3,-17,0,0 2,0,0,0"),
            (&reach, "HandL", "0,0,0,0 0.52,20,0,0 0.94,6,-25,16 1.32,-11,4,9 2,0,0,0"),
            (&reach, "ArmR", "0,0,0,0 0.4,-16,7,0 1,17,23,0 2,0,0,0"),
        ];
        for (clip, j, keys) in tracks {
            let bone = format!("{name}.{j}");
            let mut track = vec!["track", clip.as_str(), bone.as_str()];
            track.extend(keys.split_whitespace());
            scene.rig.edit(&track, &[])?;
        }
        scene.rig.edit(&["pack", name, &idle, &reach], &[])
    }
}

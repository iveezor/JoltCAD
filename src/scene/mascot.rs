//! An articulated railway bellhop. Costumes change the silhouettes around
//! fixed pivots. Every part is ordinary editable geometry, including in exports.
use super::{BTreeMap, Object, Path, Res, Scene, Vec3, id, scalar, shape, vec3};
use crate::Mesh;
use glam::{EulerRot, Quat, vec3 as v};
use std::{collections::BTreeSet, sync::Arc};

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
    let mut seen = BTreeSet::new();
    for opt in opts {
        let (k, val) = opt.split_once('=').ok_or("mascot expects key=value")?;
        if !seen.insert(k) {
            return Err(format!("duplicate mascot option {k:.32}"));
        }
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
            _ => return Err(format!("invalid mascot option {opt:.48}, use help mascot")),
        }
    }
    let mut toy = Toy {
        name,
        style: &style,
        joint: "Body".to_string(),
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

        for (label, rgb, metal, rough, map) in [
            ("fur", color, "0", "0.76", "mossPile"),
            ("mask", "FFF1C9", "0", "0.77", "mossPile"),
            ("mint", "9FFDE2", "0", "0.78", "mossPile"),
            ("night", "302841", "0", "0.83", "mossPile"),
            ("scarf", "FF4D29", "0", "0.79", "mossKnit"),
            ("velvet", "FFF4EE", "0", "0.75", "mossCarpet"),
            ("leather", "FFF4DF", "0", "0.47", "mossShoe"),
            ("bell", "FFF2DB", "0.38", "0.36", "mossBrass"),
            ("paper", "FFFFFF", "0", "0.68", "mossTicket"),
            ("ember", "F65337", "0", "0.54", ""),
            ("piping", "FFCA66", "0.31", "0.35", ""),
            ("ink", "151222", "0", "0.24", ""),
            ("iris", "0F6869", "0.09", "0.22", ""),
            ("shine", "FFF9E1", "0", "0.17", ""),
        ] {
            let key = format!("{name}.{label}");
            let mut args = vec!["mat", &key, rgb, metal, rough];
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

const HEAD: f32 = 1.04;
const SIDES: [(&str, f32); 2] = [("L", 1.), ("R", -1.)];
struct Toy<'a> {
    name: &'a str,
    style: &'a Style,
    joint: String,
    meshes: BTreeMap<&'static str, Arc<Mesh>>,
    slots: BTreeMap<String, Object>,
}

impl Toy<'_> {
    fn part(
        &mut self,
        shape_name: &'static str,
        label: &str,
        material: &str,
        p: Vec3,
        radii: Vec3,
        angle: Vec3,
    ) -> Res<()> {
        let mesh = match self.meshes.get(shape_name) {
            Some(m) => m.clone(),
            None => {
                let m = match shape_name {
                    "head" => shape("sphere", &["1", "28", "16"])?,
                    "round" => shape("sphere", &["1", "18", "10"])?,
                    "button" => shape("sphere", &["1", "12", "6"])?,
                    "bead" => shape("sphere", &["1", "8", "6"])?,
                    "ring" => shape("torus", &["1", "0.12", "18", "6"])?,
                    "sole" => shape("cylinder", &["1", "2", "20"])?,
                    "stripe" => shape("box", &["2", "2", "2"])?,
                    "patch" => shape("box", &["2", "2", "2", ".26", "1"])?,
                    "stud" => shape("sphere", &["1", "8", "4"])?,
                    "crown" => shape("lathe", &["24", ".87,-1", "1,.8", ".97,.95", ".91,1"])?,
                    "ticket" => {
                        // Clip corners and notch the actual perforation in the
                        // print. Use the full image on each side, front-reading.
                        let mut ticket = shape(
                            "extrude",
                            &[
                                "2",
                                "-.94,-1",
                                ".48,-1",
                                ".524,-.92",
                                ".568,-1",
                                ".94,-1",
                                "1,-.89",
                                "1,.89",
                                ".94,1",
                                ".568,1",
                                ".524,.92",
                                ".48,1",
                                "-.94,1",
                                "-1,.89",
                                "-1,-.89",
                            ],
                        )?;
                        let m = Arc::make_mut(&mut ticket);
                        for ((uv, n), p) in m.uvs.iter_mut().zip(&m.normals).zip(&m.positions) {
                            if n[2] != 0. {
                                *uv = [0.5 + n[2] * p[0] * 0.5, 0.5 - p[1] * 0.5];
                            }
                        }
                        ticket
                    }
                    _ => return Err("unknown mascot primitive".into()),
                };
                self.meshes.insert(shape_name, m.clone());
                m
            }
        };
        let h = if self.joint == "Head" {
            self.style.head
        } else {
            1.
        };
        let center = v(0., 0., HEAD);
        let mut obj = Object {
            mesh,
            mat: format!("{}.{material}", self.name),
            scale: radii * h * self.style.scale,
            position: self.style.at + (center + (p - center) * h) * self.style.scale,
            rotation: Quat::IDENTITY,
            sockets: Default::default(),
        };
        obj.transform("rotate", angle)?;
        let key = format!("{}.{}.{label}", self.name, self.joint);
        if self.slots.insert(key, obj).is_some() {
            return Err("repeated mascot part".into());
        }
        Ok(())
    }

    fn face(&mut self) -> Res<()> {
        self.joint = "Head".into();
        let dark = self.style.eerie;
        let panel = if dark { "ink" } else { "mask" };
        let fur = if dark { "night" } else { "fur" };
        let zero = Vec3::ZERO;
        self.part(
            "head",
            "hood",
            fur,
            v(0., 0., 1.454),
            v(0.488, 0.357, 0.421),
            zero,
        )?;
        self.part(
            "head",
            "face",
            panel,
            v(0., -0.153, 1.426),
            v(0.425, 0.25, 0.348),
            zero,
        )?;
        for (side, s) in SIDES {
            self.ears(side, s, fur)?;
            self.eye(side, s)?;
        }
        self.part(
            "round",
            "smile",
            if dark { "ember" } else { "night" },
            v(0., -0.384, 1.321),
            if dark {
                v(0.16, 0.019, 0.067)
            } else {
                v(0.096, 0.022, 0.065)
            },
            zero,
        )?;
        self.part(
            "button",
            "muzzle",
            panel,
            v(0., -0.403, 1.39),
            v(0.101, 0.024, 0.038),
            zero,
        )?;
        self.part(
            "button",
            "nose",
            if dark { "night" } else { "leather" },
            v(0., -0.427, 1.397),
            v(0.047, 0.025, 0.027),
            zero,
        )?;
        self.part(
            "stud",
            "noseLight",
            if dark { "ink" } else { "piping" },
            v(-0.012, -0.45, 1.406),
            v(0.014, 0.005, 0.006),
            zero,
        )?;
        self.part(
            "stripe",
            "lip",
            "night",
            v(0., -0.426, 1.361),
            v(0.004, 0.004, 0.018),
            v(-17., 0., 0.),
        )?;
        for i in 0..7 {
            let x = (i - 3) as f32;
            let p = if dark {
                v(x * 0.039, -0.398, 1.34 + 0.002 * x * x)
            } else {
                v(x * 0.016, -0.398, 1.287 + 0.0012 * x * x)
            };
            self.part(
                "bead",
                &format!("grin{i}"),
                if dark { "mask" } else { "ember" },
                p,
                if dark {
                    v(0.017, 0.008, if i % 2 == 0 { 0.026 } else { 0.016 })
                } else {
                    v(0.019, 0.007, 0.015)
                },
                zero,
            )?;
        }
        self.stitches()?;
        self.hat()
    }

    fn ears(&mut self, side: &str, s: f32, fur: &str) -> Res<()> {
        let dark = self.style.eerie;
        let length = self.style.tuft * if side == "L" { 1. } else { 0.8 };
        let angle: f32 = if dark { 17. } else { 36. };
        let axis = v(s * angle.to_radians().sin(), 0., angle.to_radians().cos());
        let root = v(s * 0.294, 0.027, 1.708);
        let size = 0.233 * length;
        let point = root + axis * size;
        let rot = v(0., s * angle, 0.);
        self.part(
            "round",
            &format!("tuft{side}"),
            fur,
            point,
            v(if dark { 0.087 } else { 0.137 }, 0.083, size + 0.060),
            rot,
        )?;
        self.part(
            "button",
            &format!("tuftInset{side}"),
            if dark { "ember" } else { "mint" },
            point + v(0., -0.065, 0.),
            v(if dark { 0.04 } else { 0.077 }, 0.029, size * 0.91),
            rot,
        )?;
        self.part(
            "button",
            &format!("leaf{side}"),
            fur,
            root + v(0.15 * s, 0.038, 0.021),
            v(0.09, 0.072, 0.201),
            v(0., s * 87., 0.),
        )?;
        // Three embroidery bars intentionally differ in length.
        for i in 0..3 {
            let t = 0.18 + i as f32 * 0.17;
            self.part(
                "stripe",
                &format!("darn{side}{i}"),
                if dark { "ink" } else { "fur" },
                point + axis * (size * t) - v(0., 0.094 - t * t * 0.02, 0.),
                v(0.034 - 0.006 * i as f32, 0.0045, 0.005),
                v(0., s * (angle - 19.), 0.),
            )?;
        }
        Ok(())
    }

    fn eye(&mut self, side: &str, s: f32) -> Res<()> {
        let dark = self.style.eerie;
        let broken = dark && s > 0.;
        let eye = v(s * 0.169, -0.38, 1.489);
        let rot = v(0., 0., s * 14.);
        let local = |x, y, z| eye + Quat::from_rotation_z(rot.z.to_radians()) * v(x, y, z);
        self.part(
            "round",
            &format!("eye{side}"),
            if dark { "ember" } else { "night" },
            eye,
            v(0.082, 0.032, if dark { 0.123 } else { 0.108 }),
            rot,
        )?;
        self.part(
            "button",
            &format!("iris{side}"),
            if dark { "night" } else { "iris" },
            local(0., -0.024, -0.008),
            v(0.07, 0.021, if dark { 0.104 } else { 0.089 }),
            rot,
        )?;
        self.part(
            "button",
            &format!("pupil{side}"),
            "ink",
            local(-0.003 * s, -0.036, 0.008),
            v(0.061, 0.023, if dark { 0.096 } else { 0.078 }),
            rot,
        )?;
        self.part(
            "bead",
            &format!("glint{side}"),
            if dark { "piping" } else { "shine" },
            if dark {
                local(0.006, -0.058, 0.004)
            } else {
                local(-0.021, -0.054, 0.039)
            },
            if dark {
                Vec3::splat(if broken { 0.009 } else { 0.022 })
            } else {
                v(0.021, 0.013, 0.026)
            },
            rot,
        )?;
        self.part(
            "stud",
            &format!("spark{side}"),
            if dark { "ember" } else { "shine" },
            local(0.025, -0.053, -0.025),
            Vec3::splat(if dark { 0.006 } else { 0.01 }),
            rot,
        )?;
        // In the damaged version a sewn cross replaces the left lashes.
        for i in 0..2 {
            let k = i as f32 * 2. - 1.;
            let p = if broken {
                local(0., -0.06, 0.)
            } else {
                local(s * (0.08 + k * 0.008), -0.005, 0.061 - k * 0.016)
            };
            let r = if broken {
                v(0.01, 0.01, 0.077)
            } else {
                v(0.011, 0.011, 0.043)
            };
            let angle = if broken { k * 34. } else { s * (52. + k * 11.) };
            self.part(
                "patch",
                &format!("lash{side}{i}"),
                if broken { "mask" } else { "night" },
                p,
                r,
                v(0., angle, rot.z),
            )?;
        }
        self.part(
            "button",
            &format!("blush{side}"),
            "ember",
            v(s * 0.267, -0.346, 1.378),
            v(0.066, 0.019, if dark { 0.019 } else { 0.048 }),
            v(0., 0., s * 25.),
        )?;
        for i in 0..3 {
            let k = i as f32 - 1.;
            self.part(
                "stripe",
                &format!("freckle{side}{i}"),
                if dark { "night" } else { "mask" },
                v(
                    s * (0.267 + k * 0.023),
                    -0.365 + k * 0.011,
                    1.379 + if dark { -k * 0.016 } else { 0. },
                ),
                v(0.004, 0.004, if dark { 0.025 + k * 0.012 } else { 0.01 }),
                v(0., s * 17., s * 25.),
            )?;
        }
        self.part(
            "button",
            &format!("brow{side}"),
            if dark { "mask" } else { "night" },
            v(s * 0.157, -0.328, 1.633),
            v(0.065, 0.021, 0.016),
            v(0., s * if dark { -33. } else { 14. }, s * 16.),
        )
    }

    fn stitches(&mut self) -> Res<()> {
        // Follow a constant latitude on the face ellipsoid. Place the thread
        // along each chord so it meets the panel even in three-quarter view.
        let panel = |t: f32| v(0.379 * t.cos(), -0.265, 1.426 + 0.31 * t.sin());
        for i in 0..32 {
            let t = i as f32 * std::f32::consts::TAU / 32.;
            let a = panel(t - 0.039);
            let b = panel(t + 0.039);
            let r = (b - a).x.atan2((b - a).z).to_degrees();
            self.part(
                "stripe",
                &format!("hem{i}"),
                if self.style.eerie { "bell" } else { "leather" },
                (a + b) * 0.5,
                v(0.004, 0.005, a.distance(b) * 0.5),
                v(0., r, 0.),
            )?;
        }
        // Hand-sewn center seam down the back of the hood.
        for i in 0..15 {
            let a = -1.12 + i as f32 * 0.16;
            self.part(
                "stripe",
                &format!("back{i}"),
                if self.style.eerie { "leather" } else { "night" },
                v(0., 0.357 * a.cos(), 1.454 + 0.421 * a.sin()),
                v(0.018, 0.005, 0.004),
                v(a.to_degrees(), if i % 2 == 0 { 12. } else { -12. }, 0.),
            )?;
        }
        // A crossed repair on the side of the hood.
        let turn = v(0., -14., 79.);
        let base = v(0.469, -0.042, 1.525);
        self.part(
            "patch",
            "repair",
            if self.style.eerie { "leather" } else { "mint" },
            base,
            v(0.079, 0.012, 0.063),
            turn,
        )?;
        for i in 0..2 {
            let angle = if i == 0 { 35. } else { -46. };
            self.part(
                "patch",
                &format!("repairCord{i}"),
                "night",
                base + v(0.015, -0.003, 0.),
                v(0.008, 0.005, 0.048),
                v(0., angle, 79.),
            )?;
        }
        Ok(())
    }

    fn hat(&mut self) -> Res<()> {
        let dark = self.style.eerie;
        let pivot = v(-0.037, -0.035, 1.924);
        let tilt = v(12., if dark { -31. } else { -13. }, -9.);
        let orient = Quat::from_euler(
            EulerRot::XYZEx,
            tilt.x.to_radians(),
            tilt.y.to_radians(),
            tilt.z.to_radians(),
        );
        let at = |p| pivot + orient * p;
        self.part(
            "crown",
            "crown",
            "velvet",
            pivot,
            v(0.203, 0.184, 0.118),
            tilt,
        )?;
        self.part(
            "sole",
            "hatBand",
            "leather",
            at(v(0., 0., -0.068)),
            v(0.189, 0.17, 0.038),
            tilt,
        )?;
        self.part(
            "sole",
            "hatCord",
            "bell",
            at(v(0., 0., -0.058)),
            v(0.193, 0.174, 0.017),
            tilt,
        )?;
        self.part(
            "sole",
            "hatRim",
            "piping",
            at(v(0., 0., 0.092)),
            v(0.206, 0.185, 0.007),
            tilt,
        )?;
        self.part(
            "round",
            "visorTrim",
            "bell",
            at(v(0., -0.117, -0.109)),
            v(0.201, 0.139, 0.025),
            tilt,
        )?;
        self.part(
            "round",
            "visor",
            "night",
            at(v(0., -0.116, -0.101)),
            v(0.2, 0.135, 0.026),
            tilt,
        )?;
        for (side, s) in SIDES {
            self.part(
                "stud",
                &format!("hatStud{side}"),
                "piping",
                at(v(s * 0.161, -0.098, -0.056)),
                Vec3::splat(0.021),
                tilt,
            )?;
            for i in 0..2 {
                let k = i as f32;
                self.part(
                    "patch",
                    &format!("wing{side}{i}"),
                    "piping",
                    at(v(s * (0.077 - k * 0.009), -0.168, 0.037 - k * 0.026)),
                    v(0.045 - k * 0.008, 0.011, 0.008),
                    tilt + v(0., -s * 10., s * 22.),
                )?;
            }
        }
        self.part(
            "button",
            "gem",
            "bell",
            at(v(0., -0.181, 0.018)),
            v(0.056, 0.024, 0.064),
            tilt,
        )?;
        self.part(
            "bead",
            "inlay",
            if dark { "ember" } else { "fur" },
            at(v(0., -0.201, 0.018)),
            v(0.036, 0.015, 0.044),
            tilt,
        )?;
        self.part(
            "patch",
            "star",
            "piping",
            at(v(0., -0.217, 0.018)),
            v(0.014, 0.004, 0.014),
            tilt + v(0., 45., 0.),
        )
    }

    fn form(&mut self) -> Res<()> {
        let dark = self.style.eerie;
        let fur = if dark { "night" } else { "fur" };
        let lining = if dark { "fur" } else { "mask" };
        let z = Vec3::ZERO;
        self.joint = "Body".into();
        self.part(
            "head",
            "coat",
            "velvet",
            v(0., 0., 0.718),
            v(0.29, 0.237, 0.351),
            z,
        )?;
        self.part(
            "head",
            "bib",
            "leather",
            v(0., -0.101, 0.712),
            v(0.211, 0.163, 0.29),
            z,
        )?;
        self.part(
            "ring",
            "scarf",
            "scarf",
            v(0., 0., 1.006),
            v(0.27, 0.244, 0.5),
            z,
        )?;
        self.part(
            "round",
            "collar",
            "scarf",
            v(0., 0., 1.012),
            v(0.297, 0.265, 0.109),
            z,
        )?;
        self.part(
            "button",
            "knot",
            "scarf",
            v(-0.233, -0.14, 0.965),
            v(0.102, 0.104, 0.092),
            z,
        )?;
        self.part(
            "button",
            "tail",
            "scarf",
            v(-0.283, -0.173, 0.865),
            v(0.063, 0.066, 0.168),
            v(-12., 18., 15.),
        )?;
        self.part(
            "button",
            "fold",
            "scarf",
            v(-0.367, -0.115, 0.914),
            v(0.062, 0.035, 0.161),
            v(14., 57., 0.),
        )?;
        self.part(
            "button",
            "bell",
            "bell",
            v(0., -0.27, 0.893),
            v(0.086, 0.082, 0.086),
            z,
        )?;
        self.part(
            "ring",
            "band",
            "bell",
            v(0., -0.27, 0.892),
            v(0.083, 0.083, 0.075),
            z,
        )?;
        self.part(
            "bead",
            "bellDot",
            "ink",
            v(0., -0.35, 0.869),
            v(0.015, 0.01, 0.013),
            z,
        )?;
        self.part(
            "stripe",
            "bellSlit",
            "ink",
            v(0., -0.349, 0.883),
            v(0.003, 0.005, 0.017),
            v(-6., 0., 0.),
        )?;
        self.part(
            "stripe",
            "flap",
            "velvet",
            v(0., -0.255, 0.679),
            v(0.016, 0.012, 0.12),
            z,
        )?;
        for i in 0..2 {
            let k = i as f32;
            self.part(
                "stud",
                &format!("button{i}"),
                "piping",
                v(0., -0.268, 0.699 - k * 0.081),
                Vec3::splat(0.018),
                z,
            )?;
        }
        for (side, s) in SIDES {
            self.part(
                "patch",
                &format!("lapel{side}"),
                "velvet",
                v(s * 0.129, -0.223, 0.81),
                v(0.051, 0.027, 0.14),
                v(-18., s * 29., s * 16.),
            )?;
            self.part(
                "patch",
                &format!("seam{side}"),
                "piping",
                v(s * 0.103, -0.259, 0.837),
                v(0.007, 0.006, 0.129),
                v(-18., s * 29., s * 16.),
            )?;
            for i in 0..3 {
                let t = i as f32;
                let p = v(
                    s * (0.146 - t * 0.027),
                    -0.224 + t * t * 0.003,
                    0.679 - 0.065 * t,
                );
                self.part(
                    "bead",
                    &format!("brass{side}{i}"),
                    "bell",
                    p,
                    v(0.03, 0.02, 0.03),
                    z,
                )?;
                self.part(
                    "stud",
                    &format!("notch{side}{i}"),
                    "leather",
                    p - v(0., 0.019, 0.),
                    v(0.015, 0.003, 0.003),
                    v(0., s * 36., 0.),
                )?;
            }
        }
        // Loose fringe follows both knitted tails.
        for i in 0..4 {
            let k = i as f32 - 1.5;
            self.part(
                "stripe",
                &format!("fringe{i}"),
                if i == 1 { "piping" } else { "scarf" },
                v(-0.333 + 0.019 * k, -0.209, 0.702 - k * 0.005),
                v(0.006, 0.011, 0.034),
                v(-10., 18. - 4. * k, 12.),
            )?;
        }
        self.part(
            "sole",
            "keySocket",
            "leather",
            v(0., 0.234, 0.703),
            v(0.099, 0.099, 0.026),
            v(90., 0., 0.),
        )?;
        self.part(
            "ring",
            "keyRim",
            "bell",
            v(0., 0.259, 0.703),
            Vec3::splat(0.075),
            v(90., 0., 0.),
        )?;
        self.part(
            "sole",
            "keyBase",
            "bell",
            v(0., 0.294, 0.703),
            v(0.043, 0.043, 0.128),
            v(90., 0., 0.),
        )?;
        for (side, s) in SIDES {
            self.joint = "Body".into();
            self.part(
                "ring",
                &format!("key{side}"),
                "bell",
                v(0.102 * s, 0.423, 0.703),
                Vec3::splat(0.1),
                v(90., 0., 0.),
            )?;
            let x = s * 0.156;
            self.joint = format!("Leg{side}");
            self.part(
                "button",
                "trouser",
                fur,
                v(x, 0., 0.381),
                v(0.119, 0.115, 0.187),
                z,
            )?;
            self.joint = format!("Boot{side}");
            self.part(
                "sole",
                "sole",
                "ink",
                v(x, -0.056, 0.035),
                v(0.139, 0.191, 0.035),
                z,
            )?;
            self.part(
                "round",
                "shoe",
                "leather",
                v(x, -0.063, 0.098),
                v(0.145, 0.191, 0.094),
                z,
            )?;
            self.part(
                "button",
                "ankle",
                "leather",
                v(x, 0.003, 0.174),
                v(0.126, 0.131, 0.132),
                z,
            )?;
            self.part(
                "ring",
                "cuff",
                "bell",
                v(x, 0.003, 0.236),
                Vec3::splat(0.112),
                z,
            )?;
            self.part(
                "bead",
                "badge",
                "bell",
                v(x, -0.179, 0.166),
                v(0.061, 0.033, 0.018),
                v(18., 0., 0.),
            )?;
            self.part(
                "sole",
                "welt",
                "bell",
                v(x, -0.056, 0.059),
                v(0.147, 0.199, 0.008),
                z,
            )?;
            self.part(
                "patch",
                "buckle",
                "night",
                v(x, -0.179, 0.184),
                v(0.03, 0.014, 0.006),
                v(18., 0., 0.),
            )?;
            self.part(
                "patch",
                "strap",
                "velvet",
                v(x, -0.137, 0.182),
                v(0.092, 0.017, 0.019),
                v(19., 0., 0.),
            )?;
            self.joint = format!("Arm{side}");
            let [shoulder, elbow, wrist] = self.arm(s);
            self.limb(shoulder, elbow, 0.09, "velvet")?;
            self.part("button", "cap", "velvet", shoulder, Vec3::splat(0.113), z)?;
            let center = shoulder + v(s * 0.067, 0., 0.073);
            self.part(
                "sole",
                "epaulet",
                "bell",
                center,
                v(0.094, 0.117, 0.026),
                v(0., s * 27., 0.),
            )?;
            // Pinned rosette and short fringe on the shoulder boards.
            let trim = Quat::from_rotation_y((27. * s).to_radians());
            self.part(
                "bead",
                "shoulderPin",
                "piping",
                center + trim * v(0., 0., 0.026),
                v(0.044, 0.044, 0.014),
                v(0., s * 27., 0.),
            )?;
            for i in 0..6 {
                let angle = (i as f32 - 2.5) * 0.5;
                let offset = v(s * 0.09 * angle.cos(), 0.107 * angle.sin(), -0.047);
                self.part(
                    "patch",
                    &format!("braid{i}"),
                    "bell",
                    center + trim * offset,
                    v(0.012, 0.012, 0.039),
                    v(0., s * 14., 0.),
                )?;
            }
            self.joint = format!("Elbow{side}");
            self.limb(elbow, wrist, 0.078, fur)?;
            self.part("button", "hinge", fur, elbow, Vec3::splat(0.093), z)?;
            self.joint = format!("Hand{side}");
            self.part(
                "button",
                "palm",
                lining,
                wrist - v(0., 0., 0.082),
                v(0.108, 0.11, 0.14),
                z,
            )?;
            self.part(
                "button",
                "wrist",
                "leather",
                wrist,
                v(0.108, 0.107, 0.033),
                z,
            )?;
            self.part("ring", "cuff", "bell", wrist, Vec3::splat(0.113), z)?;
            self.part(
                "sole",
                "sleeveEnd",
                "leather",
                wrist + v(0., 0., 0.032),
                v(0.103, 0.102, 0.027),
                z,
            )?;
            self.part(
                "stud",
                "cuffLink",
                "piping",
                wrist + v(0., -0.101, 0.031),
                Vec3::splat(0.016),
                z,
            )?;
            if s > 0. {
                let ticket = wrist + v(0.158, -0.131, -0.143);
                self.part(
                    "ticket",
                    "pass",
                    "paper",
                    ticket,
                    v(0.174, 0.098, 0.003),
                    v(123., if dark { 25. } else { 10. }, 0.),
                )?;
            }

            self.part(
                "bead",
                "thumb",
                lining,
                wrist
                    + if s > 0. {
                        v(-0.027, -0.118, -0.098)
                    } else {
                        v(s * -0.074, -0.062, -0.093)
                    },
                v(0.061, 0.059, 0.075),
                v(0., s * 32., 0.),
            )?;
            for i in 0..3 {
                let d = i as f32 - 1.;
                self.part(
                    "bead",
                    &format!("finger{i}"),
                    lining,
                    wrist + v(s * d * 0.056, -0.023, -0.159 + 0.022 * d * d),
                    v(0.041, 0.076, if dark { 0.122 } else { 0.073 }),
                    v(0., s * d * -7., 0.),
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
        let ry = d.x.atan2(d.z).to_degrees();
        self.part(
            "button",
            "sleeve",
            material,
            (a + b) * 0.5,
            v(width, width, d.length() * 0.5 + 0.071),
            v(0., ry, 0.),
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
            let arm = format!("Arm{side}");
            let fore = format!("Elbow{side}");
            let leg = format!("Leg{side}");
            joint(&arm, "Body", shoulder)?;
            joint(&fore, &arm, elbow)?;
            joint(&format!("Hand{side}"), &fore, wrist)?;
            joint(&leg, "Root", v(s * 0.156, 0., 0.485))?;
            joint(&format!("Boot{side}"), &leg, v(s * 0.156, 0., 0.202))?;
        }
        let idle = format!("{name}.idle");
        let reach = format!("{name}.reach");
        scene.rig.edit(&["clip", &idle, "2.8", "loop"], &[])?;
        scene.rig.edit(&["clip", &reach, "2", "once"], &[])?;
        for (clip, j, keys) in [
            (&idle, "Body", "0,0,0,0 1.4,0,2,0"),
            (&idle, "Head", "0,2,-6,5 1.1,-3,8,-8 2,0,6,-3"),
            (&idle, "ArmR", "0,0,2,0 1.55,-4,-7,0"),
            (&idle, "ArmL", "0,-1,-3,0 1.45,4,7,0"),
            (
                &reach,
                "Body",
                "0,0,0,0 0.47,-9,0,0 0.92,16,0,0 1.24,13,0,0 2,0,0,0",
            ),
            (
                &reach,
                "Head",
                "0,0,0,0 0.41,-7,12,10 0.86,8,-7,-8 1.3,3,-5,-5 2,0,0,0",
            ),
            (
                &reach,
                "ArmL",
                "0,0,0,0 0.44,24,-15,0 0.92,-82,-6,0 1.28,-79,-6,0 2,0,0,0",
            ),
            (
                &reach,
                "ElbowL",
                "0,0,0,0 0.48,-33,0,0 0.9,-21,0,0 1.3,-17,0,0 2,0,0,0",
            ),
            (
                &reach,
                "HandL",
                "0,0,0,0 0.52,20,0,0 0.94,6,-25,16 1.32,-11,4,9 2,0,0,0",
            ),
            (&reach, "ArmR", "0,0,0,0 0.4,-16,7,0 1,17,23,0 2,0,0,0"),
        ] {
            let bone = format!("{name}.{j}");
            let mut track = vec!["track", clip.as_str(), bone.as_str()];
            track.extend(keys.split_whitespace());
            scene.rig.edit(&track, &[])?;
        }
        scene.rig.edit(&["pack", name, &idle, &reach], &[])
    }
}

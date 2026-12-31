//! Hands that stay at a place through a clip: on a wheel, at the lips, round
//! the front of a rifle that the other hand holds.
use super::*;

const FORM: &str = "reach r|l|both x,y,z|PART [clip=Idle,Walk] [point=x,y,z] [elbow=down|out|up|back] [with=chest|world|JOINT]";

/// Joints of an arm and where its hand takes hold, all at rest.
struct Arm {
    bones: [usize; 3],
    at: [Vec3; 3],
    grip: Vec3,
    /// The way a held thing points.
    along: Vec3,
}
struct Goal {
    /// Hand and tool direction before the clip moves them, and the joint that
    /// carries both.
    at: Vec3,
    point: Option<Vec3>,
    with: Option<usize>,
    pole: Vec3,
}

fn arm(s: &Scene, left: bool, tall: f32) -> Res<Arm> {
    let name = hold::joint(s, left).ok_or("reach needs a person from autorig")?;
    let (rest, parent) = s.rig.layout();
    let hand = s.rig.deform_joint(&name)?;
    let low = parent[hand];
    let up = parent[low];
    if up == 0 || parent[up] == up {
        return Err(format!("reach: {name} has no arm above it"));
    }
    let bones = [up, low, hand];
    let at = bones.map(|j| rest[j]);
    let fist = s.autorig.fists[usize::from(left)];
    let (grip, along) = fist.unwrap_or_else(|| {
        let out = (at[2] - at[1]).normalize_or(Vec3::NEG_Z);
        let ahead = Vec3::NEG_Y.reject_from_normalized(out);
        (at[2] + out * 0.045 * tall, ahead.normalize_or(Vec3::Z))
    });
    Ok(Arm {
        bones,
        at,
        grip,
        along,
    })
}
/// World turns of upper arm, forearm and hand, and how far the hand is off.
fn solve(a: &Arm, goal: &Goal, chest: Quat, carry: Mat4, shoulder: Vec3) -> ([Quat; 3], f32, f32) {
    let [u, l, h] = a.at;
    let (long, short) = (u.distance(l), l.distance(h));
    let (_, spin, _) = carry.to_scale_rotation_translation();
    let to = carry.transform_point3(goal.at);
    let pole = chest * goal.pole;
    let mut turned = [chest; 3];
    let bones = [l - u, h - l, a.grip - h];
    // The hand turns with the arm that is looked for, so go there in steps
    // and keep the best one.
    let mut palm_at = chest * bones[2];
    let mut best = (turned, f32::INFINITY, 0.);
    for i in 0..40 {
        palm_at = palm_at.lerp(turned[2] * bones[2], if i < 12 { 0.5 } else { 0.2 });
        let wrist = to - palm_at;
        let way = wrist - shoulder;
        let d = way
            .length()
            .clamp((long - short).abs() + 0.05 * short, 0.997 * (long + short));
        let dir = way.normalize_or(Vec3::NEG_Y);
        let side = pole
            .reject_from_normalized(dir)
            .normalize_or(dir.any_orthonormal_vector());
        let c = ((long * long + d * d - short * short) / (2. * long * d)).clamp(-1., 1.);
        let elbow = shoulder + dir * (long * c) + side * (long * (1. - c * c).sqrt());
        let hand = shoulder + dir * d;
        let arc = |from: Quat, rest: Vec3, to: Vec3| {
            Quat::from_rotation_arc(from * rest.normalize(), to.normalize_or(Vec3::NEG_Z)) * from
        };
        let upper = arc(chest, l - u, elbow - shoulder);
        let mut fore = arc(upper, h - l, hand - elbow);
        let mut palm = fore;
        let mut over = 0f32;
        if let Some(p) = goal.point {
            // First the forearm turns around itself, then the wrist bends.
            let to = (spin * p).normalize_or(Vec3::Z);
            let f = (hand - elbow).normalize_or(Vec3::NEG_Z);
            let have = (fore * a.along).reject_from_normalized(f);
            // In line with the arm any turn would do: rather palm down.
            let down = chest * Vec3::new(-a.at[2].x.signum(), 0., 0.);
            let flat = (to + 0.35 * down).reject_from_normalized(f);
            let twist = (f.dot(have.cross(flat))).atan2(have.dot(flat));
            let twist = twist.clamp(-2.1, 2.1);
            fore = Quat::from_axis_angle(f, 0.6 * twist) * fore;
            palm = Quat::from_axis_angle(f, 0.4 * twist) * fore;
            let (axis, angle) = Quat::from_rotation_arc(palm * a.along, to).to_axis_angle();
            let most = 85f32.to_radians();
            over = (angle - most).max(0.).to_degrees();
            palm = Quat::from_axis_angle(axis, angle.min(most)) * palm;
        }
        turned = [upper, fore, palm];
        let end = (0..3).fold(shoulder, |p, i| p + turned[i] * bones[i]);
        let off = end.distance(to);
        if off < best.1 {
            best = (turned, off, over);
        }
    }
    best
}
pub(super) fn reach(s: &mut Scene, fields: &[&str]) -> Res<()> {
    let [side, target, rest @ ..] = fields else {
        return Err(FORM.into());
    };
    let sides: &[bool] = match side.to_ascii_lowercase().as_str() {
        "l" | "left" => &[true],
        "r" | "right" => &[false],
        "both" => &[false, true],
        _ => return Err(FORM.into()),
    };
    let mut o = crate::parse::Options::parse(rest, &["clip", "point", "elbow", "with"])?;
    let known = s.rig.clip_names();
    let clips: Vec<String> = match o.take("clip") {
        Some("all") => known.clone(),
        Some(list) => (list.split(','))
            .map(|n| {
                (known.iter().find(|k| k.eq_ignore_ascii_case(n)).cloned())
                    .ok_or_else(|| format!("reach: no clip {n:.40} among {}", known.join(", ")))
            })
            .collect::<Res<_>>()?,
        None => (known.iter())
            .filter(|k| ["Idle", "Walk", "Run"].iter().any(|n| k.ends_with(n)))
            .cloned()
            .collect(),
    };
    if clips.is_empty() {
        return Err("reach works on clips, make them first: moves Idle,Walk".into());
    }
    if s.rig.oriented() {
        return Err("reach needs a skeleton from autorig".into());
    }
    let triple = |v: &str| vec3(&v.split(',').collect::<Vec<_>>());
    let point = o.take("point").map(triple).transpose()?;
    let elbow = o.take("elbow").unwrap_or("down");
    let with = o.take("with");
    // A part is where it is, and goes with what carries it.
    let (at, carrier) = if target.contains(',') && target.split(',').count() == 3 {
        (triple(target)?, None)
    } else {
        let parts = s.selected(target)?;
        let bounds = parts.iter().filter_map(|p| p.1.world_bounds());
        let (lo, hi) = (bounds.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))).ok_or("empty part")?;
        ((lo + hi) / 2., s.rig.rigid_joint(&parts[0].0))
    };
    let (joints, parent) = s.rig.layout();
    let tall = joints.iter().map(|j| j.z).fold(0., f32::max) * 1.1;
    let mut notes = vec![];
    for &left in sides {
        let a = arm(s, left, tall)?;
        let sign = if left { 1. } else { -1. };
        let other = |v: Vec3| match sides.len() == 2 && left {
            true => Vec3::new(-v.x, v.y, v.z),
            false => v,
        };
        let chest = parent[a.bones[0]];
        let with = match with {
            None => Some(carrier.unwrap_or(chest)),
            Some("chest") => Some(chest),
            Some("world") => None,
            Some(name) => Some(s.rig.deform_joint(name)?),
        };
        // Neither hand can follow itself.
        let mut up = with;
        while let Some(j) = up {
            if j == a.bones[0] {
                return Err("reach: this part hangs on the same arm. Name a part of the other hand, or x,y,z".into());
            }
            up = (parent[j] != j && j != 0).then_some(parent[j]);
        }
        let goal = Goal {
            at: if carrier.is_some() { at } else { other(at) },
            point: point.map(other),
            with,
            pole: match elbow {
                "down" => vec3_of(0.35 * sign, 0.35, -1.),
                "out" => vec3_of(sign, 0.2, -0.35),
                "up" => vec3_of(0.7 * sign, 0.2, 1.),
                "back" => vec3_of(0.25 * sign, 1., -0.35),
                _ => return Err("elbow=down|out|up|back".into()),
            },
        };
        let (mut miss, mut over) = (0f32, 0f32);
        for clip in &clips {
            let seconds = s.rig.duration(clip)?;
            let n = ((seconds * 20.).ceil() as usize).clamp(2, 400);
            let mut keys: [Vec<(f32, Quat, Vec3)>; 3] = Default::default();
            for i in 0..=n {
                // The end of a loop is its start.
                let t = seconds * i as f32 / n as f32;
                let at = if i == n && s.rig.looping(clip)? {
                    0.
                } else {
                    t
                };
                let pose = s.rig.compute_transforms(clip, at)?;
                let turn = |j: usize| pose[j].to_scale_rotation_translation().1;
                let body = turn(chest);
                let shoulder = pose[a.bones[0]].transform_point3(a.at[0]);
                let carry = goal.with.map_or(Mat4::IDENTITY, |j| pose[j]);
                let (world, off, bent) = solve(&a, &goal, body, carry, shoulder);
                miss = miss.max(off);
                over = over.max(bent);
                let mut from = body;
                for (k, w) in world.into_iter().enumerate() {
                    keys[k].push((t, (from.inverse() * w).normalize(), Vec3::ZERO));
                    from = w;
                }
            }
            for (track, j) in keys.iter_mut().zip(a.bones) {
                // Neighbors on the same half, so that blends take the short way.
                for i in 1..track.len() {
                    if track[i].1.dot(track[i - 1].1) < 0. {
                        track[i].1 = -track[i].1;
                    }
                }
                moves::thin(track);
                if track.is_empty() {
                    track.push((0., Quat::IDENTITY, Vec3::ZERO));
                }
                s.rig.put_track(clip, j, track)?;
            }
        }
        let who = if left { "left" } else { "right" };
        let mut note = format!("{who} hand in {}", clips.join(", "));
        if miss > 0.012 * tall {
            note += &format!(", {:.0} mm too far away", miss * 1000.);
        }
        if over > 1. {
            note += &format!(", the wrist would bend {over:.0} degrees too far for point=");
        }
        notes.push(note);
    }
    say(format!("reach: {}", notes.join("; ")));
    Ok(())
}
fn vec3_of(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z).normalize()
}

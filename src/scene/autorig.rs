//! A skeleton, weights and clips from the shape of a body. `autorig` finds
//! feet, trunk, head and limbs by itself. `moves` writes clips for that body
//! with feet that stay where they stand.
use super::*;

mod body;
mod cloth;
mod fit;
mod hold;
mod moves;
mod reach;
mod skin;

pub(super) const HELP: &str = "autorig id|prefix* [auto|human|quadruped|bird] [soft=.6] [stiff=auto|on|off] [names=plain|r15] [detail=112] [joint=Name:x,y,z]
moves all|Idle,Walk,Run,Attack,Hit,Jump,Cheer,Death,Fly [speed=1] [stride=1] [energy=1] [prefix=] (look with preview clip:Walk, 8 moments in one picture)
hold BODY r|l PARTS [grip=PART] [at=0..1] [turn=deg] [flip=on] (tool or weapon into a closed hand, body human hands=grip)
reach r|l|both x,y,z|PART [clip=Idle,Walk] [point=x,y,z] [elbow=down|out|up|back] [with=chest|world|JOINT] (after moves: hand stays at a wheel, drum, rifle front. point= where the held thing points)";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum Kind {
    #[default]
    Auto,
    Human,
    Quadruped,
    Bird,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Left,
    Right,
}
#[derive(Clone, Debug)]
struct Leg {
    bones: [usize; 3],
    front: bool,
    side: Side,
    toe: Vec3,
}
/// Which joint does what, for the clips.
#[derive(Clone, Debug, Default)]
struct Plan {
    kind: Kind,
    hips: usize,
    spine: usize,
    chest: usize,
    neck: usize,
    head: usize,
    legs: Vec<Leg>,
    arms: Vec<[usize; 3]>,
    wings: Vec<[usize; 3]>,
    tail: Vec<usize>,
    ears: Vec<usize>,
    /// Hip to ankle.
    leg: f32,
    tall: f32,
    /// Degrees that hanging arms keep from the body, 0 for arms that stay
    /// as they are modeled.
    hang: f32,
    /// Half the thickness of the trunk.
    girth: f32,
    /// 0 for slim legs, 1 for the pillars of an elephant.
    heft: f32,
}
#[derive(Clone, Debug, Default)]
pub(super) struct State {
    plan: Option<Plan>,
    names: Vec<String>,
    /// Tools in a hand, true for the left one.
    held: Vec<(String, bool)>,
    /// Middle and direction of the opening of the right and the left fist.
    fists: [Option<(Vec3, Vec3)>; 2],
}

pub(super) fn query(_: &Scene, _: &[&str]) -> Res<Option<String>> {
    Ok(None)
}

pub(super) fn edit(s: &mut Scene, fields: &[&str], _: &Path) -> Res<bool> {
    match fields {
        ["autorig", id, "vacate"] => vacate(s, id)?,
        ["autorig", selector, rest @ ..] => rig(s, selector, rest)?,
        ["moves", list, rest @ ..] => animate(s, list, rest)?,
        ["hold", rest @ ..] => hold::hold(s, rest)?,
        ["reach", rest @ ..] => reach::reach(s, rest)?,
        _ => return Ok(false),
    }
    Ok(true)
}

/// The clips of a body that came with joints of its own, like an insect.
pub(super) fn own_clips(s: &Scene) -> Option<Vec<String>> {
    let own = s.autorig.plan.is_none().then(|| s.rig.clip_names());
    own.filter(|clips| !clips.is_empty())
}
/// `autorig ID vacate`, written by `body`: a new body comes in place of this one. Its parts go, and the
/// joints that came with it.
fn vacate(s: &mut Scene, id: &str) -> Res<()> {
    let (head, own) = (format!("{id}."), own_clips(s).is_some());
    let mine = |k: &str| k == id || k.starts_with(&head);
    let mut old: Vec<String> = s.objects.keys().filter(|k| mine(k)).cloned().collect();
    old.sort_by_key(|k| !s.linked.contains_key(k));
    let bound = |s: &Scene| s.objects.keys().filter(|k| s.rig.is_bound(k)).count();
    if own && (bound(s) == 0 || old.iter().any(|k| s.rig.is_bound(k))) {
        let mut free = s.rig.hung();
        free.retain(|(k, _)| !mine(k) && s.objects.contains_key(k));
        s.rig = Default::default();
        s.playback = None;
        if !free.is_empty() {
            let all: Vec<_> = free.iter().map(|(k, j)| format!("bind {k} {j}")).collect();
            say(format!(
                "{id} is built anew, its joints as well. Hung on them before: {}",
                all.join(";")
            ));
        }
    }
    if !old.is_empty() {
        say(format!(
            "{id} was there, the new body takes its place ({} parts)",
            old.len()
        ));
    }
    for k in &old {
        s.attachments.remove(k);
        s.remove(k)?;
    }
    Ok(())
}
fn rig(s: &mut Scene, selector: &str, rest: &[&str]) -> Res<()> {
    if let Some(clips) = own_clips(s) {
        say(format!(
            "autorig: this body came with its joints and the clips {}, nothing to do. swing adds to them",
            clips.join(", ")
        ));
        return Ok(());
    }
    let (kind, rest) = match rest {
        [k, rest @ ..] if !k.contains('=') => (
            match *k {
                "auto" => Kind::Auto,
                "human" | "biped" => Kind::Human,
                "quadruped" => Kind::Quadruped,
                "bird" => Kind::Bird,
                _ => return Err("autorig kind must be auto, human, quadruped or bird".into()),
            },
            rest,
        ),
        _ => (Kind::Auto, rest),
    };
    let mut fixes = BTreeMap::new();
    let mut plain = vec![];
    for f in rest {
        if let Some(v) = f.strip_prefix("joint=") {
            let (name, at) = v.split_once(':').ok_or("expected joint=Name:x,y,z")?;
            let at = vec3(&at.split(',').collect::<Vec<_>>())?;
            fixes.insert(name.to_owned(), at);
        } else {
            plain.push(*f);
        }
    }
    let mut o = crate::parse::Options::parse(&plain, &["soft", "stiff", "names", "detail"])?;
    let soft = o.number("soft", 0.05, 3.)?.unwrap_or(0.6);
    let detail = o.count("detail", 48, 200)?.unwrap_or(112);
    let stiff = match o.take("stiff") {
        None | Some("auto") => None,
        Some("on") => Some(true),
        Some("off") => Some(false),
        _ => return Err("stiff=auto|on|off".into()),
    };
    let r15 = match o.take("names") {
        None | Some("plain") => false,
        Some("r15") => true,
        _ => return Err("names=plain|r15".into()),
    };
    let ids = s.select(selector)?;
    let mut items = s.selected(selector)?;
    // What a hand holds does not shape the body.
    let mut held = s.autorig.held.clone();
    held.retain(|h| s.objects.contains_key(&h.0));
    items.retain(|i| held.iter().all(|h| h.0 != i.0));
    // An earlier automatic rig of the same parts is replaced.
    let mut hung = vec![];
    let mut extras = vec![];
    if !s.rig.is_empty() {
        if !s.autorig.names.is_empty() && s.rig.same_joints(&s.autorig.names) {
            hung = s.rig.hung();
            hung.retain(|(id, _)| items.iter().all(|i| i.0 != *id));
            extras = s.rig.extras(&s.autorig.names);
            s.rig.drop_skeleton();
        } else {
            return Err("a skeleton exists already, autorig needs an empty rig".into());
        }
    }
    // Fur and hair are cards. They follow the body and do not shape it.
    let card = |d: &Draw| d.mat.finish.as_ref().is_some_and(|f| f.holed());
    let solid = items.iter().filter(|(_, d)| !card(d));
    let mut draws: Vec<Draw> = solid.map(|(_, d)| d.clone()).collect();
    if draws.is_empty() {
        draws = items.iter().map(|(_, d)| d.clone()).collect();
    }
    crate::operation::stage("autorig");
    let mut hem = None;
    if kind != Kind::Quadruped {
        let worn: Vec<_> = items.iter().filter(|(_, d)| !card(d)).cloned().collect();
        let bare = figure(s, &worn);
        hem = cloth::Hem::find(&worn, bare.as_deref());
        if let Some(hem) = &hem {
            draws = worn.iter().map(|(id, d)| hem.lifted(id, d)).collect();
        }
        if let Some(whole) = bare {
            draws = whole;
        }
    }
    let mut b = body::Body::new(&draws, detail)?;
    let mut fitted = fit::fit(&b, kind);
    if fitted.is_err() {
        // What hides the legs or moves the middle follows the body all the same.
        let calm = without_strays(&draws);
        for bare in [calm.clone(), without_skirts(&calm)] {
            if bare.is_empty() || bare.len() == draws.len() {
                continue;
            }
            let body = body::Body::new(&bare, detail)?;
            let again = fit::fit(&body, kind);
            if again.is_ok() {
                (b, fitted) = (body, again);
                break;
            }
        }
    }
    let fit::Fitted {
        mut plan,
        mut bones,
        notes,
    } = fitted?;
    for (name, at) in &fixes {
        let j = bones
            .iter_mut()
            .find(|b| b.name == *name || b.name.strip_suffix('1') == Some(name))
            .ok_or_else(|| format!("autorig made no joint {name}"))?;
        j.at = *at;
    }
    if r15 {
        if plan.kind != Kind::Human {
            return Err("names=r15 needs a human body".into());
        }
        // R15 bends once in the waist and once in the neck.
        let (chest, spine) = (plan.chest, plan.spine);
        fold(&mut plan, &mut bones, chest, spine);
        let (head, neck) = (plan.head, plan.neck);
        fold(&mut plan, &mut bones, head, neck);
        for b in &mut bones {
            let (stem, side) = match b.name.split_once('_') {
                Some((s, "L")) => (s.to_owned(), "Left"),
                Some((s, "R")) => (s.to_owned(), "Right"),
                _ => (b.name.clone(), ""),
            };
            b.name = match (stem.as_str(), side) {
                ("Root", _) => "HumanoidRootPart".into(),
                ("Hips", _) => "LowerTorso".into(),
                ("Spine", _) => "UpperTorso".into(),
                ("Neck", _) => "Head".into(),
                (s, side) => format!("{side}{s}"),
            };
        }
    }
    let hem = hem.and_then(|mut h| h.joints(&plan, &bones).then_some(h));
    let limbs: Vec<skin::Limb> = (plan.arms.iter().map(|a| (*a, true)))
        .chain(plan.legs.iter().map(|l| (l.bones, false)))
        .map(|(ids, arm)| skin::Limb::new(&bones, ids, arm))
        .collect();
    let shares = skin::shares(&b, &bones, soft);
    let origin = bones[0].at;
    for (i, j) in bones.iter().enumerate() {
        let at = j.at - if i == 0 { origin } else { Vec3::ZERO };
        let text = at.to_array().map(|v| format!("{v:.5}"));
        let parent = if i == 0 { "-" } else { &bones[j.parent].name };
        s.rig.edit(
            &["joint", &j.name, parent, &text[0], &text[1], &text[2]],
            &ids,
        )?;
    }
    let (mut hard, mut smooth) = (0, 0);
    for (id, d) in &items {
        let painted = if card(d) {
            shares.root(&b, d)
        } else {
            let hem = hem.as_ref().filter(|h| h.holds(id, d));
            shares.paint(&b, (id, d), stiff, &limbs, hem)
        };
        match painted {
            skin::Painted::Stiff(j) => {
                s.rig.edit(&["bind", id, &bones[j].name], &ids)?;
                hard += 1;
            }
            skin::Painted::Soft(w) => {
                s.rig.set_surface_weights(id, d, &w)?;
                smooth += 1;
            }
        }
    }
    // Hats and buckles that hung on a joint hang there again.
    let mut lost = vec![];
    hung.retain(|h| held.iter().all(|k| k.0 != h.0));
    for (id, joint) in &hung {
        if bones.iter().any(|b| b.name == *joint) {
            s.rig.edit(&["bind", id, joint], std::slice::from_ref(id))?;
        } else {
            lost.push(id.as_str());
        }
    }
    let mut note = format!(
        "autorig {} {} joints, {} legs",
        match plan.kind {
            Kind::Quadruped => "quadruped",
            Kind::Bird => "bird",
            _ => "human",
        },
        bones.len(),
        plan.legs.len()
    );
    for (n, what) in [
        (plan.arms.len(), "arms"),
        (plan.wings.len(), "wings"),
        (plan.ears.len(), "ears"),
        (plan.tail.len(), "tail joints"),
    ] {
        if n > 0 {
            note += &format!(", {n} {what}");
        }
    }
    note += &format!(". {smooth} soft parts, {hard} stiff");
    if !extras.is_empty() {
        note += &format!(
            ". The new skeleton replaced the old one with its clips. Add again: joints {}",
            extras.join(",")
        );
    }
    if !lost.is_empty() {
        note += &format!(". Loose now: {}", lost.join(","));
    }
    for n in notes {
        note += &format!(". Check: {n}");
    }
    say(note);
    s.autorig = Arc::new(State {
        names: bones.iter().map(|b| b.name.clone()).collect(),
        plan: Some(plan),
        held: held.clone(),
        fists: s.autorig.fists,
    });
    for (id, left) in &held {
        if let Some(hand) = hold::joint(s, *left) {
            s.rig.edit(&["bind", id, &hand], std::slice::from_ref(id))?;
        }
    }
    Ok(())
}

fn reach<'a>(all: impl Iterator<Item = &'a Draw>) -> (Vec3, Vec3) {
    all.filter_map(Draw::world_bounds)
        .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
        .unwrap_or_default()
}
/// The body as it was before clothes went over it, when that is known, with
/// the tail or wings it may have.
fn figure(s: &Scene, items: &[(String, Draw)]) -> Option<Vec<Draw>> {
    let tall = |d: &[Draw]| {
        let (lo, hi) = reach(d.iter());
        hi.z - lo.z
    };
    let whole: Vec<Draw> = (items.iter())
        .filter_map(|(id, d)| {
            if let Some(mesh) = s.figure(id, &d.mesh) {
                return Some(Draw {
                    mesh: mesh.clone(),
                    ..d.clone()
                });
            }
            let part = id.rsplit('.').next().unwrap_or_default();
            ["tail", "wing"]
                .iter()
                .any(|w| part.starts_with(w))
                .then(|| d.clone())
        })
        .collect();
    let all: Vec<Draw> = items.iter().map(|i| i.1.clone()).collect();
    (tall(&whole) > 0.6 * tall(&all)).then_some(whole)
}
/// Without small parts that lie outside everything else, like a lost button.
fn without_strays(draws: &[Draw]) -> Vec<Draw> {
    let size = |d: &Draw| {
        let (a, b) = d.world_bounds().unwrap_or_default();
        (b - a).length()
    };
    let (lo, hi) = reach(draws.iter());
    let small = 0.08 * (hi - lo).length();
    let (lo, hi) = reach(draws.iter().filter(|d| size(d) > small));
    let near = Vec3::splat(0.02 * (hi - lo).length());
    let inside = |d: &Draw| {
        d.world_bounds()
            .is_some_and(|(a, b)| a.cmpge(lo - near).all() && b.cmple(hi + near).all())
    };
    let kept = draws.iter().filter(|d| size(d) > small || inside(d));
    kept.cloned().collect()
}
/// Without coats and skirts that hang around both legs.
fn without_skirts(draws: &[Draw]) -> Vec<Draw> {
    let (lo, hi) = reach(draws.iter());
    let (mid, tall) = ((lo.x + hi.x) * 0.5, (hi.z - lo.z).max(1e-9));
    let hangs = |d: &Draw| {
        d.world_bounds().is_some_and(|(a, b)| {
            a.x < mid && b.x > mid && (0.03..0.42).contains(&((a.z - lo.z) / tall))
        })
    };
    draws.iter().filter(|d| !hangs(d)).cloned().collect()
}
/// Take a joint out and hand its work and its children to its parent.
fn fold(plan: &mut Plan, bones: &mut Vec<fit::Bone>, out: usize, into: usize) {
    let end = bones[out].tip.or(Some(bones[out].at));
    bones[into].tip = end;
    bones.remove(out);
    let to = |j: &mut usize| {
        *j = match (*j).cmp(&out) {
            std::cmp::Ordering::Equal => into,
            std::cmp::Ordering::Greater => *j - 1,
            _ => *j,
        }
    };
    bones.iter_mut().for_each(|b| to(&mut b.parent));
    let Plan {
        hips,
        spine,
        chest,
        neck,
        head,
        legs,
        arms,
        wings,
        tail,
        ears,
        ..
    } = plan;
    [hips, spine, chest, neck, head].into_iter().for_each(to);
    legs.iter_mut().flat_map(|l| &mut l.bones).for_each(to);
    arms.iter_mut().chain(wings).flatten().for_each(to);
    tail.iter_mut().chain(ears).for_each(to);
}

fn animate(s: &mut Scene, list: &str, rest: &[&str]) -> Res<()> {
    let mut o = crate::parse::Options::parse(rest, &["speed", "stride", "energy", "prefix"])?;
    let speed = o.number("speed", 0.1, 5.)?.unwrap_or(1.);
    let stride = o.number("stride", 0.2, 2.)?.unwrap_or(1.);
    let energy = o.number("energy", 0., 2.)?.unwrap_or(1.);
    let prefix = o.take("prefix").unwrap_or("");
    if let Some(clips) = own_clips(s) {
        let known = |n: &str| clips.iter().any(|c| c.eq_ignore_ascii_case(n));
        let more = list.split(',').find(|n| *n != "all" && !known(n));
        let clips = clips.join(", ");
        if let Some(n) = more {
            return Err(format!(
                "this body came with the clips {clips}. Make {n:.32} with clip and swing or track"
            ));
        }
        say(format!("moves: {clips} are there already"));
        return Ok(());
    }
    let state = s.autorig.clone();
    let plan = match &state.plan {
        Some(p) if s.rig.same_joints(&state.names) => p,
        _ => return Err("moves needs a body from autorig".into()),
    };
    let names: Vec<&str> = if list == "all" {
        moves::NAMES
            .into_iter()
            .filter(|n| *n != "Fly" || !plan.wings.is_empty())
            .collect()
    } else {
        list.split(',')
            .map(|n| {
                moves::NAMES
                    .into_iter()
                    .find(|m| m.eq_ignore_ascii_case(n))
                    .ok_or_else(|| {
                        format!(
                            "unknown move {n:.32}, choose from {}",
                            moves::NAMES.join(", ")
                        )
                    })
            })
            .collect::<Res<_>>()?
    };
    let (rest, parent) = s.rig.layout();
    let actor = moves::Actor::new(plan, rest, parent, energy, stride);
    let mut notes = vec![];
    for n in &names {
        let c = actor.clip(n, speed)?;
        s.rig
            .put_clip(&format!("{prefix}{n}"), c.seconds, c.looping, c.tracks)?;
        if *n == "Death" {
            settle(s, &format!("{prefix}{n}"), c.seconds)?;
        }
        notes.push(c.note);
    }
    let shown: Vec<String> = names.iter().map(|n| format!("{prefix}{n}")).collect();
    say(format!(
        "moves {}. preview clip:{} shows them",
        notes.join(". "),
        shown[..shown.len().min(6)].join(",")
    ));
    Ok(())
}

/// Bring a fallen body to rest on the ground it stood on. A few points of an
/// ear or a claw may sink in.
fn settle(s: &mut Scene, clip: &str, end: f32) -> Res<()> {
    let draws: Vec<_> = s
        .draws()
        .into_iter()
        .filter(|d| s.rig.is_bound(&d.0))
        .collect();
    let low = |list: &[(String, Draw)], share: f32| {
        let mut z: Vec<f32> = list
            .iter()
            .flat_map(|(_, d)| {
                let m = d.matrix;
                let p = d.mesh.positions.iter();
                p.map(move |v| m.transform_point3(Vec3::from(*v)).z)
            })
            .collect();
        z.sort_by(f32::total_cmp);
        z.get((z.len() as f32 * share) as usize).copied()
    };
    let posed = s.rig.pose_exact(&draws, clip, end)?;
    if let (Some(a), Some(b)) = (low(&draws, 0.), low(&posed, 0.02)) {
        s.rig.raise(clip, a - b, 0.22 * end, 0.45 * end)?;
    }
    Ok(())
}

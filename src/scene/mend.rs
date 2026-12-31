//! Second look at a batch that failed. Mistakes with one sensible answer are
//! put right and named. Every other independent mistake is reported at once,
//! so a client corrects them together and never resends the rest.
use super::*;
use glam::{Vec2, vec2};
use std::time::{Duration, Instant};

const REPORTED: usize = 8;
const NO_COMMAND: &str = " is no command, skipped";
const PATIENCE: Duration = Duration::from_millis(1500);

/// Commands of a batch as the client counts them. A block with its body is one.
pub(crate) fn commands(code: &str) -> impl Iterator<Item = &str> {
    let whole = |text| script::Piece { text, block: false };
    let pieces = if script::nested(code) {
        script::split(code)
    } else {
        vec![whole(code)]
    };
    pieces.into_iter().flat_map(|p| {
        let (block, plain) = if p.block { (p.text, "") } else { ("", p.text) };
        let plain = (plain.lines()).flat_map(|line| line.split("//").next().unwrap().split(';'));
        std::iter::once(block)
            .chain(plain)
            .map(str::trim)
            .filter(|c| !c.is_empty())
    })
}
/// Whether this piece of text goes on with the formula or drawing before it.
fn goes_on(before: &str, piece: &str) -> bool {
    let mut words = before.split_whitespace();
    let mut verb = words.next().unwrap_or_default();
    if verb == "resume" {
        // The token, then the first number.
        verb = words.nth(1).unwrap_or_default();
    }
    if matches!(verb, "start" | "trial") || verb.starts_with('#') {
        verb = words.next().unwrap_or_default();
    }
    let assigns = || {
        // name=.. or name(a,b)=.. or float name = ..
        let eq = piece
            .find('=')
            .filter(|&i| !piece[i + 1..].starts_with('='));
        eq.is_some_and(|i| {
            let left = piece[..i].trim_end_matches(['+', '-', '*', '/']).trim_end();
            let name = left.split_once('(').map_or(left, |(name, _)| name);
            let mut words = name.split_whitespace();
            let kinds = ["float", "vec2", "vec3", "const"];
            let last = words.next_back().unwrap_or_default();
            !last.is_empty()
                && last.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
                && words.all(|w| kinds.contains(&w))
        })
    };
    match verb {
        "shader" => {
            let count = |c: char| before.matches(c).count();
            count('(') > count(')')
                || before.ends_with(['+', '-', '*', '/', ',', '=', '?', ':', '<', '>', '&', '|'])
                || piece.starts_with(['+', '-', '*', '/', ',', '?', ':', ')', '&', '|', '<', '>'])
                || assigns()
        }
        "print" => {
            let open = before.rfind('<');
            // Inside a tag, or some element still waits for its end.
            open.is_some_and(|i| !before[i..].contains('>'))
                || {
                    let tags = before.matches('<').count();
                    let ends = before.matches("</").count();
                    let single = before.matches("/>").count() + before.matches("<!").count();
                    tags > 2 * ends + single + before.matches("<?").count()
                }
                || piece.starts_with('<')
                || assigns()
        }
        _ => false,
    }
}
/// Formulas and drawings written over several lines, or with semicolons of
/// their own, brought to the one line a command is.
pub(crate) fn joined(code: &str) -> std::borrow::Cow<'_, str> {
    let Some(code) = script::tidied(code) else {
        return lines(code);
    };
    if !script::nested(&code) {
        return lines(&code).into_owned().into();
    }
    script::folded(&code, |plain| {
        // A body becomes one line, where a comment would swallow the rest.
        let plain = plain.lines().map(|l| l.split("//").next().unwrap());
        lines(&plain.collect::<Vec<_>>().join("\n")).into_owned()
    })
    .into()
}
fn lines(code: &str) -> std::borrow::Cow<'_, str> {
    use std::borrow::Cow;
    if !code.contains("shader ") && !code.contains("print ") {
        return Cow::Borrowed(code);
    }
    // The address of the SVG name space looks like a comment.
    let mut clean = code.to_owned();
    while let Some(at) = clean.find("xmlns") {
        let q = |s: &str| s.find(['"', '\'']);
        let Some(a) = q(&clean[at..]).map(|i| at + i + 1) else {
            break;
        };
        let Some(b) = q(&clean[a..]).map(|i| a + i + 1) else {
            break;
        };
        clean.replace_range(at..b, "");
    }
    let mut out: Vec<String> = vec![];
    let mut changed = clean.len() != code.len();
    for line in clean.lines() {
        let line = line.split("//").next().unwrap();
        for (i, piece) in line.split(';').enumerate() {
            let text = piece.trim();
            let on = out.last().is_some_and(|b| goes_on(b, text));
            if on && (i > 0 || !text.is_empty()) {
                let last = out.last_mut().unwrap();
                let drawing = last.contains('<') && !last.contains("shader ");
                // A semicolon inside a drawing is kept as a backtick.
                last.push_str(if i == 0 {
                    " "
                } else if drawing {
                    "`"
                } else {
                    " "
                });
                // Words around it keep their spaces.
                last.push_str(if drawing { piece } else { text });
                changed = true;
            } else if !text.is_empty() {
                out.push(text.to_owned());
            }
        }
    }
    if changed {
        Cow::Owned(out.join("\n"))
    } else {
        Cow::Borrowed(code)
    }
}
/// A batch after its first commands.
#[derive(Clone)]
pub(crate) struct Mark {
    /// How many commands it has behind it.
    pub done: usize,
    next: Option<Scene>,
    log: String,
    result: String,
    notes: Vec<String>,
    /// Work since the mark before.
    cost: Duration,
}
/// Places to go on from after a mistake, so what took long is done once.
pub(crate) struct Trail {
    marks: Vec<Mark>,
    since: Instant,
}
impl Trail {
    const APART: Duration = Duration::from_millis(60);
    const MOST: usize = 5;
    const PICTURES: usize = 384 << 20;

    fn new(marks: Vec<Mark>) -> Self {
        let since = Instant::now();
        Self { marks, since }
    }
    /// Remember this state if it took a while to get here.
    pub(super) fn offer(&mut self, run: &Run, done: usize, notes: &[String]) {
        if self.since.elapsed() >= Self::APART {
            self.set(run, done, notes);
        }
    }
    fn set(&mut self, run: &Run, done: usize, notes: &[String]) {
        if self.marks.last().is_some_and(|m| m.done == done) {
            return;
        }
        self.marks.push(Mark {
            done,
            next: run.next.clone(),
            log: run.log.clone(),
            result: run.result.clone(),
            notes: notes.to_vec(),
            cost: self.since.elapsed(),
        });
        while self.marks.len() > 1
            && (self.marks.len() > Self::MOST || self.pictures() > Self::PICTURES)
        {
            // Without the cheapest, the next one starts further back.
            let last = self.marks.len() - 1;
            let at = (0..last).min_by_key(|&i| self.marks[i + 1].cost).unwrap();
            let gone = self.marks.remove(at);
            self.marks[at].cost += gone.cost;
        }
        self.since = Instant::now();
    }
    fn pictures(&self) -> usize {
        let mut seen = std::collections::HashSet::new();
        let all = self.marks.iter().filter_map(|m| m.next.as_ref());
        all.flat_map(Scene::surfaces)
            .filter(|t| seen.insert(Arc::as_ptr(t)))
            .map(|t| t.rgb.len())
            .sum()
    }
}
/// What remains wrong, by command number, and what the rest had painted.
#[derive(Default)]
pub(crate) struct Mistakes {
    pub list: Vec<(usize, String)>,
    pub baked: Surfaces,
    /// States before the first mistake.
    pub marks: Vec<Mark>,
    /// Where the commands come from.
    pub script: Option<script::Script>,
}

impl Scene {
    /// Like `batch`, with repairs. The third text names them. With marks of an
    /// earlier try, it goes on from the last one.
    pub(crate) fn lenient(
        &self,
        code: &str,
        dir: &Path,
        wrong: &mut Mistakes,
        marks: Vec<Mark>,
    ) -> Res<(Option<Self>, String, String)> {
        let mistakes = &mut wrong.list;
        let script = wrong.script.as_ref();
        // Commands that fail in more rounds of the same loop.
        let mut more: HashMap<usize, usize> = HashMap::new();
        let mut trail = Trail::new(marks);
        let mut run = Run::new(code, true);
        let mut bad = 0;
        let mut known = None;
        if trail.marks.is_empty() {
            match self.evaluate(&mut run, code, dir, Some(&mut trail)) {
                Ok(()) => return self.settle(run, code),
                Err(Stop::Whole(why)) => return Err(why),
                Err(Stop::At(count, _, fault)) => (bad, known) = (count, Some(fault)),
            }
            wrong.baked = run.next.as_ref().map_or(Vec::new(), Self::surfaces);
            // The failed command may have left its work half done.
            run = Run::new(code, true);
        }
        crate::operation::stage("mend");
        let mut notes: Vec<String> = Vec::new();
        let mut done = 0;
        if let Some(mark) = trail.marks.last().cloned() {
            (run.next, run.log, run.result) = (mark.next, mark.log, mark.result);
            (notes, done) = (mark.notes, mark.done);
        }
        trail.since = Instant::now();
        let mut spoiled: Vec<String> = Vec::new();
        let mut since = None;
        for (i, cmd) in commands(code).enumerate().skip(done) {
            let count = i + 1;
            if count > MAX_COMMANDS {
                return Err("too many commands".into());
            }
            if count % 32 == 1 {
                crate::operation::checkpoint()?;
            }
            if mistakes.is_empty() {
                trail.offer(&run, i, &notes);
            }
            let fields: Vec<_> = cmd.split_whitespace().collect();
            let tried = if count < bad {
                self.step(&mut run, cmd, &fields, dir, || None)
            } else {
                let known = known.take_if(|_| count == bad);
                self.careful(&mut run, cmd, dir, &mut notes, known)
            };
            let Err(fault) = tried else { continue };
            if mistakes.is_empty() {
                trail.set(&run, i, &notes);
            }
            // A question without an answer is no reason to lose the edits.
            let guard = fields[0] == "require"
                || fields[0].ends_with("check")
                || fields.contains(&"strict");
            if fault.query && !guard && run.next.is_some() {
                if mistakes.is_empty() {
                    let gap = if run.result.is_empty() { "" } else { "\n" };
                    run.result += &format!("{gap}{cmd:.70}: {:.420}", fault.why);
                }
                continue;
            }
            let lost = |field: &&str| {
                field
                    .split([',', '=', ':', '@'])
                    .any(|part| spoiled.iter().any(|name| related(part, name)))
            };
            // Later checks and commands that use a missing part follow from
            // an earlier mistake.
            let site = |count| script.map_or(count, |s| s.site(count));
            if mistakes.iter().any(|m| site(m.0) == site(count)) {
                *more.entry(site(count)).or_default() += 1;
            } else if mistakes.is_empty() || !fault.query && !fields[1..].iter().any(lost) {
                mistakes.push((
                    count,
                    format!("command {count} ({cmd:.70}): {:.420}", fault.why),
                ));
            }
            let makes = matches!(
                fields[0],
                "copy" | "link" | "mirror" | "pattern" | "boolean" | "patharray" | "radial"
            );
            spoiled.extend(
                fields[1..]
                    .iter()
                    .take(1 + usize::from(makes))
                    .map(|s| s.to_string()),
            );
            let since = since.get_or_insert_with(Instant::now);
            if mistakes.len() >= REPORTED || since.elapsed() > PATIENCE {
                break;
            }
        }
        if !mistakes.is_empty() {
            wrong.baked = run.next.as_ref().map_or(Vec::new(), Self::surfaces);
            // A picture read from a file may have changed by the next try.
            if !crate::session::assets::touched() {
                wrong.marks = trail.marks;
            }
            let line = |(count, line): &(usize, String)| {
                let Some(script) = script else {
                    return line.clone();
                };
                let line = script.told(line);
                match more.get(&script.site(*count)) {
                    Some(n) => format!("{line} (and {n} more like it)"),
                    None => line,
                }
            };
            let lines: Vec<_> = mistakes.iter().map(line).collect();
            return Err(lines.join("\n"));
        }
        // Skipping a word is fine beside real work, alone it is a mistake.
        if run.log.is_empty()
            && run.result.is_empty()
            && let Some(word) = notes.iter().find(|n| n.ends_with(NO_COMMAND))
        {
            let word = word.trim_end_matches(NO_COMMAND);
            return Err(format!("{word} is no command, help lists all"));
        }
        let (next, log, mut result) = self.settle(run, code)?;
        if !notes.is_empty() {
            let notes = summed(notes);
            result += if result.is_empty() { "" } else { "\n" };
            result += &format!("mended: {}", notes.join(". "));
        }
        Ok((next, log, result))
    }
    /// A part of an earlier batch that is made again under its name takes the
    /// place of the old one. Twice in one batch is a mistake to report, but at
    /// the very same place it is a correction.
    fn anew(
        &self,
        now: &Scene,
        f: &[&str],
        why: &str,
        tries: usize,
    ) -> Option<(Vec<String>, String)> {
        let [_, id, rest @ ..] = f else { return None };
        if tries != 1 || why != format!("{id} exists, use reshape or a new id") {
            return None;
        }
        let there = now.objects.get(*id)?;
        let old = self.objects.get(*id);
        let same = old.is_some_and(|old| Arc::ptr_eq(&old.mesh, &there.mesh));
        let place = rest.iter().find_map(|a| a.strip_prefix('@'));
        let place = place.and_then(|p| vec3(&p.split(',').collect::<Vec<_>>()).ok());
        let twice = place.is_some_and(|p| p != Vec3::ZERO && p.abs_diff_eq(there.position, 1e-5));
        let note = match (same, twice) {
            (true, _) => format!("made anew {id}"),
            (_, true) => format!("{id} was written twice at one place, the later one counts"),
            _ => return None,
        };
        Some((vec![format!("delete {id}"), f.join(" ")], note))
    }
    /// Run one command and repair it if there is a single sensible way. What is
    /// known to be wrong with it saves the first try.
    fn careful(
        &self,
        run: &mut Run,
        cmd: &str,
        dir: &Path,
        notes: &mut Vec<String>,
        mut known: Option<Fault>,
    ) -> Result<(), Fault> {
        let start = (run.next.clone(), run.log.len(), run.result.len());
        let mut todo = vec![cmd.to_owned()];
        let mut failures: HashMap<String, usize> = HashMap::new();
        let mut found = Vec::new();
        while let Some(cmd) = todo.pop() {
            let before = (run.next.clone(), run.log.len(), run.result.len());
            let fields: Vec<_> = cmd.split_whitespace().collect();
            let tried = match known.take() {
                Some(fault) => Err(fault),
                None => self.step(run, &cmd, &fields, dir, || None),
            };
            let Err(fault) = tried else { continue };
            let back = |run: &mut Run, to: (Option<Scene>, usize, usize)| {
                run.next = to.0;
                run.log.truncate(to.1);
                run.result.truncate(to.2);
            };
            back(run, before);
            let tries = failures.entry(cmd.clone()).or_default();
            *tries += 1;
            let scene = run.next.as_ref().unwrap_or(self);
            let fix = (*tries < 64)
                .then(|| {
                    self.anew(scene, &fields, &fault.why, *tries)
                        .or_else(|| repair(scene, &fields, &fault.why, *tries))
                })
                .flatten();
            let Some((commands, note)) = fix else {
                back(run, start);
                return Err(fault);
            };
            if !note.is_empty() && !found.contains(&note) {
                found.push(note);
            }
            todo.extend(commands.into_iter().rev());
        }
        for note in found {
            if !notes.contains(&note) {
                notes.push(note);
            }
        }
        Ok(())
    }
}
/// One note for all copies that got their own shape.
fn summed(notes: Vec<String>) -> Vec<String> {
    const TAIL: &str = ", it keeps its shape";
    let (anew, notes): (Vec<_>, Vec<_>) =
        (notes.into_iter()).partition(|n| n.starts_with("made anew "));
    let (free, mut rest): (Vec<_>, Vec<_>) = notes
        .into_iter()
        .partition(|n| n.starts_with("unlinked ") && n.ends_with(TAIL));
    if let Some(first) = anew.first() {
        let more = match anew.len() - 1 {
            0 => String::new(),
            n => format!(" and {n} more"),
        };
        rest.push(format!("{first}{more}, the old part is gone"));
    }
    if let [first, .., last] = &free[..] {
        let name = |n: &str| n["unlinked ".len()..n.len() - TAIL.len()].to_owned();
        rest.push(format!(
            "unlinked {} parts, {} to {}, they keep their shape",
            free.len(),
            name(first),
            name(last)
        ));
    } else {
        rest.extend(free);
    }
    rest
}
/// Earlier commands about the parts of the failed ones, with their numbers, so
/// a client can correct the right one without counting.
pub(crate) fn earlier(commands: &[String], failed: &[usize]) -> String {
    let names = |cmd: &str| -> Vec<String> {
        cmd.split_whitespace()
            .skip(1)
            .flat_map(|f| f.split([',', '=', ':', '@']))
            .filter(|n| n.starts_with(|c: char| c.is_ascii_alphabetic()))
            .map(str::to_owned)
            .collect()
    };
    let mut lines = std::collections::BTreeSet::new();
    for &bad in failed {
        let Some(wanted) = commands.get(bad.wrapping_sub(1)).map(|c| names(c)) else {
            continue;
        };
        let about = (1..bad).rev().filter(|&n| {
            !failed.contains(&n)
                && names(&commands[n - 1])
                    .first()
                    .is_some_and(|first| wanted.contains(first))
        });
        lines.extend(about.take(3));
    }
    lines
        .iter()
        .take(12)
        .map(|n| format!("#{n} {:.80}", commands[n - 1]))
        .collect::<Vec<_>>()
        .join(";")
}
/// Whether two names, either of which may end in a star, can mean one part.
fn related(a: &str, b: &str) -> bool {
    let (x, y) = (a.trim_end_matches('*'), b.trim_end_matches('*'));
    if x.is_empty() || y.is_empty() {
        return a == b;
    }
    x == y
        || a.ends_with('*') && y.starts_with(x)
        || b.ends_with('*') && x.starts_with(y)
        || x.strip_prefix(y).is_some_and(|rest| rest.starts_with('.'))
}
/// How many of the first words name parts of the scene.
fn listed(scene: &Scene, words: &[&str]) -> usize {
    let part = |a: &&&str| !a.contains('=') && scene.select(a).is_ok();
    words.iter().take_while(part).count()
}
/// The nearest `dress` recipe and `coat` look for another word.
fn surface(word: &str) -> Option<[&'static str; 2]> {
    const NEAR: &[(&str, [&str; 2])] = &[
        (
            "linen canvas cotton wool denim cloth fabric textile silk felt",
            ["fabric", "cloth"],
        ),
        ("plank board", ["planks", "planks"]),
        ("wood oak walnut pine timber mahogany", ["oak", "fine-wood"]),
        ("rust", ["rust", "rusty-metal"]),
        ("iron", ["iron", "dark-iron"]),
        ("brass gold", ["brass", "gold"]),
        ("bronze copper", ["copper", "bronze"]),
        ("steel metal alumin chrome", ["steel", "battle-steel"]),
        ("moss", ["rock", "mossy-stone"]),
        ("brick", ["brick", "brickwork"]),
        ("concrete cement", ["concrete", "concrete"]),
        ("stone rock granite", ["rock", "old-stone"]),
        ("soil earth dirt mud ground", ["dirt", "soil"]),
        ("paper parchment", ["fabric", "parchment"]),
        ("paint lacquer", ["paint", "worn-paint"]),
    ];
    let near = |list: &str| list.split(' ').any(|w| word.contains(w));
    NEAR.iter().find(|n| near(n.0)).map(|n| n.1)
}
/// Commands to run in place of the failed one, and what to tell the client.
fn repair(scene: &Scene, f: &[&str], why: &str, tries: usize) -> Option<(Vec<String>, String)> {
    let cmd = f.join(" ");
    let again = |first: String, note: String| Some((vec![first, cmd.clone()], note));
    let once = tries == 1;
    // Editing a mesh another way ends its live cage. The shape stays.
    for verb in ["cage_apply", "cage_release"] {
        if let Some(id) = why
            .split_once(&format!("use {verb} "))
            .and_then(|(_, rest)| rest.split_whitespace().next())
        {
            return again(
                format!("{verb} {id}"),
                format!("{verb} {id} before {}", f[0]),
            );
        }
    }
    // CMD .. A if 0 else B, the way Python writes a choice.
    if let [first @ .., "if", choice, "else", other] = f
        && let (Some((last, start)), Ok(choice)) = (first.split_last(), choice.parse::<f32>())
        && !start.is_empty()
    {
        let words = |s: &str| s.matches(',').count();
        let (kept, note) = match choice != 0. {
            true => (vec![first.join(" ")], format!("{last} in {}", first[0])),
            false if words(last) == words(other) => (
                vec![format!("{} {other}", start.join(" "))],
                format!("{other} in {}", first[0]),
            ),
            // Nothing of its kind to put there: the command is switched off.
            false => (vec![], format!("skipped {}, if 0", first[..2].join(" "))),
        };
        return Some((kept, note));
    }
    match f {
        ["bind", parts, root] if why.starts_with("root cannot influence") => {
            let joint = format!("{root}_body");
            let mut commands = Vec::new();
            if scene.rig.deform_joint(&joint).is_err() {
                commands.push(format!("joint {joint} {root} 0 0 0"));
            }
            commands.push(format!("bind {parts} {joint}"));
            Some((
                commands,
                format!("bound to new joint {joint}, since {root} is the root"),
            ))
        }
        // A recipe name in place of a material.
        ["paint", parts, kind] if why.contains("unknown material") && dress::known(kind) => {
            let change = format!("dress {parts} {kind}");
            Some((vec![change.clone()], format!("{change} instead of paint")))
        }
        // Ground, plants and dressed parts have colors of their own.
        ["facets", parts, ..] if why.contains("shades plain colored parts") => {
            Some((vec![], format!("no facets for {parts}, their colors stay")))
        }
        // The copies keep their shape when their source goes.
        ["delete", gone @ ..] if why.contains(" follows ") => {
            let goes = |id: &str| gone.iter().any(|g| picks(g, id));
            let left: Vec<_> = (scene.linked.iter())
                .filter(|(id, source)| goes(source) && !goes(id))
                .map(|(id, _)| id.clone())
                .collect();
            let (first, last) = (left.first()?, left.last()?);
            let note = match left.len() {
                1 => format!("unlinked {first}, it keeps its shape"),
                n => format!("unlinked {n} parts, {first} to {last}, they keep their shape"),
            };
            let free = left.iter().map(|id| format!("unlink {id}"));
            Some((free.chain([cmd.clone()]).collect(), note))
        }
        // A whole group in place of one part.
        ["inspect", group] if why.starts_with("unknown object") && !group.contains(['*', ',']) => {
            let parts = format!("{group}.*");
            let all = scene.select(&parts).ok()?.len();
            Some((
                vec![format!("bounds {parts}")],
                format!("{group} is a group of {all} parts, inspect one of them"),
            ))
        }
        // Everything made of a material, called by the name of that.
        [
            op @ ("coat" | "dress" | "shader" | "etch" | "facets"),
            stuff,
            rest @ ..,
        ] if once && why.contains("unknown object") && scene.materials.contains_key(*stuff) => {
            let made = |id: &&String| scene.get(id).is_ok_and(|o| o.mat == *stuff);
            let parts: Vec<&str> = (scene.objects.keys())
                .filter(made)
                .map(String::as_str)
                .collect();
            (!parts.is_empty()).then(|| {
                (
                    vec![format!("{op} {} {}", parts.join(","), rest.join(" "))],
                    format!("{op} on the {} parts of material {stuff}", parts.len()),
                )
            })
        }
        ["stats", _, ..] if why == "expected stats" => Some((vec!["stats".into()], String::new())),
        // Free already.
        ["unbind", parts] if why.starts_with("no objects match") => {
            Some((vec![], format!("unbind {parts}: nothing there")))
        }
        // Three places, without the commas.
        ["datum", id, all @ ..]
            if all.len() == 9 && all.iter().all(|n| n.parse::<f32>().is_ok()) =>
        {
            let three: Vec<String> = all.chunks(3).map(|v| v.join(",")).collect();
            Some((
                vec![format!("datum {id} {}", three.join(" "))],
                String::new(),
            ))
        }
        // An amount with a color of its own, where only the amount goes.
        ["coat" | "dress", ..] if once && why.starts_with("invalid ") => {
            let mut told = String::new();
            let kept: Vec<String> = (f.iter())
                .map(
                    |a| match a.split_once('=').map(|(k, v)| (k, v.split_once(':'))) {
                        Some((k, Some((n, color)))) if n.parse::<f32>().is_ok() => {
                            told = format!("{k}={n}, it has no color ({color})");
                            format!("{k}={n}")
                        }
                        _ => (*a).to_owned(),
                    },
                )
                .collect();
            (!told.is_empty()).then(|| (vec![kept.join(" ")], told))
        }
        // Formulas come without quotes.
        ["carve" | "shader", ..] if once && why.starts_with("\" has no meaning") => Some((
            vec![cmd.replace('"', "")],
            "formulas go without quotes".into(),
        )),
        // What is not there needs no deleting.
        ["delete", gone @ ..] if why.contains("unknown object") => {
            let (here, missing): (Vec<_>, Vec<_>) =
                (gone.iter().flat_map(|g| g.split(','))).partition(|g| scene.select(g).is_ok());
            let note = format!("nothing is called {}", missing.join(" "));
            let left = (!here.is_empty()).then(|| format!("delete {}", here.join(" ")));
            (!missing.is_empty()).then(|| (left.into_iter().collect(), note))
        }
        // Finish for parts that are not there.
        ["coat" | "dress" | "facets" | "etch", parts, ..] if why == "no matching objects" => {
            Some((vec![], format!("{} {parts}: nothing there", f[0])))
        }
        // The smallest size that fits is in the message.
        ["etch", ..] if once && why.contains(" of these fit, use size=") => {
            let size = why.split(" of these fit, use size=").nth(1)?;
            let size = size.split_whitespace().next()?;
            let mut finer: Vec<String> = (f.iter())
                .filter(|a| !a.starts_with("size="))
                .map(|a| (*a).to_owned())
                .collect();
            finer.push(format!("size={size}"));
            Some((
                vec![finer.join(" ")],
                format!("etch {} got size={size}, the smallest that fits", f.get(2)?),
            ))
        }
        // A rig or another tool has touched the sculpted part since.
        ["sculptstroke", layer, rest @ ..]
            if tries < 3 && why.contains("sculptfreeze") && scene.sculpted(layer).is_some() =>
        {
            let host = scene.sculpted(layer)?;
            Some((
                vec![
                    format!("sculptfreeze {host}"),
                    format!("sculptlayer {layer} {host}"),
                    format!("sculptstroke {layer} {}", rest.join(" ")),
                ],
                format!("new sculpt layer {layer} on {host}, the old one was closed"),
            ))
        }
        [
            "sculptstroke",
            layer,
            brush,
            points,
            radius,
            strength,
            rest @ ..,
        ] if tries < 6 && why.contains("reduce strength") => {
            let softer = 0.6 * strength.parse::<f32>().ok()?;
            if softer.abs() < 0.01 {
                return Some((
                    vec![],
                    format!("a sculptstroke {brush} was left out, the skin would fold there"),
                ));
            }
            Some((
                vec![format!(
                    "sculptstroke {layer} {brush} {points} {radius} {softer:.3} {}",
                    rest.join(" ")
                )],
                format!("sculptstroke {brush} at strength {softer:.3}, more would fold the skin"),
            ))
        }
        // Fur and feathers among the parts keep their own color.
        [op @ ("shader" | "coat"), parts, rest @ ..]
            if once && why.contains("cut out of see-through cards") =>
        {
            let holed = |o: &Object| {
                (scene.materials.get(&o.mat))
                    .is_some_and(|m| m.finish.as_ref().is_some_and(|f| f.holed()))
            };
            let ids = scene.select(parts).ok()?;
            let (cards, solid): (Vec<_>, Vec<_>) =
                (ids.into_iter()).partition(|id| scene.objects.get(id).is_some_and(holed));
            let note = format!(
                "{op} leaves out {}: cards of fur, hair or leaves are colored where they are made, tint=RRGGBB",
                cards.first()?
            );
            let all =
                (!solid.is_empty()).then(|| format!("{op} {} {}", solid.join(","), rest.join(" ")));
            Some((all.into_iter().collect(), note))
        }
        ["sculptfreeze" | "sculptbake", id, ..] if why == "object has no sculpt layers" => {
            match scene.sculpted(id) {
                Some(host) if once => {
                    let rest = f[2..].join(" ");
                    Some((vec![format!("{} {host} {rest}", f[0])], String::new()))
                }
                _ => (f[0] == "sculptfreeze").then(|| (vec![], String::new())),
            }
        }
        // The document is open already when a batch gets this far.
        ["project", "continue"] => Some((vec![], String::new())),
        ["project", "new"] if scene.objects.is_empty() => Some((vec![], String::new())),
        // A title after start, or a word left over from another tool.
        [word]
            if !matches!(*word, "preview" | "done" | "cancel")
                && why.starts_with("expected operation and id")
                && word
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c)) =>
        {
            Some((vec![], format!("{word}{NO_COMMAND}")))
        }
        // Loops of an outline are taken apart.
        [op @ ("loft" | "extrude"), id, args @ ..]
            if once && why.contains("segments ") && why.contains(" intersect") =>
        {
            let pair = |s: &str| -> Option<Vec2> {
                let (x, y) = s.split_once(',')?;
                Some(vec2(x.parse().ok()?, y.parse().ok()?))
            };
            let text = |p: Vec2| format!("{},{}", p.x, p.y);
            let place = |a: &str| a.starts_with([':', '@', '^']);
            let args: Vec<String> = if *op == "loft" {
                let ring = |a: &&str| {
                    let (z, points) = a.split_once(':').filter(|_| !place(a))?;
                    let points = points.split(':').map(pair).collect::<Option<Vec<_>>>()?;
                    let points = crate::geometry::untangled(points);
                    let points: Vec<_> = points.into_iter().map(text).collect();
                    Some(format!("{z}:{}", points.join(":")))
                };
                args.iter()
                    .map(|a| ring(a).unwrap_or_else(|| (*a).to_owned()))
                    .collect()
            } else {
                let points: Vec<Vec2> = args.iter().filter_map(|a| pair(a)).collect();
                let mut points = crate::geometry::untangled(points).into_iter();
                args.iter()
                    .map(|a| match pair(a) {
                        Some(_) => points.next().map_or(String::new(), text),
                        None => (*a).to_owned(),
                    })
                    .collect()
            };
            Some((
                vec![format!("{op} {id} {}", args.join(" "))],
                format!("the outline of {id} crossed itself, its corners were put in order"),
            ))
        }
        // The number of sides was left out.
        ["tube", id, radius, rest @ ..]
            if once
                && why.contains("expected an integer")
                && rest.iter().any(|a| a.matches(',').count() == 2) =>
        {
            let smooth = if rest.contains(&"smooth") {
                " smooth"
            } else {
                ""
            };
            // A whole number where the radius belongs is the sides.
            let (radius, sides) = match radius.parse::<u32>() {
                Ok(n) if n > 2 => ("0.01", n),
                _ => (*radius, 10),
            };
            let rest: Vec<_> = rest.iter().filter(|a| **a != "smooth").copied().collect();
            Some((
                vec![format!(
                    "tube {id} {radius} {sides}{smooth} {}",
                    rest.join(" ")
                )],
                format!(
                    "tube {id} got radius {radius} and {sides} sides, it takes id radius sides points"
                ),
            ))
        }
        ["decimate", id, target, flag] if once && flag.starts_with("polish=") => {
            let flag = &flag["polish=".len()..];
            let flag = u8::from(!matches!(flag, "0" | "off" | "false"));
            Some((
                vec![format!("decimate {id} {target} {flag}")],
                String::new(),
            ))
        }
        // The spot in the message is the closest one that can take it.
        ["print", ..] if once && why.contains("the nearest place on it is ") => {
            let spot = why.rsplit("the nearest place on it is ").next()?;
            let spot = spot.split_whitespace().next()?;
            let moved: Vec<String> = (f.iter())
                .map(|a| match a.strip_prefix("at=") {
                    Some(_) => format!("at={spot}"),
                    None => (*a).to_owned(),
                })
                .collect();
            Some((
                vec![moved.join(" ")],
                format!(
                    "print on {} moved to {spot}, its at= was off the part",
                    f.get(1)?
                ),
            ))
        }
        [
            "detail" | "dress" | "coat" | "etch" | "tree" | "rock" | "plant" | "grass" | "terrain"
            | "fur" | "hem" | "litter" | "facets" | "body" | "carve" | "remesh" | "print",
            ..,
        ] if tries < 5 && why.starts_with("unknown option '") => {
            let key = why.split('\'').nth(1)?;
            let known = |k: &str| capabilities::signature(f[0]).is_some_and(|s| s.contains(k));
            let twin = match key {
                "height" | "h" | "scale" if known("[size=") => Some("size"),
                "size" | "h" if known("[height=") => Some("height"),
                "color" | "colour" if known("tint=") => Some("tint"),
                "tris" | "triangles" | "budget" if known("[tris=") => Some("tris"),
                "resolution" | "texture" if known("[res=") => Some("res"),
                _ => None,
            };
            let taken = |k: &str| f.iter().any(|a| a.starts_with(&format!("{k}=")));
            let twin = twin.filter(|k| *k != key && !taken(k));
            let mut kept: Vec<String> = vec![];
            for a in f {
                match a.split_once('=') {
                    Some((k, v)) if k == key => {
                        kept.extend(twin.map(|twin| format!("{twin}={v}")));
                    }
                    _ => kept.push((*a).to_owned()),
                }
            }
            let verb = f[0];
            (kept.len() < f.len() || twin.is_some()).then(|| {
                let note = match twin {
                    Some(twin) => format!("{verb} calls {key}= {twin}="),
                    None => format!("{verb} has no {key}=, left out"),
                };
                (vec![kept.join(" ")], note)
            })
        }
        // Another word for a surface that is there.
        [op @ ("dress" | "coat"), parts, word, rest @ ..]
            if once
                && (why.starts_with("dress recipe is") || why.starts_with("coat S "))
                && scene.selected(word).is_err()
                && surface(word).is_some() =>
        {
            let [recipe, look] = surface(word)?;
            let near = if *op == "coat" { look } else { recipe };
            Some((
                vec![format!("{op} {parts} {near} {}", rest.join(" "))],
                format!("{op} {near} instead of {word}"),
            ))
        }
        ["preview", ..] => Some((
            vec![],
            "preview is a field beside code, no command".to_owned(),
        )),
        ["check", id] if scene.select(id).is_ok() => Some((
            vec!["check".into()],
            format!("check looks at the whole scene, inspect {id} shows one part"),
        )),
        // The water ends before the land does.
        ["terrain", ..] if once && why.contains("or use radius ") => {
            let fits = why.rsplit(' ').next()?;
            let at = f.iter().position(|a| a.starts_with("pond="))?;
            let mut parts: Vec<_> = f[at].split(',').collect();
            *parts.get_mut(2)? = fits;
            let mut all: Vec<String> = f.iter().map(|s| (*s).to_owned()).collect();
            all[at] = parts.join(",");
            Some((
                vec![all.join(" ")],
                format!("pond radius {fits} fits the land"),
            ))
        }
        // Copies take the shape of their source.
        ["reshape", id, rest @ ..] if once && why.contains(" follows ") => {
            let source = scene.linked.get(*id)?;
            Some((
                vec![format!("reshape {source} {}", rest.join(" "))],
                format!("reshaped {source}, {id} and its other copies follow it"),
            ))
        }
        // Several parts with spaces between them.
        [
            op @ ("coat" | "dress" | "etch" | "facets" | "mat"),
            rest @ ..,
        ] if once && (2..rest.len()).contains(&listed(scene, rest)) => {
            let (parts, rest) = rest.split_at(listed(scene, rest));
            Some((
                vec![format!("{op} {} {}", parts.join(","), rest.join(" "))],
                String::new(),
            ))
        }
        // One line each: ring=z:1.2,3.4 or ring=z:1.2,z:3.4
        [..] if once && why.starts_with("ring=x|y|z") => {
            let at = f.iter().position(|a| a.starts_with("ring="))?;
            let list = &f[at]["ring=".len()..];
            let mut axis = list.split_once(':')?.0.to_owned();
            let mut all = vec![];
            for one in list.split([',', '/']) {
                let place = match one.split_once(':') {
                    // 1.2:0.3 gives a width as well, which width= does.
                    Some((k, v)) if k.parse::<f32>().is_err() => {
                        axis = k.to_owned();
                        v
                    }
                    Some((k, _)) => k,
                    None => one,
                };
                let axis = if axis.parse::<f32>().is_ok() {
                    "z"
                } else {
                    &axis
                };
                let mut each: Vec<String> = f.iter().map(|s| (*s).to_owned()).collect();
                each[at] = format!("ring={axis}:{place}");
                all.push(each.join(" "));
            }
            (all.len() < 33).then(|| (all, String::new()))
        }
        ["detail", ..] if once && why.starts_with("omit on=") => {
            let own = |a: &&&str| !a.starts_with("on=") && !a.starts_with("corners=");
            let kept: Vec<_> = f.iter().filter(own).copied().collect();
            Some((vec![kept.join(" ")], String::new()))
        }
        // Points may be joined like those of a path.
        [op @ ("tube" | "limb" | "lathe"), id, rest @ ..]
            if once && rest.iter().any(|a| a.contains('/')) =>
        {
            let rest = rest.join(" ").replace('/', " ");
            Some((vec![format!("{op} {id} {rest}")], String::new()))
        }
        // Seams and corners hold more than was asked for. The limit counts.
        ["decimate", id, target] if once && why.contains(" stopped at ") => {
            let (_, rest) = why.split_once(" stopped at ")?;
            let least = rest.split_whitespace().next()?;
            Some((
                vec![format!("budget {id} {target}")],
                format!("budget {id} {target}, decimate stops at {least} on its seams"),
            ))
        }
        ["scatter", rest @ ..]
            if once && why.contains("no place on") && !rest.contains(&"slope=75") =>
        {
            let gap: f32 = (why.split_once("gap= (")?.1.split_whitespace())
                .next()?
                .parse()
                .ok()?;
            let own = |o: &&&str| !o.starts_with("gap=") && !o.starts_with("slope=");
            let kept: Vec<_> = rest.iter().filter(own).copied().collect();
            let near = 0.3 * gap;
            Some((
                vec![format!("scatter {} gap={near} slope=75", kept.join(" "))],
                format!("gap={near:.2} slope=75 for {}, nothing fit before", rest[1]),
            ))
        }
        ["delete", ..] if why.contains(" is attached to ") => {
            let part = why.split_whitespace().next()?;
            again(format!("unsnap {part}"), format!("unsnapped {part}"))
        }
        // A linked copy with a surface of its own needs its own mesh.
        ["dress", ..] if why.contains(" follows ") => {
            let part = why.split_whitespace().next()?;
            scene.linked.contains_key(part).then(|| {
                (
                    vec![format!("unlink {part}"), cmd.clone()],
                    format!("unlinked {part} to dress it"),
                )
            })
        }
        ["array" | "radial", _, "1", ..] => Some((
            Vec::new(),
            format!("skipped {cmd}, one part needs no copies"),
        )),
        ["unlink", parts] if parts.contains(['*', '?', ',']) => {
            let linked = scene.linked.keys().filter(|id| picks(parts, id));
            let commands: Vec<_> = linked.map(|id| format!("unlink {id}")).collect();
            (!commands.is_empty()).then(|| (commands, format!("unlinked every {parts}")))
        }
        // One part at a time, so each gets its own repair.
        [op @ ("shade" | "bevel" | "fillet"), parts, rest @ ..]
            if parts.contains(['*', '?', ',']) =>
        {
            let rest = rest.iter().map(|s| format!(" {s}")).collect::<String>();
            let commands = scene.masters(parts).ok()?.into_iter();
            Some((
                commands.map(|id| format!("{op} {id}{rest}")).collect(),
                String::new(),
            ))
        }
        [op, ..] if once && why.contains("unwrap first") => {
            let id = why.split(':').next()?;
            let part = f[1..]
                .iter()
                .find(|s| related(s, id))
                .copied()
                .unwrap_or(id);
            let size = f[1..]
                .iter()
                .filter_map(|s| s.parse::<u32>().ok())
                .find(|n| n.is_power_of_two() && (64..=4096).contains(n))
                .unwrap_or(1024);
            again(
                format!("unwrap {part} {size}"),
                format!("unwrap {part} {size} before {op}"),
            )
        }
        ["stripmap", part, density, ..] if why.contains("aligned planar stations") => Some((
            vec![format!("tilemap {part} {density} frame=object")],
            format!("tilemap for {part}, its sections do not line up for stripmap"),
        )),
        ["boolean", _, _, cutter] | ["cutlive", _, _, _, cutter, ..]
            if tries < 6
                && [
                    "degenerate boolean output",
                    "non-tangent",
                    "self-intersection",
                    "near-tangent",
                    "expected closed mesh",
                ]
                .iter()
                .any(|s| why.contains(s)) =>
        {
            // Each try starts from the size the last one left.
            let grow = [1.0015, 1.0025, 1.0035, 1.005, 0.982][tries - 1];
            let [x, y, z] = (scene.get(cutter).ok()?.scale * grow).to_array();
            again(
                format!("scale {cutter} {x} {y} {z}"),
                format!("resized {cutter} by a hair, its faces touched"),
            )
        }
        ["bevel", id, radius, rest @ ..] if why.contains("closed convex solid") => {
            let segments = rest
                .first()
                .map_or("3", |s| s.trim_start_matches("segments="));
            Some((
                vec![format!("fillet {id} {radius} segments={segments}")],
                format!("fillet for {id}, bevel needs a convex solid"),
            ))
        }
        // A command for one part, asked for several.
        [op, parts, rest @ ..]
            if parts.contains(['*', '?', ','])
                && (why.contains(&format!("unknown object {parts:.64}"))
                    || why.contains("id needs")) =>
        {
            let rest = rest.iter().map(|s| format!(" {s}")).collect::<String>();
            let ids = scene.select(parts).ok()?.into_iter();
            Some((
                ids.map(|id| format!("{op} {id}{rest}")).collect(),
                String::new(),
            ))
        }
        [op @ ("fillet" | "bevel"), id, radius, rest @ ..] if once => {
            let limit: f32 = why
                .split_once("Safe radius < ")?
                .1
                .split_whitespace()
                .next()?
                .parse()
                .ok()?;
            let safe = limit * 0.9;
            (safe > 1e-5).then(|| {
                let rest = rest.iter().map(|s| format!(" {s}")).collect::<String>();
                (
                    vec![format!("{op} {id} {safe}{rest}")],
                    format!("{op} {id} {safe:.4} instead of {radius}, edges would overlap"),
                )
            })
        }
        ["loft", id, args @ ..] if once && why.contains("ascending z") => {
            let (kind, args) = match args {
                ["smooth", args @ ..] => (" smooth", args),
                _ => ("", args),
            };
            let count = args
                .iter()
                .take_while(|s| s.contains(':') && !s.starts_with([':', '@', '^']))
                .count();
            let (rings, rest) = args.split_at(count);
            let mut rings: Vec<(f32, &str)> = rings
                .iter()
                .map(|r| Some((r.split_once(':')?.0.parse().ok()?, *r)))
                .collect::<Option<_>>()?;
            rings.sort_by(|a, b| a.0.total_cmp(&b.0));
            let rings = rings.iter().map(|r| r.1);
            let args: Vec<_> = rings.chain(rest.iter().copied()).collect();
            Some((
                vec![format!("loft {id}{kind} {}", args.join(" "))],
                format!("sorted the rings of {id} by z"),
            ))
        }
        ["finish", mat, rest @ ..] if once && why.contains("texture must be") => {
            // brush is a picture of the grain. A number means how strong it is.
            let number = |s: &&str| {
                s.strip_prefix("brush=")
                    .filter(|v| v.parse::<f32>().is_ok())
                    .map(str::to_owned)
            };
            let strength = rest.iter().find_map(number)?;
            let mut kept: Vec<_> = rest
                .iter()
                .filter(|s| number(s).is_none())
                .copied()
                .collect();
            let stand_in = format!("anisotropy={strength}");
            if !kept.iter().any(|s| s.starts_with("anisotropy=")) {
                kept.push(&stand_in);
            }
            Some((
                vec![format!("finish {mat} {}", kept.join(" "))],
                format!("anisotropy sets the strength of {mat}, brush takes a picture"),
            ))
        }
        // A rounded rim, asked for the way box takes one.
        ["cylinder", id, radius, depth, sides, rim, rest @ ..]
            if once && why.contains("usage: cylinder") && rim.parse::<f32>().is_ok() =>
        {
            let end = rest.iter().position(|s| s.starts_with([':', '@', '^']));
            let segments = rest[..end.unwrap_or(rest.len())].first().unwrap_or(&"2");
            let place = rest[end.unwrap_or(rest.len())..].join(" ");
            Some((
                vec![
                    format!("cylinder {id} {radius} {depth} {sides} {place}"),
                    format!("fillet {id} {rim} segments={segments} edges=angle:50"),
                ],
                format!("fillet rounds the rim of {id}, cylinder ends at sides"),
            ))
        }
        ["box", id, x, y, z, radius, rest @ ..] if once && why.contains("box bevel must be") => {
            let shortest = [x, y, z]
                .iter()
                .map(|v| v.parse::<f32>().ok())
                .try_fold(f32::MAX, |a, v| Some(a.min(v?)))?;
            let safe = shortest * 0.45;
            (radius.parse::<f32>().ok()? > 0.).then(|| {
                (
                    vec![format!("box {id} {x} {y} {z} {safe} {}", rest.join(" "))],
                    format!("box {id} radius {safe:.4} instead of {radius}, half the thin side"),
                )
            })
        }
        // Two tips side by side close the outline. It has to start there.
        ["lathe", id, sides, args @ ..] if once && why.contains("only endpoints may be tips") => {
            let (smooth, args) = match args {
                ["smooth", args @ ..] => (" smooth", args),
                _ => ("", args),
            };
            let count = args
                .iter()
                .take_while(|a| a.contains(',') && !a.starts_with([':', '@', '^']))
                .count();
            let (points, rest) = args.split_at(count);
            let tip = |p: &str| {
                p.split_once(',')
                    .is_some_and(|(r, _)| r.parse::<f32>() == Ok(0.))
            };
            let tips: Vec<_> = (0..count).filter(|&i| tip(points[i])).collect();
            // The start of the outline may be a tip once more at the end.
            let open = tips.first() == Some(&0) && tips.len() == 3;
            let [.., a, b] = tips[..] else { return None };
            if b != a + 1 || !(open || tips.len() == 2) {
                return None;
            }
            let turned: Vec<_> = if open {
                points[..=a].to_vec()
            } else {
                points[b..].iter().chain(&points[..=a]).copied().collect()
            };
            Some((
                vec![format!(
                    "lathe {id} {sides}{smooth} {} {}",
                    turned.join(" "),
                    rest.join(" ")
                )],
                format!("the outline of {id} runs from axis to axis"),
            ))
        }
        // Shapes take bare numbers in the order of their signature.
        [op, id, args @ ..]
            if once
                && is_shape(op)
                && args
                    .iter()
                    .any(|a| a.contains('=') && why.contains(&format!("got {a}"))) =>
        {
            let bare = args.iter().map(|a| match a.split_once('=') {
                Some((k, v)) if k.bytes().all(|c| c.is_ascii_lowercase()) => v,
                _ => a,
            });
            let bare: Vec<_> = bare.collect();
            (bare != args).then(|| (vec![format!("{op} {id} {}", bare.join(" "))], String::new()))
        }
        // The word stands after the name.
        [op @ ("loft" | "lathe" | "tube"), "smooth", id, rest @ ..] if once && !rest.is_empty() => {
            let args = if *op == "loft" {
                format!("{op} {id} smooth {}", rest.join(" "))
            } else {
                let count = if *op == "lathe" { 1 } else { 2 };
                let (first, last) = rest.split_at(count.min(rest.len()));
                format!("{op} {id} {} smooth {}", first.join(" "), last.join(" "))
            };
            Some((vec![args], String::new()))
        }
        [
            op @ ("at" | "move" | "rotate" | "scale" | "origin"),
            parts,
            triple,
        ] if once && triple.matches(',').count() == 2 => Some((
            vec![format!("{op} {parts} {}", triple.replace(',', " "))],
            format!("{op} takes x y z with spaces"),
        )),
        ["curvekey", args @ ..] if once && args.iter().any(|a| a.starts_with("fps=")) => {
            let bare: Vec<_> = args
                .iter()
                .map(|a| a.strip_prefix("fps=").unwrap_or(a))
                .collect();
            Some((
                vec![format!("curvekey {}", bare.join(" "))],
                "curvekey takes the rate as a plain number".into(),
            ))
        }
        ["unlink", part] if why.contains("expected a linked instance") => {
            let own = scene.get(part).is_ok();
            own.then(|| (Vec::new(), format!("{part} already has its own mesh")))
        }
        ["delete", "camera", id] if scene.get("camera").is_err() => Some((
            Vec::new(),
            format!("camera {id} may stay, exports leave it out"),
        )),
        // Copies of copies, along another axis or in another row.
        ["mirror", parts, axis @ ("x" | "y" | "z")] if once && why.contains(" exists") => {
            let ids = scene.select(parts).ok()?;
            // Pairs that already face each other across this axis stay.
            let flip = |v: Vec3| match *axis {
                "x" => v * Vec3::new(-1., 1., 1.),
                "y" => v * Vec3::new(1., -1., 1.),
                _ => v * Vec3::new(1., 1., -1.),
            };
            let faces = |a: &str, b: &str| {
                let (Ok(a), Ok(b)) = (scene.get(a), scene.get(b)) else {
                    return false;
                };
                flip(a.position).abs_diff_eq(b.position, 1e-4)
                    && flip(a.scale).abs_diff_eq(b.scale, 1e-4)
            };
            let commands: Vec<_> = ids
                .iter()
                .filter(|id| {
                    !faces(id, &format!("{id}.m"))
                        && !id.strip_suffix(".m").is_some_and(|base| faces(id, base))
                })
                .map(|id| {
                    let mut name = format!("{id}.m");
                    if scene.get(&name).is_ok() || ids.contains(&name) {
                        name = format!("{id}.{axis}");
                    }
                    format!("mirror {id} {name} {axis}")
                })
                .collect();
            Some((
                commands,
                format!("mirrored copies are NAME.{axis} where NAME.m was taken"),
            ))
        }
        [op @ ("array" | "radial"), parts, rest @ ..]
            if once && parts.contains(['*', '?', ',']) =>
        {
            let rest = rest.join(" ");
            let ids = scene.select(parts).ok()?.into_iter();
            Some((
                ids.map(|id| format!("{op} {id} {rest}")).collect(),
                String::new(),
            ))
        }
        ["array", part, count, x, y, z] if once && why.contains(" exists") => {
            let dest = (0..9)
                .map(|i| format!("{part}.{}", (b'a' + i) as char))
                .find(|d| !scene.objects.keys().any(|k| k.starts_with(d.as_str())))?;
            let total: usize = count.parse().ok()?;
            let step = [x, y, z].map(|v| v.parse::<f32>().unwrap_or(0.));
            let commands = (1..total).flat_map(|i| {
                let [x, y, z] = step.map(|v| v * i as f32);
                let name = format!("{dest}{i}");
                [
                    format!("copy {part} {name}"),
                    format!("move {name} {x} {y} {z}"),
                ]
            });
            Some((
                commands.collect(),
                format!("copies of {part} are {dest}1.., since {part}.1 was taken"),
            ))
        }
        // One drawing across parts that stand apart: each its own.
        ["print", parts, rest @ ..]
            if once
                && parts.contains(['*', '?', ','])
                && why.starts_with("the drawing lands beside") =>
        {
            let placed = rest.iter().any(|a| a.starts_with("at="));
            let ids = scene.select(parts).ok()?;
            (!placed && ids.len() <= 24).then(|| {
                let rest = rest.join(" ");
                let each = ids.iter().map(|id| format!("print {id} {rest}"));
                (
                    each.collect(),
                    format!("{parts} stand apart, each got the whole drawing"),
                )
            })
        }
        ["start" | "trial", rest @ ..] if !rest.is_empty() => {
            Some((vec![rest.join(" ")], format!("{} belongs first", f[0])))
        }
        _ => None,
    }
}

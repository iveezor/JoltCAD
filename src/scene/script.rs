//! Loops, names, arithmetic and dice for batches. A script unfolds into plain
//! commands before anything runs, so saved projects never contain one.
use super::*;

pub(super) const HELP: &str = "let NAME=VALUE[,NAME=VALUE ..] (then {NAME} or any formula {r*2+.1} in every later command, also in the next calls: box b.{i} {w} .2 {h/2}. {a,b,c} writes a,b,c and {i:02} {x:.2f} set the digits. Lists [oak,walnut], [[0,1],[2,3]] and L[i], past the end it starts again. sin cos sind cosd (degrees) atan2 sqrt abs min max floor round clamp mix smoothstep noise(x,y,z) len append(L,x) a if c else b, + - * / // % **)
for NAME in 0..12 { COMMANDS } (counts 0 to 11. Also 0..=12, 0..2 step .25, range(a,b,s), [oak,walnut], a,b in [[1,oak],[2,ash]], i,x in enumerate(L), nested, break, continue. The block is one command)
if TEST { COMMANDS } else { COMMANDS } (== != < > and or not in)
def NAME(a,b=.2) { COMMANDS } (your own command, call it as NAME(1,.3) or NAME 1 b=.3, it stays for later calls. def lift(x) = .1*sin(x) is a function for {lift(i)})
building ID cottage|timber|brick|adobe|villa|cabin|shop|barn|tower [size=w,d] [floors=N] [at=x,y] [turn=deg] [on=LAND] [roof=gable|hip|flat] [cover=thatch|wood|clay|slate] [pitch=deg] [wall=plaster|brick|planks|blocks|..] [tint=RRGGBB] [trim=RRGGBB] [accent=RRGGBB] [door=plank|panel|arched|shop] [window=cottage|arched|gothic] [open=on] [lit=1] [chimney=0|1] [porch=0|1] [h=storey m] (a finished house to walk into: rooms, floors, stairs, real openings. Front -Y. Parts ID.*, the door is ID.leaf. on= levels the land under it. Copy with scatter ID.* homes on=LAND along=WAY count=N)
body ID ant|bear|beetle|cow|crocodile|crow|deer|dog|dolphin|dragon|eagle|elephant|fish|fox|frog|giraffe|goat|griffin|horse|housecat|human|leopard|lion|lizard|mantis|monkey|octopus|owl|panther|parrot|penguin|pig|rabbit|raptor|rat|ray|rhino|shark|sheep|snake|spider|tiger|tortoise|whale|wolf|zebra (or husky pony bull trex gecko wyvern hawk ..) [h=m] [skin=..] [at=x,y,z] [build= ..] (finished: one skin ID, parts ID.*, front -Y, feet on z=0. human takes heads=7.5 (5 is stylized) sex=m|f age= hands=grip wear=trench|suit|robe|armor|casual|dress|tunic|overalls|uniform|tactical|apron|space main=RRGGBB second= trim= hair=short:RRGGBB beard= hat=. help body lists all. Then autorig ID,ID.*, moves. Insects, reptiles, birds, sea and small animals bring joints and clips: Walk or Swim, Idle, Attack or Fly)
seed N (other dice: rnd() is 0..1, rnd(a) -a..a, rnd(a,b) a..b, randint(a,b), pick(a,b,c), shuffle(L). Same seed, same result)";

const MOST: usize = 20_000;
const ROOM: usize = 2 << 20;
const DEEP: usize = 40;
const TURNS: usize = 200_000;

#[derive(Clone, Debug, PartialEq)]
enum Value {
    Num(f64),
    Text(String),
    List(Vec<Value>),
    /// A name nobody set. It may still be meant as a word.
    Word(String),
}
use Value::{List, Num, Text, Word};

struct Def {
    /// Number of its command, 0 when an earlier batch had it.
    at: usize,
    args: Vec<(String, Option<String>)>,
    body: String,
    /// `def f(x) = x*2`, a value and not commands.
    formula: bool,
}
/// What earlier batches named with let and def.
#[derive(Clone, Default)]
pub(crate) struct Names {
    vars: HashMap<String, Value>,
    /// Set in a loop that is over. As a plain word such a name is a word again.
    stale: std::collections::HashSet<String>,
    defs: HashMap<String, Arc<Def>>,
    /// First words of the parts in the scene, and whether joints that came
    /// with a body are there.
    there: Arc<std::collections::HashSet<String>>,
    jointed: bool,
}
impl Names {
    pub fn see(&mut self, scene: &Scene, afresh: bool) {
        let word = |id: &String| id.split('.').next().unwrap_or_default().to_owned();
        self.there = match afresh {
            true => Default::default(),
            false => Arc::new(scene.objects.keys().map(word).collect()),
        };
        self.jointed = !afresh && autorig::own_clips(scene).is_some();
    }
}
/// Where a plain command came from.
#[derive(Clone)]
struct Origin {
    /// Number of the command in the script.
    at: usize,
    /// Number of the def that wrote it, or the same as `at`.
    tell: usize,
    /// The same for every round of a loop.
    site: usize,
    round: Arc<str>,
}
/// Plain commands, and which command of the script each one came from.
#[derive(Default)]
pub(crate) struct Script {
    pub code: String,
    from: Vec<Origin>,
}
impl Script {
    /// Plain commands ahead of this one of the script, which counts from 1.
    pub fn before(&self, source: usize) -> usize {
        self.from.partition_point(|f| f.at < source)
    }
    /// The place in the script that a plain command was written at.
    pub fn site(&self, plain: usize) -> usize {
        (self.from.get(plain.wrapping_sub(1))).map_or(usize::MAX - plain, |f| f.site)
    }
    /// The number the client knows a plain command by.
    pub fn source(&self, plain: usize) -> usize {
        let last = self.from.last().map_or(1, |f| f.at + 1);
        (self.from.get(plain.wrapping_sub(1))).map_or(last, |f| f.tell)
    }
    /// Count a mistake the way the client counts.
    pub fn told(&self, line: &str) -> String {
        let found = line.strip_prefix("command ").and_then(|rest| {
            let (n, rest) = rest.split_once(' ')?;
            let n: usize = n.parse().ok()?;
            Some((self.from.get(n.wrapping_sub(1))?, rest))
        });
        found.map_or(line.into(), |(from, rest)| {
            format!("{} {rest}", from.named())
        })
    }
}
impl Origin {
    fn named(&self) -> String {
        let mut out = format!("command {}", self.tell);
        if self.tell != self.at {
            out += &format!(" called by #{}", self.at);
        }
        if !self.round.is_empty() {
            out += &format!(" at {}", self.round);
        }
        out
    }
}

/// `def lift(x) = .1*sin(x)`, worked out where it is used: head and formula.
fn short(piece: &str) -> Option<(&str, &str)> {
    let (_, rest) = piece.trim_start().split_once("def ")?;
    let (head, rest) = rest.split_once(')')?;
    let body = rest.trim_start().strip_prefix('=')?.trim();
    (!body.is_empty() && !body.starts_with('=') && !head.contains('{')).then_some((head, body))
}
/// The keyword of a block, after the words that may stand before a command.
fn opens(piece: &str) -> bool {
    let mut words = piece.split_whitespace();
    let mut word = words.next().unwrap_or_default();
    if word == "resume" {
        word = words.nth(1).unwrap_or_default();
    }
    while matches!(word, "start" | "trial" | "batch") || word.starts_with('#') {
        word = words.next().unwrap_or_default();
    }
    matches!(word, "for" | "if" | "def" | "else")
        && words.next().is_some()
        && (word != "def" || short(piece).is_none())
        || word.starts_with("if(")
}
/// Whether a text needs more than a split at every semicolon.
pub(crate) fn nested(code: &str) -> bool {
    code.contains('{')
        && ["for ", "if ", "def ", "if("]
            .iter()
            .any(|k| code.contains(k))
        && (code.split(['\n', ';', '{', '}']).map(str::trim)).any(opens)
}
/// A command, or a block with all it holds. `text` is as it was written.
pub(crate) struct Piece<'a> {
    pub text: &'a str,
    pub block: bool,
}
/// Top level pieces with the plain text between blocks left whole.
pub(crate) fn split(code: &str) -> Vec<Piece<'_>> {
    let bytes = code.as_bytes();
    let mut out = vec![];
    // Where the plain text and the command at hand begin.
    let (mut plain, mut start, mut i) = (0, 0, 0);
    let comment = |i: usize| {
        bytes[i..].starts_with(b"//") && (i == 0 || bytes[i - 1] != b':') && !division(code, i)
    };
    let line_end = |i: usize| code[i..].find('\n').map_or(code.len(), |n| i + n);
    while i < bytes.len() {
        if comment(i) {
            i = line_end(i);
            continue;
        }
        match bytes[i] {
            b';' | b'\n' if !opens(&code[start..i]) || code[start..i].trim().is_empty() => {
                start = i + 1;
            }
            b'{' if opens(&code[start..i]) && body_at(bytes, i) => {
                // The block with every else that follows it.
                let mut depth = 0;
                while i < bytes.len() {
                    if comment(i) {
                        i = line_end(i);
                        continue;
                    }
                    match bytes[i] {
                        b'{' => depth += 1,
                        b'}' => depth -= 1,
                        _ => {}
                    }
                    i += 1;
                    if depth == 0 {
                        let rest = code[i..].trim_start_matches([' ', '\n', '\r', '\t', ';']);
                        if !rest.starts_with("else") {
                            break;
                        }
                        let at = code.len() - rest.len();
                        let Some(next) = code[at..].find('{') else {
                            break;
                        };
                        i = at + next;
                    }
                }
                if !code[plain..start].trim().is_empty() {
                    out.push(Piece {
                        text: &code[plain..start],
                        block: false,
                    });
                }
                out.push(Piece {
                    text: code[start..i].trim(),
                    block: true,
                });
                (plain, start) = (i, i);
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    if !code[plain..].trim().is_empty() {
        out.push(Piece {
            text: &code[plain..],
            block: false,
        });
    }
    out
}
/// Whether this brace opens a body. One with more of the head behind it, as
/// in `if {i}%2 {`, holds a value.
fn body_at(bytes: &[u8], i: usize) -> bool {
    if i > 0 && matches!(bytes[i - 1], b'.' | b'=' | b',' | b'(' | b'[' | b'{') {
        return false;
    }
    let mut depth = 0;
    let end = bytes[i..].iter().position(|c| {
        depth += i32::from(*c == b'{') - i32::from(*c == b'}');
        depth == 0
    });
    let Some(end) = end else { return true };
    let next = bytes[i + end + 1..]
        .iter()
        .find(|c| !matches!(c, b' ' | b'\t'));
    !next.is_some_and(|c| b"{=<>!%*/+-?,)]&|.".contains(c))
}
/// A script with its lists on one line each. Nothing if the text is plain.
pub(crate) fn tidied(code: &str) -> Option<String> {
    let head = |c: &str| {
        let set = c.starts_with("let ") || c.starts_with("seed ") || assigned(c).is_some();
        set || short(c).is_some()
    };
    if !code.contains('{') && !code.split(['\n', ';']).map(str::trim).any(head) {
        return None;
    }
    let clean = |line: &str| {
        let line = divided(line);
        let end = line
            .match_indices("//")
            .find(|(i, _)| !line[..*i].ends_with(':'));
        end.map_or(line.clone(), |(i, _)| line[..i].to_owned())
    };
    let mut out = String::with_capacity(code.len());
    let mut lines = code.lines();
    while let Some(line) = lines.next() {
        let mut line = clean(line);
        while !line.contains("<!") && line.matches('[').count() > line.matches(']').count() {
            let Some(next) = lines.next() else { break };
            line += " ";
            line += clean(next).trim();
        }
        out += &line;
        out.push('\n');
    }
    Some(out)
}
/// `i//2` inside a value or a formula is a division and no comment.
fn divided(line: &str) -> String {
    let mut out = line.to_owned();
    for (k, _) in line.match_indices("//") {
        if division(line, k) {
            out.replace_range(k..k + 2, "~/");
        }
    }
    out
}
fn division(code: &str, k: usize) -> bool {
    let before = &code[..k];
    let before = &before[before.rfind('\n').map_or(0, |n| n + 1)..];
    let after = code[k + 2..].lines().next().unwrap_or_default();
    let mut depth = 0;
    let open = before.bytes().rposition(|c| {
        depth += i32::from(c == b'{') - i32::from(c == b'}');
        depth == 1
    });
    let inside = before[open.map_or(0, |o| o + 1)..].trim_start();
    let end = |c: char| !c.is_ascii_alphanumeric();
    let word = inside.split(end).next().unwrap_or_default();
    let body = inside.contains(';') || opens(inside) || scene_word(word) || word == "let";
    if open.is_some() && !body && assigned(inside).is_none() {
        return after.contains('}');
    }
    let near = |c: Option<char>, ends: &[char]| {
        c.is_some_and(|c| c.is_ascii_alphanumeric() || ends.contains(&c))
    };
    let own = inside.rsplit(';').next().unwrap_or_default().trim_start();
    (own.starts_with("let ") || opens(own) || assigned(own).is_some())
        && near(before.chars().next_back(), &[')', ']'])
        && near(after.chars().next(), &['('])
}
/// Every block on one line with its formulas and drawings joined.
pub(crate) fn folded(code: &str, plain: impl Fn(&str) -> String + Copy) -> String {
    let mut out = String::new();
    for piece in split(code) {
        if !out.is_empty() {
            out.push('\n');
        }
        if !piece.block {
            out += &plain(piece.text);
            continue;
        }
        let mut rest = piece.text;
        while let Some((head, body, tail)) = cut(rest) {
            let head = head.split_whitespace().collect::<Vec<_>>().join(" ");
            let body = folded(body, plain).replace('\n', ";");
            out += &format!("{head} {{ {body} }}");
            rest = tail.trim_start_matches([' ', '\n', '\r', '\t', ';']);
            if !rest.is_empty() {
                out.push(' ');
            }
        }
        out += rest;
    }
    out
}
/// Head, body and what follows the first body of a block.
fn cut(block: &str) -> Option<(&str, &str, &str)> {
    let bytes = block.as_bytes();
    let open = (0..bytes.len()).find(|&i| bytes[i] == b'{' && body_at(bytes, i))?;
    let mut depth = 0;
    for i in open..bytes.len() {
        match bytes[i] {
            b'{' => depth += 1,
            b'}' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return Some((&block[..open], &block[open + 1..i], &block[i + 1..]));
        }
    }
    None
}
fn name(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && (s.bytes()).all(|c| c.is_ascii_alphanumeric() || c == b'_')
}
/// `name=`, `name+=` and so on at the start of a text.
fn assigned(s: &str) -> Option<(&str, char, &str)> {
    let end = s.find(|c: char| !c.is_ascii_alphanumeric() && c != '_')?;
    let (id, rest) = (&s[..end], s[end..].trim_start());
    let op = rest.chars().next()?;
    let rest = if op == '=' {
        rest
    } else if matches!(op, '+' | '-' | '*' | '/') {
        &rest[1..]
    } else {
        return None;
    };
    let value = rest.strip_prefix('=').filter(|v| !v.starts_with('='))?;
    name(id).then_some((id, op, value))
}

/// How many bytes of a text are one word with `{values}` in it.
fn glued(s: &str) -> usize {
    let (mut at, mut braces, b) = (0, false, s.as_bytes());
    while let Some(c) = b.get(at) {
        match c {
            b'{' => {
                let Some(end) = s[at..].find('}') else {
                    return 0;
                };
                (at, braces) = (at + end + 1, true);
            }
            b'.' if b
                .get(at + 1)
                .is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'{') =>
            {
                at += 1;
            }
            c if c.is_ascii_alphanumeric() || *c == b'_' => at += 1,
            _ => break,
        }
    }
    if braces { at } else { 0 }
}

/// Unfold a script, or nothing if the text is plain already. Mistakes come
/// with the number of their command.
pub(crate) fn unfold(code: &str, names: &mut Names) -> Result<Option<Script>, Mistakes> {
    let special = |c: &str| {
        c.starts_with("let ")
            || c.starts_with("seed ")
            || assigned(c).is_some()
            || c.starts_with("body ")
            || c.starts_with("building ")
            || short(c).is_some()
            || !names.defs.is_empty()
                && (c.split(['(', ' ']).next()).is_some_and(|w| names.defs.contains_key(w))
    };
    if !code.contains('{') && !mend::commands(code).any(special) {
        return Ok(None);
    }
    for def in names.defs.values_mut() {
        if def.at != 0 {
            let (args, body) = (def.args.clone(), def.body.clone());
            *def = Arc::new(Def {
                at: 0,
                args,
                body,
                formula: def.formula,
            });
        }
    }
    let mut run = Run {
        names,
        out: Script::default(),
        at: 0,
        tell: 0,
        rounds: vec![],
        within: vec![],
        still: false,
        seed: 1,
        dice: 0,
        deep: 0,
        turns: 0,
        wrong: vec![],
        lost: vec![],
        leave: None,
        stop: false,
    };
    for (i, cmd) in mend::commands(code).enumerate() {
        (run.at, run.tell) = (i + 1, i + 1);
        // Dice do not change when an earlier command is corrected.
        run.dice = (u64::from(run.seed) << 32 | run.at as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        run.command(cmd);
    }
    if run.wrong.is_empty() {
        return Ok(Some(run.out));
    }
    Err(run.wrong.into_iter().map(|w| (w.0, w.2)).collect())
}
/// Numbers of the commands and what is wrong with them.
pub(crate) type Mistakes = Vec<(usize, String)>;

struct Run<'a> {
    names: &'a mut Names,
    out: Script,
    /// The command at hand, and the def it is written in.
    at: usize,
    tell: usize,
    rounds: Vec<(String, String)>,
    /// The defs being run, innermost last.
    within: Vec<String>,
    /// Leaves out joints and clips.
    still: bool,
    seed: u32,
    dice: u64,
    deep: usize,
    turns: usize,
    /// Number, place and text.
    wrong: Vec<(usize, usize, String)>,
    /// Names that a mistake left without a value.
    lost: Vec<String>,
    /// On the way out of this round, or of the loop.
    leave: Option<bool>,
    stop: bool,
}
impl Run<'_> {
    fn roll(&mut self) -> f64 {
        self.dice = self.dice.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.dice;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
    fn body(&mut self, text: &str) {
        self.deep += 1;
        self.turns += 1;
        if self.deep > DEEP || self.turns > TURNS {
            self.halt("the loops or defs never seem to end");
        }
        for cmd in mend::commands(text) {
            self.command(cmd);
        }
        self.deep -= 1;
    }
    /// Give up on the rest.
    fn halt(&mut self, why: &str) {
        if !self.stop {
            self.stop = true;
            self.wrong
                .push((self.tell, 0, format!("command {}: {why}", self.at)));
        }
    }
    fn origin(&self, cmd: &str) -> Origin {
        let round = |r: &(String, String)| format!("{}={}", r.0, r.1);
        let round = self.rounds.iter().map(round).collect::<Vec<_>>().join(" ");
        Origin {
            at: self.at,
            tell: self.tell,
            site: cmd.as_ptr() as usize,
            round: round.into(),
        }
    }
    /// Unfold one command. What is wrong with it is told once and the rest
    /// goes on, so all mistakes can be corrected together.
    fn command(&mut self, cmd: &str) {
        if self.stop || self.leave.is_some() {
            return;
        }
        let Err(why) = self.unfold(cmd) else {
            #[cfg(feature = "command-audit")]
            crate::observe_commands(cmd.split([' ', '(', '{']).next().unwrap_or_default());
            return;
        };
        let site = cmd.as_ptr() as usize;
        if let Some((id, ..)) = assigned(cmd.strip_prefix("let ").unwrap_or(cmd).trim()) {
            self.lost.push(id.into());
        }
        let follows = |id: &String| why.contains(&format!("nothing is called {id},"));
        if self.lost.iter().any(follows) || self.wrong.iter().any(|w| w.1 == site) {
            return;
        }
        let name = self.origin(cmd).named();
        self.wrong
            .push((self.tell, site, format!("{name} ({cmd:.70}): {why}")));
        self.stop = self.wrong.len() >= 8;
    }
    fn unfold(&mut self, cmd: &str) -> Res<()> {
        let word = cmd.split([' ', '(', '{']).next().unwrap_or_default();
        match word {
            "for" if cmd.contains('{') => return self.each(cmd),
            "if" if cmd.contains('{') => return self.choose(cmd),
            "def" => return self.define(cmd),
            "let" => return self.set(cmd[3..].trim()),
            "break" | "continue" if !self.rounds.is_empty() => {
                self.leave = Some(word == "break");
                return Ok(());
            }
            "seed" => {
                let n = cmd[4..].trim().trim_start_matches('=');
                self.seed = number(&self.value(n)?)? as u32;
                return Ok(());
            }
            _ => {}
        }
        if assigned(cmd).is_some() {
            return self.set(cmd);
        }
        // A def may carry the name of a command. Inside it the command is meant.
        let own = self.within.iter().any(|w| w == word) && scene_word(word);
        if self.names.defs.contains_key(word) && !own {
            self.within.push(word.into());
            let done = self.call(word, cmd[word.len()..].trim());
            self.within.pop();
            return done;
        }
        if word == "body" {
            return self.creature(cmd[4..].trim());
        }
        if word == "building" {
            return self.building(cmd[8..].trim());
        }
        let text = self.filled(cmd)?;
        let text = self.loose(text);
        if self.out.from.len() >= MOST || self.out.code.len() + text.len() > ROOM {
            self.halt("the script makes more than 20000 commands or 2 MiB");
            return Ok(());
        }
        let origin = self.origin(cmd);
        // What was put in may hold several commands.
        for part in mend::commands(&text) {
            let verb = part.split(' ').next().unwrap_or_default();
            if self.still && RIGGING.contains(&verb) {
                continue;
            }
            self.out.from.push(origin.clone());
            self.out.code += part;
            self.out.code.push('\n');
        }
        Ok(())
    }
    /// A command with every `{value}` worked out.
    fn filled(&mut self, cmd: &str) -> Res<String> {
        self.fill(cmd, false)
    }
    /// With `quoted`, a name that is a value of its own comes in quotes, so
    /// that nobody takes the part B for a number called B.
    fn fill(&mut self, cmd: &str, quoted: bool) -> Res<String> {
        let ends = |c: char| c.is_whitespace() || ",=()".contains(c);
        // How far a name goes, with what is still to be filled in.
        let word = |text: &str| {
            let mut depth = 0;
            let own = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '.';
            text.find(|c: char| {
                depth += i32::from(c == '{') - i32::from(c == '}');
                depth == 0 && c != '}' && !own(c)
            })
            .unwrap_or(text.len())
        };
        let drawing = cmd.starts_with("print ");
        let mut out = String::with_capacity(cmd.len());
        let mut rest = cmd;
        while let Some(a) = rest.find('{') {
            let mut depth = 0;
            let end = rest[a..].bytes().position(|c| {
                depth += i32::from(c == b'{') - i32::from(c == b'}');
                depth == 0
            });
            let Some(b) = end.map(|b| a + b) else {
                return Err("a { without its }".into());
            };
            out += &rest[..a];
            let inside = &rest[a + 1..b];
            match self.inserted(inside) {
                Ok(text) if quoted && name(&text) && out.chars().last().is_none_or(ends) => {
                    // The whole word: {id}.tail.{i} is one name as well.
                    let more = word(&rest[b + 1..]);
                    let after = b + 1 + more;
                    if rest[after..].chars().next().is_none_or(ends) {
                        let tail = self.fill(&rest[b + 1..after], false)?;
                        out += &format!("'{text}{tail}'");
                        rest = &rest[after..];
                        continue;
                    }
                    out += &text;
                }
                Ok(text) => out += &text,
                // Style sheets have braces of their own.
                Err(_) if drawing => out += &rest[a..=b],
                Err(e) => return Err(format!("{{{inside:.60}}}: {e}")),
            }
            rest = &rest[b + 1..];
        }
        out += rest;
        Ok(out)
    }
    /// One value or several with commas, with a format like `:02` or `:.3f`.
    fn inserted(&mut self, text: &str) -> Res<String> {
        let (text, form) = match text.rsplit_once(':') {
            Some((t, f))
                if !f.is_empty()
                    && !t.contains('?')
                    && (f.bytes())
                        .all(|c| c.is_ascii_digit() || matches!(c, b'.' | b'f' | b'd')) =>
            {
                (t, f.trim_end_matches(['f', 'd']))
            }
            _ => (text, ""),
        };
        let mut eval = Eval::new(self, text);
        let mut all = vec![eval.any()?];
        while eval.take(",") {
            all.push(eval.any()?);
        }
        eval.end()?;
        let form = |v: &Value| -> Res<String> {
            let Num(n) = v else { return shown(v) };
            let (wide, fine) = form.split_once('.').unwrap_or((form, ""));
            let text = match fine.parse::<usize>() {
                Ok(fine) => format!("{n:.*}", fine.min(9)),
                Err(_) => shown(v)?,
            };
            let width = wide.parse::<usize>().unwrap_or(0).min(12);
            Ok(if wide.starts_with('0') {
                format!("{text:0>width$}")
            } else {
                text
            })
        };
        Ok(all.iter().map(form).collect::<Res<Vec<_>>>()?.join(","))
    }
    fn value(&mut self, text: &str) -> Res<Value> {
        let mut eval = Eval::new(self, text);
        let v = eval.any()?;
        eval.end()?;
        Ok(v)
    }
    fn set(&mut self, text: &str) -> Res<()> {
        let mut text = text;
        loop {
            // let {a}=2 names a as well.
            let braced = text.strip_prefix('{').and_then(|t| t.split_once('}'));
            let bare = braced.map(|(id, rest)| format!("{id}{rest}"));
            let head = bare.as_deref().unwrap_or(text);
            let (id, op, value) = assigned(head).ok_or("let name=value")?;
            let value = &text[text.len() - value.len()..];
            let mut eval = Eval::new(self, value);
            // let look=oak names the word.
            let v = plain(eval.any()?);
            let left = eval.rest().len();
            let v = match op {
                '=' => v,
                _ => {
                    let old = self.names.vars.get(id).cloned();
                    math(op, old.unwrap_or_else(|| Word(id.into())), v)?
                }
            };
            self.names.stale.remove(id);
            self.names.vars.insert(id.to_owned(), v);
            text = value[value.len() - left..].trim_start_matches([',', ' ']);
            if text.is_empty() {
                return Ok(());
            }
        }
    }
    fn each(&mut self, cmd: &str) -> Res<()> {
        const FORM: &str = "for i in 0..12 { commands with {i} }, or for a,b in [[1,oak],[2,ash]]";
        let (head, body, _) = cut(cmd).ok_or(FORM)?;
        let head = head[3..].trim();
        let (ids, all) = head
            .split_once(" in ")
            .or_else(|| head.split_once(char::is_whitespace))
            .ok_or(FORM)?;
        let ids: Vec<&str> = ids
            .trim_matches(['(', ')'])
            .split(',')
            .map(str::trim)
            .collect();
        if !ids.iter().all(|id| name(id)) {
            return Err(FORM.into());
        }
        // [l,r] are the two sides, also when a length was called l before.
        let words: Vec<&str> = all.split([',', '[', ']', '(', ')', ' ']).collect();
        let sides = [["l", "r"], ["L", "R"]];
        let sides = sides.iter().find(|s| s.iter().all(|w| words.contains(w)));
        let live = |w: &&str| self.names.vars.contains_key(*w) && !self.names.stale.contains(*w);
        let hidden: Vec<(String, Value)> = match sides.filter(|s| !s.iter().all(live)) {
            Some(s) => (s.iter())
                .filter_map(|w| self.names.vars.remove_entry(*w))
                .collect(),
            None => vec![],
        };
        let items = self.items(all.trim());
        self.names.vars.extend(hidden);
        let items = items?;
        let old: Vec<_> = ids
            .iter()
            .map(|id| self.names.vars.get(*id).cloned())
            .collect();
        let before: std::collections::HashSet<String> = self.names.vars.keys().cloned().collect();
        for id in &ids {
            self.names.stale.remove(*id);
        }
        let mark = self.rounds.len();
        for (n, item) in items.into_iter().enumerate() {
            if self.stop {
                break;
            }
            self.rounds.truncate(mark);
            let label = shown(&item).unwrap_or_else(|_| n.to_string());
            self.rounds.push((ids.join(","), format!("{label:.24}")));
            match (&ids[..], item) {
                ([id], item) => {
                    self.names.vars.insert((*id).into(), item);
                }
                (_, List(parts)) if parts.len() == ids.len() => {
                    for (id, v) in ids.iter().zip(parts) {
                        self.names.vars.insert((*id).into(), v);
                    }
                }
                // Two names over plain values: a count and the value.
                ([count, id], item) if !matches!(item, List(_)) => {
                    self.names.vars.insert((*count).into(), Num(n as f64));
                    self.names.vars.insert((*id).into(), item);
                }
                _ => return Err(format!("every item needs {} values", ids.len())),
            }
            self.body(body);
            if self.leave.take() == Some(true) {
                break;
            }
        }
        self.rounds.truncate(mark);
        for (id, old) in ids.iter().zip(old) {
            match old {
                Some(v) => self.names.vars.insert((*id).into(), v),
                None => self.names.vars.remove(*id),
            };
        }
        let made = self.names.vars.keys().filter(|k| !before.contains(*k));
        self.names.stale.extend(made.cloned());
        Ok(())
    }
    fn items(&mut self, text: &str) -> Res<Vec<Value>> {
        // 0..{n} says the same as 0..n.
        let text = text.replace(['{', '}'], "");
        if let Some((a, b)) = text.split_once("..") {
            let (b, step) = b
                .split_once(" step ")
                .map_or((b, None), |(b, s)| (b, Some(s)));
            let (b, last) = b.strip_prefix('=').map_or((b, false), |b| (b, true));
            let step = step.map(|s| self.value(s)).transpose()?;
            let step = step.map_or(Ok(1.), |s| number(&s))?;
            let (a, b) = (self.value(a)?, self.value(b)?);
            return range(
                number(&a)?,
                number(&b)? + if last { 1e-9 } else { 0. },
                step,
            );
        }
        match self.value(&text)? {
            Num(n) => range(0., n, 1.),
            List(all) => Ok(all),
            v => Err(format!(
                "{} is no list or count",
                shown(&v).unwrap_or_default()
            )),
        }
    }
    fn choose(&mut self, cmd: &str) -> Res<()> {
        let mut rest = cmd;
        while let Some((head, body, tail)) = cut(rest) {
            let head = head.trim();
            let head = head.strip_prefix("else").unwrap_or(head).trim();
            let yes = match head.strip_prefix("if") {
                Some(test) => truth(&self.value(&test.replace(['{', '}'], ""))?),
                None => true,
            };
            if yes {
                self.body(body);
                break;
            }
            rest = tail.trim_start_matches([' ', ';']);
        }
        Ok(())
    }
    fn define(&mut self, cmd: &str) -> Res<()> {
        const FORM: &str = "def name(a,b=1) { commands with {a} }";
        let short = short(cmd);
        let (head, body) = match short {
            Some(both) => both,
            None => {
                let (head, body, _) = cut(cmd).ok_or(FORM)?;
                (&head[3..], body)
            }
        };
        let head = head.trim();
        let (id, args) = head.split_once('(').unwrap_or((head, ")"));
        let id = id.trim();
        let ours = ["for", "if", "def", "let", "seed", "else", "body"];
        if !name(id) || ours.contains(&id) {
            return Err(format!("{FORM}, and {id:.24} must be a new word"));
        }
        let args = args
            .trim_end()
            .trim_end_matches(')')
            .split(',')
            .map(str::trim);
        let args = args.filter(|a| !a.is_empty()).map(|a| {
            let (a, v) = a.split_once('=').map_or((a, None), |(a, v)| (a, Some(v)));
            (a.trim().to_owned(), v.map(|v| v.trim().to_owned()))
        });
        let def = Def {
            at: self.at,
            args: args.collect(),
            body: body.trim().to_owned(),
            formula: short.is_some(),
        };
        self.names.defs.insert(id.into(), Arc::new(def));
        Ok(())
    }
    /// The value of a short def.
    fn worked(&mut self, id: &str, def: &Def, args: Vec<Value>) -> Res<Value> {
        if args.len() > def.args.len() || self.within.len() > 24 {
            return Err(format!("{id} takes {} values", def.args.len()));
        }
        let mut given = args.into_iter();
        let mut own = vec![];
        for (key, fallback) in &def.args {
            let v = match (given.next(), fallback) {
                (Some(v), _) => v,
                (None, Some(v)) => self.value(v)?,
                _ => return Err(format!("{id} takes {} values", def.args.len())),
            };
            own.push((key.clone(), plain(v)));
        }
        let outside = self.names.vars.clone();
        self.names.vars.extend(own);
        self.within.push(id.into());
        let v = self.value(&def.body);
        self.within.pop();
        self.names.vars = outside;
        v
    }
    /// Sums without braces, as in `0,.4+.02*i,1`, where only a number fits.
    fn loose(&mut self, text: String) -> String {
        const FORMULAS: [&str; 7] = [
            "shader", "print", "carve", "coat", "etch", "import", "style",
        ];
        let mut words = text.split(' ');
        if self.names.vars.is_empty()
            || !text.contains(['+', '*', '-'])
            || words.next().is_none_or(|w| FORMULAS.contains(&w))
        {
            return text;
        }
        let mut changed = false;
        let done: Vec<String> = (text.split(' ').enumerate())
            .map(|(k, word)| {
                if k < 2 || word.contains(['=', '/', '{', '"', '\'', '<']) {
                    return word.to_owned();
                }
                let lead = usize::from(word.starts_with(['@', '^']));
                let parts = word[lead..].split(',').map(|part| {
                    let sum = part.len() < 48
                        && part.get(1..).is_some_and(|p| p.contains(['+', '*', '-']))
                        && part.contains(|c: char| c.is_ascii_digit() || c == '(')
                        && self.sums(part);
                    match sum.then(|| self.value(part)) {
                        Some(Ok(Num(n))) => {
                            changed = true;
                            shown(&Num(n)).unwrap_or_else(|_| part.to_owned())
                        }
                        _ => part.to_owned(),
                    }
                });
                let parts: Vec<_> = parts.collect();
                format!("{}{}", &word[..lead], parts.join(","))
            })
            .collect();
        if changed { done.join(" ") } else { text }
    }
    /// Whether every name in it is a number, and there is one.
    fn sums(&self, part: &str) -> bool {
        let mut names = (part.split(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '.'))
            .filter(|w| w.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_'))
            .peekable();
        names.peek().is_some() && names.all(|w| matches!(self.names.vars.get(w), Some(Num(_))))
    }
    fn call(&mut self, id: &str, text: &str) -> Res<()> {
        let def = self.names.defs[id].clone();
        let form = || {
            let args: Vec<_> = def.args.iter().map(|a| a.0.as_str()).collect();
            format!("{id}({})", args.join(","))
        };
        let inside = text
            .strip_prefix('(')
            .and_then(|t| t.trim_end().strip_suffix(')'));
        let commas = inside.is_some();
        let text = inside.unwrap_or(text).to_owned();
        let text = if text.contains('{') {
            self.fill(&text, true)?
        } else {
            text
        };
        let mut given: HashMap<String, Value> = HashMap::new();
        let mut next = 0;
        let mut eval = Eval::new(self, &text);
        while !eval.rest().is_empty() {
            let named = assigned(eval.rest()).filter(|a| a.1 == '=');
            let key = if let Some((key, _, value)) = named {
                let key = key.to_owned();
                eval.at = eval.text.len() - value.len();
                key
            } else {
                next += 1;
                def.args.get(next - 1).ok_or_else(form)?.0.clone()
            };
            if !def.args.iter().any(|a| a.0 == key) {
                return Err(form());
            }
            // Without commas a space ends the value.
            let v = if let Some(n) = placed(eval.rest()).filter(|_| commas) {
                let text = eval.rest()[..n].trim_end().to_owned();
                eval.at += n;
                Text(text)
            } else if let Some(word) = bare(eval.rest())
                .filter(|w| commas && eval.run.names.stale.contains(*w))
                .map(str::to_owned)
            {
                eval.at += word.len();
                Text(word)
            } else if commas {
                eval.any()?
            } else {
                eval.word()?
            };
            given.insert(key, plain(v));
            if !eval.take(",") && commas && !eval.rest().is_empty() {
                return Err(form());
            }
        }
        for (key, fallback) in &def.args {
            if !given.contains_key(key) {
                let v = fallback.as_ref().ok_or_else(form)?;
                let v = plain(self.value(v)?);
                given.insert(key.clone(), v);
            }
        }
        // Names of its own do not touch those outside.
        let outside = self.names.vars.clone();
        let stale = std::mem::take(&mut self.names.stale);
        self.names.vars.extend(given);
        let tell = self.tell;
        if def.at != 0 {
            self.tell = def.at;
        }
        self.body(&def.body);
        self.tell = tell;
        self.names.vars = outside;
        self.names.stale = stale;
        Ok(())
    }
}
/// The length of a drawing's `translate(-12 215) scale(1 -1)`, which is no
/// formula of ours.
fn placed(text: &str) -> Option<usize> {
    [
        "translate(",
        "scale(",
        "rotate(",
        "matrix(",
        "skewX(",
        "skewY(",
    ]
    .iter()
    .find(|k| text.starts_with(**k))?;
    let mut depth = 0;
    let end = text.bytes().position(|c| {
        depth += i32::from(c == b'(') - i32::from(c == b')');
        depth == 0 && c == b','
    });
    Some(end.unwrap_or(text.len()))
}
impl Run<'_> {
    /// `body ID KIND`: a finished creature from the recipes on board. They are
    /// written in this very language and leave nothing behind but its parts.
    fn creature(&mut self, text: &str) -> Res<()> {
        let text = self.filled(text)?;
        let kinds = || BODIES.map(|b| b.0).join("|");
        let form = || format!("body ID {} [h=m] [skin=..]", kinds());
        let mut words = text.split_whitespace();
        let (id, kind) = words.next().zip(words.next()).ok_or_else(form)?;
        let kin = KIN.iter().find(|k| k.0.split(' ').any(|n| n == kind));
        let (kind, usual) = kin.map_or((kind, ""), |k| (k.1, k.2));
        let recipe = BODIES.iter().find(|b| b.0 == kind).ok_or_else(form)?.1;
        // What is written counts, the rest is as usual for such an animal.
        let mut options: Vec<&str> = words.collect();
        let given = |o: &str| {
            let key = o.split('=').next();
            options.iter().any(|w| w.split('=').next() == key)
        };
        let more: Vec<&str> = usual.split_whitespace().filter(|o| !given(o)).collect();
        let shape = recipe.lines().find(|l| l.starts_with("def "));
        let bare = options.contains(&"skin=off");
        options.extend(more.into_iter().filter(|o| {
            // Without its skin only the shape has options.
            let key = o.split('=').next().unwrap_or_default();
            let takes = |l: &str| {
                l.split(['(', ','])
                    .any(|a| a.trim().starts_with(&format!("{key}=")))
            };
            !bare || shape.is_some_and(takes)
        }));
        let saved = (self.names.clone(), self.tell);
        self.names.vars.clear();
        self.names.stale.clear();
        let extra = if kind == "human" { &LAYERS[..] } else { &[] };
        for recipe in [recipe].iter().chain(extra.iter().map(|l| &l.1)) {
            for def in mend::commands(recipe) {
                self.define(def)?;
            }
        }
        // Asked for again, it takes the place of the one that is there.
        let moving = recipe
            .lines()
            .any(|l| l.starts_with("def ") && l.contains("walk("));
        if self.names.there.contains(id) || moving && self.names.jointed {
            self.body(&format!("autorig {id} vacate"));
        }
        let done = self.dressed(id, kind, options, recipe);
        (*self.names, self.tell) = saved;
        Arc::make_mut(&mut self.names.there).insert(id.to_owned());
        self.still = false;
        done
    }
    /// `building ID KIND`: a house from the recipe on board, set down where it
    /// is wanted.
    fn building(&mut self, text: &str) -> Res<()> {
        let text = self.filled(text)?;
        let form = || format!("building ID {} [options]", HOUSES.join("|"));
        let mut words = text.split_whitespace().peekable();
        let id = words.next().ok_or_else(form)?;
        let kind = words.next_if(|w| !w.contains('=')).unwrap_or("cottage");
        let kind = (HOUSE_NAMES.iter())
            .find(|k| k.1.split(' ').any(|n| n == kind))
            .map_or(kind, |k| k.0);
        if !HOUSES.contains(&kind) {
            return Err(form());
        }
        let (mut own, mut place) = (vec![format!("kind={kind}")], vec![]);
        let saved = (self.names.clone(), self.tell);
        self.names.vars.clear();
        self.names.stale.clear();
        for def in mend::commands(HOUSE) {
            self.define(def)?;
        }
        let mut wrong = None;
        for w in words {
            let Some((key, v)) = w.split_once('=') else {
                wrong = Some(form());
                break;
            };
            let v = match v {
                "on" => "1",
                "off" => "0",
                v => v,
            };
            let args = &self.names.defs["building"].args;
            match key {
                "at" | "turn" | "on" => place.push(w.to_owned()),
                "size" => match v.split_once(',') {
                    Some((x, y)) => own.push(format!("w={x},d={y}")),
                    None => own.push(format!("w={v},d={v}")),
                },
                "tint" | "trim" | "accent" => {
                    own.push(format!("{key}='{}'", v.trim_start_matches('#')))
                }
                "kind" | "id" => wrong = Some(form()),
                _ if args.iter().any(|a| a.0 == key) => {
                    let number = v.parse::<f64>().is_ok();
                    own.push(if number {
                        format!("{key}={v}")
                    } else {
                        format!("{key}='{v}'")
                    });
                }
                _ => {
                    let mut all: Vec<&str> = args[2..].iter().map(|a| a.0.as_str()).collect();
                    all.extend(["size", "at", "turn", "on"]);
                    wrong = Some(format!(
                        "{key:.24} is no option of a building. It takes {}",
                        all.join(" ")
                    ));
                }
            }
        }
        let done = match wrong {
            Some(e) => Err(e),
            None => {
                if self.names.there.contains(id) {
                    self.body(&format!("autorig {id} vacate"));
                }
                self.call("building", &format!("({id},{})", own.join(",")))
            }
        };
        if done.is_ok() && !place.is_empty() {
            self.body(&format!("settle {id}.* {}", place.join(" ")));
        }
        (*self.names, self.tell) = saved;
        Arc::make_mut(&mut self.names.there).insert(id.to_owned());
        done
    }
    fn dressed(&mut self, id: &str, kind: &str, options: Vec<&str>, recipe: &str) -> Res<()> {
        let options: Vec<&str> = (options.into_iter())
            .map(|o| match o.split_once('=') {
                Some(("sex" | "gender", "m" | "male" | "man" | "boy")) => "sex=0",
                Some(("sex" | "gender", "f" | "female" | "woman" | "girl")) => "sex=1",
                _ => o,
            })
            .collect();
        let defs: Vec<&str> = (recipe.lines())
            .filter_map(|l| Some(l.strip_prefix("def ")?.split_once('(')?.0))
            .collect();
        let coats: Vec<&str> = (defs.iter())
            .filter_map(|d| d.strip_suffix("coat"))
            .collect();
        // A recipe for several kinds is told which one.
        let (make, gait) = (defs[0], defs.iter().find(|d| d.ends_with("walk")));
        let mut coat = coats.first().copied();
        let (mut at, mut own, mut worn) = (None, vec![], vec![]);
        // Clothes, hair, beard and hat go over a person: the def of each and
        // its color.
        let mut over: Vec<(String, Option<&str>)> = vec![];
        let takes = |run: &Self, def: &str, key: &str| {
            (run.names.defs.get(def)).is_some_and(|d| d.args[1..].iter().any(|a| a.0 == key))
        };
        for o in &options {
            let (key, v) = o.split_once('=').ok_or("options are key=value")?;
            match key {
                "skin" if v == "off" => coat = None,
                "skin" => {
                    let known = coats.iter().find(|c| **c == v);
                    coat = Some(known.ok_or_else(|| format!("skin={}|off", coats.join("|")))?);
                }
                "rig" if gait.is_some() => self.still = v == "off",
                "at" => at = Some(vec3(&v.split(',').collect::<Vec<_>>())?),
                "wear" | "hair" | "beard" | "hat" if kind == "human" && v != "off" => {
                    let (style, color) = match v.split_once(':') {
                        Some((style, color)) => (style, Some(color)),
                        None => (v, None),
                    };
                    let known = styles(key);
                    let style = style.strip_suffix(key).unwrap_or(style);
                    let style = ALIKE
                        .iter()
                        .find(|a| a.0 == key && a.2.split(' ').any(|w| w == style))
                        .map_or(style, |a| a.1);
                    if style == "off" {
                        continue;
                    }
                    if !known.contains(&style) {
                        return Err(format!("{key}={}|off", known.join("|")));
                    }
                    over.push((format!("{style}{key}"), color));
                }
                _ => {}
            }
        }
        // A hat goes over the hair, however they are written.
        over.sort_by_key(|(d, _)| {
            ["wear", "hair", "beard"]
                .iter()
                .position(|l| d.ends_with(l))
                .unwrap_or(3)
        });
        let layer = |key: &str| kind == "human" && ["wear", "hair", "beard", "hat"].contains(&key);
        // Beard and brows are of one color with the hair.
        let mane = (over.iter())
            .filter(|(d, _)| d.ends_with("hair") || d.ends_with("beard"))
            .find_map(|(_, c)| *c);
        // A wizard is old all over.
        let old = over.iter().any(|(d, _)| d == "wizardbeard");
        let mane = mane.or(old.then_some("cfc9be"));
        let gloved = (over.iter()).any(|(d, _)| d == "spacewear" || d == "uniformwear");
        if gloved && !options.iter().any(|o| o.starts_with("gloves=")) {
            worn.push("gloves='#edeae0'".into());
        }
        if let Some(c) = mane.filter(|_| !options.iter().any(|o| o.starts_with("brow="))) {
            worn.push(format!("brow='#{}'", c.trim_start_matches('#')));
        }
        let mut dress: Vec<Vec<String>> = (over.iter())
            .map(|(d, c)| {
                let color = c.or(mane.filter(|_| d.ends_with("beard") || d.ends_with("hair")));
                // A hood belongs to the coat.
                let cloth = options.iter().find_map(|o| o.strip_prefix("main="));
                let color = color.or(cloth.filter(|_| d == "hoodhat" || d == "wizardhat"));
                let key = if d.ends_with("wear") { "main" } else { "color" };
                (color
                    .iter()
                    .map(|c| format!("{key}='#{}'", c.trim_start_matches('#'))))
                .collect()
            })
            .collect();
        // Joints stay where they are made, so what stands elsewhere has none.
        self.still |= at.is_some() && gait.is_some();
        let coat = coat.map(|c| format!("{c}coat"));
        if takes(self, make, "kind") {
            own.push(format!("kind={kind}"));
            worn.push(format!("kind={kind}"));
        }
        for o in options {
            let (key, v) = o.split_once('=').unwrap();
            if matches!(key, "skin" | "at") || key == "rig" && gait.is_some() || layer(key) {
                continue;
            }
            let mut fits = false;
            for (args, (def, _)) in dress.iter_mut().zip(&over) {
                if takes(self, def, key) {
                    fits = true;
                    let v = match key {
                        "main" | "second" | "trim" => format!("'#{}'", v.trim_start_matches('#')),
                        _ => v.to_owned(),
                    };
                    args.push(format!("{key}={v}"));
                }
            }
            let (body, skin) = (
                takes(self, make, key),
                coat.as_ref().is_some_and(|c| takes(self, c, key)),
            );
            if !body && !skin && !fits {
                let mut all: Vec<&str> = vec!["skin", "at"];
                if kind == "human" {
                    all.extend(["wear", "main", "second", "trim", "hair", "beard", "hat"]);
                }
                for d in [Some(make), coat.as_deref()].into_iter().flatten() {
                    let more = self.names.defs[d].args[1..].iter().map(|a| a.0.as_str());
                    all.extend(more);
                }
                let mut seen = std::collections::HashSet::new();
                all.retain(|a| seen.insert(*a));
                return Err(format!(
                    "{key:.24} is no option of {kind}. It takes {}",
                    all.join(" ")
                ));
            }
            // Colors are written like everywhere else, RRGGBB.
            let told = |run: &Self, def: &str| {
                let of = run.names.defs[def].args.iter().find(|a| a.0 == key);
                let hex = |v: &str| v.len() == 6 && v.bytes().all(|c| c.is_ascii_hexdigit());
                let usual = of.and_then(|a| a.1.as_deref()).unwrap_or_default();
                match usual.starts_with("'#") || usual == "auto" && hex(v) {
                    true => format!("{key}='#{}'", v.trim_start_matches('#')),
                    false => o.to_owned(),
                }
            };
            if body {
                own.push(told(self, make));
            }
            if let Some(coat) = coat.as_ref().filter(|_| skin) {
                worn.push(told(self, coat));
            }
        }
        self.call(make, &format!("{id} {}", own.join(" ")))?;
        if let Some(coat) = coat {
            self.call(&coat, &format!("{id} {}", worn.join(" ")))?;
        }
        for (args, (def, _)) in dress.iter().zip(&over) {
            self.call(def, &format!("{id} {}", args.join(" ")))?;
        }
        if let Some(gait) = gait.filter(|_| !self.still) {
            // The clips fit the shape, whatever of it they ask for.
            own.retain(|o| takes(self, gait, o.split('=').next().unwrap_or_default()));
            self.call(gait, &format!("{id} {}", own.join(" ")))?;
        }
        if let Some(Vec3 { x, y, z }) = at {
            self.body(&format!("move {id},{id}.* {x} {y} {z}"));
        }
        Ok(())
    }
}
/// Houses, and other words for them.
const HOUSE: &str = include_str!("buildings/house.jolt");
pub(super) const HOUSES: [&str; 9] = [
    "cottage", "timber", "brick", "adobe", "villa", "cabin", "shop", "barn", "tower",
];
const HOUSE_NAMES: [(&str, &str); 9] = [
    ("cottage", "house hut farmhouse"),
    ("timber", "medieval halftimbered tudor tavern inn"),
    ("brick", "townhouse terrace"),
    ("adobe", "desert mudbrick pueblo egyptian arab"),
    ("villa", "mediterranean italian spanish"),
    ("cabin", "log lodge western wood"),
    ("shop", "store bakery cafe"),
    ("barn", "farm stable shed warehouse"),
    ("tower", "watchtower keep castle"),
];
/// Recipes of whole creatures: a def with the name of the kind, and one for
/// each of its skins that ends in `coat`.
const BODIES: [(&str, &str); 46] = [
    ("ant", INSECT),
    ("bear", include_str!("bodies/bear.jolt")),
    ("beetle", INSECT),
    ("cow", HOOF),
    ("crocodile", REPTILE),
    ("crow", BIRD),
    ("deer", HOOF),
    ("dog", BEAST),
    ("dolphin", FISH),
    ("dragon", include_str!("bodies/dragon.jolt")),
    ("eagle", BIRD),
    ("elephant", HOOF),
    ("fish", FISH),
    ("fox", BEAST),
    ("frog", SMALL),
    ("giraffe", HOOF),
    ("goat", HOOF),
    ("griffin", BIRD),
    ("horse", HOOF),
    ("housecat", BEAST),
    ("human", include_str!("bodies/human.jolt")),
    ("leopard", BEAST),
    ("lion", BEAST),
    ("lizard", REPTILE),
    ("mantis", INSECT),
    ("monkey", SMALL),
    ("octopus", FISH),
    ("owl", BIRD),
    ("panther", BEAST),
    ("parrot", BIRD),
    ("penguin", SMALL),
    ("pig", HOOF),
    ("rabbit", SMALL),
    ("raptor", REPTILE),
    ("rat", SMALL),
    ("ray", FISH),
    ("rhino", HOOF),
    ("shark", FISH),
    ("sheep", HOOF),
    ("snake", SMALL),
    ("spider", INSECT),
    ("tiger", BEAST),
    ("tortoise", REPTILE),
    ("whale", FISH),
    ("wolf", BEAST),
    ("zebra", HOOF),
];
/// Names, the kind that makes them and the options that go with it.
const KIN: [(&str, &str, &str); 66] = [
    ("horse", "horse", "h=1.55"),
    ("pony", "horse", "h=1.1 leg=.85 build=1.2 mane=1.4"),
    (
        "unicorn",
        "horse",
        "h=1.5 horns=1 mane=1.5 hair=dcd2ea main=f1ede6 second=e4dccf pale=ffffff dark=b9a9c9",
    ),
    ("zebra", "zebra", "h=1.4"),
    ("deer stag", "deer", "h=1.2"),
    ("elk", "deer", "h=1.45 build=1.15"),
    ("doe", "deer", "h=1 horns=0"),
    ("fawn", "deer", "h=.6 horns=0 spots=1"),
    ("cow", "cow", "h=1.45"),
    ("calf", "cow", "h=.85 horns=0"),
    ("bull ox", "cow", "h=1.55 build=1.25 horns=2 main=4a2c1c"),
    ("highland", "cow", "h=1.25 mane=2 main=a4602e"),
    ("pig hog", "pig", "h=.78"),
    ("piglet", "pig", "h=.3"),
    ("sheep ewe", "sheep", "h=.8"),
    ("lamb", "sheep", "h=.45"),
    ("goat", "goat", "h=.8"),
    ("elephant", "elephant", "h=3.2"),
    ("giraffe", "giraffe", "h=3.35"),
    ("rhino rhinoceros", "rhino", "h=1.7"),
    (
        "shark greatwhite",
        "shark",
        "h=3.4 main=4f5b67 second=2b3742",
    ),
    ("dolphin porpoise", "dolphin", "h=2.4"),
    ("whale humpback", "whale", "h=12"),
    ("fish clownfish reeffish", "fish", "h=.3"),
    ("octopus", "octopus", "h=1.4"),
    ("ray stingray manta mantaray", "ray", "h=1.8"),
    ("rabbit bunny hare", "rabbit", "h=.35"),
    ("frog toad treefrog", "frog", "h=.2"),
    ("monkey chimp chimpanzee ape", "monkey", "h=.9"),
    ("penguin", "penguin", "h=1"),
    ("rat", "rat", "h=.14"),
    ("mouse", "rat", "h=.07 ear=1.35 main=b59f86 second=6b5644"),
    ("snake cobra", "snake", "h=.6"),
    ("griffin gryphon griffon", "griffin", "h=1.6"),
    ("eagle", "eagle", "h=.8"),
    (
        "hawk falcon",
        "eagle",
        "h=.5 build=.9 beak=.8 main=6f5138 second=d8c3a0 tip=2a1d16",
    ),
    ("owl", "owl", "h=.45"),
    (
        "snowyowl",
        "owl",
        "h=.55 main=cfcac0 second=fbf9f4 tip=57504a",
    ),
    ("crow raven", "crow", "h=.4"),
    ("tortoise turtle", "tortoise", "h=.45"),
    (
        "seaturtle",
        "tortoise",
        "h=.4 sea=1 main=6d7a5c shell=5f5a38",
    ),
    ("raptor velociraptor dinosaur dino", "raptor", "h=1.2"),
    (
        "trex tyrannosaurus",
        "raptor",
        "h=3.2 build=1.4 neck=.95 leg=.88 main=7a6242 second=2b2119",
    ),
    ("crocodile alligator croc", "crocodile", "h=.5"),
    ("lizard iguana", "lizard", "h=.3"),
    ("gecko", "lizard", "h=.1 variant=gecko"),
    ("komodo", "lizard", "h=.4 variant=komodo"),
    ("wolf", "wolf", "h=.8"),
    ("fox", "fox", "h=.4"),
    ("tiger", "tiger", "h=.95"),
    ("lion", "lion", "h=1.1"),
    ("lioness", "lion", "h=1 mane=0"),
    ("puma cougar", "lion", "h=.7 mane=0 main=a87b52"),
    ("leopard jaguar", "leopard", "h=.7"),
    ("panther", "panther", "h=.7"),
    ("housecat cat kitten", "housecat", "h=.28"),
    ("dog shepherd", "dog", "h=.62"),
    ("retriever labrador", "dog", "h=.6 ear_drop=1"),
    ("husky shiba", "dog", "h=.58 tail_curl=1"),
    ("grizzly", "bear", ""),
    (
        "blackbear",
        "bear",
        "h=.92 build=.9 hump=.12 main=1a1818 tip=262322 dark=100f0f muzzle_col=7b5a3c",
    ),
    (
        "polarbear",
        "bear",
        "h=1.22 hump=.1 muzzle=1.18 neck=1.35 ear=.72 main=ebe4d6 tip=f5f2ea dark=d7cebc muzzle_col=e8e1d2",
    ),
    (
        "panda",
        "bear",
        "h=.8 build=1.14 muzzle=.68 neck=.82 panda=1",
    ),
    ("wyvern", "dragon", "legs=2"),
    ("person man", "human", "sex=0"),
    ("woman", "human", "sex=1"),
];
/// A value that is nothing but a word, up to the next comma.
fn bare(text: &str) -> Option<&str> {
    let word = text.split(',').next()?.trim_end();
    name(word).then_some(word)
}
/// What goes over a person. The defs of a layer end in its name.
const LAYERS: [(&[&str], &str); 3] = [
    (&["wear"], include_str!("bodies/wear.jolt")),
    (&["hair", "beard"], include_str!("bodies/hair.jolt")),
    (&["hat"], include_str!("bodies/hat.jolt")),
];
/// Other words for a style: the layer, the style and what it is also called.
const ALIKE: [(&str, &str, &str); 36] = [
    ("wear", "trench", "coat trenchcoat detective spy"),
    (
        "wear",
        "uniform",
        "guard marching bandsman hussar officer parade military navy captain general",
    ),
    (
        "wear",
        "tactical",
        "soldier army police swat combat commando mercenary",
    ),
    (
        "wear",
        "apron",
        "chef cook baker smith blacksmith barber waiter butcher",
    ),
    ("wear", "space", "spacesuit astronaut cosmonaut"),
    ("wear", "suit", "tuxedo business butler jacket formal"),
    ("wear", "robe", "wizard mage monk priest kimono"),
    ("wear", "armor", "armour knight plate"),
    ("wear", "casual", "hoodie street jeans modern"),
    ("wear", "dress", "gown skirt"),
    (
        "wear",
        "tunic",
        "medieval adventurer ranger traveller traveler elf peasant",
    ),
    (
        "wear",
        "overalls",
        "farmer worker mechanic dungarees plumber",
    ),
    ("hair", "off", "bald none"),
    ("hair", "short", "crew side parted"),
    ("hair", "curly", "curls afro"),
    ("hair", "bob", "medium"),
    ("hair", "long", "straight"),
    ("hair", "spiky", "spikes mohawk messy"),
    ("hair", "braid", "braids plait"),
    ("beard", "off", "none"),
    ("beard", "moustache", "mustache"),
    ("beard", "full", "long big"),
    ("hat", "off", "none"),
    ("hat", "fedora", "detective trilby"),
    ("hat", "wizard", "witch mage"),
    ("hat", "hood", "cowl"),
    ("hat", "cap", "baseball"),
    ("hat", "helmet", "knight armor"),
    ("hat", "shako", "marching bandsman hussar guard"),
    ("hat", "peaked", "officer police kepi pilot navy military"),
    ("hat", "combat", "soldier army tactical swat"),
    ("hat", "chef", "cook toque baker"),
    ("hat", "space", "astronaut cosmonaut visor"),
    ("hat", "beanie", "knit wool"),
    ("hat", "cowboy", "stetson western"),
    ("hat", "pirate", "tricorn captain"),
];
fn styles(layer: &str) -> Vec<&'static str> {
    let all = LAYERS.iter().filter(|l| l.0.contains(&layer));
    all.flat_map(|l| l.1.lines())
        .filter_map(|l| {
            l.strip_prefix("def ")?
                .split_once("(id")?
                .0
                .strip_suffix(layer)
        })
        .filter(|name| !name.is_empty())
        .collect()
}
/// One recipe with a `kind`, joints and clips of its own.
const INSECT: &str = include_str!("bodies/insect.jolt");
const REPTILE: &str = include_str!("bodies/reptile.jolt");
const BIRD: &str = include_str!("bodies/bird.jolt");
const BEAST: &str = include_str!("bodies/beast.jolt");
const HOOF: &str = include_str!("bodies/hoof.jolt");
const FISH: &str = include_str!("bodies/fish.jolt");
const SMALL: &str = include_str!("bodies/small.jolt");
/// Commands a body goes without when it stands somewhere as a statue.
const RIGGING: [&str; 11] = [
    "joint",
    "controller",
    "bind",
    "skin",
    "weightedit",
    "clip",
    "track",
    "key",
    "swing",
    "iksolve",
    "copyrot",
];
/// The recipe behind a name: itself, or the one a relative is made from.
pub(super) fn body_kind(name: &str) -> Option<&'static str> {
    let kin = KIN.iter().find(|k| k.0.split(' ').any(|n| n == name));
    let name = kin.map_or(name, |k| k.1);
    BODIES.iter().map(|b| b.0).find(|b| *b == name)
}
pub(super) fn known_bodies(names: &[&str]) -> bool {
    !names.is_empty() && names.iter().all(|n| body_kind(n).is_some())
}
/// What bodies of these kinds, or of every kind, take with its usual values.
pub(super) fn bodies(kinds: &[&str]) -> String {
    let mut out = String::from(
        "Options of each, with what they are when left out (auto and -1: as the animal has it, h: its real size). h is the height at the shoulder (human and small animals: all of it, fish and whales: the length). mane=0..2, tail, ears, horns and coat are there: change options, not parts. Only the bear wants fur ID coat. Then autorig ID,ID.*, moves.",
    );
    for (i, (_, recipe)) in BODIES.iter().enumerate() {
        let same = |b: &&(&str, &str)| std::ptr::eq(b.1, *recipe);
        if BODIES[..i].iter().any(|b| same(&b)) {
            continue;
        }
        let all: Vec<_> = BODIES.iter().filter(same).map(|b| b.0).collect();
        if !kinds.is_empty()
            && !kinds
                .iter()
                .any(|k| body_kind(k).is_some_and(|k| all.contains(&k)))
        {
            continue;
        }
        out += &format!("\n  {}:", all.join(", "));
        let mut clips: Vec<&str> = (recipe.lines())
            .filter_map(|l| l.trim_start().strip_prefix("clip ")?.split(' ').next())
            .map(|c| if c.starts_with('{') { "Walk" } else { c })
            .collect();
        clips.sort_unstable();
        clips.dedup();
        if !clips.is_empty() {
            out += &format!(
                " comes with joints and the clips {}, no autorig. rig=off without |",
                clips.join(", ")
            );
        }
        let kin: Vec<_> = (KIN.iter().filter(|k| all.contains(&k.1)))
            .flat_map(|k| k.0.split(' '))
            .filter(|n| !all.contains(n))
            .collect();
        if !kin.is_empty() {
            out += &format!(" also as {} |", kin.join(" "));
        }
        let defs = || recipe.lines().filter_map(|l| l.strip_prefix("def "));
        let make = defs().find_map(|l| l.split('(').next()).unwrap_or_default();
        for line in defs() {
            let Some((name, args)) = line.split_once('(') else {
                continue;
            };
            if name != make && !name.ends_with("coat") {
                continue;
            }
            if let Some(skin) = name.strip_suffix("coat") {
                out += &format!(" | skin={skin}");
            }
            let args = args.split(')').next().unwrap_or_default();
            for a in args.split(',').skip(1) {
                let a = a.trim().replace(['\'', '#'], "");
                let key = a.split('=').next().unwrap_or_default();
                if key == "kind" {
                    continue;
                }
                if !out.lines().last().unwrap().contains(&format!(" {key}=")) {
                    out += &format!(" {a}");
                }
            }
        }
        if all[0] == "human" {
            out += &format!(
                " | wear={} main=RRGGBB second= trim=",
                styles("wear").join("|")
            );
            for layer in ["hair", "beard", "hat"] {
                out += &format!(" {layer}={}[:RRGGBB]", styles(layer).join("|"));
            }
        }
    }
    out
}
/// Commands keep their names.
fn scene_word(id: &str) -> bool {
    capabilities::signature(id).is_some()
}

fn range(a: f64, b: f64, step: f64) -> Res<Vec<Value>> {
    let n = ((b - a) / step).ceil();
    if !n.is_finite() || n > 100_000. {
        return Err("a range needs fewer than 100000 steps".into());
    }
    Ok((0..n.max(0.) as usize)
        .map(|i| Num(a + i as f64 * step))
        .collect())
}
fn number(v: &Value) -> Res<f64> {
    match v {
        Num(n) => Ok(*n),
        Text(t) => t.parse().map_err(|_| format!("{t:.40} is not a number")),
        Word(w) => Err(unknown(w)),
        List(_) => Err("a list is not a number".into()),
    }
}
fn unknown(w: &str) -> String {
    format!("nothing is called {w:.40}, set it with let {w:.40}=..")
}
/// A word among values stands for itself.
fn plain(v: Value) -> Value {
    match v {
        Word(w) => Text(w),
        List(all) => List(all.into_iter().map(plain).collect()),
        v => v,
    }
}
fn truth(v: &Value) -> bool {
    match v {
        Num(n) => *n != 0.,
        Text(t) | Word(t) => !t.is_empty(),
        List(l) => !l.is_empty(),
    }
}
fn shown(v: &Value) -> Res<String> {
    Ok(match v {
        Num(n) if !n.is_finite() => return Err("the value is not finite".into()),
        Num(n) => {
            let text = format!("{n:.5}");
            let text = text.trim_end_matches('0').trim_end_matches('.');
            if text == "-0" { "0" } else { text }.to_owned()
        }
        Text(t) => t.clone(),
        Word(w) => return Err(unknown(w)),
        List(all) => all.iter().map(shown).collect::<Res<Vec<_>>>()?.join(","),
    })
}
fn math(op: char, a: Value, b: Value) -> Res<Value> {
    if let (List(x), List(y)) = (&a, &b) {
        if op == '+' && x.len() != y.len() {
            return Ok(List(x.iter().chain(y).cloned().collect()));
        }
        let pairs = x.iter().cloned().zip(y.iter().cloned());
        return Ok(List(
            pairs.map(|(a, b)| math(op, a, b)).collect::<Res<_>>()?,
        ));
    }
    if let (List(x), Num(_)) = (&a, &b) {
        let each = x.iter().cloned().map(|a| math(op, a, b.clone()));
        return Ok(List(each.collect::<Res<_>>()?));
    }
    if let (Num(_), List(y)) = (&a, &b) {
        let each = y.iter().cloned().map(|b| math(op, a.clone(), b));
        return Ok(List(each.collect::<Res<_>>()?));
    }
    if op == '+' && (matches!(a, Text(_)) || matches!(b, Text(_))) {
        return Ok(Text(shown(&a)? + &shown(&b)?));
    }
    let (a, b) = (number(&a)?, number(&b)?);
    Ok(Num(match op {
        '+' => a + b,
        '-' => a - b,
        '*' => a * b,
        '/' if b == 0. => return Err("division by zero".into()),
        '/' => a / b,
        '%' if b == 0. => return Err("division by zero".into()),
        '%' => a.rem_euclid(b),
        _ => a.powf(b),
    }))
}

/// Works a formula out while reading it.
struct Eval<'r, 'n, 't> {
    run: &'r mut Run<'n>,
    text: &'t str,
    at: usize,
    deep: usize,
}
impl<'r, 'n, 't> Eval<'r, 'n, 't> {
    fn new(run: &'r mut Run<'n>, text: &'t str) -> Self {
        Self {
            run,
            text,
            at: 0,
            deep: 0,
        }
    }
    fn rest(&mut self) -> &'t str {
        let rest = self.text[self.at..].trim_start();
        self.at = self.text.len() - rest.len();
        rest
    }
    fn take(&mut self, what: &str) -> bool {
        let rest = self.rest();
        let word = what.as_bytes()[0].is_ascii_alphabetic();
        let after = rest.as_bytes().get(what.len());
        let ok = rest.starts_with(what)
            && !(word && after.is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_'));
        if ok {
            self.at += what.len();
        }
        ok
    }
    fn end(&mut self) -> Res<()> {
        let rest = self.rest();
        if rest.is_empty() {
            return Ok(());
        }
        Err(format!("cannot read {rest:.40}"))
    }
    /// One argument that ends at a space.
    fn word(&mut self) -> Res<Value> {
        let rest = self.rest();
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        self.at += end;
        let word = &rest[..end];
        let mut inner = Eval::new(self.run, word);
        match inner.any().and_then(|v| inner.end().map(|()| v)) {
            Ok(v) => Ok(v),
            Err(_) => Ok(Text(word.into())),
        }
    }
    fn any(&mut self) -> Res<Value> {
        self.deep += 1;
        if self.deep > 64 {
            return Err("the formula nests too deep".into());
        }
        // if test {yes} else {no} as a value.
        if self.take("if") {
            let test = self.either()?;
            let side = |me: &mut Self| -> Res<Value> {
                let open = me.take("{");
                let v = me.any()?;
                if open && !me.take("}") {
                    return Err("if test {yes} else {no}".into());
                }
                Ok(v)
            };
            let yes = side(self)?;
            if !self.take("else") {
                return Err("if test {yes} else {no}".into());
            }
            let no = side(self)?;
            self.deep -= 1;
            return Ok(plain(if truth(&test) { yes } else { no }));
        }
        let v = self.either()?;
        self.deep -= 1;
        if self.take("?") {
            let yes = self.any()?;
            if !self.take(":") {
                return Err("test ? yes : no".into());
            }
            let no = self.any()?;
            return Ok(plain(if truth(&v) { yes } else { no }));
        }
        if self.take("if") {
            let test = self.either()?;
            if !self.take("else") {
                return Err("yes if test else no".into());
            }
            let no = self.any()?;
            return Ok(plain(if truth(&test) { v } else { no }));
        }
        Ok(v)
    }
    fn either(&mut self) -> Res<Value> {
        let mut v = self.both()?;
        while self.take("or") || self.take("||") {
            let b = self.both()?;
            v = Num(f64::from(truth(&v) || truth(&b)));
        }
        Ok(v)
    }
    fn both(&mut self) -> Res<Value> {
        let mut v = self.compared()?;
        while self.take("and") || self.take("&&") {
            let b = self.compared()?;
            v = Num(f64::from(truth(&v) && truth(&b)));
        }
        Ok(v)
    }
    fn compared(&mut self) -> Res<Value> {
        if self.take("not") || !self.rest().starts_with("!=") && self.take("!") {
            let v = self.compared()?;
            return Ok(Num(f64::from(!truth(&v))));
        }
        let a = self.sum()?;
        if self.take("in") {
            let List(all) = plain(self.sum()?) else {
                return Err("value in [a,b,c]".into());
            };
            return Ok(Num(f64::from(all.contains(&plain(a)))));
        }
        for op in ["==", "!=", "<=", ">=", "<", ">"] {
            if !self.take(op) {
                continue;
            }
            let b = plain(self.sum()?);
            let a = plain(a);
            let yes = match op {
                "==" => a == b,
                "!=" => a != b,
                _ => {
                    let (a, b) = (number(&a)?, number(&b)?);
                    match op {
                        "<=" => a <= b,
                        ">=" => a >= b,
                        "<" => a < b,
                        _ => a > b,
                    }
                }
            };
            return Ok(Num(f64::from(yes)));
        }
        Ok(a)
    }
    fn sum(&mut self) -> Res<Value> {
        let mut v = self.product()?;
        loop {
            let op = match self.rest().bytes().next() {
                Some(b'+') => '+',
                Some(b'-') => '-',
                _ => return Ok(v),
            };
            self.at += 1;
            v = math(op, v, self.product()?)?;
        }
    }
    fn product(&mut self) -> Res<Value> {
        let mut v = self.signed()?;
        loop {
            let rest = self.rest();
            if rest.starts_with("~/") {
                self.at += 2;
                let b = self.signed()?;
                v = Num(number(&math('/', v, b)?)?.floor());
                continue;
            }
            let op = match rest.bytes().next() {
                Some(b'*') => '*',
                Some(b'/') => '/',
                Some(b'%') => '%',
                _ => return Ok(v),
            };
            self.at += 1;
            v = math(op, v, self.signed()?)?;
        }
    }
    fn signed(&mut self) -> Res<Value> {
        if self.take("-") {
            return math('-', Num(0.), self.signed()?);
        }
        if self.take("+") {
            return self.signed();
        }
        let v = self.item()?;
        if self.take("**") || self.take("^") {
            return math('^', v, self.signed()?);
        }
        Ok(v)
    }
    fn item(&mut self) -> Res<Value> {
        let mut v = self.atom()?;
        while self.text[self.at..].starts_with('[') {
            self.at += 1;
            let i = number(&self.any()?)?;
            if !self.take("]") {
                return Err("list[i]".into());
            }
            let List(all) = v else {
                return Err("only a list has items".into());
            };
            if all.is_empty() {
                return Err("the list is empty".into());
            }
            // Past the end it starts again.
            v = all[(i.floor() as i64).rem_euclid(all.len() as i64) as usize].clone();
        }
        Ok(v)
    }
    fn atom(&mut self) -> Res<Value> {
        let rest = self.rest();
        let first = rest.chars().next().ok_or("a value is missing")?;
        if first == '(' {
            self.at += 1;
            let v = self.any()?;
            if self.take(")") {
                return Ok(v);
            }
            // (x, y, z) is a list, as in Python.
            if self.take(",") {
                let mut all = vec![plain(v)];
                all.extend(self.list(")")?);
                return Ok(List(all));
            }
            return Err("a ( without its )".into());
        }
        if first == '[' {
            self.at += 1;
            return Ok(List(self.list("]")?));
        }
        if first == '#' {
            self.at += 1;
            let len = (rest[1..].bytes())
                .take_while(u8::is_ascii_hexdigit)
                .count();
            self.at += len;
            return Ok(Text(rest[1..=len].into()));
        }
        // f"leg{i}" as in Python.
        let mark = usize::from(rest.starts_with("f\"") || rest.starts_with("f'"));
        if let Some(quote @ ('\'' | '"')) = rest[mark..].chars().next() {
            let inside = &rest[mark + 1..];
            let end = inside.find(quote).ok_or("a quote does not end")?;
            self.at += mark + end + 2;
            let inside = &inside[..end];
            return match self.run.filled(inside) {
                Ok(text) => Ok(Text(text)),
                Err(_) if mark == 0 => Ok(Text(inside.into())),
                Err(e) => Err(e),
            };
        }
        // {r*2} is a value, leg{i} and {i:02} are words.
        let glued = glued(rest);
        if glued > 0 {
            self.at += glued;
            let word = &rest[..glued];
            if first == '{' && word.find('}') == Some(glued - 1) && !word.contains(':') {
                return self.run.value(&word[1..glued - 1]);
            }
            return Ok(Text(self.run.filled(word)?));
        }
        if first.is_ascii_digit() || first == '.' {
            let bytes = rest.as_bytes();
            let mut end = 0;
            while end < bytes.len()
                && (bytes[end].is_ascii_digit()
                    || bytes[end] == b'.' && bytes.get(end + 1) != Some(&b'.'))
            {
                end += 1;
            }
            if matches!(bytes.get(end), Some(b'e' | b'E')) {
                let digits = end + 1 + usize::from(matches!(bytes.get(end + 1), Some(b'-' | b'+')));
                if bytes.get(digits).is_some_and(u8::is_ascii_digit) {
                    end = digits;
                    while bytes.get(end).is_some_and(u8::is_ascii_digit) {
                        end += 1;
                    }
                }
            }
            // Colors like 6B3A1C and 004060 are words.
            let word = rest
                .find(|c: char| !c.is_ascii_alphanumeric() && c != '.')
                .unwrap_or(rest.len());
            let word = rest[..word].split("..").next().unwrap_or_default();
            let color = matches!(word.len(), 6 | 8)
                && word.bytes().all(|c| c.is_ascii_hexdigit())
                && (word.starts_with('0') || word.parse::<u32>().is_err());
            if color || word.len() > end {
                self.at += word.len();
                return Ok(Text(word.into()));
            }
            self.at += end;
            let n = rest[..end].parse().map_err(|_| "a number is not right")?;
            return Ok(Num(n));
        }
        let end = rest
            .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .unwrap_or(rest.len());
        if end == 0 {
            return Err(format!("cannot read {rest:.40}"));
        }
        let mut id = &rest[..end];
        // Names like rusty-metal and leg.l are one word unless they subtract.
        if !self.run.names.vars.contains_key(id) {
            let bytes = rest.as_bytes();
            let mut end = end;
            while matches!(bytes.get(end), Some(b'-' | b'.'))
                && bytes.get(end + 1).is_some_and(u8::is_ascii_alphanumeric)
            {
                let next = &rest[end + 1..];
                let len = next
                    .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                    .unwrap_or(next.len());
                if bytes[end] == b'-' && self.run.names.vars.contains_key(&next[..len]) {
                    break;
                }
                end += 1 + len;
            }
            // Part lists may end in a star: [cord.50,rope.*,cb*]
            let star = |s: &str| {
                s.strip_prefix('*')
                    .is_some_and(|s| s.trim_start().starts_with([',', ']']))
            };
            let tail = &rest[end..];
            if tail.strip_prefix('.').is_some_and(star) {
                end += 2;
            } else if star(tail) {
                end += 1;
            }
            id = &rest[..end];
        }
        self.at += id.len();
        if self.text[self.at..].starts_with('(') {
            self.at += 1;
            let args = self.list(")")?;
            return self.function(id, args);
        }
        if let Some(v) = self.run.names.vars.get(id) {
            return Ok(v.clone());
        }
        Ok(match id {
            "pi" | "PI" => Num(std::f64::consts::PI),
            "tau" | "TAU" => Num(std::f64::consts::TAU),
            "true" | "True" => Num(1.),
            "false" | "False" => Num(0.),
            _ => Word(id.into()),
        })
    }
    fn list(&mut self, end: &str) -> Res<Vec<Value>> {
        let mut out = vec![];
        loop {
            if self.take(end) {
                return Ok(out);
            }
            let from = self.at;
            let v = self.any()?;
            // Colors start with a letter as well.
            out.push(plain(v));
            if !self.take(",") && !self.rest().starts_with(end) {
                // Several words are one text, as in [1,BAY RUM,red].
                let rest = &self.text[from..];
                let to = rest.find([',', ']', '[', '(', ')']).unwrap_or(rest.len());
                let words = rest[..to].trim();
                let one = (words.chars()).all(|c| c.is_alphanumeric() || " '&.-!?".contains(c));
                let more = out.len() > 1 || rest[to..].starts_with(',');
                if !one || !more || !words.contains(|c: char| c.is_alphabetic()) {
                    return Err(format!("a list goes a,b,c{end}"));
                }
                *out.last_mut().unwrap() = Text(words.into());
                self.at = from + to;
                self.take(",");
            }
        }
    }
    fn function(&mut self, id: &str, args: Vec<Value>) -> Res<Value> {
        if let Some(def) = self.run.names.defs.get(id).filter(|d| d.formula).cloned() {
            return self.run.worked(id, &def, args);
        }
        let id = id.trim_start_matches("math.").trim_start_matches("random.");
        // Several numbers or one list of them.
        let all = match &args[..] {
            [List(l)] => l.clone(),
            _ => args.clone(),
        };
        let lists = |v: &Value| match v {
            List(l) => Ok(l.clone()),
            _ => Err(format!("{id} needs lists")),
        };
        match id {
            "pick" | "choice" if !all.is_empty() => {
                let i = (self.run.roll() * all.len() as f64) as usize;
                return Ok(all[i.min(all.len() - 1)].clone());
            }
            "shuffle" => {
                let mut all = all;
                for i in (1..all.len()).rev() {
                    all.swap(i, (self.run.roll() * (i + 1) as f64) as usize);
                }
                return Ok(List(all));
            }
            "len" => {
                return Ok(Num(match &args[..] {
                    [Text(t)] => t.chars().count(),
                    _ => all.len(),
                } as f64));
            }
            "str" => {
                return Ok(Text(
                    all.iter().map(shown).collect::<Res<Vec<_>>>()?.join(","),
                ));
            }
            "enumerate" => {
                let pair = |(i, v)| List(vec![Num(i as f64), v]);
                return Ok(List(all.into_iter().enumerate().map(pair).collect()));
            }
            // L+[x] adds item by item when both have one length.
            "append" | "push" if args.len() > 1 => {
                let mut all = lists(&args[0])?;
                all.extend(args[1..].iter().cloned().map(plain));
                return Ok(List(all));
            }
            "zip" => {
                let all = args.iter().map(lists).collect::<Res<Vec<_>>>()?;
                let n = all.iter().map(Vec::len).min().unwrap_or(0);
                let row = |i: usize| List(all.iter().map(|l| l[i].clone()).collect());
                return Ok(List((0..n).map(row).collect()));
            }
            _ => {}
        }
        let n = all.iter().map(number).collect::<Res<Vec<f64>>>()?;
        let smooth = |a: f64, b: f64, x: f64| {
            let t = ((x - a) / (b - a)).clamp(0., 1.);
            t * t * (3. - 2. * t)
        };
        let v = match (id, &n[..]) {
            ("rnd" | "random", []) => self.run.roll(),
            // Off by so much to either side.
            ("rnd", [a]) => a * (2. * self.run.roll() - 1.),
            ("rnd" | "uniform", [a, b]) => a + (b - a) * self.run.roll(),
            ("randint", [a, b]) => (a + (b - a + 1.) * self.run.roll()).floor().min(*b),
            ("range", [b]) => return Ok(List(range(0., *b, 1.)?)),
            ("range", [a, b]) => return Ok(List(range(*a, *b, 1.)?)),
            ("range", [a, b, s]) => return Ok(List(range(*a, *b, *s)?)),
            ("noise", [x, y @ ..]) => {
                let at = |i: usize| y.get(i).copied().unwrap_or(0.) as f32;
                let p = Vec3::new(*x as f32, at(0) + 0.37, at(1) + 0.71);
                f64::from(coat::noise::fbm(p, 2, 1))
            }
            ("sin", [x]) => x.sin(),
            ("cos", [x]) => x.cos(),
            ("tan", [x]) => x.tan(),
            ("sind", [x]) => x.to_radians().sin(),
            ("cosd", [x]) => x.to_radians().cos(),
            ("asin", [x]) => x.asin(),
            ("acos", [x]) => x.acos(),
            ("atan", [x]) => x.atan(),
            ("atan" | "atan2", [y, x]) => y.atan2(*x),
            ("deg" | "degrees", [x]) => x.to_degrees(),
            ("rad" | "radians", [x]) => x.to_radians(),
            ("sqrt", [x]) => x.sqrt(),
            ("abs", [x]) => x.abs(),
            ("floor", [x]) => x.floor(),
            ("ceil", [x]) => x.ceil(),
            ("int", [x]) => x.trunc(),
            ("float", [x]) => *x,
            ("round", [x]) => x.round(),
            ("round", [x, d]) => {
                let k = 10f64.powi(*d as i32);
                (x * k).round() / k
            }
            ("sign", [x]) => f64::from(u8::from(*x > 0.)) - f64::from(u8::from(*x < 0.)),
            ("fract", [x]) => x - x.floor(),
            ("exp", [x]) => x.exp(),
            ("log", [x]) => x.ln(),
            ("pow", [a, b]) => a.powf(*b),
            ("mod", [a, b]) if *b != 0. => a.rem_euclid(*b),
            ("hypot", [a, b]) => a.hypot(*b),
            ("step", [e, x]) => f64::from(u8::from(x >= e)),
            ("mix" | "lerp", [a, b, t]) => a + (b - a) * t,
            ("clamp", [x]) => x.clamp(0., 1.),
            ("clamp", [x, a, b]) => x.max(*a).min(*b),
            ("smoothstep", [a, b, x]) => smooth(*a, *b, *x),
            ("sum", all) => all.iter().sum(),
            ("min", [a, all @ ..]) => all.iter().fold(*a, |a, b| a.min(*b)),
            ("max", [a, all @ ..]) => all.iter().fold(*a, |a, b| a.max(*b)),
            _ => return Err(format!("no function {id:.24} with {} values", n.len())),
        };
        if v.is_finite() {
            Ok(Num(v))
        } else {
            Err(format!("{id} gives no number here"))
        }
    }
}

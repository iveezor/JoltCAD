//! A small shading language: named steps in the grammar of GLSL, worked out
//! for many texels at once. Everything becomes scalar registers, so swizzles
//! and vectors cost nothing and constants fold away.
use super::noise::{cracked, noise, scratched, smooth, unit, wide, worn};
use super::*;
use crate::parse::mix32;
use crate::scene::dress;

pub(super) const LANES: usize = 64;
pub(super) type Lane = [f32; LANES];
const STEPS: usize = 6000;

/// Values given for every texel, by name and width.
pub(super) const INPUTS: [(&str, u8); 19] = [
    ("p", 3),
    ("q", 3),
    ("o", 3),
    ("w", 3),
    ("n", 3),
    ("uv", 2),
    ("flow", 3),
    ("color", 3),
    ("glow", 3),
    ("rough", 1),
    ("metal", 1),
    ("cavity", 1),
    ("edge", 1),
    ("id", 1),
    ("line", 1),
    ("along", 1),
    ("height", 1),
    ("grain", 3),
    ("side", 3),
];
pub(super) fn input(name: &str) -> usize {
    let at = INPUTS.iter().position(|i| i.0 == name).unwrap();
    INPUTS[..at].iter().map(|i| i.1 as usize).sum()
}
pub(super) const WIDTH: usize = {
    let (mut sum, mut i) = (0, 0);
    while i < INPUTS.len() {
        sum += INPUTS[i].1 as usize;
        i += 1;
    }
    sum
};

type Many = fn(&[f32], u32) -> [f32; 3];
/// A function of N numbers, for one place and for a whole lane.
#[derive(Clone, Copy)]
struct Each<const N: usize> {
    one: fn([f32; N]) -> f32,
    lane: fn(&mut Lane, [&Lane; N]),
}
type One = Each<1>;
type Two = Each<2>;
type Three = Each<3>;
/// Written once, built twice: a call for every place would keep the compiler
/// from working on eight of them at a time.
macro_rules! each {
    (|$($a:ident),+| $e:expr) => {{
        #[inline(always)]
        fn one([$($a),+]: [f32; each!(@ $($a)+)]) -> f32 {
            $e
        }
        #[inline(always)]
        fn all(o: &mut Lane, [$($a),+]: [&Lane; each!(@ $($a)+)]) {
            for i in 0..LANES {
                o[i] = one([$($a[i]),+]);
            }
        }
        fn lane(o: &mut Lane, v: [&Lane; each!(@ $($a)+)]) {
            #[cfg(target_arch = "x86_64")]
            if std::arch::is_x86_feature_detected!("avx2") {
                #[target_feature(enable = "avx2")]
                fn fast(o: &mut Lane, v: [&Lane; each!(@ $($a)+)]) {
                    all(o, v);
                }
                // SAFETY: the processor has these instructions.
                return unsafe { fast(o, v) };
            }
            all(o, v);
        }
        Each { one, lane }
    }};
    (@ $a:ident) => { 1 };
    (@ $a:ident $b:ident) => { 2 };
    (@ $a:ident $b:ident $c:ident) => { 3 };
}
#[derive(Clone)]
enum Op {
    Set(f32),
    One(One, u16),
    Two(Two, [u16; 2]),
    Three(Three, [u16; 3]),
    /// Three results from any number of values.
    Many(Many, Vec<u16>, u32),
    /// Noise at a place, for all lanes in one go.
    Noise(Kind, [u16; 3], u32),
    /// 1 on some of the parts.
    Part(Arc<[f32]>),
    /// The grain of a finished surface: tone, height and gloss.
    Grain(Arc<dress::Solid>, [u16; 6]),
}
#[derive(Clone, Copy)]
enum Kind {
    Plain,
    Sum(u32),
    Ridge(u32),
    Cells,
}
impl Op {
    /// Whether it fills three registers.
    fn three(&self) -> bool {
        matches!(self, Self::Many(..) | Self::Noise(..) | Self::Grain(..))
    }
}
struct Step {
    op: Op,
    out: u16,
    /// Costly and smooth inside a texel already: worked out once in it.
    once: bool,
}
/// What to work out: everything, everything for one more place in the same
/// texels, or the relief alone.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Pass {
    First,
    Again,
    Relief,
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Value {
    pub at: [u16; 3],
    pub width: u8,
}
pub(super) struct Program {
    steps: Vec<Step>,
    /// Steps the relief alone needs.
    slope: Vec<u16>,
    pub registers: usize,
    /// The longest axis of every part, wood runs along it.
    long: Vec<usize>,
    names: HashMap<String, Value>,
    used: [bool; WIDTH],
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Number(f32),
    Hex([f32; 3]),
    Word(String),
    /// The parts named inside on(..).
    Parts(String),
    Sign(&'static str),
}
fn tokens(text: &str) -> Res<Vec<Token>> {
    const SIGNS: [&str; 30] = [
        "**", "<=", ">=", "==", "!=", "&&", "||", "+=", "-=", "*=", "/=", "+", "-", "*", "/", "%",
        "^", "(", ")", ",", ".", "<", ">", "=", "?", ":", "!", "[", "]", "|",
    ];
    let mut out: Vec<Token> = vec![];
    let mut rest = text.trim_start();
    while let Some(c) = rest.chars().next() {
        let digit = rest[c.len_utf8()..].starts_with(|c: char| c.is_ascii_digit());
        let len = if c == '#' {
            let len = rest[1..]
                .find(|c: char| !c.is_ascii_hexdigit())
                .unwrap_or(rest.len() - 1);
            let hex = &rest[1..=len];
            let long: String = match len {
                3 => hex.chars().flat_map(|c| [c, c]).collect(),
                _ => hex.to_owned(),
            };
            let rgb = crate::parse::hex_rgb(&long)?;
            out.push(Token::Hex(rgb.map(|c| f32::from(c) / 255.)));
            len + 1
        } else if c.is_ascii_digit() || c == '.' && digit {
            let b = rest.as_bytes();
            let run = |mut i: usize| {
                while i < b.len() && b[i].is_ascii_digit() {
                    i += 1;
                }
                i
            };
            let mut i = run(0);
            if b.get(i) == Some(&b'.') {
                i = run(i + 1);
            }
            if matches!(b.get(i), Some(b'e' | b'E')) {
                let sign = usize::from(matches!(b.get(i + 1), Some(b'+' | b'-')));
                if b.get(i + 1 + sign).is_some_and(u8::is_ascii_digit) {
                    i = run(i + 1 + sign);
                }
            }
            let v = rest[..i].parse::<f32>();
            out.push(Token::Number(
                v.map_err(|_| format!("bad number {}", &rest[..i]))?,
            ));
            // GLSL writes 1.0f too.
            let next = rest[i..].chars().nth(1);
            let f = rest[i..].starts_with('f') && !next.is_some_and(|c| c.is_ascii_alphanumeric());
            i + usize::from(f)
        } else if c.is_ascii_alphabetic() || c == '_' {
            let len = rest
                .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .unwrap_or(rest.len());
            let word = &rest[..len];
            if word == "on" && rest[len..].trim_start().starts_with('(') {
                let open = rest.find('(').unwrap();
                let close = rest.find(')').ok_or("on(PARTS) needs a )")?;
                let parts = rest[open + 1..close].replace(' ', "");
                out.push(Token::Parts(parts));
                close + 1
            } else {
                out.push(Token::Word(word.to_owned()));
                len
            }
        } else {
            let sign = SIGNS
                .iter()
                .find(|s| rest.starts_with(**s))
                .ok_or_else(|| format!("{c} has no meaning in a formula"))?;
            out.push(Token::Sign(sign));
            sign.len()
        };
        rest = rest[len..].trim_start();
    }
    Ok(out)
}

struct Compiler<'a> {
    tokens: Vec<Token>,
    at: usize,
    steps: Vec<Step>,
    /// Constant value of a register, if it has one.
    known: Vec<Option<f32>>,
    names: HashMap<String, Value>,
    /// Arguments and place of the body.
    functions: HashMap<String, (Vec<String>, usize)>,
    deep: usize,
    seed: u32,
    /// Size of a chip of paint, of a texel and of the whole in meters.
    chip: [f32; 3],
    parts: &'a dyn Fn(&str) -> Res<Arc<[f32]>>,
}
const FUNCTIONS: &str = "sin cos tan asin acos atan exp log pow sqrt abs sign floor ceil round fract mod min max clamp mix step smoothstep length distance dot cross normalize vec2 vec3 noise fbm ridge cells hash warp stretch rot seg box brick ramp hsv hue sat gray wear chips scratches cracks on, grain of real stuff (tone, height, rough): oak planks bark leather fabric steel iron rust rock marble concrete plaster";

pub(super) fn compile(
    text: &str,
    seed: u32,
    chip: [f32; 3],
    long: Vec<usize>,
    parts: &dyn Fn(&str) -> Res<Arc<[f32]>>,
) -> Res<Program> {
    let mut c = Compiler {
        tokens: tokens(text)?,
        at: 0,
        steps: vec![],
        known: vec![None; WIDTH],
        names: HashMap::new(),
        functions: HashMap::new(),
        deep: 0,
        seed,
        chip,
        parts,
    };
    for (name, width) in INPUTS {
        let from = input(name) as u16;
        let at = [0, 1, 2].map(|k| from + k.min(u16::from(width) - 1));
        c.names.insert(name.into(), Value { at, width });
    }
    for (name, v) in [("pi", std::f32::consts::PI), ("tau", std::f32::consts::TAU)] {
        let v = c.number(v)?;
        c.names.insert(name.into(), v);
    }
    let mut given = std::collections::HashSet::new();
    while c.at < c.tokens.len() {
        let name = c.statement()?;
        given.insert(name);
    }
    if !["color", "rough", "metal", "height", "glow"]
        .iter()
        .any(|n| given.contains(*n))
    {
        return Err("set at least one of color= rough= metal= height= glow=".into());
    }
    if c.known.len() > u16::MAX as usize / 2 {
        return Err("the formula is too long".into());
    }
    // Which steps lead to the relief, and which inputs anything needs.
    let outs: Vec<Value> = ["color", "rough", "metal", "height", "glow", "mask"]
        .iter()
        .filter(|n| given.contains(**n))
        .map(|n| c.names[*n])
        .collect();
    let trace = |from: &[Value]| {
        let mut need = vec![false; c.known.len()];
        for v in from {
            v.at.iter().for_each(|&r| need[r as usize] = true);
        }
        let mut list = vec![];
        for (i, s) in c.steps.iter().enumerate().rev() {
            let o = s.out as usize;
            let wide = if s.op.three() { 3 } else { 1 };
            if !need[o..o + wide].iter().any(|n| *n) {
                continue;
            }
            list.push(i as u16);
            let mut want = |r: &[u16]| r.iter().for_each(|&r| need[r as usize] = true);
            match &s.op {
                Op::One(_, a) => want(&[*a]),
                Op::Two(_, a) => want(a),
                Op::Three(_, a) | Op::Noise(_, a, _) => want(a),
                Op::Grain(_, a) => want(a),
                Op::Many(_, a, _) => want(a),
                Op::Set(_) | Op::Part(_) => {}
            }
        }
        list.reverse();
        (list, need)
    };
    let slope = if given.contains("height") {
        trace(&[c.names["height"]]).0
    } else {
        vec![]
    };
    let (all, need) = trace(&outs);
    let mut used = [false; WIDTH];
    used.copy_from_slice(&need[..WIDTH]);
    // Drop what nothing uses and renumber.
    let keep: HashMap<u16, u16> = all
        .iter()
        .enumerate()
        .map(|(i, s)| (*s, i as u16))
        .collect();
    let slope = slope.iter().filter_map(|s| keep.get(s).copied()).collect();
    let registers = c.known.len();
    let mut index = 0u16;
    let mut steps = c.steps;
    steps.retain(|_| {
        index += 1;
        keep.contains_key(&(index - 1))
    });
    let names = c
        .names
        .into_iter()
        .filter(|(n, _)| given.contains(n))
        .collect();
    Ok(Program {
        steps,
        slope,
        registers,
        long,
        names,
        used,
    })
}

impl Program {
    pub fn given(&self, name: &str) -> Option<Value> {
        self.names.get(name).copied()
    }
    pub fn uses(&self, name: &str) -> bool {
        let at = input(name);
        let width = INPUTS.iter().find(|i| i.0 == name).unwrap().1;
        self.used[at..at + width as usize].iter().any(|u| *u)
    }
    /// The first registers hold the inputs.
    pub fn run(&self, r: &mut [Lane], items: &[u16; LANES], pass: Pass) {
        let mut one = |s: &Step| {
            let o = s.out as usize;
            match &s.op {
                Op::Set(v) => r[o] = [*v; LANES],
                Op::One(f, a) => {
                    let a = r[*a as usize];
                    (f.lane)(&mut r[o], [&a]);
                }
                Op::Two(f, [a, b]) => {
                    let (a, b) = (r[*a as usize], r[*b as usize]);
                    (f.lane)(&mut r[o], [&a, &b]);
                }
                Op::Three(f, [a, b, c]) => {
                    let (a, b, c) = (r[*a as usize], r[*b as usize], r[*c as usize]);
                    (f.lane)(&mut r[o], [&a, &b, &c]);
                }
                Op::Many(f, a, seed) => {
                    let mut v = [0f32; 48];
                    let n = a.len().min(48);
                    for i in 0..LANES {
                        for (v, a) in v.iter_mut().zip(a) {
                            *v = r[*a as usize][i];
                        }
                        let out = f(&v[..n], *seed);
                        (0..3).for_each(|k| r[o + k][i] = out[k]);
                    }
                }
                Op::Noise(kind, a, seed) => {
                    let p = a.map(|a| r[a as usize]);
                    match *kind {
                        Kind::Plain => r[o] = wide::noise(&p, 1, *seed, false),
                        Kind::Sum(n) => {
                            r[o] = wide::noise(&p, n, *seed, false).map(|v| v * 1.25);
                        }
                        Kind::Ridge(n) => r[o] = wide::noise(&p, n, *seed, true),
                        Kind::Cells => r[o..o + 3].copy_from_slice(&wide::cells(&p, *seed)),
                    }
                }
                Op::Grain(solid, a) => {
                    let mean = crate::media::luma(solid.color).max(1e-4);
                    for i in 0..LANES {
                        let v = a.map(|a| r[a as usize][i]);
                        let (p, n) = (three(&v, 0), three(&v, 3));
                        let long = self.long.get(items[i] as usize).copied().unwrap_or(2);
                        let t = solid.at(p, n, long);
                        r[o][i] = crate::media::luma(t.color) / mean;
                        r[o + 1][i] = t.height;
                        r[o + 2][i] = t.rough;
                    }
                }
                Op::Part(list) => {
                    (0..LANES)
                        .for_each(|i| r[o][i] = list.get(items[i] as usize).copied().unwrap_or(0.));
                }
            }
        };
        match pass {
            Pass::First => self.steps.iter().for_each(one),
            Pass::Again => self.steps.iter().filter(|s| !s.once).for_each(one),
            Pass::Relief => (self.slope.iter()).for_each(|&i| one(&self.steps[i as usize])),
        }
    }
}

/// The two closest names of a typing mistake are of little use. The list is.
fn unknown(name: &str) -> String {
    let inputs: Vec<_> = INPUTS.iter().map(|i| i.0).collect();
    format!(
        "unknown name {name:.32}. Values: {} pi. Functions: {FUNCTIONS}",
        inputs.join(" ")
    )
}

impl Compiler<'_> {
    fn peek(&self, sign: &str) -> bool {
        matches!(self.tokens.get(self.at), Some(Token::Sign(s)) if *s == sign)
    }
    fn eat(&mut self, sign: &str) -> bool {
        let yes = self.peek(sign);
        self.at += usize::from(yes);
        yes
    }
    fn near(&self) -> String {
        let from = self.at.saturating_sub(3);
        let to = (self.at + 3).min(self.tokens.len());
        let show = |t: &Token| match t {
            Token::Number(v) => v.to_string(),
            Token::Hex(_) => "#color".into(),
            Token::Word(w) => w.clone(),
            Token::Parts(p) => format!("on({p})"),
            Token::Sign(s) => (*s).into(),
        };
        self.tokens[from..to]
            .iter()
            .map(show)
            .collect::<Vec<_>>()
            .join(" ")
    }
    fn want(&mut self, sign: &str) -> Res<()> {
        if self.eat(sign) {
            Ok(())
        } else {
            Err(format!("expected {sign} near: {}", self.near()))
        }
    }
    fn word(&self, at: usize) -> Option<&str> {
        match self.tokens.get(at) {
            Some(Token::Word(w)) => Some(w),
            _ => None,
        }
    }
    fn statement(&mut self) -> Res<String> {
        while self.eat(",") {}
        let typed = |w: &str| matches!(w, "float" | "vec2" | "vec3" | "const" | "let" | "int");
        while self.word(self.at).is_some_and(typed) && self.word(self.at + 1).is_some() {
            self.at += 1;
        }
        let Some(name) = self.word(self.at).map(str::to_owned) else {
            return Err(format!("expected name=formula near: {}", self.near()));
        };
        self.at += 1;
        if self.eat("(") {
            let mut takes = vec![];
            while !self.eat(")") {
                match self.word(self.at) {
                    Some(w) if typed(w) => {}
                    Some(w) => takes.push(w.to_owned()),
                    None if self.peek(",") => {}
                    None => return Err(format!("expected name=formula near: {}", self.near())),
                }
                self.at += 1;
            }
            self.want("=")?;
            self.functions.insert(name, (takes, self.at));
            self.skip();
            return Ok(String::new());
        }
        let mut change = None;
        for (sign, f) in [
            ("+=", each!(|a, b| a + b)),
            ("-=", each!(|a, b| a - b)),
            ("*=", each!(|a, b| a * b)),
            ("/=", each!(|a, b| a / b)),
        ] {
            if self.eat(sign) {
                change = Some(f);
                break;
            }
        }
        if change.is_none() {
            self.want("=")?;
        }
        let mut v = self.expression()?;
        if let Some(f) = change {
            let old = *self.names.get(&name).ok_or_else(|| unknown(&name))?;
            v = self.two(f, old, v)?;
        }
        let end = self.at == self.tokens.len()
            || self.peek(",")
            || matches!(self.tokens[self.at], Token::Word(_));
        if !end {
            return Err(format!("cannot read the formula near: {}", self.near()));
        }
        // Colors take a gray, single values take a single value.
        v = match name.as_str() {
            "color" | "glow" => self.widen(v, 3)?,
            "rough" | "metal" | "height" | "mask" if v.width != 1 => {
                return Err(format!("{name} takes one number, not a vec{}", v.width));
            }
            _ => v,
        };
        self.names.insert(name.clone(), v);
        Ok(name)
    }
    /// Pass over a body without working it out: up to the next name=.
    fn skip(&mut self) {
        let mut deep = 0;
        while self.at < self.tokens.len() {
            match &self.tokens[self.at] {
                Token::Sign("(") => deep += 1,
                Token::Sign(")") => deep -= 1,
                Token::Word(_) if deep == 0 => {
                    // A name followed by = or by (names)= starts the next one.
                    let mut i = self.at + 1;
                    if matches!(self.tokens.get(i), Some(Token::Sign("("))) {
                        while i < self.tokens.len() && self.tokens[i] != Token::Sign(")") {
                            i += 1;
                        }
                        i += 1;
                    }
                    let next = self.tokens.get(i);
                    if matches!(next, Some(Token::Sign("=" | "+=" | "-=" | "*=" | "/="))) {
                        return;
                    }
                }
                _ => {}
            }
            self.at += 1;
        }
    }
    fn register(&mut self, known: Option<f32>) -> u16 {
        self.known.push(known);
        (self.known.len() - 1) as u16
    }
    fn push(&mut self, op: Op, known: Option<f32>) -> Res<u16> {
        if self.steps.len() >= STEPS || self.known.len() > 30000 {
            return Err("the formula is too long".into());
        }
        crate::operation::checkpoint()?;
        let out = self.register(known);
        if op.three() {
            self.register(None);
            self.register(None);
        }
        let op = known.map_or(op, Op::Set);
        self.steps.push(Step {
            op,
            out,
            once: false,
        });
        Ok(out)
    }
    /// How many times faster than the place itself these three values run,
    /// noise left aside.
    fn stretch(&self, at: &[u16]) -> f32 {
        const STEP: f32 = 1. / 64.;
        let p = input("p");
        let run = |axis: Option<usize>| {
            let mut v: Vec<f32> = self.known.iter().map(|k| k.unwrap_or(0.5)).collect();
            v[p..p + 3].copy_from_slice(&[0.37, 0.21, 0.53]);
            if let Some(axis) = axis {
                v[p + axis] += STEP;
            }
            for s in &self.steps {
                let get = |r: u16| v[r as usize];
                v[s.out as usize] = match &s.op {
                    Op::Set(x) => *x,
                    Op::One(f, a) => (f.one)([get(*a)]),
                    Op::Two(f, [a, b]) => (f.one)([get(*a), get(*b)]),
                    Op::Three(f, [a, b, c]) => (f.one)([get(*a), get(*b), get(*c)]),
                    _ => 0.5,
                };
            }
            v
        };
        let still = run(None);
        let moved = [0, 1, 2].map(|axis| run(Some(axis)));
        let mut speed: Vec<f32> = (at.iter())
            .map(|&r| {
                let by = |m: &Vec<f32>| (m[r as usize] - still[r as usize]) / STEP;
                Vec3::from([0, 1, 2].map(|i| by(&moved[i]))).length()
            })
            .collect();
        speed.sort_by(f32::total_cmp);
        let middle = speed[speed.len() / 2];
        if middle.is_finite() {
            middle.clamp(1., 1e4)
        } else {
            1.
        }
    }
    fn number(&mut self, v: f32) -> Res<Value> {
        let r = self.push(Op::Set(v), Some(v))?;
        Ok(Value {
            at: [r; 3],
            width: 1,
        })
    }
    fn vector(&mut self, v: [f32; 3]) -> Res<Value> {
        let mut at = [0; 3];
        for k in 0..3 {
            at[k] = self.push(Op::Set(v[k]), Some(v[k]))?;
        }
        Ok(Value { at, width: 3 })
    }
    fn widen(&mut self, v: Value, width: u8) -> Res<Value> {
        match v.width {
            w if w == width => Ok(v),
            1 => Ok(Value { width, ..v }),
            // A flat place or direction lies at depth 0.
            2 => {
                let zero = self.number(0.)?.at[0];
                Ok(Value {
                    at: [v.at[0], v.at[1], zero],
                    width,
                })
            }
            w => Err(format!(
                "expected a vec{width}, got a vec{w} near: {}",
                self.near()
            )),
        }
    }
    fn fit(&self, list: &[Value]) -> Res<u8> {
        let width = list.iter().map(|v| v.width).max().unwrap_or(1);
        if list.iter().any(|v| v.width != 1 && v.width != width) {
            return Err(format!("vec2 meets vec3 near: {}", self.near()));
        }
        Ok(width)
    }
    /// Work out each component on its own. A single number serves them all.
    fn each(&mut self, list: &[Value], f: impl Fn(&mut Self, usize) -> Res<u16>) -> Res<Value> {
        let width = self.fit(list)?;
        let mut at = [0; 3];
        for k in 0..3 {
            at[k] = if k < width as usize {
                f(self, k)?
            } else {
                at[width as usize - 1]
            };
        }
        Ok(Value { at, width })
    }
    fn one(&mut self, f: One, a: Value) -> Res<Value> {
        self.each(&[a], |c, k| {
            let a = a.at[k];
            let known = c.known[a as usize].map(|a| (f.one)([a]));
            c.push(Op::One(f, a), known)
        })
    }
    fn two(&mut self, f: Two, a: Value, b: Value) -> Res<Value> {
        self.each(&[a, b], |c, k| {
            let (a, b) = (a.at[k], b.at[k]);
            let known = c.known[a as usize]
                .zip(c.known[b as usize])
                .map(|(a, b)| (f.one)([a, b]));
            c.push(Op::Two(f, [a, b]), known)
        })
    }
    fn three(&mut self, f: Three, v: [Value; 3]) -> Res<Value> {
        self.each(&v, |c, k| {
            let a = v.map(|v| v.at[k]);
            let known = a.map(|a| c.known[a as usize]);
            let known = match known {
                [Some(a), Some(b), Some(d)] => Some((f.one)([a, b, d])),
                _ => None,
            };
            c.push(Op::Three(f, a), known)
        })
    }
    fn many(&mut self, f: Many, args: Vec<u16>, seed: u32, width: u8) -> Res<Value> {
        let r = self.push(Op::Many(f, args, seed), None)?;
        let at = [0, 1, 2].map(|k: u16| r + k.min(u16::from(width) - 1));
        Ok(Value { at, width })
    }

    fn field(&mut self, kind: Kind, at: Vec<u16>, seed: u32) -> Res<Value> {
        let at = [0, 1, 2].map(|k: usize| at[k.min(at.len() - 1)]);
        let r = self.push(Op::Noise(kind, at, seed), None)?;
        Ok(match kind {
            Kind::Cells => Value {
                at: [r, r + 1, r + 2],
                width: 3,
            },
            _ => Value {
                at: [r; 3],
                width: 1,
            },
        })
    }

    fn expression(&mut self) -> Res<Value> {
        self.deep += 1;
        if self.deep > 64 {
            return Err("the formula is nested too deep".into());
        }
        let test = self.any()?;
        let v = if self.eat("?") {
            let a = self.expression()?;
            self.want(":")?;
            let b = self.expression()?;
            self.three(each!(|t, a, b| if t != 0. { a } else { b }), [test, a, b])?
        } else {
            test
        };
        self.deep -= 1;
        Ok(v)
    }
    fn any(&mut self) -> Res<Value> {
        let mut a = self.all()?;
        while self.eat("||") {
            let b = self.all()?;
            a = self.two(each!(|a, b| f32::from(a != 0. || b != 0.)), a, b)?;
        }
        Ok(a)
    }
    fn all(&mut self) -> Res<Value> {
        let mut a = self.compare()?;
        while self.eat("&&") {
            let b = self.compare()?;
            a = self.two(each!(|a, b| f32::from(a != 0. && b != 0.)), a, b)?;
        }
        Ok(a)
    }
    fn compare(&mut self) -> Res<Value> {
        let a = self.sum()?;
        for (sign, f) in [
            ("<=", each!(|a, b| f32::from(a <= b))),
            (">=", each!(|a, b| f32::from(a >= b))),
            ("==", each!(|a, b| f32::from(a == b))),
            ("!=", each!(|a, b| f32::from(a != b))),
            ("<", each!(|a, b| f32::from(a < b))),
            (">", each!(|a, b| f32::from(a > b))),
        ] {
            if self.eat(sign) {
                let b = self.sum()?;
                return self.two(f, a, b);
            }
        }
        Ok(a)
    }
    fn sum(&mut self) -> Res<Value> {
        let mut a = self.product()?;
        loop {
            if self.eat("+") {
                let b = self.product()?;
                a = self.two(each!(|a, b| a + b), a, b)?;
            } else if self.eat("-") {
                let b = self.product()?;
                a = self.two(each!(|a, b| a - b), a, b)?;
            } else {
                return Ok(a);
            }
        }
    }
    fn product(&mut self) -> Res<Value> {
        let mut a = self.sign()?;
        loop {
            if self.eat("*") {
                let b = self.sign()?;
                a = self.two(each!(|a, b| a * b), a, b)?;
            } else if self.eat("/") {
                let b = self.sign()?;
                a = self.two(each!(|a, b| if b == 0. { 0. } else { a / b }), a, b)?;
            } else if self.eat("%") {
                let b = self.sign()?;
                a = self.two(each!(|a, b| wrap(a, b)), a, b)?;
            } else {
                return Ok(a);
            }
        }
    }
    fn sign(&mut self) -> Res<Value> {
        if self.eat("-") {
            let a = self.sign()?;
            return self.one(each!(|a| -a), a);
        }
        if self.eat("+") {
            return self.sign();
        }
        if self.eat("!") {
            let a = self.sign()?;
            return self.one(each!(|a| f32::from(a == 0.)), a);
        }
        let a = self.member()?;
        if self.eat("^") || self.eat("**") {
            let b = self.sign()?;
            return self.two(each!(|a, b| power(a, b)), a, b);
        }
        Ok(a)
    }
    fn member(&mut self) -> Res<Value> {
        let given = self.word(self.at).map(str::to_owned);
        let mut v = self.atom()?;
        while self.eat(".") {
            let Some(name) = self.word(self.at).map(str::to_owned) else {
                return Err(format!("expected .x .y or .z near: {}", self.near()));
            };
            self.at += 1;
            let pick: Option<Vec<usize>> = name
                .chars()
                .map(|c| "xyz".find(c).or_else(|| "rgb".find(c)))
                .collect();
            let pick = pick
                .filter(|p| p.len() <= 3 && p.iter().all(|&k| k < v.width as usize))
                .ok_or_else(|| {
                    let given = given.as_deref().unwrap_or("");
                    let hidden = match given {
                        "n" => "the normal",
                        "p" | "o" => "the place in meters",
                        "q" | "w" => "the place 0..1",
                        "uv" | "flow" | "color" | "glow" => "what is given under that name",
                        _ => return format!("a vec{} has no .{name:.16}", v.width),
                    };
                    format!(
                        "{given}.{name:.16}: an earlier {given}= hides {hidden}. Give yours another name"
                    )
                })?;
            let at = [0, 1, 2].map(|k| v.at[pick[k.min(pick.len() - 1)]]);
            v = Value {
                at,
                width: pick.len() as u8,
            };
        }
        Ok(v)
    }
    fn atom(&mut self) -> Res<Value> {
        let token = self.tokens.get(self.at).cloned();
        self.at += 1;
        match token {
            Some(Token::Number(v)) => self.number(v),
            Some(Token::Hex(c)) => self.vector(c),
            Some(Token::Parts(p)) => {
                let list = (self.parts)(&p)?;
                let r = self.push(Op::Part(list), None)?;
                Ok(Value {
                    at: [r; 3],
                    width: 1,
                })
            }
            Some(Token::Sign("(")) => {
                let v = self.expression()?;
                self.want(")")?;
                Ok(v)
            }
            Some(Token::Word(name)) => {
                if !self.eat("(") {
                    let v = self.names.get(&name).copied();
                    return v.ok_or_else(|| unknown(&name));
                }
                let mut args = vec![];
                while !self.eat(")") {
                    args.push(self.expression()?);
                    if !self.peek(")") {
                        self.want(",")?;
                    }
                }
                self.call(&name, &args)
            }
            _ => {
                self.at = (self.at - 1).min(self.tokens.len());
                Err(format!("the formula ends too soon near: {}", self.near()))
            }
        }
    }
    /// The place a pattern looks at. Fewer axes stay off the lattice.
    fn place(&mut self, v: Value) -> Res<Vec<u16>> {
        let mut at = v.at.to_vec();
        for (k, r) in at.iter_mut().enumerate().skip(v.width as usize) {
            *r = self.number([0., 0.37, 0.71][k])?.at[0];
        }
        Ok(at)
    }
    fn constant(&self, v: Value, what: &str) -> Res<f32> {
        self.known[v.at[0] as usize]
            .filter(|_| v.width == 1)
            .ok_or_else(|| format!("{what} must be a plain number"))
    }
    fn call(&mut self, name: &str, a: &[Value]) -> Res<Value> {
        if let Some((takes, body)) = self.functions.get(name).cloned() {
            if takes.len() != a.len() {
                return Err(format!("{name} takes {} values", takes.len()));
            }
            self.deep += 1;
            if self.deep > 24 {
                return Err(format!("{name} calls itself"));
            }
            let before = self.names.clone();
            self.names.extend(takes.into_iter().zip(a.iter().copied()));
            let back = std::mem::replace(&mut self.at, body);
            let v = self.expression()?;
            self.at = back;
            self.names = before;
            self.deep -= 1;
            return Ok(v);
        }
        let ones: &[(&str, One)] = &[
            ("sin", each!(|a| a.sin())),
            ("cos", each!(|a| a.cos())),
            ("tan", each!(|a| a.tan())),
            ("asin", each!(|a| a.clamp(-1., 1.).asin())),
            ("acos", each!(|a| a.clamp(-1., 1.).acos())),
            ("atan", each!(|a| a.atan())),
            ("exp", each!(|a| a.exp())),
            ("log", each!(|a| a.max(1e-20).ln())),
            ("sqrt", each!(|a| a.max(0.).sqrt())),
            ("abs", each!(|a| a.abs())),
            ("sign", each!(|a| if a == 0. { 0. } else { a.signum() })),
            ("floor", each!(|a| a.floor())),
            ("ceil", each!(|a| a.ceil())),
            ("round", each!(|a| a.round())),
            ("fract", each!(|a| a - a.floor())),
            ("saturate", each!(|a| a.clamp(0., 1.))),
            ("clamp", each!(|a| a.clamp(0., 1.))),
            ("radians", each!(|a| a.to_radians())),
            ("degrees", each!(|a| a.to_degrees())),
        ];
        let twos: &[(&str, Two)] = &[
            ("atan", each!(|a, b| a.atan2(b))),
            ("atan2", each!(|a, b| a.atan2(b))),
            ("pow", each!(|a, b| power(a, b))),
            ("mod", each!(|a, b| wrap(a, b))),
            ("min", each!(|a, b| a.min(b))),
            ("max", each!(|a, b| a.max(b))),
            ("step", each!(|a, x| f32::from(x >= a))),
        ];
        let threes: &[(&str, Three)] = &[
            ("clamp", each!(|x, a, b| x.max(a).min(b))),
            ("mix", each!(|a, b, k| a + (b - a) * k)),
            ("lerp", each!(|a, b, k| a + (b - a) * k)),
            (
                "smoothstep",
                each!(|a, b, x| {
                    if a == b {
                        f32::from(x >= a)
                    } else {
                        smooth(a, b, x)
                    }
                }),
            ),
        ];
        match a {
            [x] => {
                if let Some((_, f)) = ones.iter().find(|f| f.0 == name) {
                    return self.one(*f, *x);
                }
            }
            [x, y] => {
                if let Some((_, f)) = twos.iter().find(|f| f.0 == name) {
                    return self.two(*f, *x, *y);
                }
            }
            [x, y, z] => {
                if let Some((_, f)) = threes.iter().find(|f| f.0 == name) {
                    return self.three(*f, [*x, *y, *z]);
                }
            }
            _ => {}
        }
        let seed = |c: &Self, at: usize| -> Res<u32> {
            let own = match a.get(at) {
                Some(v) => c.constant(*v, "the seed")? as i32 as u32,
                None => 0,
            };
            Ok(c.seed ^ mix32(own))
        };
        match (name, a) {
            ("vec2" | "vec3" | "float", list) if !list.is_empty() => {
                let width = match name {
                    "vec2" => 2,
                    "vec3" => 3,
                    _ => 1,
                };
                let flat: Vec<u16> = list
                    .iter()
                    .flat_map(|v| v.at[..v.width as usize].to_vec())
                    .collect();
                let at = match flat[..] {
                    [x] => [x; 3],
                    _ if flat.len() >= width => [0, 1, 2].map(|k: usize| flat[k.min(width - 1)]),
                    _ => return Err(format!("{name} needs {width} numbers")),
                };
                Ok(Value {
                    at,
                    width: width as u8,
                })
            }
            ("dot", [x, y]) => {
                let v = self.two(each!(|a, b| a * b), *x, *y)?;
                self.total(v)
            }
            ("length", [x]) => {
                let v = self.two(each!(|a, b| a * b), *x, *x)?;
                let v = self.total(v)?;
                self.one(each!(|a| a.sqrt()), v)
            }
            ("distance", [x, y]) => {
                let d = self.two(each!(|a, b| a - b), *x, *y)?;
                self.call("length", &[d])
            }
            ("normalize", [x]) => {
                let l = self.call("length", &[*x])?;
                self.two(each!(|a, l| a / l.max(1e-9)), *x, l)
            }
            ("cross", [x, y]) if x.width == 3 && y.width == 3 => {
                let args = [x.at, y.at].concat();
                self.many(
                    |v, _| (three(v, 0).cross(three(v, 3))).to_array(),
                    args,
                    0,
                    3,
                )
            }
            ("noise" | "snoise" | "perlin", [x] | [x, _]) => {
                let at = self.place(*x)?;
                self.field(Kind::Plain, at, seed(self, 1)?)
            }
            ("fbm" | "ridge", [x] | [x, _] | [x, _, _]) => {
                let octaves = match a.get(1) {
                    Some(v) => self.constant(*v, "the number of octaves")?.clamp(1., 9.),
                    None => 5.,
                } as u32;
                let at = self.place(*x)?;
                let kind = if name == "fbm" {
                    Kind::Sum(octaves)
                } else {
                    Kind::Ridge(octaves)
                };
                self.field(kind, at, seed(self, 2)?)
            }
            ("cells" | "voronoi" | "worley", [x] | [x, _]) => {
                let at = self.place(*x)?;
                self.field(Kind::Cells, at, seed(self, 1)?)
            }
            ("hash" | "random" | "rand", [x] | [x, _]) => {
                let at = x.at.to_vec();
                let f: Many = |v, s| {
                    let h = v.iter().fold(s ^ 0x9e37, |h, x| {
                        mix32(h ^ crate::parse::f32_key((x * 1024.).round() / 1024.))
                    });
                    [unit(h), unit(mix32(h ^ 1)), unit(mix32(h ^ 2))]
                };
                self.many(f, at, seed(self, 1)?, 1)
            }
            (name, [] | [_] | [_, _]) if dress::grain(name).is_some() => {
                let from = |name: &str| input(name) as u16;
                let (p, n) = (from("p"), from("n"));
                let at = match a.first() {
                    Some(x) => self.place(*x)?,
                    None => vec![p, p + 1, p + 2],
                };
                let [_, texel, extent] = self.chip;
                // Fine grain on a small thing, broad boards on a large one.
                let scale = (extent / 1.5).clamp(0.15, 1.);
                let kind = dress::grain(name).unwrap();
                // p*3 asks for finer grain than the picture may hold.
                let texel = texel * self.stretch(at.as_slice());
                let solid = dress::Solid::new(kind, None, scale, seed(self, 1)?, 0.25, texel);
                let args = [at[0], at[1], at[2], n, n + 1, n + 2];
                let r = self.push(Op::Grain(Arc::new(solid), args), None)?;
                if let Some(s) = self.steps.last_mut() {
                    s.once = true;
                }
                Ok(Value {
                    at: [r, r + 1, r + 2],
                    width: 3,
                })
            }
            // What use took off: chips along the edges and scratches.
            ("wear" | "chips" | "scratches" | "cracks", [k]) => {
                let [size, texel, _] = self.chip;
                // The names may hold something else by now.
                let from = |name: &str| input(name) as u16;
                let (p, n) = (from("p"), from("n"));
                let mut args = vec![p, p + 1, p + 2, n, n + 1, n + 2, from("edge")];
                args.extend([k.at[0], self.number(size)?.at[0]]);
                args.push(self.number(texel / size)?.at[0]);
                let f: Many = match name {
                    "scratches" => {
                        |v, s| [scratched(three(v, 0) / v[8], three(v, 3), [v[9], 1.], v[7], s); 3]
                    }
                    "cracks" => |v, s| [cracked(three(v, 0) / v[8], v[9], v[7], s); 3],
                    "chips" => |v, s| [worn(three(v, 0) / v[8], v[6], 0., v[7], s); 3],
                    _ => |v, s| {
                        let q = three(v, 0) / v[8];
                        let line = worn(q, v[6], v[7], 0.5 * v[7], s);
                        let thin = scratched(q, three(v, 3), [v[9], 1.], 0.55 * v[7], s ^ 17);
                        [line.max(0.7 * thin); 3]
                    },
                };
                let out = self.many(f, args, self.seed, 1);
                if let Some(s) = self.steps.last_mut() {
                    s.once = matches!(s.op, Op::Many(..));
                }
                out
            }
            // Push a place around so that patterns lose their straight lines.
            ("warp", [x, k] | [x, k, _]) => {
                let mut at = self.place(*x)?;
                at.push(k.at[0]);
                at.push(match a.get(2) {
                    Some(f) => f.at[0],
                    None => self.number(1.)?.at[0],
                });
                let f: Many = |v, s| {
                    let (p, k) = (three(v, 0), v[3]);
                    let q = p * v[4];
                    let d = vec3(
                        noise(q, s ^ 0x51),
                        noise(q + 17.3, s ^ 0x52),
                        noise(q + 31.7, s ^ 0x53),
                    );
                    (p + d * k).to_array()
                };
                let v = self.many(f, at, self.seed, 3)?;
                Ok(Value {
                    width: x.width,
                    ..v
                })
            }
            // Pull a pattern long in one direction: grain, hair, brush marks.
            ("stretch", [x, dir, k]) => {
                let x3 = self.widen(*x, 3)?;
                let dir = self.widen(*dir, 3)?;
                let args = [x3.at.to_vec(), dir.at.to_vec(), vec![k.at[0]]].concat();
                let f: Many = |v, _| {
                    let (p, d) = (three(v, 0), three(v, 3).normalize_or_zero());
                    (p - d * (p.dot(d) * (1. - 1. / v[6].max(1e-3)))).to_array()
                };
                self.many(f, args, 0, 3)
            }
            ("rot", [x, deg]) if x.width >= 2 => {
                let args = [x.at.to_vec(), vec![deg.at[0]]].concat();
                let f: Many = |v, _| {
                    let (s, c) = v[3].to_radians().sin_cos();
                    [v[0] * c - v[1] * s, v[0] * s + v[1] * c, v[2]]
                };
                let r = self.many(f, args, 0, x.width)?;
                Ok(r)
            }
            // Distance to a straight line between two places.
            ("seg", [x, from, to]) => {
                let w = self.fit(a)?;
                let mut args = vec![];
                for v in [x, from, to] {
                    let v = self.widen(*v, w)?;
                    args.extend(v.at);
                    if w == 2 {
                        *args.last_mut().unwrap() = self.number(0.)?.at[0];
                    }
                }
                let f: Many = |v, _| {
                    let (p, a, b) = (three(v, 0), three(v, 3), three(v, 6));
                    let e = b - a;
                    let t = ((p - a).dot(e) / e.length_squared().max(1e-12)).clamp(0., 1.);
                    [p.distance(a + e * t), t, 0.]
                };
                self.many(f, args, 0, 1)
            }
            // Distance to a box around zero, less than nothing inside.
            ("box", [x, half]) => {
                let half = self.widen(*half, x.width)?;
                let d = self.two(each!(|x, h| x.abs() - h), *x, half)?;
                let zero = self.number(0.)?;
                let out = self.two(each!(|a, b| a.max(b)), d, zero)?;
                let out = self.call("length", &[out])?;
                let mut most = Value {
                    at: [d.at[0]; 3],
                    width: 1,
                };
                for &r in &d.at[1..d.width as usize] {
                    let next = Value {
                        at: [r; 3],
                        width: 1,
                    };
                    most = self.two(each!(|a, b| a.max(b)), most, next)?;
                }
                self.two(each!(|out, most| out + most.min(0.)), out, most)
            }
            // Rows of blocks: distance to the joint, own number, row number.
            ("brick" | "tiles", [x, w, h] | [x, w, h, _]) if x.width >= 2 => {
                let shift = match a.get(3) {
                    Some(v) => v.at[0],
                    None => self.number(if name == "brick" { 0.5 } else { 0. })?.at[0],
                };
                let args = vec![x.at[0], x.at[1], w.at[0], h.at[0], shift];
                let f: Many = |v, s| {
                    let (w, h) = (v[2].abs().max(1e-6), v[3].abs().max(1e-6));
                    let row = (v[1] / h).floor();
                    let x = v[0] / w + row * v[4];
                    let col = x.floor();
                    let near = |f: f32| f.min(1. - f);
                    let edge = (near(x - col) * w).min(near(v[1] / h - row) * h);
                    let id = |k: i32| mix32((k as u32).wrapping_mul(0x9e37_79b9) ^ s);
                    let one = mix32(id(row as i32).wrapping_add(col as i32 as u32));
                    [edge, unit(one), unit(id(row as i32 ^ 0x55))]
                };
                self.many(f, args, seed(self, 9)?, 3)
            }
            ("ramp", [x, rest @ ..]) if rest.len() >= 2 && rest.len() <= 24 => {
                // Colors at even steps, or place, color, place, color, ..
                let mut stops = vec![];
                if rest[0].width == 1 && rest[1].width == 3 {
                    for pair in rest.chunks(2) {
                        let [at, c] = pair else {
                            return Err("ramp(x, place,color, place,color, ..)".into());
                        };
                        stops.push((at.at[0], *c));
                    }
                } else {
                    for (i, c) in rest.iter().enumerate() {
                        let at = i as f32 / (rest.len() - 1) as f32;
                        stops.push((self.number(at)?.at[0], *c));
                    }
                }
                let width = self.fit(&stops.iter().map(|s| s.1).collect::<Vec<_>>())?;
                if stops.len() > 11 {
                    return Err("ramp takes up to 11 colors".into());
                }
                let mut args = vec![x.at[0]];
                for (at, c) in stops {
                    args.push(at);
                    args.extend(c.at);
                }
                let f: Many = |v, _| {
                    let (x, s) = (v[0], v[1..].as_chunks::<4>().0);
                    let at = s.iter().position(|s| s[0] > x).unwrap_or(s.len());
                    if at == 0 || at == s.len() {
                        let s = s[at.saturating_sub(1)];
                        return [s[1], s[2], s[3]];
                    }
                    let (a, b) = (s[at - 1], s[at]);
                    let k = (x - a[0]) / (b[0] - a[0]).max(1e-9);
                    [1, 2, 3].map(|i| a[i] + (b[i] - a[i]) * k)
                };
                self.many(f, args, 0, width)
            }
            ("hsv", [h, s, v]) => {
                let args = vec![h.at[0], s.at[0], v.at[0]];
                self.many(|v, _| hsv(v[0], v[1], v[2]).to_array(), args, 0, 3)
            }
            ("gray" | "luma", [c]) if c.width == 3 => {
                let f: Many = |v, _| [crate::media::luma(three(v, 0)); 3];
                self.many(f, c.at.to_vec(), 0, 1)
            }
            ("sat", [c, k]) if c.width == 3 => {
                let g = self.call("gray", &[*c])?;
                let g = self.widen(g, 3)?;
                self.call("mix", &[g, *c, *k])
            }
            ("hue", [c, deg]) if c.width == 3 => {
                // Turn around the gray axis.
                let args = [c.at.to_vec(), vec![deg.at[0]]].concat();
                let f: Many = |v, _| {
                    let axis = Vec3::splat(1. / 3f32.sqrt());
                    let turn = glam::Quat::from_axis_angle(axis, v[3].to_radians());
                    (turn * three(v, 0)).max(Vec3::ZERO).to_array()
                };
                self.many(f, args, 0, 3)
            }
            _ if FUNCTIONS.split(' ').any(|f| f == name) => Err(format!(
                "{name} does not take {} values like these near: {}",
                a.len(),
                self.near()
            )),
            _ => Err(unknown(name)),
        }
    }
    fn total(&mut self, v: Value) -> Res<Value> {
        let part = |k: usize| Value {
            at: [v.at[k]; 3],
            width: 1,
        };
        let mut sum = part(0);
        for k in 1..v.width as usize {
            sum = self.two(each!(|a, b| a + b), sum, part(k))?;
        }
        Ok(sum)
    }
}
fn three(v: &[f32], at: usize) -> Vec3 {
    vec3(v[at], v[at + 1], v[at + 2])
}
fn power(a: f32, b: f32) -> f32 {
    if b == b.round() {
        a.powf(b)
    } else {
        a.abs().powf(b)
    }
}
fn wrap(a: f32, b: f32) -> f32 {
    if b == 0. { 0. } else { a - b * (a / b).floor() }
}
/// Sharp crests: 1 on the ridges, 0 in the wide valleys.
fn hsv(h: f32, s: f32, v: f32) -> Vec3 {
    let part = |k: f32| {
        let x = ((h - h.floor()) * 6. + k) % 6.;
        v - v * s * x.min(4. - x).clamp(0., 1.)
    };
    vec3(part(5.), part(3.), part(1.))
}

//! Layered artwork. The drawing is SVG, which every client can write. Text
//! turns into outlines of the built-in typeface first, `<pixels>` is a short
//! way to write sprites.
use super::*;
use ab_glyph::{Font, FontRef, OutlineCurve, Point, ScaleFont};
use resvg::{tiny_skia, usvg};
use std::{fmt::Write, sync::LazyLock};

/// A drawing in pixels, premultiplied, first row on top.
pub(super) struct Art {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}
impl Art {
    /// Linear color, not premultiplied, and cover at a place 0..1.
    pub fn at(&self, x: f32, y: f32) -> glam::Vec4 {
        let (w, h) = (self.width as i32, self.height as i32);
        let (x, y) = (x * w as f32 - 0.5, y * h as f32 - 0.5);
        let (i, j) = (x.floor(), y.floor());
        let (fx, fy) = (x - i, y - j);
        let texel = |x: i32, y: i32| {
            let k = (y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize * 4;
            let [r, g, b, a] = self.rgba.as_chunks::<4>().0[k / 4];
            let a1 = f32::from(a) / 255.;
            let full = |c: u8| {
                let c = (u32::from(c) * 255 / u32::from(a.max(1))).min(255);
                crate::media::srgb_to_linear_u8(c as u8) * a1
            };
            glam::vec4(full(r), full(g), full(b), a1)
        };
        let (i, j) = (i as i32, j as i32);
        let top = texel(i, j).lerp(texel(i + 1, j), fx);
        let low = texel(i, j + 1).lerp(texel(i + 1, j + 1), fx);
        let v = top.lerp(low, fy);
        if v.w > 1e-4 {
            (v.truncate() / v.w).extend(v.w)
        } else {
            glam::Vec4::ZERO
        }
    }
}

struct Tag<'a> {
    name: &'a str,
    attrs: Vec<(&'a str, &'a str)>,
    open: bool,
    close: bool,
}
enum Piece<'a> {
    Tag(Tag<'a>),
    Text(&'a str),
}
fn pieces(text: &str) -> Res<Vec<Piece<'_>>> {
    let mut out = vec![];
    let mut rest = text;
    while !rest.is_empty() {
        let Some(at) = rest.find('<') else {
            out.push(Piece::Text(rest));
            break;
        };
        if at > 0 {
            out.push(Piece::Text(&rest[..at]));
        }
        rest = &rest[at..];
        let skip = [("<!--", "-->"), ("<?", "?>"), ("<!", ">")];
        if let Some((_, end)) = skip.iter().find(|s| rest.starts_with(s.0)) {
            let to = rest.find(end).map_or(rest.len(), |i| i + end.len());
            rest = &rest[to..];
            continue;
        }
        // The closing bracket outside of quotes.
        let mut quote = None;
        let end = rest.char_indices().find(|&(_, c)| match quote {
            Some(q) => {
                if c == q {
                    quote = None;
                }
                false
            }
            None => {
                if c == '"' || c == '\'' {
                    quote = Some(c);
                }
                c == '>'
            }
        });
        let Some((end, _)) = end else {
            return Err(format!("a tag never ends: {rest:.60}"));
        };
        let body = &rest[1..end];
        rest = &rest[end + 1..];
        if let Some(name) = body.strip_prefix('/') {
            out.push(Piece::Tag(Tag {
                name: name.trim(),
                attrs: vec![],
                open: false,
                close: true,
            }));
            continue;
        }
        let close = body.ends_with('/');
        let body = body.trim_end_matches('/');
        let (name, mut list) = body
            .split_once(|c: char| c.is_whitespace())
            .unwrap_or((body, ""));
        let mut attrs = vec![];
        loop {
            list = list.trim_start();
            let Some((key, after)) = list.split_once('=') else {
                break;
            };
            let after = after.trim_start();
            let Some(q) = after.chars().next().filter(|c| "\"'".contains(*c)) else {
                return Err(format!("{key:.24} in <{name:.24}> needs quotes"));
            };
            let Some((v, more)) = after[1..].split_once(q) else {
                return Err(format!("{key:.24} in <{name:.24}> has an open quote"));
            };
            attrs.push((key.trim(), v));
            list = more;
        }
        out.push(Piece::Tag(Tag {
            name,
            attrs,
            open: true,
            close,
        }));
    }
    Ok(out)
}

/// What a text takes over from the groups around it.
#[derive(Clone)]
struct Type {
    size: f32,
    weight: f32,
    anchor: u8,
    spacing: f32,
    wide: f32,
    slant: bool,
    family: String,
    fill: String,
    stroke: String,
    stroke_width: f32,
    /// How far outlines wander, in units of the drawing.
    ragged: f32,
}
impl Type {
    fn take(&mut self, key: &str, v: &str) {
        let v = v.trim();
        let number = |v: &str, em: f32| -> Option<f32> {
            let v = v.trim();
            match v.strip_suffix("em") {
                Some(n) => n.parse::<f32>().ok().map(|n| n * em),
                None => v.trim_end_matches("px").trim_end_matches("pt").parse().ok(),
            }
        };
        match key {
            "font-size" => self.size = number(v, self.size).unwrap_or(self.size),
            "font-weight" => {
                self.weight = match v {
                    "bold" => 700.,
                    "bolder" => 900.,
                    "normal" => 500.,
                    v => v.parse().unwrap_or(self.weight),
                }
            }
            "text-anchor" => {
                self.anchor = match v {
                    "middle" => 1,
                    "end" => 2,
                    _ => 0,
                }
            }
            "letter-spacing" => self.spacing = number(v, self.size).unwrap_or(0.),
            "font-stretch" => {
                self.wide = match v {
                    "ultra-condensed" | "extra-condensed" => 0.62,
                    "condensed" => 0.74,
                    "semi-condensed" => 0.87,
                    "expanded" | "extra-expanded" => 1.25,
                    v => v
                        .trim_end_matches('%')
                        .parse()
                        .map_or(1., |v: f32| v / 100.),
                }
            }
            "font-style" => self.slant = v == "italic" || v == "oblique",
            "font-family" => self.family = v.to_lowercase(),
            "fill" => self.fill = v.into(),
            "stroke" => self.stroke = v.into(),
            "ragged" => self.ragged = number(v, self.size).unwrap_or(0.),
            "stroke-width" => self.stroke_width = number(v, self.size).unwrap_or(1.),
            _ => {}
        }
    }
    fn read(&mut self, attrs: &[(&str, &str)], classes: &HashMap<String, String>) {
        let mut list = |v: &str| {
            for one in v.split(';') {
                if let Some((k, v)) = one.split_once(':') {
                    self.take(k.trim(), v);
                }
            }
        };
        for (_, v) in attrs.iter().filter(|a| a.0 == "class") {
            for name in v.split_whitespace() {
                classes.get(name).iter().for_each(|v| list(v));
            }
        }
        // The size comes first, others may count in it.
        for pass in [true, false] {
            for (k, v) in attrs.iter().filter(|a| (a.0 == "font-size") == pass) {
                self.take(k, v);
            }
        }
        let mut list = |v: &str| {
            for one in v.split(';') {
                if let Some((k, v)) = one.split_once(':') {
                    self.take(k.trim(), v);
                }
            }
        };
        attrs
            .iter()
            .filter(|a| a.0 == "style")
            .for_each(|a| list(a.1));
    }
}
fn plain(text: &str) -> String {
    let mut out = text.to_owned();
    for (from, to) in [
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&apos;", "'"),
        ("&#39;", "'"),
        ("&nbsp;", "\u{a0}"),
        ("&amp;", "&"),
    ] {
        out = out.replace(from, to);
    }
    out
}
/// The font of a family and the weight it was drawn in.
fn face(family: &str) -> (&'static FontRef<'static>, f32) {
    static SERIF: LazyLock<FontRef> = LazyLock::new(|| {
        FontRef::try_from_slice(include_bytes!("../../view/assets/NotoSerif-Bold.ttf")).unwrap()
    });
    static DISPLAY: LazyLock<FontRef> = LazyLock::new(|| {
        FontRef::try_from_slice(include_bytes!(
            "../../view/assets/NotoSerifDisplay-Bold.ttf"
        ))
        .unwrap()
    });
    let any = |names: &[&str]| names.iter().any(|n| family.contains(n));
    if any(&["display", "didot", "bodoni", "playfair", "elegant"]) {
        (&DISPLAY, 700.)
    } else if any(&[
        "georgia",
        "times",
        "garamond",
        "baskerville",
        "slab",
        "rockwell",
        "roman",
    ]) || any(&["serif"]) && !any(&["sans"])
    {
        (&SERIF, 700.)
    } else {
        (crate::media::inter_font(), 500.)
    }
}
/// Length of a line of text and its outline from 0,0 on the base line.
fn outline(t: &Type, text: &str) -> (f32, String) {
    let mut d = String::new();
    if t.family.contains("pixel") {
        return blocks(t, text);
    }
    let font = face(&t.family).0;
    let em = font.units_per_em().unwrap_or(1000.);
    let k = t.size / em;
    let scaled = font.as_scaled(font.height_unscaled());
    let mono = t.family.contains("mono");
    let mut x = 0.;
    let mut last = None;
    for c in text.chars() {
        let id = font.glyph_id(c);
        let own = font.h_advance_unscaled(id) * k;
        let step = if mono { 0.64 * t.size } else { own };
        if let Some(last) = last.filter(|_| !mono) {
            x += scaled.kern(last, id) * k * t.wide;
        }
        last = Some(id);
        let from = x + if mono {
            (step - own) * 0.5 * t.wide
        } else {
            0.
        };
        let at = |p: Point| {
            let lean = if t.slant { 0.2 * p.y } else { 0. };
            (from + (p.x + lean) * k * t.wide, -p.y * k)
        };
        if let Some(o) = font.outline(id) {
            let mut end = None;
            for c in &o.curves {
                let start = match c {
                    OutlineCurve::Line(a, _)
                    | OutlineCurve::Quad(a, ..)
                    | OutlineCurve::Cubic(a, ..) => *a,
                };
                if end != Some((start.x, start.y)) {
                    let (x, y) = at(start);
                    let z = if end.is_some() { "Z" } else { "" };
                    let _ = write!(d, "{z}M{x:.3} {y:.3}");
                }
                let mut add = |sign: char, list: &[Point]| {
                    d.push(sign);
                    for p in list {
                        let (x, y) = at(*p);
                        let _ = write!(d, "{x:.3} {y:.3} ");
                    }
                    end = list.last().map(|p| (p.x, p.y));
                };
                match c {
                    OutlineCurve::Line(_, b) => add('L', &[*b]),
                    OutlineCurve::Quad(_, b, c) => add('Q', &[*b, *c]),
                    OutlineCurve::Cubic(_, b, c, e) => add('C', &[*b, *c, *e]),
                }
            }
            d.push('Z');
        }
        x += step * t.wide + t.spacing;
    }
    (x - t.spacing, d)
}
/// Letters of 5 by 7 blocks for screens and scores, columns from the left,
/// lowest bit on top, from the space to the underscore.
#[rustfmt::skip]
const BLOCKS: [[u8; 5]; 64] = [
    [0,0,0,0,0],[0,0,0x5F,0,0],[0,7,0,7,0],[0x14,0x7F,0x14,0x7F,0x14],
    [0x24,0x2A,0x7F,0x2A,0x12],[0x23,0x13,8,0x64,0x62],[0x36,0x49,0x56,0x20,0x50],[0,0,7,0,0],
    [0,0x1C,0x22,0x41,0],[0,0x41,0x22,0x1C,0],[0x2A,0x1C,0x7F,0x1C,0x2A],[8,8,0x3E,8,8],
    [0,0x40,0x30,0,0],[8,8,8,8,8],[0,0,0x60,0x60,0],[0x20,0x10,8,4,2],
    [0x3E,0x51,0x49,0x45,0x3E],[0,0x42,0x7F,0x40,0],[0x62,0x51,0x49,0x49,0x46],[0x22,0x41,0x49,0x49,0x36],
    [0x18,0x14,0x12,0x7F,0x10],[0x27,0x45,0x45,0x45,0x39],[0x3C,0x4A,0x49,0x49,0x30],[1,0x71,9,5,3],
    [0x36,0x49,0x49,0x49,0x36],[6,0x49,0x49,0x29,0x1E],[0,0,0x36,0x36,0],[0,0x40,0x36,0,0],
    [8,0x14,0x22,0x41,0],[0x14,0x14,0x14,0x14,0x14],[0,0x41,0x22,0x14,8],[2,1,0x51,9,6],
    [0x3E,0x41,0x5D,0x59,0x4E],[0x7E,0x11,0x11,0x11,0x7E],[0x7F,0x49,0x49,0x49,0x36],[0x3E,0x41,0x41,0x41,0x22],
    [0x7F,0x41,0x41,0x41,0x3E],[0x7F,0x49,0x49,0x49,0x41],[0x7F,9,9,9,1],[0x3E,0x41,0x49,0x49,0x7A],
    [0x7F,8,8,8,0x7F],[0,0x41,0x7F,0x41,0],[0x20,0x40,0x41,0x3F,1],[0x7F,8,0x14,0x22,0x41],
    [0x7F,0x40,0x40,0x40,0x40],[0x7F,2,0xC,2,0x7F],[0x7F,4,8,0x10,0x7F],[0x3E,0x41,0x41,0x41,0x3E],
    [0x7F,9,9,9,6],[0x3E,0x41,0x51,0x21,0x5E],[0x7F,9,0x19,0x29,0x46],[0x46,0x49,0x49,0x49,0x31],
    [1,1,0x7F,1,1],[0x3F,0x40,0x40,0x40,0x3F],[0x1F,0x20,0x40,0x20,0x1F],[0x3F,0x40,0x38,0x40,0x3F],
    [0x63,0x14,8,0x14,0x63],[7,8,0x70,8,7],[0x61,0x51,0x49,0x45,0x43],[0,0x7F,0x41,0x41,0],
    [2,4,8,0x10,0x20],[0,0x41,0x41,0x7F,0],[4,2,1,2,4],[0x40,0x40,0x40,0x40,0x40],
];
fn blocks(t: &Type, text: &str) -> (f32, String) {
    // Capitals stand seven blocks high, as high as the letters of Inter.
    let b = t.size * 0.73 / 7.;
    let mut d = String::new();
    let mut x = 0.;
    for c in text.chars() {
        let c = c.to_ascii_uppercase();
        let glyph = (c as usize).checked_sub(32).and_then(|i| BLOCKS.get(i));
        for (i, column) in glyph.into_iter().flatten().enumerate() {
            let mut y = 0;
            while y < 7 {
                let run = (y..7).take_while(|y| column >> y & 1 == 1).count();
                if run > 0 {
                    let (px, py) = (x + i as f32 * b * t.wide, (y as f32 - 7.) * b);
                    let (w, h) = (b * t.wide * 1.02, run as f32 * b);
                    let _ = write!(d, "M{px:.3} {py:.3}h{w:.3}v{h:.3}h-{w:.3}Z");
                }
                y += run.max(1);
            }
        }
        x += 6. * b * t.wide + t.spacing;
    }
    (x - b * t.wide - t.spacing, d)
}
const OWN: [&str; 19] = [
    "x",
    "y",
    "dx",
    "dy",
    "font-size",
    "font-weight",
    "text-anchor",
    "letter-spacing",
    "font-stretch",
    "font-style",
    "font-family",
    "textLength",
    "lengthAdjust",
    "dominant-baseline",
    "alignment-baseline",
    "xml:space",
    "rows",
    "width",
    "height",
];
/// The attributes a group keeps from a text.
fn kept(attrs: &[(&str, &str)]) -> String {
    let mut out = String::new();
    for (k, v) in attrs.iter().filter(|a| !OWN.contains(&a.0)) {
        let _ = write!(out, " {k}=\"{}\"", v.replace('"', "'"));
    }
    out
}

const SHAPES: [&str; 7] = [
    "path", "polygon", "polyline", "rect", "circle", "ellipse", "line",
];
/// What says where an outline runs.
const FORM: [&str; 16] = [
    "d", "points", "x", "y", "width", "height", "rx", "ry", "cx", "cy", "r", "x1", "y1", "x2",
    "y2", "ragged",
];
/// The outline of a shape as a coast, a tear or a crack runs: every place is
/// pushed aside by a little, the same for all shapes, so borders still meet.
fn ragged(name: &str, attrs: &[(&str, &str)], by: f32, view: [f32; 2]) -> Res<String> {
    use tiny_skia::PathSegment::*;
    let mut one = format!("<svg xmlns=\"http://www.w3.org/2000/svg\"><{name} stroke=\"#000\"");
    for (k, v) in attrs.iter().filter(|a| FORM.contains(&a.0)) {
        let _ = write!(one, " {k}=\"{}\"", v.replace('"', "'"));
    }
    one.push_str("/></svg>");
    let tree = usvg::Tree::from_str(&one, &usvg::Options::default())
        .map_err(|e| format!("ragged {name}: {e:.120}"))?;
    let Some(usvg::Node::Path(path)) = tree.root().children().first() else {
        return Ok(String::new());
    };
    let at = |p: tiny_skia::Point| glam::vec2(p.x, p.y);
    let mut lines: Vec<(Vec<glam::Vec2>, bool)> = vec![];
    for part in path.data().segments() {
        let from = lines.last().and_then(|l| l.0.last().copied());
        let from = from.unwrap_or_default();
        let mut curve = |f: &dyn Fn(f32) -> glam::Vec2| {
            if let Some(l) = lines.last_mut() {
                l.0.extend((1..=12).map(|i| f(i as f32 / 12.)));
            }
        };
        match part {
            MoveTo(p) => lines.push((vec![at(p)], false)),
            LineTo(p) => curve(&|t| from.lerp(at(p), t)),
            QuadTo(b, c) => {
                let (b, c) = (at(b), at(c));
                curve(&|t| from.lerp(b, t).lerp(b.lerp(c, t), t));
            }
            CubicTo(b, c, d) => {
                let (b, c, d) = (at(b), at(c), at(d));
                curve(&|t| {
                    let (x, y, z) = (from.lerp(b, t), b.lerp(c, t), c.lerp(d, t));
                    x.lerp(y, t).lerp(y.lerp(z, t), t)
                });
            }
            Close => {
                if let Some(l) = lines.last_mut() {
                    l.1 = true;
                    l.0.push(l.0[0]);
                }
            }
        }
    }
    let long: f32 = (lines.iter())
        .map(|l| l.0.windows(2).map(|w| w[0].distance(w[1])).sum::<f32>())
        .sum();
    let step = (0.1 * by)
        .max(view[0].max(view[1]) / 4000.)
        .max(long / 20_000.);
    let push = |p: glam::Vec2| {
        // Wide bays with small ones along them.
        let wide = (p / (8. * by)).extend(0.37);
        let fine = (p / (2.6 * by)).extend(0.71);
        let shift = |seed: u32| {
            2.2 * super::noise::fbm(wide, 2, seed) + 1.6 * super::noise::fbm(fine, 5, seed ^ 7)
        };
        p + by * glam::vec2(shift(0x51), shift(0x52))
    };
    let mut d = String::new();
    for (line, closed) in &lines {
        let mut put = |p: glam::Vec2, start: bool| {
            let p = push(p);
            let _ = write!(d, "{}{:.2} {:.2}", if start { 'M' } else { 'L' }, p.x, p.y);
        };
        put(line[0], true);
        for w in line.windows(2) {
            let n = (w[0].distance(w[1]) / step).ceil().max(1.) as usize;
            (1..=n).for_each(|i| put(w[0].lerp(w[1], i as f32 / n as f32), false));
        }
        if *closed {
            d.push('Z');
        }
    }
    Ok(d)
}

/// The drawing as plain SVG: text as paths, sprites as squares. With it the
/// words, each in the group of its number.
fn prepare(source: &str, view: [f32; 2]) -> Res<(String, Vec<String>)> {
    let source = source.replace('`', ";");
    let list = pieces(&source)?;
    let mut classes = HashMap::new();
    let mut in_style = false;
    for p in &list {
        match p {
            Piece::Tag(t) if t.name == "style" => in_style = t.open && !t.close,
            Piece::Text(css) if in_style => {
                for rule in css.split('}') {
                    if let Some((names, body)) = rule.split_once('{') {
                        for n in names.split(',').filter_map(|n| n.trim().strip_prefix('.')) {
                            classes.insert(n.trim().to_owned(), body.to_owned());
                        }
                    }
                }
            }
            _ => {}
        }
    }
    let mut out = String::with_capacity(source.len() * 2);
    let names =
        " xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\"";
    let whole = list
        .iter()
        .find_map(|p| match p {
            Piece::Tag(t) => Some(t.name == "svg"),
            Piece::Text(_) => None,
        })
        .ok_or("no drawing. Write <svg viewBox=\"0 0 600 800\">..</svg>")?;
    if !whole {
        let [w, h] = view;
        let _ = write!(
            out,
            "<svg{names} viewBox=\"0 0 {w} {h}\" width=\"{w}\" height=\"{h}\">"
        );
    }
    let mut stack = vec![Type {
        size: 16.,
        weight: 500.,
        anchor: 0,
        spacing: 0.,
        wide: 1.,
        slant: false,
        family: String::new(),
        fill: "#000".into(),
        stroke: "none".into(),
        stroke_width: 1.,
        ragged: 0.,
    }];
    // Runs of the text element that is open: type, own place, words.
    struct Run {
        kind: Type,
        x: Option<f32>,
        y: Option<f32>,
        by: [f32; 2],
        text: String,
        keep: String,
    }
    let mut runs: Option<(Vec<Run>, Option<f32>)> = None;
    let mut first = true;
    let mut words = vec![];
    let mut ragged_open = vec![];
    for p in list {
        let t = match p {
            Piece::Text(text) => {
                match &mut runs {
                    Some((runs, _)) => runs.last_mut().unwrap().text.push_str(&plain(text)),
                    None => out.push_str(text),
                }
                continue;
            }
            Piece::Tag(t) => t,
        };
        let number = |k: &str| {
            let found = t.attrs.iter().find(|a| a.0 == k)?;
            let v = found.1.split([' ', ',']).next()?.trim();
            v.trim_end_matches("px").parse::<f32>().ok()
        };
        if !t.open {
            if matches!(t.name, "text" | "tspan" | "g" | "svg" | "a" | "symbol") && stack.len() > 1
            {
                stack.pop();
            }
            match t.name {
                "text" => {
                    let Some((list, long)) = runs.take() else {
                        continue;
                    };
                    let (mut x, mut y) = (0., 0.);
                    let mut i = 0;
                    while i < list.len() {
                        // Everything up to the next own x is one line.
                        let end = (i + 1..list.len())
                            .find(|&j| list[j].x.is_some())
                            .unwrap_or(list.len());
                        let line: Vec<(f32, String, &Run)> = list[i..end]
                            .iter()
                            .enumerate()
                            .map(|(k, r)| {
                                let text = r.text.split_whitespace().collect::<Vec<_>>().join(" ");
                                let lead = k > 0 && r.text.starts_with(' ') && !text.is_empty();
                                let tail = i + k + 1 < end && r.text.ends_with(' ');
                                let text = format!(
                                    "{}{text}{}",
                                    if lead { " " } else { "" },
                                    if tail && !text.is_empty() { " " } else { "" }
                                );
                                let (w, d) = outline(&r.kind, &text);
                                (w.max(0.) + r.by[0], d, r)
                            })
                            .collect();
                        let total: f32 = line.iter().map(|l| l.0).sum();
                        let squeeze = long.filter(|_| total > 0.).map_or(1., |l| l / total);
                        x = list[i].x.unwrap_or(x);
                        x -= squeeze * total * [0., 0.5, 1.][list[i].kind.anchor as usize];
                        for (w, d, r) in line {
                            y = r.y.unwrap_or(y) + r.by[1];
                            let kind = &r.kind;
                            let from = x + r.by[0] * squeeze;
                            x += w * squeeze;
                            if d.is_empty() {
                                continue;
                            }
                            let place = format!(
                                "transform=\"translate({from:.3} {y:.3}) scale({squeeze:.5} 1)\""
                            );
                            let id = words.len();
                            words.push(r.text.trim().to_owned());
                            let _ = write!(out, "<g{}><g id=\"words{id}\" {place}>", r.keep);
                            // The one weight on board grows by an outline of
                            // its own color.
                            let more = ((kind.weight - face(&kind.family).1) / 400.).clamp(0., 1.2);
                            let bold = if kind.family.contains("pixel") {
                                0.
                            } else {
                                0.055 * more * kind.size
                            };
                            let lined = kind.stroke != "none" && kind.stroke_width > 0.;
                            if lined && bold > 0. {
                                let w = kind.stroke_width + bold;
                                let _ = write!(
                                    out,
                                    "<path d=\"{d}\" fill=\"none\" stroke-width=\"{w:.3}\" stroke-linejoin=\"round\"/>"
                                );
                            }
                            let fill = kind.fill.replace('"', "'");
                            if bold > 0. {
                                let _ = write!(
                                    out,
                                    "<path d=\"{d}\" stroke=\"{fill}\" stroke-width=\"{bold:.3}\" stroke-linejoin=\"miter\"/>"
                                );
                            } else {
                                let _ = write!(out, "<path d=\"{d}\"/>");
                            }
                            out.push_str("</g></g>");
                        }
                        i = end;
                    }
                    out.push_str("</g>");
                }
                "tspan" => {
                    // What follows goes on in the type of the text around it.
                    if let (Some((runs, _)), Some(kind)) = (&mut runs, stack.last()) {
                        runs.push(Run {
                            kind: kind.clone(),
                            x: None,
                            y: None,
                            by: [0.; 2],
                            text: String::new(),
                            keep: String::new(),
                        });
                    }
                }
                name => {
                    // An outline that was redrawn is a path now.
                    let was = ragged_open.last() == Some(&name);
                    let name = if was {
                        ragged_open.pop();
                        "path"
                    } else {
                        name
                    };
                    let _ = write!(out, "</{name}>");
                }
            }
            continue;
        }
        let mut kind = stack.last().unwrap().clone();
        kind.read(&t.attrs, &classes);
        match t.name {
            "text" | "tspan" => {
                let em = kind.size;
                let step = |k: &str| {
                    let v = t.attrs.iter().find(|a| a.0 == k).map(|a| a.1.trim());
                    v.map_or(0., |v| match v.strip_suffix("em") {
                        Some(n) => n.parse::<f32>().unwrap_or(0.) * em,
                        None => v.trim_end_matches("px").parse().unwrap_or(0.),
                    })
                };
                let mut by = [step("dx"), step("dy")];
                let base = t
                    .attrs
                    .iter()
                    .find(|a| a.0 == "dominant-baseline" || a.0 == "alignment-baseline");
                match base.map(|b| b.1) {
                    Some("middle" | "central") => by[1] += 0.36 * em,
                    Some("hanging" | "text-before-edge") => by[1] += 0.73 * em,
                    _ => {}
                }
                let run = Run {
                    kind: kind.clone(),
                    x: number("x"),
                    y: number("y"),
                    by,
                    text: String::new(),
                    keep: if t.name == "tspan" {
                        kept(&t.attrs)
                    } else {
                        String::new()
                    },
                };
                if t.name == "text" {
                    let _ = write!(out, "<g{}>", kept(&t.attrs));
                    runs = Some((vec![run], number("textLength")));
                } else if let Some((runs, _)) = &mut runs {
                    runs.push(run);
                } else {
                    return Err("<tspan> belongs inside <text>".into());
                }
                if !t.close {
                    stack.push(kind);
                } else if t.name == "text" {
                    runs = None;
                    out.push_str("</g>");
                }
            }
            "pixels" => {
                let rows = t.attrs.iter().find(|a| a.0 == "rows").map(|a| a.1);
                let rows: Vec<&str> = rows
                    .ok_or("<pixels> needs rows=\"..A..|.ABA.\" and A=\"#ff0000\"")?
                    .split(['|', '/', ' '])
                    .filter(|r| !r.is_empty())
                    .collect();
                let wide = rows.iter().map(|r| r.chars().count()).max().unwrap_or(1);
                let w = number("width").unwrap_or(wide as f32);
                let h = number("height").unwrap_or(w / wide as f32 * rows.len() as f32);
                let (x, y) = (number("x").unwrap_or(0.), number("y").unwrap_or(0.));
                let (a, b) = (w / wide as f32, h / rows.len().max(1) as f32);
                let _ = write!(out, "<g shape-rendering=\"crispEdges\"{}>", {
                    let more: Vec<_> = (t.attrs.iter().copied())
                        .filter(|a| a.0.len() > 1)
                        .collect();
                    kept(&more)
                });
                for (key, color) in t
                    .attrs
                    .iter()
                    .filter(|a| a.0.len() == 1 && a.0 != "x" && a.0 != "y")
                {
                    let mut d = String::new();
                    for (j, row) in rows.iter().enumerate() {
                        let mut run = 0;
                        let ends = row.chars().chain(Some('\0')).enumerate();
                        for (i, c) in ends {
                            if key.starts_with(c) {
                                run += 1;
                            } else if run > 0 {
                                let from = x + (i - run) as f32 * a;
                                let top = y + j as f32 * b;
                                let long = run as f32 * a;
                                let _ =
                                    write!(d, "M{from:.3} {top:.3}h{long:.3}v{b:.3}h-{long:.3}Z");
                                run = 0;
                            }
                        }
                    }
                    let _ = write!(out, "<path fill=\"{color}\" d=\"{d}\"/>");
                }
                out.push_str("</g>");
                if !t.close {
                    stack.push(kind);
                }
            }
            "scroll" | "key" | "rosette" | "compass" => {
                let _ = write!(out, "<g{}>", kept(&t.attrs));
                let of = |k: &str, or: f32| number(k).unwrap_or(or);
                let (w, h) = (of("width", 200.), of("height", 60.));
                let (x, y, r) = (of("x", 0.), of("y", 0.), of("r", 50.).max(1e-3));
                let at = glam::vec2(of("cx", x + r), of("cy", y + r));
                if w <= 0. || h <= 0. || w > 400. * h {
                    return Err(format!("<{}> needs a width and a height", t.name));
                }
                let count = |k: &str| number(k).map(|n| n.max(1.) as usize);
                let mut fill = |d: &str, more: &str| {
                    let _ = write!(out, "<path d=\"{d}\"{more}/>");
                };
                match t.name {
                    "scroll" => fill(&ornament::scroll(x, y, w, h, count("turns")), ""),
                    "key" => fill(&ornament::key(x, y, w, h), ""),
                    "rosette" => {
                        fill(&ornament::rosette(at, r, count("petals").unwrap_or(8)), "");
                    }
                    _ => {
                        let [dark, pale] = ornament::compass(at, r);
                        let light = t.attrs.iter().find(|a| a.0 == "light");
                        if let Some(c) = light {
                            fill(&pale, &format!(" fill=\"{}\"", c.1));
                        }
                        fill(&dark, "");
                        let mut kind = kind.clone();
                        (kind.family, kind.size, kind.weight) = ("serif".into(), 0.26 * r, 700.);
                        (kind.spacing, kind.wide, kind.slant) = (0., 1., false);
                        for (i, c) in ["N", "E", "S", "W"].iter().enumerate() {
                            let (long, d) = outline(&kind, c);
                            let way = glam::Vec2::from_angle((i as f32 - 1.) * 1.570_796_4);
                            let p = at + way * r * 0.87 + glam::vec2(-0.5 * long, 0.094 * r);
                            fill(
                                &d,
                                &format!(" transform=\"translate({:.2} {:.2})\"", p.x, p.y),
                            );
                        }
                    }
                }
                out.push_str("</g>");
                if !t.close {
                    stack.push(kind);
                }
            }
            name if kind.ragged > 0. && SHAPES.contains(&name) => {
                let d = ragged(name, &t.attrs, kind.ragged, view)?;
                let _ = write!(out, "<path d=\"{d}\"");
                for (k, v) in (t.attrs.iter()).filter(|a| !FORM.contains(&a.0)) {
                    let _ = write!(out, " {k}=\"{}\"", v.replace('"', "'"));
                }
                out.push_str(if t.close { "/>" } else { ">" });
                if !t.close {
                    ragged_open.push(name);
                }
            }
            name => {
                let _ = write!(out, "<{name}");
                let root = first && name == "svg";
                if root {
                    out.push_str(names);
                    if !t.attrs.iter().any(|a| a.0 == "viewBox" || a.0 == "width") {
                        let _ = write!(out, " viewBox=\"0 0 {} {}\"", view[0], view[1]);
                    }
                }
                for (k, v) in t
                    .attrs
                    .iter()
                    .filter(|a| !root || !a.0.starts_with("xmlns"))
                {
                    // A whole drawing fills its place, whatever its units.
                    let _ = write!(out, " {k}=\"{}\"", v.replace('"', "'"));
                }
                if root && !t.attrs.iter().any(|a| a.0 == "preserveAspectRatio") {
                    out.push_str(" preserveAspectRatio=\"none\"");
                }
                out.push_str(if t.close { "/>" } else { ">" });
                if !t.close && matches!(name, "g" | "svg" | "a" | "symbol") {
                    stack.push(kind);
                }
            }
        }
        first = false;
    }
    if !whole {
        out.push_str("</svg>");
    }
    Ok((out, words))
}
/// Width over height of the drawing, if it says so.
pub(super) fn shape(source: &str) -> Option<f32> {
    let list = pieces(source).ok()?;
    let root = list.iter().find_map(|p| match p {
        Piece::Tag(t) if t.name == "svg" => Some(t),
        _ => None,
    })?;
    let get = |k: &str| root.attrs.iter().find(|a| a.0 == k).map(|a| a.1);
    let sides = match get("viewBox") {
        Some(v) => {
            let v: Vec<f32> = v
                .split([' ', ','])
                .filter_map(|n| n.trim().parse().ok())
                .collect();
            (*v.get(2)?, *v.get(3)?)
        }
        None => {
            let n = |k: &str| get(k)?.trim_end_matches("px").parse::<f32>().ok();
            (n("width")?, n("height")?)
        }
    };
    Some(sides.0 / sides.1).filter(|r| r.is_finite() && *r > 0.)
}
/// The picture, and the words that stick out of the drawing.
pub(super) fn draw(
    source: &str,
    view: [f32; 2],
    width: u32,
    height: u32,
) -> Res<(Art, Vec<String>)> {
    let (text, words) = prepare(source, view)?;
    let none = usvg::ImageHrefResolver {
        resolve_data: Box::new(|_, _, _| None),
        resolve_string: Box::new(|_, _| None),
    };
    let options = usvg::Options {
        image_href_resolver: none,
        ..Default::default()
    };
    let tree = usvg::Tree::from_str(&text, &options).map_err(|e| format!("SVG: {e:.160}"))?;
    let mut pixels = tiny_skia::Pixmap::new(width, height).ok_or("the drawing has no size")?;
    let size = tree.size();
    let fit = tiny_skia::Transform::from_scale(
        width as f32 / size.width(),
        height as f32 / size.height(),
    );
    resvg::render(&tree, fit, &mut pixels.as_mut());
    let out = words.into_iter().enumerate().filter(|(i, _)| {
        let Some(node) = tree.node_by_id(&format!("words{i}")) else {
            return false;
        };
        let (b, slack) = (
            node.abs_bounding_box(),
            0.004 * size.width().max(size.height()),
        );
        b.left() < -slack
            || b.top() < -slack
            || b.right() > size.width() + slack
            || b.bottom() > size.height() + slack
    });
    let out = out.map(|w| w.1).collect();
    let art = Art {
        width,
        height,
        rgba: pixels.take(),
    };
    Ok((art, out))
}

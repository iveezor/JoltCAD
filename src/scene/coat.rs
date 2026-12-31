//! Finished surfaces for a finished model. `coat` gives a whole asset one look
//! with wear in the right places, `etch` adds sculpted detail to its maps and
//! `viewpaint` lays pictures painted from several sides onto it.
use super::*;
use canvas::Canvas;
use glam::{Mat3, vec3};
use rayon::prelude::*;

mod area;
pub(super) mod canvas;
mod etch;
mod facets;
mod formula;
pub(super) mod grain;
pub(super) mod guide;
mod hand;
pub(super) mod keep;
mod looks;
pub(super) mod noise;
mod ornament;
mod print;
pub(super) mod shader;
mod stripes;
mod svg;
mod views;

pub(super) const HELP: &str = "coat S worn-paint|rusty-metal|old-wood|mossy-stone|leather|..|keep [tint=RRGGBB] [under=recipe:RRGGBB] [wear= chips= rust= grime= dust=k[:RRGGBB] moss=k[:RRGGBB] snow= drips= fade= 0..1] [vary=0..1] [scale=1] [relief=1] [rim=m] [res=auto] [seed=1] [AREA] (whole look, wear on edges, dirt in seams, rows of like parts vary. keep leaves the surfaces and adds use, and grain to kit parts, under=steel is what shows where paint is gone. Leave res away: big things get several sharp pictures)
coat looks
etch S scales|feathers|fur|pebbles|patches|rosettes|stripes|pores|wrinkles|veins|cracks|scratches|hammered|studs|bark|rock|weave|plates|bands|panels [size=m|BIG:SMALL] [depth=m] [gap=m] [flow=x|y|z|down|x,y,z] [tint=RRGGBB] [glow=RRGGBB] [shade=.5] [vary=0..1] [amount=1] [res=1024] [seed=1] [AREA] (vary: each scale its own color. Markings over the whole body: giraffe patches size=.4:.1, large on the trunk and small on thin limbs, leopard rosettes, zebra and tiger stripes gap=pale width)
etch S groove|ridge|crease|seam|stitches|rivets|scar|weld path=x,y,z/x,y,z/..|ring=z:1.2 [width=m] [depth=m] [gap=m] [mirror=x] (AREA: at=x,y,z/.. radius=m off=x,y,z,r side=top|bottom|front|back|left|right height=z0,z1 color=RRGGBB mirror=x)
shader S name=formula .. [res=1024] [seed=1] [AREA] (paint by formula, GLSL grammar, worked out for every texel: set color rough metal height(m) glow mask, or names of your own to use in later ones, f(x)=.. too. Given: p meters, q 0..1 across the selection, o w the same for each part, n uv flow grain, cavity edge id line along and the present color rough metal glow. help shader)
print S [from=front|back|left|right|top|x,y,z] [at=x,y,z size=w[,h]] [curve=z] [turn=deg] [wear=0..1] [fade=0..1] [glow=0..50 halo=.4] [rough=] [metal=] [relief=m] [ink=0..1] [oil=0..1] [res=] <svg viewBox='0 0 W H'>..</svg> | FILE.svg | FILE.png (poster, label, screen, side art. Glowing runes: relief=-.012 glow=5 halo=.7, light wells up in the cracks. Fills the side unless at= size=, from=left,right prints both, curve=z wraps a can. All of SVG: gradients, strokes, clips, blur filters; text in Inter with any weight, font-stretch=condensed, font-family=pixel; sprites: <pixels x= y= width= rows='..A..|.ABA.' A='#f00' B='#fff'/>, ornament: <scroll|key x= y= width= height= fill=/> <rosette|compass cx= cy= r= fill=/>, ragged='3' on a shape or <g>: coast, torn or peeling edge; ink drawn by hand, oil in brush strokes)
facets S [vary=.35] [hue=.35] [ground=.25] [seed=1] (low poly: every flat face its own shade, warmer on top, darker below)
viewpaint S PICTURE.png [views=6|4 | view=auto|AZ,EL] [relief=0..1] [fill=on] [even=on] [res=1024] [AREA] (lay a painted viewkit sheet, or one concept picture, onto the model)
viewkit S NEW_FOLDER [views=6|4] [tile=512] (sheet of all sides with prompt for an image generator, standalone)";

pub(super) use area::along;
pub(super) fn looks() -> String {
    looks::names()
}
pub(super) fn query(_: &Scene, fields: &[&str]) -> Res<Option<String>> {
    Ok(match fields {
        ["coat", "looks"] => Some(looks::names()),
        ["etch", "kinds"] => Some(etch::names()),
        _ => None,
    })
}
/// Hair painted on the skin a coat grows from, so gaps show hair as well.
/// Markings take the shape of the hair too.
pub(super) fn under(s: &mut Scene, selector: &str, rest: &[&str]) -> Res<()> {
    let mut canvas = Canvas::open(s, selector, None)?;
    etch::apply(&mut canvas, "fur", rest, &[])?;
    canvas.store(s, "skin").map(|_| ())
}
/// A look for a part another command has just made.
pub(super) fn dress_up(s: &mut Scene, id: &str, look: &str, rest: &[&str]) -> Res<String> {
    looks::run(s, id, look, rest)
}
pub(super) fn write(s: &Scene, fields: &[&str], dir: &Path) -> Res<String> {
    views::write(s, fields, dir)
}
pub(super) fn edit(s: &mut Scene, fields: &[&str], dir: &Path) -> Res<bool> {
    match fields {
        ["coat", selector, look, rest @ ..] => say(looks::run(s, selector, look, rest)?),
        ["viewpaint", ..] => say(views::paint(s, fields, dir)?),
        ["shader", selector, rest @ ..] => say(shader::run(s, selector, rest)?),
        ["print", selector, rest @ ..] => say(print::run(s, selector, rest, dir)?),
        ["facets", selector, rest @ ..] => say(facets::run(s, selector, rest)?),
        ["etch", selector, kind, rest @ ..] => say(etch::run(s, selector, kind, rest)?),
        _ => return Ok(false),
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A guide is only worth its bytes when what it shows works.
    #[test]
    fn every_recipe_of_the_guides_runs() {
        let mut count = 0;
        for (guide, word) in [(guide::SHADER, ": shader S "), (guide::PRINT, ": print S ")] {
            let list = guide.split_once("Recipes:\n").unwrap().1;
            for line in list.lines() {
                let (name, code) = line.split_once(word).unwrap_or_else(|| panic!("{line}"));
                let flat = if word.contains("print") {
                    ".6 .05 .4"
                } else {
                    ".6 .5 .5"
                };
                let code = format!(
                    "box a {flat} .02 2 @0,0,.4;{} a {code}",
                    word[2..].trim_end_matches(" S ")
                );
                let (_, _, reply) = Scene::default()
                    .batch(&code, Path::new("."))
                    .unwrap_or_else(|e| panic!("{name}: {e}"));
                assert!(!reply.contains("too steep"), "{name}: {reply}");
                assert!(!reply.contains("cut at"), "{name}: {reply}");
                count += 1;
            }
        }
        assert!(count > 12);
    }
}

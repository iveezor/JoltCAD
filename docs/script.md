# Scripts in a batch

A batch can hold loops, names, formulas, conditions, commands of your own and random numbers. The script unfolds into plain commands before anything runs, so the saved `.forge` file has no script in it, opens in any version and replays the same.

```text
start style realistic
mat stone 8a8378 0 .9
let rows=6, n=9
def block(x,z,w=.38) {
  box b.{x:.2f}.{z:.2f} {w} .2 .14 .015 @{x},{rnd(.008)},{z} ^0,0,{rnd(1.5)} :stone
}
for r in 0..rows {
  for i in 0..n { block(i*.4 + .2*(r%2), .07+r*.15, rnd(.34,.39)) }
}
```

54 stones, none of them alike, from 330 characters.

## Names and formulas

- `let r=.4, tones=[oak,walnut]` names values. `r=.4` alone does the same, `r+=.1` changes one.
- `{...}` anywhere in a command writes the value of a formula: `cylinder post.{i} {r/2} {h} @{cosd(a)*2},0,{h/2}`. `{a,b,c}` writes `a,b,c`. `{i:02}` pads with zeros and `{x:.2f}` sets the digits. Other numbers have up to five.
- Operators are `+ - * / // % **`, `== != < > <= >=`, `and or not`, `in`, `a if test else b` and `test ? a : b`.
- Functions are `sin cos tan asin acos atan atan2` in radians, `sind cosd` in degrees, `sqrt abs min max floor ceil round int sign fract mod pow exp log hypot deg rad`, `mix(a,b,t) clamp(x,a,b) step smoothstep noise(x,y,z)`, `len sum range enumerate zip str`, `append(L,x)` for a list with one more item, and `pi`, `tau`.
- A list is `[1,2,3]` or `[oak,walnut]` and may go over several lines. `L[i]` starts again past the end, so `tones[i]` always has an answer. `[1,2]+[3,4]` adds item by item.
- A name nobody set is a word inside a list, a function or a call, as in `pick(rusty-metal,worn-paint)`. In a formula of its own it is a mistake. Quotes make a word of anything: `'a b'`. Values go into words with braces, in quotes or without: `let P=f"tail{i}", Q=arm.{i:02}.l`.

## Blocks

- `for i in 0..12 { ... }` counts from 0 to 11. `0..=12` includes the end, `0..2 step .25` and `range(0,2,.25)` set the step, `for i 12 { ... }` is the short form.
- `for m in [oak,ash] { ... }`, `for a,b in [[1,oak],[2,ash]] { ... }`, `for i,m in enumerate(tones) { ... }` or just `for i,m in [oak,ash]`. A list may hold patterns of parts: `for s in [rope.*,cap*]`.
- `if test { ... } else if other { ... } else { ... }`. `break` and `continue` work in loops.
- `def leg(x,y,h=.7) { ... }` makes a command of your own. Call it as `leg(.4,.3)` or `leg .4 .3 h=.8`. Values that it sets stay inside. A def may call itself, up to 40 deep. A def with the name of a command, such as `def box(id,w) { ... }`, uses that command inside.
- Names and defs stay for later calls in the same connection. They are gone after a restart. The parts are not.

## Creatures

`body rex tiger h=.95` runs one of the recipes on board, which are written in this language. See [Animals and people](assets.md#animals-and-people). `building hut cottage size=7,6` does the same for houses, see [whole maps](assets.md#whole-maps).

## Random numbers

`rnd()` lies in 0 to 1, `rnd(a)` in -a to a, `rnd(a,b)` in a to b. `randint(a,b)` includes both ends. `pick(a,b,c)` or `pick(L)` takes one, `shuffle(L)` mixes a list. The numbers depend on `seed N` and on the place of the command in the batch, so a corrected batch keeps the shapes you saw.

## Mistakes

A block with its body is one command and has one number. A mistake names that number, the round of the loop and the finished command. What fails in every round is told once:

```text
command 3 at i=0 (bevil c.0 .01): unknown command bevil, use help (and 3 more like it)
command 5 called by #6 (cylinder leg.1 .05 -1 @1,0,.5): expected a positive length, got -1
```

[Resume](sessions.md) with the whole block: `resume TOKEN #3 for i in 0..4 { ... };#5 def leg(x) { ... }`.

A batch unfolds to at most 20,000 commands and 2 MiB. Files that are written, `photo`, `export` and the like stay outside of blocks. Style sheets in a `print` drawing keep their braces.

# From idea to game asset

Whole-job commands for assets that end up in a game. Each replaces a chain of smaller steps, takes plain options, and writes ordinary meshes, textures, skeletons and clips that every other command can edit further.

| Job | Commands |
| --- | --- |
| Use a model from elsewhere | [`import`, `remesh`, `shells`](#models-from-elsewhere) |
| Trees, rocks, ground | [`tree`, `rock`, `terrain`, `plant`, `grass`, `litter`, `scatter`, `drop`](#nature) |
| A whole map with streets and houses | [`terrain`, `building`, `scatter along=`, `settle`, `ship engine=roblox`](#whole-maps) |
| Any surface you can describe | [`shader`](#surfaces-by-formula) |
| Posters, screens, labels, side art | [`print`](#printed-artwork) |
| Animals and people to start from | [`body`](#animals-and-people) |
| Fur, wool, feathers, manes, plumes | [`fur`, `hair`](#fur-feathers-and-hair) |
| Wear, relief, ready looks | [`coat`, `etch`](#finished-surfaces) |
| Textures painted by an image generator | [`viewkit`, `viewpaint`](#ai-painted-textures) |
| Carved detail on a light mesh | [`sculptstroke` along a path, `sculptbake`](#sculpted-detail) |
| Skeleton and animation | [`autorig`, `moves`](#skeleton-and-animation) |
| Review | [`mistakes`, `refine`, `tuck` and the review previews](#review) |
| Files for an engine | [`ship`](#ship-to-an-engine) |

```text
start style cartoon;terrain land hills size=16 path=-8,0/0,1/8,0:1.4;tree oak oak height=5;rock stone boulder size=1.2;scatter oak,stone wood on=land count=14 gap=2 path=-8,0/0,1/8,0:3;grass turf on=land count=1500
ship Wood engine=godot
```

## Models from elsewhere

```text
import dog dog.glb height=.9
remesh dog 6000 name=pup texture=1024
```

`import id FILE.glb|FILE.fbx|FILE.obj` reads a file beside the document and stands it on the ground. `height=` or `size=` sets its size in metres and `turn=` its direction. `join=off` keeps the parts of the file apart, `place=keep` its position. Embedded and adjacent textures come along, reduced to `texture=`. A file from an image-to-3D generator is the typical case: one dense surface with holes and loose bits. Skeletons and clips are not taken over, and the reply says so. Use `autorig` for a new one.

`remesh id triangles` makes a clean light mesh from any surface or group: closed, with evenly flowing faces, unwrapped, with color, normals, roughness and metalness baked from the original. Fine parts get more triangles than flat ones unless `even=1`. `symmetry=auto` mirrors what is nearly mirrored. `solid=` decides whether open sheets get a thickness, `blend=m` melts parts into each other, and `detail=` sets the grid it reads the form with. `focus=head*,hair/hand*:3` gives the places around these parts a grid three times finer and more of the triangles, so a face and fingers stay crisp on a light body. A place can also be `x,y,z,radius`, several are separated by `/`, and with `symmetry=x` the other side comes along. `name=` keeps the original beside the result. `shells` lists the separate pieces of a mesh with their size and holes.

## Nature

`tree ID oak|birch|pine|palm|willow|cherry|cypress|bush|dead` grows a trunk, branches and leaves as one mesh with one texture. `height=` sets the trunk height and `tris=` the triangle budget. Palms grow curved ringed trunks, coconuts and arching fronds with separate leaflets. Use at least 700 triangles for a palm. The default low-poly palm uses up to 1500. `form=` picks the look: `leafy` for realistic and painted scenes, with cards cut to the outline of real twigs and leaves, `puffy` rounded crowns, `facet` low poly and `voxel` blocks. By default it follows the [art style](styles.md). `season=`, `leaves=`, `spread=` and `tint=` vary it, `seed=` makes another one. In winter, pine boughs collect uneven caps of snow and bare trees carry thin ridges on their thicker branches. This works with `facet`, `puffy` and `leafy` and keeps the tree in one mesh.

`bend=0..1` makes trunk and branches crooked, `roots=0..1` swells the foot into buttresses, and `moss=.5` or `moss=.5:8f9c78` hangs tufts of long and short strands below the branches as `ID.moss`, within the triangle budget. A `cypress` is the tree of the swamp: a high bare trunk on broad roots, flat tiers of leaves and moss.

`rock ID boulder|slab|cliff|pillar|pebbles|crystal` breaks a body along planes, carves ledges, cracks and hollows into it and bakes the finer relief into a normal map. The low poly style keeps the plain broken faces, and `look=strata` or another look paints them. `size=` takes metres or `x,y,z`, `look=` any `coat` surface, `sharp=` runs from river stone to fresh break.

`terrain ID hills|mountains|dunes|island|canyon|plain` makes ground with a matching painted texture. `path=x,y/x,y:width` levels and paints a way, `flat=x,y,radius` a building site, `water=z` adds a water surface. `detail=` sets the cells along the long side. Dunes have a long windward slope, a shorter slip face and ripples in the normal map. Low detail broadens the crests. In the low poly style every face has one color, and `detail` starts at 40.

`pond=x,y,radius[,depth]` cuts an irregular basin after paths and flats, darkens the bank and adds shallow and deep water in `ID.water`. The center is local to the terrain. Leave room around it for the bank. Radius is at least 1/48 of the long side. Depth defaults to 21% of the radius and can run from .001 m to the radius. The grid gets at least eight cells per radius. On sand the ground water keeps a ring of grass around the pond. A pond replaces the sea on an island. Choose either `pond=` or `water=`.

`mist ID` makes things of air from a few soft see-through cards. `kind=ground` lays long banks over water or grass, `size=x,y,z` says how wide and how high they lie. `kind=smoke` and `kind=steam` rise from `at=` to the height `size=m` and drift with `wind=x,y`. `kind=glow` is the halo around a lamp. `thick=` sets how much they hide.

```text
mist fog size=11,7,.5 at=0,0,.1;mist stack kind=smoke size=2.4 at=0,0,3;mist lamp kind=glow size=.6 tint=ffb45a at=1,-1,1.4
```

`base=METRES` puts the ground on a solid block of soil and stone, ready as a diorama. `base=METRES:rock` hangs a rock below it, for a floating island. `edge=round` cuts the land to a disc, `edge=natural` to an uneven outline with bays and points. Land and block are one closed piece: ledges step out of its walls, soil with stones shows under the turf, and grass, sand or snow lies wherever it is flat enough. Canyons, mountains and islands are carved this way without a block too. `theme=desert` has banded layers of sandstone, the others gray rock. In the low poly, voxel, pixel and psx styles the block is a part of its own, `ID.base`. Water gets sides where the block is cut.

```text
terrain camp plain size=10 height=.4 base=.8 edge=natural
terrain isle hills size=12 height=1.5 base=6:rock edge=round @0,0,8
```

`plant ID reeds|cattails|fern|grass|agave|lily|flowers|mushroom` makes one mesh per plant, sharing a texture across kinds. Separate kinds with commas to alternate them. `size=` scales the plant in metres (diameter for a lily pad). Use `at=x,y,z` to place one, `radius=` for a patch, or `on=SURFACE count=N` to spread them over a mesh. With both `at=` and `on=` the ground sets the height. `gap=` sets the minimum spacing. The command reports how many fit. `shore=on` follows the waterline, and lilies float on the water. Both find the ground that has some by themselves when `on=` is left out.

```text
terrain land dunes size=15 height=2 detail=50 pond=.6,-1.7,2.8 base=1 edge=natural
tree palm palm height=4 @-2,-1,0
drop palm on=land
plant bank cattails,reeds,fern,agave,flowers shore=on count=40 gap=.24
plant pads lily count=12 gap=.4
```

`grass ID on=SURFACE` plants tufts of cut-out blades as one mesh. `flowers=0..1` mixes blossoms in. `scatter SRC,SRC2 NAME on=SURFACE count=N` places linked copies that share their mesh, on the slope and height you allow, with `gap=` between them, away from `clear=` parts and `path=`. A source not used before becomes the first copy, so nothing is left lying at the origin. `keep=on` leaves it. `drop S on=SURFACE` sets existing parts down on the ground.

`litter ID on=SURFACE kind=leaves near=oak,wall*` covers ground with fallen `leaves`, `petals`, `needles`, `straw`, `scraps` or `chips` as one mesh. They lie in drifts against and under the `near=` parts and thin out in the open. Low poly crowns are made of many faces of one size in neighboring colors, from red to gold in autumn. `heap=` is how strongly they gather. `tree .. fruit=C0392B,18` hangs fruit in a crown, and `terrain .. slope=12` tilts the land by that many degrees up to the back, so that a hillside climbs behind the scene.

## Whole maps

From 60 metres on, `terrain` lays its ground out in tiles. The picture stays at about one centimetre per pixel at any size, paths and shores run smooth, and gentle slopes have no bumps to trip over. Keep the length under about 250 metres.

```text
style realistic
terrain land dunes size=200 height=9 pond=0,14,16 path=-95,-60/-40,-36/0,-24/45,-30/95,-8:6 theme=desert
building a adobe
building b adobe size=9.5,7 floors=2 tint=e3c49c
building t tower cover=clay at=-40,58 on=land
scatter a.*,b.* homes on=land count=14 along=-95,-60/-40,-36/0,-24/45,-30/95,-8:6 gap=4
tree palm palm height=8
rock stone boulder size=1.6
scatter palm trees on=land count=60 gap=3 at=0,14 radius=36
scatter stone stones on=land count=80 gap=2
```

`building ID KIND` makes a finished house to walk into: `cottage`, `timber`, `brick`, `adobe`, `villa`, `cabin`, `shop`, `barn` or `tower`, with real openings in the walls, floors, stairs, windows, lamps and a roof. `size=w,d`, `floors=`, `roof=gable|hip|flat`, `cover=`, `wall=`, `tint=`, `trim=`, `accent=`, `door=`, `window=`, `chimney=`, `porch=` and `pitch=` change it. The front looks along -Y, the parts are `ID.*` and the door leaf is `ID.leaf`. `open=on` swings it into the room. Windows and lamps are light versions, `fine=1` gives full ones for a house seen from close up. With `at=x,y on=LAND` the house stands on the ground and the ground is made level under it.

`scatter` keeps off water, the road of the ground, houses, trunks and its own copies. `clear=off` turns that off. `along=x,y/x,y:width` lines both sides of a way, `side=left` or `side=right` one of them, `set=` metres back from its edge. Houses face the way, keep their size and stand level: the ground is cut and filled under them. `level=on|off` decides that for other things. `face=x,y` turns copies to a place. `settle S on=LAND at=x,y turn=30` puts a whole group down as one thing in the same way, such as a stall or a statue on its base.

For Roblox send `ship Town engine=roblox`. See [maps for Roblox](#a-map-for-roblox).

## Wheels, chains and sprockets

`gear` makes the moving parts that take the longest by hand. The axle runs along X, the front is -Y.

```text
gear front wheel at=0,-.6,.37 r=.37 width=.055 tread=gravel spokes=28
gear rear wheel at=0,.43,.37 r=.37 width=.055 tread=gravel spokes=28 hub=.065
gear ring sprocket at=-.045,0,.3 teeth=32 bore=.07
gear cog sprocket at=-.045,.43,.37 teeth=17
gear c chain wheels=0,.3,32/.43,.37,17 x=-.045
gear brake disc at=.03,-.6,.37 r=.09
```

The chain runs around the sprockets in the order given and takes whole links. A tensioner that pushes from outside has `-1` after its teeth. Motorcycle chains use `pitch=.015875`. `cassette cogs=51,45,39,33,28,24,21,18` stacks sprockets toward -X. Each part is separate, so one joint for each axle turns the wheel: `bind front.* AxleFront`. Finish with `budget * 5000` when the machine has a [triangle limit](optimize.md#a-whole-model-inside-a-limit).

## Finished surfaces

`coat S LOOK` gives selected parts one shared, fully painted texture set that knows the form: paint chips at outer edges, dirt collects in seams and runs down from ledges and bolts, the foot of a thing is dirtier than its top, moss and snow lie on top.

```text
coat hull* worn-paint tint=C8642A wear=.6
coat step moss=.5 side=top radius=.6 at=0,0,.3
coat blade keep grime=.4
```

There are 35 looks: `worn-paint`, `clean-paint`, `enamel` (glossy under a clear coat), `rusty-metal`, `battle-steel`, `dark-iron`, `bronze`, `gold`, `planks`, `fine-wood`, `veneer` (varnished, both halves of a face mirror each other), `old-wood`, `painted-wood`, `bark`, `raw-rock`, `strata` (banded sandstone), `mossy-stone`, `old-stone`, `snowy-rock`, `brickwork`, `marble`, `concrete`, `plaster`, `terracotta`, `ceramic` (glazed), `sand`, `soil`, `verdigris` (old copper), `leather`, `hide`, `skin`, `cloth`, `parchment` (old paper), `plastic`, `rubber`, and `keep`, which adds wear to what is there. Wood grain, bark and brushed metal run along each part, also along bent ones. `scale=` widens or tightens the pattern. `coat looks` lists them. `wear`, `chips`, `rust`, `grime`, `dust`, `moss`, `snow`, `drips` and `fade` run from 0 to 1. Values that you leave out come from the look. `keep` starts from wear .5, grime .4 and fade .3. Clear parts such as glass stay as they are when they are selected with others. Parts share one picture, and near the texture limit it is made smaller instead of failing. `under=recipe:RRGGBB` picks what shows through the chips, `rim=` how far wear reaches from an edge. Paint goes at corners and edges first and stays on the faces. For painted metal `coat S worn-paint tint=` does the paint, the steel below and the use in one command. `keep` on rough materials without `under=` rubs the edges pale, as on stone, wood and cloth.

Six or more parts of the same shape, such as shingles, planks and wall stones, each get a slightly different shade and hue the first time they are coated. `vary=0..1` sets how far they differ and also works on any other selection, `vary=0` keeps them alike. `moss=.4:8DB04A` picks the color of the moss and `dust=.3:C9A878` that of the dust.

`carve S KIND` goes further than a normal map: it fuses the selected parts into one closed skin, cuts the pattern into the real shape and bakes the rest, so the outline of a cliff, a trunk or an elephant is no longer smooth. `bark` and `roots` run along limbs, `strata` steps out in ledges, `rock` breaks into blocks, `stone` wears down, `hide` wrinkles, `folds` hang like cloth, and `height=FORMULA` takes a formula from 0 to 1 in the grammar of `shader`. `depth=` and `size=` are metres and follow the size of the thing when left out. `name=` names the result, which replaces the parts. Paint it afterwards. In the low poly style it keeps flat facets and bakes nothing, so `carve cliff strata depth=.3 size=.7 tris=2000` followed by `coat cliff strata scale=1.6` gives layered cliffs.
```text
limb trunk .5,.42,.36,.3 0,0,0/.05,0,1/-.05,.05,2/.1,0,3;limb bough .22,.15,.08 0,0,2.2/.7,.1,2.9/1.3,.1,3.1
carve trunk,bough bark name=tree tris=9000;coat tree bark moss=.4
```
`etch S KIND` cuts relief into the texture set of a part: patterns over the whole skin (`scales`, `feathers`, `pebbles`, `hammered`, `studs`, `pores`, `scratches`, `wrinkles`, `cracks`, `veins`, `splits`, `fur`, `bark`, `rock`, `weave`, `plates`, `bands` for belly plates, `panels`, `patches` for the fields of a giraffe or dry mud, `rosettes` for a leopard, `stripes` for a zebra or tiger), or a line along `path=` or around `ring=z:1.2` (`groove`, `ridge`, `crease`, `seam`, `stitches`, `rivets`, `scar`, `weld`). `size`, `depth` and `gap` are metres. `size=.4:.1` makes `patches`, `rosettes`, `pebbles` and `scales` large on the trunk and small on thin limbs. `stripes` run across the trunk and every limb and join at the shoulders, `size=` is one dark and one pale stripe together and `gap=` the pale one. `flow=` is the direction that scales, feathers and fur point. `fur` paints strands: each tuft takes the color at its root, so markings end in hair instead of a clean line. `glow=` lights the marks, for runes and lava cracks. `vary=0..1` gives every scale, feather, pebble or plate a color of its own. `panels` lays out plates of uneven sizes with thin seams and screws in the corners of the larger ones, for hulls, armor and machines. The silhouette and triangle count stay the same.

`facets S` is the finish for low poly: every flat face gets its own shade, a little warmer on top and darker toward the ground (`ground=`). Textured, clear and glowing parts are left alone.

`coat`, `etch` and `shader` take the same area options: `at=x,y,z/..` with `radius=`, `side=top|bottom|front|back|left|right`, `height=z0,z1`, `color=RRGGBB` for parts of that color, `off=x,y,z,r` for a place to leave out (several with `/`), and `mirror=x`.

## Surfaces by formula

`shader S name=formula ..` works out the color, gloss and relief of every texel, like a fragment shader or a Blender node graph, and stores the result in ordinary PBR maps. The grammar is GLSL.

```text
box wall 1.6 .2 1.2 .01 2 @0,0,.6
shader wall t=brick(uv,.22,.08) m=smoothstep(.004,.011,t.x) f=fbm(p*40) color=mix(#8d8a82,ramp(t.y,#7e3b28,#a5553a,#8d4530)*(1+.25*f),m) rough=.9 height=.006*m+.0012*f*m
```

A command holds as many steps as you like, on one line or several, and later steps use earlier ones. `f(x)=..` makes a function. These names set the result:

| Output | Meaning |
|---|---|
| `color` | What you see, `#RRGGBB` or `vec3` 0 to 1. |
| `rough`, `metal` | 0 to 1. |
| `height` | Relief in metres. It becomes a normal map. The reply names the lowest and highest value and warns when it is too steep. |
| `glow` | Emitted color. |
| `mask` | 0 to 1, where the command acts at all. |

Outputs you leave out stay as they are, so several shaders, `coat keep`, `etch` and `print` lie on top of each other.

| Input | Meaning |
|---|---|
| `p`, `q` | Place in the world in metres, and 0 to 1 across the selection. |
| `o`, `w` | Place from the middle of each part, turned with it, and the same as 0 to 1. |
| `uv` | Metres across and up on the side a texel faces. |
| `n`, `flow` | Outward direction, and the direction along the surface set with `flow=`. |
| `cavity`, `edge` | 0 to 1 in seams and hollows, and on outer edges. |
| `id` | A random number for each part. |
| `grain` | Place in metres with `z` along the part, also when it is bent or a grown limb. For wood, bark and brushed metal. |
| `side` | The outward direction in the frame of `grain`, so boards lie square on every face of a turned part. |
| `line`, `along` | Distance to and way along `path=x,y,z/..` or `ring=z:HEIGHT`. |
| `color`, `rough`, `metal`, `glow` | The present surface. |

Next to the usual GLSL functions there are `noise`, `fbm`, `ridge`, `cells` (distance to the border, random number, distance to the center), `hash`, `brick`, `tiles`, `warp`, `stretch`, `rot`, `seg`, `box`, `ramp`, `hsv`, `hue`, `sat`, `gray`, `on(PARTS)`, real stuff such as `oak(p)`, `leather(p)`, `fabric(p)`, `steel(p)` or any other plain `dress` recipe, and four masks of use at the right size for the thing: `wear(k)`, `chips(k)`, `scratches(k)` and `cracks(k)` with `k` from 0 to 1. The stuff functions give three numbers: `x` the tone around 1, `y` the height in metres and `z` the roughness, so `w=oak(p) color=#6b4426*w.x height=w.y rough=w.z` is a finished wood that you can go on to paint, stripe or stain. All patterns are solid, so they need no UVs and run across parts without a seam. `help shader` explains each and brings 8 surfaces to adapt: mushroom cap, mossy bricks, lava, scaly skin, tiger stripes, racing stripes, hull plates and striped canvas. For wood, metal, leather, stone and cloth `coat` is richer and one word.

A pattern that is written once for a seed is the same on every run. `lowpoly` takes `coat`, `shader` and `print` in a softer, painted form, for old stone, wood and labels. `voxel`, `pixel` and `psx` refuse them, as they do not use such maps.

## Printed artwork

`print S OPTIONS DRAWING` lays layered artwork on a surface. The drawing is SVG, written in the command or taken from a `FILE.svg` or `FILE.png` beside the document.

```text
box sign .9 .04 .5 .01 2 @0,0,1
print sign from=front wear=.3 fade=.2 <svg viewBox='0 0 180 100'><rect width='180' height='100' fill='#14304f'/><rect x='5' y='5' width='170' height='90' fill='none' stroke='#f3d9a0' stroke-width='3'/><text x='90' y='54' text-anchor='middle' font-size='36' font-weight='900' fill='#f3d9a0'>HARBOR</text><text x='90' y='78' text-anchor='middle' font-size='13' letter-spacing='3' fill='#e4672f'>FISH AND SALT</text></svg>
```

- **Place.** The drawing fills the widest side, or the sides in `from=front,left`. `at=x,y,z size=w,h` puts it anywhere as a decal, `turn=` turns it, `curve=z` wraps a can or pipe. Parts in front keep it off, as with a real print.
- **Age.** `wear=` chips and scuffs it, `fade=` lets the sun take the colors, `relief=` presses it in, `rough=` and `metal=` make foil or enamel.
- **Light.** `glow=` turns it into a screen, neon or a lit marquee. Thin lines also light the surface beside them, `halo=0..1` sets how much.
- **Fit.** The reply says how much of the drawing falls beside the part or lies under another one.
- **Text.** Set in Inter with any `font-weight`, `font-stretch='condensed'`, italics, outlines, `letter-spacing` and `textLength`. `font-family='serif'` and the finer `'display'` suit books, shop signs, old labels and engraved plates. `font-family='pixel'` is a 5 by 7 dot font for screens. Text that runs over the border is named in the reply.
- **Sprites.** `<pixels x= y= width= rows='..A..|.ABA.' A='#f00' B='#fff'/>` draws pixel art from rows of letters.
- **Ornament.** `<scroll x= y= width= height= fill=/>` is a vine with spirals, leaves and flowers for friezes, locks and frames, `<key ../>` a Greek key, `<rosette cx= cy= r= petals=8 fill=/>` a flower in a circle and `<compass cx= cy= r= fill= light=/>` the rose of a chart. With `relief=.001 metal=1` they become inlay or carving, with a negative relief an engraving.
- **Runes.** A negative relief together with `glow=` cuts the drawing in and lights it from within: brightest along the bottom of each stroke, dim at its walls, and the light wells up in the dark cracks of bark or stone around it (`relief=-.012 glow=5 halo=.7`).
- **Rough edges.** `ragged='3'` on a shape or a `<g>` lets its outline wander by about three units of the drawing, with wide bays and small ones along them. A coast, torn paper, peeling plaster or a rust stain then needs only a few points. The push depends on the place alone, so two countries that share a border still meet.
- **By hand.** `ink=0..1` redraws the picture with a pen: lines wander, washes pool and the paper shows, for maps, charts and old books. `oil=0..1` lays it on in thick strokes of a brush, for paintings.
- **SVG.** Gradients, clips, masks, patterns, dashes, blur and shadow filters work. Linked pictures are never loaded.

Where nothing is drawn the surface stays. A drawing on a picture shared with a large model gets a picture of its own when it would have too few pixels, `own=on|off` decides it. `help print` has side art, a game screen, a warning label, hazard stripes and a gauge to adapt.

## Animals and people

`body ID KIND` builds a finished creature in natural proportions: one closed skin with muscles under it, eyes in their sockets with lids, nose, claws or hooves, and a painted coat with short hair where the animal has it. It faces −Y and stands on z = 0. A mantis, beetle, ant or spider is built of shell plates and a bird or griffin is covered in rows of feathers. These, the reptiles, the fish and the small animals come with their joints and the clips `Walk` or `Swim`, `Idle` and `Attack`, or `Fly` for what has feathers.

```text
style realistic
body cat tiger h=.95 at=-1.2,0,0
body rex wolf h=.8 at=1.2,0,0
autorig rex,rex.* quadruped
```

| Kind | Skin | Options beside `h`, `build`, `tris`, `skin`, `at` |
| --- | --- | --- |
| `tiger` `lion` `leopard` `panther` `housecat` `wolf` `fox` `dog` | `beast` | `len neck leg muzzle ear tail mane=0..2 jaw=0..1 ear_drop=1 tail_curl=1`, colors `main second pale dark` |
| `horse` `deer` `cow` `pig` `sheep` `goat` `elephant` `giraffe` `zebra` `rhino` | `hoof` | `len neck leg muzzle ear tail mane=0..2 horns=0..2 jaw=0..1 spots=1 hair`, colors `main second pale dark` |
| `bear` | `bear` | `hump muzzle neck ear panda`, colors `main tip dark muzzle_col` |
| `dragon` | `scale` | `legs neck tail span fold horn snout jaw`, colors `main belly membrane accent` |
| `human` | `plain` | `heads sex=m\|f age face smile gaze hands=grip handle wear hair beard hat`, colors `tone lip brow suit gloves main second trim` |
| `tortoise` `raptor` `crocodile` `lizard` | `reptile` | `neck leg tail jaw sea variant=iguana\|gecko\|komodo scales rig`, colors `main second belly shell seam` |
| `shark` `dolphin` `whale` `fish` `octopus` `ray` | `fish` | `len tail fin jaw rig`, colors `main second belly dark` |
| `rabbit` `frog` `monkey` `penguin` `rat` `snake` | `small` | `ear tail leg rig`, colors `main second belly dark` |
| `eagle` `owl` `crow` `parrot` `griffin` | `bird` | `span fold=0..1 neck leg tail crest beak face=eagle\|owl rig`, colors `main second tip beak feet` |
| `mantis` `beetle` `ant` `spider` | `chitin` | `legs claws wings horns eyes shine rig`, colors `main second joint` |

These options change the shape or the paint further. Numbers are 1 when left out, unless a value is given here:

| Option | For | What it does |
| --- | --- | --- |
| `len` `neck` `leg` `tail` `ear` | most animals | Length of the trunk, neck, legs, tail or ears |
| `muzzle` `snout` `beak` | mammals, dragon, birds | Length of the face |
| `jaw=0..1` | all with a mouth | Opens it |
| `span` `fold=0..1` `wings` | birds, dragon, insects | Wing span, how far the wings are closed, size of insect wings |
| `horn` `horns` `claws` `legs` | dragon and reptiles, hoofed animals and insects | Size. `legs=2` on a dragon makes a wyvern |
| `fin` `sea=1` | fish, tortoise | Size of the fins, flippers instead of feet |
| `face=oval` `smile=.28` `gaze=0` `gazeV=0` | human | Shape of the face, mouth, where the eyes look to the side and up |
| `tone` `lip` `brow` | human | Colors of skin, lips and brows |
| `pale` `dark` `belly` `feet` | animals | Colors of the light parts, dark marks, belly and feet |
| `membrane` `accent` `shell` `seam` | dragon, reptiles | Colors of wing skin, horns and spikes, shell plates and the lines between them |
| `scales` `shine` | reptiles, insects | Strength of the scales, gloss of the shell |
| `res` | all | Side of the texture in pixels |

Everyday names bring their own options: `cat kitten lioness puma jaguar shepherd retriever husky pony unicorn stag elk doe fawn calf bull highland piglet lamb grizzly blackbear polarbear panda wyvern turtle seaturtle dinosaur trex alligator iguana gecko komodo hawk falcon raven snowyowl gryphon bunny toad chimp mouse cobra greatwhite humpback clownfish manta man woman`. Whatever you write yourself still counts, as in `body f husky h=.5`.

`eye=RRGGBB` colors the eyes of any of them. `help body` lists every option with its value when left out.

`h` is the height at the shoulder for animals, the full height for people and small animals, and the length for fish and whales. A stag stands nearly twice that with its antlers. `mane=0..2` makes a mane or the ruff of a stag longer and denser, `hair=RRGGBB` colors the mane of a horse. The other numbers stretch a feature, and most are 1 for the animal of the table: `lion mane=0` is a lioness, `dog ear_drop=1` a retriever and `dog tail_curl=1` a husky, `horse h=1.1 leg=.85 build=1.2` a pony, `horse horns=1` a unicorn, `deer horns=0` a doe, `deer h=.6 horns=0 spots=1` a fawn, `cow horns=2` has the wide horns of a longhorn and `cow mane=2` the long coat of highland cattle. `bear` is a grizzly, `bear h=.92 build=.9 hump=.12 main=1a1818 tip=262322 dark=100f0f muzzle_col=7b5a3c` a black bear, `bear h=1.22 hump=.1 muzzle=1.18 neck=1.35 ear=.72 main=ebe4d6 tip=f5f2ea dark=d7cebc muzzle_col=e8e1d2` a polar bear, `bear h=.8 build=1.14 muzzle=.68 neck=.82 panda=1` a panda. `dragon jaw=.5` roars with its wings spread, `dragon fold=.82 jaw=0` rests with folded wings, and `dragon legs=2` is a wyvern that walks on its wings. `skin=off` leaves the skin plain for a `shader` of your own. People stand with their arms a little out. `heads=5` is a stylized figure, `heads=3.5` a chibi. The body is `ID` and the rest `ID.eye.l`, `ID.nose`, `ID.claw.*`, so `fur ID coat`, `coat ID.claw.*` and `autorig ID,ID.*` work at once.

A person is dressed and groomed in the same command:

```text
body hero human heads=6 sex=m wear=tunic main=2f6b4a second=3a2a20 hair=braid:8a4a22
body boss human build=1.2 sex=m wear=trench hair=slick:2a1a10 beard=moustache hat=fedora:2b2b30
autorig hero,hero.* human
moves Idle,Walk
```

| Option | Styles |
| --- | --- |
| `wear` | `trench suit robe armor casual dress tunic overalls uniform tactical apron space`, colors `main second trim`. `uniform` takes `front=frogs\|single\|double`, `apron` takes `vest=1` |
| `hair` | `buzz short slick curly bob long ponytail bun braid spiky` |
| `beard` | `stubble short full moustache wizard` |
| `hat` | `fedora wizard hood cap helmet crown straw top beanie hard cowboy pirate shako peaked combat chef space`. `shako` takes `plume=0`, `space` takes `visor=up` |

`hair`, `beard` and `hat` take a color as `STYLE:RRGGBB`. A beard and the brows follow the color of the hair. Everyday words work too, such as `wear=hoodie`, `wear=knight`, `wear=police`, `wear=blacksmith` or `wear=astronaut hat=astronaut`. Garments are parts of their own, `hero.coat`, `hero.belt`, `hero.boot`, so any of them can be changed, painted or deleted. Skin that no pose shows is left out. Without `wear=` a person has a fitted shirt and shorts (`suit=` colors them), as a base for clothes from `sheet` and `limb` parts.

`gloves=RRGGBB` puts on thin gloves with seams. `hands=grip` closes both hands round a handle of `handle=` meters radius (.018), ready for [`hold`](#skeleton-and-animation).

An insect, a reptile, a bird, a fish or a small animal needs no `autorig` and no `moves`: `body bug mantis;export bug.glb` holds the clips already, and `swing` or `track` adds to them. `at=` or `rig=off` builds it as a still figure for a scene, without joints.

Send `body` again with the same ID and other options and the new body takes the place of the old one, with its joints. Parts of your own that hung on those joints are named in the reply.

The recipe unfolds into ordinary commands when it is sent. The saved file has only those, and every part of them can be changed.

## Fur, feathers and hair

`fur S NAME` grows a coat of cut-out cards over a finished body. It takes its colors from the surface under it, so markings are painted first with `shader`.

```text
sphere body .4 32 20 @0,0,.45
shader body s=smoothstep(.45,.55,fract(p.y*5+.18*fbm(p*6))) color=mix(#2a1a12,#d9792b,s) rough=.8
fur body coat length=.05
```

`kind=fur|wool|spikes|feathers`. `length=` is metres, `lift=` runs from lying flat to standing up, `flow=` is the way it runs, to the tail by default. Hair is shorter where the body is thin, on legs, ears and muzzle, unless `even=on`. Eyes, lids, nose, claws, hooves, teeth and beak of the body stay free by themselves when their names say so, `clear=PARTS` chooses others and `clear=off` none. Leave `width=`, `vary=` and `tris=` alone at first, wide or uneven locks look like leaves. `side=top`, `height=` and `at=` with `radius=` limit it to a crest or a patch. `tip=` colors the ends. Fur and spikes paint hair on the skin below unless `ground=off`. For a short coat, a horse or a cow, `etch S fur` alone is enough and adds no triangles.

For birds use `fur body,head,wing* plumage kind=feathers length=.06 flow=down clear=eye*,beak tris=8000`. Each vane follows the skin in overlapping staggered rows. The texture adds a shaft, barbs and a pale edge. Paint the bird first. `vary=` controls color and length variation, `width=` the full card width and `lift=` the tip lift. Upright birds default to downward flow. Names containing head or chest get shorter feathers, wing or tail longer ones. Use `even=on` for one base size. Tight budgets increase the size for coverage. Feathers keep the original paint underneath by default.

`hair ID root=..` places locks from one point or along a line: `kind=hair` for manes, tails and beards, `feather` for one feather, `plume` for a bunch, `brush` for a helmet crest. `fall=` is the direction and `length=` the length, one for all or one for each root point. `droop=` lets it hang, `on=BODY` lays it on the skin.

Give the coat, the mane and the tail to `autorig` with the body. Each tuft then follows its root, whole. `help fur` lists ready commands.

## AI-painted textures

```text
viewkit dragon* Views
viewpaint dragon* Painted.png views=6 relief=.4
```

`viewkit S NEW_FOLDER` writes one sheet with all sides of the model, and a prompt for an image generator. Paint over the sheet, save it beside the document and lay it on with `viewpaint`. Sides that no view shows are filled from their surroundings. `view=AZ,EL` lays on a single concept picture instead. `relief=` reads depth from the painting, `even=on` matches the brightness of the views.

## Sculpted detail

`sculptstroke` takes a path of points and `taper=`, so one command draws a brow, a vein or a fold. Work on a fine `sculptlayer`, then `sculptbake object` turns the fine levels into normal and shade maps on the light base mesh. See [sculpt layers](organics.md#sculpt-layers).

## Skeleton and animation

```text
autorig fox* quadruped
moves Walk,Run,Idle speed=1.2
```

`autorig S` finds legs, arms, head, tail and wings of a standing figure, places the joints and binds all parts with weights measured through the body, so that a leg never pulls on its neighbour. A long coat or a skirt over the legs is no obstacle, and it follows them. Under the clothes of `body` it still knows the figure, so any outfit gets exact joints. `auto` picks between `human`, `quadruped` and `bird`. A human in a T or A pose works best. `stiff=` keeps hard parts such as eyes and armor in one piece. `names=r15` uses Roblox joint names. If a joint lands wrong, repeat the command with `joint=Name:x,y,z`.

`moves all` or a list of `Idle`, `Walk`, `Run`, `Attack`, `Hit`, `Jump`, `Cheer`, `Death`, `Fly` adds clips made for the proportions of this body. Feet stay put while they touch the ground, and loops close. A body on thick legs, such as an elephant, walks slower and lifts its feet less. Look at a clip with `"preview":"clip:Walk"`, which puts eight moments into one picture, and check bends with `strain CLIP`.

`hold BODY r|l PARTS` puts a tool, a weapon or a stick into a closed hand and binds it there. Build the thing anywhere, upright. The command finds the opening of the fist, takes the part called `grip`, `handle`, `hilt`, `shaft` or `stick`, or else the thin round piece, points the far end past the thumb and turns blades and axe heads away from the wrist.

```text
body guard human sex=m wear=armor hands=grip handle=.014
cylinder sword.grip .014 .12 @1,0,1;box sword.guard .2 .03 .025 .008 2 @1,0,1.07;box sword.blade .045 .008 .75 .002 1 @1,0,1.45
hold guard r sword.*
autorig guard,guard.* human;moves Idle,Attack
```

`grip=PART` names what the hand closes round, as for a bucket or a pistol, `at=0..1` how far along it, `turn=` spins the thing in the hand and `flip=on` lets it point backward. It works before `autorig` and after it.

`reach r|l|both x,y,z|PART` keeps a hand at a place through the clips `Idle`, `Walk` and `Run`, or the ones of `clip=`. The arm bends to fit and the place moves with the chest, `with=world` leaves it where it is. `point=` is the direction in which the held thing points, `elbow=down|out|up|back` where the elbow goes. A part as the goal takes the hand along with whatever carries that part, so a second hand finds the front of a rifle:

```text
body scout human sex=f wear=casual hands=grip handle=.016
box gun.stock .04 .26 .11 .012 2 @2,.2,1;box gun.fore .045 .3 .05 .012 2 @2,-.28,1.02;box gun.body .042 .34 .08 .008 2 @2,-.05,1.03;cylinder gun.grip .017 .11 @2,.05,.95 ^-20,0,0
hold scout r gun.* grip=gun.grip
autorig scout,scout.* human;moves Idle,Walk
reach r -.12,-.2,1.22 point=0,-.35,1 elbow=out
reach l gun.fore point=0,-1,0
```

Send it after `moves`, and `swing Idle LowerArm_R,Hand_R 8,0,0 cycles=4` on top for a beat, a hammer or a wave.

## Review

`mistakes` lists what is probably wrong, worst first: floating parts, small gaps, surfaces that flicker because they share a plane, parts buried in others, clothes that the body pokes through, nearly symmetric pairs that do not match, uneven spacing, faces turned inside out and textures at different scales. The first look at a build runs it by itself.

`hem S` trims the open edges of cloth in one line: a cape, coat, sleeve, sail, flag, awning or rug. The band folds over the edge, lies on the folds, turns the corners and follows the rig of the cloth. The narrow ones are `braid`, `plain` and a twisted `cord`, the broad ones carry `stars`, `diamonds`, `zigzag`, `waves`, `greek`, `leaves` or `dots` worked in thread between two borders. `tint=` is the color of the thread, `under=` the ground of the pattern, a darker shade of the cloth without it. `edges=bottom|top|sides` picks some of the edges.

```text
hem cape,coat style=stars width=.03 tint=E6B85A
hem sleeve* style=braid edges=bottom
```

`refine S` rounds what should be round. It finds the rings, arches, wires and outlines whose corners show, starts with the worst and leaves real corners, bevels and miters as they are. It adds up to 60% more triangles, `tris=N` sets another limit and `tol=` the distance from the true curve.

`tuck PARTS in=COVERS` draws a body, a shirt or a lining in until none of it shows through the robe, hood or boot over it, and leaves the rest of its shape alone. `gap=` is the distance it keeps, a few millimetres are enough. `cut=on` instead takes away the faces nobody can see from any side, so nothing comes through when the figure moves, and the triangles go where they show.

```text
tuck torso,sleeve in=robe,cape
```

| `preview` | Shows |
| --- | --- |
| `photo` | Front, back and two close-ups of the busiest places, path traced |
| `near:PART,PART` | Path traced close-ups of up to six parts |
| `marks` | The scene with numbered mistakes and a close-up of each |
| `changed` | Before and after, cropped to what the batch touched |
| `ref:PICTURE.png` | Your model beside a reference from the same side, with outline and color differences measured. `ref:PICTURE.png:35,20` fixes the side |
| `clip:Walk` | Eight moments of an animation, the upper row from the side, the lower one from the front. `clip:Idle,Walk,Run:60,10` shows several, with the direction to look from |
| `final` | Front, back, side and three close-ups, path traced, and the open mistakes as text |

A good round is `photo`, a list of the five things that look cheapest, one batch that fixes them all, then `near:` on the parts that carry the picture.

## Ship to an engine

`ship NEW_FOLDER` turns a scene into files that an engine takes in without further work. Send it alone.

```text
ship Crate engine=unity
ship Hero hero* engine=unreal lods=1,.5,.2 clip=@base
ship Village engine=any atlas=2048 pivot=base
```

Leaves, grass and other cutouts keep a material of their own named `NAME_cutout`, to be drawn from both sides with alpha clipping. Trees collide at the trunk and not at the crown.

It joins parts, gives them one shared picture set, makes coarser copies for the distance and convex shapes for physics, names everything the way the engine expects and writes a `README.txt` with the import steps. The scene does not change.

| `engine=` | Files |
| --- | --- |
| `any` | GLB and FBX, `_LOD1` and `_LOD2` files, a `_collision` file, separate PNGs |
| `unity` | One FBX with `_LOD0`, `_LOD1`, .. inside, a `_collision` FBX, PNGs with metalness and smoothness in one picture |
| `unreal` | FBX with `UCX_` shapes, `_LOD1` and `_LOD2` files, one `orm` picture, normals turned for DirectX |
| `godot` | One GLB with `-convcolonly` and `-colonly` nodes. Godot makes its own detail levels |
| `roblox` | One GLB with meshes under 20,000 triangles and pictures of 1,024 pixels. A scene with ground or many copies becomes [a map](#a-map-for-roblox). For native lights and effects use [`studio`](studio.md) |
| `web` | GLB with small pictures and detail levels |

| Option | Meaning |
| --- | --- |
| `S` | Parts to ship, everything by default |
| `name=` | Name of files, mesh and material. The folder name by default |
| `format=glb\|fbx\|both` | Overrides the choice of the engine |
| `atlas=1024` | Size of the shared pictures, or `keep` for the materials as they are. Plain colors become swatches in one tiny picture. Parts with tiling or much larger pictures keep their own |
| `lods=3` | Number of detail levels, or shares such as `1,.5,.2` |
| `collision=auto` | `hull` for several convex shapes that leave doorways open, `box`, `mesh` or `none`. `auto` takes hulls, and a light mesh for ground |
| `hulls=12` | Most convex shapes per mesh |
| `merge=off` | One mesh per part. Joined by default, except heavy copies, which share one mesh |
| `limit=` | Most triangles per mesh |
| `pivot=base` | Moves the origin to the middle of the footprint |
| `clip=` | One clip or `@pack` instead of all |

Rigged parts stay bound at every detail level. Effects such as particles are left out.

`export NEW.fbx` writes a single FBX with embedded pictures, skeleton and clips, `export NEW.glb` the same as GLB. FBX files are binary 7.4 in centimetres.

### A map for Roblox

With `engine=roblox` a scene that has ground or many linked copies is shipped as a place to play in, not as one asset. `map=on` or `map=off` decides it by hand.

```text
ship Town engine=roblox
ship Town engine=roblox spawn=12,-30
```

| File | What it holds |
| --- | --- |
| `Town.glb` | Every house, tree and rock once, and the ground in pieces of about 56 metres with pictures of 2,048 pixels |
| `Town.rbxmx` | A builder with the place of every copy |
| `README.txt` | The three steps below |

1. In Studio choose File, Import 3D and `Town.glb`. Leave Merge Meshes off. The unit does not matter.
2. Right-click Workspace, Insert from File, `Town.rbxmx`.
3. Enter `require(workspace.TownMap)()` in the command bar.

The builder places all copies as Models that can be moved by hand and adds what a game needs:

- Collision from plain blocks inside the walls. Doorways and rooms are open, windows are closed. Rocks collide as their hull, trees at the trunk, grass and bushes not at all.
- A floor of wedges about five centimetres below the ground, in the material that suits its color, so footsteps sound right. The ground that is seen is laid onto it.
- An invisible spawn on the road near the middle, or at `spawn=x,y`, and invisible walls around the ground.
- Roblox water in ponds and seas, to swim in.
- A light in every lamp, and doors that swing open for players who come near.

One undo takes it back. After a new export, repeat the three steps: the old map moves to ServerStorage as `Town_Previous`, the meshes stay there as `Town_Kit`. The place's own lighting is not changed. The builder names other spawns and a leftover baseplate. Turn both off by hand if they are in the way.

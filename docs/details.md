# Surface hardware and controls

Use `detail` once per kind and finish. It finds the mounting face, builds the parts and joins all copies by material. A row of forty steel bolts costs one object.

```text
mat paint 547582 .23 .36
box panel .48 .1 .34 .008 2 @0,0,.17 :paint
detail screws screw corners=panel inset=.021
detail meter gauge at=-.12,-.05,.23 value=.71 unit=PSI
detail input keypad at=.105,-.05,.195
detail trim knob at=-.16,-.05,.105/-.08,-.05,.105 n=3
detail power cable at=-.14,.05,.22/.14,.05,.22 on=panel sag=.07
detail cooling vent at=0,.05,.235 w=.098 on=panel
require
```

## Placement

```text
detail ID KIND at=x,y,z[/x,y,z/..] [w=m] [face=front|back|left|right|top|bottom|x,y,z] [turn=deg] [on=S] [free=1] [seed=1] [lod=low] [OPTIONS] [:main,metal,dark,accent]
detail ID KIND corners=S [face=front] [inset=m] ...
detail ID cable|hose|pipe|rope at=start/end[/via/..] [w=m] [on=S] ...
detail kinds
```

- Give approximate world points in meters. Each lands on the nearest triangle. `on=S` limits the search, useful after adding the first parts. A miss beyond two widths or 50 mm, whichever is larger, reports a suggested point. A wide base can extend down to meet a curved shell. Choose a locally flat mounting area when possible.
- Up follows world Z, or +Y on a horizontal panel. `face=` selects the facing side and sets the outward direction. As in `print`, front is −Y and left is +X. `turn=` spins the whole part about its outward axis. An option named `angle` belongs to the mechanism.
- A slash separates up to 512 positions. Give two points and `n=2..512` for an evenly spaced row including both ends. `corners=S` uses the four corners of the selection bounds in the face plane. The default inset is two widths. `corners=W,H at=x,y,z` places four around that point, W and H meters apart. Set `seed=` to vary fastener turns or `angle=` to fix them.
- For cable and hose, give both endpoints first, then up to 32 free world points in travel order. Use `at=-.2,0,0/.2,0,0/0,-.18,.05` to pass through a guide. Only the ends snap. Sag is the additional drop in meters. It defaults to 18% of the distance between fitting tips for cable and 14% for hose. Separate the mounts by at least 2.1 widths, or six widths for two 90° elbows. Supply guides around intervening objects. The line follows its end normals and has no general obstacle routing.
- `w` scales all dimensions together. Sizes below are in millimeters for reference. Enter meters, for example `w=.035`. Set `h` for an independent height where listed. `lod=low` simplifies profiles and omits secondary hardware. Flags take 0 or 1. `detail kinds` and `help detail` return the same compact list.

### Machinery and runs

Use `free=1` with `at=` for exact coordinates, even in an empty scene. The default orientation is front. Omit `on=` and `corners=` in this mode. With no mount, main uses the default material unless you supply one. For a stand-alone engine, stack or mast, use `face=top` to stand it upright. Axles, propellers and barrels point along the face normal.

Piston, spring, strut, pipe, chain, rope, ladder and railing take two endpoints. Each snaps independently within a quarter width, up to 50 mm. Otherwise it stays in place. Use `on=S` to require a match or `free=1` to skip both searches. A piston spans pin centers, a spring or strut spans seat faces, and a ladder spans the midpoints between its rails. Use `face=` to aim the pins, strut web or ladder front. Railing points are the first and last post feet. The posts stay vertical. Spacing is approximate so each flight divides evenly.

For pipe and rope give both ends first, followed by guides in travel order. Pipe trims each corner to a tangent arc. The copper-like finish uses the accent slot. Leave 2.6 widths of straight pipe for the optional handwheel. Rope and chain hang toward −Z. Sag defaults to 13% of horizontal span. Explicit sag is split among spans and tapers to zero on vertical runs. Loops extend beyond the rope ends. Chain and track allow up to 512 links or shoes. Longer runs cost more triangles, especially chains and tracks.

Wheel and track use exact axle centers by default. `w` is the tire diameter on a wheel and the shoe width on a track. Give the track two to 34 coplanar centers in any order and the common wheel radius `r`. Set `face=` perpendicular to the wheel plane. The track wraps the outer centers and leaves interior rollers inside the loop.

```text
detail ram piston at=0,0,.12/.68,0,.41 w=.085
detail feed pipe at=0,.5,0/.82,.5,.5/0,.5,.5 valve=1 free=1
detail bogies wheel style=roller at=0,1,.3/1.4,1,.3 n=3 w=.6 h=.25
detail belt track at=0,1,.3/1.4,1,.3 w=.29 r=.3
```

## Parts

| Kind | Default mm | Options and defaults |
|---|---:|---|
| screw | 12 | `style=cross/slot/hex/dome`, `angle`, `recess=1`, `finish=metal/dark` |
| bolt | 13 | `style=hex/flange/socket`, `angle`, `nut=0`, `finish=metal/main` |
| rivet | 9.5 | `style=blind/solid/flush`, `paint=0` |
| washer-stack | 16 | `split=0`, `nut=0`, `angle`, `finish=metal/dark` |
| knob | 28 | `style=skirted/drum/chickenhead`, `angle=35`, `ribs=16/12/0`, `cap=metal/dark` |
| dial | 44 | `style=bevel/flat`, `angle=0`, `steps=10/12/24`, `arc=270/360`, `labels` |
| button | 30 | `style=flush/projecting/guarded/estop`, `shape=round/square`, `lit=0`, `pressed=0` |
| keypad | 72 × 86 | `h`, `rows=4` (2–6), `cols=3` (2–5), `lit=0`, `style=bezel/flush`, `labels` |
| switch | 12 | `state=up/mid/down`, `style=bat/flat/paddle`, `guard=0`, `boot=0` |
| lever | 32 × 140 | `h`, `angle=22` (−35 to 35), `style=ball/tbar/paddle`, `gate=slot/boot/bare` |
| handle | 120 | `style=round/flat/recessed`, `grip=1`, `flange=0`, `d` for projection |
| t-handle | 120 × 96 | `h`, `open=0`, `turn=0`, `lock=1`, `style=dish/surface` |
| latch | 28 × 110 | `h`, `open=0`, `style=wire/blade/rubber`, `padlock=0` |
| hinge | 60 × 75 | `h`, `knuckles=5/3/7`, `angle=0` (0–180), `style=butt/strap/weld` |
| lock | 22 | `style=pin/tubular/quarterturn`, `turn=0`, `escutcheon=0`, `finish=metal/dark` |
| vent | 150 × 150 | `h`, `slats=6` (3–12), `angle=42` (25–55), `dir=down/up`, `frame=flange/flush` |
| grille | 160 × 80 | `h`, `style=slots/holes/mesh`, `count=7` (3–20), `shape=rect/round`, `frame=bezel/flush` |
| fan | 120 | `blades=7/5/9`, `guard=wire/stamped/none`, `spin=0`, `shape=square/round` |
| gauge | 68 | `value=.62` (0–1), `unit=BAR/PSI/TEMP`, `mount=panel/bottom`, `lit=0`, `labels` |
| lamp | 146 | `lit=0`, `style=round/rect/beacon`, `hood=0`, `guard=0` |
| port | 20 | `pins=4/3/7`, `flange=square/round`, `cap=0`, `style=gx16/bnc/usb` |
| cable | 12 | `sag`, `boots=both/start/none/eye`, `style=smooth/ribbed/coiled`, `color=dark/accent` |
| hose | 20 | `sag`, `elbow=0/45/90`, `armor=0`, `style=rubber/braided` |
| clamp | 20 | `style=saddle/pclip/twin`, `liner=1`, `bolts=hex/screw`, `standoff=0` (up to half a width) |
| buckle | 33 | `style=siderelease/roller/cam`, `strap=1`, `open=0`, `finish=dark/metal` |
| foot | 50 × 44 | `h` (0.5–1.8 widths), `tilt=0`, `style=pad/bumper/boltdown`, `pad=dark/metal` |
| caster | 75 | `swivel=0`, `brake=0`, `style=swivel/fixed/twin`, `mount=plate/stem` |
| plug | 32 | `style=nema/eu/uk/iec`, `plugged=1`, `angle=straight/90`, `color=dark/accent` |
| panel | 400 × 288 | `h`, `style=raised/inset/armor`, `insert=none/louver/label` |
| hatch | 600 × 726 | `shape=rect/round`, `h` for rect, `handle=wheel/recessed`, `window=0`, `lit=0` |
| piston | 80 | pin centers at least 3.5 widths apart |
| spring | 90 | `coils=6` (3–12), `shock=0`, `cage=0` for three guide rods and collars |
| shoe | 180 | Plate center, `profile=square/round`, `face` points along the post |
| eyebolt | 60 | Washer center, `face` sets the shank direction |
| strut | 100 | `profile=round/square/I`, `holes` for square and I (on for I) |
| pipe | 60 | `style=steel/copper-like`, `valve=0` |
| chain | 32 | `sag`, at least 2.5 widths between ends |
| rope | 20 | `sag`, `style=rope/wire`, `loops=0`, `eyes=0` |
| ladder | 450 | `spacing` (0.62 widths) |
| railing | 50 | `h` (21 widths), `spacing` (23 widths) |
| wheel | 650 | `h` tire width, `style=car/truck/tractor/cart/scooter/wagon/roller` |
| track | 350 | `r` (0.92 widths) |
| gear | 180 | `teeth=18` (8–40) |
| exhaust | 120 × 516 | `h`, `style=slant/flap` |
| propeller | 600 | `blades=3/4/5`, `style=ship/air` |
| engine | 700 | `style=v/inline` |
| thruster | 450 | `lit=1` |
| antenna | 100 | `style=whip/dish/array` |
| cannon | 180 × 1008 | `h` |
| grab | 80 | `style=ring/eye/hook` |
| window | 1000 | `h`, `style=cottage/shop/arched/gothic/round`, `lit=0`, `shutters=0` |
| door | 1100 × 2200 | `h`, `style=plank/panel/arched/shop`, `window=0` (1 for shop), `lit=0` |
| shingles | 3000 × 2160 | `h`, `style=wood/slate/clay/thatch`, `rows=7` (2–20), `cols=12` (3–24), `ridge=0`, `edge=0` |
| stones | 900 | `h`, `style=quoin/arch/patch` |
| beam | 160 | two ends |
| chimney | 700 × 1610 | `h`, `style=brick/stone`, `pots=2` (1–3) |
| awning | 2400 | `d` for projection (1116) |
| sign | 850 | `style=board/shield/round` |
| lantern | 270 | `style=wall/hanging/standing`, `lit=0` |
| flowerbox | 900 | wall mount |
| column | 650 × 3510 | `h`, `style=doric/ionic/broken` (broken defaults to 2.45 widths high) |
| finial | 200 | `style=spire/ball/cross/crocket` |
| fence | 120 × 1020 | two ends, `h`, `style=picket/rail/iron` |
| stairs | 1200 | two landings, `style=stone/wood`, `steps` (2–48, automatic near 175 mm rise) |
| ornament | 240 | `style=rosette/scroll/crest/lionhead/border` (two ends for border) |
| barrel | 600 | top. Riveted hoops and a bung |
| crate | 650 | top. Braced faces with iron corner straps |
| sack | 420 | top. Gathered neck and knotted drawstring |
| basket | 400 | top |
| pot | 300 | top |
| jar | 180 | top |
| bottle | 92 | top |
| candle | 70 | top, `lit=1`. Melted rim and wax pool |
| fire | 750 | `style=hearth/campfire/torch/brazier/candle`, `n` (1–12), `logs` (0–6) |
| logs | 800 | `rows=2` (1–4) |
| bread | 390 | `style=braid/loaf/baguette/croissant/bun/pretzel`, `seeds` (on for braid, bun and pretzel) |
| crag | 4000 | `h`, `d`, `facets` (8–48), `snow=0` (0–1) |
| peak | 8000 | Same as crag, with a sharper summit |
| cliff | 4000 | Same as crag, with matching ends along X |
| icicles | 1200 | Edge midpoint, `h`, `count=15` (2–36) |
| waterfall | 2000 | Lip midpoint, `style=water/frozen`, `h` drop, `d` downstream distance |
| books | 290 | top, `style=stack/row`. Spines face −Y |
| produce | 420 | top, `style=bread/apples/vegetables` |
| bucket | 330 | top. Swing handle with a turned grip |
| cushion | 460 | top. Button tuft and piped edge |
| scroll | 350 | top |
| skull | 155 | top |
| bone | 300 | top |
| moss | 460 | `h` across the mat, defaults to 0.65 widths |
| porthole | 420 | `lit=0` |
| dome | 950 | `h` projection, defaults to 0.51 widths |
| lens | 72 | `h` projection |
| mirror | 300 | `h` projection |
| clutter | 1200 | `theme=garage/kitchen/study/lab/shop/tavern/kids/camp/office/medieval`, `way=shelf/hang/strew`, `fill=0.82` (0–1), `h` for hang, `d` for strew |
| drawer | 660 | top. `theme=study`, `h`, `d` |
| box | 480 | top. `theme=study`, `h`, `d` |
| shelf | 1100 | top. `theme=study`, `h`, `d` |
| cabinet | 980 | top. `theme=study`, `h`, `d` |
| carving | 300 | `style=acanthus/scroll/rosette/sunburst/lyre/knot/glyph/dentil/egg`, `h`, `pediment=0` |
| tassel | 40 | Top knot, `style=tassel/fringe`, `h` drop, `cap=0`. Give two ends for fringe |
| cresting | 300 | Rail ends, `style=fleur/spear/scroll/ring`. Width sets the target bay spacing |
| fleur | 110 | Foot of one fleur-de-lis |
| bracket | 280 | Inside corner, `style=scroll/plain/gothic`. Arms extend right and down |
| laces | 50 | Two ends along the tongue, from first eyelet pair to bow. Width spans the eyelets |
| tool | 320 | Center, width sets length. `style=tongs/hammer/chisel/file/pliers/wrench/shears/saw/brush/scissors` |
| spool | 40 | Base center. Turned wood with wound thread |
| bolt-of-cloth | 140 | Base center. Upright fabric roll with an exposed selvage |
| padding | 500 | Center of the upholstery, facing the viewer. `style=tufted/channels/quilted/plain`, `h`, `d` how far it bulges, `tufts` buttons or channels across, `piping=0`. Seats, sofas, diner booths, padded doors |
| sewing | 440 | Base center. Treadle machine head with handwheel and spool |
| strap | 46 | `style=strap/belt/cable`, `buckle=1`, `stitch=1` for leather |

## Hearth, cliffs and rigging

Stand a fire, woodpile or loaf on the contact point. For a single fire, `n` counts outer tongues. Two points and `n` still make a row. The flame and coals share an emissive gradient in accent. A lit candle uses the same gradient. A custom accent replaces it. Vary `seed` to change the curls, split ends and growth rings. The bread crust uses main and the seeds use accent.

Crags, cliffs and peaks stand at their base center. Give width `w`, depth `d` and height `h` in meters. Use `free=1` and space cliffs one width apart along X to make a wall. Vary `seed` for neighboring sections. With `:rock,snow` the first material makes the stones in three shades and the second one the snow. Snow collects on upward faces in accent. Place icicles and waterfalls at the **top**, spanning X and falling toward −Z. The foot spreads toward −Y. Use `turn` to change heading. Leave room above the lip for the roll of water and beyond the foot for spray. A frozen fall hangs in steps, with icicles under the shelves. Choose `season=winter` on nearby pines for snow on the boughs.

Fit a shoe two post widths across. For a wire between panels, use `rope style=wire eyes=1` or `cable boots=eye` to add a pair of eyebolts and ferrules automatically. Allow clearance for the eyes, which project about four line widths.

```text
detail ridge peak at=-2,1,0 w=4 d=3 h=5 snow=.62 seed=7 free=1
detail wall cliff at=1,1,0 w=4 d=2 h=3 snow=.8 free=1
detail ice waterfall style=frozen at=1,.5,3 w=1.3 h=3 d=1.2 free=1
detail fringe icicles at=1,.45,2.8 w=2.8 count=23 h=.5 free=1
require
```

## Creatures and gear

For a surface attachment, give a point on the skin and use `on=S` to keep later pieces on the same body. For exact placement use `free=1`. Upright pieces default to `face=top`. All others face the viewer in free mode. Override the direction with `face=` and spin around it with `turn=`. Each piece has its own colors. The four override slots are main, metal, dark and accent.

| Kind | Default mm | Origin and options |
|---|---:|---|
| eye | 25 | Globe center. `style=round/cat/goat/toon/robot/animal`, `lids=0` (1 closes), `look=0,0`, `mirror`. Main colors the lids, metal the whites, dark the pupil and accent the iris. |
| horn | 76 | Root ring, growing outward. `style=curved/ram/antler/unicorn/bull`, `mirror`. |
| claw | 16 | Root of one curved talon. |
| claws | 82 | Center of the fan at the roots. `count=3` (3–5). |
| hoof | 116 | Upright, sole below the fetlock. |
| paw | 92 | Upright, sole under the central pad. |
| foot | 100 | Upright, sole below the ankle. Choose `style=bare/bird` explicitly. Omitting the style keeps the 50 mm machine foot. |
| tooth | 11 | Root, pointing outward. |
| fangs | 68 | Midpoint between the roots. `upper=1` points down. |
| teeth | 72 | Front of the gum arc. `upper=1`, `count=8` (6–12). |
| beak | 64 | Jaw hinge. `style=hook/duck/songbird`, `open=0` (0–75 degrees). |
| nose | 44 | Center against the muzzle. `style=dog/cat/human`. |
| ear | 48 | Base of the inner cup. `style=pointed/round/human/long`, `mirror`. |
| hand | 100 | Wrist, or shaft center for grip. `style=human/cartoon/robot/claw`, `pose=open/fist/grip/point`, `side=left/right`. |
| fin | 240 | Base, growing outward. `style=dorsal/fluke`. |
| wing | 780 | Shoulder, extending to local +X. `style=feather/bat`, `folded=0` (0–1), `mirror`. |
| helmet | 245 | Upright, center of the brow rim. `style=knight/viking/roman/space`. |
| crown | 220 | Upright, center of the lower rim. |
| hat | 430 | Upright, brim center. `style=wizard/straw/top/cowboy/cap`. |
| boot | 120 | Upright, sole below the ankle. `style=leather/armor/sneaker`. |
| gauntlet | 100 | Wrist or shaft center, same poses and sides as hand. |
| belt | 388 | Upright, waist center. Prong buckle faces −Y. `pouch=0`. |
| pouch | 146 | Center of the back panel. Belt loops, piped flap and buckle. |
| backpack | 380 | Center of the panel against the wearer. Use `face=back` on a forward-facing character. |
| sword | 200 | Upright, grip center. `style=long/short/katana/sabre`. |
| axe | 200 | Upright, grip center. Edge toward local +X. |
| hammer | 200 | Upright, grip center. Striking faces along local X. |
| spear | 200 | Upright, grip center between butt and point. |
| staff | 200 | Upright, grip center. `style=gem/gnarled`. |
| bow | 200 | Upright, grip center. String toward local +X. |
| shield | 590 | Rear grip center. `style=round/kite/heater`. |
| quiver | 150 | Upright, bottom center. |
| potion | 87 | Upright, bottle base. |
| scarf | 246 | Upright, center of the lower wrap. |
| pauldron | 235 | Upright, shoulder below the dome. |
| gem | 28 | Setting center. `style=round/emerald/heart/crystal`. |
| key | 33 | Bow center with teeth below. |
| coin | 32 | Center of the reverse face. |

**Animal eyes.** Place the center of the opening on the skin with `on=head`. Omit `face` to follow the local normal. The folds use the host material unless you override main. Choose `pupil=round/slit/bar`. Metal colors the wet inner corner.

**Pairs.** Start on the positive X side for outward ears, horns or wings. With two positions reflected across X = 0, those parts and eyes automatically mirror the second copy, including gaze and lid shape. Supply `mirror=0` for parallel gaze or `mirror=1` to flip a single piece or every second copy in any row. Each look component ranges from −1 to 1, positive right and up.

**Grips.** Give a hand in grip pose and a weapon the same point. The upright shaft passes through the fist along world Z. For sword, axe, hammer, spear, staff and bow, set the weapon width to twice the hand width. The grip clears a cylinder 0.3 hand widths in diameter. For shield use 5.9 times the hand width. The default sizes match.

```text
mat jade 459273
sphere face .27 @0,0,1.6 :jade
detail gaze eye at=.105,-.25,1.61/-.105,-.25,1.61 n=2 on=face face=front w=.09 lids=.32 look=-.25,.1 :jade
detail antlers horn style=antler at=.13,0,1.84/-.13,0,1.84 on=face w=.052
detail fist hand pose=grip side=right at=.42,-.19,1 free=1
detail blade sword at=.42,-.19,1 free=1
require
```

## Sewing and ironwork

A tassel hangs below its top knot. For a fringe or iron rail give the two ends along the edge. For a railing on a level surface use `face=top`. The single fleur and the bracket face out from a wall. Use `turn` to swing a bracket around its corner.

Give laces the bottom and top center of the opening. Metal colors the eyelets and accent colors the cord. On tassels main, dark and accent color the threads and metal colors the collar and cap. Rows of spools and fabric bolts alternate main, accent and dark with metal for the wood or cardboard. Use the same color in all three textile slots for a matching set.

```text
detail hem tassel style=fringe at=-.2,0,1/.2,0,1 w=.045 h=.08 free
detail trim cresting at=-.45,0,1.2/.45,0,1.2 w=.3 free
detail tie laces at=0,0,.2/0,0,.36 w=.055 free
detail cotton spool at=-.18,0,0/.18,0,0 n=6 free
require
```

## Stocking a scene

Give clutter two shelf ends, or one center and a width. Order the ends from left to right as seen by the customer. On a wall, `way=hang` fills a rectangle of width `w` and height `h`. On a table, `way=strew` uses `w` and depth `d`. A sparse set starts with one item at zero fill. At full density allow 12,000 triangles, or 4,000 with `lod=low`. Change `seed` to vary gaps, scale and lean. The open drawer, box, shelf and cabinet include stock in the same themes. Their mount is the bottom center.

```text
box counter 2 .65 .8 @0,0,.4
detail wares clutter theme=shop at=-.88,0,.8/.88,0,.8 on=counter fill=1 seed=4
detail trim carving style=egg at=-.96,-.325,.66/.96,-.325,.66 w=.19 h=.12 on=counter
detail belt strap at=-.42,-.325,.09/-.19,-.325,.31/.32,-.325,.58 on=counter w=.046
require
```

Center one carving on a panel, use two ends for a repeating band with `w` as the target repeat size, or use `pediment=1` for paired scrolls and a finial. For one material throughout give the same name in all four slots. For a strap give points **in travel order** on the host, including waypoints around bends. Place other garments first. The strap samples outward across its width to cross them. The cable style uses ferrules in place of a buckle.

Moss follows the selected surface. Include adjoining stones in `on=` to grow over a joint. A patch near an edge curls down over the lip. Domes, mirrors and lenses face outward from their mount. Windows, portholes, shop doors, glazed hatches and lamps start dark. Add `lit=1` for a light behind the pane.

## Buildings and props

```text
mat oak A86338
box wall 6 .15 4 @0,.075,2
detail sash window style=arched at=-1.5,0,2 shutters=1 lit=1 on=wall :oak
detail entry door style=plank window=1 at=1,0,1.14 on=wall :oak
detail brace beam at=-2.9,0,.2/-2.5,0,3.8 on=wall :oak
detail inn sign at=2,0,3.3 on=wall :oak
print inn.main from=left at=2,-.614,2.847 size=.55,.24 <svg viewBox='0 0 110 48'><path d='M15 35L40 9L54 24L70 6L98 35Z' fill='#ffdd99'/></svg>
box floor 6 4 .1 @0,-2,-.05
detail cask barrel at=-1,-1,0 on=floor seed=35
detail jars jar at=0,-2,0/1,-2,0 n=4 on=floor
require
```

**Walls.** Center windows and doors on the opening. They cover a wall without cutting it. The sill or step projects beyond the frame. Window height defaults to 1.32 widths, 0.78 for shop, 1.95 for gothic and 1 for round. Center a stone arch on the spring line at the base of the arch. Place a quoin on the vertical corner with its long face extending to local +X and the return behind the wall. Use `face=` to select that wall.

**Roof.** Snap the middle of a shingle patch to a planar slope or specify its outward normal with `face=x,y,z`. Height runs uphill and the ridge follows the upper edge. Staggered courses overlap on a dark deck with closed edges. At the eaves the tiles project slightly past the rectangle. Low detail defaults to five rows and nine columns. With `ridge=1`, hollow caps overlap along the crest. Very dense layouts combine tiles into continuous courses to keep the patch below 3000 triangles.

**Wall fittings.** Put the awning at the rear rail, the flowerbox at its back and the sign at the bracket. A sign hangs perpendicular to the wall. On a front wall, print on `ID.main` from left or right, 0.722 widths out and 0.533 down from the bracket (0.608 down for shield or round). Keep artwork inside a centered 0.64 × 0.28 width area.

**Upright parts.** Chimneys, columns, finials, standing lanterns and all the props from barrel through bone default to `face=top`. A hanging lantern defaults to `face=bottom`. The point marks the contact surface. Use `turn=` for heading. On a slope override the facing direction to align the part with the local normal.

**Spans.** Give exactly two points with `at=start/end`. A beam or border follows the first mounting face between the two snaps. Fence ends mark the centers of the end posts at ground level. Here `w` sizes the posts. Stairs take the bottom and top landing edges in either order with `w` across the treads. Fences and stairs snap to top faces and stay upright. Both landings must exist and have different heights.

**Color and variation.** Frames, stonework, beams and reliefs take their main finish from the mount. Props, roof tiles, cloth, foliage and lamps have their own shared colors. Override finishes in the usual slot order. The metal slot can be a second wood, stone or cloth color. Lit glass uses an emissive backing. Lowpoly and cartoon use flat colors. A seed controls widths, chips, tilt or other details within a prototype. Rows repeat that prototype. Use separate calls with different seeds for distinct neighbors.

## Grain, near misses and heights

Kit parts start in flat colors, so a scene stays light and opens quickly. `coat * keep` gives them the grain of what they are made of (wood, stone, brick, slate or cloth) together with the wear and dirt of the whole model. Every board, tile and stone is cut from another place of the grain and has its own shade. Lowpoly and cartoon keep the flat colors.

A position that misses the surface by up to 30% of the size of the model moves to the nearest point, and the reply names the distance. A height the kind cannot have becomes the nearest one it can. Farther misses are errors that name the nearest point. Barrels, columns, beams and other things that stand by themselves need no surface close by.

## Legends and finishes

A keypad reads 1–9, CLR, 0, ENT. A fourth column adds A–D. Use `rows=2 cols=2 labels=UP,DN,GO,OFF` for a small control pad. Supply one short label per key in reading order. For a gauge supply 11 labels. A dial takes one per step plus the final value on a 270° arc. The SVG artwork is printed once before placement, so all copies share its resolution.

The command creates only the needed objects from `ID.main`, `ID.metal`, `ID.dark`, `ID.accent` and `ID.glass`. Move the set with `move ID.* 0 0 .01`. Paint, copy, link or mirror individual objects normally. The first mount supplies the main material or its average color for a picture. Other slots share bright steel, rubber, amber and clear glass. Give existing material names in order and leave gaps to keep defaults, for example `:enamel,,,red`. Lit parts and printed surfaces get their own finishes. Repainting a printed object replaces its legends too.

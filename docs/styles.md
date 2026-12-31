# Route a build by art style

Name the look before the first shape. JoltCAD answers with the working order, triangle budgets and finishing commands that suit it, then holds the build to them.

```json
{"code":"start style realistic;box crate .6 .4 .4 .01 3 @0,0,.2;dress crate planks;stylecheck","preview":"photo:auto:quality=draft"}
```

`style NAME` is one command in an ordinary batch. The reply carries the recipe, so no separate help call is needed. The choice is stored with the document and shown by `workspace`. Change it at any time with another `style`, or remove it with `style off`. Existing parts keep their materials until they are dressed again.

| Style | Everyday words it also accepts | Prop / character / scene triangles | What changes |
| --- | --- | --- | --- |
| `realistic` | photoreal, lifelike, cinematic, archviz | 60,000 / 80,000 / 1,500,000 | Rounded edges, full color, roughness, metal and normal maps, filmic picture |
| `semi` | stylized, hand painted, Fortnite, Overwatch | 15,000 / 25,000 / 500,000 | Pushed proportions, broader and richer paint, softer relief |
| `cartoon` | toon, anime, Pixar, chibi, cute | 8,000 / 15,000 / 250,000 | Few soft masses, fat bevels, at most 8 flat colors |
| `lowpoly` | flat shaded, faceted, papercraft | 800 / 1,500 / 60,000 | Hard facets, one flat color for each part, painted stone, wood and labels where age or print matters |
| `voxel` | Minecraft, blocky, LEGO, studs | 3,000 / 3,000 / 250,000 | Boxes on one grid, no bevels or free rotation |
| `pixel` | pixelated, 8bit, 16bit, HD-2D | 1,200 / 1,500 / 80,000 | 16 texels for each metre, 16 color ramps, outlined low resolution picture |
| `psx` | PS1, PlayStation, N64, retro 3D, 90s | 300 / 700 / 6,000 | 48 texels for each metre, dithered tiles, 320 × 240 picture in 15 bit color |

Case, spaces and dashes do not matter. "PS1-style" and "low poly" both work. If the user names no look, pick the one their words suggest and say which you picked. `help psx` prints a recipe without opening a document.

## Finished surfaces in one command

```text
dress table oak
dress wall* brick wear=.6
dress hull paint tint=2F6B8A scale=.5
dress floor cobble texels=32
```

`dress S RECIPE` writes the material and the texture coordinates together. One recipe drives color, roughness, metalness and relief from a single height field, so mortar is recessed, rougher and paler in the same place. Texture size follows real metres on every part. Wood grain follows the longer side, and bricks, tiles and roof courses stay level on a turned or sloping part.

Some looks come from light alone and need no picture or texture coordinates: `dress S glass`, and frosted, liquid, water, ice, gem, lens, velvet, satin, wax, porcelain, lacquer, car-paint, chrome, silver, gold, brass and foil. They take `tint=RRGGBB`, `rough=` and `name=`.

`dress S feather` and `dress S foliage` lay a quill with barbs or a leaf with veins along the longest side of each part, from `tint=` to `tip=`. Made for `leaf` parts: brows, face discs, crests, wing tips and plants. All parts of one command share one picture.

Recipes are planks, oak, bark, brick, blocks, cobble, concrete, plaster, tiles, roof, marble, granite, rock, steel, iron, rust, paint, copper, leather, fabric, rubber, plastic, asphalt, dirt, sand, grass, snow and scales. `dress recipes` lists each with its tile width and default color.

| Option | Meaning |
| --- | --- |
| `tint=RRGGBB` | Base color. Variation, dirt and wear follow it |
| `scale=1` | Feature size, .01 to 100 |
| `wear=.35` | Chips, stains, scratches and rust from 0 to 1. Defaults to .15 outside `realistic` |
| `relief=1` | Normal map strength. 0 leaves it out |
| `texels=N` | Texels for each metre with a small palette, in any style |
| `size=1024` | Map resolution, 16 to 2048. Realistic work steps down to 512 and 256 as the texture budget fills |
| `grain=auto` | `u` or `v` turns the texture by hand |
| `seed=1` | Another variation of the same recipe |
| `name=ID` | Names the material for later `mat`, `finish` or `wear` commands |

Equal settings share one material and one set of maps. Finish the shape first, because a later bevel or boolean rebuilds the coordinates. For painted artwork, decals or atlases use [UV painting](paintcraft.md) and [physical texture work](texturing.md) instead.

## Find what breaks the look

`stylecheck [S]` measures the parts and returns the misses that matter, largest first, with names and a command for each. When a fifth of the surface is dark brown or dark blue enough to swallow its grain and ornament, it names those parts and lighter tones for them. It also names the largest bare face on each side with its width and a place for the first part. Parts from `detail` count as finished.

```json
{"fix":["flat untextured surface: table leg1 leg2. dress S recipe","razor-sharp edges: crate. bevel ID radius 3, or rebuild the box with a radius"],"match":47.0,"next":"apply the first fixes, then stylecheck","style":"realistic"}
```

`match` falls as misses cover more of the visible area. It measures technique, not taste, so finish by looking at a [photo](photo.md). Run it before the final check, apply the first fixes, then run it again.

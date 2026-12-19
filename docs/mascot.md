# Original mascot characters

**Design for recognition in motion.** Pick a single feature that still reads across a room. Compare both silhouettes in the model preview, check hand reach from the player's angle and preserve the pivot locations when testing another look. Give a variant a different contour or gaze before adding fine detail.

## Try two looks on one rig

Use `help mascot` for the short recipe. The first call makes Moss, a wind-up plush who hands out tickets at Mossbell Station. The tilted cap, leaf tufts and brass bell make the silhouette recognizable even after the trial changes the face, fingers and outline. Both looks use the same joints and animations.

```json
{"code":"start mascot Moss head=1.1 color=278E87;play Moss.idle","preview":"model"}
{"code":"trial mascot Moss restyle look=eerie tuft=1.4;play Moss.reach;require","preview":[5,10,0,1]}
```

At one second the left hand offers the ticket toward the camera. Check the print with `"preview":[5,10,1]` and `play Moss.reach`. Use `accept TOKEN` to save a trial you like. To keep both versions, export `export bright.glb @Moss` before the trial and `export eerie.glb @Moss` after accepting. Each export contains the scene with both selected clips. The costume change itself is a modeling edit.

## Options

`mascot ID [look=bright|eerie] [color=RRGGBB] [head=1] [tuft=1] [reach=1] [scale=1] [at=x,y,z]` takes a fresh prefix up to 32 characters. Use each option at most once.

| Option | Behavior |
|---|---|
| `look=bright` | Cream face, layered teal eyes and rounded tufts. `look=eerie` gives Moss a dark mask, a sewn-shut eye, a toothy grin, narrower tufts and longer fingers. |
| `head=1`, `tuft=1` | Head scale 0.8–1.35 around the neck. Tuft length 0.35–1.65 relative to head size. |
| `color=278E87` | Six hex digits for the bright coat of fur and the gloves on the eerie costume. |
| `reach=1` | Vertical arm length 0.75–1.3. This moves the elbow and wrist pivots. |
| `scale=1`, `at=0,0,0` | Uniform scale 0.1–10, then place the point between the soles at the given coordinates in meters. Default height is about 2.1 m. The front faces −Y. |

`mascot ID restyle` takes one or more of `look`, `head` and `tuft`. Omitted values persist. Restyle before individual mesh, paint, socket, transform or UV edits. Changed, missing or unbound generated pieces reject the swap. Additional custom objects, material definitions, joint keys and playback survive it.

## Customize the uniform

The base model has 19,212 triangles and six embedded image maps. The hood and face share `mossPile` with different tints. The scarf uses `mossKnit`, the patterned cap and waistcoat use `mossCarpet`, the hardware uses `mossBrass` and the shoes use `mossShoe`. Both sides of `Moss.HandL.pass` carry the full `mossTicket` print. These textures travel inside the GLB without sibling files.

Try `mat Moss.scarf 79BBEF 0 .79 mossKnit` to keep the weave in a new color. Swap in your own opaque 16∶9 PNG with `mat Moss.paper FFFFFF 0 .68 pass.png`. Keep it beside the project for replay. Leave a clear left margin for the thumb.

## Animate and customize

- The first mascot requires an empty rig and creates `Root`. Additional IDs can share that root, for example `mascot Reed at=2,0,0 look=eerie`. Each actor has its own twelve-joint branch, two clips and a pack. Global root keys affect the whole cast.
- `Moss.idle` loops every 2.8 seconds. `Moss.reach` holds the feet still for a two-second anticipation, reach and recovery. `@Moss` selects both. Use `rig Moss.Head`, `keys Moss.reach Moss.ArmL` or `list Moss.Head.` to find edit targets.
- Parts have rigid joint bindings. Add a scarf pin or feather with a fresh name and `bind` it to the body or head. For a distinctly different species, replace the head and ear geometry, keeping a common shoulder and neck layout for shared motion. Check gaps and collisions from several viewpoints before export.

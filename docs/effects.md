# Lighting, signs and effects

Open `./joltcad view examples/prism/Station.forge`. The painted cable cars move across a wall, a crystal floats above the pedestal and flames rise from the hearth alongside smoke and sparks. Press **1** for plain geometry, **2** for Studio lighting, **3** for Classic or **0** to resume the saved mode.

To inspect the same project through MCP, open a copy of `Station.forge` with `Alpenglow.png` and `Crystal.png` beside it. Send `{"code":"effects;assets","preview":[25,20,0.1]}` and then `{"code":"effects departures","preview":[25,20,1.4]}`. The second reply includes the exact command to edit the display.

## Add an image from an AI tool

1. Ask the image tool for a PNG with the same aspect ratio as the wall face. Use transparency around a cutout. For motion, request a grid of equally sized frames with the same subject, camera and scale. Keep text inside each cell with no outer border or gutters.
2. Save the result beside the `.forge` document. A new filename such as `route_v2.png` keeps older revisions replayable. Send only the basename through MCP.
3. Place the artwork with one batch. For example, a 4 × 4 sheet named `route.png` with a 2:1 aspect ratio can fill a 4 × 2 meter sign.

```json
{"code":"box wall 4 .15 2 @0,0,1;lighting studio 16;panel route wall front route.png 1 4 4 8;require","preview":[0,0,0.5]}
```

This loops 16 frames over two seconds. For a still use `panel route wall front route.png`. Repeat an effect's ID to replace all its settings. Changes participate in the same atomic batch, revision and undo history as geometry.

## Commands

Positions use world meters with Z up. All colors are sRGB `RRGGBB`, optionally prefixed with `#`. Supply trailing options in order. Effect IDs use the regular object spelling rules in their own namespace. An effect may share its name with a mesh.

| Syntax | Meaning |
|---|---|
| `lighting studio [clock [brightness [ambient]]]` | Save the Studio approximation. Supply the hour from 0 to 24, brightness from 0 to 10 and ambient color. Each call resets omitted values to 14, 2 and `646978`. |
| `lighting solid` or `lighting classic` | Save a mode without changing the previous Studio settings. Solid hides effects for geometry inspection. Classic keeps the original backdrop. |
| `panel id target face file.png [opacity [cols rows fps]]` | Cover one local bounding face of an existing unbound object. The image stretches to fit. Opacity defaults to 1 and ranges from 0 to 1. |
| `hologram id file.png x y z width height [color [cols rows fps]]` | Float a camera-facing image around the given center with a moving scan line. Both dimensions must be 0.001–573.44 m. White `FFFFFF` keeps the source tint. |
| `particles id kind x y z [rate [life [speed [size [color [sprite.png]]]]]]` | Emit upward from one point. Choose `fire`, `smoke` or `sparks`. Override defaults in order. A custom sprite uses the entire PNG. |
| `light id x y z color range [brightness]` | Add a point light. Range is 0.01–16.8 m. Brightness is 0–10, default 1. A particle emitter alone does not illuminate nearby meshes. |
| `asset file.png image_id` | Associate the basename with a decimal Roblox image ID from 1 to 9,007,199,254,740,991. This records a mapping locally. Use `asset file.png -` to remove an existing mapping. |
| `unfx id` or `unfx *` | Remove one named effect or all effects. Retain meshes, image mappings and lighting settings. |
| `effects` | Report saved mode, clock, brightness, ambient color, counts and sorted effect IDs. |
| `effects id` | Return a replayable command with explicit values for that effect. |
| `assets [offset]` | List up to 32 effect image filenames and IDs in sorted order, including mappings reserved for future use. A dash means no ID is assigned. If the list ends with `...`, continue with `assets 32`, then `assets 64` and so on. |
| `help effects` | Return compact command signatures. |

**Panel orientation.** A face name refers to local axes before object rotation. Front is −Y, back +Y, left −X, right +X, top +Z and bottom −Z. Panels follow changes to the target's transform and bounds. Use a thin, flat box for a precise sign. A panel is a rectangular projection and does not follow curved UVs.

Copies, mirrors, patterns and arrays create meshes only. To transfer a panel, replace its target before deleting the old mesh, for example `copy wall newWall;panel route newWall front route.png;delete wall`. Removing a target, including a consumed boolean tool, removes its panels. Remove panels before using `bind` or `skin` on a target. Free-standing effects use world coordinates and stay in place when a mesh moves.

**Frame order.** A grid must contain 2–256 cells and divide both pixel dimensions exactly. Set the playback rate from 0.01 to 60 frames per second. At time `t` the frame index is `floor(t × fps) mod (cols × rows)`. Start at the upper left and advance across rows. Omit all three grid fields for a static image.

## Particle presets

| Kind | Rate per second | Lifetime in seconds | Speed in m/s | Size in m | Tint |
|---|---:|---:|---:|---:|---|
| `fire` | 28 | 0.85 | 1.35 | 0.45 | `FF7818` |
| `smoke` | 8 | 2.4 | 0.75 | 0.55 | `55566B` |
| `sparks` | 14 | 0.8 | 2.7 | 0.045 | `FFD55C` |

The allowed ranges are 1–400 particles per second, 0.01–20 seconds of life, 0–100 m/s and 0.001–2.8 m. Keep rates low, especially for mobile. Roblox documents [particle rate and lifetime limits](https://create.roblox.com/docs/effects/particle-emitters). A sample fireplace edit is `particles flame fire 0 0 .4;particles trail smoke 0 0 .9 4;particles embers sparks 0 0 .5;light warm 0 -.4 .8 FF7722 3 1.5`.

## Files, budgets and delivery

- Each scene supports 128 named effects, including up to 16 lights. The sum of `ceil(rate × life)` across emitters may not exceed 2,048. Store up to 128 asset mappings independently.
- Use regular nonsymlink files with lowercase `.png` extensions. Basenames allow letters, digits, dot, underscore and hyphen, up to 128 ASCII bytes, with no leading dot. Use static 8-bit PNGs up to 4,096 × 4,096 pixels and 32 MiB each. RGB, RGBA, grayscale, grayscale with alpha and indexed color are supported. Animated PNGs, GIFs and videos need conversion to a sprite sheet first.
- The effect image budget is 96 MiB for original PNG bytes plus decoded RGBA, separate from mesh texture storage. Uses of the same basename share one image. The Studio package copies the original PNG bytes, including any embedded metadata. Keep images beside the scene for replay and undo.
- Geometry queries cover the underlying meshes. Plain `export` includes mesh materials, skeletal animation and static panel snapshots. Use `glb_check` for an effects inventory. Send `studio Delivery` alone to include the effect data and original images. For a persistent Studio import, set image IDs accessible to the destination experience. The local preview can run without them. Check the Studio result before publishing.

# Editable effects in Roblox Studio

A single `studio Delivery` request packages the meshes and their visual effects. JoltCAD keeps the GLB portable. Roblox-specific lights, signs, particles and playback travel alongside the GLB. Standalone `export` writes geometry and animation only.

## Choose an import path

- **Local look check.** Install the bundled `JoltCAD.lua` plugin. Click **Preview** and select `Model.glb`, `Effects.json` and the exported PNGs together. The static preview gives picked PNGs precedence over saved IDs and leaves place lighting unchanged. Use Studio's normal importer for rigs and for a model you intend to save.
- **Persistent model.** Use [Studio's importer](https://create.roblox.com/docs/studio/importer) with **Meters**, **Merge Meshes** off, hierarchy and original names preserved. In Edit mode, select that one Model and click **Apply FX** in the plugin. Open its matching `Effects.json`. To apply global lighting too, click **Include lighting** before **Apply FX**. Set permanent image IDs before exporting.
- **AI or Command Bar.** Select the same imported Model in Edit mode. Review the exported `ApplyEffects.luau` from your own trusted export, then run its contents once via the Command Bar or a Studio agent. The file includes the data and importer. No plugin is needed. Leave `lighting = false` to preserve the place's settings. The plugin reads data files directly, so it is preferable for untrusted files and large scenes.

For a static prop that needs `WeldStatic.luau`, weld the fresh meshes **before** applying effects. The utility rejects existing constraints.

## Image handoff

Keep one local PNG for each distinct image or sprite sheet beside the scene file. Any image generator can create it. Transparent pixels survive in the exported image. Only images currently used by effects are included.

1. Create the effects. For example, place `sign.png` beside a fresh scene, then send the following edit.

   `{"code":"box wall 4 .2 2 @0,0,1;lighting studio 15 2 646978;panel sign wall front sign.png;light rim 0 -1 2 FFAC66 4;require"}`

2. For persistent use, import the image through Roblox's asset tools with permission from the owner. Use the **image** asset ID that the experience can access. Send `asset sign.png IMAGE_ID` after replacing `IMAGE_ID` with the decimal digits. Use `assets` to inspect saved mappings or `asset sign.png -` to remove one.
3. Send `studio Delivery` alone, using a new folder. The exporter never uploads images or publishes a place. Missing image IDs are acceptable for local previews. The persistent importer reports them before changing the Model.

When an ID is already available, the Command Bar alternative accepts an override in the generated script's `options` table. For example, replace the sample digits below. Keep large IDs in strings. The key may be the original name or the exported name.

```luau
local options = {
    assets = { ["Effect001.png"] = "1234567890" },
    lighting = false,
}
```

## Files and placement

Every Studio bundle carries `JoltCAD.lua`. An effects scene or `lighting studio` also adds `Effects.json` and `ApplyEffects.luau`. The `joltcad.effects.v1` JSON records mapped IDs as strings, source and exported names, image sizes, placement, timing and lighting. The optional `camera` block gives the center and half-extents of the shared world envelope in studs, the vertical field of view in degrees and the framing fraction. `Effect001.png` and subsequent files are exact copies of the source PNGs in filename order. Repeated references share one file. `Texture001.png` and similar files remain the base-color maps for the meshes.

| JoltCAD | Studio result |
|---|---|
| `panel` | A [SurfaceGui](https://create.roblox.com/docs/reference/engine/classes/SurfaceGui) on a thin, invisible, non-colliding carrier welded to the host mesh. One rectangular image covers the original local bounding face, even for a split mesh. The image sits 0.004 studs above that face. It does not wrap onto curved geometry. |
| `hologram` | A depth-tested [BillboardGui](https://create.roblox.com/docs/reference/engine/classes/BillboardGui) with a tinted image at 70% opacity, a scan line and a vertical float of 5.5% of its height. |
| Sprite sheet | An [ImageLabel](https://create.roblox.com/docs/reference/engine/classes/ImageLabel) clipped to one grid cell. Playback advances left to right and then down, wrapping at the requested frame rate. Normalized cropping keeps cells aligned even if Roblox resizes an image. Resizing can reduce fine detail. |
| `particles` | An attachment and [ParticleEmitter](https://create.roblox.com/docs/reference/engine/classes/ParticleEmitter). Fire, smoke and sparks use Studio's built-in textures unless an image is specified. The importer carries rate, lifetime, size, tint and speed with ±20% speed variation. |
| `beam` | [Roblox Beam](https://create.roblox.com/docs/effects/beams) layers with endpoint attachments, taper, color and glow. The pulse uses 17 transparency keys and 64 cached phases. |
| `wave` | Four curved Beam segments approximate a ring. No uploaded images are needed for either effect. |
| `light` | An attachment and [PointLight](https://create.roblox.com/docs/reference/engine/classes/PointLight) with the specified color, brightness and range. |
| `lighting studio` | With permission to apply lighting, set [Lighting](https://create.roblox.com/docs/reference/engine/classes/Lighting) clock, brightness, global shadows, ambient colors, Realistic style, latitude 41.733333°, environment diffuse and specular scales 1, exposure 0 and shadow softness 0.2. Existing atmosphere, sky and post-processing stay in place. Solid and classic modes leave global settings alone. |

Placement uses `(x, z, -y) / 0.28` in studs. The reference is a named MeshPart's geometric center and orientation. Moving or rotating the entire Model before attaching effects preserves the relative layout. Place world effects relative to that reference and each panel relative to its own target. A split panel uses its first piece as the anchor. Keep the pieces aligned. An absent or duplicate reference name, or a size difference beyond 1.5% or 0.025 studs, whichever is larger, stops the import. Apply effects before rescaling individual meshes.

## Verify and revise

The importer stages native instances before attaching a `JoltCADEffects` folder to the Model. Reapplying replaces only that generated folder. Move manually added children outside it first. A conflicting folder, missing image mapping or unavailable script-writing permission leaves the previous effects intact. The Command Bar and **Apply FX** paths use a single [undo recording](https://create.roblox.com/docs/reference/engine/classes/ChangeHistoryService) for each application, including any requested lighting changes.

Use a **Play** session to inspect hologram movement, sprite animation, emission and lighting from the player camera. The generated `JoltCADMotion` [client script](https://create.roblox.com/docs/scripting/locations) manages the animated images, beam pulses and wave timing and tracks streamed descendants. A static panel, light or particle emitter alone needs no motion script. If permitting script writes is unsuitable, set `animate = false` in the Command Bar options for first-frame images, static beams and native particle motion. Rings start invisible. In Play the beam and wave clocks run from client startup so new players see single pulses. Edit-mode preview supports timed sampling. Use the new bundled plugin for these layers. Plain GLB omits live beams and rings.

Compare the images, placement, seams and effect scale in the intended place. An ID's presence cannot guarantee asset approval or experience access. Particle simulation, shadows, tone mapping, existing lights and device quality can produce different pixels and timing. Check performance on target devices before shipping.

### Offline importer regression

With Lune installed, exercise the generated code on Roblox instance types with simulated Studio services and a controlled clock. Run from the repository root.

```sh
fixture=$(mktemp -d)
JOLTCAD_BRIDGE_FIXTURE="$fixture" cargo test --release --locked --test bridge
lune run tests/bridge.luau "$fixture"
lune run tests/preview_motion.luau
lune run tests/materials.luau
```

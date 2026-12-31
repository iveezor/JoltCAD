# Viewport and image inspection

A normal launch creates a separate blank file in `~/JoltCAD/Projects`. **File → New project** (Ctrl+N or Cmd+N) switches to another new file. **Open projects folder** opens that directory in the system file manager. Use **Open file** (Ctrl+O or Cmd+O) or `joltcad view chair.forge` for a saved project. **Open demo** creates a separate copy in `~/JoltCAD/Demos`. **Connect your AI** copies setup to follow the last focused window. Explicit MCP paths stay pinned. The viewport polls the scene file about every 150 ms when idle. An invalid edit leaves the last valid model visible and prints the error in the terminal. Change the scene text to trigger a reload after editing a referenced texture. The camera stays local to the window.

When a local MCP client connects to this file, **Connect your AI** changes to **Connected**. When the client starts a task, a lightning bolt and **Jolting...** replace the link icon and label. The pill turns green and a faint green glow rises and falls along the four edges every three seconds. The glow stays green through pauses. The rainbow **Connected** state returns once every active client on the file has sent `done`, sent `cancel` or disconnected, provided a client is still connected. Click the pill in any state to open setup. The last client disconnecting restores the original label. Switching files checks the new file immediately. **Tab** hides the indicator with the other controls. Previews and exports stay free of desktop overlays.

After 30 seconds, about one in five desktop windows shows a small **Star on GitHub** invitation in the upper right. The button opens the [JoltCAD repository](https://github.com/iveezor/JoltCAD) in your browser. Choose **Star** there if you like. Press **Esc** or **×** to dismiss the invitation for this window, or select **Don’t ask again** to turn it off for future windows on this computer. It closes after 20 seconds, waiting if you’re hovering over it or dragging.

| Control | Effect |
|---|---|
| Middle or left drag | Orbit around the model |
| Shift + middle drag or right drag | Pan |
| Wheel or Ctrl + middle drag | Zoom, 0.05× to 40× |
| Numpad 1, 3, 7 | Front, right and top in orthographic view. Hold Ctrl for the opposite side. |
| Numpad 5 or P | Switch between perspective and orthographic projection |
| V | Recall the saved viewpoint |
| F12 | Render this view as a finished picture beside the document, `NAME-1.png` and so on. Hold Shift for a clear background. |
| Tab | Hide or restore the controls |
| Space | Pause or resume the rig, flipbooks and particles together in this window |
| 1 | Solid · neutral clay to inspect shapes without paint or effects |
| 2 | Studio · world-space sun, sky, ambient fill, soft shadows and local lights |
| 3 | Classic · the original photographic backdrop, key and rim lights |
| 0 | Resume the mode saved in the scene |
| F or numpad decimal | Center the scene and fit it at the current angles |
| Home | Reset to the default three-quarter view and fit |
| Esc | Dismiss an open menu first, then close the window |

Orbit, zoom and playback keep the same pixel dimensions as the still viewport, up to 8,388,608 pixels (including 3840 × 2160). Larger views scale proportionally. Motion uses fewer shading samples and smooths high-contrast corners. Pause and release the camera for the highest still quality. Space leaves the source and exported playback unchanged. Reloading starts the clock again.

The desktop starts in perspective at 66.17° azimuth and 26.47° elevation. Its default lens matches Blender’s 50 mm viewport. Studio lighting keeps its 50° vertical field of view. The viewer orbits the center of the scene bounds with a stable distance. The filename is the window title. The overlay appears only in the desktop viewer.

On Linux the window requires X11 or XWayland. If the desktop input service is unavailable, try `XMODIFIERS=@im=none joltcad view chair.forge`. Rendering PNGs and running the MCP server work without a display.

## Live lighting and effects

Keys change only this window. An explicit mode change in the document clears the local override. Use `lighting solid`, `lighting studio` or `lighting classic` to persist a mode for all clients. Classic is the default for existing files. For an evening preview, try `lighting studio 19 2 343755`. The numbers set clock time in hours, brightness and ambient RGB. Try `lighting studio 14` to compare midday.

Studio and Classic show wall images, flipbooks, floating holograms, point lights and particle systems. The viewer advances effects even when there is no playing skeleton. Reloading the scene restarts the clock. With a still camera and static geometry the viewer reuses the lit image and depth buffer, so it only needs to composite the moving layers again. Use `help effects` for commands and `effects` to inspect the scene.

Studio mode approximates [Roblox global lighting](https://create.roblox.com/docs/environment/lighting) using the test stage's sun and moon directions at 41.733333° latitude, a procedural sky, a highlight curve and unshadowed point lights. It applies tone mapping to panels while Classic shows their original colors. Place overrides, skyboxes, reflections, post-processing and device graphics settings can change the result. For an actual engine frame use the native Studio stage and `joltcad proof` described under **Compare with the Roblox engine**. Holograms and particles are clipped by opaque geometry. Previews use a repeatable particle seed, warm-started emitters and approximate built-in sprites. Exact particle positions and animation phases can differ in Studio. Close-ups with many overlapping sprites may sample fewer particles to limit overdraw.

## Playback

| Scene edit | Effect |
|---|---|
| `play clip` | Start the named clip at time zero in the live window. Follow its loop or once mode. A scene reload restarts playback. |
| `pose clip second` | Hold one pose at a nonnegative time. Loop clips wrap, once clips clamp. |
| `rest` | Stop playback and show the bind pose. |

These edits persist in the document. Static previews and `joltcad render` default to time zero. Set the preview time to sample a playing clip and its effects together. A held `pose` fixes the skeleton while the effects continue. Queries such as `bounds` and geometry exports refer to rest geometry. The window uses draft resolution during motion.

Use standalone `frames clip folder [fps [width height [az el]]]` or `./joltcad frames IN.forge CLIP NEW_FOLDER [fps [width height [az el]]]` to write a new sequence from the named clip regardless of display state. Use complete argument pairs for dimensions and angles. Defaults are 24 fps, 640 × 640, 32°, 18°. Limits are 1–60 fps, up to 600 frames, 1–4,096 pixels per axis and 2,097,152 pixels total per frame. Files begin at `0000.png`. Frame i samples i/fps seconds. The count is ceil(duration × fps), excluding the endpoint. Camera fitting uses a common envelope sampled at 17 times. Very fast excursions can still leave that frame. For example, run `./joltcad frames examples/character.forge wave WaveFrames 24 720 800 19 10`.

## Camera sequences

Use the standalone tool command `shots NEW_FOLDER fps width height KEY KEY ...`. Each key is `seconds,azimuth,elevation,zoom` or `seconds,azimuth,elevation,zoom,panX,panY` with no spaces inside. This example orbits for two seconds, then cuts to a close-up for another two seconds.

```text
shots Tour 24 960 720 0,35,16,1 2,65,12,1.3 2,90,12,2,0,.12 4,110,10,2
```

The CLI equivalent starts with `joltcad shots model.forge Tour` followed by the same numbers. One load and one set of reference bounds serve the sequence. The camera uses desktop perspective and the document's saved lighting, playback and timed layers. Use `play` first to animate a rig. Camera keys never change the document. Values interpolate linearly. Use unwrapped degrees for a full orbit. Later keys at the same time make a cut. The scene clock keeps advancing through cuts.

- Supply 2–128 keys starting at zero, in time order, up to 600 seconds. Use finite numbers. Azimuth is limited to ±1,000,000°, elevation ±90°, zoom 0.05–40. Pan moves the image by fractions of the whole frame, right and down positive, ±40 per axis, default zero.
- Use 1–60 integer fps and 1–4096 pixels per side with at most 2,097,152 pixels per frame. The final key time is exclusive. The frame count is the duration times fps rounded up, 1–600 frames.
- Output is a new folder containing `0000.png` onwards, at most 1 GiB in total. The session uses a safe sibling name. A failed sequence leaves no partial destination. Encoding video and audio is a separate step.

## Headless previews

### Place a camera inside a room

```json
{"code":"viewpoint 0,-3.45,1.5 0,2,1.9 55","preview":"view"}
```

`viewpoint eyeX,Y,Z targetX,Y,Z fovDegrees` saves the eye and a point to look at in world meters. The vertical field of view is 5–150°. Use a different target off the vertical axis. The window starts at this viewpoint. Orbit, pan, zoom or press Home to leave it. Press V to recall it. `viewpoint off` removes it. The camera does not enter GLB or Studio exports.

MCP `"preview":"view"` uses the saved camera or reports an error if absent. For a single preview without changing the document use `"preview":{"eye":[0,-3.45,1.5],"target":[0,2,1.9],"fov":55}`. Both use Studio lighting at time zero. Use `pose` to choose a moment. The placed camera clips at 3 cm and uses CPU rendering, including an approximate soft shadow over the dominant floor. Named views and angle arrays keep their own framing.

`joltcad render IN.forge NEW.png [width height [azimuth elevation [seconds]]]` writes a new opaque RGB PNG. With no explicit angles it uses the saved viewpoint in Studio lighting when present. Otherwise the defaults are 1280 × 960 and angles 32°, 25°. Dimensions are integers from 1 through 4096 with a combined limit of 8,388,608 pixels. The output path must be unused. Camera parameters apply to this image only. Seconds must be finite and nonnegative. For example, `./joltcad render room.forge still.png 960 720 12 20 1.5` captures the viewport at 1.5 seconds.

MCP calls can include `"preview":[32,25]` to return one 640 × 512 PNG with the text response. Supply `"preview":[32,25,1.5]` to inspect motion at 1.5 seconds. Omit it for text alone. Use `"code":"stats"` with a preview to inspect the current model without edits.

| View | Azimuth, elevation |
|---|---|
| Front | 0, 0 |
| Right | 90, 0 |
| Back | 180, 0 |
| Left | -90, 0 |
| Top | 0, 90 |
| Bottom | 0, -90 |
| Default | 32, 25 |

For PNG and animation output, Solid and Classic preserve parallel lines. Studio uses a [vertical field of view](https://create.roblox.com/docs/reference/engine/classes/Camera#FieldOfView) of 50°. The camera orbits the center of the world bounding box. Each corner must clear the camera by at least 0.1 meters, so very small objects can occupy less of the frame. Zoom with the wheel for inspection. Azimuth in degrees starts on −Y and turns toward +X. Elevation ranges from −90° to +90° above the XY plane. Fit targets 81% of the limiting dimension, using projected vertices in the orthographic views and the projected box in Studio. Holograms and particle emitters expand the fit by a stable envelope. Fast sparks may leave that area. Compare dimensions with `inspect` because this automatic fitting changes pixel scale across views. An empty scene displays the background alone.

## Hardware acceleration

On supported hardware, motion and frame sequences with at least 20,000 triangles use the GPU for camera visibility and the key light’s shadow map. This switch is independent of Studio’s per-mesh triangle limit. The renderer keeps unchanged vertex data resident and uploads changed geometry and transforms. The CPU handles materials, lighting, effects, overlay and PNG output. A missing adapter, unavailable device or oversized GPU buffer falls back to software.

Use `joltcad gpu` for a real draw and readback test. The renderer supports Vulkan, Metal and Direct3D 12 through wgpu. Set the environment variable `JOLTCAD_GPU=off` for the CPU path, or `JOLTCAD_GPU=on` to request hardware even for small scenes and single PNGs. Leave it unset for automatic selection. Fine silhouettes and texture sampling can differ slightly at subpixel boundaries. Use the same backend for comparison shots.

## Appearance and limits

The viewport uses interpolated normals, two-sided shading, soft shadows and screen-space ambient occlusion. Classic lighting adds an upper-left key light and cool rim. It samples repeating base-color textures bilinearly in linear RGB with UV (0, 0) at the upper left. A highlight rolloff and sRGB encoding finish the image. Metallic and roughness control approximate reflections. The backdrop and ground shadow are preview-only. A standalone GLB includes image panels as stills and omits the other effect layers. Use a Studio delivery to transfer the effect definitions. Lighting, shadows and tone mapping can differ in Blender. For final material judgments inspect the exported GLB under the intended lighting.

Navigation keeps the viewport dimensions within the pixel budget. A short pause restores the full shading sample count. Settled views of opaque geometry use 2 × 2 supersampling through 2,097,152 output pixels and one sample per pixel above that threshold. Very fine textures can alias and screen-space occlusion can miss hidden geometry. Preview cost grows with overlapping geometry, texture sampling and image area. No preview step changes mesh resolution or exported textures.

## Saved views

`camera ID auto` or `camera ID PART[*]` places a camera for you, close enough to fill the picture with the scene or with those parts. Add `view=front`, `lens=85`, `size=1024x1024`, `pad=.1` or `ev=.5` as needed. Views are `hero`, `front`, `back`, `left`, `right`, `top`, `bottom`, `iso`, `low` or `AZIMUTH,ELEVATION`. The numbers are fixed when you send the command, so send it again after the subject grows.

`camera ID ex ey ez tx ty tz lens sensor width height [EV]` stores a named Z-up perspective view. Eye and target are in world meters. Lens and horizontal sensor width are in millimeters. The horizontal field of view is twice atan(sensor / (2 × lens)). Set EV between −12 and 12. Use `cameras` to list IDs or `cameras ID` for JSON. The live viewport remains independently controllable.

```sh
./joltcad render examples/workshop.forge Close.png close
./joltcad proof examples/workshop.forge Close.png --camera close --check
./joltcad run examples/workshop.forge 'trace close Offline.png 16 17 .12'
```

Use `proof` with `--camera ID` to compare a full-resolution 8-bit RGB PNG against that camera. The dimensions must match. Omit `--check` to open the interactive comparison. Without a camera name, proof still reads the original Studio capture pose.

The standalone session command `trace CAMERA NEW.png SAMPLES SEED [RADIUS]` writes a new sibling file. It uses a CPU triangle hierarchy, up to three surface interactions, a sky and sun from the scene clock and disk sampling of local lights. Radius is in meters, default .1. Use 1–256 samples per pixel and at most 64 million samples total. It renders meshes at time zero. Panels, animated effects and emitters are rejected. Expect noise at low sample counts. Shading and exposure response differ from Studio.

In MCP request `"preview":"review:close"` with an edit, trial or query. The strip shows the accepted scene, proposed scene and four-times-amplified RGB differences. Each tile preserves framing up to 512 pixels on its longer side. Use `review:close:reference.png` for an opaque sibling reference with matching aspect ratio. Align the camera first. The report counts pixels differing by more than eight code values on any channel. It also lists up to 16 changed object IDs, mesh reuse, geometry checks and review time. Part changes cover object placement, geometry and materials. Lighting or animation can change pixels independently. The accepted image is cached per session and camera. Candidate images are rendered in full to cover changed shadows and reflections. The difference score measures change, not artistic quality.

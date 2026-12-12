# Viewport and image inspection

`tesseralto` follows `studio.forge` in the working directory. `tesseralto view chair.forge` follows a specific scene. The resizable window contains only the model on a studio backdrop. The viewport polls the scene file about every 150 ms when idle. An invalid edit leaves the last valid model visible and prints the error in the terminal. Change the scene text to trigger a reload after editing a referenced texture. The camera stays local to the window.

| Control | Effect |
|---|---|
| Left drag | Orbit the scene |
| Right or middle drag | Pan |
| Wheel | Zoom, 0.05× to 40× |
| F | Center the scene and fit it at the current angles |
| Home | Reset to the default three-quarter view and fit |
| Esc | Close the window |

On Linux the window requires X11 or XWayland. If the desktop input service is unavailable, try `XMODIFIERS=@im=none tesseralto view chair.forge`. Rendering PNGs and running the MCP server work without a display.

## Playback

| Scene edit | Effect |
|---|---|
| `play clip` | Start the named clip at time zero in the live window. Follow its loop or once mode. A scene reload restarts playback. |
| `pose clip second` | Hold one pose at a nonnegative time. Loop clips wrap, once clips clamp. |
| `rest` | Stop playback and show the bind pose. |

These edits persist in the document. Static previews and `tesseralto render` sample a playing clip at time zero. Use `pose` for exact frames. Queries such as `bounds` and geometry exports refer to rest geometry. The window uses draft resolution during motion.

Use standalone `frames clip folder [fps [width height [az el]]]` or `./tesseralto frames IN.forge CLIP NEW_FOLDER [fps [width height [az el]]]` to write a new sequence from the named clip regardless of display state. Use complete argument pairs for dimensions and angles. Defaults are 24 fps, 640 × 640, 32°, 18°. Limits are 1–60 fps, up to 600 frames, 1–4,096 pixels per axis and 2,097,152 pixels total per frame. Files begin at `0000.png`. Frame i samples i/fps seconds. The count is ceil(duration × fps), excluding the endpoint. Camera fitting uses a common envelope sampled at 17 times. Very fast excursions can still leave that frame. For example, run `./tesseralto frames examples/character.forge wave WaveFrames 24 720 800 19 10`.

## Headless previews

`tesseralto render IN.forge NEW.png [width height [azimuth elevation]]` writes a new opaque RGB PNG. The defaults are 1280 × 960 and angles 32°, 25°. Dimensions are integers from 1 through 4096 with a combined limit of 8,388,608 pixels. The output path must be unused. Camera parameters apply to this image only.

MCP calls can include `"preview":[32,25]` to return one 640 × 512 PNG with the text response. Omit it for text alone. Use `"code":"stats"` with a preview to inspect the current model without edits.

| View | Azimuth, elevation |
|---|---|
| Front | 0, 0 |
| Right | 90, 0 |
| Back | 180, 0 |
| Left | -90, 0 |
| Top | 0, 90 |
| Bottom | 0, -90 |
| Default | 32, 25 |

Orthographic projection preserves parallel lines. Azimuth in degrees starts on −Y and turns toward +X. Elevation ranges from −90° to +90° above the XY plane. Each preview fits the projected scene into 81% of the limiting dimension. Compare dimensions with `inspect` because this automatic fitting changes pixel scale across views. An empty scene displays the background alone.

## Appearance and limits

The CPU renderer uses interpolated normals, two-sided shading, an upper-left key light, a cool rim, soft shadows and screen-space ambient occlusion. It samples repeating base-color textures bilinearly in linear RGB with UV (0, 0) at the upper left. A highlight rolloff and sRGB encoding finish the image. Metallic and roughness control approximate reflections. The backdrop, lights and ground shadow are preview-only. Lighting, shadows and tone mapping can differ in Blender. For final material judgments inspect the exported GLB under the intended lighting.

Navigation uses a lower-resolution draft. After a short pause the full frame replaces it. Final views use 2 × 2 supersampling through 2,097,152 output pixels and one sample per pixel above that threshold. Very fine textures can alias and screen-space occlusion can miss hidden geometry. Preview cost grows with overlapping geometry, texture sampling and image area. No preview step changes mesh resolution or exported textures.

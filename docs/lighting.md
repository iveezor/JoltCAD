# Attached effects, glow and delivery

Use `fxbind` to make an existing beam, wave, light, hologram or particle emitter follow a moving part. Use `fxpulse` to synchronize a group and `fxglow` to separate a visible core from reflected light and lens bloom. Each command accepts an effect ID, `prefix*` or `*` for `S`. An invalid member rolls back the batch. The normal source history stores attachments, controls and destination choices.

## A moving discharge

This example uses meters and seconds. The socket marks the top of the blade. The arc and lamp start at that socket, while the sparks use the same point expressed in the Grip bone's coordinates.

```text
box blade .3 .2 2 @0,0,1
socket blade tip point .5 .5 1
joint Root - 0 0 0
joint Grip Root 0 0 0
bind blade Grip
clip slash 1 once
track slash Grip 0,0,0,0 1,0,90,0,1,0,0
play slash
beam arc 0 0 0 0 0 .7 .06 45AEFF .01 AAFFFF .07 2
light lamp 0 0 0 45AEFF 2 3
particles sparks sparks 0 0 2
fxbind arc socket blade tip
fxbind lamp socket blade tip
fxbind sparks bone Grip
fxpulse * 175 3 .06 .3 .25 .5 1.4
fxglow arc 2 .4 1
fxsample * .25
fxpath arc .25
fxexposure arc .25
```

`frames slash SlashFrames 48 640 480` writes 48 PNGs to a new directory. A moving rig and its attached effects share the same time and the same clip-wide camera fit. A static `pose` freezes the rig while effect time can still advance. For exact comparisons, use the same clip, seconds and camera on each revision.

## Mount and inspect

```text
fxbind S object id [keep]
fxbind S socket id name [keep]
fxbind S surface id triangle u v [keep]
fxbind S bone joint [keep]
fxunbind S
fxsample S [second=0 [clip]]
fxpath beam [second=0 [clip]]
```

- By default the existing coordinates become local to the named rest frame. `keep` preserves the current authored world coordinates at rest and applies subsequent changes relative to that frame. An object uses its transform. A socket adds its fractional local bounding-box offset. A bone uses its rest axes and animated pose.
- `surface` uses a zero-based triangle in the source mesh. For vertices A, B, C the point is `(1−u−v)A + uB + vC`. Require `u ≥ 0`, `v ≥ 0` and `u+v ≤ 1`. Local X follows AB and Z follows the face normal. This frame follows actual deformed vertices, including smooth skinning. Choose a surface or bone when a whole mesh has no single rigid transform.
- Both beam endpoints use one frame. The host transforms the offsets, bend direction, ring plane and particle trajectories. Widths and sprite dimensions stay in meters. Panels already have a target face. Changing a bound effect with `fxedit` edits its stored coordinates. `fxunbind` returns to those untransformed coordinates.
- Missing bones, missing sockets, collapsed frames, invalid barycentric weights, out-of-range coordinates and changed triangle indices fail the operation. Unbind before deleting a host or changing a referenced face. `unfx` clears the associated choices. Use it before reusing an ID for a different effect kind.
- `fxsample` returns JSON with the origin, synchronized gain, active binding and relevant fields such as beam end, point brightness, range or spill position. `fxpath` returns one beam's ordered branches with world points and widths. Branch zero is the main stroke. An explicit clip samples that clip at the supplied time. Otherwise sampling uses the saved play or pose state.

## Drive motion and brightness

```text
fxpulse S seed [branches=2 [drift=.025 [flicker=.25 [impact [period=0 [taper=1]]]]]]
fxpulse S off
fxglow S core spill bloom [radius=8 [knee=.68 [focus=1 [range=1.5]]]]
fxglow S off
fxlens EV [on|off]
fxexposure S [second=0 [EV [az=32 el=25]]]
```

A shared unsigned 32-bit seed drives deterministic paths and brightness. Recoloring never changes knot positions. Use 0–6 forks, 0–10 m of drift, 0–1 flicker and 0.1–8 taper. The beam uses 16 main spans and five spans per fork. Taper controls interpolation toward the authored end width. Flicker also varies the widths, while the original beam speed controls its travelling band. The same seed selects the local particle pattern.

Omit `impact` for continuous flicker. Set a peak at 0–600 seconds, optionally repeating every 0.05–600 seconds. Period zero gives a single peak. Repeating pulses use harmonics that meet continuously at the loop boundary. A wave still follows its own visibility schedule.

| Control | Meaning |
|---|---|
| `core`, 0–64 | Linear intensity of the visible layer. A light gains a visible point core. Zero allows spill alone. |
| `spill`, 0–10 | Point-light brightness before pulse modulation. Uses the beam's moving midpoint, a panel's outward face or the emitter origin. For a light this overrides its original brightness. |
| `range`, 0.01–16.8 m | Point-light falloff range. One derived spill per non-light with positive spill counts toward the existing limit of 16 lights. |
| `bloom`, 0–4 | Amount of the core sent to the soft lens pass. |
| `radius`, 1–64 | Blur radius in pixels at 512 pixels of image height. |
| `knee`, 0.05–0.99 | Start of the soft shoulder that rolls bright channels toward white. |
| `focus`, 0–1 | Per-effect bloom mask. Zero keeps the core and reflected spill while excluding this source from the lens. |

`fxlens` sets the exposure of enhanced effects from −12 to +12 stops and switches bloom on or off. The default is `0 on`. The preview accumulates floating-point linear light over the shaded plate before the shoulder and final sRGB encoding. Lens controls leave mesh material settings alone. The local spill is a bounded point-light approximation.

`fxexposure` requires at least one selected glow layer. It renders a 256×192 Studio daylight plate and a midnight plate at the requested time, independent of the saved lighting preset. Each has `bloom_off` and `bloom_on` measurements. The selector defines the visible core mask. Other layers remain in the picture. A supplied EV changes only this check.

- `core_px` counts pixels with more than 8% source coverage and positive energy. `peak_linear` measures the brightest channel before the shoulder.
- `raw_clipped_px` counts core pixels at or above 1 before the shoulder. `clipped_px` counts core pixels reaching 255 on any displayed channel. The corresponding `raw_clipped_area` and `clipped_area` divide those counts by the core area.
- `contrast` compares mean linear display luminance in the core and the surrounding two-pixel ring as `(lighter + .05)/(darker + .05)`. `neighbor_px` and both mean luminances are included. An empty mask or missing ring yields null for undefined measures. Check the silhouette as well as the numbers.

## Choose a destination

```text
fxmap S glb auto|omit|native|still [second]|ribbon [fps seconds]|sequence [fps seconds]|flipbook
fxmap S studio auto|omit|native
fxmap S frames auto|omit|sequence
fxreport glb|studio|frames|trace|static [S [offset]]
glb_check [panels=SECONDS|off] [target=glb|studio|frames|trace|static] [fx=S] [offset=N]
```

`auto` clears the override for that destination. `omit` leaves the authored effect in the project and other destinations. The default GLB embeds unlit panel snapshots at the selected time and omits the other effect classes. `panels=off` suppresses every panel, including explicitly mapped panels. For a portable version of the discharge use the following choices before the separate export command.

```text
fxmap arc glb ribbon 16 1
fxmap sparks glb sequence 16 1
fxmap lamp glb native
glb_check
```

| Destination and mapping | What plays |
|---|---|
| GLB `native` | A point light uses `KHR_lights_punctual`. Its node can follow a rigid host or bone. Brightness is sampled at zero. The receiving viewer must support the extension. Smooth-surface motion and the visible lens core need a separate fallback. |
| GLB `ribbon` | Beams use crossed unlit strips with sampled color, width, forks and opacity. Waves use expanding ring meshes. Samples switch using standard STEP scale tracks. |
| GLB `sequence` | Non-light effects use separate emissive textures. Panels preserve original cell resolution. Other effects use 128×128 RGBA cards projected in the effect's frame. Cards have a fixed viewing plane. |
| GLB `flipbook` | An animated panel or hologram uses a single atlas, fixed UV cells and STEP visibility. A hologram loses its camera-facing behavior and scan shader. Panel exports preserve artwork and opacity, with no live glow shader. |
| GLB `still` | Freeze a panel cell or a projected effect card at a chosen second, default zero. The card emits color without illuminating the scene. A wave must be visible at that instant. |
| Studio `native` | The sidecar creates editable GUI, Beam, ParticleEmitter and PointLight components. Rigid attachments follow their imported mesh or bone. The client evaluates seeded beam forks, taper, pulse and spill. Studio supplies its own particle randomness. Smooth-surface anchors fall back to the host's rest location. Permanent image components require mapped image IDs. Missing or ambiguous hosts abort replacement. |
| `frames sequence` | PNG frames and shots bake the local camera, exposure, lens and shading. Solid mode hides the FX. |
| `trace` and `static` | Read-only reports. Trace can sample lights in a still and rejects scenes containing non-light effects. A mesh-only static target has no live FX or skeletal playback. |

GLB and Studio delivery require at least one mesh. Animated GLB ribbon and sequence mappings default to 24 fps for one second. Choose 1–60 integer fps and a duration yielding 2–256 samples. Without a rig clip the exporter adds a `JoltFX` action. With clips it adds STEP channels to each selected action, preserving its duration. A shorter clip trims samples. A longer clip holds the last sampled ribbon or card. A flipbook cycles at its sheet rate. Smooth-surface animation requires a single selected clip. A still freezes its world pose. For matching an exact instant, export a named clip.

Allow at most 1,024 explicit samples, 8,192 sample/clip pairs, 131,072 visibility keys, eight million sampled smooth-surface vertices and 64 MiB of additional binary data. A destination must evaluate node scale animation and show emissive or unlit materials. Use frames to preserve the full camera-dependent look, lens response and reflected spill.

`glb_check` retains the grouped GLB inventory. Each effect line identifies its action, playback, binding when present, lost features and a fallback recipe where available. Each animation has a separate duration and playback status. Inspect `blocked=` before export. Use `target=studio` to check image IDs and `target=frames` to check the baked route. A long inventory gives a `next=` query with a zero-based offset. The report leaves the source and destination choices untouched. Actual export also validates geometry, image data and the chosen clip set.

# Finished pictures and films

`photo` renders a finished picture with JoltCAD's own path tracer. It needs no lights, camera or other program.

```text
photo auto Hero.png
photo Front Hero.png quality=final size=1920x1080 fstop=2.8 focus=face
film orbit Turntable.mp4 4 fps=24 size=1280x720
icon sword* Sword.png outline=8
icon each Icons size=256
film Wide,Middle,Close Reveal.mp4 6 clip=walk sky=day shutter=.5
photo Harbor Dawn.png sky=day fog=200
```

The working pictures `preview=photo` and `near:` of realistic scenes use `plain`, so colors chosen there hold in an engine. Send each command alone. Files go beside the document and existing names are refused. While working, ask for `"preview":"photo"` or `"preview":"photo:CAMERA:quality=draft:sky=day"` in the same call as an edit. Previews are 960 × 720 unless `size=` says otherwise and are limited to 2 megapixels.

| Option | Meaning |
| --- | --- |
| camera | A saved camera, `auto` to frame the whole scene, or a part such as `chest*` to frame it where it stands. Wide ground may run out of the picture |
| `view=` `lens=60` `pad=.07` | Direction, lens in millimetres and free edge of an automatic camera. `view` takes `hero`, `front`, `back`, `left`, `right`, `top`, `bottom`, `iso`, `low` or `AZIMUTH,ELEVATION` |
| `bg=scene` | `none` for a transparent PNG, `RRGGBB` for one color, `CENTER:EDGE` for a round gradient |
| `quality=good` | `draft` 32 samples, `good` 128, `final` 512, `max` up to 4,096. Bounces are 4, 6, 8 and 12 |
| `sky=auto` | `studio` softboxes, `soft` bright light from all around, `day` sun and sky at the `lighting studio CLOCK` hour, `FILE.hdr` panorama beside the document, or `scene` for your own lights only. `auto` picks `day` once a clock is set, otherwise `studio` |
| `look=auto` | Follows the [art style](styles.md). `film` filmic, `plain` the same without extra contrast, as most programs show a model, `neutral` keeps flat colors true, `soft`, `flat`, `toon` stepped light with ink lines, `pixel` and `psx` low resolution |
| `size=WxH` | 16 to 4,096 on each side, up to 8 megapixels. A camera keeps its own size by default |
| `fstop=0` `focus=` | Lens blur. Focus on a part or a distance in metres, otherwise on the camera target |
| `floor=auto` | A studio sweep or ground under the scene. `off`, `on` or `RRGGBB` |
| `fog=off` | `fog=40` hides what lies 40 metres away. `fog=40:C8D8FF` tints it. The haze fills a layer from the ground to a little above the scene and the camera, carries shadows and light shafts, and glows around lamps and windows |
| `shutter=0` | Motion blur, as the share of a frame that the shutter stays open. Film cameras use `.5`. In a `photo` it applies to a playing `clip` and `fps=` sets the length of a frame |
| `ev=0` | Exposure in stops |
| `clip=` `time=` | The pose to show, and where a film starts |
| `samples=` `bounces=` `noise=` | Override the quality. `noise` stops early on tiles below that error |
| `denoise=on` | `off` shows the raw samples |
| `lamp=.1` | Radius of point lights in metres |
| `scatter=single` | `walk` traces light inside wax, skin and similar materials |
| `hdr=off` | `on` also writes linear light to `NAME.pfm` |
| `device=auto` | `gpu`, `compute` or `cpu` forces one path |
| `seed=1` | Another set of random samples |

`film` takes the same options plus `fps=24`, for up to 3,600 frames. It moves smoothly through the named cameras, or circles the scene with `orbit`. A name ending in `.mp4` writes H.264 video through [ffmpeg](https://ffmpeg.org/), which must be installed. Any other name makes a folder of frames numbered from `0000.png`.

## Icons and single objects

`icon` renders parts of a scene alone on a clear background, turned to a three-quarter view and framed to fill the picture. Use it for inventories, shops, buttons and store art. The scene stays as it is, so every item of a game can live in one document.

```text
icon sword* Sword.png                            one picture
icon sword*,shield,potion* Icons                 a folder with sword.png, shield.png and potion.png
icon each Icons size=256 fit=same                one picture for every group of names
icon each Sheet.png size=256                     all of them on one sheet
icon sword* Sword.png roll=-35 outline=8 glow=24:FFD040
icon chest* Chest.png shadow=on clip=open time=.8
icon coin* Coin.png look=pixel size=64
```

`each` groups parts by the text before the first `.`, `_` or `-`, so `chest_lid` and `chest_body` become one icon. It skips the ground they stand on. Bones, clips, holograms, beams and particles that belong to a part come with it.

| Option | Meaning |
| --- | --- |
| `size=512` | One number for a square, or `WxH` |
| `view=hero` | Any view from the table above, or the name of a saved camera |
| `outline=PX` | A solid edge like a sticker, white unless a color follows: `outline=8:201040` |
| `glow=PX` | Light that fades out around the subject, `glow=24:FFD040` |
| `shadow=off` | `on` or a strength from 0 to 1. A soft contact shadow under the subject, stored in the transparency |
| `roll=0` | Tilts the picture in degrees. Swords and wands often look best at 30 to 45 |
| `pad=.06` | Free edge as a share of the picture. Outline and glow get their own room on top |
| `fit=each` | `same` uses one distance for the whole set, so a ring stays smaller than a shield |

Everything `photo` offers also works here, such as `quality`, `look`, `ev`, `clip` and `bg`. Icons start with `sky=soft`, an 85 mm lens and 128 samples. Clear pixels next to the subject carry its color, so game engines show no dark seam when they scale the picture. `photo` and `film` accept `bg=none` as well. A clear film needs a folder of frames, since MP4 has no transparency.

Check an icon inside the conversation with `"preview":"icon:sword*:outline=8"`. Several subjects share one sheet, such as `"preview":"icon:each"`.

Icons of one set are prepared and compressed side by side while the graphics card traces one after another. On the machine below, 64 icons took 2.4 s at 512 × 512 and 1.2 s at 256 × 256 with 128 samples and denoising, including program start. On a processor without a usable card, `shadow` is left out.

In the desktop window **F12** saves the current view as a finished picture beside the document. **Shift+F12** does the same with a clear background.

## How the work is shared

The graphics card traces rays with its ray tracing units through Vulkan or DirectX 12. Macs and cards without those units use a compute shader and a tree built on the processor. The processor poses the next film frame, packs geometry, layers particles and beams, maps color and compresses images while the card keeps tracing. Without a usable card the same scene and light go through the [offline integrator](rendering.md) on the processor. That path is far slower and leaves out `fstop`, `fog` and `shutter`.

A graphics driver can stop work that takes it too long. JoltCAD checks that every step really ran. If one did not, `device=auto` renders the picture on the processor and `device=gpu` reports an error. Camera and multi-view previews use the quick renderer when there is no graphics card or when sampling one view would take it more than ten seconds.

Tests compare all three paths on opaque, coated and glowing scenes. Average difference in linear light is below 0.4%.

The denoiser runs in JoltCAD's own GPU kernels. Its trained weights come from [Intel Open Image Denoise](https://www.openimagedenoise.org/) under the Apache 2.0 license.

## Measured against Cycles

Blender 5.2.2 with OptiX and JoltCAD rendered the same GLB, camera and panorama with 6 bounces and denoising. Times are the best of three alternating runs on a Ryzen 7 7800X3D and RTX 4070 while another program used part of the card. Errors are relative mean squared error against each renderer's own converged picture.

| Scene | Samples | JoltCAD | Cycles, warm | Error, JoltCAD / Cycles |
| --- | ---: | ---: | ---: | --- |
| Character with glass, 130,000 triangles | 32 | 0.21 s | 0.87 s | 0.00095 / 0.00079 |
| | 128 | 0.44 s | 2.14 s | 0.00039 / 0.00032 |
| Harbor, 639,000 triangles | 32 | 0.44 s | 2.15 s | 0.0020 / 0.0021 |
| | 128 | 0.80 s | 4.44 s | 0.00096 / 0.00086 |

Both start from a loaded project. From a saved project to a finished PNG with 32 samples, including program start, the character took 0.76 s against 3.2 s and the harbor 0.71 s against 9.6 s. Blender's figure includes importing the GLB. A saved .blend file would open faster. The first picture after installing or updating a graphics driver adds one or two seconds of shader setup.

The tracer spends its rays where they help. A tree over all lights finds the lamps that matter at each point, and every 8 × 8 block of pixels learns during the first passes how many sun, sky and lamp rays are worth their cost. While a film plays, geometry that stands still stays on the card. A shutter splits the samples of a frame over up to 32 poses and moves the camera without steps.

## Limits

- Hair strands and light focused by curved glass onto other surfaces are not simulated. Use [GLB export](exchange.md) for a renderer that has them.
- Fog is even throughout its layer. Smoke with a shape of its own is not simulated.
- Film frames are independent. Use `quality=good` or better if fine texture shimmers.

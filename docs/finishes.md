# Finish a surface and preserve its identity

Give each distinct finish its own material name. Two alloys can share a base color and still export as different materials. Use `finish_info NAME` for factors, decoded map bytes and delivery warnings. Before delivery check the destination with `glb_check target=glb` or `glb_check target=studio`.

## Brushed metal, light and glass

Run this example as one batch on a blank document. It uses metres for dimensions and degrees for brush rotation.

```text
mat steel 778CA0 .96 .32
finish steel anisotropy=.8 angle=90 coat=.15 coat_rough=.12
mat etched 778CA0 .96 .32
emission etched 41BFFF 4
mat glass DDF3FF 0 .045
finish glass transmission=.95 ior=1.52 thickness=.006 attenuation=80CBEF distance=.08
box plate .48 .06 .24 .008 4 :steel
box line .26 .003 .012 @0,-.031,0 :etched
box cover .32 .006 .15 @0,-.045,0 :glass
finish_info etched
require
```

Use `emission NAME RRGGBB STRENGTH [file.png|-]` for a luminous surface. Strength ranges from 0 to 10,000. The optional sRGB map multiplies the color in linear light. `emission NAME off` disables only the emitter. To cast light from a mesh use the [offline renderer](rendering.md). An interactive bright surface alone does not illuminate nearby parts in every viewer.

`finish NAME key=value ...` updates just the specified settings. Each key can occur once per command. `finish NAME off` removes the optical settings and retains emission. A dash removes a map. Use sibling PNGs, keep color inputs in sRGB and supply scalar, vector and normal data without a display transform.

| Controls | Units and behavior |
| --- | --- |
| `anisotropy`, `angle`, `brush` | Strength 0–1 along the UV tangent, rotation in degrees. Brush RG encodes a signed direction and B scales strength. Finish the UVs first. |
| `polish` | A grayscale map. White reduces the underlying roughness by 90%. The GLB packs the result into the roughness channel. |
| `coat`, `coat_rough`, `coat_map`, `coat_normal` | Independent 0–1 coat strength and roughness, red-channel strength mask and tangent-space normal. Use the mask to cut through a glossy top layer at a chip. |
| `alpha`, `opacity`, `cutoff` | Choose `opaque`, `blend` or `mask`. A number such as `alpha=.3` sets the opacity. Opacity and mask threshold are scalars in 0–1. Setting opacity below one on an opaque surface selects blend unless the same command sets alpha explicitly. |
| `cutout` | A PNG beside the document whose transparent (or, without transparency, dark) areas become holes: leaves, fences, lace, hair cards. `cutoff=.5` sets the limit. `mat NAME RRGGBB 0 .8 leaf.png` with a transparent PNG does the same in one step. Exported as alpha mask, drawn from both sides. |
| `transmission`, `ior`, `thickness`, `thickness_map` | Transmission 0–1, index 1–4, thickness 0–1,000 m. The green channel scales thickness. Use closed geometry and nonzero thickness for volume refraction. |
| `attenuation`, `distance` | Remaining RGB light after travelling the given positive distance in metres. Use `FFFFFF` for a clear medium. |
| `scatter`, `membrane` | Three comma-separated RGB mean free paths, each 0.000001–100 m, and backlighting strength 0–1. Use `subsurface NAME weight radius_m [RRGGBB]` to set scattering weight and fallback radius. |
| `sheen`, `sheen_rough` | Fiber color and roughness 0–1. Inspect grazing angles. |
| `iridescence`, `film_nm` | Weight 0–1 and film thickness 0–2,000 nm. |
| `flakes`, `grain`, `triplanar` | Fraction of sparkling cells, positive UV cell frequency and world-space repeats per metre respectively. Zero triplanar repeats uses the mesh UVs. |

Use closed surfaces with consistent outward normals for solid glass. The material preview and reference renderer track nested volumes by object. A ray entering a liquid inside a vessel bends at the glass–liquid interface and resumes traveling through glass after it leaves the liquid. Attenuation uses the distance traveled in each medium. Fully masked surfaces contribute no absorption. Adjacent overlapping shells use the most recently entered medium. The fast inspection view approximates transmission with a thin sheet.

GLB carries material names, emission and the applicable Khronos extensions for emission strength, IOR, transmission, volume, anisotropy, clearcoat, sheen and iridescence. Support varies by importer. UV coordinates remain the portable mapping. Bake triplanar color before export. Scattering, thin membranes and sparkle use JoltCAD metadata. The viewer approximates transmitted light. Studio sidecars carry the base PBR maps. Inspect the exported result in the target application before relying on an extension.

## A reusable wear mask

One recipe blends two named source materials. An unwrap may replace the active material with a generated atlas. Use `paint ID NAME` after unwrapping if a named finish should control the whole part again. The following batch checks its cost, builds a padded UV result and checks whether any output still needs work.

```text
mat enamel 23566E .25 .45
mat alloy ABBDC5 .92 .22
box panel .4 .04 .2 .006 3 :enamel
unwrap panel 256 4
layer chipped enamel alloy edge=1.5 radius_mm=5 noise=.45 frequency=28 seed=7
layercheck chipped panel 256 4
layerbake chipped panel 256 4
layercheck chipped panel 256 4
require
```

Use `layer NAME BASE DETAIL [key=value ...]`. Redefining a recipe replaces its settings. Up to 128 recipes can coexist. `amount` controls overall strength, `edge` and `cavity` weight the convex and recessed masks from 0 to 10, and `radius_mm` sets the sampling scale. The other masks multiply the result.

- Choose a reproducible grain with `noise=0..1`, positive `frequency` and integer `seed`.
- Use a world direction `direction=x,y,z` or the ramp `height=z0,z1`. Reverse the endpoints to reverse the ramp.
- Limit coverage with `contact=object,mm`, `material=NAME` or the red channel of `paint=mask.png`.

`layercheck NAME SELECTOR SIZE [PADDING]` reports dirty IDs, reuse and decoded output and rebuild bytes. `layerbake` uses the same arguments. Size is 64–4,096 pixels. Padding defaults to 4, ranges from 0 to 32 and must stay below half the size. Keep UV islands separate. Check the budget before increasing resolution. Source edits, transforms, changed masks and manual edits to an output can invalidate existing bindings. Run the bake again to refresh them. The bake blends color, roughness, metalness, available normal maps and emission. Other optical controls follow the base finish. A baked result fixes its UVs.

## Relief and silhouette

Use `heightnormal NAME height.png strength [repeat|clamp]` for grayscale relief. Strength ranges from −64 to 64. Repeat wraps sampling and clamp holds border values. This changes highlights without adding triangles.

Use `microdisplace ID height.png distance_m [levels=0 [mid=.5]]` for a silhouette change. This is an explicit geometry edit. The signed distance scales height relative to the midpoint. Optional subdivision consumes the scene triangle budget. Geometrically coincident corners share an offset across split UVs. A face inversion rejects the batch. Keep the unmodified master and check seams, silhouette and triangle count before delivery.

Rust callers constructing `Material` literals can use `..Material::default()` for the optional `name` and `finish` fields. Angles in the Rust `Finish` struct are radians. `Texture::is_grayscale()` identifies compact one-byte scalar maps.

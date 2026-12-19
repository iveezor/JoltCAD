# Review a surface under changing light

Keep color, relief and reflections separate. Light that is painted onto a surface stays still when the camera moves. For glazed timber, start with painted color and a high roughness value. Use a darker roughness map where hands rub the finish smooth. Keep paint and timber nonmetallic. Reserve a white metal mask for exposed metal. Use the same UV layout on each map.

## Try a material

Save the four images next to a blank project. Send the following calls separately. Use the returned revision on writes.

```json
{"code":"start mat varnish FFFFFF 0 .68 color.png;box desk 1.6 .8 .06 :varnish"}
{"code":"trial pbr varnish rough.png metal.png normal.png;pbrcheck desk strict","preview":"material"}
```

Inspect the brightest and darkest areas and the orientation of bumps. Confirm a satisfactory draft with `accept TOKEN`. Try `pbr @desk rough.png - -` for roughness only on this object.

| Command | Result |
|---|---|
| `pbr material rough.png metal.png normal.png` | Replace the three maps on a named material. All objects using it change. Each `-` clears that channel, falling back to the stored scalar or geometric shading normal. Redefining the material with `mat` clears maps. |
| `pbr @S rough.png metal.png normal.png` | Give just the selection its own materials. S is an object, prefix followed by `*`, or `*`. Linked mesh data stays shared. One override per distinct source material. |
| `materials name` | Reports the fallback factors, color texture size and the active map sizes. |
| `pbrcheck S [strict]` | Counts materials, reports the byte ranges `rough8` and `metal8` including fallback values, and checks normal maps and their UVs. The strict option aborts a batch with bad normal texels or collapsed UV triangles. |

All images use the same opaque 8-bit PNG rules as `mat`. Finish geometry and unwrap first. Clear the data maps before a new unwrap and recreate them for the new layout. Repainting the color with `paintmap` preserves the data maps. Keep source images together and use new filenames for revisions. Accepting a draft checks the referenced images again.

- **Color** uses sRGB. Light, shadow and highlights belong in the lighting pass.
- **Roughness and metalness** use linear grayscale data with 0 for smooth or dielectric and 255 for rough or fully metallic. If both images are supplied, dimensions must match. They replace the scalar factors.
- **Normal** uses tangent-space RGB with positive Y. A flat sample is `128,128,255`. Flip green for a negative-Y source. A world-space UV kit reference cannot serve as a tangent-space normal map. The check flags blue below 127 or a decoded length outside 0.9–1.1. It cannot detect all reversed details.

`"preview":"material"` produces a 640 × 512 sheet from one angle. The top row shows the same model at 13:00 and 18:30 with scene effects hidden. Below are grayscale roughness and metalness views, left to right. Check reflected highlights on worn edges. The preview leaves the saved scene unchanged. Solid mode ignores material detail.

## Subsurface light

Use `subsurface material weight radius_m [RRGGBB=FFFFFF]` on wax, resin or other translucent dielectrics. Try `mat wax FFD6A1;subsurface wax .6 .04 FF9966;box tile .5 .03 .5 :wax;light rim 0 .2 0 FFFFFF 1 2;lighting studio 17`. Weight ranges from 0 to 1. Radius ranges from 0.0001 to 100 meters. A zero weight disables the effect. Redefining the material resets it.

Classic and Studio preview use approximate backlighting. Solid ignores it. For `trace`, a ray measures the distance through the same closed object toward a light and attenuates the tinted light exponentially with thickness. This approximates single scattering. It does not simulate multiple scattering or refraction. The GLB material stores settings in `extras.joltSubsurface` for custom readers. Standard viewers and Roblox use the ordinary PBR material.

## Export and verify

The [glTF metallic-roughness specification](https://registry.khronos.org/glTF/specs/2.0/glTF-2.0.html#metallic-roughness-material) uses green for roughness and blue for metalness. JoltCAD packs both in one embedded PNG. A missing channel is white with its scalar factor preserved. The normal map travels separately. Viewers generate their own tangents, so check seams on mirrored parts.

The Studio package includes individual PNGs for the [Roblox surface channels](https://create.roblox.com/docs/art/modeling/surface-appearance). The manifest identifies color and the optional `maps` for each part. In a static preview, check the [SurfaceAppearance service](https://create.roblox.com/docs/reference/engine/classes/AssetService#CreateSurfaceAppearanceAsync) result and the fallback count. Verify the look in the destination place with its actual lighting.

The engine keeps roughness and metalness at one byte per pixel. Use `Texture::is_grayscale()` before interpreting a channel buffer in Rust.

Rust callers constructing `Material` directly should include `maps: Default::default(), subsurface: Default::default()` for a material with no data maps.

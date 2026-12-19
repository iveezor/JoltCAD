# GLB and Blender handoff

Keep the JoltCAD source and texture inputs for editable parameters. A GLB stores a snapshot of the evaluated scene. The [glTF 2.0 specification](https://registry.khronos.org/glTF/specs/2.0/glTF-2.0.html) defines the exchange conventions.

| JoltCAD input | GLB output | Blender result |
|---|---|---|
| Unbound object, origin, local transform | One named root node, matrix in meters | Mesh object with transform. Blender may shorten long names. |
| Right-handed Z-up | Position and normal become `(x,z,-y)`. Node matrix becomes `C M C⁻¹` for the same rotation C. | Right-handed Z-up. Avoid applying another axis conversion. |
| Shared mesh and material | Same glTF mesh index | Linked mesh data. Copy `obj.data` before editing one instance independently. |
| Shared mesh, different materials | Separate mesh definitions referencing shared geometry buffers | Can import as independent meshes. |
| Mirrored scale | Negative determinant on the node. No second winding reversal. | Reflected transform. Individual scale signs can differ after decomposition. Check world-space points. |
| Indexed triangles, split normals and UV seams | Float32 position, unit normal and TEXCOORD_0. Unsigned 16-bit indices up to 65,535 vertices, 32-bit beyond. | Keep Merge Vertices disabled to preserve splits. |
| UV origin top left, repeat | Same UVs and repeat wrapping | Blender converts V to `1-v` on import. |
| Linear RGB tint, metallic and roughness in [0,1] | Opaque metallic-roughness material with scalar factors | Principled BSDF. The active lighting and view transform affect appearance. |
| Linear data maps | Optional packed roughness (G) and metalness (B), plus a separate +Y normal texture | Check as non-color data with the same UVs as base color. |
| Optional RGB texture | Embedded lossless 8-bit sRGB PNG, multiplied by linear tint after decoding | Packed image texture. Verify with Material Preview or Rendered shading. |
| Face panel | Outward UV quad named `panel:ID` with an embedded RGBA PNG, alpha and `KHR_materials_unlit` | A separate static surface that leaves the original mesh and material unchanged. Check orientation and opacity in Material Preview. |

### Transfer signs and flipbooks

Run `glb_check` to list embedded panels, frozen flipbooks and omitted effects. This read-only inventory does not validate geometry or animation selection. A standard `export model.glb` samples frame zero. Send `export model.glb @pack panels=1.5` to capture the sheet cell visible at 1.5 seconds. The time is finite and nonnegative. Sampling loops in row-major order, matching the viewport. Repeated uses of a frame share one embedded image. UVs clamp at the edges. Reflected signs stay readable. Panel placement is fixed at export time.

Use `export model.glb panels=off` to omit the extra quads. The Rust method `Scene::export_glb(&[])` uses the same defaults. `Scene::glb` stays geometry and rig only. Regular GLB lacks JoltCAD lighting, particles, holograms and live flipbook playback. Use `studio Delivery` for those effects. Studio bundles carry the original images and native effect definitions separately, without duplicate panel geometry.

Bound objects have world-space rest vertices, a shared glTF skin and joint weights. The file carries animations selected at export time. Displaying a pose does not bake it into the rest mesh. See Skeletons, skinning and animation packs for clip semantics. The sharing and transform rules in the table refer to unbound objects.

The exporter shares identical material factors with the same texture reference. It caches geometry and images by shared allocation during each export. It rejects empty scenes, invalid attribute dimensions, nonfinite data, zero normals, out-of-range indices, malformed textures, singular transforms and shear. A GLB must fit its 32-bit file length. The exporter does not repair topology or guarantee watertightness.

## Open in Blender

Import the GLB through Blender’s glTF importer, or run this command from the JoltCAD directory to create a new Blender file. Use the installed Blender executable in place of `blender` if needed.

```sh
blender --background --factory-startup --python-exit-code 1 \
  --python scripts/bridge.py -- asset.glb asset.blend
```

The optional script runs in a separate Blender process with an empty scene. It packs images and writes only to a new `.blend` in an existing directory. Publication uses a hard link within the destination directory and requires a filesystem with hard-link support. If the destination already exists, choose a new filename. The command returns nonzero on failure.

For instance-specific edits in Blender, select the object and run this in the Python console before modifying its vertices.

```python
obj = bpy.context.active_object
if obj.data.users > 1:
    obj.data = obj.data.copy()
```

Edit the resulting project in Blender for additional rig controls, sculpting, custom node graphs or texture painting. JoltCAD exports evaluated triangles and one material per draw. The bridge does not reconstruct modifier stacks, quad topology or procedural graphs, and edits in Blender do not flow back into JoltCAD. Re-exporting from JoltCAD creates a new snapshot.

## Independent verification

Run from the JoltCAD directory with Rust and Blender available. Use an empty temporary directory to avoid overwriting another test fixture.

```sh
set -e
work=$(mktemp -d)
JOLTCAD_TEST_GLB="$work/fixture.glb" cargo test exchange::tests::round_trip_fixture
blender -b --factory-startup --python-exit-code 1 -P tests/blender_check.py -- "$work/fixture.glb"
blender -b --factory-startup --python-exit-code 1 -P scripts/bridge.py -- "$work/fixture.glb" "$work/fixture.blend"
blender -b --factory-startup --python-exit-code 1 -P tests/blender_check.py -- "$work/fixture.blend"
```

The Rust fixture checks binary layout, deterministic output, material factors and data reuse. The Blender test imports a textured triangle, a rotated and mirrored instance, and a material variant. It checks names, geometry, world coordinates, normals, UVs, image pixels and PBR factors before and after saving. These checks cover this exchange path only. They do not measure visual parity with arbitrary Blender projects.

## Material channels

Normal textures use glTF normalTexture. The metallicRoughnessTexture stores linear roughness in green and metallic in blue. Normal-mapped primitives include an angle-weighted TANGENT attribute from TEXCOORD_0. Mirrored instance transforms remain on nodes. The Studio manifest records the separate normalMap, roughnessMap and metalnessMap files. The latter two include their scalar factors. Check map slots after native import and verify them in Play. Studio preview uses temporary images and can report a fallback when the engine cannot allocate a surface.

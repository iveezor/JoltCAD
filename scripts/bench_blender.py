def main():
    import bpy
    from mathutils import Color

    bpy.ops.mesh.primitive_cube_add(size=1)
    p = bpy.context.object
    p.name = "plank"
    p.dimensions = (4, .8, .2)
    bpy.ops.object.transform_apply(scale=True)

    b = p.modifiers.new("Bevel", "BEVEL")
    b.width = .035
    b.segments = 3
    a = p.modifiers.new("Array", "ARRAY")
    a.count = 20
    a.relative_offset_displace = (0, .9 / .8, 0)

    m = bpy.data.materials.new("oak")
    bsdf = m.node_tree.nodes["Principled BSDF"].inputs
    bsdf["Base Color"].default_value = (*Color((163/255, 115/255, 70/255)).from_srgb_to_scene_linear(), 1)
    bsdf["Roughness"].default_value = .48
    p.data.materials.append(m)


if __name__ == "__main__":
    main()

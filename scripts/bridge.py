"""Convert a JoltCAD GLB into an editable Blender scene in a fresh background process."""

import argparse
import os
import shutil
import sys
import tempfile
from pathlib import Path

import bpy


def main(argv):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("destination", type=Path)
    args = parser.parse_args(argv)
    if not bpy.app.background or bpy.data.filepath:
        parser.error("use a fresh blender --background --factory-startup process")
    source = args.source.resolve(strict=True)
    destination = args.destination.absolute()
    if source.suffix.lower() != ".glb" or not source.is_file():
        parser.error("source must be a GLB file")
    if destination.suffix != ".blend" or not destination.parent.is_dir():
        parser.error("destination must end in .blend inside an existing directory")
    if os.path.lexists(destination):
        parser.error(f"destination already exists: {destination}")

    bpy.ops.wm.read_factory_settings(use_empty=True)
    result = bpy.ops.import_scene.gltf(
        filepath=str(source), import_pack_images=True, merge_vertices=False
    )
    if result != {"FINISHED"} or not any(o.type == "MESH" for o in bpy.context.scene.objects):
        raise RuntimeError("Blender did not load any mesh data")
    bpy.context.scene.unit_settings.system = "METRIC"

    # Publish only a completed file, and never overwrite a pre-existing project.
    with tempfile.TemporaryDirectory(dir=destination.parent) as staging:
        temporary = Path(staging) / destination.name
        result = bpy.ops.wm.save_as_mainfile(
            filepath=str(temporary), copy=True, relative_remap=False, check_existing=False
        )
        if result != {"FINISHED"}:
            raise RuntimeError("Blender failed to save the project")
        try:
            os.link(temporary, destination)
        except FileExistsError:
            raise
        except OSError:  # FAT32, exFAT and FUSE mounts may not implement hard links.
            with destination.open("xb") as out:
                try:
                    with temporary.open("rb") as src:
                        shutil.copyfileobj(src, out)
                except BaseException:
                    out.close()
                    destination.unlink(missing_ok=True)
                    raise
    print(f"Saved {destination}")


if __name__ == "__main__":
    main(sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else [])

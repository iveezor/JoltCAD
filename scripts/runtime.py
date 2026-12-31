"""Copy only the installed JoltCAD runtime into a new directory."""
from pathlib import Path
import shutil
import sys


def runtime(source, dest):
    files = ["API.md", "JoltCAD.lua", "LICENSE", "THIRD_PARTY.txt", "src/view/assets/Inter-LICENSE.txt",
             "src/view/assets/Noto-LICENSE.txt"]
    # The desktop and headless binary share the same packaged artwork and
    # the four optional local CLI tools. Python itself stays external.
    files.extend(["assets/mossbell", "benchmarks/comparison"])
    for name in ("designflow", "precision", "interchange"):
        files.extend([f"scripts/{name}.py", f"scripts/{name}"])
    if (source / "JoltCAD.exe").is_file():
        files.extend(["JoltCAD.exe", "joltcad-cli.exe"])
        app, cli = "JoltCAD.exe", "joltcad-cli.exe"
    elif (source / "JoltCAD.app").is_dir():
        files.extend(["JoltCAD.app", "joltcad"])
        app, cli = "JoltCAD.app", "joltcad"
    else:
        files.extend(["joltcad", "target/release/joltcad"])
        app = cli = "joltcad"
    if not all((source / name).exists() for name in files):
        raise SystemExit("Use an extracted desktop bundle with all files present.")
    dest.mkdir()
    for name in files:
        src = source / name
        if src.is_dir():
            shutil.copytree(src, dest / name, ignore=shutil.ignore_patterns("__pycache__", "*.pyc"))
        else:
            dst = dest / name
            dst.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(src, dst)
    (dest / "START HERE.txt").write_text(
        f"Keep this folder together. Open {app} for a fresh project.\n"
        f"For MCP use the absolute path to {cli} and one argument, mcp. See API.md.\n"
        "This runtime omits examples, engine source and build tools. Keep your projects separately.\n"
        "Read LICENSE and THIRD_PARTY.txt. This build has no verified publisher signature.\n",
        encoding="utf-8")
    return dest / cli


if __name__ == "__main__":
    if len(sys.argv) != 3:
        raise SystemExit("Usage: python scripts/runtime.py EXTRACTED_JOLTCAD NEW_DIRECTORY")
    print(runtime(Path(sys.argv[1]), Path(sys.argv[2])))

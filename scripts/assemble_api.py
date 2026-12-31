"""Build the single handoff document from the tested source chapters."""
from functools import lru_cache
from pathlib import Path
import re
import sys

BASE = Path(__file__).resolve().parents[1]
CHAPTERS = (
    "contract", "assets", "styles", "photo", "sessions", "script", "tools-reference", "geometry", "details", "topology", "paths", "organics", "assemblies",
    "mapcraft", "optimize", "atlas", "paintcraft", "texturing", "pbr", "finishes",
    "rig", "kinematics", "mascot", "studio", "view", "inspection", "rendering", "effects",
    "lighting", "bridge", "plugin", "agent-import", "exchange", "profiles",
    "designflow", "precision", "interchange", "evaluation",
)


@lru_cache(maxsize=None)
def heading_anchor(path):
    heading = (BASE / "docs" / path).read_text(encoding="utf-8").splitlines()[0]
    return re.sub(r"[^a-z0-9 _-]", "", heading.lstrip("# ").lower()).replace(" ", "-")


def link(match):
    path = match[1]
    if path.startswith(("#", "/", "mailto:")) or "://" in path:
        return match[0]
    # The compact install ships this assembled reference without source chapters.
    # Internal links must work when the reader opens API.md on its own.
    if path.endswith(".md") and path[:-3] in CHAPTERS:
        return "](#" + heading_anchor(path) + ")"
    file, _, section = path.partition("#")
    if section and file.endswith(".md") and file[:-3] in CHAPTERS:
        return "](#" + section + ")"
    return "](" + (path[3:] if path.startswith("../") else "docs/" + path) + ")"


def chapter(name):
    doc = (BASE / "docs" / f"{name}.md").read_text(encoding="utf-8")
    lines, fence = [], ""
    for line in doc.rstrip().splitlines():
        if fence:
            if re.fullmatch(r" {0,3}" + fence[0] + "{" + str(len(fence)) + r",}\s*", line):
                fence = ""
        elif marker := re.match(r" {0,3}(`{3,}|~{3,})", line):
            fence = marker[1]
        else:
            if name != "contract" and line.startswith("#"):
                line = "#" + line
            line = re.sub(r"\]\(([^)]+)\)", link, line)
        lines.append(line)
    if fence:
        raise SystemExit(f"Unclosed fence in docs/{name}.md")
    return "\n".join(lines)


def main(argv=None):
    args = sys.argv[1:] if argv is None else argv
    content = "\n\n".join(map(chapter, CHAPTERS)) + "\n"
    output = BASE / "API.md"
    if "--check" in args:
        if output.read_text(encoding="utf-8") != content:
            raise SystemExit("Rebuild API.md via python3 scripts/assemble_api.py")
    else:
        output.write_text(content, encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()

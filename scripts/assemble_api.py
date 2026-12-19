"""Build the single handoff document from the tested source chapters."""
from pathlib import Path
import sys

base = Path(__file__).resolve().parents[1]
def chapter(name):
    doc = (base/"docs"/f"{name}.md").read_text()
    doc = doc.replace("](bridge.md)", "](docs/bridge.md)")
    if name == "contract":
        return doc.rstrip()
    return "\n".join("#"+line if line.startswith("#") else line for line in doc.rstrip().splitlines())

content = "\n\n".join(map(chapter, ["contract", "geometry", "mapcraft", "optimize", "atlas", "paintcraft", "pbr", "rig", "mascot", "studio", "view", "effects", "bridge", "plugin", "agent-import", "exchange"]))+"\n"
output = base/"API.md"
if "--check" in sys.argv:
    if output.read_text()!=content:
        raise SystemExit("Rebuild API.md via python3 scripts/assemble_api.py")
else:
    output.write_text(content)

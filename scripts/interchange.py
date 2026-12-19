#!/usr/bin/env python3
"""Optional JoltCAD interchange CLI. Standard Python 3.11+ until a selected tool needs more."""

from pathlib import Path
import sys

# The installed launcher can use python -I from an arbitrary working directory.
sys.path.insert(0, str(Path(__file__).resolve().parent))
from interchange.cli import main


if __name__ == "__main__":
    raise SystemExit(main())

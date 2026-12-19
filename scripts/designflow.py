#!/usr/bin/env python3
"""Optional design sessions. Python 3.11+, standard library only."""

from pathlib import Path
import sys

# Packaged launchers use python -I and can start in another directory.
sys.path.insert(0, str(Path(__file__).resolve().parent))
from designflow.cli import main  # noqa: E402


if __name__ == "__main__":
    raise SystemExit(main())

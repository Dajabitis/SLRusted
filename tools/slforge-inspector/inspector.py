#!/usr/bin/env python3
"""Authoritative launcher for the offline SLForge Inspector.

Usage (from the repository root):

    python tools/slforge-inspector/inspector.py --fixture-dir tools/slforge-inspector/fixtures
    python tools/slforge-inspector/inspector.py --input FILE --json report.json --markdown report.md

Python 3 standard library only. No runtime import, no network, no plugin
execution. See docs/dx/inspector/README.md.
"""

import sys
from pathlib import Path

_TOOL_DIR = str(Path(__file__).resolve().parent)
if _TOOL_DIR not in sys.path:
    sys.path.insert(0, _TOOL_DIR)

from slforge_inspector.cli import main  # noqa: E402  (path bootstrap above)

if __name__ == "__main__":
    raise SystemExit(main())

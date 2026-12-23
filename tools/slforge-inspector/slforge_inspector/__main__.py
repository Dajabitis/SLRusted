"""Allow ``python -m slforge_inspector`` from the tool directory."""

import sys

from .cli import main

if __name__ == "__main__":
    sys.exit(main())

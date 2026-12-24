"""SLForge Inspector: an independent, offline inspector for SLForge data.

The package is pure Python 3 standard library. It never imports .NET runtime
assemblies, never connects to a running game/server, and never edits runtime
state. It reads synthetic NDJSON fixtures (or future offline dumps in the same
format) and renders deterministic JSON and Markdown reports.
"""

__all__ = ["__version__"]

__version__ = "1.0.0"

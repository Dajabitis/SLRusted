"""SLRusted protocol coverage audit.

Reads the locally extracted schema and world data (never committed) plus the Rust workspace
sources and produces a machine-readable coverage table. All analysis is static and read-only:
nothing here launches the game, the server or a client.

Statuses are deliberately conservative: an element counts as IMPLEMENTED only when the scanner
can point at both a codec/handler and game logic in the Rust sources. Anything the static
matcher cannot resolve stays UNKNOWN, and CLIENT_VERIFIED only comes from an explicit,
owner-maintained record in client_verified.json - never from passing tests.
"""

TOOL_VERSION = "0.1.0"
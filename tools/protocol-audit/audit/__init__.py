"""SLRusted protocol coverage audit.

Reads the locally extracted schema and world data (never committed) plus the Rust workspace
sources and produces a machine-readable coverage table. All analysis is static and read-only:
nothing here launches the game, the server or a client.

Statuses are historical textual heuristics, not proof of complete behaviour. They may miss
implementations or identify unrelated code. CLIENT_VERIFIED only comes from an explicit,
owner-maintained record in client_verified.json - never from passing tests.
"""

TOOL_VERSION = "0.2.0"

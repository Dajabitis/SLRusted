"""SLRusted version diff: compares two locally extracted data exports.

Pure structural comparison of schema.json and data/world/*.json. Nothing from the game is
executed; both inputs are directories produced by tools/schema-extract and tools/asset-extract.

Significant protocol changes (message ids, RPC hashes/payloads, SyncVar dirty layout, enum
values, asset ids, subroutine order, custom serializers) are separated from unstable metadata
(extraction-run path-id keys, record order, typetree failure counters).
"""

TOOL_VERSION = "0.2.0"

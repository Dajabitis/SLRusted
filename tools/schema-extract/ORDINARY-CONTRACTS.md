# Partial ordinary PB2 contracts

Run the offline `tools/schema-extract` executable with
`--ordinary-contracts <exact PB2 Dedicated Managed> <fresh directory>/ordinary-contracts.json`.
This mode opens only the original game and Mirror assemblies as data. It requires a matched pair
of build-27538155 Windows/Linux hashes, uses no resolver, does not execute game code, never
starts a server and never opens a Central/authentication module. It cannot emit schema.json.

The partial contract is nested under `contracts`; it is not a full runtime input. Doors and
generators are consumed in crates/sl-game/src/map.rs; decontamination in session/decontamination.rs;
canvas visibility/removal in displaykit.rs. Declared class hierarchy, SyncVar bits, the one
gameplay RPC registration, selected writer registrations and straight-line generated writer
steps come from the selected metadata. Unknown forms in this scope fail before output. This
does not certify every game's message, SyncObject, or custom serializer, native gameplay or client.

For the reproducible cross-input test:
`python tools/schema-extract/test_ordinary_contracts.py --extractor <absolute built schema-extract.dll> --linux-managed <dir> --windows-managed <dir> --scratch-root <private writable dir>`.
The test uses temporary inputs, validates source hashes and equal payloads, and rejects mixed
platforms, overwrite and the production filename. It does not need a stock game process.

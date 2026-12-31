# Game data and version matching

SLRusted's source is independent of Northwood's game distribution. To reproduce the official client's world and behavior, it expects local data obtained from your own matching, authorized Dedicated installation. **Do not commit or redistribute proprietary game data, assemblies, extracted assets, private traces, keys or player profiles.** See the [contribution rules](../CONTRIBUTING.md).

## Target and required files

Current public beta target: SCP:SL 15.0 PB2, Dedicated Steam build `27538155`, version `78f82a89`. Keep the source, binary and data tied to that version; do not reuse an older PB1 or 14.2.9 data root.

The release packager lists these required user-generated files:

| Relative path | Role |
| --- | --- |
| `data/schema/schema.json` | Message and component schema |
| `data/world/identities.json` | Network identities, object and behavior templates |
| `data/world/mapgen.json` | Authored facility and distribution definitions |
| `data/world/colliders.json` | World and connector collision geometry |
| `data/world/items.json` | Item definitions and authored behavior fields |
| `data/world/roles.json` | Role and movement definitions |
| `data/world/elevators.json` | Elevator geometry and motion metadata |

These are the packager's minimum listed inputs, not an assurance that every feature uses only these files. Additional same-build world records (such as `locker_anim.json`, seasonal data and role-specific metadata) are required for relevant features and tests. Preserve complete matching validated data; consult the startup diagnostics and targeted tests. Do not omit necessary files to manufacture a successful result.

## Extraction and local staging

The repository contains extraction tools, not extracted payloads:

- `tools/schema-extract/`: managed metadata/schema tooling. Historical scoped PB2 fragments are not complete runtime schema replacements; see [ordinary fragment scope](../tools/schema-extract/ORDINARY-FRAGMENT.md).
- `tools/asset-extract/extract.py`: Unity asset extraction, including `identities`, `colliders`, `items`, `roles` and other supported targets. The `colliders` target also refreshes map generation and associated geometry outputs.
- [Qualified batch tooling](../tools/asset-extract/BATCH-EXTRACT.md) and [private data admission](../tools/private-data-admission/README.md): staged extraction and validation procedures with explicit scope.

Use the current tool's documented argument contract. Create a new output directory outside tracked source files. For the matching local Dedicated install, the asset extractor takes the game `SCPSL_Data` directory and a private world output directory; for example, schematically:

```sh
python -I tools/asset-extract/extract.py /path/to/SCPSL_Data /path/to/private-stage/world colliders
```

Install the extractor's dependencies locally. Keep a complete authoritative matching schema and identity pair; the identities extractor needs the schema. Consult [Operations](OPERATIONS.md#2-private-data-generation) for detailed tooling and admission notes. Older reports stating that scoped inputs were incomplete describe those specific receipts, not proof that independently admitted matching data is unusable today.

## Updating an existing PB2 data set

Changes on the current beta add authored content and geometry metadata. Updating only the executable can preserve a stale map or item behavior. Generate a fresh matching data set with the updated tools, or use the appropriate version-aware enrichment tool on a separately validated exact input.

In particular:

- Surface personnel lockers use authored contents and chamber animation metadata (`mapgen.json`, `locker_anim.json`).
- Ordinary decorative connector conflicts require the new `clutter_conflicts` metadata in `colliders.json`. Without it, legacy data remains loadable but the new correction cannot identify conflicting authored decor. The current collider extractor emits the metadata for supported exact targets. The optional [enrichment tool](../tools/asset-extract/enrich_clutter_conflicts.py) can upgrade a matching validated existing collider export into a separate file:

  ```sh
  python tools/asset-extract/enrich_clutter_conflicts.py /path/to/SCPSL_Data /path/to/old/colliders.json /path/to/new/colliders.json --base-sha256 "$BASE_SHA256"
  ```

  Replace the example paths and set `BASE_SHA256` to the independently verified SHA-256 of your matching input file before running the command. This tool refuses an existing output or unexpected base hash and retains unresolved authored targets. It is not a general geometry-removal tool. Keep the original file.

Check data version, completeness, references and file hashes before installing. Keep the old data and server configuration available for rollback. Never publish your local data directory, an enrichment output, or a full private QA kit.

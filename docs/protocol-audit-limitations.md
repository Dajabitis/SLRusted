# Protocol audit: limitations of the automatic analysis

The historical `docs/protocol-coverage.md` and 0.1.0 aggregate baseline predate scanner
0.2.0. Regenerate local reports and baselines with the current scanner before comparing them.
The `IMPLEMENTED` label remains only for compatibility: it is a heuristic, not a proof of
complete behaviour. See [verification-infrastructure.md](verification-infrastructure.md).

`tools/protocol-audit` and `tools/version-diff` are static, read-only analyzers. This page
lists what they cannot prove, so nobody reads more into the numbers than is there.

## What the coverage statuses mean

- **IMPLEMENTED** — the scanner found a codec/dispatch site *and* game-logic evidence in the
  Rust sources. It does **not** mean the behaviour matches the official server byte for byte
  or tick for tick. Only the differential tests (oracle dumps, Mirror vectors) and the owner's
  client sessions establish that.
- **PARTIAL** — some evidence exists (a serializer, a handler, a template) but a required part
  is missing, e.g. a SyncVar is serialized generically but never written by game code.
- **NOT_IMPLEMENTED** — no Rust counterpart was found at all.
- **UNKNOWN** — a name matched but the matcher could not classify it. Treat as unverified.
- **CLIENT_VERIFIED** — only from `tools/protocol-audit/client_verified.json`, which the owner
  edits by hand after checking the feature in the real client. The tool never writes that file
  and never promotes an element because tests passed.

## Known blind spots

1. **Textual matching, not type checking.** The scanner resolves string constants and
   `message_id`/`function_hash` call sites with regular expressions. Indirection it cannot
   follow (a name built at runtime, a constant passed through several layers, macro-generated
   dispatch) can be missed, and coincidental nearby strings can also falsely indicate a
   codec, handler or logic. Inspect the references before trusting any verdict.
2. **Message direction is not in the schema.** `schema-extract` records every
   `NetworkMessage` struct, not who sends it. The report separates "no dispatch and no send
   path" from "server-sent" heuristically; a client-to-server message whose handler lives
   outside the recognized dispatch pattern lands in the wrong bucket.
3. **Generic template serialization counts as codec evidence.** Every prefab in
   `identities.json` is spawnable through `sl-proto`, so prefabs/rooms/scene objects show
   IMPLEMENTED for their *initial state*. Their per-tick behaviour depends on their
   behaviours' rows, which are graded separately. A spawned object with wrong runtime
   behaviour can still show a green prefab row.
4. **SyncVar "logic" is name-based.** `sync_var_index("Name")` anywhere in `src` counts as
   logic for every behaviour declaring a SyncVar of that name (`Info`, `State`...). Names
   shared across classes overstate coverage; the per-element `rust_refs` show what matched.
5. **Damage handlers are not enumerated by the schema.** The list comes from `damage.rs` doc
   references, RPC signatures and the writers table. A handler class never mentioned in Rust
   and never appearing in an RPC signature is invisible to the audit. The real source of
   truth is `DamageHandlers.DefinedConstructors` in the decompiled code.
6. **Subroutine coverage is per (role, script).** The SyncIndex comes from `roles.json`
   order; holiday role variants with the same role id are deduplicated. A subroutine handled
   by generic code without naming its class is not matched.
7. **Enums: only named constants and quoted names match.** Code using raw numbers (against
   the repo rules, but it happens) or `schema.enum_value` with a computed string is invisible.
   346 of 357 enums show NOT_IMPLEMENTED mostly because nothing needs to name them — an enum
   the server never touches is legitimately unused, not a compatibility gap.
8. **Unit/wire test attribution is textual.** A test file mentioning the element's name (or
   its handler function) counts. Shared helpers can attribute a test to more elements than it
   really exercises; conversely a test using only numeric ids is not attributed.
9. **`check` gates counts, not correctness.** A refactor that moves logic between modules can
   change the counts without changing behaviour, and vice versa.

## Version diff limitations

- Compares **extracted data**, not binaries. A change confined to method bodies (same fields,
  same writers, same hashes) is invisible; only a schema/asset re-extraction after a game
  update reveals protocol changes, and gameplay-logic changes need decompilation diffs.
- Room keys in `mapgen.json`/`colliders.json` are path ids from the extraction run. Unique
  prefab names are matched across exports; ambiguous names retain their path ids and can
  produce additions/removals when an extraction changes those ids. Review these manually.
- Collider comparison rounds floats to 4 decimal places; sub-millimeter geometry drift is
  ignored on purpose. All collider fields are compared, including potentially unstable
  metadata, which can produce false positives across extraction runs.
- Animation checks cover only data present in both exports. The default asset extractor does
  not produce `locker_anim.json`, and arbitrary Unity animation data is not covered.
- `world_manifest.json` typetree failure counters and atlas exports are not compared (NOISE).
- The diff cannot know which Rust module *actually* breaks; `rust_modules` is an impact hint
  per area, not a call-graph analysis.

## Legal

Both tools read game-derived data locally and never copy it into the repository. The coverage
JSON, CSV, exports and reports must remain private. The historical aggregate baseline is
obsolete; use a local baseline from the current scanner. Invented synthetic fixtures can be
committed. The Central Server master key is stripped from the schema before any report is built.

# fixture_guard (test-only)

This directory is **test support only**. It is not production fixture/admission
code, is not part of the server's load path, and does **not** make the
Parity 49-HOLD A-admission decision. It exists so tests state their dataset
intent and fail closed when a root does not match that intent.

## Layout

- `mod.rs` — minimal helper included by ordinary fixture-backed tests. It exposes
  only `missing`, so tests that do not admit a dataset do not compile admission
  API.
- `admission.rs` — public test-support API for the full fail-closed admission
  helper. The four admission targets (`fixture_admission`,
  `pb2_historical_fixtures`, `pb2_room_commands`, `pb2_shotgun_contracts`)
  include it explicitly as `pub mod fixture_guard`. It re-exports the same
  `missing` helper and only the documented admission API below; the
  implementation stays in a private module.
- `admission_core.rs` — the shared implementation of the admission helper. It is
  included privately by `admission.rs`; it is not a separate public module.
- `missing.rs` — the single shared implementation of the legacy absence helper.
- `profiles/` — committed, non-data admission pins.

## What it admits

- `PB1-historical`: the historical fixture set used by existing tests. The PB1
  pins live in `profiles/pb1-historical.json`.
- `PB2`: the local diagnostic candidate for version `78f82a89` / Steam build
  `27538155`. The pins live in `profiles/pb2-local-27538155.json`.

PB2 is **diagnostic-only**. Its receipt declares
`independent_pair_admission:false` and `redistributable:false`, so a `PB2`
`FixtureRoot` means "local diagnostic smoke data may be read"; it is never
authoritative FullParity admission, and it is not an independent second
admission of the candidate. `Dataset::Pb2.admission_basis()` and
`FixtureRoot::admission_basis()` return that basis explicitly.

The A (schema + identities) admission remains a separate, blocked decision.
Nothing here creates admission authority or relaxes a gate.

## API

The full admission module (`admission.rs`) exposes:

```rust
let root = fixture_guard::require_pb1("SLRUSTED_TEST_DATA");
let items = root.join("world/items.json");
```

- `require_pb1(env_var)` / `require_pb2(env_var)` — fail-closed (panic) admission
  for a root named by an explicit environment variable.
- `try_admit(dataset, env_var)` — the same check with a typed error.
- `admit_root(dataset, root)` — fail-closed admission for a root already in hand.
- `try_admit_with_lookup(dataset, env_var, lookup)` — pure environment lookup for
  tests; no process-wide environment mutation is required.
- `missing(input)` — legacy optional-absence skip, still gated by
  `SLRUSTED_STRICT_FIXTURES=1`; it never reports a PASS and is not admission.
  It is shared from `missing.rs` and is also the only item exposed by the minimal
  `fixture_guard` module (`mod.rs`).

Every call revalidates the profile. There is no success cache and no implicit
`../../data` fallback. Admission rejects:

1. missing/empty environment and missing roots,
2. the implicit `../../data` root,
3. malformed profiles or a version/build that is not exactly the expected one,
   including builds that would need a lossy `u64 -> u32` truncation,
4. absolute and traversal pin names, and pinned files that resolve through a
   symlink/reparse point outside the root,
5. the other dataset's schema (dataset cross),
6. missing files, size mismatches, and SHA-256 mismatches.

Pinned paths are checked before access, and the helper reads only pinned files
after every identity check has passed.

## Dependencies

Hashing in the full admission helper uses the workspace `sha2` dependency (no
handwritten SHA-256); targets that include `admission.rs` rely on that
dev-dependency. The minimal helper (`mod.rs` / `missing.rs`) uses only `std`.
The full helper also uses the workspace `serde_json`.

## Controls

`crates/sl-game/tests/fixture_admission.rs` contains the controls. It builds
fresh unique temp roots with `create_dir` (fail-if-exists) and removes only
verified-owned canonical temp paths in `Drop`; it never writes process-wide
environment variables. Corrupt/missing/cross/no-cache controls use synthetic
profiles passed through the same admission path as production
(`admit_root`), while implicit-root and production-profile controls call
`admit_root` directly. The target includes `admission.rs`. The symlink/reparse
control is `cfg(Unix)` and has not run on Windows; a Linux run is required for
that control to execute.

## Status

The corrected-SHA HOLD release is pending Lead/QA review. Bulk retargeting of
test data roots is intentionally **not** applied by this helper commit; the
separate proposed retarget list stays on hold.

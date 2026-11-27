# Release process

SLRusted releases are built and packaged **locally** by the owner. Nothing is published
automatically, and no binary or closed game file is uploaded anywhere by the tooling.

## What a release contains

- The `slrusted` release binary for one OS/architecture.
- `README.md`, `AGENTS.md`, license, and the operational docs (`release-process.md`,
  `resource-limits.md`, `observability.md`).
- `BUILD-INFO.txt`: package version, source Git commit and source timestamp, build method,
  OS/arch, Rust version, and the binary's SHA-256.
- `REQUIRED-LOCAL-FILES.txt`: the list of files the user must generate locally from their own
  game copy (schema, identities, mapgen, colliders, items, roles, elevators). These are **not**
  shipped.
- `CHANGELOG.md` when present.
- A `.sha256` checksum file next to the archive.

## What a release never contains

- Anything under `data/` (the network schema, extracted assets, item templates, oracle dumps).
- The Central Server master key or any cached token key (`schema.json` carries the master key;
  `data/cache/central_token_key.json` is the cached key).
- Local configuration (`slrusted.toml`) or the Remote Admin app folder (`AppData/`).

The packaging script stages only an explicit file list, rejects forbidden paths and names,
rejects symbolic links, and scans staged text files for PEM private keys. It does not prove
the contents or provenance of an arbitrary binary supplied with `--skip-build`.

## Build and package

```sh
# From the repository root, on a clean checkout of the commit you want to release:
python -I tools/release/package.py            # builds release, then packages into dist/
python -I tools/release/package.py --skip-build   # reuse an explicitly unverified binary
python -I tools/release/tests/test_package.py     # synthetic packaging regression tests
```

The script refuses a dirty working tree, a changed HEAD, output under a `data` directory, and
overwriting an existing archive or checksum. The default path builds with `cargo --locked`.
`--skip-build` records `existing_binary_unverified`: the recorded commit describes the clean
source tree, and does **not** prove which source produced the reused binary. A clean Cargo
build is stronger evidence, but the binary does not carry a verifiable source attestation.

Archive entries use a fixed order, permissions and timestamp from `SOURCE_DATE_EPOCH`, or
the Git commit timestamp when that variable is absent. Given identical staged file bytes,
binary, source metadata, Python and compression library, repeated runs produce the same ZIP
and checksum in separate output directories. This is archive reproducibility; it does not
establish that independently compiled Rust binaries or different OS checkouts are identical.
On 2026-11-27, two local runs using the same reused binary produced byte-identical archives;
that binary's source provenance and independent compilation reproducibility were not verified.

## Cross-platform builds

The CI matrix (`.github/workflows/ci.yml`) is configured to build and test on `ubuntu-latest` and
`windows-latest` with the pinned toolchain (`rust-toolchain.toml`). It runs `cargo fmt --check`,
`cargo clippy -D warnings`, `cargo build --release -p slrusted` and `cargo test --workspace`.
Asset-dependent tests **skip** in CI because the closed assets are never present; they are run
locally by the owner (see below). CI tests the packaging logic with invented files and uploads
the toolchain version and synthetic reports; it does not upload the packaged server binary.

To produce both platform archives, run the packaging script on each OS (or in each CI runner
as a manual, owner-triggered step). The script names archives
`slrusted-<version>-<os>-<arch>-<commit12>.zip`.

## Asset-dependent tests (local only)

These need `data/` generated from your own game copy and are **not** run in CI:

- `mirror-proto` schema hash cross-checks (`data/schema/schema.json`).
- `sl-mapgen` oracle map / structure / pickup / hazard comparisons (`data/oracle*/`).
- `sl-world` item template comparison, `sl-proto` template serialization (`data/oracle-spawns/`).
- `sl-game` facility, spawn, hitbox and physics comparisons.

Generate the data per the README ("Generating local data"), then `cargo test --workspace`.
If a test reports stale data, regenerate the named file with the extractor and re-run.

## Linux note

The Linux CI job has not been executed in the verification worktree. Any test that requires a
local Northwood component (e.g. the real-game LiteNetLib interop harness, which needs the
game's DLLs via dotnet) is optional and skips when that component is absent; CI does not
fake its success. The interop harness can be exercised locally when the owner's harness is built.

## Publishing

The owner reviews `dist/`, verifies the checksum and `BUILD-INFO.txt`, and publishes manually.
The tooling never pushes, uploads, or creates a release on its own.

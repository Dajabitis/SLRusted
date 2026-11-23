# Release process

SLRusted releases are built and packaged **locally** by the owner. Nothing is published
automatically, and no binary or closed game file is uploaded anywhere by the tooling.

## What a release contains

- The `slrusted` release binary for one OS/architecture.
- `README.md`, `AGENTS.md`, license, and the operational docs (`release-process.md`,
  `resource-limits.md`, `observability.md`).
- `BUILD-INFO.txt`: package version, **Git commit**, build timestamp (UTC), OS/arch, Rust
  version, and the binary's SHA-256.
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

The packaging script enforces this: it refuses to write an archive if any forbidden path or
file is staged, and it scans text files for an accidental PEM private key.

## Build and package

```sh
# From the repository root, on a clean checkout of the commit you want to release:
python tools/release/package.py            # builds release, then packages into dist/
python tools/release/package.py --skip-build   # reuse a known-current target/release
```

The script records the current Git HEAD in `BUILD-INFO.txt` and warns if the working tree is
dirty. **Verify the binary matches the intended commit**: build from a clean checkout of that
commit (the script does not embed the commit in the binary, so a clean build is the guarantee).

## Cross-platform builds

The CI matrix (`.github/workflows/ci.yml`) builds and tests on `ubuntu-latest` and
`windows-latest` with the pinned toolchain (`rust-toolchain.toml`). It runs `cargo fmt --check`,
`cargo clippy -D warnings`, `cargo build --release -p slrusted` and `cargo test --workspace`.
Asset-dependent tests **skip** in CI because the closed assets are never present; they are run
locally by the owner (see below). CI uploads the toolchain version per platform as an artifact.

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

The server builds and its non-asset tests pass on Linux. Any test that genuinely requires a
local Northwood component (e.g. the real-game LiteNetLib interop harness, which needs the
game's DLLs via dotnet) is optional and skips when that component is absent; CI does not
fake its success. The interop harness is exercised on the owner's Windows machine.

## Publishing

The owner reviews `dist/`, verifies the checksum and `BUILD-INFO.txt`, and publishes manually.
The tooling never pushes, uploads, or creates a release on its own.
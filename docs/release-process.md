# Alpha release process

Build from a clean Git checkout using the pinned Rust toolchain. Use a single
Cargo target per platform. Windows builds target `x86_64-pc-windows-msvc`.
Linux builds target `x86_64-unknown-linux-gnu` on Ubuntu 24.04.

## Validation

```sh
cargo fmt --all -- --check
git diff --check
cargo clippy --locked --workspace --all-targets --jobs 2 -- -D warnings
cargo test --locked --workspace --jobs 1
python -I tools/release/tests/test_package.py
cargo build --locked --release -p slrusted --jobs 2
```

Set `SLRUSTED_TEST_DATA` to the private game extraction. Run the six private
scenarios documented in the final parity report. Exercise console quit and,
on Linux, SIGTERM and SIGINT. Inspect the ELF with `file`, `ldd` and
`readelf --version-info`. The original-client checklist is a separate step.

Windows and Linux CI validate the workspace and a native executable with
synthetic or public fixtures. The private bot scenarios and data-dependent tests
require local execution. Record skips and exact platform and command results.

## Package and verify

On each native host:

```sh
python -I tools/release/package.py
python -I tools/release/verify.py smoke dist/ARCHIVE dist/PLATFORM.json --data /path/to/private/data
```

Packaging uses the configured Cargo target and checks the binary's embedded
version and commit. It writes one native ZIP or tar.gz and a platform manifest.
The explicit allowlist includes the binary, installation instructions, loopback
configuration, launchers, licensing notices and a binary checksum. Keep game
data, cached keys, actual configuration, plugin builds and QA logs outside the
archive. The `--skip-build` option produces an unverified archive for local use.

`verify.py smoke` validates the archive composition and runs the extracted
binary. With local data it also waits for an offline facility, a loopback UDP
bind and a clean shutdown. Use `--shutdown SIGTERM` or `--shutdown SIGINT`
for the Linux signal paths.

Collect both archives and sidecar JSON files in one directory and run:

```sh
python -I tools/release/verify.py combine dist --version 0.1.0-alpha.2 --commit "$(git rev-parse HEAD)"
```

This creates `SHA256SUMS.txt` and the aggregate `release-manifest.json`.
Archive order, mode and timestamps are normalized. Byte-for-byte reproduction
also requires matching binary, staging bytes, Python and compression library.

## Publish

Keep the integration branch and previous baselines. Review the history and each
archive for accidental secrets or protected game files. After both private
platform gates pass, merge the checked revision into main and create an annotated
version tag. Push main and the specific tag normally.

The tag workflow rebuilds both native packages, verifies them and prepares an
unpublished prerelease draft. Confirm the draft artifacts match the tested source
and validate their hashes before publication. Use the exact validated local
artifacts if they differ from the runner builds. Keep the release marked as a
prerelease and retain the repository's existing visibility.

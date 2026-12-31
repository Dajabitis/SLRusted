# Getting started with SLRusted

This guide is for a **local beta test**. It does not configure a public production server. The current target is SCP:SL 15.0 PB2, Dedicated build `27538155` / version `78f82a89`; a different game version may be incompatible even if the server starts.

## 1. Choose a build

Use a verified Windows x86-64 or Linux x86-64 release archive, or build the current `beta` source. The [GitHub releases page](https://github.com/klo344343/SLRusted/releases) contains artifacts tied to specific commits. A release manifest should identify the exact source SHA, target and hashes. An archive from an earlier commit does not contain later beta fixes.

For source builds, clone the complete repository and select the `beta` branch:

```sh
git clone --branch beta https://github.com/klo344343/SLRusted.git
cd SLRusted
cargo build --locked --release -p slrusted --jobs 2
```

Requirements for building:

- Rust and a compatible native C/C++ linker/toolchain. `rust-toolchain.toml` pins the Rust compiler; do not arbitrarily change it to work around an incomplete checkout.
- For managed SLForge tools and plugins, the matching .NET SDK and runtime, as described in [SLForge](../slforge/README.md). The current host uses .NET 8; it is retained for compatibility qualification and is not a new long-term supported runtime claim. The managed host is optional for Rust-only local testing.
- For local game data extraction, the matching Dedicated installation and extraction dependencies described in [Game data](DATA.md).

On Windows the Cargo output is `target/release/slrusted.exe`; on Linux it is `target/release/slrusted`. If you set `CARGO_TARGET_DIR`, use that path instead. A source build alone is not a complete packaged server. For package contents and launchers, see the [archive installation instructions](../tools/release/assets/INSTALLATION.md).

Linux system-library requirements depend on the artifact's build target. In particular, the milestone's native Ubuntu 22.04 build requires glibc 2.35; do not run it on an older glibc system. Check the target manifest or build for the intended distribution.

## 2. Supply matching game data

Read [Game data](DATA.md). Stage a complete, verified local data directory before launching. The data must contain the admitted schema, identities and world records corresponding to the same target build. Never copy a partial extractor report into a live data directory or mix PB1, 14.2.9 and PB2 data.

Release archives deliberately omit proprietary game files. If you have not obtained and validated the data, stop here; the server cannot be made ready by inventing missing definitions.

## 3. Create a local profile

In the server working directory, create `slrusted.toml` with an **explicit local-only** profile:

```toml
[network]
bind = "127.0.0.1"
port = 7777
online = false
tickrate = 120

[world]
data = "data"

[central_server]
listing = false
refresh_keys = false

[slforge]
enabled = false
```

If you use an archive with a properly installed SLForge host, its example configuration may enable the managed host; follow the archive's instructions and use the matching managed runtime. An explicit `--config` path must already exist. Keep all secrets and profile files private.

## 4. Start and stop the server

Run from the chosen working directory, adjusting the executable path to match the package or Cargo target. For a packaged executable beside `slrusted.toml`:

**Windows (PowerShell):**

```powershell
.\slrusted.exe --version
.\slrusted.exe --offline --bind 127.0.0.1 --port 7777 --config slrusted.toml --data data -appdatapath AppData
```

**Linux:**

```sh
./slrusted --version
./slrusted --offline --bind 127.0.0.1 --port 7777 --config slrusted.toml --data data -appdatapath AppData
```

The example uses a dedicated local `AppData` directory to keep the test profile isolated. Keep its configuration and logs out of the repository. Connect the matching original client via direct connect to `127.0.0.1:7777`. Use the same game build and confirm the server's actual version before reporting a test result.

To stop the server, enter `quit` in the server console. On Linux, SIGINT (Ctrl+C) and SIGTERM use the same graceful stop path. On Windows, Ctrl+C and Ctrl+Break are handled; closing the console allows a bounded best-effort graceful stop. A forced process kill cannot guarantee any client notification. The current shutdown path sends `ServerShuttingDown` to ready clients rather than a round-restart notice.

## 5. Next steps and troubleshooting

- **Wrong/missing data:** check the binary revision, game build, all required files and the startup diagnostic. Do not mix versions to get past a failing check.
- **Port already in use:** stop the other local test server normally, or choose another unused local UDP port and use it in the client. Never terminate unrelated processes.
- **Managed host fails to start:** check the matching SLForge host artifacts, system/runtime dependencies, SDK/host revision and configuration. See [SLForge installation](../tools/release/assets/INSTALLATION.md#included-slforge-managed-runtime).
- **Client behavior differs:** follow [Compatibility](COMPATIBILITY.md), compare with the matching original Dedicated if possible, and report a safe ordinary-gameplay repro using the [bug report template](../.github/ISSUE_TEMPLATE/bug_report.yml).
- **Public hosting:** do not enable public listing or Central connectivity just because a local connection succeeds. Follow [Operations](OPERATIONS.md#pb2-online-mode) and applicable authorization and server guidelines.

The 120 TPS setting is a requested tick rate, not a performance guarantee. Do not use a single local result as a load or production certification.

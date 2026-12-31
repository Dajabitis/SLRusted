# Operator deployment checklist

This guide applies to the testing branch and assumes you have already completed [Getting started](GETTING_STARTED.md). It is not a production-readiness guarantee or a substitute for Northwood's applicable server guidelines.

## Before an installation or upgrade

- Select the exact server revision and supported game build. Verify the archive hash, binary `--version`, target platform and system-library requirements. Keep the old binary and matching data/profile available for rollback.
- Prepare validated, same-build local data using [Game data](DATA.md). An upgrade cannot assume existing extracted data is current; connector clutter and authored Surface locker metadata are examples of changed inputs.
- Preserve the local configuration, ban/allowlist state and plugin directories privately. Use a fresh working directory and an explicit application-data path for acceptance tests. Do not copy test accounts or credentials into distributable packages.
- Review the [example configuration](../tools/release/assets/slrusted.example.toml). For a clean beta test, keep offline mode, loopback binding, public listing and Central key refresh disabled. If enabling SLForge, use the matching managed host/SDK and only trusted plugins.

## Windows

Use the verified Windows x86-64 binary and matching runtime. Run the package launcher or [local command](GETTING_STARTED.md#4-start-and-stop-the-server). Start and stop it as the intended operator; use a separate profile for a new build and avoid killing unrelated processes. The console `quit` command is the preferred ordinary stop. Ctrl+C/Ctrl+Break are also handled; closing a console window is best effort, and a hard kill may never notify clients.

## Linux

Use an x86-64 binary built for the target system's glibc and library requirements. The current native Jammy qualification requires glibc 2.35; an older Linux distribution needs its own compatible artifact. Set the executable bit if the archive did not preserve it, and verify `./slrusted --version`.

For supervised local/service use, the repository provides a [sample systemd unit](../tools/release/assets/slrusted.service). It is an example, not an installer. Review service account, working directory, configuration and app-data paths, permissions, and loopback-only arguments before installing it; do not copy it unmodified into an unrelated system. Use the service manager's normal stop request (SIGTERM) or the server console's `quit`, not a forced kill. A graceful stop notifies ready clients and then closes transport; delivery is best effort under forced termination or failure.

## Acceptance and rollout

1. Start locally with the matching original client; confirm map loads, ordinary movement, inventory, round transitions and shutdown on the intended OS.
2. Test the specific regressions addressed by the update and any plugins you rely on. Record actual results, skipped cases and the exact source/data revisions.
3. Check memory/CPU, tick intervals and latency under a controlled representative workload before considering larger-scale use. An average TPS figure alone does not establish confidence.
4. If using authorized Online Mode, follow [Operations](OPERATIONS.md#pb2-online-mode) and applicable official verification and global ban requirements. Public listing is a separate operator decision; local gameplay success is not authorization.
5. Roll back to the last known working **matching** binary, data and SDK set if acceptance fails. Do not combine old runtime templates, new executables and obsolete plugins to work around an error.

## Logs and support

Keep server logs and profiles private. When reporting ordinary bugs, provide a minimal sanitized excerpt, the source SHA, game build, platform and whether the same behavior is reproducible in vanilla. See [Contributing](../CONTRIBUTING.md) and [Security](../SECURITY.md) for reporting paths.

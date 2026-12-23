# Linux DX gate — static preparation

**Status: PREPARED, NOT RUN.** All accepted DX build and test evidence remains
Windows-only. No Linux DX gate was executed, no Linux `.NET` build was performed,
and no game or server was launched. The Linux DX gate is **pending**; this note
and its runner are static preparation only.

## Prepared runner

[`slforge/tests/DxLinuxGate/run-linux-dx-gate.sh`](../../../slforge/tests/DxLinuxGate/run-linux-dx-gate.sh)
is a future Unix gate. It must not run in a static-only phase because it performs
real builds and tests.

From the `SLForge-DX` repository root:

```bash
bash slforge/tests/DxLinuxGate/run-linux-dx-gate.sh
```

An optional argument names a new, empty work directory for the generated inputs
(for example `/tmp/qdx-linux-gate-1`); without it the runner creates a fresh
temporary directory. Nothing is deleted, and every heavy command must exit 0.

Prerequisites: Bash, Python 3 (standard library only), the .NET 8 SDK, and
`mktemp`. `PYTHON_BIN` and `DOTNET_BIN` can override `python3` and `dotnet`.
PowerShell is not required. The runner never starts the game client or a server.

| Stage | What the future gate runs |
|---|---|
| 1 | CLI stdlib tests: `python3 -B -m unittest discover -s tools/slforge-cli/tests` |
| 2 | Inspector stdlib tests: `python3 -B -I -m unittest discover -s tools/slforge-inspector/tests -t tools/slforge-inspector` |
| 3 | DX static contract checks: `python3 -I tools/dx-acceptance/check_dx.py` |
| 4 | Analyzer .NET tests: `dotnet test slforge/analyzers/SLForge.Analyzers.Tests/SLForge.Analyzers.Tests.csproj -c Release` |
| 5 | Generate and build each of the eight `ready` templates from the CLI, including a fresh `qdx07.hello-world` generated plugin |
| 6 | Extract `plugin.json` and the entry DLL from that fresh hello-world build, pin both by SHA-256, build the host witness and run it for load, managed reload and unload |

The runner stops on the first failure. A green stage 6 prints
`QDX07_HOST_WITNESS_OK ...`; that would be new Linux runtime evidence for the
managed host path only, not completion of Q-DX-07 as a whole.

## Windows-only today / Linux-pending

| Area | Accepted today | Linux status |
|---|---|---|
| CLI tests (Q-DX-02) | Windows: 58 tests, 56 passed, 2 Windows symlink skips | **PENDING** — stage 1; no Linux result |
| Inspector tests (Q-DX-11) | Windows: 64/64 | **PENDING** — stage 2; no Linux result |
| Static DX contract (Q-DX-08) | Windows: 538 passed | **PENDING** — stage 3; no Linux result |
| Analyzer tests (Q-DX-03) | Windows: 17/17 | **PENDING** — stage 4; no Linux result |
| Ready templates (Q-DX-04) | Windows: 8/8 generated and built | **PENDING** — stage 5; no Linux result |
| Q-DX-07 host witness | Not run on any OS; Windows PowerShell runner prepared under `slforge/tests/GeneratedPluginHostWitness` | **PENDING** — stage 6 adds the bash path; no Linux result |
| Q-DX-05 `SLForge.Testing` build | Windows: build only | Not included in this runner; Linux pending |
| Q-DX-06 `.sfpkg` validate/pack | Windows | Not included in this runner; Linux pending |

The accepted logs use Windows worktree paths and Windows runners. The existing
Windows host-witness runner is
[`slforge/tests/GeneratedPluginHostWitness/run-sample.ps1`](../../../slforge/tests/GeneratedPluginHostWitness/run-sample.ps1);
it is not used by the Linux runner. The Linux gate generates its own inputs and
does not reuse `_dx-qdx-scratch` or any Windows build output. The Q-DX-06
scratch artifact is not a Linux gate input.

## Limits

- The Linux runner is source-only preparation and has not been executed. Its
  stage commands are the recorded Windows commands with Linux path syntax; they
  do not constitute Linux validation.
- No Linux-specific game, native service, NextGen registration, native
  AfterDamage or `.sfpkg` loading behavior is exercised.
- Windows accepted evidence must not be relabeled as Linux evidence. A Linux
  gate needs its own recorded logs and verdict, with Python/.NET/OS versions,
  counts and failures.
- The two symlink tests skipped on unprivileged Windows may run on Linux; record
  them separately if they are still skipped for any reason.
- Q-DX-07 and Linux DX remain **NOT RUN / PENDING** until the appropriate runtime
  gate is approved, executed and recorded. This preparation does not close them.

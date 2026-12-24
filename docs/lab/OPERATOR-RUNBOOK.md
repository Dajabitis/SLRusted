# Stage 6 lab — operator runbook

> **Current status:** authoring only. No lab build, server start, test run or
> benchmark has been executed. The Lead has not recorded a released Sem slot.
> Until then, only `scripts/verify-static.ps1` and the harness `--dry-run` are
> permitted.

All server and client traffic stays on loopback. No commit, push, merge or
release is part of a lab run.

## 1. Preconditions

- Lead authorization recorded with the exact release window and the Sem slot.
- A matching local server build (`slrusted.exe`) and its native/NextGen host
  installation. The lab does **not** launch a generic `.NET` host and cannot use
  `GameHost.ForTests` (internal; see API-COVERAGE G1).
- .NET 8 SDK for the guarded build; Python 3.9+ for the console driver.
- A configured sidecar plugin root, for example
  `<AppData>/SLForge/plugins/7777/`. The local install's configuration determines
  the real root; do not guess it.
- The `slforge` operator commands (`load`, `list`, `info`, `reload`, `unload`)
  are available in the server console.
- For client steps: a stock client that can connect to `127.0.0.1:7777`. Do not
  use a public-network endpoint.

Confirm the root and the matching host/SDK build before building the lab. Do not
copy the SDK DLL into a package.

## 2. Static checks (safe now)

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File `
  slforge/lab/scripts/verify-static.ps1

python slforge/lab/harness/run-lab-operator.py --dry-run --scenario LAB-BUS-01
```

Expected: static checks passed; the dry-run starts no process.

## 3. Build and stage (only after authorization)

```powershell
powershell -NoProfile -File slforge/lab/scripts/build-lab.ps1 -AuthorizeHeavyBuild
powershell -NoProfile -File slforge/lab/scripts/stage-lab.ps1
```

`build-lab.ps1` refuses unless `-AuthorizeHeavyBuild` is passed. It compiles the
contract and each C# plugin (plus Rust only with `-IncludeRust`). The Rust
participant is statically linked and is not an `slforge load` package.

`stage-lab.ps1` writes `slforge/lab/dist/packages`. Each sidecar folder carries:

- its entry DLL (and PDB if built);
- `plugin.json`;
- for the two bus plugins, `SLForge.Lab.Contracts.dll`;
- for `DamageController`, `SLForge.NextGen.Runtime.dll` and
  `SLForge.NextGen.Contracts.dll`.

Verify that each staged folder contains no `SLForge.SDK.dll`.

## 4. Install packages

Copy the **contents** of `dist/packages/*` into the configured plugin root. For
example:

```powershell
$root = '<AppData>\SLForge\plugins\7777'
Copy-Item 'slforge\lab\dist\packages\*' -Destination $root -Recurse -Force
```

The packages are flat sidecars: manifest and DLL are siblings. Keep the package
folder names consistent with the `slforge load <package>` names in the scenarios.

`CustomItemsCompetitor` is installed with the rest but is loaded only in
`LAB-ITEMS-01`. It is a conflict fixture, not one of the ten required plugins.

## 5. Start the server

From the server's working directory:

```powershell
.\slrusted.exe --offline --bind 127.0.0.1 --port 7777 --tickrate 120 `
  --config slrusted.toml --data data -appdatapath AppData
```

The lab harness uses this shape and refuses a non-loopback `--bind`. Wait until
the server is listening before loading packages.

## 6. Run scenarios

The scenarios are in
[`scenarios/lab-scenarios.json`](../../slforge/lab/scenarios/lab-scenarios.json).
They are specifications; the expected text is guidance and the actual server
log is the evidence.

### Console-only scenarios

```powershell
python slforge/lab/harness/run-lab-operator.py `
  --server .\slrusted.exe --workdir . `
  --scenario LAB-BUS-01 --authorize-heavy-run
```

By default the driver first loads the eleven non-conflict lab packages (ten
required + consumer). `LAB-LOAD-01` skips that bootstrap and loads packages from
an empty roster. Use `--skip-client` to continue past client-dependent steps
(they are recorded as SKIPPED; such a run is not full acceptance). Without that
flag the driver pauses for the operator to perform the client step.

If console redirection or server timing misbehaves, run the same commands
manually from the server console. The scenario file is the source of truth.

### Client-assisted scenarios

`LAB-CANCEL-01`, `LAB-NEXTGEN-01`, `LAB-ROLES-01`, `LAB-ITEMS-01` and
`LAB-FAULT-02` need one living client on loopback. Keep the server running, use
the client, and issue console commands from the same server console. Record the
outcome of each expectation.

## 7. What each scenario proves

| Scenario | Main evidence |
| --- | --- |
| `LAB-LOAD-01` | Ten required plugins and the consumer load through the public loader, preserving host stability |
| `LAB-BUS-01` | Shared `ILabBus` resolves only through the declared dependency; provider retirement drops the registration; reload re-creates the service |
| `LAB-CANCEL-01` | `Hurting` scaling/cancellation and rollback after a throwing staged callback |
| `LAB-NEXTGEN-01` | Public `INextGenPluginRegistration.RegisterBeforeDamage` is used once per generation when available |
| `LAB-ROUND-01` | Round event observation and owner-queued round/wave actions |
| `LAB-ROLES-01` | Role validation, queued role change, `RoleChanged` observation |
| `LAB-WORLD-01` | Owned primitive spawn/destroy, invalid-coordinate refusal, generation sweep on reload |
| `LAB-ITEMS-01` | Custom item registration/use; duplicate type registration is contained; first plugin stays healthy |
| `LAB-STRESS-01` | Timers, owner queue, background cancellation and `OnDisabled` cleanup across reload/unload |
| `LAB-FAULT-01` | Command, owner-drain and timer exceptions are contained; plugin still responds |
| `LAB-FAULT-02` | Throwing OnDisabled still retires; throwing Joined handler is contained and does not block other subscribers |
| `LAB-UNLOAD-01` | Dependency-ordered unload and no live lab commands after retirement |

## 8. Evidence to capture

1. `git rev-parse HEAD` for this worktree and the DX checkout, plus `git status`.
2. The build output, including the selected configuration and any warnings.
3. Hashes of the staged entry DLLs and the declared shared assemblies.
4. The server command line, server start/stop log, and the plugin list after each
   load/unload.
5. Full logs from every scenario, including `lab.*` enable/disable and
   `lab fault injected` lines.
6. NextGen availability as printed by `lab-damage-status`.
7. The explicit list of client steps performed and their result.
8. Any expectation that did not match, especially duplicate custom-item
   registration, dependency-ordered unload or disabled-plugin fault retirement.

Do not summarize a timed-out or partially run scenario as passed.

## 9. Stop and cleanup

- Use the console `quit` command or the driver's shutdown (`quit`, then its
  timeout).
- Unload the consumer before the bus provider; unload dependents before
  providers.
- Record stale marker/custom item observations after reload; do not try to reuse
  old handles.
- Leave the generated `dist/` artifacts out of commits unless the Lead asks for
  them. Do not commit benchmark/test logs by default.

# Lifecycle benchmarks

Status: **NOT RUN**. Evidence state: **STATIC VERIFIED (not built)**. Pair verdict: **NOT COMPARABLE**.

This package prepares the B-04 lifecycle cells and the evidence that the legacy and NextGen
lanes do not currently expose the same lifecycle operation. No benchmark number has been
produced, and none may be inferred from this directory.

## Files

| File | Purpose |
| --- | --- |
| `scenarios.json` | Seven fixed lifecycle cases across load, reload, unload, repeated cycles, resource release and leak checks. Every case is `NOT RUN` and `NOT COMPARABLE`. |
| `SLForge.Benchmarks.Lifecycle/` | Standalone .NET 10 console harness. No NuGet packages and no benchmark framework. |
| `SLForge.Benchmarks.Lifecycle/Program.cs` | CLI parser and NOT RUN result envelope writer. |
| `SLForge.Benchmarks.Lifecycle/Targets.cs` | Compile-time references to the real production lifecycle types named by the cases. |

## Why every pair is NOT COMPARABLE

The two lanes do real lifecycle work, but not the same work.

| Case family | Legacy lane (real target) | NextGen lane (real target) | Gap |
| --- | --- | --- | --- |
| load | `SLForge.Host.Loader.PluginManager<Plugin>.Load` with `SLForge.Host.Game.ManagedNotificationSession.Bind` | `SLForge.NextGen.Runtime.Lifecycle.PluginGeneration.Enable()` | NextGen has no managed plugin image, assembly load context or entry-type activation. |
| reload | `PluginManager<Plugin>.Reload` | none | NextGen has no reload API; enable-after-unload is a different operation and is not substituted. |
| unload | `PluginManager<Plugin>.Unload` | `PluginGeneration.TryUnload(Action?)` | Legacy unload also tears down SDK state and unloads the collectible assembly context. |
| repeated cycles | `Load` then `Unload` | `Enable` then `TryUnload` | Each cycle includes a managed plugin load in the legacy lane only. |
| resource release | session retirement over SDK-owned registrations | `GenerationLeaseRegistry` revocation through `TryUnload` | Cleanup contracts and owned resource types differ. |
| leak check | collectible assembly-context and instance retention after unload | lease/revocation and generation-object retention after unload | Only NextGen ownership state and generation-owned objects can be observed; there is no plugin assembly to retain. |

Evidence locations:

- `slforge/greenfield/SLForge.Host.Loader/PluginManager.cs:61-160,296-323` — public `Load`, `Reload`,
  `Unload`, retirement and assembly-context ownership.
- `slforge/greenfield/SLForge.Host.Game/Runtime/ManagedNotificationSession.cs:42-181` — real
  plugin activation, `OnEnabled`/`OnDisabled` and SDK-owned registration cleanup.
- `slforge/nextgen/SLForge.NextGen.Runtime/Lifecycle/PluginGeneration.cs:225-253,451-495` —
  generation enable, disable and unload. There is no plugin image, assembly loader or reload
  member.
- `slforge/nextgen/SLForge.NextGen.Runtime/Lifecycle/GenerationLeaseRegistry.cs` — generation-owned
  registration ledger only.

Consequences:

- No case has a runnable paired execution path without a surrogate, an access-modifier change,
  or copying production logic into the benchmark. All three are forbidden.
- No speedup, regression or overhead claim may be computed for this domain.
- A future comparison needs a real, reviewed NextGen managed-plugin load/reload boundary, or a
  new case scoped to a boundary both lanes genuinely implement.

## Scenario set

`scenarios.json` contains seven fixed cases:

| Case ID | Category | Fixed shape |
| --- | --- | --- |
| `lifecycle-load-basic` | load | 1 generation, 0 resources, 1 cycle |
| `lifecycle-reload-basic` | reload | 2 generations, 1 replacement, 0 resources |
| `lifecycle-unload-empty` | unload | 1 generation, 0 resources |
| `lifecycle-unload-resources` | unload | 1 generation, 64 resources |
| `lifecycle-cycles-16` | repeated cycles | 16 cycles, 8 resources each |
| `lifecycle-release-resources` | resource release | 128 resources, 1 generation |
| `lifecycle-leak-checks` | leak check | 1 generation, 64 resources, 3 collection rounds |

All fixed inputs, lane targets and observation fields are in the case entries. The legacy fixture
path recorded in `inputs` names a future benchmark-owned plugin assembly; that fixture does not
exist in this package and no fixture build was attempted. The harness therefore cannot execute a
legacy plugin load even if the NextGen gap were closed.

`lifecycle-leak-checks` is diagnostic evidence, not a timed sample. Leak evidence is separate from
latency and allocation measurements.

## Harness contract

The harness accepts exactly the suite CLI:

```text
dotnet run --project benchmarks/lifecycle/SLForge.Benchmarks.Lifecycle/SLForge.Benchmarks.Lifecycle.csproj -c Release -- \
  --lane <legacy|nextgen> --phase <cold|warm> --case <caseId> \
  --config benchmarks/lifecycle/scenarios.json --out <result.json>
```

For every reviewed case, it:

1. Validates the lane, phase, case, config and required fixed inputs.
2. Reads `warmupOps`, `measuredOps`, `batchOps` and `repetitions` from the config.
3. Records the requested lane's real entry point, the production source and a SHA-256 digest of
   the fixed inputs.
4. Records the available OS, architecture, runtime, processor count, process ID and command
   line. Environment values for tiered JIT and GC are shown when explicitly set.
5. Emits `status: "NOT RUN"`, `notRunReason`, `comparability: { status: "NOT COMPARABLE", reason }`
   and `samples: []`.

It refuses to emit a result for a case not marked `NOT COMPARABLE`; the reviewed evidence path
does not execute either lane. In particular, it does **not** invoke the production APIs named in
`Targets.cs`.

Expected result shape (also used by the subsystem reporting work):

- `schemaVersion`, `suite`, `caseId`, `domain`, `lane`, `phase`, `status`
- `notRunReason` for unrun cells
- `inputs`, `inputsDigest`
- `environment` (OS, architecture, runtime, JIT/GC settings, processor count, process count
  context and command line)
- `warmupOps`, `measuredOps`, `batchOps`, `repetitions`
- `samples`: each with `ops`, `elapsedNs`, `allocatedBytes`, `allocationsKind`
- `notes`; `invalidReason` only for invalid cells

No `IMPL` claim is made for runtime execution. The harness has not been built or run.

## Isolation and environment

The shared suite defaults are `benchmarks/configs/defaults.json`; the environment settings are
in `benchmarks/Directory.Build.props` and are not relaxed per lane.

- One fresh process per `(caseId, lane, phase)` cell. Cold and warm are never collected in the
  same process and lanes are not interleaved.
- Cold means a fresh process with `warmupOps = 0`; the measured region includes first-call JIT.
- Warm means a fresh process with the fixed `warmupOps = 2000` before measurement.
- `measuredOps = 20000`, `batchOps = 256`, `repetitions = 9` are the shared defaults. For
  lifecycle, the case's fixed load/unload/resource shape defines one "operation"; the harness
  must keep that shape identical across lanes and phases when a comparable path exists.
- Timer: `Stopwatch.GetTimestamp`. Percentiles are nearest-rank p50/p95/p99 with no outlier
  removal. Throughput is `measuredOps / measuredNs * 1e9`.
- JIT: `TieredCompilation=false`, `TieredPGO=false`. GC: workstation GC, concurrent GC off.
  A forced full collection may precede the phase; none occurs inside the timed region or between
  samples.
- Allocation instrumentation: single-thread `GC.GetAllocatedBytesForCurrentThread`;
  multi-thread `GC.GetTotalAllocatedBytes(precise: false)`.
- Exactly one process per cell makes cross-cell state and concurrent timing invalid; results are
  not aggregated across processes.

## Observation method for the unexecuted cases

- Load/reload measurements would time the public call and record generation identity and callback
  counts. They are not planned while the gap exists.
- Unload would verify the plugin/generation transitioned to its terminal state, count completion
  and retirement failures, and check that no lifecycle callback runs afterwards.
- Resource release would register a fixed count, unload, and count the release callbacks against
  the generation ledger. A cleanup exception is evidence, not a timing sample.
- Leak checks run separately: unload, force collection for the fixed number of rounds, then
  observe residual generation state and weak references to generation-owned objects. No leak
  result is a latency measurement.
- Legacy leak evidence additionally includes collectible assembly-context retention; it cannot be
  compared to a NextGen build that has no plugin assembly to collect.

## Future commands

These build and execute evidence only. They must not be presented as a benchmark comparison:

```text
dotnet build benchmarks/lifecycle/SLForge.Benchmarks.Lifecycle/SLForge.Benchmarks.Lifecycle.csproj -c Release
dotnet run --project benchmarks/lifecycle/SLForge.Benchmarks.Lifecycle/SLForge.Benchmarks.Lifecycle.csproj -c Release --no-build -- --lane legacy --phase cold --case lifecycle-load-basic --config benchmarks/lifecycle/scenarios.json --out <result.json>
dotnet run --project benchmarks/lifecycle/SLForge.Benchmarks.Lifecycle/SLForge.Benchmarks.Lifecycle.csproj -c Release --no-build -- --lane nextgen --phase warm --case lifecycle-load-basic --config benchmarks/lifecycle/scenarios.json --out <result.json>
```

No such build or run was performed for this checkpoint. The B-04 cases stay `NOT RUN` even when
the heavy slot opens, until a comparable lane pair is accepted.

## Limitations

- The harness is **not compiled or runtime-tested**; it is statically checked only.
- The future legacy fixture project and its plugin session/ownership accounting are not included.
- Scenario source locations are references for reviewers; runtime error details and exact
  environment facts must be recorded by a future run, not invented here.
- The verdict is limited to this branch and this public surface. It does not assert that no
  internal NextGen plugin host exists, only that no public managed plugin load/reload boundary is
  available for comparison without changing production or adding a surrogate.

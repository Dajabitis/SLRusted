# Interop benchmarks

Status: **NOT RUN**. Evidence state: **STATIC VERIFIED (not built)**. Pair verdict: **NOT COMPARABLE**.

This package prepares the B-02 interop cells (Rust/C# boundary, marshalling, serialization,
allocations). No benchmark number has been produced, and none may be inferred from this directory.
The earlier preparation notes are preserved in
[`PREPARATION-NOTES.md`](PREPARATION-NOTES.md); this README supersedes its "parked" state.

## Files

| File | Purpose |
| --- | --- |
| `scenarios.json` | Four fixed interop cases. Every case is `NOT RUN` and `NOT COMPARABLE`. |
| `SLForge.Benchmarks.Interop/` | Standalone .NET 10 console harness. No NuGet packages and no benchmark framework. |
| `SLForge.Benchmarks.Interop/Program.cs` | Domain entry point; routes the supported legacy ABI cases to measurement and all other requests to the shared NOT RUN guard. |
| `SLForge.Benchmarks.Interop/InteropMeasurement.cs` | Real legacy `AbiWriter`/`AbiReader` round-trip measurement for the marshalling and framed-envelope cases. |
| `SLForge.Benchmarks.Interop/Targets.cs` | Compile-time identities of the real public legacy interop types. |
| `../../shared/BenchmarkSupport.cs` | Shared invocation validation, canonical digest, sampling protocol and MEASURED envelope writer. |

The shared envelope and canonical inputs digest are documented in
[`../../docs/bench/REPORTING.md`](../../docs/bench/REPORTING.md).

## Why every pair is NOT COMPARABLE

| Boundary | Legacy lane | NextGen lane | Gap |
| --- | --- | --- | --- |
| Rust -> C# BeforeDamage ingress | internal `[UnmanagedCallersOnly]` `GameIngress` callbacks behind a live host | integrated managed bridge (`ProposalOnlyBeforeDamageBridge`) behind the same host path; no native ABI | No public game-less host fixture; calling the bridge directly would not measure a Rust/C# transition. |
| C# -> Rust service call | `SlForgeNative.Invoke` / `NegotiatedService` require host-installed pointers and owner thread | none | No NextGen service API, wire frame or callback entry. |
| Scalar/string marshalling | public `AbiWriter`/`AbiReader` | none | No managed ABI codec; a BCL stand-in would be a surrogate. |
| Serialization | framed ABI envelope plus plugin settings JSON | none | No NextGen wire serialization or settings boundary. |

Blocking evidence:

- `slforge/greenfield/SLForge.Host.Game/Events/Player/BeforeDamageIngress.cs` and
  `AfterDamageIngress.cs` — internal `[UnmanagedCallersOnly]` ingress callbacks.
- `slforge/greenfield/SLForge.Host.Game/Interop/Wire.g.cs` — native function-pointer table.
- `slforge/greenfield/SLForge.Host.Game/Events/Player/PlayerNotifications.cs` — the live host
  composition that routes the legacy loop and the integrated NextGen managed bridge.
- `slforge/SLForge.SDK/Plugin/Services.cs:53,283,311` — host-installed native invoke,
  `AbiReader` and `AbiWriter`.
- `slforge/nextgen` — no managed ABI, codec, service invocation or wire serialization surface;
  `slforge-nextgen-runtime` is standard-library-only, forbids unsafe code and exposes no C ABI.

No surrogate target (BCL codec, reimplemented bridge, fabricated host) is used. A future
comparison requires a real NextGen wire/ABI or service entry point and a public, non-game paired
host boundary.

## Scenario set

`scenarios.json` contains four fixed cases, all with `measuredOps = 20480` (80 batches of 256),
`repetitions = 9`, cold `warmupOps = 0` and warm `warmupOps = 2000`:

| Case ID | Category | Fixed shape |
| --- | --- | --- |
| `interop-rust-to-csharp-before-damage` | rust-to-csharp-ingress | BeforeDamage, 8 handlers, 64-byte payload |
| `interop-csharp-to-rust-service-call` | csharp-to-rust-service | 64-byte payload |
| `interop-abi-scalar-string-marshal` | marshalling | 12 fields, 4 strings |
| `interop-abi-envelope-serialization` | serialization | 16 fields, 1024-byte envelope |

Inputs also fix seeds, batch size and measured/warmup operations. A change to any fixed value is
a new case ID; it never edits an existing case.

## Harness contract

`--lane legacy` has a real measurement path for two of the four cases:

- `interop-abi-scalar-string-marshal`: each operation writes the fixed field/string mix with the
  public `AbiWriter`, then reads it back with the public `AbiReader` and checks every value.
- `interop-abi-envelope-serialization`: each operation writes and validates the fixed framed
  envelope (magic, version, fixed fields and payload) through the same public codec.

Both use the fixed inputs, 20480 operations per repetition in 256-operation batches, and retain
every measured batch as its own sample (9 repetitions x 80 batches = 720 per-batch samples).
They write a `MEASURED` standalone legacy-lane envelope and record the scenario's
`NOT COMPARABLE` pair status separately. These files must not be used as a legacy/NextGen
comparison because no NextGen ABI or wire counterpart exists.

The Rust-to-C# ingress and C#-to-Rust service cases, and every `--lane nextgen` request, still
delegate to the shared `NotRunHarness` and emit `NOT RUN` with empty samples. Invalid
suite/domain, unknown case, missing lane or missing fixed inputs are configuration errors (exit
code 2). The manifest itself remains `NOT RUN` / `NOT COMPARABLE`; a harness run does not mark a
comparison.

Commands (queued; not executed in this checkpoint):

```powershell
dotnet build benchmarks/interop/SLForge.Benchmarks.Interop/SLForge.Benchmarks.Interop.csproj -c Release
dotnet run --project benchmarks/interop/SLForge.Benchmarks.Interop/SLForge.Benchmarks.Interop.csproj -c Release --no-build -- --lane legacy --phase cold --case interop-abi-scalar-string-marshal --config benchmarks/interop/scenarios.json --out <private-dir>/interop/legacy-cold.json
dotnet run --project benchmarks/interop/SLForge.Benchmarks.Interop/SLForge.Benchmarks.Interop.csproj -c Release --no-build -- --lane legacy --phase cold --case interop-rust-to-csharp-before-damage --config benchmarks/interop/scenarios.json --out <private-dir>/interop/legacy-not-run.json
```

No such build or run was performed. Interop cases stay `NOT RUN` until an authorized heavy slot;
the ingress/service cases and all pairs still require a real NextGen counterpart or an accepted
host boundary.

## Limitations

- The harness source is **not compiled or runtime-tested** yet; it is statically checked only.
- Only the two legacy ABI round-trip cases have a real measurement path; the host ingress,
  native service and all NextGen lanes remain NOT RUN.
- Paths to internal host ingress are review references, not callable benchmark entry points.
- This verdict is limited to the current public surface on this branch and does not assert that
  no internal NextGen integration exists.

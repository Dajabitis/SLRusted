# Interop Benchmarks — preparation notes (parked)

Status: **PARKED BEFORE DELIVERY**, at the Lead's priority change while the heavy
slot opened. This file preserves the analysis done for task-29; it is not a
scenario manifest, harness, result, or acceptance claim.

Worktree: `D:\SLRusted-Coordination\SLForge-Bench`, branch
`feature/slforge-bench`, base `b9e60ccf`. No benchmark was built or run.

## Read first

- `docs/bench/ARCHITECTURE.md`
- `docs/bench/METHODOLOGY.md`
- `benchmarks/configs/defaults.json`

Analysis is based on static inspection of the production sources named below.
Only lightweight read commands were used.

## Current conclusion

No paired legacy/NextGen case has a real, public, non-game entry point that this
standalone harness could call for both lanes. The legacy native boundaries are
host-owned function-pointer ingress/callbacks; the NextGen runtime has no native
ABI, P/Invoke, wire codec or exported Rust symbols. Its real native integration
exists only in the Greenfield host, behind internal ingress callbacks.

That means the interop domain is currently **NOT COMPARABLE** for the dimensions
below. This is not a surrogate pretext: no legacy-only result should be compared
with a rewritten NextGen stand-in.

## Boundaries inspected

### Rust -> C# damage ingress (legacy and integrated NextGen)

- Managed C# ABI callbacks: `SLForge.Greenfield.Game.GameIngress.BeforeDamage`
  and `BeforeDamageWithId`, plus `AfterDamage`, in
  `slforge/greenfield/SLForge.Host.Game/Events/Player/BeforeDamageIngress.cs`
  and `AfterDamageIngress.cs`. They are `internal` `[UnmanagedCallersOnly]`
  methods.
- The native-facing function-pointer table entry is
  `SLForge.Greenfield.Wire.HostApi.BeforeDamageWithId` (and `AfterDamage`) in
  `slforge/greenfield/SLForge.Host.Game/Interop/Wire.g.cs`.
- The legacy plugin path is reached through
  `GameNotifications.BeforeDamage` in
  `slforge/greenfield/SLForge.Host.Game/Events/Player/PlayerNotifications.cs`.
  When a NextGen bridge is active, the same method first calls the real
  `SLForge.NextGen.Runtime.Hosting.ProposalOnlyBeforeDamageBridge.Propose` and
  then still runs the legacy loop.
- NextGen AfterDamage is wired through
  `GameNotifications.AfterDamage` to the public
  `SLForge.NextGen.Runtime.Hosting.NextGenAfterDamageDispatcher.Dispatch`.
  This is a managed NextGen bridge, not a NextGen native ABI.
- Blocking reason: invoking either lane exercises an internal host ingress and
  requires a live `ManagedEventOwner`/`GameHost` composition. There is no public
  standalone or non-game fixture entry. The Rust caller is the game process.
  Changing access modifiers, fabricating a host, or calling the managed bridge
  directly would not measure a Rust/C# transition and is not allowed.

### C# -> Rust service invocation

- Legacy: `SLForge.SDK.Plugin.SlForgeNative.Invoke` in
  `slforge/SLForge.SDK/Plugin/Services.cs` calls function pointers installed by
  the host (`SlForgeNative.Configure` is called from
  `slforge/greenfield/SLForge.Host.Game/Interop/InstalledCapabilities.cs`).
- Negotiated variant: `NegotiatedService.Bind` / `Invoke` in
  `slforge/SLForge.SDK/Plugin/NegotiatedService.cs`; it requires the host
  callback, the owner thread and a live plugin subscription epoch.
- Blocking reason: no standalone legacy service fixture exists; the callback is
  null outside the host. NextGen has no service invocation API, aligned service
  wire frame or Rust callback entry, so there is no NextGen counterpart to pair.

### ABI scalar/string marshalling

- Legacy: public `AbiWriter` and `AbiReader` in
  `slforge/SLForge.SDK/Plugin/Services.cs`. They encode little-endian scalars,
  booleans and length-prefixed UTF-8 strings. Their use is genuine legacy ABI
  framing; the codec itself is callable standalone.
- NextGen: no managed ABI codec exists. `SLForge.NextGen.Runtime` and
  `SLForge.NextGen.Contracts` have no wire serializer. The Rust
  `slforge-nextgen-runtime` crate is standard-library-only, forbids unsafe code
  and exposes no byte-frame codec or C ABI.
- Blocking reason: no real NextGen marshalling operation of the same form exists
  to pair with the legacy codec. Comparing the legacy codec with BCL
  `Encoding.UTF8`/`BinaryPrimitives` in the harness would be a surrogate.

### Serialization

- Legacy has the real `AbiWriter`/`AbiReader` framing described above and
  plugin settings JSON through `System.Text.Json` in
  `SLForge.SDK.Plugin.Plugin<TConfig>`.
- NextGen has no settings/config mechanism and no wire serialization entry point.
- Blocking reason: no matching NextGen serialization boundary. Plugin config
  JSON is host-managed and uses BCL JSON, so comparing it as a lane operation
  would not isolate lane code or a Rust/C# boundary.

## Tentative case set (not written to `scenarios.json`)

These were the candidate cases. They were not committed to a manifest because the
Lead paused new benchmark work; their final IDs and inputs remain open.

1. `interop-rust-to-csharp-before-damage` — native BeforeDamage ingress, legacy
   loop versus integrated NextGen bridge. Proposed classification:
   NOT COMPARABLE / blocked by internal host-only ingress.
2. `interop-csharp-to-rust-service-call` — legacy service invoke versus no
   NextGen service ABI. NOT COMPARABLE.
3. `interop-abi-scalar-string-marshal` — legacy `AbiWriter`/`AbiReader` versus no
   NextGen wire codec. NOT COMPARABLE.
4. `interop-abi-envelope-serialization` — legacy framed payload round-trip versus
   no NextGen framing. NOT COMPARABLE.

Allocation accounting was planned per methodology (`GC.GetAllocatedBytesForCurrentThread`
at batch boundaries for single-threaded worker cells); a separate allocation-only
case would be artificial without a paired operation.

## Fixed design values already selected

From `benchmarks/configs/defaults.json`: single process per `(caseId, lane, phase)`;
cold `warmupOps = 0`; warm `warmupOps = 2000`; `repetitions = 9`; `batchOps = 256`.
A proposed `measuredOps` of `20480` (80 batches) meets the 20000 minimum and is
divisible by the batch size. Deterministic seed and payload sizes still needed
final selection when preparing the manifest.

## What is still needed before delivery

- Lead decision on whether a host-level benchmark boundary is in scope, and if so
  whether a game-less host fixture is allowed; today the ingress methods are
  internal and no public fixture exists.
- NextGen must expose a real wire/ABI or service entry point before any paired
  interop case can execute.
- An independent-review-compatible `NOT COMPARABLE` representation for the
  manifest and result envelope (the shared vocabulary currently allows
  `MEASURED`, `INVALID`, `NOT RUN`). The intended representation is
  `status: NOT RUN` plus an explicit comparability/reason field; this needs
  agreement with the Lead/reporting owner.
- Scenario manifest, .NET console harness, README and static validation were not
  produced in this paused state.

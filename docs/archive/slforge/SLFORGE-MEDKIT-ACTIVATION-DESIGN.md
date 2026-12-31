# SLForge P0 next gate: suppress stock Medkit effects without cancelling use

**Status: Rust and optional C# targeted/embedded tests passed; aggregate integration pending.**

## Why this seam

AnacondaFullRP source at `85bede890e5834f826a946700dff3369901f008c`:

- `Modules/MedicalSystemModul/Patch/MED.cs:17–25` suppresses the stock Medkit activation
  body and substitutes zero native healing.
- `Modules/MedicalSystemModul/Handlers/EventHandlers.cs:219–250` handles a successful item
  completion separately, ignores custom items, starts `MedkitHealing`, decrements the current
  serial's use count, and replaces a spent item when configured uses remain. An application API
  must let normal completion happen; cancelling item use is not equivalent.
- `Modules/MedicalSystemModul/Abstract/HealingHandler.cs:84–129,159–171` schedules injury/HP work
  separately; suppression of the native payload is not implementation of that module.

On SLRusted `2095fc7b`, `inventory.rs::medicine_effects` gives the stock Medkit 65 instant
HP, zero AHP and no regeneration. `effects.rs::Effect::heals_with` maps Medkit to Burned
and Bleeding removal. `Session::update_medicines` drives an owner-thread
`medicines::Event::Activated` after the existing usable-item state machine committed activation;
it runs those effects/native healing. The same `update_medicines` loop later handles
`Event::Consume`, captures the completion identity and consumes the item. Existing
`ItemUseActivated` and `ItemUseCompleted` delivery cannot prevent those effects. A later HP
write cannot preserve a single authoritative healing result or cleanly restore a cured effect.

## Proposed typed contract

| Field | V1 contract |
| --- | --- |
| Target / schema | `Medicine.MedkitActivation` / `1` (Rust-only; no managed export) |
| Eligible target | The authoritative stock `MEDKIT` activation of the current held/owned item. Read the attached custom registry for that serial at activation; if it is a custom instance, missing, or no longer in scope, do not call the policy. Never reinterpret an appearance type as custom identity. |
| Input | Read-only copied activation snapshot: current player incarnation, item serial, native instant-heal amount and vanilla-cleanse flag. No mutable game handle or arbitrary object, resource, effect, or delegate pointer. |
| Output | `UseVanilla`, or `SuppressVanillaPayload`. Suppress only the ordinary Medkit instant heal and stock Burned/Bleeding cleanse. No arbitrary heal value or effect list needed for this call site. |
| Placement | `Event::Activated`, after existing eligibility/timing and `use_lock` update; immediately before `effects.use_medicine` and the native instant-health proposal. The existing native event/commit code remains responsible for all effects and health writes. |
| Lifecycle | One explicit owner-generation policy per target. Reject a second registration, stale/invalid registration or off-owner mutation. Retire on failed load, unload/reload and shutdown before owner cleanup; an old generation never sets the result. No allocation, callback, or managed transition with no policy. |
| Failure | Missing/stale, recursive/busy, a handler error or caught exception loses only the one proposal and leaves the original payload. No game-state writes from the callback. |

Unchanged: use start, timer, use lock, activation/completion timing, native item consumption,
ordinary notices/after-events, client appearance/animation messages, all other item types,
and gameplay outside the activation payload. Suppression is not `cancel`, not retain-item,
not a second heal, and not a promise of C#/Rust module, regeneration or injury/timer parity.
The game does not wait on policy or start background work for it. Keep owner-thread and
generation semantics from the verified damage target; no general patching VM, event slot,
or new native/managed ABI.

Stock-only is an explicit narrower migration decision: the old Medkit patch is global by
Unity type while its completion handler ignores a custom instance. This design does not
silently suppress the payload of another plugin's item that merely looks like a Medkit.
It also does not port that source's separate SCP-500, Painkillers, Adrenaline or SCP-021-J hooks.

## Acceptance, before expanding the catalogue

Use the trusted local `custom_items::Fixture` (`fixture_from` five read-only inputs, strict
fixtures), a real Session and in-memory MirrorServer, never a live server or client.
Drive inventory give/select and ordinary Session usable start/cancel/tick, using the item
data's clocks rather than forcing Activated or completing by direct event injection. Count
`ItemUseActivated/Completed/Cancelled` and `PlayerHealed` through the real bus.

1. Unregistered stock: 20→85 HP from one native gain; stock Burned/Bleeding cleared;
   0 policy calls; one activation and completion for the original serial, then consumed.
   Prove the HP/heal count in a no-damage-over-time fixture; separately prove cleanse from
   explicit active effects (short checkpoints rather than allowing natural expiry).
2. Suppress stock: no native healing/cleanse, still one activation and completion, same
   serial lifecycle. Delayed update spanning activation+completion does not repeat either
   phase. A subsequent owner-queued demo heal applies once, only after completion, reporting
   just its actual delta. Do not model this as an HP rollback after applying vanilla.
3. Early cancellation: no policy, heal or cleanse; one cancellation, no activation/completion
   or consumption. Successful activation then an allowed native change in held state keeps
   existing post-activation consumption behavior.
4. Type/isolation: a custom item with stock Medkit appearance and one different stock
   consumable keep their current behavior and do not call this policy. Check exact recorded
   consumed identity, not a serial lookup after removal; don't add any new mixed behavior.
5. Ownership/failures: second registration rejected without stealing current policy;
   error during policy = vanilla, exactly one commit; unload → vanilla/no stale callback;
   fresh registration same identifier → one new callback. Guard is owner-only and nested
   evaluate falls through. Retired callback count remains unchanged.

Acceptance order: Rust seam + real Session fixture first. Review contract with integration;
only then consider a C# option and the same scenario in embedded CoreCLR. No changes to
mandatory ABI 22 or existing Damage V1. Scheduler/on-use medical logic, injuries/hints,
replacement items, custom registry policy and full source-plugin migration are later
distinct gates.

### Rust entry point and local validation

In the owning Rust `Plugin::register`, use `sl_game::slforge_sdk::Registration`:

```rust
cx.medkit_activation(|_| Ok(MedkitDecision::SuppressVanillaPayload))?;
```

Prefer `UseVanilla` for cases not owned by the medical rule. No stock consumption
logic belongs in the callback. A distinct completion-driven owner task can apply healing
using a current player identity; the fixture observes that owner step separately from
native activation. The stock reference data has activation and completion at the same
time (4 s), so there is no stock Medkit holster interval between those phases to exercise
with that input. The test drives a delayed tick across both phases and a later no-repeat tick.

```powershell
$env:CARGO_TARGET_DIR = 'D:/SLRusted-build-cache/target'
$env:SLRUSTED_TEST_DATA = 'D:/SLRusted-Alpha5-win-x64-36a42348/data'
$env:SLRUSTED_STRICT_FIXTURES = '1'
cargo test --locked --offline --jobs 2 -p sl-plugin-api medkit_activation::
cargo test --locked --offline --jobs 2 -p sl-game --test custom_items medkit_activation:: -- --test-threads=1
```

Both commands run local socket-free checks. The second runs the existing Session fixture
against five read-only extracted JSON inputs. Missing data is a failure with strict
fixtures, not a counted pass. The implementation and tests do not load a managed host,
publish assets, or launch SLRusted or SCP:SL.

## Targeted Windows result

- Registry: 2/2 passed at `a318aef70e6468ed08be647bee09c21df666cfe1`, no ignored tests.
- Fresh Session compile on that commit: 1/3 passed. Two fixture checks used short effect
  names that the script lookup does not accept. They were corrected without changing the
  assertions or any production file in `d368695ed69d1f3c183dd9da61463fb4cb600948`.
- Replayed only the two failed Session cases: 2/2 passed, no ignored tests. Thus all three
  Session scenarios passed across the two runs with identical production code. Five inputs
  were read directly; their SHA-256 values matched the corresponding local unified dataset.
- Replayed test driver `custom_items-11b9e40b918838c5.exe` SHA-256
  `AE0306BF60F5492D2C0EA5CB38D6DE507B531A85CCE4164D8C9903C74162322A`. The driver is not an SLRusted release build.
- No C# bridge, live QA, release build, Clippy, workspace run or embedded Busy test in this gate.

## Optional managed V1 bridge

C# authors may opt in during `OnEnabled` with
`Patches.Medkit.OnActivation(_ => MedkitDecision.SuppressVanillaPayload)`.
Use `MedkitDecision.UseVanilla` for activations the plugin does not own.
Registration outside `OnEnabled` throws, and a host without the bridge reports
`NotSupportedException` rather than silently registering an inert policy.
Only one Rust **or** C# policy can own this stock target.

- Optional exports `SetMedkitActivationBridgeV1` and `HostMedkitActivationV1`
  must both be present. The setter validates schema 1, exact registrar pointer
  width, a nonzero host token and a single install. The registrar issues
  monotonic per-host binding tokens and retires only the named generation.
- The managed callback receives copied values (token, connection, player incarnation,
  serial, original heal, cleanse flag) and returns only 0 (vanilla) or 1
  (suppress). Reject stale/wrong-thread/reentered calls, unsupported values and
  managed exceptions. This uses the existing pure callback phase to bar live
  game state access; the damage bridge's signature and behavior are unchanged.
- Retirement clears the managed callback and releases its native lease before
  `OnDisabled`, including failed activation and reload. Shutdown retires any
  remaining lease. This proves logical retirement, not physical assembly unload.
- Retire extracts its exact lease even when the lifecycle table is temporarily
  occupied. No gameplay callback or policy registry operation borrows that table.
  An unsuccessful initial bind removes only its own reservation. If the policy lock
  cannot retire immediately, the extracted lease is still invalidated by drop.
  A poisoned lifecycle table refuses new registrations; existing leases can still
  be extracted for cleanup, with a diagnostic.

### Opt-in embedded check

Keep the normal local Rust inputs from the Rust gate, and provide the installed
.NET 8 nethost and matching local host/fixture Release DLLs. Rebuild only the host
and Medkit fixture, never the old Damage test consumer. Use the existing
`DamagePatchFixture/bin/Release/net8.0/cases/patch-calc` built for `2095fc7b`
(DLL SHA-256 `CED7BD1D508A079517A813FDD10A0C79CFB6FE381D3AE253E92466DADBC5CE36`).

```powershell
$env:RestoreSources = (Resolve-Path slforge).Path
$env:NuGetAudit = 'false'
$env:DOTNET_CLI_TELEMETRY_OPTOUT = '1'
dotnet build slforge/SLForge.InProcess -c Release -m:2
dotnet build slforge/tests/MedkitActivationFixture -c Release -m:2
$env:SLFORGE_NETHOST = 'C:\Program Files\dotnet\packs\Microsoft.NETCore.App.Host.win-x64\8.0.25\runtimes\win-x64\native\nethost.dll'
$env:SLFORGE_INPROCESS_DIR = (Resolve-Path slforge/SLForge.InProcess/bin/Release/net8.0).Path
$env:SLFORGE_MEDKIT_ACTIVATION_CASES = (Resolve-Path slforge/tests/MedkitActivationFixture/bin/Release/net8.0/cases).Path
$env:SLFORGE_PRE_MEDKIT_DAMAGE_CASE = (Resolve-Path slforge/tests/DamagePatchFixture/bin/Release/net8.0/cases/patch-calc).Path
cargo test --locked --offline --jobs 2 -p sl-game --test custom_items medkit_activation::managed_medkit_activation_and_legacy_damage_round_trip -- --ignored --exact --test-threads=1 --nocapture
```

The opt-in test must produce one actual passing test and the `MEDKIT_CORECLR PASS`
marker. It uses ordinary stock Medkit input through in-memory Session and verifies
consumption, one original-serial completion, exact HP changes, managed exception/
invalid decision fallback, failed-load scope cleanup, conflict between languages,
unavailable registration, reload/unload and existing old consumer calls. There is
no network or game/client launch and no caller-controlled address, hook or patch code.

The separate native lifecycle unit test forces table contention via a rendezvous
(not sleeps), checks rollback identity, and installs a new exclusive policy after
retiring the old one:

```powershell
cargo test --locked --offline --jobs 2 -p slforge-inprocess --lib production::medkit_activation::tests::contended_medkit_retirement_cannot_strand_exclusive_policy -- --exact --test-threads=1
```

## Optional managed gate result, 2026-12-15

- Exact tested source: `fa96db51c7466618f7f6472cb72ea56a2e933d9f`. Runtime source and
  the focused fixtures were freshly built from this worktree using the existing Cargo target;
  the five extracted inputs matched the local unified fixture hashes.
- Deterministic lifecycle contention: **1/1 passed**, no ignored cases (28 filtered).
  The test observed actual table contention, extracted the exact reservation and immediately
  registered a new policy. The managed test separately verified ordinary owner reload/unload.
- Managed Host and the new managed fixture built in Release locally with zero warnings/errors.
  The embedded CoreCLR/Session test **1/1 passed**, no ignored cases (19 filtered). It confirmed
  stock Medkit suppression without cancelling consumption or completion, explicit unavailable
  registration, failed-enable rollback, exclusivity between languages, stale generation and
  invalid/throw fallback, plus six calls to the unchanged pre-Medkit Damage plugin. The observed
  managed Medkit callback count was five, not including the deliberate vanilla-only phases.
- The prior Rust-only green tests were not repeated. The separate Damage Busy experiment,
  live client, full workspace integration and physical managed assembly unload were not run.

| Local artifact | SHA-256 |
| --- | --- |
| `custom_items-11b9e40b918838c5.exe` | `9123288FFA326ED3F30E91F98A65988296BA88111EEE881F32816F17555DE8CB` |
| `SLForge.InProcess.dll` | `FFA944E43A6660D01064A0B3F6FCE3A81F10EC1882FDA565F41FDB2F3DDAC4DD` |
| `SLForge.SDK.dll` | `2B9F69E0D24C31CF57A25A98FE4DC49A4F852EDD7A4C7239350DAE38DB350649` |
| `MedkitActivationFixture.dll` | `AF80CB9B672B901550FCE8A656E298F6B9D92B96F13B342D41D8387D2D1ED334` |
| `DamagePatchFixture.dll` | `CED7BD1D508A079517A813FDD10A0C79CFB6FE381D3AE253E92466DADBC5CE36` |

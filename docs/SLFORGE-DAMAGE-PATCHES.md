# SLForge typed gameplay patch: Combat.StandardDamageScale, V1

This is **one application-owned target**, not Harmony IL support or a generic hook facility.
There is no code rewriting, address selection, memory patch, or user-provided native function
pointer. Trusted in-process plugins opt in at load time. Neither plugin language is sandboxed.

## Target catalogue

| Key | Contract |
| --- | --- |
| Stable ID / schema | `Combat.StandardDamageScale` / `1` |
| Inputs | `DamageArguments { amount: f32, multiplier: f32 }` in Rust, the corresponding copied `float` fields `Amount` and `Multiplier` in C# |
| Mutable proposals | Prefix: new amount or skip with a result. Replacement: final result instead of original. Postfix: new result. Multiplier, victim, authority and ownership are not writable. |
| Result | A finite float in [0, 1,000,000]. A continued amount must also fit after multiplication. |
| Activation | Generation-scoped SDK registration on the owner thread. IDs: globally unique per server target, 1–128 ASCII letters/digits or `.:_-`. Limit 1,024 registrations. |
| Order | Prefixes, then the original **or** the single replacement, then postfixes. Within a phase, ascending signed order followed by ordinal ID, including across languages. There are no dependency edges in V1, so a cycle cannot be expressed. |

`Session::deal_damage` first runs its existing immunity checks and cancellable `BeforeDamage`.
Cancellation returns before this target. The target only wraps positive standard scaling after
native hit/armor and friendly-fire processing, before absorption and the one health commit.
Special early returns (including the kill sentinel), nonpositive inputs/multipliers, nonfinite
values and out-of-range values bypass extensions. Death-save previews and hits with active
AntiScp207 or Prismatic also stay native. Existing post-damage notifications remain native;
there is no new event, interest bit, or second health commit. A postfix is not an after-event.

A valid `Skip` bypasses remaining prefixes and the replacement/original, but not postfixes.
A failed, throwing, unwinding or invalid handler loses only its staged proposal. Previous valid
stages remain; a failed replacement falls back to the original once. The registry increments
`rejected()`. External side effects cannot be undone. Neither process abort nor memory damage
is recoverable. Nested evaluation of this target cannot run the patch list recursively. It
falls back to the pure scalar operation. Managed game-state calls are unavailable during a patch.

## Author examples

In a Rust `Plugin::register` using `sl_game::slforge_sdk`:

```rust
cx.patch_damage("my-mod:amount", 10, DamagePatch::prefix(|a| {
    Ok(DamagePrefix::Continue(a.amount * 0.9))
}))?;
cx.patch_damage("my-mod:cap", 10, DamagePatch::postfix(|_, result| {
    Ok(result.min(80.0))
}))?;
```

In C# `Plugin.OnEnabled`, using `SLForge.SDK.Plugin`:

```csharp
Patches.Damage.Prefix("rules:floor", a => a.Amount < 1
    ? DamagePrefix.Skip(0) : DamagePrefix.Continue(a.Amount), order: 20);
Patches.Damage.Postfix("rules:cap", (_, value) => Math.Min(value, 80f));
// Only when the plugin is intended to own replacement of the original:
Patches.Damage.Replace("rules:curve", a => a.Amount * a.Multiplier * 0.8f);
```

Rust `DamagePatch::replace` takes a closure from `DamageArguments` to `Result<f32, DamagePatchError>`.
Conflicts reject the new patch, not the existing one. Propagate Rust errors or let the managed
registration exception leave `OnEnabled` for automatic rollback of this loading generation.
The simple metadata planner in `resources.rs` remains non-executing; it shares the phase
vocabulary and rejects duplicate IDs. Actual callbacks in both languages share one per-bus
`DamagePatches` registry. Dropping stale leases cannot retarget callbacks to a new instance.

## Binding and lifecycle

A new host probes for both optional exports `SetDamagePatchBridgeV1` and `HostDamagePatchV1`.
The installer checks schema, function-pointer width, nonzero context and one installation per
manager. It supplies one fixed host registrar with an opaque non-reused host token. The registrar
binds monotonically increasing callback tokens, not plugin strings. Each invocation exchanges
only four scalar inputs (token, amount, multiplier, current) and a borrowed scalar output.
Managed generation teardown removes dictionary entries and revokes the associated leases before
`OnDisabled`, including failed activation. The host also retires remaining leases on shutdown.
Managed plugins cannot register a target on a missing bridge; there is no fallback to another
event. Mandatory ABI 22 structures and generated bindings are unchanged. This optional extension
requires a matching new SDK/host for authors using it; old SDK consumer compatibility must be
verified separately.

## Targeted reproduction

Use the existing target, a trusted local .NET 8 installation, a local read-only fixture folder
containing `schema/schema.json` and `world/{identities,mapgen,roles,items}.json`, and no network.
The managed test runs in the test process and explicitly loads only the matching test assembly.
No game executable, listening socket, client or Central Server is involved.

```powershell
$env:CARGO_TARGET_DIR = 'D:\SLRusted-build-cache\target'
$env:SLRUSTED_TEST_DATA = 'D:\SLRusted-Alpha5-win-x64-36a42348\data'
$env:SLRUSTED_STRICT_FIXTURES = '1'
$env:SLFORGE_NETHOST = 'C:\Program Files\dotnet\packs\Microsoft.NETCore.App.Host.win-x64\8.0.25\runtimes\win-x64\native\nethost.dll'
$env:RestoreSources = (Resolve-Path slforge).Path
$env:NuGetAudit = 'false'
$env:DOTNET_CLI_TELEMETRY_OPTOUT = '1'
$env:DOTNET_TieredCompilation = '0'
dotnet build slforge/SLForge.InProcess -c Release -m:2
dotnet build slforge/tests/DamagePatchFixture -c Release -m:2
$env:SLFORGE_INPROCESS_DIR = (Resolve-Path slforge/SLForge.InProcess/bin/Release/net8.0).Path
$env:SLFORGE_DAMAGE_PATCH_CASES = (Resolve-Path slforge/tests/DamagePatchFixture/bin/Release/net8.0/cases).Path
cargo test --locked --offline --jobs 2 -p sl-plugin-api damage_patch::
cargo test --locked --offline --jobs 2 -p slforge-inprocess --lib patch_registry_orders
$env:SLFORGE_PATCH_COSTS = '1'
cargo test --locked --offline --jobs 2 --release -p sl-game --test custom_items damage_patch:: -- --include-ignored --test-threads=1 --nocapture
```

Require 4 registry tests, one metadata planner test and **two** real-session tests, including
the opted-in embedded host. Missing fixtures are not a pass. Without `SLFORGE_PATCH_COSTS=1`
the managed test still validates gameplay, callback counts and teardown. It intentionally tries
one unsupported registration before attach and a conflicting replacement after attach.

## Isolated Windows gate, 2026-12-15

Tested on the dedicated feature worktree based on `acc08413cff768385b987f96c43b4a89a75ab591`.
The five read-only inputs from the Alpha 5 fixture path above matched the corresponding
`D:\SLRusted-unified\data` SHA-256 values individually. No dataset was copied or committed.

- **TARGETED PASS**: Debug 4/4 registry tests, 1/1 planner test. No ignored tests; respectively
  8 and 27 unrelated tests filtered out. Both Release .NET projects built with 0 warnings/errors.
- **EMBEDDED PASS**: Release 2/2 (0 ignored; 14 unrelated tests filtered out). The test ran the real
  health commit and verified HP deltas, Rust and managed prefixes, skip and replacement, postfix,
  invalid values and exceptions, same-priority mixed-language ordering, conflict rollback,
  cancellation, reload, unpatch and shutdown. Expected rejection logs: missing optional bridge
  before attach, then conflicting replacement. `damage_patch` managed callback count: 0 before
  registration, 0 on cancelled hit, 3 on one normal hit after reload, 0 after unload.
- The initial fixture compilation exposed a missing required `OnDisabled` implementation.
  The first planner compilation reused a stale library from a different checkout.
  The corrected fixture and freshly compiled local library passed. Release compilation paths and
  the test's manifest-directory check identified this checkout, not a cached sibling test.
- **NOT TESTED in this feature gate**: strict Clippy, generated binding verification, old binary
  consumer, workspace integration and live client. The executable below is a local **test driver**,
  not a new game server. There is no claim of physical DLL unloading.

Release medians in ns per **isolated scalar dispatch** (one process, 7 runs × 2,048 evaluations
per cell after warm-up; tiered compilation disabled). Each managed patch entails a host callback
and cost recording. Zero means no patch registration, not a callback through an empty adapter.

| Active prefixes | Rust | Managed |
|---:|---:|---:|
| 0 | 1.46 | 1.46 |
| 1 | 25.59 | 279.20 |
| 10 | 47.02 | 2,556.20 |
| 100 | 361.57 | 27,786.04 |

The separate 2,048-call TLS allocation sample counted 0 Rust allocator calls/bytes in every cell.
It cannot measure managed GC or unrelated native allocators. The measurement does not estimate
server TPS. One hundred managed callbacks have substantial cost; this is not evidence that they
are interchangeable with one native operation.

| Local evidence | SHA-256 |
| --- | --- |
| `custom_items-f3f502ad4866b527.exe` | `3EC62919BF4BA351C2524F40445CBC3A32DAB5BFF7E5593AF70549624DC7E9A4` |
| `SLForge.InProcess.dll` | `1A7208CCA5B6D6BE98F6C42A2857572B16F7BBDFB344BF807D1D83383AEC86D6` |
| `SLForge.SDK.dll` | `8F77B730E82C666FB578A442C01175D133F5482BC1FF1B63D3AF89A46F51F20B` |
| `DamagePatchFixture.dll` | `CED7BD1D508A079517A813FDD10A0C79CFB6FE381D3AE253E92466DADBC5CE36` |

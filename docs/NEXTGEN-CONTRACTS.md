# NextGen Event Contracts (NG-01)

Status: **static contract complete; build/runtime verification not yet run**.
Owner: Agent 1 (`contracts-codegen`). Worktree branch: `feature/slforge-nextgen`.

The event contract is the single source of truth for event identities, dispatch
routes, EventKind numbers, legacy public methods, and compatibility aliases. The
C# and Rust artifacts are generated from it and are verified by a static
validator. This document records the decisions and the known source conflicts so
that the generated identity layer is reviewable without running a build.

## At a glance

| Item | Value |
| --- | --- |
| Target event identities | **682** (all Phase 3 target IDs preserved verbatim, catalog order) |
| Domains / phases | 30 domains; `pre`, `post`, `state`, `lifecycle`, `review` |
| Allocated EventKinds | **78**: frozen SDK 1..77 + additive `AfterDamage=78` |
| Dispatch routes | 83 |
| Legacy public methods | 84 |
| Aliases | 806 (includes 792 qualified source-contract aliases) |
| Implemented events | **2**: `BeforeDamage`, `AfterDamage` |
| Catalog-only identities | 604 (`eventKind=null`, not executable yet) |
| Existing C# SDK EventKind 1..77 | **unchanged** (hash-checked against the vendored snapshot) |

## Files

| Path | Role |
| --- | --- |
| `slforge/nextgen/contracts/events.v3.json` | Single hand-edited source of truth (schemaVersion 3, contractVersion 3.0.0) |
| `slforge/nextgen/contracts/source/target-catalog.json` | Vendored byte-identical Phase 3 research catalog (provenance) |
| `slforge/nextgen/contracts/source/EventKind.cs` | Vendored byte-identical SDK enum snapshot (provenance) |
| `slforge/nextgen/contracts/event-identity.golden.json` | Golden identity snapshot: implemented/allocation tables and output hashes |
| `tools/slforge-nextgen/seed_contracts.py` | Bootstrap from the vendored inputs; writes `events.v3.json` (re-running discards manual contract edits) |
| `tools/slforge-nextgen/generate_contracts.py` | Deterministic stdlib-only generator; `--check` for freshness |
| `tools/slforge-nextgen/validate_contracts.py` | Static identity/uniqueness/provenance/generation validator |
| `slforge/nextgen/SLForge.NextGen.Contracts/SLForge.NextGen.Contracts.csproj` | net8.0, nullable enabled, no package dependencies |
| `slforge/nextgen/SLForge.NextGen.Contracts/Generated/GeneratedEventContracts.g.cs` | Generated C# identity layer and damage payload types |
| `crates/slforge-nextgen-contracts/Cargo.toml` | std-only Rust crate, workspace-inherited metadata |
| `crates/slforge-nextgen-contracts/src/lib.rs` | Generated crate facade |
| `crates/slforge-nextgen-contracts/src/generated.rs` | Generated Rust identity layer |

`tools/slforge-nextgen/validate.ps1` belongs to Agent 5 and is intentionally not
part of this change.

## Decisions

### D-NG01-001 — One contract, generated identities

`events.v3.json` is the only place event identity is edited. C# and Rust outputs
are generated, checked in, and statically compared to the generator on every
validation run. No event id, route, EventKind, method or alias is duplicated as
hand-written data in a target language.

### D-NG01-002 — Preserve the 682 target identities

All 682 Phase 3 target IDs are preserved verbatim and in research-catalog order.
Target IDs are the stable identity anchor. Phase 3 public names remain
**provisional** unless they are the explicit damage names or frozen EventKind
names; they need an ADR before being treated as a published ABI.

### D-NG01-003 — EventKind allocation is append-only

1..77 are frozen from `slforge/SLForge.SDK/Events/EventKind.cs`. 78 is allocated to
NextGen `AfterDamage`. New values start at 79 and never renumber or reuse a value.
The existing C# SDK enum is not modified by this contract; the C# SDK 1..77 values
are unchanged.

### D-NG01-004 — Canonical damage pair

| | BeforeDamage (`SLF3.PLAYER.DAMAGE.PRE`) | AfterDamage (`SLF3.PLAYER.DAMAGE.POST`) |
| --- | --- | --- |
| EventKind | 5 (frozen) | 78 (additive) |
| Route | `BeforeDamage` | `AfterDamage` |
| Public method | `Hurting` | `AfterDamage` |
| Payload | `BeforeDamageArgs` | `AfterDamageArgs` |
| Cancellable | yes | no (read-only, post-commit) |
| Implemented | yes | yes |

`BeforeDamageArgs` is the mutable pre-proposal: `Amount` and `DamageType` are
settable; `IsCancelled`, `CancelReason` and `IsAllowed` are veto views;
`Cancel` is sticky and first-reason-wins; `Clone` and `CopyFrom` support staged
handler execution and rollback (cancellation is OR-ed, never cleared).
`AfterDamageArgs` is immutable and get-only.

### D-NG01-005 — Legacy identities without an SDK EventKind

Six existing SLForge subscription routes have no EventKind in the frozen SDK:
`AudioLogPlaybackStarted`, `FirearmAdsChanged`, `JoinedSnapshot`,
`WaitingForPlayersEntered`, `Scp049ResurrectionCompleted`, `Scp914ItemOutcome`.
Their route and legacy public method are preserved with `eventKind=null`. No
number is invented for them. Other legacy methods that differ from the event
public name (for example `Hurting` for `BeforeDamage`, `Added` for
`PlayerAdded`) are preserved as `publicMethod` and as a legacy alias.

### D-NG01-006 — Alias scheme and resolution

Aliases cover: legacy SLForge public methods/routes, renamed old public names
(for example `PlayerHurt` and `PlayerDamaged` for `AfterDamage`), and qualified
source contract names in the globally unique form
`sdk:Handler.Name` (for example `exiled:Player.Hurting`,
`labapi:PlayerEvents.Hurting`). Lower-case sdk labels are used consistently:
`exiled`, `labapi`, `slforge`.

Aliases are globally unique case-insensitively and must not shadow a public
name or an event id. Public-name and alias resolution is **exact
case-sensitive** in both generated languages (C# `StringComparer.Ordinal`, Rust
`str` equality).

### D-NG01-007 — Conflict precedence

1. Frozen SLForge EventKind 1..77 names, numbers, routes and public methods.
2. The explicit damage contract (BeforeDamage=5, AfterDamage=78, canonical names/routes).
3. Other existing SLForge routes/public methods, preserved without an EventKind.
4. Phase 3 target IDs (all 682 preserved verbatim, in catalog order).
5. Phase 3 provisional public names, payload proposals and aliases.

### D-NG01-008 — Documented source conflict: case-insensitive public-name collision

The Phase 3 research catalog contains two distinct targets whose provisional
public names differ only by case:

| Target ID | Public name |
| --- | --- |
| `SLF3.INVENTORY.DRY_FIRE_WEAPON.PRE` | `InventoryDryFiringWeapon` |
| `SLF3.INVENTORY.DRYFIR_WEAPON.PRE` | `InventoryDryfiringWeapon` |

Resolution: **preserve both, do not rename or merge.** Both are catalog-only with
`eventKind=null`. Exact-case resolution keeps them distinct at runtime. This is
recorded in `events.v3.json` under `provenance.knownSourceConflicts`, and the
validator reports it as a non-failing `WARN`. Case-insensitive uniqueness is
enforced only for the implemented/exposed damage slice; exact-case public-name
uniqueness is enforced for all 682.

## JSON shape

Top level: `schemaVersion`, `contractVersion`, `sourceOfTruth`, `generatedBy`,
`eventCount`, `allocationPolicy`, `provenance`, `events`.

Per event:

| Field | Type | Meaning |
| --- | --- | --- |
| `id` | string | Phase 3 target ID (stable identity) |
| `targetId` | string | Same value as `id` (explicit target naming) |
| `publicName` | string | Canonical public name |
| `aliases` | string[] | Compatibility aliases (globally unique, case-insensitive) |
| `route` | string \| null | Dispatch route, when allocated |
| `eventKind` | integer \| null | Allocated EventKind; null when catalog-only / no kind |
| `publicMethod` | string \| null | Legacy SLForge subscription method, when one exists |
| `domain` | string | Research taxonomy domain |
| `phase` | string | `pre`, `post`, `state`, `lifecycle`, or `review` |
| `cancellable` | boolean | Whether a cancellation surface is proposed |
| `payloadType` | string | Payload name |
| `implemented` | boolean | True only for BeforeDamage and AfterDamage |
| `source` | object | Catalog identity, legacy events/routes and raw source contracts |

`source.sourceContracts` items use `{sdk, handler, name}` and map to the qualified
alias `sdk:handler.name`.

## Generation

```powershell
# Regenerate all artifacts (byte-identical across runs/platforms; LF, UTF-8, no timestamps)
python tools/slforge-nextgen/generate_contracts.py

# Verify checked-in artifacts without writing
python tools/slforge-nextgen/generate_contracts.py --check
```

The generator is stdlib-only and reads only `events.v3.json`; it does not read
the research catalog or the SDK. The bootstrap `seed_contracts.py` is the only
script that reads the vendored source files. The generator also exposes
`render_csharp`, `render_rust_generated`, and `render_all` for the validator.

## Generated API

C# (`namespace SLForge.NextGen.Contracts`):

- `enum EventKind` (1..78)
- `readonly struct EntityId` (`long Value`, `None`, `IsEmpty`, equality/ordering)
- `BeforeDamageArgs` (mutable; `Clone`, `CopyFrom`, `Cancel`, `IsAllowed`)
- `AfterDamageArgs` (immutable)
- `EventDescriptor` (`Id`, `PublicName`, `Aliases`, `Route`, `EventKind`, `PublicMethod`, `Domain`, `Phase`, `Cancellable`, `PayloadType`, `Implemented`)
- `static class EventCatalog`: `All`, `Count`, `Implemented`, `BeforeDamage`, `AfterDamage`, `Resolve`/`TryResolve`, `GetByPublicName`/`TryGetByPublicName`, `GetById`/`TryGetById`, `GetByEventKind`/`TryGetByEventKind`, `GetByRoute`/`TryGetByRoute`

Rust (`slforge-nextgen-contracts`, std only):

- `EventKind` (`#[repr(u32)]`; `ALL`, `as_u32`, `from_u32`, `name`)
- `EventDescriptor` and `EVENTS: [EventDescriptor; 682]`
- `resolve`, `get`, `get_by_route`, `events`, `implemented`
- Damage constants `BEFORE_DAMAGE_*` and `AFTER_DAMAGE_*`

## Static validation

```powershell
python tools/slforge-nextgen/validate_contracts.py
```

Result of the last run in this worktree: **327 checks, 0 failures, 1 warning
(documented source conflict), RESULT: PASS**. This is a static identity,
uniqueness, provenance and generation-freshness check only. **No dotnet/cargo
build, runtime test, game server or network check was run.** The warning is the
D-NG01-008 collision; everything else is green.

The validator checks, among other things:

- all 682 target IDs exactly match the vendored catalog, in order, with no missing/extra IDs;
- public names unique exactly; aliases globally unique case-insensitively and never shadowing public names/ids;
- EventKind 1..77 preserved from the vendored snapshot and the live SDK `EventKind.cs` hash unchanged; `AfterDamage=78`; exactly two implemented events;
- routes/public methods preserved against the catalog; the 83 legacy public methods also match the live SDK subscription source methods exactly; the six legacy routes without a kind are checked explicitly;
- every source contract has its qualified alias; every allocated event carries route + EventKind + publicMethod + aliases;
- provenance hashes and the recorded source conflict;
- checked-in C#/Rust/golden outputs equal the generator output;
- C# and Rust enumerate the same 78 EventKinds and the same 682 `(id, publicName)` descriptors in order;
- the golden snapshot matches current contract/generated hashes.

## Provenance

- Contract SHA-256: `02180974f5201c440422b6595b077f38c887d08aab7e64e3502ad9584d001ce6`
- Research catalog SHA-256: `547c1c24cc6655d7dde3b71e92a0b04bf2c95d1f711b18e7eaeb5d7356b480f9`
- SDK EventKind snapshot SHA-256: `5dc18b86eacd1f5ed288764c97b78e79dfeff56513005ea3bcfdad192dafd033`
- Source commit: `21c7007893e9b33ed832d0405c1264f962757b06`
- Research base commit: `0ec0ca93e071311803cf750ba1f230bd3febbe85`

The golden snapshot records current hashes for the contract and generated C#
and Rust files; trust the validator output over hashes transcribed here if the
contract changes.

## Known gaps / next tasks

- No compilation has been attempted. C# nullable/API surface and Rust type
  checking still need a normal build once builders are available; runtime tests
  belong to Agent 2/Agent 5.
- Only BeforeDamage/AfterDamage are executable. The other 680 identities are
  identity-only; payload types and behavior for them remain future increments.
- The six legacy no-kind routes are preserved as identities but have no
  EventKind, route contract change, or implementation here.
- `InventoryDryFiringWeapon` / `InventoryDryfiringWeapon` needs a future naming
  ADR (one may be renamed once the research owner confirms intent). Both are
  intentionally preserved now.
- Phase 3 public names remain provisional; publication requires an ADR.
- Do not edit generated files by hand; regenerate and re-run the validator.

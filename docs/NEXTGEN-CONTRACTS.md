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
| Existing C# SDK EventKind 1..77 | **unchanged** (parsed in order against the vendored snapshot); `AfterDamage = 78` is the only allowed additive suffix |

## Files

| Path | Role |
| --- | --- |
| `slforge/nextgen/contracts/events.v3.json` | Single hand-edited source of truth (schemaVersion 3, contractVersion 3.0.0) |
| `slforge/nextgen/contracts/source/target-catalog.json` | Vendored byte-identical Phase 3 research catalog (provenance) |
| `slforge/nextgen/contracts/source/EventKind.cs` | Vendored pre-Stage-3 SDK enum snapshot for the frozen 1..77 kinds (provenance) |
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

### D-NG01-008 — Case-insensitive dry-fire collision (resolved; name fixed by D-016)

The Phase 3 research catalog contains two distinct targets for the same native
pre-commit dry-fire operation whose provisional public names differ only by
case:

| Target ID | Raw catalog name | Resolved public name | Source alias | Disposition |
| --- | --- | --- | --- | --- |
| `SLF3.INVENTORY.DRY_FIRE_WEAPON.PRE` | `InventoryDryFiringWeapon` | `InventoryDryFiringWeapon` | `labapi:PlayerEvents.DryFiringWeapon` | canonical |
| `SLF3.INVENTORY.DRYFIR_WEAPON.PRE` | `InventoryDryfiringWeapon` | `InventoryDryFireWeapon` | `exiled:Player.DryfiringWeapon` | deprecated duplicate |

**Resolution (lead decision stage2-01, approved):** preserve both target IDs and
resolve the collision from source semantics rather than dropping or merging a
target. Both targets are catalog-only with `eventKind=null`, no route, no public
method and `implemented=false`; no EventKind, route, public method or implemented
flag was allocated by this change. The canonical target is the source-confirmed
LabAPI `PlayerEvents.DryFiringWeapon` pre event. The EXILED
`Player.DryfiringWeapon` target is the same pre-commit operation at the same
native firearm dry-fire sites (`AutomaticActionModule.UpdateServer`,
`DoubleActionModule.FireDry`; EXILED additionally patches
`PumpActionModule.ShootOneBarrel`) and is retained as a deprecated duplicate.
`docs/SLFORGE.md` corroborates the LabAPI current pair and the legacy EXILED
spelling.

**Stage 3 update (lead decision D-016, approved):** the source-qualified
placeholder `ExiledInventoryDryFiringWeapon` (payload
`ExiledInventoryDryFiringWeaponArgs`) is replaced by the neutral,
non-jurisdiction name `InventoryDryFireWeapon` (payload
`InventoryDryFireWeaponArgs`). The new spelling states only the inventory
dry-fire operation and does not collide case-insensitively with canonical
`InventoryDryFiringWeapon`. This supersedes the public-name choice in D-014;
D-014 remains historical. The target ID, aliases, deprecation status and raw
provenance are unchanged, so source identity remains recoverable through the
ID, `exiled:Player.DryfiringWeapon`, `source.catalogPublicName`,
`sourceContracts` and `knownSourceConflicts`.

The raw catalog spelling `InventoryDryfiringWeapon` is **not** retained as an
alias, because it case-folds to the same key as canonical
`InventoryDryFiringWeapon`. It remains available as
`source.catalogPublicName` on the duplicate. Both source aliases stay on their
owning targets. This is recorded in `events.v3.json` under
`provenance.knownSourceConflicts`; the validator enforces case-insensitive
public-name uniqueness across all 682 records and asserts the resolved names,
both target IDs, both source aliases, the raw-catalog provenance and the
approved rename allowlist. The only permitted public-name change is the
duplicate's neutral `publicName` (and its matching payload type); all other 681
public names must remain unchanged.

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

Result of the last run in this worktree: **336 checks, 0 failures, 0 warnings,
RESULT: PASS**. This is a static identity, uniqueness, provenance and
generation-freshness check only. **No dotnet/cargo build, runtime test, game
server or network check was run.**

The validator checks, among other things:

- all 682 target IDs exactly match the vendored catalog, in order, with no missing/extra IDs;
- public names are unique case-insensitively across all 682 records (the dry-fire collision is resolved); aliases are globally unique case-insensitively and never shadow public names/ids;
- EventKind 1..77 preserved in order from the vendored snapshot, with the live SDK `EventKind.cs` adding exactly `AfterDamage = 78` and no other suffix; exactly two implemented events;
- routes/public methods preserved against the catalog with one explicit allowlist exception for the approved dry-fire `publicName`/`payloadType` rename; the 83 legacy public methods also match the live SDK subscription source methods exactly; the six legacy routes without a kind are checked explicitly;
- the dry-fire resolution evidence, both target IDs, both resolved names, both source aliases, the raw `source.catalogPublicName`, the resolution provenance and the approved rename allowlist;
- the Stage 2 no-drift baseline for target IDs, ordered aliases, EventKind allocation, routes and public methods unchanged since `f826636f`, plus the fixed counts (682 events, 78 allocated kinds, 806 aliases);
- every source contract has its qualified alias; every allocated event carries route + EventKind + publicMethod + aliases;
- provenance hashes and the recorded resolved source conflict;
- checked-in C#/Rust/golden outputs equal the generator output;
- a strict generated C# ↔ Rust identity gate that parses **every** `EventKind` variant and **every** `EventDescriptor` line, then compares ids, kinds, public names, ordered aliases, routes, public methods, domains, phases, cancellable flags, payload types and implemented flags, plus both enum maps and counts, in order. It also checks the resolved dry-fire name and `source.catalogPublicName` provenance. The gate runs a negative drift self-test that mutates generated/contract inputs in memory and requires each mutation to be rejected (currently 16/16);
- the golden snapshot matches current contract/generated hashes.

The strict gate lives in `tools/slforge-nextgen/contract_identity_gate.py`; the
validator imports it directly and requires no compiler or runtime. It replaces
the earlier regex/token-based C#↔Rust parity checks.

## Provenance

- Contract SHA-256: `31fb8c6d224ec7fac1fbc3ce303f1eabc6f7ebda48e81200f9971164feac8e63`
- Research catalog SHA-256: `547c1c24cc6655d7dde3b71e92a0b04bf2c95d1f711b18e7eaeb5d7356b480f9`
- SDK EventKind snapshot SHA-256 (frozen 1..77 baseline): `5dc18b86eacd1f5ed288764c97b78e79dfeff56513005ea3bcfdad192dafd033`
- Live SDK EventKind.cs SHA-256 (Stage 3, D-017-authorized additive `AfterDamage = 78`): `218e801b74c80e38fc1aa0f46796977264e17e3425cfd031508d14a73e43c9d9`
- Source commit: `21c7007893e9b33ed832d0405c1264f962757b06`
- Research base commit: `0ec0ca93e071311803cf750ba1f230bd3febbe85`
- Stage 2 identity baseline commit: `f826636f2fafcb237035905b9840e8243fa89d52`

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
- The dry-fire case collision is resolved (see D-NG01-008 and D-016): both
  target IDs are preserved, the LabAPI target owns `InventoryDryFiringWeapon`
  and the EXILED duplicate is the deprecated, neutral
  `InventoryDryFireWeapon` with source provenance retained. Both remain
  catalog-only until an implementation increment allocates a kind, route or
  method.
- Phase 3 public names remain provisional; publication requires an ADR.
- Do not edit generated files by hand; regenerate and re-run the validator.

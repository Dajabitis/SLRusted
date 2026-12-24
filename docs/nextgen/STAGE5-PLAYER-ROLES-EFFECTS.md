# Stage 5 — Player, Roles, Effects and Damage Contract Map

Task: `task-58` (A2, contracts-codegen). This is a static readiness map, not an
implementation record. No code, build, test or runtime was changed or executed
for this document.

**Gate.** S4-01 production registration/runtime acceptance has not been confirmed
on the current Stage 4 board. The work below is `PLANNED` unless it is already in
the tree. Do not mass-implement or expand the executable event set until the Lead
confirms S4-01 runtime acceptance.

Evidence labels used only here:

- `STATIC VERIFIED` — read directly from the named source/JSON in this worktree.
- `IMPLEMENTED` — already present in the tree (still not runtime-accepted here).
- `PLANNED` — proposed work, not in the tree.
- `NOT RUN` — no build, test or runtime execution was performed.

Repository root for all relative paths below:
`D:\SLRusted-Coordination\SLForge-NextGen`.

## 1. Findings at a glance

The P3-MVP slice of the `player` and `effect` target domains contains **78
events** (`delivery_phase == "P3-MVP"`):

| Capability | Events | Have EventKind + route | NextGen `implemented` |
|---|---:|---:|---:|
| `damage_health` | 11 | 4 | 2 (`BeforeDamage`, `AfterDamage`) |
| `roles_spawn` | 9 | 2 | 0 |
| `effects` | 16 | 5 | 0 |
| `session` | 17 | 2 | 0 |
| `admin_moderation` | 9 | 0 | 0 |
| `item_weapon_use` (player-domain subset) | 10 | 0 | 0 |
| `profile` | 5 | 1 | 0 |
| `inventory_pickup` | 1 | 0 | 0 |
| **Total** | **78** | **14** | **2** |

Key facts:

1. **Only 2 of 78** events are NextGen-implemented: `BeforeDamage`
   (`SLF3.PLAYER.DAMAGE.PRE`) and `AfterDamage` (`SLF3.PLAYER.DAMAGE.POST`).
   `STATIC VERIFIED` from `events.v3.json`, `implemented` flags.
2. **14 of 78** have an allocated `EventKind` and route. The other 64 are identity
   only and are not executable in this increment. `STATIC VERIFIED`.
3. The 11 damage/health events are **7 pre / 4 post**. Four have a native legacy
   dispatch: `BeforeDamage`, `AfterDamage`, `PlayerDied`, `PlayerHealed`. Seven
   have no native ingress. `STATIC VERIFIED`.
4. `BeforeRoleChange` has an existing native legacy dispatch, but no NextGen
   runtime route. `RoleChanged` has an EventKind/route but **no native
   `sl_plugin_api::RoleChanged` dispatch was found**. `STATIC VERIFIED`.
5. The effect hooks that exist natively are the four custom-effect callbacks and
   `EffectStateChanged`. The remaining 11 effect events have no hook found.
   `STATIC VERIFIED`.
6. The NextGen event runtime currently has a dispatch pipeline only for
   `BeforeDamage`/`AfterDamage`. Other event kinds are rejected for subscription
   by `ArgsTypeFor`. This is the first runtime blocker for every planned event.
   `STATIC VERIFIED` at `EventBus.cs:138-144`, `EventBus.cs:501-502`.
7. The MVP marker is the `delivery_phase` field in
   `target-catalog.json`, not a field in `events.v3.json`. `STATIC VERIFIED`.

## 2. Source model and scope

Primary sources:

- `slforge/nextgen/contracts/events.v3.json` — 682 identities, EventKind, route,
  public name, aliases, `implemented`, allocation policy.
- `slforge/nextgen/contracts/source/target-catalog.json` — the P3 research catalog;
  supplies `delivery_phase`, capability, cancellation, arguments, mutability,
  `acceptance_refs`, and type conflicts.
- `crates/slforge-nextgen-contracts/src/generated.rs` — Rust descriptors.
- `slforge/nextgen/SLForge.NextGen.Contracts/Generated/GeneratedEventContracts.g.cs`
  — C# descriptors.

Join key is the catalog `target_id` ↔ v3 `id`. The count in scope was produced by
filtering catalog events on `domain in {player, effect}` and
`delivery_phase == "P3-MVP"`.

Scope boundaries:

- `effects` capability uses the `effect` domain. All 16 are in scope.
- `player` domain contributes 62 events; all 78 = 62 + 16.
- The broader `item_weapon_use` capability also contains 24 `inventory` domain
  events. Those belong to A3's inventory/weapons map, not to this 78. Likewise
  most of the 101 inventory-domain MVP events are not here.
- `session` and `admin_moderation` player events are included in the inventory and
  plan because they live in the player domain, but they are candidate follow-on
  work after the damage → roles → effects waves; see §9.
- Where v3 and the catalog disagree on a name, use the v3 canonical name as the
  NextGen ABI and keep the catalog name as provenance/alias. The only such case in
  this scope is `SLF3.PLAYER.DAMAGE.POST`: catalog `PlayerHurt`, v3 canonical
  `AfterDamage`. `AfterDamage` is already implemented. `STATIC VERIFIED`.

## 3. Damage/health — the 11 MVP events

All eleven are in the `damage_health` capability. Seven are pre, four are post.

### 3.1 Contract identity

| Target ID | Canonical name | Phase | Cancel | EventKind / route | NextGen | Payload | Mutable in pre |
|---|---|---|---|---:|---|---|---|
| `SLF3.PLAYER.DAMAGE.PRE` | `BeforeDamage` | pre | yes | 5 / `BeforeDamage` | IMPLEMENTED | `BeforeDamageArgs` | `DamageHandler`, `Amount`, `Damage` |
| `SLF3.PLAYER.DIE.PRE` | `PlayerDying` | pre | yes | — | PLANNED | `PlayerDyingArgs` | `DamageHandler` |
| `SLF3.PLAYER.HEAL.PRE` | `PlayerHealing` | pre | yes | — | PLANNED | `PlayerHealingArgs` | `Amount` |
| `SLF3.PLAYER.APPLY_DAMAGE_HITREG.PRE` | `PlayerHitregApplyingDamage` | pre | yes | — | PLANNED | `PlayerHitregApplyingDamageArgs` | `HitscanResult` |
| `SLF3.PLAYER.DAMAGE_SHOOT_TARGET.PRE` | `PlayerDamagingShootingTarget` | pre | yes | — | PLANNED | `PlayerDamagingShootingTargetArgs` | `Amount`, `Distance` |
| `SLF3.PLAYER.DAMAGE_WINDOW.PRE` | `PlayerDamagingWindow` | pre | yes | — | PLANNED | `PlayerDamagingWindowArgs` | `Handler` |
| `SLF3.PLAYER.RESURRECT_SCP1509.PRE` | `PlayerScp1509Resurrecting` | pre | yes | — | PLANNED | `PlayerScp1509ResurrectingArgs` | `RevivedPlayer`, `RespawnRole` |
| `SLF3.PLAYER.DAMAGE.POST` | `AfterDamage` (catalog: `PlayerHurt`) | post | no | 78 / `AfterDamage` | IMPLEMENTED | `PlayerHurtArgs` | — |
| `SLF3.PLAYER.DIE.POST` | `PlayerDied` | post | no | 7 / `PlayerDied` | PLANNED | `PlayerDiedArgs` | — |
| `SLF3.PLAYER.HEAL.POST` | `PlayerHealed` | post | no | 8 / `PlayerHealed` | PLANNED | `PlayerHealedArgs` | — |
| `SLF3.PLAYER.RESURRECT_SCP1509.POST` | `PlayerScp1509Resurrected` | post | no | — | PLANNED | `PlayerScp1509ResurrectedArgs` | — |

Arguments for the pre events (for ABI/type work):

- `BeforeDamage`: `Amount, Attacker, AttackerConnectionId, AttackerIdentity,
  Damage, DamageHandler, IsAllowed, IsCancelled, IsInstantKill, Kind, MaxDamage,
  Player, Translation, VictimConnectionId, VictimIdentity`.
- `PlayerDying`: `Attacker, DamageHandler, IsAllowed, IsCancelled, ItemsToDrop,
  Player`.
- `PlayerHealing`: `Amount, IsAllowed, IsCancelled, Player`.
- `PlayerHitregApplyingDamage`: `FirearmItem, HitregModuleBase, HitscanResult,
  IsAllowed, IsCancelled, Item, Player`.
- `PlayerDamagingShootingTarget`: `Amount, DamageHandler, Distance, HitLocation,
  IsAllowed, IsCancelled, Item, Player, ShootingTarget`.
- `PlayerDamagingWindow`: `Handler, IsAllowed, IsCancelled, Player, Window`.
- `PlayerScp1509Resurrecting`: `IsAllowed, IsCancelled, Item, KilledPlayer,
  Player, RespawnRole, RevivedPlayer`.

Arguments for the post events:

- `AfterDamage`: `Amount, Attacker, DamageHandler, HandlerOutput, Player`.
- `PlayerDied`: 19 arguments, including `Attacker`, `AttackerConnectionId`,
  `AttackerIdentity`, `ConnectionId`, `Damage`, `DamageHandler`,
  `IncarnationIdentity`, `Kind`, `NetId`, `OldCameraRotation`, `OldPosition`,
  `OldRole`, `OldVelocity`, `Player`, `PlayerId`, `PlayerIncarnation`, `Ragdoll`,
  `TargetOldRole`, `Translation`.
- `PlayerHealed`: `Amount, ConnectionId, HealedAmount, HealthAfter,
  IncarnationIdentity, LastAmount, NetId, Player, PlayerId, PlayerIncarnation`.
- `PlayerScp1509Resurrected`: `Item, KilledPlayer, Player, RespawnRole,
  RevivedPlayer`.

`STATIC VERIFIED` from `target-catalog.json` and `events.v3.json`.

### 3.2 Existing runtime routes and native ingress

| Event | Existing native ingress (`sl-plugin-api`) | NextGen route state | Missing step |
|---|---|---|---|
| `BeforeDamage` | `session.rs:10158` dispatch; event built at `10160` | IMPLEMENTED: NextGen pre route and host ingress | None for the existing vertical slice |
| `AfterDamage` | `session.rs:10411` event build, `10429` post-commit dispatch. Only after a confirmed commit | IMPLEMENTED: NextGen post route and host ingress | None for the existing vertical slice |
| `PlayerDied` | `session.rs:9603` handler check, `9609` dispatch, after drops/ragdoll and zeroed health, before the spectator transition | No NextGen route | Typed NextGen payload, host ingress, NextGen dispatch bridge, EventKind/route |
| `PlayerHealed` | `session/admin.rs:1223` handler check, `1230` dispatch, centralized in `set_health` | No NextGen route | Same |
| `PlayerDying` | None found | None | New pre hook at the top of `kill_with_drops` (`session.rs:9401`) before drops/ragdoll/health mutation |
| `PlayerHealing` | None found | None | New pre hook inside `set_health` (`session/admin.rs:1191`) before clamping/applying the amount |
| `PlayerHitregApplyingDamage` | None found | None | New pre hook in the hitreg application path (see `session/hitreg.rs:514` fire path); needs a defined commit/rollback behavior for a mutated `HitscanResult` |
| `PlayerDamagingShootingTarget` | None found | None | New pre hook at the shooting-target damage entry (`admin_toys.rs:2021`) |
| `PlayerDamagingWindow` | None found | None | New pre hook at `BreakableWindow.apply_damage` / `apply_damage_by` (`windows.rs:102`, `124`) |
| `PlayerScp1509Resurrecting` | None found | None | New pre hook in the SCP-1509 kill/resurrection path (`scp1509.rs:291`, `382`) before the target is committed/revived |
| `PlayerScp1509Resurrected` | None found | None | New post hook only after revival and role assignment have committed |

The legacy native callbacks are **not** NextGen routes. For example, the host
advertises legacy `BeforeRoleChange` and `BeforeCustomEffect` callbacks in
`GetGameEvents.cs:41-44`, `61-64`; only the damage callbacks have a NextGen
dispatcher at this point. `STATIC VERIFIED`.

### 3.3 The existing vertical slice

`BeforeDamage` is the reference producer:

1. Native `deal_damage` calls the native bus at `session.rs:10158`; the NextGen
   ingress receives a proposal.
2. NextGen dispatches pre handlers against a staged private copy, validates
   mutations, and returns `IsAllowed` / chosen fields to native.
3. Native remains the sole owner of health; it applies the accepted amount.
4. `AfterDamage` is built at `session.rs:10411` and dispatched at `10429` after
   the commit. It is read-only. No post event is emitted for a cancelled or failed
   commit.

The NextGen-specific host callbacks are gated by the damage feature flags and the
`AfterDamage` route (`GetGameEvents.cs:78-88`; `GameRouteOptions.cs:10-11`,
`42`). `STATIC VERIFIED`.

### 3.4 Damage semantics and risks

- **Death/spectator cancellation exception.** `BeforeRoleChange` is deliberately
  skipped for the non-cancellable death → spectator role transition
  (`session.rs` role-change path; `BeforeRoleChange` dispatch at `7996`). The
  catalog marks `SLF3.PLAYER.CHANGE_ROLE.PRE` cancellable with no exception. The
  Stage 5 contract must document whether the new native guard is an explicit
  death-path exception and how a subscription observes it. Do not silently make
  death cancellable. `STATIC VERIFIED` for the existing skip; `PLANNED` for the
  contract note.
- **`PlayerDying` must precede irreversible world work.** The existing
  `PlayerDied` dispatch is after drops, ragdoll and health zeroing
  (`session.rs:9595-9610`). A new pre event cannot be bolted onto that point; it
  needs a commit boundary at the top of `kill_with_drops`. This is a structural
  change, not just another callback.
- **SCP-1509 ordering.** Revive/resurrect crosses death, spectator eligibility,
  role assignment and the `Scp1509Resurrected` status effect. The pre/post pair
  must be placed around those commits without emitting a fake death or duplicate
  role events. The revival path is in `scp1509.rs` and the death path is shared in
  `session.rs`; coordinate one owner for each event.
- **World targets are not players.** `PlayerDamagingShootingTarget` and
  `PlayerDamagingWindow` are in `damage_health` but target breakable windows and
  shooting targets. They do not fit the existing `Victim`/`VictimRevision` damage
  identity. They need an object target handle/revision model or an explicit
  documented exception before implementation.
- **Hitreg mutation is an engine object.** `PlayerHitregApplyingDamage` allows
  mutating `HitscanResult`. It cannot expose a raw engine reference across the
  managed boundary without an ownership/commit design. Treat this as a later
  damage sub-wave.
- **Healing amount and clamping.** `PlayerHealing` is pre-clamp and
  `PlayerHealed` reports the effective after-state (`HealedAmount`, `HealthAfter`,
  `LastAmount`). The hook must use the single `set_health` path so admin and
  gameplay heal sources do not diverge.
- **Late `PlayerDied` vs early death pre.** The documented order in §3.4 needs a
  runtime test: `PlayerDying` (pre commit) → damage commit → `PlayerDied` (post,
  once) → death role transition. `PlayerDied` must not fire on a vetoed
  `BeforeDamage` or vetoed `PlayerDying`.

## 4. Roles and spawn — 9 MVP events

### 4.1 Contract identity

| Target ID | Canonical name | Phase | Cancel | EventKind / route | NextGen | Payload | Mutable |
|---|---|---|---|---:|---|---|---|
| `SLF3.PLAYER.CHANGE_ROLE.PRE` | `BeforeRoleChange` | pre | yes | 6 / `BeforeRoleChange` | PLANNED | `BeforeRoleChangeArgs` | `NewRole`, `ChangeReason`, `SpawnFlags`, `ShouldPreserveInventory`, `Reason` |
| `SLF3.PLAYER.SPAWN.PRE` | `PlayerSpawning` | pre | yes | — | PLANNED | `PlayerSpawningArgs` | `UseSpawnPoint`, `SpawnLocation`, `HorizontalRotation`, `Position`, `SpawningRotation`, `IsRotationModified` |
| `SLF3.PLAYER.LOADOUT_RECEIVE.PRE` | `PlayerReceivingLoadout` | pre | yes | — | PLANNED | `PlayerReceivingLoadoutArgs` | `InventoryReset` |
| `SLF3.PLAYER.RAGDOLL_SPAWN.PRE` | `PlayerSpawningRagdoll` | pre | yes | — | PLANNED | `PlayerSpawningRagdollArgs` | `Position`, `Rotation`, `Scale`, `RagdollScale`, `Role`, `Nickname`, `Info`, `DamageHandlerBase` |
| `SLF3.PLAYER.CHANGE_ROLE.POST` | `RoleChanged` | post | no | 1 / `RoleChanged` | PLANNED | `RoleChangedArgs` | — |
| `SLF3.PLAYER.SPAWN.POST` | `PlayerSpawned` | post | no | — | PLANNED | `PlayerSpawnedArgs` | — |
| `SLF3.PLAYER.LOADOUT_RECEIVE.POST` | `PlayerReceivedLoadout` | post | no | — | PLANNED | `PlayerReceivedLoadoutArgs` | — |
| `SLF3.PLAYER.RAGDOLL_SPAWN.POST` | `PlayerSpawnedRagdoll` | post | no | — | PLANNED | `PlayerSpawnedRagdollArgs` | — |
| `SLF3.PLAYER.CHANGE_ROLE.STATE` | `PlayerChangedRole` | state | no | — | PLANNED | `PlayerChangedRoleArgs` | — |

`STATIC VERIFIED` from the catalog and v3; all rows except the two existing kinds
are catalog-only.

### 4.2 Existing routes and missing ingress

- **`BeforeRoleChange`**: native legacy dispatch at `session.rs:7996-...`. No
  NextGen dispatcher. `RoleChangeCompleted` at `session.rs:8383` and `8551` is a
  different legacy event and must not be used as a substitute. The new pre
  threshold must still allow only the validated mutated fields to reach the role
  commit, and must preserve the death → spectator exception.
- **`RoleChanged`**: route/kind 1 already reserved, but no native
  `sl_plugin_api::RoleChanged` dispatch found. Add a post emit after the role/spawn
  commit in `change_role_inner`; never emit on veto/failure.
- **`PlayerSpawning` / `PlayerSpawned`**: insert around the spawn commit in the
  same role/spawn path. Spawn transform fields are Unity-style structs; use stable
  DTOs and define whether a handler can override spawn point, position and
  rotation. Spawn is reachable from several flows (respawn, admin, revives), so
  instrument the common helper, not one caller.
- **`PlayerReceivingLoadout` / `PlayerReceivedLoadout`**: the loadout commit is in
  `inventory.rs:3581` / `3610` / `3624` (`grant_loadout` family). The pre event
  includes `InventoryReset`; post includes `Items` and `Ammo`. Preserve the
  inventory owner (A3) and ensure one emit per grant.
- **`PlayerSpawningRagdoll` / `PlayerSpawnedRagdoll`**: the ragdoll model and
  spawn helpers are in `damage.rs:1592` and nearby; death paths additionally call
  `kill_with_drops`. Define one common ragdoll-spawn boundary so a player death
  does not produce duplicate post events. Pre has engine-typed fields
  (`DamageHandlerBase`, `Info`), so typed snapshots are required.
- **`PlayerChangedRole` (state)**: emit after the role commit and after
  `RoleChanged`; it is the state view, not a second veto opportunity.

### 4.3 Role-specific contract risks

- `BeforeRoleChange` has `type_conflicts: ["ChangeReason"]`; the final scalar
  representation and the allowed mutation range for `ChangeReason`/`NewRole` must
  be frozen before exposing it. Invalid/unsupported enum values should fail
  validation, not silently fall through.
- The catalog marks `BeforeRoleChange` cancellable. If the new native guard is
  indeed skipped for death → spectator, that fact must be in the public contract
  and tested (a cancellation request cannot revive a killing blow).
- `PlayerSpawning` may be raised from flows that already committed items or a
  role. Its cancellation policy needs a rollback story; prefer placing the event
  before only the spawn-specific commit where possible.
- Role events depend on the damage endpoint ordering (death and SCP-1509 revive
  cause role changes).

## 5. Effects — 16 MVP events

### 5.1 Contract identity

| Target ID | Canonical name | Phase | Cancel | EventKind / route | NextGen | Payload | Mutable |
|---|---|---|---|---:|---|---|---|
| `SLF3.EFFECT..PRE` | `EffectUpdatingEffect` | pre | yes | — | PLANNED | `EffectUpdatingEffectArgs` | `Intensity`, `Duration` |
| `SLF3.EFFECT.APPLY_CUSTOM.PRE` | `BeforeCustomEffectApplied` | pre | yes | 74 / `BeforeCustomEffectApplied` | PLANNED | `BeforeCustomEffectAppliedArgs` | `Intensity`, `DurationSeconds`, `HealPerSecond` |
| `SLF3.EFFECT.FLASHLIGHT_TOGGLE.PRE` | `EffectTogglingFlashlight` | pre | yes | — | PLANNED | `EffectTogglingFlashlightArgs` | `NewState` |
| `SLF3.EFFECT.FLASHLIGHT_TOGGLE_WEAPON.PRE` | `EffectTogglingWeaponFlashlight` | pre | yes | — | PLANNED | `EffectTogglingWeaponFlashlightArgs` | `NewState` |
| `SLF3.EFFECT.NOCLIP_TOGGLE.PRE` | `EffectTogglingNoclip` | pre | yes | — | PLANNED | `EffectTogglingNoclipArgs` | — |
| `SLF3.EFFECT.RADIO_TOGGLE.PRE` | `EffectTogglingRadio` | pre | yes | — | PLANNED | `EffectTogglingRadioArgs` | `NewState` |
| `SLF3.EFFECT.RECEIVE.PRE` | `EffectReceivingEffect` | pre | yes | — | PLANNED | `EffectReceivingEffectArgs` | `Duration`, `Intensity` |
| `SLF3.EFFECT.APPLY_CUSTOM.POST` | `CustomEffectApplied` | post | no | 75 / `CustomEffectApplied` | PLANNED | `CustomEffectAppliedArgs` | — |
| `SLF3.EFFECT.CUSTOM_REMOVE.POST` | `CustomEffectRemoved` | post | no | 76 / `CustomEffectRemoved` | PLANNED | `CustomEffectRemovedArgs` | — |
| `SLF3.EFFECT.CUSTOM_TICK.POST` | `CustomEffectTicked` | post | no | 77 / `CustomEffectTicked` | PLANNED | `CustomEffectTickedArgs` | — |
| `SLF3.EFFECT.FLASHLIGHT_TOGGLE.POST` | `EffectToggledFlashlight` | post | no | — | PLANNED | `EffectToggledFlashlightArgs` | — |
| `SLF3.EFFECT.FLASHLIGHT_TOGGLE_WEAPON.POST` | `EffectToggledWeaponFlashlight` | post | no | — | PLANNED | `EffectToggledWeaponFlashlightArgs` | — |
| `SLF3.EFFECT.NOCLIP_TOGGLE.POST` | `EffectToggledNoclip` | post | no | — | PLANNED | `EffectToggledNoclipArgs` | — |
| `SLF3.EFFECT.RADIO_TOGGLE.POST` | `EffectToggledRadio` | post | no | — | PLANNED | `EffectToggledRadioArgs` | — |
| `SLF3.EFFECT..STATE` | `EffectUpdatedEffect` | state | no | — | PLANNED | `EffectUpdatedEffectArgs` | — |
| `SLF3.EFFECT.CHANGE_STATE.STATE` | `EffectStateChanged` | state | no | 9 / `EffectStateChanged` | PLANNED | `EffectStateChangedArgs` | — |

The two empty target segments (`SLF3.EFFECT..PRE`, `SLF3.EFFECT..STATE`) are exact
catalog IDs. Do not invent a normalized target ID. `STATIC VERIFIED`.

### 5.2 Existing routes and native ingress

Existing native hooks (`STATIC VERIFIED`):

- `BeforeCustomEffectApplied` — `session/custom_effects.rs:162-...`.
- `CustomEffectApplied` — `session/custom_effects.rs:199-...`.
- `CustomEffectRemoved` — `session/custom_effects.rs:50-...`, also relayed from
  `admin.rs:2609-2624`.
- `CustomEffectTicked` — `session/custom_effects.rs:415-...`.
- `EffectStateChanged` — `session/admin.rs:1373-1386`.

No native hook was found for: `EffectUpdatingEffect`, `EffectReceivingEffect`,
`EffectUpdatedEffect`, or any of the flashlight/no-clip/radio toggle pre/post
events. The existing legacy `RadioToggled` (`inventory.rs:1043`, etc.) is **not**
`EffectTogglingRadio`/`EffectToggledRadio`; do not route one as the other. Likewise
the legacy host `StockEffectState` wire callback is not the `EffectStateChanged`
NextGen event.

Missing hooks and proposed insertion points:

- Custom-effect family: reuse the existing custom-effect apply/remove/tick entry
  points but dispatch through the NextGen route as well as (or instead of) the
  legacy callback, with single delivery. The pre hook must stage
  `DurationSeconds`/`Intensity`/`HealPerSecond`, validate against the max values,
  and apply only the accepted values.
- `EffectStateChanged`: central stock-effect state mutation in `effects.rs`
  (`enable`, `change_state`, `set_state`, `disable` and nearby functions). The
  current hook at `admin.rs` is not yet a guarantee that every state mutation path
  emits.
- `EffectUpdatingEffect` / `EffectUpdatedEffect` and `EffectReceivingEffect`: add
  hooks around the central stock-effect update/receive paths in `effects.rs`.
  These are separate from the custom-effect callbacks.
- Toggle families:
  - flashlight: locate the flashlight attachment toggle path; no current effect
    hook was found.
  - noclip: the admin/noclip toggle path; no hook found.
  - radio: `inventory.rs` has radio state transitions, but the existing event is
    a different legacy event. Add a distinct NextGen event or a documented
    adapter, not an alias.
  - For each pair, the pre event fires before the state flips, and the post event
    only after the commit.

### 5.3 Effect-specific constraints

- **Custom-effect tick volume.** `CustomEffectTicked` is per tick. It must be
  gated on the presence of active NextGen subscriptions/route interest to avoid
  work on the hot path. Ensure handler exceptions cannot break effect ticking.
- **Empty argv segments.** Contracts use the exact IDs above; any route builder
  that derives from ID segments without an allowlist is unsafe.
- **Mutation scope.** The pre events only allow the listed numeric fields. Do not
  expose the effect instance or the full player object as mutable.
- **State event duplication.** `EffectUpdatedEffect`, `EffectStateChanged`, and
  `EffectUpdatedEffect` semantics overlap. Decide which is the authoritative
  state notification so subscribers do not receive two interpretations.
  `EffectStateChanged` has a stock-effect identity; `EffectUpdatedEffect` is
  catalog-only. This is a public API decision.
- **Cross-domain ownership.** Some effect sources are inventory items and admin
  commands. A3 owns those item flows; coordinate the producer boundary so the
  effect group emits only once.

## 6. Remaining player-domain events — 42 total

These are part of the 78 but are not in the first three A2 waves. They still need
owners and native ingress before the 78-event slice is complete.

| Capability | Count | Events / notes |
|---|---:|---|
| `session` | 17 | Join/leave lifecycle, auth, pocket dimension, hazard entry/exit. `PlayerJoined` (kind 3) and `PlayerLeaving` (kind 4) have identities; no NextGen dispatch. Some join/leave paths are security-sensitive and owned by the lifecycle/host team. |
| `admin_moderation` | 9 | Ban, kick, mute, admin-chat and valid-command events. They are permission/audit sensitive; likely A4/admin ownership, with A2 only providing the player identity contract. None has EventKind. |
| `item_weapon_use` (player-domain subset) | 10 | Hit/hitmarker/shoot/hitmarker pre/post plus Micro-HID energy and shooting-target interaction. Depends on A3's item/weapon use ingress. None has EventKind. |
| `profile` | 5 | Voice message pre events, spectate change, and `SpectatingTargetChanged` (kind 54). Mostly player/host identity and observation. |
| `inventory_pickup` | 1 | `PlayerDroppingNothing` (pre, cancellation not supported). It does not fit a useful veto model; treat as observation/state only or defer. |

The full list is in Appendix A. All are `PLANNED` unless a v3 EventKind/route
exists, and none is NextGen-implemented.

## 7. Runtime path every new event must complete

For each WPs in §9, the full path is:

1. **Native producer** — occurrence in `crates/sl-game` at a concrete call site;
   build the typed event and call the native bus.
2. **Native API contract** — add the type/route to `crates/sl-plugin-api` if it
   does not exist, and make sure the event is emitted once per occurrence.
3. **Native → managed wire** — add a host callback/delegate and route option for
   the event (or a cohesive group), preserving existing callback values and
   defaults. Advertise only when the route is enabled.
4. **Host owner / lifecycle** — bind the callback to the active host owner and
   the enabled route; reject after retirement; do not advertise routes that the
   current capacity cannot carry.
5. **NextGen ingress + dispatch** — construct the managed typed args, dispatch on
   the NextGen event bus, and return the validated proposal for pre events.
6. **Plugin registration** — expose the event through the supported registration
   API; no reflection, no second authoritative state, no duplicate legacy delivery.
7. **Native commit** — for pre events, native remains the commit owner; post
   events fire only after the real commit.

The current tree has steps 1–6 proven for `BeforeDamage` and (steps 1,3–6 for)
`AfterDamage`. For the other groups the missing pieces are explicit in §§3–5.
Adding only a managed EventKind without the native producer/wire route would
produce a non-executable "implemented" claim; that is forbidden by this plan.

## 8. API and contract gaps (reported to Lead)

### P0 — hard blockers before adding any new executable event

1. **No generic NextGen event dispatch.** The C# event bus rejects all event
   kinds except `BeforeDamage` and `AfterDamage` (`EventBus.cs:138-144`,
   `ArgsTypeFor` at `501-502`); the Rust mirror is similarly hard-coded to
   `BeforeDamageArgs`/`AfterDamageArgs` (`event.rs` dispatch methods). A reusable
   typed dispatch pipeline is required before the first non-damage event.
2. **No typed payloads/contracts for the 76 non-damage events.** The generated
   contract layer emits event descriptors, but the managed/native payload types
   (e.g. `PlayerDiedArgs`, `BeforeRoleChangeArgs`, `BeforeCustomEffectAppliedArgs`)
   are not generated/dispatchable. Names in descriptors alone are not an ABI.
3. **EventKind and route allocation policy is unsatisfied.** 64 of the 78 have no
   EventKind/route. The allocation policy says append-only from `nextEventKind=79`
   and a route is allocated only with an EventKind for events implemented in that
   increment (`events.v3.json` `allocationPolicy`). A single Lead-owned batch and
   an ADR for the provisional public names are required; do not allocate numbers
   ad hoc in code.
4. **Missing native ingress for 7 damage events, 7 role events and 11 effect
   events.** These are concrete producers, not just bridges; the exact call sites
   are in §§3–5.
5. **Missing managed wire/ingress for every non-damage event.** The legacy host
   offers some callbacks (`BeforeRoleChange`, `BeforeCustomEffect`,
   `CustomEffectPost`, `CustomEffectTick`, `StockEffectState`, `PlayerOutcomePost`),
   but they are not NextGen event routes and do not have the generic dispatch path.
   Adding the managed wire callback and route gating is a separate step from
   adding the native producer.

### P1 — semantic/schema decisions

6. **Death/spectator exception for `BeforeRoleChange`.** The existing native path
   suppresses role-change veto on the death → spectator transition; the catalog
   says cancellable. Freeze and test this exception explicitly.
7. **Engine object types across the boundary.** `Player`, `Attacker`,
   `DamageHandler`, `HitscanResult`, `BreakableWindow`, `ShootingTarget`,
   ragdoll info and positions cannot be passed as raw game references. Define
   stable snapshot DTOs and handles, including target identity/revision rules for
   non-player objects. `type_conflicts` already call out `Attacker`, `Player`,
   `ChangeReason`; more exist implicitly in engine fields.
8. **World targets lack a revision/identity model.** `damage_health` contains
   window and shooting-target targets. `Victim`/`VictimRevision` semantics do not
   apply; decide whether these events get object revisions or a documented
   non-revisioned exception.
9. **Hitreg `HitscanResult` mutation semantics.** A pre handler may mutate an
   engine result object. A commit/rollback contract and value DTO are required; do
   not expose the raw engine object.
10. **SCP-1509 ordering** must be defined against death and role/status-effect
    commits. Without it, pre/post emits can be duplicated or fire before a
    reversible decision.

### P2 — integration/compatibility

11. **Single delivery vs legacy callbacks.** Some native paths already dispatch a
    legacy event with the same source occurrence. The NextGen bridge must not
    deliver twice when NextGen is enabled, and the OFF path must remain
    byte-for-byte legacy.
12. **Effect tick/update hot paths.** Add subscription-interest gating and ensure
    faults are isolated. Effect toggle events are not all in the status-effect
    subsystem; they require separate owners.
13. **Cross-owner dependencies.** Item-use (A3), admin/session (A4) and host
    lifecycle events intersect the player domain. Allocate a single producer owner
    for each event to avoid duplicate dispatch.
14. **Public-name ADR.** Phase 3 public names are provisional; v3 freezes existing
    names. Before exposing new names as ABI, the Lead must approve the naming set
    (including the `PlayerHurt` → `AfterDamage` canonicalization).

## 9. Dependency-ordered implementation plan

No item below starts before WP-0. Each WP ends with static verification and only
then is offered for a runtime slot. No mass event implementation.

### WP-0 — Gate and contract identity (PLANNED)

Prerequisite: Lead confirms S4-01 runtime acceptance and authorizes the new event
set.

- Freeze the public-name list for the target wave and approve the EventKind
  allocation batch (append-only; `nextEventKind` starts at 79). Record the ADR;
  update `events.v3.json`, generated C#/Rust descriptors, the golden identity
  snapshot and contract-parity tests together.
- Decide the data-shape policy for engine handles, snapshots, world-target
  identity, and cancellation.
- Acceptance: generator `--check`, strict C#/Rust identity gate, and drift tests
  pass; no runtime claims yet.

### WP-1 — Reusable typed event runtime (PLANNED)

Prerequisite: WP-0. This blocks all subsequent WPs.

- Generalize the typed dispatch pipeline in `EventBus.cs` and the Rust mirror
  (descriptor → args type mapping, subscribe and dispatch); preserve the damage
  semantics (staged copies, sticky cancel, rollback, immutable post, owner
  generation).
- Define the supported registration API for typed events (do not break the
  damage registration API).
- Acceptance: new unit tests prove dispatch ordering, cancellation, rollback,
  post immutability, owner-unload and exception isolation on a synthetic typed
  route; existing damage tests remain green statically.

### WP-2 — Damage core, first wave (PLANNED)

Prerequisite: WP-1, plus host-wire owner sign-off.

- `PlayerHealing` / `PlayerHealed` around the single `set_health` path.
- `PlayerDying` / `PlayerDied` around the `kill_with_drops` commit.
- Add managed ingress and native producers; use one typed producer owner each.
- Acceptance: veto/mutation tests on pre; exactly-once post after commit;
  no event on veto/failure; death ordering; legacy OFF path preserved.

### WP-3 — Damage second wave (PLANNED)

Prerequisite: WP-2 and decided schemas for engine handles/world targets.

- `PlayerScp1509Resurrecting` / `PlayerScp1509Resurrected` with the death and
  role-order tests.
- Then, as separate increments: `PlayerHitregApplyingDamage`,
  `PlayerDamagingShootingTarget`, `PlayerDamagingWindow`. These depend on the
  target DTO/revision decisions and (for hitreg) a commit/rollback design.
- Acceptance: cross-event ordering (death → role → revive), no duplicate death
  or role event, world-target snapshot tests.

### WP-4 — Roles and spawn (PLANNED)

Prerequisite: WP-2 because death/SCP-1509 produce role transitions; WP-1.

- 4a: `BeforeRoleChange` bridge plus `RoleChanged` post. Decide and test the
  death-to-spectator exception and native legacy-route deduplication.
- 4b: `PlayerSpawning` / `PlayerSpawned` and loadout pre/post, in the common spawn
  and `grant_loadout` paths.
- 4c: ragdoll pre/post and `PlayerChangedRole` state.
- Acceptance: role veto semantics, preserved spawn state, one `RoleChanged` per
  successful commit, no `RoleChanged` on veto, loadout ordering, no duplicate
  ragdoll event.

### WP-5 — Effects (PLANNED)

Prerequisite: WP-1; role ordering is not required for custom effects, but
SCP-1509 status effects are a cross-wave test.

- 5a: custom-effect family (`BeforeCustomEffectApplied`, applied/removed/ticked),
  with an interest gate for tick.
- 5b: stock-effect state/update/receive and `EffectStateChanged` centralization
  in `effects.rs`.
- 5c: flashlight/no-clip/radio toggle pre/post pairs, with separate owners where
  the code path is inventory/admin.
- Acceptance: custom-effect veto/apply/remove/tick tests; no per-tick dispatch
  without interest; no cross-domain duplicate; state-event semantic decision
  tested.

### WP-6 — Remaining player-domain groups (PLANNED, owner-dependent)

Prerequisite: WP-1 and the relevant A3/A4 producer paths.

- Session lifecycle and auth (17), admin/moderation (9), player-domain
  item/weapon-use (10), profile (5), inventory pickup (1).
- Allocate an owner per capability; use the same generic route pipeline and
  exact identity list. Do not fold these into a single mass commit with WP-2..5.
- Acceptance: each group has its own producer, wire, tests and owner sign-off.

## 10. Test strategy

No test below is RUN. This is the required test shape for later implementation;
the current static gates and prepared tests are unchanged by this document.

### 10.1 Static and contract gates

- Exact counts: 78 P3-MVP player/effect events; 11 damage; 9 roles; 16 effects;
  14 EventKind/route; 2 implemented. Fail on drift.
- Identity invariants: target IDs unchanged, including the two empty-segment IDs;
  EventKind uniqueness and append-only allocation; alias uniqueness; v3 canonical
  `AfterDamage` vs catalog `PlayerHurt` mapping documented and tested.
- Generated C#/Rust parity: names, kinds, routes, order, payload type names and
  cancellation flags.
- "No false coverage" gate: any event marked implemented must have an actual
  native producer and managed ingress; descriptors alone do not count.

### 10.2 Runtime behavior (per event)

- Pre: allowed handler mutates an allowed field; mutation reaches native commit;
  invalid mutation is rejected; `IsAllowed=false` vetoes commit; sticky cancel is
  preserved across later handlers; exceptions roll back only that handler's
  staged state; no post event on veto; post payload reflects committed state.
- Post: read-only; cannot be vetoed; emitted once and only after commit; snapshot
  is immutable even if the native value changes immediately afterward.
- Ownership: unload/reload revokes only the retired owner; no dispatch after
  revoke; stale/revision checks reject outdated targets where applicable.
- Determinism: handler order by priority/registration; identical inputs produce the
  same order and outcome; reentrancy depth guard holds.
- Compatibility: feature OFF reproduces legacy route counts and behavior exactly;
  enabling NextGen must not double-deliver to a legacy subscriber.

### 10.3 Native producer tests

- Occurrence count and ordering at each call site (e.g. one `PlayerDied` per
  death; one `AfterDamage` per committed action; no events for rejected damage).
- Pre-event placement before irreversible mutation; post-event placement after it.
- Rollback at the native commit boundary (for example, a vetoed `PlayerDying`
  leaves health, drops, ragdoll and role untouched).
- Cross-event invariants: damage commit → death → role transition; SCP-1509
  death → revive → role/status effects.

### 10.4 Host/wire tests

- Route advertisement at each wire capacity and feature-flag combination.
- Callback binding to the correct active owner, retirement/unload behavior, and no
  late dispatch to a retired generation.
- Existing routes and defaults remain valid; new fields are additive.
- Single delivery for every event group when NextGen and legacy are both enabled.

### 10.5 Effect-specific tests

- `CustomEffectTicked` not emitted when no handler/route interest; handler fault
  does not break ticking.
- Duration/intensity/heal-rate mutation obeys max bounds and applies atomically.
- Toggle pre/post order and state snapshot.
- `EffectStateChanged` covers enabled/disabled/updated paths and matches
  `EffectUpdatedEffect` semantics or explicitly documents the difference.

## 11. Reusable typed route/dispatch API design (task-58 backup)

This is a `PLANNED` design note, not an API that currently exists beyond damage.

### 11.1 Route descriptor and generated registry

Each executable event should have one generated route record containing:

- `TargetId`, `EventKind`, `Route`, `PublicName`, `Phase` (`pre`/`post`/`state`),
  `Cancellable`, `PayloadType`, and the allowed mutable fields;
- the managed and native payload type names, verified by the contract identity
  gate.

Do not derive routes by parsing target IDs (the empty `SLF3.EFFECT..PRE` segment
proves that is unsafe). The registry is data, generated from the contract.

### 11.2 Generic dispatch core

- Extend the event bus's `ArgsTypeFor` mapping from the two damage types to the
  generated payload registry, and add generic pre/post dispatch methods. Keep the
  existing damage overloads and semantics.
- Pre dispatch receives a private staged copy. Handlers are invoked in deterministic
  priority/registration order. Each handler's mutations roll back if it throws;
  `IsAllowed=false` is sticky; only validated allowed fields are returned to the
  native commit. Native code commits once.
- Post dispatch receives an immutable snapshot generated from the committed state;
  post handlers cannot veto or mutate it. Emit it once after commit.
- State events are read-only snapshots, not veto points.
- Dispatch must be owner-thread safe and generation-aware. No raw engine object
  references cross the boundary.

### 11.3 Native ingress template

For each event, define:

```text
producer(call_site)
  -> native typed event type in sl-plugin-api
  -> host wire callback + route option
  -> managed typed args (stable snapshot)
  -> NextGen pre/post dispatcher
  -> nextgen bus + owner subscriptions
```

The host advertises a callback only when the route is enabled and the owner is
ready. Additive wire fields and a version bump belong to the host owner; do not
weaken existing callbacks. Legacy and NextGen delivery must be mutually exclusive
or explicitly single-delivery.

### 11.4 Public registration

Expose typed registration through the supported production registration service
(`INextGenPluginRegistration` or a typed successor), for example a generic
`Register<TArgs>(EventKind, handler, priority)` constrained by the generated
registry. Keep `RegisterBeforeDamage`/`RegisterAfterDamage` for compatibility.
No reflection discovery, no test-only registration and no singleton event bus in
plugins.

### 11.5 Suggested file touchpoints (PLANNED; owner sign-off required)

Contracts/generation:

- `slforge/nextgen/contracts/source/target-catalog.json`
- `slforge/nextgen/contracts/events.v3.json`
- `slforge/nextgen/SLForge.NextGen.Contracts/Generated/GeneratedEventContracts.g.cs`
- `crates/slforge-nextgen-contracts/src/generated.rs`
- contract generators, golden identity file and parity tests.

Runtime/registration:

- `slforge/nextgen/SLForge.NextGen.Runtime/Events/EventBus.cs`
- `slforge/nextgen/SLForge.NextGen.Runtime/Hosting/**`
- `crates/slforge-nextgen-runtime/src/event.rs`

Native/wire:

- `crates/sl-plugin-api/src/lib.rs`
- `crates/sl-game/src/session.rs`, `session/admin.rs`,
  `session/custom_effects.rs`, `session/hitreg.rs`
- `crates/sl-game/src/windows.rs`, `admin_toys.rs`, `scp1509.rs`, `effects.rs`,
  `inventory.rs`, `damage.rs`
- `slforge/greenfield/SLForge.Host.Game/Hosting/GetGameEvents.cs`,
  `GameRouteOptions.cs`
- `slforge/greenfield/SLForge.Host.Game/Interop/Wire.g.cs`
- `slforge/greenfield/SLForge.Host.Game/Events/Player/**` (new ingress/egress as
  needed).

Tests:

- contract parity tests, event-runtime tests, host/wire tests, and the native
  witness scenario manifest. Runtime execution remains gated by the Lead's heavy
  slot.

### 11.6 Non-goals

- No second HP/effect/role store in C#.
- No generated 682-event implementation in one step.
- No event marked implemented without a native producer, managed ingress and
  tests.
- No event identity/route allocation without the Lead-approved contract update.

## Appendix A — Full 78-event inventory

Columns: target ID; canonical v3 public name; phase; capability; EventKind;
route; NextGen implemented. `—` means absent. This table is generated from the
current tree and is `STATIC VERIFIED`.

| Target ID | Public name | Phase | Capability | Kind | Route | NG impl |
|---|---|---|---|---:|---|---|
| `SLF3.EFFECT.APPLY_CUSTOM.POST` | `CustomEffectApplied` | post | effects | 75 | CustomEffectApplied | no |
| `SLF3.EFFECT.CUSTOM_REMOVE.POST` | `CustomEffectRemoved` | post | effects | 76 | CustomEffectRemoved | no |
| `SLF3.EFFECT.CUSTOM_TICK.POST` | `CustomEffectTicked` | post | effects | 77 | CustomEffectTicked | no |
| `SLF3.EFFECT.FLASHLIGHT_TOGGLE.POST` | `EffectToggledFlashlight` | post | effects | — | — | no |
| `SLF3.EFFECT.FLASHLIGHT_TOGGLE_WEAPON.POST` | `EffectToggledWeaponFlashlight` | post | effects | — | — | no |
| `SLF3.EFFECT.NOCLIP_TOGGLE.POST` | `EffectToggledNoclip` | post | effects | — | — | no |
| `SLF3.EFFECT.RADIO_TOGGLE.POST` | `EffectToggledRadio` | post | effects | — | — | no |
| `SLF3.EFFECT..PRE` | `EffectUpdatingEffect` | pre | effects | — | — | no |
| `SLF3.EFFECT.APPLY_CUSTOM.PRE` | `BeforeCustomEffectApplied` | pre | effects | 74 | BeforeCustomEffectApplied | no |
| `SLF3.EFFECT.FLASHLIGHT_TOGGLE.PRE` | `EffectTogglingFlashlight` | pre | effects | — | — | no |
| `SLF3.EFFECT.FLASHLIGHT_TOGGLE_WEAPON.PRE` | `EffectTogglingWeaponFlashlight` | pre | effects | — | — | no |
| `SLF3.EFFECT.NOCLIP_TOGGLE.PRE` | `EffectTogglingNoclip` | pre | effects | — | — | no |
| `SLF3.EFFECT.RADIO_TOGGLE.PRE` | `EffectTogglingRadio` | pre | effects | — | — | no |
| `SLF3.EFFECT.RECEIVE.PRE` | `EffectReceivingEffect` | pre | effects | — | — | no |
| `SLF3.EFFECT..STATE` | `EffectUpdatedEffect` | state | effects | — | — | no |
| `SLF3.EFFECT.CHANGE_STATE.STATE` | `EffectStateChanged` | state | effects | 9 | EffectStateChanged | no |
| `SLF3.PLAYER.JOIN.LIFECYCLE` | `PlayerJoined` | lifecycle | session | 3 | PlayerJoined | no |
| `SLF3.PLAYER.LEAVE.LIFECYCLE` | `PlayerLeavingLifecycle` | lifecycle | session | — | — | no |
| `SLF3.PLAYER.AUTHENTICAT.POST` | `PlayerPreAuthenticated` | post | session | — | — | no |
| `SLF3.PLAYER.BAN.POST` | `PlayerBanned` | post | admin_moderation | — | — | no |
| `SLF3.PLAYER.CHANGE_ROLE.POST` | `RoleChanged` | post | roles_spawn | 1 | RoleChanged | no |
| `SLF3.PLAYER.CHANGE_SPECTAT.POST` | `PlayerChangingSpectatedPlayer` | post | profile | — | — | no |
| `SLF3.PLAYER.COMMAND_SEND_VALID.POST` | `PlayerSentValidCommand` | post | admin_moderation | — | — | no |
| `SLF3.PLAYER.DAMAGE.POST` | `AfterDamage` | post | damage_health | 78 | AfterDamage | **yes** |
| `SLF3.PLAYER.DIE.POST` | `PlayerDied` | post | damage_health | 7 | PlayerDied | no |
| `SLF3.PLAYER.DIMENSION_ENTER_POCKET.POST` | `PlayerEnteredPocketDimension` | post | session | — | — | no |
| `SLF3.PLAYER.DIMENSION_LEAVE_POCKET.POST` | `PlayerLeftPocketDimension` | post | session | — | — | no |
| `SLF3.PLAYER.ENTER_HAZARD.POST` | `PlayerEnteredHazard` | post | session | — | — | no |
| `SLF3.PLAYER.HAZARD_LEAVE.POST` | `PlayerLeftHazard` | post | session | — | — | no |
| `SLF3.PLAYER.HEAL.POST` | `PlayerHealed` | post | damage_health | 8 | PlayerHealed | no |
| `SLF3.PLAYER.HIT.POST` | `PlayerHit` | post | item_weapon_use | — | — | no |
| `SLF3.PLAYER.HITMARKER_SEND.POST` | `PlayerSentHitmarker` | post | item_weapon_use | — | — | no |
| `SLF3.PLAYER.JOIN_SNAPSHOT.POST` | `JoinedSnapshot` | post | item_weapon_use | — | — | no |
| `SLF3.PLAYER.KICK.POST` | `PlayerKicked` | post | admin_moderation | — | — | no |
| `SLF3.PLAYER.LOADOUT_RECEIVE.POST` | `PlayerReceivedLoadout` | post | roles_spawn | — | — | no |
| `SLF3.PLAYER.MUT.POST` | `PlayerMuted` | post | admin_moderation | — | — | no |
| `SLF3.PLAYER.RAGDOLL_SPAWN.POST` | `PlayerSpawnedRagdoll` | post | roles_spawn | — | — | no |
| `SLF3.PLAYER.RESURRECT_SCP1509.POST` | `PlayerScp1509Resurrected` | post | damage_health | — | — | no |
| `SLF3.PLAYER.SHOOT.POST` | `PlayerShot` | post | item_weapon_use | — | — | no |
| `SLF3.PLAYER.SPAWN.POST` | `PlayerSpawned` | post | roles_spawn | — | — | no |
| `SLF3.PLAYER.UNMUT.POST` | `PlayerUnmuted` | post | admin_moderation | — | — | no |
| `SLF3.PLAYER.VERIFY.POST` | `PlayerVerified` | post | session | — | — | no |
| `SLF3.PLAYER.ADMIN_CHAT_MESSAGE_SEND.PRE` | `PlayerSendingAdminChatMessage` | pre | admin_moderation | — | — | no |
| `SLF3.PLAYER.APPLY_DAMAGE_HITREG.PRE` | `PlayerHitregApplyingDamage` | pre | damage_health | — | — | no |
| `SLF3.PLAYER.AUTHENTICAT.PRE` | `PlayerPreAuthenticating` | pre | session | — | — | no |
| `SLF3.PLAYER.BANN.PRE` | `PlayerBanning` | pre | admin_moderation | — | — | no |
| `SLF3.PLAYER.CHANGE_ROLE.PRE` | `BeforeRoleChange` | pre | roles_spawn | 6 | BeforeRoleChange | no |
| `SLF3.PLAYER.COLLISION_ENTER_KILLER.PRE` | `PlayerEnteringKillerCollision` | pre | session | — | — | no |
| `SLF3.PLAYER.COMMAND_SEND_VALID.PRE` | `PlayerSendingValidCommand` | pre | admin_moderation | — | — | no |
| `SLF3.PLAYER.DAMAGE.PRE` | `BeforeDamage` | pre | damage_health | 5 | BeforeDamage | **yes** |
| `SLF3.PLAYER.DAMAGE_SHOOT_TARGET.PRE` | `PlayerDamagingShootingTarget` | pre | damage_health | — | — | no |
| `SLF3.PLAYER.DAMAGE_WINDOW.PRE` | `PlayerDamagingWindow` | pre | damage_health | — | — | no |
| `SLF3.PLAYER.DIE.PRE` | `PlayerDying` | pre | damage_health | — | — | no |
| `SLF3.PLAYER.DIMENSION_ENTER_POCKET.PRE` | `PlayerEnteringPocketDimension` | pre | session | — | — | no |
| `SLF3.PLAYER.DIMENSION_LEAVE_POCKET.PRE` | `PlayerLeavingPocketDimension` | pre | session | — | — | no |
| `SLF3.PLAYER.DROP_NOTH.PRE` | `PlayerDroppingNothing` | pre | inventory_pickup | — | — | no |
| `SLF3.PLAYER.ENERGY_HID_MICRO_USE.PRE` | `PlayerUsingMicroHIDEnergy` | pre | item_weapon_use | — | — | no |
| `SLF3.PLAYER.ENTER_ENVIRONMENTAL_HAZARD.PRE` | `PlayerEnteringEnvironmentalHazard` | pre | session | — | — | no |
| `SLF3.PLAYER.ENTER_HAZARD.PRE` | `PlayerEnteringHazard` | pre | session | — | — | no |
| `SLF3.PLAYER.ENVIRONMENTAL_EXIT_HAZARD.PRE` | `PlayerExitingEnvironmentalHazard` | pre | session | — | — | no |
| `SLF3.PLAYER.HAZARD_LEAVE.PRE` | `PlayerLeavingHazard` | pre | session | — | — | no |
| `SLF3.PLAYER.HEAL.PRE` | `PlayerHealing` | pre | damage_health | — | — | no |
| `SLF3.PLAYER.HIT_MARKER_SHOW.PRE` | `PlayerShowingHitMarker` | pre | item_weapon_use | — | — | no |
| `SLF3.PLAYER.HITMARKER_SEND.PRE` | `PlayerSendingHitmarker` | pre | item_weapon_use | — | — | no |
| `SLF3.PLAYER.INTERACT_SHOOT_TARGET.PRE` | `PlayerInteractingShootingTarget` | pre | item_weapon_use | — | — | no |
| `SLF3.PLAYER.KICK.PRE` | `PlayerKicking` | pre | admin_moderation | — | — | no |
| `SLF3.PLAYER.LEAVE.PRE` | `PlayerLeaving` | pre | session | 4 | PlayerLeaving | no |
| `SLF3.PLAYER.LOADOUT_RECEIVE.PRE` | `PlayerReceivingLoadout` | pre | roles_spawn | — | — | no |
| `SLF3.PLAYER.MESSAGE_RECEIVE_VOICE.PRE` | `PlayerReceivingVoiceMessage` | pre | profile | — | — | no |
| `SLF3.PLAYER.MESSAGE_SEND_VOICE.PRE` | `PlayerSendingVoiceMessage` | pre | profile | — | — | no |
| `SLF3.PLAYER.RAGDOLL_SPAWN.PRE` | `PlayerSpawningRagdoll` | pre | roles_spawn | — | — | no |
| `SLF3.PLAYER.RESURRECT_SCP1509.PRE` | `PlayerScp1509Resurrecting` | pre | damage_health | — | — | no |
| `SLF3.PLAYER.SHOOT.PRE` | `PlayerShooting` | pre | item_weapon_use | — | — | no |
| `SLF3.PLAYER.SPAWN.PRE` | `PlayerSpawning` | pre | roles_spawn | — | — | no |
| `SLF3.PLAYER.CHANGE_ROLE.STATE` | `PlayerChangedRole` | state | roles_spawn | — | — | no |
| `SLF3.PLAYER.CHANGE_SPECTAT_TARGET.STATE` | `SpectatingTargetChanged` | state | profile | 54 | SpectatingTargetChanged | no |
| `SLF3.PLAYER.CHANGE_SPECTATOR.STATE` | `PlayerChangedSpectator` | state | profile | — | — | no |
| `SLF3.PLAYER.CHECK_HITMARKER.STATE` | `PlayerCheckedHitmarker` | state | item_weapon_use | — | — | no |

## Appendix B — Cross-checks behind this document

Commands were read-only Python/JSON queries plus source `Select-String`/`read`.
No build or test command was run.

- Filter produced 78 rows and the capability counts in §1.
- Join produced 14 events with EventKind and route, and exactly two with
  `implemented: true`.
- Native call-site verification was done against the current worktree; line
  numbers are provided to make the claims reviewable and should be re-checked if
  the tree moves before implementation.
- The next damage/role/effect work is blocked by S4-01 acceptance and WP-0/WP-1.

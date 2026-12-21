# Named Scp049ResurrectionCompleted reference witness (source-only)

This is the test-only Named reference fixture for the optional notification
`optional_notification:Scp049ResurrectionCompleted`. It uses only the SDK 2
typed `Events.Scp049ResurrectionCompleted` subscription. It is distinct from
other SCP-049 notifications (Doctor's Call, Sense, Attack, and SCP-049-2
consumption): it is informational, after-the-fact, and carries copied
doctor/revived identities, not a veto or a live pointer.

Status: source/static only. Not built, not compiled, and not run. There is no
Greenfield route for this notification on shared parent `d1538b7c`; see
`docs/SLFORGE-SCP049-RESURRECTION-GREENFIELD-PLAN.md`. Reservation boundary is
unchanged: `+528/+536/full544` is reserved only for #21/#71
(`SLFORGE_PRIVATE_FIREARM_FIRE_POST`), `Scp049ResurrectionCompleted` has no
reserved slot, and the after-full544 proposal is not an allocation.

## Build and stage (after a physical slot is granted)

1. Build `Scp049ResurrectionNamedWitness.csproj` offline with
   `/p:Scp049ResurrectionNamedSdkAssembly=<exact Named SDK 2.0.0.0 dll>`
   (`/p:UseSharedCompilation=false`, isolated output).
2. Stage only `Scp049ResurrectionNamedWitness.dll` and the manifest for the
   selected case in one direct child of the isolated Harness plugins root:
   - `active`: `plugin.json` -> `Scp049ResurrectionNamedWitness`
   - `idle`: `plugin-idle.json` renamed `plugin.json` -> `Scp049ResurrectionNamedIdleWitness`
   - `off`: `plugin-off.json` renamed `plugin.json` -> `Scp049ResurrectionNamedOffWitness`
   The plugin id is `witness.local.scp049-resurrection`.
3. Pin `SLRUSTED_TEST_DATA` (PB1 schema, identities, mapgen, roles and items),
   `SLFORGE_PUBLIC_API_FIXTURE` (fresh empty root with `plugins/`, `configs/`,
   `data/`), `SLFORGE_GAMEPLAY_HOST` (exact matched `SLForge.InProcess.dll`),
   `SLFORGE_NETHOST`, `SLFORGE_SCP049_RESURRECTION_CASE` (`active`, `idle` or
   `off`) and `SLFORGE_SCP049_RESURRECTION_LOG` (fresh absolute path in an
   existing directory). Do not set any `SLFORGE_PRIVATE_*` flag for this
   fixture.
   Before launch the receipt must bind these original PB1 input bytes by
   SHA-256 (same pinned input set on either OS):

   | Input | SHA-256 |
   | --- | --- |
   | `schema/schema.json` | `07f8d82b084e9a84fae4d08c60473715ff00b0fb885cefa1880ba0b0bff92eff` |
   | `world/identities.json` | `2ce6546ace20bca2e183f24ecd4fae0130ae9563d050dcd136e99bfd672db9c5` |
   | `world/items.json` | `184c24d380aca04adec15a1860c9de0e9899bdf4d21f3963850e9d4a977f8218` |
   | `world/mapgen.json` | `0e71cb2351fca1732bc044b50f1699fec59e8452468b519f7e6c2589b7a43cc7` |
   | `world/roles.json` | `b84eff64ef8cb479c256ed6bf9a0cf16e24e720860108653585d9b783f82add2` |

4. Run the exact ignored selector once per fresh process and log:

       slforge::tests::public_api::scp049_resurrection_named_fixture::installed_named_scp049_resurrection_controls --exact --ignored --nocapture --test-threads=1

## What the single real scenario proves, and what it does not

The no-socket Harness uses the ordinary production `Session::update` and stock
PB1 extracted `roles.json` / `identities.json` (`Scp049Params::from_roles`,
`Ragdolls::new`). One SCP-049 doctor (connection 1) and four Class-D victims
(connections 2..5) are added through the ordinary offline `AddPlayer` path,
assigned roles, and placed with `ServerOverridePosition` on an empty waypoint
table. Nothing dispatches an event directly and nothing fabricates an outcome.
The stimulus is the real stock SCP-049 `SubroutineMessage` resurrect request,
not an original-client attack or client input.

All cases run the same real stock trajectory and assert the native Rust
`RoleChangeCompleted`/`Scp049ResurrectionCompleted` ordered observer, the
managed witness log and the per-phase Named owner cost. **Scope of the positive
path:** the typed `Scp049ResurrectionCompleted` success is an after-the-fact
observation that follows the committed `SCP_049_2` role change and the corpse
removal; it is not a pre-commit decision, not a substitute for
`BeforeRoleChange`, and not a claim about client-side attack/audio behavior.

### Manifest identity and lifecycle rows

The witness log pins the loaded manifest identity instead of counting only
generic lifecycle rows:

- Lifecycle rows are `enable;<plugin-id>;<entry-type>`,
  `disable;<plugin-id>;<entry-type>` and (for the disposed arm only)
  `disposed;<plugin-id>;<entry-type>`.
- Typed rows are `typed;<plugin-id>;scp049;<complete>;<doctor>;<revived>`.
- The fixture expects `witness.local.scp049-resurrection` and the exact entry
  type for the selected case: `Scp049ResurrectionNamedWitness` (active),
  `Scp049ResurrectionNamedIdleWitness` (idle) or
  `Scp049ResurrectionNamedOffWitness` (off). A mismatched manifest/witness
  fails the exact whole-file comparison, so `idle` (no subscription) and `off`
  (subscribed then disposed in `OnEnabled`) are distinguished by their identity
  and `disposed` row, not by row totals.
- The terminal marker separates counts:
  `SCP049_RESURRECTION_NAMED_PASS case=... witness=... entry=... doctor=...
  first=... second=... post=... native=<facts> typed=<typed rows>
  lifecycle=<lifecycle rows>` (expected active 3/2/4, idle 3/0/4, off 3/0/6).
  The disposed entry writes another `disposed` after reload's second `enable`;
  all cases write two enables and two disables.

### Channel start/cancel facts, counters and source-supported reasons

Every resurrect attempt's stock `SubroutineMessage` RPC (index
`params.resurrect`) is decoded for all five connected recipients (function
payload: ragdoll net id + optional component byte, f64 completion, error byte).
The received message must name the actual doctor's player ID and SCP-049 role
and use the reliable Mirror channel. The fixture checks that the message and
payload have no trailing bytes. Positive recipient rows print the decoded
`SCP049_RPC` fields; `SCP049_NAMED_PHASE` reports validated calls from the
actual scoped Named cost snapshot.

- Start: `(corpse net id, component 0, completion = now + 7.0 s, error NONE)`
  reaches all five players. An in-progress tick emits no repeated resurrect RPC.
- Walk-away cancel: the next tick emits `(same corpse net id, 0.0, NONE)` to all
  five; the channel never emits a late completion and never reaches
  `BeforeRoleChange`. A transition counter records `BeforeRoleChange` calls on
  all real role boundaries (excluding exempt death-to-spectator).
- Veto (victim 3): a deterministic `BeforeRoleChange` handler asserts the real
  boundary fields (`connection=3`, `previous=SPECTATOR`,
  `new=SCP_049_2`, `spawn_flags=ASSIGN_INVENTORY|SHOW_INTRO_SCREEN`,
  `reason="resurrection"`), calls `cancel()`, and records
  `cancelled=true`; the boundary counter shows exactly that invocation, the
  completion RPC is observed, and still no committed role event, corpse removal,
  completion fact or cost occurs.
- First victim 4: a real completion crosses `BeforeRoleChange` once, emits the
  committed `RoleChangeCompleted` conversion row before the
  `Scp049ResurrectionCompleted` row in the shared ordered trace. The single
  stock role change is checked using its actual previous/new roles, flags,
  reason and copied post-commit identity, while the before-event carries the
  previous spectator incarnation. The conversion commits role, 400/400 health,
  doctor position and corpse removal. Exactly one native
  fact and (only in `active`) one typed row and one
  `scp049_resurrection_completed` cost. Same-tick update, owner drain and a
  stale-corpse retry emit no RPC/event/cost; the retry is ignored before any
  channel progress.
- Reload: old generation logs `disable`, new generation logs `enable` with the
  pinned manifest identity; no event is replayed.
- Second victim 4: the SCP-049-2 dies and is revived again; start/completion
  RPC facts, boundary row, committed role/health 360/360 and a fresh incarnation
  are asserted; exactly one new native fact and one typed row/cost in `active`.
- Limit victim 4: the third corpse is asserted to be a real dead-zombie corpse
  (`ragdoll_info.role == SCP_049_2`); the refusal RPC is asserted as
  `(ragdoll absent, completion 0.0, error TARGET_NULL)`. Source-supported
  reason: `check_begin_conditions` returns `MAX_REACHED` for
  `resurrections == MAX_RESURRECTIONS` (2), but `ServerValidateAny` fails on
  `resurrections(owner) < MAX_RESURRECTIONS` and `ServerValidateBegin`
  unconditionally replaces the error with `TARGET_NULL` (`scp049.rs:590-594,
  621, 665-676`; existing unit test `crates/sl-game/src/scp049.rs:1331-1359`).
  No progress starts, no `BeforeRoleChange` boundary is reached, no event/cost,
  corpse/spectator/incarnation stay; a later 7 s tick still emits nothing.
- Post-stop victim 5: after `Runtime::shutdown_with_bus` logs `disable` and
  retires the managed host, the native start/completion RPCs, `BeforeRoleChange`
  boundary, committed role/incarnation/corpse removal and ordered role+outcome
  native rows all still occur, while managed rows and cost remain silent.
- Administrative `plugin_set_role` round trip on victim 2 crosses the real
  `BeforeRoleChange` hook exactly twice (`plugin`, flags 0) and emits no
  completion fact/cost; idle/off (`active == false`) assert zero
  `scp049_resurrection_completed` managed costs for every phase.

### Cases

- `active`: manifest entry `Scp049ResurrectionNamedWitness`; typed rows and
  costs are required for first and second conversions (including after reload),
  zero for every negative/post-stop phase.
- `idle`: manifest entry `Scp049ResurrectionNamedIdleWitness`; enabled without
  any subscription, so all native/RPC/boundary facts occur with zero typed rows
  and zero cost.
- `off`: manifest entry `Scp049ResurrectionNamedOffWitness`; subscribes and
  disposes immediately during `OnEnabled` (`enable`, `disposed`, then `disable`
  at stop), so all native/RPC/boundary facts occur with zero typed rows and
  zero cost.

## Not claimed

Source review only; no compile, .NET build, game/server run, Windows/Linux
pair, original client, Greenfield delivery, default switch or Named removal is
claimed here. Only the named stock PB1 prefab data is exercised; the older
datapacks are not scored. Administrative `plugin_set_role` is a control
stimulus, not a claim that admin role changes are SCP-049 revivals.

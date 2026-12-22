# SCP-914 item outcome Named reference fixture (source-only)

This directory is a test-only SDK2 typed witness for the existing Named reference route
`Events.Scp914ItemOutcome`. It does not add production code, wire slots, flags or Greenfield
delivery. Nothing here has been built or run yet.

Slot status: `Scp914ItemOutcome` has **no reserved slot**. On the current parent
`d1538b7c0259348f0317cde529fe89bacbbf98e7` (Voice 528, full `528`), `+528/+536/full544` is reserved
only for `#21 ShotFired` + `#71 DryFired`; every other offset is not reserved. Any illustrative
`+616/full624` in the plan is only a future unallocated proposal after full `544`, not a
reservation. The future Greenfield design must keep the bounded ordered owned-copy vector and
must never scalarize it.

## Witness types

- `Scp914OutcomeWitness` (`plugin.json`): subscribes only through the typed
  `Events.Scp914ItemOutcome` method. It keeps the copied event instance and formats it on the
  plugin owner queue (`TryPostToOwner`), after the native callback has returned. `OnDisabled`
  re-renders the retained first event and fails if its copied fields changed.
- `Scp914OutcomeIdleWitness` (`plugin-idle.json`): active generation with no typed
  subscription. It must produce `enable`/`disable` only.
- `Scp914OutcomeOffWitness` (`plugin-off.json`): subscribes and disposes the typed
  subscription inside `OnEnabled`, then writes `off`. It must receive nothing and never run
  the disposed handler.

Each typed row is one line:

```text
typed;<scene>\t<setting-byte>\t<source>\t<count>[\t<output>...]
```

`source` is `Kind,ItemType,Serial,NetId,WasHeld` and each `output` is
`Kind,ItemType,Serial,NetId,Position,AmmoRounds,Rounds`; absent optional fields are `-`.
`Position` is three eight-digit lowercase hex single-precision bit patterns joined by `:`,
which avoids culture and text-rounding differences. Outputs are written in event order. The
row renderer in `crates/slrusted/src/slforge/tests/public_api/scp914_outcome_named_boot.rs`
must stay byte-identical to `Scp914OutcomeWitness.Body`.

## Planned qualification (not run)

After a separate physical slot is granted, build this witness with the current exact SDK2
`SLForge.SDK.dll` through `-p:SLForgeSdkPath=<SDK DLL>`. Stage the fresh witness DLL and
exactly one manifest renamed to `plugin.json` under a fresh
`SLFORGE_PUBLIC_API_FIXTURE/plugins/witness.local.scp914-outcome/` directory, with empty
`configs/` and `data/` siblings. Use the current Named Host and pinned PB1 fixture data.

Run one label per fresh process:

```text
<test EXE> slforge::tests::public_api::scp914_outcome_named_boot::installed_named_scp914_item_outcome_reference --ignored --exact --nocapture --test-threads=1
```

Required environment: `SLRUSTED_TEST_DATA`, `SLRUSTED_STRICT_FIXTURES=1`,
`SLFORGE_PUBLIC_API_FIXTURE`, `SLFORGE_GAMEPLAY_HOST`, `SLFORGE_NETHOST`,
`SLFORGE_SCP914_OUTCOME_CASE`, and a fresh absolute `SLFORGE_SCP914_OUTCOME_LOG` whose parent
exists. Use no sockets, no Central Server and no Greenfield flags.

| Case | Manifest `entryType` | Expected typed delivery |
|---|---|---|
| `named` | `Scp914OutcomeWitness` | active typed rows and one `scp914_item_outcome` charge per dispatched outcome |
| `named-idle` | `Scp914OutcomeIdleWitness` | no typed rows and no route charge; native outcomes still exist |
| `named-off` | `Scp914OutcomeOffWitness` | no typed rows and no route charge; disposed subscription never runs |

The Rust fixture uses only real stock SCP-914 colliders, timing gates, recipes and Session
owner FIFO. It covers an empty cycle, a held firearm with `ReserveAmmo` + spilled
`WorldPickup` + `InventoryItem` in that order, SCP-2176 `OneToOne` producing twelve ordered
coin rows with a locked neighbor skipped, retained flashlight identity, SCP-1344 inventory
overflow `InventoryItem` before `WorldPickup`, two identical rough-consumed jars with empty
outputs, one committed cycle/outcome on duplicate key press and redrain, reload cancellation of
already-dispatched owner work, unload native-only continuation and post-shutdown native-only
continuation. The fixture compares native event order (`Scp914ItemOutcome` before
`Scp914CycleCompleted`), the managed witness rows and the per-plugin route cost snapshot.

## Exact scope and limitations (Pixel review 1436Z)

- The installed Named active arm checks **owner-post copy retention** (the copied event is
  formatted on the owner queue after the native callback returned and the retained first event is
  re-rendered in `OnDisabled`), **reload cancellation** of already-dispatched old-generation owner
  work, and **fresh delivery** to the new generation. It makes no broader lifecycle or client
  claim.
- The held stock FSP9 → Crossvec Fine case checks the two firearms share 9mm.
  Read real magazine plus chamber and 9mm reserve before and after the stock recipe;
  the new firearm must be empty, reserve gains exactly one, and the remaining ammo
  is in the positive spilled `WorldPickup` with the exact `saved_ammo` and event field.
  Assert total conservation for this one same-ammo recipe and print all five
  observed counts in `SCP914_STOCK_HELD_AMMO`; no general recipe conservation claim.
- Duplicate activation and owner redrain prove **one actual committed cycle/outcome** with no
  second cycle event and no replay. They do **not** assert boolean rejection of duplicate
  activation input: the second in-range interaction is accepted, starts no second cycle and is
  not checked as an explicit controller rejection.
- `slforge/tests/Scp914OutcomeBoundaryTests` is a separate direct host-boundary suite (public
  entrypoint statuses and internal `TryCopy` via reflection), **not installed delivery**
  evidence; it never starts a Named host.
- Full round/client gameplay and **Greenfield variable-length vector transport** are not covered
  here; there is no Greenfield flag, slot, projection or runtime in this branch.
- `named-idle` and `named-off` are not zero-FFI-ingress claims: Named has no per-route off switch
  here. `named-off` means the plugin's typed subscription is disposed before any conversion;
  `named-idle` means an active generation without a subscription. Ground-input order across
  multiple simultaneous pickups is not asserted because the live search map order is a HashMap.

`SLFORGE_PRIVATE_SCP914_OUTCOME_POST` is not a Named flag and must not be set for this
fixture. The witness is a reference for a future reserved Greenfield route, not a Greenfield
implementation, original-client QA or a performance measurement.

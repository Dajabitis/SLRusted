> **Historical reference — not current acceptance.** Kept at this path because source code or tooling refers to it. Version-specific claims and measurements apply only to the original recorded run. See [current status](../STATUS.md) and [documentation index](HISTORY.md).

# Map geometry / generation / seasonal collider fixes (agent #3)

Target: SCP:SL **14.2.9**. Ground truth: oracle plugin dumps on the isolated offline
dedicated server (`data/oracle-mapgeo/`, 6 seeds) plus the decompiled game code and the
Unity project prefabs. All findings below were verified against those sources, not guessed.

## Bug #1 — wrong scale of breakable glass (and other extracted room objects)

### 1a. Missing ProBuilder wall colliders (the dominant geometry defect)

**Root cause.** Many room walls/floors are ProBuilder meshes. In the build their
`MeshCollider.m_Mesh` is **null** (and so is the `MeshFilter`'s): ProBuilder keeps the collision
mesh on the `UnityEngine.ProBuilder.ProBuilderMesh` component as `m_Positions` + `m_Faces`
(`m_Indexes` per face). The extractor's `mesh()` returned `None` for a null `m_Mesh` and skipped
the collider, so **75 wall/floor colliders across 19 rooms were missing** (e.g. 25 of 38
MeshColliders in `HCZ_939` — its entire `Architecture/Wall*` subtree). Players and pickups fell
through or walked through these walls; the HCZ door wall raycasts (Bug #2) also missed them.

**Fix.** `colliders.py` reconstructs the mesh from the sibling `ProBuilderMesh`
(`probuilder_mesh`: positions + face indexes) when `MeshCollider.m_Mesh` is null. Verified the
source mesh triangle counts match (e.g. `Cube.017` 1152 tris). After the fix the facility
collision test goes from partial coverage to **60/60 floors and 60/60 enclosed** spawn samples,
and all 30 HCZ door wall bitmasks match the oracle.

19 further MeshColliders have a null mesh with no ProBuilder component and no MeshFilter mesh
(e.g. `GFX/3room_HCZ`, `Trim_Catwalk_Shelf`): their mesh asset is stripped from the build, so the
original server has no collision for them either. They stay skipped.

### 1b. Extracted objects send their own scale instead of lossy scale

**Root cause.** `StaticBaker` (game `StaticBaker.cs` + `DynamicChildController.SetChild`)
moves every object with an `Animator`, `AutoMoveAndRotate` or `IBlockStaticBatching`
component out of its room into a scene-root container, **keeping its world pose**. The
container has scale 1, so after the move the object's `localScale` equals its former
**lossy (world) scale** — the product of its own scale and all ancestor scales.

`Mirror.NetworkServer.SendSpawnMessage` sends `transform.localScale`, and the client's
`ApplySpawnPayload` assigns it verbatim. For an extracted object the server therefore must
send the **accumulated** scale, not the object's own prefab `localScale`.

SLRusted sent the own prefab scale (`identities.json` `local_scale`, read from the object's
own Transform). For extracted objects under a scaled parent this is wrong. The collision
world was already correct (it uses the accumulated collider matrix), so physics and visuals
disagreed — the glass looked the wrong size while its collider was right.

`BreakableWindow` implements `IBlockStaticBatching`, so **every breakable window is
extracted**. Verified examples (own scale sent → correct lossy scale the oracle sends):

| Room / object | own scale (wrong) | lossy scale (oracle) |
|---|---|---|
| `LCZ_372/.../Window/B272sa (2)` | 1, 1, 1 | 2.1314, 2.0732, 0.1764 |
| `LCZ_330/All/Props/B272sa (2)` | 4.535, 3.168, 0.0616 | 3.299, 2.305, 0.0448 |
| `LCZ_330/All/Props/SCP-330` | 28.327³ | 20.606³ |
| `LCZ_Plants/.../VTGLASS` | 6.662, 6.568, 0.106 | 4.846, 4.778, 0.077 |
| `HCZ_EZ_Checkpoint Part/Checkpoint/Door/Checkpoint Gate` | 1, 1, 1 | 0.99, 0.99, 0.99 |

64 extracted identities with a collider on their own GameObject mismatch, plus extracted
identities without one (e.g. the checkpoint gate, whose `Collider` child carries the 0.99).
Non-extracted objects keep their parent and correctly use their own scale (verified:
`Networked Logic (Controller)` own 1.617 == oracle 1.617).

**Fix.** Record the accumulated (lossy) scale per room identity in `mapgen.py`
(`local_scale`, column lengths of the walk matrix), carry it through
`sl-mapgen` `SpawnedIdentity`, and in `sl-game/map.rs` use it for `extracted` objects
instead of the template's own scale.

## Bug #2 — HCZ door wall panels missing (visual + physical)

Door **selection** is correct: 6 oracle seeds, 651 connectors matched exactly, no LCZ
connector door ever spawns in HCZ. The defect is in `HCZ BreakableDoor`, which is a
`WallableSmallNodeRoomConnector` (not a plain `SpawnableRoomConnector`).

The prefab has two wall-panel GameObjects, `HCZ_Doors_Smalll (forward - blue)` and
`(back - yellow)` (mesh `HCZ_Door_Small`, MeshCollider, layer Default), **inactive in the
prefab**. `WallableSmallNodeRoomConnector.Start → ServerDetectWalls` raycasts 0.4 m forward
from `(-0.87, 1.5, -0.25)` and backward from `(0.87, 1.5, 0.25)` on the Default layer; a
panel is activated (`_syncBitmask` bit 1 / bit 2) **when no wall was hit**, filling the gap
beside the door frame. The bitmask is a SyncVar (hook `UpdateMask`).

SLRusted never computed the bitmask (always 0 → client hides both panels) and the extractor
skipped the inactive panels (no colliders → players/pickups pass through the wall gap).
Oracle seed 12345 bitmask distribution: 0×1, 1×14, 2×2, 3×13 — so 29/30 HCZ doors need at
least one panel.

**Fix.** Extract the two panels' colliders and the raycast origins; after the collision
world is built, raycast per HCZ connector door, set `_syncBitmask`, and enable the matching
panel colliders (grouped so they follow the door).

## Bug #3 — invisible seasonal clutter colliders

`ClutterSpawner.GenerateClutter` (phase `ComplexDecorationsAndClutter`) iterates its
`ClutterStruct` list. For each entry whose holiday condition fails it calls
`clutterComponent.gameObject.SetActive(false)` and `Object.Destroy(holderObject)` — the
holder GameObject **and its whole subtree** (colliders included) are destroyed. With
`HolidayType.None` (14.2.9 ships `ActiveHoliday = None`), every seasonal entry
(`targetHolidays = [Halloween]` / `[Christmas]`) fails, so the holders are destroyed and no
replacement is spawned.

The extractor kept those holders' colliders because they are active in the prefab. Result:
619 colliders in 62 rooms (e.g. a 0.75 m box at `EZ_Cafeteria/All/Clutter/SeasonalStaticLit`)
act as invisible barriers in a normal map. No NetworkIdentity lives under a holder, so
removing them is safe.

20 holders have an entry with **empty** `targetHolidays` (`IsAnyHolidayActive(empty) == true`
→ always spawns a replacement, e.g. `Class D Cells Normal`, `Jailbird_Drawing`); those keep
their colliders (31). Only **seasonal-only** holders are excluded.

**Fix.** Detect `ClutterSpawner`/`Clutter` in the extractor, mark seasonal-only holder
subtrees, and skip their colliders for the normal (no-holiday) map.

## Summary table

| Prefab / object | Original | SLRusted before | Cause | Fix | Test |
|---|---|---|---|---|---|
| `HCZ_939/Architecture/Wall*` (and 74 more ProBuilder walls/floors in 19 rooms) | solid wall mesh | collider missing (null `m_Mesh` skipped) | ProBuilder keeps the mesh on `ProBuilderMesh`, not `MeshCollider.m_Mesh` | reconstruct from `m_Positions`/`m_Faces` | `collision` (60/60 floors, 60/60 enclosed) |
| `LCZ_372/.../Window/B272sa (2)` glass | scale 2.131, 2.073, 0.176 | scale 1, 1, 1 | extracted object sent own scale, not lossy | lossy scale per identity | `map_oracle` scale check |
| `LCZ_330/All/Props/B272sa (2)` glass | scale 3.299, 2.305, 0.045 | scale 4.535, 3.168, 0.062 | same | same | `map_oracle` |
| `LCZ_Plants/.../VTGLASS` | scale 4.846, 4.778, 0.077 | scale 6.662, 6.568, 0.106 | same | same | `map_oracle` |
| `HCZ_EZ_Checkpoint Part/.../Checkpoint Gate` | scale 0.99³ | scale 1³ | same | same | `map_oracle` |
| `HCZ BreakableDoor` wall panels | `_syncBitmask` 1/2/3 per door, panels solid | bitmask 0, no panel colliders | `ServerDetectWalls` never run; inactive panels skipped | raycast detection + SyncVar + grouped colliders | `connector_walls` (30/30 bitmasks) |
| `EZ_Cafeteria/All/Clutter/SeasonalStaticLit` (+618 seasonal colliders) | holder destroyed, no collider | invisible 0.75 m box | `ClutterSpawner` holder kept by extractor | exclude seasonal-only holder subtrees | `seasonal_colliders` |

Door **selection** was verified correct: 6 oracle seeds, 651 connectors matched exactly, no LCZ
connector door in HCZ. The "wrong doors in HCZ" symptom was the missing wall panels beside the
HCZ door frame (bitmask 0 hid them), not a wrong door prefab.

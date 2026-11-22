# AdminToys implementation — SCP:SL 14.2.9

Branch `feat/admin-toys`, based on `5beb177`. Companion audit: `docs/admin-toys-audit.md`
(the original behaviour of every type, verified against the 14.2.9 DLL, decompiled sources,
prefabs and extracted data — never from memory).

**Status: implemented and covered by automated tests; NOT accepted until the owner runs the
manual client checklist below.** The agent never launches the game client.

## Commits

| Commit | What |
|---|---|
| `19c343e` | Audit of the AdminToys of 14.2.9 against the DLL and prefabs |
| `f683694` | Physics: scaled and removable collision bodies (`add_body`/`set_body_transform`/`remove_body`, dynamic-only rebuild) |
| `9f54d27` | Extractor: toy colliders (`toy:CapybaraToy`, `toy:sportTargetPrefab`, `toy:dboyTargetPrefab`, `toy:binaryTargetPrefab`) and Unity's six built-in primitive meshes into `colliders.json` |
| `0a5657b` | Toy registry: SyncVar editing for every type, parenting (`RpcChangeParent`), server collision bodies, speaker `AudioMessage`, session wrappers, startup wiring |
| `35ac4d7` | Server-specific settings: the SSS wire protocol and all six vanilla examples behind `sssimplementationexample` (`sssexample`) |
| `7f30d66` | Extractors: Unity engine enums (PrimitiveType, LightType, LightShadows, LightShape, KeyCode, TextAlignmentOptions) and `HumanRole._roleColor`; `extract.py … roles` target |
| `1d44005` | Tests: toy editing, collision bodies, SSS examples; fix the abilities example's hold mode |
| `e57ac64` | Parenting to any networked object (`ServerParentId`); the toys benchmark |
| `fe58f25` | Round restart removes every toy and its body before the scene reload |

## Per-type table

All 15 `AdminToyBase` prefabs spawn with the original asset id, initial state (SyncVars +
`OnSerialize` tail) and pose. "Edit" lists the post-spawn SyncVar setters; every setter marks
only the changed SyncVar dirty (the original sync cadence — unchanged values send nothing).

| Toy (CommandName) | Prefab (assetId) | Spawn | Edit | Server collision | Notes |
|---|---|---|---|---|---|
| PrimitiveObject | `PrimitiveObjectToy` (1321952889) | camera pose; args type/color/scale/flags | type, color, flags, transform, smoothing, IsStatic, parent | Cube → unit BoxCollider; others → Unity primitive mesh; layer Default; **Collidable and Visible independent** — invisible primitives block players | flags default 255; color default gray |
| LightSource | `LightSourceToy` (3956448839) | camera pose, scale 1, identity rotation | all nine light SyncVars, transform, smoothing, IsStatic, parent | none (pure client light) | prefab defaults: intensity 1, range 10, white, Hard shadows, **Point** type, spot 30° |
| TargetSport | `sportTargetPrefab` (1704345398) | down-raycast, yaw snapped to 10° | `_syncMode` via buttons; transform, smoothing, IsStatic, parent | extracted prefab colliders as a body | buttons 0–4 need `_syncMode` + FacilityManagement; `RpcSendInfo` 4620; hits relayed via `TargetRpcReceiveData` 59485 |
| TargetDBoy | `dboyTargetPrefab` (858699872) | same | same | same | distinct bullseye/collider settings |
| TargetBinary | `binaryTargetPrefab` (3613149668) | same | same | same | distinct `_stepSize`/`_bullsEyeRadius` |
| Speaker | `SpeakerToy` (712426663) | camera pose, scale 1 | ControllerId, IsSpatial, Volume, Min/MaxDistance, transform, smoothing, IsStatic, parent | none | playback = `VoiceChat.Networking.AudioMessage` Opus frames (≤512 B) to ready clients; audibility client-side |
| Capybara | `CapybaraToy` (3087007600) | down-raycast (FPC), yaw | CollisionsEnabled, transform, smoothing, IsStatic, parent | 2 boxes + sphere from the prefab, layer Default, toggled by CollisionsEnabled | |
| Interactable | `InvisibleInteractableToy` (359728307) | camera pose; args shape/duration/scale | Shape (spawn), IsLocked, InteractionDuration, transform, smoothing, IsStatic, parent | Box/Sphere/Capsule on layer 9 (`InteractableNoPlayerCollision`) — **players pass through**, interaction/search raycasts find it | search: duration > 0, not locked, 0.1 s rate limit, distance² ≤ 3²·1.2 |
| CameraEzArm | `EzArmCameraToy` (1824808402) | camera pose, scale arg | transform, smoothing, IsStatic, parent | none | sync id = map interactables + 1…; label/constraints from prefab |
| CameraEz | `EzCameraToy` (3375932423) | same | same | none | same |
| CameraHcz | `HczCameraToy` (144958943) | same | same | none | same |
| CameraLcz | `LczCameraToy` (2026969629) | same | same | none | same |
| CameraSz | `SzCameraToy` (1734743361) | same | same | none | same |
| Text | `TextToy` (162530276) | feet + yaw; args joined | `_textFormat` (Unicode, null/empty), `_displaySize`, `Arguments` SyncList, transform, smoothing, IsStatic, parent | none | Mirror `WriteString` bound (65534 B) is the only length limit; TMP rich text client-side |
| Waypoint | `WaypointToy` (3938583646) | camera pose; args bounds/priority/visualize | BoundsSize (clamped 255.9961, abs), Priority, VisualizeBounds, transform (waypoint follows), smoothing, IsStatic, parent | none | waypoint id in the initial tail; freed on destroy |

`CullableParentToy` (`SpawnableCullingParent`, 2332883846) is **not** an `AdminToyBase` and is
not spawnable by `spawntoy` in vanilla (LabAPI-only); it is intentionally not ported.

### Cross-cutting behaviour

- **Parenting**: `set_parent` accepts any networked object (`ServerParentId` names any
  `NetworkIdentity` — toys, doors, chambers, players). Local pose is kept
  (`worldPositionStays: false`); the world pose resolves through the parent chain (toy parents
  recursively, non-toy parents from their `World` pose). `RpcChangeParent` (hash 6504) goes to
  observers; the initial-state tail carries the parent id for late joiners. Cycles and
  self-parenting are refused; children unparent when their parent is destroyed.
- **Physics**: toys are dynamic bodies in `PhysicsWorld`; only the body's few colliders are
  re-posed/re-scaled — the static BVH is never rebuilt (asserted in tests and the benchmark).
  Bodies are rebuilt on shape/flag changes, removed on destroy (including the target Remove
  button), and attached when the collision world arrives after a toy spawned.
- **Late join**: every toy is replayed with its current initial state (parent id, waypoint id,
  camera sync id included) — verified byte-for-byte against `serialize_server(initial)`.
- **Round restart**: `clear_admin_toys` removes every toy and its body before `clear_scene`;
  the fresh Session starts with an empty registry and waypoint ids are free again.
- **Smoothing**: `MovementSmoothing` replicates; the client lerps with
  `deltaTime * smoothing * 0.3` (`smoothing_factor` helper). `IsStatic` replicates and feeds
  the waypoint.

## RA surface

- `spawntoy [list|<CommandName> [args…]]`, `destroytoy <netId>` — FacilityManagement, players only.
- `sssimplementationexample [index|stop]` (alias `sssexample`) — PermissionsManagement.
  Lists the six examples; activates one; `stop` deactivates and sends an empty pack.
  - **4 — Primitive Spawner** and **5 — Light Spawner**: the vanilla in-game toy editors.
    Per-user values (type/color/scale/opacity/collisions/renderer; light parameters) spawn a
    toy, write its SyncVars, append a per-toy destroy button (`SettingId = netId`) and a
    destroy-all button, and resend the pack to every FacilityManagement holder. FacilityManagement
    is validated per action; the colour preview updates go only to the editing user.
  - 0 — fields demo, 1 — abilities (MovementBoost 60 + Scp207 health drain, medkit heal-ally),
    2 — text areas + human scanner, 3 — pages (per-user packs).
- Examples (RA, FacilityManagement):
  ```
  spawntoy PrimitiveObject Cube #ff0000 2 Collidable,Visible
  spawntoy PrimitiveObject Sphere #00ff0080 1.5 Collidable      (transparent green sphere, no renderer, still collidable)
  spawntoy LightSource
  spawntoy Text Hello world
  spawntoy Waypoint 10 20 30 5 true
  spawntoy Interactable Box 1.5 1
  spawntoy Capybara true
  spawntoy TargetSport
  sssexample 4      (Primitive Spawner tab for every FacilityManagement holder)
  sssexample stop
  destroytoy 42
  ```

## Tests

All suites skip (not fail) when `data/` is missing. New suites:

- `crates/sl-game/tests/admin_toys_editing.rs` (10): every type's setters and wire encoding,
  Unicode text, parent chain/RPC/tail/world pose/cycles/unparent, parenting to a non-toy
  object, late-join initial state, speaker audio frames, restart cleanup.
- `crates/sl-game/tests/admin_toys_physics.rs` (7): invisible-but-collidable primitives block
  the player mask; flags/shape/scale/pose rebuild only the body; capybara/target prefab
  colliders; interactable layer 9 pass-through; late physics attach; parented bodies; 50
  bodies never rebuild the static hierarchy.
- `crates/sl-game/tests/sss_examples.rs` (8): spawner spawn/edit/destroy/destroy-all,
  per-action permission, colour previews, per-user page packs, abilities boost/drain/toggle,
  scanner, status reports, join filter, malformed-response disconnects.
- Existing `admin_toys.rs` (2) extended for the new signatures.

## Verification results (this worktree)

- `cargo fmt --all --check` — clean.
- `cargo clippy --workspace --all-targets -- -D warnings` — no warnings.
- `cargo test --workspace --no-fail-fast` — **97 suites, all pass** (data present).
- `cargo build --release -p slrusted` — OK (with `SL_MANAGED` set).

## Benchmark

`cargo run --release -p sl-game --example admin_toys_bench` (Release, this machine, full
Facility collision world: 7974 colliders / 451670 triangles; two clients):

| Operation | Result |
|---|---|
| Spawn 100 primitives / 100 texts / 50 lights / 50 targets | 46.6 / 48.7 / 20.7 / 36.2 ms total |
| Spawn one toy | mean 507 µs, p95 903 µs, p99 1096 µs |
| Spawn broadcast (300 toys, 2 clients) | 82.5 KiB |
| Per-tick SyncVar updates (300 toys: move/colour/text/light) | mean 643 µs, p95 1140 µs, p99 1454 µs |
| Per-tick queries (43 rays/sphere casts + target rays) | mean 2502 µs, p95 3478 µs, p99 4046 µs |
| Per-tick delta broadcast (2 clients) | mean 14.3 KiB |
| Late-join replay (300 toys) | 63.2 KiB, 1.3 ms |
| Destroy one toy | mean 41 µs, p95 119 µs, p99 142 µs |
| Mass destroy broadcast (3 clients) | 6.2 KiB |
| Resident memory | ~138 MiB (whole benchmark process) |

The static collider count is asserted unchanged after every phase.

## Data regeneration (required after this change)

```sh
SL="C:/Program Files (x86)/Steam/steamapps/common/SCP Secret Laboratory Dedicated Server"
dotnet run -c Release --project tools/schema-extract -- "$SL/SCPSL_Data/Managed" data/schema/schema.json
tools/asset-extract/.venv/Scripts/python -I tools/asset-extract/extract.py "$SL/SCPSL_Data" data/world colliders
tools/asset-extract/.venv/Scripts/python -I tools/asset-extract/extract.py "$SL/SCPSL_Data" data/world roles
```

- `schema.json`: now includes the Unity engine enums (PrimitiveType, LightType, LightShadows,
  LightShape, KeyCode, TextAlignmentOptions).
- `colliders.json`: `toy:*` prefab colliders + `primitive_meshes` (Cube 327 … Quad 332).
- `roles.json`: `role_color` per human role (the scanner's `GetColoredName`).

## Running the server

```sh
cargo build --release -p slrusted
./target/release/slrusted --offline --port 7778 --data data
```

(Do not use port 7777 if the official server or another agent's server occupies it.)

## Manual client checklist (owner; the agent does not launch the client)

1. `spawntoy list` shows the 15 CommandNames; spawn one of each type — the client shows the
   original prefab (correct model/colour/scale), no desync or disconnect.
2. Primitive: spawn `Cube #ff0000 2 Collidable` (no Visible) — invisible, but the player
   capsule stops against it; `Visible` only — visible, walk-through. Scale/pose edits move the
   collider with the model.
3. Light: `sssexample 5`, spawn with intensity/range/colour/type changes — the light updates
   live; per-toy destroy and destroy-all remove them.
4. `sssexample 4`: spawn primitives from the tab (type, preset/custom colour, opacity,
   per-axis scale, collisions/renderer toggles); destroy buttons work; a second player without
   FacilityManagement sees no tab and cannot spawn.
5. Targets: shoot — hit markers/bullseye distance; buttons (HP ±, reset time ±, global results,
   remove) with and without `_syncMode`; Remove deletes the collider too.
6. Interactable: search (duration), lock/unlock, instant interaction (duration 0); players walk
   through the collider.
7. Text: Unicode/Cyrillic/rich text, empty text, `{0}` arguments via the SyncList (plugin/API).
8. Waypoint: relative positions follow the toy when it moves; bounds/priority edits apply.
9. Speaker: a plugin/API `AudioMessage` on the toy's ControllerId is audible near the toy and
   culled by MaxDistance (client-side).
10. Parenting (API/plugin): toy on a door/chamber/player follows it; late joiners see the
    parented pose; destroying the parent unparents children.
11. Late join: a second client joining mid-round sees every toy with its current state.
12. Round restart: all toys and their colliders are gone; waypoint ids reuse cleanly.
13. Cameras: spawn each zone camera — correct label/constraints/sync id (usable once SCP-079
    is ported; until then they exist and replicate but cannot be controlled).

## Known limits (honest scope)

- SCP-079 itself is not ported, so toy cameras cannot be controlled yet (they spawn, replicate
  and carry correct ids).
- `SpawnableCullingParent` is LabAPI-only in vanilla and not ported.
- Speaker audio is transmitted, not decoded/mixed server-side (as in vanilla); no plugin audio
  API surface yet (`sl-plugin-api` is a later phase) — `Session::send_admin_toy_audio` is the
  Rust entry point.
- Non-toy parents contribute their `World` pose; a player parent's pose updates as the player
  moves only when the toy's pose is refreshed (the map's doors/chambers are posed by the
  facility/elevator code). Vanilla re-parents client-side every frame; the server-side body
  follows on the next transform/parent update.
- The abilities example's heal-ally uses the capsule raycast (no per-hitbox model raycast);
  the original code checks only the medkit, the ray and `IsEnemy` (the "stationary" wording is
  hint text, not a server check), and this port matches that.

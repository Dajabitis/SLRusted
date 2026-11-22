# AdminToys audit — SCP:SL 14.2.9

Sources checked for this audit (never from memory):

- `Assembly-CSharp.dll` of the installed 14.2.9 Dedicated Server
  (`ilspycmd -l c`, class list of the `AdminToys` namespace).
- The decompiled 14.2.9 sources under
  `D:\SCP14\1428\SCP-Secret-Laboratory-Decompilation\Assets\Scripts\Assembly-CSharp\AdminToys`.
- The extracted Unity project `D:\SCP14\SCPSL-Unity\Assets\GameObject\*Toy*.prefab`
  (layers, colliders, serialized defaults).
- `data/schema/schema.json` (SyncVars, RPC hashes, enums) and `data/world/identities.json`
  (prefab asset ids, serialized component state, `InteractableCollider`s, settings).
- Existing SLRusted code (`crates/sl-game/src/admin_toys.rs` at commit `5beb177`).

## Complete class list in 14.2.9

The DLL's `AdminToys` namespace contains exactly these `NetworkBehaviour` classes:

`AdminToyBase` (abstract), `PrimitiveObjectToy`, `LightSourceToy`, `ShootingTarget`,
`SpeakerToy`, `InvisibleInteractableToy`, `Scp079CameraToy`, `CapybaraToy`, `TextToy`,
`WaypointToy`, `SpawnableCullingParent`, plus helpers (`RoomReaderWriters`,
`PrimitiveFlags`, nested types). Names from older versions or the task's indicative list
map as follows:

- "InteractableToy" is `InvisibleInteractableToy` (`CommandName` "Interactable").
- "CameraToy" is `Scp079CameraToy`, shared by five prefabs (EzArm/Ez/Hcz/Lcz/Sz).
- "ShootingTarget variants" are one class, three prefabs (`sportTargetPrefab`,
  `dboyTargetPrefab`, `binaryTargetPrefab`) with different serialized settings.
- `SpawnableCullingParent` (prefab `CullableParentToy`) is a plain `NetworkBehaviour`,
  **not** an `AdminToyBase`: `spawntoy` never lists it (the command enumerates
  `TryGetComponent<AdminToyBase>`). It exists for LabAPI plugins
  (`LabApi.Features.Wrappers.SpawnableCullingParent.Create`).
- "WaypointToy / AdminToyWaypoints": `WaypointToy` is the networked toy;
  `RelativePositioning.AdminToyWaypoint` is its non-networked waypoint component
  (id assigned in `OnStartServer`, sent in the initial `OnSerialize` tail).
- There is no "Plane/floor" separate class: Unity's `PrimitiveType` enum has
  `Sphere, Capsule, Cylinder, Cube, Plane, Quad` (Quad is the one-sided plane).
- `TextToy` has no server-side length limit on `_textFormat`; the only bound is
  Mirror's `WriteString` (ushort length, 32 KiB UTF-8). Display size defaults to
  `(200, 50)` (`DefaultDisplaySize`), rendering is TextMeshPro on the client.
- `SpeakerToy` audio is **not** an RPC: the server (plugins via
  `LabApi.Features.Audio.AudioTransmitter`) sends `VoiceChat.Networking.AudioMessage`
  (`byte ControllerId`, `ushort length`, raw Opus bytes, 48 kHz mono, 480-sample frames,
  120 kbps, gain ×1.4142135) to authenticated clients; `AudioTransceiver` routes it to
  every `SpeakerToyPlaybackBase` with matching `ControllerId` within `MaxDistance`.
  Vanilla `spawntoy Speaker` creates a silent speaker with `ControllerId 0`.
- In-game editing of primitives/lights in vanilla happens through the server-specific
  settings examples `SSPrimitiveSpawnerExample` / `SSLightSpawnerExample`, activated by
  the RA command `sssimplementationexample` (`sssexample`), permission
  `PermissionsManagement`. These are the only vanilla network paths that change toy
  parameters after spawn (per-toy destroy buttons, destroy-all, colors, per-axis scale,
  light parameters). Generic SyncVar editing (`toyedit`-style commands) does not exist
  in vanilla; LabAPI plugins set the `Network*` properties directly.

## Network lifecycle (AdminToyBase)

- SyncVars (bits 1..16): `Position` (Vector3), `Rotation` (Quaternion), `Scale` (Vector3),
  `MovementSmoothing` (byte), `IsStatic` (bool). Subclasses continue at bit 32.
- `OnSerialize(initialState)` appends the parent's `NetworkIdentity.netId` (uint, 0 = none)
  **after** the SyncVars. `WaypointToy` appends its waypoint id (byte) after that;
  `Scp079CameraToy` appends `Camera.SyncId` (ushort).
- `OnStartServer` → `UpdatePositionServer`: copies the transform's **local** pose into the
  SyncVars. `LateUpdate` (server) repeats this every frame while `!IsStatic`; the values
  only go on the wire when changed (SyncVar dirty bits), so static toys send nothing.
- `OnTransformParentChanged` (server) → `RpcChangeParent(uint parentId)` to all observers
  (hash 6504, `System.Void AdminToys.AdminToyBase::RpcChangeParent(System.UInt32)`).
  Client reparents with `worldPositionStays: false`; a parent id of 0 (or an unknown id)
  unparents. Late joiners get the parent id from the initial state instead.
- `MovementSmoothing`: client lerps local pose with `t = deltaTime * smoothing * 0.3`.
- Toys spawn with no owner; `CustomInterestManagement` shows every toy to every ready
  connection, and `SpawnObserversForConnection` replays them to late joiners.
- `destroytoy <netId>` (permission FacilityManagement) looks the id up in
  `NetworkUtils.SpawnedNetIds`, requires an `AdminToyBase` on it, and calls
  `NetworkServer.Destroy`. Round restart reloads the scene, destroying all toys.
- `spawntoy` (permission FacilityManagement, players only): `spawntoy list` lists the
  `CommandName`s; `spawntoy <name> [args...]` instantiates the matching prefab and calls
  `OnSpawned(admin, arguments)` where `arguments.Array[0]` is the command name itself.

## Per-toy table (state at 5beb177)

Prefab asset ids come from `data/world/identities.json`. "SyncVars" lists the subclass
fields after the five base fields. All 15 `AdminToyBase` prefabs already spawn with the
correct asset id, initial state and pose in SLRusted; the columns note what was missing.

| AdminToy | Оригинальный класс | Prefab (assetId) | NetworkIdentity | SyncVars (subclass) | RPC | Состояние SLRusted (5beb177) |
|---|---|---|---|---|---|---|
| PrimitiveObject | `AdminToys.PrimitiveObjectToy` | `PrimitiveObjectToy` (1321952889) | prefab, no owner | `PrimitiveType` (int enum), `MaterialColor` (Color), `PrimitiveFlags` (byte flags) | base `RpcChangeParent` | spawn/args/initial state OK; **no server collision**, no parameter updates, no parenting, no smoothing/IsStatic handling |
| LightSource | `AdminToys.LightSourceToy` | `LightSourceToy` (3956448839) | prefab | `LightIntensity`, `LightRange`, `LightColor`, `ShadowType` (enum), `ShadowStrength`, `LightType` (enum), `LightShape` (enum), `SpotAngle`, `InnerSpotAngle` | base | spawn OK (defaults from prefab: intensity 1, range 10, white, Hard shadows, Spot type, spot 30°); **no parameter updates** (no SSS example, no API) |
| TargetSport | `AdminToys.ShootingTarget` | `sportTargetPrefab` (1704345398) | prefab | `_syncMode` (bool) | `RpcSendInfo(int,int)` 4620; `TargetRpcReceiveData(float,float,Vector3,DamageHandlerBase)` 59485 | spawn pose/buttons/damage report OK; hitscan integrated; no server-side physics body (vanilla targets are static colliders — bullets use the extracted root box, matching) |
| TargetDBoy | `AdminToys.ShootingTarget` | `dboyTargetPrefab` (858699872) | prefab | same | same | same; distinct bullseye/collider/step settings extracted per prefab |
| TargetBinary | `AdminToys.ShootingTarget` | `binaryTargetPrefab` (3613149668) | prefab | same | same | same; `_stepSize`/`_bullsEyeRadius` differ (0.085536) |
| Speaker | `AdminToys.SpeakerToy` | `SpeakerToy` (712426663) | prefab | `ControllerId` (byte), `IsSpatial` (bool), `Volume`, `MinDistance`, `MaxDistance` | base | spawn OK (defaults IsSpatial=true, Volume=1, Min=1, Max=15); **no AudioMessage path** |
| Capybara | `AdminToys.CapybaraToy` | `CapybaraToy` (3087007600) | prefab | `CollisionsEnabled` (bool) | base | spawn OK (down raycast, yaw); **no server collision** (prefab has 2 box + 1 sphere colliders on layer Default) |
| Interactable | `AdminToys.InvisibleInteractableToy` | `InvisibleInteractableToy` (359728307) | prefab | `Shape` (enum Box/Sphere/Capsule), `InteractionDuration`, `IsLocked` | base | spawn/search/events OK; interaction distance OK; **no server collider** (layer `InteractableNoPlayerCollision` = 9, players pass through in vanilla), `IsLocked` never settable |
| CameraEzArm | `AdminToys.Scp079CameraToy` | `EzArmCameraToy` (1824808402) | prefab | `Label` (string), `Room` (RoomIdentifier → 3 sbytes), `VerticalConstraint`, `HorizontalConstraint`, `ZoomConstraint` (Vector2) | base | spawn OK, sync id tail = map interactables + 1; SCP-079 role itself unported (camera usable only once SCP-079 is ported) |
| CameraEz | same | `EzCameraToy` (3375932423) | prefab | same | base | same |
| CameraHcz | same | `HczCameraToy` (144958943) | prefab | same | base | same |
| CameraLcz | same | `LczCameraToy` (2026969629) | prefab | same | base | same |
| CameraSz | same | `SzCameraToy` (1734743361) | prefab | same | base | same |
| Text | `AdminToys.TextToy` | `TextToy` (162530276) | prefab | `_displaySize` (Vector2), `_textFormat` (string); SyncList<string> `Arguments` | base | spawn OK (feet + yaw, joined args); **no text/size updates**, `Arguments` SyncList never written |
| Waypoint | `AdminToys.WaypointToy` | `WaypointToy` (3938583646) | prefab | `VisualizeBounds` (bool), `Priority` (float), `BoundsSize` (Vector3, clamped to 255.9961, abs) | base | spawn OK, waypoint id assigned/freed, relative positions use it; **no movement** (waypoint pose frozen at spawn), no bounds/priority updates |
| (CullableParent) | `AdminToys.SpawnableCullingParent` | `CullableParentToy` (2332883846) | prefab | `BoundsPosition`, `BoundsSize` (bits 1, 2 — no AdminToyBase) | none | not spawnable by `spawntoy` in vanilla; no SLRusted support (LabAPI-only entity) |

## Original behaviours that drive the implementation

1. **PrimitiveObjectToy** (`SetPrimitive`): Cube → `BoxCollider` (unit cube); every other
   type → `MeshCollider` (convex except Plane/Quad). `SetFlags`: collider enabled iff
   `Collidable` (1), renderer enabled iff `Visible` (2) — **independent properties**.
   `SetColor`: alpha ≥ 1 → opaque material, else transparent. The GameObject is on layer
   **Default (0)**; the player capsule collides with it via the layer matrix.
   `OnSpawned` args: `[1]=PrimitiveType`, `[2]=HTML color`, `[3]=uniform scale`,
   `[4]=PrimitiveFlags` (default 255). Camera pose. `Start` re-applies mesh/flags.
2. **LightSourceToy**: pure client-side light; server only stores/replicates the nine
   SyncVars. `SetType` clamps `> Point` to `Point` on the client and forces
   `ShadowType=None` for `Directional`. `OnSpawned` sets camera position and scale 1,
   rotation untouched (identity). No server logic to port beyond replication.
3. **ShootingTarget**: `_hp/_maxHp/_autoDestroyTime` live on each client; the server only
   toggles `_syncMode`, destroys (button 5), and relays hits (`TargetRpcReceiveData` to
   the attacker, or everyone in sync mode). Buttons 0–4 require `_syncMode` and a
   non-local player, then `RpcSendInfo(maxHp, autoReset)` to everyone. FacilityManagement
   required. `Damage` requires an `AttackerDamageHandler` with a live hub. The bullseye
   distance is measured from `hub.transform.position` (feet).
4. **TextToy**: `RefreshText` = `Misc.FormatAvailable(TextFormat, Arguments)` when the
   SyncList is non-empty, else the raw format string. TMP rich text (`<color=...>`,
   `<size=...>`) is interpreted by the client. Empty/null text renders nothing.
5. **SpeakerToy**: hooks push `ControllerId`, `spatialBlend`, volume and distances into
   the playback component. Audibility is client-side (`MaxDistance` culling).
6. **InvisibleInteractableToy**: `SetCollider` builds Box (unit), Sphere (r=0.5) or
   Capsule (h=2, r=0.5) at runtime; layer 9 (`InteractableNoPlayerCollision`) — the FPC
   mask excludes it, so it never blocks movement. `ServerInteract` fires `OnInteracted`
   only when `InteractionDuration <= 0`; searching requires `CanSearch`
   (`duration > 0 && !IsLocked`), 0.1 s request rate limit, distance ≤ `3²·1.2`.
7. **Scp079CameraToy**: `OnStartServer` increments `Scp079InteractableBase.InstancesCount`
   (map cameras/speakers already counted), assigns `Camera.SyncId`, copies label and axis
   constraints from the prefab's `Scp079Camera`. Room resolves from position
   (`TryGetRoom`, else nearest). Toy camera ids must not collide with map ids.
8. **WaypointToy**: `BoundsSize` hook clamps to `Vector3.Min(size, 255.9961).Abs()`;
   `LateUpdate` pushes `Priority`/`IsStatic` into the waypoint and, while `!IsStatic`,
   moves children by the frame delta. `AdminToyWaypoint.SqrDistanceTo` uses the rotated
   bounds and `priority²·sign(priority)` bias; static waypoints ignore bounds.
9. **CapybaraToy**: colliders (2 boxes + sphere, layer Default) toggled by
   `CollisionsEnabled`; pose = down raycast (2 m) from FPC position, yaw only.
10. **SSS examples**: `SSSEntriesPack` (settings definitions), `SSSClientResponse`
    (value updates), `SSSUpdateMessage` (server→client label/value updates),
    `SSSUserStatusReport`. Setting type codes: GroupHeader 0, Keybind 1, Dropdown 2,
    TwoButtons 3, Slider 4, Plaintext 5, Button 6, TextArea 7. Both spawner examples
    validate FacilityManagement per action, add per-toy destroy buttons
    (`SettingId = netId`) and a destroy-all button, and resend the pack after changes.
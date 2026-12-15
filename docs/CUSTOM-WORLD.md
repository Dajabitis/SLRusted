# Custom worlds — disabled generation, physics-only colliders, client visuals, zones and fog

Custom worlds are built from the persistent scene objects plus three existing
mechanisms — admin-toy primitives, the Rapier/query physics world, and private
per-player visuals. There is no second game world and no client modification.
Owners construct maps (e.g. a future Site-11) with plugins/modules through the
Rust SDK, the C# SDK, or admin commands; this document is the contract.

## 1. Disabling vanilla generation

Verified against the installed Dedicated 15.0 (`Northwood.SCPSL.dll`,
`MapGeneration.SeedSynchronizer`): `GenerationDisabledSeed = -1`. The server
sends it in `SeedMessage`; clients then run `GenerateLevel(false)` — room and
connector generation is skipped, the remaining generation phases run as no-ops,
and late joiners receive the current seed (−1 included). On the vanilla server
the value is reachable only through the LabAPI `MapGenerating` cancel event;
the YAML `map_seed < 1` still means "random".

SLRusted exposes it as an operator setting:

```toml
[world]
generation = "disabled"   # default "vanilla"; restart-required
```

With it, `build_round` creates an empty facility: no rooms, connectors,
doors, elevators, lockers, structures, floor items, holiday objects or
SCP-079 cameras are registered, and decontamination is forced disabled. The
eight persistent scene objects still spawn unconditionally, exactly as on a
stock client. (Player-factory holiday effects and holiday-weighted SCP
assignment are not gated; only holiday objects are.) For a default vanilla
config the wire and gameplay behaviour is unchanged; the generated template
gains the `generation` line and reload classification gains the
restart-required entry.

Required companion file in the data folder, `world/custom-spawnpoints.json`
(see `configs/custom-spawnpoints.example.json`): a validated `fallback` pose
plus optional per-role pose lists (yaw in degrees, cycled deterministically).
Without rooms every role handler is empty, so a disabled world without this
file fails fast at startup instead of spawning players at stale positions.
SCP-079 keeps its vanilla park position but has no cameras or recontainer in
this mode and its role is inert, so custom worlds should take SCP slots out
of `team_queue`. The empty vanilla collision world is expected in this mode:
the fatal empty-geometry gate is waived only here (a failed colliders build
stays fatal). Note `world/colliders.json` is still loaded and built into an
(empty) physics world every round — admin-toy meshes and layers read it — so
the file must still exist and parse. A spawnpoints file deleted after boot
fails the next round build fatally, like other `build_round` errors.

Wire behaviour on connect, late join, round restart and process restart is
the stock one: scene message, then seed −1, then ready/spawn.

Honest limits:

- The client scene is **not** empty: the Facility scene and its baked
  hierarchy and scene behaviours always load; generation only adds rooms.
- If −1 arrives before the client's `SeedSynchronizer.Awake`, client
  `MapGenerated` stays false and generation-completion-gated client systems
  never initialise; if it arrives after, `GenerateLevel(false)` completes
  them. Which case a given connection hits is client-timing dependent (owner
  QA item CW1). Either way it matches a plugin-cancelled vanilla server and
  cannot be changed server-side.
- With zero waypoint anchors, remote entities are encoded with waypoint id 0;
  on the stock client that can collapse their rendered position toward the
  origin. Keep custom content near the origin or anchor it with waypoint
  toys. This needs owner client QA (see CLIENT_QA_REQUIRED.md).
- There is no floor unless the custom world builds one (physics-only colliders
  below). Without geometry, gameplay trusts client positions.

## 2. Object modes

| Mode | Server collider | Client visual | Replicated object |
|---|---|---|---|
| Physics-only | `Session::spawn_physics_collider` / SDK `spawn_physics_box` | none | **none** |
| Physics-only (replicated) | primitive toy body | renderer hidden (`Collidable` only) | yes |
| Visual-only (public) | none (`Visible` only, no `Collidable` bit) | primitive toy for everyone | yes |
| Visual-only (private) | none, ever | primitive for one recipient (`ClientWorld` / `Visuals`) | yes, single observer |
| Combined | primitive toy body follows the toy | primitive toy | yes |

Flags `0` (`None`) is accepted by the spawn path and replicates an inert toy.

Primitive flags are the stock `PrimitiveObjectToy` bits: `Collidable=1`,
`Visible=2`. Cube colliders are analytic boxes; the other five primitive
shapes use Unity's primitive meshes from `colliders.json`. Known degradation
(pre-existing): a non-cube primitive with `Collidable` silently gets no body
when the file, the `primitive_meshes` entry, or the mesh build is missing —
and colliders installed after the physics world settled are not retro-attached
(only `set_physics` attaches pending bodies).

Physics-only colliders live in their own id space (group = owner = handle id),
register pending before the physics world arrives (attached with the toys in
`set_physics`), move/destroy through the handle, and clear with the round's
admin toys. A complex wall can be hundreds of client primitives behind one
optimised server collider: placements are independent of the visuals.

Private visuals are capped (1024 total, 128 per connection, in `sl-net`):
attempts past the cap are rejected, never queued. Public toys have no count
cap. There is no distance culling, no per-object TTL, and no visibility
grouping in `World` today: public objects are observed by every ready
connection. Private shape changes are not applied by the update path;
color/pose updates are. Private visuals are destroyed when the recipient
disconnects and are not restored on reconnect.

An installed Rust world accepts **atomic physics-only** edits through
`Session::apply_physics_batch(Vec<PhysicsColliderEdit>)`. `Spawn` takes local
placements, position, xyzw rotation and optional scale; `Move` takes the
existing handle and pose (`None` retains scale); `Destroy` takes a handle.
Success yields new handles only, in spawn order. Limits are 8192 operations
**and** 8192 affected placements, including moved and removed bodies. Duplicate
edits, stale or pending handles, conflicts, bad poses, unplaceable shapes and
unavailable worlds reject the whole request before publication. Numeric ids
are registry-local: don't reconstruct a handle from a query id. A private
registry stamp rejects handles from earlier sessions even when ids coincide.
The backend validates query geometry and preflights required solver shapes
with a scratch Rapier shape cache. It reserves collection capacity before
commit; this is not recovery from a process-level OOM or panic. No C# ABI
slot or automatic SDK resource tracking is implied by this Rust backend API.

Public and private **replication** still have separate best-effort batch
semantics: invalid specs are skipped, spawns are immediate and callers must
bound work per tick. `spawn_primitives_batch` now attaches eligible solid
bodies together in chunks, not inside each spawn. Public flag 1 is hidden
but replicated; only a physics-only handle skips networking completely.
Rust SDK private updates require the current player **and** the actual
recipient. No change to private capacity, visibility or traffic budgets.
Legacy C# `Visuals.CreatePrimitivesBatch` / `PhysicsBodies.CreatePrimitivesBatch`
loops, `update_private_primitives_batch` and `destroy_admin_toys_batch`
are not atomic calls. C# callback budgets cannot bound work within a call.

Groups: public toys can be parented (`set_parent` / `AdminToy` parent state),
which is the grouping mechanism today. Private visuals and physics-only
colliders have no parenting; move them explicitly. A dedicated group registry
is future work.

### Rust-only private point lights (P1)

An owner callback can call
`game.spawn_private_point_light(PointLightSpec { position, color, intensity, range }, player)`
to create a dynamic, unparented `LightSourceToy` with shadows off for exactly
one current, ready player. The first Spawn already contains the intended
position, RGBA color, intensity and illumination range. Bounds are finite
coordinates within ±100,000, color components 0–1, and intensity and range
0–100. The illumination range is not a delivery radius. There is no automatic
viewer selection, broadcast fallback, spectator tracking or dedicated TTL.

`PrivatePointLight::update` stages all four values before changing live state;
`destroy` retires the handle. Both require the plugin generation, world and
recipient incarnation that created it. Owner unload and recipient disconnect
retire the visual; reconnect does not restore it. The existing private-visual
caps still apply, and lights do not enter the toy/physics registry. The SDK
primitive update/destroy paths reject the light's prefab, including the
existing managed primitive-destroy adapter. Trusted World teardown remains
generic; this is not a plugin sandbox. No managed light methods or ABI22
changes were made.

On source `d954e8f9`, the exact strict Release Rust test
`slforge_private_point_light` decoded one viewer's Spawn/State/Destroy and
covered another owner, an invalid update, no collider, disconnect/reuse and
unload. The existing embedded managed cosmetic test passed against the
unchanged RC Host/SDK and prebuilt probe, exercising legitimate primitive
destruction through the forwarded callback. A negative raw managed call with
a light id was not exercised; the shared helper's wrong-prefab rejection was
covered in the Rust fixture. These are in-memory host checks, not transport,
stock-client illumination or a migration of all CEA behavior.

## 3. Physics API

Query world (`sl-physics::PhysicsWorld`, BVH + posed bodies; Rapier for
dynamics — unchanged, no Frozen Pose):

- Shapes: box, sphere, capsule, triangle mesh (convex flag affects Rapier
  only; ray/sphere queries stay front-face, the overlap SAT test is
  two-sided), terrain.
- Queries: `raycast`/`raycast_all`, `linecast`, `sphere_cast`(+all),
  `overlap_sphere`/`check_sphere`, `overlap_box`/`check_box` (oriented box;
  Parry-exact for primitives with an AABB fallback, per-triangle SAT for
  meshes — a box wholly inside a closed mesh volume without touching a
  triangle reads as a miss), sampled `capsule_cast_sampled`/`overlap_capsule`,
  plus the full `query_batch` surface including `BoxOverlap`/`BoxCheck`.
- `Hit` and `Overlap` report `trigger` (own flag or group override).
- Layers are single-layer per collider with caller-derived masks; the
  collision matrix drives Rapier groups. Materials are Rapier-side
  (friction/restitution/combine), settable at spawn through
  `ColliderPlacement::with_material/with_convex/with_group_owner`. Authored
  material/convex flags from `colliders.json` now also reach Rapier for
  capybara/target toy bodies (previously dropped) — query results unchanged,
  contacts against those bodies use the authored values.
  `spawn_physics_box` does not expose material/convex; use explicit
  placements for those.
- Sampled capsule queries are **not** exact PhysX sweeps (documented on the
  functions and asserted by a test that a thin collider between centres can
  be missed). Exact capsule casting is P1.

## 4. Environment: fog yes, falling snow no

Confirmed network-controllable weather is exactly one lever: the
`CustomPlayerEffects.FogControl` status effect. Its intensity byte is
`FogType + 1` (`FogType` 0..12, both historical trees agree;
`ChristmasInside=10`, `ChristmasOutside=11`), applied per player
(local/spectated client only). Rust: `Session::set_player_fog`,
`environment::fog_type::*`. C#: `Environment.SetFog/ClearFog/GetFog`.

**Server-controllable falling snow does not exist on the stock client.**
Evidence: the only snow ParticleSystems are eight script-less,
`NetworkIdentity`-less `Snowbits` emitters baked into the *Outside Christmas*
room variant (`playOnAwake`, looping, train-local rates 100–500/s); the
variant is selected by the client's compiled-in `Version.ActiveHoliday`
(static, no calendar logic); no RPC, SyncVar, or prefab registration targets
them; the 15.0 dedicated DLL contains no snowfall type. *Snowpile* (networked,
scoop snowballs), *Snowed* (empty marker effect), snow decals and winter fog are
different systems — do not confuse them with snowfall. We do not fake snow
with thousands of networked flakes. Whether the current public client's
compiled holiday ever renders the Christmas variant at all is an
owner-verification item (CLIENT_QA_REQUIRED.md); even then it is a fixed
decoration, not controllable weather.

Zones (`environment::CustomZones`, Rust SDK `Game::create_zone`, `Zone`
handle): server-side box/sphere volumes, validated, lowest id wins on
overlap, never replicated. A zone may carry a fog type; membership is
reconciled once per tick from authoritative positions (O(zones × players)
with small allocations per tick — negligible at tens of zones, the reason
to keep zone counts sane) and applies/clears exactly the `FogControl` the
registry set (join, leave, zone destroy/fog change, disconnect; tracking is
also forgotten on disconnect, and the reconcile compares the *actual*
effect intensity, so fog written by other paths — C# `Environment`, RA
commands, role-change resets — is reasserted by the zone on the next tick
while the player is inside, and connection-id reuse cannot inherit stale
state). Manual fog outside zones stands.

## 5. Public API

Rust (`sl_game::slforge_sdk::Game`, tracked per plugin, destroyed on unload;
tracking covers spawns made inside plugin callbacks — drain, commands,
`on_ready` — while host-direct `Game` use outside a callback is untracked,
and manually destroyed objects stay in the sink until unload, where retire
is a same-scene no-op; collider/zone entries are scene-stamped so a stale
sink entry can never destroy a new session's same-id object):

```rust
game.spawn_physics_box(PhysicsBoxSpec { position, rotation, size, layer, trigger })?;
game.spawn_physics_collider(placements, position, rotation, scale)?;
game.spawn_primitive(spec)?;                 // public toy, returns net id
game.spawn_private_primitive(spec, player)?; // visual-only for one player
game.create_zone(bounds, fog)?;              // Zone handle
game.set_player_fog(player, fog)?;
```

C# (`SLForge.SDK.World`, built on the existing ABI slots — **no ABI change**):

```csharp
PhysicsBodies.CreateBox(position, rotation, size);          // flags selectable
Visuals.CreatePrimitive(recipient, shape, pose, color);    // per-player visual
Environment.SetFog(player, FogType.ChristmasOutside);
```

Pending ABI work for the Native Module Generator contract (append-only
`WorldApiV1` slots, managed ABI 22 → 23, regenerate tables — not done here):
`zone_create(ZoneBoundsV1, fog) -> u64`, `zone_destroy(u64)`,
`zone_set_fog(u64, i32 /* -1 = none */)`, `zone_contains(u64, pos) -> bool`,
and true physics-only spawn/transform/destroy slots returning an opaque
`PhysicsCollider` handle (no net id, no generation exposed). Until then C#
physics bodies are replicated primitive toys, and C# zones do not exist;
Rust has both.

## 6. Custom doors (plan, not implemented)

The accepted vanilla door parity is untouched. A custom door can be composed
from existing pieces when needed: a physics-only collider (or panel-group
body using the facility doors' `panel_motions` machinery) driven per tick by
a small state machine (closed/opening/open/closing, speed, permission check
against the interacting player's keycard via existing inventory permission
helpers), with a primitive-toy visual posed from the same progress, and
`zone`/event hooks on the owner thread. This is a separate subsystem; it was
deliberately not rushed into this change.

## 7. Demo and measured costs

Harness demo (`crates/sl-game/tests/custom_world_demo.rs`, real Session):
disabled facility + custom spawnpoints; physics-only floor/pillar, combined
wall, visual-only decor, private visual, fog zone; asserts collisions, spawn
position, zone fog, and SDK plugin unload cleanup. Wire/render proof on the
stock client is manual QA, not claimed here.

Release measurements (Windows, this branch, `--jobs 2`):

- `admin_toys_bench` (300 toys, full facility loaded): spawn mean 362 µs
  (p95 509 µs), 300-toy every-tick updates mean 404 µs, 43 queries/tick mean
  454 µs, destroy mean 45 µs, RSS 163 MiB (facility data dominates). Caveats:
  the 300 are a mix (100 combined primitives, 100 text, 50 lights, 50 targets —
  bodies are a subset), queries mostly hit the static facility TLAS, and the
  quadratic body rebuild (below) is invisible at ~150 bodies. Command:
  `cargo run -p sl-game --example admin_toys_bench --release --locked --jobs 2`.
- `replication_bench` (packed, 2 observers, synthetic single-component
  objects, CLI counts as shown): 100 objects all-dirty 62 µs and 7.2 KiB/tick;
  1000 → 533 µs / 72 KiB; 5000 → 3060 µs / 360 KiB. Static (0% dirty): 5000
  objects ≈ 58 µs/tick. Static decor is nearly free *per observer at this
  scale*; moving everything every tick is the expensive case, and
  5000-object late-join bursts are a known spike (per-object spawn messages).
- Visual-only objects add no physics bodies. Dynamic scans per query still
  cost linear work. A successful strict structural batch rebuilds the
  dynamic instance array once; pose-only batches update slots in place.
  Pending physics-only attachment and cleanup use placement-sized chunks.
  Oversized or inconsistent legacy records can still fall back to individual
  operations. Repeating single spawns/destroys or destroying public admin toys
  individually can still be quadratic. Prefer static placement for static maps.

Treat the 5000-collider case as a functional batch, not a supported
per-tick update budget. The separate synthetic replication workload already
cost about 3.06 ms and 360 KiB per tick for 5000 all-dirty visual objects
and only two observers, before real gameplay or client costs. Do not plan
5000 changing objects/bodies every tick. A full-platform update-rate or
100-player custom-map limit has not been measured.

## Validation boundaries

**P0 backend check (Windows Release, 2026-12-15).** Three targeted in-memory
suites passed with strict 15.0.0 fixtures: `physics_only_colliders` 9/9,
`custom_world_batch` 1/1 and `custom_world_demo` 1/1, no skips. For 100,
1000 and 5000 one-box bodies, the full rebuild counter advanced by 1, 0,
1 on create, move and destroy respectively; Rapier collider and registry
counts returned to zero. The tests also reject a malformed batch tail and
a failed convex build without publishing changes, check handle reuse across
sessions, and verify that a wrong recipient changes neither SyncVar bytes
nor dirty bits. The two-sample capsule sweep misses a thin obstacle; three
samples hit it in this fixture. This is **approximate**, not a parity claim.

Reproduce with `SLRUSTED_STRICT_FIXTURES=1` and `SLRUSTED_TEST_DATA` set to
the local root containing `schema/schema.json` and `world/{identities,roles,items,colliders}.json`:

```sh
cargo test --release --locked --offline --jobs 2 -p sl-game --test physics_only_colliders --test custom_world_batch --test custom_world_demo -- --nocapture --test-threads=1
```

This gate does not include Clippy, latency percentiles, RSS, client rendering
or socket delivery. To profile separately, set `SLFORGE_BATCH_PROFILE=1` and
run only `batch_create_move_destroy_has_one_zero_one_rebuilds`: 100 fresh
worlds per size, timing the owner calls only, excluding input construction.

The targeted strict Rust regression
`environment::tests::late_join_fog_serializes_priority_transitions_for_the_correct_player`
serializes the player-effect component for two owned network objects. The late
player is evaluated at the overlap spawn position before movement; leaving the
higher-priority zone, returning, and removing that zone preserve the expected
priority and do not change the other player's serialized fog byte. This verifies
server-side serialization, not packet delivery or visuals in the original client.

Earlier Windows smoke logs show offline loopback startup at 120 TPS in both
disabled-generation and vanilla modes. They do not prove graceful shutdown:
the runner closed stdin before its delayed `quit`, and the processes exited
with code 1. Repeat only in a verified loopback-only process environment, using
a temporary app-data directory/config and a dedicated free local port. Keep
stdin open and drain stdout independently. After asserting the loopback listening
line and expected map generation mode, write and flush `quit
`, wait for
exit code 0, and record the log. A timeout is a failed smoke, never a pass.

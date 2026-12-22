# SLRusted architecture and implementation map

This is the durable code map, not a live parity matrix. Current acceptance lives in [STATUS](../STATUS.md). Paths refer to the supplied source tree; no new build or benchmark was performed for this rewrite.

## 1. Ownership and execution

`slrusted` is the process entry point. `sl-game::Session` owns gameplay; `sl-net::World` owns replicated identities, components and observer state. Keep mutation and authoritative event order on the owner thread. Worker results are scoped, validated and applied by the owner; they are not another authoritative simulation. Network IO, deferred preparation and optional parallel Rapier are distinct from parallel game-state writes. `sl-config` defaults to sequential mode; experimental `auto` and other profiles need measured validation. Preserve deterministic ordering, generation/lifetime checks, bounded queues and shutdown.

At 120 requested TPS the nominal tick budget is 8.33 ms. Report p50/p95/p99, missed deadlines, queue depth, per-system work and replication bytes under equivalent workload; average TPS alone is insufficient. Earlier Round 1.5–5.3 profiles are historical observations for specific hardware, SHA, scene and profiles. Do not extrapolate their speedups. Worker scheduling and adaptive physics must not change accepted movement or game event order.

## 2. Crate map

| Path | Responsibility |
|---|---|
| `crates/slrusted` | startup, owner loop, routing, shutdown, Central listing, SLForge host, telemetry |
| `crates/litenet` | UDP transport, channel/reliability/handshake, resource limits |
| `crates/mirror-proto` | message serialization, hashes, batching, SyncVar/RPC primitives |
| `crates/sl-net` | replicated world, identities, observer/ownership, spawn/despawn |
| `crates/sl-auth`, `sl-crypto` | preauth, signed tokens, keys, encrypted communication |
| `crates/sl-proto` | loaded schema, messages, templates, enum lookup |
| `crates/sl-mapgen`, `sl-world` | seeded facility and item/world data |
| `crates/sl-game` | session, roles, motor, damage, weapons, inventory, SCPs, facilities, voice |
| `crates/sl-map-editor` | ProjectMER maps and schematics, editing state; no game dependency |
| `crates/sl-physics` | BVH queries, casts, collision and dynamic Rapier bodies |
| `crates/sl-config` | TOML, vanilla-style config and runtime profile |
| `crates/sl-admin`, `sl-console` | permissions, RA/console, query, admin stores and logs |
| `crates/sl-plugin-api` | trusted statically registered synchronous Rust events |
| `crates/slforge-inprocess`, `slforge-modules` | host/ABI and registered module services |
| `crates/sl-worker-pool`, `sl-dependencies`, `sl-scheduler`, `sl-multirate` | worker preparation, dependency order, clocks |
| `crates/sl-profiling`, `sl-metrics`, `sl-monitor`, `sl-telemetry` | profiling, metrics and monitor transport |
| `crates/sl-voice` | minimal separate crate; active routing in `sl-game/src/voice.rs` |
| `slforge/` | SDK, managed host, examples and tests |

## 3. Protocol and version migration

14.2.9 uses Assembly-CSharp; 15.0 split gameplay into Northwood.SCPSL, Northwood.Centrals, Northwood.Versioning, DigitalDust and LiteNetLib4Mirror. The measured migration map reported Mirror unchanged apart from three self-serializing extension files; LiteNetLib ProtocolId 13 and constants matched. This is not proof every game payload is unchanged. 15.0 schema in this archive has 124 messages and 155 behaviours; comparison baseline was 103/145. Version gates require exact 15.0.0 where backward compatibility is disabled. Read schema and original codec, not just managed type names.

Migration-sensitive items: DisarmMessage removal of PlayerIsNull; ShieldBreak target u32; RegularRestart/ServerRebootRestart formats; Tesla reason; new signatures after namespace changes; BaseLocker and GeneratorBase inherited SyncVars; Decontamination, RpcDetonate, RoundStartTimestamp, reworked elevator family, self-serializing SCP-953 messages. ItemType values were unchanged in measured comparison; RoleTypeId 30/31 added; RoomName Surface aliases/new IDs; DoorPermissionFlags.All changed. Radio now Short/Long. These are comparison facts, not a blanket claim that all Rust handlers have passed stock-client QA.

Central Server: maintain original security decisions including global bans, S&C bypass flags, token validation and failure policy. 15.0 introduced directory discovery and api subdomain; endpoint shapes and TokenVersion 2 were reported unchanged. Key equality in private fixtures does not establish production authorization. Keep local-only tests, no official listing/auth experiments without permission.

## 4. Gameplay implementation map

`crates/sl-game/src/session.rs` and `session/` coordinate roles, movement, round and network handling. Keep one path for mutation. Relevant modules:

| Concern | Files / modules |
|---|---|
| Roles and spawn | `roles.rs`, `scp_spawner.rs`, `spawnpoints.rs`, `fpc.rs`, `motor.rs`, `session/movement.rs`, RA commands |
| Damage and effects | `damage.rs`, `effects.rs`, `stats.rs`, `hume_shield.rs`, role-specific handlers |
| Items and weapons | `inventory.rs`, `pickups.rs`, `pickups/`, `firearms/`, `grenades/`, `item_states.rs`, `keycards.rs`, `jailbird.rs`, `scp914.rs` |
| SCPs | `scp049.rs`, `scp0492.rs`, `scp079/`, `scp096.rs`, `scp106.rs`, `scp173.rs`, `scp3114.rs`, `scp939.rs`, `scp953.rs`, item SCP modules |
| Facility | `facility.rs`, `doors.rs`, `door_curves.rs`, `elevators.rs`, `waypoints.rs`, `lockers.rs`, `locker_curves.rs`, `generators.rs`, `tesla.rs`, `windows.rs` |
| Round and environment | `round.rs`, `respawn.rs`, `round_end.rs`, `escape.rs`, `warhead.rs`, `decontamination.rs`, `deadman.rs`, `seasonal.rs`, `chopper.rs`, `cassie.rs` |
| Client-facing features | `voice.rs`, `sss.rs`, `admin_toys.rs`, `drawable_lines.rs`, `subtitles.rs`, `newbroadcast.rs`, `chaoscar.rs` |

Role changes preserve previous angles when UseSpawnpoint is absent; the existing FPC-sync transports pitch rather than adding a new field. ShowIntroScreen is owner-facing; visual proof requires a client. SCP-953 requires extracted disguise registry; unavailable roles must not silently become half-initialized. Terminal grapple state must outlive the attacker when original does; active late join is distinct from abandoned frozen late join. ChaosCar native settings are one bool + three little-endian floats (13 bytes); validate length, scope and lifecycle. For complete current results see STATUS.

## 5. Physics and animation

Queries and simulation are separate: collision world/BVH for ray/sphere/capsule queries and movement, Rapier for dynamics. Game-specific compatibility paths live locally; do not alter global physics to match one item. Unity may differ in substep arithmetic, contact ordering, speculative contact generation, friction, sleeping, transform rounding and mesh feature choice. Compare actual native inputs, not rounded printouts. Keep native and Rust output paths separate. A numerically exact isolated cast is not an exact continuous trajectory.

SCP-018: `sl-game/src/grenades/scp018.rs`, `grenades/mod.rs`, `sl-physics/src/prediction_sweep.rs`, `physx_sphere_reference.rs`, cast geometry tests. Initial Rigidbody handoff and prediction sweep have different failure modes; 14.2.9 validated arithmetic is reusable, not proof of 15.0 PhysX parity. Measure both same-input and full trajectory. Ordinary pickups: frame velocity, per-body angular cap, free-fall and energy/sleep paths. Do not mask errors by global clamping or silently moving objects.

Doors, elevators, lockers: use prefab/Animator-derived curves, correct waypoint-local transforms, accepted pickup assignment/revalidation and per-observer snapshots. Collision panels and visual objects are distinct; verify support normals, initial overlap, exits from rotating cabin, closed/open boundaries and late joins. Maintain native replication cadence where applicable, not one packet per render frame. Surface season variants have different content; no 14.2.9 fixture substituted for 15.0.

## 6. Data, tools and verification

`tools/schema-extract` reads managed assemblies; `tools/asset-extract` extracts Unity assets; `tools/migration15` compares inventories/schema; `tools/oracle-plugin` captures native dedicated-server behaviour; `tools/oracle-normalize` normalizes reference inputs; `tools/litenet-harness`, `sl-bot`, `protocol-replay` exercise local transport/codec scenarios. `tools/release` builds and verifies packages. Keep game-derived outputs private and regenerate matching data atomically. See [Operations](OPERATIONS.md).

## 7. Extension boundary

SLForge runs trusted C# in-process via versioned ABI, with selected owner-thread contexts and handles. Future addressable replication and async plugin work must preserve owner authority, lifecycle and resource budgets. No sandbox, arbitrary new client assets, generic Harmony or native hot unload claim. See [SLForge](SLFORGE.md).

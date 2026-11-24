# Item parity audit (SCP:SL 14.2.9)

Audit of every `ItemType` of the 14.2.9 `ItemType` enum present in the extracted
`data/world/items.json` (70 prefabs). Statuses are static and test evidence, not client
acceptance: every client-visible behaviour still needs a graphical client pass, marked
`CLIENT_QA_REQUIRED` in the last column.

## Legend

| Status | Meaning |
|---|---|
| IMPLEMENTED | Spawn, pickup, serialization, use, owner data, transfer, drop, death, role change, reconnect, late join, restart, effect cleanup and wire sync are ported where the prefab uses them. |
| PARTIAL | A named mechanic is missing or approximated (see the note). |
| MISSING | No server-side implementation. |

## Item types

| Id | Prefab | Item | Status | Evidence | Notes | Client QA |
|---|---|---|---|---|---|---|
| 0 | `KeycardJanitor` | Janitor keycard | IMPLEMENTED | keycards.rs, tests/keycard_nametag.rs, tests/keycard_commands.rs | Nametag prefix fallback `Jan.`; three write paths. | CLIENT_QA_REQUIRED |
| 1 | `KeycardScientist` | Scientist keycard | IMPLEMENTED | keycards.rs, tests/keycard_nametag.rs | Role prefix `Dr.`. | CLIENT_QA_REQUIRED |
| 2 | `KeycardResearchSupervisor` | Research Supervisor keycard | IMPLEMENTED | keycards.rs | Prefix `R.S.`. | CLIENT_QA_REQUIRED |
| 3 | `KeycardZoneManager` | Zone Manager keycard | IMPLEMENTED | keycards.rs | No `NametagDetail` in the prefab. | CLIENT_QA_REQUIRED |
| 4 | `KeycardGuard` | Facility Guard keycard | IMPLEMENTED | keycards.rs | Prefix `Ofc.`. | CLIENT_QA_REQUIRED |
| 5 | `KeycardPrivate` | MTF Private keycard | IMPLEMENTED | keycards.rs | Prefix `Pvt.`. | CLIENT_QA_REQUIRED |
| 6 | `KeycardContainmentEngineer` | Containment Engineer keycard | IMPLEMENTED | keycards.rs | Prefix `Eng.`. | CLIENT_QA_REQUIRED |
| 7 | `KeycardOperative` | MTF Operative keycard | IMPLEMENTED | keycards.rs | Role prefixes override Specialist (`Spec.`) and Sergeant (`Sgt.`). | CLIENT_QA_REQUIRED |
| 8 | `KeycardCaptain` | MTF Captain keycard | IMPLEMENTED | keycards.rs | Prefix `Cpt.`. | CLIENT_QA_REQUIRED |
| 9 | `KeycardFacilityManager` | Facility Manager keycard | IMPLEMENTED | keycards.rs | No `NametagDetail` in the prefab. | CLIENT_QA_REQUIRED |
| 10 | `KeycardChaos` | Chaos Insurgency keycard | IMPLEMENTED | keycards.rs | No `NametagDetail` in the prefab. | CLIENT_QA_REQUIRED |
| 11 | `KeycardO5` | O5 keycard | IMPLEMENTED | keycards.rs | No `NametagDetail` in the prefab. | CLIENT_QA_REQUIRED |
| 12 | `Radio` | Radio | IMPLEMENTED | inventory.rs radios, tests/voice.rs | Battery, range, relay, late join. | CLIENT_QA_REQUIRED |
| 13 | `GunCom15` | COM-15 | IMPLEMENTED | firearms/, tests/firearms.rs, tests/flashlight.rs | No reflex sight. | CLIENT_QA_REQUIRED |
| 14 | `Medkit` | Medkit | IMPLEMENTED | tests/medicines.rs |  | CLIENT_QA_REQUIRED |
| 15 | `Flashlight` | Flashlight | IMPLEMENTED | inventory.rs lights | Held toggle + late-join snapshot. | CLIENT_QA_REQUIRED |
| 16 | `MicroHID` | Micro HID | PARTIAL | microhid.rs, tests/microhid.rs | Movement/stamina modifiers ported; charge and fire modes pending. | CLIENT_QA_REQUIRED |
| 17 | `Scp500` | SCP-500 | IMPLEMENTED | tests/medicines.rs |  | CLIENT_QA_REQUIRED |
| 18 | `Scp207` | SCP-207 | IMPLEMENTED | tests/cola.rs, scp1853.rs |  | CLIENT_QA_REQUIRED |
| 19 | `Ammo12ga` | 12 gauge ammo | IMPLEMENTED | tests/ammo_armor.rs, tests/reserve_ammo.rs |  | CLIENT_QA_REQUIRED |
| 20 | `GunE11SR` | E-11-SR | IMPLEMENTED | tests/firearms.rs |  | CLIENT_QA_REQUIRED |
| 21 | `GunCrossvec` | Crossvec | IMPLEMENTED | tests/firearms.rs |  | CLIENT_QA_REQUIRED |
| 22 | `Ammo556x45mm` | 5.56 ammo | IMPLEMENTED | tests/ammo_armor.rs |  | CLIENT_QA_REQUIRED |
| 23 | `GunFSP9` | FSP-9 | IMPLEMENTED | tests/firearms.rs |  | CLIENT_QA_REQUIRED |
| 24 | `GunLogicer` | Logicer | IMPLEMENTED | tests/firearms.rs |  | CLIENT_QA_REQUIRED |
| 25 | `GrenadeHE` | HE grenade | IMPLEMENTED | tests/grenades.rs, grenade_chain.rs |  | CLIENT_QA_REQUIRED |
| 26 | `GrenadeFlash` | Flashbang | IMPLEMENTED | tests/grenades.rs |  | CLIENT_QA_REQUIRED |
| 27 | `Ammo44cal` | .44 ammo | IMPLEMENTED | tests/ammo_armor.rs |  | CLIENT_QA_REQUIRED |
| 28 | `Ammo762x39mm` | 7.62 ammo | IMPLEMENTED | tests/ammo_armor.rs |  | CLIENT_QA_REQUIRED |
| 29 | `Ammo9x19mm` | 9 mm ammo | IMPLEMENTED | tests/ammo_armor.rs, tests/reserve_ammo.rs |  | CLIENT_QA_REQUIRED |
| 30 | `GunCOM18` | COM-18 | IMPLEMENTED | tests/firearms.rs, tests/reflex_sight.rs |  | CLIENT_QA_REQUIRED |
| 31 | `Scp018` | SCP-018 | IMPLEMENTED | tests/scp_throwables.rs, special_items.rs |  | CLIENT_QA_REQUIRED |
| 32 | `Scp268` | SCP-268 | IMPLEMENTED | tests/scp268.rs |  | CLIENT_QA_REQUIRED |
| 33 | `Adrenaline` | Adrenaline | IMPLEMENTED | tests/medicines.rs |  | CLIENT_QA_REQUIRED |
| 34 | `Painkillers` | Painkillers | IMPLEMENTED | tests/medicines.rs |  | CLIENT_QA_REQUIRED |
| 35 | `Coin` | Coin | IMPLEMENTED | inventory.rs, tests/inventory.rs | Server flip; client animation pending QA. | CLIENT_QA_REQUIRED |
| 36 | `ArmorLight` | Light armor | IMPLEMENTED | tests/ammo_armor.rs |  | CLIENT_QA_REQUIRED |
| 37 | `ArmorCombat` | Combat armor | IMPLEMENTED | tests/ammo_armor.rs |  | CLIENT_QA_REQUIRED |
| 38 | `ArmorHeavy` | Heavy armor | IMPLEMENTED | tests/ammo_armor.rs |  | CLIENT_QA_REQUIRED |
| 39 | `GunRevolver` | Revolver | IMPLEMENTED | tests/revolver_shotgun.rs | Cylinder ammo module; withheld rounds are refunded on holster. | CLIENT_QA_REQUIRED |
| 40 | `GunAK` | AK | IMPLEMENTED | tests/firearms.rs |  | CLIENT_QA_REQUIRED |
| 41 | `GunShotgun` | Shotgun | IMPLEMENTED | tests/revolver_shotgun.rs |  | CLIENT_QA_REQUIRED |
| 42 | `Scp330` | SCP-330 | PARTIAL | special_items.rs, tests/special_items.rs | Ordinary outcomes ported; Halloween candies and their effects are not. | CLIENT_QA_REQUIRED |
| 43 | `Scp2176` | SCP-2176 | IMPLEMENTED | tests/scp_throwables.rs |  | CLIENT_QA_REQUIRED |
| 44 | `Scp244a` | SCP-244-A | PARTIAL | scp244/, tests/special_items.rs | Door animation thresholds pending. | CLIENT_QA_REQUIRED |
| 45 | `Scp244b` | SCP-244-B | PARTIAL | scp244/, tests/special_items.rs | Door animation thresholds pending. | CLIENT_QA_REQUIRED |
| 46 | `Scp1853` | SCP-1853 | IMPLEMENTED | tests/scp1853.rs |  | CLIENT_QA_REQUIRED |
| 47 | `ParticleDisruptor` | Particle Disruptor | IMPLEMENTED | firearms/disruptor.rs, tests/disruptor.rs |  | CLIENT_QA_REQUIRED |
| 48 | `GunCom45` | COM-45 | IMPLEMENTED | tests/firearms.rs |  | CLIENT_QA_REQUIRED |
| 49 | `Scp1576` | SCP-1576 | IMPLEMENTED | tests/scp1576.rs, scp1576_drop.rs |  | CLIENT_QA_REQUIRED |
| 50 | `Jailbird` | Jailbird | IMPLEMENTED | jailbird.rs, tests/jailbird.rs |  | CLIENT_QA_REQUIRED |
| 51 | `AntiScp207` | Anti-SCP-207 | IMPLEMENTED | tests/cola.rs, tests/scp1853.rs |  | CLIENT_QA_REQUIRED |
| 52 | `GunFRMG0` | FR-MG-0 | IMPLEMENTED | tests/firearms.rs |  | CLIENT_QA_REQUIRED |
| 53 | `GunA7` | A7 | IMPLEMENTED | tests/firearms.rs |  | CLIENT_QA_REQUIRED |
| 54 | `Lantern` | Lantern | IMPLEMENTED | inventory.rs lights |  | CLIENT_QA_REQUIRED |
| 55 | `Scp1344` | SCP-1344 | IMPLEMENTED | tests/client_messages.rs, tests/inventory.rs |  | CLIENT_QA_REQUIRED |
| 56 | `Snowball` | Snowball | PARTIAL | tests/flyby.rs | Collision mask fallback, no fragments/Rpc hooks, `_cookedSettings` missing. | CLIENT_QA_REQUIRED |
| 57 | `Coal` | Coal | PARTIAL | tests/flyby.rs | Same seasonal projectile leftovers. | CLIENT_QA_REQUIRED |
| 58 | `Scp2536_2` | SCP-2536 special coal | PARTIAL | scp2536.rs, tests/flyby.rs | Same seasonal projectile leftovers. | CLIENT_QA_REQUIRED |
| 59 | `TapePlayer` | Tape player | IMPLEMENTED | tests/scp1507.rs |  | CLIENT_QA_REQUIRED |
| 60 | `DebugRagdollMover` | Debug ragdoll mover | MISSING | - | Debug-only prefab; never spawned by the stock server. | - |
| 61 | `SurfaceAccessPass` | Surface Access Pass | IMPLEMENTED | keycards.rs | Keycard without a nametag detail. | CLIENT_QA_REQUIRED |
| 62 | `GunSCP127` | SCP-127 | IMPLEMENTED | scp127.rs, tests/scp127.rs |  | CLIENT_QA_REQUIRED |
| 63 | `KeycardCustomTaskForce` | Custom Task Force keycard | IMPLEMENTED | keycards.rs, tests/keycard_nametag.rs | `_customNametag` writes the holder. | CLIENT_QA_REQUIRED |
| 64 | `KeycardCustomSite02` | Custom Site-02 keycard | IMPLEMENTED | keycards.rs |  | CLIENT_QA_REQUIRED |
| 65 | `KeycardCustomManagement` | Custom Management keycard | IMPLEMENTED | keycards.rs |  | CLIENT_QA_REQUIRED |
| 66 | `KeycardCustomMetalCase` | Custom Metal Case keycard | IMPLEMENTED | keycards.rs |  | CLIENT_QA_REQUIRED |
| 67 | `MarshmallowItem` | Marshmallow Man item | MISSING | - | `MarshmallowItem`, `MarshmallowMan`, `MarshmallowEffect` and the candy effects are not ported. | CLIENT_QA_REQUIRED |
| 68 | `Scp1509` | SCP-1509 | IMPLEMENTED | scp1509.rs, session/scp1509.rs, tests/scp1509.rs |  | CLIENT_QA_REQUIRED |
| 69 | `Scp021J` | SCP-021-J | PARTIAL | session/scp021_j.rs, scp2536.rs | Clears artificial health; `MarshmallowEffect`, `SugarCrave` and the evil process are not ported. | CLIENT_QA_REQUIRED |

## Cross-cutting mechanics

| Mechanic | Status | Evidence |
|---|---|---|
| Spawn (`give`, loadout, map pickup, SCP-914, gifts) | IMPLEMENTED | `inventory.rs`, `tests/inventory.rs`, `tests/scp914/` |
| Pickup/search reservation, distance and role checks | IMPLEMENTED | `searches.rs`, `tests/searches.rs` |
| Item serialization (detail payloads, custom cards) | IMPLEMENTED | `keycards.rs`, `tests/keycard_nametag.rs` |
| Inventory capacity, transfers, partial ammo pickups | IMPLEMENTED | `tests/ammo_armor.rs`, `tests/inventory.rs` |
| Use timers, cancellation and consumption | IMPLEMENTED | `tests/medicines.rs`, `tests/special_items.rs` |
| Owner data (card owner/role, reticles, flashlight, radio, jailbird wear) | IMPLEMENTED | `inventory.rs`, `firearms/attachments.rs`, `jailbird.rs` |
| Transfer, drop and death | IMPLEMENTED | `tests/inventory.rs`, `tests/item_states.rs` |
| Role change and escape | IMPLEMENTED | `tests/escape.rs`, `session.rs` |
| Reconnect and late join | IMPLEMENTED | `send_firearm_sync`, `item_snapshots`, `keycard_nametag.rs` |
| Server restart / round restart | IMPLEMENTED | `tests/round_lifecycle.rs` |
| Effect cleanup | IMPLEMENTED | `effects.rs`, `tests/cola.rs` |
| Wire sync (Autosync RPCs, AttachmentCode, reserve ammo, spectator HUD) | IMPLEMENTED | `firearms/`, `tests/firearms.rs`, `tests/flashlight.rs`, `tests/reflex_sight.rs`, `tests/reserve_ammo.rs` |

## Open gaps

- Marshmallow Man item (67) and its candy effects; SCP-021-J's `MarshmallowEffect`/`SugarCrave` and the evil process.
- SCP-330 Halloween candies and the effects the stock server never enables.
- Micro-HID charge and fire modes.
- SCP-244 door animation thresholds.
- Seasonal projectile leftovers (collision mask, fragments, cook settings, Rpc hooks).
- Graphical client verification of every item above.

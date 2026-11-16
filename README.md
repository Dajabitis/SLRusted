# SLRusted

SCP: Secret Laboratory dedicated server reimplemented in Rust. Early stage: the tooling and the
first building blocks exist, the server is not playable yet. The roadmap lives in [PLAN.md](PLAN.md).

Target game version: **14.2.9** (Unity 6000.0.43f1).

## Legal

The game's code and assets are owned by Northwood Studios and are not covered by CC-BY-SA
(see the game's `license.txt` and `EULA.pdf`). This repository contains **only original code**.
Everything derived from the game (decompiled code, the network schema, extracted assets) is
generated locally from your own installation into `data/`, which is git-ignored and must never be
committed or redistributed. The server talks to the real Northwood Central Server and never
emulates it.

## Layout

| Path | What |
|---|---|
| `crates/` | Rust workspace (see PLAN.md §3.2). Implemented so far: `litenet` (LiteNetLib transport, interoperable with the game's), `sl-auth` (preauthentication, Central Server token key, player authentication, encrypted channel), `sl-crypto` (ECDSA, ECDH and AES-GCM as the game's BouncyCastle code), `mirror-proto` (Mirror serialization, batching, message ids), `sl-net` (Mirror server over the LiteNetLib host), `sl-world` (item templates), `sl-mapgen` (facility layout: rooms, their networked objects and room connectors, matching the official server), `sl-physics` (the collision world of rooms and connectors with `Physics`-style raycasts, linecasts, sphere casts and overlaps by layer mask; door panels follow door states) |
| `tools/schema-extract` | C#/Mono.Cecil: game DLLs → `data/schema/schema.json` (messages, ids, SyncVars, RPC hashes, enums) |
| `tools/asset-extract` | Python/UnityPy: game assets → `data/world/` (scene identities, network prefabs, rooms, `mapgen.json` with atlases and generator settings, `items.json` with item templates, `colliders.json` with the colliders of rooms and room connectors (meshes, primitives, the surface terrain, layers and the collision matrix; `extract.py ... colliders` redoes it with mapgen.json), `identities.json` with the NetworkBehaviours and serialized SyncVar values of every networked object; `extract.py ... identities` runs only that step) |
| `tools/oracle-plugin` | LabApi plugin for the **official** server: dumps generated maps and the item templates for differential tests |
| `tools/litenet-harness` | Runs pieces of the game's own code (LiteNetLib, cryptography, NetDataWriter, Mirror serialization) as references for `litenet`, `sl-crypto`, `sl-auth` and `mirror-proto` |
| `tools/random-vectors` | Generates `System.Random` reference vectors from the real .NET runtime |

## Generating local data

```sh
SL="D:/SteamLibrary/steamapps/common/SCP Secret Laboratory Dedicated Server"

# network schema
dotnet run -c Release --project tools/schema-extract -- "$SL/SCPSL_Data/Managed" data/schema/schema.json

# world data
python -m venv tools/asset-extract/.venv
tools/asset-extract/.venv/Scripts/python -m pip install UnityPy TypeTreeGeneratorAPI
tools/asset-extract/.venv/Scripts/python -I tools/asset-extract/extract.py "$SL/SCPSL_Data" data/world
```

## Running the server

On Windows, after building and generating the local data, double-click `start.cmd`.
It starts the release binary from the project directory. Connect through the game's
Direct Connect menu to `127.0.0.1:7777`. Type `quit` in the server console to stop it.
Settings are saved in `slrusted.toml`; flags such as `start.cmd --offline` are supported.

Needs `data/schema/schema.json` and `data/world/identities.json` (see above).

```sh
cargo run --release -p slrusted -- [--config slrusted.toml] [--bind IP] [--port N] [--data DIR] [--seed N] [--slots N] [--tickrate N] [--title TEXT] [--offline]
```

Settings live in `slrusted.toml` (created with every setting documented on the first start):
the listening address (`bind`: `0.0.0.0`, `127.0.0.1`, an interface's address, or `::` for
IPv6), port, slots, tickrate, online mode, data directory, seed, lobby countdown, player list
title, team queue, SCP overflow, late joining and authentication settings. Command line flags
override the file.

The server authenticates players with the Central Server's token key. The last verified key is
cached in `data/cache/` (checked against the master key again when loaded), so the server
starts without waiting for the network; a fresh key is fetched in the background at start and
every 6 minutes. The server is not registered on the server list: join with Direct Connect (`127.0.0.1:7777` locally).
`--offline` skips authentication (the client must be in offline mode too).

What works: preauthentication, the map seed (the client generates the facility), the Facility
scene objects, the networked objects of the rooms and the room connectors (doors, lights,
windows, workstations...), the host player, joining players and their authentication, and the
player list title (`--title`, red "SL: Rusted" by default), the lobby countdown and the round
start (`forcestart` in the console), round start roles for humans (Class-D, guards, scientists)
with their spawnpoints, role sync, player stats (health...), and movement relay between players
(client positions are trusted; the server-side motor is not ported). Console commands:
`forcestart` (`fs`), `forceclass <player> <role>` (player: connection or player id from
`players`; role: name or number), `give <player> <item> [amount]` (item: `ItemType` name or
number; ammo takes an amount, 30 by default), `tp <player> <to player>`, `players`, `quit`. Starting loadouts (scientists, guards), selecting items,
and doors opened by their buttons or panels with the keycard in hand (doors that need more deny
with a beep), SCPs at round start (SCP-173, 106, 049, 096 and 939: selection by tickets and
preferences, spawnpoints, health and hume shield). SCP-173's abilities: observers freeze it
(view angle per the client's aspect ratio), the blink and its teleport, the neck snap and the
teleport kill, breakneck speeds; a kill turns the victim into a spectator with the death screen and
leaves a ragdoll. Walls and closed doors hide SCP-173 and the teleport finds its landing like the
game (the collision world, built in the background at start); player hitboxes are capsules and
the tantrum is missing. Damage: health and hume shield per player synced as stats, hitbox
multipliers, body armor and SCP armor, friendly fire (`[gameplay]` in the config), death
screens and ragdolls. Firearms with an automatic action (COM-15/18/45, FSP-9, Crossvec, E-11-SR,
AK, Logicer, FR-MG-0, A7): attachments (the player's preferred setup, their parameters), the
magazine and chamber, the first draw cocking, the fire rate queue, reloading and unloading timed
by the weapon's animation events, server hitscan from the backtracked camera with bullet spread,
walls and damage falloff, hitmarkers and damage indicators, and the impact effects of each hit
(`ImpactEffectsModule`): tracers, bullet holes on walls and doors, glass cracks on both sides of
windows, and blood with the hit reaction on players (on the first hitbox of the hit type, as
player hitboxes are capsules).
Elevators: a chamber per group, called from the floors and inside, closing and opening their
floor doors while travelling, with positions inside the chamber relative to it. SCP-173's gate
unlocks (and opens) 25 s into the round.
LCZ airlocks initialize with one leaf open and switch both leaves when either door is used.
Floor pickups are network-spawned from the item distributor with their type, serial and pose.
Humans can search and collect ordinary floor items (keycards, medical items, radios, grenades,
items without a category) and supported automatic firearms: the server validates distance and inventory capacity, reserves
the pickup for one player, waits for the search timer, preserves its serial, and removes it
for all observers. Abort, walking away, role changes and disconnects release the reservation.
Searches use armor-adjusted category limits and server-time durations without latency
compensation. All five ammo types support partial collection and dropping: any remaining rounds
stay in the original pickup. Armor collection replaces the old vest, synchronizes its wearable
appearance and drops inventory/ammo exceeding the new capacity instead of deleting the excess.
Medkits heal 65 HP; painkillers and SCP-500 use the extracted regeneration curves (SCP-500 also
heals 100 HP immediately). Consumable activation, cancellation and removal are timed by the server;
healing is capped at the role's maximum health. Medical status-effect cures are not implemented.
Supported firearms keep one state by serial on the ground and in inventories: attachment code,
magazine, chambered rounds and action flags. Pickup does not refill or recreate the weapon;
late joiners receive the same state for ground and owned firearms. Map firearms start with a
full magazine and default attachments. Ordinary items and supported firearms can be dropped
and collected by another player. Drops currently spawn stationary near the player; throw
velocity and rigidbody simulation are not ported.
Custom keycards now keep their permissions and graphic details by serial across pickup/drop
and late joining. Use `givecard <player> <ItemType> <settings.json>` in the server console;
for example `givecard 1 KeycardCustomTaskForce examples/custom-card.json`. RGBA colors are
byte arrays. Rank and wear indices are validated against the selected prefab's variants;
only details present on that card model are used.
Radio enable/range commands and idle battery drain are synchronized and survive ownership
changes; ground radio visuals follow its enable/range state. Voice transmission and its extra
battery drain remain unimplemented. Flashlight/lantern toggles are authorized against the
held serial, broadcast and included in late-join snapshots. Coin flips use a server-selected
result and a 0.6 s cooldown.
The Alpha Warhead: the countdown of the controller's extracted scenarios (the
`warhead_tminus_start_duration` one is the start scenario), the activation panels
(the keycard reader unlocks the button, the button starts, with the denial cooldown and
beep), the nukesite lever and cancel panel, the blast doors shutting 2 s before detonation,
the automatic start (`[warhead]` in the config: `auto_start_minutes`, `auto_lock`), the
door triggers on the countdown (open and lock, or checkpoints locked with Isolation), the
detonation (everyone not on the surface and not inside an elevator chamber dies, elevator
doors lock), the cooldown after a cancellation and the CASSIE subtitles. The scenario
announcer, the sound and the shake run client-side from the synced `Info`. The deadman
switch scenario is not triggered (it needs the respawn waves). Console commands:
`warhead start`, `warhead cancel`, `warhead enable|disable` (the site's lever),
`warhead lock|unlock` (remote admin), `warhead status`.
LCZ decontamination: the controller's extracted phases run from the synced `RoundStartTime`
(the announcement sound is client-side), the server sends the subtitles (the players inside
the LCZ, everyone for the final one; the spectators of LCZ players are not supported), opens
the checkpoints 11.25 min in, and when the final phase hits: the LCZ doors close and lock,
the LCZ elevators lock and return to level 1, and every living player inside takes
`MaxHealth / 10 + 5 * ticks` damage every second (the effect's fog is not synced). A warhead
detonation disables the decontamination (the override SyncVar, doors reset). The config has
`[decontamination] disable`, and the console has `decon force|enable|disable|status`.
Tesla gates: every gate map object registers with the extracted parameters (trigger 5.1 m,
idle 6.55 m, windup 0.75 s, cooldown 1 s). The gates idle when a living player is near
(`RpcDoIdle`/`RpcDoneIdling`) and fire when one enters the trigger range (`RpcPlayAnimation`,
the windup and cooldown then run out server-side). A shocked client reports back with
`TeslaHitMsg`; the server validates the gate's net id, the component index and the distance
(`sizeOfTrigger * 2.2`), then deals `Random.Range(200, 300)` through the
`UniversalDamageHandler` (`DeathTranslations.Tesla`). SCP-079's `InactiveTime` freeze and the
CASSIE termination announcement (only played for SCP victims, whose terminations are not
ported) are not implemented.
Regenerate item metadata with `extract.py <SCPSL_Data> data/world items` for radio drain rates,
custom-card variant counts, armor limits and medical regeneration curves. The local Windows
setup has already been regenerated.
Regenerate `identities.json` with `extract.py ... identities` after updating to get airlock links.
Structures and lockers: the structure distributor's lockers, SCP pedestals, wall medkits, rifle
racks, the experimental weapon locker, generators and workstations are network-spawned at their
spawnpoints, and the lockers built into rooms are registered. Lockers are filled by their loot
tables. Chambers open and close with `CmdServerInteract` (distance checked, the door animation
time as cooldown), need every permission they require from the held keycard (SCP pedestals:
checkpoints and containment level 2; gun lockers: armory levels), and deny with the locker's
beep RPC. Their items stay locked until the chamber is first opened, and chambers that spawn on
first opening spawn their items then. The Micro-HID pedestal never opens; its Micro-HID unlocks
when the room's keycard door opens. Structures and items waiting for a named door spawn when
that door first opens.
Not yet: airlock alarm lockdown, collection of other firearms,
specialized SCP items, pickup physics, collision of spawned structures, the Halloween lantern in
lockers, spawns for SCP-079 cameras and pocket dimension escapes, generator and workstation
behaviour, the other SCPs' abilities, SCP-079, the revolver, shotgun, SCP-127 and other items
(throwable use...), other interactables.
See [item implementation status](docs/items.md) for the working and unfinished item mechanics.

`forceclass` also supports all NTF and Chaos human roles (names or numeric IDs):
`NtfSpecialist` (4), `NtfSergeant` (11), `NtfCaptain` (12), `NtfPrivate` (13),
`ChaosConscript` (8), `ChaosRifleman` (18), `ChaosMarauder` (19), `ChaosRepressor` (20).
For example, use `players`, then `forceclass 1 NtfPrivate` for connection 1.
These console changes use the role's standard spawnpoints and starting inventory;
automatic reinforcement waves are not implemented yet.

## Oracle plugin

```sh
dotnet build -c Release tools/oracle-plugin -p:SlManaged="$SL/SCPSL_Data/Managed"
# copy tools/oracle-plugin/bin/Release/net48/SLOracle.dll to
#   %AppData%/SCP Secret Laboratory/LabAPI/plugins/global/
# optional: SLORACLE_OUT=<dir>, SLORACLE_COLLECT=<N> (restart rounds until N maps are dumped),
#           SLORACLE_QUIT=1 (shut the server and LocalAdmin down when done)
```

## Tests

```sh
cargo test --workspace
```

Tests that need locally generated data are skipped when it is absent:
- `mirror-proto` cross-checks every message id and RPC hash against `data/schema/schema.json`;
- `sl-mapgen` regenerates every map in `data/oracle/` and compares rooms, networked objects inside
  rooms and room connectors with what the official server produced;
- `sl-mapgen` checks structure placement (lockers, pedestals, generators, workstations) by rules
  and by per-map averages against the official server, since the game places them with an
  unseeded random generator.
- `sl-mapgen` checks item placement (floor spawnpoints with scenarios, locker and pedestal
  contents) the same way against `data/oracle-items/` (maps dumped with pickup capture).
- `sl-mapgen` compares hazards (sinkholes) exactly with `data/oracle-hazards/`, dumped with
  `sinkhole_spawn_chance: 100` so that every hazard spawnpoint spawns.

- `sl-world` compares the available item templates (type, class, category, tier, pickup prefab,
  weight) with the official server's `InventoryItemLoader`.

- `litenet` runs against the game's LiteNetLib in both directions (needs
  `dotnet build -c Release tools/litenet-harness`), plus loopback tests over a simulated lossy network.

- `sl-auth` checks every preauthentication decision, and verifies signatures and request
  encoding against the game's own code (`tests/fixtures/game_auth_vectors.json` holds a throwaway
  test key generated with the game's `Cryptography.ECDSA`).

- `sl-crypto` checks ECDH key agreement and AES-GCM against the game's own code in both
  directions; `sl-auth` checks player authentication with a stand-in Central Server key.
  `cargo test -p sl-auth --test auth -- --ignored` downloads the real token key from the Central
  Server and verifies it with the master key extracted from the game.

- `sl-game` generates the facility for the oracle's seed and compares every networked object of
  the rooms and connectors (asset id, position, initial component state) with the official server.
- `sl-game` runs two players through a round start (roles, stats) and relays one's movement to
  the other; room objects' spawn transforms (StaticBaker extraction) match the oracle.
- `sl-game` opens, closes and gets denied by doors of a generated facility (distance to the
  interactable collider, animation cooldown, permissions, denial RPCs).
- `sl-game` gives a guard its loadout on round start and opens a keycard door with it.
- `sl-game` has a guard shoot a Class-D dead with the FSP-9 of its loadout and reload it.
- `sl-game` spawns the structures and locker contents of a generated facility, opens an SCP
  pedestal only with a keycard holding its permissions (unlocking its item), opens a wall medkit
  empty-handed and spawns what waits for named doors when they open.
- `sl-game` sends an elevator of a generated facility to the next floor and back to ready.
- `sl-game` builds the collision world of a generated facility: floors under the spawnpoints,
  walls around them, door panels, and SCP-173 finding teleport destinations.
- `slrusted` starts the server binary offline and joins it with a LiteNetLib client (preauth
  challenge, scene and seed, Ready/AddPlayer, spawns), then starts the round from the console
  and checks the player's role and its waypoint-relative position.
- `sl-game` runs authentication through Mirror with a stand-in Central Server key (request,
  response, encrypted greeting, rejection, timeout); `sl-auth` checks the `AuthenticationResponse`
  encoding against the game's serializer.
- `sl-game` builds the host and joining players and compares them byte for byte with the official
  server's (`data/oracle-spawns/spawns.json`), then runs a join flow through the Mirror server.
- `sl-proto` builds every networked object template (schema + `identities.json`) and compares the
  initial serialization of each component with the official server (`data/oracle-spawns/spawns.json`,
  dumped by the oracle plugin on the first map generation).
- `mirror-proto` compares its encodings (var ints, strings, arrays, nullables, vectors, batches,
  Mirror's own messages, SyncVar and `SyncList` state, component safety bytes) byte for byte with the game's Mirror.dll (`tests/fixtures/mirror_vectors.json`).

Print the layout for a seed: `cargo run -p sl-mapgen --example layout -- <seed>`.

## Local Rust patch proposals

With LM Studio and Python installed, use `tools/local-rust.py` for focused Rust edits. Start the
local API and load the model once per session:

```powershell
lms server start --bind 127.0.0.1 --port 1234
lms load temper-2-axon --context-length 8192 --yes
$task = "Return the complete updated tests module, keeping its existing tests. Add a test called locked_lobby_does_not_start: create let mut r = Round::new(1, 20); then set r.lobby_lock = true; then for tick in 0..=4 { r.update(tick as f64, 2); }. Assert assert_eq!(r.timer(), -2); and assert!(!r.started());."
python -I tools/local-rust.py crates/sl-game/src/round.rs:117-143 $task --context crates/sl-game/src/round.rs:64-114
```

The script sends `AGENTS.md`, the task and the selected Rust ranges to the loopback API. Use
`--context` again for more read-only source or `--model` to select another model. If the API
requires authentication, set `LM_STUDIO_API_TOKEN` in the local shell.

Proposals are saved under `target/local-rust/` and checked with `git apply --check`. Review the
printed patch before applying it. After applying, run `cargo fmt --all` and the relevant tests.
For protocol or gameplay changes, include verified rules in the task and check the result
against the game schema and assets. Git checks that a patch applies; tests establish behavior.

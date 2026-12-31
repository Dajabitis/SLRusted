# SLRusted — актуальное состояние
## SLForge SDK v10 · Greenfield cutover checkpoint

Source checkpoint `c063a25add7a73a2658b28452aa7e6ba83fe42e1` on
`integration/slforge-1.0-complete`, before removal of the old runtime. Greenfield
is the sole target architecture. The frozen Rust Wire, FFI exports, specification,
generator and managed generated tables are byte-identical to `4803b322`.

- The SDK exposes typed subscriptions through eight domains. The flat API,
  duplicate damage subscription and public item-use/reload wrappers were removed.
  SDK consumers, host and route fixtures use the same scoped typed channels. The
  per-route dispatch and interest forwarders on `Plugin` were removed. Priorities,
  stable tie order, exception isolation and staged decisions remain in the common
  channel implementation.
- Event retirement now drains an in-flight handler even after it has disposed its
  own token. Diagnostics raised during removal cannot bypass the drain. The
  regression covers a self-disposing callback finishing on a different thread
  while another thread clears the generation. The original `Thread.Yield` wait
  remains after the lease-tracking fix.
- Greenfield Packages consumes the neutral `PackageModel` sources. Ordinary
  sidecars may share explicitly declared, bounded and pinned contract assemblies.
  The contract accepts one exact CLR identity and byte image for the host component
  lifetime. The shared-service fixture covers separate collectible plugin ALCs,
  declared dependency order, retirement and refusal of changed bytes.
- Managed Greenfield operator lifecycle now implements owner admission, same-origin
  reload, unload and result classification. The native entry points are isolated
  in the [unapplied operator diff](docs/proposals/greenfield-operator-lifecycle.patch),
  which passes `git apply --check`.

### Evidence on the source checkpoint

| Check | Windows x64 | Linux x64 |
| --- | --- | --- |
| .NET SDK 8.0.419, Release net8.0 builds for Greenfield/SDK/Loader/Packages and sample plugins | Passed | Passed in Jammy WSL |
| SDK managed assertions | 1018 passed | 1018 passed |
| Loader default contracts | 18 groups passed | 18 groups passed |
| Managed Greenfield selectors, including typed delivery, staged role decisions, owner lifecycle, startup, shared sidecar contracts and managed reload/unload | Passed | Passed |
| Native `slforge::greenfield::` tests | 44 passed, 155 filtered | 44 passed, 155 filtered |
| Installed Rust-to-CLR ADS fixture | 1 passed, 198 filtered | 1 passed, 198 filtered |

The installed fixture uses the private PB1 dataset from the stock operator
control and produces two attributed ADS callbacks, an acknowledged shutdown and
one subsequent native-only edge. It does not exercise installed operator
reload/unload or all 82 routes. The first Ubuntu installed run failed because
ICU was absent. The passing run supplied ICU 70 from the existing Jammy runtime
through the test process's library path. No new distro or system package was
installed. Logs are under `D:/SLRusted-Coordination/SDK-v10-c063a25a-linux`,
`SDK-v10-c063a25a-linux-native`, `SDK-v10-c063a25a-windows-native` and
`SDK-v10-final-5356a7312aeb410cbee7b725b5a9bf51`.

All 13 repository example projects compiled on Windows after generating the
required Counter SDK for `Weather.Module` and `UnifiedPlugin`. The native
integration of those two examples was not executed. The 52 Python source and
generated-contract checks passed. The full strict release and performance
matrices were not run.

The [SDK v10 kit](docs/SLFORGE-SDK-V10.md) lives at
`C:/Users/Finor/Downloads/SLForge-SDK-v10`. It ships the compiled SDK,
Greenfield managed host, loader, packages, manifest tool and two example projects
and binaries. Both examples rebuilt from the exported kit. The 15 binaries,
targets and manifests are pinned in `version.json`. SDK DLL SHA-256
`efdeac0716bacda597075ae31b9f8713d57ab66de001e207cbfda8e122a32288`.

### Remaining cutover boundary

Greenfield still needs the operator FFI connection, negotiated native services
and live gameplay/resource capabilities before removing the old runtime. The
[cutover document](docs/SLFORGE-GREENFIELD-CUTOVER.md) lists the minimum boundary
changes, including generation-qualified v8 inventory operations. Inventory pre-
actions would add routes beyond the agreed 82. The former runtime remains in the
repository at this pre-removal checkpoint. It is absent from the SDK kit.

## SLForge 1.0 · SDK v9 and managed integration · 22 December 2026

Source candidate `f397c3bdb6f037def20699525200143d927c5ba4` on
`integration/slforge-1.0-complete` integrates the managed package-origin
recapture from the Sem lifecycle branch, owner-bound startup custody, a scoped
CLR-only service registry, the Host.Game domain layout and SDK v9 source.
The 82 game routes (83 specification entries including `TrySealEmptyRoster`)
remain on the frozen event/table contract. The current source diff changes
neither native Rust Wire/FFI nor `Wire.g.cs`, `GameTables.g.cs`, generator input
or generator output. Named remains normal; the proposed operator lifecycle
diff is [documented separately](docs/SLFORGE-GREENFIELD-CUTOVER.md) and passed
`git apply --check` without application.

SDK v9 selectively integrates the v8 inventory/loadout snapshots and stock
category helpers, single-read role filtering, firearm snapshot access, chamber
and magazine totals, and the common four-event `ICancellableEvent` contract.
The SDK payloads/subscriptions, inventory/firearms/pickups and world areas are
organized by domain. The [developer guide](docs/SLFORGE-SDK-V9.md) records the
public API and capability boundary. Features V1 insertion generations, inventory
pre-actions and reserve-ammo writes from the separate v8 lineage require native
contract changes and are still open. Greenfield's managed services are owner,
dependency and generation scoped; shared contract package admission and
programmable native services remain open. The installed Rust operator path is
still blocked by the Wire/FFI freeze.

Windows x64, .NET SDK 8.0.419, Release net8.0: SDK, Named InProcess, Greenfield
Game/Loader/Packages, ManifestTool, SDK/Host.Game/Host.Loader contract projects,
FixturePlugin and the AimCounter and InventoryLoadout examples compiled with
zero warnings and errors. The earlier ManifestTool attempt with MSBuild from
.NET SDK 10 failed on the .NET 8 runtime references; `slforge/global.json` now
selects an installed .NET 8 SDK. Managed SDK harness: **1015 assertions passed**
(simulated native table). Loader default: **18 PASS groups**; configured reload
provenance with pinned sidecar/embedded and same-ID negative controls passed on
the rebuilt Windows Loader/Packages and current SDK. Its first Windows attempt
failed on an unnormalized test root; the corrected run used
`D:/SLRusted-Coordination/SLForge-1.0-Provenance-Windows-3a78dde811ed443a8bc845fb2605744a`.
Managed GameContracts default, managed services, UTF-8 ingress, feature-read
prefixes, scoped native list/read, healed interest, commands, role decision,
pickup and installed managed startup selectors passed. The former pickup check
expected the removed legacy host diagnostic; the updated regression checks the
actual typed subscriber diagnostic, ordered neighboring delivery and per-owner
costs. The startup fixture also exercised scoped origin access before delivery,
reentrant lifecycle refusal, two collectible plugin contexts and four ADS calls.
The 52 Python generated-contract/source checks passed. NamedAdmission rebuilt
with zero warnings and errors; **15 cost-duration vectors** passed, and the
admission fixture rejected the old manifest and old SDK reference before
activation and successfully activated the current SDK plugin.

Native Windows x64: `cargo check --locked --workspace --features
slrusted/greenfield-game-interop --jobs 2` completed on the candidate with the
configured shared target and cooperative build mutex (2m52s, seven warnings
from existing SLForge Rust source). `cargo fmt --all -- --check` failed with
pre-existing Rust formatting differences; the generated and unrelated gameplay
sources were left frozen. Compile checking is not a native release build or an
end-to-end route acceptance run.
Selected native test run on the same source, `cargo test --locked -p slrusted
--features greenfield-game-interop --bin slrusted --jobs 2
slforge::greenfield::`, passed **44**, failed 0, ignored 0, with 155 tests
filtered out. These are native Greenfield component tests covering offer
prefixes, projections, ownership and related internal contracts.
The Windows x64 development-profile server also linked via `cargo build
--locked -p slrusted --features greenfield-game-interop --jobs 2` (seven
warnings). The private, unexecuted copy is
`D:/SLRusted-Coordination/SLForge-1.0-f397c3bd-Windows-dev/slrusted.exe`, SHA-256
`97b279ce3640c537b60d9cfde398c2db28df52c1512c778ee1b7ffe206435b65`,
48,181,760 bytes. This is a development build, with no server/client QA or
release-profile performance evidence.

SDK export `C:/Users/Finor/Downloads/SLForge-SDK-v9` contains the committed
managed source, developer documents, compiled SDK and managed hosts, manifest
tool, two built examples and a version/hash manifest. SDK DLL SHA-256
`0133f61f9735cc7018f8ea99d72269657f82b1805aba62b634297f435c3116eb`.
The original v8 directory was read only. The evidence above covers managed
and selected native component contracts. Full native Windows/Linux release acceptance,
client QA, benchmarks and actual installed per-plugin Greenfield operator
execution remain pending.

Export verification rebuilt `InventoryLoadoutPlugin` against the exported SDK
source and `AimCounterPlugin` using the exported SDK DLL and manifest tool
from the Downloads directory, .NET SDK 8.0.419, with zero warnings and errors.
Build output was isolated under
`D:/SLRusted-Coordination/SLForge-SDK-v9-export-verify-dc37f02c8e304bfa9f85587f56dd5408`.
All 19 exported binary/tool/example artifact SHA-256 values matched the
version manifest.

## SLForge 1.0 · integration checkpoint · 22 December 2026

The isolated branch `integration/slforge-1.0-complete` at
`D:/SLRusted-1.0-SLForge-Integration` retains the full-82 source at
`9ec8233a05702b31c5bb3352ac3ad406776438d5` and its Host.Game refactor
`137b1cd007e997cb7a44b8968262daf933fd617d`. It also integrates the separate
Named duration regression and overflow fix (`13d35703`, `fd0fe2d7`).

Managed compilation on Windows x64, .NET 8 target: the Greenfield
`Host.GameContracts` project and SDK/Loader/Packages/Game dependencies built
in Release with zero warnings and errors on `137b1cd0`. The NamedAdmission
project and SDK/InProcess dependencies built with zero warnings and errors
on `fd0fe2d7`; `--cost-duration` passed all 15 vectors. Native builds,
full Windows/Linux acceptance, benchmark and original-client QA remain open.
The current candidate is a source integration checkpoint, not a release.

The freeze is preserved: Wire and Wire.g.cs are unchanged from `9ec8233a`;
Named remains the normal host. The separately retained lifecycle branch
`4f5968aa13f245cd387e1fb2164788c0c3ba5098` changes the native and managed FFI
surface and both Wire files to connect per-plugin operator reload/unload.
The existing Greenfield managed Loader lifecycle alone does not provide this
installed operator path. Shared-contract and service-provider parity also
remain open. See the external coordination report
`D:/SLRusted-Coordination/Sem-SDK2-Cutover-Freeze-Dec22.md` for scoped historical
evidence. BatchA is deferred to comprehensive acceptance.

## Data from the 20 December 2026 Public Beta build (Unity 6000.4.11f1) · 22 December 2026

The PB1 depot manifests (14 and 12 December) can no longer be downloaded from Steam, so the
code was adapted to the installed 20 December build instead. A local run with `slrusted.toml`
loopback/offline starts, builds the collision world and accepts a client. Not original-client
accepted.

Fixed: Gate B landmark check no longer compares a fixed prefab path; `extract.py seasonal` now
writes `data/world/seasonal.json` (it wrote `data/world/world/seasonal.json`, which the server
never read); tests that pinned PB1 counts (lockers, pit killers) are lower bounds, and the
RoomName tests read enum values from the schema (15.0 inserted `SzGateA` before `SzGateB`).
Players now get a transport Disconnect when the server stops.

Workspace run on this data before the fixes: 2624 passed, 24 failed, 56 ignored. Still failing
or unported, none hidden:
- `shotgun_shell_reload_is_staged_and_cancellable`: after a cancelled reload the server drops
  the shells already loaded. Needs the 15.0 reload animator events compared.
- `door_panels_register_once_and_never_duplicate_as_static`: an HCZ BulkDoor leaf is grouped
  under two doors.
- `owner_held_frontier_known_successor_reuses_lease_after_fragment_at_full_budget` (litenet):
  fails identically on `ff4702a6` without data, so it predates this change.
- SCP-953 grapple: this build has no rigid-body victim any more (`Scp953GrapplePhysicsSimulator` is an
  animator that follows the attacker), so the solver and `grapple_rig.py` are gone. Late joiners get
  every grapple of the round in the current `NewConnectionSpawnMessage` layout, read from the
  installed DLL. Not yet seen in the original client.
- Class-D cell doors, elevator doors and glass invisible on the client (fixed): the server sent the
  world pose of nested room objects; 15.0 sends the local pose (see CHANGELOG). Verified against
  a spawn dump of the original dedicated server on seed 4242 (458 nested objects identical in
  position, rotation and scale; 16 airlock door states differ, which the original randomises).
  Not yet confirmed in the original client.

## Egg for game panels · 25 December 2026

Tried on this computer in the panel's own containers (`parkervcp/installers:debian` and
`parkervcp/yolks:dotnet_10`, 2 GB of memory), not yet in a panel. The installation took three minutes and
about 1 GB of memory. The `data` made from build 27538155 equals the one made by hand; only the PNG files
are packed differently, with the same pixels. The server started with the egg's command, a bot joined it
offline, all 10 LabAPI plugins ran, and a second installation kept the changed settings and files.

## Ranks and permissions by command · 27 December 2026

Unit tests cover the rules, who may change what, the log, backups, and two servers on one database. With a player logged
in by a token signed with a test key, a rank given, changed or deleted by `perm` reaches them at once, and neither `perm`
nor `setgroup` gets them past their own weight. On an offline server with a protocol bot and two test plugins, one for
SLForge and one for LabAPI, both see the same permissions, the SLForge one creates a rank and hears of every change, the
LabAPI one cannot change anything, a backup is made and loaded, and ranks outlast a round restart. The SDK test run still
stops after these at the mapping of event numbers, and the retirement count of event channels was left out of it. Badges,
the Remote Admin panel and kicking by weight have not been seen in the game yet.

## Ragdolls for LabAPI plugins · 27 December 2026

Checked on an offline server without clients: CorpsesFallPocketDimension loads, a dummy that dies in the Pocket
Dimension is reported as a ragdoll there, the next item that is due becomes that body in the facility and is gone
itself, and later items fall as usual. A copied sinkhole and a blood decal are sent without an error. What a client
shows of the sinkhole, the blood and the sound has not been seen yet. Its patches of `SinkholeEnvironmentalHazard.OnEnter`
and `CorpsesCommand.Execute` are called too: a dummy in the plugin's own sinkhole is not slowed, one in a plain copy
is until it is gone, and the plugin hears of `cleanup corpses` after it is done.

## LabAPI plugins · 24 December 2026

`slforge/labapi` loads LabAPI plugins through stand-in assemblies. Checked on an offline server with
three protocol bots: `Test`, `SpectatorList` and `ScpSwap` load, a swap by request and one to a free
SCP change the roles, the spectator text follows the watched player, and a reload during a round works.
Not checked in the game client. No automated test covers the bridge, the new SLForge calls or the
moved map editor cleanup, and the test suites were not run.

`RemoteKeycard`, `CuffedEscapeSwap`, `DamageNumbers` and `Stats` load too. Checked the same way: a
card in the bag opens and closes a door and unlocks a generator and a locker, no card is refused, a
single use card is used up, a disarmed player escapes to the plugin's role, damage numbers show and
go, a death reports the role and room of the victim, a round end names its winner. `Stats` was only
run without its database. The damage numbers were fed made-up hits, real shots were not tried. The
warhead button and the detonation event were not seen. Four unit tests cover holding and answering
actions; they compile but were not run.

Harmony patches load. `EffectKeeper` was checked with two bots: after a role change SCP-207, Movement
Boost and Ghostly stay and Bleeding ends, a restarted effect still ends on time, death ends all, and it
is the same after a reload. Without the plugin a role change ends every effect as before. Reloading
the bridge costs about 10 MB each time, with or without Harmony.

`Hurting`, `Dying`, `UpdatingEffect`, `UsingItem`, `UsedItem` and `FlippingCoin` were checked with a bot
and a listening plugin, with and without `ScpItemBuffs`: SCP-207 took 0.1 instead of 0.15 a tick, a
poison tick was changed from 2 to 1, one of three coin flips and the first of two deaths were stopped,
and SCP-500 ended the plugin's speed with SCP-1853. Hits by other players and the game client were not
tried. One unit test covers changed and refused effects; it compiles but was not run.

Firearms and pickups were checked with a bot, a dummy and a listening plugin: stored ammo of six kinds of
guns, attachments, chamber, magazine and flashlight of an E-11, its reload (5 to 40 rounds, the reserve
from 40 to 5) and unload, ammo changed in `ShootingWeapon`, a gun on the ground, and a coin thrown up,
spun, moved, pushed, locked and destroyed. The bot saw the lock and the weight. The client's view of guns
was not checked. One unit test covers changes to a gun; it compiles but was not run.

The events of 26 December were checked with a bot, dummies and a plugin that logs every event. Seen: spawning
and loadouts, which were also changed and refused, kicks, bans, mutes, CASSIE, decontamination, the call of
SCP-049, also refused, the cloud of SCP-939 and the tantrum of SCP-173. Radio, Jailbird and firearm module
details and a pickup of three times the size were read back. Harmony patches of role changes and kicks
stopped them; those of damage, bans and CASSIE were called. The ten installed plugins load and reload.
Not seen: ammo, armor and candies, searching, radio and lights, attachments, dry firing, generators,
elevators, noclip, the warhead lever, SCP-914, the other abilities, and patches of doors and generators.
Two unit tests cover abilities; they compile but were not run.

A plugin built against the game's own 15.0 assemblies patches 79 more methods, and all of them are found. Each of
the 82 entries of the table was called with a made-up question, once let through and once stopped. With bots,
dropping a coin and starting the warhead were stopped for real. Abilities of SCPs and weapons were not tried by
players.

Dummies were checked on an offline server: two spawned, one given effects, a role, a kill, the other
removed. SLForge logs no error, and LabAPI plugins see them in `Player.List` and hear of their roles,
hits, death and leaving. The console calls their connections -2 and lower; -1 stands for nobody.

`BetterCoin` was checked on an offline server by triggering its effects on a dummy, one after another.
Read back and as expected: health, effects, scale, items, ammo, disarming, position, role, locked doors
and both deaths. Triggered without an error but not looked at: lights, live grenades, the open SCP-244,
the puddle, the coin rain, pedestal access and more damage. Its teleport to the escape door was refused, since the extracted surface map names that door only
in the Christmas version. Its Remote Admin menu does nothing. Mirrored players
(negative scale) keep their collision size; hits on them were not tried. No automated test covers the
new item, grenade and door calls.

`RoleSyncEvent` was checked with `Disguise` and three bots: the living other player is told the shown role
with its unit, the player and spectators the real one; it follows when the viewer dies or respawns and
ends when the player's role changes. The end by time was not awaited, and the look was not seen in the
client. The same run set 1111 health with `/sethp` and `/hp`, and the clients were told so.

`UsefulHints` 2.0.0 was checked on an offline server with two protocol bots that confirm screens as the
client does. They got its screen of 14 cards, then the Jailbird's charges, the doses of SCP-207, the
countdowns of SCP-1576, SCP-268 and a thrown SCP-2176, and its hint. A listening plugin saw items picked
up and changed (one change refused), a target of SCP-096, a refused flash grenade and a wave. How the
cards look, and the cards for SCP-096, warnings, hits and kills, were not checked. Unit tests cover the
screens and the hint message; they compile but were not run.

The 51 events added after that were tried on an offline server with a listening plugin, two protocol
bots and a dummy. Seen, each first refused and then allowed where that is possible: role changes (also
changed by the plugin), shots, reloads, throws, drops, cuffing, Tesla gates, the pocket dimension by its
effect, the warhead's start and stop, waves, and the end of the round with another winner. Not reached:
candies, SCP-914, SCP-049, doors, elevators, lockers, generators, the radio, unloading and spectating.
Two unit tests for the questions compile but were not run.

Unity objects, 26 December 2026: checked on an offline server with two `sl-bot` players and 14 plugins. A test
plugin's component got its methods, coroutines and timers, ended with its object, with the player and on a
reload, and objects of players, pickups, doors and rooms had the real places. AdminTools' `/size`, `/ghost`,
`/model`, `/rocket` and `/explode` worked; the other bot was told the hidden player is a spectator and the
disguised one is SCP-049. Updater only started, as it has no repository set. Not checked with the game's client.

## Built-in map editor · 22 December 2026

25 December 2026: `Prefab` places 26 pieces of the game. The code and its tests compile; the test suites
were not run, and no client has seen it yet.

ProjectMER's formats, editing commands, Tool Gun and HUD are ported ([guide](docs/MAP-EDITOR.md)). Checked with unit
tests, real toy prefabs with collision, and a local release server with a protocol bot: a demo map
and a 20,000-block schematic reached the client. Placing the 20,000 blocks took under 4 s with
gameplay ticks averaging 5.6 ms; sending them took longer than 10 s to the debug-build bot. A
raycast past 20,000 collidable blocks costs about 0.08 ms (nanoseconds without them), so very large
collidable schematics will load the simulation.

The Tool Gun is covered through `Session` with the extracted data (`tests/tool_gun.rs`): the
trigger places objects without firing, reload and drop switch the object, keys undo and redo, the
HUD canvas and settings are sent, and nothing happens without `FacilityManagement`. A protocol bot
on the release server spawned at a map's spawnpoint and was moved by its teleport. The full
workspace suite was not run for this change. Nothing of the editor, including the HUD's look, has been seen in the original client yet.

Doors (23 December 2026): `tests/map_editor_doors.rs` runs every door type through `Session` with the
extracted prefabs: closed blocks, open lets through, deleting removes it, permissions, lock, moving,
scaling and the `NetIdWaypoint` numbering. `door_panels_register_once_and_never_duplicate_as_static`
still fails, as before this change. Not yet seen in the original client.

Actions, triggers and animations (24 December 2026): a protocol bot on the release server walked into a
trigger that ran a broadcast and `give`, was refused a banned command, changed and removed blocks. A
gate exported from Unity opened and closed by its button when driven through the editor's API. Unit
tests were written and compiled but not run, at the owner's wish. Not yet seen in the original client.

SCP-079 cameras, generators and Tesla gates (23 December 2026): three `a_map_*` tests in
`tests/scp079.rs` place them in a generated facility. SCP-079 switches to a camera and falls back when
it is removed; a generator checks permissions, keeps counting while moved and engages; a Tesla gate
triggers at its range, moves and is removed. The affected `sl-game` tests and `sl-map-editor` pass;
the workspace suite was not run. Not yet seen in the original client.

Lockers and workstations (23 December 2026): `tests/map_editor_lockers.rs` places all 17 types through
`Session` with the extracted prefabs: default and changed contents, permissions, starting open, moving
flaps, moving and scaling with a refill, removal with everything inside, and a workstation that is
only a decoration. The owner confirmed in the original client that workstations and lockers work
(ab68d298), without reporting each locker type.

`config.yml` (23 December 2026): unit tests cover adding missing options, every event's actions, reloading
changed files, world coordinates and separating schematic blocks. On an isolated release server an older
file kept its values, and its actions created a locker and a workstation and sent a broadcast. The
decontamination and warhead actions were not run in a live round.

Player blocker (23 December 2026): `tests/motor_timing.rs` walks a player into it on the extracted
facility: other roles stop, a named role passes and its client is told to hide the object. Layers for
shots and items are checked with the game's masks. Not yet seen in the original client.

Block cost (23 December 2026): release server, 120 TPS, one protocol bot, 20,000 standing blocks (half
collidable), 10 s of process CPU time, old and new binary side by side: 660 against 523 thousandths of
a core, with 526 and 505 on an empty map. Standing blocks are sent as static, which skips
`AdminToyBase.LateUpdate` on clients; the gain in client frame rate has not been measured.

## Central Server auth against the installed 15.0 build · 22 December 2026

Offline only: no request to the official Central Server was made. Source review of the
installed `Northwood.SCPSL.dll` and `Northwood.Centrals.dll` (15.0.0 Public Beta, decompiled
locally) against `crates/sl-auth`, plus reference vectors regenerated with
`tools/litenet-harness` from the installed game code (`auth-vectors`, `mirror-vectors`).
`cargo test --locked -p sl-auth -p mirror-proto -p sl-crypto --jobs 2` with
`SLRUSTED_STRICT_FIXTURES=1`: all passed (mirror-proto 26, sl-auth 48, sl-crypto 9), 1 ignored
(`live_central_server_token_key`, talks to the real server), none skipped.

Matches 15.0: `SignedToken.TryGetToken` check order and texts (signature, version 2, usage,
expiry, issuance +20 min, test signature); `AuthenticationToken`/`BadgeToken` fields;
`ProcessAuthenticationResponse` order; `CheckBans`; `ProcessConnectionRequest` order, rejection
codes, force flags and `CentralAuthPreauthFlags`; key URL `v5/publickey.php?major=15` and the
360 s refresh.

Differences:
- 15.0 `CentralServer.Init` selects the fallback `api` for a dedicated server and never starts
  the directory refresh. The key refresh does the same (`CentralConfig::dedicated`); the 14.2.9
  discovery code is removed. The key is still verified against the master key.
- `Version.PrivateBeta` is false for this `PublicBeta` build, so the Private Beta DLC
  ownership check in `ProcessAuthenticationResponse` is not ported (no effect here).
- `-cs:`, `-csd:`, `-cstest` and `testserver.txt` (pinned or test Central Server) are not read.

Update, 23 December 2026: with the owner's consent the server fetches the real token key from
`api`, and the owner joins with `network.online = true` from the original client; the server logs
carry their `@steam` user ID. After a failed key download the first retry comes after 30 s as
intended (it was 60 s), then 60, 120, 240 and 360 s.

Open: global bans, global mutes and global badges with a real affected account, sign-in with
several players, and the public listing. Vectors prove the encodings and checks, not acceptance by
the real service.

## Staff flags outside sign-in, compared with the 15.0 build · 26 December 2026

Every use of `BypassBansFlagSet`, `NorthwoodStaff`, `RemoteAdminGlobalAccess` and `IsVerified` in
`Northwood.SCPSL.dll` was listed and compared. Changed to match: `BanPlayer.BanUser` and `BanCommand`,
`RaPlayer`, `RaPlayerList`, `ServerRoles.SendRealIds`, `TryHideTag` and `RefreshGlobalTag`, `OverwatchCommand`,
`srvcfg`, `groups`, `contact`, when `IsVerified` is set, and the `Restart` action.

Checked with tokens signed by a test key (`auth_flow`) and a local listing server. The restart is only
reviewed: it shares the code of `quit` and `rnr`. Open: real staff accounts and a verified server.

## CPU of an empty server · 26 December 2026

Measured offline over 10 seconds with the old and new release server side by side on the owner's PC, at
60 TPS: 23 % to 7 % of a core when empty, 23 % to 9 % in a round with one bot. The door, elevator and SCP-079
tests of `sl-game` give the same results as before the change. Three of them had
expected too much since earlier changes and were corrected: moved map objects get a new net id, and capsules
keep their place in the shape. Not measured with many players.

## Reports of players, server address and `!` commands · 26 December 2026

No request to the official Central Server was made. Checked offline with two bots, a local webhook and a
LabAPI plugin (`tools/sl-bot/scenarios/player-report.toml` covers the part without the last two): the reporter
gets the game's answers, staff get the admin chat message, the webhook gets the game's payload, a second
report of the same player is refused, and the plugin changed one reason and refused one report. Against a
local fake server, unit tests cover `ip.php`, `!verify static` and the passcode missing from logs.

Not checked: the game client's report window, Discord itself, and `ingamereport.php`, which needs a verified
server. `FriendlyFireDetector` does not use its webhook yet.

## Alpha 5 PB1 · Gate B native trace preparation · 17 December 2026

Source `c11d9e63f8af5ed798ea8c72b175f7f2a34af92c` adds body-local affine
panel registration and posing; one selected synthetic collision test passed
with `cargo-proof`, receipt
`D:/SLRusted-build-cache/proof-qa-c11d9e63-body/proof.json` SHA-256
`55a1fbb20c938d0b5b61a64f18896aa2e6ed05e1e605d1377f970a76f9266fd3`.
It does not connect the Gate B Animator or establish Rapier/client parity.
The subsequent rigid-transform guard was checked on
`f984a842cb5a1b6de339dbda5deac9f6d4762849`: the same selected body-local
collision test passed, including rejection of nonrigid motion. Receipt
`D:/SLRusted-build-cache/proof-qa-f984a842-body/proof.json` SHA-256
`19513cf53eb0fca44af1415c36f46d8d97b33e4deaad35001bd8f5d1e8579757`.

Source `e0fac290b44289d1731f53f427e8011572856a58` adds an opt-in local
Dedicated trace for two Gate B trips. It was built against the matching PB1
Managed DLLs (Windows x64, .NET build: zero errors, nine existing deprecation
warnings); private output
`D:/SLRusted-Alpha5-PB1-QA-Fixes-artifacts-20261217/oracle-gateb/SLOracle.dll`
has SHA-256 `d07247dd18ac7912e9d286de1bfd989ec0c7ca5e8dc25afcffc4f3bc86654d1`.
The probe has not been run. Owner-operated offline capture is described in
[client QA](CLIENT_QA_REQUIRED.md#gate-b-safety-collider--pending). Animator
playback, blend validation, Gate B motion integration, release gate and the
Windows QA candidate remain open.

## Alpha 5 PB1 · Gate B profile validation · 17 December 2026

Source `2c20c3bef458c9a7eb557b7cf1715db3c9747d5f` reads and validates the
extracted Gate B Animator profile. A missing or malformed profile on the PB1
diagonal Gate B chamber fails with a regeneration error. On the staged PB1
data, one explicitly selected fixture test passed (including missing and
malformed profile cases), `cargo-proof` receipt SHA-256
`3886b69679107290b64928ecd85cf47ad68cdc286ceda0529da1ceae036f9a23` at
`D:/SLRusted-build-cache/proof-qa-2c20c3be-gate-profile/proof.json`.
Scoped `cargo clippy --locked -p sl-game --lib --jobs 2 -- -D warnings`
also passed on Windows using the shared target and mutex. These checks do not
implement or verify Animator playback, collision posing or the final QA build.

## Alpha 5 PB1 · Gate B extracted animator · 17 December 2026

Source `160fc3014efbf5574e247b91b0cdd5f6ef5ceff0` includes the Gate B
Animator controller, both transform curves and transitions in normal elevator
extraction. The selected private data root in the verification entry below has
a newly extracted `world/elevators.json`, SHA-256
`2f8b32a735519ca9cbd2dd66833d812c6953f6bf5a5b2c35a7d71b010ac9a00d`.
Its animator section matched the independent private PB1 probe; extraction had
zero typetree failures. The Python elevator-output and alarm-identity tests each
passed one case. Gate B registration on this source and data passed one selected
test with `cargo-proof`, receipt
`D:/SLRusted-build-cache/proof-qa-160fc301-gateb/proof.json` SHA-256
`6f9bc85685e3fe5af8eb4a00ccf83e6a3510bf05c0fa5b5144f7c5d5fa46871c`.
Rust currently ignores the additional animation data: safety collider posing,
Animator sampling/blending, their regressions and client QA are still open.

## Alpha 5 PB1 · scoped Windows verification · 17 December 2026

Windows x64, source `c5bd0af655bed4fc8b8360b1e859099e8c00f1b0`, shared
`D:/SLRusted-build-cache/target`, two jobs, cooperative build mutex. The earlier
`cargo check --locked --workspace --jobs 2` passed on `d4c16057`; changes after
it before `c5bd0af6` affect test fixtures only. The standard PB1 extractor
completed with zero typetree failures into the separate private root
`D:/SLRusted-Alpha5-PB1-QA-Fixes-artifacts-20261217/data`; the frozen QA data
was not changed. Its mapgen matches 14 active alarm identities; six further
marked identities are menu-background copies outside the gameplay map.

Selected `cargo-proof.py` runs on `c5bd0af6`: DeathAlarmTrigger **1 passed**,
warhead **2 passed**, SCP-1509 **7 passed**, Gate B floor registration **1
passed**, elevator pose/late-ready and diagonal travel **2 passed**. Each run
reported zero failures and ignored tests; these counts describe selected tests,
not the workspace gate or client QA. Receipts and full logs are under
`D:/SLRusted-build-cache/proof-qa-c5bd0af6-*`. One earlier attempted receipt
reuse was rejected as `unattested Fresh output`; the elevator tests passed on a
fresh proof instead. Rust fixtures are not stock-client audio/render evidence.

Gate B's `Bridge_safety` animation remains unimplemented; these baseline tests
do not test that collider. Full release gates, a binary tied to a final code
SHA and original-client QA remain outstanding.

## Alpha 5 PB1 · Gate B animator evidence · 17 December 2026

`tools/asset-extract/pb1_gate_b_anim_probe.py` reads the original Dedicated
controller, bindings, streamed coefficients, constants and local transforms.
On the matching PB1 `resources.assets` it found five states and four AnyState
transitions. The private output is
`D:/SLRusted-QA-Logs-604e4f70/gate-b-animator-probe.json`, SHA-256
`e2d7a8610727f560a1dee7b3bdbcd3e88eef157d50d54c6339d27d5db7b1a328`.
Both Platform and its Safety Rotation Axis have rotation bindings; the safety
collider inherits both. The animator starts in Moving Loop, is manually stepped
by the chamber and uses nonzero blends for arrivals and departure-to-loop.
This is asset inspection, not a Unity runtime pose trace. The correct server
sampling of transitions, fixed updates and composed colliders is still open; no
Bridge_safety collision fix or elevator acceptance is claimed.

The opt-in `SLRUSTED_SCP1509_TRACE=1` diagnostic records one completed swing's
server result, flesh RPC bool and direct hitmarker count. Its source is unbuilt
and no client test has been performed. The [sound isolation procedure](CLIENT_QA_REQUIRED.md#scp-1509-sound-isolation--pending)
separates server events from sounds heard by each client.

## Alpha 5 PB1 · source investigation · 17 December 2026

The normal identities extractor now reads enabled same-object alarm triggers;
its Python unit test passed (1 test), and targeted fresh extraction from the
matching Dedicated prefab found 14 death/explosion marker pairs with zero
typetree failures. The 14 private rows are at
`D:/SLRusted-QA-Logs-604e4f70/alarm-identities-normal-extractor.json`, SHA-256
`89ac370f380fe88c34fb949d47789583eda2d95972f0d3a0d0b03a0c089eaa42`.
This is not a full data regeneration. The extended Rust alarm fixture, including
repeated deaths and round reset, remains unrun.

PB1 selects the first warhead start scenario at or below the absolute configured
duration and retains that choice on config reload. The previous Rust code
required an exact duration and changed the selection on reload; an unbuilt
candidate and regression cover this discrepancy. This does not establish the
cause of the owner-reported siren/re-arm failure.

The Gate B cabin's PB1 `Cargo Elevator` controller animates the parent of
`Bridge_safety`: `Surface Depart` and `Surface Arrive` contain rotation curves,
and the controller has nonzero transition blending. Rust currently leaves that
collider at its authored local pose. Exact transition sampling and collision
parity remain open; no guessed animation or collision fix has been applied.
Targeted fresh PB1 identity extraction matched the QA export's asset ID, local
position, local rotation and interaction point for the EZ floor door, Surface
floor door and cabin panel. The internal interaction point is transformed by
the chamber's current pose in the server. World placement, animated collision
and the specific panel observed by the owner still require runtime evidence.

PB1 `InventorySubcontroller.Update` does not instantiate the local player's
third-person held item. On the attacking client SCP-1509's predicted viewmodel
sound, audio hitmarker and the flesh-hit pooled sound are separate native paths;
the third-person swing sound is an additional path for remote models. The
individual sounds in the owner's report have not been identified and the
client may still hear the positional flesh sound. No sound event was suppressed.

## Alpha 5 PB1 · death alarm candidate · 17 December 2026

An unbuilt source candidate handles `DeathAlarmTrigger` before victim role
teardown, using the current attacker team and the shared explosion-alarm timer.
The PB1 Dedicated prefab contains enabled death and explosion triggers on the
same 14 verified identities. The updated pinned extractor produced a separate
private overlay `D:/SLRusted-QA-Logs-604e4f70/identities-death-alarm-candidate.json`,
SHA-256 `16402e1e8fa55a02702c58a6151359073ad48bd781b2eaec9c8253a4a8796be2`;
existing QA data was not replaced. Its 14 marker pairs were checked. The
extended PB1 fixture test is written but NOT RUN; compilation, strict gates and
original-client QA remain pending. The candidate requires the new overlay;
older data without its death marker does not enable death alarms.

PB1 Gate B assets contain two floor-door panels plus an internal chamber panel;
`ElevatorPanel.AssignChamber` assigns the latter to the chamber identity. This
does not identify the owner's observed third panel or validate its position.
The original cabin prefab contains the solid `Bridge_safety` collider; its
animation and the reported door collision remain open.

## Alpha 5 PB1 · QA investigation on 604e4f70 · 17 December 2026

Owner QA reports 26 PASS, 2 FAIL and 4 SKIP; the private archive and incomplete
scenario detail are described in `D:/SLRusted-QA-Logs-604e4f70/QA-RESULTS.md`.
Static inspection only: no build, test, server or client was run in this
investigation. The matching Dedicated `Northwood.SCPSL.dll` has SHA-256
`0A27E90CC12C3C1545EB43E5EAAA4FEA746791BB412C89290EBC88587247F3AA`.
PB1 SCP-1509 sends an audio hitmarker and a flesh-hit RPC while the local
viewmodel predicts attack audio; the reported duplicate remains unresolved.
PB1 death and explosion alarms are distinct from the warhead, and the archive
does not identify the alarm heard after shooting. The Gate B motor trace shows
repeated cabin-exit `Bridge_safety` contacts, without proving correct native
collider state or the third panel's identity. Rust modules are statically linked
in this revision; a verified native hot-reload fixture is not available. The
new [client scenarios](CLIENT_QA_REQUIRED.md#alpha-5-pb1--follow-up-to-604e4f70-17-december-2026)
are pending; no gameplay fix or new acceptance is claimed.

## SLForge P1 · scoped Rust point light (isolated candidate, 15 December 2026)

Source d954e8f955a63e6d26695001a4f239486bd3ecbe on the separate P1 branch, based on d56b49db. One strict Windows Release point-light test and one embedded managed cosmetic test passed; scoped strict Clippy and touched-file rustfmt were clean. The managed test proves legitimate primitive destruction through the existing callback, not a raw managed wrong-prefab call. See [the contract and limits](docs/CUSTOM-WORLD.md#rust-only-private-point-lights-p1). The frozen 36b06210 RC was not changed; there is no C# light API, production launch or original-client rendering evidence.

## Custom World · feature/slforge-custom-world · 14 декабря 2026 (локально, не опубликовано)

Отдельный worktree `D:\SLRusted-custom-world` от базы `ddcf4352` (Unified). Контрольная Alpha 5 не изменена. Коммиты: `12b72fc1` disabled generation, `cb811492` physics, `751ce77b` zones/fog/batch, `1260c0e2` Rust SDK + demo, `e8dd7c4d` C# facades, `100e4a55` фиксы шести ревью и документация; бинарь собран из `100e4a55`.

Реализовано и проверено тестами: `generation = "disabled"` шлёт подтверждённый по Dedicated 15.0 seed −1 и строит пустую facility (сцена-объекты остаются, обязателен `world/custom-spawnpoints.json`, обычный режим не изменён); physics-only коллайдеры без NetObject; `overlap_box`/sampled capsule queries и batch-варианты; trigger в Hit/Overlap; зоны с туманом и per-player FogControl; batch-примитивы; Rust SDK с трекингом объектов плагина (destroy на unload); C# фасады Environment/Visuals/PhysicsBodies без изменения ABI. Демо-карта — интеграционный тест `custom_world_demo` на реальной Session. Полный контракт и ограничения: [Custom World](docs/CUSTOM-WORLD.md).

Главный вывод по погоде: настоящий падающий снег сервером не управляется (частицы `Snowbits` зашиты в рождественский вариант поверхности и выбираются локальным билдом клиента); управляем только туман. C#-зоны и C# physics-only без NetObject отложены до ABI-слотов Native Module Generator (предложение в документе); кастомные двери — отдельный план там же.

Проверки (Windows, `--jobs 2`, target `D:\SLRusted-build-cache\target`): целевые тесты sl-config/sl-game/sl-physics/slrusted (включая 128 тестов физики и демо на реальных данных 15.0), C# mock-тесты 449 утверждений, fmt и Clippy `-D warnings` затронутых пакетов. Release `dist/custom-world-100e4a55/slrusted.exe`, SHA-256 `2C9878B25E08A5C7BD10E0EC0EC50C5DBF849AC626B33190668A461F8F051447`, `--version` = `0.1.0-alpha.5 (100e4a55…)`. Smoke disabled-режима на loopback: seed −1, listening, штатный quit; без spawnpoints — fail-fast с понятной ошибкой. Замеры: admin_toys_bench (spawn mean 362 µs, 300 игрушек/тик 404 µs, RSS 163 MiB с полной facility) и replication_bench (5000 статичных объектов ≈58 µs/тик; все грязные — 3.1 ms/тик). Приёмка оригинальным клиентом **не выполнена** — см. [CLIENT_QA_REQUIRED](CLIENT_QA_REQUIRED.md).

## Alpha 5 · проверенный кандидат 36a42348 · 14 декабря 2026

Windows x64, сборка и проверки на `36a42348d097e741994ae0eb12bcf7348ded0058`. Комплект `D:/SLRusted-Alpha5-win-x64-36a42348`. SHA-256 slrusted.exe `D4D3BCDF7504BE0C7419E9DD10A9FBC9A2950C94F229855AF1363D243B9D1CEE`. Изменения после этого SHA только документируют результат.

Все четыре исходных теста и дополнительный map_objects_match_the_official_server выполнены успешно. Парный снимок выявил два расхождения в начальном состоянии Surface. Учтены AlphaWarheadOutsitePanel.Start и первый GeneratorBase.ServerUpdate с длительностью из шаблона. Совпали 582 из 582 объектов и 713 компонентов. Ещё 45 различий дверей и соединителей входят в прежний список исключений. Допуски сохранены. Strict требует парной карты и непустой общей версии Dedicated.

В `D:/unified-check/four/strict.log` записан один полный `SLRUSTED_STRICT_FIXTURES=1 cargo test --locked --workspace --jobs 2 --no-fail-fast -- --show-output`. Выход 0, Cargo сообщил 2402 ok, 0 failed, 9 ignored, без новых ignore. Из 2402 результатов 14 содержат явный внутренний пропуск. Это семь проверок дверей и панелей, две проверки движения, две проверки частных нативных трасс, две проверки опасных зон и одна проверка распределения предметов. Они не подтверждают соответствие. Проверка обязательных фикстур прошла.

Пройдены fmt, строгий Clippy затронутых пакетов и проверка таблиц ABI 22. Offline 127.0.0.1, 120 TPS, оба режима SLForge завершились штатно. Три последовательных multiplayer-acceptance по 92/92 на seed 424242 за 62,976, 63,171 и 63,544 с. Отчёты в каталогах run1–run3 рядом с журналом. Ручная приёмка по [CLIENT_QA_REQUIRED](CLIENT_QA_REQUIRED.md) ожидается.

Из 2 402 результатов `ok` у 2 388 нет сообщения о внутреннем пропуске. Девять `ignored` считаются отдельно. Multiplayer: **276/276 шагов** в трёх прогонах одного сценария, не 276 уникальных проверок. [Карточка кандидата](docs/archive/pb1/RELEASE-CANDIDATE.md) содержит команды запуска, строки журнала для пяти исправленных тестов и перечень всех 14 пропусков с нужными фикстурами.

## Alpha 5 · сверка с Dedicated 0b66881b · 14 декабря 2026

На b0c1a286 воспроизведены четыре падения. В d23f4ef1 тест проверяет момент выдачи роли на границе 331 + 14.1f секунды по NtfSpawnWave.AnimationDuration. Проверки экипировки и прав карты сохранены. Отдельно обновлены приватные эталоны. Все четыре сравнения прошли.

Источник — установленный Dedicated 15.0.0-public-beta-1-0b66881b, Northwood.SCPSL.dll SHA-256 `0A27E90CC12C3C1545EB43E5EAAA4FEA746791BB412C89290EBC88587247F3AA`. SLOracle, Windows x64, отдельный AppContainer без сетевых возможностей, offline, loopback, seed 12345, Holiday None, выход 0. Журналы и снимки в `D:/unified-check/four`. В другом worktree получите пару через `SLORACLE_EXTENDED=1` и `SLORACLE_QUIT=1`. Поместите spawns.json и map_12345.json одного запуска в data/oracle-spawns, а копию карты в data/oracle. Не добавляйте их в Git.

Вместо 750ba439 эталон содержит Rappelling на индексе 60 после тех же 60 эффектов. Начальное состояние PlayerEffectsController занимает 70 байт с байтом длины. Маска SyncObject относится к дельтам. Все 122 комнаты совпадают со старой записью. NTF Heli Sequence занимает ID 529, за ним идут сдвинутые идентификаторы Surface. Проверены 448 идентификаторов и 134 соединителя без запасных совпадений. Приёмка оригинальным клиентом остаётся за владельцем.

## Alpha 5 · локальная интеграция · 14 декабря 2026

Сервер 47ebec8f, gameplay d83ed13d и SLForge b5f232cc объединены в 084cacb6. В d4b78ca0 добавлен шаблон pickup для регрессии выхода с аптечкой. Windows x64, данные alpha5rope из overnight, схема 15.0.0. Локальные журналы в D:/unified-check.

На промежуточном 6a15a342 отработали три прогона multiplayer-acceptance по 92/92 и проверка reload, unload и reconnect с отклонением устаревших ссылок. Проверка run-unified выявила CS0246 в существующем экспорте Counter после переноса Services в SLForge.SDK.Plugin. После добавления импорта пример прошёл с порядком отключения plugin-disabled, module-disabled. Для итогового кандидата требуется отдельный strict workspace.
Целевые проверки при интеграции — 443 утверждения SDK, 55 тестов SLForge и дополнительный тест маски, 6 сценариев Rust и 6 C# с CoreCLR. Проверены генерация таблиц, отпечаток 7e64d02e966f7de4, отказ старой ABI и один ItemDropped при disconnect_drop. Результаты групп пересекаются. Два опциональных бенчмарка custom_items пропущены. Это не полный strict workspace. Приёмку оригинальным клиентом владелец ещё не подтвердил. Дальнейшие записи относятся к исходным веткам.

## Alpha 5 · overnight vanilla gameplay parity · 14 декабря 2026 (локально, не опубликовано)

Ветка `feature/alpha5-overnight-gameplay-parity` от фактического HEAD `codex/alpha5-ds-sync` (`47ebec8`, поверх приёмочного `2edab64` + `6c58520` + owner-фиксов сцены/телефонов). Worktree `D:\SLRusted-alpha5-overnight`. Коммиты: `7added5` (firearms), `58c4206` (SCP), `acaa3e0` (config/AFK/disconnect/intercom/warhead timers), `8c5daae` (914_mode/pd_exit/Sinkhole/Decontaminating), `a8ba747` (spawn protection defaults), `a51e16aa` (review fixes), `b1e890f3` (SLForge 512-mask + RoundStarted), `f51efe98` (A7 test), `65a708ed` (COM-45 MultiBarrelHitscan). Клиентская приёмка не заявляется.

Проверки (Windows, `--jobs 2`, общий target `D:\SLRusted-build-cache\target`): `cargo fmt --all -- --check` чистый; `cargo clippy --locked --workspace --all-targets --jobs 2 --no-deps -- -D warnings` чистый. Полный strict workspace (`SLRUSTED_STRICT_FIXTURES=1`, `SLRUSTED_TEST_DATA` = локальная копия `alpha5rope` + oracle-фикстуры из `alpha5sync`, `SL_MANAGED` = установленный DS 15.0, `SLRUSTED_LOCKER_ORACLE` = Phase2 locker capture): **2337 passed / 19 failed / 5 ignored** (193 бинаря) до review-фиксов. После `a51e16aa` адресные перепрогоны зелёные у всех пяти исправленных тестов (lcz decontamination, scp244 rejoin, FF-detector ×2, explosion-after-disconnecting), sl-bot сценарий зелёный при наличии release-exe, doc-тесты sl-bot/sl-fuzz зелёные. Оставшиеся падения классифицированы и не являются регрессиями ветки: `guard_gets_a_loadout...` и `player_oracle` ×2 падают одинаково на чистом `47ebec8` (проверено в отдельном worktree); `layouts_match_official_server` — расхождение oracle-дампа `alpha5sync` с данными `alpha5rope` (лишний surface-объект сдвигает asset id), код mapgen не тронут; `strict_release_workspace_fixtures` — отсутствует сгенерированный `mirror_vectors.json` в этом окружении; 4 managed-теста в полном прогоне падали из-за неверно указанной ручной env (`hostfxr.dll` вместо `nethost.dll` — libloading не находит экспорт `get_hostfxr_path`); с настоящим `nethost.dll` из пака `Microsoft.NETCore.App.Host.win-x64` каноничный `slforge/tests/run-inprocess.ps1` проходит целиком, включая production lifecycle и `ffi-bench` (Rust→C# identity 4.2 нс/вызов, Rust→C#→Rust probe 14.2 нс/вызов, аллокаций на бенчмаркнутом C#-потоке 0). Повторный полный strict workspace после всех фиксов (тот же env + настоящий `nethost.dll`): **2364 passed / 8 failed / 5 ignored**. Все 8 падений классифицированы и не являются регрессиями ветки: 3 падают одинаково на чистом `47ebec8` (guard loadout, `player_oracle` ×2); `layouts_match_official_server` — oracle/датасет; `strict_release_workspace_fixtures` — нет `mirror_vectors.json`; 2 managed-теста требуют полной фикстуры раннера (`SLFORGE_INPROCESS_PLUGIN` и др.) — с ней оба зелёные при точечном перепрогоне (и production lifecycle зелёный в каноничном `run-inprocess.ps1`); `roaming_config...` — флейк резервирования порта под параллельной нагрузкой, изолированно зелёный. Общий target при этом периодически флиппается кэшем между checkout'ами параллельного агента (лечится касанием локальных `lib.rs` затронутых крейтов).

Готовая сборка для владельческой приёмки: `dist/alpha5-overnight/slrusted.exe` (Windows x64 Release, собран из `65a708ed`), SHA-256 `62B5C8728EC2FE4CA7EE4A7224E0BDE78C1A722B8388E01D363C801DA1945BC5`, `--version` подтверждает `0.1.0-alpha.5 (65a708ed...)`. Данные — локальная копия в `data/` этого worktree (из `alpha5rope`, не изменены оригиналы `data/alpha5rope`/`data/alpha5sync` в `SLRusted-new-main`). Запуск на 120 TPS: `dist\alpha5-overnight\slrusted.exe --offline --bind 127.0.0.1 --port 7777 --tickrate 120 --data data -appdatapath AppData`.

Исправленные подтверждённые расхождения (источник истины — установленный DS 15.0 `Northwood.SCPSL.dll` от 13 декабря, ILSpy):

- Оружие: buckshot больше не наносит полный урон каждой дробиной — делитель и кап `MaxHits`, хитмаркер по промахам; airborne-штраф разброса 7f; rapid-Disruptor через `DisruptorDamageHandler` (зомби ×2, без брони), single-shot делитель по финальному числу целей prescan; A7 прожиг сферой с капом длительности; SCP-127 смерть `Scp127Bullets`; map-pickup случайные обвесы; лимит SCP-предметов 2; drop Disruptor/MicroHID во время стрельбы; 914 не двойной счёт патрона револьвера.
- SCP: bloodlust 049-2 (0.3/0.125/0.25); 049 sense `Duration.Clear()` и безусловный `TargetNull` в `ServerValidateBegin`; 079 спавн aux=0, потеря сигнала и принудительная Surface-камера после детонации, запрет не-Surface переключений, иммунитет к боеголовке только на макс. тире с живым SCP вне комплекса; 939 claw cooldown 0.72; 953 grapple-disguise: последняя same-team и случайный fallback без учёта unlock.
- Конфиги/поведение: реализован AFKManager (`afk_time`/`constantly_check_afk`/`afk_kick_message`, иммунитет, кик из главного цикла); `disconnect_drop` — живой уходящий игрок умирает с дропом (дефолт true); `intercom_cooldown`/`intercom_max_speech_time` доходят до автомата и переприменяются на reload; `914_mode` парсится (`Enum.TryParse`) и применяется к контроллеру; `pd_exit_count` из YAML; `DoorPermissionFlags.All = 0x7FF`; дефолты spawn protection как в `RefreshConfigs` (enabled, prevent-all, 12 с) — раньше сервер по умолчанию отключал защиту; `WaveManager.OnWarheadDetonate`: сброс только таймеров с `TimeLeft < 60` в интервал 60 (был безусловный 210); BarbedWire pulse, Decontaminating Cassie-строка; `ScpReviveBlockMessage` обрабатывается (+2 к счётчику воскрешений).
- Landline: предупреждение «no usable settings» на HEAD не воспроизводится ни с `alpha5rope`, ни с `alpha5sync` (smoke-ассерт зелёный на обоих; все 62 owned-телефона имеют полные настройки). Причина исторического предупреждения — регистрации с родительских identity до owned-фильтра в `660024a`; само предупреждение сохранено как страж для owned-телефонов с неполными данными.

Независимые проверяющие субагенты: первая волна исследований (10 областей) частично упала по free-лимиту, остальные области закрыты дозагрузкой субагентов по одному и собственными сверками с DLL. Позднее два независимых ревьюера проверили весь overnight-diff и SLForge-дифф: пять подтверждённых дефектов исправлены в `a51e16aa` (disconnect-гейты, disruptor стекло, `Duration`-семантика, `914_mode` парсинг, AFK reload), замечания по RoundStarted/512-маске исправлены до коммита `b1e890f3`; полный круг из десяти проверяющих на каждую группу не выполнен — помечается незавершённым. Остающиеся известные разрывы (не заявляются как паритет): outline-подсистема (`OutlineAdd/Edit/Remove`, RA outline-команды), подконтроллерные RPC презентаций третьего лица, эмоции, `HintMessage`/`Popup`, ачивки, sinkhole-хазарды (в ваниле дефолтный шанс 0; мобилити модификатор эффекта добавлен по шаблону конфига 30), SCP-953 Frozen Pose (официально отложено), админ-команды `infiniteessence`/`micromovementeffect`.

## Alpha 5 · локальная многопользовательская приёмка (боты) · 14 декабря 2026 · GO (боты, не клиент)

Сценарий `tools/sl-bot/scenarios/multiplayer-acceptance.toml` (seed 424242, offline loopback, 120 TPS, отдельный временный AppData, 5 подключений): детерминированные роли forceclass (Guard/ClassD×2) → подбор с пола → стрельба FSP-9 с реальным уроном, опустошение магазина в небо, перезарядка в игре → смерть жертвы, ragdoll/дроп SCP-500 → подбор пикером → поздний наблюдатель → переподключение пикера → рестарт раунда с активными игроками → второй раунд тем же процессом. Проверяются здоровье (lt/gt/eq), роли, владение (inventory), уникальность клиентов, отсутствие дублей/устаревших объектов после рестарта, seed. **Три последовательных PASS** (run12/13/14, по 92/92 шага, ~63 с каждый) + cargo-тест `multiplayer_acceptance_scenario_passes` зелёный. Тик (гистограмма game_tick, бюджет 8.33 мс): p50 2.9–4.1 мс, p95 5.79 мс, p99 5.79 мс; пропущено 7–9 дедлайнов из ~7000 сэмплов. Отчёты: `target/slbot-acceptance/run{12,13,14}/multiplayer-acceptance.json` (SHA-256 `AC71CF75…`, `24F45002…`, `CD65091E…`), логи там же в `logs/`. Production-код не менялся (бинарник рабочей копии `target/release/slrusted.exe` SHA-256 `5D1BAC85…`, код `67c937a3`); приёмка оригинальным клиентом по-прежнему требуется отдельно.

Найденные и исправленные дефекты bot-harness (все в `tools/sl-bot`, регрессии падали до фиксов на тех же шагах): хэш сигнатуры `TargetRefreshItems` без `.Identifiers` (инвентарь бота всегда пуст); decode RoleSyncInfo без spawn-flags владельца и полей zombie/flamingo (свои позиции ботов читались как NONE); неизвестный EssenceStat sync id 6 в decode_stat; гонка `wait_restarted` для ботов, успевших рестартнуть раньше своего шага; health/inventory assert-ы ждали наличия ключа, а не значения. Добавлены глаголы `shoot`/`reload`/`tp_to_bot`/`tp_to_bot_facing`/`tp_to_door_point` и метрики p50/p95/p99 + пропущенные дедлайны в JSON-отчёт сценария (`[server] tickrate/metrics`). Известное ограничение harness: бот видит 104 waypoint-якоря из 127 серверных, поэтому позиции для прицеливания берутся из spawn-трансляций и команд телепорта, а не из таблицы бота.
## SLForge: стабилизация SDK, 14 декабря 2026

Код `46860882`, ABI 22. [Замеры и методика](docs/archive/slforge/SLFORGE-DAMAGE-MEASUREMENTS.md)
и [план типизированных обёрток](docs/archive/slforge/SLFORGE-NATIVE-WRAPPER-PLAN.md).
Старые +19% относились к сравнению двух обработчиков в одном debug-процессе.
После исправления деление урона пополам в Release: raw 16,31 нс, SDK 15,93 нс,
диапазоны перекрываются. В debug осталось +15,2% за защищённый путь.
Для одного подписчика в тесте +1 реальный мост с SDK: 576,11 → 351,33 нс;
прогретые выделения Rust 46 → 0 Б, managed 192 → 168 Б. Самостоятельный
C# fresh и контроль Session с одним слушателем не ускорились.
439 проверок SDK, 55 целевых тестов Rust, 6+6 сценариев, ABI, fmt и Clippy
прошли. Ни генератор новых модулей, ни их загрузчик, ни перенос контента
не запускались. Это не тест TPS, клиента или публичного сервера.

## SLForge: публичный SDK · 14 декабря 2026 · feature/slforge-events-expansion

База `f9b19464`. [Первые шаги](slforge/README.md) · [Миграция и контракт](docs/SLFORGE.md)
· [C#](slforge/tests/FixturePlugin) · [Rust](crates/sl-game/tests/slforge_sdk/plugins.rs).
Managed ABI **22**, манифест `apiVersion: 1`. Для перехода пересоберите сервер, хост,
SDK и плагины вместе. Форма данных изменилась, число событий (77) и слотов Gameplay (75)
не увеличилось.

**Что проверено.** Сборка HelloPlugin Release без ошибок и предупреждений,
437 проверок SDK. 35 отдельных тестов Rust: 11 в `custom_items`, 7 для моста,
1 для старого интерфейса, 8 в API плагинов, 3 для предметов, 1 для эффектов,
1 для структуры Gameplay и 3 прогона с настоящим CoreCLR (`managed_gameplay`,
`managed_custom_items`, `managed_public_api`). Шесть сценариев проверены обоими
способами: [управляемые плагины](slforge/tests/run-public-api.ps1) в серверном ядре
и [статические плагины Rust](crates/sl-game/tests/custom_items.rs). Отдельный
микротест не входит в эти 35. Прошли `--game-tables-check`, `cargo fmt --all -- --check`
и строгий Clippy по всем целям пакетов `sl-game`, `sl-plugin-api`, `slforge-modules`,
`slforge-inprocess` и `slrusted`.

**Что изменилось для автора.** При входе не нужно разрешать ID вручную:
`Events.Player.Joined` доставляет актуального игрока в безопасной фазе.
`Events.Player.Hurting` изменяет решение синхронно по снимку. За выдачу
предметов, потребление и таймеры отвечает общий игровой мир. При использовании
инъектора состояние захватывается до удаления. Эффекту достаточно интервала
и пользовательских обработчиков без обязательной регенерации. Rust-модули
подключаются статически; их хост явно вызывает `drain` после игровой операции.
Выгружайте плагины при наличии активного контекста мира.

Вход и изменение урона в одном плагине C# ([обе версии](slforge/tests/SLForge.SDK.Tests/PublicApiBench.cs)):

До:
```csharp
Events.PlayerJoined(ev =>
{
    var id = ev.IncarnationIdentity;
    if (!id.IsComplete) return;
    TryPostToOwner(() =>
    {
        if (!id.TryResolve(out var player)) return;
        player.SendBroadcast("Welcome!", 5);
        if (player.IsAlive) player.Inventory.Give(ItemTypeId.Medkit);
    });
});
Events.BeforeDamage(ev =>
{
    if (ev.Damage > 0) ev.SetDamage(ev.Damage * 0.5);
});
```

Теперь:
```csharp
Events.Player.Joined(ev =>
{
    ev.Player.Broadcast("Welcome!", 5);
    if (ev.Player.IsAlive) ev.Player.Inventory.Add(ItemTypeId.Medkit);
});
Events.Player.Hurting(ev =>
{
    if (ev.Damage > 0) ev.Damage *= 0.5;
});
```

В Rust [проверка здоровья](crates/sl-game/tests/custom_items/bench.rs) вместо ручного
сопоставления сессии, подключения и персонажа сводится к `player.health(game).ok()`,
если вызывающему достаточно `Option`. Для диагностики сохраняйте исходный `Result`.

**Сравнение.** [Скрипт](slforge/tests/measure-public-api.ps1) без параметров считает
непустые строки без комментариев, включая скобки, в помеченных парах исходников.
C# (вход и урон): 15 → 9 строк, 4 → 2 явных `if`, ручной поиск игрока и
постановка в очередь по 1 → 0. Rust: обработчик урона 16 → 12 строк,
проверяемое чтение здоровья 9 → 3 строк, ручные проверки идентичности 2 → 0.
Эти числа описывают исходники, не количество вызовов во время игры. Проверки
не исчезли: их выполняет SDK. В коде плагина остались правила игры вместо
вложенной лямбды со сверкой идентификаторов.

С `-Execute` старый и новый интерфейсы сопоставлены **в одной сборке**,
не между двумя бинарниками. После 10 000 прогревочных повторов порядок пары
чередуется. Ниже медиана 7 серий (в скобках минимум и максимум)
и выделенные байты на операцию в текущем потоке.
C# Release: `GC.GetAllocatedBytesForCurrentThread` и заглушки SDK, не задержка
реального перехода Rust↔CLR. В обоих вариантах на вход приходится шесть вызовов
заглушек, на урон — ноль. Rust: профиль `test`, без `--release`, событие отправлено по реальной шине
вручную; отдельный проход считает успешные запросы памяти, при `realloc` учитывает
весь новый размер. Языки между собой не сравнивать.

| Операция | Повторов в серии | нс: раньше → теперь | Б: раньше → теперь |
|---|---:|---:|---:|
| C# урон | 100 000 | 131,76 (126,06–162,47) → 137,75 (28,13–193,00) | 0 → 0 |
| C# вход с обработкой очереди | 20 000 | 889,75 (749,41–1 025,29) → 757,84 (739,72–926,09) | 360 → 280 |
| Rust урон | 100 000 | 227,00 (224,64–236,48) → 270,10 (265,73–275,15) | 0 → 0 |
| Rust чтение здоровья | 100 000 | 492,24 (485,83–499,47) → 493,71 (489,76–501,15) | 0 → 0 |

На входе C# выделено на 80 Б меньше. Устойчивое ускорение не установлено:
в предыдущем прогоне медианы входа были 758,89 → 770,28 нс. В этой серии Rust
тратил на диспетчеризацию урона дополнительно 43,10 нс, без выделений памяти. Это микроизмерения, не замер TPS или задержки клиента.
Полный workspace, Linux, релиз и приёмку оригинальным клиентом этим не подтверждаем.

## SLForge Custom Effects · 14 декабря 2026 · feature/slforge-events-expansion

На базе `18625870` реализован единый серверный реестр эффектов Rust/C#.
Повторное применение добавляет независимый экземпляр; обновление и
продление сохраняют состояние и ритм таймера. Смена роли, смерть,
переподключение, смена раунда и выгрузка плагина гасят старые экземпляры.
Новые клиентские ID не передаются. [Контракт и примеры](docs/SLFORGE.md#53-custom-effects-implemented-server-extension-2026-12-14).

- Managed ABI 21, 75 слотов GameplayApiV1, 77 типизированных событий; маска интереса u64 заполнена. Проверка сгенерированных таблиц прошла.
- Windows x64, .NET 8 nethost, локальные данные, строгие фикстуры: `slforge/tests/run-gameplay.ps1` 2/2 (включая реальный Custom Item → регенерация, запрет вложенного доступа, reload/restart/unload), `sl-game --test custom_items` 4/4, `slforge-inprocess` production 7/7 + явная проверка отказа legacy ABI 1/1, `sl-plugin-api --lib` 8/8, регистрация и layout по 1/1. Итого 24 целевые проверки без пропусков. SDK: 375 утверждений на имитации ABI.
- `cargo fmt --all -- --check` и Clippy `--all-targets -- -D warnings` для sl-game, sl-plugin-api, slforge-inprocess, slrusted прошли. Один существующий Cargo target, 2 задания. Полный workspace, Linux, игровой клиент и релизная сборка в этот прогон не входят.

## Alpha 5 · телефон и диалоги · 14 декабря 2026

Владелец подтвердил вход на `850a427` штатным клиентом на 7777 при настройке 120 TPS. В 01:55:21 игрок вошёл, в 01:55:26 завершилась авторизация. Для следующего кандидата исправлена повторная попытка регистрации телефона HCZ_Testroom на родителе и добавлен приём отчётов DialogStateMessage. Требуется клиентская проверка звонка TESTROOM.

## Alpha 5 · вход в игру · 14 декабря 2026

После успешного подключения клиент 15.0 сравнивает имя сцены буквально в `NetworkSceneManager.OnSceneMessage`. В ресурсах DS `CustomNetworkManager.onlineScene` содержит `Assets/_Scenes/Facility.unity`. Исправлено сообщение для входа и перезагрузки. Требуется проверка штатным клиентом на 7777 до появления игрока.

## Alpha 5 · DS 15.0 Public Beta · 13 декабря 2026

Кандидат Windows 11 Pro x64 `2edab6424ba4ee8ce071727aed2f9ba98b3af536` продолжает `ce8602a` в `codex/alpha5-ds-sync`. Отдельная локальная сборка `data/alpha5rope/slrusted.exe`, SHA-256 `943FB134789DE4F03259C62E82C3528FD514D9DA4B9BB49A2501216FC22C7A16`. Статус — требуется клиентская проверка. Ветка интеграции и прежняя приёмка остаются отдельными.

- Обновлены identities и colliders для DS 12 декабря. Две пустые ссылки Gate B учтены отдельно, геометрия совпала, ошибок чтения нет. Матрица 230/7/27 — локально в `sync.decompiled/method-classification.csv`.
- При разработке прошли четыре теста выбора SCP-953, RPC и таблицы эффектов, два теста экстрактора. На кандидате прошли два теста движения троса и высадки при шаге 1/120 с. Фикстуры из `data/alpha5rope`, строгий режим. В выбранных тестах нет пропусков. Первая попытка сборки тестов обнаружила несовместимый кэш API другого checkout, пересборка локальной зависимости устранила ошибку.
- `cargo fmt --all -- --check`, `cargo clippy --locked -p sl-game --lib --test ntf_flight --jobs 2 --no-deps -- -D warnings`, `cargo build --locked --release --jobs 2 -p slrusted` прошли. Приватные журналы `sync.decompiled/rope-*.log`. Полная проверка workspace не запускалась в этой задаче.
- Локальный запуск на 127.0.0.1:7778 с tickrate 120 и штатный quit прошли. Предупреждение Landline о настройках одного телефона (net id 279 в этом запуске), нет внешних Translations/en. Нативное сравнение времени, RPC на оригинальном клиенте и нагрузочный тест остаются открытыми.

## Интеграция Alpha 5 от 13 декабря 2026 · NO-GO

Рабочая ветка `integration/alpha5-final`, Cargo `0.1.0-alpha.5`. От общей базы `d99c2e7` объединены `e16edf6`, `106e085`, `bdebeed` и серверный срез `0b857e9`. Более поздние исходники Phase 2 перенесены до `6d8d2ba` и `aa13b97` без приватных JSON. История старых кандидатов ниже относится к предыдущим проверкам.

- После первого прогона исправлено извлечение имён карт и вложенных RoomIdentifier. На seed 12345 совпали все 122 комнаты, сетевые объекты, контрольные пункты и положение панели Surface после Start. Для обновления локальных данных повторить цели `items` и `colliders`.
- Две трассы лифтов и три трассы деконтаминации сверены с отдельными ресурсами 14.2.9. Проверка неоднозначных префабов на текущей карте сохранена отдельно. В 15.0 часы деконтаминации передаются другим сообщением.
- Установленная 15.0.0 дала 124 сообщения, 155 behaviours, 70 предметов, 157 помещений и 17 атласов. Игровые файлы, нативные записи и сборки остаются вне Git.
- SCP-953 сохраняет отдельный симулятор при уходе владельца. Проверены Ready до следующего тика, повторный Ready, новый hub и сериализация измеренной позы. Запись с различающимися serial подтверждает формат. Полный нативный сценарий с одновременными distinct serial и повёрнутым waypoint остаётся открытым.
- Свободная симуляция 11 тел на 180 кадрах стартует с совпадающей позой. На первом шаге расходятся скорости. До учёта индивидуального флага гравитации при заморозке ошибка составляла 0,308480 м и 23,232°. После исправления ошибка позиции составила 0,247245 м, угловая ошибка выросла до 24,240° в debug и release. Строгое сравнение поворота не прошло. Подстановки измеренного root в игровой код нет.
- Подтверждение физики SCP-018, свежие записи лифтов и деконтаминации 15.0 и приёмка владельцем на оригинальном клиенте остаются отдельными задачами. Публикации нет.

Проверки интеграции. SDK прошёл 258 проверок. SLForge in-process прошёл на Windows и Ubuntu x64 (WSL, .NET 8.0.25 с ICU), включая отдельное отклонение старой ABI. Полный Linux-сервер не проверен. Первый strict workspace выявил несовпадение начальных SyncVars деконтаминации и координат лифтов на двух seed при сравнении с архивными эталонами 14.2.9. До получения нативных записей 15.0 эти проверки остаются открытыми. Релизный пакет не утверждён.

## Историческая сводка до интеграции

**Срез документации: 13 декабря 2026. Цель: 15.0.0 Public Beta / Alpha 5. Phase 2 OPEN.**

Это единый источник текущего статуса. Здесь разделены содержимое полученного архива, результаты отдельных прогонов и ещё не подтверждённое поведение. Архив исходников не содержит полноценной Git-истории: точный HEAD исходников по нему не установлен. Новые измерения не выполнены в ходе этой реорганизации документации. Сводки ниже основаны на ранее переданных отчётах владельца/Сема/Astra и статическом осмотре дерева; это не независимый повтор тестов.

## 1. Версии и кандидаты

| Срез | Статус |
|---|---|
| `alpha3-pre`, `7e1afb464649c222f914185b19240b11d277fd4d` | Опубликованный приватный pre-release 14.2.9, Windows/Linux |
| Alpha 4, `25d56d0` | Отдельный локальный Windows-кандидат 14.2.9; приёмка физики не завершена |
| `feature/scpsl-15.0-migration` | Ветка миграции, не считать автоматически слитой с night-worktree |
| `7df372c831f3e903ba7388e2e356e1cf9187a6cb` | Последний сообщённый собранный Windows-кандидат Alpha 5; offline smoke, 120 TPS, реальные данные 15.0 |
| `0b857e9` | Документация предыдущего интеграционного отчёта, не SHA бинарника |
| `07457c4` | Изолированная диагностика Abandoned SCP-953; не gameplay-фикс |
| `2b0bdd1` | Изолированный срез Oracle/locker: настоящие 600 кадров 15.0 |
| `021d2738b501112b0884573072089888083f5fa0` | Последний переданный проверенный изолированный срез Astra; не релиз и не полный workspace |

Windows-кандидат `7df372c`: SHA-256 `c52854e92b11ea85b8635fffd93c9d1f2203dfe3fe0c2595444955e536a75ba5` (из отчёта, бинарник здесь не перепроверялся). В отчёте путь `D:\SLRusted-Phase2-night-20261210\alpha5-server-artifacts-20261211`, ветка `night/alpha5-phase2-server-20261211`. Linux-кандидат этой ревизии не построен. Текущий Cargo manifest архива: `0.1.0-alpha.4`; схема: `15.0.0`, 124 сообщения, 155 behaviours; world manifest: Unity `6000.4.11f1`. Это не доказательство SHA или полного паритета.

## 2. Главные открытые блокеры

| Задача | Состояние / критерий закрытия |
|---|---|
| SCP-953, Abandoned → уход атакующего → новый наблюдатель | OPEN. Сохранить независимый жизненный цикл симулятора и фактическую замороженную root-позу с waypoint-relative rotation. Новый наблюдатель должен получить один корректный снимок с serial симулятора, не serial ragdoll. Проверить реальные отключения и различающиеся serial. |
| SCP-018 / Unity 6000.4 | OPEN, частично исправлено 2026-12-28. Восемь бросков записаны на оригинальном сервере 15.0 (seed 424242, по 10 с). Шаг активации совпадает 8/8 (раньше ball активировался при касании, а не при speculative contact). Из 429 записанных casts заметно расходились три; два из них из-за стекла `GLASS (6)` нулевой толщины, которое отбрасывалось из физики (исправлено), третий на ребре `Gate Raycaster (1)` (6 мм, открыто). Остаётся: малые ошибки скорости после активации (до 0.05 м/с при двух контактах сразу) и нормалей на рёбрах mesh растут с каждым отскоком; 6 из 8 траекторий расходятся более чем на 0.5 м через 3–9 с. Записи хранятся вне репозитория. На клиенте не проверено. |
| Полный strict workspace и release replay | OPEN. Первый полный прогон не зелёный, последующие выборочные тесты не заменяют его. Недостающие oracle fixtures нельзя заменить старыми или Rust-выходом. |
| Oracle 15.0 | Частично. Extended, items, map, размещение объектов и locker curves получены по отчёту; role spawn, elevator, decontamination остаются открыты. Проверить физическое наличие обязательных файлов в реальном data root. |
| Original-client 15.0 | OPEN. Камера/интро SCP-953, appearance/audio, ragdoll, late join, Surface/ChaosCar, физика и взаимодействия — отдельно. Ориентир доступности: 13 декабря по владельцу, не подтверждение фактического запуска. |
| Linux | OPEN. Нужен нативный кандидат и строгая проверка на той же ревизии; не переименовывать старый бинарник. |

### SCP-953: последняя нативная диагностика (11 декабря)

Dedicated `15.0.0-public-beta-early` и тестовый наблюдатель завершились с кодом 0. Записано 180 последовательных FixedUpdate для 11 тел (позиции, вращения, скорости); `DraggedAlive → Abandoned` между тиками 24–25. Тело продолжает двигаться после ухода атакующего; после freeze получен один payload, совпавший с серверной записью. Rust: 11 PASS / 1 FAIL, новый наблюдатель после отключения атакующего получил 0 вместо 1. Это подтверждает дефект, не исправление. В последнем замере удалялся манекен, не реальный игрок; оба serial оказались равны 1. Не использовать этот прогон для доказательства корректности distinct serial или настоящего disconnect. Сырые дампы остаются локально у владельца.

### SCP-018 и обычные pickups

Alpha 4: исправлены порядок вычисления contact-offset, локальная контактная модель handoff, нормализация и отражение, Hybrid sweep и edge distance, многоконтактный handoff. На 14.2.9 улучшены некоторые траектории; четыре поздние записи всё ещё расходились примерно на 10–12 м. Ряд правил (например порядок контактов по instance ID) эмпирический, а не доказанный универсальный алгоритм PhysX. Обычные drops: исправлены frame velocity вместо устаревшей скорости, pitch, угловой предел и энергетический сон, pre-contact free fall. Не считать скольжение и первую реакцию keycard закрытыми только по серверным тестам. 15.0 требует отдельного измерения backend; перенос C# алгоритма сам по себе не доказывает физический паритет.

## 3. Реализация по подсистемам

| Область | Что имеется | Граница уверенности |
|---|---|---|
| Transport / Mirror | LiteNetLib 13, batching, codecs, World, spawn/observer/ownership, schema-driven ids | Interop 15.0 в обе стороны по отчёту; не полный stock-client протокол |
| Auth / Central | Preauth, signed tokens, key refresh, authenticator, global restrictions, listing | Сравнение 15.0 endpoints/ключевого формата, локальные фикстуры; каталог и политика требуют проверки; production authorization не установлена |
| Data / map | schema, identities, world/mapgen, items, roles, disguises, colliders, hitboxes, elevator/locker/seasonal data | Версионные файлы нельзя смешивать; текущий архив не содержит полного oracle корпуса |
| FPC | owner motor, movement, waypoints, role yaw/pitch, collision | 14.2.9 движение 9/9 owner PASS; Gate A и выход пассажира 15.0 прошли адресные серверные тесты на изолированной интеграции |
| Facility | doors, lockers, elevators, warhead, decontamination, escape, Tesla, chopper, seasonal | Gate A/rotated passenger проверены отдельно; реальные 15.0 elevator/decontamination traces нужны; клиентские визуалы не подтверждены |
| Weapons/items | inventory, firearms, SCP-127, shotgun, Logicer, Jailbird, disruptor, 914 и effects | Alpha 3 владелец принял ряд сценариев; последний shotgun transition и 15.0 совместимость отдельно |
| SCP roles | существующие роли, 953 abilities/disguise/grapple, 173 viewer lifecycle | 953 terminal late join открыт; камера/аудио/интро требуют клиента |
| ChaosCar | relay/position override, settings bool + 3 LE floats (13 bytes), recipients | 2 целевых теста, active third-client case; не полноценная клиентская приёмка |
| Admin/config | RA, flags, list files, query, logs, reload, SSS/AdminToys | Наличие кода не означает все команды и все настройки 15.0 проверены |
| Physics | BVH queries, Rapier, локальные compatibility paths, collisions | SCP-018, обычные drops, ragdoll edge cases и новые native traces остаются открыты |
| SLForge | optional CLR, C ABI 2 + negotiated Player/Gameplay/World V1 (49 функций, 15 записей), SDK-фасады с namespace по фичам, generated GameTables, EventBus, managed lifecycle (Prepare/reactivate без отката состояния), plugin commands с permission-гейтом, broadcast | Частичный Game API (нет typed BeforeDamage, firearm reload-actions, Hint/CASSIE, dynamic Rust loader); работа по прямому поручению владельца на `codex/slforge-plugin-api`; общий lifecycle двух языков не завершён |
| Runtime | owner-thread, sequential default, opt-in workers, telemetry | Старые performance measurements относятся к своим profiles/SHAs; не обещать текущий выигрыш без замера |

## 4. Проверки: не суммировать разные прогоны

- Phase 1: сообщено 620/620 sl-game lib, 119/119 sl-physics, strict Clippy/fmt, loopback ECDSA/LiteNetLib, offline запуск (347 templates, 118 rooms). Не текущий полный workspace.
- `79fff9a` и последующие Astra: RA/pitch/953 исправления; сообщено 664 PASS, 0 FAIL для своего среза. Gate A ещё оставался до последующей интеграции.
- `79c51ad`: 6 целевых тестов (overlap, Gate A, 953 yaw/observer), отдельная ветка; затем перенесено в `3fcbbc3` по отчёту.
- `7df372c` интеграция: 16 различных целевых сценариев, strict Clippy/fmt, Windows offline smoke. Первый полный workspace на `f60e470`: 2185 passed / 11 failed / 4 ignored; 41 строка skip/fixture warnings, не 41 доказанный отдельный тест. Девять падений исправлены и перепроверены адресно. Второго полного прогона не было. Gate A PASS в конкретном passenger/return-trip сценарии, не гарантия всех дверей.
- `2b0bdd1`: строгий locker regression на 600 кадрах 15.0 без изменения допусков. Движение предмета внутри отдельно не подтверждено.
- `021d273`: 743 разных целевых теста, один ручной benchmark не запускался; strict Clippy/fmt, compile-only slrusted/test programs. Сезонная проверка теперь падает без обязательной фикстуры в strict, проходит с настоящими данными. Не новый release exe и не full workspace.
- Последняя SCP-953 диагностика: 11/1, blocker воспроизведён. Локальные файлы не приложены к этому архиву.
- Ветка `feature/alpha5-scp096-scp106-parity` от `d99c2e7` (данные 15.0, Windows, `--jobs 2`, общий target `D:\SLRusted-alpha3\target`): завершён срез SCP-096/106 — параметры обнаружения лица и rage-таймеры 15.0, jump speed 3.7/7.7 через экстрактор, Charge как ориентированный бокс (`DamageBox`, extents 0.5/0.9/1.0, offset 0/0/0.5; mesh-коллайдеры дверей/стёкол отсекаются SAT по bounds), LOS окон по `BreakableGlass.CenterOfMass`, TryNotToCry по сохранённой claimed-позе, состояние 096 новому наблюдателю; SCP-106 — восстановленный байт в sinkhole RPC, отфильтрованный индекс vigor-способности и emerge 1.0 с, boost x1.175, StalkVisibility (0.08 с, урон по недостающему HP), Atlas без клиентского порога 0.25 и без containment gates, пока не unlocked, последняя-жертва ветка только в начавшемся раунде, `pd_exit_count=0` без выходов. Прогоны этого среза: sl-game lib 640 PASS / 1 ignored, sl-physics 121 PASS, интеграционные scp096 12 PASS и scp106 16 PASS, scp079 17 PASS; полный workspace (fail-fast): 2013 PASS / 1 FAIL / 3 ignored в 170 бинарях, единственное падение — пре-существующее `sl-proto` templates (24 vs 25 behaviours в identities этого worktree), slrusted `server_ops` дополнительно падает на пре-существующем preauth 14.2.9 в тестовом хелпере. После среза `ae7184f` выполнены два круга независимого ревью (12 + 8 субагентов; gameplay-фиксы `282dfd7` и `7a8dd69`, регрессионные тесты `74abc5b`): LOS 096 переведён на `CenterOfMass` конкретных хитбоксов с анимированной позой и масштабом хаба и backtrack-claims жертв/владельца; Charge против mesh-коллайдеров проверяется точным triangle-vs-OBB по текущей позе панели; SCP-106 проходит сквозь passable-двери и box-glass точечно по инстансам (включая group-0 панели чекпоинтов) с детектами вдоль зажатого frameMove и `ServerSpawnForAllDoor` при exact=0; backtrack bounds соответствуют `MovementTracer` (15 сэмплов × 0.08 с, квантование окна, без сброса при телепортах) с forecast по скорости мотора; submerged-106 неуязвим к firearm/Tesla/explosion/MicroHID (и SCP-018 в сталке); spawn-protect повторяет безусловный отказ `DealDamage` 15.0; LastHumanTracker — командный снапшот только в запущенном раунде. Строгий workspace на `7a8dd69` (`SLRUSTED_STRICT_FIXTURES=1`, `--no-fail-fast`): 2216 passed / 2 failed / 4 ignored; оба падения — окружение, не код (`SL_MANAGED` не задан для preflight; oracle-фикстура experimental-locker отсутствует в этом worktree) — с корректным окружением оба теста проходят отдельно. После тестового коммита `74abc5b` адресные прогоны: sl-game lib 649 PASS / 1 ignored, sl-physics 124 PASS, scp106 20 PASS, pit_death 6 PASS, elevator_physics 14 PASS, scp079 17 PASS, doors-mapgeo 10 PASS; workspace clippy `-D warnings` и `cargo fmt --check` чисты на `7a8dd69`. Клиентская приёмка 096/106 не выполнена (см. CLIENT_QA_REQUIRED). Оставшиеся приближения: AntiWallclip-сдвиг модели не моделируется в центрах хитбоксов; enraged-масштаб хитбоксов 096 ×1.5 и submerge-оффсет модели 106 экстрактором не извлекаются; темнота для NV-scope не моделируется (только оружейный фонарь и disruptor ADS); pooled-перенос charge/post-rage cooldowns 096 не реплицируется (задокументирован в коде); orb SyncVar'ы LastHumanTracker не реплицируются (только серверный снапшот для capture); landline-исключение голосового sinkhole отсутствует; `_openOnPrying`/`_preventedRoles`/`PryPositions` не извлекаются (латентно); вселенная atlas-коннекторов приближает `RoomCullingConnection.AllInstances` всеми извлечёнными коннекторами.

### Ветка `feature/alpha5-scp096-scp106-parity`: девять расхождений SCP-096/SCP-106 и Landline (HEAD `d5f476a`)

Продолжение среза после `ae7184f`: `97ac542` (enraged capsule), `064dc65` (AntiWallclip/submerge), `112dbff` (pooled 096), `3cc44de` (LastHumanTracker), `00413c4` (RCC-гейты), `622330a` (NV-scope), `4bee5eb` (PryGate), `e7ecd20` (верификационный пакет по итогам двух независимых ревью), `497e2c7`+`8e23555` (Landline), `d5f476a` (ревью Landline). Все коммиты локальные, push не делался.

| # | Расхождение | Статус | Доказательство |
|---|---|---|---|
| 1 | Enraged SCP-096: капсулы хитбоксов ×1.5 (`HitboxRageMultiplier`) | FIXED (server) | `97ac542`; unit-тест масштаба капсул в `hitboxes.rs` |
| 2 | SCP-106: модель тонет по кривым submerge/appear (`Scp106Model`) | FIXED (server); визуал — CLIENT QA | `064dc65` + scale-проброс в нескейленные пути `e7ecd20`; тесты различных кривых и scaled root offset |
| 3 | SCP-953: AntiWallclip-сдвиг модели (`AntiWallclipSubcontroller`) | FIXED (server); визуал — CLIENT QA | `064dc65` + триггер-маска/пауза в дизгизе/noclip-easing в `e7ecd20`; тест математики subcontroller |
| 4 | SCP-096 pooled-состояние между жизнями (charge cooldown/duration, post-rage, сторона slap) | FIXED | `112dbff` + `take()`-консум в `e7ecd20`; unit-тест pooled round-trip |
| 5 | LastHumanTracker: orb SyncVars не публиковались | FIXED | `3cc44de` + Filmmaker/Destroyed и полнота пары в `e7ecd20`; byte-тесты |
| 6 | Atlas/pocket: кандидаты только при валидном `RoomLink` (RCC + ровно 2 комнаты + обе CullableRoom) | FIXED | `00413c4` + door/grid-пробы и `RegisterCoords` (additional cells, NotAlignedWithGrid) в `e7ecd20` |
| 7 | Night-vision scope: свет только при включённом бите кода и ADS > 0.6 | FIXED | `622330a` + boundary/disabled-bit тесты в `e7ecd20` |
| 8 | Landline отсутствовала полностью | FIXED (server); playback/дисплеи/overcon — CLIENT QA | `497e2c7`, `8e23555`, `d5f476a`; интеграционный тест звонка и голосового исключения. Покрытие: стейт-машина (DialingOut→Ringing всем→InCall, LineBusy 15 с, cooldown 6.5 с, auto-hangup 5 с, каскад survivor только для ровно двух), `SelfReportMessage`/`ValidatePlayer` (InCall + голосовая роль + audible 10 м + кривая громкости), `LandlineSyncMessage` (гистерезис кода ≥3, removal −128, replay late-join), FPC-interact (2.42×1.4), именование NATO-суффиксами, SCP-079 ability (валидация камеры, CurPhone RPC, сброс при смене камеры), голосовое исключение только по membership (канал не меняется; SCP-106 как спикер не передаёт, как слушатель получает байпас). Отклонения от ваниллы осознанные: серверный интервал приёма switch 0.10 с (у ваниллы лимитера нет), строгая длина payload, спектатор-семейство не регистрируется (на dedicated ванилла их фактически не регистрирует — серверная позиция камеры спектатора не существует, а позиция смерти заперла бы звонок навсегда) |
| 9 | PryableDoor: `_openOnPrying`, `_preventedRoles`, `PryPositions` | FIXED | `4bee5eb` + `anim_pending`-гейт, prevented в snapshot/deferred и негативные тесты в `e7ecd20` |

Landline-ревью: три независимых read-only агента (стейт-машина/протокол, голос, безопасность/lifecycle/tests) + пять верификационных по девяти пунктам до этого. Критических/высоких дефектов нет; подтверждённые находки исправлены в `e7ecd20`/`d5f476a` (M1/M2 SCP-079, тойс-камеры, последовательные переходы, spectator-exclusion, 953 disguised send, 079 fallback, дедуп регистрации, fail-fast экстрактора кривой).

Финальные гейты на `d5f476a` (Windows, `--jobs 2`, `SLRUSTED_STRICT_FIXTURES=1`, `SL_MANAGED` = установленный 15.0 Managed, `SLRUSTED_LOCKER_ORACLE` = существующий oracle): `cargo test --locked --workspace --jobs 2 --no-fail-fast` — **2229 passed / 11 failed / 4 ignored** (218 бинарей). Все 11 падений — окружение/происхождение фикстур, не код среза: preflight (нет `data/research/*` и replay-записи sl-bot в этом worktree), 3 sl-bot (release exe поднялся, но preauth/offline-челленджа нет — предсуществующая проблема тестового хелпера), 3 oracle-сравнения (дампы подсобраны из соседнего 15.0 worktree и не совпадают с экстрактами этой ветки: rooms/player/items), 4 SLForge managed (DLL из основного чекаута дают `unsupported managed ABI version` для этой ветки). Без подсобранных oracle/SLForge-окружений эти тесты скипаются как раньше (baseline `8e23555`: 2045 passed / 1 preflight / 3 ignored до fail-fast остановки). Workspace clippy (`-D warnings`), `cargo fmt --all -- --check` и `git diff --check` — чистые на `d5f476a`. Полный vanilla parity не заявляется: клиентский рендер (дисплеи телефонов, playback-дубль, overcon), фламинго-голос (предсуществующий пробел `VoiceRole`, не landline-специфичен), 1576 send-конверсия upstream и parent-identity ссылки телефонов требуют оригинального клиента (см. CLIENT_QA_REQUIRED) или отдельных задач.

## 5. Историческая owner QA (14.2.9)

Alpha 3: movement 9/9, SCP-127 и проверенные automatic weapons/Logicer; ragdoll regression улучшена, редкий launch не исключён. Alpha 4: EWL online late join/reconnect, Jailbird и 3-X прошли отдельную приёмку после binding/assignment исправлений. В более позднем retake 11/14 PASS, keycard/weapon drop и SCP-018 FAIL. Последующие fixes не имеют подтверждённой здесь клиентской приёмки. Не переносить эти PASS на 15.0 автоматически и не повторять старые замеры без причины.

## 6. Ограничения этого документационного среза

Содержимое RAR осмотрено локально: дерево, манифесты, ключевые исходники, схемы, документация и ссылки из кода. Полный semantic review каждой функции не проводился. В RAR отсутствует `fuzz`, хотя Cargo workspace его требует; `.git` — указатель на внешний Windows worktree, не репозиторий. Приватные данные и build artifacts нельзя считать релизным пакетом. Изменения документации не исправляют gameplay и не закрывают Phase 2. Никаких новых тестов/сборок не заявляется.

Дальше: [PLAN](PLAN.md), [owner QA](CLIENT_QA_REQUIRED.md). Историю и оригинальные отчёты см. [History](docs/HISTORY.md).

## История до Custom Effects: SLForge events expansion — ночная сессия, ветка feature/slforge-events-expansion (HEAD 6cd9e04f + Stage 4 d0057a30)

База: merge codex/alpha5-ds-sync (4fa4bf6) поверх integration e409714. Все коммиты локальные, без push.

- Событий typed: **73** (было 34). Добавлены семейства: генераторы (Started/Engaged/Unlocked/DoorToggled/ActivationStopped), дезактивация (PhaseChanged), TeslaShocked, escape/teleport, pocket (Captured/Escaped/Failed), intercom, SCP-914 (Activated/KnobChanged/CycleCompleted), ThrowableThrown, WarheadCancelled/LeverToggled/PanelUnlocked, inventory (PickedUp/Dropped/Selected/Removed/Use*), firearms (Shot/Attachment/Reload*), двери/лифты/шкафы, раунд/волны/вархед, handcuffs (с причиной снятия), CassieAnnouncementQueued, SpectatingTargetChanged, RadioToggled, voice (ChannelChanged/StartedTransmitting), MuteFlagsChanged, RoundRestartRequested/Restarted, GrenadeExploded, Jailbird (Attacked/Exploded), DryFired, MicroHid (Exploded/WindDown).
- Стабильный реестр `EventKind` 1..73 (Rust + C# зеркало, append-only) для будущих Compatibility-инструментов. Interest-маска расширена до u64 (60 бит занято), ABI managed 20.
- Custom Items (цикл 17:10 №1): единый серверный реестр в Session (тип/владелец/поколение, инстанс = serial + process-unique generation, состояние переживает transfer/death, cleanup через destroy_item_state, unload/reload/restart отклоняют stale handles); C# фасад + Rust Session API, два тестовых плагина через игровую логику (Rust probe-модуль и managed CustomItemsFixture round-trip).
- GameplayApiV1: 66 слотов (+4 readback: warhead IsLocked в снапшоте, scale/gravity/admin-flags/intercom-state геттеры) (+21: warhead ops, elevator send/lock, cassie enqueue/clear/pending, round cancel-ending, intercom state, engage-all-generators, scale/gravity, admin flags, mute flags, disarm/release, drop-by-serial).
- Консоль: `slforge list/info/status/costs/load/enable/reload/unload/disable/drain` (текстовые managed-запросы HostCommandText, ABI 16; текущий managed ABI — 19).
- NativePatch: дизайн на базе существующего PatchRegistry зафиксирован в docs/SLFORGE.md §8.2.1 (managed extension points, без переписывания кода; реализация не начиналась).
- Проверка: каждая группа — целевые тесты + 10 независимых ревьюеров + re-review фиксов. Полный strict workspace на финальном SHA 36bf30d0: 2357 passed / 5 failed / 5 ignored (один suite в прогоне дал stale-бинарь второго агента из общего target — `strict_release_workspace_fixtures`; изолированный повтор с пересборкой зелёный, 5/5). Пять падений — предсуществующие проблемы данных ds-sync, подтверждено на базовой точке 4fa4bf6: effects schema count и oracle layouts чинятся alpha5sync-данными; rappelling/only_primary требуют регенерированных identities с deployment (нет в локальных снапшотах); guard loadout timing падает и на базе. Ночных регрессий в этих тестах нет.
- Bench (SLFORGE_BENCH=1, SDK channel): 0/1/10/100 подписчиков ≈ 30/61/317/973 нс/событие best-rep, 0 аллокаций; staged 1/10 ≈ 107/376 нс. p50/p95/p99 печатаются (квантование таймера 100 нс).
- Не сделано (осознанно): RA-поверхность slforge-команд (только серверная консоль/LocalAdmin stdin), регистрация custom roles (Custom Items и Custom Effects см. выше), NativePatch реализация, Transpiler/Compatibility конвертер, session-level тесты recording-сайтов для части событий (покрыты fixture round-trip + SDK dispatch + prune/unit тесты).

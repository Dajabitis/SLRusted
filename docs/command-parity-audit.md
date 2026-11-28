# Command parity audit — 14.2.9

The installed dedicated-server assembly was checked to be 14.2.9 Release. The registration-level
review is complete: [the full command matrix](commands-full-parity-matrix.md) lists all **151
top-level registrations** (149 distinct names; `overwatch` and `srvcfg` are registered twice) and
**64 nested commands** with their aliases, permissions, original effects, responses, Rust paths
and statuses. Counts: **171 implemented**, **22 partial**, **22 deliberately missing**. The
earlier [Remote Admin inventory](remote-admin-audit.md) lists the 131 RA registrations and the
historical pass; its statuses are not proof of current parity. Per-interface acceptance by an
official client is still outstanding.

## Findings checked against the installed assembly

| Area | Original behaviour | SLRusted state |
|---|---|---|
| `subscribe`, `unsubscribe` (`sub`, `unsub`) | RA and server-console handlers; feeds are `console`, `log`, `all`. Subscribe requires `ServerLogLiveFeed`, and console feed also requires `ServerConsoleCommands`; the server console cannot subscribe to its own console feed. Unsubscribe has no permission check. | Implemented: RA players and query clients hold console and log feeds; `ServerLogs` flush lines and `ServerConsole` output are sent as plain Remote Admin responses, and player subscriptions are dropped on disconnect. The server console tracks its log subscription (its lines already print locally). Query handshake flags, both commands and disconnects now use one shared `FeedSubscriptions` map, so `unsubscribe` removes a handshake subscription and dropped clients cannot keep receiving feeds. |
| Query live server logs and console feed | Subscribed outputs receive formatted `ServerLogs` entries across log modules and console output. | Fixed: flush results and console lines reach Query subscribers through one bounded feed queue; new entries are dropped on overflow with local diagnostics, and clients are disconnected after failed writes. Entries queued at shutdown may be lost. Hot reload rebinds the shared map to a restarted Query server. |
| `visualizecolliders` (`visualisecolliders`, `viscols`) | Requires `FacilityManagement`, a living in-game sender and a current room; toggles networked primitive toys for the room's box colliders. | Not implemented. Earlier documentation incorrectly called this client-only. Exact room collider transforms and toy lifecycle remain to be checked. |
| `audiopooldebug` (`audiopoolingdebug`) | Registered in RA, server and client handlers; invokes Unity audio-pool diagnostics in the process executing it. | Not implemented on the Rust server; there is no Unity audio pool. Client-only execution and server responses still need acceptance checks. |
| `externallookup` | Uses the real Central Server. | Not implemented; additional Central Server calls require the agreement described in [the Central Server audit](central-server-gaps.md). |
| `stripdown` | Inspects live Unity objects and components. | Not implemented; no equivalent Unity runtime exists here. |
| `dummies` | Uses real networked player entities and a dummy connection. | `spawn`, `destroy`, `follow` and `action` use the player prefab, distinct virtual connections and `ID_Dummy`; the action panel exposes supported movement, item and SCP-330 candy actions, plus the prefab-driven `DummyKeyEmulator` keys of firearms, Micro-HID, Jailbird, SCP-1509, coins, keycards and tape. SCP role ability keys and prefab-defined item actions remain incomplete. See [the dummy audit](dummies-audit.md). |
| `wave` | Its children are `debug` (`get`, `gt`, `g`), `forcepause` (`pauseforce`), `list` (`lst`, `ls`, `l`), `set` (`st`, `s`) and `spawn` (`sp`, `fs`, `force`). Each checks `RespawnEvents`. | All five are registered. `debug` reproduces `CreateDebugString`; `set` handles `Pause`, `Timer`, `Tokens`, `Trigger` and `None`/`influence` (relative `+`/`-`, clamps, numeric flags) and synchronizes at once. `spawn <wave> true` performs the immediate `WaveManager.Spawn` path, including `OnWaveSpawned` timer resets and token spending. |
| `elevator` aliases | 14.2.9 registers `lift`, `elev`, `el`, `lt` for `elevator`; aliases resolve before names. | Fixed: the Rust aliases now match the registrations. A regression test checks all four spellings. |
| `executeas`/`runas` | The target's permissions are ANDed with the sender's; non-player senders use `PermissionsHandler.FullPerm`, never `ulong.MaxValue`. | Fixed: players are limited to their own mask; console and Query use `full_perm()`. A regression test covers both senders. |
| Dummy keys and visual item | `DummyKeyEmulator` registers a listener on the first poll of an equipped item; `Inventory.CurItem` drives the observer's third-person item. | Fixed: keys are registered lazily after Equip and cleared on unequip/role change/disconnect; a wire test decodes the `CurItem` delta for an observer with the dummy's serial and item type. |
| `version`, `config open`, `id` | `version` is an alias of `buildinfo` and shadows the separate `VersionCommand`; `config open` is a real subcommand; `id` is in the server-console registration order. | `buildinfo`/`v`/`ver`/`version` is ported and `VersionCommand` is intentionally absent. `config open` and `id` are registered nowhere in SLRusted and are documented as gaps, not faked. |
| Facility commands | Parent and nested commands depend on game state and permissions. | Existing handlers need a complete original-code and integration review. |

The Query feed regression is covered by the bounded-queue unit test and a real-binary test
which subscribes over the encrypted Query protocol, changes a server setting and checks the
formatted administrative log entry. The shared-map regression also checks that `unsubscribe`
stops a handshake feed, that the other feed keeps working and that disconnect clears both.
Official-client testing remains for the owner.

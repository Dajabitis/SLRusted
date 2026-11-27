# Command parity audit — 14.2.9

This audit is in progress. The installed dedicated-server assembly was checked to be
14.2.9 Release. The earlier [Remote Admin inventory](remote-admin-audit.md) lists 131
top-level registrations, aliases, permissions and historical implementation statuses; those
statuses are not proof of current parity. The console/client registries, nested commands,
side effects, message formats and per-interface acceptance still require a complete review.

## Findings checked against the installed assembly

| Area | Original behaviour | SLRusted state |
|---|---|---|
| `subscribe`, `unsubscribe` (`sub`, `unsub`) | RA and server-console handlers; feeds are `console`, `log`, `all`. Subscribe requires `ServerLogLiveFeed`, and console feed also requires `ServerConsoleCommands`; the server console cannot subscribe to its own console feed. Unsubscribe has no permission check. | Implemented: RA players and query clients hold console and log feeds; `ServerLogs` flush lines and `ServerConsole` output are sent as plain Remote Admin responses, and player subscriptions are dropped on disconnect. The server console tracks its log subscription (its lines already print locally). Query handshake subscriptions remain separate. |
| Query live server logs | Subscribed outputs receive formatted `ServerLogs` entries across log modules. | Fixed: flush results reach Query subscribers; the bounded feed queue drops new entries on overflow, reports the drop locally and disconnects clients after failed writes. Entries queued at shutdown may be lost. |
| `visualizecolliders` (`visualisecolliders`, `viscols`) | Requires `FacilityManagement`, a living in-game sender and a current room; toggles networked primitive toys for the room's box colliders. | Not implemented. Earlier documentation incorrectly called this client-only. Exact room collider transforms and toy lifecycle remain to be checked. |
| `audiopooldebug` (`audiopoolingdebug`) | Registered in RA, server and client handlers; invokes Unity audio-pool diagnostics in the process executing it. | Not implemented on the Rust server; there is no Unity audio pool. Client-only execution and server responses still need acceptance checks. |
| `externallookup` | Uses the real Central Server. | Not implemented; additional Central Server calls require the agreement described in [the Central Server audit](central-server-gaps.md). |
| `stripdown` | Inspects live Unity objects and components. | Not implemented; no equivalent Unity runtime exists here. |
| `dummies` | Uses real networked player entities and a dummy connection. | `spawn`, `destroy`, `follow` and `action` use the player prefab, distinct virtual connections and `ID_Dummy`; the action panel exposes supported movement, item and SCP-330 candy actions, plus the prefab-driven `DummyKeyEmulator` keys of firearms, Micro-HID, Jailbird, SCP-1509, coins, keycards and tape. SCP role ability keys and prefab-defined item actions remain incomplete. See [the dummy audit](dummies-audit.md). |
| `wave` | Its children are `debug` (`get`, `gt`, `g`), `forcepause` (`pauseforce`), `list` (`lst`, `ls`, `l`), `set` (`st`, `s`) and `spawn` (`sp`, `fs`, `force`). Each checks `RespawnEvents`. | All five are registered. `debug` reproduces `CreateDebugString`; `set` handles `Pause`, `Timer`, `Tokens`, `Trigger` and `None`/`influence` (relative `+`/`-`, clamps, numeric flags) and synchronizes at once. `spawn <wave> true` performs the immediate `WaveManager.Spawn` path, including `OnWaveSpawned` timer resets and token spending. |
| Facility commands | Parent and nested commands depend on game state and permissions. | Existing handlers need a complete original-code and integration review. |

The Query feed regression is covered by the bounded-queue unit test and a real-binary test
which subscribes over the encrypted Query protocol, changes a server setting and checks the
formatted administrative log entry. Official-client testing remains for the owner.

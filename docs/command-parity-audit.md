# Command parity audit — 14.2.9

This audit is in progress. The installed dedicated-server assembly was checked to be
14.2.9 Release. The earlier [Remote Admin inventory](remote-admin-audit.md) lists 131
top-level registrations, aliases, permissions and historical implementation statuses; those
statuses are not proof of current parity. The console/client registries, nested commands,
side effects, message formats and per-interface acceptance still require a complete review.

## Findings checked against the installed assembly

| Area | Original behaviour | SLRusted state |
|---|---|---|
| `subscribe`, `unsubscribe` (`sub`, `unsub`) | RA and server-console handlers; feeds are `console`, `log`, `all`. Subscribe requires `ServerLogLiveFeed`, and console feed also requires `ServerConsoleCommands`; the server console cannot subscribe to its own console feed. | Commands not yet implemented. Query handshake subscriptions are separate and supported. |
| Query live server logs | Subscribed outputs receive formatted `ServerLogs` entries across log modules. | Fixed: flush results reach Query subscribers; the bounded feed queue drops new entries on overflow, reports the drop locally and disconnects clients after failed writes. Entries queued at shutdown may be lost. |
| `visualizecolliders` (`visualisecolliders`, `viscols`) | Requires `FacilityManagement`, a living in-game sender and a current room; toggles networked primitive toys for the room's box colliders. | Not implemented. Earlier documentation incorrectly called this client-only. Exact room collider transforms and toy lifecycle remain to be checked. |
| `audiopooldebug` (`audiopoolingdebug`) | Registered in RA, server and client handlers; invokes Unity audio-pool diagnostics in the process executing it. | Not implemented on the Rust server; there is no Unity audio pool. Client-only execution and server responses still need acceptance checks. |
| `externallookup` | Uses the real Central Server. | Not implemented; additional Central Server calls require the agreement described in [the Central Server audit](central-server-gaps.md). |
| `stripdown` | Inspects live Unity objects and components. | Not implemented; no equivalent Unity runtime exists here. |
| `dummies` | Uses real networked player entities and a dummy connection. | `spawn`, `destroy`, `follow` and a subset of `action` use the player prefab, distinct virtual connections and `ID_Dummy`; the action panel exposes the supported movement and item actions. Item-specific and SCP ability actions remain incomplete. See [the dummy audit](dummies-audit.md). |
| `wave` | Its children are `debug` (`get`, `gt`, `g`), `forcepause` (`pauseforce`), `list` (`lst`, `ls`, `l`), `set` (`st`, `s`) and `spawn` (`sp`, `fs`, `force`). Each checks `RespawnEvents`. | `list`, `forcepause` and `spawn` are registered. `forcepause` changes and synchronizes the timer; `set`, `debug` and immediate force spawn remain unimplemented. |
| Facility commands | Parent and nested commands depend on game state and permissions. | Existing handlers need a complete original-code and integration review. |

The Query feed regression is covered by the bounded-queue unit test and a real-binary test
which subscribes over the encrypted Query protocol, changes a server setting and checks the
formatted administrative log entry. Official-client testing remains for the owner.

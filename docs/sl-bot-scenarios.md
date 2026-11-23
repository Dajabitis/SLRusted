# sl-bot and scenarios

`tools/sl-bot` is a protocol-level test client for SLRusted plus a scenario engine and a bounded
load driver. It speaks the game's LiteNetLib/Mirror protocol using the workspace libraries
(`litenet`, `mirror-proto`, `sl-proto`, `sl-game`), so it exercises the same wire paths a real
client does — without rendering, client physics or animation.

## Modes

```sh
sl-bot run    --data DIR [--binary PATH] [--report DIR] SCENARIO.toml...
sl-bot join   --data DIR [--seed N] [--nick NAME] [--seconds N] [--server ADDR]
sl-bot load   --data DIR [--clients N] [--seconds N] [--seed N] [--churn] [--restart] [--report DIR]
```

- **run** starts a private offline server per scenario (fixed seed, temp config and app folder),
  executes the steps, writes a JSON report, and always cleans up (quit, then kill as a backstop).
- **join** connects one bot and prints its state; useful for manual probing.
- **load** joins N clients, starts the round, then holds a steady-state window with optional
  reconnect churn (`--churn`), role cycling and round restarts (`--restart`).

## What the bot does

- Preauthentication challenge, then the real connect request (offline mode).
- Mirror handshake: Scene + Seed → Ready + AddPlayer; re-readies after a fast restart.
- Decodes Spawn/Despawn/EntityState against the extracted schema (SyncVars, SyncLists, the
  always-present list delta mask, RagdollData), tracks role sync, stats (HP/AHP/HS/stamina),
  inventory (`TargetRefreshItems`), search promises and SSS packs.
- Sends the supported client messages: nickname, FPC movement, select/drop/confirm-acquisition,
  door/locker/elevator interaction (`CmdServerInteract`), search requests, SSS responses,
  spectate target, and the offline RA password login (sets up the encrypted channel).
- Records a ring of the last network events for failure snapshots; `capture` can record raw
  batches for protocol-replay.

## Authentication note

The bot joins through the server's **offline mode** and, when a scenario needs Remote Admin
permissions, through the game's **offline RA password login** (`override_password` in
`config_remoteadmin.txt`, set by `[server] ra_password`). Both are the server's supported
local-testing mechanisms. This is **not** production authentication and never talks to the
Central Server.

## Scenario format

TOML. Top level: `name`, `seed` (default 12345), `timeout` (whole-scenario seconds), optional
`[server]` (`slots`, `settings` extra TOML, `ra_password`). Then `[[steps]]`, each with `do`
(the action), optional `bot` (index, default 0), `timeout`, `retry` (transient waits only), and
action parameters.

### Actions

| Action | Parameters | Effect |
|---|---|---|
| `join` / `late_join` | `nick` | Connect a bot, complete the handshake, set nick |
| `reconnect` | `nick` | Drop and rejoin the bot |
| `disconnect` | | Drop the bot |
| `console` | `line` | Send a console line (`/...` = Remote Admin) |
| `wait_log` | `contains` | Wait for a server log substring |
| `sleep` | `seconds` | Wait, polling bots |
| `forceclass` | `role` | `/forceclass` and wait for the role sync |
| `wait_role` | `role` | Wait until the bot's role matches |
| `tp` | `x,y,z` | Console teleport, wait for the position override |
| `tp_to_object` | `net_id` | Teleport next to a spawned object |
| `interact` | `net_id`, `collider` | `CmdServerInteract` |
| `open_door` | | Find the nearest door, teleport to its button, open it, wait for TargetState |
| `give` | `item` | `/give` and wait for the item in inventory |
| `select` / `drop` | `item`, `throw` | Select / drop an inventory item |
| `pickup` | | Teleport to the nearest floor pickup and collect it via the search protocol |
| `effect` | `name`, `intensity`, `duration` | `/effect` |
| `kill` | | `/kill`, wait for spectator |
| `spectate` | `target_bot` | Select a spectating target |
| `restart` / `wait_restarted` | | `roundrestart` / wait for the fresh scene + player |
| `ra_login` | `password` | Offline RA password login |
| `sss_example` | `index` | Activate an SSS example |
| `sss_respond_null` | `label` | Answer a plaintext setting with null (the SSS regression) |
| `fpc` | `state` | Send an FPC movement message |
| `assert` | `check`, ... | See below |

### Assertions (`do = "assert"`)

`connected`, `role` (`role`), `health`/`hume_shield`/`hume_shield_max`/`stamina`
(`op` = eq/lt/le/gt/ge, `value`), `seed` (`value`), `inventory_has`/`inventory_lacks` (`item`),
`door_open` (`net_id`, `open`), `object_exists`/`object_gone` (`net_id`), `objects_min` (`value`),
`no_undecodable`, `event_seen` (`kind`), `no_stale_objects`.

Item names are the game's `ItemType` members (`Medkit`, `KeycardGuard`, `GunFSP9`, ...) or numbers.
Role names use `sl_game::roles::parse_role` (`ClassD`, `Scp939`, `NtfPrivate`, ...).

## Bundled scenarios

| File | Covers |
|---|---|
| `join-and-role.toml` | Join, seed, object count, round start, Class-D role, health |
| `door-damage-restart.toml` | Door open, ticking damage, death→spectator, round restart, no stale state |
| `sss-null-plaintext.toml` | SSS null plaintext acquisition (the General Error regression) |
| `scp-roles-door-damage.toml` | 049-2/939/106 role changes, door interaction, damage |
| `pickup-drop.toml` | Floor pickup via search, give/drop inventory consistency |
| `late-join-reconnect.toml` | Late join mid-round, reconnect, world snapshot |

All six pass against a local offline server with the extracted data.

## Reports

`--report DIR` writes `<scenario>.json`: per-step ok/attempts/duration, and on failure the failing
step, the executed step sequence (minimal reproducer), the bot's last network events and the
server log tail. Load runs write `load-<N>.json` with joins/reconnects/restarts/role changes,
alive count, object growth and any unexpected disconnects.

## Environment

- `SLBOT_DECODE_TRACE=1` — verbose decoder tracing on the bot.
- `SLRUSTED_SSS_TRACE=1` — forwarded to the server for SSS tracing.
- `SLBOT_KEEP_SERVER_DIR=1` — keep the temp server folder for inspection.
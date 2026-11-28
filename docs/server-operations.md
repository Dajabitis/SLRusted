# Server operations: configs, hot reload, query, translations, reliability

This page documents the server-operations infrastructure added on `feat/server-ops`
(agent #10). It complements the [README](../README.md) (running the server) and
[STATUS.md](../STATUS.md) (feature checklist). The Central Server audit is separate:
[central-server-gaps.md](central-server-gaps.md).

## Configuration sources and precedence

Four sources, highest priority first:

1. **Command line** — SLRusted flags (`--config`, `--bind`, `--port`, `--slots`,
   `--tickrate`, `--data`, `--seed`, `--title`, `--offline`) and the official server
   arguments LocalAdmin passes (`-port<port>`, `-appdatapath`, `-configpath`,
   `-disableconfigvalidation`, `-console<port>`, `-heartbeat`, ...). The official
   flags stay in force across hot reloads.
2. **`slrusted.toml`** — only the sections the file actually contains. A section present
   in the TOML wins over the same settings in the game file. New installations receive
   commented examples. An exact, untouched template from older releases is treated as
   defaults without rewriting it; edited files keep their existing section precedence.
3. **`config/<port>/config_gameplay.txt`** — the game's own file, in the app folder
   (`admin.app_folder`, default `%APPDATA%/SCP Secret Laboratory` on Windows). Created from the installation's
   `ConfigTemplates/config_gameplay.template.txt` on first start when that directory exists
   next to the binary (`ConfigFile.GetConfigPath`); an existing file is never rewritten.
   Without the template directory the game runs on its getter defaults, exactly like the
   original. `-configpath <dir>` overrides the per-port directory
   (`FileManager.SetConfigFolder`); the directory must exist.
4. **The original getter defaults** — every key is read with the default the 14.2.9 C#
   passes (verified against `Assembly-CSharp`), including the clamps
   (`auto_round_restart_time` 5..1000, rate-limit windows ≥ 1, reply-mode challenge secret
   length 0, `map_seed` −1 = random).

Keys SLRusted has not ported are parsed and reported once per load
(`config_gameplay.txt: not ported yet, ignored: ...`), unknown keys are reported as unknown,
and values a typed getter cannot parse fall back to the default and are reported. Nothing is
silently accepted. `enable_crypto_debug` is refused outright.

Startup and reload report the effective server name, player-list title, slots, tickrate,
friendly fire, lobby wait, round-restart wait and map seed, with their source and any ignored
game-config value. `config value` reports these effective values; other keys show the raw game
file value with a precedence warning. Names suggesting credentials are refused by that command.
The configured map seed applies when the next map is generated, not to the current map.

The app folder is selected by `-appdatapath`, then an explicit TOML `admin.app_folder`, then
`hoster_policy.txt` (`gamedir_for_configs: true` selects the local `AppData` folder), then the
default. The policy is searched in the working directory first and the default app folder
second. The startup log shows the chosen path and source. `-configpath` also selects the
Remote Admin and per-port list directory, while shared files follow `config_sharing.txt`.

### Config sharing

`config/<port>/config_sharing.txt` (created with the game's default values on first start)
moves administrative files into shared `config/<group>/` folders:
`bans`, `mutes`, `whitelist`, `reserved_slots`, `groups`, `groups_members`
(`gameplay_database` is parsed but unused). `disable` (the default) keeps the file per-port.
Groups sharing honours `groups_sharing_mode` (`all` / `opt-in` / `opt-out`) with its lists.
A reload that changes the sharing layout re-points the stores and re-reads them.

### Supported keys

The full list of recognised keys is `sl_config::gameplay::KNOWN_KEYS` (every key the
original reads). The applied subset is `supported()` in the same module; it covers the
server name and player list title, slots, tickrate, bind IP, contact email, seed, team
queue, late join, SCP overflow, lobby timer, stamina, friendly fire, round restart, escape
and custody settings, decontamination, warhead and Deadman Switch, online mode and
authentication timeouts, whitelist, rate limits, bans/broadcasts, idle mode, inventory
limits (`limit_category_*`, `limit_ammo*`), the query settings and the preauth
challenge/rate-limit/proxy keys.

## Hot reload

The binary watches `slrusted.toml`, `config_gameplay.txt` and `config_sharing.txt` by
mtime. Changes are debounced (400 ms quiet plus two stable size checks), so a half-written
file is never loaded. A reload:

1. reads and validates **every** source into a candidate (`sl_config::reload`);
2. on any parse/validation error logs it and keeps the running settings;
3. classifies the difference: **live** settings apply at once, **restart-required** ones
   (`network.bind`, `network.port`, `network.online`, `world.data`, `admin.app_folder`)
   are logged and deferred;
4. applies the live settings: session (lobby timer, stamina of living players, waves,
   Deadman Switch, friendly fire), warhead config (a running countdown keeps its scenario;
   gate locks follow `lock_gates_on_countdown`), idle mode, transport send rate and slot
   count, authentication timeouts, admin data and sharing, query `ReloadConfig` settings,
   and `ServerConfigSynchronizer` (title, friendly fire, inventory limits) to clients.

The map is never regenerated and network sessions are never broken by a reload.
`config reload` (RA/console, permission `ServerConfigs`) triggers the same path.
Enabling `enable_query` through a reload starts the query server (the original reads it at
startup only; this is SLRusted's extension). Query listeners, password and buffer size
changes need a restart, as in the original.

## Query server

`sl-console::query::QueryServer` implements the 14.2.9 binary protocol (AES-GCM under
SHA-256(password), challenge handshake, sequence numbers, timestamps). The binary:

- starts it when `enable_query: true`, on `query_bind_ip1`/`query_bind_ip2` only
  (default `0.0.0.0` and `::` as in the original; set `query_bind_ip1: 127.0.0.1` and
  `query_bind_ip2: default` to keep it local);
- runs its commands on the game loop as `QueryCommandSender` with the client's own
  permissions (`query_permissions` AND the client's request) and kick power
  (`query_kick_power` min the client's);
- forwards console output to subscribed clients and query server-log lines to `ServerLogs`
  and the live feed;
- forwards formatted `ServerLogs` entries from every module to handshake log subscribers;
  feed output has a bounded queue, and overflow drops new lines with a local diagnostic;
- bounds the command queue (1024; a stalled loop disconnects the client), the packet size
  (`query_rx_buffer_size`, ≥ 3072), the client count (`query_clients_limit`, ≥ 1) and the
  silence timeout (`query_timeout_time`, ≥ 500 ms);
- stops with the server on every exit path.

Commands: `query` (list / `kickall`), `disconnect` (query clients), and every RA/console
command the dispatcher knows, with the same permission checks as the console. `quit` asks
query clients for `-y`. `config value` refuses to show `query_administrator_password`.

## Translations

`sl-game::translations` ports `TranslationReader` for the server build, which always reads
`Translations/en` (the client localizes its own UI; network payloads carrying translation
ids are never touched). Rules: literal `\n` expansion, `{..}`/`[..]` placeholders normalized
against the English fallback positions, the `Legancy_Interfaces` rename, BOM-aware reading,
whitespace-only lines falling back to English, missing files leaving the caller's defaults.
`reloadtranslations` (permission `ServerConsoleCommands`) re-reads the files.
`ServerRoles.TranslateGlobalBadge` is available for server-formatted badge text;
`TargetSetHiddenRole` keeps sending the raw badge because the client translates it itself.

## Reliability

- **ServerLogs**: a failed flush keeps the queue for the next pass (the error is returned,
  not swallowed); the queue is bounded at 10 000 entries and dropped entries are counted and
  reported once when the writer recovers.
- **Central Server key refresh**: backoff 30 s doubling to the 6-minute interval on
  failures; the thread notices shutdown through an atomic flag every exit path sets.
- **Round restart**: a failed rebuild tells the players, cleans up and exits with a clear
  error instead of running an empty scene.
- **Query**: bounded queues, packet/client/timeout limits, cleanup on disconnect.
- Background threads are named (`Central Server key refresh`, `Collision world`,
  `Query server`, `Server console input`).

## Tests

- `sl-config`: game defaults, precedence, clamps, invalid/unknown keys, sharing layout,
  atomic reload + rollback, restart-required split, debounce/stable-size watcher.
- `sl-console`: protocol vectors, several clients, oversized packets, silence timeout,
  wrong password, replayed sequence, full server.
- `sl-game`: translations (Cyrillic/BOM, placeholders, fallback, installed files),
  badge translation, inventory limits.
- `sl-auth`: badge token checks and `GlobalPerms` table, authenticator response parsing.
- `slrusted/tests/server_ops.rs`: hot reload during an active round over UDP, query command
  execution and permission enforcement through the real binary (skipped without `data/`).

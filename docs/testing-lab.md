# Testing Lab

Automated testing complex for SLRusted (SCP:SL Dedicated Server 14.2.9 on Rust). This document
is the entry point; the per-tool guides are:

- [sl-bot and scenarios](sl-bot-scenarios.md) — the protocol test client and the scenario engine.
- [Protocol replay](protocol-replay.md) — replaying and comparing wire messages.
- [Fuzz results](fuzz-results.md) — decoder fuzz targets and what they found.

## What is here

| Tool | Path | Purpose |
|---|---|---|
| sl-bot | `tools/sl-bot` | Protocol-level test client + TOML scenario runner + bounded load driver |
| protocol-replay | `tools/protocol-replay` | Replay recorded/synthetic messages, classify exact/semantic/nondeterministic/violation |
| oracle-plugin (extended) | `tools/oracle-plugin` | `SLORACLE_EXTENDED=1` captures spawnpoints, rooms, doors, raycasts, role stats |
| oracle-normalize | `tools/oracle-normalize` | Strict local JSON comparison with explicit field exclusions and float tolerance |
| fuzz | `fuzz` | Property-based decoder fuzzing + offline corpus (proptest; cargo-fuzz when nightly exists) |

## Legal and safety boundaries

- Bots and load run **only against a local, private, offline test server** started by the tools
  themselves. Never against public game servers or the Central Server.
- The bot uses the server's **offline mode** and the game's own **offline RA password login** —
  the supported local-testing mechanisms. It does **not** implement production authentication,
  emulate the Central Server, bypass anti-cheat, or decrypt captured protected traffic.
- Oracle dumps and session recordings contain game-derived data and stay **local** (`data/`,
  `target/`); they are never committed. Only original code and synthetic fixtures are in the repo.
- A protocol test client is **not** a Unity client: no rendering, client-side physics, animation
  or input prediction. 60 bots are not 60 real players; they exercise the server's network and
  gameplay paths, not the client experience.

## Prerequisites

- Extracted data in `data/` (`schema/schema.json`, `world/identities.json`, `world/mapgen.json`,
  `world/roles.json`, `world/colliders.json`). Generate with `tools/schema-extract` and
  `tools/asset-extract` from your own installed server. Tests skip when data is absent.
- A built server: `cargo build --release -p slrusted`.
- The oracle plugin additionally needs the official 14.2.9 Dedicated Server and LabAPI; build it
  with `dotnet build -c Release tools/oracle-plugin -p:SlManaged="<SCPSL_Data/Managed>"`.

## Quick start

```sh
# One scenario against a fresh private server:
cargo run -p sl-bot -- run --data data --report target/sl-bot-reports \
  tools/sl-bot/scenarios/join-and-role.toml

# All regression scenarios:
cargo run -p sl-bot -- run --data data --report target/sl-bot-reports \
  tools/sl-bot/scenarios/*.toml

# Bounded load (local only):
cargo run -p sl-bot -- load --data data --clients 10 --seconds 25 --churn --restart

# Replay a synthetic fixture:
cargo run -p protocol-replay -- replay --data data tools/protocol-replay/fixtures/join-handshake.json

# Fuzz the decoders:
cargo test -p sl-fuzz

# Whole workspace:
cargo test --workspace --no-fail-fast
```

## Reports

Scenario and load runs write structured JSON to `--report DIR` (default: none). A failing
scenario includes the failing step, action sequence and recent event kinds. Parameters, event
contents and logs are excluded because they can contain sensitive values. Reports are local
artifacts under `target/`; use synthetic names and consult the original scenario for parameters.

## Findings handed to other agents

- **Agent #6 (SCP):** `forceclass` to `Scp939` leaves the Hume shield max at the `f32::MIN`
  sentinel — the forced-role path does not initialize the shield controller. Reproduced by
  `tools/sl-bot/scenarios/scp-roles-door-damage.toml` (the scenario asserts health/damage instead
  of a shield that is not set up). No SCP code was changed here.

## What still needs a real Unity client

Graphical acceptance (rendering, animation, client physics, audio, the Remote Admin panel UI,
input prediction) is out of scope for the protocol bot. The scenarios verify the server's wire
behavior and state; the owner's client acceptance remains the source of truth for the player
experience. See `docs/round-validation.md`.

# Protocol replay

`tools/protocol-replay` reproduces allowed reference messages against the local decoders and a
sans-IO Mirror server, and compares outgoing messages with references. It never sends packets to
a live server: replay runs entirely in-process.

## Modes

```sh
protocol-replay replay --data DIR FIXTURE.json...   # run fixtures
protocol-replay compare HEX_A HEX_B                 # classify two messages
protocol-replay record --data DIR [--seed N] [--seconds N] [--out FIXTURE.json]
```

- **replay** feeds each record through `Message::decode` / `unbatch` / `unpack`; client-to-server
  records also go through `MirrorServer::on_data` (a malformed or unknown message must disconnect,
  not panic). Server-to-client records are decoded with the client decoder.
- **compare** classifies two hex messages (see verdicts below).
- **record** starts a private offline server, joins a bot with `capture` on, and writes the
  received batches as a fixture. The recording is a **local artifact** — keep it under `target/`,
  never commit it (it contains game-derived data).

## Verdicts (kept separate on purpose)

| Verdict | Meaning |
|---|---|
| `exact` | Byte-for-byte match / clean round-trip |
| `semantic` | Same decoded value, different bytes (e.g. reordered batch, equivalent encoding) |
| `nondeterministic` | A field the protocol allows to vary (timestamps, runtime net ids); compared after normalization, never a mismatch by itself |
| `violation` | Malformed payload, truncated read, unknown id, or an unexpected disconnect |

`normalize()` drops the volatile fields (ping/pong times, runtime net ids, transforms) so two
runs of the same session compare semantically. `check_fully_read()` asserts a payload reads to
its exact end — a leftover or short read is a length violation.

## Fixtures

JSON: `{ "name", "description", "records": [ { "dir": "c2s"|"s2c", "hex", "label" } ] }`.
A record may be a single packed message or a whole batch. Synthetic fixtures live in
`tools/protocol-replay/fixtures/`:

- `join-handshake.json` — Ready + AddPlayer (passes).
- `malformed-lengths.json` — truncated id and unknown game id (2 expected violations) plus a
  valid control record.

## What is covered

- Incoming Mirror message sets and Spawn/Despawn sequences (via recorded sessions).
- SyncVar initialization and role changes (decoded against the schema by the bot decoder).
- NetworkTime (ping/pong treated as nondeterministic).
- Fragmentation and packet boundaries (a recorded session includes the transport's batches;
  the LiteNetLib fragment path is fuzzed separately in `fuzz`).
- Length checks and fully-read payload checks.
- Outgoing-vs-reference comparison with the four verdicts.
- Unexpected disconnect detection (the sans-IO server's `poll_disconnect`).

## Tests

```sh
cargo test -p protocol-replay
```

8 unit tests + 2 integration tests. The integration test replays a locally recorded session
(`target/sl-bot-reports/local-session.json`) when present; a 438-batch session replayed with zero
violations. Recordings and oracle dumps stay local.
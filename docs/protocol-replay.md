# Protocol replay

`tools/protocol-replay` feeds local test messages into Mirror decoders and a sans-I/O
`MirrorServer`. Replay never sends traffic to a live server and its acceptance result does
not prove that gameplay handlers or the official client accept the same sequence.

```powershell
# The committed synthetic schema is sufficient for the synthetic Mirror fixtures.
cargo run -p protocol-replay -- replay --data tools/version-diff/tests/fixtures/old tools/protocol-replay/fixtures/join-handshake.json
cargo run -p protocol-replay -- replay --data tools/version-diff/tests/fixtures/old --seed 12345 --loss 0.1 --jitter-ms 20 --out target/replay-report.json tools/protocol-replay/fixtures/join-handshake.json
cargo run -p protocol-replay -- compare HEX_A HEX_B
cargo test -p protocol-replay
```

## Trace format and timing

A JSON fixture contains `name`, optional `description`, and `records`. Each record contains
`dir` (`c2s` or `s2c`), `hex`, optional `format` (`message` by default, or `batch`), optional
`timestamp` in seconds, `channel`, `message_type`, `delay_ms`, `label` and `reconnect`.
Timestamp defaults to the original record index times 16 ms. Delivery occurs at timestamp
plus delay and seeded jitter; records are processed in delivery-time order, with original
order breaking ties. `--loss` is a probability from 0 to 1 and `--jitter-ms` is the maximum
absolute simulated jitter. Results include delivery time, channel, seed, options and dropped
records. `reconnect: true` starts a new logical connection before that record; after a
rejected client message, later records fail until a reconnect.

This is application-message scheduling, not a transport emulator: channel is metadata and
LiteNetLib retransmission, packet fragmentation, congestion and real network timing are not
modeled. The tool does not decode game-specific SyncVars, verify RPC recipients or validate
all Commands. Older locally captured *batches* without a `format` field must be marked
`"format": "batch"`; automatic framing guesses are deliberately avoided.

## Comparisons

Replay uses `accepted`, `dropped` and `violation`; acceptance means the selected local
decoder/server accepted the input, not that bytes matched a reference. Message comparison
uses `exact`, `nondeterministic` for differing canonical Ping/Pong times, `different`, and
`violation` for inputs that cannot be decoded. The `semantic` value is reserved for a proven
equivalent encoding. Unknown payloads, Commands, object IDs and transforms are not discarded
to manufacture equivalence. `check_fully_read` is available to callers with an appropriate
typed reader; replay does not claim it validates every game payload.

## Sanitized recording

`protocol-replay record --data DIR [--seed N] [--seconds N] [--out FILE]` starts a private
offline server and records only re-encoded allowlisted Mirror control messages. Ping/Pong
times are zeroed. Authentication, encrypted messages, player data, arbitrary game messages,
spawn and state payloads are never saved by the recorder; this deliberately does not capture
a complete session. It is not a Unity client and does not access the Central Server. Trace
names and labels supplied manually can still contain sensitive data, so use synthetic names
and keep all recordings and reports local. Never commit game-derived dumps or real traffic.

The committed fixtures are synthetic. `malformed-lengths.json` uses separate logical
connections for its two expected rejections and its valid control message.

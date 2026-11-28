# Bridge protocol

The opt-in Rust bridge starts the configured .NET host with redirected stdin and stdout.
Frames are UTF-8 JSON lines, limited to 64 KiB by Rust. Requests have protocol `version: 1`,
a monotonic `requestId` and `command`; responses echo both identifiers and contain `ok`.
The host redirects ordinary managed console output to stderr. A malicious plugin can still
access the underlying process streams; this is not an authentication or security boundary.

`hello` negotiates version 1. Lifecycle commands are `load`, `unload`, `reload`, `list` and
`shutdown`. Events `playerAdded`, `playerJoined`, `playerLeaving` and `beforeDamage` are
sent serially. Player identifiers are transient. `beforeDamage` carries victim, optional
attacker, current damage and cancellation; the host returns the final damage and cancellation.
Rust validates the entire response before applying it. Cancellation cannot be reversed.

The worker reads and writes the stream, while the server thread waits at most the configured
deadline. Timeout, framing error, wrong ID/version, or process failure retires the connection;
there is no retry, so a late answer cannot be applied to another action. Damage fails open.
If the bridge is already in use by a concurrent lifecycle operation, an event fails open
immediately instead of waiting for its mutex.
The protocol does not allow reentrant host-to-server calls. A plugin exception rolls back that
plugin's changes to the event and subsequent plugins still run.

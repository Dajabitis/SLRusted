# Bridge protocol status

No Rust-to-managed bridge exists yet. The standalone host's line-oriented JSON control
interface accepts `load` with a plugin `directory`, `list`, `unload` with an `id`, and
`shutdown`. Each request receives a JSON object with an `ok` flag; errors include a message.
This experimental interface has no framing limit, request IDs, negotiation, timeouts,
authentication, capability checks, object handles or reentrancy rules. It must not be used as
a server bridge without those properties and tests for failures and concurrent shutdown.
The host routes ordinary managed `Console.WriteLine` calls to stderr to keep stdout available
for protocol responses. This is not a security boundary against a plugin accessing the
underlying standard output stream.

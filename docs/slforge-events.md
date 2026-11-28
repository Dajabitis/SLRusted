# Event status

The canonical Rust bus exposes connection opening, opened and closed events and the
`BeforeDamage` hook described in [plugin-api.md](plugin-api.md). The damage hook is invoked
once by the common `Session::deal_damage` path, but not by direct kills or arbitrary health
changes. It has not been mapped to LabAPI or EXILED semantics. No managed event dispatch,
after-damage event, player identity lifecycle or timeout policy has been implemented.

Callbacks run synchronously and a Rust panic propagates. Cancellation is monotonic and does
not stop other handlers. The plugin replacement bound protects the game pipeline from
non-finite and excessively large injected amounts. Automatic subscription cleanup on DLL
unload is not implemented; the Rust group mechanism only permits explicit cleanup.
